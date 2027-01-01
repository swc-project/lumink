//! WXS includes JavaScript rules directly under the WXML root.
use super::{Fragment, Lexeme, Role, Sink, Syntax, Token, scope, statements};
use std::ops::Range;

pub(crate) fn wxs<'s, P, S: Sink<P>>(
    source: &'s str,
    range: Range<usize>,
    sink: &mut S,
    wrap: impl Fn(Fragment<'s>) -> P,
) {
    if !S::SCOPES {
        return statements(Syntax::Js, source, range, sink, wrap);
    }
    let mut script = Script {
        source,
        sink: sink.region(0, wrap),
        exports: 0,
    };
    statements(
        Syntax::Js,
        source,
        range,
        &mut script,
        std::convert::identity,
    );
}

struct Script<'s, S> {
    source: &'s str,
    sink: S,
    exports: usize,
}

impl<'s, S: Sink<Fragment<'s>>> Sink<Fragment<'s>> for Script<'s, S> {
    const SCOPES: bool = S::SCOPES;

    fn token(&mut self, mut part: Fragment<'s>, range: Range<usize>) {
        use Lexeme::*;
        let Role::Code(Token(_, kind)) = part.0 else {
            return self.sink.token(part, range);
        };
        let end = range.end;
        let module = scope(&["support.type.object.module.js"]);
        match (kind, &self.source[range.clone()]) {
            (Name | Object, "module") => {
                self.exports = end + 1;
                part = module;
            }
            (Name | Object, "exports") => part = module,
            (Member, "exports") if range.start == self.exports => part = module,
            _ => {}
        }
        self.sink.token(part, range);
    }

    fn open(&mut self, part: Fragment<'s>, start: usize) {
        self.sink.open(part, start);
    }

    fn close(&mut self, end: usize) {
        self.sink.close(end);
    }
}
