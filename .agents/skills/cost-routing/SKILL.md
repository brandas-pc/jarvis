---
name: cost-routing
description: Define a arquitetura de economia de tokens, AI Gateway, cascata de servos (4 níveis), cache semântico e controle de limites diários/mensais do Jarvis. Use ao configurar provedores de LLM, rotas de agentes, triagem de webhooks ou budgets no core-go e infra/.
---

# Cost Routing & Token Hygiene (Escada de 4 Níveis)

## Regra Central
O `core-go` **nunca** chama APIs de LLM diretamente. Todo tráfego passa por um **AI Gateway self-hosted** (`LiteLLM` ou `Spillway`) rodando em `infra/docker-compose.yml`, que aplica tetos diários/mensais e fallback automático.

## Escada de Execução (Servos -> Especialista)
1. **Nível 0 — Determinístico + Cache Semântico (R$ 0):** Comandos exatos em Go + `messkan/prompt-cache`.
2. **Nível 1 — Servos Locais (R$ 0):** Ollama local (`qwen3:4b/8b`) para triagem de webhooks (`jarvis.events.in.*`) e fallback.
3. **Nível 2 — Trabalhador Rápido (Baixo custo):** Gemini Flash para voz diária e *tool calling* simples via MCP.
4. **Nível 3 — Especialista (Sob escalonamento):** Gemini Pro / Claude Sonnet apenas para planejamento complexo ou falha dos níveis inferiores.

## Controle de Limites e Higiene
- **Chaves Virtuais por Papel:** Separar budget entre `jarvis-proactive` e `jarvis-voice`.
- **Circuit Breaker:** Máximo de 6 iterações de *tool calling* por `trace_id`.
- **Prompt Caching nativo:** Prefixo do *system prompt* + lista de ferramentas estáticos; contexto dinâmico no final.
- **Compressão de Payloads MCP:** Resumir/filtrar saídas grandes antes de devolver ao LLM.
