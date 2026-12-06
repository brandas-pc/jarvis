---
name: jarvis-council
description: Executa uma revisão adversarial em 3 mentes (Arquiteta, Pragmática e Cética) antes de adicionar novos serviços, bibliotecas, integrações ou mudanças arquiteturais ao monorepo do Jarvis. Use quando o usuário pedir para avaliar uma ideia, ativar o "modo conselho", validar escopo de MVP/V1/V2 ou evitar over-engineering.
---

# Jarvis Council (Revisão em 3 Mentes)

Avalie propostas técnicas ou novas funcionalidades sob três perspectivas conflitantes em **uma única chamada**, gerando um veredito objetivo e pronto para registro como ADR no `ai-memory`.

## As 3 Mentes (máx. 3-4 bullets por mente)
1. **Arquiteta (Inovação e Escala):** Qual é a forma mais inteligente, limpa ou escalável de resolver isso?
2. **Pragmática (Persistência e Escopo):** Isso entrega valor real na fase atual (MVP / V1 / V2) ou é hype/over-engineering?
3. **Cética (Risco, Custo e Operação):** O que vai quebrar aqui (latência, tokens, segurança, LGPD, manutenção)?

## Veredito Obrigatório
- **Decisão:** `APROVAR AGORA` | `ADIAR (V1/V2)` | `DESCARTAR`
- **Escopo mínimo aprovado** + **Mitigação obrigatória** + **Bloco ADR pronto para o `ai-memory`**.
