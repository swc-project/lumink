use super::*;

impl<'s, S: Sink<Part<'s>>> Scanner<'s, '_, S> {
    // Zed highlights identifiers independently of their more specific roles.
    pub(super) fn identifier(&mut self, name: Name, end: usize) {
        let start = self.at;
        let word = &self.source[start..end];
        if S::SCOPES {
            self.take(Role::Name(name, word), end);
            return;
        }
        if matches!(
            name,
            Name::Plain
                | Name::Object
                | Name::Subscript
                | Name::Function
                | Name::Constructor
                | Name::Call
                | Name::Parameter
                | Name::Macro
                | Name::FunctionMacro
                | Name::MacroParameter
                | Name::Method
                | Name::MethodComponent
                | Name::MethodParameter
                | Name::Selector
                | Name::Property
                | Name::PropertyAttribute
                | Name::Module
                | Name::Concept
                | Name::Attribute
        ) {
            self.token(Role::Identifier, start, end);
            let bytes = word.trim_start_matches('_').as_bytes();
            if bytes.first().is_some_and(u8::is_ascii_uppercase)
                && bytes
                    .iter()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || *b == b'_')
            {
                self.token(Role::AllCaps, start, end);
            }
        } else if name == Name::MemberCall && matches!(self.lang, CFamily::Cpp | CFamily::Cuda) {
            self.token(Role::Name(Name::Member, word), start, end);
        }
        self.take(Role::Name(name, word), end);
        if name == Name::Call && self.ctx.prev == Prev::Qualified {
            self.token(Role::QualifiedCall, start, end);
        }
        if name == Name::MemberCall && self.lang.objc() {
            self.token(Role::Name(Name::Member, word), start, end);
        }
        if name == Name::Selector && word == "init" {
            self.token(Role::Constructor, start, end);
        }
    }

    pub(super) fn word(&mut self) {
        let start = self.at;
        let end = self.word_end(start);
        let word = &self.source[start..end];
        let after = self.spaces(end);
        let next = self.byte(after);
        let group = self.group();
        let prev = self.ctx.prev;

        if self.line == Line::Condition {
            if word == "defined" {
                self.take(Role::Defined, end);
                self.ctx.prev = Prev::Defined;
            } else {
                let defined = prev == Prev::Defined || group == Some(Group::Defined);
                self.identifier(Name::Macro, end);
                if defined && self.lang.cpp() {
                    self.token(Role::DefinedName, start, end);
                }
                self.ctx.prev = Prev::Value;
            }
            return;
        }
        if group == Some(Group::Attribute)
            || group == Some(Group::Parens)
                && self.stack.len() > 1
                && self.stack[self.stack.len() - 2].0 == Group::GnuAttribute
        {
            self.identifier(Name::Attribute, end);
            return;
        }
        if matches!(word, "__attribute__" | "__attribute") && next == b'(' {
            self.open(Role::Group(Group::GnuAttribute));
            self.take(Role::Word(Word::Modifier, word), end);
            self.at = after;
            self.enter_open(Group::GnuAttribute, 1);
            return;
        }
        if self.lang.objc() {
            if group == Some(Group::Protocols) {
                self.identifier(Name::Protocol, end);
                return;
            }
            if group == Some(Group::PropertyAttributes) && words::is_property_attribute(word) {
                self.identifier(Name::PropertyAttribute, end);
                return;
            }
            if group == Some(Group::Message)
                && prev == Prev::Value
                && self.ctx.ternary == 0
                && (next == b':' || !self.ctx.message_call && next == b']')
            {
                if !self.ctx.message_call {
                    self.open(Role::MessageCall);
                    self.ctx.message_call = true;
                }
                self.identifier(Name::Selector, end);
                return;
            }
            if matches!(self.ctx.item, Some(Item::Method { .. }))
                && (prev == Prev::MethodType || next == b':')
            {
                let name = if prev == Prev::MethodType {
                    Name::Method
                } else {
                    Name::MethodComponent
                };
                self.identifier(name, end);
                self.ctx.prev = Prev::Value;
                return;
            }
            if prev == Prev::MethodParameter {
                self.identifier(Name::MethodParameter, end);
                self.ctx.prev = Prev::Value;
                return;
            }
        }
        let template = if self.lang.cpp()
            && next == b'<'
            && self.byte(after + 1) != b'<'
            && (after == end || prev == Prev::Qualified || self.b[start].is_ascii_uppercase())
        {
            self.template_after(after)
        } else {
            None
        };
        if template == Some(b'(') {
            self.identifier(
                if prev == Prev::Member {
                    Name::MemberCall
                } else {
                    Name::Call
                },
                end,
            );
            self.ctx.prev = Prev::TemplateCall;
            return;
        }
        if prev == Prev::Member {
            if next == b'(' {
                self.function(Name::MemberCall, end, after);
            } else {
                self.identifier(Name::Member, end);
                self.ctx.prev = Prev::Value;
            }
            return;
        }
        let candidate = words::classify(self.lang, word).filter(|_| match word {
            "override" => prev == Prev::Params,
            "final" => {
                prev == Prev::Params
                    || self
                        .ctx
                        .item
                        .is_some_and(|i| matches!(i, Item::Class | Item::Struct))
            }
            "import" | "module" => {
                prev == Prev::Start && !matches!(next, b'=' | b'(' | b')' | b',')
            }
            _ => true,
        });
        if self.line == Line::Code
            && prev == Prev::Start
            && self.ctx.item.is_none()
            && matches!(group, None | Some(Group::Block(_) | Group::NestedBlock))
            && let Some(item) = self.declaration(candidate, after)
        {
            self.begin_item(item);
        }
        if self.lang.cpp() && self.b[after..].starts_with(b"::") {
            let name = if group == Some(Group::Params) && !self.lang.objc() {
                Name::ParameterNamespace
            } else {
                Name::Qualifier
            };
            // A trailing return type stays in type position across every qualifier.
            if prev == Prev::ReturnType {
                self.token(Role::QualifiedType, start, after + 2);
            } else {
                self.ctx.prev = Prev::Namespace;
            }
            self.identifier(name, end);
            return;
        }
        if let Some(kind) = candidate {
            if kind == Word::Builtin
                && next == b'('
                && !matches!(
                    word,
                    "static_assert" | "_Static_assert" | "__builtin_available"
                )
            {
                self.function(Name::BuiltinCall, end, after);
            } else {
                self.keyword(kind, word, end, after);
            }
            return;
        }

        let launch = self.lang == CFamily::Cuda && self.b[after..].starts_with(b"<<<");
        let paren = if matches!(next, b'\n' | b'\r') {
            self.gap(after)
        } else {
            after
        };
        if self.byte(paren) == b'(' {
            if self.lang.cpp()
                && prev == Prev::Start
                && self.ctx.item.is_none()
                && let Some((Group::Block(Some(Item::Class | Item::Struct | Item::Union)), owner)) =
                    self.stack.last()
                && owner.tag == word
            {
                self.function(Name::Constructor, end, paren);
                return;
            }
            let declaration =
                prev == Prev::Type || (self.ctx.item == Some(Item::Function) && !self.ctx.head);
            self.function(
                if declaration {
                    Name::Function
                } else {
                    Name::Call
                },
                end,
                paren,
            );
            return;
        }

        let starts_upper = self.b[start].is_ascii_uppercase();
        let (name, following) = match prev {
            Prev::Tag => {
                self.ctx.tag = word;
                (Name::Tag(self.ctx.item.unwrap_or(Item::Struct)), Prev::Type)
            }
            Prev::Namespace => (Name::Namespace, Prev::Value),
            Prev::Concept => (Name::Concept, Prev::Value),
            Prev::Module => (Name::Module, Prev::Module),
            Prev::Base => (Name::Base, Prev::Type),
            Prev::Alias => (Name::Alias, Prev::Alias),
            Prev::Goto => (Name::Label, Prev::Value),
            Prev::TypeName if matches!(group, Some(Group::Template { .. })) => {
                (Name::TypeParameter, Prev::Type)
            }
            Prev::TypeName | Prev::ReturnType => (Name::Type, Prev::Type),
            _ if self.ctx.alias && matches!(next, b';' | b'[' | b',') => (Name::Alias, Prev::Type),
            _ if launch => (Name::Call, Prev::Value),
            _ if next == b':'
                && prev == Prev::Start
                && self.ctx.ternary == 0
                && group != Some(Group::Dictionary) =>
            {
                (Name::Label, Prev::Value)
            }
            _ if template.is_some() => (Name::Type, Prev::Type),
            _ if matches!(group, Some(Group::MethodType(_)))
                || group == Some(Group::Arguments) && (starts_upper || prev == Prev::Qualified) =>
            {
                (Name::Type, Prev::Type)
            }
            _ if group == Some(Group::Message) && prev == Prev::Start => (
                if starts_upper {
                    Name::Type
                } else {
                    Name::Plain
                },
                Prev::Value,
            ),
            // Consecutive names in a message can be an argument followed by the next selector.
            _ if group != Some(Group::Message)
                && !matches!(prev, Prev::Type | Prev::Value)
                && (self.name_start(after)
                    || matches!(next, b'*' | b'&') && (starts_upper || word.ends_with("_t"))) =>
            {
                (Name::Type, Prev::Type)
            }
            _ if group == Some(Group::Params) => (Name::Parameter, Prev::Value),
            _ if matches!(
                group,
                Some(Group::Block(Some(Item::Struct | Item::Class | Item::Union)))
            ) && prev == Prev::Type =>
            {
                (Name::Field, Prev::Value)
            }
            _ if next == b'.' || self.b[after..].starts_with(b"->") => (Name::Object, Prev::Value),
            _ if self.ctx.property && (prev == Prev::Type || next == b';') => {
                (Name::Property, Prev::Value)
            }
            _ => (Name::Plain, Prev::Value),
        };
        if name == Name::Type && self.declaration_type() {
            self.token(Role::QualifiedType, start, end);
        }
        match name {
            Name::Plain if next == b'[' && self.byte(after + 1) != b'[' => {
                self.open(Role::Group(Group::Index));
                self.identifier(Name::Subscript, end);
                self.at = after;
                self.enter_open(Group::Index, 1);
                return;
            }
            Name::Type if group == Some(Group::Params) => self.identifier(Name::ParameterType, end),
            Name::Plain
                if self.ctx.item == Some(Item::Assignment)
                    && next == b'='
                    && self.byte(after + 1) != b'=' =>
            {
                self.token(Role::Item(Item::Assignment), start, end);
                self.identifier(name, end);
                self.token(Role::AssignmentTarget, start, end);
            }
            _ => self.identifier(name, end),
        }
        self.ctx.prev = following;
    }

    fn function(&mut self, name: Name, end: usize, paren: usize) {
        let group = match name {
            Name::Function | Name::Constructor => {
                let item = if name == Name::Constructor {
                    Item::Constructor
                } else {
                    Item::Function
                };
                if self.ctx.item.is_none() {
                    self.begin_item(item);
                }
                self.head(item);
                Group::Params
            }
            Name::MemberCall => Group::MemberCall,
            _ => Group::Call,
        };
        self.open(Role::Group(group));
        self.identifier(name, end);
        self.at = paren;
        self.enter_open(group, 1);
    }

    fn keyword(&mut self, kind: Word, word: &'s str, end: usize, after: usize) {
        if word == "template" && self.byte(after) == b'<' {
            let isolated = S::SCOPES && !self.lang.objc() && self.isolated_template(after);
            let group = Group::Template { isolated };
            if !isolated {
                self.open(Role::Group(group));
            }
            self.take(Role::Word(kind, word), end);
            self.at = after;
            self.enter_open(group, 1);
            return;
        }
        let prev = self.ctx.prev;
        let in_template = matches!(self.group(), Some(Group::Template { .. }));
        let mut role = Role::Word(kind, word);
        let following = match word {
            "struct" | "enum" | "class" | "union" | "namespace" if !in_template => {
                let item = match word {
                    "struct" => Item::Struct,
                    "union" => Item::Union,
                    "enum" => Item::Enum,
                    "namespace" => Item::Namespace,
                    _ => Item::Class,
                };
                let after_tag = self.gap(self.word_end(after));
                if self.ctx.item.is_none()
                    && (self.byte(after) == b'{'
                        || matches!(self.byte(after_tag), b'{' | b':')
                        || &self.source[after_tag..self.word_end(after_tag)] == "final"
                        || word == "enum" && &self.source[after..self.word_end(after)] == "class")
                {
                    self.begin_item(item);
                    self.head(item);
                }
                if word == "namespace" && self.ctx.item != Some(Item::Namespace) {
                    Prev::Namespace
                } else {
                    Prev::Tag
                }
            }
            "template" | "typename" | "class" => Prev::TypeName,
            "typedef" => {
                self.ctx.alias = true;
                Prev::Start
            }
            "using" => Prev::Alias,
            "goto" => Prev::Goto,
            "if" | "while" | "for" | "switch" if self.lang.objc() => Prev::Condition,
            "concept" => Prev::Concept,
            "module" | "import" => Prev::Module,
            "export" => Prev::Start,
            "static_assert" if self.lang == CFamily::Cpp => Prev::StaticAssert,
            "constexpr"
                if matches!(self.lang, CFamily::Cpp | CFamily::Cuda)
                    && self.ctx.item == Some(Item::Function)
                    && !self.ctx.head =>
            {
                role = Role::FunctionSpecifier(word);
                prev
            }
            "noexcept" if prev == Prev::Params && !self.lang.objc() => {
                role = Role::FunctionSpecifier(word);
                prev
            }
            "return" | "throw" | "case" | "co_return" => Prev::Operand,
            _ => match kind {
                Word::Type => Prev::Type,
                Word::Storage | Word::Modifier => prev,
                Word::Constant | Word::Builtin | Word::Boolean => Prev::Value,
                _ => Prev::Operand,
            },
        };
        if kind == Word::Type && self.declaration_type() {
            self.token(Role::QualifiedType, self.at, end);
        }
        self.take(role, end);
        self.ctx.prev = following;
        if word == "import" && matches!(self.byte(after), b'<' | b'"') {
            self.at = after;
            self.header();
        }
    }

    pub(super) fn objc(&mut self) {
        let at = self.at;
        if self.byte(at + 1) == b'"' {
            self.quoted(at + 1);
            return;
        }
        let end = self.word_end(at + 1);
        let word = &self.source[at..end];
        let Some(kind) = words::classify(self.lang, word) else {
            self.take(Role::ObjMark, at + 1);
            if self.byte(self.at) == b'{' {
                self.enter(Group::Dictionary, 1);
            } else {
                self.ctx.prev = Prev::Value;
            }
            return;
        };
        if matches!(self.ctx.item, Some(Item::Interface | Item::Implementation)) {
            self.objc_body();
        }
        let next = self.byte(self.spaces(end));
        let prev = match word {
            "@interface" | "@implementation" | "@protocol" if next != b'(' => {
                let item = if word == "@implementation" {
                    Item::Implementation
                } else {
                    Item::Interface
                };
                self.begin_item(item);
                Prev::Tag
            }
            "@end" => {
                if self.group().is_some_and(Group::objc_body) {
                    self.end_item();
                    self.close();
                    self.ctx = self.stack.pop().unwrap().1;
                }
                Prev::Start
            }
            "@property" => {
                self.ctx.property = true;
                if next == b'(' {
                    self.open(Role::Group(Group::PropertyAttributes));
                }
                Prev::Start
            }
            "@class" => Prev::TypeName,
            "@import" => Prev::Namespace,
            _ => Prev::Value,
        };
        self.take(Role::Word(kind, word), end);
        self.token(
            Role::DirectiveAt(matches!(
                word,
                "@interface" | "@protocol" | "@class" | "@implementation" | "@end"
            )),
            at,
            at + 1,
        );
        if word == "@end" {
            self.end_item();
        }
        self.ctx.prev = prev;
        if word == "@property" && next == b'(' {
            self.at = self.spaces(end);
            self.enter_open(Group::PropertyAttributes, 1);
        }
    }

    pub(super) fn looks_like_attribute(&self) -> bool {
        let start = self.spaces(self.at + 2);
        let end = self.spaces(self.word_end(start));
        matches!(self.byte(end), b'(' | b',' | b':') || self.b[end..].starts_with(b"]]")
    }

    fn declaration_type(&self) -> bool {
        if self.ctx.prev == Prev::ReturnType {
            return true;
        }
        match self.ctx.item {
            Some(Item::Function) => !self.ctx.head,
            Some(Item::Assignment) => self.ctx.prev == Prev::Start,
            _ => false,
        }
    }

    // Look ahead only at the start of a potential declaration. Restrict
    // this to a small prefix. Nested and dependent types need a parser.
    fn declaration(&self, mut kind: Option<Word>, mut after: usize) -> Option<Item> {
        let mut seen_type = false;
        for _ in 1..16 {
            match kind {
                Some(Word::Modifier | Word::Storage) => {}
                Some(Word::Type) | None => seen_type = true,
                _ => return None,
            }
            let mut at = self.gap(after);
            while matches!(self.byte(at), b'*' | b'&') {
                at = self.spaces(at + 1);
            }
            if at - self.at >= 256 || !self.name_start(at) {
                return None;
            }
            let end = self.word_end(at);
            if end - self.at > 256 {
                return None;
            }
            after = self.gap(end);
            match self.byte(after) {
                b'(' => return seen_type.then_some(Item::Function),
                b'=' if S::SCOPES && self.lang == CFamily::Cpp && self.byte(after + 1) != b'=' => {
                    return seen_type.then_some(Item::Assignment);
                }
                _ => {}
            }
            kind = words::classify(self.lang, &self.source[at..end]);
        }
        None
    }

    // The isolated TextMate rule anchors the final '>' at the end of the
    // physical line. Nested template heads share one scan of that line.
    fn isolated_template(&mut self, open: usize) -> bool {
        if open >= self.template_line_end {
            let tail = &self.b[open..];
            self.template_line_end = open + tail[..ascii::line_end(tail)].trim_ascii_end().len();
        }
        self.b[self.template_line_end - 1] == b'>'
    }

    fn template_after(&self, at: usize) -> Option<u8> {
        let mut depth = 0;
        for (i, &b) in self.b[at..].iter().take(128).enumerate() {
            match b {
                b'<' => depth += 1,
                b'>' => {
                    depth -= 1;
                    if depth == 0 {
                        let end = self.spaces(at + i + 1);
                        return Some(self.byte(end));
                    }
                }
                b';' | b'=' | b'{' | b'}' => return None,
                _ => {}
            }
        }
        None
    }
}
