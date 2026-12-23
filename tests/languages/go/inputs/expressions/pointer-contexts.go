package pointercontexts

type Record struct { Count int }

func (record *Record) Method() int { return record.Count }

func Value(p *int, record *Record) int {
	value := *p
	recordValue := *record
	converted := (*Record)(record)
	factory := new(*Record)
	fromType := *new(Record)
	method := (*Record).Method
	viaValue := (*record).Method()
	viaMethod := method(record)
	fromValue := *new(*p)
	_, _, _, _ = recordValue, converted, factory, fromType
	return value + viaValue + viaMethod + fromValue
}

func Shadow(Record *func() int) int {
	value := (*Record)()
	return value
}
