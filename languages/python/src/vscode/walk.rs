//! Walk recovering AST structure and register its enclosing syntax contexts.

use super::{Projection, lexical, scopes, strings};
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::source_order::{self as visitor, SourceOrderVisitor};
use ruff_python_ast::{
    Decorator, Expr, FString, InterpolatedStringElement, Pattern, PatternKeyword, Stmt, TString,
};
use ruff_text_size::{Ranged, TextRange, TextSize};

impl<'a> SourceOrderVisitor<'a> for Projection<'_> {
    fn visit_stmt(&mut self, stmt: &'a Stmt) {
        match stmt {
            Stmt::Expr(statement) => {
                if let Expr::StringLiteral(string) = statement.value.as_ref() {
                    for part in string.value.iter() {
                        self.docstrings.insert(part.range());
                    }
                }
            }
            Stmt::FunctionDef(function) => {
                for decorator in &function.decorator_list {
                    self.visit_decorator(decorator);
                }
                let end = function.body.first().map_or(function.end(), Ranged::start);
                if let Some(colon) = self.header_colon(function.parameters.end(), end) {
                    let start = self.declaration_start(function.name.start(), function.is_async);
                    self.layer(
                        TextRange::new(start, colon.end()),
                        scopes!("meta.function.python"),
                    );
                    self.leaf(
                        colon.range(),
                        scopes!("punctuation.section.function.begin.python"),
                    );
                }
                self.leaf(
                    function.name.range(),
                    lexical::callable(
                        function.name.as_str(),
                        false,
                        scopes!("entity.name.function.python"),
                    ),
                );
                if let Some(first) = self
                    .index
                    .after(self.declaration_start(function.name.start(), function.is_async))
                    && first.kind() == TokenKind::Async
                {
                    self.leaf(first.range(), scopes!("storage.type.function.async.python"));
                }
                if let Some(parameters) = &function.type_params {
                    self.visit_type_params(parameters);
                }
                self.parameters(&function.parameters, false);
                self.visit_parameters(&function.parameters);
                if let Some(returns) = &function.returns
                    && let Some(arrow) = self.index.before(returns.start())
                {
                    self.leaf(
                        arrow.range(),
                        scopes!("punctuation.separator.annotation.result.python"),
                    );
                }
                if let Some(returns) = &function.returns {
                    self.visit_annotation(returns);
                }
                self.visit_body(&function.body);
                return;
            }
            Stmt::ClassDef(class) => {
                for decorator in &class.decorator_list {
                    self.visit_decorator(decorator);
                }
                let after = class
                    .arguments
                    .as_ref()
                    .map_or(class.name.end(), |arguments| arguments.end());
                let end = class.body.first().map_or(class.end(), Ranged::start);
                if let Some(colon) = self.header_colon(after, end) {
                    self.layer(
                        TextRange::new(
                            self.declaration_start(class.name.start(), false),
                            colon.end(),
                        ),
                        scopes!("meta.class.python"),
                    );
                    self.leaf(
                        colon.range(),
                        scopes!("punctuation.section.class.begin.python"),
                    );
                }
                self.leaf(
                    class.name.range(),
                    lexical::callable(
                        class.name.as_str(),
                        false,
                        scopes!("entity.name.type.class.python"),
                    ),
                );
                if let Some(parameters) = &class.type_params {
                    self.visit_type_params(parameters);
                }
                if let Some(arguments) = &class.arguments {
                    self.arguments(arguments.range(), true);
                    let previous = self.inheritance;
                    self.inheritance = true;
                    for keyword in &arguments.keywords {
                        if let Some(name) = &keyword.arg {
                            self.leaf(
                                name.range(),
                                if name.as_str() == "metaclass" {
                                    scopes!("support.type.metaclass.python")
                                } else {
                                    scopes!(
                                        "entity.other.inherited-class.python",
                                        "variable.parameter.class.python"
                                    )
                                },
                            );
                        }
                    }
                    self.visit_arguments(arguments);
                    self.inheritance = previous;
                }
                self.visit_body(&class.body);
                return;
            }
            Stmt::ImportFrom(import) => {
                if let Some(first) = self.index.after(import.start()) {
                    self.leaf(first.range(), scopes!("keyword.control.import.python"));
                }
                let tokens = self.index.within(import.range()).to_vec();
                for token in tokens {
                    if token.kind() == TokenKind::As {
                        self.leaf(token.range(), scopes!("keyword.control.import.python"));
                    }
                }
            }
            Stmt::Import(import) => {
                let tokens = self.index.within(import.range()).to_vec();
                for token in tokens {
                    if token.kind() == TokenKind::As {
                        self.leaf(token.range(), scopes!("keyword.control.import.python"));
                    }
                }
                for alias in &import.names {
                    self.import_members(alias.name.range());
                }
            }
            _ => {}
        }
        visitor::walk_stmt(self, stmt);
    }

    fn visit_decorator(&mut self, decorator: &'a Decorator) {
        let span = decorator.range();
        let end = self.source.as_bytes()[u32::from(span.end()) as usize..]
            .iter()
            .position(|byte| matches!(byte, b'\r' | b'\n' | b'#'))
            .map_or(self.source.len(), |offset| {
                u32::from(span.end()) as usize + offset
            });
        self.layer(
            TextRange::new(self.prefix(span.start()), TextSize::new(end as u32)),
            scopes!("meta.function.decorator.python"),
        );
        self.leaf(
            TextRange::new(span.start(), span.start() + TextSize::new(1)),
            scopes!(
                "entity.name.function.decorator.python",
                "punctuation.definition.decorator.python"
            ),
        );
        let target = match &decorator.expression {
            Expr::Call(call) => {
                self.arguments(call.arguments.range(), false);
                call.func.as_ref()
            }
            expr => expr,
        };
        for token in self.index.top_level(target.range()) {
            let scopes = match token.kind() {
                TokenKind::Identifier => lexical::callable(
                    self.text(token.range()),
                    false,
                    scopes!("entity.name.function.decorator.python"),
                ),
                TokenKind::Dot => scopes!(
                    "entity.name.function.decorator.python",
                    "punctuation.separator.period.python"
                ),
                _ => continue,
            };
            self.leaves.entry(token.range()).or_insert(scopes);
        }
        if let Expr::Call(call) = &decorator.expression {
            self.call_arguments(call);
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Call(call) if matches!(call.func.as_ref(), Expr::Call(_)) => {
                self.call_chain(call);
                return;
            }
            Expr::Call(call) => {
                self.call(call);
                return;
            }
            Expr::Attribute(attr) => {
                self.attribute(attr, attr.end());
                return;
            }
            Expr::Name(name) if self.inheritance => self.leaf(
                name.range(),
                lexical::callable(
                    name.id.as_str(),
                    false,
                    scopes!("entity.other.inherited-class.python"),
                ),
            ),
            Expr::Subscript(subscript) => {
                let name = match subscript.value.as_ref() {
                    Expr::Name(name) => Some((name.range(), name.id.as_str(), false)),
                    Expr::Attribute(attr) => {
                        self.attribute(attr, subscript.end());
                        Some((attr.attr.range(), attr.attr.as_str(), true))
                    }
                    _ => {
                        self.visit_expr(&subscript.value);
                        None
                    }
                };
                if let Some((name, text, member)) = name {
                    self.layer(
                        TextRange::new(name.start(), subscript.end()),
                        scopes!("meta.item-access.python"),
                    );
                    let special = if member {
                        lexical::member(text)
                    } else {
                        lexical::identifier(text)
                    };
                    self.leaves.insert(
                        name,
                        if special.is_empty()
                            || special == scopes!("support.type.python")
                            || special == scopes!("meta.attribute.python")
                        {
                            scopes!("meta.indexed-name.python")
                        } else {
                            special
                        },
                    );
                    // The receiver can be parenthesized, as in (obj.attr)[key].
                    let suffix = TextRange::new(name.end().min(subscript.end()), subscript.end());
                    let open = self
                        .index
                        .top_level(suffix)
                        .find(|token| token.kind() == TokenKind::Lsqb);
                    if let Some(open) = open {
                        self.leaf(
                            open.range(),
                            scopes!("punctuation.definition.arguments.begin.python"),
                        );
                        let brackets = TextRange::new(open.start(), subscript.end());
                        let close = self.index.closing(brackets, TokenKind::Rsqb);
                        let end = close.map_or(subscript.end(), |token| token.start());
                        self.layer(
                            TextRange::new(open.end().min(end), end),
                            scopes!("meta.item-access.arguments.python"),
                        );
                        if let Some(close) = close {
                            self.leaf(
                                close.range(),
                                scopes!("punctuation.definition.arguments.end.python"),
                            );
                        }
                    }
                }
                self.visit_expr(&subscript.slice);
                return;
            }
            Expr::Slice(slice) => {
                for token in self.index.top_level(slice.range()) {
                    if token.kind() == TokenKind::Colon {
                        self.leaves
                            .entry(token.range())
                            .or_insert(scopes!("punctuation.separator.slice.python"));
                    }
                }
            }
            Expr::Lambda(lambda) => {
                // Defaults can themselves contain lambdas, even when the
                // outer header is incomplete.
                let after = lambda
                    .parameters
                    .as_deref()
                    .map_or(lambda.start(), Ranged::end);
                if let Some(colon) = self.header_colon(after, lambda.body.start()) {
                    self.layer(
                        TextRange::new(lambda.start(), colon.end()),
                        scopes!("meta.lambda-function.python"),
                    );
                    if let Some(keyword) = self.index.after(lambda.start()) {
                        self.leaf(
                            keyword.range(),
                            scopes!("storage.type.function.lambda.python"),
                        );
                        self.layer(
                            TextRange::new(keyword.end(), colon.start()),
                            scopes!("meta.function.lambda.parameters.python"),
                        );
                    }
                    self.leaf(
                        colon.range(),
                        scopes!("punctuation.section.function.lambda.begin.python"),
                    );
                }
                if let Some(parameters) = &lambda.parameters {
                    self.parameters(parameters, true);
                }
            }
            Expr::Dict(dict) => self.dict_colons(dict.range()),
            Expr::DictComp(dict) => self.dict_colons(dict.range()),
            _ => {}
        }
        visitor::walk_expr(self, expr);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        match pattern {
            Pattern::MatchMapping(mapping) => self.dict_colons(mapping.range()),
            Pattern::MatchClass(class) => {
                self.call_target(&class.cls, class.end());
                self.arguments(class.arguments.range(), false);
                self.visit_pattern_arguments(&class.arguments);
                return;
            }
            _ => {}
        }
        visitor::walk_pattern(self, pattern);
    }

    fn visit_pattern_keyword(&mut self, keyword: &'a PatternKeyword) {
        self.leaf(
            keyword.attr.range(),
            scopes!("variable.parameter.function-call.python"),
        );
        visitor::walk_pattern_keyword(self, keyword);
    }

    fn visit_f_string(&mut self, string: &'a FString) {
        let closing = self.fstring(string.range());
        let previous = self.fstring_context;
        self.fstring_context = Some(strings::flags(self.text(string.range())));
        visitor::walk_f_string(self, string);
        self.fstring_context = previous;
        if let Some((range, scopes)) = closing {
            self.layer(range, scopes);
        }
    }

    fn visit_t_string(&mut self, string: &'a TString) {
        // The bundled grammar predates template strings and sees a name followed
        // by an ordinary quoted literal. The semantic visitor retains its role.
        let span = string.range();
        let Some(prefix) = self.text(span).find(['\'', '"']) else {
            return;
        };
        self.string(
            TextRange::new(span.start() + TextSize::new(prefix as u32), span.end()),
            false,
        );
        let tokens = self.index.within(span).to_vec();
        for token in tokens {
            self.leaves.insert(token.range(), scopes!());
        }
    }

    fn visit_interpolated_string_element(&mut self, element: &'a InterpolatedStringElement) {
        match element {
            InterpolatedStringElement::Interpolation(interpolation) => {
                self.visit_expr(&interpolation.expression);
                self.interpolation(interpolation);
                if let Some(spec) = &interpolation.format_spec
                    && spec.elements.iter().any(|element| {
                        matches!(element, InterpolatedStringElement::Interpolation(_))
                    })
                {
                    self.format_depth += 1;
                    for element in &spec.elements {
                        self.visit_interpolated_string_element(element);
                    }
                    self.format_depth -= 1;
                }
            }
            InterpolatedStringElement::Literal(literal) => {
                if self.format_depth == 0 {
                    self.fstring_literal(literal.range());
                } else {
                    self.format_literal(literal.range());
                }
            }
        }
    }
}
