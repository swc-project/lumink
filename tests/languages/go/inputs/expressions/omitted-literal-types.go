// Go 1.28 permits omitted composite literal types in a typed context.
package palette

type RGB struct{ R, G, B byte }

func mix(a, b RGB) RGB {
	return {R: a.R, G: b.G, B: a.B}
}

func sample() RGB {
	var red RGB
	red = {R: 255}
	return mix(red, {G: 128})
}
