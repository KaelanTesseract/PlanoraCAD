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
//! ([`crate::plugin_document`]) und wird bei jedem Bereitlegen des Tabs abgeglichen. Hat sich
//! das Dokument nicht geändert (Änderungszähler der Körper, Feature-Liste), ist er sofort fertig;
//! sonst billig je Skizze über den Stand der gebauten Skizze ([`Sketch::revision`]), Ebene und
//! Name. Nur eine geänderte Skizze wird kopiert; Profile werden erst bei Bedarf umgerechnet und
//! danach behalten. Läuft kein Plug-in, das `model-read` verlangt (und nicht abgelehnt hat),
//! bleibt der Speicher leer. Eine Antwort von `model.profiles` hat höchstens
//! [`MAX_PROFILE_POINTS`] Punkte und etwa [`MAX_PROFILE_BYTES`] Bytes, sonst kommt ein Fehlertext.
//!
//! **Änderungen.** [`watch`] läuft einmal je Bild ([`crate::plugins::show`]). Grundlage (erster
//! Leser, Tab-Wechsel) sind nur Stand, Ebene und Name je Skizze, ohne Umrechnen. Danach zählt ein
//! anderer Name oder eine andere Ebene sofort als Änderung; bei neuem Stand wird nur diese Skizze
//! umgerechnet und der Hash ihrer Profile mit dem bekannten verglichen (ohne bekannten zählt
//! der neue Stand als Änderung). Die Liste geht an alle laufenden Plug-ins, die das Modell jetzt
//! lesen dürfen (auch „Nur diesmal“). Neue und gelöschte Skizzen zählen mit. Ein Tab-Wechsel
//! meldet kein `on-model` (die Plug-ins bekommen `on-document(switched)`).

use crate::interference_job::{overlap_threshold, overlap_volume};
use crate::workspace::Workspace;
use planora_feature::plugin_codes::UNKNOWN_BODY;
use planora_feature::{BodyExtent, Document, FeatureId, FeatureKind, extent_of};
use planora_i18n::tr;
use planora_kernel::{ProfileLoop, Segment as KSegment, Solid, segment_end};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DVec2, DVec3, Frame, TAU};
use planora_measure::{Element, MeasureError};
use planora_mesh::Mesh;
use planora_plugin_host::PluginHost;
use planora_plugin_host::manifest::Right;
use planora_plugin_host::rights::Grant;
use planora_plugin_host::runtime::{BodyInfo, Placement, Profile, Segment, SketchInfo};
use planora_sketch::model::Sketch;
use planora_sketch::{parse_profile_key, profile_key};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Größte Sehnenabweichung der Polylinien (mm).
pub const CHORD_TOL: f64 = 0.01;

/// Tiefste Halbierung beim Annähern einer Freiformkurve.
const MAX_DEPTH: u32 = 18;
/// Höchstens so viele Punkte je Polylinie (Schutz vor entarteten Kurven).
const MAX_POINTS: usize = 200_000;
/// Höchstens so viele Punkte je Antwort von `model.profiles`; die Grenze gehört `planora-feature`
/// (eine Quelle für App, Projekt und Host).
pub use planora_feature::plugin_bodies::MAX_PROFILE_POINTS;
/// Höchstens so viele Bytes je Antwort von `model.profiles` (geschätzt).
pub const MAX_PROFILE_BYTES: usize = 64 * 1024 * 1024;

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
    /// Hash über die Profile, erst bei Bedarf.
    hash: Option<u64>,
}

