use std::collections::HashMap;

use gosyn::ast::{
    BlockStmt, Call, ConstSpec, DeclStmt, Declaration, Element, Expression, FieldList, File,
    FuncType, Ident, LiteralValue, Statement, TypeSpec, VarSpec,
};
use gosyn::token::Operator;

use super::{Scopes, lexical, scopes};

#[derive(Clone, Copy)]
pub(super) enum NameRole {
    Package,
    Import,
    Type,
    Parameter,
    Receiver,
    Function,
    Call,
    Assignment,
    Constant,
    Property,
    Label,
}

impl NameRole {
    pub(super) fn scopes(self, name: &str) -> Scopes {
        match self {
            Self::Package => scopes!("entity.name.type.package.go"),
            Self::Import => scopes!("variable.other.import.go"),
            Self::Type => match lexical::identifier(name) {
                id if id == scopes!("variable.other.go") => scopes!("entity.name.type.go"),
                scopes => scopes,
            },
            Self::Parameter | Self::Receiver => scopes!("variable.parameter.go"),
            Self::Function => scopes!("entity.name.function.go"),
            Self::Call => scopes!("entity.name.function.support.go"),
            Self::Assignment => scopes!("variable.other.assignment.go"),
            Self::Constant => scopes!("variable.other.constant.go"),
            Self::Property => scopes!("variable.other.property.go"),
            Self::Label => scopes!("variable.other.label.go"),
        }
    }
}

#[derive(Clone, Copy)]
enum ExpressionRole {
    Value,
    Type,
    Call,
    Assignment,
    Key,
}

