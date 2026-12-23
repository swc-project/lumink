# Third-party notices

## Dart SDK

Copyright (c) 2012, 2018, the Dart project authors. All rights reserved.

This parser adapts parts of the Dart SDK scanner and parser. The SDK's
[license](licenses/LICENSE-DART-BSD-3-Clause.txt) and
[authors list](licenses/DART-AUTHORS.txt) accompany this package.

- The scanner adapts interpolation, identifier checks, and delimiter
  recovery. It resumes strings with a stack and recovers missing braces
  without inserting source text.
- Type lookahead adapts the SDK's rules for type references, method type
  arguments, and variance. The scanner keeps adjacent closing angles separate.
- Declarations adapt operator parsing, pattern lookahead, and metadata
  adjacency checks. The parser joins operator tokens at the declaration.
- Expressions adapt string interpolation and collection entry parsing.
  Missing text produces zero-width errors.

## Scanner design

The identifier mask and packed keyword lookup draw on the SWC Next
ECMAScript lexer ([Apache-2.0](LICENSE-APACHE)). SWC Next credits Yuku for
the identifier block technique (MIT, copyright 2026 Yuku).
