// Portions copyright (c) 2012, the Dart project authors. All rights reserved.
// Adapted under the BSD-style license in licenses/LICENSE-DART-BSD-3-Clause.txt.
// See THIRD_PARTY_NOTICES.md for the pinned SDK sources and changes.

use super::{E, Group, Kind, Parser, Role, Sink};

impl<S: Sink + ?Sized> Parser<'_, '_, S> {
    #[inline]
    pub(super) fn identifier(&self, at: usize) -> bool {
        let word = self.at(at);
        word.is_word()
            && !matches!(word, Kind::Null | Kind::True | Kind::False)
            && (!word.is_keyword() || contextual(word) || matches!(word, Kind::Await | Kind::Yield))
    }

    // A missing operand leaves the next statement or delimiter untouched.
    pub(super) fn required_expression(&mut self) {
        let start = self.pos;
        self.expression();
        if start == self.pos {
            self.mark(E::Error);
        }
    }

    // These tokens cannot continue an ordinary expression. Return control to
    // the statement parser even when an enclosing argument list is unclosed.
    #[inline(always)]
    fn starts_statement(&self) -> bool {
        matches!(
            self.current(),
            Kind::Final | Kind::Var | Kind::Class | Kind::Return
        ) || self.starts_void_function()
    }

    #[inline(always)]
    pub(super) fn starts_void_function(&self) -> bool {
        self.current() == Kind::Void
            && self.identifier(self.pos + 1)
            && self.at(self.after_angles(self.pos + 2)) == Kind::LParen
    }

    // Highlighting only needs operator and operand roles, so a chain of
    // binary operators consumes no parser stack. Recurse at group boundaries.
    pub(super) fn expression(&mut self) {
        self.expression_inner(false);
    }

    pub(super) fn collection_entry(&mut self) {
        self.expression_inner(true);
    }

    fn expression_inner(&mut self, collection: bool) {
        let first = self.pos;
        let mut conditionals = 0;
        while !matches!(
            self.current(),
            Kind::Eof
                | Kind::Comma
                | Kind::RParen
                | Kind::RBracket
                | Kind::RBrace
                | Kind::Semicolon
                | Kind::Arrow
                | Kind::Case
                | Kind::Default
        ) && !self.interpolation_end()
        {
            let start = self.pos;
            match self.current() {
                Kind::Identifier => self.expression_name(),
                Kind::Dot => self.selector(false),
                Kind::String
                | Kind::Number
                | Kind::Eq
                | Kind::EqEq
                | Kind::NotEq
                | Kind::OtherOperator
                | Kind::Star
                | Kind::Bang => self.bump_kind(self.current()),
                Kind::Else if collection => break,
                Kind::Colon => {
                    // A closure in a guard or conditional ends at the outer colon.
                    if conditionals != 0 {
                        conditionals -= 1;
                    } else if !collection {
                        break;
                    }
                    self.take(E::Delimiter);
                }
                Kind::NullDot
                    if collection && (start == first || self.at(start - 1) == Kind::Colon) =>
                {
                    self.selector(true);
                }
                _ if self.starts_statement() => {
                    self.mark(E::Error);
                    break;
                }
                _ => {
                    self.atom_at(start == first);
                    self.progress(start);
                }
            }
            // A cast or type test may already have consumed the question
            // mark before a conditional expression.
            if self.at(self.pos - 1) == Kind::Question {
                conditionals += 1;
            }
        }
    }

    pub(super) fn atom(&mut self) {
        self.atom_at(false);
    }

    pub(super) fn atom_at(&mut self, first: bool) {
        match self.current() {
            Kind::This | Kind::Super | Kind::Assert if self.next() == Kind::LParen => {
                self.bump();
                self.arguments();
            }
            Kind::Switch => self.switch(true),
            Kind::For => self.for_loop(true),
            Kind::If => self.conditional(true),
            Kind::LParen if self.has_body(self.pos) => self.function(false),
            Kind::LParen => self.parenthesized(),
            Kind::LBracket | Kind::LBrace => self.collection(),
            Kind::Lt if (first || !self.follows_operand()) && self.starts_collection() => {
                self.angles(false)
            }
            // Bounds and annotations are legal in a function's type
            // parameters, but would fail a type argument probe.
            Kind::Lt if (first || !self.follows_operand()) && self.generic_function() => {
                self.function(false)
            }
            Kind::Lt if self.expression_angles(self.pos).is_some() => self.angles(false),
            // The built-in identifier 'as' starts a cast only after an operand.
            Kind::Is | Kind::As
                if self.current() == Kind::Is || !first && self.follows_operand() =>
            {
                self.bump();
                self.eat(Kind::Bang);
                self.type_reference();
            }
            Kind::Dot | Kind::NullDot | Kind::Cascade | Kind::NullCascade => {
                self.selector(false);
            }
            Kind::Dollar | Kind::InterpolationStart => {
                self.interpolation();
            }
            Kind::True | Kind::False | Kind::Null => self.bump(),
            // Both built-in type names can also name ordinary methods.
            Kind::Dynamic | Kind::Function => self.name_with_suffix(Role::Type, Role::Call),
            word if word.is_word() && (!word.is_keyword() || contextual(word)) => {
                self.expression_name()
            }
            _ => self.bump(),
        }
    }

