//! Syntax captures from Ruff tokens and AST roles.

use std::collections::HashMap;

use lumink_core::{Capture, CaptureId};
use ruff_python_ast::{
    Decorator, Expr, FString, InterpolatedStringElement, ModModule, Pattern, Stmt, TString,
    TypeParam,
    token::{Token, TokenKind},
};
use ruff_text_size::{Ranged, TextRange, TextSize};

macro_rules! captures {
    ($($name:ident => $value:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Eq, PartialEq)]
        #[repr(u32)]
        enum Kind { $($name),+ }
        impl Kind {
            const ALL: &[Self] = &[$(Self::$name),+];
        }
        pub(super) const CAPTURE_NAMES: &[&str] = &[$($value),+];
    };
}

captures! {
    Variable => "variable",
    Property => "property",
    Class => "type.class",
    Constant => "constant",
    Type => "type",
    Comment => "comment",
    String => "string",
    Escape => "string.escape",
    FunctionCall => "function.call",
    MethodCall => "function.method.call",
    Decorator => "function.decorator",
    DecoratorCall => "function.decorator.call",
    FunctionDefinition => "function.definition",
    Parameter => "variable.parameter",
    KeywordArgument => "function.kwargs",
    ClassDefinition => "type.class.definition",
    ClassInheritance => "type.class.inheritance",
    ClassCall => "type.class.call",
    BuiltinFunction => "function.builtin",
    Boolean => "boolean",
    BuiltinConstant => "constant.builtin",
    Number => "number",
    SpecialVariable => "variable.special",
    Delimiter => "punctuation.delimiter",
    Bracket => "punctuation.bracket",
    SpecialPunctuation => "punctuation.special",
    DocString => "string.doc",
    Operator => "operator",
    KeywordOperator => "keyword.operator",
    Keyword => "keyword",
    DefinitionKeyword => "keyword.definition",
    BuiltinAttribute => "attribute.builtin",
    SpecialAttribute => "attribute.special",
    BuiltinType => "type.builtin",
    BuiltinClass => "type.class.builtin",
    Embedded => "embedded",
    Constructor => "function.method.constructor",
}

/// Identifier roles share a range. Their capture IDs follow query precedence,
/// so visiting set bits emits each role once in the required order.
#[derive(Clone, Copy, Default)]
struct KindSet(u64);

impl KindSet {
    fn contains(self, kind: Kind) -> bool {
        self.0 & (1 << kind as u32) != 0
    }

    fn insert(&mut self, kind: Kind) {
        self.0 |= 1 << kind as u32;
    }

    fn iter(mut self) -> impl Iterator<Item = Kind> {
        std::iter::from_fn(move || {
            if self.0 == 0 {
                return None;
            }
            let index = self.0.trailing_zeros() as usize;
            self.0 &= self.0 - 1;
            Some(Kind::ALL[index])
        })
    }
}

const _: () = assert!(Kind::ALL.len() <= u64::BITS as usize);

#[derive(Clone, Copy)]
enum Override {
    Roles(KindSet),
    Suppressed,
}

pub(super) struct Projection<'a> {
    source: &'a str,
    tokens: &'a [Token],
    overrides: HashMap<TextRange, Override>,
    enclosures: HashMap<TextSize, TextRange>,
}

