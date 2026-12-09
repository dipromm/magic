//! Maná: costes, fuentes y pago (106, 601.2f-h). Una sola función decide si un coste es
//! pagable y con qué fuentes: `plan_payment`. Ofrecer, comprobar y pagar la usan igual.
//! El pago es un emparejamiento entre símbolos y fuentes (colores primero, luego el genérico),
//! no un reparto voraz por orden: con Blossoming Sands y Forest, `{G}{W}` es pagable.

pub use crate::schema::Color;

/// Coste de maná ya leído: símbolos de color, genérico y número de `{X}`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ManaCost {
    pub colors: Vec<Color>,
    pub generic: u32,
    pub x_count: u32,
}

fn color_de(c: char) -> Option<Color> {
    Some(match c {
        'W' => Color::W,
        'U' => Color::U,
        'B' => Color::B,
        'R' => Color::R,
        'G' => Color::G,
        'C' => Color::C,
        _ => return None,
    })
}

/// Letra del color (`G`), tal como va en los eventos.
pub fn color_letra(c: Color) -> char {
    match c {
        Color::W => 'W',
        Color::U => 'U',
        Color::B => 'B',
        Color::R => 'R',
        Color::G => 'G',
        Color::C => 'C',
    }
}

/// `[G, W]` → `{G}{W}`.
pub fn mostrar_mana(colores: &[Color]) -> String {
    colores
        .iter()
        .map(|c| format!("{{{}}}", color_letra(*c)))
        .collect()
}

impl ManaCost {
    /// Lee `{1}{G}`, `{X}{U}{U}`, `""`. El híbrido y el phyrexiano dan error.
    pub fn parse(s: &str) -> Result<ManaCost, String> {
        let mut coste = ManaCost::default();
        let mut resto = s.trim();
        while !resto.is_empty() {
            let Some(fin) = resto.find('}') else {
                return Err(format!("coste mal formado: {s}"));
            };
            let Some(simbolo) = resto[..fin].strip_prefix('{') else {
                return Err(format!("coste mal formado: {s}"));
            };
            resto = &resto[fin + 1..];
            if simbolo == "X" {
                coste.x_count += 1;
            } else if let Ok(n) = simbolo.parse::<u32>() {
                coste.generic += n;
            } else if let Some(c) = simbolo.chars().next().filter(|_| simbolo.len() == 1) {
                match color_de(c) {
                    Some(c) => coste.colors.push(c),
                    None => return Err(format!("símbolo no soportado: {{{simbolo}}}")),
                }
            } else {
                return Err(format!("símbolo no soportado: {{{simbolo}}}"));
            }
        }
        Ok(coste)
    }

    /// Fija el valor de X: cada `{X}` pasa a ser `x` de genérico.
    pub fn with_x(&self, x: u32) -> ManaCost {
        ManaCost {
            colors: self.colors.clone(),
            generic: self.generic + x * self.x_count,
            x_count: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.colors.is_empty() && self.generic == 0 && self.x_count == 0
    }
}

/// Una fuente de maná: un permanente (con id) y los colores que puede producir (elige uno).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManaSource {
    pub id: Option<u64>,
    pub colors: Vec<Color>,
}

/// De dónde sale un maná del pago: de la reserva (índice) o de una fuente (índice).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    Pool(usize),
    Source(usize),
}

/// Camino aumentante de Kuhn: coloca el símbolo `s` en alguna fuente, recolocando si hace falta.
fn colocar(
    s: usize,
    simbolos: &[Color],
    proveedores: &[Vec<Color>],
    dueno: &mut [Option<usize>],
    vistos: &mut [bool],
) -> bool {
    for (j, cols) in proveedores.iter().enumerate() {
        if vistos[j] || !cols.contains(&simbolos[s]) {
            continue;
        }
        vistos[j] = true;
        if dueno[j].is_none_or(|otro| colocar(otro, simbolos, proveedores, dueno, vistos)) {
            dueno[j] = Some(s);
            return true;
        }
    }
    false
}

