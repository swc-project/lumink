local function greet(value)
    return value
end
function root.run(value)
    return greet(value)
end
function root:finish(value)
    return self, value
end
print(greet("café 😀"))
