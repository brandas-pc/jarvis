package agent

import (
	"context"
	"errors"
	"testing"

	"jarvis/services/core-go/internal/gateway"
)

type stubLLM struct {
	responses []gateway.ChatResponse
	calls     int
}

func (s *stubLLM) Chat(_ context.Context, _ string, _ gateway.ChatRequest) (gateway.ChatResponse, error) {
	idx := s.calls
	if idx >= len(s.responses) {
		idx = len(s.responses) - 1
	}
	s.calls++
	return s.responses[idx], nil
}

type stubTools struct {
	access   ToolAccess
	executed int
}

func (t *stubTools) ListTools() []any { return nil }
func (t *stubTools) Classify(_ string) ToolAccess {
	return t.access
}
func (t *stubTools) Execute(_ context.Context, _, _, _ string) (string, error) {
	t.executed++
	return "ok", nil
}

func TestOrchestrator_HandleText_PlainChat(t *testing.T) {
	llm := &stubLLM{
		responses: []gateway.ChatResponse{
			{
				Model: "jarvis-fast",
				Choices: []gateway.Choice{
					{Message: gateway.Message{Role: "assistant", Content: "  Hello from Jarvis!  "}},
				},
			},
		},
	}

	orch := NewOrchestrator(llm, nil, NewGuard("read_only", 6), "jarvis-fast", nil)
	res, err := orch.HandleText(context.Background(), "trace-1", "Hi")
	if err != nil {
		t.Fatalf("expected no error, got %v", err)
	}
	if res.Text != "Hello from Jarvis!" {
		t.Fatalf("unexpected response text: %q", res.Text)
	}
	if res.Iterations != 0 {
		t.Fatalf("expected 0 iterations, got %d", res.Iterations)
	}
}

func TestOrchestrator_HandleText_ReadOnlyBlocksBeforeExecute(t *testing.T) {
	llm := &stubLLM{
		responses: []gateway.ChatResponse{
			{
				Model: "jarvis-fast",
				Choices: []gateway.Choice{
					{
						Message: gateway.Message{
							Role: "assistant",
							ToolCalls: []gateway.ToolCall{
								{
									ID:   "call-1",
									Type: "function",
									Function: gateway.ToolFunction{
										Name:      "write_file",
										Arguments: `{"path":"foo.txt"}`,
									},
								},
							},
						},
					},
				},
			},
		},
	}

	tools := &stubTools{access: ToolWrite}
	orch := NewOrchestrator(llm, tools, NewGuard("read_only", 6), "jarvis-fast", nil)

	_, err := orch.HandleText(context.Background(), "trace-ro", "Write a file")
	if !errors.Is(err, ErrReadOnlyMode) {
		t.Fatalf("expected ErrReadOnlyMode, got %v", err)
	}
	if tools.executed != 0 {
		t.Fatalf("expected Execute not to be called, was called %d times", tools.executed)
	}
}

func TestOrchestrator_HandleText_CircuitBreakerTrips(t *testing.T) {
	toolResp := gateway.ChatResponse{
		Model: "jarvis-fast",
		Choices: []gateway.Choice{
			{
				Message: gateway.Message{
					Role: "assistant",
					ToolCalls: []gateway.ToolCall{
						{
							ID:       "call-loop",
							Type:     "function",
							Function: gateway.ToolFunction{Name: "read_doc", Arguments: `{}`},
						},
					},
				},
			},
		},
	}

	llm := &stubLLM{responses: []gateway.ChatResponse{toolResp}}
	tools := &stubTools{access: ToolReadOnly}
	orch := NewOrchestrator(llm, tools, NewGuard("read_only", 6), "jarvis-fast", nil)

	_, err := orch.HandleText(context.Background(), "trace-loop", "Loop forever")
	if !errors.Is(err, ErrCircuitBreakerOpen) {
		t.Fatalf("expected ErrCircuitBreakerOpen, got %v", err)
	}
	if tools.executed != 6 {
		t.Fatalf("expected 6 tool executions before trip, got %d", tools.executed)
	}
}

func TestStripThinking(t *testing.T) {
	raw := "<think>internal reasoning</think>\n\n  Final concise answer.  "
	if got := stripThinking(raw); got != "Final concise answer." {
		t.Fatalf("unexpected stripped text: %q", got)
	}
	if got := stripThinking("  Plain answer  "); got != "Plain answer" {
		t.Fatalf("unexpected plain text: %q", got)
	}
}
