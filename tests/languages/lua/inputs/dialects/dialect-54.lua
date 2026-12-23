-- Lua 5.4 attributes and generic-for closing value.
local answer <const> = 42
local resource <close> = setmetatable({}, { __close = function(self, reason)
    self.reason = reason
end })
local function read(value)
    return value + answer
end
local alias = answer
print(read(alias), resource.reason)
return answer
