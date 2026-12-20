// Portions copyright (c) 2018, the Dart project authors. All rights reserved.
// Adapted under the BSD-style license in licenses/LICENSE-DART-BSD-3-Clause.txt.
// See THIRD_PARTY_NOTICES.md for the pinned SDK sources and changes.

//! Type lookahead follows precomputed group links. Only a recognized
//! declaration or expression suffix commits a candidate '<...>' to a type.

use super::{Binding, E, Group, Kind, Parser, Role, Sink};

impl<S: Sink + ?Sized> Parser<'_, '_, S> {
    #[inline]
    pub(super) fn after_angles(&self, i: usize) -> usize {
        if self.at(i) == Kind::Lt && self.word_or_record(i + 1) {
            return self.close(i).map_or(i, |end| end + 1);
        }
        i
    }

    fn word_or_record(&self, i: usize) -> bool {
        self.valid_type_name(i) || matches!(self.at(i), Kind::LParen | Kind::At)
    }

    // type_info.dart, isValidNonRecordTypeReference. A built-in keyword
    // is only a possible prefix, with the explicit type exceptions below.
    fn valid_type_name(&self, i: usize) -> bool {
        if !self.word(i) {
            return false;
        }
        match self.at(i) {
            Kind::True | Kind::False | Kind::Null => false,
            Kind::Dynamic
            | Kind::Void
            | Kind::Function
            | Kind::Async
            | Kind::Await
            | Kind::Base
            | Kind::Hide
            | Kind::Of
            | Kind::On
            | Kind::Sealed
            | Kind::Show
            | Kind::Sync
            | Kind::When
            | Kind::Yield => true,
            Kind::Abstract
            | Kind::As
            | Kind::Augment
            | Kind::Covariant
            | Kind::Deferred
            | Kind::Export
            | Kind::Extension
            | Kind::External
            | Kind::Factory
            | Kind::Get
            | Kind::Implements
            | Kind::Import
            | Kind::Interface
            | Kind::Late
            | Kind::Library
            | Kind::Mixin
            | Kind::Operator
            | Kind::Part
            | Kind::Required
            | Kind::Set
            | Kind::Static
            | Kind::Typedef => self.at(i + 1) == Kind::Dot,
            word => !word.is_keyword(),
        }
    }

    pub(super) fn type_end(&self, start: usize) -> usize {
        self.type_end_with(start, 0, false)
    }

    pub(super) fn declaration_type_end(&self, start: usize) -> usize {
        self.type_end_with(start, 0, true)
    }

    // In a declaration the type is already expected. In an expression,
    // nested arguments must also be types before we commit to a selector.
    // Stop probing at the parser's depth limit. The normal group parser
    // emits the depth error and skips the rest using the scanner link.
    #[inline]
    fn type_end_with(&self, start: usize, check_depth: u8, declaration: bool) -> usize {
        if self.at(start) == Kind::Identifier
            && !matches!(
                self.at(start + 1),
                Kind::Lt | Kind::Dot | Kind::Question | Kind::Function
            )
        {
            return start + 1;
        }
        self.complex_type_end(start, check_depth, declaration)
    }

    fn complex_type_end(&self, start: usize, check_depth: u8, declaration: bool) -> usize {
        let mut end = if self.at(start) == Kind::Function
            && self.at(self.after_angles(start + 1)) == Kind::LParen
        {
            start
        } else if self.at(start) == Kind::LParen {
            let Some(close) = self.close(start) else {
                return start;
            };
            // A parenthesized condition followed by '? name' is not
            // a nullable record type. A lone positional field needs ','.
            if start + 1 != close
                && self.at(start + 1) != Kind::LBrace
                && !self.has_field_separator(start + 1, close)
            {
                return start;
            }
            close + 1
        } else if self.valid_type_name(start) {
            let qualified = self.at(start + 1) == Kind::Dot && self.word(start + 2);
            let args = start + if qualified { 3 } else { 1 };
            let after = self.after_angles(args);
            if after != args
                && check_depth > 0
                && !self.valid_arguments(args, after - 1, check_depth - 1)
            {
                return start;
            }
            after
        } else {
            return start;
        };
        end += usize::from(self.at(end) == Kind::Question);
        // A generalized function type can itself be the return type of
        // another function type. Each step skips the entire parameter group.
        // Bound speculation on an incomplete chain of adjacent signatures.
        for _ in 0..super::MAX_DEPTH {
            if self.at(end) != Kind::Function {
                break;
            }
            let params = self.after_angles(end + 1);
            if self.at(params) != Kind::LParen {
                break;
            }
            let Some(close) = self.close(params) else {
                break;
            };
            let mut after = close + 1;
            after += usize::from(self.at(after) == Kind::Question);
            // Without a following name, Function can itself name a
            // method or legacy formal, including an async method.
            if declaration && (!self.word(after) || self.body_start(after)) {
                break;
            }
            end = after;
        }
        end
    }

