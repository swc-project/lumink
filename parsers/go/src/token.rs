//! Physical token kinds. Spelling and source positions live on [`crate::Token`].

/// A token grouped for consumers that work on classes of terminals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TokenGroup {
    Invalid,
    Comment,
    Keyword(Keyword),
    Operator(Operator),
    Literal(LitKind),
}

// Generate the flat grammar alphabet and the grouped view together so
// lookahead needs only one byte per terminal.
macro_rules! terminals {
    (Literal { $($lit:ident),+ $(,)? } $($(#[$attr:meta])* $kind:ident { $($text:literal => $variant:ident),+ $(,)? })+) => {
        /// Identifiers and the five kinds of basic literals in Go.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum LitKind { $($lit),+ }

        impl From<LitKind> for TokenKind {
            fn from(value: LitKind) -> Self {
                match value { $(LitKind::$lit => Self::$lit),+ }
            }
        }

        /// The lexical kind of a physical or inserted token.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        pub enum TokenKind {
            Invalid, Comment, $($lit,)+
            $($($variant,)+)+
        }

        impl TokenKind {
            /// Every terminal in discriminant order, for building lookup tables.
            pub const ALL: &[Self] = &[
                Self::Invalid, Self::Comment, $(Self::$lit,)+
                $($(Self::$variant,)+)+
            ];

            /// Recover the lexical category and the terminal within that category.
            pub const fn group(self) -> TokenGroup {
                match self {
                    Self::Comment => TokenGroup::Comment,
                    Self::Invalid => TokenGroup::Invalid,
                    $(Self::$lit => TokenGroup::Literal(LitKind::$lit),)+
                    $($(Self::$variant => TokenGroup::$kind($kind::$variant),)+)+
                }
            }
        }

        $(
            $(#[$attr])*
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            pub enum $kind { $($variant),+ }

            impl $kind {
                pub(crate) const SPELLINGS: &[(&[u8], Self)] = &[$(($text, Self::$variant)),+];
                #[inline]
                pub(crate) const fn from_bytes(text: &[u8]) -> Option<Self> {
                    match text {
                        $($text => Some(Self::$variant),)+
                        _ => None,
                    }
                }
            }

            impl From<$kind> for TokenKind {
                fn from(value: $kind) -> Self {
                    match value { $($kind::$variant => Self::$variant),+ }
                }
            }
        )+
    };
}

terminals! {
    Literal { Ident, Integer, Float, Imag, Rune, String }

    /// The reserved words in the Go specification.
    Keyword {
        b"break" => Break, b"case" => Case, b"chan" => Chan, b"const" => Const,
        b"continue" => Continue, b"default" => Default, b"defer" => Defer, b"else" => Else,
        b"fallthrough" => Fallthrough, b"for" => For, b"func" => Func, b"go" => Go,
        b"goto" => Goto, b"if" => If, b"import" => Import, b"interface" => Interface,
        b"map" => Map, b"package" => Package, b"range" => Range, b"return" => Return,
        b"select" => Select, b"struct" => Struct, b"switch" => Switch, b"type" => Type,
        b"var" => Var,
    }

    /// Operators and punctuation, including explicit semicolons.
    Operator {
        b"+" => Add, b"-" => Sub, b"*" => Star, b"/" => Quo, b"%" => Rem,
        b"&" => And, b"|" => Or, b"^" => Xor, b"&^" => AndNot, b"<<" => Shl, b">>" => Shr,
        b"&&" => AndAnd, b"||" => OrOr, b"!" => Not, b"~" => Tilde, b"<-" => Arrow,
        b"==" => Equal, b"!=" => NotEqual, b"<" => Less, b">" => Greater,
        b"<=" => LessEqual, b">=" => GreaterEqual,
        b"=" => Assign, b":=" => Define, b"++" => Inc, b"--" => Dec,
        b"+=" => AddAssign, b"-=" => SubAssign, b"*=" => MulAssign, b"/=" => QuoAssign,
        b"%=" => RemAssign, b"&=" => AndAssign, b"|=" => OrAssign, b"^=" => XorAssign,
        b"&^=" => AndNotAssign, b"<<=" => ShlAssign, b">>=" => ShrAssign,
        b"(" => ParenLeft, b")" => ParenRight, b"[" => BracketLeft, b"]" => BracketRight,
        b"{" => BraceLeft, b"}" => BraceRight, b"," => Comma, b":" => Colon,
        b";" => Semicolon, b"." => Dot, b"..." => Ellipsis,
    }
}

// Index both the scanner and expression parser's decisions by terminal.
// The table is generated in discriminant order, just like TokenKind::ALL.
#[derive(Clone, Copy)]
struct Properties {
    precedence: u8,
    ends_statement: bool,
}

const PROPERTIES: [Properties; TokenKind::ALL.len()] = {
    use TokenKind::*;
    let mut table = [Properties {
        precedence: 0,
        ends_statement: false,
    }; TokenKind::ALL.len()];
    let mut i = 0;
    while i < table.len() {
        let kind = TokenKind::ALL[i];
        let precedence = match kind {
            Star | Quo | Rem | Shl | Shr | And | AndNot => 5,
            Add | Sub | Or | Xor => 4,
            Equal | NotEqual | Less | LessEqual | Greater | GreaterEqual => 3,
            AndAnd => 2,
            OrOr => 1,
            _ => 0,
        };
        let ends_statement = matches!(
            kind,
            Ident
                | String
                | Rune
                | Integer
                | Float
                | Imag
                | Break
                | Continue
                | Fallthrough
                | Return
                | Inc
                | Dec
                | ParenRight
                | BracketRight
                | BraceRight
        );
        table[i] = Properties {
            precedence,
            ends_statement,
        };
        i += 1;
    }
    table
};

impl TokenKind {
    /// Binary operator precedence, or zero for a non-binary token.
    pub fn precedence(self) -> u8 {
        PROPERTIES[self as usize].precedence
    }

    pub(crate) fn ends_statement(self) -> bool {
        PROPERTIES[self as usize].ends_statement
    }
}
