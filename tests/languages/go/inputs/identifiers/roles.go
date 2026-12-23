//go:build linux
// +build linux

package sample

import remote "example.net/remote"

type Number int
type Alias = Number
type Pair[T any] struct {
    First T
    Next *Pair[T]
    Tag string `json:"tag"`
}
type Reader interface {
    Read([]byte) (int, error)
}
type Constraint interface { ~int | ~string }

const Count, Next = 1, 2
const Truth = true
const Sequence = iota
var Global map[string]*Pair[int]

func Echo[T any](value T) T { return value }

func (pair *Pair[T]) Read(data []byte) (size int, err error) {
    pair.Tag = "hello\\world\n\u754c"
    return len(data), nil
}

func use(channel chan int, value any) {
    pair := Pair[int]{First: 3, Tag: `raw\ntext`}
    _ = '界'
    _ = '\n'
    _ = .25 + 2i
    pair.Read([]byte("data"))
    Echo[int](Count)
    remote.Call()
    _ = pair.Tag
    _ = make(map[string]int, 2)
    _ = new(Pair[int])
    _ = []int{1: 2}
    for index, item := range []int{1, 2} {
        if index != 0 && item > 0 { continue }
    }
loop:
    for {
        select {
        case received := <-channel:
            _ = received
        default:
            break loop
        }
    }
    switch current := value.(type) {
    case nil:
        _ = current
    case *Pair[int]:
        _ = current.First
    }
    defer recover()
    go println(false)
}
