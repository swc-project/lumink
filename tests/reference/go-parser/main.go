// Generate the fixture manifest with the upstream Go scanner and parser.
// This command only reads source text. It never builds the fixture packages.
package main

import (
	"bytes"
	"crypto/sha256"
	"fmt"
	"go/ast"
	"go/parser"
	"go/scanner"
	"go/token"
	"io/fs"
	"log"
	"os"
)

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: go run main.go <fixture directory>")
	}
	root := os.DirFS(os.Args[1])
	fmt.Println("path\tsuite\tsource_sha256\ttokens_sha256\tdeclarations_sha256\tbinary_sha256")
	err := fs.WalkDir(root, "src", func(path string, entry fs.DirEntry, err error) error {
		if err != nil || entry.IsDir() {
			return err
		}
		source, err := fs.ReadFile(root, path)
		if err != nil {
			return err
		}
		files := token.NewFileSet()
		file, err := parser.ParseFile(files, path, source, parser.SkipObjectResolution|parser.AllErrors)
		if err != nil {
			fmt.Fprintf(os.Stderr, "%s\n", err)
			fmt.Printf("%s\trecovery\t%x\t-\t-\t-\n", path, sha256.Sum256(source))
			return nil
		}
		fmt.Printf("%s\tvalid\t%x\t%x\t%x\t%x\n", path, sha256.Sum256(source),
			tokens(path, source), declarations(file), binaryOperators(file))
		return nil
	})
	if err != nil {
		log.Fatal(err)
	}
}

func tokens(path string, source []byte) []byte {
	h := sha256.New()
	file := token.NewFileSet().AddFile(path, -1, len(source))
	var s scanner.Scanner
	s.Init(file, source, nil, scanner.ScanComments)
	for {
		pos, kind, literal := s.Scan()
		if kind == token.EOF {
			return h.Sum(nil)
		}
		if kind == token.SEMICOLON && literal == "\n" {
			continue
		}
		if literal == "" {
			literal = kind.String()
		}
		start := file.Offset(pos)
		// The scanner can strip carriage returns from comments and raw strings.
		if !bytes.HasPrefix(source[start:], []byte(literal)) {
			log.Fatalf("%s at %d: scanner normalized the token text", path, start)
		}
		fmt.Fprintf(h, "%d %d %s\n", start, start+len(literal), kind)
	}
}

func declarations(file *ast.File) []byte {
	h := sha256.New()
	// Each file has a fresh FileSet whose first position is 1.
	add := func(kind string, pos token.Pos) {
		fmt.Fprintf(h, "%s %d\n", kind, pos-1)
	}
	add("package", file.Name.Pos())
	for _, decl := range file.Decls {
		switch d := decl.(type) {
		case *ast.FuncDecl:
			if d.Recv == nil {
				add("func", d.Name.Pos())
			} else {
				add("method", d.Name.Pos())
			}
			if d.Body != nil {
				add("body", d.Name.Pos())
			}
		case *ast.GenDecl:
			for _, spec := range d.Specs {
				switch s := spec.(type) {
				case *ast.ImportSpec:
					add("import", s.Path.Pos())
				case *ast.TypeSpec:
					add("type", s.Name.Pos())
				case *ast.ValueSpec:
					for _, name := range s.Names {
						add(d.Tok.String(), name.Pos())
					}
				}
			}
		}
	}
	return h.Sum(nil)
}

func binaryOperators(file *ast.File) []byte {
	h := sha256.New()
	var stack []ast.Node
	ast.Inspect(file, func(n ast.Node) bool {
		if n != nil {
			stack = append(stack, n)
			return true
		}
		// Visit operands before the operator to match the postfix event order.
		last := len(stack) - 1
		if expr, ok := stack[last].(*ast.BinaryExpr); ok {
			fmt.Fprintln(h, expr.OpPos-1)
		}
		stack = stack[:last]
		return true
	})
	return h.Sum(nil)
}
