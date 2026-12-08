---
name: mtg-rules
description: Busca una regla del Comprehensive Rules de Magic por número (p. ej. 103.8a) y devuelve su texto literal. Úsala siempre que se cite o se implemente una regla.
---

Ejecuta `python3 .claude/skills/mtg-rules/scripts/rules.py <número>` (en Windows, `python`).
Descarga el reglamento una vez (caché en `~/.cache/mtg-rules/`); `--file <ruta>` usa un fichero local.
Solo biblioteca estándar; funciona igual en Windows y Linux.

Decisión: se usa esta skill propia mínima en lugar de `msmorgan/mtg-rules` (que sí funciona en Windows pero descarga ~700 MB y ejecuta hooks en cada prompt). Aprobado por el usuario en la revisión de F1-1 (opción A).
