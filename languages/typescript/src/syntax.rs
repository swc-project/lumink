use std::{cmp::Reverse, collections::HashMap};

use crate::collect::{SyntaxCollector, TokenProjection};
use crate::input::Profile;
use crate::walk::Pass;

use lumink_core::{Capture, CaptureId};
use swc_next_ecma_ast::{
    Ast, CallExpression, Comment, Expr, ExprData, GetSpan, ImportDeclaration,
    ImportDeclarationSpecifierData, ImportOrExportKind, MethodDefinitionKind, NodeKindData,
    PropertyKey, Span, SubRange, TsLiteralData, TsMappedTypeModifier, TsQualifiedName,
    TsQualifiedNameLeftData, TsType, TsTypeName, TsTypeNameData, TsTypeQueryExprNameData,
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
    JsonKey => "property.json_key",
});

impl<'a, 'ast> Collector<'a, 'ast> {
    pub(super) fn new(ast: &'a Ast<'ast>, tokens: &[Token], profile: Profile) -> Self {
        Self {
            ast,
            token_count: tokens.len(),
            punctuation: Punctuation::new(tokens),
            regex_flags: HashMap::new(),
            overrides: HashMap::new(),
            contextual: Vec::new(),
            profile,
        }
    }

    fn jsx_tag(&mut self, span: Span, name: Span, closing: bool) {
        push(
            &mut self.contextual,
            Span::new(span.start, span.start + if closing { 2 } else { 1 }),
            CaptureKind::JsxBracket,
        );
        let source = self.ast.source();
        let text = &source[name.start as usize..name.end as usize];
        let tag =
            text.as_bytes().first().is_some_and(u8::is_ascii_lowercase) && !text.contains('.');
        // A namespaced tag encloses its parts. For a simple name the tag
        // shares their range and follows the component capture.
        let namespaced = tag && text.contains(':');
        if namespaced {
            push(&mut self.contextual, name, CaptureKind::JsxTag);
        }
        crate::jsx::names(source, name, |part, _| {
            push(&mut self.contextual, part, CaptureKind::Type);
            push(&mut self.contextual, part, CaptureKind::JsxComponent);
        });
        if tag && !namespaced {
            push(&mut self.contextual, name, CaptureKind::JsxTag);
        }
    }
}

impl<'a, 'ast> SyntaxCollector for Collector<'a, 'ast> {
    type Projection = Projection<'a, 'ast>;

    fn into_projection(self) -> Self::Projection {
        // Punctuation lookups are only needed during AST collection.
        Projection {
            ast: self.ast,
            overrides: self.overrides,
            regex_flags: self.regex_flags,
            captures: Vec::with_capacity(
                self.token_count + self.contextual.len() + self.ast.comments().len(),
            ),
            contextual: self.contextual,
            next_context: 0,
            comments: self.ast.comments(),
        }
    }
}

pub(super) struct Projection<'a, 'ast> {
    ast: &'a Ast<'ast>,
    overrides: HashMap<Span, Option<CaptureKind>>,
    regex_flags: HashMap<Span, u32>,
    captures: Vec<Capture>,
    contextual: Vec<Capture>,
    next_context: usize,
    comments: &'a [Comment],
}

impl Projection<'_, '_> {
    fn comments_before(&mut self, start: u32) {
        while let Some((comment, rest)) = self.comments.split_first()
            && comment.span.start <= start
        {
            self.comments = rest;
            self.emit(comment.span, CaptureKind::Comment);
        }
    }

    fn emit(&mut self, span: Span, kind: CaptureKind) {
        if span.start >= span.end {
            return;
        }
        // Contextual captures overlay lexical ones at identical ranges.
        while let Some(&capture) = self.contextual.get(self.next_context)
            && (capture.range.start, Reverse(capture.range.end)) < (span.start, Reverse(span.end))
        {
            self.next_context += 1;
            self.captures.push(capture);
        }
        push(&mut self.captures, span, kind);
    }
}

impl TokenProjection for Projection<'_, '_> {
    type Output = Vec<Capture>;

    fn begin_tokens(&mut self) {
        if let Some(hashbang) = self.ast.root_program().hashbang(self.ast) {
            self.emit(hashbang.span(self.ast), CaptureKind::Comment);
        }
    }

