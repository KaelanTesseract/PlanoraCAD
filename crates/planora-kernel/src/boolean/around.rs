//! Reihenfolge von Kurven rund um einen Punkt und von Flächen rund um eine Kante, ohne Winkel in Radiant.
//!
//! Deutlich verschiedene Richtungen ordnet das exakte Vorzeichen ihres Kreuzprodukts
//! ([`orient2d`]). Richtungen, die sich weniger unterscheiden, als sie genau sind, bilden eine
//! Gruppe. Darin entscheidet zuerst die Lage ein Stück weit draußen: Die Stücke kreuzen sich
//! zwischen ihren Enden nicht, also liegen sie dort in derselben Reihenfolge wie am Punkt, nur
//! weiter auseinander. Reicht auch das nicht, folgen Krümmung und Winkel.
//!
//! Jede Stufe sortiert nach **einer** Zahl und trennt nur an Lücken, die größer sind als die
//! Fehler. So entsteht immer eine widerspruchsfreie Ordnung. Ein paarweiser Vergleich mit
//! Schwellen leistet das nicht: Dort kann a vor b, b vor c und c vor a liegen.

use planora_math::{DVec2, orient2d};
use std::cmp::Ordering;

/// Krümmung eines Stücks an seinem Anfang.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turn {
    /// Krümmung in der Fläche: > 0 heißt, das Stück dreht links herum. Auf gekrümmten Flächen
    /// ist das die geodätische Krümmung (der Anteil längs der Normalen fällt weg).
    pub k: f64,
    /// Betrag der ganzen Raumkrümmung (0 nur bei Geraden). Maßstab für die Unsicherheit von
    /// `k`: `k` ist die Projektion des Krümmungsvektors auf die Querrichtung in der Fläche;
    /// ist diese Richtung nur auf einen Winkel `δ` genau, ist `k` nur auf `δ · full` genau –
    /// auch dann, wenn `k` selbst fast 0 ist (Meridian einer Kugel: geodätisch 0, berechnet
    /// ~1e-16, Raumkrümmung 1/r).
    pub full: f64,
}

/// Ein Stück, das am gemeinsamen Punkt beginnt, in den Koordinaten der Ebene dort.
pub(crate) trait Spoke {
    fn dir(&self) -> DVec2;
    /// Gerade: Die Richtung steht bis auf Rundung fest.
    fn straight(&self) -> bool;
    fn turn(&self) -> Turn;
    /// So genau steht die Richtung fest, wenn sonst nichts die Stücke trennt.
    fn dir_error(&self) -> f64 {
        DIR_EPS
    }
    /// So weit weg darf [`Self::at`] höchstens fragen; 0: gar nicht.
    fn reach(&self) -> f64;
    /// So weit kann [`Self::at`] neben dem wahren Verlauf liegen.
    fn blur(&self) -> f64;
    /// Punkt des Stücks im Abstand `far`, vom Anfang aus gemessen.
    fn at(&self, far: f64) -> Option<DVec2>;
}

/// Rundungsschranke für Richtungen.
pub(crate) const DIR_EPS: f64 = 1e-9;

/// Winkelschranke, unter der eine Richtung mit Kurvenbeteiligung nur ungenau feststeht. Bei
/// tangentialer Berührung (Kreis berührt eine Kante, Kugel berührt eine Ebene) ist der Knoten
/// eine doppelte Nullstelle: Ein Fehler `ε` (relativ zur Größe) im Funktionswert verschiebt
/// den Knoten um `√(2ε) · r`, die Tangente dreht dabei um `√(2ε)` – unabhängig vom Maßstab.
/// Mit `ε` ≈ Maschinengenauigkeit sind das ~2e-8 (beobachtet: 1,46e-8). `1e-6` lässt einen
/// Faktor ~50 Reserve und liegt weit unter jedem konstruktiv gemeinten Winkel. Die Schranke
/// entscheidet nichts, sie wählt nur aus, wo genauer hingesehen wird.
const TANGENT_DIR_SLACK: f64 = 1e-6;

