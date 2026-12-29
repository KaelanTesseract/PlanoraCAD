//! Nachbarschaft einer Kante (Spec §3.1, §4.1): angrenzende Flächen und ihre Lage in deren
//! Schleifen, Kantenwinkel, konvex/konkav, Kanten und Flächen an einer Ecke.

use super::error::BlendError;
use crate::ids::Id;
use crate::topology::{Edge, Face, Solid, Vertex};
use planora_i18n::tr;
use planora_math::DVec3;
use std::f64::consts::PI;

/// Ist `|nA × nB|` kleiner als der Sinus dieses Winkels (2°), gehen die Nachbarflächen fast
/// tangential ineinander über (Kantenwinkel nahe 180°) oder bilden eine Schneide (nahe 0°).
/// Die Kugel hätte dort keine sichere Lage (Spec §3.4).
pub const NEAR_TANGENT_ANGLE: f64 = 2.0 * PI / 180.0;

/// Mindestlänge der normierten Tangente (sonst null oder NaN; das gilt als fast tangential).
const MIN_TANGENT_LEN: f64 = 0.5;

/// Stellen (Bruchteile des Kantenbereichs), an denen Kantenwinkel und Konvexität geprüft werden;
/// die mittlere liefert den gemeldeten Winkel.
const ANGLE_PROBES: [f64; 3] = [0.25, 0.5, 0.75];

/// Verwendung einer Kante in einer Schleife einer Fläche.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeUse {
    pub face: Id<Face>,
    /// 0 = äußere Schleife, `k + 1` = Loch `k`.
    pub loop_index: usize,
    /// Stelle der Halbkante in der Schleife.
    pub position: usize,
    /// Läuft die Halbkante in Kantenrichtung (`start → end`)?
    pub forward: bool,
}

/// Die beiden Seiten einer Kante: Fläche 1 (`a`) und Fläche 2 (`b`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EdgeSides {
    pub a: EdgeUse,
    pub b: EdgeUse,
}

/// Kantenwinkel an der Kantenmitte.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeAngle {
    /// Konvex: Das Material bildet an der Kante einen Winkel unter 180° (Rundung trägt ab).
    pub convex: bool,
    /// Innenwinkel des Materials (Bogenmaß; unter π konvex, über π konkav).
    pub interior: f64,
}

/// Alle Verwendungen der Kante, nach Fläche, Schleife und Stelle geordnet.
pub fn edge_uses(solid: &Solid, edge: Id<Edge>) -> Vec<EdgeUse> {
    let mut out = Vec::new();
    if !solid.edges.contains(edge) {
        return out;
    }
    for (fid, f) in solid.faces.iter() {
        for (li, lp) in std::iter::once(&f.outer).chain(f.inner.iter()).enumerate() {
            for (position, he) in lp.half_edges.iter().enumerate() {
                if he.edge == edge {
                    out.push(EdgeUse {
                        face: fid,
                        loop_index: li,
                        position,
                        forward: he.forward,
                    });
                }
            }
        }
    }
    out
}

/// Die beiden Seiten der Kante. `first_face` legt Fläche 1 fest (sonst die erste Verwendung).
/// Fehler: Kante nicht im Körper oder an keinem Flächenpaar, Klemmkante (mehr als zwei
/// Verwendungen), Naht (beide Seiten dieselbe Fläche) oder `first_face` grenzt nicht an die Kante.
pub fn edge_sides(
    solid: &Solid,
    edge: Id<Edge>,
    first_face: Option<Id<Face>>,
) -> Result<EdgeSides, BlendError> {
    if solid.edges.get(edge).is_none() {
        return Err(BlendError::EdgeNotFound);
    }
    let uses = edge_uses(solid, edge);
    // Klemmkante (Schlitzkanten eingeschlossen): Wie in Fusion lässt sie sich nicht verrunden;
    // eine Rundung bräuchte genau ein Flächenpaar.
    if uses.len() > 2 {
        return Err(BlendError::NotBlendable(tr!(
            "kernel-blend-edge-used-times"
        )));
    }
    // Eine Verwendung: Punktkante einer Eckenschleife (kein Flächenrand zum Verrunden). Offene
    // Kanten unvollständiger Körper erreichen diese Stelle nicht: `blend` prüft den Körper vorher.
    if uses.len() < 2 {
        return Err(BlendError::EdgeNotFound);
    }
    if uses[0].face == uses[1].face {
        return Err(BlendError::SeamEdge);
    }
    let (a, b) = match first_face {
        Some(f) if uses[1].face == f => (uses[1], uses[0]),
        Some(f) if uses[0].face != f => {
            return Err(BlendError::InvalidInput(tr!(
                "kernel-blend-first-face-not-adjacent"
            )));
        }
        _ => (uses[0], uses[1]),
    };
    Ok(EdgeSides { a, b })
}

