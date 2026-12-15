//! LuaDoc roles and small declaration facts from the parser's native doc AST.

use std::collections::{BTreeMap, BTreeSet};

use emmylua_parser::{
    LexerConfig, LuaAstNode, LuaAstToken, LuaComment, LuaDocTagClass, LuaDocTagField,
    LuaDocTagParam, LuaDocTagReturn, LuaDocTagType, LuaDocType, LuaLanguageLevel, LuaLexer,
    LuaSyntaxKind as N, LuaSyntaxNode, LuaSyntaxToken, LuaTokenKind as T, Reader,
};
use lumink_core::{ByteRange, SemanticToken, TokenTypeId};

use super::{
    DECLARATION, DOCUMENTATION, MODIFICATION, READONLY, STATIC,
    values::{ValueId, Values},
};

#[derive(Default)]
pub(super) struct Info {
    pub class: Option<ValueId>,
    pub types: Vec<ValueId>,
    pub params: BTreeMap<String, ValueId>,
    pub returns: Option<ValueId>,
}

#[derive(Default)]
pub(super) struct Docs {
    pub owners: BTreeMap<u32, Info>,
    pub meta: bool,
}

#[derive(Default)]
struct Definitions {
    names: BTreeMap<String, ValueId>,
}

type Specialized = (ByteRange, &'static str, u32);

struct Comment {
    syntax: LuaComment,
    generics: BTreeSet<String>,
    specialized: Vec<Specialized>,
}

#[derive(Default)]
pub(super) struct Collector {
    definitions: Definitions,
    comments: Vec<Comment>,
    meta: bool,
}

impl Collector {
    pub fn node(&mut self, node: &LuaSyntaxNode, source: &str, values: &mut Values) {
        let kind = node.kind().to_syntax();
        if kind == N::DocTagMeta {
            self.meta = true;
        }
        // Allocate every declaration identity before resolving any forward type.
        if matches!(kind, N::DocTagClass | N::DocTagAlias | N::DocTagEnum)
            && let Some(name) = name_tokens(node).next()
        {
            let id = values.table();
            self.definitions
                .names
                .entry(name.text().to_owned())
                .or_insert(id);
        }
        if kind == N::Comment
            && let Some(syntax) = LuaComment::cast(node.clone())
        {
            self.comments.push(Comment {
                syntax,
                generics: BTreeSet::new(),
                specialized: Vec::new(),
            });
            return;
        }
        let Some(comment) = self
            .comments
            .last_mut()
            .filter(|comment| comment.syntax.get_range().contains_range(node.text_range()))
        else {
            return;
        };
        if kind == N::DocGenericParameter
            && let Some(token) = name_tokens(node).next()
        {
            comment.generics.insert(token.text().to_owned());
        }
        let start = u32::from(node.text_range().start());
        let end = u32::from(node.text_range().end());
        match node.kind().into() {
            N::DocTypeFlag => comment
                .specialized
                .push((ByteRange { start, end }, "decorator", 0)),
            N::DocVersion => comment
                .specialized
                .push((ByteRange { start, end }, "enumMember", 0)),
            N::DocTagCast => {
                if let Some(name) = node
                    .children()
                    .find(|child| child.kind() == N::NameExpr.into())
                {
                    comment.specialized.push((
                        (u32::from(name.text_range().start())..u32::from(name.text_range().end()))
                            .into(),
                        "variable",
                        0,
                    ));
                    if let Some(block) = node
                        .children()
                        .find(|child| child.kind() == N::DocOpType.into())
                    {
                        comment.specialized.push((
                            ByteRange {
                                start: u32::from(name.text_range().end()),
                                end: u32::from(block.text_range().start()),
                            },
                            "keyword",
                            0,
                        ));
                    }
                }
            }
            // This native doc grammar treats a code type containing spaces
            // as a name and trailing description. LuaLS owns the whole
            // backtick-delimited code range; join those real token ranges.
            N::TypeName if source[start as usize..end as usize].starts_with('`') => {
                let tail = &source[start as usize + 1..];
                if let Some(close) = tail.find(['`', '\n'])
                    && tail.as_bytes()[close] == b'`'
                {
                    comment.specialized.push((
                        ByteRange {
                            start,
                            end: start + close as u32 + 2,
                        },
                        "string",
                        super::ABSTRACT,
                    ));
                }
            }
            _ => {}
        }
    }

    pub fn finish(self, source: &str, values: &mut Values) -> (Docs, Projection) {
        let mut docs = Docs {
            owners: BTreeMap::new(),
            meta: self.meta,
        };
        let mut projection = Projection {
            tokens: Vec::new(),
            comments: Vec::new(),
            comment_index: 0,
        };
        for Comment {
            syntax,
            generics,
            mut specialized,
        } in self.comments
        {
            self.definitions.comment(&syntax, values, &mut docs.owners);
            let annotation_lines = projection.comment_lines(&syntax, source);
            specialized.retain(|(range, _, _)| !range.is_empty());
            specialized.sort_by_key(|(range, _, _)| range.start);
            for (range, kind, modifiers) in &specialized {
                projection.push(range.start, range.end, kind, *modifiers);
            }
            let range = syntax.get_range();
            projection.comments.push(CommentProjection {
                range: (u32::from(range.start())..u32::from(range.end())).into(),
                generics,
                specialized,
                annotation_lines,
                special_cursor: 0,
                annotation_cursor: 0,
            });
        }
        (docs, projection)
    }
}

impl Definitions {
    fn comment(&self, comment: &LuaComment, values: &mut Values, owners: &mut BTreeMap<u32, Info>) {
        let mut info = Info::default();
        let mut current_class = None;
        for tag in comment.syntax().children() {
            match tag.kind().into() {
                N::DocTagClass => {
                    if let Some(class) = LuaDocTagClass::cast(tag.clone())
                        && let Some(name) = class.get_name_token()
                    {
                        current_class = self.names.get(name.get_text()).copied();
                        info.class = current_class;
                        if let Some(supers) = class.get_supers() {
                            for base in supers.children::<LuaDocType>() {
                                let base = self.type_value(&base, values);
                                if let Some(class) = current_class {
                                    values.copy(base, class);
                                }
                            }
                        }
                    }
                }
                N::DocTagField => {
                    if let Some(class) = current_class
                        && let Some(field) = LuaDocTagField::cast(tag.clone())
                        && let Some(ty) = field.get_type()
                    {
                        let value = self.type_value(&ty, values);
                        let key = name_tokens(&tag).next().map(|it| it.text().to_owned());
                        if let Some(key) = key {
                            values.write(class, key.into(), value);
                        } else {
                            values.write_items(class, value);
                        }
                    }
                }
                N::DocTagAlias => {
                    if let Some(name) = name_tokens(&tag).next()
                        && let Some(&target) = self.names.get(name.text())
                        && let Some(ty) = tag.children().find_map(LuaDocType::cast)
                    {
                        let value = self.type_value(&ty, values);
                        values.copy(value, target);
                    }
                }
                N::DocTagType => {
                    if let Some(tag) = LuaDocTagType::cast(tag.clone()) {
                        for ty in tag.get_type_list() {
                            info.types.push(self.type_value(&ty, values));
                        }
                    }
                }
                N::DocTagParam => {
                    if let Some(tag) = LuaDocTagParam::cast(tag.clone())
                        && let Some(name) = tag.get_name_token()
                        && let Some(ty) = tag.get_type()
                    {
                        let value = self.type_value(&ty, values);
                        info.params.insert(name.get_text().to_owned(), value);
                    }
                }
                N::DocTagReturn => {
                    if info.returns.is_none()
                        && let Some(tag) = LuaDocTagReturn::cast(tag.clone())
                        && let Some(ty) = tag.get_first_type()
                    {
                        info.returns = Some(self.type_value(&ty, values));
                    }
                }
                _ => {}
            }
        }
        if let Some(owner) = comment.get_owner() {
            owners.insert(u32::from(owner.get_range().start()), info);
        }
    }

    fn type_value(&self, ty: &LuaDocType, values: &mut Values) -> ValueId {
        match ty {
            LuaDocType::Name(name) => name
                .get_name_token()
                .and_then(|name| self.names.get(name.get_text()).copied())
                .unwrap_or_else(|| values.unknown()),
            LuaDocType::Func(fun) => {
                let returns = fun
                    .get_return_type_list()
                    .and_then(|list| list.children::<LuaDocType>().next())
                    .map(|ty| self.type_value(&ty, values))
                    .unwrap_or_else(|| values.unknown());
                values.function(returns)
            }
            LuaDocType::Generic(generic) => {
                let name = generic
                    .get_name_type()
                    .and_then(|name| name.get_name_text());
                if name.as_deref() == Some("table") {
                    let table = values.table();
                    if let Some(ty) = generic
                        .get_generic_types()
                        .and_then(|list| list.children::<LuaDocType>().nth(1))
                    {
                        let item = self.type_value(&ty, values);
                        values.write_items(table, item);
                    }
                    table
                } else {
                    name.and_then(|name| self.names.get(&name).copied())
                        .unwrap_or_else(|| values.unknown())
                }
            }
            LuaDocType::Array(array) => {
                let table = values.table();
                if let Some(ty) = array.get_type() {
                    let item = self.type_value(&ty, values);
                    values.write_items(table, item);
                }
                table
            }
            LuaDocType::Nullable(nullable) => nullable
                .get_type()
                .map(|ty| self.type_value(&ty, values))
                .unwrap_or_else(|| values.unknown()),
            LuaDocType::Object(object) => {
                let table = values.table();
                for field in object.get_fields() {
                    let Some(ty) = field.child::<LuaDocType>() else {
                        continue;
                    };
                    let value = self.type_value(&ty, values);
                    let key = name_tokens(field.syntax())
                        .next()
                        .map(|it| it.text().to_owned());
                    if let Some(key) = key {
                        values.write(table, key.into(), value);
                    } else {
                        values.write_items(table, value);
                    }
                }
                table
            }
            LuaDocType::Binary(binary) => {
                let union = values.unknown();
                if let Some((left, right)) = binary.get_types() {
                    let left = self.type_value(&left, values);
                    let right = self.type_value(&right, values);
                    values.copy(left, union);
                    values.copy(right, union);
                }
                union
            }
            _ => values.unknown(),
        }
    }
}

struct CommentProjection {
    range: ByteRange,
    generics: BTreeSet<String>,
    specialized: Vec<Specialized>,
    annotation_lines: Vec<std::ops::Range<usize>>,
    special_cursor: usize,
    annotation_cursor: usize,
}

pub(super) struct Projection {
    pub tokens: Vec<SemanticToken>,
    comments: Vec<CommentProjection>,
    comment_index: usize,
}

impl Projection {
    pub fn into_tokens(self) -> Vec<SemanticToken> {
        let Self {
            tokens, comments, ..
        } = self;
        drop(comments);
        tokens
    }

    fn comment_lines(&mut self, comment: &LuaComment, source: &str) -> Vec<std::ops::Range<usize>> {
        let range = comment.get_range();
        let start = usize::from(range.start());
        let end = usize::from(range.end());
        let text = &source[start..end];
        // The doc CST groups adjacent comments. Reuse its native lexer on
        // this bounded comment region to recover each original comment span.
        let mut annotation_lines = Vec::new();
        let mut lexer = LuaLexer::new(
            Reader::new(text),
            LexerConfig::new(LuaLanguageLevel::Lua54),
            None,
        );
        for token in lexer.tokenize() {
            if !matches!(token.kind, T::TkShortComment | T::TkLongComment) {
                continue;
            }
            let begin = start + token.range.start_offset;
            let finish = start + token.range.end_offset();
            let long = token.kind == T::TkLongComment;
            let begin = begin + if long { 2 } else { 0 };
            let mut offset = begin;
            for physical in source[begin..finish].split_inclusive('\n') {
                let line = physical.trim_end_matches(['\n', '\r']);
                if !long
                    && let Some(tag) = line.strip_prefix("---").map(str::trim_start)
                    && (tag.starts_with('@') || tag.starts_with('|'))
                {
                    let prefix = line.len() - tag.len();
                    self.push(offset as u32, (offset + prefix) as u32, "comment", 0);
                    annotation_lines.push(offset..offset + line.len());
                    let head = tag.split_whitespace().next().unwrap_or(tag);
                    self.push(
                        (offset + prefix) as u32,
                        (offset + prefix + head.len()) as u32,
                        "keyword",
                        DOCUMENTATION,
                    );
                } else {
                    self.push(offset as u32, (offset + line.len()) as u32, "comment", 0);
                }
                offset += physical.len();
            }
        }

        annotation_lines
    }

    pub fn token(&mut self, token: &LuaSyntaxToken) {
        let range = token.text_range();
        while self
            .comments
            .get(self.comment_index)
            .is_some_and(|comment| comment.range.end <= u32::from(range.start()))
        {
            self.comment_index += 1;
        }
        let Some(comment) = self.comments.get_mut(self.comment_index).filter(|comment| {
            comment.range.start <= u32::from(range.start())
                && u32::from(range.end()) <= comment.range.end
        }) else {
            return;
        };
        while comment
            .specialized
            .get(comment.special_cursor)
            .is_some_and(|(special, _, _)| special.end <= u32::from(range.start()))
        {
            comment.special_cursor += 1;
        }
        if comment
            .specialized
            .get(comment.special_cursor)
            .is_some_and(|(special, _, _)| special.start < u32::from(range.end()))
        {
            return;
        }
        while comment
            .annotation_lines
            .get(comment.annotation_cursor)
            .is_some_and(|line| line.end <= usize::from(range.start()))
        {
            comment.annotation_cursor += 1;
        }
        let in_annotation = comment
            .annotation_lines
            .get(comment.annotation_cursor)
            .is_some_and(|line| line.contains(&usize::from(range.start())));
        let kind: T = token.kind().into();
        let parent = token
            .parent()
            .map(|node| node.kind().into())
            .unwrap_or(N::None);
        let (name, modifiers) = match (kind, parent) {
            (T::TkName, N::DocTagClass) => ("class", DECLARATION),
            (T::TkName, N::DocTagAlias | N::DocTagEnum) => ("macro", 0),
            (T::TkName, N::DocTagField | N::DocObjectField) => ("property", DECLARATION),
            (T::TkName, N::DocTagParam | N::DocTagReturn) => ("parameter", 0),
            (T::TkName, N::DocTypedParameter) => ("parameter", DECLARATION),
            (T::TkDots, N::DocTypedParameter) => ("parameter", DECLARATION),
            (T::TkName, N::DocGenericParameter) => ("type", MODIFICATION),
            (T::TkName, N::TypeName) => {
                let extends = extends_name(token);
                if extends {
                    ("class", 0)
                } else if comment.generics.contains(token.text()) {
                    ("type", MODIFICATION)
                } else if token.text() == "self" {
                    ("type", READONLY)
                } else {
                    ("type", 0)
                }
            }
            (T::TkName, N::DocTagCast) => ("variable", 0),
            (T::TkName, N::DocTagMeta) => ("namespace", 0),
            (T::TkName, N::DocTagOperator) => ("operator", 0),
            (T::TkName, N::DocTagDiagnostic) => ("keyword", 0),
            (T::TkName, N::DocDiagnosticCodeList) => ("event", STATIC),
            (T::TkString | T::TkLongString, N::TypeLiteral) => ("string", STATIC),
            (T::TkString, N::DocTagModule) => ("string", super::DEFAULT_LIBRARY),
            (T::TkDocVersionNumber, _) => ("enumMember", 0),
            (T::TkDocVisibility, _) => ("keyword", 0),
            (T::TkDocDetail, N::DocDescription) if in_annotation => ("comment", 0),
            (T::TkName, N::TypeFun) if token.text() == "fun" => ("keyword", 0),
            (T::TkName, N::TypeGeneric) if token.text() == "table" => ("type", 0),
            (T::TkDocSeeContent, _) => ("class", 0),
            _ => return,
        };
        self.push(
            u32::from(token.text_range().start()),
            u32::from(token.text_range().end()),
            name,
            modifiers,
        );
    }

    fn push(&mut self, start: u32, end: u32, kind: &str, modifiers: u32) {
        if start < end {
            let Some(index) = super::LEGEND
                .token_types
                .iter()
                .position(|name| *name == kind)
            else {
                return;
            };
            self.tokens.push(SemanticToken {
                range: ByteRange { start, end },
                kind: TokenTypeId(index as u32),
                modifiers,
            });
        }
    }
}

fn name_tokens(node: &LuaSyntaxNode) -> impl Iterator<Item = LuaSyntaxToken> {
    node.children_with_tokens()
        .filter_map(|it| it.into_token())
        .filter(|token| token.kind() == T::TkName.into())
}

fn extends_name(token: &LuaSyntaxToken) -> bool {
    let Some(parent) = token.parent().and_then(|node| node.parent()) else {
        return false;
    };
    let list = if parent.kind() == N::TypeGeneric.into() {
        parent.parent()
    } else {
        Some(parent)
    };
    list.is_some_and(|list| {
        list.kind() == N::DocTypeList.into()
            && list
                .parent()
                .is_some_and(|tag| tag.kind() == N::DocTagClass.into())
    })
}