    fn token(&mut self, token: Token, builtin_undefined: bool) {
        let span = token.span();
        self.comments_before(span.start);
        match token.tag() {
            TokenTag::TemplateHead | TokenTag::TemplateMiddle | TokenTag::TemplateTail => {
                template_segment(self, self.ast.source(), span, token.tag());
            }
            TokenTag::RegexLiteral => {
                self.emit(span, CaptureKind::Regex);
                if let Some(&start) = self.regex_flags.get(&span) {
                    self.emit(Span::new(start, span.end), CaptureKind::RegexFlags);
                }
            }
            tag => {
                let kind = if builtin_undefined {
                    Some(CaptureKind::BuiltinConstant)
                } else {
                    self.overrides
                        .get(&span)
                        .copied()
                        .unwrap_or_else(|| classify(tag))
                };
                if let Some(kind) = kind {
                    if matches!(kind, CaptureKind::String) {
                        string_segment(self, self.ast.source(), span);
                    } else {
                        self.emit(span, kind);
                    }
                }
            }
        }
    }

    fn finish(mut self) -> Self::Output {
        self.comments_before(u32::MAX);
        self.captures
            .extend_from_slice(&self.contextual[self.next_context..]);
        self.captures
    }
}

fn classify(tag: TokenTag) -> Option<CaptureKind> {
    use TokenTag as T;

    Some(match tag {
        T::StringLiteral | T::NoSubstitutionTemplate => CaptureKind::String,
        T::True | T::False => CaptureKind::Boolean,
        T::NullLiteral => CaptureKind::BuiltinConstant,
        T::This | T::Super => CaptureKind::SpecialVariable,
        T::Class | T::Const | T::Enum | T::Function | T::Interface | T::Let | T::Type | T::Var => {
            CaptureKind::Declaration
        }
        T::Export | T::From | T::Import => CaptureKind::Import,
        T::Await
        | T::Break
        | T::Case
        | T::Catch
        | T::Continue
        | T::Do
        | T::Else
        | T::Finally
        | T::For
        | T::If
        | T::Return
        | T::Switch
        | T::Throw
        | T::Try
        | T::While
        | T::Yield => CaptureKind::Control,
        T::LeftParen
        | T::RightParen
        | T::LeftBrace
        | T::RightBrace
        | T::LeftBracket
        | T::RightBracket => CaptureKind::Bracket,
        T::Semicolon | T::Comma | T::Dot | T::OptionalChaining | T::Colon | T::Question => {
            CaptureKind::Delimiter
        }
        T::At => CaptureKind::SpecialPunctuation,
        T::Accessor => CaptureKind::Keyword,
        T::Spread | T::Arrow | T::Increment | T::Decrement => CaptureKind::Operator,
        // The AST supplies these only in actual type positions.
        T::Any
        | T::Bigint
        | T::Boolean
        | T::Intrinsic
        | T::Never
        | T::Number
        | T::Object
        | T::String
        | T::Symbol
        | T::Undefined
        | T::Unknown => return None,
        _ if tag.is_keyword() => CaptureKind::Keyword,
        _ if tag.is_numeric_literal() => CaptureKind::Number,
        _ if tag.is_binary_operator()
            || tag.is_logical_operator()
            || tag.is_unary_operator()
            || tag.is_assignment_operator() =>
        {
            CaptureKind::Operator
        }
        _ => return None,
    })
}

fn push(captures: &mut Vec<Capture>, span: Span, kind: CaptureKind) {
    if span.start < span.end {
        captures.push(Capture {
            range: (span.start..span.end).into(),
            kind: CaptureId(kind as u32),
        });
    }
}

fn string_segment(projection: &mut Projection<'_, '_>, source: &str, span: Span) {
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
        projection.emit(
            Span::new(span.start + cursor as u32, start),
            CaptureKind::String,
        );
        projection.emit(Span::new(start, end), CaptureKind::Escape);
        cursor = slash + 1 + length;
    }
    projection.emit(
        Span::new(span.start + cursor as u32, span.end),
        CaptureKind::String,
    );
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

fn template_segment(
    projection: &mut Projection<'_, '_>,
    source: &str,
    mut span: Span,
    tag: TokenTag,
) {
    let Some(text) = source.get(span.start as usize..span.end as usize) else {
        return;
    };
    if tag != TokenTag::TemplateHead && text.starts_with('}') {
        projection.emit(
            Span::new(span.start, span.start + 1),
            CaptureKind::SpecialPunctuation,
        );
        span.start += 1;
    }
    if tag != TokenTag::TemplateTail && text.ends_with("${") {
        let delimiter = Span::new(span.end - 2, span.end);
        span.end = delimiter.start;
        string_segment(projection, source, span);
        projection.emit(delimiter, CaptureKind::SpecialPunctuation);
    } else {
        string_segment(projection, source, span);
    }
}

