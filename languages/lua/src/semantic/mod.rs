//! LuaLS-compatible single-file name, member, and documentation roles.
//!
//! The vocabulary is the actual LuaLS 3.19.2 initialize legend, including its
//! `global` extension. Lexical tokens stay in the syntax stream, as in LuaLS's
//! default `semantic.keyword = false` configuration.

use std::collections::{BTreeMap, BTreeSet};

use emmylua_parser::{
    LuaAssignStat, LuaAstNode, LuaAstToken, LuaClosureExpr, LuaExpr, LuaForRangeStat, LuaForStat,
    LuaFuncStat, LuaIndexExpr, LuaIndexKey, LuaLocalFuncStat, LuaLocalStat, LuaNameToken,
    LuaRepeatStat, LuaSyntaxKind as N, LuaSyntaxNode, LuaSyntaxToken, LuaTokenKind as T,
};
use lumink_core::{ByteRange, Legend, SemanticToken, TokenTypeId};

use crate::LuaVersion;

mod builtins;
mod docs;
mod keys;
mod values;

use keys::field_key;
use values::{ValueId, Values};

pub(super) const LEGEND: Legend = Legend {
    token_types: &[
        "namespace",
        "type",
        "class",
        "enum",
        "interface",
        "struct",
        "typeParameter",
        "parameter",
        "variable",
        "property",
        "enumMember",
        "event",
        "function",
        "method",
        "macro",
        "keyword",
        "modifier",
        "comment",
        "string",
        "number",
        "regexp",
        "operator",
        "decorator",
    ],
    token_modifiers: &[
        "declaration",
        "definition",
        "readonly",
        "static",
        "deprecated",
        "abstract",
        "async",
        "modification",
        "documentation",
        "defaultLibrary",
        "global",
    ],
};

const DECLARATION: u32 = 1;
const DEFINITION: u32 = 1 << 1;
const READONLY: u32 = 1 << 2;
const STATIC: u32 = 1 << 3;
const ABSTRACT: u32 = 1 << 5;
const MODIFICATION: u32 = 1 << 7;
const DOCUMENTATION: u32 = 1 << 8;
const DEFAULT_LIBRARY: u32 = 1 << 9;
const GLOBAL: u32 = 1 << 10;

#[derive(Clone, Copy)]
enum BindingKind {
    Local,
    Parameter,
    Global,
    Library,
    Environment,
    SelfValue,
}

struct Binding {
    value: ValueId,
    kind: BindingKind,
    class: bool,
    attribute: u32,
}

#[derive(Clone, Copy)]
enum Role {
    Name {
        binding: usize,
        declaration: bool,
    },
    Field {
        value: ValueId,
        method: bool,
        declaration: bool,
        table_key: bool,
    },
}

struct Occurrence {
    range: ByteRange,
    role: Role,
}

struct Collector {
    values: Values,
    bindings: Vec<Binding>,
    visible: BTreeMap<String, Vec<usize>>,
    scopes: Vec<Vec<String>>,
    globals: BTreeMap<String, usize>,
    occurrences: Vec<Occurrence>,
    docs: docs::Docs,
    returns: Vec<ValueId>,
}

pub(super) struct Preparation<'source> {
    source: &'source str,
    version: LuaVersion,
    values: Values,
    library: BTreeMap<String, ValueId>,
    docs: docs::Collector,
    recovery: Recovery,
}

impl<'source> Preparation<'source> {
    pub fn new(source: &'source str, version: LuaVersion) -> Self {
        let mut values = Values::default();
        let library = builtins::collect(&mut values, version);
        Self {
            source,
            version,
            values,
            library,
            docs: docs::Collector::default(),
            recovery: Recovery::default(),
        }
    }

    pub fn resolve(mut self, root: &LuaSyntaxNode) -> Projection {
        let (docs, mut projection) = self.docs.finish(self.source, &mut self.values);
        let mut collector = Collector {
            values: self.values,
            bindings: Vec::new(),
            visible: BTreeMap::new(),
            scopes: vec![Vec::new()],
            globals: BTreeMap::new(),
            occurrences: Vec::new(),
            docs,
            returns: Vec::new(),
        };
        for (name, value) in self.library {
            let binding = collector.binding(value, BindingKind::Library, false, 0);
            collector.globals.insert(name, binding);
        }
        if !matches!(self.version, LuaVersion::Lua51 | LuaVersion::LuaJit) {
            let value = collector.values.table();
            collector.declare("_ENV".to_owned(), value, BindingKind::Environment, false, 0);
        }
        collector.walk(root);
        collector.recovered_operands(self.recovery.candidates);
        collector.resolve_into(&mut projection.tokens);
        Projection { docs: projection }
    }
}

