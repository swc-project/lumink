//! Match the query's base identifier captures before the more specific role.

use lumink_core::{Capture, CaptureId};

use super::Projection;
use crate::parser::{Binding, Comment, CommentKind, EventKind, Role, Span, TokenKind as T};

macro_rules! captures {
    ($($kind:ident => $name:literal),+ $(,)?) => {
        #[derive(Clone, Copy)]
        enum Kind { $($kind),+ }
        pub(crate) const CAPTURES: &[&str] = &[$($name),+];
    };
}

captures! {
    Keyword => "keyword",
    Boolean => "boolean",
    Null => "constant.builtin",
    Number => "number",
    String => "string",
    Escape => "string.escape",
    Interpolation => "punctuation.special",
    Comment => "comment",
    Documentation => "comment.documentation",
    Operator => "operator",
    Bracket => "punctuation.bracket",
    Delimiter => "punctuation.delimiter",
    Type => "type",
    Parameter => "variable.parameter",
    Function => "function",
    Method => "function.method",
    Property => "property",
    Variable => "variable",
    Label => "label",
    Annotation => "attribute",
    Error => "error",
    TypeDefinition => "type.definition",
    Builtin => "variable.builtin",
    Definition => "keyword.definition",
    Import => "keyword.import",
    Return => "keyword.return",
    Modifier => "keyword.modifier",
    Conditional => "keyword.conditional",
    Coroutine => "keyword.coroutine",
    Exception => "keyword.exception",
    Repeat => "keyword.repeat",
    Symbol => "string.special.symbol",
    None => "none",
}

impl Kind {
    fn id(self) -> CaptureId {
        CaptureId(self as u32)
    }
}

pub(crate) struct Zed<'a> {
    source: &'a str,
    pub(crate) captures: Vec<Capture>,
}

