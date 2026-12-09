//! Zugänglichkeit in der Modellansicht (Entformung 10g, Task 7): verteilt je Bild die
//! [`MAX_ACCESS_LAYERS`] Tiefenkarten auf die gezeichneten Zugänglichkeitsanalysen (neueste
//! zuerst) und baut deren Inhalt: die Dreiecke der sichtbaren gewählten Körper in
//! Weltkoordinaten. Welche Analyse welchen Körper färbt, entscheidet [`crate::zebra`].

use crate::state::AppState;
use crate::zebra::{self, Owner};
use planora_feature::{AccessSides, AccessibilityDef, SurfaceRef};
use planora_math::DVec3;
use planora_render::access_map::{AccessLayerInput, AccessMaps, MAX_ACCESS_LAYERS};
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

/// Keine Ebene (`[A, B]`): die Analyse ist ganz grau.
pub const NO_LAYER: [i32; 2] = [-1, -1];

/// Verteilt die Ebenen auf die Analysen in `order` (neueste zuerst): „Richtung 1“ und
/// „Richtung 2“ brauchen eine Ebene (`[A, −1]`), „Beide“ zwei (`[+d, −d]`) und bleibt ganz grau,
/// wenn nur noch eine frei ist. Ohne freie Ebene: [`NO_LAYER`]. Spätere Analysen mit einer Seite
/// können eine übrige Ebene noch bekommen.
pub fn allocate_layers(order: &[(Owner, AccessSides)]) -> Vec<(Owner, [i32; 2])> {
    let mut next = 0usize;
    order
        .iter()
        .map(|&(owner, sides)| {
            let need = if sides == AccessSides::Both { 2 } else { 1 };
            if next + need > MAX_ACCESS_LAYERS {
                return (owner, NO_LAYER);
            }
            let a = next as i32;
            next += need;
            (owner, if need == 2 { [a, a + 1] } else { [a, -1] })
        })
        .collect()
}

/// Eine gezeichnete Zugänglichkeitsanalyse: Besitzer, Eingaben und aufgelöste Richtung `d`
/// (ohne Umkehr).
struct Drawn<'a> {
    owner: Owner,
    def: &'a AccessibilityDef,
    direction: DVec3,
}

/// Die Zugänglichkeitsanalysen mit einem Platz (seit der letzten Abstimmung), neueste zuerst.
/// Ohne auflösbare Richtung bekommt eine Analyse schon keinen Platz.
fn drawn(state: &AppState) -> Vec<Drawn<'_>> {
    let mut out: Vec<(u64, Drawn<'_>)> = zebra::slots(state)
        .iter()
        .filter_map(|&owner| {
            let Some(SurfaceRef::Accessibility(def)) = zebra::def_of(state, owner) else {
                return None;
            };
            let direction = crate::direction_cache::resolved_direction(state, &def.direction)?;
            Some((
                zebra::rank(state, owner),
                Drawn {
                    owner,
                    def,
                    direction,
                },
            ))
        })
        .collect();
    out.sort_by_key(|&(rank, _)| std::cmp::Reverse(rank));
    out.into_iter().map(|(_, d)| d).collect()
}

/// Ebenen `[A, B]` je gezeichneter Zugänglichkeitsanalyse in diesem Bild.
pub(crate) fn layers(state: &AppState) -> Vec<(Owner, [i32; 2])> {
    let order: Vec<(Owner, AccessSides)> = drawn(state)
        .iter()
        .map(|d| (d.owner, d.def.sides))
        .collect();
    allocate_layers(&order)
}

/// Hat die Zugänglichkeitsanalyse `id` in diesem Bild einen Platz, aber keine Ebene (zu viele
/// sichtbar; Hinweis `access-too-many`)? Ausgeblendete Analysen und andere Arten: nein.
pub fn lacks_layer(state: &AppState, id: u32) -> bool {
    let owner = zebra::owner_of(state, id);
    layers(state)
        .iter()
        .any(|&(o, l)| o == owner && l == NO_LAYER)
}

