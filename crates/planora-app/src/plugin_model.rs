//! „Modell lesen“ für Plug-ins (Plug-ins Etappe 2, Task 9): `model.sketches`, `model.profiles`
//! und `on-model`.
//!
//! **Was ein Plug-in sieht.** Die Skizzen-Features des aktiven Tabs in der Reihenfolge der
//! Zeitleiste: Kennung (die `FeatureId`), Name und Lage der Skizzenebene (Ursprung, x-Richtung,
//! Normale in mm). Auch unterdrückte oder fehlgeschlagene Skizzen stehen in der Liste (mit der
//! Ebene ihres Entwurfs); ihr `profiles()` antwortet dann mit einem Fehlertext. Die Profile kommen
//! aus `profiles()` der gebauten Skizze, in derselben Reihenfolge wie bei „Im Modell wählen“
//! ([`crate::state::ModelPick::profiles_of`]): Ein gewählter Index passt also zu
//! `model.profiles`. Koordinaten in der Skizzenebene (mm). Linien und Kreisbögen sind exakt;
//! ein ungeteilter Kreis ist ein Bogen 0°–360°, sonst liegen Start- und Endwinkel in [0°, 360°)
//! und `ccw` gibt die Richtung an. Splines, Ellipsen und Kegelschnitte werden zur Polylinie mit
//! höchstens [`CHORD_TOL`] (0,01 mm) Sehnenabweichung (Anfangs- und Endpunkt eingeschlossen).
//! Die äußere Schleife läuft gegen den Uhrzeigersinn, Löcher im Uhrzeigersinn. 3D-Skizzen
//! (Skizzen 10) stehen in der Liste; ihre Profile sind wie in Fusion nur die ebenen in der
//! Skizzenebene (3D-Kurven gehören zu keinem Profil).
//!
//! **Zwischenspeicher.** [`ModelCache`] liegt im gemeinsamen Stand mit den Diensten
//! ([`crate::plugin_document`]) und wird bei jedem Bereitlegen des Tabs abgeglichen: billig über
//! den Stand der gebauten Skizze ([`Sketch::revision`]), Ebene und Name. Nur eine geänderte Skizze
//! wird kopiert; Profile werden erst bei Bedarf umgerechnet und danach behalten. Läuft kein
//! Plug-in, das `model-read` verlangt, bleibt der Speicher leer.
//!
//! **Änderungen.** [`watch`] läuft einmal je Bild ([`crate::plugins::show`]): je Skizze ein Hash
//! über Profile, Ebene und Name; Unterschiede zum zuletzt gemeldeten Stand gehen als eine
//! Liste an alle laufenden Plug-ins, die das Modell jetzt lesen dürfen (auch „Nur diesmal“).
//! Neue und gelöschte Skizzen zählen mit. Ein Tab-Wechsel legt nur den neuen Stand als Grundlage
//! fest (die Plug-ins bekommen `on-document(switched)`, kein `on-model`).

use crate::workspace::Workspace;
use planora_feature::{Document, FeatureKind};
use planora_i18n::tr;
use planora_kernel::{ProfileLoop, Segment as KSegment, segment_end};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, DVec3, Frame, TAU};
use planora_plugin_host::PluginHost;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::runtime::{Placement, Profile, Segment, SketchInfo};
use planora_sketch::model::Sketch;
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::Arc;

/// Größte Sehnenabweichung der Polylinien (mm).
pub const CHORD_TOL: f64 = 0.01;

/// Tiefste Halbierung beim Annähern einer Freiformkurve.
const MAX_DEPTH: u32 = 18;
/// Höchstens so viele Punkte je Polylinie (Schutz vor entarteten Kurven).
const MAX_POINTS: usize = 200_000;

/// Was sich je Bild billig vergleichen lässt: Name, Stand der gebauten Skizze, Ebene.
#[derive(Clone, PartialEq)]
struct Key {
    name: String,
    revision: Option<u64>,
    frame: [u64; 9],
}

fn frame_bits(f: &Frame) -> [u64; 9] {
    let v = [f.origin, f.x, f.z];
    let mut out = [0; 9];
    for (i, p) in v.iter().enumerate() {
        out[3 * i] = p.x.to_bits();
        out[3 * i + 1] = p.y.to_bits();
        out[3 * i + 2] = p.z.to_bits();
    }
    out
}