/// Außennormale der Fläche an einem Punkt auf ihr.
pub fn outward_normal(face: &Face, p: DVec3) -> DVec3 {
    let (u, v) = face.surface.project(p);
    let n = face.surface.normal(u, v);
    if face.same_sense { n } else { -n }
}

/// Einheitstangente der Kante in Kantenrichtung (`start → end`) beim Kurvenparameter `t`.
fn edge_tangent(e: &Edge, t: f64) -> DVec3 {
    (e.curve.tangent(t) * (e.t1 - e.t0).signum()).normalize_or_zero()
}

/// Kantenwinkel und konvex/konkav, geprüft an drei Stellen. Konvex heißt
/// `(nA × nB) · T_A > 0` mit `T_A` = Laufrichtung der Halbkante in Fläche A (Schleifen laufen
/// gegen den Uhrzeigersinn um die Außennormale). Fast tangentiale Flächen oder eine Schneide
/// ergeben `NearlyTangent`, ein Wechsel zwischen konvex und konkav `Unsupported`.
/// `sides` muss von `edge_sides` für dieselbe Kante stammen (sonst Panik bei fremden Ids).
pub fn edge_angle(
    solid: &Solid,
    edge: Id<Edge>,
    sides: &EdgeSides,
) -> Result<EdgeAngle, BlendError> {
    let e = &solid.edges[edge];
    let (fa, fb) = (&solid.faces[sides.a.face], &solid.faces[sides.b.face]);
    let mut first: Option<bool> = None;
    let mut middle: Option<EdgeAngle> = None;
    for f in ANGLE_PROBES {
        let t = e.t0 + (e.t1 - e.t0) * f;
        let p = e.curve.point(t);
        let tangent = edge_tangent(e, t);
        let ta = if sides.a.forward { tangent } else { -tangent };
        let (na, nb) = (outward_normal(fa, p), outward_normal(fb, p));
        let cross = na.cross(nb);
        let phi = na.dot(nb).clamp(-1.0, 1.0).acos();
        let convex = cross.dot(ta) > 0.0;
        let interior = if convex { PI - phi } else { PI + phi };
        // NaN (Tangente null, Normale null) zählt wie „fast tangential“.
        let sharp = cross.length() >= NEAR_TANGENT_ANGLE.sin() && ta.length() > MIN_TANGENT_LEN;
        if !sharp {
            return Err(BlendError::NearlyTangent {
                angle_deg: interior.to_degrees(),
            });
        }
        match first {
            None => first = Some(convex),
            Some(c) if c != convex => {
                return Err(BlendError::Unsupported(tr!(
                    "kernel-blend-edge-convex-concave"
                )));
            }
            Some(_) => {}
        }
        if f == 0.5 {
            middle = Some(EdgeAngle { convex, interior });
        }
    }
    middle.ok_or(BlendError::SpineLost)
}

/// Richtungen von der Kante in Fläche A bzw. B hinein (senkrecht zur Kante, in der Tangentialebene
/// der Fläche) beim Kurvenparameter `t`. `sides` muss von `edge_sides` für dieselbe Kante stammen.
/// Das Innere einer Fläche liegt links ihrer Schleife,
/// also in Richtung `n × T`; Fläche B durchläuft die Kante entgegengesetzt.
pub fn inward_directions(
    solid: &Solid,
    edge: Id<Edge>,
    sides: &EdgeSides,
    t: f64,
) -> (DVec3, DVec3) {
    inward_at(solid, &solid.edges[edge], sides, t)
}

