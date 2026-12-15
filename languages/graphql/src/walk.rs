//! Project the parser's immutable tree without allocating a cursor for every element.

use apollo_parser::{SyntaxKind, SyntaxNode};
use lumink_core::ByteRange;
use rowan::{GreenNodeData, NodeOrToken};

#[derive(Clone, Copy)]
pub(super) struct Node<'a> {
    data: &'a GreenNodeData,
    start: u32,
}

impl Node<'_> {
    pub fn kind(self) -> SyntaxKind {
        self.data.kind().0.into()
    }

    pub fn range(self) -> ByteRange {
        (self.start..self.start + u32::from(self.data.text_len())).into()
    }

    pub fn children(&self) -> impl Iterator<Item = (SyntaxKind, ByteRange)> {
        let mut start = self.start;
        self.data.children().map(move |child| {
            let end = start + u32::from(child.text_len());
            let span = ByteRange { start, end };
            start = end;
            (child.kind().0.into(), span)
        })
    }
}

// The two projections inspect at most two ancestors of a token's owning node.
#[derive(Clone, Copy)]
pub(super) struct Owner {
    pub kind: SyntaxKind,
    pub parent: Option<SyntaxKind>,
    pub grandparent: Option<SyntaxKind>,
}

pub(super) trait Projection {
    fn node(&mut self, _node: Node<'_>, _parent: Option<Node<'_>>) {}
    fn token(&mut self, kind: SyntaxKind, span: ByteRange, text: &str, owner: Owner);
}

pub(super) fn project(root: &SyntaxNode, projection: &mut impl Projection) {
    let green = root.green();
    let mut start = u32::from(root.text_range().start());
    let root = Node {
        data: &green,
        start,
    };
    let owner = Owner {
        kind: root.kind(),
        parent: None,
        grandparent: None,
    };
    projection.node(root, None);
    let mut stack = vec![(root, green.children(), owner)];
    while let Some((parent, children, owner)) = stack.last_mut() {
        match children.next() {
            Some(NodeOrToken::Node(data)) => {
                let node = Node { data, start };
                projection.node(node, Some(*parent));
                let next = Owner {
                    kind: node.kind(),
                    parent: Some(owner.kind),
                    grandparent: owner.parent,
                };
                stack.push((node, data.children(), next));
            }
            Some(NodeOrToken::Token(token)) => {
                // Account for every leaf, including trivia and recovery tokens.
                let end = start + u32::from(token.text_len());
                projection.token(
                    token.kind().0.into(),
                    ByteRange { start, end },
                    token.text(),
                    *owner,
                );
                start = end;
            }
            None => {
                stack.pop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use apollo_parser::{Parser, SyntaxToken, cst::CstNode};

    use super::*;

    struct CheckTokens<I>(I);

    impl<I: Iterator<Item = SyntaxToken>> Projection for CheckTokens<I> {
        fn token(&mut self, kind: SyntaxKind, span: ByteRange, text: &str, owner: Owner) {
            let token = self.0.next().unwrap();
            let range = token.text_range();
            assert_eq!(kind, token.kind());
            assert_eq!(
                span,
                (u32::from(range.start())..u32::from(range.end())).into()
            );
            assert_eq!(text, token.text());
            let mut path = token.parent_ancestors().map(|node| node.kind());
            assert_eq!(Some(owner.kind), path.next());
            assert_eq!(owner.parent, path.next());
            assert_eq!(owner.grandparent, path.next());
        }
    }

    #[test]
    fn borrowed_leaves_match_parser_offsets_and_context_through_recovery() {
        let parsed =
            Parser::new("# 😀\r\nquery Q($id: ID!) { item(id: $id, text: \"名\") { name } broken(")
                .parse();
        assert!(parsed.errors().next().is_some());
        let document = parsed.document();
        let root = document.syntax();
        let tokens = root
            .descendants_with_tokens()
            .filter_map(|e| e.into_token());
        let mut check = CheckTokens(tokens);
        project(root, &mut check);
        assert!(check.0.next().is_none());
    }
}