fn tuple(p: DVec3) -> (f64, f64, f64) {
    (p.x, p.y, p.z)
}

/// Eine Skizze im Speicher.
struct Entry {
    key: Key,
    info: SketchInfo,
    /// Die gebaute Skizze (`None`: unterdrückt oder nicht berechnet).
    sketch: Option<Sketch>,
    /// Umgerechnete Profile, erst bei Bedarf.
    profiles: Option<Arc<Vec<Profile>>>,
    /// Hash über Profile, Ebene und Name, erst bei Bedarf.
    hash: Option<u64>,
}

impl Entry {
    fn profiles(&mut self) -> Option<Arc<Vec<Profile>>> {
        let sk = self.sketch.as_ref()?;
        Some(Arc::clone(
            self.profiles
                .get_or_insert_with(|| Arc::new(sketch_profiles(sk))),
        ))
    }

    fn hash(&mut self) -> u64 {
        if let Some(h) = self.hash {
            return h;
        }
        let mut h = DefaultHasher::new();
        self.key.name.hash(&mut h);
        self.key.frame.hash(&mut h);
        match self.profiles() {
            None => 0u8.hash(&mut h),
            Some(p) => {
                1u8.hash(&mut h);
                hash_profiles(&p, &mut h);
            }
        }
        let h = h.finish();
        self.hash = Some(h);
        h
    }
}

/// Die Skizzen des aktiven Tabs für die Dienste, dazu der zuletzt gemeldete Stand.
#[derive(Default)]
pub(crate) struct ModelCache {
    tab: Option<u64>,
    entries: Vec<Entry>,
    /// Tab des zuletzt gemeldeten Stands und dessen Hash je Skizze ([`watch`]).
    watched: Option<u64>,
    reported: BTreeMap<u64, u64>,
}

impl ModelCache {
    /// Gleicht den Speicher mit dem Dokument des Tabs `tab` ab (nur geänderte Skizzen werden
    /// kopiert, nichts wird umgerechnet).
    pub(crate) fn refresh(&mut self, tab: u64, doc: &Document) {
        if self.tab != Some(tab) {
            self.entries.clear();
            self.tab = Some(tab);
        }
        let mut old: HashMap<u64, Entry> = self.entries.drain(..).map(|e| (e.info.id, e)).collect();
        for f in doc.features() {
            let FeatureKind::Sketch(sf) = &f.kind else {
                continue;
            };
            let built = doc.sketch_of(f.id);
            let frame = *built.map_or(sf.sketch.frame(), |s| s.frame());
            let revision = built.map(Sketch::revision);
            let bits = frame_bits(&frame);
            if let Some(e) = old.remove(&f.id.0)
                && e.key.revision == revision
                && e.key.frame == bits
                && e.key.name == f.name
            {
                self.entries.push(e);
                continue;
            }
            self.entries.push(Entry {
                key: Key {
                    name: f.name.clone(),
                    revision,
                    frame: bits,
                },
                info: SketchInfo {
                    id: f.id.0,
                    name: f.name.clone(),
                    plane: Placement {
                        origin: tuple(frame.origin),
                        x_dir: tuple(frame.x),
                        normal: tuple(frame.z),
                    },
                },
                sketch: built.cloned(),
                profiles: None,
                hash: None,
            });
        }
    }

    /// Leert den Speicher (kein Plug-in liest das Modell).
    pub(crate) fn clear(&mut self) {
        *self = ModelCache::default();
    }

    /// `model.sketches`.
    pub(crate) fn sketches(&self) -> Result<Vec<SketchInfo>, String> {
        if self.tab.is_none() {
            return Err(tr!("plugin-doc-none"));
        }
        Ok(self.entries.iter().map(|e| e.info.clone()).collect())
    }

    /// `model.profiles`.
    pub(crate) fn profiles(&mut self, sketch: u64) -> Result<Vec<Profile>, String> {
        let Some(e) = self.entries.iter_mut().find(|e| e.info.id == sketch) else {
            return Err(tr!("plugin-model-no-sketch", id = sketch.to_string()));
        };
        match e.profiles() {
            Some(p) => Ok(p.as_ref().clone()),
            None => Err(tr!("plugin-model-not-built", name = e.info.name.clone())),
        }
    }

