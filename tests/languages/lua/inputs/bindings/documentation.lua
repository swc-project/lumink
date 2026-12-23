-- Annotation names intentionally overlap ordinary Lua comments.
---@class Base
---@field public value integer
---@field protected update fun(self: Base, amount: number): number
local Base = {}

---@class (exact) Record: Base
---@field private label string
---@field [integer] string
---@operator add(Record): Record
local Record = {}

---@alias Identifier string|integer
---@alias Choice "first"|"second"
---@enum Status
local Status = { ready = 1, done = 2 }

---@generic T: Base
---@param item T
---@param transform fun(value: T): T
---@return T output # transformed value
local function map(item, transform)
    return transform(item)
end

---@param self Record
---@param amount number # number of entries
---@return self owner
function Record:update(amount)
    self.value = amount
    return self
end

---@type Identifier
local identifier = "entry"
---@type Record
local record = setmetatable({ label = identifier }, { __index = Record })
---@type Choice
local choice = "first"
---@type table<string, Record>
local records = { entry = record }
---@type fun(...: string): boolean, string
local handler
---@overload fun(value: string): boolean
local function accept(value)
    return value ~= nil
end

---@see Record
---@version >5.1, JIT
---@deprecated
---@nodiscard
---@async
local function old_accept(value)
    return accept(value)
end

---@diagnostic disable-next-line: undefined-global
external = record
---@cast identifier string
---@module 'queue'
local module_value
---@meta fixture.module
---@type `return string`
local code_type
-- A normal Unicode comment: café 😀.
return map(record, function(value) return value end), Status.ready, records, handler, choice
