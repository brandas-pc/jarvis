package events

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"strings"
	"time"
)

const (
	SubjectInputText     = "jarvis.input.text"
	SubjectAgentResponse = "jarvis.agent.response"
	SubjectAgentConfirm  = "jarvis.agent.confirm"
	SubjectSysStateCore  = "jarvis.sys.state.core-go"
)

// Priority represents the allowed priority levels in contracts/schemas/events.schema.json.
type Priority string

const (
	PriorityLow    Priority = "low"
	PriorityNormal Priority = "normal"
	PriorityHigh   Priority = "high"
)

// Envelope matches contracts/schemas/events.schema.json.
type Envelope struct {
	TraceID   string         `json:"trace_id"`
	Timestamp string         `json:"timestamp"`
	Source    string         `json:"source"`
	Priority  Priority       `json:"priority"`
	Payload   map[string]any `json:"payload"`
}

// DecodeAndValidate decodes a JSON NATS message and enforces events.schema.json rules.
func DecodeAndValidate(data []byte) (Envelope, error) {
	var env Envelope
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()

	if err := dec.Decode(&env); err != nil {
		return Envelope{}, fmt.Errorf("decode envelope: %w", err)
	}

	// Ensure no trailing JSON tokens exist.
	if err := dec.Decode(&struct{}{}); err != io.EOF {
		return Envelope{}, errors.New("unexpected trailing data after JSON envelope")
	}

	if strings.TrimSpace(env.TraceID) == "" {
		return Envelope{}, errors.New("trace_id is required")
	}
	if strings.TrimSpace(env.Source) == "" {
		return Envelope{}, errors.New("source is required")
	}
	if !isValidTimestamp(env.Timestamp) {
		return Envelope{}, fmt.Errorf("invalid timestamp %q: must be RFC3339/ISO-8601", env.Timestamp)
	}
	if !isValidPriority(env.Priority) {
		return Envelope{}, fmt.Errorf("invalid priority %q: must be low, normal, or high", env.Priority)
	}
	if env.Payload == nil {
		return Envelope{}, errors.New("payload object is required")
	}

	return env, nil
}

// ExtractText returns the trimmed non-empty payload["text"] field from an Envelope.
func ExtractText(env Envelope) (string, error) {
	raw, ok := env.Payload["text"]
	if !ok {
		return "", errors.New("payload.text is required")
	}
	text, ok := raw.(string)
	if !ok {
		return "", errors.New("payload.text must be a string")
	}
	trimmed := strings.TrimSpace(text)
	if trimmed == "" {
		return "", errors.New("payload.text must not be empty")
	}
	return trimmed, nil
}

// NewEnvelope builds a valid Envelope with a UTC RFC3339Nano timestamp.
func NewEnvelope(traceID, source string, priority Priority, payload map[string]any) Envelope {
	if payload == nil {
		payload = map[string]any{}
	}
	return Envelope{
		TraceID:   traceID,
		Timestamp: time.Now().UTC().Format(time.RFC3339Nano),
		Source:    source,
		Priority:  priority,
		Payload:   payload,
	}
}

// NewResponse constructs a jarvis.agent.response Envelope preserving the original trace_id.
func NewResponse(traceID, text, model string, iterations int, errMsg string) Envelope {
	payload := map[string]any{
		"text":       text,
		"model":      model,
		"iterations": iterations,
	}
	if errMsg != "" {
		payload["error"] = errMsg
	}
	return NewEnvelope(traceID, "core-go/agent", PriorityNormal, payload)
}

func isValidTimestamp(ts string) bool {
	if strings.TrimSpace(ts) == "" {
		return false
	}
	if _, err := time.Parse(time.RFC3339Nano, ts); err == nil {
		return true
	}
	_, err := time.Parse(time.RFC3339, ts)
	return err == nil
}

func isValidPriority(p Priority) bool {
	switch p {
	case PriorityLow, PriorityNormal, PriorityHigh:
		return true
	default:
		return false
	}
}
