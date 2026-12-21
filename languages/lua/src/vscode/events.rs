//! Project lexical leaves directly. Only a header, label or attribute must
//! wait for its closing range before its children can enter the scope builder.

use super::*;
use lumink_parser_lua::{Event, EventKind as E, Region};

enum Leaf {
    Token(T, ByteRange),
    Comment(ByteRange),
}

pub(crate) struct Events<'a> {
    source: &'a str,
    annotations: bool,
    plan: Builder,
    region: Option<Region>,
    parameters: ByteRange,
    leaves: Vec<Leaf>,
    // Delay one name and its following separator for 'math.abs' and 'f = function'.
    pending: Option<(ByteRange, Role)>,
    separator: Option<(T, ByteRange)>,
}

impl<'a> Events<'a> {
    pub fn new(source: &'a str, annotations: bool) -> Self {
        let mut plan = Builder::new();
        plan.push_layer((0..source.len() as u32).into(), scopes!("source.lua"));
        Self {
            source,
            annotations,
            plan,
            region: None,
            parameters: (0..0).into(),
            leaves: Vec::new(),
            pending: None,
            separator: None,
        }
    }

    pub fn event(&mut self, event: Event) {
        match event.kind {
            E::RegionStart(region) => self.region = Some(region),
            E::Parameters => self.parameters = event.span,
            E::RegionEnd(region) => self.close(region, event.span),
            _ => {}
        }
    }

    #[inline(always)]
    pub fn token(&mut self, kind: T, role: Role, range: ByteRange) {
        if self.region.is_some() {
            self.flush(kind, self.region == Some(Region::Header));
            self.leaves.push(Leaf::Token(kind, range));
            return;
        }
        if let Some((name, name_role)) = self.pending {
            if self.separator.is_none() && matches!(kind, T::Assign | T::Dot) {
                self.separator = Some((kind, range));
                return;
            }
            if let Some((T::Dot, dot)) = self.separator
                && name_role == Role::Variable
                && kind == T::Name
                && name.end == dot.start
                && dot.end == range.start
                && let Some((range, scopes)) =
                    library_scopes(self.source, (name.start..range.end).into())
            {
                self.plan.push_layer(range, scopes);
                self.pending = None;
                self.separator = None;
                return;
            }
            self.flush(kind, false);
        }
        if kind == T::Name {
            self.pending = Some((range, role));
        } else if kind == T::Goto && role != Role::Goto {
            self.plan.push_layer(range, lexical::classify(kind));
        } else {
            lexical_token(&mut self.plan, self.source, kind, range);
        }
    }

    #[inline(always)]
    fn flush(&mut self, next: T, function: bool) {
        let Some((name, role)) = self.pending.take() else {
            return;
        };
        let separator = self.separator.take();
        let scopes = name_scopes(
            self.source,
            name,
            role,
            separator.map_or(next, |(kind, _)| kind),
            function && matches!(separator, Some((T::Assign, _))),
        );
        self.plan.push_layer(name, scopes);
        // A deferred dot has no lexical scope. Only the assignment
        // operator adds a layer after the pending name.
        if let Some((T::Assign, range)) = separator {
            self.plan.push_layer(range, lexical::classify(T::Assign));
        }
    }

    pub fn comment(&mut self, range: ByteRange) {
        self.flush(T::Eof, false);
        if self.region.is_some() {
            self.leaves.push(Leaf::Comment(range));
        } else {
            comments::single(&mut self.plan, range, self.source, self.annotations);
        }
    }

    fn close(&mut self, region: Region, range: ByteRange) {
        self.region = None;
        let scopes: Scopes = match region {
            Region::Header => scopes!("meta.function.lua"),
            Region::Attribute => scopes!("storage.type.attribute.lua"),
            Region::Label => scopes!("string.tag.lua"),
        };
        self.plan.push_layer(range, scopes);
        let mut params = (region == Region::Header).then_some(self.parameters);
        for leaf in self.leaves.drain(..) {
            let start = match &leaf {
                Leaf::Token(_, range) => range.start,
                Leaf::Comment(span) => span.start,
            };
            if let Some(span) = params
                && span.start <= start
            {
                self.plan.push_layer(span, scopes!("meta.parameter.lua"));
                params = None;
            }
            match leaf {
                Leaf::Comment(span) => {
                    comments::single(&mut self.plan, span, self.source, self.annotations)
                }
                Leaf::Token(kind, span) if region == Region::Header => {
                    header_token(&mut self.plan, self.source, kind, span, self.parameters);
                }
                Leaf::Token(T::DbColon, span) => {
                    let scopes: Scopes = if span.start == range.start {
                        scopes!("punctuation.section.embedded.begin.lua")
                    } else {
                        scopes!("punctuation.section.embedded.end.lua")
                    };
                    self.plan.push_layer(span, scopes);
                }
                _ => {}
            }
        }
    }

    pub fn finish(mut self) -> Result<VscodeSyntax, InvalidOutput> {
        self.flush(T::Eof, false);
        self.plan.finish(self.source)
    }
}
