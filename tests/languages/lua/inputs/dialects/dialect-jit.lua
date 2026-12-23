-- LuaJIT standard extensions without optional LuaJIT 3 syntax.
local ffi = require("ffi")
local bits = bit.band(0xff, 15)
local integer = 1LL
local unsigned = 0xffffffffffffffffULL
local imaginary = 3i
local escaped = "\x41\z  B"
local function collect(...)
    return unpack({ ... })
end
return jit.version, bits, integer, unsigned, imaginary, escaped, collect(ffi)
