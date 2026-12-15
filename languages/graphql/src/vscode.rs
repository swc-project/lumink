//! Native CST projection into the official source.graphql scope vocabulary.

use apollo_parser::{SyntaxKind as K, SyntaxNode};
use lumink_core::{ByteRange, VscodeSyntaxBuilder};

use crate::walk::{self, Node, Owner};

type Scopes = &'static [&'static str];

pub(super) fn collect(root: &SyntaxNode, source: &str) -> VscodeSyntaxBuilder {
    let mut plan = Plan {
        source,
        builder: VscodeSyntaxBuilder::new(),
    };
    plan.layer((0..source.len() as u32).into(), &["source.graphql"]);
    walk::project(root, &mut plan);
    plan.builder
}

struct Plan<'source> {
    source: &'source str,
    builder: VscodeSyntaxBuilder,
}

impl walk::Projection for Plan<'_> {
    fn node(&mut self, node: Node<'_>, parent: Option<Node<'_>>) {
        let scopes: Scopes = match node.kind() {
            K::SELECTION_SET => &["meta.selectionset.graphql"],
            K::ARGUMENTS => &["meta.arguments.graphql"],
            K::VARIABLE_DEFINITION | K::INPUT_VALUE_DEFINITION
                if parent.is_some_and(|parent| parent.kind() != K::INPUT_FIELDS_DEFINITION) =>
            {
                &["meta.variables.graphql"]
            }
            K::LIST_TYPE => &["meta.type.list.graphql"],
            K::LIST_VALUE => &["meta.listvalues.graphql"],
            K::OBJECT_VALUE => &["meta.objectvalues.graphql"],
            K::FRAGMENT_DEFINITION => &["meta.fragment.graphql"],
            K::ENUM_TYPE_DEFINITION | K::ENUM_TYPE_EXTENSION => &["meta.enum.graphql"],
            K::OBJECT_TYPE_DEFINITION
            | K::INTERFACE_TYPE_DEFINITION
            | K::INPUT_OBJECT_TYPE_DEFINITION
            | K::OBJECT_TYPE_EXTENSION
            | K::INTERFACE_TYPE_EXTENSION
            | K::INPUT_OBJECT_TYPE_EXTENSION => &["meta.type.interface.graphql"],
            K::FIELDS_DEFINITION | K::INPUT_FIELDS_DEFINITION | K::ENUM_VALUES_DEFINITION => {
                &["meta.type.object.graphql"]
            }
            K::VARIABLE => {
                self.layer(
                    node.range(),
                    if parent.is_some_and(|parent| parent.kind() == K::VARIABLE_DEFINITION) {
                        &["variable.parameter.graphql"]
                    } else {
                        &["variable.graphql"]
                    },
                );
                return;
            }
            _ => &[],
        };
        if !scopes.is_empty() {
            let mut span = node.range();
            if node.kind() == K::LIST_TYPE
                && let Some(parent) = parent.filter(|parent| parent.kind() == K::NON_NULL_TYPE)
            {
                span.end = parent.range().end;
            }
            if matches!(
                node.kind(),
                K::OBJECT_TYPE_DEFINITION
                    | K::INTERFACE_TYPE_DEFINITION
                    | K::INPUT_OBJECT_TYPE_DEFINITION
                    | K::ENUM_TYPE_DEFINITION
            ) && let Some((_, keyword)) = node.children().find(|(kind, _)| kind.is_keyword())
            {
                span.start = keyword.start;
            }
            let implements_body = node.kind() == K::FIELDS_DEFINITION
                && parent.is_some_and(|parent| {
                    parent
                        .children()
                        .any(|(kind, _)| kind == K::IMPLEMENTS_INTERFACES)
                });
            self.layer(
                if implements_body {
                    span
                } else {
                    self.leading(span)
                },
                scopes,
            );
        }
        if matches!(node.kind(), K::DIRECTIVE | K::DIRECTIVE_DEFINITION) {
            let start = node.children().find(|(kind, _)| *kind == K::AT);
            let name = node.children().find(|(kind, _)| *kind == K::NAME);
            if let (Some((_, at)), Some((_, name))) = (start, name) {
                let gap = &self.source.as_bytes()[at.end as usize..name.start as usize];
                if gap.iter().all(|byte| matches!(byte, b' ' | b'\t')) {
                    self.layer(
                        (at.start..name.end).into(),
                        &["entity.name.function.directive.graphql"],
                    );
                } else {
                    self.layer(at, &["entity.name.function.directive.graphql"]);
                    self.layer(name, &["entity.name.function.directive.graphql"]);
                }
            }
        }
    }

    fn token(&mut self, kind: K, span: ByteRange, text: &str, owner: Owner) {
        if matches!(
            owner.kind,
            K::DIRECTIVE_LOCATION
                | K::EXECUTABLE_DIRECTIVE_LOCATION
                | K::TYPE_SYSTEM_DIRECTIVE_LOCATION
        ) {
            self.layer(span, &["support.type.location.graphql"]);
            return;
        }
        if owner.kind == K::NAME {
            let scope = name_scopes(owner, text);
            let span = if matches!(owner.parent, Some(K::ENUM_VALUE | K::ENUM_VALUE_DEFINITION)) {
                self.leading(span)
            } else {
                span
            };
            self.layer(span, scope);
            return;
        }
        let scope: Scopes = match kind {
            K::WHITESPACE | K::DOLLAR | K::AT => &[],
            K::COMMENT => {
                let whole = self.leading(span);
                self.layer(whole, &["comment.line.graphql.js"]);
                self.layer(
                    (whole.start..span.start).into(),
                    &["punctuation.whitespace.comment.leading.graphql"],
                );
                return;
            }
            K::STRING => {
                self.string(span, text, owner.parent == Some(K::DESCRIPTION));
                return;
            }
            K::INT | K::FLOAT => &["constant.numeric.float.graphql"],
            K::true_KW | K::false_KW => &["constant.language.boolean.graphql"],
            K::null_KW => &["constant.language.null.graphql"],
            K::EQ => &["punctuation.assignment.graphql"],
            K::COLON => {
                if owner.kind == K::OBJECT_FIELD {
                    &["punctuation.graphql"]
                } else {
                    &["punctuation.colon.graphql"]
                }
            }
            K::COMMA => match owner.kind {
                K::VARIABLE_DEFINITIONS | K::ARGUMENTS_DEFINITION => {
                    &["meta.variables.graphql", "punctuation.comma.graphql"]
                }
                K::OBJECT_VALUE | K::LIST_VALUE => &[],
                _ => &["punctuation.comma.graphql"],
            },
            K::BANG => &["keyword.operator.nulltype.graphql"],
            K::AMP => &["keyword.operator.logical.graphql"],
            K::PIPE if owner.kind == K::DIRECTIVE_LOCATIONS => &[],
            K::PIPE => &["punctuation.or.graphql"],
            K::SPREAD => &["keyword.operator.spread.graphql"],
            K::L_CURLY | K::R_CURLY => {
                if owner.kind == K::OBJECT_VALUE {
                    &["meta.brace.curly.graphql"]
                } else {
                    &["punctuation.operation.graphql"]
                }
            }
            K::L_PAREN | K::R_PAREN => {
                if owner.kind == K::ARGUMENTS {
                    &["meta.brace.round.directive.graphql"]
                } else {
                    &["meta.brace.round.graphql"]
                }
            }
            K::L_BRACK | K::R_BRACK => &["meta.brace.square.graphql"],
            kind if kind.is_keyword() => {
                if owner.parent == Some(K::ROOT_OPERATION_TYPE_DEFINITION) {
                    &["variable.arguments.graphql"]
                } else {
                    keyword_scopes(text)
                }
            }
            _ => &[],
        };
        self.layer(span, scope);
    }
}

