# Dart SDK

Parts of this parser are adapted from the Dart SDK at
[24d809390211d757498624e6af8db7d356dc5f2b](https://github.com/dart-lang/sdk/tree/24d809390211d757498624e6af8db7d356dc5f2b/pkg/_fe_analyzer_shared/lib/src).
The [license](licenses/LICENSE-DART-BSD-3-Clause.txt) and
[authors](licenses/DART-AUTHORS.txt) accompany this package.

* `lexer.rs` adapts the interpolation dispatch and identifier checks in
  `scanner/abstract_scanner.dart` (`tokenizeStringInterpolation`,
  `tokenizeInterpolatedIdentifier`), and the delimiter recovery decisions
  in `discardOpenLt` and `discardBeginGroupUntil`. An explicit stack resumes
  strings. The indentation rules from `getOffsetForCurlyBracketRecoveryStart`
  and `_spacesAtStartOfLogicalLineOf` run only for unclosed braces. The
  parser compares indentation at the actual closing token and leaves the
  outer brace in the input without rescanning or inserting synthetic text.
* `parser/types.rs` adapts `isValidNonRecordTypeReference`,
  `computeMethodTypeArguments` and the readable follower predicate in
  `parser/type_info.dart` and the variance test in
  `parser/type_info_impl.dart` (`_isVarianceModifier`).
  The scanner stores separate greater-than signs
  to avoid rewriting the token list.
* `parser/declarations.rs` adapts the generic-method and operator branches of
  `parseOperatorName`, the collection lookahead of `skipOuterPattern` and
  the adjacency check in `parseArgumentsOptMetadata` in
  `parser/parser_impl.dart`. Operator declarations combine contiguous
  bracket and shift tokens at the point of use.
* `parser/expressions.rs` adapts the two interpolation branches of
  `parseSingleLiteralString` and `parseIdentifierExpression` in
  `parser/parser_impl.dart`. It also adapts `_splitFollowingQuestionPeriod`
  by emitting two events at collection entry boundaries. Missing source
  text is represented by zero-width errors.

Copyright (c) 2012, 2018, the Dart project authors. All rights reserved.

# Scanner design references

The identifier mask in `lexer/identifier.rs` and packed keyword lookup in
`lexer/kind.rs` follow ideas from the [SWC Next ECMAScript lexer](https://github.com/swc-project/swc-next/tree/4e52e16cb57a57c09e3b961fd6dff0c299b54ffe/crates/swc_ecma_parser/src/lexer)
and [its keyword table](https://github.com/swc-project/swc-next/blob/4e52e16cb57a57c09e3b961fd6dff0c299b54ffe/crates/swc_ecma_parser/src/lexer.rs)
([Apache-2.0](LICENSE-APACHE)). SWC Next credits
[Yuku](https://github.com/yuku-toolchain/yuku) for the identifier block
technique ([MIT, copyright 2026 Yuku](https://github.com/swc-project/swc-next/blob/4e52e16cb57a57c09e3b961fd6dff0c299b54ffe/THIRD_PARTY_NOTICES#yuku)).
This scanner keeps one forward-only block, derives the byte classes from
Dart's ASCII rules and checks its own multiplier against all Dart spellings.
