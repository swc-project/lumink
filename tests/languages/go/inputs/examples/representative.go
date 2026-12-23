package sample

// Record stores a label and a count. [Record.Count] is mutable; [Build] constructs it.
type Record struct {
	Count int
	Label string
	Callback func(int) int
}

type Reader interface {
	Read(value int) string
}

type Alias = Record
type Box[T any] struct { Value T }

func (b Box[T]) Get() T { return b.Value }

const (
	First = iota
	Second
	Caption = "sample"
)

var Global int
var Current Record

//go:noinline
func Build(label string) *Record {
	return &Record{Count: 1, Label: label}
}

func (r *Record) Read(value int) string {
	r.Count += value
	return r.Label
}

func Identity[T any](value T) T { return value }

func Exercise(input []int, mapping map[string]int, channel chan int, value any, flags ...bool) (total int) {
	var array [2]int
	var pointer *Record
	var callback func(int) int
	var truth = true
	var text = "🙂"
	var runeValue = '界'
	var complexValue = 2i
	_, _, _, _, _, _ = pointer, truth, text, runeValue, complexValue, array
	callback = func(n int) int { return n + 1 }
	total = callback(First)
	short, existing := 1, 2
	existing, fresh := existing + 1, short
	_, _ = fresh, flags
	if Global := len(input); Global > 0 {
		total += Global
	} else {
		total--
	}
	for index := 0; index < 2; index++ { total += array[index] }
outer:
	for index, item := range input {
		total += index + item
		if total > 20 { break outer }
	}
	for key, item := range mapping { total += len(key) + item }
	for index := range 2 { total += index }
	select {
	case incoming := <-channel:
		total += incoming
	case channel <- total:
	default:
	}
	switch selected := total; selected {
	case 0, 1: total++
	default: total--
	}
	switch typed := value.(type) {
	case int: total += typed
	case string: total += len(typed)
	case nil: total = 0
	default: _ = typed
	}
	box := Box[string]{Value: "label"}
	text = box.Value
	_ = Identity[int](total)
	_ = box.Get()
	fromMethod := box.Get()
	_ = fromMethod
	defer println(text)
	go println(total)
	return
}

func Unicode(名字 string) string {
	const raw = `first
second`
	_ = raw
	return 名字
}
