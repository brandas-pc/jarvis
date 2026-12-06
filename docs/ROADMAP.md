# Roadmap — Projeto Jarvis

## MVP (Foco Atual — Aprovado pelo Conselho)
- [ ] Infra base no Docker: `NATS`, `ai-memory`, `Ollama` (`qwen3:4b`) e `AI Gateway` (LiteLLM com Gemini Flash + fallback local).
- [ ] `core-go`: assinatura NATS, chamada ao AI Gateway, `JARVIS_MODE=read_only`, Circuit Breaker (máx. 6 iterações) e 1 MCP somente-leitura.
- [ ] `edge-rust`: CLI nativo no host conectado ao NATS + gravação *push-to-talk* (`cpal`).
- [ ] `ml-python`: STT (`faster-whisper`) + TTS (`Piper`/`Kokoro`) via gRPC + NATS.
- [ ] Logs estruturados com `trace_id` (UUIDv7) de ponta a ponta.

## V1 (Uso Diário e Proatividade)
- [ ] Wake Word local (`ort`), *wake acknowledgment*, TTS em streaming por frase e *barge-in*.
- [ ] TUI completa em `ratatui` com painel de status (`jarvis.sys.state.*`).
- [ ] `integrations-ts` + `n8n` (WhatsApp, Gmail, Calendar) com *Approval Gates* (`jarvis.agent.confirm`).
- [ ] Contexto sob demanda no `edge-rust` (clipboard / janela ativa / OCR pontual).
- [ ] Focus Mode automático e Digest inteligente (batching de notificações no NATS JetStream).
- [ ] Parallel Tool Calling no `core-go` e Prompt Caching nativo (prefixo estático).

## V2 (Escala, Blindagem e Inteligência Avançada)
- [ ] Cache semântico (`messkan/prompt-cache`) e comandos determinísticos de Nível 0.
- [ ] Escalonamento Nível 3 com Prompt Refiner automático (`internal/agent/refiner.go`).
- [ ] Memória de produção via MCP (`Graphiti` bi-temporal ou `Basic Memory` + Obsidian).
- [ ] Observabilidade completa (`OpenTelemetry` + `Langfuse`) e testes de regressão (`Promptfoo`).
- [ ] Blindagem: Sandbox Docker efêmero para execução de código e *Speaker Verification* (WeSpeaker ONNX).
