package formats

import "fmt"

func Render(pattern string, args ...any) string { return pattern }

func Format(number int) string {
	fmt.Printf("🙂 number=%d, text=%s; %%", number, "label")
	fmt.Printf("%[2]*.[1]*[3]f", 2, 3, 4.5)
	fmt.Printf("escaped=\x25d", number)
	fmt.Printf(`raw=%d`, number)
	fmt.Printf("broken=%[", number)
	pattern := "%d"
	fmt.Printf(pattern, number)
	_, err := fmt.Println(number)
	_ = err
	text := Render("local=%04d", number)
	return fmt.Sprintf("%s/%d", text, number)
}
