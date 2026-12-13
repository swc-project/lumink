//! Syntax roles follow Zed's Go query; names are specialized only by AST context.

use std::collections::HashMap;

use gosyn::TokenSpan;
use gosyn::ast::{
    BlockStmt, Call, ConstSpec, DeclStmt, Declaration, Element, Expression, FieldList, File,
    FuncType, Ident, LiteralValue, Statement, TypeSpec, VarSpec,
};
use gosyn::token::{Keyword, LitKind, Operator, TokenKind};
use lumink_core::{Capture, CaptureId};

use crate::{context::TypeContext, semantic::Facts};

// Reference: Zed e231594b6b8818ea8d668ee2eb73e1fb09300654,
// crates/grammars/src/go/highlights.scm. The independent query is exercised in
// tests/conformance/zed_conformance.rs. Builtin spellings additionally require binding evidence.
pub(super) const CAPTURE_NAMES: &[&str] = &[
    "variable",
    "type",
    "type.definition",
    "type.builtin",
    "property",
    "namespace",
    "label",
    "function.call",
    "function.method.call",
    "function.builtin",
    "function",
    "function.method",
    "punctuation.delimiter",
    "punctuation.bracket",
    "operator",
    "keyword",
    "keyword.control",
    "string",
    "string.escape",
    "number",
    "constant",
    "boolean",
    "constant.builtin",
    "comment",
    "preproc",
];

#[derive(Clone, Copy)]
#[repr(u32)]
enum CaptureKind {
    Variable,
    Type,
    TypeDefinition,
    BuiltinType,
    Property,
    Namespace,
    Label,
    FunctionCall,
    MethodCall,
    BuiltinFunction,
    Function,
    Method,
    Delimiter,
    Bracket,
    Operator,
    Keyword,
    Control,
    String,
    Escape,
    Number,
    Constant,
    Boolean,
    BuiltinConstant,
    Comment,
    Preprocessor,
}

#[derive(Clone, Copy)]
struct NameRole {
    base: Option<CaptureKind>,
    overlay: Option<CaptureKind>,
}

impl NameRole {
    fn plain(base: CaptureKind) -> Self {
        Self {
            base: Some(base),
            overlay: None,
        }
    }

    fn with(base: CaptureKind, overlay: CaptureKind) -> Self {
        Self {
            base: Some(base),
            overlay: Some(overlay),
        }
    }
}

pub(super) struct Projection {
    roles: HashMap<usize, NameRole>,
    captures: Vec<Capture>,
}

impl Projection {
    pub(super) fn collect(file: &File, facts: &Facts, context: TypeContext) -> Self {
        Self {
            roles: name_roles(file, facts, context),
            captures: Vec::new(),
        }
    }

    pub(super) fn begin_tokens(&mut self, token_count: usize) {
        self.captures.reserve_exact(token_count);
    }

