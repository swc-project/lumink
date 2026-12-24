use std::{cmp::Reverse, collections::HashMap};

use crate::collect::{SyntaxCollector, TokenCursor, TokenProjection};
use crate::token_index::{TokenFacts, TokenIndex, lexical_roles};
use crate::walk::Pass;

use lumink_core::{Capture, CaptureId};
use swc_next_ecma_ast::{
    AssignmentOperator, AssignmentTargetData, Ast, BindingPatternData, CallExpression, Expr,
    ExprData, FormalParameterPatternData, GetSpan, ImportDeclaration,
    ImportDeclarationSpecifierData, ImportOrExportKind, Lang, MethodDefinitionKind, NodeKindData,
    PropertyKey, SimpleAssignmentTargetData, Span, SubRange, TsImportTypeQualifierData,
    TsLiteralData, TsMappedTypeModifier, TsModuleReferenceData, TsQualifiedName,
    TsQualifiedNameLeftData, TsType, TsTypeData, TsTypeName, TsTypeNameData,
    TsTypeQueryExprNameData,
};
use swc_next_ecma_parser::{Token, TokenTag};

vocabulary!(CaptureKind, pub(super) CAPTURE_NAMES, {
    Comment => "comment",
    String => "string",
    Regex => "string.regex",
    Number => "number",
    Boolean => "boolean",
    BuiltinConstant => "constant.builtin",
    BuiltinType => "type.builtin",
    SpecialVariable => "variable.special",
    Keyword => "keyword",
    Declaration => "keyword.declaration",
    Import => "keyword.import",
    Control => "keyword.control",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    SpecialPunctuation => "punctuation.special",
    Function => "function",
    MethodCall => "function.method",
    Escape => "string.escape",
    Constructor => "constructor",
    RegexFlags => "keyword.operator.regex",
    Property => "property",
    Type => "type",
    Variable => "variable",
    Class => "type.class",
    Label => "label",
    JsxComponent => "tag.component.jsx",
    JsxTag => "tag.jsx",
    JsxAttribute => "attribute.jsx",
    JsxText => "text.jsx",
    JsxBracket => "punctuation.bracket.jsx",
    JsxDelimiter => "punctuation.delimiter.jsx",
    StringSpecial => "string.special",
    Parameter => "variable.parameter",
    Constant => "constant",
    Embedded => "embedded",
});

// A general capture can still supply the color when a theme omits the
// more specific role. Keep both in query order on the same token.
#[derive(Clone, Copy)]
enum Role {
    Ignore,
    Token(CaptureKind),
    Identifier(CaptureKind),
    Shorthand { parameter: bool },
    Class { declaration: bool },
    TypeAnnotation(u32),
    Constructor,
    MethodCall,
    DefaultCase,
    TypeBracket,
    Punctuation(CaptureKind),
    BuiltinType,
    Regex,
    Template,
}

impl<'a, 'ast> Collector<'a, 'ast> {
    pub(super) fn new(ast: &'a Ast<'ast>, tokens: &'a [Token]) -> Self {
        use TokenTag as T;

        let punctuation = TokenIndex::with_recovery_filter(
            tokens,
            |tag| matches!(tag, T::BitwiseOr | T::BitwiseAnd | T::Colon),
            |tag| {
                matches!(
                    tag,
                    T::Question | T::Colon | T::RightBracket | T::GreaterThan | T::Plus | T::Minus
                )
            },
        );
        Self {
            ast,
            overrides: punctuation.facts(),
            punctuation,
            regex_flags: HashMap::new(),
            contextual: Vec::new(),
        }
    }

    fn jsx_tag(&mut self, span: Span, name: Span, closing: bool) {
        if closing {
            self.jsx_pair(span.start);
        }
        push(
            &mut self.contextual,
            Span::new(span.start, span.start + if closing { 2 } else { 1 }),
            CaptureKind::JsxBracket,
        );
        let source = self.ast.source();
        let text = &source[name.start as usize..name.end as usize];
        if text.contains(':') {
            push(&mut self.contextual, name, CaptureKind::JsxTag);
            return;
        }
        let tag =
            text.as_bytes().first().is_some_and(u8::is_ascii_lowercase) && !text.contains('.');
        crate::jsx::names(source, name, |part, _| {
            let base = if part.start == name.start {
                CaptureKind::Variable
            } else {
                CaptureKind::Property
            };
            push(&mut self.contextual, part, base);
            if part.start == name.start && is_constant(source, part) {
                push(&mut self.contextual, part, CaptureKind::Constant);
            }
            push(&mut self.contextual, part, CaptureKind::Type);
            push(&mut self.contextual, part, CaptureKind::JsxComponent);
        });
        if tag {
            push(&mut self.contextual, name, CaptureKind::JsxTag);
        }
    }
}

impl<'a, 'ast> SyntaxCollector for Collector<'a, 'ast> {
    type Projection = Projection<'a, 'ast>;

    fn into_projection(self) -> Self::Projection {
        let overrides = self.overrides.finish();
        let captures =
            Vec::with_capacity(overrides.len() + self.contextual.len() + self.ast.comments().len());
        Projection {
            ast: self.ast,
            overrides,
            regex_flags: self.regex_flags,
            captures,
            contextual: self.contextual,
            next_context: 0,
            templates: Vec::new(),
        }
    }
}

pub(super) struct Projection<'a, 'ast> {
    ast: &'a Ast<'ast>,
    overrides: Vec<Option<Role>>,
    regex_flags: HashMap<Span, u32>,
    captures: Vec<Capture>,
    contextual: Vec<Capture>,
    next_context: usize,
    templates: Vec<Template>,
}