    /// Die seit dem letzten Aufruf geänderten Skizzen (neu, geändert, gelöscht). Im ersten
    /// Aufruf und nach einem Tab-Wechsel nur die Grundlage, keine Änderung.
    fn changes(&mut self) -> Vec<u64> {
        let now: BTreeMap<u64, u64> = self
            .entries
            .iter_mut()
            .map(|e| (e.info.id, e.hash()))
            .collect();
        let same_tab = self.watched.is_some() && self.watched == self.tab;
        let old = std::mem::replace(&mut self.reported, now);
        self.watched = self.tab;
        if !same_tab {
            return Vec::new();
        }
        let mut changed: Vec<u64> = self
            .reported
            .iter()
            .filter(|(id, h)| old.get(id) != Some(h))
            .map(|(id, _)| *id)
            .collect();
        changed.extend(old.keys().filter(|id| !self.reported.contains_key(id)));
        changed.sort_unstable();
        changed
    }
}

/// Kann gerade ein Plug-in das Modell lesen wollen (läuft und nennt `model-read`)? Nur dann
/// pflegt das Programm den Speicher.
pub(crate) fn wanted(host: &PluginHost) -> bool {
    host.entries().iter().any(|e| {
        e.state == planora_plugin_host::EntryState::Running
            && e.active
                .and_then(|a| e.found.get(a))
                .is_some_and(|f| f.manifest.rights.contains(&Right::ModelRead))
    })
}

/// Einmal je Bild nach dem Bereitlegen des aktiven Tabs: geänderte Skizzen an die Plug-ins
/// melden, die das Modell jetzt lesen dürfen (`on-model`, höchstens einmal je Bild).
pub fn watch(ws: &mut Workspace) {
    let host = &ws.plugins.host;
    let readers: Vec<String> = host
        .entries()
        .iter()
        .filter(|e| host.allowed_now(&e.id, Right::ModelRead))
        .map(|e| e.id.clone())
        .collect();
    let changed = crate::plugin_document::with_model(&ws.plugins.document, |model| {
        if readers.is_empty() {
            // Niemand liest: beim nächsten Leser beginnt die Grundlage neu.
            model.watched = None;
            model.reported.clear();
            Vec::new()
        } else {
            model.changes()
        }
    });
    if changed.is_empty() {
        return;
    }
    for id in readers {
        ws.plugins.host.model_changed(&id, changed.clone());
    }
}

/// Die Profile einer gebauten Skizze für Plug-ins (Reihenfolge wie [`Sketch::profiles`]).
fn sketch_profiles(sk: &Sketch) -> Vec<Profile> {
    sk.profiles()
        .profiles
        .iter()
        .map(|p| Profile {
            outer: convert_loop(&p.outer, true),
            holes: p.holes.iter().map(|h| convert_loop(h, false)).collect(),
        })
        .collect()
}

/// Winkel in Grad nach [0°, 360°).
fn norm_deg(a: f64) -> f64 {
    let a = a.rem_euclid(360.0);
    if a >= 360.0 - 1e-12 { 0.0 } else { a }
}

/// Eine Schleife als Segmente der Schnittstelle, gegen (`ccw`) oder mit dem Uhrzeigersinn.
fn convert_loop(l: &ProfileLoop, ccw: bool) -> Vec<Segment> {
    let mut out = Vec::with_capacity(l.segments.len());
    let mut from = l.start;
    for s in &l.segments {
        match s {
            KSegment::Line { to } => out.push(Segment::Line((from.x, from.y, to.x, to.y))),
            KSegment::Arc { center, sweep } => {
                let r = from.distance(*center);
                let d = from - *center;
                let (a0, a1) = if sweep.abs() >= TAU - 1e-9 {
                    (0.0, 360.0)
                } else {
                    let a0 = d.y.atan2(d.x).to_degrees();
                    (norm_deg(a0), norm_deg(a0 + sweep.to_degrees()))
                };
                out.push(Segment::Arc((center.x, center.y, r, a0, a1, *sweep > 0.0)));
            }
            KSegment::Nurbs { curve } => out.push(Segment::Polyline(flatten(curve, CHORD_TOL))),
        }
        from = segment_end(from, s);
    }
    if (l.signed_area() > 0.0) != ccw {
        reverse(&mut out);
    }
    out
}

