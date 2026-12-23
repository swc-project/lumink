-- Lua 5.2 environment, labels, and bit library.
local _ENV = _G
local value = bit32.band(0x1.ep+3, 3)
::again::
value = value - 1
if value > 0 then
    goto again
end
local unpacked = table.unpack({ value })
return unpacked, rawlen({ value })
