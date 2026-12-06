# Arquitetura — Projeto Jarvis (Terminal Poliglota)

## 1. Visão Geral
Assistente pessoal via terminal em arquitetura de microsserviços locais, aproveitando o ponto forte de cada linguagem:

| Serviço | Linguagem | Execução | Responsabilidade |
| :--- | :--- | :--- | :--- |
| `edge-rust` | Rust | **Nativo no Host** | Captura de áudio (`cpal`), VAD/Wake Word (`ort`), reprodução, TUI (`ratatui`) e contexto sob demanda. |
| `core-go` | Go | Docker | Daemon central, orquestrador LLM, Host MCP (`mcp-go`), Parallel Tool Calling, Circuit Breaker e Approval Gates. |
| `ml-python` | Python (`uv`) | Docker | Worker de IA local: STT (`faster-whisper`), TTS (`Piper`/`Kokoro-82M`) e compressão de payloads. |
| `integrations-ts` | TypeScript (`pnpm`) | Docker (V1) | Servidores MCP customizados e pontes externas (`Baileys` WhatsApp, `Playwright`). |

## 2. Comunicação
- **NATS (Pub/Sub + JetStream):** Eventos de controle, texto, proatividade, confirmações e telemetria com envelope JSON padrão (`trace_id` UUIDv7).
- **gRPC Streaming / Wyoming Protocol:** Tráfego de áudio bruto (PCM) entre `edge-rust` e `ml-python`.
- **MCP (`stdio` / `SSE`):** Integração padronizada entre `core-go` e ferramentas externas.

## 3. Escada de Custos e Economia de Tokens (4 Níveis)
Todo tráfego de LLM passa pelo **AI Gateway** (`LiteLLM` ou `Spillway`) com teto diário/mensal e fallback automático para o Ollama local:
- **Nível 0 (R$ 0):** Comandos determinísticos em Go + cache semântico (`messkan/prompt-cache` na V2).
- **Nível 1 (R$ 0):** Servos locais via **Ollama** (`qwen3:4b/8b`) para triagem de webhooks e fallback.
- **Nível 2 (Baixo custo):** **Gemini Flash** para voz no dia a dia e *tool calling* simples.
- **Nível 3 (Sob escalonamento):** **Gemini Pro / Claude Sonnet** com **Prompt Refiner** automático apenas para tarefas complexas.

## 4. Estratégia de Memória (Duas Camadas)
- **Engenharia (Dev):** `akitaonrails/ai-memory` (Markdown versionado no Git + handoffs entre agentes CLI).
- **Produção (V2):** `Graphiti` (grafo bi-temporal) ou `Basic Memory` (busca híbrida integrada ao Obsidian) via MCP.

## 5. Segurança e UX de Voz
- **Approval Gates:** A IA propõe, o runtime em Go aplica. Ações destrutivas/externas exigem confirmação via `jarvis.agent.confirm`.
- **UX de Voz (V1):** Wake acknowledgment local, TTS em streaming por frase e *barge-in* (interrupção imediata).
- **Skills (`SKILL.md` / AAIF):** Carregamento progressivo em `.agents/skills/<nome>/`.