impl<'a> Zed<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        Self {
            source,
            captures: Vec::new(),
        }
    }

    fn push(&mut self, range: Span, kind: Kind) {
        self.captures.push(Capture {
            range,
            kind: kind.id(),
        });
    }

    #[inline(never)]
    fn previous_token(&self) -> Option<&[u8]> {
        self.captures
            .iter()
            .rev()
            .find(|capture| {
                capture.kind != Kind::Comment.id() && capture.kind != Kind::Documentation.id()
            })
            .map(|capture| self.text(capture.range))
    }

    fn text(&self, span: Span) -> &[u8] {
        &self.source.as_bytes()[span.start as usize..span.end as usize]
    }

    #[inline]
    fn pair(&mut self, range: Span, first: Kind, second: Kind) {
        self.captures.extend([
            Capture {
                range,
                kind: first.id(),
            },
            Capture {
                range,
                kind: second.id(),
            },
        ]);
    }

    #[inline(never)]
    fn contextual(&mut self, event: EventKind, span: Span, token: T) {
        if matches!(token, T::Star | T::Bang | T::Of) && self.extend(span, token) {
            return;
        }
        match event {
            EventKind::Name(role) => self.contextual_name(role, span, token),
            EventKind::Error => self.push(span, Kind::Error),
            EventKind::String => self.push(span, Kind::String),
            EventKind::Escape => self.push(span, Kind::Escape),
            EventKind::Interpolation => self.pair(span, Kind::Interpolation, Kind::Bracket),
            _ => match token {
                T::Library
                    if span.start > 0
                        && self.source.as_bytes()[span.start as usize - 1] == b'.' =>
                {
                    self.pair(span, Kind::Variable, Kind::Builtin)
                }
                T::Library => self.pair(span, Kind::Import, Kind::Keyword),
                T::Is => self.pair(span, Kind::Operator, Kind::Definition),
                T::Super => self.pair(span, Kind::Function, Kind::Definition),
                T::Case => {
                    // Only a switch label introduces a case. In an if-case pattern,
                    // the keyword follows the expression being matched.
                    if matches!(self.previous_token(), Some(b"{" | b"}" | b":" | b";")) {
                        self.push(span, Kind::Definition);
                    }
                    self.push(span, Kind::Conditional);
                }
                T::Hash => {
                    let name = self.source.as_bytes()[span.end as usize..]
                        .iter()
                        .take_while(|b| {
                            b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'$')
                        })
                        .count() as u32;
                    self.push((span.start..span.end + name).into(), Kind::Symbol);
                }
                T::Star | T::Bang => self.push(span, Kind::Operator),
                T::Function => self.push(span, Kind::Definition),
                T::InterpolatedName => self.push(span, Kind::Builtin),
                T::Of
                | T::Identifier
                | T::Type
                | T::Out
                | T::Inout
                | T::Underscore
                | T::Augment => self.push(span, Kind::Keyword),
                T::Break => self.push(span, Kind::Exception),
                _ => unreachable!(),
            },
        }
        if token == T::Break && self.source.as_bytes().get(span.end as usize) == Some(&b';') {
            self.captures.last_mut().unwrap().range.end += 1;
        }
    }

    fn contextual_name(&mut self, role: Role, span: Span, token: T) {
        use Binding as B;
        use Role::{Declaration as Decl, *};

        match role {
            Method | Property | ConstructorTarget | Decl(B::Constructor) if token == T::New => {
                self.push(span, Kind::Definition);
            }
            Type if token == T::Function => {
                if self.receiver(span) {
                    self.pair(span, Kind::Variable, Kind::Type);
                    self.pair(span, Kind::Definition, Kind::Builtin);
                } else {
                    self.push(span, Kind::Definition);
                }
            }
            Type | Superclass | Decl(B::TypeParameter | B::TypeAlias | B::Operator) => {
                self.name(role, span)
            }
            _ => {
                self.name(role, span);
                self.builtin(span, token);
            }
        }
    }

    #[inline(never)]
    fn name(&mut self, role: Role, span: Span) {
        use Binding as B;
        use Role::{Declaration as Decl, *};

        let second = match role {
            Type if self.receiver(span) => Kind::Type,
            Type | Superclass | Decl(B::TypeParameter) => return self.push(span, Kind::Type),
            Decl(B::TypeAlias) => return self.pair(span, Kind::Type, Kind::TypeDefinition),
            Decl(B::Operator) => return self.push(span, Kind::Operator),
            Decl(B::Function | B::Method | B::Constructor) => Kind::Method,
            Decl(B::Class | B::Enum | B::Mixin | B::Extension | B::ConstructorType) => Kind::Type,
            Decl(B::Parameter | B::SuperParameter) | Label => Kind::Parameter,
            Decl(B::Label) | JumpTarget | PatternField => Kind::Label,
            Annotation | AnnotationMember => Kind::Annotation,
            Method | ThisMember
                if role == Method
                    || self.source.as_bytes().get(span.end as usize) == Some(&b'(') =>
            {
                return self
                    .captures
                    .extend(
                        [Kind::Variable, Kind::Property, Kind::Method].map(|kind| Capture {
                            range: span,
                            kind: kind.id(),
                        }),
                    );
            }
            Decl(B::Accessor | B::EnumMember) | Property | ConstructorTarget | ThisMember => {
                Kind::Property
            }
            Call | Value if self.type_name(span) => Kind::Type,
            Call => Kind::Function,
            _ => return self.push(span, Kind::Variable),
        };
        self.pair(span, Kind::Variable, second);
    }

    fn receiver(&self, span: Span) -> bool {
        // A capitalized receiver or constructor call also has an identifier capture.
        let bytes = self.source.as_bytes();
        matches!(bytes.get(span.end as usize), Some(b'.' | b'('))
            && bytes[span.start as usize].is_ascii_uppercase()
            && !matches!(self.previous_token(), Some(b"const" | b"new" | b"case"))
    }

    fn type_name(&self, span: Span) -> bool {
        if !matches!(
            self.source.as_bytes()[span.start as usize],
            b'A'..=b'Z' | b'_'
        ) {
            return false;
        }
        let text = self.text(span);
        let bytes = text.strip_prefix(b"_").unwrap_or(text);
        bytes.first().is_some_and(u8::is_ascii_uppercase)
            && bytes.iter().any(u8::is_ascii_lowercase)
    }

    fn builtin(&mut self, span: Span, token: T) {
        if matches!(
            token,
            T::Abstract
                | T::As
                | T::Covariant
                | T::Deferred
                | T::Dynamic
                | T::Export
                | T::External
                | T::Factory
                | T::Function
                | T::Get
                | T::Implements
                | T::Import
                | T::Interface
                | T::Library
                | T::Operator
                | T::Mixin
                | T::Part
                | T::Set
                | T::Static
                | T::Typedef
        ) {
            self.push(span, Kind::Builtin);
        }
    }

    // A multi-token query node spans its constituent leaves.
    fn extend(&mut self, span: Span, token: T) -> bool {
        let Some(last) = self.captures.last() else {
            return false;
        };
        if last.range.end != span.start && token != T::Of {
            return false;
        }
        let range = last.range;
        match token {
            T::Star
                if last.kind == Kind::Coroutine.id()
                    && matches!(self.text(range), b"async" | b"sync") => {}
            T::Of if last.kind == Kind::Keyword.id() && self.text(range) == b"part" => {}
            T::Bang if last.kind == Kind::Definition.id() && self.text(range) == b"is" => {
                if let Some([operator, _]) = self.captures.last_chunk_mut::<2>() {
                    operator.range.end = span.end;
                    return true;
                }
                return false;
            }
            _ => return false,
        }
        self.captures.last_mut().unwrap().range.end = span.end;
        true
    }
}

