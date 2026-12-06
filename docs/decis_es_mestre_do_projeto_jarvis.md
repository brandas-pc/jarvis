# Jarvis — Documento Mestre de Arquitetura e Decisões

Este documento consolida todas as definições arquiteturais, de infraestrutura, FinOps de IA, segurança, roadmap (MVP → V1 → V2) e estratégia de portfólio definidas para o projeto **Jarvis**.

---

## 1. Visão Geral e Arquitetura Poliglota (Monorepo)

O Jarvis é um assistente pessoal *local-first* orientado a eventos, construído como um **ecossistema de microsserviços locais** onde cada linguagem executa o que faz melhor:

| Serviço / Pasta | Linguagem | Onde roda | Responsabilidade | Stack Principal |
| :--- | :--- | :--- | :--- | :--- |
| `services/edge-rust` | **Rust** | **Nativo no Host** | Captura de áudio em tempo real (microfone/fone), VAD/Wake Word, TUI/CLI e cliente NATS/gRPC. | `cpal`, `ort`, `ratatui` |
| `services/core-go` | **Go** | Docker | Orquestrador central (*daemon*), Host MCP, Parallel Tool Calling, Circuit Breaker e roteamento de eventos. | `mcp-go`, NATS client, OpenTelemetry |
| `services/ml-python` | **Python** (`uv`) | Docker | Worker de IA local para STT (Voz → Texto) e TTS (Texto → Voz). | `faster-whisper`, `Piper` / `Kokoro-82M`, gRPC |
| `services/integrations-ts` | **TypeScript / Node** | Docker (V1+) | Servidores MCP customizados e pontes externas (WhatsApp/automação web). | `pnpm`, MCP SDK, `Playwright` |
| `services/edge-xr` | **Web / WebXR** | Browser / Quest 3 (V2) | Painel de controle espacial (HUD em Passthrough) conectado ao NATS via WebSocket. | Vite, React, Tailwind, `nats.ws` |

---

## 2. Comunicação e Contratos (`contracts/`)

*   **NATS (`infra/nats/nats-server.conf`):** Barramento Pub/Sub para eventos de controle, texto, proatividade, confirmações e telemetria.
*   **gRPC Streaming / Wyoming Protocol:** Exclusivo para áudio bruto (PCM) entre `edge-rust` (host) e `ml-python` (Docker). Nunca trafegar áudio cru no NATS.
*   **Envelope JSON Obrigatório:** Todo evento no NATS carrega `trace_id` (UUIDv7), `timestamp` (ISO-8601 UTC), `source`, `priority` (`low | normal | high`) e `payload`.
*   **Topologia de Tópicos:**
    *   `jarvis.audio.wake` — Ativação por voz.
    *   `jarvis.input.text` — Comando transcrito ou digitado.
    *   `jarvis.agent.response` — Resposta final ou em *chunks* por frase.
    *   `jarvis.audio.play` — Áudio sintetizado para reprodução.
    *   `jarvis.events.in.<app>` — Eventos externos proativos (webhooks/n8n).
    *   `jarvis.agent.confirm` — *Approval Gate* para ações sensíveis.
    *   `jarvis.sys.state.<svc>` — *Heartbeat*, status e alertas de cota/gateway.

---

## 3. FinOps de IA: Escada de 4 Níveis ("Sistema de Servos")

O `core-go` **nunca** chama APIs de LLM diretamente. Todo tráfego passa por um **AI Gateway self-hosted** (`LiteLLM Proxy` ou `Spillway`) com teto diário/mensal e fallback automático.

1.  **Nível 0 — Determinístico + Cache Semântico (R$ 0):** Comandos exatos tratados em Go + `messkan/prompt-cache` (V2).
2.  **Nível 1 — Servos Locais (R$ 0):** **Ollama local** (`qwen3:4b` ou `8b`) para triagem de webhooks, classificação de urgência e fallback automático quando a cota da nuvem acabar.
3.  **Nível 2 — Trabalhador Rápido na Nuvem (Baixo custo / Tier Grátis):** **Gemini Flash** para conversa por voz no dia a dia e *tool calling* simples via MCP.
4.  **Nível 3 — Especialista (Sob escalonamento):** **Gemini Pro / Claude Sonnet** apenas para planejamento complexo, arquitetura ou quando o Nível 1/2 falhar.