/// Sichtbare gewählte Körper von `def` (Index in `state.bodies`, aufsteigend): die Verdecker
/// ihrer Karten. Ausgeblendete, gelöschte und zurückgerollte Körper fehlen.
fn occluders(state: &AppState, def: &AccessibilityDef) -> Vec<usize> {
    let mut out: Vec<usize> = def
        .bodies
        .iter()
        .filter_map(|&key| crate::mass_cache::body_index(state, key))
        .filter(|&i| !state.is_body_hidden(i))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// Seiten als Zahl für den Schlüssel.
fn sides_code(sides: AccessSides) -> u8 {
    match sides {
        AccessSides::One => 0,
        AccessSides::Flipped => 1,
        AccessSides::Both => 2,
    }
}

/// Schlüssel des Baus: Geometriestand der Analyse und je Analyse mit Ebene (in der Reihenfolge
/// der Ebenen) Besitzer, Richtung, Seiten, Ebenen und sichtbare Körper. Die Kamera zählt nicht.
type MapsKey = (u64, Vec<(Owner, [u64; 3], u8, [i32; 2], Vec<usize>)>);

/// Zuletzt gebaute Karten mit ihrem Schlüssel (neben dem Merker der Abstimmung,
/// [`crate::zebra::ZebraMemo`]).
#[derive(Debug, Default)]
pub struct AccessMemo {
    last: RefCell<Option<(MapsKey, Arc<AccessMaps>)>>,
}

/// Die Tiefenkarten dieses Bildes (`None` ohne Zugänglichkeitsanalyse mit Ebene). Neu gebaut nur
/// bei geändertem Schlüssel ([`MapsKey`]), sonst dieselben Karten.
pub fn access_maps(state: &AppState) -> Option<Arc<AccessMaps>> {
    let drawn = drawn(state);
    let order: Vec<(Owner, AccessSides)> = drawn.iter().map(|d| (d.owner, d.def.sides)).collect();
    let with_layer: Vec<(&Drawn<'_>, [i32; 2], Vec<usize>)> = drawn
        .iter()
        .zip(allocate_layers(&order))
        .filter(|(_, (_, l))| *l != NO_LAYER)
        .map(|(d, (_, l))| (d, l, occluders(state, d.def)))
        .collect();
    if with_layer.is_empty() {
        return None;
    }
    // Der Stand der Körperliste statt der Analysegeometrie: Zebra-Auge, Krümmungskörper oder
    // andere Analysen ändern die Karten nicht (sichtbare Körper stehen in `bodies`).
    let key: MapsKey = (
        state.bodies_revision,
        with_layer
            .iter()
            .map(|(d, l, bodies)| {
                (
                    d.owner,
                    d.direction.to_array().map(f64::to_bits),
                    sides_code(d.def.sides),
                    *l,
                    bodies.clone(),
                )
            })
            .collect(),
    );
    let mut last = state.zebra_memo.access.last.borrow_mut();
    if let Some((k, maps)) = last.as_ref()
        && *k == key
    {
        return Some(maps.clone());
    }
    let mut layers = Vec::new();
    for (d, l, bodies) in &with_layer {
        // „Richtung 2“: Ebene A sieht aus −d; „Beide“: A aus +d, B aus −d.
        let first = if d.def.sides == AccessSides::Flipped {
            -d.direction
        } else {
            d.direction
        };
        debug_assert_eq!(l[0] as usize, layers.len(), "layers are allocated in order");
        let a = layer_input(state, first, bodies);
        if l[1] >= 0 {
            // „Beide“: dasselbe Netz für beide Ebenen (einmal gebaut, einmal hochgeladen).
            let b = AccessLayerInput {
                direction: (-d.direction).as_vec3(),
                ..a.clone()
            };
            layers.push(a);
            debug_assert_eq!(l[1] as usize, layers.len());
            layers.push(b);
        } else {
            layers.push(a);
        }
    }
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    let maps = Arc::new(AccessMaps {
        key: h.finish(),
        layers,
    });
    *last = Some((key, maps.clone()));
    Some(maps)
}

/// Eine Ebene: Richtung und die Dreiecke der Anzeigenetze von `bodies` (Weltkoordinaten wie in
/// `build_analysis`).
fn layer_input(state: &AppState, direction: DVec3, bodies: &[usize]) -> AccessLayerInput {
    let mut positions = Vec::new();
    let mut indices = Vec::new();
    for &i in bodies {
        let mesh = &state.bodies[i].mesh;
        let base = positions.len() as u32;
        positions.extend(mesh.positions.iter().map(|p| p.as_vec3().to_array()));
        indices.extend(mesh.indices.iter().map(|&j| j + base));
    }
    AccessLayerInput {
        direction: direction.as_vec3(),
        positions: Arc::new(positions),
        indices: Arc::new(indices),
    }
}
