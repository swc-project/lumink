//! Classify a spelling once. Lookahead reads only the discriminant and
//! the index of a possible closing token.

macro_rules! token_kinds {
    (words { $($word:ident => $spelling:literal,)* }
     keywords { $($keyword:ident => $name:literal,)* }
     symbols { $($symbol:ident $(=> $punctuation:literal)?,)* }) => {
        /// The scanner's classification before the parser assigns a role.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[non_exhaustive]
        pub enum Kind {
            Identifier,
            $($word,)*
            $($keyword,)*
            $($symbol,)*
            OtherOperator,
            Number,
            String,
            Escape,
            Dollar,
            InterpolatedName,
            InterpolationStart,
            InterpolationEnd,
            Error,
            Eof,
        }

        impl Kind {
            const WORDS: &[(&[u8], Kind)] = &[
                $(($spelling, Kind::$word),)*
                $(($name, Kind::$keyword),)*
            ];

            #[inline(never)]
            fn short_tail(text: &[u8]) -> Self {
                match text {
                    $($spelling => Self::$word,)*
                    $($name => Self::$keyword,)*
                    _ => Self::Identifier,
                }
            }

            // Only a few leading bytes need a second dispatch for operators.
            pub(super) fn start(byte: u8) -> Option<Self> {
                const START: [Option<Kind>; 256] = {
                    let mut table = [Some(Kind::Error); 256];
                    let mut i = 0u8;
                    while i <= b'~' {
                        table[i as usize] = match i {
                            _ if i.is_ascii_whitespace() => None,
                            b'\'' | b'"' => Some(Kind::String),
                            b'0'..=b'9' => Some(Kind::Number),
                            _ if super::is_letter(i) => Some(Kind::Identifier),
                            b'!'..=b'~' => Some(Kind::OtherOperator),
                            _ => Some(Kind::Error),
                        };
                        i += 1;
                    }
                    $($(table[$punctuation as usize] = Some(Kind::$symbol);)?)*
                    table
                };
                START[byte as usize]
            }

            pub(crate) fn is_word(self) -> bool {
                matches!(self, Self::Identifier $(| Self::$word)* $(| Self::$keyword)*)
            }

            pub(crate) fn is_keyword(self) -> bool {
                matches!(self, $(Self::$keyword)|*)
            }
        }
    };
}

impl Kind {
    #[inline]
    pub(super) fn word(tail: &[u8], len: usize) -> Self {
        if len > 10 || LENGTHS[tail[0] as usize] & (1 << len) == 0 {
            return Self::Identifier;
        }
        // Longer keywords and partial blocks share the scalar classifier.
        let Some(&bytes) = tail.first_chunk::<8>().filter(|_| len <= 8) else {
            return Self::short_tail(&tail[..len]);
        };
        let word = u64::from_le_bytes(bytes) & (u64::MAX >> (64 - len * 8));
        let (expected, kind) = KEYWORDS[slot(word)];
        if word == expected {
            kind
        } else {
            Self::Identifier
        }
    }
}

// Most identifiers cannot be keywords given their initial and length.
const LENGTHS: [u16; 256] = {
    let mut lengths = [0; 256];
    let mut i = 0;
    while i < Kind::WORDS.len() {
        let (word, _) = Kind::WORDS[i];
        lengths[word[0] as usize] |= 1 << word.len();
        i += 1;
    }
    lengths
};

// Multiplier chosen for the first eight bytes of the spellings below.
// Check uniqueness at compile time and compare the full word on lookup.
const fn slot(prefix: u64) -> usize {
    (prefix.wrapping_mul(0xf093_f277_d6df_e951) >> 56) as usize
}

const KEYWORDS: [(u64, Kind); 256] = {
    let mut table = [(0, Kind::Identifier); 256];
    let mut i = 0;
    while i < Kind::WORDS.len() {
        let (word, kind) = Kind::WORDS[i];
        i += 1;
        assert!(word.len() <= 10);
        if word.len() > 8 {
            continue;
        }
        let mut value = 0u64;
        let mut j = 0;
        while j < word.len() {
            value |= (word[j] as u64) << (8 * j);
            j += 1;
        }
        let index = slot(value);
        assert!(table[index].0 == 0, "Dart keyword collision");
        table[index] = (value, kind);
    }
    table
};