impl Plan<'_> {
    fn layer(&mut self, range: ByteRange, scopes: Scopes) {
        self.builder.push_layer(range, scopes);
    }

    fn leading(&self, span: ByteRange) -> ByteRange {
        let bytes = self.source.as_bytes();
        let mut start = span.start as usize;
        while start > 0 && matches!(bytes[start - 1], b' ' | b'\t') {
            start -= 1;
        }
        (start as u32..span.end).into()
    }

    fn string(&mut self, span: ByteRange, raw: &str, description: bool) {
        let triple = raw.starts_with("\"\"\"");
        if description {
            self.layer(
                span,
                if triple {
                    &["comment.block.documentation.graphql"]
                } else {
                    &["comment.line.documentation.graphql"]
                },
            );
            if !triple && raw.starts_with('"') {
                self.layer(
                    (span.start..span.start + 1).into(),
                    &["punctuation.whitespace.comment.leading.graphql"],
                );
            }
            return;
        }
        self.layer(
            span,
            if triple {
                &["string.quoted.triple.graphql"]
            } else {
                &["string.quoted.double.graphql"]
            },
        );
        let width = if triple { 3 } else { 1 };
        if raw.starts_with('"') {
            self.layer(
                (span.start..(span.start + width).min(span.end)).into(),
                &["punctuation.definition.string.begin.graphql"],
            );
        }
        let closed = if triple {
            raw.len() >= 6 && raw.ends_with("\"\"\"")
        } else {
            raw.len() >= 2 && raw.ends_with('"')
        };
        if closed {
            self.layer(
                (span.end - width..span.end).into(),
                &["punctuation.definition.string.end.graphql"],
            );
        }
        let text = raw.as_bytes();
        let mut offset = 0;
        while offset + 1 < text.len() {
            if text[offset] != b'\\' {
                offset += 1;
                continue;
            }
            let mut end = offset + 2;
            let escaped = if triple {
                if text[offset + 1..].starts_with(b"\"\"\"") {
                    end = offset + 4;
                    true
                } else {
                    false
                }
            } else if text[offset + 1] == b'u' {
                if text
                    .get(end..end + 4)
                    .is_some_and(|digits| digits.iter().all(u8::is_ascii_hexdigit))
                {
                    end += 4;
                    true
                } else {
                    false
                }
            } else {
                matches!(
                    text[offset + 1],
                    b'/' | b'\'' | b'"' | b'\\' | b'n' | b'r' | b't' | b'b' | b'f'
                )
            };
            if escaped {
                self.layer(
                    (span.start + offset as u32..span.start + end as u32).into(),
                    &["constant.character.escape.graphql"],
                );
            }
            offset = end;
        }
    }
}