/// Kehrt die Laufrichtung einer Schleife um.
fn reverse(segs: &mut [Segment]) {
    segs.reverse();
    for s in segs {
        match s {
            Segment::Line((x1, y1, x2, y2)) => {
                std::mem::swap(x1, x2);
                std::mem::swap(y1, y2);
            }
            Segment::Arc((_, _, _, a0, a1, ccw)) => {
                // Ein Vollkreis bleibt 0°–360°, nur die Richtung kehrt sich um.
                if (*a1 - *a0 - 360.0).abs() > 1e-9 {
                    std::mem::swap(a0, a1);
                }
                *ccw = !*ccw;
            }
            Segment::Polyline(p) => p.reverse(),
        }
    }
}

/// Abstand von `q` zur Strecke `a`–`b`.
fn dist_to_segment(q: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let len2 = d.length_squared();
    if len2 <= 0.0 {
        return q.distance(a);
    }
    let t = ((q - a).dot(d) / len2).clamp(0.0, 1.0);
    q.distance(a + d * t)
}

/// Polylinie durch eine ebene Freiformkurve mit höchstens `tol` Sehnenabweichung: gleichmäßiger
/// Anfang (vier Stücke je Kontrollpunkt, mindestens 16), dann je Stück halbieren, bis die
/// Punkte bei ¼, ½ und ¾ nah genug an der Sehne liegen.
fn flatten(curve: &NurbsCurve, tol: f64) -> Vec<(f64, f64)> {
    let at = |u: f64| {
        let p = curve.point(u);
        DVec2::new(p.x, p.y)
    };
    let (a, b) = curve.domain();
    let n = (curve.control_points().len() * 4).max(16);
    let mut out = vec![at(a)];
    for k in 0..n {
        let u0 = a + (b - a) * k as f64 / n as f64;
        let u1 = a + (b - a) * (k + 1) as f64 / n as f64;
        refine(&at, u0, u1, at(u0), at(u1), tol, 0, &mut out);
    }
    out.into_iter().map(|p| (p.x, p.y)).collect()
}

#[allow(clippy::too_many_arguments)]
fn refine(
    at: &impl Fn(f64) -> DVec2,
    u0: f64,
    u1: f64,
    p0: DVec2,
    p1: DVec2,
    tol: f64,
    depth: u32,
    out: &mut Vec<DVec2>,
) {
    let flat = depth >= MAX_DEPTH
        || out.len() >= MAX_POINTS
        || [0.25, 0.5, 0.75]
            .iter()
            .all(|t| dist_to_segment(at(u0 + (u1 - u0) * t), p0, p1) <= tol);
    if flat {
        out.push(p1);
        return;
    }
    let um = 0.5 * (u0 + u1);
    let pm = at(um);
    refine(at, u0, um, p0, pm, tol, depth + 1, out);
    refine(at, um, u1, pm, p1, tol, depth + 1, out);
}

fn hash_f(x: f64, h: &mut impl Hasher) {
    x.to_bits().hash(h);
}

fn hash_profiles(p: &[Profile], h: &mut impl Hasher) {
    p.len().hash(h);
    for p in p {
        hash_loop(&p.outer, h);
        p.holes.len().hash(h);
        for l in &p.holes {
            hash_loop(l, h);
        }
    }
}

fn hash_loop(l: &[Segment], h: &mut impl Hasher) {
    l.len().hash(h);
    for s in l {
        match s {
            Segment::Line((a, b, c, d)) => {
                0u8.hash(h);
                for x in [a, b, c, d] {
                    hash_f(*x, h);
                }
            }
            Segment::Arc((a, b, c, d, e, ccw)) => {
                1u8.hash(h);
                for x in [a, b, c, d, e] {
                    hash_f(*x, h);
                }
                ccw.hash(h);
            }
            Segment::Polyline(pts) => {
                2u8.hash(h);
                pts.len().hash(h);
                for (x, y) in pts {
                    hash_f(*x, h);
                    hash_f(*y, h);
                }
            }
        }
    }
}
