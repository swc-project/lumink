// Invoke the pinned SDK front end without the analyzer or a project index.
import 'dart:convert';
import 'dart:io';

import 'package:_fe_analyzer_shared/src/parser/experimental_features.dart';
import 'package:_fe_analyzer_shared/src/parser/parser.dart';
import 'package:_fe_analyzer_shared/src/scanner/scanner.dart';
import 'package:_fe_analyzer_shared/src/scanner/token.dart' show TokenType;

// Parser rewrites can turn keywords such as "new" into identifiers.
// Capture the physical class independently from listener roles.
String tokenClass(Token token) {
  if (token.isKeywordOrIdentifier) return 'word';
  return switch (token.type) {
    TokenType.INT ||
    TokenType.INT_WITH_SEPARATORS ||
    TokenType.HEXADECIMAL ||
    TokenType.HEXADECIMAL_WITH_SEPARATORS ||
    TokenType.DOUBLE ||
    TokenType.DOUBLE_WITH_SEPARATORS => 'number',
    TokenType.STRING => 'string',
    TokenType.SINGLE_LINE_COMMENT ||
    TokenType.MULTI_LINE_COMMENT ||
    TokenType.SCRIPT_TAG => 'comment',
    _ => 'symbol',
  };
}

class Facts extends ErrorCollectingListener {
  final Map<int, int> offsets = {};
  final buffer = StringBuffer();

  Facts(String source) {
    var byte = 0;
    var unit = 0;
    for (final rune in source.runes) {
      offsets[unit] = byte;
      unit += rune < 0x10000 ? 1 : 2;
      byte += rune < 0x80 ? 1 : utf8.encode(String.fromCharCode(rune)).length;
    }
    offsets[unit] = byte;
  }

  void add(String kind, Token t) {
    if (t.isSynthetic || t is ErrorToken) return;
    final start = offsets[t.charOffset];
    final end = offsets[t.charOffset + t.charCount];
    if (start != null && end != null && start < end) {
      final suffix = kind == 'L' ? ' ${tokenClass(t)}' : '';
      buffer.writeln('$kind $start $end$suffix');
    }
  }

  @override
  void handleIdentifier(Token token, IdentifierContext context) {
    if (context.inDeclaration || context == IdentifierContext.catchParameter)
      add('D', token);
  }

  @override
  void beginExtensionDeclaration(Token? augment, Token keyword, Token? name) {
    if (name != null) add('D', name);
  }

  @override
  void beginExtensionTypeDeclaration(
    Token? augment,
    Token keyword,
    Token name,
  ) => add('D', name);

  @override
  void handleDeclaredVariablePattern(
    Token? keyword,
    Token variable, {
    required bool inAssignmentPattern,
  }) => add('D', variable);

  @override
  void handleOperatorName(Token operatorKeyword, Token token) =>
      add('D', token);

  @override
  void beginTypeArguments(Token token) => add('A', token);

  @override
  void beginTypeVariables(Token token) => add('T', token);

  @override
  void handleInterpolationExpression(Token leftBracket, Token? rightBracket) =>
      add('I', leftBracket);
}

void main(List<String> paths) {
  for (final path in paths) {
    final source = File(path).readAsStringSync();
    final facts = Facts(source);
    final scan = scanString(source, includeComments: true);
    Parser(
      facts,
      experimentalFeatures: const DefaultExperimentalFeatures(),
    ).parseUnit(scan.tokens);
    for (Token? t = scan.tokens; t != null; t = t.next) {
      for (Token? c = t.precedingComments; c != null; c = c.next) {
        facts.add('L', c);
      }
      if (t.isEof) break;
      facts.add('L', t);
    }
    final errors = facts.recoverableErrors.length;
    stdout.writeln('FILE ${scan.hasErrors && errors == 0 ? 1 : errors}');
    stdout.write(facts.buffer);
  }
}