    // parseSingleLiteralString and parseIdentifierExpression. String
    // parts and escapes already have their own source-backed tokens.
    fn interpolation(&mut self) {
        self.nested(Group::Interpolation, |p| {
            let braced = p.items[p.pos].kind == Kind::InterpolationStart;
            let end = p.close(p.pos);
            p.bump();
            if braced {
                if p.interpolation_end() {
                    p.mark(E::Error);
                }
                p.expression();
                if !p.interpolation_end() {
                    p.mark(E::Error);
                    if let Some(end) = end {
                        while p.pos < end && p.current() != Kind::Semicolon && !p.starts_statement()
                        {
                            p.bump();
                        }
                    }
                }
                if p.interpolation_end() {
                    p.bump();
                }
            } else if p.current() == Kind::InterpolatedName {
                if p.spelling() == "this" {
                    p.take(E::Keyword);
                } else {
                    p.take(E::Name(Role::Value));
                }
            }
        });
    }

    // _splitFollowingQuestionPeriod: at a collection entry or map value,
    // '?.name' is a null-aware marker followed by a dot shorthand.
    #[inline(always)]
    fn selector(&mut self, split: bool) {
        let this = self.pos > 0 && self.at(self.pos - 1) == Kind::This;
        if split {
            let span = self.current_span();
            self.emit(E::Operator, (span.start..span.start + 1).into());
            self.emit(E::Delimiter, (span.start + 1..span.end).into());
            self.pos += 1;
        } else if self.current() == Kind::Dot {
            self.take(E::Delimiter);
        } else {
            self.take(E::Operator);
        }
        if self.word(self.pos) {
            if this {
                self.name_with_suffix(Role::ThisMember, Role::ThisMember);
            } else {
                self.name_with_suffix(Role::Property, Role::Method);
            }
        }
    }

    #[inline(always)]
    fn expression_name(&mut self) {
        // Identifiers are nonempty ASCII tokens. Only the initial matters here.
        let start = self.items[self.pos].start as usize;
        if self.source.as_bytes()[start].is_ascii_uppercase() {
            self.name_with_suffix(Role::Type, Role::Type);
        } else {
            self.name_with_suffix(Role::Value, Role::Call);
        }
    }

    #[inline(always)]
    fn name_with_suffix(&mut self, bare: Role, called: Role) {
        let next = self.next();
        if next == Kind::Lt
            && let Some(after) = self.expression_angles(self.pos + 1)
        {
            let call = self.at(after) == Kind::LParen;
            self.take(E::Name(if call { called } else { bare }));
            self.angles(false);
            if self.current() == Kind::LParen {
                self.arguments();
            }
        } else if next == Kind::LParen {
            self.take(E::Name(called));
            self.arguments();
        } else {
            self.take(E::Name(bare));
        }
    }

    pub(super) fn arguments(&mut self) {
        self.nested(Group::Arguments, |p| p.elements(Kind::RParen));
    }

    fn generic_function(&self) -> bool {
        let params = self.after_angles(self.pos);
        self.at(params) == Kind::LParen && self.has_body(params)
    }

    fn follows_operand(&self) -> bool {
        if self.pos == 0 {
            return false;
        }
        let previous = self.at(self.pos - 1);
        match previous {
            Kind::RParen
            | Kind::RBrace
            | Kind::RBracket
            | Kind::Bang
            | Kind::Number
            | Kind::String
            | Kind::True
            | Kind::False
            | Kind::Null
            | Kind::This
            | Kind::Super => true,
            _ => previous.is_word() && (!previous.is_keyword() || contextual(previous)),
        }
    }

    pub(super) fn parenthesized(&mut self) {
        let first = self.pos + 1;
        let record = self.close(self.pos).is_some_and(|end| {
            first == end
                || (self.word(first) && self.at(first + 1) == Kind::Colon)
                || self.has_field_separator(first, end)
        });
        let kind = if record {
            Group::Record
        } else {
            Group::Parentheses
        };
        self.nested(kind, |p| p.elements(Kind::RParen));
    }

    pub(super) fn starts_collection(&self) -> bool {
        matches!(
            self.at(self.after_angles(self.pos)),
            Kind::LBracket | Kind::LBrace
        )
    }

    fn collection(&mut self) {
        let close = if self.current() == Kind::LBracket {
            Kind::RBracket
        } else {
            Kind::RBrace
        };
        self.nested(Group::Collection, |p| p.elements(close));
    }

    fn elements(&mut self, close: Kind) {
        let open = self.pos;
        self.take(E::Bracket);
        while !matches!(
            self.current(),
            Kind::Eof
                | Kind::RParen
                | Kind::RBracket
                | Kind::RBrace
                | Kind::Semicolon
                | Kind::Arrow
        ) && !self.interpolation_end()
            && !self.starts_statement()
        {
            let start = self.pos;
            if close == Kind::RParen {
                if self.word(self.pos) && self.next() == Kind::Colon {
                    self.name(Role::Label);
                }
                self.eat(Kind::Colon);
            }
            self.expression_inner(close != Kind::RParen);
            self.eat(Kind::Comma);
            self.progress(start);
        }
        if close == Kind::RBrace {
            self.end_brace(open);
        } else {
            self.expect(close);
        }
    }
}

// The SDK scanner marks built-in and pseudo keywords as identifiers.
// Here 'await' and 'yield' retain their control-flow roles.
fn contextual(text: Kind) -> bool {
    matches!(
        text,
        Kind::Abstract
            | Kind::As
            | Kind::Async
            | Kind::Base
            | Kind::Covariant
            | Kind::Deferred
            | Kind::Dynamic
            | Kind::Export
            | Kind::Extension
            | Kind::External
            | Kind::Factory
            | Kind::Get
            | Kind::Hide
            | Kind::Implements
            | Kind::Import
            | Kind::Interface
            | Kind::Late
            | Kind::Library
            | Kind::Mixin
            | Kind::Of
            | Kind::On
            | Kind::Operator
            | Kind::Part
            | Kind::Required
            | Kind::Sealed
            | Kind::Set
            | Kind::Show
            | Kind::Static
            | Kind::Sync
            | Kind::Typedef
            | Kind::When
    )
}
