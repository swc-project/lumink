//! Independent CST reference for tests and the local comparison harness.
//! Traverse borrowed green nodes to keep the tree baseline free of per-leaf cursors.

use apollo_parser::{Parser, SyntaxKind as A, SyntaxNode, cst::CstNode};
use lumink_language_graphql::{
    GraphqlError,
    parser::{Event, EventKind, Owner, Region, Sink, SyntaxKind as K},
};
use rowan::{GreenNodeData, NodeOrToken};

use super::adapter::ReferenceParser;

pub struct Apollo;

impl ReferenceParser for Apollo {
    fn parse(&mut self, source: &str, sink: &mut impl Sink) -> Result<(), GraphqlError> {
        u32::try_from(source.len()).map_err(|_| GraphqlError::SourceTooLarge)?;
        let parsed = Parser::new(source).parse();
        project(parsed.document().syntax(), sink);
        Ok(())
    }
}

// Only productions that assign a highlight role need a corresponding owner.
// An uninteresting wrapper still occupies one level of the ancestor chain.
fn role(kind: A) -> K {
    match kind {
        A::NAME => K::Name,
        A::DIRECTIVE => K::Directive,
        A::DIRECTIVE_DEFINITION => K::DirectiveDefinition,
        A::DIRECTIVE_LOCATIONS => K::DirectiveLocations,
        A::DESCRIPTION => K::Description,
        A::VARIABLE => K::Variable,
        A::VARIABLE_DEFINITION => K::VariableDefinition,
        A::VARIABLE_DEFINITIONS => K::VariableDefinitions,
        A::ARGUMENT => K::Argument,
        A::ARGUMENTS => K::Arguments,
        A::ARGUMENTS_DEFINITION => K::ArgumentsDefinition,
        A::LIST_VALUE => K::ListValue,
        A::OBJECT_VALUE => K::ObjectValue,
        A::OBJECT_FIELD => K::ObjectField,
        A::ROOT_OPERATION_TYPE_DEFINITION => K::RootOperationTypeDefinition,
        A::ENUM_VALUE => K::EnumValue,
        A::ENUM_VALUE_DEFINITION => K::EnumValueDefinition,
        A::FIELD => K::Field,
        A::FIELD_DEFINITION => K::FieldDefinition,
        A::ALIAS => K::Alias,
        A::NAMED_TYPE => K::NamedType,
        A::INPUT_VALUE_DEFINITION => K::InputValueDefinition,
        A::INPUT_FIELDS_DEFINITION => K::InputFieldsDefinition,
        A::OPERATION_DEFINITION => K::OperationDefinition,
        A::FRAGMENT_DEFINITION => K::FragmentDefinition,
        A::FRAGMENT_NAME => K::FragmentName,
        A::FRAGMENT_SPREAD => K::FragmentSpread,
        A::SCALAR_TYPE_DEFINITION => K::ScalarTypeDefinition,
        A::SCALAR_TYPE_EXTENSION => K::ScalarTypeExtension,
        A::OBJECT_TYPE_DEFINITION => K::ObjectTypeDefinition,
        A::OBJECT_TYPE_EXTENSION => K::ObjectTypeExtension,
        A::INPUT_OBJECT_TYPE_DEFINITION => K::InputObjectTypeDefinition,
        A::INPUT_OBJECT_TYPE_EXTENSION => K::InputObjectTypeExtension,
        A::INTERFACE_TYPE_DEFINITION => K::InterfaceTypeDefinition,
        A::INTERFACE_TYPE_EXTENSION => K::InterfaceTypeExtension,
        A::ENUM_TYPE_DEFINITION => K::EnumTypeDefinition,
        A::ENUM_TYPE_EXTENSION => K::EnumTypeExtension,
        A::UNION_TYPE_DEFINITION => K::UnionTypeDefinition,
        A::UNION_TYPE_EXTENSION => K::UnionTypeExtension,
        A::DIRECTIVE_LOCATION
        | A::EXECUTABLE_DIRECTIVE_LOCATION
        | A::TYPE_SYSTEM_DIRECTIVE_LOCATION => K::DirectiveLocation,
        _ => K::Document,
    }
}

fn token_kind(kind: A, text: &str) -> K {
    match kind {
        A::IDENT => K::Ident,
        A::COMMENT => K::Comment,
        A::STRING => K::String,
        A::INT => K::Int,
        A::FLOAT => K::Float,
        A::SPREAD => K::Spread,
        A::ERROR => K::Error,
        _ if kind.is_keyword() => K::keyword(text).expect("unknown keyword"),
        _ if kind.is_punct() => K::punctuation(text.as_bytes()[0]).expect("unknown punctuation"),
        _ => panic!("unhandled Apollo leaf {kind:?} {text:?}"),
    }
}

fn has(node: &GreenNodeData, kind: A) -> bool {
    node.children().any(|child| A::from(child.kind().0) == kind)
}

