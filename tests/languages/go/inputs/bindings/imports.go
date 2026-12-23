package imports

import (
	"fmt"
	alias "fmt"
	. "fmt"
	_ "embed"
)

// Format uses [fmt.Sprintf] and [alias.Sprintf].
func Format(value int) string {
	alias.Println(value)
	fmt.Println(value)
	return Sprintf("%d", value)
}
