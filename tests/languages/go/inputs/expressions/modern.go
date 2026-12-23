package modern

type Inner struct { Value int }
type Outer struct { Inner }

var Current = Outer{Value: 3}

func Identity[T any](value T) T { return value }

func Run() int {
	pointer := new(42)
	var callback func(int) int = Identity
	return callback(*pointer) + Current.Value
}
