package scopes

type T int
var outer string
var parameter int

type Handler func(parameter int) (outer string)

func Signature(T T) T { return T }

func Shadow(parameter int, value any, channel chan int) (outer string) {
	parameter, fresh := parameter + 1, 2
	_ = fresh
	{
		var parameter = parameter
		_ = parameter
	}
	len := func(value string) int { return 1 }
	_ = len(outer)
	for parameter := range []string{"x"} { _ = parameter }
	_ = parameter
	if local := parameter; local > 0 { _ = local } else { _ = local }
	select {
	case parameter := <-channel: _ = parameter
	case other := <-channel: _ = other
	}
	switch parameter := value.(type) {
	case string: outer = parameter
	case int: _ = parameter
	default: _ = parameter
	}
	closure := func(parameter string) string { return parameter + outer }
	_ = closure(outer)
	_, fresh = parameter, fresh
	return
}

func Identity[T any](value T) T { return value }
func Inference() {
	value := Identity(1)
	_ = value
}
