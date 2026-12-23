/* A multiline comment with 世界.
   Second line. */
package literals

//go:generate echo literals
var 文本 = "世界\n\t\x41\u4e16\U0001F600\101\\\" %02d %v %%"
var raw = `line one %s
line two 世界 \n %[2]*.[1]*f`
var runeValue = '界'
var escapedRune = '\u754c'
var decimal = 1_234.50e-2
var leading = .25
var binary = 0b1010_0101
var octal = 0o7_55
var legacy = 0755
var hexadecimal = 0xCA_FE
var hexFloat = 0x1.fp+2
var imaginary = 2.5e+3i
var zero = 0
var empty = ""
