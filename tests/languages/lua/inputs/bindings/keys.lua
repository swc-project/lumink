local record = { callback = function() end, ["*"] = 0 }
local selected = record["*"]
selected()
local numeric = { [1] = function() end, ["[1]"] = 0 }
local string_key = numeric["[1]"]
string_key()