token_kinds! {
    words {
        Function => b"Function",
        Type => b"type",
        Out => b"out",
        Inout => b"inout",
        Underscore => b"_",
        Augment => b"augment",
        True => b"true",
        False => b"false",
        Null => b"null",
    }
    keywords {
        Abstract => b"abstract",
        As => b"as",
        Assert => b"assert",
        Async => b"async",
        Await => b"await",
        Base => b"base",
        Break => b"break",
        Case => b"case",
        Catch => b"catch",
        Class => b"class",
        Const => b"const",
        Continue => b"continue",
        Covariant => b"covariant",
        Default => b"default",
        Deferred => b"deferred",
        Do => b"do",
        Dynamic => b"dynamic",
        Else => b"else",
        Enum => b"enum",
        Export => b"export",
        Extends => b"extends",
        Extension => b"extension",
        External => b"external",
        Factory => b"factory",
        Final => b"final",
        Finally => b"finally",
        For => b"for",
        Get => b"get",
        Hide => b"hide",
        If => b"if",
        Implements => b"implements",
        Import => b"import",
        In => b"in",
        Interface => b"interface",
        Is => b"is",
        Late => b"late",
        Library => b"library",
        Mixin => b"mixin",
        New => b"new",
        Of => b"of",
        On => b"on",
        Operator => b"operator",
        Part => b"part",
        Required => b"required",
        Rethrow => b"rethrow",
        Return => b"return",
        Sealed => b"sealed",
        Set => b"set",
        Show => b"show",
        Static => b"static",
        Super => b"super",
        Switch => b"switch",
        Sync => b"sync",
        This => b"this",
        Throw => b"throw",
        Try => b"try",
        Typedef => b"typedef",
        Var => b"var",
        Void => b"void",
        When => b"when",
        While => b"while",
        With => b"with",
        Yield => b"yield",
    }
    symbols {
        Arrow,
        Eq => b'=',
        EqEq,
        NotEq,
        Bang => b'!',
        Question => b'?',
        Lt => b'<',
        Gt => b'>',
        LParen => b'(',
        RParen => b')',
        LBracket => b'[',
        RBracket => b']',
        LBrace => b'{',
        RBrace => b'}',
        Semicolon => b';',
        Comma => b',',
        Dot => b'.',
        NullDot,
        Cascade,
        NullCascade,
        Colon => b':',
        At => b'@',
        Hash => b'#',
        And,
        Or,
        Star => b'*',
    }
}

#[cfg(test)]
mod tests {
    use super::Kind;

    #[test]
    fn keywords_require_the_whole_spelling_even_near_eof() {
        for &(word, expected) in Kind::WORDS {
            let mut tail = word.to_vec();
            tail.extend(std::iter::repeat_n(b';', 12));
            for end in word.len()..=tail.len() {
                assert_eq!(Kind::word(&tail[..end], word.len()), expected, "{word:?}");
            }
            tail[word.len()..].fill(b'_');
            for len in word.len() + 1..=tail.len() {
                assert_eq!(Kind::word(&tail, len), Kind::Identifier, "{word:?}");
            }
        }
    }

    #[test]
    fn partial_words_match_the_scalar_classifier() {
        for &(word, _) in Kind::WORDS {
            let mut tail = [b' '; 12];
            for len in 1..word.len() {
                tail[len - 1] = word[len - 1];
                assert_eq!(Kind::word(&tail, len), Kind::short_tail(&word[..len]));
            }
            // A complete prefix can also belong to a different identifier.
            tail[word.len() - 1] = b'Z';
            assert_eq!(Kind::word(&tail, word.len()), Kind::Identifier, "{word:?}");
        }
    }
}
