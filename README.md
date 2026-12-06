# Jarvis — Polyglot Local-First Terminal AI Assistant

[![CI](https://github.com/brandas-pc/jarvis/actions/workflows/ci.yml/badge.svg)](https://github.com/brandas-pc/jarvis/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

Jarvis is a **local-first, event-driven personal AI assistant** built as a polyglot microservices monorepo. Each language runs where it excels: **Rust** runs natively on the host for low-latency audio capture and terminal UX, **Go** orchestrates LLM workflows, MCP tool execution, and safety guardrails inside Docker, and **Python** handles local speech-to-text and text-to-speech inference.

---

## Architecture

- **Control & Text Plane ([events.schema.json](contracts/schemas/events.schema.json)):** NATS Pub/Sub + JetStream carries JSON envelopes with mandatory UUIDv7 `trace_id` propagation across all services. Raw audio never touches NATS.
- **Audio Plane ([audio.proto](contracts/proto/audio.proto)):** Bidirectional/client-streaming gRPC carries raw 16kHz 16-bit PCM audio between `edge-rust` (host) and `ml-python` (Docker).
- **LLM Gateway:** `core-go` never calls LLM provider APIs directly; all inference routes through a self-hosted LiteLLM **AI Gateway** with budget caps and local-first routing.

```mermaid
flowchart LR
    subgraph Host["Host Machine (Native)"]
        ER["edge-rust (cpal audio, CLI / Push-to-Talk)"]
    end

    subgraph Bus["Message & Audio Transport"]
        NATS["NATS JetStream (Control, Text, Confirm, State)"]
        GRPC["gRPC Streaming (16kHz PCM Audio)"]
    end

    subgraph Docker["Docker Compose Backend"]
        CG["core-go (Orchestrator, mcp-go, Circuit Breaker)"]
        MCP["Read-Only MCP Server (MVP: docs/)"]
        MLP["ml-python (faster-whisper STT, Piper/Kokoro TTS)"]
        GW["ai-gateway (LiteLLM Proxy + Budget Cap)"]
        OL["Ollama (qwen3:4b Local Tier 1)"]
        CL["Cloud LLMs (Optional Tier 2/3)"]
        MEM["ai-memory (Git-versioned Engineering Wiki)"]
    end

    ER -- "jarvis.input.text / confirm" --> NATS
    NATS -- "jarvis.agent.response / audio.play" --> ER
    ER -- "PCM AudioChunk" --> GRPC
    GRPC --> MLP
    MLP -- "Transcript -> jarvis.input.text" --> NATS
    NATS -- "jarvis.agent.response" --> MLP
    NATS <--> CG
    CG <--> MCP
    CG -- "OpenAI-compatible /v1" --> GW
    GW -- "Default (MVP)" --> OL
    GW -. "Optional Cloud" .-> CL
    MEM -. "ADRs & Handoffs" .- CG
```

---

## Polyglot Service Breakdown

| Service | Language | Runtime | Responsibility |
| :--- | :--- | :--- | :--- |
| `services/edge-rust` | **Rust** | **Native Host** | Real-time audio capture (`cpal`), playback, CLI/push-to-talk (MVP), `ratatui` TUI & `ort` VAD/Wake Word (V1). |
| `services/core-go` | **Go** | Docker | Central daemon, LLM orchestration, MCP Host (`mcp-go`), Circuit Breaker, Approval Gates, and `trace_id` routing. |
| `services/ml-python` | **Python (`uv`)** | Docker | Local AI worker for STT (`faster-whisper` `small`/`int8`) and TTS (`Piper` / `Kokoro-82M`) over gRPC + NATS. |
| `services/integrations-ts` | **TypeScript (`pnpm`)** | Docker (V1) | Custom MCP servers and external bridges (WhatsApp, n8n, Playwright). |
| `services/edge-xr` | **Web / WebXR** | Browser / Quest 3 (V2) | Spatial Passthrough HUD connected to NATS over WebSocket. |

---

## AI FinOps & Security Guardrails

### 4-Tier Cost Ladder

| Tier | Engine | Cost | Role |
| :--- | :--- | :--- | :--- |
| **Tier 0** | Deterministic Go + Semantic Cache (V2) | `$0` | Exact command matching in Go and `messkan/prompt-cache` (V2). |
| **Tier 1** | Local **Ollama** (`qwen3:4b` / `8b`) | `$0` | **Default in MVP local-only mode**, webhook triage, and automatic cloud fallback. |
| **Tier 2** | **Gemini Flash** (via LiteLLM) | Low / Free Tier | Daily voice conversations and simple MCP tool calling. |
| **Tier 3** | **Gemini Pro / Claude Sonnet** | On Escalation | Complex planning with automatic `prompt-refiner` when lower tiers fail. |

### Safety & Governance

- **Read-Only MVP Lock:** `core-go` enforces `JARVIS_MODE=read_only` with a single read-only MCP server (scoped to `docs/`).
- **Circuit Breaker:** Hard cap of `MAX_TOOL_ITERATIONS=6` tool-calling loops per `trace_id`.
- **Approval Gates:** Destructive actions or external side effects require explicit user confirmation via `jarvis.agent.confirm`.
- **Zero Direct LLM Calls:** All model requests go through `http://ai-gateway:4000/v1` with a `$5.00 / 30d` budget cap in `infra/gateway/config.yaml`.
- **End-to-End Traceability:** Every NATS message and gRPC stream carries a UUIDv7 `trace_id`.

---

## Quickstart (100% Local MVP Mode)

### Prerequisites

- **Docker** & **Docker Compose v2**
- **[just](https://github.com/casey/just)** command runner
- **Rust toolchain** (`cargo`) + ALSA headers (`libasound2-dev` on Debian/Ubuntu) for running `edge-rust` natively on the host

### Setup & Run

1. Create your local `.env` (no cloud API key is required for local Ollama mode):
   ```bash
   cp .env.example .env
   ```

2. Start the base infrastructure (`NATS`, `ai-memory`, `Ollama`, and `ai-gateway`):
   ```bash
   just infra-up
   ```

3. Pull the local Tier 1 model (`qwen3:4b`) into Ollama:
   ```bash
   just pull-local-model
   ```

4. Check container and NATS health:
   ```bash
   just status
   ```

5. Once service skeletons are in place, start the full backend and launch `edge-rust` on the host:
   ```bash
   just dev
   ```

6. Stop all containers:
   ```bash
   just down
   ```

---

## Roadmap

### MVP (`v0.1.0`) — Current Focus
- Base Docker infrastructure: `NATS`, `ai-memory`, `Ollama` (`qwen3:4b`), and `ai-gateway` (LiteLLM).
- `core-go`: NATS consumer/publisher, AI Gateway client, `JARVIS_MODE=read_only`, Circuit Breaker (`MAX_TOOL_ITERATIONS=6`), and 1 read-only MCP server.
- `edge-rust`: Host CLI + push-to-talk audio capture (`cpal`).
- `ml-python`: `faster-whisper` STT + `Piper`/`Kokoro` TTS over gRPC and NATS.
- Structured logging with end-to-end UUIDv7 `trace_id`.

### V1 (`v0.2.0`) — Daily Driver & Proactivity
- Local Wake Word (`ort`), immediate wake acknowledgment, sentence-streaming TTS, and barge-in interruption.
- Full `ratatui` TUI with live service state panel (`jarvis.sys.state.*`) and on-demand host context (clipboard / active window).
- `integrations-ts` + `n8n` (WhatsApp, Gmail, Calendar) protected by Approval Gates (`jarvis.agent.confirm`).
- Focus Mode, JetStream notification batching (Digest), Parallel Tool Calling, and native Prompt Caching.

### V2 (`v1.0.0`) — Scale, Hardening & Spatial HUD
- **Meta Quest 3 Spatial HUD (`services/edge-xr`):** NATS WebSocket (`port 8080`) driving a floating Passthrough panel for conversation, approval queue, gateway telemetry, and proactive feed.
- Semantic cache (`messkan/prompt-cache`), Tier 3 automatic Prompt Refiner, and production memory via MCP (`Graphiti` bi-temporal graph / `Basic Memory`).
- Full observability (`OpenTelemetry` + `Langfuse`), `Promptfoo` regression suites, ephemeral Docker code sandbox, and Speaker Verification (WeSpeaker ONNX).

---

## Documentation & ADRs

- **Architecture Decisions:** [ADR-001: MVP Scope](docs/ai-memory/ADR-001-mvp-scope.md)
- **Architecture Overview:** [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md)
- **Roadmap:** [docs/ROADMAP.md](docs/ROADMAP.md)
- **Agent Invariants:** [AGENTS.md](AGENTS.md)
- **Contracts:** [NATS Event Schema](contracts/schemas/events.schema.json) | [gRPC Audio Proto](contracts/proto/audio.proto)

---

## License

Released under the [MIT License](LICENSE).
