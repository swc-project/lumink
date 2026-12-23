-- Names, scopes, assignments, calls, and table key roles.
local count = 1
local alias = count
counter = count
local function increment(value, step)
    local saved = value
    do
        local value = step
        saved = saved + value
    end
    return saved + count
end
local copied = increment
local callback = function(item)
    return item
end
local result = copied(count, 2)
local collection = {
    count = result,
    run = callback,
    ["string-key"] = result,
    [count] = alias,
    7,
}
collection.count = result
collection["count"] = count
collection.run(result)
collection.missing(result)
local method_alias = collection.run
method_alias(result)
function collection.adjust(value)
    return increment(value, collection.count)
end
function collection:consume(value)
    self.count = self.count + value
    return self:inspect()
end
function collection:inspect()
    return self.count
end
collection:consume(1)
local function visit(items)
    for index, item in ipairs(items) do
        local index = item
        count = count + index
    end
    for cursor = 1, 3 do
        count = count + cursor
    end
    repeat
        local reduced = count - 1
        count = reduced
    until reduced == 0
end
visit(collection)
local absolute = math.abs(-count)
print(string.upper(tostring(absolute)))
local version = _VERSION
local globals = _G
local unknown = unresolved_global
unresolved_global = unknown
local function invoke(print, self, _ENV)
    print(self)
    return _ENV, print
end
invoke(callback, collection, globals)
do
    local print = callback
    print(result)
    local math = { abs = callback }
    math.abs(result)
end
local late
late = function(input)
    return input
end
late(result)
return collection
