# Protocolo de benchmark

Cómo se mide la velocidad de un motor. El de Python (v1) es la línea base; el de F3 se mide con el mismo protocolo.

## Carga de trabajo

- **Mazos:** Starter Kit de Bloomburrow, Hare Raising (jugador 0) contra Otter Limits (jugador 1).
- **Semillas:** 0, 1, 2, 3, 4. La semilla fija el azar del motor (barajado) y el de la política.
- **Política:** aleatoria uniforme sobre las acciones legales, con un generador propio por semilla.
- **Número de decisiones:** 1000 decisiones por semilla. Una decisión es una elección entre las acciones ofrecidas, aunque solo haya una.
- **Partidas:** al terminar o truncarse una, se reinicia y se sigue hasta completar las decisiones.
- **Calentamiento:** 100 decisiones descartadas antes de medir.

## Métricas

El tiempo incluye los reinicios; no incluye importar ni arrancar el proceso.

- **decisiones/s sin observación:** calcular las acciones legales y aplicar la elegida.
- **decisiones/s con observación:** además, construir la observación y la máscara del jugador que decide.
- **partidas/s:** partidas terminadas o truncadas entre el tiempo, con y sin observación. La partida a medias al final no cuenta.
- **Escalado con hilos:** con 1, 2 y 4 hilos, cada uno con su entorno, 1000 decisiones con observación y una semilla distinta: base + índice del hilo (base 0, la primera semilla; con 4 hilos: 0, 1, 2, 3). Se anotan las decisiones/s totales y la aceleración respecto a la primera cifra (1 hilo).

Las cifras solo son comparables entre sí si se miden en la misma máquina y sin otra carga.

## Cómo medir

```bash
python scripts/bench_v1.py            # imprime las cifras
python scripts/bench_v1.py --guardar  # además reescribe el bloque de abajo
```

## Línea base: motor de Python

Entorno `MagicStarterEnv`. La referencia previa a este protocolo era de 74 pasos/s con observación.
En CPython con GIL no se espera aceleración con hilos.

<!-- bench_v1:inicio -->
Medido el 2026-12-08 · 13th Gen Intel(R) Core(TM) i7-13620H (16 hilos lógicos) · Linux · Python 3.13.18
Semillas 0, 1, 2, 3, 4 · 1000 decisiones por semilla

| métrica | valor |
|---|---|
| decisiones/s sin observación | 1146.51 |
| partidas/s sin observación | 11.24 |
| partidas terminadas sin observación | 49 |
| partidas truncadas sin observación | 0 |
| decisiones/s con observación | 182.43 |
| partidas/s con observación | 1.79 |
| partidas terminadas con observación | 49 |
| partidas truncadas con observación | 0 |
| decisiones/s con 1 hilos | 180.81 |
| aceleración con 1 hilos | 1.00 |
| decisiones/s con 2 hilos | 177.52 |
| aceleración con 2 hilos | 0.98 |
| decisiones/s con 4 hilos | 170.26 |
| aceleración con 4 hilos | 0.94 |
<!-- bench_v1:fin -->
