/* Compile a single input from stdin. Never call the resulting chunk. */
#include <stdio.h>
#include <stdlib.h>

#include "lua.h"
#include "lauxlib.h"

char *source;
size_t length;
size_t current_offset;

int main(int argc, char **argv) {
  if (argc != 2) return 2;
  length = strtoul(argv[1], NULL, 10);
  source = malloc(length);
  if (!source || fread(source, 1, length, stdin) != length) return 2;
  lua_State *L = luaL_newstate();
  if (!L) return 2;
  int status = luaL_loadbufferx(L, source, length, "=fixture", "t");
  lua_close(L);
  free(source);
  return status == LUA_OK ? 0 : status == LUA_ERRSYNTAX ? 1 : 2;
}
