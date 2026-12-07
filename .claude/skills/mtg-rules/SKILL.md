---
name: mtg-rules
description: Busca una regla del Comprehensive Rules de Magic por número (p. ej. 103.8a) y devuelve su texto literal. Úsala siempre que se cite o se implemente una regla.
---

Ejecuta `python .claude/skills/mtg-rules/scripts/rules.py <número>`.
Descarga el reglamento una vez (caché en `~/.cache/mtg-rules/`); `--file <ruta>` usa un fichero local.
Solo biblioteca estándar; funciona igual en Windows y Linux.
