package main

import (
	"embed"
	"io/fs"
)

//go:embed all:frontend
var embeddedFrontend embed.FS

func frontendFS() fs.FS {
	sub, err := fs.Sub(embeddedFrontend, "frontend")
	if err != nil {
		return embeddedFrontend
	}
	return sub
}
