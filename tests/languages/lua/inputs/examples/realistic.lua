-- Bounded in-memory job queue with subscriptions and history.
---@class QueueJob
---@field id integer
---@field payload string
---@field attempts integer
---@field done boolean

---@class JobQueue
---@field capacity integer
---@field pending QueueJob[]
---@field history table<integer, QueueJob>
---@field subscribers table<string, fun(job: QueueJob)>
local Queue = {}
Queue.__index = Queue

---@param capacity integer
---@return JobQueue queue
function Queue.new(capacity)
    assert(capacity > 0, "capacity must be positive")
    local queue = setmetatable({
        capacity = capacity,
        pending = {},
        history = {},
        subscribers = {},
        next_id = 1,
    }, Queue)
    return queue
end

---@param name string
---@param callback fun(job: QueueJob)
function Queue:subscribe(name, callback)
    self.subscribers[name] = callback
end

---@param name string
function Queue:unsubscribe(name)
    self.subscribers[name] = nil
end

---@param payload string
---@return integer? id
---@return string? reason
function Queue:push(payload)
    if #self.pending >= self.capacity then
        return nil, "queue is full"
    end
    local job = {
        id = self.next_id,
        payload = payload,
        attempts = 0,
        done = false,
    }
    self.next_id = self.next_id + 1
    self.pending[#self.pending + 1] = job
    self.history[job.id] = job
    return job.id
end

---@param process fun(payload: string): boolean
---@return integer completed
function Queue:drain(process)
    local completed = 0
    local retry = {}
    for _, job in ipairs(self.pending) do
        job.attempts = job.attempts + 1
        local ok, accepted = pcall(process, job.payload)
        if ok and accepted then
            job.done = true
            completed = completed + 1
            for name, callback in pairs(self.subscribers) do
                local notified, reason = pcall(callback, job)
                if not notified then
                    print(string.format("subscriber %s: %s", name, reason))
                end
            end
        else
            retry[#retry + 1] = job
        end
    end
    self.pending = retry
    return completed
end

---@param id integer
---@return QueueJob? job
function Queue:find(id)
    return self.history[id]
end

---@return string
function Queue:summary()
    return string.format("%d/%d jobs waiting", #self.pending, self.capacity)
end

local queue = Queue.new(4)
local observed = {}
queue:subscribe("audit", function(job)
    observed[#observed + 1] = job.id
end)
local id, reason = queue:push("héllo 😀")
if not id then
    error(reason)
end
queue:drain(function(payload)
    return #payload > 0
end)
queue:unsubscribe("audit")
local completed = queue:find(id)
print(queue:summary(), completed and completed.done, #observed)
return Queue