/// Anteil der kürzesten Reichweite, bei dem die Stücke einer Gruppe verglichen werden.
const PROBE: f64 = 0.5;

/// Platz jedes Stücks bei einer Drehung links herum, gezählt ab irgendeinem Stück. Gleicher Platz
/// heißt: Die Stücke sind nicht zu unterscheiden.
pub(crate) fn places<S: Spoke>(spokes: &[S]) -> Vec<usize> {
    let dirs: Vec<DVec2> = spokes.iter().map(|s| s.dir()).collect();
    let mut order: Vec<usize> = (0..spokes.len()).collect();
    order.sort_by(|&i, &j| around(dirs[i], dirs[j]));
    let near = |i: usize, j: usize| {
        let (a, b) = (dirs[i], dirs[j]);
        let slack = TANGENT_DIR_SLACK * a.length() * b.length();
        a.dot(b) > 0.0 && a.perp_dot(b).abs() < slack
    };
    // Mit einer Lücke anfangen, damit keine Gruppe über den Anfang reicht.
    let n = order.len();
    let gap = (0..n).find(|&i| !near(order[(i + n - 1) % n], order[i]));
    order.rotate_left(gap.unwrap_or(0));
    let mut out = vec![0; n];
    let mut place = 0;
    for group in order.chunk_by(|&i, &j| near(i, j)) {
        for class in apart(spokes, &dirs, group) {
            for i in class {
                out[i] = place;
            }
            place += 1;
        }
    }
    out
}

/// Reihenfolge zweier Richtungen links herum ab `(1, 0)`, genau für die gegebenen Zahlen.
fn around(a: DVec2, b: DVec2) -> Ordering {
    let lower = |d: DVec2| d.y < 0.0 || (d.y == 0.0 && d.x < 0.0);
    lower(a)
        .cmp(&lower(b))
        .then_with(|| 0.0f64.total_cmp(&(orient2d(DVec2::ZERO, a, b) + 0.0)))
}

/// Teilt eine Gruppe fast gleicher Richtungen, links herum geordnet.
fn apart<S: Spoke>(spokes: &[S], dirs: &[DVec2], group: &[usize]) -> Vec<Vec<usize>> {
    if group.len() == 1 {
        return vec![group.to_vec()];
    }
    let ahead = dirs[group[0]].normalize_or(DVec2::X);
    let lean = |d: DVec2| ahead.perp_dot(d) / ahead.dot(d);
    // Unter Geraden allein ist der Winkel genauer als jede Probe.
    let bent = group.iter().any(|&i| !spokes[i].straight());
    let reach = group.iter().map(|&i| spokes[i].reach());
    let far = PROBE * reach.fold(f64::INFINITY, f64::min);
    let seen = |i: usize| {
        let error = spokes[i].blur() / far + 0.5 * DIR_EPS;
        Some((i, lean(spokes[i].at(far)?), error))
    };
    let seen: Option<Vec<_>> = (bent && far > 0.0 && far.is_finite())
        .then(|| group.iter().map(|&i| seen(i)).collect())
        .flatten();
    let classes = seen.map_or_else(|| vec![group.to_vec()], split);
    let mut out = Vec::new();
    for class in classes {
        if class.len() == 1 {
            out.push(class);
            continue;
        }
        let bends = class.iter().map(|&i| {
            let turn = spokes[i].turn();
            (i, turn.k, 0.5 * TANGENT_DIR_SLACK * turn.full)
        });
        for same in split(bends.collect()) {
            let angles = same
                .iter()
                .map(|&i| (i, lean(dirs[i]), 0.5 * spokes[i].dir_error()));
            out.extend(split(angles.collect()));
        }
    }
    out
}

