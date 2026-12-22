/* Included in llex.c after the original scanner. One input buffer, one
   character already read. At EOZ the unread count is no longer meaningful. */
static int llex(LexState *ls, SemInfo *info) {
  int token = scan(ls, info);
  if (token == TK_EOS) return token;
  char character[2] = {0};
  const char *kind;
  switch (token) {
    case TK_NAME: kind = "Name"; break;
    case TK_INT: case TK_FLT: kind = "Number"; break;
    case TK_STRING: kind = source[start] == '[' ? "LongString" : "String"; break;
    default:
      if (token >= FIRST_RESERVED)
        kind = luaX_tokens[token - FIRST_RESERVED];
      else {
        character[0] = (char)token;
        kind = character;
      }
  }
  printf("token %zu %zu %s\n", start, offset(ls), kind);
  return token;
}
