package imports

import (
    named "example.net/named"
    _ "example.net/sideeffects"
    . "example.net/dot"
    "example.net/ordinary"
)

type Record struct {
    named.External
    *ordinary.Item
}

func use() {
    named.Call()
    ordinary.Call()
}
