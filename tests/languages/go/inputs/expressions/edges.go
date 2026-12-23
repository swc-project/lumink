package edges

type Element struct { Value int }
var nested **Element
var pointer = new(**Element)

func Read(item *Element) int {
    return (*item).Value
}

func use(values []int, item *Element) {
    address := &*item
    product := 2 * *address
    values[0] = product
    _ = Read (item)
    _ = Read(item)
outer:
    for {
        if product > 0 { break outer }
        continue outer
    }
    goto done
done:
    _ = values
}
