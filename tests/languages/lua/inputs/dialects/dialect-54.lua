-- Lua 5.4 attributes and generic-for closing value.
local answer <const> = 42
local resource <close> = setmetatable({}, { __close = function(self, reason)
    self.reason = reason
end })
local function read(value)
    return value + answer
end
for line in io.lines("values.txt") do
    print(read(tonumber(line)), resource.reason)
end
return answer
