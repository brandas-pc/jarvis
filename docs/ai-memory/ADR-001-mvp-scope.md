---
type: Note
generated:
  by: process:ai-memory/3.7.3
  at: 2026-12-02T06:21:48Z
---
## ADR-001: Escopo Enxuto do MVP Poliglota do Jarvis
- **Status:** Aprovado (com cortes)
- **Fase:** MVP
- **Data:** 2026-12-02
- **Contexto:** Arquitetura alvo envolve 4 linguagens, múltiplos containers, voz em tempo real e integrações proativas, gerando alto risco de over-engineering e consumo excessivo de RAM no início.
- **Decisão:** Manter a espinha dorsal (NATS, AI Gateway, ai-memory, core-go, ml-python e edge-rust nativo), mas cortar do MVP: integrations-ts, wake word/barge-in, cache semântico, Refiner Nível 3 e memória vetorial/grafo. Começar com push-to-talk, 1 MCP somente-leitura e Gemini Flash + Ollama fallback.
- **Riscos e Mitigações:** Risco de gargalo de RAM (Ollama + STT/TTS juntos) e ações indevidas de IA. Mitigado travando o MVP em leitura apenas (`JARVIS_MODE=read_only`), usando Circuit Breaker (máx. 6 iterações) e teto de budget no AI Gateway.
