#!/usr/bin/env lua
-- Short comment with unicode: 你好
--[==[A long comment
with two lines and -- text]==]
local UPPER_CASE_2 = 0x2A
local value <const> = "a\nb\x41\u{1F600}\097\z  
  c"
local literal = [==[long \\ text]==]
local function host(self, argument, ...)
    local nested = { key = 42, [UPPER_CASE_2] = self, [1] = false, }
    return nested.key, nested[argument], ...
end
function root.member.create(item)
    return math.max(item, 1) + -2 * 3 // 4 % 5 ^ 6
end
function root.member:run(other)
    self.data = self.data .. tostring(other)
    return self:finish(other)
end
local a, b, c = nil, true, false
if not a and b or c then
    for k, v in pairs({a, b, c}) do
        if k == 1 or v ~= nil then break end
    end
elseif a <= b and c >= 0 then
    goto done
else
    a = #literal & 7 | (3 ~ 2) << 1 >> 1
end
::done::
print(host(root, "quote\\\" slash\\\\", 5))