enum Node<'a> {
    Declaration(&'a Declaration),
    Type(&'a TypeSpec),
    Constant(&'a ConstSpec),
    Variable(&'a VarSpec),
    Function(&'a FuncType),
    Fields(&'a FieldList, NameRole),
    Expression(&'a Expression, ExpressionRole),
    Statement(&'a Statement),
    Block(&'a BlockStmt),
    Literal(&'a LiteralValue),
    Element(&'a Element, ExpressionRole),
    Call(&'a Call),
}

#[derive(Default)]
pub(super) struct Roles {
    pub(super) names: HashMap<usize, NameRole>,
}

impl Roles {
    pub(super) fn collect(file: &File) -> Self {
        Collector::collect(file)
    }
}

#[derive(Default)]
struct Collector<'a> {
    names: HashMap<usize, NameRole>,
    pending: Vec<Node<'a>>,
}

impl<'a> Collector<'a> {
    fn collect(file: &'a File) -> Roles {
        let mut roles = Self::default();
        roles.mark(&file.pkg_name, NameRole::Package);
        for import in &file.imports {
            roles.names.insert(import.path.pos, NameRole::Import);
            if let Some(name) = &import.name {
                roles.mark(name, NameRole::Import);
            }
        }
        roles
            .pending
            .extend(file.decl.iter().map(Node::Declaration));
        while let Some(node) = roles.pending.pop() {
            roles.visit(node);
        }
        Roles { names: roles.names }
    }

    fn mark(&mut self, name: &Ident, role: NameRole) {
        self.names.insert(name.pos, role);
    }

    fn expressions(&mut self, expressions: &'a [Expression], role: ExpressionRole) {
        self.pending.extend(
            expressions
                .iter()
                .map(|expression| Node::Expression(expression, role)),
        );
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
            DeclStmt::Type(declaration) => {
                self.pending
                    .extend(declaration.specs.iter().map(Node::Type));
            }
            DeclStmt::Const(declaration) => {
                self.pending
                    .extend(declaration.specs.iter().map(Node::Constant));
            }
            DeclStmt::Variable(declaration) => {
                self.pending
                    .extend(declaration.specs.iter().map(Node::Variable));
            }
        }
    }

    fn visit(&mut self, node: Node<'a>) {
        match node {
            Node::Declaration(declaration) => match declaration {
                Declaration::Function(function) => {
                    self.mark(&function.name, NameRole::Function);
                    if let Some(receiver) = &function.recv {
                        self.pending
                            .push(Node::Fields(receiver, NameRole::Receiver));
                    }
                    self.pending.push(Node::Function(&function.typ));
                    if let Some(body) = &function.body {
                        self.pending.push(Node::Block(body));
                    }
                }
                Declaration::Type(declaration) => {
                    self.pending
                        .extend(declaration.specs.iter().map(Node::Type));
                }
                Declaration::Const(declaration) => {
                    self.pending
                        .extend(declaration.specs.iter().map(Node::Constant));
                }
                Declaration::Variable(declaration) => {
                    self.pending
                        .extend(declaration.specs.iter().map(Node::Variable));
                }
            },
            Node::Type(specification) => {
                self.mark(&specification.name, NameRole::Type);
                self.pending
                    .push(Node::Fields(&specification.params, NameRole::Parameter));
                self.pending
                    .push(Node::Expression(&specification.typ, ExpressionRole::Type));
            }
            Node::Constant(specification) => {
                for name in &specification.name {
                    self.mark(name, NameRole::Constant);
                }
                self.optional_expression(specification.typ.as_ref(), ExpressionRole::Type);
                self.expressions(&specification.values, ExpressionRole::Value);
            }
            Node::Variable(specification) => {
                for name in &specification.name {
                    self.mark(name, NameRole::Assignment);
                }
                self.optional_expression(specification.typ.as_ref(), ExpressionRole::Type);
                self.expressions(&specification.values, ExpressionRole::Value);
            }
            Node::Function(function) => {
                self.pending
                    .push(Node::Fields(&function.typ_params, NameRole::Parameter));
                self.pending
                    .push(Node::Fields(&function.params, NameRole::Parameter));
                self.pending
                    .push(Node::Fields(&function.result, NameRole::Parameter));
            }
            Node::Fields(fields, role) => {
                for field in &fields.list {
                    for name in &field.name {
                        self.mark(name, role);
                    }
                    self.pending
                        .push(Node::Expression(&field.typ, ExpressionRole::Type));
                }
            }
            Node::Expression(expression, role) => self.expression(expression, role),
            Node::Statement(statement) => self.statement(statement),
            Node::Block(block) => self.pending.extend(block.list.iter().map(Node::Statement)),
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
                self.pending
                    .push(Node::Expression(&call.func, ExpressionRole::Call));
                for (index, argument) in call.args.iter().enumerate() {
                    let type_argument = index == 0
                        && matches!(call.func.as_ref(), Expression::Ident(name) if matches!(name.name.as_str(), "new" | "make"));
                    self.pending.push(Node::Expression(
                        argument,
                        if type_argument {
                            ExpressionRole::Type
                        } else {
                            ExpressionRole::Value
                        },
                    ));
                }
            }
        }
    }

    fn expression(&mut self, expression: &'a Expression, role: ExpressionRole) {
        use Expression as E;
        match expression {
            E::Ident(name) => {
                let name_role = match role {
                    ExpressionRole::Type => NameRole::Type,
                    ExpressionRole::Call => NameRole::Call,
                    ExpressionRole::Assignment => NameRole::Assignment,
                    ExpressionRole::Key => NameRole::Property,
                    ExpressionRole::Value => return,
                };
                self.mark(name, name_role);
            }
            E::Call(call) => self.pending.push(Node::Call(call)),
            E::Index(index) => {
                // The assignment scope belongs to a directly spelled target;
                // indexing reads the container even when its element is set.
                let base = if matches!(role, ExpressionRole::Assignment) {
                    ExpressionRole::Value
                } else {
                    role
                };
                self.pending.push(Node::Expression(&index.left, base));
                let argument = if matches!(role, ExpressionRole::Type | ExpressionRole::Call) {
                    ExpressionRole::Type
                } else {
                    ExpressionRole::Value
                };
                self.pending.push(Node::Expression(&index.index, argument));
            }
            E::IndexList(index) => {
                self.pending.push(Node::Expression(&index.left, role));
                self.expressions(&index.indices, ExpressionRole::Type);
            }
            E::Slice(slice) => {
                self.pending
                    .push(Node::Expression(&slice.left, ExpressionRole::Value));
                for index in &slice.index {
                    self.optional_expression(index.as_deref(), ExpressionRole::Value);
                }
            }
            E::FuncLit(function) => {
                self.pending.push(Node::Function(&function.typ));
                self.pending.push(Node::Block(&function.body));
            }
            E::Ellipsis(ellipsis) => {
                self.optional_expression(ellipsis.elt.as_deref(), ExpressionRole::Type);
            }
            E::Selector(selector) => {
                let base = if matches!(role, ExpressionRole::Type) {
                    ExpressionRole::Type
                } else if matches!(role, ExpressionRole::Assignment) {
                    ExpressionRole::Assignment
                } else {
                    ExpressionRole::Value
                };
                self.pending.push(Node::Expression(&selector.x, base));
                let name_role = match role {
                    ExpressionRole::Type => NameRole::Type,
                    ExpressionRole::Call => NameRole::Call,
                    ExpressionRole::Assignment => NameRole::Assignment,
                    ExpressionRole::Key => NameRole::Property,
                    ExpressionRole::Value => return,
                };
                self.mark(&selector.sel, name_role);
            }
            E::BasicLit(_) => {}
            E::Range(range) => self
                .pending
                .push(Node::Expression(&range.right, ExpressionRole::Value)),
            E::Star(pointer) => self.pending.push(Node::Expression(&pointer.right, role)),
            E::Paren(paren) => {
                let role = if matches!(role, ExpressionRole::Call) {
                    ExpressionRole::Type
                } else {
                    role
                };
                self.pending.push(Node::Expression(&paren.expr, role));
            }
            E::TypeAssert(assertion) => {
                self.pending
                    .push(Node::Expression(&assertion.left, ExpressionRole::Value));
                self.optional_expression(assertion.right.as_deref(), ExpressionRole::Type);
            }
            E::CompositeLit(literal) => {
                self.pending
                    .push(Node::Expression(&literal.typ, ExpressionRole::Type));
                self.pending.push(Node::Literal(&literal.val));
            }
            E::List(expressions) => self.expressions(expressions, role),
            E::Operation(operation) => {
                let role = if matches!(role, ExpressionRole::Type | ExpressionRole::Assignment) {
                    role
                } else {
                    ExpressionRole::Value
                };
                self.pending.push(Node::Expression(&operation.x, role));
                self.optional_expression(operation.y.as_deref(), role);
            }
            E::TypeMap(map) => {
                self.pending
                    .push(Node::Expression(&map.key, ExpressionRole::Type));
                self.pending
                    .push(Node::Expression(&map.val, ExpressionRole::Type));
            }
            E::TypeArray(array) => {
                self.pending
                    .push(Node::Expression(&array.len, ExpressionRole::Value));
                self.pending
                    .push(Node::Expression(&array.typ, ExpressionRole::Type));
            }
            E::TypeSlice(slice) => self
                .pending
                .push(Node::Expression(&slice.typ, ExpressionRole::Type)),
            E::TypeFunction(function) => self.pending.push(Node::Function(function)),
            E::TypeStruct(structure) => {
                for field in &structure.fields {
                    for name in &field.name {
                        self.mark(name, NameRole::Property);
                    }
                    self.pending
                        .push(Node::Expression(&field.typ, ExpressionRole::Type));
                }
            }
            E::TypeChannel(channel) => self
                .pending
                .push(Node::Expression(&channel.typ, ExpressionRole::Type)),
            E::TypePointer(pointer) => self
                .pending
                .push(Node::Expression(&pointer.typ, ExpressionRole::Type)),
            E::TypeInterface(interface) => {
                self.pending
                    .push(Node::Fields(&interface.methods, NameRole::Call));
            }
        }
    }

    fn statement(&mut self, statement: &'a Statement) {
        use Statement as S;
        match statement {
            S::Go(statement) => self.pending.push(Node::Call(&statement.call)),
            S::Defer(statement) => self.pending.push(Node::Call(&statement.call)),
            S::If(statement) => {
                self.optional_statement(statement.init.as_deref());
                self.pending
                    .push(Node::Expression(&statement.cond, ExpressionRole::Value));
                self.pending.push(Node::Block(&statement.body));
                self.optional_statement(statement.else_.as_deref());
            }
            S::For(statement) => {
                self.optional_statement(statement.init.as_deref());
                self.optional_statement(statement.cond.as_deref());
                self.optional_statement(statement.post.as_deref());
                self.pending.push(Node::Block(&statement.body));
            }
            S::Send(statement) => {
                self.pending
                    .push(Node::Expression(&statement.chan, ExpressionRole::Value));
                self.pending
                    .push(Node::Expression(&statement.value, ExpressionRole::Value));
            }
            S::Expr(statement) => self
                .pending
                .push(Node::Expression(&statement.expr, ExpressionRole::Value)),
            S::Block(block) => self.pending.push(Node::Block(block)),
            S::Range(statement) => {
                let role = if statement.op.is_some() {
                    ExpressionRole::Assignment
                } else {
                    ExpressionRole::Value
                };
                self.optional_expression(statement.key.as_ref(), role);
                self.optional_expression(statement.value.as_ref(), role);
                self.pending
                    .push(Node::Expression(&statement.expr, ExpressionRole::Value));
                self.pending.push(Node::Block(&statement.body));
            }
            S::Empty(_) => {}
            S::Label(statement) => {
                self.mark(&statement.name, NameRole::Label);
                self.pending.push(Node::Statement(&statement.stmt));
            }
            S::IncDec(statement) => self
                .pending
                .push(Node::Expression(&statement.expr, ExpressionRole::Value)),
            S::Assign(statement) => {
                let role = if matches!(statement.op, Operator::Define | Operator::Assign) {
                    ExpressionRole::Assignment
                } else {
                    ExpressionRole::Value
                };
                self.expressions(&statement.left, role);
                self.expressions(&statement.right, ExpressionRole::Value);
            }
            S::Return(statement) => self.expressions(&statement.ret, ExpressionRole::Value),
            S::Branch(statement) => {
                if let Some(label) = &statement.ident {
                    self.mark(label, NameRole::Label);
                }
            }
            S::Switch(statement) => {
                self.optional_statement(statement.init.as_deref());
                self.optional_expression(statement.tag.as_ref(), ExpressionRole::Value);
                for clause in &statement.block.body {
                    self.expressions(&clause.list, ExpressionRole::Value);
                    self.pending.extend(clause.body.iter().map(Node::Statement));
                }
            }
            S::TypeSwitch(statement) => {
                self.optional_statement(statement.init.as_deref());
                self.optional_statement(statement.tag.as_deref());
                for clause in &statement.block.body {
                    self.expressions(&clause.list, ExpressionRole::Type);
                    self.pending.extend(clause.body.iter().map(Node::Statement));
                }
            }
            S::Select(statement) => {
                for clause in &statement.body.body {
                    self.optional_statement(clause.comm.as_deref());
                    self.pending.extend(clause.body.iter().map(Node::Statement));
                }
            }
            S::Declaration(declaration) => self.declaration_statement(declaration),
        }
    }
}
