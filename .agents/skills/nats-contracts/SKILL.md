---
name: nats-contracts
description: Define e valida a topologia de tópicos NATS, o envelope JSON padrão e a fronteira entre NATS e gRPC/Wyoming no monorepo do Jarvis. Use ao criar novos eventos, integrações ou serviços.
---

# NATS Contracts & Event Routing

## Regras de Fronteira
- **NATS (Pub/Sub):** Apenas eventos de controle, texto, proatividade, confirmações e telemetria.
- **gRPC Streaming / Wyoming Protocol:** Exclusivo para áudio bruto (PCM) entre `edge-rust` (host) e `ml-python` (Docker). Nunca publique áudio cru no NATS.

## Topologia Padrão
- `jarvis.audio.wake` — `edge-rust` -> `core-go`, TUI (ativação por voz)
- `jarvis.input.text` — `ml-python` / TUI -> `core-go` (comando transcrito ou digitado)
- `jarvis.agent.response` — `core-go` -> `ml-python`, TUI (texto final ou chunks por frase)
- `jarvis.audio.play` — `ml-python` -> `edge-rust` (áudio sintetizado para reprodução)
- `jarvis.events.in.<app>` — `integrations-ts` / `n8n` -> `core-go` (mensagens proativas)
- `jarvis.agent.confirm` — `core-go` -> `edge-rust` (Approval Gate para ações sensíveis)
- `jarvis.sys.state.<svc>` — Todos -> TUI (heartbeat e estado)

## Checklist antes de commitar
1. Atualizou `contracts/schemas/events.schema.json` antes de alterar o código dos serviços?
2. O `trace_id` original foi propagado de ponta a ponta?
3. Ações com efeito colateral externo passam por `jarvis.agent.confirm`?