/// Wie [`inward_directions`] für eine Kante, die so nicht im Körper stehen muss (ganzer
/// Kantenzug, `chain::Rail::as_edge`); `sides` gilt für ihre Richtung.
pub(super) fn inward_at(solid: &Solid, e: &Edge, sides: &EdgeSides, t: f64) -> (DVec3, DVec3) {
    let p = e.curve.point(t);
    let tangent = edge_tangent(e, t);
    let ta = if sides.a.forward { tangent } else { -tangent };
    let na = outward_normal(&solid.faces[sides.a.face], p);
    let nb = outward_normal(&solid.faces[sides.b.face], p);
    (
        na.cross(ta).normalize_or_zero(),
        nb.cross(-ta).normalize_or_zero(),
    )
}

/// Kanten mit `v` als Anfang oder Ende (aufsteigend nach Id).
pub fn vertex_edges(solid: &Solid, v: Id<Vertex>) -> Vec<Id<Edge>> {
    solid
        .edges
        .iter()
        .filter(|(_, e)| e.start == v || e.end == v)
        .map(|(id, _)| id)
        .collect()
}

/// Flächen, deren Schleifen durch `v` laufen (aufsteigend, ohne Doppelte).
pub fn vertex_faces(solid: &Solid, v: Id<Vertex>) -> Vec<Id<Face>> {
    solid
        .faces
        .iter()
        .filter(|(_, f)| {
            std::iter::once(&f.outer)
                .chain(f.inner.iter())
                .flat_map(|lp| lp.half_edges.iter())
                .any(|he| solid.half_edge_start(*he) == v)
        })
        .map(|(id, _)| id)
        .collect()
}

/// Name einer Fläche für Meldungen: Rolle der Marke, sonst „Fläche n“.
pub fn face_name(solid: &Solid, face: Id<Face>) -> String {
    solid
        .faces
        .get(face)
        .and_then(|f| f.tag.as_ref())
        .map(|t| t.role.clone())
        .unwrap_or_else(|| tr!("kernel-face-n", n = face.index() + 1))
}

/// Trennzeichen vor dem Zusatz einer kopierten Fläche ([`copy_role`]).
pub const COPY_ROLE_MARK: char = '\u{29C9}';

/// Rolle einer Fläche an der Kopie eines Körpers: `<alte Rolle>⧉<Platz>.<alte Herkunft>`. Der
/// Zusatz steht hinten, weil andere den Anfang der Rolle lesen („Rundung …“, „korpus/…“). So
/// bleiben die Flächen aller Kopien eines Schritts (gemeinsame Herkunft) eindeutig.
pub fn copy_role(role: &str, slot: usize, origin: u64) -> String {
    format!("{role}{COPY_ROLE_MARK}{slot}.{origin}")
}

/// Rolle und Herkunft der Fläche, von der `role` kopiert wurde (Umkehrung von [`copy_role`], nur
/// die letzte Kopie); `None` ohne gültigen Zusatz.
pub fn copied_from(role: &str) -> Option<(&str, u64)> {
    copy_slot(role).map(|(_, rest, origin)| (rest, origin))
}

/// Wie [`copied_from`], davor die Nummer der Kopie.
pub fn copy_slot(role: &str) -> Option<(usize, &str, u64)> {
    let (rest, mark) = role.rsplit_once(COPY_ROLE_MARK)?;
    let (slot, origin) = mark.split_once('.')?;
    Some((slot.parse().ok()?, rest, origin.parse().ok()?))
}

/// Rolle ohne die Zusätze aller Kopien.
pub fn base_role(mut role: &str) -> &str {
    while let Some((rest, _)) = copied_from(role) {
        role = rest;
    }
    role
}

/// Stammwort einer Marke mit Nummer: „Wand 3“ wird in der aktuellen Sprache „Wall 3“.
fn numbered_role(role: &str) -> Option<String> {
    let (word, n) = role.rsplit_once(' ')?;
    if n.is_empty() || !n.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(match word {
        "Wand" => tr!("kernel-role-wall", n = n),
        "Fläche" => tr!("kernel-role-face", n = n),
        "Ecke" => tr!("kernel-role-corner", n = n),
        "STEP-Fläche" => tr!("kernel-role-step-face", n = n),
        "Rundung" => tr!("kernel-role-fillet", n = n),
        "Fase" => tr!("kernel-role-chamfer", n = n),
        "Loch" => tr!("kernel-role-hole", n = n),
        "Teilung" => tr!("kernel-role-cut", n = n),
        _ => return None,
    })
}

