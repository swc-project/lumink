package declarations

type Base struct { Value int }
type Box[T any] struct { Item T }
type Container struct {
	Base
	*Box[int]
	Callback func(int) bool
}
type Alias = Container
type Callback func(value int) (result bool)
type Recursive *Recursive

const TypedBool bool = true
const UntypedBool = true
const TypedString string = "x"
const UntypedString = "x"
var _ *int

func (b Base) Method() int { return b.Value }
func Use(c Container, err error, _ int) bool {
	_ = c.Base.Value
	_ = c.Box.Item
	_ = c.Method()
	_ = err.Error()
	var values []int
	_ = values
	for _, item := range map[int]string{1: "x"} { _ = item }
	return c.Callback(c.Value)
}
