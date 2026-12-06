package main

import (
	"context"
	"flag"
	"fmt"
	"os"
	"strings"

	"github.com/mark3labs/mcp-go/mcp"
	"github.com/mark3labs/mcp-go/server"

	"jarvis/services/core-go/internal/docsfs"
)

func main() {
	defaultRoot := os.Getenv("MCP_DOCS_ROOT")
	if defaultRoot == "" {
		defaultRoot = "/data/docs"
	}

	root := flag.String("root", defaultRoot, "Read-only documentation root directory")
	flag.Parse()

	store, err := docsfs.New(*root)
	if err != nil {
		fmt.Fprintf(os.Stderr, "jarvis-mcp-docs: invalid root %q: %v\n", *root, err)
		os.Exit(1)
	}

	s := server.NewMCPServer(
		"jarvis-mcp-docs",
		"0.1.0",
		server.WithToolCapabilities(false),
	)

	listTool := mcp.NewTool(
		"list_docs",
		mcp.WithDescription("List available Markdown and text documentation files in the read-only docs/ directory."),
	)
	s.AddTool(listTool, func(_ context.Context, _ mcp.CallToolRequest) (*mcp.CallToolResult, error) {
		files, err := store.List()
		if err != nil {
			return mcp.NewToolResultError(err.Error()), nil
		}
		if len(files) == 0 {
			return mcp.NewToolResultText("No documentation files found."), nil
		}
		return mcp.NewToolResultText(strings.Join(files, "\n")), nil
	})

	readTool := mcp.NewTool(
		"read_doc",
		mcp.WithDescription("Read the contents of a documentation file in docs/ by relative path (e.g. ROADMAP.md or ai-memory/ADR-001-mvp-scope.md)."),
		mcp.WithString("path",
			mcp.Required(),
			mcp.Description("Relative path inside docs/"),
		),
	)
	s.AddTool(readTool, func(_ context.Context, req mcp.CallToolRequest) (*mcp.CallToolResult, error) {
		relPath, err := req.RequireString("path")
		if err != nil {
			return mcp.NewToolResultError(err.Error()), nil
		}
		content, err := store.Read(relPath)
		if err != nil {
			return mcp.NewToolResultError(err.Error()), nil
		}
		return mcp.NewToolResultText(content), nil
	})

	if err := server.ServeStdio(s); err != nil {
		fmt.Fprintf(os.Stderr, "jarvis-mcp-docs: stdio server error: %v\n", err)
		os.Exit(1)
	}
}
