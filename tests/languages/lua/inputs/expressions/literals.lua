local numbers = { 0, 42, 1.5, .25, 1., 2e3, 2e-3, 2e+3, 0x2A, 0xA.Bp+2, 0x.8p-1, 0xA.Bp2 }
local single = 'quote\' slash\\ newline\n tab\t'
local double = "quote\" slash\\ byte\097 hex\x41 unicode\u{1F600} invalid\q"
local space = "trim\z  
  remaining"
local short = 'value'   ; local next_value = "text"
local long = [==[first line
second line with ]=] and \\ text
last line]==]   ; local after = true
local unicode = "café 😀 你好"
local binary = 3 & 1 | (3 ~ 2) << 1 >> 1