    #[inline]
    pub(super) fn type_until(&mut self, end: usize) {
        if end == self.pos + 1 && self.current() == Kind::Identifier {
            self.take(E::Name(Role::Type));
        } else if self.pos < end {
            self.complex_type(end);
        }
    }

    fn complex_type(&mut self, end: usize) {
        while self.pos < end && self.pos < self.items.len() {
            match self.current() {
                Kind::Lt if self.close(self.pos).is_some_and(|i| i < end) => self.angles(false),
                Kind::Function
                    if self.at(self.after_angles(self.pos + 1)) == Kind::LParen
                        && self.pos + 1 < end =>
                {
                    self.nested(Group::FunctionType, |p| {
                        // The function type introducer is a keyword. A bare
                        // Function (including a return type) names a class.
                        p.take(E::Keyword);
                        p.type_parameters();
                        p.signature(false);
                    });
                }
                Kind::LParen if self.close(self.pos).is_some_and(|i| i < end) => {
                    self.nested(Group::RecordType, |p| p.signature(true));
                }
                Kind::Void | Kind::Required | Kind::Extends | Kind::Covariant => self.bump(),
                _ if self.word(self.pos) => self.name(Role::Type),
                _ => self.bump(),
            }
        }
    }

    // Names are optional in both function types and record types.
    // Neither kind of name introduces a binding in the enclosing body.
    fn signature(&mut self, record: bool) {
        let Some(close) = self.close(self.pos) else {
            return;
        };
        self.bump();
        while self.pos < close {
            if matches!(
                self.current(),
                Kind::Comma
                    | Kind::LBrace
                    | Kind::RBrace
                    | Kind::LBracket
                    | Kind::RBracket
                    | Kind::Required
            ) {
                self.bump();
                continue;
            }
            let start = self.pos;
            self.annotations();
            self.type_reference();
            if self.word(self.pos) {
                self.declare(if record {
                    Binding::Field { readonly: true }
                } else {
                    Binding::Parameter
                });
            }
            self.progress(start);
        }
        self.expect(Kind::RParen);
    }

    pub(super) fn type_reference(&mut self) {
        let end = self.type_end(self.pos);
        if end == self.pos {
            self.mark(E::Error);
            return;
        }
        self.type_until(end);
    }

    pub(super) fn angles(&mut self, parameters: bool) {
        let Some(close) = self.close(self.pos) else {
            return;
        };
        let group = if parameters {
            Group::TypeParameters
        } else {
            Group::TypeArguments
        };
        self.nested(group, |p| {
            p.take(E::Bracket);
            while p.pos < close {
                let start = p.pos;
                if parameters {
                    p.annotations();
                    // type_info_impl.dart, _isVarianceModifier. In particular,
                    // "out extends T" declares a parameter named "out".
                    while matches!(p.current(), Kind::In | Kind::Out | Kind::Inout)
                        && p.word(p.pos + 1)
                        && p.next() != Kind::Extends
                    {
                        p.take(E::Keyword);
                    }
                    p.declare(Binding::TypeParameter);
                    if p.eat(Kind::Extends) {
                        p.type_reference();
                    }
                } else {
                    p.type_reference();
                }
                p.eat(Kind::Comma);
                p.progress(start);
            }
            if p.pos == close {
                p.take(E::Bracket);
            }
        });
    }

    pub(super) fn type_parameters(&mut self) {
        if self.current() == Kind::Lt && self.close(self.pos).is_some() {
            self.angles(true);
        }
    }

    // computeMethodTypeArguments and _mayFollowTypeArgs_helper_for_testing.
    // Compare the *token* after the final '>', never the next character.
    // A collection prefix is parsed separately from a selector.
    pub(super) fn expression_angles(&self, i: usize) -> Option<usize> {
        let after = self.after_angles(i);
        if after == i {
            return None;
        }
        let follower = matches!(
            self.at(after),
            Kind::LParen
                | Kind::Dot
                | Kind::EqEq
                | Kind::NotEq
                | Kind::RParen
                | Kind::RBracket
                | Kind::RBrace
                | Kind::Semicolon
                | Kind::Colon
                | Kind::Comma
                | Kind::InterpolationEnd
                | Kind::Eof
        );
        (follower && self.valid_arguments(i, after - 1, super::MAX_DEPTH - self.depth))
            .then_some(after)
    }

    // A scanner link is only a candidate. For example, in
    // f(b < c, d < e, 1 >> (2)) the inner list contains a non-type.
    fn valid_arguments(&self, open: usize, close: usize, depth: u8) -> bool {
        let mut arg = open + 1;
        while arg < close {
            let end = self.type_end_with(arg, depth, false);
            if end == arg || end > close {
                return false;
            }
            if end == close {
                return true;
            }
            if self.at(end) != Kind::Comma {
                return false;
            }
            arg = end + 1;
        }
        false
    }
}