pub(super) struct Collector<'a, 'ast> {
    ast: &'a Ast<'ast>,
    overrides: HashMap<Span, Option<CaptureKind>>,
    contextual: Vec<Capture>,
    profile: Profile,
    token_count: usize,
    punctuation: Punctuation,
    regex_flags: HashMap<Span, u32>,
}

#[derive(Default)]
struct Punctuation {
    before: HashMap<u32, Token>,
    after: HashMap<u32, Token>,
}

impl Punctuation {
    fn new(tokens: &[Token]) -> Self {
        use TokenTag as T;

        let mut index = Self::default();
        for pair in tokens.windows(2) {
            let [left, right] = [pair[0], pair[1]];
            if matches!(left.tag(), T::BitwiseOr | T::BitwiseAnd | T::Colon) {
                index.before.insert(right.span().start, left);
            }
            if matches!(
                right.tag(),
                T::Question | T::Colon | T::RightBracket | T::Plus | T::Minus
            ) {
                index.after.insert(left.span().end, right);
            }
        }
        index
    }
}

impl Collector<'_, '_> {
    fn set_punctuation(&mut self, token: Option<Token>, tag: TokenTag, kind: CaptureKind) {
        if let Some(token) = token.filter(|token| token.tag() == tag) {
            self.overrides.insert(token.span(), Some(kind));
        }
    }

    fn type_separators(&mut self, types: SubRange<TsType>, tag: TokenTag) {
        for index in types.iter() {
            let start = self.ast.get_node_in_sub_range(index).span(self.ast).start;
            self.set_punctuation(
                self.punctuation.before.get(&start).copied(),
                tag,
                CaptureKind::SpecialPunctuation,
            );
        }
    }

    fn type_colon_before(&mut self, start: u32) {
        self.set_punctuation(
            self.punctuation.before.get(&start).copied(),
            TokenTag::Colon,
            CaptureKind::SpecialPunctuation,
        );
    }

    fn constructor(&mut self, key: PropertyKey) {
        if let Some(name) = key.as_identifier_name(self.ast) {
            self.overrides
                .insert(name.span(self.ast), Some(CaptureKind::Constructor));
        }
    }

    fn optional_marker(&mut self, end: u32, computed: bool) {
        let mut token = self.punctuation.after.get(&end).copied();
        if computed
            && let Some(bracket) = token.filter(|token| token.tag() == TokenTag::RightBracket)
        {
            token = self.punctuation.after.get(&bracket.span().end).copied();
        }
        if computed
            && let Some(sign) =
                token.filter(|token| matches!(token.tag(), TokenTag::Plus | TokenTag::Minus))
        {
            token = self.punctuation.after.get(&sign.span().end).copied();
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
            self.overrides.insert(
                Span::new(span.start, span.start + 1),
                Some(CaptureKind::Bracket),
            );
            self.overrides.insert(
                Span::new(span.end - 1, span.end),
                Some(CaptureKind::Bracket),
            );
        }
    }

    fn expression_name(&mut self, expression: Expr, kind: CaptureKind) {
        let ast = self.ast;
        let span = match ast.expr_data(expression) {
            ExprData::IdentifierReference(name) => name.span(ast),
            ExprData::MemberExpression(member) if !member.computed(ast) => {
                member.property(ast).span(ast)
            }
            _ => return,
        };
        self.overrides.insert(span, Some(kind));
    }

    fn call(&mut self, call: CallExpression) {
        let ast = self.ast;
        let (span, kind) = match ast.expr_data(call.callee(ast)) {
            ExprData::IdentifierReference(name) => (name.span(ast), CaptureKind::Function),
            ExprData::MemberExpression(member) if !member.computed(ast) => {
                (member.property(ast).span(ast), CaptureKind::MethodCall)
            }
            _ => return,
        };
        self.overrides.insert(span, Some(kind));
    }

