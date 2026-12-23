global <const> print
local function log(prefix, ...messages)
    for i = 1, messages.n do
        print(prefix, messages[i])
    end
end
log("info", "ready", "listening")
