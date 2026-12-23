// Package inventory maintains a small concurrent index.
package inventory

import (
    "fmt"
    alias "io"
    _ "embed"
    . "math"
)

const (
    limit = 1_024
    greeting string = "世界\n%[1]s %%"
)

var ready bool = true
var sink alias.Writer
var sizes = map[string]int{"small": 2}

type Key = string
type Number interface { ~int | ~float64 }
type Pair[A, B any] struct {
    Left A `json:"left"`
    Right B
    Next *Pair[A, B]
}
type Writer interface {
    Write(data []byte) (n int, err error)
    alias.Closer
}
type Transform func(value int) (int, error)

func Map[T any, U comparable](values []T, apply func(T) U) []U {
    result := make([]U, 0, len(values))
    for _, value := range values {
        result = append(result, apply(value))
    }
    return result
}

func (w *Writer) Close() error {
    defer fmt.Println("closing")
    return nil
}

func inspect(input any, output chan<- int) {
    count, total := 0, 0
    var local *Pair[int, string]
    local = &Pair[int, string]{Left: 7, Right: greeting}
    total += local.Left
    for index := 0; index < limit; index++ {
        count = index + total
    }
    if count > 0 && ready {
        output <- count
    }
    switch value := input.(type) {
    case string:
        fmt.Printf("value=%q\n", value)
    case int, float64:
        fmt.Println(value)
    default:
        panic("unexpected")
    }
    _ = local.Next
    _ = Map[int, string]([]int{1, 2}, fmt.Sprint)
    _ = Sqrt(4)
}