    fn imports(&mut self, declaration: ImportDeclaration) {
        let ast = self.ast;
        for index in declaration.specifiers(ast).iter() {
            let (local, kind) =
                match ast.import_declaration_specifier_data(ast.get_node_in_sub_range(index)) {
                    ImportDeclarationSpecifierData::ImportSpecifier(specifier) => {
                        let kind = if declaration.import_kind(ast) == ImportOrExportKind::Type
                            || specifier.import_kind(ast) == ImportOrExportKind::Type
                        {
                            CaptureKind::Type
                        } else {
                            CaptureKind::Variable
                        };
                        if let Some(name) = specifier.imported(ast).as_identifier_name(ast) {
                            self.overrides.insert(name.span(ast), Some(kind));
                        }
                        (specifier.local(ast), kind)
                    }
                    ImportDeclarationSpecifierData::ImportDefaultSpecifier(specifier) => {
                        (specifier.local(ast), CaptureKind::Variable)
                    }
                    ImportDeclarationSpecifierData::ImportNamespaceSpecifier(specifier) => {
                        (specifier.local(ast), CaptureKind::Variable)
                    }
                };
            self.overrides.insert(local.span(ast), Some(kind));
        }
    }

    fn type_name(&mut self, name: TsTypeName) {
        let ast = self.ast;
        match ast.ts_type_name_data(name) {
            TsTypeNameData::IdentifierReference(name) => {
                self.overrides
                    .insert(name.span(ast), Some(CaptureKind::Type));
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
            .insert(name.right(ast).span(ast), Some(terminal));
        let mut left = name.left(ast);
        while let TsQualifiedNameLeftData::TsQualifiedName(prefix) =
            ast.ts_qualified_name_left_data(left)
        {
            self.overrides
                .insert(prefix.right(ast).span(ast), Some(CaptureKind::Property));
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
        self.overrides.insert(left.span(ast), Some(root));
    }
}

impl Pass for Collector<'_, '_> {
    fn enter(&mut self, node: NodeKindData) {
        use NodeKindData as N;

        let ast = self.ast;
        let (identifier, default) = match node {
            N::ObjectProperty(node) if self.profile.is_json() => {
                push(
                    &mut self.contextual,
                    node.key(ast).span(ast),
                    CaptureKind::JsonKey,
                );
                return;
            }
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
                push(&mut self.contextual, span, CaptureKind::Property);
                push(&mut self.contextual, span, CaptureKind::JsxAttribute);
                if let Some(value) = node.value(ast) {
                    let value_span = value.span(ast);
                    let end = value_span.start;
                    if let Some(offset) = ast.source()[span.end as usize..end as usize].find('=') {
                        let start = span.end + offset as u32;
                        push(
                            &mut self.contextual,
                            Span::new(start, start + 1),
                            CaptureKind::JsxDelimiter,
                        );
                    }
                    if matches!(
                        ast.source().as_bytes().get(value_span.start as usize),
                        Some(b'"' | b'\'')
                    ) {
                        crate::jsx::entities(ast.source(), value_span, |span| {
                            push(&mut self.contextual, span, CaptureKind::StringSpecial)
                        });
                    }
                }
                return;
            }
            N::JsxText(node) => {
                push(&mut self.contextual, node.span(ast), CaptureKind::JsxText);
                crate::jsx::entities(ast.source(), node.span(ast), |span| {
                    push(&mut self.contextual, span, CaptureKind::StringSpecial)
                });
                return;
            }
            N::JsxOpeningFragment(node) => {
                let span = node.span(ast);
                push(
                    &mut self.contextual,
                    Span::new(span.start, span.start + 1),
                    CaptureKind::JsxBracket,
                );
                if span.end > span.start + 1 {
                    push(
                        &mut self.contextual,
                        Span::new(span.end - 1, span.end),
                        CaptureKind::JsxBracket,
                    );
                }
                return;
            }
            N::JsxClosingFragment(node) => {
                let span = node.span(ast);
                push(
                    &mut self.contextual,
                    Span::new(span.start, (span.start + 2).min(span.end)),
                    CaptureKind::JsxBracket,
                );
                if span.end > span.start + 2 {
                    push(
                        &mut self.contextual,
                        Span::new(span.end - 1, span.end),
                        CaptureKind::JsxBracket,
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
            N::IdentifierReference(node) => (node.span(ast), Some(CaptureKind::Variable)),
            N::BindingIdentifier(node) => (node.span(ast), Some(CaptureKind::Variable)),
            N::IdentifierName(node) => (node.span(ast), None),
            N::LabelIdentifier(node) => (node.span(ast), Some(CaptureKind::Label)),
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
                    self.overrides.insert(
                        Span::new(start, start + 1),
                        Some(CaptureKind::SpecialPunctuation),
                    );
                }
                return;
            }
            N::TsTypeParameterDeclaration(node) => return self.type_brackets(node.span(ast)),
            N::TsTypeParameterInstantiation(node) => return self.type_brackets(node.span(ast)),
            N::CallExpression(node) => return self.call(node),
            N::NewExpression(node) => {
                return self.expression_name(node.callee(ast), CaptureKind::Class);
            }
            N::Class(node) => {
                if let Some(base) = node.super_class(ast) {
                    self.expression_name(base, CaptureKind::Class);
                }
                return;
            }
            N::TsInterfaceHeritage(node) => {
                return self.expression_name(node.expression(ast), CaptureKind::Type);
            }
            N::TsClassImplements(node) => {
                return self.expression_name(node.expression(ast), CaptureKind::Type);
            }
            N::BindingProperty(node) if !node.computed(ast) => {
                if let Some(key) = node.key(ast).as_identifier_name(ast) {
                    let kind = if node.shorthand(ast) {
                        CaptureKind::Variable
                    } else {
                        CaptureKind::Property
                    };
                    self.overrides.insert(key.span(ast), Some(kind));
                }
                return;
            }
            N::MemberExpression(node) if !node.computed(ast) => {
                self.overrides
                    .entry(node.property(ast).span(ast))
                    .or_insert(Some(CaptureKind::Property));
                return;
            }
            N::ImportDeclaration(node) => return self.imports(node),
            N::ExportSpecifier(node) => {
                for name in [node.local(ast), node.exported(ast)] {
                    if let Some(name) = name.as_identifier_name(ast) {
                        self.overrides
                            .insert(name.span(ast), Some(CaptureKind::Variable));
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
                    self.qualified_name(name, CaptureKind::Property, CaptureKind::Variable);
                }
                return;
            }
            N::SwitchCase(node) if node.test(ast).is_none() => {
                let start = node.span(ast).start;
                self.overrides
                    .insert(Span::new(start, start + 7), Some(CaptureKind::Control));
                return;
            }
            N::Function(node) => {
                if let Some(name) = node.id(ast) {
                    self.overrides
                        .insert(name.span(ast), Some(CaptureKind::Function));
                }
                return;
            }
            N::TsFunction(node) => {
                if let Some(name) = node.id(ast) {
                    self.overrides
                        .insert(name.span(ast), Some(CaptureKind::Function));
                }
                return;
            }
            N::ConditionalExpression(node) => {
                for (end, tag) in [
                    (node.test(ast).span(ast).end, TokenTag::Question),
                    (node.consequent(ast).span(ast).end, TokenTag::Colon),
                ] {
                    self.set_punctuation(
                        self.punctuation.after.get(&end).copied(),
                        tag,
                        CaptureKind::Operator,
                    );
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
                if node.optional(ast) != TsMappedTypeModifier::None {
                    let key_type = node.name_type(ast).unwrap_or_else(|| node.constraint(ast));
                    self.optional_marker(key_type.span(ast).end, true);
                }
                if let Some(annotation) = node.type_annotation(ast) {
                    self.type_colon_before(annotation.span(ast).start);
                }
                return;
            }
            N::TsNamedTupleMember(node) => {
                self.overrides
                    .insert(node.label(ast).span(ast), Some(CaptureKind::Label));
                if node.optional(ast) {
                    self.optional_marker(node.label(ast).span(ast).end, false);
                }
                return self.type_colon_before(node.element_type(ast).span(ast).start);
            }
            N::MethodDefinition(node) if node.kind(ast) == MethodDefinitionKind::Constructor => {
                return self.constructor(node.key(ast));
            }
            N::TsMethodDefinition(node) if node.kind(ast) == MethodDefinitionKind::Constructor => {
                return self.constructor(node.key(ast));
            }
            N::PropertyDefinition(node) if node.optional(ast) => {
                return self.optional_marker(node.key(ast).span(ast).end, node.computed(ast));
            }
            N::TsPropertySignature(node) if node.optional(ast) => {
                return self.optional_marker(node.key(ast).span(ast).end, node.computed(ast));
            }
            N::TsMethodSignature(node) if node.optional(ast) => {
                return self.optional_marker(node.key(ast).span(ast).end, node.computed(ast));
            }
            N::TsMethodDefinition(node) if node.optional(ast) => {
                return self.optional_marker(node.key(ast).span(ast).end, node.computed(ast));
            }
            N::FormalParameter(node) if node.optional(ast) => {
                return self.optional_marker(node.pattern(ast).span(ast).end, false);
            }
            _ => return,
        };
        // AST roles override lexer tags, including keyword-shaped names.
        // Parent nodes assign specific roles before leaves supply defaults.
        self.overrides.entry(identifier).or_insert(default);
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
        self.overrides.insert(span, Some(CaptureKind::BuiltinType));
    }
}