/// Ordnet Stücke nach ihrem Wert. Zusammen bleibt, was sich mit seinem Fehler überdeckt, auch
/// über andere hinweg.
fn split(mut values: Vec<(usize, f64, f64)>) -> Vec<Vec<usize>> {
    values.sort_by(|a, b| (a.1 - a.2).total_cmp(&(b.1 - b.2)));
    let mut out: Vec<Vec<usize>> = Vec::new();
    let mut end = f64::NEG_INFINITY;
    for (i, value, error) in values {
        match out.last_mut() {
            Some(class) if value - error <= end => class.push(i),
            _ => out.push(vec![i]),
        }
        end = end.max(value + error);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use planora_math::TAU;

    /// Gebaut aus Winkel und Krümmung, ohne Probe.
    #[derive(Clone, Copy)]
    struct Given {
        angle: f64,
        turn: Turn,
    }

    impl Spoke for Given {
        fn dir(&self) -> DVec2 {
            DVec2::from_angle(self.angle)
        }
        fn straight(&self) -> bool {
            self.turn.full == 0.0
        }
        fn turn(&self) -> Turn {
            self.turn
        }
        fn reach(&self) -> f64 {
            0.0
        }
        fn blur(&self) -> f64 {
            0.0
        }
        fn at(&self, _: f64) -> Option<DVec2> {
            None
        }
    }

    /// Krümmung einer Kurve in einer Ebene: geodätisch gleich räumlich.
    fn plane(k: f64) -> Turn {
        Turn { k, full: k.abs() }
    }

    /// Kommt das erste Stück rechts herum vor dem zweiten? `d` ist der Winkel, um den es rechts
    /// herum hinter der Gegenkante liegt. `None` bei Gleichstand.
    fn comes_before(d: f64, turn: Turn, bd: f64, bturn: Turn) -> Option<bool> {
        let twin = Given {
            angle: 3.0,
            turn: plane(0.0),
        };
        let a = Given {
            angle: 3.0 - d,
            turn,
        };
        let b = Given {
            angle: 3.0 - bd,
            turn: bturn,
        };
        let at = places(&[twin, a, b]);
        let from_twin = |i: usize| (at[0] + 3 - at[i]) % 3;
        (at[1] != at[2]).then(|| from_twin(1) < from_twin(2))
    }

    #[test]
    fn near_but_not_tangent_directions_keep_angle_order() {
        // 1e-5 rad Unterschied, kleiner Radius (k = 10), ohne Tangentialität: Der Winkel
        // entscheidet, gleich ob die Krümmung gleich ist oder entgegen der Winkelreihenfolge.
        assert_eq!(
            comes_before(1.0, plane(10.0), 1.0 + 1e-5, plane(10.0)),
            Some(true)
        );
        assert_eq!(
            comes_before(1.0 + 1e-5, plane(10.0), 1.0, plane(10.0)),
            Some(false)
        );
        assert_eq!(
            comes_before(1.0, plane(-10.0), 1.0 + 1e-5, plane(10.0)),
            Some(true)
        );
        assert_eq!(
            comes_before(1.0 + 1e-5, plane(10.0), 1.0, plane(-10.0)),
            Some(false)
        );
    }

    #[test]
    fn tangent_directions_are_ordered_by_curvature() {
        // Richtungsfehler einer doppelten Nullstelle (~1,5e-8): die Krümmung entscheidet.
        let noise = 1.46e-8;
        assert_eq!(
            comes_before(1.0 + noise, plane(0.05), 1.0, plane(0.0)),
            Some(true)
        );
        assert_eq!(
            comes_before(1.0, plane(-0.05), 1.0 + noise, plane(0.0)),
            Some(false)
        );
        assert_eq!(comes_before(1.0, plane(0.0), 1.0, plane(0.05)), Some(false));
    }

    #[test]
    fn equal_curvature_within_slack_uses_angle_then_ties() {
        assert_eq!(
            comes_before(1.0, plane(0.05), 1.0 + 5e-7, plane(0.05)),
            Some(true)
        );
        assert_eq!(
            comes_before(1.0, plane(0.05), 1.0 + 1e-10, plane(0.05)),
            None
        );
        // zwei Geraden: reine Rundungsschranke
        assert_eq!(
            comes_before(1.0, plane(0.0), 1.0 + 1e-8, plane(0.0)),
            Some(true)
        );
        assert_eq!(comes_before(1.0, plane(0.0), 1.0 + 1e-10, plane(0.0)), None);
    }

    #[test]
    fn geodesic_rounding_noise_is_equal_curvature() {
        // Zwei Seiten der Naht einer Kugel r = 3 am selben Knoten (Gegenrichtung): Meridiane
        // sind Geodäten, berechnet ~1e-16 mit verschiedenen Rundungsfehlern. Das ist gleiche
        // Krümmung, kein Linksdrehen; früher griff hier der Krümmungsentscheid (Faltung
        // zurück über die Naht, AmbiguousContact).
        let a = Turn {
            k: 1.4443179162947625e-16,
            full: 1.0 / 3.0,
        };
        let b = Turn {
            k: 1.4404629752370369e-16,
            full: 1.0 / 3.0,
        };
        assert_eq!(comes_before(0.0, b, 0.0, a), None);
        // echter Unterschied: Kreis r = 3 gegen Gerade an einer Kante
        let arc = comes_before(1.0, plane(1.0 / 3.0), 1.0, plane(0.0));
        assert_eq!(arc, Some(true));
    }

    /// Verlauf mit bekannter Reihenfolge: quer zur Richtung `angle` um
    /// `bend · x² / 2 + third · x³` versetzt. `noise` verfälscht nur die gemeldete Richtung.
    #[derive(Clone, Copy, Debug)]
    struct Curve {
        angle: f64,
        bend: f64,
        third: f64,
        noise: f64,
        reach: f64,
    }

    impl Spoke for Curve {
        fn dir(&self) -> DVec2 {
            DVec2::from_angle(self.angle + self.noise)
        }
        fn straight(&self) -> bool {
            self.bend == 0.0 && self.third == 0.0
        }
        fn turn(&self) -> Turn {
            plane(self.bend)
        }
        fn reach(&self) -> f64 {
            self.reach
        }
        fn blur(&self) -> f64 {
            1e-12
        }
        fn at(&self, far: f64) -> Option<DVec2> {
            let mut x = far;
            for _ in 0..50 {
                let y = self.bend * x * x / 2.0 + self.third * x * x * x;
                x = (far * far - y * y).sqrt();
            }
            let y = self.bend * x * x / 2.0 + self.third * x * x * x;
            Some(DVec2::from_angle(self.angle).rotate(DVec2::new(x, y)))
        }
    }

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> f64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 11) as f64 / (1u64 << 53) as f64
        }

        fn pick(&mut self, from: &[f64]) -> f64 {
            from[(self.next() * from.len() as f64) as usize]
        }
    }

    /// Zyklische Folge der Stücke, ab dem Stück 0; Gleichstand gibt es nicht.
    fn cycle(place: &[usize]) -> Vec<usize> {
        let n = place.len();
        let mut order: Vec<usize> = (0..n).collect();
        order.sort_by_key(|&i| (place[i] + n - place[0]) % n);
        order
    }

    /// Bündel mit gleicher Richtung, gleicher Krümmung und erst in dritter Ordnung verschiedenem
    /// Verlauf stehen in der wahren Reihenfolge, trotz Rauschen in der Richtung.
    #[test]
    fn bundles_keep_their_true_order() {
        let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
        for round in 0..4000 {
            let mut spokes: Vec<(f64, Curve)> = Vec::new();
            let bundles = 1 + (rng.next() * 4.0) as usize;
            for b in 0..bundles {
                let angle = TAU * (b as f64 + 0.8 * rng.next()) / bundles as f64;
                for bend in [-0.2, 0.0, 0.05] {
                    for third in [-0.01, 0.0, 0.003] {
                        if rng.next() < 0.4 {
                            let curve = Curve {
                                angle,
                                bend,
                                third,
                                noise: 1.5e-8 * (2.0 * rng.next() - 1.0),
                                reach: rng.pick(&[0.3, 1.0]),
                            };
                            spokes.push((angle + 1e-3 * bend + 1e-3 * third, curve));
                        }
                    }
                }
            }
            for i in (1..spokes.len()).rev() {
                spokes.swap(i, (rng.next() * (i + 1) as f64) as usize);
            }
            if spokes.is_empty() {
                continue;
            }
            let curves: Vec<Curve> = spokes.iter().map(|s| s.1).collect();
            let mut want: Vec<usize> = (0..spokes.len()).collect();
            want.sort_by(|&i, &j| spokes[i].0.total_cmp(&spokes[j].0));
            let first = want.iter().position(|&i| i == 0).unwrap();
            want.rotate_left(first);
            assert_eq!(cycle(&places(&curves)), want, "{round}: {curves:?}");
        }
    }

    /// Beliebige, auch widersprüchliche Angaben (Winkel, Krümmung und Schwellen im Streit):
    /// Das Ergebnis ist immer dieselbe zyklische Ordnung, gleich in welcher Reihenfolge die
    /// Stücke kommen und wohin die Ebene gedreht ist. Bei Spiegelung kehrt sie sich um.
    #[test]
    fn order_ignores_sequence_rotation_and_flips_with_the_mirror() {
        let mut rng = Rng(0x1234_5678_9abc_def1);
        let steps = [0.0, 1e-10, 3e-9, 4e-7, 6.9e-7, 2e-6, 0.3, 1.7, 3.0, 4.4];
        let bends = [0.0, 0.0, 1e-7, 0.05, 0.05 + 4e-8, -0.05, 3.0];
        for round in 0..20000 {
            let count = 2 + (rng.next() * 6.0) as usize;
            let given: Vec<Given> = (0..count)
                .map(|_| Given {
                    angle: rng.pick(&steps) + rng.pick(&steps),
                    turn: plane(rng.pick(&bends)),
                })
                .collect();
            let base = places(&given);
            // Gleichstand ist eine Eigenschaft der Paare, die Folge der Plätze zyklisch.
            let same = |place: &[usize], perm: &[usize], mirror: bool| {
                (0..count).all(|i| {
                    (0..count).all(|j| {
                        (0..count).all(|k| {
                            let turn = |p: [usize; 3]| {
                                let [a, b, c] = p;
                                (a < b && b < c) || (b < c && c < a) || (c < a && a < b)
                            };
                            let old = [i, j, k].map(|x| base[x]);
                            let new = [i, j, k].map(|x| place[perm[x]]);
                            let new = if mirror {
                                [new[2], new[1], new[0]]
                            } else {
                                new
                            };
                            turn(old) == turn(new)
                                && (old[0] == old[1]) == {
                                    let at = [i, j].map(|x| place[perm[x]]);
                                    at[0] == at[1]
                                }
                        })
                    })
                })
            };
            let mut perm: Vec<usize> = (0..count).collect();
            for i in (1..count).rev() {
                perm.swap(i, (rng.next() * (i + 1) as f64) as usize);
            }
            let mut mixed = given.clone();
            for (i, &p) in perm.iter().enumerate() {
                mixed[p] = given[i];
            }
            assert!(same(&places(&mixed), &perm, false), "{round} gemischt");
            let quarter: Vec<Given> = given
                .iter()
                .map(|g| Given {
                    angle: g.angle + 1.1,
                    ..*g
                })
                .collect();
            let plain: Vec<usize> = (0..count).collect();
            assert!(same(&places(&quarter), &plain, false), "{round} gedreht");
            let mirrored: Vec<Given> = given
                .iter()
                .map(|g| Given {
                    angle: -g.angle,
                    turn: Turn {
                        k: -g.turn.k,
                        ..g.turn
                    },
                })
                .collect();
            assert!(same(&places(&mirrored), &plain, true), "{round} gespiegelt");
        }
    }

    /// Winkel und Krümmung im Streit: Paarweise mit Schwellen lief der Vergleich im Kreis (a vor
    /// b nach dem Winkel, b vor c und c vor a nach der Krümmung). Jetzt gibt es eine Ordnung.
    #[test]
    fn a_chain_across_the_threshold_has_one_order() {
        let given = [(0.0, 0.2), (7e-7, 0.1), (1.4e-6, 0.0)].map(|(angle, k)| Given {
            angle,
            turn: plane(k),
        });
        let at = places(&given);
        assert!(at[2] < at[1] && at[1] < at[0], "{at:?}");
    }
}