impl Projection<'_> {
    pub(super) fn finish(self) -> Vec<Capture> {
        let Self {
            source,
            tokens,
            overrides,
            enclosures,
        } = self;
        let mut captures = Vec::new();
        let mut string_end = TextSize::default();
        for (i, &token) in tokens.iter().enumerate() {
            let range = token.range();
            // Emit enclosing captures before the first token they cover.
            match token.kind() {
                TokenKind::FStringStart | TokenKind::TStringStart => {
                    if let Some(&string) = enclosures.get(&range.start()) {
                        push(&mut captures, string, Kind::String);
                        string_end = string_end.max(string.end());
                    }
                }
                TokenKind::Lbrace => {
                    if let Some(&field) = enclosures.get(&range.start()) {
                        push(&mut captures, field, Kind::Embedded);
                    }
                }
                TokenKind::Is | TokenKind::Not => {
                    if let Some(&next) = tokens.get(i + 1)
                        && matches!(
                            (token.kind(), next.kind()),
                            (TokenKind::Is, TokenKind::Not) | (TokenKind::Not, TokenKind::In)
                        )
                        && source
                            .get(usize::from(token.end())..usize::from(next.start()))
                            .is_some_and(|gap| {
                                !gap.is_empty() && gap.chars().all(char::is_whitespace)
                            })
                    {
                        push(
                            &mut captures,
                            TextRange::new(token.start(), next.end()),
                            Kind::KeywordOperator,
                        );
                    }
                }
                _ => {}
            }
            let mut roles = match overrides.get(&range) {
                Some(Override::Suppressed) => continue,
                Some(Override::Roles(roles)) => *roles,
                None => KindSet::default(),
            };
            let lexical = lexical_kind(
                token.kind(),
                source.get(range_to_usize(range)).unwrap_or(""),
            );
            if let Some(kind) = lexical {
                match token.kind() {
                    TokenKind::Identifier => {
                        roles.insert(Kind::Variable);
                        if matches!(kind, Kind::Constant | Kind::BuiltinClass) {
                            roles.insert(Kind::Class);
                        }
                        roles.insert(kind);
                    }
                    TokenKind::At if roles.contains(Kind::Decorator) => {}
                    // Ruff splits interpolated strings into lexical fragments.
                    // Keep them as a fallback only when recovery lost the AST.
                    TokenKind::FStringStart
                    | TokenKind::FStringMiddle
                    | TokenKind::FStringEnd
                    | TokenKind::TStringStart
                    | TokenKind::TStringMiddle
                    | TokenKind::TStringEnd
                        if range.end() <= string_end => {}
                    _ => {
                        if kind == Kind::DefinitionKeyword {
                            push(&mut captures, range, Kind::Keyword);
                        }
                        push(&mut captures, range, kind);
                    }
                }
            }
            for role in roles.iter() {
                push(&mut captures, range, role);
            }
            if lexical == Some(Kind::String)
                && !token
                    .string_flags()
                    .is_some_and(|flags| flags.is_raw_string())
            {
                string_escapes(&mut captures, source, range);
            }
        }
        captures
    }
}

fn range_to_usize(range: TextRange) -> std::ops::Range<usize> {
    u32::from(range.start()) as usize..u32::from(range.end()) as usize
}

fn push(captures: &mut Vec<Capture>, range: TextRange, kind: Kind) {
    if !range.is_empty() {
        captures.push(Capture {
            range: (u32::from(range.start())..u32::from(range.end())).into(),
            kind: CaptureId(kind as u32),
        });
    }
}

fn lexical_kind(kind: TokenKind, text: &str) -> Option<Kind> {
    use TokenKind as T;
    Some(match kind {
        T::Identifier => identifier_kind(text),
        T::Comment => Kind::Comment,
        T::String
        | T::FStringStart
        | T::FStringMiddle
        | T::FStringEnd
        | T::TStringStart
        | T::TStringMiddle
        | T::TStringEnd => Kind::String,
        T::Int | T::Float | T::Complex => Kind::Number,
        T::True | T::False => Kind::Boolean,
        T::None | T::Ellipsis => Kind::BuiltinConstant,
        T::Dot | T::Comma | T::Colon => Kind::Delimiter,
        T::Lpar | T::Rpar | T::Lsqb | T::Rsqb | T::Lbrace | T::Rbrace => Kind::Bracket,
        T::And | T::In | T::Is | T::Not | T::Or => Kind::KeywordOperator,
        T::Async | T::Def | T::Class | T::Lambda => Kind::DefinitionKeyword,
        T::Semi => return None,
        _ if kind.is_keyword() => Kind::Keyword,
        _ if kind.is_operator() || matches!(kind, T::ColonEqual | T::AtEqual | T::Rarrow) => {
            Kind::Operator
        }
        _ => return None,
    })
}

fn identifier_kind(name: &str) -> Kind {
    if builtin_class(name) {
        return Kind::BuiltinClass;
    }
    let name = name.trim_start_matches('_');
    if name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && name
            .bytes()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == b'_')
    {
        return Kind::Constant;
    }
    if name.as_bytes().first().is_some_and(u8::is_ascii_uppercase)
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Kind::Class;
    }
    Kind::Variable
}

fn builtin_type(name: &str) -> bool {
    matches!(
        name,
        "bool"
            | "bytearray"
            | "bytes"
            | "complex"
            | "dict"
            | "float"
            | "frozenset"
            | "frozendict"
            | "int"
            | "list"
            | "memoryview"
            | "object"
            | "range"
            | "set"
            | "slice"
            | "str"
            | "tuple"
    )
}

