package mcp

import (
	"context"
	"encoding/json"
	"fmt"
	"strings"

	"github.com/mark3labs/mcp-go/client"
	mcptypes "github.com/mark3labs/mcp-go/mcp"

	"jarvis/services/core-go/internal/agent"
)

var readOnlyToolWhitelist = map[string]struct{}{
	"list_docs": {},
	"read_doc":  {},
}

// Host wraps an mcp-go stdio client and implements agent.ToolExecutor.
type Host struct {
	client    *client.Client
	toolDefs  []any
	toolNames []string
}

// NewStdioHost spawns a stdio MCP server, initializes the protocol, and caches its tool definitions.
func NewStdioHost(ctx context.Context, binPath string, env []string, args ...string) (*Host, error) {
	c, err := client.NewStdioMCPClient(binPath, env, args...)
	if err != nil {
		return nil, fmt.Errorf("start stdio mcp client %q: %w", binPath, err)
	}

	initReq := mcptypes.InitializeRequest{}
	initReq.Params.ProtocolVersion = mcptypes.LATEST_PROTOCOL_VERSION
	initReq.Params.ClientInfo = mcptypes.Implementation{
		Name:    "jarvis-core-go",
		Version: "0.1.0",
	}

	if _, err := c.Initialize(ctx, initReq); err != nil {
		_ = c.Close()
		return nil, fmt.Errorf("initialize mcp client: %w", err)
	}

	toolsRes, err := c.ListTools(ctx, mcptypes.ListToolsRequest{})
	if err != nil {
		_ = c.Close()
		return nil, fmt.Errorf("list mcp tools: %w", err)
	}

	defs := make([]any, 0, len(toolsRes.Tools))
	names := make([]string, 0, len(toolsRes.Tools))
	for _, t := range toolsRes.Tools {
		names = append(names, t.Name)
		defs = append(defs, map[string]any{
			"type": "function",
			"function": map[string]any{
				"name":        t.Name,
				"description": t.Description,
				"parameters":  t.InputSchema,
			},
		})
	}

	return &Host{
		client:    c,
		toolDefs:  defs,
		toolNames: names,
	}, nil
}

// ListTools returns OpenAI-compatible tool definitions for chat completion requests.
func (h *Host) ListTools() []any {
	out := make([]any, len(h.toolDefs))
	copy(out, h.toolDefs)
	return out
}

// ToolNames returns the discovered MCP tool names.
func (h *Host) ToolNames() []string {
	out := make([]string, len(h.toolNames))
	copy(out, h.toolNames)
	return out
}

// Classify enforces a fail-closed whitelist: only known read-only tools are ToolReadOnly.
func (h *Host) Classify(name string) agent.ToolAccess {
	if _, ok := readOnlyToolWhitelist[name]; ok {
		return agent.ToolReadOnly
	}
	return agent.ToolDestructive
}

// Execute invokes the named MCP tool with JSON-encoded arguments.
func (h *Host) Execute(ctx context.Context, _ string, name, argsJSON string) (string, error) {
	args := map[string]any{}
	if strings.TrimSpace(argsJSON) != "" {
		if err := json.Unmarshal([]byte(argsJSON), &args); err != nil {
			return "", fmt.Errorf("invalid tool arguments JSON for %q: %w", name, err)
		}
	}

	callReq := mcptypes.CallToolRequest{}
	callReq.Params.Name = name
	callReq.Params.Arguments = args

	res, err := h.client.CallTool(ctx, callReq)
	if err != nil {
		return "", fmt.Errorf("mcp call %q failed: %w", name, err)
	}

	parts := make([]string, 0, len(res.Content))
	for _, item := range res.Content {
		switch tc := item.(type) {
		case mcptypes.TextContent:
			parts = append(parts, tc.Text)
		case *mcptypes.TextContent:
			if tc != nil {
				parts = append(parts, tc.Text)
			}
		}
	}

	joined := strings.Join(parts, "\n")
	if res.IsError {
		if joined == "" {
			joined = "mcp tool returned an error"
		}
		return "", fmt.Errorf("%s", joined)
	}
	return joined, nil
}

// Close shuts down the underlying stdio MCP client process.
func (h *Host) Close() error {
	if h.client == nil {
		return nil
	}
	return h.client.Close()
}
