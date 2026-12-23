package shapes

type Handler func()
type Record struct { Field int }
func generic[T any](value T) T { return value }

func empty[T any]() {}
func choose[A, B any](left A, right B) A { return left }

func use(functions []Handler, index int, pointer *int) {
    functions[0]()
    functions[index]()
    (functions[index])()
    var record Record
    _ = map[int]int{index: 1, index + 1: 2, *pointer: 3}
    _ = record.Field
    _ = generic[int](index)
    _ = generic[[]int]([]int{})
    _ = (generic[int])(index)
    empty[int]()
    _ = choose[int, int](index, index)
    _ = choose[int, int]
}