fn builtin_function(name: &str) -> bool {
    matches!(
        name,
        "abs"
            | "aiter"
            | "all"
            | "anext"
            | "any"
            | "ascii"
            | "bin"
            | "bool"
            | "breakpoint"
            | "bytearray"
            | "bytes"
            | "callable"
            | "chr"
            | "classmethod"
            | "compile"
            | "complex"
            | "delattr"
            | "dict"
            | "dir"
            | "divmod"
            | "enumerate"
            | "eval"
            | "exec"
            | "filter"
            | "float"
            | "format"
            | "frozenset"
            | "getattr"
            | "globals"
            | "hasattr"
            | "hash"
            | "help"
            | "hex"
            | "id"
            | "input"
            | "int"
            | "isinstance"
            | "issubclass"
            | "iter"
            | "len"
            | "list"
            | "locals"
            | "map"
            | "max"
            | "memoryview"
            | "min"
            | "next"
            | "object"
            | "oct"
            | "open"
            | "ord"
            | "pow"
            | "print"
            | "property"
            | "range"
            | "repr"
            | "reversed"
            | "round"
            | "set"
            | "setattr"
            | "sentinel"
            | "slice"
            | "sorted"
            | "staticmethod"
            | "str"
            | "sum"
            | "super"
            | "tuple"
            | "type"
            | "vars"
            | "zip"
            | "__import__"
    )
}

fn builtin_class(name: &str) -> bool {
    matches!(
        name,
        "BaseException"
            | "Exception"
            | "ArithmeticError"
            | "BufferError"
            | "LookupError"
            | "AssertionError"
            | "AttributeError"
            | "EOFError"
            | "FloatingPointError"
            | "GeneratorExit"
            | "ImportError"
            | "ModuleNotFoundError"
            | "IndexError"
            | "KeyError"
            | "KeyboardInterrupt"
            | "MemoryError"
            | "NameError"
            | "NotImplementedError"
            | "OSError"
            | "OverflowError"
            | "RecursionError"
            | "ReferenceError"
            | "RuntimeError"
            | "StopIteration"
            | "StopAsyncIteration"
            | "SyntaxError"
            | "IndentationError"
            | "TabError"
            | "SystemError"
            | "SystemExit"
            | "TypeError"
            | "UnboundLocalError"
            | "UnicodeError"
            | "UnicodeEncodeError"
            | "UnicodeDecodeError"
            | "UnicodeTranslateError"
            | "ValueError"
            | "ZeroDivisionError"
            | "EnvironmentError"
            | "IOError"
            | "WindowsError"
            | "BlockingIOError"
            | "ChildProcessError"
            | "ConnectionError"
            | "BrokenPipeError"
            | "ConnectionAbortedError"
            | "ConnectionRefusedError"
            | "ConnectionResetError"
            | "FileExistsError"
            | "FileNotFoundError"
            | "InterruptedError"
            | "IsADirectoryError"
            | "NotADirectoryError"
            | "PermissionError"
            | "ProcessLookupError"
            | "TimeoutError"
            | "ExceptionGroup"
            | "BaseExceptionGroup"
            | "Warning"
            | "UserWarning"
            | "DeprecationWarning"
            | "PendingDeprecationWarning"
            | "SyntaxWarning"
            | "RuntimeWarning"
            | "FutureWarning"
            | "ImportWarning"
            | "UnicodeWarning"
            | "EncodingWarning"
            | "BytesWarning"
            | "ResourceWarning"
    )
}

fn special_attribute(name: &str) -> bool {
    matches!(
        name,
        "__all__"
            | "__annotations__"
            | "__bases__"
            | "__builtins__"
            | "__class__"
            | "__closure__"
            | "__code__"
            | "__debug__"
            | "__defaults__"
            | "__dict__"
            | "__doc__"
            | "__file__"
            | "__func__"
            | "__globals__"
            | "__kwdefaults__"
            | "__match_args__"
            | "__members__"
            | "__metaclass__"
            | "__methods__"
            | "__module__"
            | "__mro__"
            | "__mro_entries__"
            | "__name__"
            | "__qualname__"
            | "__post_init__"
            | "__self__"
            | "__signature__"
            | "__slots__"
            | "__subclasses__"
            | "__version__"
            | "__weakref__"
            | "__wrapped__"
            | "__classcell__"
            | "__spec__"
            | "__path__"
            | "__package__"
            | "__future__"
            | "__traceback__"
    )
}

