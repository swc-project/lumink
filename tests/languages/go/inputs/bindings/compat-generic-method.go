package compatibility

type Mapper struct{}

func (Mapper) Identity[T any](value T) T { return value }

func Use() int { return Mapper{}.Identity(1) }