impl crate::walk::Pass for Preparation<'_> {
    fn node(&mut self, node: &LuaSyntaxNode) {
        self.docs.node(node, self.source, &mut self.values);
        if node.kind() == N::Comment.into()
            && u32::from(node.text_range().start()) >= self.recovery.comment_end
        {
            self.recovery.comment_end = u32::from(node.text_range().end());
        }
    }

    fn prepare_token(&mut self, token: &LuaSyntaxToken) -> bool {
        // Only documentation needs original leaves after name resolution.
        if u32::from(token.text_range().start()) < self.recovery.comment_end {
            return true;
        }
        self.recovery.token(token);
        false
    }
}

pub(super) struct Projection {
    docs: docs::Projection,
}

impl Projection {
    pub fn token(&mut self, token: &LuaSyntaxToken) {
        self.docs.token(token);
    }

    pub fn finish(self) -> Vec<SemanticToken> {
        let mut tokens = self.docs.into_tokens();
        // Documentation and execution order differ; retain both streams before
        // the public core validates absolute source ranges.
        tokens.sort_by_key(|token| (token.range.start, token.range.end));
        tokens
    }
}

#[derive(Default)]
struct Recovery {
    previous: Option<T>,
    comment_end: u32,
    candidates: Vec<LuaSyntaxToken>,
}

impl Recovery {
    fn token(&mut self, token: &LuaSyntaxToken) {
        let kind = token.kind().to_token();
        if matches!(kind, T::TkWhitespace | T::TkEndOfLine) {
            return;
        }
        // LuaLS parseExpUnit falls through to parseName for these reserved
        // words when an operand is required. Retain real parser-token ranges.
        if matches!(
            kind,
            T::TkIf
                | T::TkWhile
                | T::TkReturn
                | T::TkLocal
                | T::TkFor
                | T::TkRepeat
                | T::TkDo
                | T::TkBreak
                | T::TkGoto
                | T::TkAnd
                | T::TkOr
        ) && self.previous.is_some_and(|previous| {
            matches!(
                previous,
                T::TkAssign
                    | T::TkPlus
                    | T::TkMinus
                    | T::TkMul
                    | T::TkDiv
                    | T::TkIDiv
                    | T::TkConcat
                    | T::TkEq
                    | T::TkNe
                    | T::TkGe
                    | T::TkLe
                    | T::TkGt
                    | T::TkLt
                    | T::TkMod
                    | T::TkPow
                    | T::TkBitAnd
                    | T::TkBitOr
                    | T::TkBitXor
                    | T::TkShl
                    | T::TkShr
            )
        }) {
            self.candidates.push(token.clone());
        }
        self.previous = Some(kind);
    }
}

impl Collector {
    fn binding(&mut self, value: ValueId, kind: BindingKind, class: bool, attribute: u32) -> usize {
        let id = self.bindings.len();
        self.bindings.push(Binding {
            value,
            kind,
            class,
            attribute,
        });
        id
    }