**Travas de Segurança e Economia:**
*   **Circuit Breaker:** Máximo de 6 iterações de *tool calling* por `trace_id`.
*   **Prompt Caching:** Prefixo estático (`AGENTS.md` + lista fixa de MCPs); contexto dinâmico apenas no final.
*   **Prompt Refiner (`prompt-refiner`):** Desligado nos Níveis 0, 1 e 2 (para não destruir a latência); acionado automaticamente apenas ao escalar para o Nível 3 ou por comando explícito (`jarvis refine`).

---

## 4. Memória em Duas Camadas e Skills (AAIF)

*   **Contratos Estáticos (Git):** `AGENTS.md`, `contracts/` e `docs/`.
*   **Memória de Engenharia (`akitaonrails/ai-memory`):** Wiki Markdown versionada no Git rodando em Docker para ADRs, armadilhas de compilação e *handoffs* entre agentes CLI.
*   **Memória de Produção do Jarvis (V2 via MCP):** `Graphiti` (grafo bi-temporal para fatos com validade) ou `Basic Memory` (busca híbrida integrada ao Obsidian).
*   **Agent Skills (`.agents/skills/*/SKILL.md`):** `nats-contracts`, `voice-pipeline`, `memory-hygiene`, `cost-routing`, `jarvis-council` e `prompt-refiner`.

---

## 5. Governança: Conselho das 3 Mentes (`jarvis-council`)

Antes de adicionar qualquer nova ferramenta, container ou integração ao monorepo, rodar revisão adversarial em 1 chamada:
1.  **Arquiteta (Inovação):** Como resolver de forma limpa e escalável.
2.  **Pragmática (Persistência):** Se entrega valor na fase atual ou é *over-engineering*.
3.  **Cética (Risco/Operação):** O que pode quebrar (RAM, latência, custo, segurança, LGPD).

---

## 6. Roadmap Consolidado (Aprovado pelo Conselho)

### MVP (`v0.1.0`) — Foco Atual
*   **Infra:** `NATS`, `ai-memory`, `Ollama` (`qwen3:4b`), `AI Gateway` (Gemini Flash + fallback Ollama + teto de budget).
*   **Serviços:** `core-go` (travado em `JARVIS_MODE=read_only`, 1 MCP somente-leitura, Circuit Breaker, `trace_id` nos logs), `ml-python` (`faster-whisper` + `Piper`/`Kokoro`), `edge-rust` mínimo (CLI + *push-to-talk* nativo no host).
*   **Engenharia:** Repositório 100% em inglês, `README.md` profissional, GitHub Actions CI (`go test`, `cargo check`, `ruff`, validação de `docker-compose.yml`).

### V1 (`v0.2.0`) — Uso Diário
*   Wake word (`ort`) + *Wake Acknowledgment* + *Barge-in* + TTS em streaming por frase.
*   TUI completa em `ratatui` e contexto sob demanda (clipboard/janela ativa).
*   `integrations-ts` (n8n, e-mail, agenda), *Approval Gates* para ações de escrita e *Focus Mode* / Digest.

### V2 (`v1.0.0`) — Escala, Blindagem e Realidade Mista (Quest 3)
*   **HUD Espacial no Meta Quest 3 (`services/edge-xr`):** Habilitar `websocket { port: 8080 }` no `nats-server.conf` e conectar painel flutuante em Passthrough (Conversa, Central de Aprovação, Telemetria/Cota e Feed Proativo).
*   Cache semântico (`prompt-cache`), Refiner automático no Nível 3, memória de produção (`Graphiti`/`Basic Memory`).
*   Observabilidade (`OpenTelemetry` + `Langfuse`), testes de regressão (`Promptfoo`), Sandbox Docker para execução de código e Biometria de Voz (*Speaker Verification*).

---

## 7. Estratégia de GitHub e LinkedIn (Portfólio / Contratações)

*   **GitHub:** Tudo em inglês (README, commits com *Conventional Commits*, PRs curtos, Releases semânticas, CI verde e ADRs públicos).
*   **LinkedIn (4 Marcos):**
    1. Arquitetura poliglota e *trade-offs* (diagrama + por que Rust no host e Go no Docker).
    2. Demo do MVP vivo no terminal (vídeo curto com `vhs` ou `asciinema`).
    3. FinOps de IA (Escada de 4 níveis + AI Gateway + fallback automático para Ollama).
    4. Fator "Uau" na V2 (vídeo no Passthrough do Quest 3 com HUD espacial e *Approval Gate*).