struct Template {
    string: usize,
    substitution: usize,
}

fn is_builtin_receiver(name: &str) -> bool {
    name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && matches!(
            name,
            "Promise"
                | "Array"
                | "Object"
                | "Map"
                | "Set"
                | "WeakMap"
                | "WeakSet"
                | "Date"
                | "Error"
                | "TypeError"
                | "RangeError"
                | "SyntaxError"
                | "ReferenceError"
                | "EvalError"
                | "URIError"
                | "RegExp"
                | "Function"
                | "Number"
                | "String"
                | "Boolean"
                | "Symbol"
                | "BigInt"
                | "Proxy"
                | "ArrayBuffer"
                | "DataView"
        )
}

fn is_constant(source: &str, span: Span) -> bool {
    let name = &source.as_bytes()[span.start as usize..span.end as usize];
    matches!(name, [b'A'..=b'Z' | b'_', rest @ ..]
        if rest.iter().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_'))
}

impl Projection<'_, '_> {
    #[inline]
    fn emit(&mut self, span: Span, kind: CaptureKind) {
        self.emit_group(span, [kind]);
    }

    #[inline]
    fn emit_group<const N: usize>(&mut self, span: Span, kinds: [CaptureKind; N]) {
        if span.start >= span.end {
            return;
        }
        // All layers at the same range precede contextual captures there.
        if let Some(capture) = self.contextual.get(self.next_context)
            && capture.range.start <= span.start
        {
            self.merge_context(span);
        }
        for kind in kinds {
            self.captures.push(Capture {
                range: (span.start..span.end).into(),
                kind: CaptureId(kind as u32),
            });
        }
    }

    #[inline(never)]
    fn merge_context(&mut self, span: Span) {
        while let Some(&capture) = self.contextual.get(self.next_context)
            && (capture.range.start, Reverse(capture.range.end)) < (span.start, Reverse(span.end))
        {
            self.next_context += 1;
            self.captures.push(capture);
        }
    }

    fn identifier(&mut self, span: Span, kind: CaptureKind) {
        use CaptureKind as C;
        let constant = is_constant(self.ast.source(), span);
        match (kind, constant) {
            (C::Variable, false) => self.emit(span, C::Variable),
            (C::Variable, true) => self.emit_group(span, [C::Variable, C::Constant]),
            (_, false) => self.emit_group(span, [C::Variable, kind]),
            // The TypeScript query matches constants after imports and
            // heritage clauses but before function and parameter roles.
            (_, true) if self.ast.lang() == Lang::Ts && !matches!(kind, C::Type) => {
                self.emit_group(span, [C::Variable, C::Constant, kind]);
            }
            (_, true) => self.emit_group(span, [C::Variable, kind, C::Constant]),
        }
    }

    fn shorthand(&mut self, span: Span, parameter: bool) {
        use CaptureKind as C;
        let constant = is_constant(self.ast.source(), span);
        match (parameter, constant) {
            (false, false) => self.emit(span, C::Property),
            (true, false) => self.emit_group(span, [C::Property, C::Parameter]),
            (false, true) if self.ast.lang() == Lang::Ts => {
                self.emit_group(span, [C::Constant, C::Property]);
            }
            (false, true) => self.emit_group(span, [C::Property, C::Constant]),
            (true, true) if self.ast.lang() == Lang::Ts => {
                self.emit_group(span, [C::Constant, C::Property, C::Parameter]);
            }
            (true, true) => self.emit_group(span, [C::Property, C::Parameter, C::Constant]),
        }
    }

    #[inline(never)]
    fn regex(&mut self, span: Span) {
        self.emit(span, CaptureKind::Regex);
        let end = self.regex_flags.get(&span).copied().unwrap_or(span.end);
        if end > span.start + 1 && self.ast.source().as_bytes().get(end as usize - 1) == Some(&b'/')
        {
            for slash in [span.start, end - 1] {
                self.emit_group(
                    Span::new(slash, slash + 1),
                    [CaptureKind::Operator, CaptureKind::Regex],
                );
            }
        }
        if end < span.end {
            self.emit(Span::new(end, span.end), CaptureKind::RegexFlags);
        }
    }
}

impl TokenProjection for Projection<'_, '_> {
    type Output = Vec<Capture>;

    fn begin_tokens(&mut self) {
        if let Some(hashbang) = self.ast.root_program().hashbang(self.ast) {
            self.emit(hashbang.span(self.ast), CaptureKind::Comment);
        }
    }

    fn comment(&mut self, span: Span) {
        self.emit(span, CaptureKind::Comment);
    }

    fn tokens(&mut self, cursor: &mut TokenCursor<'_, impl FnMut(Token) -> bool>) {
        use CaptureKind as C;
        while let Some((index, token, builtin_undefined)) = cursor.next(self) {
            let span = token.span();
            let tag = token.tag();
            let lexical = classify(tag);
            let role = match lexical {
                Role::Regex | Role::Template => lexical,
                _ if builtin_undefined => Role::Token(C::BuiltinConstant),
                _ => self.overrides[index].unwrap_or(lexical),
            };
            match role {
                Role::Ignore => {}
                Role::Token(kind) => {
                    self.emit(span, kind);
                    if matches!(kind, C::String) {
                        string_escapes(self, self.ast.source(), span);
                    }
                }
                Role::Identifier(kind) => self.identifier(span, kind),
                Role::Shorthand { parameter } => self.shorthand(span, parameter),
                Role::TypeAnnotation(end) => {
                    self.emit(Span::new(span.start, end), C::Type);
                    self.emit_group(span, [C::Delimiter, C::SpecialPunctuation]);
                }
                Role::Class { declaration: true } => self.emit_group(span, [C::Type, C::Class]),
                Role::Class { declaration: false } if is_constant(self.ast.source(), span) => {
                    self.emit_group(span, [C::Variable, C::Class, C::Constant]);
                }
                Role::Class { declaration: false } => {
                    self.emit_group(span, [C::Variable, C::Class])
                }
                Role::Constructor => {
                    self.emit_group(span, [C::Property, C::MethodCall, C::Constructor]);
                }
                Role::MethodCall => self.emit_group(span, [C::Property, C::MethodCall]),
                Role::DefaultCase => self.emit_group(span, [C::Keyword, C::Control]),
                Role::TypeBracket => self.emit_group(span, [C::Operator, C::Bracket]),
                Role::Punctuation(kind) => {
                    if (tag != TokenTag::Question || self.ast.lang().is_typescript())
                        && let Role::Token(base) = lexical
                    {
                        self.emit_group(span, [base, kind]);
                    } else {
                        self.emit(span, kind);
                    }
                }
                Role::BuiltinType => match tag {
                    TokenTag::NullLiteral | TokenTag::Undefined => {
                        self.emit_group(span, [C::BuiltinConstant, C::BuiltinType]);
                    }
                    TokenTag::True | TokenTag::False => {
                        self.emit_group(span, [C::Boolean, C::BuiltinType])
                    }
                    TokenTag::Void => self.emit_group(span, [C::BuiltinType, C::Keyword]),
                    _ => self.emit(span, C::BuiltinType),
                },
                Role::Template => template_segment(self, self.ast.source(), span, tag),
                Role::Regex => self.regex(span),
            }
        }
    }

    fn finish(mut self) -> Self::Output {
        self.captures
            .extend_from_slice(&self.contextual[self.next_context..]);
        self.captures
    }
}

fn classify(tag: TokenTag) -> Role {
    use CaptureKind as C;
    lexical_roles! {
        tag, default: Role = Role::Ignore,
        Role::Template => [TemplateHead, TemplateMiddle, TemplateTail],
        Role::Regex => [RegexLiteral],
        Role::Token(C::String) => [StringLiteral, NoSubstitutionTemplate],
        Role::Token(C::Boolean) => [True, False],
        Role::Token(C::BuiltinConstant) => [NullLiteral],
        Role::Token(C::SpecialVariable) => [This, Super],
        Role::Token(C::Declaration) => [Class, Const, Enum, Function, Interface, Let, Type, Var],
        Role::Token(C::Import) => [Export, From, Import],
        Role::Token(C::Control) => [
            Await, Break, Case, Catch, Continue, Do, Else, Finally, For, If, Return, Switch,
            Throw, Try, While, Yield,
        ],
        Role::Token(C::Bracket) => [LeftParen, RightParen, LeftBrace, RightBrace, LeftBracket, RightBracket],
        Role::Token(C::Delimiter) => [Semicolon, Comma, Dot, OptionalChaining, Colon, Question],
        Role::Token(C::SpecialPunctuation) => [At],
        Role::Token(C::Number) => [NumericLiteral, HexLiteral, OctalLiteral, BinaryLiteral, BigIntLiteral],
        Role::Token(C::Keyword) => [
            Accessor, Default, Async, Using, Extends, Static, Public, Private, Protected, Implements,
            Package, As, Namespace, Assert, Source, Defer, New, Typeof, Instanceof, In, Of, Delete,
            Void, With, Debugger, Get, Set, Declare, Abstract, Override, Readonly, Keyof, Unique,
            Infer, Out, Asserts, Satisfies, Is, Global, Module, Require,
        ],
        Role::Token(C::Operator) => [
            Spread, Arrow, Increment, Decrement, Plus, Minus, Star, Slash, Percent, Exponent,
            Assign, PlusAssign, MinusAssign, StarAssign, SlashAssign, PercentAssign, ExponentAssign,
            Equal, NotEqual, StrictEqual, StrictNotEqual, LessThan, GreaterThan, LessThanEqual,
            GreaterThanEqual, LogicalAnd, LogicalOr, LogicalNot, BitwiseAnd, BitwiseOr, BitwiseXor,
            BitwiseNot, LeftShift, RightShift, UnsignedRightShift, BitwiseAndAssign, BitwiseOrAssign,
            BitwiseXorAssign, LeftShiftAssign, RightShiftAssign, UnsignedRightShiftAssign,
            NullishCoalescing, NullishAssign, LogicalAndAssign, LogicalOrAssign,
        ],
        Role::Ignore => [
            Eof, Identifier, PrivateIdentifier, Constructor, JsxIdentifier, JsxText,
            // The AST supplies these only in actual type positions.
            Any, Bigint, Boolean, Intrinsic, Never, Number, Object, String, Symbol, Undefined, Unknown,
        ],
    }
}

fn push(captures: &mut Vec<Capture>, span: Span, kind: CaptureKind) {
    if span.start < span.end {
        captures.push(Capture {
            range: (span.start..span.end).into(),
            kind: CaptureId(kind as u32),
        });
    }
}

#[inline(never)]
fn string_escapes(projection: &mut Projection<'_, '_>, source: &str, span: Span) {
    let Some(text) = source.get(span.start as usize..span.end as usize) else {
        return;
    };
    let mut cursor = 0;
    for (slash, _) in text.match_indices('\\') {
        if slash < cursor {
            continue;
        }
        let Some(length) = escape_payload_len(&text[slash + 1..]) else {
            continue;
        };
        let start = span.start + slash as u32;
        let end = start + 1 + length as u32;
        projection.emit(Span::new(start, end), CaptureKind::Escape);
        cursor = slash + 1 + length;
    }
}

pub(super) fn escape_payload_len(payload: &str) -> Option<usize> {
    fn hex_prefix(bytes: &[u8], digits: usize) -> bool {
        bytes
            .get(..digits)
            .is_some_and(|prefix| prefix.iter().all(u8::is_ascii_hexdigit))
    }

    match payload.as_bytes() {
        [b'x', rest @ ..] => hex_prefix(rest, 2).then_some(3),
        [b'u', b'{', rest @ ..] => {
            let digits = rest
                .iter()
                .take_while(|digit| digit.is_ascii_hexdigit())
                .count();
            (digits > 0 && rest.get(digits) == Some(&b'}')).then_some(digits + 3)
        }
        [b'u', rest @ ..] => hex_prefix(rest, 4).then_some(5),
        [digit @ b'0'..=b'7', rest @ ..] => {
            let extra = if *digit <= b'3' { 2 } else { 1 };
            Some(
                1 + rest
                    .iter()
                    .take(extra)
                    .take_while(|&&b| matches!(b, b'0'..=b'7'))
                    .count(),
            )
        }
        [b'\r', b'\n', ..] => Some(2),
        _ => payload.chars().next().map(char::len_utf8),
    }
}

#[inline(never)]
fn template_segment(
    projection: &mut Projection<'_, '_>,
    source: &str,
    mut span: Span,
    tag: TokenTag,
) {
    let Some(text) = source.get(span.start as usize..span.end as usize) else {
        return;
    };
    if text.is_empty() {
        return;
    }
    // A middle or tail completes the innermost substitution. Fill in
    // the ends in place so outer ranges precede their nested captures.
    let string = if tag == TokenTag::TemplateHead {
        projection.emit(span, CaptureKind::String);
        Some(projection.captures.len() - 1)
    } else if text.starts_with('}') {
        let current = projection.templates.pop();
        let closing = Span::new(span.start, span.start + 1);
        projection.emit_group(
            closing,
            [CaptureKind::Bracket, CaptureKind::SpecialPunctuation],
        );
        span.start += 1;
        current.map(|frame| {
            projection.captures[frame.string].range.end = span.end;
            projection.captures[frame.substitution].range.end = closing.end;
            frame.string
        })
    } else {
        None
    };
    if tag != TokenTag::TemplateTail && text.ends_with("${") {
        let delimiter = Span::new(span.end - 2, span.end);
        span.end = delimiter.start;
        string_escapes(projection, source, span);
        projection.emit_group(
            delimiter,
            [CaptureKind::Embedded, CaptureKind::SpecialPunctuation],
        );
        if let Some(string) = string {
            projection.templates.push(Template {
                string,
                substitution: projection.captures.len() - 2,
            });
        }
    } else {
        string_escapes(projection, source, span);
    }
}

pub(super) struct Collector<'a, 'ast> {
    ast: &'a Ast<'ast>,
    overrides: TokenFacts<'a, Role>,
    contextual: Vec<Capture>,
    punctuation: TokenIndex<'a>,
    regex_flags: HashMap<Span, u32>,
}

impl Collector<'_, '_> {
    fn jsx_pair(&mut self, start: u32) {
        for offset in [start, start + 1] {
            self.overrides
                .insert(Span::new(offset, offset + 1), Role::Ignore);
        }
    }

    fn set_punctuation(&mut self, token: Option<Token>, tag: TokenTag, kind: CaptureKind) {
        if let Some(token) = token.filter(|token| token.tag() == tag) {
            self.overrides.insert(token.span(), Role::Punctuation(kind));
        }
    }

    fn type_separators(&mut self, types: SubRange<TsType>, tag: TokenTag) {
        for index in types.iter() {
            let start = self.ast.get_node_in_sub_range(index).span(self.ast).start;
            self.set_punctuation(
                self.punctuation.before(start),
                tag,
                CaptureKind::SpecialPunctuation,
            );
        }
    }

    fn type_colon_before(&mut self, annotation: Span, modified: bool) {
        if let Some(token) = self
            .punctuation
            .before(annotation.start)
            .filter(|token| token.tag() == TokenTag::Colon)
        {
            let role = if modified {
                Role::Punctuation(CaptureKind::SpecialPunctuation)
            } else {
                Role::TypeAnnotation(annotation.end)
            };
            self.overrides.insert(token.span(), role);
        }
    }

    fn function_value(&self, value: Expr) -> bool {
        matches!(
            self.ast.expr_data(value),
            ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
        )
    }

    fn parameter(&mut self, span: Span) {
        self.overrides
            .insert(span, Role::Identifier(CaptureKind::Parameter));
    }

    fn parameter_binding(&mut self, pattern: swc_next_ecma_ast::BindingPattern) {
        if let BindingPatternData::BindingIdentifier(name) = self.ast.binding_pattern_data(pattern)
        {
            self.parameter(name.span(self.ast));
        }
    }

    fn parameter_pattern(&mut self, pattern: swc_next_ecma_ast::FormalParameterPattern) {
        let ast = self.ast;
        match ast.formal_parameter_pattern_data(pattern) {
            FormalParameterPatternData::BindingIdentifier(name) => self.parameter(name.span(ast)),
            FormalParameterPatternData::ObjectPattern(object) => {
                for index in object.properties(ast).iter() {
                    let prop = ast.get_node_in_sub_range(index);
                    if prop.shorthand(ast) {
                        self.overrides
                            .insert(prop.key(ast).span(ast), Role::Shorthand { parameter: true });
                    }
                }
            }
            FormalParameterPatternData::ArrayPattern(array) => {
                for index in array.elements(ast).iter() {
                    if let Some(element) = ast.get_node_in_sub_range(index) {
                        self.parameter_binding(element);
                    }
                }
            }
        }
    }

    fn property(&mut self, key: PropertyKey, computed: bool, optional: bool, role: Role) {
        if optional {
            self.optional_marker(key.span(self.ast).end, computed);
        }
        if !computed
            && (key.as_identifier_name(self.ast).is_some()
                || key.as_expr(self.ast).is_some_and(|expr| {
                    matches!(self.ast.expr_data(expr), ExprData::PrivateIdentifier(_))
                }))
        {
            self.overrides.insert(key.span(self.ast), role);
        }
    }

    fn optional_marker(&mut self, end: u32, computed: bool) {
        let mut token = self.punctuation.after(end);
        if computed
            && let Some(bracket) = token.filter(|token| token.tag() == TokenTag::RightBracket)
        {
            token = self.punctuation.after(bracket.span().end);
        }
        if computed
            && let Some(sign) =
                token.filter(|token| matches!(token.tag(), TokenTag::Plus | TokenTag::Minus))
        {
            token = self.punctuation.after(sign.span().end);
        }
        self.set_punctuation(token, TokenTag::Question, CaptureKind::SpecialPunctuation);
    }

    fn type_brackets(&mut self, span: Span) {
        let Some(text) = self
            .ast
            .source()
            .get(span.start as usize..span.end as usize)
        else {
            return;
        };
        if text.starts_with('<') && text.ends_with('>') {
            self.overrides
                .insert(Span::new(span.start, span.start + 1), Role::TypeBracket);
            self.overrides
                .insert(Span::new(span.end - 1, span.end), Role::TypeBracket);
        }
    }

    fn expression_name(&mut self, expression: Expr, role: Role) {
        let ast = self.ast;
        let span = match ast.expr_data(expression) {
            ExprData::IdentifierReference(name) => name.span(ast),
            _ => return,
        };
        self.overrides.insert(span, role);
    }

    fn call(&mut self, call: CallExpression) {
        let ast = self.ast;
        let (span, role) = match ast.expr_data(call.callee(ast)) {
            ExprData::IdentifierReference(name) => {
                (name.span(ast), Role::Identifier(CaptureKind::Function))
            }
            ExprData::MemberExpression(member) if !member.computed(ast) => {
                if let ExprData::IdentifierReference(object) = ast.expr_data(member.object(ast))
                    && is_builtin_receiver(ast.get_utf8(object.name(ast)))
                {
                    self.overrides
                        .insert(object.span(ast), Role::Identifier(CaptureKind::Type));
                }
                (member.property(ast).span(ast), Role::MethodCall)
            }
            _ => return,
        };
        self.overrides.insert(span, role);
    }

    fn function_assignment(&mut self, target: swc_next_ecma_ast::AssignmentTarget) {
        let ast = self.ast;
        let AssignmentTargetData::SimpleAssignmentTarget(left) = ast.assignment_target_data(target)
        else {
            return;
        };
        let (span, role) = match ast.simple_assignment_target_data(left) {
            SimpleAssignmentTargetData::IdentifierReference(name) => {
                (name.span(ast), Role::Identifier(CaptureKind::Function))
            }
            SimpleAssignmentTargetData::MemberExpression(member) if !member.computed(ast) => {
                (member.property(ast).span(ast), Role::MethodCall)
            }
            _ => return,
        };
        self.overrides.insert(span, role);
    }

    fn imports(&mut self, declaration: ImportDeclaration) {
        let ast = self.ast;
        for index in declaration.specifiers(ast).iter() {
            let ImportDeclarationSpecifierData::ImportSpecifier(specifier) =
                ast.import_declaration_specifier_data(ast.get_node_in_sub_range(index))
            else {
                continue;
            };
            let type_only = declaration.import_kind(ast) == ImportOrExportKind::Type
                || specifier.import_kind(ast) == ImportOrExportKind::Type;
            let kind = if type_only {
                CaptureKind::Type
            } else {
                CaptureKind::Variable
            };
            if let Some(name) = specifier.imported(ast).as_identifier_name(ast) {
                self.overrides
                    .insert(name.span(ast), Role::Identifier(kind));
            }
            if type_only {
                self.overrides
                    .insert(specifier.local(ast).span(ast), Role::Identifier(kind));
            }
        }
    }

    fn type_name(&mut self, name: TsTypeName) {
        let ast = self.ast;
        match ast.ts_type_name_data(name) {
            TsTypeNameData::IdentifierReference(name) => {
                let kind = if ast.get_utf8(name.name(ast)) == "const" {
                    CaptureKind::Declaration
                } else {
                    CaptureKind::Type
                };
                self.overrides.insert(name.span(ast), Role::Token(kind));
            }
            TsTypeNameData::TsQualifiedName(name) => {
                let left = name.left(ast);
                // Zed treats a single type qualifier as a type name, and a
                // longer module path as a variable followed by properties.
                let root_kind = if matches!(
                    ast.ts_qualified_name_left_data(left),
                    TsQualifiedNameLeftData::TsQualifiedName(_)
                ) {
                    CaptureKind::Variable
                } else {
                    CaptureKind::Type
                };
                self.qualified_name(name, CaptureKind::Type, root_kind);
            }
        }
    }

    fn qualified_name(&mut self, name: TsQualifiedName, terminal: CaptureKind, root: CaptureKind) {
        let ast = self.ast;
        self.overrides
            .insert(name.right(ast).span(ast), Role::Token(terminal));
        let mut left = name.left(ast);
        while let TsQualifiedNameLeftData::TsQualifiedName(prefix) =
            ast.ts_qualified_name_left_data(left)
        {
            self.overrides.insert(
                prefix.right(ast).span(ast),
                Role::Token(CaptureKind::Property),
            );
            left = prefix.left(ast);
        }
        let root = if matches!(
            ast.ts_qualified_name_left_data(left),
            TsQualifiedNameLeftData::ThisExpression(_)
        ) {
            CaptureKind::SpecialVariable
        } else {
            root
        };
        let role = match root {
            CaptureKind::SpecialVariable | CaptureKind::Property => Role::Token(root),
            _ => Role::Identifier(root),
        };
        self.overrides.insert(left.span(ast), role);
    }
}

impl Pass for Collector<'_, '_> {
    fn enter(&mut self, node: NodeKindData) {
        use CaptureKind as C;
        use NodeKindData as N;

        let ast = self.ast;
        let (identifier, default) = match node {
            N::JsxOpeningElement(node) => {
                self.jsx_tag(node.span(ast), node.name(ast).span(ast), false);
                return;
            }
            N::JsxClosingElement(node) => {
                self.jsx_tag(node.span(ast), node.name(ast).span(ast), true);
                return;
            }
            N::JsxAttribute(node) => {
                let span = node.name(ast).span(ast);
                push(&mut self.contextual, span, C::Property);
                push(&mut self.contextual, span, C::JsxAttribute);
                if let Some(value) = node.value(ast) {
                    let value_span = value.span(ast);
                    let end = value_span.start;
                    if let Some(offset) = ast.source()[span.end as usize..end as usize].find('=') {
                        let start = span.end + offset as u32;
                        push(
                            &mut self.contextual,
                            Span::new(start, start + 1),
                            C::JsxDelimiter,
                        );
                    }
                    if matches!(
                        ast.source().as_bytes().get(value_span.start as usize),
                        Some(b'"' | b'\'')
                    ) {
                        crate::jsx::entities(ast.source(), value_span, |span| {
                            push(&mut self.contextual, span, C::StringSpecial)
                        });
                    }
                }
                return;
            }
            N::JsxText(node) => {
                let span = node.span(ast);
                let text = &ast.source()[span.start as usize..span.end as usize];
                if text.contains(['\n', '\r']) && text.trim().is_empty() {
                    return;
                }
                let mut start = span.start;
                crate::jsx::entities(ast.source(), span, |entity| {
                    push(
                        &mut self.contextual,
                        Span::new(start, entity.start),
                        C::JsxText,
                    );
                    push(&mut self.contextual, entity, C::StringSpecial);
                    start = entity.end;
                });
                push(&mut self.contextual, Span::new(start, span.end), C::JsxText);
                return;
            }
            N::JsxOpeningFragment(node) => {
                let span = node.span(ast);
                push(
                    &mut self.contextual,
                    Span::new(span.start, span.start + 1),
                    C::JsxBracket,
                );
                if span.end > span.start + 1 {
                    push(
                        &mut self.contextual,
                        Span::new(span.end - 1, span.end),
                        C::JsxBracket,
                    );
                }
                return;
            }
            N::JsxClosingFragment(node) => {
                let span = node.span(ast);
                self.jsx_pair(span.start);
                push(
                    &mut self.contextual,
                    Span::new(span.start, (span.start + 2).min(span.end)),
                    C::JsxBracket,
                );
                if span.end > span.start + 2 {
                    push(
                        &mut self.contextual,
                        Span::new(span.end - 1, span.end),
                        C::JsxBracket,
                    );
                }
                return;
            }
            N::RegExpLiteral(node) => {
                let span = node.span(ast);
                let flags = ast.get_utf8(node.flags(ast));
                if !flags.is_empty() {
                    self.regex_flags.insert(span, span.end - flags.len() as u32);
                }
                return;
            }
            N::IdentifierReference(node) => (node.span(ast), Role::Identifier(C::Variable)),
            N::BindingIdentifier(node) => (node.span(ast), Role::Identifier(C::Variable)),
            N::IdentifierName(node) => (node.span(ast), Role::Ignore),
            N::PrivateIdentifier(node) => (node.span(ast), Role::Token(C::Property)),
            N::LabelIdentifier(node) => (node.span(ast), Role::Token(C::Label)),
            N::TsAnyKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsBigIntKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsBooleanKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsIntrinsicKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsNeverKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsNullKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsNumberKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsObjectKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsStringKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsSymbolKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsUndefinedKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsUnknownKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsVoidKeyword(node) => return self.builtin_type(node.span(ast)),
            N::TsLiteralType(node) => {
                if let TsLiteralData::BooleanLiteral(literal) =
                    ast.ts_literal_data(node.literal(ast))
                {
                    self.builtin_type(literal.span(ast));
                }
                return;
            }
            N::TsTypeAnnotation(node) => {
                let start = node.span(ast).start;
                if ast.source().as_bytes().get(start as usize) == Some(&b':') {
                    let role = match ast.ts_type_data(node.type_annotation(ast)) {
                        TsTypeData::TsTypePredicate(predicate) if predicate.asserts(ast) => {
                            Role::Token(C::Delimiter)
                        }
                        TsTypeData::TsTypePredicate(_) => Role::Punctuation(C::SpecialPunctuation),
                        _ => Role::TypeAnnotation(node.span(ast).end),
                    };
                    self.overrides.or_insert(Span::new(start, start + 1), role);
                }
                return;
            }
            N::TsTypeAssertion(node) => {
                let end = node.type_annotation(ast).span(ast).end;
                if let Some(close) = self
                    .punctuation
                    .after(end)
                    .filter(|token| token.tag() == TokenTag::GreaterThan)
                {
                    self.type_brackets(Span::new(node.span(ast).start, close.end()));
                }
                return;
            }
            N::TsTypeParameterDeclaration(node) => return self.type_brackets(node.span(ast)),
            N::TsTypeParameterInstantiation(node) => return self.type_brackets(node.span(ast)),
            N::CallExpression(node) => return self.call(node),
            N::NewExpression(node) => {
                return self.expression_name(node.callee(ast), Role::Identifier(C::Class));
            }
            N::Class(node) => {
                if let Some(name) = node.id(ast) {
                    self.overrides
                        .insert(name.span(ast), Role::Class { declaration: true });
                }
                if let Some(base) = node.super_class(ast) {
                    self.expression_name(base, Role::Class { declaration: false });
                }
                return;
            }
            N::TsInterfaceHeritage(node) => {
                return self.expression_name(node.expression(ast), Role::Token(C::Type));
            }
            N::TsClassImplements(node) => {
                return self.expression_name(node.expression(ast), Role::Token(C::Type));
            }
            N::BindingProperty(node) if !node.computed(ast) => {
                if let Some(key) = node.key(ast).as_identifier_name(ast) {
                    let role = if node.shorthand(ast) {
                        Role::Shorthand { parameter: false }
                    } else {
                        Role::Token(C::Property)
                    };
                    self.overrides.or_insert(key.span(ast), role);
                }
                return;
            }
            N::ObjectProperty(node) if !node.computed(ast) => {
                if let Some(key) = node.key(ast).as_identifier_name(ast) {
                    let role = if node.shorthand(ast) {
                        Role::Shorthand { parameter: false }
                    } else if node.method(ast) || self.function_value(node.value(ast)) {
                        Role::MethodCall
                    } else {
                        Role::Token(C::Property)
                    };
                    self.overrides.insert(key.span(ast), role);
                }
                return;
            }
            N::AssignmentExpression(node)
                if node.operator(ast) == AssignmentOperator::Assign
                    && self.function_value(node.right(ast)) =>
            {
                return self.function_assignment(node.left(ast));
            }
            N::VariableDeclarator(node) => {
                if let BindingPatternData::BindingIdentifier(name) =
                    ast.binding_pattern_data(node.id(ast))
                    && node
                        .init(ast)
                        .is_some_and(|value| self.function_value(value))
                {
                    self.overrides
                        .insert(name.span(ast), Role::Identifier(C::Function));
                }
                return;
            }
            N::ArrowFunctionExpression(node) if ast.lang() == Lang::Ts => {
                push(&mut self.contextual, node.span(ast), C::Function);
                return;
            }
            N::TsInterfaceDeclaration(node) => {
                self.overrides
                    .insert(node.id(ast).span(ast), Role::Token(C::Type));
                return;
            }
            N::TsTypeAliasDeclaration(node) => {
                self.overrides
                    .insert(node.id(ast).span(ast), Role::Token(C::Type));
                return;
            }
            N::TsTypeParameter(node) => {
                self.overrides
                    .insert(node.name(ast).span(ast), Role::Token(C::Type));
                return;
            }
            N::CatchClause(node) => {
                if let Some(param) = node.param(ast) {
                    self.parameter_binding(param);
                }
                return;
            }
            N::TsTypePredicate(node) => {
                if let Some(name) = node.parameter_name(ast).as_identifier_name(ast) {
                    self.parameter(name.span(ast));
                }
                return;
            }
            N::TsIndexSignatureParameter(node) => {
                let start = node.type_annotation(ast).span(ast).start;
                self.overrides.insert(
                    Span::new(start, start + 1),
                    Role::Punctuation(C::SpecialPunctuation),
                );
                self.parameter(node.name(ast).span(ast));
                return;
            }
            N::MetaProperty(node) => {
                let name = node.meta(ast);
                if ast.get_utf8(name.name(ast)) == "import" {
                    self.overrides
                        .insert(name.span(ast), Role::Token(C::Import));
                }
                return;
            }
            N::MemberExpression(node) if !node.computed(ast) => {
                self.overrides
                    .or_insert(node.property(ast).span(ast), Role::Token(C::Property));
                return;
            }
            N::TsEnumMember(node) if !node.computed(ast) => {
                if let Some(name) = node.id(ast).as_identifier_name(ast) {
                    self.overrides
                        .insert(name.span(ast), Role::Token(C::Property));
                }
                return;
            }
            N::ImportDeclaration(node) => return self.imports(node),
            N::ImportAttribute(node) => {
                if let Some(key) = node.key(ast).as_identifier_name(ast) {
                    self.overrides
                        .insert(key.span(ast), Role::Token(C::Property));
                }
                return;
            }
            N::ExportAllDeclaration(node) => {
                if let Some(name) = node
                    .exported(ast)
                    .and_then(|name| name.as_identifier_name(ast))
                {
                    self.overrides
                        .insert(name.span(ast), Role::Identifier(C::Variable));
                }
                return;
            }
            N::TsImportType(node) => {
                if let Some(qualifier) = node.qualifier(ast) {
                    match ast.ts_import_type_qualifier_data(qualifier) {
                        TsImportTypeQualifierData::IdentifierName(name) => self
                            .overrides
                            .insert(name.span(ast), Role::Token(C::Property)),
                        TsImportTypeQualifierData::TsQualifiedName(name) => {
                            self.qualified_name(name, C::Property, C::Property)
                        }
                    }
                }
                return;
            }
            N::TsImportEqualsDeclaration(node) => {
                if let TsModuleReferenceData::TsTypeName(name) =
                    ast.ts_module_reference_data(node.module_reference(ast))
                    && let TsTypeNameData::TsQualifiedName(name) = ast.ts_type_name_data(name)
                {
                    self.qualified_name(name, C::Property, C::Variable);
                }
                return;
            }
            N::ExportSpecifier(node) => {
                for name in [node.local(ast), node.exported(ast)] {
                    if let Some(name) = name.as_identifier_name(ast) {
                        self.overrides
                            .insert(name.span(ast), Role::Identifier(C::Variable));
                    }
                }
                return;
            }
            N::TsTypeReference(node) => return self.type_name(node.type_name(ast)),
            N::TsTypeQuery(node) => {
                if let TsTypeQueryExprNameData::TsTypeName(name) =
                    ast.ts_type_query_expr_name_data(node.expr_name(ast))
                    && let TsTypeNameData::TsQualifiedName(name) = ast.ts_type_name_data(name)
                {
                    self.qualified_name(name, C::Property, C::Variable);
                }
                return;
            }
            N::SwitchCase(node) if node.test(ast).is_none() => {
                let start = node.span(ast).start;
                self.overrides
                    .insert(Span::new(start, start + 7), Role::DefaultCase);
                return;
            }
            N::Function(node) => {
                if let Some(name) = node.id(ast) {
                    self.overrides
                        .insert(name.span(ast), Role::Identifier(C::Function));
                }
                return;
            }
            N::TsFunction(node) => {
                if let Some(name) = node.id(ast) {
                    self.overrides
                        .insert(name.span(ast), Role::Identifier(C::Function));
                }
                return;
            }
            N::ConditionalExpression(node) => {
                for (end, tag) in [
                    (node.test(ast).span(ast).end, TokenTag::Question),
                    (node.consequent(ast).span(ast).end, TokenTag::Colon),
                ] {
                    self.set_punctuation(self.punctuation.after(end), tag, C::Operator);
                }
                return;
            }
            N::TsUnionType(node) => {
                return self.type_separators(node.types(ast), TokenTag::BitwiseOr);
            }
            N::TsIntersectionType(node) => {
                return self.type_separators(node.types(ast), TokenTag::BitwiseAnd);
            }
            N::TsMappedType(node) => {
                self.overrides
                    .insert(node.key(ast).span(ast), Role::Token(C::Type));
                if node.optional(ast) != TsMappedTypeModifier::None {
                    let key_type = node.name_type(ast).unwrap_or_else(|| node.constraint(ast));
                    self.optional_marker(key_type.span(ast).end, true);
                }
                if let Some(annotation) = node.type_annotation(ast) {
                    self.type_colon_before(
                        annotation.span(ast),
                        node.optional(ast) != TsMappedTypeModifier::None,
                    );
                }
                return;
            }
            N::TsNamedTupleMember(node) => {
                self.overrides
                    .insert(node.label(ast).span(ast), Role::Token(C::Label));
                if node.optional(ast) {
                    self.optional_marker(node.label(ast).span(ast).end, false);
                }
                return self.type_colon_before(node.element_type(ast).span(ast), false);
            }
            N::MethodDefinition(node) => {
                let role = if node.kind(ast) == MethodDefinitionKind::Constructor {
                    Role::Constructor
                } else {
                    Role::MethodCall
                };
                return self.property(node.key(ast), node.computed(ast), node.optional(ast), role);
            }
            N::TsMethodDefinition(node) => {
                let role = if node.kind(ast) == MethodDefinitionKind::Constructor {
                    Role::Constructor
                } else {
                    Role::Token(C::Property)
                };
                return self.property(node.key(ast), node.computed(ast), node.optional(ast), role);
            }
            N::PropertyDefinition(node) => {
                return self.property(
                    node.key(ast),
                    node.computed(ast),
                    node.optional(ast),
                    Role::Token(C::Property),
                );
            }
            N::TsPropertySignature(node) => {
                return self.property(
                    node.key(ast),
                    node.computed(ast),
                    node.optional(ast),
                    Role::Token(C::Property),
                );
            }
            N::TsMethodSignature(node) => {
                return self.property(
                    node.key(ast),
                    node.computed(ast),
                    node.optional(ast),
                    Role::Token(C::Property),
                );
            }
            N::FormalParameter(node) => {
                self.parameter_pattern(node.pattern(ast));
                if node.optional(ast) {
                    self.optional_marker(node.pattern(ast).span(ast).end, false);
                }
                return;
            }
            N::FormalParameterRest(node) => return self.parameter_pattern(node.argument(ast)),
            _ => return,
        };
        // AST roles override lexer tags, including keyword-shaped names.
        // Parent nodes assign specific roles before leaves supply defaults.
        self.overrides.or_insert(identifier, default);
    }

    fn exit(&mut self, node: NodeKindData) {
        // Attribute expressions can contain more tags. Emit the closing
        // bracket only after all children of this tag have been visited.
        let ast = self.ast;
        let (span, width) = match node {
            NodeKindData::JsxOpeningElement(tag) => {
                (tag.span(ast), 1 + u32::from(tag.self_closing(ast)))
            }
            NodeKindData::JsxClosingElement(tag) => (tag.span(ast), 1),
            _ => return,
        };
        if span.end > span.start
            && ast.source().as_bytes().get(span.end as usize - 1) == Some(&b'>')
        {
            if width == 2 {
                self.jsx_pair(span.end - width);
            }
            push(
                &mut self.contextual,
                Span::new(span.end - width, span.end),
                CaptureKind::JsxBracket,
            );
        }
    }
}

impl Collector<'_, '_> {
    fn builtin_type(&mut self, span: Span) {
        self.overrides.insert(span, Role::BuiltinType);
    }
}