    pub(super) fn token(&mut self, source: &str, token: &TokenSpan, builtin: bool) {
        let (start, end) = (token.byte_start as u32, token.byte_end as u32);
        let text = &source[token.byte_start..token.byte_end];
        match token.kind {
            TokenKind::Comment => {
                push(&mut self.captures, start, end, CaptureKind::Comment);
                if text.starts_with("//go:") || text.starts_with("// +build") {
                    push(&mut self.captures, start, end, CaptureKind::Preprocessor);
                }
            }
            TokenKind::Literal(LitKind::Ident) => {
                let mut role = self
                    .roles
                    .get(&token.start)
                    .copied()
                    .unwrap_or_else(|| NameRole::plain(CaptureKind::Variable));
                if builtin {
                    role = match text {
                        "true" | "false" => NameRole::plain(CaptureKind::Boolean),
                        "nil" | "iota" => NameRole::plain(CaptureKind::BuiltinConstant),
                        _ => role,
                    };
                }
                if let Some(base) = role.base {
                    push(&mut self.captures, start, end, base);
                }
                if let Some(overlay) = role.overlay {
                    push(&mut self.captures, start, end, overlay);
                }
                if builtin {
                    match role.base {
                        Some(CaptureKind::Type) if builtin_type(text) => {
                            push(&mut self.captures, start, end, CaptureKind::BuiltinType);
                        }
                        _ if matches!(role.overlay, Some(CaptureKind::FunctionCall))
                            && builtin_function(text) =>
                        {
                            push(&mut self.captures, start, end, CaptureKind::BuiltinFunction);
                        }
                        _ => {}
                    }
                }
            }
            TokenKind::Literal(LitKind::String | LitKind::Char) => {
                push(&mut self.captures, start, end, CaptureKind::String);
                if !text.starts_with('`') {
                    escapes(&mut self.captures, start, text);
                }
            }
            TokenKind::Literal(LitKind::Integer | LitKind::Float | LitKind::Imag) => {
                push(&mut self.captures, start, end, CaptureKind::Number);
            }
            TokenKind::Keyword(keyword) => {
                let kind = match keyword {
                    Keyword::Break
                    | Keyword::Case
                    | Keyword::Continue
                    | Keyword::Default
                    | Keyword::Defer
                    | Keyword::Else
                    | Keyword::FallThrough
                    | Keyword::For
                    | Keyword::Go
                    | Keyword::Goto
                    | Keyword::If
                    | Keyword::Range
                    | Keyword::Return
                    | Keyword::Select
                    | Keyword::Switch => CaptureKind::Control,
                    _ => CaptureKind::Keyword,
                };
                push(&mut self.captures, start, end, kind);
            }
            TokenKind::Operator(operator) => {
                let kind = match operator {
                    Operator::ParenLeft
                    | Operator::ParenRight
                    | Operator::BraceLeft
                    | Operator::BraceRight
                    | Operator::BarackLeft
                    | Operator::BarackRight => CaptureKind::Bracket,
                    Operator::Comma | Operator::Colon | Operator::Dot | Operator::SemiColon => {
                        CaptureKind::Delimiter
                    }
                    _ => CaptureKind::Operator,
                };
                push(&mut self.captures, start, end, kind);
            }
        }
    }

    pub(super) fn finish(self) -> Vec<Capture> {
        drop(self.roles);
        self.captures
    }
}

fn push(captures: &mut Vec<Capture>, start: u32, end: u32, kind: CaptureKind) {
    if start < end {
        captures.push(Capture {
            range: start..end,
            kind: CaptureId(kind as u32),
        });
    }
}

fn escapes(captures: &mut Vec<Capture>, start: u32, text: &str) {
    let bytes = text.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'\\' {
            cursor += 1;
            continue;
        }
        // The scanner already validates Go's fixed-width escape forms.
        let length = match bytes.get(cursor + 1) {
            Some(b'x') => 4,
            Some(b'u') => 6,
            Some(b'U') => 10,
            Some(b'0'..=b'7') => 4,
            Some(_) => 2,
            None => break,
        };
        let end = (cursor + length).min(bytes.len());
        push(
            captures,
            start + cursor as u32,
            start + end as u32,
            CaptureKind::Escape,
        );
        cursor = end;
    }
}

fn builtin_type(name: &str) -> bool {
    matches!(
        name,
        "any"
            | "bool"
            | "byte"
            | "comparable"
            | "complex64"
            | "complex128"
            | "error"
            | "float32"
            | "float64"
            | "int"
            | "int8"
            | "int16"
            | "int32"
            | "int64"
            | "rune"
            | "string"
            | "uint"
            | "uint8"
            | "uint16"
            | "uint32"
            | "uint64"
            | "uintptr"
    )
}

fn builtin_function(name: &str) -> bool {
    matches!(
        name,
        "append"
            | "cap"
            | "clear"
            | "close"
            | "complex"
            | "copy"
            | "delete"
            | "imag"
            | "len"
            | "make"
            | "max"
            | "min"
            | "new"
            | "panic"
            | "print"
            | "println"
            | "real"
            | "recover"
    )
}