/// Plan de pago de `cost` (con X ya fijada) con la reserva y las fuentes, o `None` si no se puede.
/// Devuelve, por cada maná que se gasta, su origen y el color que aporta.
/// La reserva se prefiere a las fuentes.
pub fn plan_payment(
    cost: &ManaCost,
    pool: &[Color],
    sources: &[ManaSource],
) -> Option<Vec<(Origin, Color)>> {
    let cost = cost.with_x(0);
    let proveedores: Vec<Vec<Color>> = pool
        .iter()
        .map(|c| vec![*c])
        .chain(sources.iter().map(|s| s.colors.clone()))
        .collect();
    let origen = |j: usize| {
        if j < pool.len() {
            Origin::Pool(j)
        } else {
            Origin::Source(j - pool.len())
        }
    };
    if proveedores.len() < cost.colors.len() + cost.generic as usize {
        return None;
    }
    let mut dueno: Vec<Option<usize>> = vec![None; proveedores.len()];
    for s in 0..cost.colors.len() {
        let mut vistos = vec![false; proveedores.len()];
        if !colocar(s, &cost.colors, &proveedores, &mut dueno, &mut vistos) {
            return None;
        }
    }
    let mut plan = Vec::new();
    let mut libres = Vec::new();
    for (j, d) in dueno.iter().enumerate() {
        match d {
            Some(s) => plan.push((origen(j), cost.colors[*s])),
            None => libres.push(j),
        }
    }
    // El genérico lo paga cualquier fuente sobrante: la reserva primero (ya van ordenadas).
    for j in libres.into_iter().take(cost.generic as usize) {
        plan.push((origen(j), proveedores[j][0]));
    }
    Some(plan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Rng;
    use Color::*;

    fn fuente(colores: &[Color]) -> ManaSource {
        ManaSource {
            id: None,
            colors: colores.to_vec(),
        }
    }

    #[test]
    fn parsea_costes() {
        let c = ManaCost::parse("{1}{G}").unwrap();
        assert_eq!((c.generic, c.colors.clone(), c.x_count), (1, vec![G], 0));
        let c = ManaCost::parse("{X}{U}{U}").unwrap();
        assert_eq!((c.generic, c.colors.clone(), c.x_count), (0, vec![U, U], 1));
        assert_eq!(ManaCost::parse("{3}{R}").unwrap().generic, 3);
        assert!(ManaCost::parse("").unwrap().is_empty());
        assert!(ManaCost::parse("{G/W}").is_err());
        assert_eq!(ManaCost::parse("{X}{U}").unwrap().with_x(3).generic, 3);
    }

    #[test]
    fn r3_forest_mountain_paga_1g() {
        let plan = plan_payment(
            &ManaCost::parse("{1}{G}").unwrap(),
            &[],
            &[fuente(&[G]), fuente(&[R])],
        )
        .unwrap();
        assert_eq!(plan.len(), 2);
        assert!(plan.contains(&(Origin::Source(0), G)));
        assert!(plan.contains(&(Origin::Source(1), R)));
    }

    #[test]
    fn blossoming_y_forest_pagan_gw() {
        // Blossoming primero en el orden: un reparto voraz le daría {G} y dejaría {W} sin pagar.
        let plan = plan_payment(
            &ManaCost::parse("{G}{W}").unwrap(),
            &[],
            &[fuente(&[G, W]), fuente(&[G])],
        )
        .unwrap();
        assert!(plan.contains(&(Origin::Source(0), W)));
        assert!(plan.contains(&(Origin::Source(1), G)));
    }

    #[test]
    fn forest_solo_no_paga_1g() {
        assert!(plan_payment(&ManaCost::parse("{1}{G}").unwrap(), &[], &[fuente(&[G])]).is_none());
    }

    #[test]
    fn reserva_primero() {
        let plan = plan_payment(&ManaCost::parse("{1}").unwrap(), &[R], &[fuente(&[G])]).unwrap();
        assert_eq!(plan, vec![(Origin::Pool(0), R)]);
    }

    /// Búsqueda exhaustiva: cada hueco del coste toma una fuente distinta.
    fn exhaustiva(huecos: &[Option<Color>], prov: &[Vec<Color>], usado: &mut Vec<bool>) -> bool {
        let Some((h, resto)) = huecos.split_first() else {
            return true;
        };
        for j in 0..prov.len() {
            if usado[j] || h.is_some_and(|c| !prov[j].contains(&c)) {
                continue;
            }
            usado[j] = true;
            let ok = exhaustiva(resto, prov, usado);
            usado[j] = false;
            if ok {
                return true;
            }
        }
        false
    }

    #[test]
    fn aleatorio_10000_coincide_con_exhaustiva() {
        let todos = [W, U, B, R, G, C];
        let mut rng = Rng::new(42);
        let (mut pagables, mut no) = (0, 0);
        for _ in 0..10_000 {
            let fuentes: Vec<ManaSource> = (0..rng.below(7))
                .map(|_| {
                    let mut cols: Vec<Color> = Vec::new();
                    while cols.is_empty() {
                        let mascara = rng.below(64);
                        cols = (0..6)
                            .filter(|i| mascara >> i & 1 == 1)
                            .map(|i| todos[i])
                            .collect();
                    }
                    ManaSource {
                        id: None,
                        colors: cols,
                    }
                })
                .collect();
            let reserva: Vec<Color> = (0..rng.below(3))
                .map(|_| todos[rng.below(6) as usize])
                .collect();
            let coste = ManaCost {
                colors: (0..rng.below(5))
                    .map(|_| todos[rng.below(6) as usize])
                    .collect(),
                generic: rng.below(4) as u32,
                x_count: 0,
            };
            let plan = plan_payment(&coste, &reserva, &fuentes);
            let prov: Vec<Vec<Color>> = reserva
                .iter()
                .map(|c| vec![*c])
                .chain(fuentes.iter().map(|s| s.colors.clone()))
                .collect();
            let mut huecos: Vec<Option<Color>> = coste.colors.iter().map(|c| Some(*c)).collect();
            huecos.extend((0..coste.generic).map(|_| None));
            let esperado = exhaustiva(&huecos, &prov, &mut vec![false; prov.len()]);
            assert_eq!(
                plan.is_some(),
                esperado,
                "{coste:?} {reserva:?} {fuentes:?}"
            );
            if esperado {
                pagables += 1;
            } else {
                no += 1;
            }
            if let Some(plan) = plan {
                // Válido: cada origen una vez, color permitido, cubre colores y genérico.
                let mut vistos = std::collections::BTreeSet::new();
                for (o, c) in &plan {
                    assert!(vistos.insert(format!("{o:?}")));
                    let permitidos = match o {
                        Origin::Pool(i) => vec![reserva[*i]],
                        Origin::Source(i) => fuentes[*i].colors.clone(),
                    };
                    assert!(permitidos.contains(c));
                }
                assert_eq!(plan.len(), coste.colors.len() + coste.generic as usize);
                for c in &coste.colors {
                    let pedidos = coste.colors.iter().filter(|x| *x == c).count();
                    let pagados = plan.iter().filter(|(_, x)| x == c).count();
                    assert!(pagados >= pedidos);
                }
            }
        }
        assert!(pagables > 500 && no > 500, "{pagables} {no}");
    }
}