impl Entry {
    /// Die Profile der Skizze, beim ersten Bedarf umgerechnet (`runs` zählt das Umrechnen).
    /// `Ok(None)`: keine gebaute Skizze; `Err(Cancelled)`: `cancel` hat das Umrechnen abgebrochen
    /// (dann bleibt nichts gemerkt).
    fn profiles_with(
        &mut self,
        runs: &mut u64,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Option<Arc<Vec<Profile>>>, Cancelled> {
        let Some(sk) = self.sketch.as_ref() else {
            return Ok(None);
        };
        if let Some(p) = &self.profiles {
            return Ok(Some(Arc::clone(p)));
        }
        *runs += 1;
        let p = Arc::new(sketch_profiles(sk, cancel).ok_or(Cancelled)?);
        self.profiles = Some(Arc::clone(&p));
        Ok(Some(p))
    }

    /// Wie [`Entry::profiles_with`] ohne Frist (das Melden in [`watch`]).
    fn profiles(&mut self, runs: &mut u64) -> Option<Arc<Vec<Profile>>> {
        self.profiles_with(runs, &|| false).ok().flatten()
    }

    fn hash(&mut self, runs: &mut u64) -> u64 {
        if let Some(h) = self.hash {
            return h;
        }
        let mut h = DefaultHasher::new();
        match self.profiles(runs) {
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

/// Die harte Frist des Aufrufs ist abgelaufen ([`cancelled`]).
struct Cancelled;

/// Der zuletzt gemeldete Stand einer Skizze: Schlüssel und, falls schon berechnet, der Hash
/// ihrer Profile.
struct Reported {
    key: Key,
    hash: Option<u64>,
}

/// Woran [`ModelCache::refresh`] erkennt, dass sich nichts geändert hat: Tab, Änderungszähler
/// der Körper und die Feature-Liste (ein anderes Dokument im selben Tab hat eine andere).
type DocKey = (u64, u64, usize, usize);

/// Stand der sichtbaren Körper je Ersteller (Festlegung 2): je Körper Feature, Index und
/// Ergebnisstand ([`Document::result_version`]).
type BodyStand = BTreeMap<u64, Vec<(u64, usize, u64)>>;

/// Die sichtbaren Körper nach Ersteller-Kennung ([`Document::body_creator`]), mit ihrem
/// Ergebnisstand. Verrechnete Körper stehen nicht mehr unter ihrem eigenen Ersteller; der
/// Zielkörper behält seinen Ersteller und bekommt einen neuen Stand.
fn body_stand(doc: &Document) -> BodyStand {
    let mut out = BodyStand::new();
    let refs = doc
        .visible_bodies()
        .into_iter()
        .map(|v| v.body)
        .chain(doc.visible_meshes().into_iter().map(|v| v.body));
    for r in refs {
        out.entry(doc.body_creator(r).0).or_default().push((
            r.feature.0,
            r.index,
            doc.result_version(r.feature),
        ));
    }
    out
}

/// Die sichtbaren Körper eines Erstellers (Festlegung 2), als Kopien für die Dienste
/// `model.bodies`, `distance` und `interference`. Sie werden nur neu kopiert, wenn sich der
/// Ergebnisstand eines ihrer Körper ändert; Hülle und Volumen erst bei Bedarf.
struct Creator {
    /// Feature, Index und Ergebnisstand je Körper (derselbe Stand wie in [`body_stand`]).
    stand: Vec<(u64, usize, u64)>,
    name: String,
    /// Besitzer eines Plug-in-Körpers; `None` bei Körpern des Nutzers.
    owner: Option<String>,
    solids: Vec<Arc<Solid>>,
    /// Netz-Körper, schon platziert.
    meshes: Vec<Arc<Mesh>>,
    /// `None`: noch nicht gerechnet.
    extent: Option<Option<BodyExtent>>,
}

impl Creator {
    /// Hülle und Volumen ([`extent_of`], dieselbe Rechnung wie `Document::creator_extent`),
    /// beim ersten Bedarf gerechnet und behalten.
    fn extent(&mut self) -> Option<BodyExtent> {
        if self.extent.is_none() {
            let meshes: Vec<Mesh> = self.meshes.iter().map(|m| m.as_ref().clone()).collect();
            self.extent = Some(extent_of(self.solids.iter().map(Arc::as_ref), &meshes));
        }
        self.extent.flatten()
    }
}

/// Ein Körper (alle eines Erstellers) für `distance` und `interference`.
struct Side {
    solids: Vec<Arc<Solid>>,
    meshes: Vec<Arc<Mesh>>,
    extent: BodyExtent,
}

impl Side {
    /// Die Elemente zum Messen.
    fn elements(&self) -> Vec<Element> {
        let solids = self.solids.iter().map(|solid| Element::Body {
            solid: solid.clone(),
        });
        let meshes = self
            .meshes
            .iter()
            .map(|mesh| Element::MeshBody { mesh: mesh.clone() });
        solids.chain(meshes).collect()
    }
}

/// Ist zwischen den Hüllen ein Spalt (auf mindestens einer Achse)? Dann berühren sich die Körper
/// sicher nicht.
fn hulls_apart(a: &BodyExtent, b: &BodyExtent) -> bool {
    let (lo, hi) = (a.min.max(b.min), a.max.min(b.max));
    (hi - lo).min_element() < 0.0
}

/// Relative Zielgenauigkeit des Volumens einer Überschneidung.
const INTERFERENCE_TOL: f64 = 1e-6;

/// Die Skizzen des aktiven Tabs für die Dienste, dazu der zuletzt gemeldete Stand.
pub(crate) struct ModelCache {
    tab: Option<u64>,
    doc: Option<DocKey>,
    entries: Vec<Entry>,
    /// Die sichtbaren Körper des Dokuments, nach Ersteller.
    creators: BTreeMap<u64, Creator>,
    /// Der zuletzt gemeldete Stand der Körper ([`ModelCache::changes`]).
    reported_bodies: BodyStand,
    /// Tab des zuletzt gemeldeten Stands und dieser Stand je Skizze ([`watch`]).
    watched: Option<u64>,
    reported: BTreeMap<u64, Reported>,
    /// Höchstens so viele Punkte je Antwort ([`MAX_PROFILE_POINTS`]; für Prüfungen kleiner).
    point_limit: usize,
    /// Wie oft Profile einer Skizze umgerechnet wurden (für Prüfungen).
    profile_runs: u64,
    /// Stand je Skizze beim letzten [`ModelCache::changes`] und die Skizzen, deren Stand sich
    /// dabei geändert hatte: Ändert sich eine in zwei Bildern nacheinander (Ziehen), wartet das
    /// Messen, bis sie ein Bild lang ruht.
    seen: HashMap<u64, Option<u64>>,
    moving: std::collections::BTreeSet<u64>,
    /// Ein Messen wartet auf ein ruhiges Bild ([`watch`] bittet dann um ein weiteres Bild).
    waiting: bool,
}

impl Default for ModelCache {
    fn default() -> ModelCache {
        ModelCache {
            tab: None,
            doc: None,
            entries: Vec::new(),
            creators: BTreeMap::new(),
            reported_bodies: BodyStand::new(),
            watched: None,
            reported: BTreeMap::new(),
            point_limit: MAX_PROFILE_POINTS,
            profile_runs: 0,
            seen: HashMap::new(),
            moving: std::collections::BTreeSet::new(),
            waiting: false,
        }
    }
}

impl ModelCache {
    /// Gleicht den Speicher mit dem Dokument des Tabs `tab` ab (nur geänderte Skizzen werden
    /// kopiert, nichts wird umgerechnet). Unverändertes Dokument: sofort fertig.
    pub(crate) fn refresh(&mut self, tab: u64, doc: &Document) {
        let key = (
            tab,
            doc.model_edit_count(),
            doc.features().as_ptr() as usize,
            doc.features().len(),
        );
        if self.doc == Some(key) {
            return;
        }
        self.doc = Some(key);
        if self.tab != Some(tab) {
            self.entries.clear();
            self.tab = Some(tab);
        }
        self.refresh_bodies(doc);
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

    /// Gleicht die Körper nach Ersteller ab: nur Ersteller mit neuem Ergebnisstand werden neu
    /// kopiert (Hülle und Volumen dann wieder offen), Namen und Besitzer immer aufgefrischt.
    fn refresh_bodies(&mut self, doc: &Document) {
        let mut old = std::mem::take(&mut self.creators);
        let mut fresh: BTreeMap<u64, Creator> = BTreeMap::new();
        let mut copy: Vec<u64> = Vec::new();
        for (id, stand) in body_stand(doc) {
            let c = match old.remove(&id).filter(|c| c.stand == stand) {
                Some(c) => c,
                None => {
                    copy.push(id);
                    Creator {
                        stand,
                        name: String::new(),
                        owner: None,
                        solids: Vec::new(),
                        meshes: Vec::new(),
                        extent: None,
                    }
                }
            };
            fresh.insert(id, c);
        }
        if !copy.is_empty() {
            for v in doc.visible_bodies() {
                let id = doc.body_creator(v.body).0;
                if copy.contains(&id)
                    && let Some(c) = fresh.get_mut(&id)
                {
                    c.solids.push(Arc::new(v.solid.clone()));
                }
            }
            for v in doc.visible_meshes() {
                let id = doc.body_creator(v.body).0;
                if copy.contains(&id)
                    && let Some(c) = fresh.get_mut(&id)
                {
                    c.meshes.push(Arc::new(v.mesh.placed(&v.transform)));
                }
            }
        }
        for (id, c) in &mut fresh {
            let feature = FeatureId(*id);
            c.name = doc
                .feature(feature)
                .map(|f| f.name.clone())
                .unwrap_or_default();
            c.owner = doc.plugin_body(feature).map(|b| b.owner.clone());
        }
        self.creators = fresh;
    }

    /// Der Stand der Körper nach Ersteller.
    fn body_stand(&self) -> BodyStand {
        self.creators
            .iter()
            .map(|(id, c)| (*id, c.stand.clone()))
            .collect()
    }

    /// Ist ein Dokument bereitgelegt?
    pub(crate) fn has_document(&self) -> bool {
        self.tab.is_some()
    }

    /// Gibt es einen sichtbaren Körper dieses Erstellers?
    pub(crate) fn has_body(&self, id: u64) -> bool {
        self.creators.contains_key(&id)
    }

    /// `model.bodies`: je Ersteller ein Eintrag mit Name, Besitzer (`None`: Nutzer), Hülle und
    /// Volumen (`None` bei Netz-Körpern). `cancel` wird vor jedem Körper gefragt.
    pub(crate) fn bodies(&mut self, cancel: &dyn Fn() -> bool) -> Result<Vec<BodyInfo>, String> {
        let mut out = Vec::new();
        for (id, c) in &mut self.creators {
            if cancel() {
                return Err(cancelled());
            }
            let Some(e) = c.extent() else {
                continue;
            };
            out.push(BodyInfo {
                id: *id,
                name: c.name.clone(),
                owner: c.owner.clone(),
                min: tuple(e.min),
                max: tuple(e.max),
                volume: e.volume,
            });
        }
        Ok(out)
    }

    /// Der Körper `id` (alle seine Körper) mit Hülle, oder `unknown-body`.
    fn side(&mut self, id: u64) -> Result<Side, String> {
        let c = self
            .creators
            .get_mut(&id)
            .ok_or_else(|| UNKNOWN_BODY.to_string())?;
        let extent = c.extent().ok_or_else(|| UNKNOWN_BODY.to_string())?;
        Ok(Side {
            solids: c.solids.clone(),
            meshes: c.meshes.clone(),
            extent,
        })
    }

    /// `model.distance`: der kleinste Abstand zwischen allen Körpern von `a` und `b` (mm). Sind
    /// die Hüllen getrennt, misst `closest` sofort; sonst gilt 0 schon bei einer Überschneidung.
    /// `cancel` fragt die harte Frist des Aufrufs.
    pub(crate) fn distance(
        &mut self,
        a: u64,
        b: u64,
        cancel: &dyn Fn() -> bool,
    ) -> Result<f64, String> {
        self.distance_with(a, b, cancel, &solids_overlap)
    }

    /// [`ModelCache::distance`] mit austauschbarer Überschneidungsrechnung (für Prüfungen).
    fn distance_with(
        &mut self,
        a: u64,
        b: u64,
        cancel: &dyn Fn() -> bool,
        overlap: OverlapFn,
    ) -> Result<f64, String> {
        let (sa, sb) = (self.side(a)?, self.side(b)?);
        if a == b {
            return Ok(0.0);
        }
        let meshes = !sa.meshes.is_empty() || !sb.meshes.is_empty();
        if !hulls_apart(&sa.extent, &sb.extent)
            && !meshes
            && match overlap(&sa.solids, &sb.solids, cancel) {
                Ok(v) => v > 0.0,
                // Abbruch bleibt ein Fehler; sonst ist die Überschneidung unbekannt, und
                // `closest` entscheidet (Berührung gibt dort 0).
                Err(Overlap::Cancelled) => return Err(cancelled()),
                Err(Overlap::Failed(_)) => false,
            }
        {
            return Ok(0.0);
        }
        let mut best = f64::INFINITY;
        for ea in sa.elements() {
            for eb in sb.elements() {
                let c = planora_measure::closest(&ea, &eb, cancel).map_err(measure_error)?;
                best = best.min(c.distance);
            }
        }
        Ok(best)
    }

    /// `model.interference`: das Volumen des gemeinsamen Raums von `a` und `b` (mm³), summiert
    /// über ihre Körper; Netz-Körper haben kein Volumen (Fehler).
    pub(crate) fn interference(
        &mut self,
        a: u64,
        b: u64,
        cancel: &dyn Fn() -> bool,
    ) -> Result<f64, String> {
        let (sa, sb) = (self.side(a)?, self.side(b)?);
        if !sa.meshes.is_empty() || !sb.meshes.is_empty() {
            return Err(unsupported(tr!("plugin-body-mesh-no-volume")));
        }
        if a == b {
            return sa
                .extent
                .volume
                .ok_or_else(|| unsupported(tr!("plugin-body-mesh-no-volume")));
        }
        if hulls_apart(&sa.extent, &sb.extent) {
            return Ok(0.0);
        }
        solids_overlap(&sa.solids, &sb.solids, cancel).map_err(|e| match e {
            Overlap::Cancelled => cancelled(),
            Overlap::Failed(m) => unsupported(m),
        })
    }

    /// Leert den Speicher (kein Plug-in liest das Modell); die Punktgrenze bleibt.
    pub(crate) fn clear(&mut self) {
        if self.tab.is_some() || self.watched.is_some() {
            let (point_limit, profile_runs) = (self.point_limit, self.profile_runs);
            *self = ModelCache {
                point_limit,
                profile_runs,
                ..ModelCache::default()
            };
        }
    }

    /// Für Prüfungen: eine kleinere Punktgrenze für `model.profiles`.
    pub(crate) fn set_point_limit(&mut self, n: usize) {
        self.point_limit = n;
    }

    /// `model.sketches`. `cancel` fragt die harte Frist des Aufrufs (wie bei allen Abfragen).
    pub(crate) fn sketches(&self, cancel: &dyn Fn() -> bool) -> Result<Vec<SketchInfo>, String> {
        if self.tab.is_none() {
            return Err(tr!("plugin-doc-none"));
        }
        if cancel() {
            return Err(cancelled());
        }
        Ok(self.entries.iter().map(|e| e.info.clone()).collect())
    }

    /// `model.profiles`.
    pub(crate) fn profiles(
        &mut self,
        sketch: u64,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<Profile>, String> {
        let Some(e) = self.entries.iter_mut().find(|e| e.info.id == sketch) else {
            return Err(tr!("plugin-model-no-sketch", id = sketch.to_string()));
        };
        if cancel() {
            return Err(cancelled());
        }
        let found = e
            .profiles_with(&mut self.profile_runs, cancel)
            .map_err(|_| cancelled())?;
        let Some(p) = found else {
            return Err(tr!("plugin-model-not-built", name = e.info.name.clone()));
        };
        let (points, bytes) = output_size(&p);
        if points > self.point_limit || bytes > MAX_PROFILE_BYTES {
            return Err(tr!(
                "plugin-model-too-big",
                name = e.info.name.clone(),
                points = points.to_string(),
                max = self.point_limit.to_string()
            ));
        }
        Ok(p.as_ref().clone())
    }

    /// `model.profile`: das Profil, auf das die Kennung heute zeigt (Wiederfinden wie bei den
    /// Extrusionsprofilen). Verloren oder unlesbare Kennung ist `Ok(None)`, eine unbekannte
    /// Skizze ein Fehler wie bei `model.profiles`.
    pub(crate) fn profile(
        &mut self,
        sketch: u64,
        key: &str,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Option<Profile>, String> {
        let Some(e) = self.entries.iter_mut().find(|e| e.info.id == sketch) else {
            return Err(tr!("plugin-model-no-sketch", id = sketch.to_string()));
        };
        if cancel() {
            return Err(cancelled());
        }
        let Some(sk) = e.sketch.as_ref() else {
            return Err(tr!("plugin-model-not-built", name = e.info.name.clone()));
        };
        // dieselbe Grenze wie im Host
        const _: () = assert!(
            planora_sketch::MAX_PROFILE_KEY_BYTES
                == planora_plugin_host::services::MAX_PROFILE_KEY_BYTES
        );
        let Some(r) = parse_profile_key(key) else {
            return Ok(None);
        };
        let Some(i) = sk.profiles().find(&r) else {
            return Ok(None);
        };
        let all = e
            .profiles_with(&mut self.profile_runs, cancel)
            .map_err(|_| cancelled())?;
        let Some(p) = all.and_then(|all| all.get(i).cloned()) else {
            return Ok(None);
        };
        let one = std::slice::from_ref(&p);
        let (points, bytes) = output_size(one);
        if points > self.point_limit || bytes > MAX_PROFILE_BYTES {
            return Err(tr!(
                "plugin-model-too-big",
                name = e.info.name.clone(),
                points = points.to_string(),
                max = self.point_limit.to_string()
            ));
        }
        Ok(Some(p))
    }

    /// Die seit dem letzten Aufruf geänderten Skizzen (neu, geändert, gelöscht). Im ersten
    /// Aufruf und nach einem Tab-Wechsel nur die Grundlage (Schlüssel, nichts umgerechnet),
    /// keine Änderung. Danach: anderer Name oder andere Ebene ist eine Änderung ohne Umrechnen;
    /// ein neuer Stand der Skizze wird nur für diese umgerechnet und am Hash ihrer Profile
    /// gemessen (ohne bekannten alten Hash zählt er als Änderung). Der Aufwand wächst also nur
    /// mit den Skizzen, die sich wirklich geändert haben. Ändert sich der Stand einer Skizze in
    /// zwei Aufrufen nacheinander (Ziehen eines Maßes oder Punkts), wird sie erst wieder gemessen,
    /// wenn sie einen Aufruf lang ruht (dann einmal): So rechnet ein Zug die Profile höchstens am
    /// Anfang und am Ende um, nicht in jedem Bild.
    fn changes(&mut self) -> Vec<u64> {
        let same_tab = self.watched.is_some() && self.watched == self.tab;
        self.watched = self.tab;
        if !same_tab {
            self.seen.clear();
            self.moving.clear();
        }
        let moving_before = std::mem::take(&mut self.moving);
        let mut seen = HashMap::with_capacity(self.entries.len());
        self.waiting = false;
        let mut old = std::mem::take(&mut self.reported);
        let mut changed = Vec::new();
        for e in &mut self.entries {
            let id = e.info.id;
            seen.insert(id, e.key.revision);
            let stirred = self.seen.get(&id).is_some_and(|r| *r != e.key.revision);
            if stirred {
                self.moving.insert(id);
            }
            let prev = old.remove(&id);
            let (old_hash, old_revision) = prev
                .as_ref()
                .map_or((None, None), |r| (r.hash, Some(r.key.revision)));
            let now = match prev {
                Some(r) if r.key == e.key => r,
                Some(r)
                    if same_tab
                        && r.key.name == e.key.name
                        && r.key.frame == e.key.frame
                        && stirred
                        && moving_before.contains(&id) =>
                {
                    // Die Skizze ändert sich noch (Ziehen): später messen.
                    self.waiting = true;
                    r
                }
                Some(r) if same_tab && r.key.name == e.key.name && r.key.frame == e.key.frame => {
                    // Nur der Stand der Skizze ist neu: an ihren Profilen messen.
                    let h = e.hash(&mut self.profile_runs);
                    if r.hash != Some(h) {
                        changed.push(id);
                    }
                    Reported {
                        key: e.key.clone(),
                        hash: Some(h),
                    }
                }
                Some(_) | None if same_tab => {
                    // Neu, umbenannt oder andere Ebene: ohne Umrechnen eine Änderung. Bei
                    // gleichem Stand der Skizze gilt der bekannte Hash weiter (die Profile hängen
                    // nur vom Stand ab); sonst misst der nächste neue Stand ohne Vergleich.
                    changed.push(id);
                    let kept = old_hash.filter(|_| old_revision == Some(e.key.revision));
                    Reported {
                        key: e.key.clone(),
                        hash: e.hash.or(kept),
                    }
                }
                // Grundlage: nur der Schlüssel.
                _ => Reported {
                    key: e.key.clone(),
                    hash: e.hash,
                },
            };
            self.reported.insert(id, now);
        }
        self.seen = seen;
        if same_tab {
            changed.extend(old.keys());
        }
        // Körper: die Kennung ist die des Erstellers. Neu, im Stand geändert oder als eigener
        // Körper weggefallen (gelöscht, unterdrückt, verrechnet) zählt als Änderung.
        let now = self.body_stand();
        let before = std::mem::replace(&mut self.reported_bodies, now.clone());
        if same_tab {
            for (creator, stand) in &now {
                if before.get(creator) != Some(stand) {
                    changed.push(*creator);
                }
            }
            changed.extend(before.keys().filter(|c| !now.contains_key(c)));
        }
        changed.sort_unstable();
        changed.dedup();
        changed
    }
}

/// Kann gerade ein Plug-in das Modell lesen wollen (läuft, nennt `model-read`, und der Nutzer
/// hat es nicht abgelehnt)? Nur dann pflegt das Programm den Speicher. Ein noch offenes Recht
/// zählt mit: Nach „Nur diesmal“ oder „Erlauben“ liest das Plug-in womöglich gleich in
/// `on-result`, ohne dass vorher ein Tab bereitgelegt wird.
pub(crate) fn wanted(host: &PluginHost) -> bool {
    wanted_right(host, Right::ModelRead)
}

/// Wie [`wanted`] für ein beliebiges Recht (`model-write`: die Angaben für `bodies.own`).
pub(crate) fn wanted_right(host: &PluginHost, right: Right) -> bool {
    host.entries().iter().any(|e| {
        e.state == planora_plugin_host::EntryState::Running
            && e.active
                .and_then(|a| e.found.get(a))
                .is_some_and(|f| f.manifest.rights.contains(&right))
            && (e.rights.state(right) != Some(Grant::Denied) || host.allowed_now(&e.id, right))
    })
}

/// Fehlertext einer abgebrochenen oder nicht messbaren Rechnung.
fn measure_error(e: MeasureError) -> String {
    match e {
        MeasureError::Cancelled => cancelled(),
        MeasureError::Unsupported => unsupported(tr!("plugin-model-not-measurable")),
    }
}

/// Fehler mit fester Kennung `cancelled: <Text>`: die Rechnung wurde abgebrochen (harte Frist).
fn cancelled() -> String {
    planora_plugin_host::codes::with_text(
        planora_plugin_host::codes::CANCELLED,
        &tr!("plugin-model-cancelled"),
    )
}

/// Fehler mit fester Kennung `unsupported: <Text>` (wie bei `bodies`).
fn unsupported(text: String) -> String {
    planora_plugin_host::codes::with_text(planora_feature::plugin_codes::UNSUPPORTED, &text)
}

/// Eine Überschneidungsrechnung ([`solids_overlap`]; für Prüfungen austauschbar).
type OverlapFn<'a> =
    &'a dyn Fn(&[Arc<Solid>], &[Arc<Solid>], &dyn Fn() -> bool) -> Result<f64, Overlap>;

/// Warum die Überschneidung nicht berechnet ist.
enum Overlap {
    Cancelled,
    Failed(String),
}

/// So oft fragt [`cancellable`] nach dem Abbruch.
const CANCEL_POLL: std::time::Duration = std::time::Duration::from_millis(10);

/// Rechnet `f` in einem eigenen Faden, damit der Abbruch auch mitten in einer Kernelrechnung wirkt:
/// Der Aufrufer fragt derweil `cancel` und setzt die Marke für `f`.
fn cancellable<R: Send>(
    cancel: &dyn Fn() -> bool,
    f: impl FnOnce(&AtomicBool) -> R + Send,
) -> Result<R, Overlap> {
    let stop = AtomicBool::new(false);
    let lang = planora_i18n::current();
    let (tx, rx) = std::sync::mpsc::channel();
    let result = std::thread::scope(|scope| {
        let stop = &stop;
        scope.spawn(move || {
            let _ = tx.send(planora_i18n::with_lang(&lang, || f(stop)));
        });
        loop {
            if cancel() {
                stop.store(true, Ordering::Relaxed);
                return None;
            }
            match rx.recv_timeout(CANCEL_POLL) {
                Ok(r) => return Some(r),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                // Der Faden ist mit einer Panik geendet; `scope` reicht sie weiter.
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => return None,
            }
        }
    });
    result.ok_or(Overlap::Cancelled)
}

/// Das Volumen des gemeinsamen Raums aller Körper von `a` mit allen von `b` (mm³), nach denselben
/// Regeln wie der Befehl „Kollision“ ([`overlap_volume`]).
fn solids_overlap(
    a: &[Arc<Solid>],
    b: &[Arc<Solid>],
    cancel: &dyn Fn() -> bool,
) -> Result<f64, Overlap> {
    let mut sum = 0.0;
    for sa in a {
        for sb in b {
            if cancel() {
                return Err(Overlap::Cancelled);
            }
            let found = cancellable(cancel, |stop| {
                let bounds = |s: &Arc<Solid>| {
                    extent_of([&**s], &[]).map_or((DVec3::ZERO, DVec3::ZERO), |e| (e.min, e.max))
                };
                let least = overlap_threshold(bounds(sa), bounds(sb));
                overlap_volume(sa, sb, INTERFERENCE_TOL, least, stop)
            })?;
            sum += found.map_err(|e| e.map_or(Overlap::Cancelled, Overlap::Failed))?;
        }
    }
    Ok(sum)
}

/// Punkte und geschätzte Bytes einer Antwort von `model.profiles`.
fn output_size(p: &[Profile]) -> (usize, usize) {
    let (mut points, mut bytes) = (0usize, 0usize);
    // die Kennung zählt zur Antwort
    for p in p {
        bytes = bytes.saturating_add(8 + p.key.len());
    }
    for l in p
        .iter()
        .flat_map(|p| std::iter::once(&p.outer).chain(&p.holes))
    {
        bytes = bytes.saturating_add(8);
        for s in l {
            let (n, b) = match s {
                Segment::Line(_) => (2, 40),
                Segment::Arc(_) => (1, 56),
                Segment::Polyline(v) => (v.len(), 16 + 16 * v.len()),
            };
            points = points.saturating_add(n);
            bytes = bytes.saturating_add(b);
        }
    }
    (points, bytes)
}

/// Einmal je Bild nach dem Bereitlegen des aktiven Tabs: geänderte Skizzen und Körper (Kennung
/// des Erstellers) an die Plug-ins
/// melden, die das Modell jetzt lesen dürfen (`on-model`, höchstens einmal je Bild). `true`:
/// eine gezogene Skizze wartet aufs Messen; der Aufrufer bittet um ein weiteres Bild.
pub fn watch(ws: &mut Workspace) -> bool {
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
            model.reported_bodies.clear();
            model.waiting = false;
            (Vec::new(), false)
        } else {
            let changed = model.changes();
            (changed, model.waiting)
        }
    });
    let (changed, waiting) = changed;
    if !changed.is_empty() {
        for id in readers {
            ws.plugins.host.model_changed(&id, changed.clone());
        }
    }
    waiting
}

/// Für Prüfungen: Wie oft der Speicher von `doc` Profile einer Skizze umgerechnet hat.
#[doc(hidden)]
pub fn profile_runs(doc: &crate::plugin_document::PluginDocument) -> u64 {
    crate::plugin_document::with_model(doc, |m| m.profile_runs)
}

/// Für Prüfungen: die Polylinie, die `model.profiles` für die Freiformkurve `curve` liefert.
#[doc(hidden)]
pub fn polyline_of(curve: &NurbsCurve) -> Vec<(f64, f64)> {
    flatten(curve, CHORD_TOL)
}

/// Die Profile einer gebauten Skizze für Plug-ins (Reihenfolge wie [`Sketch::profiles`]);
/// `None`, wenn `cancel` vor einem Profil abbricht (das Finden der Profile selbst ist unteilbar).
fn sketch_profiles(sk: &Sketch, cancel: &dyn Fn() -> bool) -> Option<Vec<Profile>> {
    let ex = sk.profiles();
    debug_assert_eq!(ex.profiles.len(), ex.refs.len());
    let mut out = Vec::with_capacity(ex.profiles.len());
    for (p, r) in ex.profiles.iter().zip(&ex.refs) {
        if cancel() {
            return None;
        }
        out.push(Profile {
            outer: convert_loop(&p.outer, true),
            holes: p.holes.iter().map(|h| convert_loop(h, false)).collect(),
            key: profile_key(r),
        });
    }
    Some(out)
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

/// Prüfpunkte je Stück beim Annähern (an `k / PROBES`, `k = 1..PROBES`): dichter als die drei
/// Punkte bei ¼, ½ und ¾, damit eine Ausbuchtung zwischen ihnen nicht durchrutscht.
const PROBES: usize = 8;
/// Anfangsstücke je Knotenspanne (mindestens 16 insgesamt).
const PIECES_PER_SPAN: usize = 4;

/// Polylinie durch eine ebene Freiformkurve mit höchstens `tol` Sehnenabweichung. Die Stücke
/// beginnen an den Knoten der Kurve (jede Spanne für sich, [`PIECES_PER_SPAN`] gleiche Stücke, bei
/// wenigen Spannen mehr): Eine Spitze in dicht liegenden Knoten fällt so nie zwischen zwei
/// Anfangsstücke. Danach wird je Stück halbiert, bis alle [`PROBES`]` - 1` Zwischenpunkte nah
/// genug an der Sehne liegen.
fn flatten(curve: &NurbsCurve, tol: f64) -> Vec<(f64, f64)> {
    let at = |u: f64| {
        let p = curve.point(u);
        DVec2::new(p.x, p.y)
    };
    let (a, b) = curve.domain();
    let mut breaks: Vec<f64> = curve
        .knots()
        .knots()
        .iter()
        .copied()
        .filter(|k| *k > a && *k < b)
        .collect();
    breaks.dedup();
    breaks.insert(0, a);
    breaks.push(b);
    let spans = breaks.len() - 1;
    let per_span = PIECES_PER_SPAN.max(16usize.div_ceil(spans));
    let mut out = vec![at(a)];
    for w in breaks.windows(2) {
        for k in 0..per_span {
            let u0 = w[0] + (w[1] - w[0]) * k as f64 / per_span as f64;
            let u1 = if k + 1 == per_span {
                w[1]
            } else {
                w[0] + (w[1] - w[0]) * (k + 1) as f64 / per_span as f64
            };
            refine(&at, u0, u1, at(u0), at(u1), tol, 0, &mut out);
        }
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
        || (1..PROBES).all(|k| {
            let t = k as f64 / PROBES as f64;
            dist_to_segment(at(u0 + (u1 - u0) * t), p0, p1) <= tol
        });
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::{AppState, StandardPlane};
    use planora_feature::SketchPlane;
    use planora_kernel::boolean::BoolOp;
    use planora_kernel::{AnalyticKernel, Kernel};
    use planora_math::PI;

    fn neue_skizze(s: &mut AppState, x: f64) -> planora_feature::FeatureId {
        let id = s
            .add_sketch(SketchPlane::Standard(StandardPlane::XY))
            .unwrap();
        s.open_sketch(id).unwrap();
        s.session_sketch_mut()
            .unwrap()
            .1
            .add_rectangle(DVec2::new(x, 0.0), DVec2::new(x + 10.0, 10.0))
            .unwrap();
        s.close_sketch();
        id
    }

    fn umgerechnet(c: &ModelCache) -> Vec<u64> {
        c.entries
            .iter()
            .filter(|e| e.profiles.is_some())
            .map(|e| e.info.id)
            .collect()
    }

    /// Grundlage und Umbenennen rechnen nichts um; ein neuer Stand nur die eine Skizze.
    #[test]
    fn cost_follows_changed_sketches() {
        let mut s = AppState::new();
        let a = neue_skizze(&mut s, 0.0);
        let b = neue_skizze(&mut s, 20.0);
        let mut c = ModelCache::default();
        c.refresh(1, &s.document);
        assert_eq!(c.changes(), Vec::<u64>::new(), "Grundlage");
        assert_eq!(
            umgerechnet(&c),
            Vec::<u64>::new(),
            "Grundlage ohne Umrechnen"
        );
        s.rename_feature(a, "Neu").unwrap();
        c.refresh(1, &s.document);
        assert_eq!(c.changes(), vec![a.0]);
        assert_eq!(umgerechnet(&c), Vec::<u64>::new(), "Name ohne Umrechnen");
        s.open_sketch(b).unwrap();
        let sk = s.session_sketch_mut().unwrap().1;
        let m = sk.add_point(25.0, 5.0).unwrap();
        sk.add_circle(m, 2.0).unwrap();
        s.close_sketch();
        c.refresh(1, &s.document);
        assert_eq!(c.changes(), vec![b.0]);
        assert_eq!(umgerechnet(&c), vec![b.0], "nur die geänderte Skizze");
        // Tab-Wechsel: neue Grundlage, nichts gemeldet, nichts umgerechnet.
        c.refresh(2, &s.document);
        assert_eq!(c.changes(), Vec::<u64>::new());
        assert_eq!(umgerechnet(&c), Vec::<u64>::new());
    }

    /// Umbenennen behält den bekannten Hash der Profile (gleicher Stand der Skizze): Der nächste
    /// neue Stand wird daran gemessen statt ohne Vergleich gemeldet.
    #[test]
    fn rename_keeps_the_known_hash() {
        let mut s = AppState::new();
        let a = neue_skizze(&mut s, 0.0);
        let mut c = ModelCache::default();
        c.refresh(1, &s.document);
        assert_eq!(c.changes(), Vec::<u64>::new());
        s.open_sketch(a).unwrap();
        s.session_sketch_mut()
            .unwrap()
            .1
            .add_point(3.0, 3.0)
            .unwrap();
        s.close_sketch();
        c.refresh(1, &s.document);
        assert_eq!(c.changes(), vec![a.0]);
        let h = c.reported[&a.0].hash;
        assert!(h.is_some());
        s.rename_feature(a, "Neu").unwrap();
        c.refresh(1, &s.document);
        assert_eq!(c.changes(), vec![a.0]);
        assert_eq!(c.reported[&a.0].hash, h, "Hash nach dem Umbenennen");
        assert_eq!(umgerechnet(&c), Vec::<u64>::new(), "Name ohne Umrechnen");
    }

    /// Unverändertes Dokument: `refresh` kehrt sofort zurück (der Speicher bleibt derselbe).
    #[test]
    fn refresh_skips_unchanged_document() {
        let mut s = AppState::new();
        neue_skizze(&mut s, 0.0);
        let mut c = ModelCache::default();
        c.refresh(1, &s.document);
        // Markierung im Speicher: ein Abgleich ohne Abkürzung würde den Eintrag neu anlegen,
        // wenn sich der Schlüssel unterscheidet; hier wird er absichtlich verfälscht.
        c.entries[0].key.name = "verfälscht".into();
        c.refresh(1, &s.document);
        assert_eq!(c.entries[0].key.name, "verfälscht", "nichts abgeglichen");
        s.rename_feature(s.sketch_features()[0].0, "Neu").unwrap();
        c.refresh(1, &s.document);
        assert_eq!(
            c.entries[0].key.name, "Neu",
            "nach einer Änderung abgeglichen"
        );
    }
    /// Scheitert die Überschneidungsrechnung des Kerns bei einer Berührung, antwortet `distance`
    /// mit dem Wert von `closest` (hier 0); nur ein Abbruch bleibt ein Fehler.
    #[test]
    fn distance_continues_when_overlap_fails() {
        let mut s = AppState::new();
        let box_at = |x: f64| FeatureKind::Box {
            size: DVec3::new(10.0, 10.0, 5.0),
            origin: DVec3::new(x, 0.0, 0.0),
        };
        let a = s.add_feature(None, box_at(0.0)).unwrap();
        let b = s.add_feature(None, box_at(10.0)).unwrap();
        let mut c = ModelCache::default();
        c.refresh(1, &s.document);
        let never = || false;
        let failing = |_: &[Arc<Solid>], _: &[Arc<Solid>], _: &dyn Fn() -> bool| {
            Err(Overlap::Failed("mehrdeutige Berührung".into()))
        };
        let d = c.distance_with(a.0, b.0, &never, &failing).unwrap();
        assert!(d.abs() < 1e-6, "berührend trotz Kernfehler: {d}");
        let cancelled =
            |_: &[Arc<Solid>], _: &[Arc<Solid>], _: &dyn Fn() -> bool| Err(Overlap::Cancelled);
        let e = c.distance_with(a.0, b.0, &never, &cancelled).unwrap_err();
        assert_eq!(e, format!("cancelled: {}", tr!("plugin-model-cancelled")));
    }

    fn solid(k: Result<Solid, planora_kernel::KernelError>) -> Vec<Arc<Solid>> {
        vec![Arc::new(k.unwrap())]
    }

    /// O-A6: Ein passgenauer Stift berührt sein Loch nur. Das ist keine Überschneidung und kein
    /// Fehler, wie beim Befehl „Kollision“.
    #[test]
    fn a_fitting_pin_has_no_overlap() {
        let k = AnalyticKernel::default();
        let at =
            |x: f64, y: f64, z: f64| planora_math::DMat4::from_translation(DVec3::new(x, y, z));
        let cyl = |r: f64, h: f64, m: &planora_math::DMat4| {
            k.transform(&k.make_cylinder(r, h).unwrap(), m).unwrap()
        };
        let plate = k.make_box(DVec3::new(40.0, 40.0, 10.0)).unwrap();
        let hole = cyl(5.0, 30.0, &at(20.0, 20.0, -10.0));
        let plate = vec![Arc::new(
            k.boolean(&plate, &hole, BoolOp::Difference).unwrap(),
        )];
        for (name, r, h, m) in [
            ("bündig", 5.0, 10.0, at(20.0, 20.0, 0.0)),
            ("länger", 5.0, 30.0, at(20.0, 20.0, -10.0)),
            ("kürzer", 5.0, 4.0, at(20.0, 20.0, 3.0)),
            ("dünner, an der Wand", 3.0, 10.0, at(22.0, 20.0, 0.0)),
            ("außen an der Kante", 5.0, 10.0, at(45.0, 20.0, 0.0)),
        ] {
            let pin = vec![Arc::new(cyl(r, h, &m))];
            match solids_overlap(&plate, &pin, &|| false) {
                Ok(v) => assert_eq!(v, 0.0, "{name}"),
                Err(Overlap::Failed(e)) => panic!("{name}: {e}"),
                Err(Overlap::Cancelled) => panic!("{name}: abgebrochen"),
            }
        }
        // Reicht eine Berührung nur im Rahmen des Rechenrauschens hinein, bleibt sie eine.
        let a = solid(k.make_box(DVec3::splat(10.0)));
        let b = k.make_box(DVec3::splat(10.0)).unwrap();
        let b = solid(k.transform(&b, &at(10.0 - 5e-6, 0.0, 0.0)));
        let Ok(v) = solids_overlap(&a, &b, &|| false) else {
            panic!("rechnet");
        };
        assert_eq!(v, 0.0, "Berührung");
        // Ein zu dicker Stift überschneidet sich mit dem Ring um das Loch.
        let thick = vec![Arc::new(cyl(6.0, 10.0, &at(20.0, 20.0, 0.0)))];
        let Ok(v) = solids_overlap(&plate, &thick, &|| false) else {
            panic!("rechnet");
        };
        assert!((v - PI * 11.0 * 10.0).abs() < 1e-3, "{v}");
    }

    /// O-A6: Der Abbruch wirkt auch, während der Kern rechnet, nicht erst danach.
    #[test]
    fn overlap_stops_while_the_kernel_works() {
        let k = AnalyticKernel::default();
        let a = solid(k.make_box(DVec3::splat(10.0)));
        let b = k.make_box(DVec3::splat(10.0)).unwrap();
        let far = planora_math::DMat4::from_translation(DVec3::new(50.0, 0.0, 0.0));
        let b = solid(k.transform(&b, &far));
        let asked = std::cell::Cell::new(0);
        let cancel = || {
            asked.set(asked.get() + 1);
            asked.get() > 1
        };
        let r = solids_overlap(&a, &b, &cancel);
        assert!(matches!(r, Err(Overlap::Cancelled)), "{:?}", r.ok());
    }

    /// Der Abbruch einer Modellrechnung (`distance`, `interference`) hat die feste Kennung
    /// `cancelled` vor dem übersetzten Text.
    #[test]
    fn abbruch_der_modellrechnung_ist_cancelled() {
        let mut s = AppState::new();
        let box_at = |x: f64| FeatureKind::Box {
            size: DVec3::new(10.0, 10.0, 5.0),
            origin: DVec3::new(x, 0.0, 0.0),
        };
        let a = s.add_feature(None, box_at(0.0)).unwrap();
        let b = s.add_feature(None, box_at(4.0)).unwrap();
        let mut c = ModelCache::default();
        c.refresh(1, &s.document);
        let never = || false;
        let cancelled =
            |_: &[Arc<Solid>], _: &[Arc<Solid>], _: &dyn Fn() -> bool| Err(Overlap::Cancelled);
        let e = c.distance_with(a.0, b.0, &never, &cancelled).unwrap_err();
        assert!(e.starts_with("cancelled: "), "{e}");
        let m = measure_error(MeasureError::Cancelled);
        assert!(m.starts_with("cancelled: "), "{m}");
    }
}
