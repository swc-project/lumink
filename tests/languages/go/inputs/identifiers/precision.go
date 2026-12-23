package precision

type int string

type Record struct { Value int }

func use(len func(string) int, true bool, nil int) {
    const iota = 1
    var value int
    _ = len("text")
    _ = true
    _ = nil
    _ = iota
    value &^= 1
    _ = value &^ 2
}
