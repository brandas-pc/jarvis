package events

import (
	"encoding/json"
	"testing"
)

func TestDecodeAndValidate_Valid(t *testing.T) {
	raw := []byte(`{
		"trace_id": "019af000-0000-7000-8000-000000000001",
		"timestamp": "2026-12-06T17:00:00Z",
		"source": "edge-rust/cli",
		"priority": "normal",
		"payload": {"text": "hello jarvis"}
	}`)

	env, err := DecodeAndValidate(raw)
	if err != nil {
		t.Fatalf("expected valid envelope, got error: %v", err)
	}
	text, err := ExtractText(env)
	if err != nil {
		t.Fatalf("expected valid text, got error: %v", err)
	}
	if text != "hello jarvis" {
		t.Fatalf("expected %q, got %q", "hello jarvis", text)
	}
}

func TestDecodeAndValidate_RejectsInvalid(t *testing.T) {
	cases := []struct {
		name string
		raw  string
	}{
		{
			name: "missing trace_id",
			raw:  `{"timestamp":"2026-12-06T17:00:00Z","source":"cli","priority":"normal","payload":{"text":"hi"}}`,
		},
		{
			name: "invalid priority",
			raw:  `{"trace_id":"123","timestamp":"2026-12-06T17:00:00Z","source":"cli","priority":"urgent","payload":{"text":"hi"}}`,
		},
		{
			name: "invalid timestamp",
			raw:  `{"trace_id":"123","timestamp":"not-a-date","source":"cli","priority":"low","payload":{"text":"hi"}}`,
		},
		{
			name: "unknown top-level field",
			raw:  `{"trace_id":"123","timestamp":"2026-12-06T17:00:00Z","source":"cli","priority":"high","payload":{"text":"hi"},"extra":1}`,
		},
		{
			name: "nil payload",
			raw:  `{"trace_id":"123","timestamp":"2026-12-06T17:00:00Z","source":"cli","priority":"high"}`,
		},
	}

	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			if _, err := DecodeAndValidate([]byte(tc.raw)); err == nil {
				t.Fatalf("expected error for %s, got nil", tc.name)
			}
		})
	}
}

func TestExtractText_Errors(t *testing.T) {
	env := NewEnvelope("trace-1", "cli", PriorityNormal, map[string]any{"text": "   "})
	if _, err := ExtractText(env); err == nil {
		t.Fatal("expected error for whitespace-only text")
	}

	envMissing := NewEnvelope("trace-1", "cli", PriorityNormal, map[string]any{})
	if _, err := ExtractText(envMissing); err == nil {
		t.Fatal("expected error for missing text")
	}
}

func TestNewResponse_RoundTrip(t *testing.T) {
	resp := NewResponse("019af000-0000-7000-8000-000000000001", "hi there", "jarvis-fast", 0, "")
	data, err := json.Marshal(resp)
	if err != nil {
		t.Fatalf("marshal failed: %v", err)
	}

	decoded, err := DecodeAndValidate(data)
	if err != nil {
		t.Fatalf("round-trip decode failed: %v", err)
	}
	if decoded.TraceID != resp.TraceID {
		t.Fatalf("trace_id mismatch: %q != %q", decoded.TraceID, resp.TraceID)
	}
	if decoded.Source != "core-go/agent" {
		t.Fatalf("unexpected source: %q", decoded.Source)
	}
}