fn name_scopes(owner: Owner, text: &str) -> Scopes {
    let Some(context) = owner.parent else {
        return &[];
    };
    match context {
        K::VARIABLE | K::DIRECTIVE | K::DIRECTIVE_DEFINITION => &[],
        K::NAMED_TYPE => {
            if matches!(text, "Int" | "Float" | "String" | "Boolean" | "ID") {
                &["support.type.builtin.graphql"]
            } else {
                &["support.type.graphql"]
            }
        }
        K::SCALAR_TYPE_DEFINITION | K::SCALAR_TYPE_EXTENSION => &["entity.scalar.graphql"],
        K::ENUM_TYPE_DEFINITION | K::ENUM_TYPE_EXTENSION => &["support.type.enum.graphql"],
        K::OBJECT_TYPE_DEFINITION
        | K::INTERFACE_TYPE_DEFINITION
        | K::INPUT_OBJECT_TYPE_DEFINITION
        | K::UNION_TYPE_DEFINITION
        | K::OBJECT_TYPE_EXTENSION
        | K::INTERFACE_TYPE_EXTENSION
        | K::INPUT_OBJECT_TYPE_EXTENSION
        | K::UNION_TYPE_EXTENSION => &["support.type.graphql"],
        K::FRAGMENT_NAME => {
            if owner.grandparent == Some(K::FRAGMENT_DEFINITION) {
                &["entity.name.fragment.graphql"]
            } else {
                &["variable.fragment.graphql"]
            }
        }
        K::OPERATION_DEFINITION => &["entity.name.function.graphql"],
        K::FIELD | K::FIELD_DEFINITION => &["variable.graphql"],
        K::ALIAS => &["string.unquoted.alias.graphql"],
        K::ARGUMENT => &["variable.parameter.graphql"],
        K::INPUT_VALUE_DEFINITION => {
            if owner.grandparent == Some(K::INPUT_FIELDS_DEFINITION) {
                &["variable.graphql"]
            } else {
                &["variable.parameter.graphql"]
            }
        }
        K::OBJECT_FIELD => &["constant.object.key.graphql", "string.unquoted.graphql"],
        K::ENUM_VALUE | K::ENUM_VALUE_DEFINITION => &["constant.character.enum.graphql"],
        K::DIRECTIVE_LOCATION
        | K::EXECUTABLE_DIRECTIVE_LOCATION
        | K::TYPE_SYSTEM_DIRECTIVE_LOCATION => &["support.type.location.graphql"],
        _ => &[],
    }
}

fn keyword_scopes(text: &str) -> Scopes {
    match text {
        "query" | "mutation" | "subscription" => &["keyword.operation.graphql"],
        "fragment" => &["keyword.fragment.graphql"],
        "on" => &["keyword.on.graphql"],
        "scalar" => &["keyword.scalar.graphql"],
        "enum" => &["keyword.enum.graphql"],
        "interface" => &["keyword.interface.graphql"],
        "input" => &["keyword.input.graphql"],
        "union" => &["keyword.union.graphql"],
        "schema" => &["keyword.schema.graphql"],
        "directive" => &["keyword.directive.graphql"],
        "repeatable" => &["keyword.repeatable.graphql"],
        "implements" => &["keyword.implements.graphql"],
        "type" | "extend" => &["keyword.type.graphql"],
        _ => &[],
    }
}