const LEXICAL: [Option<Kind>; 256] = token_table! {
    Some(Kind::Keyword);
    Import | Export | As | Show | Hide => Some(Kind::Import),
    Void | Late | Required | Extension | On | Class | Enum | Extends | In | New | With => Some(Kind::Definition),
    This => Some(Kind::Builtin),
    Return => Some(Kind::Return),
    Async | Sync | Await | Yield => Some(Kind::Coroutine),
    Const | Final | Abstract | Covariant | External | Static | Base | Sealed => Some(Kind::Modifier),
    If | Else | Switch | Default | When => Some(Kind::Conditional),
    Try | Throw | Catch | Finally | Rethrow => Some(Kind::Exception),
    Do | While | Continue | For => Some(Kind::Repeat),
    True | False => Some(Kind::Boolean),
    Null => Some(Kind::Null),
    Number => Some(Kind::Number),
    Identifier | Function | Type | Out | Inout | Underscore | Augment | InterpolatedName | Error | String => None,
    Escape => Some(Kind::Escape),
    LParen | RParen | LBracket | RBracket | LBrace | RBrace => Some(Kind::Bracket),
    Semicolon | Comma | Dot => Some(Kind::Delimiter),
    At => Some(Kind::Annotation),
    Colon | Arrow | Eq | EqEq | NotEq | Question | Lt | Gt | NullDot | Cascade | NullCascade | And | Or | OtherOperator => Some(Kind::Operator),
    Library | Is | Super | Case | Hash | Star | Bang | Of | Break | Dollar | InterpolationStart | InterpolationEnd => None,
};

impl Projection for Zed<'_> {
    fn reserve(&mut self, tokens: usize) {
        self.captures.reserve_exact(tokens + tokens / 2);
    }

    fn comment(&mut self, comment: Comment) {
        let kind = match comment.kind {
            CommentKind::ScriptTag => return,
            CommentKind::DocumentationLine | CommentKind::DocumentationBlock => Kind::Documentation,
            CommentKind::Line | CommentKind::Block => Kind::Comment,
        };
        self.push(comment.span, kind);
    }

    #[inline]
    fn simple(&mut self, token: T, span: Span, assigned: Option<EventKind>) -> bool {
        match assigned {
            Some(EventKind::Name(role)) if token == T::Identifier => self.name(role, span),
            Some(EventKind::Name(_) | EventKind::Error) => return false,
            _ => match LEXICAL[token as usize] {
                Some(style) => self.push(span, style),
                None => return false,
            },
        }
        true
    }

    fn leaf(&mut self, kind: EventKind, span: Span, token: T, _: bool) {
        self.contextual(kind, span, token);
    }

    fn string(&mut self, span: Span) -> usize {
        self.push(span, Kind::String);
        self.captures.len() - 1
    }

    fn interpolation(&mut self, span: Span) -> usize {
        let index = self.captures.len();
        self.push(span, Kind::None);
        self.push((span.start..span.start + 1).into(), Kind::Interpolation);
        if span.end > span.start + 1 {
            let brace = (span.start + 1..span.end).into();
            self.push(brace, Kind::Interpolation);
            self.push(brace, Kind::Bracket);
        }
        index
    }

    fn end(&mut self, index: usize, end: u32) {
        self.captures[index].range.end = end;
    }

    fn shorthand(&mut self, span: Span) {
        self.push(span, Kind::Variable);
    }
}