    fn declare(
        &mut self,
        name: String,
        value: ValueId,
        kind: BindingKind,
        class: bool,
        attribute: u32,
    ) -> usize {
        let id = self.binding(value, kind, class, attribute);
        self.visible.entry(name.clone()).or_default().push(id);
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(name);
        }
        id
    }

    fn lookup(&mut self, name: &str) -> usize {
        if let Some(id) = self.visible.get(name).and_then(|bindings| bindings.last()) {
            return *id;
        }
        if let Some(id) = self.globals.get(name) {
            return *id;
        }
        let value = self.values.table();
        let id = self.binding(value, BindingKind::Global, false, 0);
        self.globals.insert(name.to_owned(), id);
        id
    }

    fn push_scope(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn pop_scope(&mut self) {
        if let Some(names) = self.scopes.pop() {
            for name in names {
                if let Some(bindings) = self.visible.get_mut(&name) {
                    bindings.pop();
                }
            }
        }
    }

    fn name(&mut self, token: &LuaNameToken, declaration: bool) -> ValueId {
        let binding = self.lookup(token.get_text());
        self.mark(
            token,
            Role::Name {
                binding,
                declaration,
            },
        );
        self.bindings[binding].value
    }

    fn mark(&mut self, token: &impl LuaAstToken, role: Role) {
        let range = token.get_range();
        if !range.is_empty() {
            self.occurrences.push(Occurrence {
                range: (u32::from(range.start())..u32::from(range.end())).into(),
                role,
            });
        }
    }

    fn walk(&mut self, node: &LuaSyntaxNode) {
        match node.kind().into() {
            N::Comment | N::LabelStat | N::GotoStat => return,
            N::LocalStat => {
                if let Some(statement) = LuaLocalStat::cast(node.clone()) {
                    self.local(&statement);
                }
                return;
            }
            N::LocalFuncStat => {
                if let Some(statement) = LuaLocalFuncStat::cast(node.clone()) {
                    let value = self.values.unknown();
                    if let Some(local) = statement.get_local_name()
                        && let Some(name) = local.get_name_token()
                    {
                        let id = self.declare(
                            name.get_text().to_owned(),
                            value,
                            BindingKind::Local,
                            false,
                            0,
                        );
                        self.mark(
                            &name,
                            Role::Name {
                                binding: id,
                                declaration: true,
                            },
                        );
                    }
                    if let Some(closure) = statement.get_closure() {
                        let function =
                            self.closure(&closure, None, u32::from(node.text_range().start()));
                        self.values.copy(function, value);
                    }
                }
                return;
            }
            N::FuncStat => {
                if let Some(statement) = LuaFuncStat::cast(node.clone()) {
                    self.function(&statement);
                }
                return;
            }
            N::AssignStat => {
                if let Some(statement) = LuaAssignStat::cast(node.clone()) {
                    let (targets, expressions) = statement.get_var_and_expr_list();
                    let values: Vec<_> = expressions.iter().map(|expr| self.expr(expr)).collect();
                    for (index, target) in targets.into_iter().enumerate() {
                        let value = values
                            .get(index)
                            .copied()
                            .unwrap_or_else(|| self.values.unknown());
                        match target.to_expr() {
                            LuaExpr::NameExpr(name) => {
                                if let Some(name) = name.get_name_token() {
                                    let target = self.name(&name, false);
                                    if self.docs.meta {
                                        let binding = self.lookup(name.get_text());
                                        if matches!(
                                            self.bindings[binding].kind,
                                            BindingKind::Global
                                        ) {
                                            self.bindings[binding].kind = BindingKind::Library;
                                        }
                                    }
                                    self.values.copy(value, target);
                                }
                            }
                            LuaExpr::IndexExpr(index) => {
                                self.index(&index, Some(value), false);
                            }
                            _ => {}
                        }
                    }
                }
                return;
            }
            N::ForStat => {
                if let Some(statement) = LuaForStat::cast(node.clone()) {
                    for expr in statement.get_iter_expr() {
                        self.expr(&expr);
                    }
                    self.push_scope();
                    if let Some(name) = statement.get_var_name() {
                        self.declaration(&name, None, BindingKind::Local, false, 0);
                    }
                    if let Some(block) = statement.get_block() {
                        self.walk(block.syntax());
                    }
                    self.pop_scope();
                }
                return;
            }
            N::ForRangeStat => {
                if let Some(statement) = LuaForRangeStat::cast(node.clone()) {
                    self.for_range(&statement);
                }
                return;
            }
            N::RepeatStat => {
                if let Some(statement) = LuaRepeatStat::cast(node.clone()) {
                    self.push_scope();
                    if let Some(block) = statement.get_block() {
                        for stat in block.get_stats() {
                            self.walk(stat.syntax());
                        }
                    }
                    if let Some(condition) = statement.get_condition_expr() {
                        self.expr(&condition);
                    }
                    self.pop_scope();
                }
                return;
            }
            N::ReturnStat => {
                for (index, expr) in node.children().filter_map(LuaExpr::cast).enumerate() {
                    let value = self.expr(&expr);
                    if index == 0
                        && let Some(&target) = self.returns.last()
                    {
                        self.values.copy(value, target);
                    }
                }
                return;
            }
            N::Block => {
                self.push_scope();
                for child in node.children() {
                    self.walk(&child);
                }
                self.pop_scope();
                return;
            }
            _ => {}
        }
        if let Some(expr) = LuaExpr::cast(node.clone()) {
            self.expr(&expr);
        } else {
            for child in node.children() {
                self.walk(&child);
            }
        }
    }

    fn declaration(
        &mut self,
        name: &LuaNameToken,
        source: Option<ValueId>,
        kind: BindingKind,
        class: bool,
        attribute: u32,
    ) -> ValueId {
        let value = if source.is_some() {
            self.values.unknown()
        } else {
            self.values.table()
        };
        if let Some(source) = source {
            self.values.copy(source, value);
        }
        let kind = match name.get_text() {
            "self" => BindingKind::SelfValue,
            "_ENV" => BindingKind::Environment,
            _ => kind,
        };
        let binding = self.declare(name.get_text().to_owned(), value, kind, class, attribute);
        self.mark(
            name,
            Role::Name {
                binding,
                declaration: true,
            },
        );
        value
    }

    fn local(&mut self, statement: &LuaLocalStat) {
        let position = u32::from(statement.get_range().start());
        let values: Vec<_> = statement
            .get_value_exprs()
            .map(|expr| self.expr(&expr))
            .collect();
        for (index, local) in statement.get_local_name_list().enumerate() {
            let Some(name) = local.get_name_token() else {
                continue;
            };
            let attribute = local.get_attrib().map_or(0, |attr| {
                if attr.is_const() {
                    READONLY
                } else if attr.is_close() {
                    ABSTRACT
                } else {
                    0
                }
            });
            let (class, annotation) = self
                .docs
                .owners
                .get(&position)
                .map_or((None, None), |info| {
                    (info.class, info.types.get(index).copied())
                });
            let value = self.declaration(
                &name,
                values.get(index).copied(),
                BindingKind::Local,
                class.is_some(),
                attribute,
            );
            if let Some(class) = class {
                self.values.copy(class, value);
            }
            if let Some(annotation) = annotation {
                self.values.copy(annotation, value);
            }
        }
    }

    fn function(&mut self, statement: &LuaFuncStat) {
        let Some(target) = statement.get_func_name() else {
            return;
        };
        let mut receiver = None;
        let value = match target.to_expr() {
            LuaExpr::NameExpr(name) => name.get_name_token().map(|name| self.name(&name, false)),
            LuaExpr::IndexExpr(index) => {
                let colon = index
                    .get_index_token()
                    .is_some_and(|token| token.get_text() == ":");
                let base = index.get_prefix_expr().map(|expr| self.expr(&expr));
                receiver = if colon { base } else { None };
                base.map(|base| {
                    let assigned = self.values.unknown();
                    self.index_at(&index, base, Some(assigned), true);
                    assigned
                })
            }
            _ => None,
        };
        if let Some(closure) = statement.get_closure() {
            let function =
                self.closure(&closure, receiver, u32::from(statement.get_range().start()));
            if let Some(value) = value {
                self.values.copy(function, value);
            }
        }
    }

    fn closure(
        &mut self,
        closure: &LuaClosureExpr,
        receiver: Option<ValueId>,
        owner: u32,
    ) -> ValueId {
        let returns = self.values.unknown();
        let function = self.values.function(returns);
        let annotation = self.docs.owners.get(&owner).and_then(|info| info.returns);
        if let Some(annotation) = annotation {
            self.values.copy(annotation, returns);
        }
        self.returns.push(returns);
        self.push_scope();
        if let Some(receiver) = receiver {
            self.declare(
                "self".to_owned(),
                receiver,
                BindingKind::SelfValue,
                false,
                0,
            );
        }
        if let Some(parameters) = closure.get_params_list() {
            for parameter in parameters.get_params() {
                if let Some(name) = parameter.get_name_token() {
                    let annotation = self
                        .docs
                        .owners
                        .get(&owner)
                        .and_then(|info| info.params.get(name.get_text()))
                        .copied();
                    self.declaration(&name, annotation, BindingKind::Parameter, false, 0);
                }
            }
        }
        if let Some(block) = closure.get_block() {
            self.walk(block.syntax());
        }
        self.pop_scope();
        self.returns.pop();
        function
    }

    fn for_range(&mut self, statement: &LuaForRangeStat) {
        let mut item = None;
        for expr in statement.get_expr_list() {
            self.expr(&expr);
            if let LuaExpr::CallExpr(call) = &expr
                && let Some(LuaExpr::NameExpr(name)) = call.get_prefix_expr()
                && name
                    .get_name_token()
                    .is_some_and(|name| matches!(name.get_text(), "pairs" | "ipairs" | "next"))
                && let Some(arg) = call.get_args_list().and_then(|args| args.get_args().next())
            {
                // Its expression was already visited as part of the call.
                // Use the retained value instead of revisiting occurrences.
                item = self
                    .expression_value(&arg)
                    .map(|table| self.values.read_items(table));
            }
        }
        self.push_scope();
        for (index, name) in statement.get_var_name_list().enumerate() {
            self.declaration(
                &name,
                if index == 1 { item } else { None },
                BindingKind::Local,
                false,
                0,
            );
        }
        if let Some(block) = statement.get_block() {
            self.walk(block.syntax());
        }
        self.pop_scope();
    }

    fn expression_value(&mut self, expr: &LuaExpr) -> Option<ValueId> {
        match expr {
            LuaExpr::NameExpr(name) => name.get_name_token().map(|name| {
                let binding = self.lookup(name.get_text());
                self.bindings[binding].value
            }),
            LuaExpr::IndexExpr(index) => {
                let base = self.expression_value(&index.get_prefix_expr()?)?;
                let key = field_key(&index.get_index_key()?)?;
                Some(self.values.read(base, key))
            }
            _ => None,
        }
    }

    fn expr(&mut self, expr: &LuaExpr) -> ValueId {
        match expr {
            LuaExpr::NameExpr(name) => name
                .get_name_token()
                .map(|name| self.name(&name, false))
                .unwrap_or_else(|| self.values.unknown()),
            LuaExpr::IndexExpr(index) => self.index(index, None, false),
            LuaExpr::ClosureExpr(closure) => {
                self.closure(closure, None, u32::from(closure.get_range().start()))
            }
            LuaExpr::TableExpr(table) => {
                let value = self.values.table();
                let mut array_index = 0;
                for field in table.get_fields() {
                    if !field.is_assign_field() {
                        array_index += 1;
                    }
                    let key = if field.is_assign_field() {
                        field.get_field_key()
                    } else {
                        Some(LuaIndexKey::Idx(array_index))
                    };
                    if let Some(LuaIndexKey::Expr(expr)) = &key {
                        self.expr(expr);
                    }
                    let member = field
                        .get_value_expr()
                        .map(|expr| self.expr(&expr))
                        .unwrap_or_else(|| self.values.unknown());
                    if let Some(key) = key {
                        if let LuaIndexKey::Name(name) = &key {
                            self.mark(
                                name,
                                Role::Field {
                                    value: member,
                                    method: false,
                                    declaration: false,
                                    table_key: true,
                                },
                            );
                        }
                        if let Some(key) = field_key(&key) {
                            self.values.write(value, key, member);
                        } else {
                            self.values.write_items(value, member);
                        }
                    }
                }
                value
            }
            LuaExpr::CallExpr(call) => {
                let base = call
                    .get_prefix_expr()
                    .map(|expr| self.expr(&expr))
                    .unwrap_or_else(|| self.values.unknown());
                let mut first_argument = None;
                if let Some(arguments) = call.get_args_list() {
                    for argument in arguments.get_args() {
                        let value = self.expr(&argument);
                        first_argument.get_or_insert(value);
                    }
                }
                if call.is_colon_call()
                    && let Some(token) = call.get_colon_token()
                {
                    let range = token.get_range();
                    // LuaLS represents the implicit self argument at the colon.
                    // Preserve that real token, even though syntax also covers it.
                    let unknown = self.values.unknown();
                    let binding = self.binding(unknown, BindingKind::SelfValue, false, 0);
                    self.occurrences.push(Occurrence {
                        range: (u32::from(range.start())..u32::from(range.end())).into(),
                        role: Role::Name {
                            binding,
                            declaration: false,
                        },
                    });
                }
                if (call.is_setmetatable() || call.is_assert())
                    && let Some(first) = first_argument
                {
                    first
                } else {
                    self.values.call(base)
                }
            }
            LuaExpr::ParenExpr(paren) => paren
                .get_expr()
                .map(|expr| self.expr(&expr))
                .unwrap_or_else(|| self.values.unknown()),
            LuaExpr::BinaryExpr(binary) => {
                let value = self.values.unknown();
                if let Some((left, right)) = binary.get_exprs() {
                    let left = self.expr(&left);
                    let right = self.expr(&right);
                    let logical = binary
                        .get_op_token()
                        .is_some_and(|op| matches!(op.get_text(), "and" | "or"));
                    if logical {
                        self.values.copy(left, value);
                        self.values.copy(right, value);
                    }
                }
                value
            }
            _ => {
                for child in expr.syntax().children().filter_map(LuaExpr::cast) {
                    self.expr(&child);
                }
                self.values.unknown()
            }
        }
    }

    fn index(
        &mut self,
        index: &LuaIndexExpr,
        assignment: Option<ValueId>,
        definition: bool,
    ) -> ValueId {
        let base = index
            .get_prefix_expr()
            .map(|expr| self.expr(&expr))
            .unwrap_or_else(|| self.values.unknown());
        self.index_at(index, base, assignment, definition)
    }

    fn index_at(
        &mut self,
        index: &LuaIndexExpr,
        base: ValueId,
        assignment: Option<ValueId>,
        definition: bool,
    ) -> ValueId {
        let Some(key) = index.get_index_key() else {
            return self.values.unknown();
        };
        if let LuaIndexKey::Expr(expr) = &key {
            self.expr(expr);
        }
        let value = if let Some(field) = field_key(&key) {
            if let Some(assignment) = assignment {
                self.values.write(base, field.clone(), assignment);
            }
            self.values.read(base, field)
        } else {
            if let Some(assignment) = assignment {
                self.values.write_items(base, assignment);
            }
            self.values.unknown()
        };
        let colon = index
            .get_index_token()
            .is_some_and(|token| token.get_text() == ":");
        let called = index.syntax().parent().is_some_and(|parent| {
            emmylua_parser::LuaCallExpr::cast(parent)
                .and_then(|call| call.get_prefix_expr())
                .is_some_and(|prefix| prefix.syntax() == index.syntax())
        });
        if let LuaIndexKey::Name(name) = key {
            self.mark(
                &name,
                Role::Field {
                    value,
                    method: colon || called || definition,
                    declaration: colon && definition,
                    table_key: false,
                },
            );
        }
        value
    }

    fn recovered_operands(&mut self, candidates: Vec<LuaSyntaxToken>) {
        if candidates.is_empty() {
            return;
        }
        let known: BTreeSet<_> = self
            .occurrences
            .iter()
            .map(|occurrence| occurrence.range.start)
            .collect();
        for token in candidates {
            let range = token.text_range();
            let start = u32::from(range.start());
            if !known.contains(&start) {
                let binding = self.lookup(token.text());
                self.occurrences.push(Occurrence {
                    range: ByteRange {
                        start,
                        end: u32::from(range.end()),
                    },
                    role: Role::Name {
                        binding,
                        declaration: false,
                    },
                });
            }
        }
    }

    fn resolve_into(self, tokens: &mut Vec<SemanticToken>) {
        let Self {
            mut values,
            bindings,
            visible,
            scopes,
            globals,
            occurrences,
            docs,
            returns,
        } = self;
        drop((visible, scopes, globals, docs, returns));
        values.solve();
        tokens.reserve(occurrences.len());
        for occurrence in occurrences {
            let (kind, modifiers) = classify(&values, &bindings, occurrence.role);
            tokens.push(SemanticToken {
                range: occurrence.range,
                kind: TokenTypeId(kind),
                modifiers,
            });
        }
    }
}

fn classify(values: &Values, bindings: &[Binding], role: Role) -> (u32, u32) {
    match role {
        Role::Field {
            value,
            method,
            declaration,
            table_key,
        } => (
            if !table_key && (method || values.is_function(value)) {
                13
            } else {
                9
            },
            if declaration { DECLARATION } else { 0 },
        ),
        Role::Name {
            binding,
            declaration,
        } => {
            let binding = &bindings[binding];
            let function = values.is_function(binding.value);
            match binding.kind {
                BindingKind::Global | BindingKind::Library => (
                    if function { 12 } else { 8 },
                    if matches!(binding.kind, BindingKind::Library) {
                        DEFAULT_LIBRARY
                    } else {
                        GLOBAL
                    },
                ),
                _ if function => (12, if declaration { DECLARATION } else { 0 }),
                BindingKind::Environment => (8, READONLY),
                BindingKind::SelfValue => (8, DEFINITION),
                BindingKind::Parameter => (7, if declaration { DECLARATION } else { 0 }),
                _ if binding.class => (2, 0),
                _ if binding.attribute != 0 => (8, binding.attribute),
                _ => (8, if declaration { DECLARATION } else { 0 }),
            }
        }
    }
}
