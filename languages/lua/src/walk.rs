//! Share read-only prerequisite events without changing semantic execution order.

use emmylua_parser::{LuaSyntaxNode, LuaSyntaxToken, LuaTokenKind as T};

pub(crate) trait Pass {
    fn node(&mut self, _node: &LuaSyntaxNode) {}

    /// Collect prerequisites and request this leaf for the later projection.
    /// Syntax projections consume all non-whitespace leaves.
    fn prepare_token(&mut self, token: &LuaSyntaxToken) -> bool {
        !matches!(token.kind().to_token(), T::TkWhitespace | T::TkEndOfLine)
    }
}

impl Pass for () {
    fn prepare_token(&mut self, _: &LuaSyntaxToken) -> bool {
        false
    }
}

impl<A: Pass, B: Pass> Pass for (A, B) {
    fn node(&mut self, node: &LuaSyntaxNode) {
        self.0.node(node);
        self.1.node(node);
    }

    fn prepare_token(&mut self, token: &LuaSyntaxToken) -> bool {
        let first = self.0.prepare_token(token);
        let second = self.1.prepare_token(token);
        first || second
    }
}

pub(crate) fn collect(root: &LuaSyntaxNode, passes: &mut impl Pass) -> Vec<LuaSyntaxToken> {
    let mut tokens = Vec::new();
    for element in root.descendants_with_tokens() {
        match element {
            emmylua_parser::LuaSyntaxElement::Node(node) => passes.node(&node),
            emmylua_parser::LuaSyntaxElement::Token(token) => {
                if passes.prepare_token(&token) {
                    tokens.push(token);
                }
            }
        }
    }
    tokens
}