#[derive(Clone, Copy)]
enum ExpressionRole {
    Value,
    Type,
    Callee,
    Namespace,
    Key,
}

#[derive(Clone, Copy)]
enum FieldRole {
    Variable,
    TypeParameter,
    Method,
}

enum Node<'a> {
    Declaration(&'a Declaration),
    TypeSpec(&'a TypeSpec),
    ConstSpec(&'a ConstSpec),
    VarSpec(&'a VarSpec),
    FunctionType(&'a FuncType),
    Fields(&'a FieldList, FieldRole),
    Expression(&'a Expression, ExpressionRole),
    Statement(&'a Statement),
    Block(&'a BlockStmt),
    Literal(&'a LiteralValue),
    Element(&'a Element, ExpressionRole),
    Call(&'a Call),
}

struct Roles<'a> {
    names: HashMap<usize, NameRole>,
    pending: Vec<Node<'a>>,
    facts: &'a Facts,
    type_context: TypeContext,
}

fn name_roles(
    file: &File,
    facts: &Facts,
    mut type_context: TypeContext,
) -> HashMap<usize, NameRole> {
    type_context.reclassify(|position| facts.is_type(position));
    let mut roles = Roles {
        names: HashMap::new(),
        pending: Vec::new(),
        facts,
        type_context,
    };
    roles.mark(&file.pkg_name, NameRole::plain(CaptureKind::Namespace));
    for import in &file.imports {
        if let Some(name) = &import.name {
            let role = if name.name == "_" {
                NameRole {
                    base: None,
                    overlay: None,
                }
            } else {
                NameRole::plain(CaptureKind::Namespace)
            };
            roles.mark(name, role);
        }
    }
    roles
        .pending
        .extend(file.decl.iter().map(Node::Declaration));
    while let Some(node) = roles.pending.pop() {
        roles.visit(node);
    }
    roles.names
}

impl<'a> Roles<'a> {
    fn is_type_expression(&mut self, expression: &Expression) -> bool {
        let facts = self.facts;
        self.type_context
            .is_type(expression, |position| facts.is_type(position))
    }

    fn mark(&mut self, name: &Ident, role: NameRole) {
        self.names.insert(name.pos, role);
    }

    fn expressions(&mut self, expressions: &'a [Expression], role: ExpressionRole) {
        self.pending
            .extend(expressions.iter().map(|expr| Node::Expression(expr, role)));
    }

    fn optional_expression(&mut self, expression: Option<&'a Expression>, role: ExpressionRole) {
        if let Some(expression) = expression {
            self.pending.push(Node::Expression(expression, role));
        }
    }

    fn optional_statement(&mut self, statement: Option<&'a Statement>) {
        if let Some(statement) = statement {
            self.pending.push(Node::Statement(statement));
        }
    }

    fn declaration_statement(&mut self, declaration: &'a DeclStmt) {
        match declaration {
            DeclStmt::Type(decl) => self.pending.extend(decl.specs.iter().map(Node::TypeSpec)),
            DeclStmt::Const(decl) => self.pending.extend(decl.specs.iter().map(Node::ConstSpec)),
            DeclStmt::Variable(decl) => self.pending.extend(decl.specs.iter().map(Node::VarSpec)),
        }
    }

    fn visit(&mut self, node: Node<'a>) {
        match node {
            Node::Declaration(declaration) => match declaration {
                Declaration::Function(function) => {
                    let role = if function.recv.is_some() {
                        NameRole::with(CaptureKind::Property, CaptureKind::Method)
                    } else {
                        NameRole::with(CaptureKind::Variable, CaptureKind::Function)
                    };
                    self.mark(&function.name, role);
                    if let Some(receiver) = &function.recv {
                        self.pending
                            .push(Node::Fields(receiver, FieldRole::Variable));
                    }
                    self.pending.push(Node::FunctionType(&function.typ));
                    if let Some(body) = &function.body {
                        self.pending.push(Node::Block(body));
                    }
                }
                Declaration::Type(decl) => {
                    self.pending.extend(decl.specs.iter().map(Node::TypeSpec));
                }
                Declaration::Const(decl) => {
                    self.pending.extend(decl.specs.iter().map(Node::ConstSpec));
                }
                Declaration::Variable(decl) => {
                    self.pending.extend(decl.specs.iter().map(Node::VarSpec));
                }
            },
            Node::TypeSpec(spec) => {
                let role = if spec.alias {
                    NameRole::plain(CaptureKind::Type)
                } else {
                    NameRole::with(CaptureKind::Type, CaptureKind::TypeDefinition)
                };
                self.mark(&spec.name, role);
                self.pending
                    .push(Node::Fields(&spec.params, FieldRole::TypeParameter));
                self.pending
                    .push(Node::Expression(&spec.typ, ExpressionRole::Type));
            }
            Node::ConstSpec(spec) => {
                for name in &spec.name {
                    self.mark(
                        name,
                        NameRole::with(CaptureKind::Variable, CaptureKind::Constant),
                    );
                }
                self.optional_expression(spec.typ.as_ref(), ExpressionRole::Type);
                self.expressions(&spec.values, ExpressionRole::Value);
            }
            Node::VarSpec(spec) => {
                self.optional_expression(spec.typ.as_ref(), ExpressionRole::Type);
                self.expressions(&spec.values, ExpressionRole::Value);
            }
            Node::FunctionType(function) => {
                self.pending
                    .push(Node::Fields(&function.typ_params, FieldRole::TypeParameter));
                self.pending
                    .push(Node::Fields(&function.params, FieldRole::Variable));
                self.pending
                    .push(Node::Fields(&function.result, FieldRole::Variable));
            }
            Node::Fields(fields, role) => self.fields(fields, role),
            Node::Expression(expression, role) => self.expression(expression, role),
            Node::Statement(statement) => self.statement(statement),
            Node::Block(block) => {
                self.pending.extend(block.list.iter().map(Node::Statement));
            }
            Node::Literal(literal) => {
                for element in &literal.values {
                    if let Some(key) = &element.key {
                        self.pending.push(Node::Element(key, ExpressionRole::Key));
                    }
                    self.pending
                        .push(Node::Element(&element.val, ExpressionRole::Value));
                }
            }
            Node::Element(element, role) => match element {
                Element::Expr(expression) => self.pending.push(Node::Expression(expression, role)),
                Element::LitValue(literal) => self.pending.push(Node::Literal(literal)),
            },
            Node::Call(call) => {
                // Go's grammar distinguishes a generic conversion with one
                // operand from an indexed function value. The native AST uses
                // Index for both forms, so retain that distinction at the call.
                if call.args.len() == 1 && call.dots.is_none() && generic_target(&call.func) {
                    self.pending
                        .push(Node::Expression(&call.func, ExpressionRole::Type));
                } else if let Expression::IndexList(index) = call.func.as_ref() {
                    self.pending
                        .push(Node::Expression(&index.left, ExpressionRole::Callee));
                    self.expressions(&index.indices, ExpressionRole::Type);
                } else {
                    self.pending
                        .push(Node::Expression(&call.func, ExpressionRole::Callee));
                }
                let type_argument = matches!(
                    call.func.as_ref(),
                    Expression::Ident(name) if self.facts.is_builtin(name.pos)
                        && matches!(name.name.as_str(), "new" | "make")
                );
                for (index, argument) in call.args.iter().enumerate() {
                    let role = if type_argument && index == 0 && self.is_type_expression(argument) {
                        ExpressionRole::Type
                    } else {
                        ExpressionRole::Value
                    };
                    self.pending.push(Node::Expression(argument, role));
                }
            }
        }
    }

    fn fields(&mut self, fields: &'a FieldList, role: FieldRole) {
        for field in &fields.list {
            let name_role = match role {
                FieldRole::Variable => NameRole::plain(CaptureKind::Variable),
                FieldRole::TypeParameter => {
                    NameRole::with(CaptureKind::Variable, CaptureKind::Type)
                }
                FieldRole::Method => NameRole::with(CaptureKind::Property, CaptureKind::Method),
            };
            for name in &field.name {
                self.mark(name, name_role);
            }
            self.pending
                .push(Node::Expression(&field.typ, ExpressionRole::Type));
        }
    }

    fn expression(&mut self, expression: &'a Expression, role: ExpressionRole) {
        match expression {
            Expression::Ident(name) => {
                let role = match role {
                    ExpressionRole::Type => NameRole::plain(CaptureKind::Type),
                    ExpressionRole::Namespace => NameRole::plain(CaptureKind::Namespace),
                    ExpressionRole::Callee => {
                        NameRole::with(CaptureKind::Variable, CaptureKind::FunctionCall)
                    }
                    ExpressionRole::Key => {
                        NameRole::with(CaptureKind::Variable, CaptureKind::Property)
                    }
                    ExpressionRole::Value => NameRole::plain(CaptureKind::Variable),
                };
                self.mark(name, role);
            }
            Expression::Call(call) => self.pending.push(Node::Call(call)),
            Expression::Index(index) => {
                let role = if matches!(role, ExpressionRole::Type) {
                    ExpressionRole::Type
                } else {
                    ExpressionRole::Value
                };
                self.pending.push(Node::Expression(&index.left, role));
                self.pending.push(Node::Expression(&index.index, role));
            }
            Expression::IndexList(index) => {
                self.pending
                    .push(Node::Expression(&index.left, ExpressionRole::Type));
                self.expressions(&index.indices, ExpressionRole::Type);
            }
            Expression::Slice(slice) => {
                self.pending
                    .push(Node::Expression(&slice.left, ExpressionRole::Value));
                for index in &slice.index {
                    self.optional_expression(index.as_deref(), ExpressionRole::Value);
                }
            }
            Expression::FuncLit(function) => {
                self.pending.push(Node::FunctionType(&function.typ));
                self.pending.push(Node::Block(&function.body));
            }
            Expression::Ellipsis(ellipsis) => {
                self.optional_expression(ellipsis.elt.as_deref(), ExpressionRole::Type);
            }
            Expression::Selector(selector) => {
                let (base_role, name_role) = match role {
                    ExpressionRole::Type => (
                        ExpressionRole::Namespace,
                        NameRole::plain(CaptureKind::Type),
                    ),
                    ExpressionRole::Callee => (
                        ExpressionRole::Value,
                        NameRole::with(CaptureKind::Property, CaptureKind::MethodCall),
                    ),
                    _ => (
                        ExpressionRole::Value,
                        NameRole::plain(CaptureKind::Property),
                    ),
                };
                self.pending.push(Node::Expression(&selector.x, base_role));
                self.mark(&selector.sel, name_role);
            }
            Expression::BasicLit(_) => {}
            Expression::Range(range) => {
                self.pending
                    .push(Node::Expression(&range.right, ExpressionRole::Value));
            }
            Expression::Star(pointer) => {
                let role = if matches!(role, ExpressionRole::Type)
                    || self.is_type_expression(&pointer.right)
                {
                    ExpressionRole::Type
                } else if matches!(role, ExpressionRole::Key | ExpressionRole::Callee) {
                    ExpressionRole::Value
                } else {
                    role
                };
                self.pending.push(Node::Expression(&pointer.right, role));
            }
            Expression::Paren(paren) => {
                // Parenthesized function values have no direct call capture in Zed.
                let role = if matches!(role, ExpressionRole::Callee | ExpressionRole::Key) {
                    ExpressionRole::Value
                } else {
                    role
                };
                self.pending.push(Node::Expression(&paren.expr, role));
            }
            Expression::TypeAssert(assertion) => {
                self.pending
                    .push(Node::Expression(&assertion.left, ExpressionRole::Value));
                self.optional_expression(assertion.right.as_deref(), ExpressionRole::Type);
            }
            Expression::CompositeLit(literal) => {
                self.pending
                    .push(Node::Expression(&literal.typ, ExpressionRole::Type));
                self.pending.push(Node::Literal(&literal.val));
            }
            Expression::List(expressions) => self.expressions(expressions, role),
            Expression::Operation(operation) => {
                let role = if matches!(role, ExpressionRole::Type)
                    || (operation.op == Operator::Star
                        && operation.y.is_none()
                        && self.is_type_expression(&operation.x))
                {
                    ExpressionRole::Type
                } else {
                    ExpressionRole::Value
                };
                self.pending.push(Node::Expression(&operation.x, role));
                self.optional_expression(operation.y.as_deref(), role);
            }
            Expression::TypeMap(map) => {
                self.pending
                    .push(Node::Expression(&map.key, ExpressionRole::Type));
                self.pending
                    .push(Node::Expression(&map.val, ExpressionRole::Type));
            }
            Expression::TypeArray(array) => {
                self.pending
                    .push(Node::Expression(&array.len, ExpressionRole::Value));
                self.pending
                    .push(Node::Expression(&array.typ, ExpressionRole::Type));
            }
            Expression::TypeSlice(slice) => {
                self.pending
                    .push(Node::Expression(&slice.typ, ExpressionRole::Type));
            }
            Expression::TypeFunction(function) => self.pending.push(Node::FunctionType(function)),
            Expression::TypeStruct(structure) => {
                for field in &structure.fields {
                    for name in &field.name {
                        self.mark(name, NameRole::plain(CaptureKind::Property));
                    }
                    self.pending
                        .push(Node::Expression(&field.typ, ExpressionRole::Type));
                }
            }
            Expression::TypeChannel(channel) => {
                self.pending
                    .push(Node::Expression(&channel.typ, ExpressionRole::Type));
            }
            Expression::TypePointer(pointer) => {
                let role = if matches!(role, ExpressionRole::Type)
                    || self.is_type_expression(&pointer.typ)
                {
                    ExpressionRole::Type
                } else {
                    ExpressionRole::Value
                };
                self.pending.push(Node::Expression(&pointer.typ, role));
            }
            Expression::TypeInterface(interface) => {
                self.pending
                    .push(Node::Fields(&interface.methods, FieldRole::Method));
            }
        }
    }

    fn statement(&mut self, statement: &'a Statement) {
        match statement {
            Statement::Go(statement) => self.pending.push(Node::Call(&statement.call)),
            Statement::Defer(statement) => self.pending.push(Node::Call(&statement.call)),
            Statement::If(statement) => {
                self.optional_statement(statement.init.as_deref());
                self.pending
                    .push(Node::Expression(&statement.cond, ExpressionRole::Value));
                self.pending.push(Node::Block(&statement.body));
                self.optional_statement(statement.else_.as_deref());
            }
            Statement::For(statement) => {
                self.optional_statement(statement.init.as_deref());
                self.optional_statement(statement.cond.as_deref());
                self.optional_statement(statement.post.as_deref());
                self.pending.push(Node::Block(&statement.body));
            }
            Statement::Send(statement) => {
                self.pending
                    .push(Node::Expression(&statement.chan, ExpressionRole::Value));
                self.pending
                    .push(Node::Expression(&statement.value, ExpressionRole::Value));
            }
            Statement::Expr(statement) => {
                self.pending
                    .push(Node::Expression(&statement.expr, ExpressionRole::Value));
            }
            Statement::Block(block) => self.pending.push(Node::Block(block)),
            Statement::Range(statement) => {
                self.optional_expression(statement.key.as_ref(), ExpressionRole::Value);
                self.optional_expression(statement.value.as_ref(), ExpressionRole::Value);
                self.pending
                    .push(Node::Expression(&statement.expr, ExpressionRole::Value));
                self.pending.push(Node::Block(&statement.body));
            }
            Statement::Empty(_) => {}
            Statement::Label(statement) => {
                self.mark(&statement.name, NameRole::plain(CaptureKind::Label));
                self.pending.push(Node::Statement(&statement.stmt));
            }
            Statement::IncDec(statement) => {
                self.pending
                    .push(Node::Expression(&statement.expr, ExpressionRole::Value));
            }
            Statement::Assign(statement) => {
                self.expressions(&statement.left, ExpressionRole::Value);
                self.expressions(&statement.right, ExpressionRole::Value);
            }
            Statement::Return(statement) => self.expressions(&statement.ret, ExpressionRole::Value),
            Statement::Branch(statement) => {
                if let Some(label) = &statement.ident {
                    self.mark(label, NameRole::plain(CaptureKind::Label));
                }
            }
            Statement::Switch(statement) => {
                self.optional_statement(statement.init.as_deref());
                self.optional_expression(statement.tag.as_ref(), ExpressionRole::Value);
                for clause in &statement.block.body {
                    self.expressions(&clause.list, ExpressionRole::Value);
                    self.pending.extend(clause.body.iter().map(Node::Statement));
                }
            }
            Statement::TypeSwitch(statement) => {
                self.optional_statement(statement.init.as_deref());
                self.optional_statement(statement.tag.as_deref());
                for clause in &statement.block.body {
                    self.expressions(&clause.list, ExpressionRole::Type);
                    self.pending.extend(clause.body.iter().map(Node::Statement));
                }
            }
            Statement::Select(statement) => {
                for clause in &statement.body.body {
                    self.optional_statement(clause.comm.as_deref());
                    self.pending.extend(clause.body.iter().map(Node::Statement));
                }
            }
            Statement::Declaration(declaration) => self.declaration_statement(declaration),
        }
    }
}

fn generic_target(mut expression: &Expression) -> bool {
    while let Expression::Paren(parenthesized) = expression {
        expression = &parenthesized.expr;
    }
    match expression {
        Expression::Index(index) => generic_name(&index.left) && type_argument(&index.index),
        Expression::IndexList(index) => {
            generic_name(&index.left) && index.indices.iter().all(type_argument)
        }
        _ => false,
    }
}

fn generic_name(expression: &Expression) -> bool {
    match expression {
        Expression::Ident(_) => true,
        Expression::Selector(selector) => matches!(selector.x.as_ref(), Expression::Ident(_)),
        _ => false,
    }
}

fn type_argument(expression: &Expression) -> bool {
    let mut pending = vec![expression];
    while let Some(expression) = pending.pop() {
        match expression {
            Expression::Ident(_)
            | Expression::TypeMap(_)
            | Expression::TypeArray(_)
            | Expression::TypeSlice(_)
            | Expression::TypeFunction(_)
            | Expression::TypeStruct(_)
            | Expression::TypeChannel(_)
            | Expression::TypePointer(_)
            | Expression::TypeInterface(_) => {}
            Expression::Selector(selector)
                if matches!(selector.x.as_ref(), Expression::Ident(_)) => {}
            Expression::Paren(parenthesized) => pending.push(&parenthesized.expr),
            Expression::Star(pointer) => pending.push(&pointer.right),
            Expression::Index(index) if generic_name(&index.left) => pending.push(&index.index),
            Expression::IndexList(index) if generic_name(&index.left) => {
                pending.extend(&index.indices);
            }
            _ => return false,
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_name_roles_preserve_lexical_defaults_and_unicode_ranges() {
        let source = "package 示例\nfunc 问候(value string) { _ = len(value) }\n";
        let (_, tokens) = gosyn::parse_source_with_tokens(source).unwrap();
        let mut projection = Projection {
            roles: HashMap::new(),
            captures: Vec::with_capacity(tokens.len()),
        };
        for token in &tokens {
            projection.token(source, token, false);
        }
        let captures = projection.finish();
        let function_start = source.find("问候").unwrap() as u32;
        assert!(captures.iter().any(|capture| {
            capture.range == (function_start..function_start + "问候".len() as u32)
                && CAPTURE_NAMES[capture.kind.0 as usize] == "variable"
        }));
        assert!(!captures.iter().any(|capture| {
            matches!(
                CAPTURE_NAMES[capture.kind.0 as usize],
                "function" | "function.call" | "type"
            )
        }));
    }
}
