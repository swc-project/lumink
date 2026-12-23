#!/usr/bin/env lua
-- Function headers, calls, members, control flow, and tables.
local count <const> = 1
local callback = function(value, step, ...)
    return value + step, ...
end
local function visit(self, value)
    local table_value = { key = value, ["key"] = count, value; false }
    table_value.key = value
    table_value["key"] = value
    return self:consume(table_value), table_value.key
end
function root.member.create(value)
    return math.abs(value), string.upper("ok"), utf8.len("你好")
end
function root.member:consume(value, other)
    self.value = value
    return self:finish(other)
end
callback(visit(root, count), 2)
root.member.create { count }
root.member.create "hello"
root.member.create [[long]]
local a, b, c = nil, true, false
if not a and b or c then
    for key, value in pairs({a, b, c}) do
        if key == 1 or value ~= nil then break end
    end
elseif count <= 4 and count >= 0 then
    goto done
else
    count = #root + -2 * 3 / 4 // 5 % 6 ^ 7 .. "!"
end
repeat count = count - 1 until count == 0
while count < 1 do count = count + 1 end
::done::
local globals = _G
local environment = _ENV
local version = _VERSION
local constants = { math.pi, math.huge, math.maxinteger, math.mininteger }
local streams = { io.stdin, io.stdout, io.stderr, utf8.charpattern }
local path = package.path
local loader = package.loadlib
local reference = print
local async_tag = async
local reference_only = functionality
local member_assignment = { callback = function(value) return value end }
print = callback
print(count)
