# Invariantes del motor

Propiedades que se cumplen siempre, para N jugadores (N ≥ 2), con cualquier mazo y cualquier secuencia de decisiones legales. El fuzz de F3 las comprueba; un solo incumplimiento es un fallo. Las reglas citadas son del Comprehensive Rules.

Salvo que se diga otra cosa, se comprueban en cada punto de decisión, es decir, antes de ofrecer acciones.

## 1. Conservación de cartas

Para cada jugador, el número de cartas de las que es propietario (108.3), sumando todas sus zonas (biblioteca, mano, campo de batalla, cementerio, pila, exilio y mando), es igual al de cartas con las que empezó. Las fichas se cuentan aparte y se suman: una ficha existe desde que se crea, y fuera del campo de batalla deja de existir en la siguiente comprobación de acciones de estado (111.7). Las copias de hechizos en la pila no son cartas.

- Se cuenta por propietario, no por controlador. Un cambio de zona crea un objeto nuevo (400.7), pero la carta es la misma.
- Si un jugador abandona una partida multijugador, sus objetos salen de la partida (800.4a) y deja de comprobarse su cuenta.
- **Comprobación:** contar por propietario y comparar con el mazo inicial más las fichas vivas; ningún identificador de carta aparece en dos zonas.

## 2. Sin daño letal tras las acciones de estado

Cuando terminan las acciones de estado (704.3), ninguna criatura en el campo de batalla tiene resistencia 0 o menor, daño marcado mayor o igual que su resistencia (704.5g) ni daño de una fuente con toque mortal sin resolver (704.5h). La excepción son las criaturas que no pueden ser destruidas (indestructible, 702.12b); con resistencia 0 o menor van al cementerio igualmente.

- **Comprobación:** recorrer los permanentes de todos los jugadores en cada punto de decisión.

## 3. Pila vacía al cambiar de paso

Un paso o fase en que se recibe prioridad solo termina con la pila vacía y todos los jugadores pasando seguidos (500.2, 405.5).

- **Comprobación:** en cada evento `StepBegins`, la pila tiene tamaño 0.

## 4. Un jugador con 0 vidas o menos ha perdido

Tras las acciones de estado, todo jugador con 0 vidas o menos ha perdido (104.3b, 704.5a), salvo que un efecto se lo impida. Un jugador que ha perdido no recibe más decisiones. La partida acaba cuando queda como mucho un jugador (o equipo) sin perder (104.2a).

- **Comprobación:** ningún jugador activo tiene vida ≤ 0 en un punto de decisión; hay un evento `PlayerLost` por cada derrota y `GameOver` es el último.

## 5. Misma semilla, mismo registro de eventos

Con los mismos mazos, número de jugadores, semilla y secuencia de decisiones, el registro de eventos (la secuencia emitida, con el vocabulario de `events.yaml`) es idéntico byte a byte, también entre procesos y con cualquier número de hilos. Todo el azar sale del generador de la partida.

- **Comprobación:** jugar dos veces y comparar los registros serializados.

## 6. Toda acción ofrecida se puede completar

Cada acción de la lista de legales puede ejecutarse hasta el final: existe al menos una forma de tomar las decisiones que abre (objetivos, costes, X, modos) sin que el motor tenga que rechazarla o deshacerla (601.2, 734.1). Mientras la partida no haya acabado, la lista de quien decide no está vacía.

- **Comprobación:** el fuzz elige acciones al azar entre las ofrecidas; cualquier excepción, rechazo, lista vacía o partida atascada es un fallo.
