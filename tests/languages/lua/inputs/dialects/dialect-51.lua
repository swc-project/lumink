-- Lua 5.1 globals, legacy module environment, and varargs.
local unpacked = unpack({ 1, 2 })
local environment = getfenv(1)
local function gather(...)
    local arguments = { ... }
    return unpack(arguments)
end
setfenv(gather, environment)
local loaded = loadstring("return 1")
local version = _VERSION
return gather(unpacked), loaded, version
