package main

import (
	"fmt"
	"io"
	"os"
	"unicode/utf8"
)

func main() {
	input, err := io.ReadAll(os.Stdin)
	if err != nil || !utf8.Valid(input) {
		os.Exit(1)
	}
	fmt.Println(utf8.RuneCount(input))
}