pub(super) struct Collector<'a> {
    source: &'a str,
    tokens: &'a [Token],
    overrides: HashMap<TextRange, Override>,
    enclosures: HashMap<TextSize, TextRange>,
    annotation_depth: usize,
}

impl<'a> Collector<'a> {
    pub(super) fn new(module: Option<&ModModule>, tokens: &'a [Token], source: &'a str) -> Self {
        #[cfg(test)]
        crate::collect::syntax_started();
        let mut collector = Self {
            source,
            tokens,
            overrides: HashMap::new(),
            enclosures: HashMap::new(),
            annotation_depth: 0,
        };
        if let Some(module) = module {
            collector.first_docstrings(&module.body);
        }
        collector
    }

    pub(super) fn into_projection(self) -> Projection<'a> {
        let Self {
            source,
            tokens,
            overrides,
            enclosures,
            ..
        } = self;
        Projection {
            source,
            tokens,
            overrides,
            enclosures,
        }
    }

    fn set(&mut self, range: TextRange, kind: Kind) {
        if range.is_empty() {
            return;
        }
        let entry = self
            .overrides
            .entry(range)
            .or_insert(Override::Roles(KindSet::default()));
        if let Override::Roles(roles) = entry {
            roles.insert(kind);
        }
    }

    fn suppress(&mut self, range: TextRange) {
        self.overrides.insert(range, Override::Suppressed);
    }

    fn string_statement(&mut self, stmt: &Stmt) -> bool {
        if let Stmt::Expr(expr) = stmt
            && let Expr::StringLiteral(string) = expr.value.as_ref()
        {
            for part in string.value.iter() {
                self.set(part.range(), Kind::DocString);
            }
            return true;
        }
        false
    }

    fn first_docstrings(&mut self, body: &[Stmt]) {
        for stmt in body {
            if !self.string_statement(stmt) {
                break;
            }
        }
    }

    fn decorator_target(&mut self, expr: &Expr, call: bool) {
        let kind = if call {
            Kind::DecoratorCall
        } else {
            Kind::Decorator
        };
        match expr {
            Expr::Name(name) => self.set(name.range(), kind),
            Expr::Attribute(attr) => {
                if let Expr::Name(name) = attr.value.as_ref() {
                    self.set(name.range(), kind);
                }
                self.set(attr.attr.range(), kind);
            }
            _ => {}
        }
    }
}

