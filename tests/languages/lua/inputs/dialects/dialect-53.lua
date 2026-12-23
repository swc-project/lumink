-- Lua 5.3 integer arithmetic, bit operators, and UTF-8 library.
local value = 17 // 3
local mask = (value << 2) | 1
local selected = mask & 7
local inverted = ~selected ~ mask
local shifted = inverted >> 1
local text = utf8.char(0x1F600)
local length = utf8.len(text)
return shifted, length, math.type(value)
