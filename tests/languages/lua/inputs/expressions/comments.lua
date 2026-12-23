-- short comment with café 😀
    -- leading indentation
local value = 1 -- trailing comment
--- documentation prose
---- four dashes
--[[long comment]] local after = true
  --[==[long comment
with -- text and 你好
--]==]
---@class Record: Base
---@field value integer
---@param value number
---@return string output
local function describe(value)
    -- body comment
    return "value"
end