/// Marke einer Bohrung („Bohrung 3.7 Wand“: Kennung und Zone); `None` für alles andere.
fn bore_role(role: &str) -> Option<String> {
    let (key, zone) = role.strip_prefix("Bohrung ")?.split_once(' ')?;
    if key.is_empty() || !key.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let zone = match zone {
        "Wand" => tr!("kernel-role-bore-wall"),
        "Senkung" => tr!("kernel-role-bore-sink"),
        "Senkboden" => tr!("kernel-role-bore-sink-floor"),
        "Verjüngung" => tr!("kernel-role-bore-taper"),
        "Spitze" => tr!("kernel-role-bore-tip"),
        "Boden" => tr!("kernel-role-bore-floor"),
        "Deckel" => tr!("kernel-role-bore-top"),
        _ => return None,
    };
    Some(tr!("kernel-role-bore", key = key, zone = zone))
}

/// Anzeigename einer Flächenmarke (`FaceTag.role`) in der aktuellen Sprache. Die Marke selbst
/// ist ein gespeicherter Bezeichner und bleibt deutsch („Deckel“, „Boden“, „Anfang“, „Ende“
/// (Stirnflächen einer Teildrehung), „Wand n“, „Fläche n“, „Ecke n“, „STEP-Fläche n“,
/// „Rundung n“, „Fase n“, „Loch k, Wand n“, „Bohrung k Wand“); nur wo sie angezeigt
/// wird, geht sie durch diese Funktion. Der Zusatz einer Kopie ([`copy_role`]) fällt weg; unbekannte
/// Marken bleiben sonst unverändert.
pub fn role_label(role: &str) -> String {
    let role = base_role(role);
    match role {
        "Deckel" => return tr!("kernel-role-top"),
        "Teilung" => return tr!("kernel-role-cut-bare"),
        "Boden" => return tr!("kernel-role-bottom"),
        "Anfang" => return tr!("kernel-role-start"),
        "Ende" => return tr!("kernel-role-end"),
        "Ecke" => return tr!("kernel-role-corner-bare"),
        _ => {}
    }
    if let Some(label) = numbered_role(role) {
        return label;
    }
    if let Some(label) = bore_role(role).or_else(|| shell_role(role)) {
        return label;
    }
    // Verbund-Marke „korpus/Deckel“ oder „magnete#3/Wand 1“: Schlüssel und Rest einzeln.
    if let Some((key, rest)) = role.split_once('/')
        && !key.is_empty()
        && !rest.is_empty()
    {
        let rest = role_label(rest);
        return match key.rsplit_once('#') {
            Some((name, n))
                if !name.is_empty() && !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) =>
            {
                tr!("kernel-role-compound-n", key = name, n = n, rest = rest)
            }
            _ => tr!("kernel-role-compound", key = key, rest = rest),
        };
    }
    // „Loch 2, Wand 1“: Vorsatz und Rest einzeln.
    if let Some((head, rest)) = role.split_once(", ")
        && head.starts_with("Loch ")
        && let Some(h) = numbered_role(head)
    {
        return format!("{h}, {}", role_label(rest));
    }
    role.to_string()
}

/// Kennungen der Schale (`face_ops`): „innen/3/Wand 1“ (Vorsilbe, Herkunft, Rolle der
/// Quellfläche) und „kante/0/Boden|0/Wand 4“ mit mehreren Quellen. `None` für alles andere,
/// auch für eine Verbund-Marke, deren Schlüssel zufällig so heißt (ihr fehlt die Nummer).
fn shell_role(role: &str) -> Option<String> {
    let (prefix, sources) = role.split_once('/')?;
    let source = |s: &str| {
        let (origin, rest) = s.split_once('/')?;
        let number = !origin.is_empty() && origin.chars().all(|c| c.is_ascii_digit());
        number.then(|| role_label(rest))
    };
    let all = || {
        let names: Option<Vec<String>> = sources.split('|').map(source).collect();
        names.map(|n| n.join(" / "))
    };
    Some(match prefix {
        "innen" => tr!("kernel-role-inside", rest = source(sources)?),
        "aussen" => tr!("kernel-role-outside", rest = source(sources)?),
        "rand" => tr!("kernel-role-rim", rest = source(sources)?),
        "kante" => tr!("kernel-role-edge-of", rest = all()?),
        "ecke" => tr!("kernel-role-corner-of", rest = all()?),
        _ => return None,
    })
}