fn region(node: &GreenNodeData, parent: &GreenNodeData) -> Option<Region> {
    let parent_kind = A::from(parent.kind().0);
    Some(match A::from(node.kind().0) {
        A::SELECTION_SET => Region::SelectionSet,
        A::ARGUMENTS => Region::Arguments,
        A::VARIABLE_DEFINITION => Region::VariableDefinition,
        A::INPUT_VALUE_DEFINITION if parent_kind != A::INPUT_FIELDS_DEFINITION => {
            Region::ArgumentDefinition
        }
        // The non-null wrapper includes the trailing exclamation mark.
        A::NON_NULL_TYPE if has(node, A::LIST_TYPE) => Region::ListType,
        A::LIST_TYPE if parent_kind != A::NON_NULL_TYPE => Region::ListType,
        A::LIST_VALUE => Region::ListValue,
        A::OBJECT_VALUE => Region::ObjectValue,
        A::FRAGMENT_DEFINITION => Region::Fragment,
        A::ENUM_TYPE_EXTENSION => Region::Enum,
        A::OBJECT_TYPE_EXTENSION | A::INTERFACE_TYPE_EXTENSION | A::INPUT_OBJECT_TYPE_EXTENSION => {
            Region::CompositeType
        }
        A::FIELDS_DEFINITION => Region::Fields {
            implements: has(parent, A::IMPLEMENTS_INTERFACES),
        },
        A::INPUT_FIELDS_DEFINITION | A::ENUM_VALUES_DEFINITION => {
            Region::Fields { implements: false }
        }
        A::VARIABLE => Region::Variable {
            definition: parent_kind == A::VARIABLE_DEFINITION,
        },
        _ => return None,
    })
}

fn boundary(sink: &mut impl Sink, kind: EventKind, at: u32) {
    sink.event(Event {
        kind,
        span: (at..at).into(),
    });
}

fn project(root: &SyntaxNode, sink: &mut impl Sink) {
    let green = root.green();
    let mut start = u32::from(root.text_range().start());
    let mut stack = vec![(
        green.as_ref(),
        green.children(),
        Owner::new(K::Document),
        None,
    )];
    while let Some((parent, children, owner, open)) = stack.last_mut() {
        match children.next() {
            Some(NodeOrToken::Node(data)) => {
                let next = owner.child(role(data.kind().0.into()));
                let group = region(data, parent);
                if let Some(r) = group {
                    boundary(sink, EventKind::Start(r), start);
                }
                stack.push((data, data.children(), next, group));
            }
            Some(NodeOrToken::Token(token)) => {
                let end = start + u32::from(token.text_len());
                let raw: A = token.kind().0.into();
                if raw != A::WHITESPACE {
                    let kind = token_kind(raw, token.text());
                    // Definition regions start after any description.
                    let group = match (owner.kind, kind) {
                        (K::EnumTypeDefinition, K::EnumKw) => Some(Region::Enum),
                        (K::ObjectTypeDefinition, K::TypeKw)
                        | (K::InterfaceTypeDefinition, K::InterfaceKw)
                        | (K::InputObjectTypeDefinition, K::InputKw) => Some(Region::CompositeType),
                        _ => None,
                    };
                    if let Some(r) = group {
                        boundary(sink, EventKind::Start(r), start);
                        *open = group;
                    }
                    sink.event(Event {
                        kind: EventKind::Token {
                            kind,
                            owner: *owner,
                        },
                        span: (start..end).into(),
                    });
                }
                start = end;
            }
            None => {
                if let Some(r) = *open {
                    boundary(sink, EventKind::End(r), start);
                }
                stack.pop();
            }
        }
    }
}

#[test]
fn borrowed_leaves_match_parser_offsets_and_context_through_recovery() {
    let source = "# 😀\r\nquery Q($id: ID!) { item(id: $id, text: \"名\") { name } broken(";
    let parsed = Parser::new(source).parse();
    assert!(parsed.errors().next().is_some());
    let document = parsed.document();
    let root = document.syntax();
    let mut tokens = root
        .descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() != A::WHITESPACE);
    project(root, &mut |event: Event| {
        if let EventKind::Token { kind, owner } = event.kind {
            let token = tokens.next().unwrap();
            let range = token.text_range();
            assert_eq!(kind, token_kind(token.kind(), token.text()));
            assert_eq!(
                event.span,
                (u32::from(range.start())..u32::from(range.end())).into()
            );
            assert_eq!(
                lumink_language_graphql::parser::span_text(source, event.span),
                token.text()
            );
            let mut path = token.parent_ancestors().map(|n| role(n.kind()));
            assert_eq!(Some(owner.kind), path.next());
            assert_eq!(owner.parent, path.next());
            assert_eq!(owner.grandparent, path.next());
        }
    });
    assert!(tokens.next().is_none());
}
