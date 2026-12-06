---
name: voice-pipeline
description: Guia de UX e engenharia para o pipeline de voz em tempo real do Jarvis (edge-rust + core-go + ml-python). Use ao mexer em captura de áudio, VAD, STT, TTS, barge-in ou latência.
---

# Voice Pipeline & Real-Time UX

## Divisão de Serviços
- `services/edge-rust` (**nativo no host**, nunca no Docker): captura (`cpal`), VAD/Wake Word (`ort`), reprodução de áudio e TUI (`ratatui`).
- `services/core-go` (Docker): orquestração de LLM, quebra de resposta por frase e controle de estado.
- `services/ml-python` (Docker, `uv`): `faster-whisper` (STT) e `Kokoro-82M` / `Piper` (TTS).

## Mecânicas Obrigatórias de Fluidez (V1)
1. **Wake Acknowledgment:** Ao detectar a wake word, o `edge-rust` toca um bip curto local imediatamente para mascarar latência de rede.
2. **TTS em Streaming por Frase:** O `core-go` quebra o stream de tokens na primeira pontuação (`.`, `?`, `!`) e despacha cada frase para o `ml-python`.
3. **Barge-in (Interrupção):** Se o VAD do `edge-rust` detectar fala humana enquanto o Jarvis estiver falando, cortar o buffer de áudio imediatamente e publicar evento de cancelamento no NATS.
