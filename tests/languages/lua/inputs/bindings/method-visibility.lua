---@class Queue
local Queue = {}

---@protected
function Queue:drain() end

---@public
function Queue:flush()
    self:drain()
end
