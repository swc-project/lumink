-- UTF-16 positions differ from UTF-8 after café, 中文, and 😀.
local value = "😀"; local later = value
local function greet(name)
    local message = "你好 😀 " .. name; print(message)
    return name, message
end
-- 😀 café comment, followed by retained semantic occurrences.
local text = greet("café")
local object = { label = text }; object.label = later
return object.label