impl crate::walk::Pass for Collector<'_> {
    fn body(&mut self, body: &[Stmt]) {
        let mut after_assignment = false;
        for stmt in body {
            if after_assignment && self.string_statement(stmt) {
                continue;
            }
            after_assignment = matches!(stmt, Stmt::Assign(_) | Stmt::TypeAlias(_));
        }
    }

    fn stmt(&mut self, stmt: &Stmt) {
        match stmt {
            Stmt::FunctionDef(function) => {
                self.set(function.name.range(), Kind::FunctionDefinition);
                for parameter in function.parameters.iter() {
                    let name = parameter.name();
                    let special = !parameter.is_variadic()
                        && parameter.default().is_none()
                        && parameter.annotation().is_none()
                        && matches!(name.as_str(), "self" | "cls");
                    self.set(name.range(), Kind::Parameter);
                    if special {
                        self.set(name.range(), Kind::SpecialVariable);
                    }
                }
                self.first_docstrings(&function.body);
            }
            Stmt::ClassDef(class) => {
                self.set(class.name.range(), Kind::ClassDefinition);
                self.first_docstrings(&class.body);
                // The constructor capture belongs to the attribute docstring
                // query and only matches an initializer documenting a field.
                for stmt in &class.body {
                    if let Stmt::FunctionDef(method) = stmt
                        && method.name.as_str() == "__init__"
                        && method.body.windows(2).any(|pair| {
                            matches!(&pair[0], Stmt::Assign(_))
                                && matches!(&pair[1], Stmt::Expr(expr) if expr.value.is_string_literal_expr())
                        })
                    {
                        self.set(method.name.range(), Kind::Constructor);
                    }
                }
                if let Some(arguments) = &class.arguments {
                    for arg in &arguments.args {
                        if let Expr::Name(name) = arg {
                            self.set(name.range(), Kind::ClassInheritance);
                        }
                    }
                }
            }
            Stmt::TypeAlias(alias) => {
                self.set(alias.name.range(), Kind::Type);
                crate::walk::syntax_annotation(self, &alias.value);
            }
            Stmt::ImportFrom(import) if import.level == 0 => {
                if let Some(module) = &import.module
                    && module.as_str() == "__future__"
                {
                    self.suppress(module.range());
                }
            }
            _ => {}
        }
    }

    fn enter_annotation(&mut self) {
        self.annotation_depth += 1;
    }

    fn exit_annotation(&mut self) {
        self.annotation_depth -= 1;
    }

    fn decorator(&mut self, decorator: &Decorator) {
        let start = u32::from(decorator.range.start()) as usize;
        let at = TextRange::new(
            decorator.range.start(),
            decorator.range.start() + TextSize::new(1),
        );
        let target = match &decorator.expression {
            Expr::Call(call) => {
                self.decorator_target(&call.func, true);
                call.func.as_ref()
            }
            expr => {
                self.decorator_target(expr, false);
                expr
            }
        };
        let builtin = matches!(&decorator.expression, Expr::Name(name) if matches!(name.id.as_str(), "classmethod" | "staticmethod" | "property"));
        if self.source.as_bytes().get(start) == Some(&b'@') {
            self.set(at, Kind::Decorator);
            if builtin {
                self.set(at, Kind::BuiltinAttribute);
            }
        }
        if builtin && let Expr::Name(name) = target {
            self.set(name.range(), Kind::BuiltinAttribute);
        }
    }

    fn expr(&mut self, expr: &Expr) {
        match expr {
            Expr::StringLiteral(value) if self.annotation_depth != 0 => {
                for part in value.value.iter() {
                    self.set(part.range(), Kind::Type);
                }
            }
            Expr::Name(name) if self.annotation_depth != 0 => {
                self.set(name.range(), Kind::Type);
                if builtin_type(name.id.as_str()) {
                    self.set(name.range(), Kind::BuiltinType);
                }
            }
            Expr::Attribute(attr) => {
                self.set(attr.attr.range(), Kind::Property);
                if special_attribute(attr.attr.as_str()) {
                    self.set(attr.attr.range(), Kind::SpecialAttribute);
                }
                if let Expr::Name(name) = attr.value.as_ref()
                    && matches!(name.id.as_str(), "self" | "cls")
                {
                    self.set(name.range(), Kind::SpecialVariable);
                }
                if matches!(attr.attr.as_str(), "self" | "cls") {
                    self.set(attr.attr.range(), Kind::SpecialVariable);
                }
            }
            Expr::Call(call) => {
                for keyword in &call.arguments.keywords {
                    if let Some(name) = &keyword.arg {
                        self.set(name.range(), Kind::KeywordArgument);
                    }
                }
                if let Expr::Name(function) = call.func.as_ref() {
                    let args = &call.arguments.args;
                    if function.id.as_str() == "isinstance"
                        && args.len() >= 2
                        && let Expr::Name(name) = &args[1]
                    {
                        self.set(name.range(), Kind::Type);
                    }
                    if function.id.as_str() == "issubclass" && args.len() >= 2 {
                        for arg in &args[..2] {
                            if let Expr::Name(name) = arg {
                                self.set(name.range(), Kind::Type);
                            }
                        }
                    }
                }
                match call.func.as_ref() {
                    Expr::Name(name) => {
                        let text = name.id.as_str();
                        self.set(name.range(), Kind::FunctionCall);
                        if builtin_type(text) {
                            self.set(name.range(), Kind::BuiltinType);
                        }
                        if builtin_function(text) {
                            self.set(name.range(), Kind::BuiltinFunction);
                        } else if identifier_kind(text) != Kind::Variable {
                            self.set(name.range(), Kind::ClassCall);
                        }
                    }
                    Expr::Attribute(attr) => self.set(attr.attr.range(), Kind::MethodCall),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn type_param(&mut self, parameter: &TypeParam) {
        self.set(parameter.name().range(), Kind::Type);
        if let Some(default) = parameter.default() {
            crate::walk::syntax_annotation(self, default);
        }
        if let TypeParam::TypeVar(var) = parameter
            && let Some(Expr::Tuple(constraints)) = var.bound.as_deref()
        {
            for item in &constraints.elts {
                if let Expr::Name(name) = item {
                    self.set(name.range(), Kind::Type);
                }
            }
        }
    }

    fn pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::MatchAs(node) if node.pattern.is_none() && node.name.is_none() => {
                self.suppress(node.range);
            }
            Pattern::MatchStar(node) if node.name.is_none() && !node.range.is_empty() => {
                let end = node.range.end();
                self.suppress(TextRange::new(end - TextSize::new(1), end));
            }
            _ => {}
        }
    }

    fn f_string(&mut self, string: &FString) {
        self.enclosures.insert(string.start(), string.range());
    }

    fn t_string(&mut self, string: &TString) {
        self.enclosures.insert(string.start(), string.range());
    }

    fn interpolation(&mut self, element: &InterpolatedStringElement) {
        if let InterpolatedStringElement::Interpolation(interpolation) = element {
            let range = interpolation.range;
            if interpolation.conversion.to_byte().is_some() {
                let limit = interpolation
                    .format_spec
                    .as_ref()
                    .map_or(range.end(), |spec| spec.range.start());
                let first = self
                    .tokens
                    .partition_point(|token| token.start() < interpolation.expression.end());
                for pair in self.tokens[first..].windows(2) {
                    if pair[0].start() >= limit {
                        break;
                    }
                    if pair[0].kind() == TokenKind::Exclamation
                        && pair[1].kind() == TokenKind::Identifier
                    {
                        self.suppress(pair[1].range());
                        break;
                    }
                }
            }
            // Nested fields in format specifiers use ordinary bracket captures.
            if let Some(spec) = &interpolation.format_spec {
                for nested in &spec.elements {
                    if let InterpolatedStringElement::Interpolation(field) = nested {
                        self.suppress(field.range);
                    }
                }
            }
            if matches!(self.overrides.get(&range), Some(Override::Suppressed)) {
                return;
            }
            let start = u32::from(range.start()) as usize;
            let end = u32::from(range.end()) as usize;
            if self.source.as_bytes().get(start) == Some(&b'{') {
                self.enclosures.insert(range.start(), range);
                self.set(
                    TextRange::new(range.start(), range.start() + TextSize::new(1)),
                    Kind::SpecialPunctuation,
                );
            }
            if end > start && self.source.as_bytes().get(end - 1) == Some(&b'}') {
                self.set(
                    TextRange::new(range.end() - TextSize::new(1), range.end()),
                    Kind::SpecialPunctuation,
                );
            }
        }
    }
}

fn string_escapes(captures: &mut Vec<Capture>, source: &str, range: TextRange) {
    let Some(text) = source.get(range_to_usize(range)) else {
        return;
    };
    let bytes = text.as_bytes();
    let mut cursor = 0;
    while cursor < bytes.len() {
        if bytes[cursor] != b'\\' {
            cursor += 1;
            continue;
        }
        let remaining = &bytes[cursor + 1..];
        let length = match remaining {
            [b'\r', b'\n', ..] => Some(2),
            [
                b'\n' | b'\r' | b'\\' | b'\'' | b'"' | b'a' | b'b' | b'f' | b'n' | b'r' | b't'
                | b'v',
                ..,
            ] => Some(1),
            [b'0'..=b'7', ..] => Some(
                remaining
                    .iter()
                    .take(3)
                    .take_while(|c| matches!(c, b'0'..=b'7'))
                    .count(),
            ),
            [b'x', tail @ ..] if has_hex(tail, 2) => Some(3),
            [b'u', tail @ ..] if has_hex(tail, 4) => Some(5),
            [b'U', tail @ ..] if has_hex(tail, 8) => Some(9),
            [b'N', b'{', tail @ ..] => tail.iter().position(|&c| c == b'}').map(|index| index + 3),
            _ => None,
        };
        if let Some(length) = length {
            let start = range.start() + TextSize::new(cursor as u32);
            let end = start + TextSize::new((length + 1) as u32);
            push(captures, TextRange::new(start, end), Kind::Escape);
            cursor += length + 1;
        } else {
            cursor += 1;
        }
    }
}

fn has_hex(bytes: &[u8], count: usize) -> bool {
    bytes
        .get(..count)
        .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
}
