# CLAUDE.md

Mapa del proyecto. El detalle está en el [README](README.md); aquí solo lo que una sesión nueva no deduce sola.

## Qué es
- Motor reducido de *Magic: The Gathering* como entorno PettingZoo 1v1, con PPO (Tianshou) y evaluación reproducible.
- Pipeline aparte que traduce Oracle Text a JSON-LD con una ontología OWL, con cuarentena y revisión humana.
- Base de cartas actual: Starter Kit de Bloomburrow (Hare Raising y Otter Limits). Python 3.13.

## Estructura
- `reglas/`: intérprete del JSON-LD (`compilador`, `primitivas`, `evaluar`, `partida`) y `adaptador.py`, la partida del starter. Con sus tests.
- `motor_prueba/`: entornos (`env_starter`, `env_adaptador` = puente 124/50), `ficha_rl` (observación), `red_fichas`, `politica.py` (política PPO enmascarada), `train_adaptador`, `match_starter`, `play_adaptador`, `mesa_api`.
- `traduccion/`: `agente_mtg_cli.py` (Oracle Text a JSON-LD) y `ontology_store.py` (OWL a JSON).
- `IA_OWL/OWL_tfg.rdf` e `IA_JSON/ontologia_motor.json`: ontología y su diccionario operativo.
- `mazos/`: Oracle, cantidades, `build_bloomburrow_jsonld.py` y `bloomburrow_jsonld/` (una carta por JSON).
- `mesa/`: cliente Godot (`escenas/Mesa.tscn`). Habla con `motor_prueba/mesa_api.py`.
- `crates/`: workspace de Rust: `engine` (biblioteca), `engine-py` (bindings PyO3, módulo `magic_engine`) y `engine-cli`.
- `spec/`: vocabulario cerrado de eventos del motor (`events.yaml` y su `events.schema.json`), validado por `tests/test_spec_events.py`.
- `cards/`: las 39 cartas en v2, generadas por `scripts/migrate_v1_v2.py` (`--check`); `cards/SIZES.md` compara tamaños con v1.
- `scenarios/`: tests de reglas como datos (YAML), con esquema en `spec/scenario.schema.json`.
- `tests/`: tests de la configuración de Claude Code (`test_claude_guardrails.py`) y de la skill `mtg-rules`.
- `.claude/`: `settings.json` (permisos: `ask` y `deny` de git y lectura de `.env`) y `skills/mtg-rules/` (busca una regla del reglamento por número).
- `scripts/check_data.py` y `data/MANIFEST.json`: comprobación de datos y modelos que no están en git.
- `ingesta_datos/`: scripts de red (Archidekt, EDHREC); fuera de pytest y de CI.
- El motor 124/50 antiguo está archivado en el tag `v0-antes-de-v2` (ver «Código archivado» del README).

## Comandos
Desde la raíz, con el entorno activado (PowerShell: `.\.venv\Scripts\Activate.ps1`; Linux: `source .venv/bin/activate`).
- Instalar: `pip install -e ".[dev]"`. Extras: `llm`, `ingesta`, `viz`. Compila la extensión Rust `magic_engine` (requiere rustup); el resto del código se ejecuta desde la raíz. Tests de Rust: `cargo test --workspace`.
- Tests: `pytest`. Lo que corre CI: `pytest -m fast`. Marcadores: `fast`, `slow`, `fuzz`; todo test lleva uno.
- `testpaths` = `motor_prueba`, `reglas` y `tests`. `motor_prueba/test_mesa_api.py` es un script y no entra en pytest.
- Escenarios: `python scripts/validate_scenarios.py` (CI lo cubre con `pytest -m fast`).
- Datos: `python scripts/check_data.py` (detalle en `data/MANIFEST.json`).
- Los scripts de `motor_prueba/` usan rutas relativas a esa carpeta: hacer `cd motor_prueba` antes de lanzarlos.
- Entrenar: `python train_adaptador.py --env starter --run-name demo --reward-mode sparse --max-epochs 5 --epoch-steps 2000`.
- Duelo: `python match_starter.py --a <ckpt> --b random --games 40`.
- Jugar contra la IA: `python play_adaptador.py --env starter --ckpt <ckpt> --human-seat p0`.
- Mesa Godot: `python mesa_api.py --env starter --human-seat p0 --ckpt <ckpt>` y abrir `mesa/project.godot` en Godot.
- Traducción: `pip install -e ".[llm]"` y variable de entorno `POLIGPT_API_KEY`. Sin ella no arranca. Nunca versionar la clave.
- Más ejemplos: README, secciones «Entrenamiento sobre el adaptador» y «Puesta en marcha».
- Los entrenamientos son largos: no lanzarlos sin que se pida; para comprobar un script usar `--help`.

## Convenciones
- Código existente (`reglas/`, `motor_prueba/`, `traduccion/`): identificadores, docstrings y commits en español.
- Vocabulario (la ontología y su JSON): PascalCase, un solo nombre por concepto, copiado igual en prompt, JSON y validador (`DrawCard`, `MoveZone`).
- Núcleo v2 (futuro, fase F3): paquete nuevo `engine/` en inglés (núcleo en Rust según el plan de 11 fases). `reglas/` convive con él hasta F3-9 y entonces se borra.
- Esquema v2: PascalCase para bloques, eventos, tipos, zonas, pasos y palabras clave; snake_case para campos; referencias en minúscula.
- Tests primero: se escribe el test que falla y después el código.
- Al cerrar una tarea que cambie comandos o estructura, actualizar el README.

## Decisiones del esquema v2
- Inglés para esquema, bibliotecas y documentación.
- Multijugador a 4 en el esquema; el motor sigue en 1 contra 1 hasta después de F3.
- Las palabras clave son datos sobre puntos de regla, no código por carta.
- Una ficha es una carta. Las caras (`faces`) van siempre.
- `to` es una zona; `target` es una referencia.
- El OWL se generará desde el registro del esquema.

## No tocar sin preguntar
- `data/` y `data/MANIFEST.json`.
- Los `.pth`, `dataset_cartas/` y los logs: no están en git, sus hashes están en el manifiesto.
- `IA_OWL/`, `IA_JSON/` y `mazos/bloomburrow_jsonld/`: se modifican por cuarentena y revisión humana (`ontology_store`), no a mano.
- El tag `v0-antes-de-v2`.
- La historia de git: nada de `push --force`, `reset --hard` ni `branch -D`.
- Los tests: no debilitar asserts ni marcar `skip` o `xfail` para que pasen.

## Protocolo de trabajo
- Una rama por paso o tarea. Nunca trabajar en `main`.
- Primero el test que falla, después el código. CI en verde en cada paso.
- Los diffs largos, a un fichero temporal; en el chat solo lo corto.
- Nunca hacer push ni merge sin que el usuario lo pida: su OK antes de cada uno.
- Merge con `--ff-only`, CI en verde en `main`, y borrar la rama con `git branch -d`.
- Ante una acción no prevista, parar y preguntar.

## Documentos de referencia
Los tres documentos siguientes viven en el Proyecto de claude.ai, no en el repo (que es público). Si hace falta el diseño, pedirle el documento al usuario.
- «Análisis completo y plan de desarrollo».
- «Esquema de cartas v2».
- «Pipeline de agentes».
- Aparte, el timeline paso a paso es el plan: 11 fases, con el núcleo del motor en Rust. Vive en el repo del piloto (`MAS-prog-m`, carpeta `plan/`), no en este.
