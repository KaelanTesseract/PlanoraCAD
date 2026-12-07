# 10f Krümmungskarte und Minimalradius Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Prüfen → „Krümmungskarte …“ und „Minimalradius …“ wie Fusion: Körper wählen, Flächen je Pixel exakt nach Gauß-Krümmung, Hauptkrümmung Minimum/Maximum bzw. Minimalradius färben (Vorschau, OK, Abbrechen); „OK“ legt „KrümmungN“ bzw. „MinimalradiusN“ im Ordner „Analyse“ an (Auge, Umbenennen, Löschen, Bearbeiten, Rückgängig, Dateiformat 31). Der Minimalradius nennt den kleinsten Radius des Körpers (CPU, im Hintergrund) und zeichnet auf Wunsch scharfe Kanten rot.

**Architecture:** Der Kernel bekommt `Surface::curvature` (geschlossen für analytische Flächen, NURBS über `NurbsSurface::derivs(…, 2)`) und daraus die Suche nach dem kleinsten Radius sowie die Liste scharfer Kanten (`planora-kernel/src/curvature.rs`). Auf der GPU erweitert `surface_eval.wgsl` die Auswertung aus 10e um zweite Ableitungen und `face_curvature`; ein bindungsfreies Modul `curvature.wgsl` macht aus `CurvEval` die Farbe. `fs_analysis` verzweigt nach `AnalysisParams::mode[0]` zwischen Zebra und Krümmung; Layout der Parameter (96 Byte, 32 Plätze) bleibt. Die App verallgemeinert die Zuordnung aus `zebra.rs` („neueste sichtbare gewinnt“) auf alle Analysen mit Flächenfarbe; der kleinste Radius läuft als Hintergrundauftrag je Körper und Geometriestand, scharfe Kanten werden über `BodyStyle::edges` in der normalen Linienliste rot gefärbt.

**Tech Stack:** Rust-Workspace, egui/eframe 0.37, wgpu 30 (über `egui_wgpu::wgpu`), naga 30 (Dev), `pollster` 1 (Dev, schon da); Crates `planora-kernel`, `planora-step` (nur Test), `planora-feature`, `planora-project`, `planora-render`, `planora-app`, `planora-i18n`. Keine neue Abhängigkeit.

**Spec:** `docs/superpowers/specs/2026-12-07-kruemmung-design.md` (Grundlage 10e: `docs/superpowers/plans/2026-12-07-zebra.md`)

## Global Constraints

- Verhalten wie Fusion „Krümmungskarte“/„Minimalradius“; eigene Festlegungen stehen in der Spec („Festlegungen von Claude“) und in diesem Plan („Festlegungen dieses Plans“) und kommen in `docs/superpowers/offene-punkte.md` (Abschnitt „Krümmung (10f)“, Task 12).
- Texte nur über `tr!`/`msg!`, Schlüssel in `de.ftl` und `en.ftl`. Kommentare deutsch; Protokoll-, `assert!`- und `expect`-Texte englisch (Tests `render_speaks_english`, `kernel_speaks_english`, `no_german_literals_in_code`).
- Befehle: `Action::CurvatureMap` (`"pruefen.kruemmung"`, `"action-curvature-map"`) und `Action::MinimumRadius` (`"pruefen.minimalradius"`, `"action-minimum-radius"`), beide `All`, ohne Standardtaste, belegbar. Fenster „Krümmungskarte“/„Curvature Map“ mit `.dock_key("curvature_map")`, „Minimalradius“/„Minimum Radius“ mit `.dock_key("min_radius")`, beide in `detach::DIALOG_KEYS`.
- Krümmungskarte, Vorgaben: Art „Gauß“, Darstellung „Glatt“, Skala ganzzahlig 0–100 (50), Höchstgrenze und Mindestgrenze in 1/mm (je 0,1, größer als 0), Deckkraft 0–100 % (100), „Hohe Qualität“ aus.
- Minimalradius, Vorgaben: „Größter Werkzeugradius“ 25 mm (> 0), „Minimalradius“ 1 mm (> 0 und ≤ Werkzeugradius), Deckkraft 0–100 % (100), „Scharfe Kanten“ aus. „Kleinster Radius“ nur lesbar: Länge wie „0,8 mm“, „–“ wenn alles eben, „wird berechnet …“ während der Rechnung; auch in den Eigenschaften.
- Gauß: `L` = Raumdiagonale des Hüllquaders der vorhandenen Körper dieser Analyse; `g = K · L² · 10^((Skala − 50) / 25)`; `c = (2/π) · atan(g)`; Glatt: grün bei 0, zu +1 über gelb, orange nach rot, zu −1 über blau, indigo nach violett; Bänder: 7 gleich breite Stufen, harte Grenzen.
- Hauptkrümmung Minimum: `a = min(|k1|, |k2|)`, Maximum: `a = max(|k1|, |k2|)`; grün bei `a = 0`, gelb bei `a = Grenze/2`, rot ab `a ≥ Grenze`.
- Minimalradius: `R = 1/max(|k1|, |k2|)`, eben `R = ∞`; `R < Minimalradius` rot, `Minimalradius ≤ R < Werkzeugradius` gelb, sonst grün; konvex und konkav gleich.
- Vorzeichen: bezogen auf die nach außen zeigende Normale (natürliche Normale mal `same_sense`), konvex positiv; `k1 ≥ k2`.
- Scharfe Kanten: Normalenwinkel der Nachbarflächen > `CHAIN_ANGLE` (0,5°, `planora-kernel/src/blend/chain.rs`), rote Linien in der normalen Linienliste (dieselbe Tiefenprüfung wie Körperkanten); zählen nicht für den kleinsten Radius, färben keine Flächen.
- Höchstens `MAX_ANALYSIS_SLOTS = 32` gleichzeitig gezeichnete Analysen, gemeinsam für Zebra, Krümmungskarte und Minimalradius; je Körper gewinnt die zuletzt angelegte sichtbare (Vorschau des offenen Fensters zuletzt).
- Dateiformat 30 → 31; Dateien bis 30 laden unverändert und speichern sich ohne neue Analysen byte-gleich wie bisher.
- Keine Färbung in Zeichnungen, Exporten, Vorschaubildern: Flächenfarbe nur über `ViewportCallback::analysis`, rote Kanten nur über `state.scene` (nur die Modellansicht liest beides).
- Ohne Speicherpuffer im Fragment-Shader (GL) und bei Netzkörpern: Krümmung grau, Fenster mit Hinweis; kein Netz-Rückfall für Krümmung. Kein Körper wird je unsichtbar, weil eine Analyse nicht gezeichnet werden kann (Regel `analysed_for_paint` aus 10e bleibt).
- „Analyse zu groß“ geht über `planora_render::gpu::report_too_large` ins Protokoll (`crate::protokoll`), einmal je `geometry_version`.
- Plugin-API 1.0 bleibt unverändert (Punkt in `offene-punkte.md`). Kein Autodesk-Material. Neue Abhängigkeiten nur mit `cargo deny check` (keine geplant).
- Testgrenzen: Kernel-Krümmung relativ 1e-9; GPU gegen Kernel relativ 1e-3 bezogen auf `max(|k1|, |k2|)` am Punkt (f32). WGSL garantiert für `sin`/`cos` nur 2⁻¹¹ absolut auf [−π, π] und für `atan`/`atan2`/`asin` nur 4096 ULP: Testpunkte und Schranken müssen das einhalten (Winkel in [−π, π] übergeben, Farbtests mit 5e-3 und Abstand ≥ 0,01 zu Stufengrenzen). Tests müssen bei falscher Formel fehlschlagen (Vorzeichen, `k1`/`k2` vertauscht, `>` statt `≥` an Grenzen).
- GPU-Tests (`analysis_gpu.rs`, `curvature_colors.rs`, `zebra_stripes.rs`) laufen unter Windows wirklich; ohne Adapter überspringen sie nur bei `PLANORA_NO_GPU=1`, sonst schlagen sie fehl. Tests ohne Zufall (feste Folgen).
- Jeder Lauf mit `CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0`.
- Je Task für jedes berührte Paket: `cargo fmt -p <crate> -- --check` (nie `cargo fmt --all`: os error 206), `cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo test -p <crate>`; ändert ein Task gemeinsame Typen (`AnalysisKind`, `BodyStyle`, `AnalysisParams`-Quellen), zusätzlich `cargo check --workspace --all-targets`.
- Dateien sind CRLF über `core.autocrlf`; Zeilenenden nicht umstellen. Nie Aufnahmen aus `.update-test` committen.
- Abschluss (Handtest nach Go, Volltests Windows/WSL, WSL-Aufräumen) macht der Controller, kein Plan-Task.
- Commits: Autor `Dennis Guse <info@dennis-guse.de>`, deutsche Nachricht „Krümmung Task N: …“, letzte Zeile exakt `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.

## Festlegungen dieses Plans (Spec: „Dem Plan überlassen“)

- **Formeln** (Kernel f64 und WGSL f32 gleich): natürliche Normale `n = normalize(S_u × S_v)`; `E = S_u·S_u`, `F = S_u·S_v`, `G = S_v·S_v`; `L = −S_uu·n`, `M = −S_uv·n`, `N = −S_vv·n` (Minus: Kugel mit natürlicher Normale nach außen ist positiv); `K = (LN − M²)/(EG − F²)`, `H = (EN − 2FM + GL)/(2(EG − F²))`, `k1,2 = H ± sqrt(max(H² − K, 0))`. `same_sense == false`: `(k1, k2, H) → (−k2, −k1, −H)`, `K` bleibt, `d1`/`d2` tauschen. Analytisch geschlossen: Ebene 0/0; Zylinder `1/radius` (Richtung `S_u`), 0 (Achse); Kugel `1/radius` doppelt; Kegel mit `ρ = radius + slope·v`: `1/(ρ·sqrt(1 + slope²))` (Umfang), 0 (Mantellinie); Torus `1/minor` (Rohr), `cos v/(major + minor·cos v)` (Umfang).
- **Entartet** (grau auf der GPU, `Curvature::is_finite() == false` im Kernel): Ergebnis nicht endlich (Kegelspitze `ρ = 0`, NaN); NURBS mit denselben Pol- und Winkeltests wie `normal_of` (`POLE_TANGENT_RATIO = 1e-4`, `DEGENERATE_SIN = 1e-6`) bzw. Kernel-Normale `DVec3::ZERO`; `FACE_MESH`, Grad > 7, Index außerhalb der Tabelle, Stub-Modul. Analytische Kugel und Torus sind nie entartet (geschlossene Formel, auch am Pol).
- **Protokoll:** Flächen mit entarteter Krümmung an mindestens einem Netzpunkt (`degenerate_curvature_faces`) meldet `zebra::sync` per `diag::info` einmal je Änderung der Zahl: `"Curvature analysis: {n} faces have degenerate points drawn grey"`.
- **Parameter je Platz** (`AnalysisParams` unverändert 96 Byte): `mode = [Art, a, b, Deckkraft 0..1]`, `flags = [hohe Qualität 0/1, 0, 0, 0]`. Art `ANALYSIS_ZEBRA = 0` (wie 10e), `ANALYSIS_GAUSS = 1` (`a` = Bänder 0/1, `b` = `gauss_factor(L, Skala)`), `ANALYSIS_PRINCIPAL_MIN = 2` / `ANALYSIS_PRINCIPAL_MAX = 3` (`a` = 0, `b` = Grenze in 1/mm), `ANALYSIS_MIN_RADIUS = 4` (`a = 1/Minimalradius`, `b = 1/Werkzeugradius`, beide in 1/mm; `flags[0] = 0`).
- **Farben** (sRGB, `analysis.rs` und `curvature.wgsl` gleichlautend, Test): `CURVATURE_PALETTE` von −1 nach +1: violett `[0.55, 0.15, 0.75]`, indigo `[0.30, 0.20, 0.70]`, blau `[0.10, 0.40, 0.90]`, grün `[0.10, 0.70, 0.20]`, gelb `[0.95, 0.85, 0.10]`, orange `[0.95, 0.50, 0.10]`, rot `[0.90, 0.10, 0.10]`; `CURVATURE_GREY = [0.5, 0.5, 0.5]`. Glatt: Stützstellen bei `c = −1 + i/3`, linear dazwischen. Bänder: Index `clamp(floor((c + 1)·3.5), 0, 6)`. Hauptkrümmung/Minimalradius nutzen grün, gelb, rot dieser Tabelle; scharfe Kanten `[0.90, 0.10, 0.10, 1.0]`. Beleuchtung der Analysefarbe: `mix(farbe, lit(farbe, 0.0, n, world), ANALYSIS_LIGHT)` mit `ANALYSIS_LIGHT = 0.5`, danach Deckkraft wie Zebra.
- **Hohe Qualität:** 4 Unterpunkte mit den Versätzen der Zebra-Streifen, jetzt einmal als `SUBSAMPLE_OFFSETS` in `analysis_params.wgsl` (Zebra nutzt sie mit); je Unterpunkt `uv`/`world` über `dpdx`/`dpdy` verschoben, Newton, Krümmung, Farbe; Mittel der Farben.
- **Kleinster Radius** (`planora-kernel/src/curvature.rs`): Ebene keiner; Zylinder/Kugel `|radius|`; Torus `min(|minor|, 1/max|k_u|)` über den v-Bereich von `face.patch` (fehlt er: ganzer Kreis), wobei `k_u` in `cos v` monoton ist, also an `cos v = 1`/`−1` (wenn 0 bzw. π im Bereich liegt) oder an den Bereichsenden; Kegel: `|ρ|·sqrt(1 + slope²)` minimal über die Randkanten, je Kante `EDGE_SAMPLES = 64` Punkte, `v` per `surface.project`, um den besten Punkt 40 Goldener-Schnitt-Schritte; NURBS: Startwerte = übergebene Netz-`(u, v)` plus Raster `MIN_RADIUS_GRID = 64` × 64 über `face.patch` bzw. den Flächenbereich, nur Punkte mit `point_in_face_at(…) != Outside` (Kernel-`Tolerance::default()`); je Startwert Mustersuche (Hooke-Jeeves, Startschritt halbe Rasterweite, Halbieren ohne Verbesserung, Ende bei Schritt < 1e-9 · Spanne oder `MIN_RADIUS_REFINE_EVALS = 60` Auswertungen) auf `max(|k1|, |k2|)`; Schritte aus der Fläche werden verworfen (es zählt der beste Punkt innerhalb). Nicht endliche Werte zählen nicht. `max|k| ≤ FLAT_CURVATURE = 1e-9` 1/mm gilt als eben. Abbruch über `cancel()` je Fläche und je Startwert.
- **Scharfe Kanten:** `SHARP_EDGE_PROBES = [0.1, 0.3, 0.5, 0.7, 0.9]` des Kantenbereichs; scharf, wenn an **mindestens einem** Punkt `angle(outward_normal(a), outward_normal(b)) > CHAIN_ANGLE`. Kanten mit ≠ 2 Nutzungen und Nahtkanten (beide Seiten dieselbe Fläche) sind nie scharf. Rot nur an Körpern, die nach der Zuordnung einer Minimalradius-Analyse (oder ihrer Vorschau) mit „Scharfe Kanten“ gehören; Auswahl, Markierung und Hover gehen vor.
- **Eingabegrenzen:** Grenzen und Radien liegen in `[ANALYSIS_VALUE_MIN, ANALYSIS_VALUE_MAX] = [1e-6, 1e6]` (1/mm bzw. mm); Eingaben ≤ 0 oder nicht endlich ändern das Feld nicht, größere/kleinere werden geklemmt. Ein Werkzeugradius unter dem Minimalradius zieht den Minimalradius mit herunter; ein Minimalradius über dem Werkzeugradius wird auf ihn geklemmt.
- **Einheit:** angezeigt in `planora_i18n::current_unit()` (die App kennt nur mm und in): Krümmung `k_per_mm · mm_per_unit` mit Zeichen „1/mm“ bzw. „1/in“, Radien über `fmt_len`.
- **Kleinster Radius in der App:** ein Hintergrundauftrag (`jobs::Job`) je Körper und `bodies_revision`, auf einer Kopie des `Solid`, Startwerte aus `Body::mesh.uvs` je `FaceRange`; gerechnet für alle Minimalradius-Analysen des Dokuments (auch ausgeblendete, für die Eigenschaften) und die Vorschau; nicht mehr gebrauchte Aufträge werden abgebrochen, veraltete Ergebnisse verworfen. Mehrere Körper: Minimum.
- **Namen:** `analysis-curvature-name = Krümmung{ $n }` / `Curvature{ $n }`, `analysis-min-radius-name = Minimalradius{ $n }` / `MinimumRadius{ $n }`, gemeinsame Analysekennung wie Zebra.
- **Gemeinsame Meldungen:** `TOO_LARGE_WARNING` und die Meldung zu verworfenen Plätzen heißen jetzt „Surface analysis …“ statt „Zebra analysis …“ (gelten für alle Arten).

## Review Focus

1. Torus-Innenseite und umgedrehte Flächen (Bohrung, `same_sense == false`) → Sattel (`K < 0`, `k1 > 0 > k2`) bzw. konkav negativ, Gauß blau statt rot; Minimum/Maximum/Minimalradius unberührt – Tests in Task 1 (`torus_inner_equator_is_a_saddle`, `reversed_face_flips_signs`) und Task 5 (`curvature_signs_are_pinned`).
2. Kugelpol, Kegelspitze, NURBS-Pol → analytische Kugel bleibt am Pol einfarbig (nicht grau), Spitze und NURBS-Pol grau, nie NaN-Farben – Tests in Task 5 (`analytic_sphere_pole_is_valid`, `degenerate_points_are_invalid`) und Task 6 (`invalid_or_nan_is_grey`).
3. Art im offenen Fenster wechseln (Gauß → Minimum → Maximum → Gauß) → ausgeblendete Felder behalten ihre Werte, die Vorschau folgt im selben Bild, OK speichert die zuletzt gewählte Art mit allen Werten – Test `switching_kind_keeps_values_and_updates_preview` in Task 10.
4. Kleinster Radius einer beschnittenen NURBS-Fläche, deren engste Stelle außerhalb des Beschnitts liegt → zählt nicht, Ergebnis nie größer als ein feiner Abtastwert innerhalb – Test `trimmed_nurbs_ignores_curvature_outside_the_face` in Task 2.
5. Einheit Zoll → Höchstgrenze 0,1 1/mm erscheint als 2,54 1/in, Eingabe 5,08 1/in speichert 0,2 1/mm; Radien in in – Tests `limits_show_and_parse_in_document_unit` (Task 10) und `radii_show_and_parse_in_document_unit` (Task 11).

---

### Task 1: Krümmung im Kernel (planora-kernel)

**Files:**
- Create: `crates/planora-kernel/src/curvature.rs`; Modify: `crates/planora-kernel/src/lib.rs` (`pub mod curvature;`, `pub use curvature::Curvature;`)
- Test: `crates/planora-kernel/tests/curvature.rs`

**Interfaces:**
- Produces (in `curvature.rs`):
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct Curvature { pub k1: f64, pub k2: f64, pub d1: DVec3, pub d2: DVec3, pub gauss: f64, pub mean: f64 }` – `k1 ≥ k2`, `d1`/`d2` Einheits-Hauptrichtungen (Welt), bezogen auf die natürliche Normale, konvex positiv.
  - `impl Curvature { pub fn flipped(self) -> Curvature; pub fn is_finite(&self) -> bool; pub fn max_abs(&self) -> f64; pub fn min_abs(&self) -> f64; pub fn nan() -> Curvature }`
  - `pub fn from_derivatives(su: DVec3, sv: DVec3, suu: DVec3, suv: DVec3, svv: DVec3) -> Curvature` (Formeln oben; entartete erste Grundform → `Curvature::nan()`)
  - `impl Surface { pub fn curvature(&self, u: f64, v: f64) -> Curvature }` (analytisch geschlossen; NURBS: `wrap`, `NurbsSurfaceData::normal == ZERO` → `nan()`, sonst `from_derivatives` aus `surface().derivs(u, v, 2)`)
  - `impl Face { pub fn curvature(&self, u: f64, v: f64) -> Curvature }` (`same_sense == false` → `flipped()`)

- [ ] **Step 1: Tests schreiben** (Flächen in schrägem Rahmen, Ursprung ≠ 0; Punkte aus festen 6 × 6-Rastern bei `(i + 0.5)/6` des Bereichs; alle Vergleiche relativ 1e-9 zu `max(|k1|, |k2|)`, bei Ebenen absolut 1e-12)
  - `plane_is_flat`: `k1 == k2 == gauss == mean == 0`.
  - `cylinder_has_one_principal_curvature`: `k1 = 1/r`, `k2 = 0` (exakt), `gauss == 0`, `d1 ∥ S_u`, `d2 ∥ frame.z`.
  - `sphere_is_umbilic_and_positive`: `k1 = k2 = 1/r`, `gauss = 1/r²`, auch am Pol `v = ±π/2`.
  - `cone_curvature_follows_radius`: Steigung 0,3: `k1 = 1/(ρ·sqrt(1.09))`, `k2 = 0`; an `ρ = 0` → `!is_finite()`.
  - `torus_outer_equator_is_elliptic`: R 20, r 5, `v = 0` → `k1 = 1/5`, `k2 = 1/25`.
  - `torus_inner_equator_is_a_saddle` (Review Focus 1): `v = π` → `k1 = 1/5`, `k2 = −1/15`, `gauss < 0`; Raster über ganz `v ∈ [−π, π]` gegen die geschlossenen Formeln.
  - `reversed_face_flips_signs` (Review Focus 1): `Face { same_sense: false, .. }` auf Kugel → `k1 = k2 = −1/r`; Torus innen → `(k1, k2) = (1/15, −1/5)`, `gauss` gleich, `mean` negiert, `d1`/`d2` getauscht.
  - `weighted_nurbs_sphere_matches_radius`: rationale Kugel-NURBS r 10 (Helfer wie `nurbs_sphere_surface` in `crates/planora-render/tests/analysis_gpu.rs`, kopiert), `|Breite| ≤ 1.2` → `k1 = k2 = 0.1`; am Pol `!is_finite()`.
  - `nurbs_matches_analytic_formula`: bikubische NURBS mit dreifachem Innenknoten (wie `bicubic_triple_knot`), Bezug `from_derivatives` mit Ableitungen aus zentralen Differenzen 5. Ordnung von `Surface::point` (Schritt 1e-3) → relativ 1e-6 (Differenzen), und `derivs`-Weg gegen `from_derivatives(derivs…)` bitgleich.
  - `principal_directions_are_orthonormal_and_exact`: für alle Fälle außer Nabelpunkten `d1·d2`, `d1·n`, `d2·n` ≤ 1e-12, `|d1| = |d2| = 1`, Normalkrümmung `II(d)/I(d)` entlang `d1` = `k1`, entlang `d2` = `k2`.
  - `curvature_fields_are_consistent`: für alle Fälle `k1 ≥ k2`, `mean = (k1 + k2)/2`, `gauss = k1·k2` auf 1e-12 relativ (fängt vertauschte oder falsch gerechnete Felder).
- [ ] **Step 2:** `cargo test -p planora-kernel --test curvature` → FAIL (Modul fehlt).
- [ ] **Step 3: Umsetzen** nach den Formeln aus „Festlegungen dieses Plans“. Hauptrichtungen: Eigenvektor von `(L − kE, M − kF; M − kF, N − kG)` in `(du, dv)`, die Zeile mit der größeren Norm nehmen, `d = normalize(du·S_u + dv·S_v)`; Nabelpunkt (`H² − K ≤ 1e-12·H²`): `d1 = normalize(S_u)`, `d2 = n × d1`.
- [ ] **Step 4:** Tests grün; `cargo test -p planora-kernel` grün (`kernel_speaks_english`).
- [ ] **Step 5:** Commit „Krümmung Task 1: Krümmung im Kernel“.

### Task 2: Kleinster Radius und scharfe Kanten (planora-kernel)

**Files:**
- Modify: `crates/planora-kernel/src/curvature.rs`
- Test: `crates/planora-kernel/tests/min_radius.rs`, `crates/planora-step/tests/min_radius_step.rs`

**Interfaces:**
- Consumes: Task 1 (`Face::curvature`, `Curvature`), `boolean::{face_geom, face_polys, point_in_face_at, Containment}`, `blend::topo::{edge_uses, outward_normal}`, `blend::chain::CHAIN_ANGLE`.
- Produces:
  - `pub const MIN_RADIUS_GRID: usize = 64; pub const MIN_RADIUS_REFINE_EVALS: usize = 60; pub const EDGE_SAMPLES: usize = 64; pub const FLAT_CURVATURE: f64 = 1e-9; pub const SHARP_EDGE_PROBES: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];`
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct MinRadius { pub radius: f64, pub face: Id<Face>, pub point: DVec3 }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq)] pub struct Cancelled;`
  - `pub fn face_min_radius(solid: &Solid, face: Id<Face>, seeds: &[DVec2], cancel: &dyn Fn() -> bool) -> Result<Option<MinRadius>, Cancelled>` (`seeds` nur für NURBS; NURBS-Parameter unverschoben)
  - `pub fn min_radius(solid: &Solid, seeds: &[(Id<Face>, Vec<DVec2>)], cancel: &dyn Fn() -> bool) -> Result<Option<MinRadius>, Cancelled>` (`Ok(None)`: alles eben)
  - `pub fn sharp_edges(solid: &Solid) -> Vec<Id<Edge>>` (aufsteigend nach Kennung)

- [ ] **Step 1: Tests schreiben**
  - `filleted_box_reports_fillet_radius`: Quader 20 mit einer verrundeten Kante r 2 (Blend-API wie `tests/blend_api.rs`) → `2.0` auf 1e-9.
  - `torus_reports_minor_radius`: `revolve` eines Kreises r 5 im Abstand 20 (wie `tests/revolve.rs`) → `5.0`.
  - `torus_inner_equator_can_win`: Kreis r 5 im Abstand 8 → `3.0` (= R − r, zweite Hauptkrümmung).
  - `torus_face_without_inner_equator`: D-Profil (äußere Halbkreishälfte r 5 um x = 8, Strecke bei x = 8) gedreht → `5.0` (nicht 3: der v-Bereich der Torusfläche enthält π nicht).
  - `cone_frustum_uses_the_small_end`: Trapez Radius 10 → 4 über Höhe 12 gedreht → `4·sqrt(1.25)` auf 1e-6.
  - `cylinder_hole_counts_like_convex`: Quader minus Zylinder r 3 → `3.0`.
  - `planes_only_is_none`: `make_box` → `Ok(None)`.
  - `cancel_returns_cancelled`: NURBS-Körper, `cancel = || true` → `Err(Cancelled)`.
  - `trimmed_nurbs_ignores_curvature_outside_the_face` (Review Focus 4): einzelne NURBS-Fläche mit enger Beule bei `u ∈ [0.7, 0.9]`, äußere Schleife aus vier Strecken um `u ∈ [0, 0.5]`, `v ∈ [0, 1]` (Fläche direkt im `Solid` gebaut wie in `tests/uv.rs`) → `face_min_radius` ≥ `0.999 ·` und ≤ `1.0 + 1e-9` mal dem Wert aus 400 × 400 Rasterpunkten innerhalb der Schleife; deutlich größer (> 2×) als der Wert über den ganzen Bereich.
  - `sharp_edges_of_box_and_filleted_box`: Quader → alle 12 Kanten; verrundeter Quader → alle Kanten außer den zwei tangentialen Kanten zwischen Rundung und Nachbarebenen.
  - `sharp_edge_threshold_is_chain_angle`: Profil mit Knick 0,4° bzw. 0,6° extrudiert (wie `tests/extrude.rs`) → Knickkante nicht scharf bzw. scharf; Naht des Zylindermantels nie.
  - In `planora-step/tests/min_radius_step.rs`: `step_nurbs_never_exceeds_fine_sampling`: `rational_bspline.step` lesen (Muster `read_import.rs`), je NURBS-Fläche `face_min_radius(…, &[], never)` ≤ `(1 + 1e-9) ·` Feinwert (1/max|k| über 400 × 400 Rasterpunkte innerhalb, Spec-Anti-Ziel) und ≥ `0.5 ·` Feinwert.
- [ ] **Step 2:** `cargo test -p planora-kernel --test min_radius` → FAIL.
- [ ] **Step 3: Umsetzen** nach „Kleinster Radius“ und „Scharfe Kanten“ in „Festlegungen dieses Plans“; je Fläche `face_geom` + `face_polys` einmal, Innen-Prüfung über `point_in_face_at`.
- [ ] **Step 4:** Tests grün; `cargo test -p planora-kernel`, `cargo test -p planora-step --test min_radius_step` grün.
- [ ] **Step 5:** Commit „Krümmung Task 2: Kleinster Radius und scharfe Kanten“.

### Task 3: Krümmungskarte und Minimalradius im Dokument (planora-feature, Rückgängig-Texte)

**Files:**
- Modify: `crates/planora-feature/src/analyses.rs`, `crates/planora-feature/src/lib.rs` (pub use)
- Modify (erschöpfende `match`): `crates/planora-app/src/section_analysis.rs:159,343` (`=> None`), `crates/planora-app/src/history.rs:356` (Größe wie Zebra), `crates/planora-app/src/undo_labels.rs` (`AnalysisArt::Curvature`, `AnalysisArt::MinRadius`), `crates/planora-app/src/browser.rs:2673` und `crates/planora-app/src/properties.rs:133` (vorläufig: Zeile wie Zebra ohne eigenes Symbol bzw. nur Name; fertig in Task 10/11)
- Modify: `de.ftl`/`en.ftl`: `analysis-curvature-name`, `analysis-min-radius-name` (siehe Festlegungen), `undo-curvature-add` „Krümmungskarte anlegen“/„Create curvature map“, `undo-curvature-edit` „Krümmungskarte bearbeiten“/„Edit curvature map“, `undo-min-radius-add` „Minimalradius-Analyse anlegen“/„Create minimum radius analysis“, `undo-min-radius-edit` „Minimalradius-Analyse bearbeiten“/„Edit minimum radius analysis“
- Test: `crates/planora-feature/tests/curvature_analysis.rs` (die Rückgängig-Texte prüfen die Fenster-Tests in Task 10/11)

**Interfaces:**
- Produces (in `analyses.rs`, re-exportiert):
  - `pub const CURVATURE_SCALE_MAX: u32 = 100; CURVATURE_SCALE_DEFAULT: u32 = 50; CURVATURE_LIMIT_DEFAULT: f64 = 0.1; MIN_RADIUS_DEFAULT_MM: f64 = 1.0; TOOL_RADIUS_DEFAULT_MM: f64 = 25.0; ANALYSIS_VALUE_MIN: f64 = 1e-6; ANALYSIS_VALUE_MAX: f64 = 1e6;` (Deckkraft über die vorhandenen `ZEBRA_OPACITY_MAX`/`ZEBRA_OPACITY_DEFAULT`)
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum CurvatureKind { #[default] Gauss, PrincipalMin, PrincipalMax }`
  - `#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)] pub enum CurvatureStyle { #[default] Smooth, Bands }`
  - `#[derive(Clone, Debug, PartialEq)] pub struct CurvatureDef { pub bodies: Vec<BodyKey>, pub kind: CurvatureKind, pub style: CurvatureStyle, pub scale: u32, pub upper_limit: f64, pub lower_limit: f64, pub opacity_pct: u32, pub high_quality: bool }` (`upper_limit` = Höchstgrenze für `PrincipalMin`, `lower_limit` = Mindestgrenze für `PrincipalMax`, beide 1/mm, immer gespeichert); `CurvatureDef::new(bodies) -> CurvatureDef`, `pub fn is_valid(&self) -> bool`
  - `#[derive(Clone, Debug, PartialEq)] pub struct MinRadiusDef { pub bodies: Vec<BodyKey>, pub tool_radius_mm: f64, pub min_radius_mm: f64, pub opacity_pct: u32, pub sharp_edges: bool }`; `MinRadiusDef::new(bodies)`, `pub fn is_valid(&self) -> bool`
  - `AnalysisKind::Curvature(CurvatureDef)`, `AnalysisKind::MinRadius(MinRadiusDef)`
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub enum SurfaceRef<'a> { Zebra(&'a ZebraDef), Curvature(&'a CurvatureDef), MinRadius(&'a MinRadiusDef) }` mit `pub fn bodies(self) -> &'a [BodyKey]`
  - `Analysis::curvature(&self) -> Option<&CurvatureDef>`, `Analysis::min_radius(&self) -> Option<&MinRadiusDef>`, `Analysis::surface(&self) -> Option<SurfaceRef<'_>>` (Zebra, Krümmung, Minimalradius). `bodies()` bleibt nur Schwerpunkt.
  - `Document::add_curvature(&mut self, def: CurvatureDef) -> u32`, `edit_curvature(&mut self, id: u32, def: CurvatureDef)`, `add_min_radius(&mut self, def: MinRadiusDef) -> u32`, `edit_min_radius(&mut self, id: u32, def: MinRadiusDef)` – wie `add_zebra`/`edit_zebra`.
  - In `undo_labels.rs`: `AnalysisArt::Curvature`, `AnalysisArt::MinRadius`; Anlegen/Bearbeiten mit den neuen Texten, Umbenennen/Auge/Löschen allgemein.

- [ ] **Step 1: Tests schreiben**
  - `curvature_defaults_match_spec`: `CurvatureDef::new` → Gauss, Smooth, 50, 0.1, 0.1, 100, false; `min_radius_defaults_match_spec`: 25.0, 1.0, 100, false.
  - `add_uses_shared_counter_and_names`: Zebra (1), Krümmung (2), Minimalradius (3) → Namen `tr!("analysis-curvature-name", n = 2)`, `tr!("analysis-min-radius-name", n = 3)`, sichtbar, je `edit_count` +1, `model_edit_count` gleich; doppelte Körper einmal.
  - `invalid_values_are_refused`: Skala 101; Grenze 0, −0.1, NaN, ∞, 2e6; Deckkraft 101; Werkzeugradius 0; Minimalradius 2 bei Werkzeugradius 1; Minimalradius 1e-7 → `add_*` liefert 0, `edit_*` ändert nichts.
  - `min_radius_equal_to_tool_is_valid`: beide 5.0 → gültig.
  - `edit_is_one_step_and_same_def_is_none`; `edit_of_other_kind_is_ignored` (`edit_curvature` auf eine Zebra-Kennung ändert nichts).
  - `surface_ref_covers_all_colouring_kinds`: `surface()` bei Zebra/Krümmung/Minimalradius `Some` mit richtigen Körpern, bei Schwerpunkt/Querschnitt `None`; `bodies()` bei den neuen leer, `is_center_of_mass()` falsch.
  - `snapshot_with_invalid_curvature_is_rejected` (`check_analyses`).
- [ ] **Step 2:** `cargo test -p planora-feature --test curvature_analysis` → FAIL.
- [ ] **Step 3: Umsetzen.** `is_valid`: Werte endlich, in `[ANALYSIS_VALUE_MIN, ANALYSIS_VALUE_MAX]`, Skala ≤ 100, Deckkraft ≤ 100, `min_radius_mm ≤ tool_radius_mm`, Körperzahl ≤ `MAX_ANALYSIS_BODIES`; `check_analyses` bekommt beide Arme.
- [ ] **Step 4:** Tests grün; `cargo test -p planora-feature`, `-p planora-i18n`; `cargo check --workspace --all-targets`; `cargo test -p planora-app --lib`.
- [ ] **Step 5:** Commit „Krümmung Task 3: Analysen im Dokument“.

### Task 4: Dateiformat 31 (planora-project)

**Files:**
- Modify: `crates/planora-project/src/format.rs` (`KruemmungDto`, `KruemmungArtDto`, `MinimalradiusDto`, Felder `kruemmungen`, `minimalradien`, `de_kruemmungen`, `de_minimalradien`), `crates/planora-project/src/convert.rs` (`FORMAT_VERSION = 31`, `format_with`, Schreiben, Lesen, Mischen nach Kennung über alle fünf Listen, Prüfungen)
- Modify: alle 21 Tests mit `assert_eq!(FORMAT_VERSION, 30)` auf 31 (`grep -rn "FORMAT_VERSION, 30" crates`)
- Modify: `de.ftl`/`en.ftl`: `proj-l-material-curvatures = Krümmungskarten`/`curvature maps`, `proj-l-material-min-radii = Minimalradius-Analysen`/`minimum radius analyses`, `proj-curvature-bad = Die Krümmungskarte „{ $name }“ hat ungültige Werte.`/`The curvature map “{ $name }” has invalid values.`, `proj-min-radius-bad = Die Minimalradius-Analyse „{ $name }“ hat ungültige Werte.`/`The minimum radius analysis “{ $name }” has invalid values.`
- Test: `crates/planora-project/tests/format_31.rs`

**Interfaces:**
- Consumes: Task 3 (`CurvatureDef`, `MinRadiusDef`, `CurvatureKind`, `CurvatureStyle`, `Analysis::{curvature, min_radius}`).
- Produces:
  - `#[derive(Default)] #[serde(rename_all = "lowercase")] pub enum KruemmungArtDto { #[default] Gauss, Minimum, Maximum }`
  - `pub struct KruemmungDto { pub kennung: u64, pub name: String, #[serde(default, skip_serializing_if = "is_false")] pub aus: bool, #[serde(default, deserialize_with = "de_analysis_bodies")] pub koerper: Vec<[u64; 2]>, #[serde(default, skip_serializing_if = "is_gauss")] pub art: KruemmungArtDto, #[serde(default, skip_serializing_if = "is_false")] pub baender: bool, pub skala: u32, pub hoechstgrenze: f64, pub mindestgrenze: f64, pub deckkraft: u32, #[serde(default, skip_serializing_if = "is_false")] pub hohe_qualitaet: bool }`
  - `pub struct MinimalradiusDto { pub kennung: u64, pub name: String, #[serde(default, skip_serializing_if = "is_false")] pub aus: bool, #[serde(default, deserialize_with = "de_analysis_bodies")] pub koerper: Vec<[u64; 2]>, pub werkzeugradius: f64, pub minimalradius: f64, pub deckkraft: u32, #[serde(default, skip_serializing_if = "is_false")] pub scharfe_kanten: bool }`
  - `MaterialienDto::kruemmungen: Vec<KruemmungDto>`, `MaterialienDto::minimalradien: Vec<MinimalradiusDto>`, je `#[serde(default, skip_serializing_if = "Vec::is_empty", deserialize_with = …)]` mit Grenze `MAX_FILE_ANALYSES`.

- [ ] **Step 1: Tests schreiben**
  - `newest_format_is_31`.
  - `curvature_document_is_format_31` und `min_radius_document_is_format_31`: je eine Analyse → `required_format == 31`, eigener Listeneintrag, kein `analysen`-/`zebras`-Eintrag; Vorgaben schreiben weder `art`, `baender`, `hohe_qualitaet`, `scharfe_kanten` noch `aus`.
  - `round_trip_keeps_all_fields`: Vorgaben und abweichend (`PrincipalMax`, Bänder, Skala 7, Grenzen 0.25/0.03, Deckkraft 40, hohe Qualität, ausgeblendet, umbenannt; Minimalradius 3/0.5/60/Kanten an) → `decode == snap.materials`, erneutes `encode` byte-gleich.
  - `mixed_kinds_keep_creation_order`: Schwerpunkt, Zebra, Krümmung, Querschnitt, Minimalradius, Krümmung → Kennungen 1–6, Reihenfolge und Arten gleich, `next_analysis == 7`.
  - `format_30_text_stays_30`: Text aus `format_30.rs` lädt und schreibt sich byte-gleich als Format 30.
  - `bad_values_are_rejected`: `skala` 101, `hoechstgrenze` 0, `mindestgrenze` −1, `werkzeugradius` 0, `minimalradius` > `werkzeugradius`, `deckkraft` 101, `art` „sattel“ → `ProjectError` mit dem Namen der Analyse.
  - `curvature_id_clashing_with_zebra_is_rejected`.
- [ ] **Step 2:** `cargo test -p planora-project --test format_31` → FAIL.
- [ ] **Step 3: Umsetzen.** `format_with`: Krümmung oder Minimalradius vorhanden → 31 (vor der 30er-Regel; Kommentar ergänzen). Gesamtzahl und Einmaligkeit der Kennungen über alle fünf Listen; Mischen wie 10e (Kopf mit kleinster `kennung`). Laden prüft mit `is_valid` (Task 3), Fehler `proj-curvature-bad`/`proj-min-radius-bad`.
- [ ] **Step 4:** Tests grün; `cargo test -p planora-project` grün (alte Fixtures byte-gleich).
- [ ] **Step 5:** Commit „Krümmung Task 4: Dateiformat 31“.

### Task 5: Krümmung je Pixel auf der GPU (planora-render)

**Files:**
- Create: `crates/planora-render/src/analysis_params.wgsl` (`struct AnalysisParams` aus `stripes.wgsl` hierher, `struct CurvEval`, `SUBSAMPLE_OFFSETS`), `crates/planora-render/tests/probe_curvature.wgsl`
- Modify: `crates/planora-render/src/surface_eval.wgsl`, `surface_stub.wgsl`, `stripes.wgsl` (Struktur entfernt, Unterpunkte über `SUBSAMPLE_OFFSETS`), `crates/planora-render/src/analysis.rs` (`ANALYSIS_PARAMS_WGSL`, Zusammensetzung, `degenerate_curvature_faces`), `crates/planora-render/tests/zebra_stripes.rs` und `analysis_shader.rs` (Zusammensetzung mit `ANALYSIS_PARAMS_WGSL`)
- Test: `crates/planora-render/tests/analysis_gpu.rs`, `analysis_shader.rs`, `analysis_scene.rs`

**Interfaces:**
- Consumes: Task 1 (`Face::curvature`, `Curvature`), 10e (`GpuFace`, `gpu_face`, `build_analysis`, `AnalysisBody`, `analysis_common::{gpu, run_compute, storage_entry}`).
- Produces:
  - Rust: `pub const ANALYSIS_PARAMS_WGSL: &str = include_str!("analysis_params.wgsl");`; `analysis_shader_source(exact)` = `COMMON_WGSL` + `ANALYSIS_PARAMS_WGSL` + Flächenmodul + `STRIPES_WGSL` + `ANALYSIS_WGSL`; `pub fn degenerate_curvature_faces(body: &AnalysisBody<'_>) -> usize` (Flächen, deren `Face::curvature` an mindestens einem ihrer Netz-`uvs` nicht endlich ist; Netzkörper 0).
  - WGSL `analysis_params.wgsl` (bindungsfrei): `struct AnalysisParams` (Layout unverändert), `struct CurvEval { k1: f32, k2: f32, gauss: f32, valid: bool }`, `const SUBSAMPLE_OFFSETS = array<vec2<f32>, 4>(vec2(-0.125, -0.375), vec2(0.375, -0.125), vec2(0.125, 0.375), vec2(-0.375, 0.125));`.
  - WGSL `surface_eval.wgsl`: `struct Basis2 { n: array<f32, 8>, d: array<f32, 8>, dd: array<f32, 8> }`, `fn basis_d2(off: u32, span: u32, p: u32, t: f32) -> Basis2` (Piegl/Tiller A2.3 bis zur 2. Ableitung; `basis_d1` ruft sie auf, keine zweite Kopie des Dreiecksverfahrens), `struct SurfEval2 { e: SurfEval, suu: vec3<f32>, suv: vec3<f32>, svv: vec3<f32> }`, `fn nurbs_eval2(f: GpuFace, uv: vec2<f32>) -> SurfEval2`, `fn curvature_of(f: GpuFace, uv: vec2<f32>) -> CurvEval` (mit `sign`), `fn newton_steps(f: GpuFace, uv: vec2<f32>, world: vec3<f32>) -> vec2<f32>` (von `face_normal` und `face_curvature` genutzt), `fn face_curvature_raw(face: u32, uv: vec2<f32>) -> CurvEval`, `fn face_curvature(face: u32, uv: vec2<f32>, world: vec3<f32>) -> CurvEval`.
  - WGSL `surface_stub.wgsl`: zusätzlich `fn face_curvature(face: u32, uv: vec2<f32>, world: vec3<f32>) -> CurvEval` mit `valid = false`.
  - WGSL `probe_curvature.wgsl`: `struct CurvQuery { face: u32, newton: u32, uv: vec2<f32>, world: vec4<f32> }`, `cs_curvature` schreibt `[k1, k2, gauss, valid ? 1 : 0]`.

- [ ] **Step 1: Tests schreiben**
  - `analysis_gpu.rs` (GPU, Überspringen nur mit `PLANORA_NO_GPU=1`):
    - `exact_curvature_matches_kernel_on_all_kinds`: Ebene, Zylinder, Kegel (Steigung 0,3), Kugel, Torus R 20 r 5 (v über ganz [−π, π]) im schrägen Rahmen, je `same_sense` wahr und falsch; rationale NURBS-Kugel r 10 (|Breite| ≤ 1,2) und bikubische NURBS mit dreifachem Innenknoten (Raster bei `(i + 0.5)/6`, trifft den Knoten nicht). Bezug `face.curvature(u, v)`. Je `k1`, `k2`: `|gpu − ref| ≤ 1e-3 · max(|k1_ref|, |k2_ref|)`, `|K_gpu − K_ref| ≤ 2e-3 · max(|k1|, |k2|)²`; Ebene exakt 0. (Torus: `cos` mit 2⁻¹¹ absolut ergibt ≤ 2,2e-4 relativ, unter der Schranke.) Hält die Schranke an einzelnen NURBS-Punkten nachweislich nicht, gilt die Ausnahmeregel aus 10e Task 5 (benannte Liste mit Messwert · 1,5, Punkt nach `offene-punkte.md`).
    - `curvature_signs_are_pinned` (Review Focus 1): Kugel außen `k1, k2 > 0`; dieselbe Fläche `sign −1` → beide < 0; Torus `v = π` → `k1 > 0 > k2`, `gauss < 0`; Zylinder `k2 == 0`, `gauss == 0`; schlägt bei vertauschtem Vorzeichen oder vertauschtem `k1`/`k2` fehl.
    - `analytic_sphere_pole_is_valid` (Review Focus 2): Kugel bei `v = ±π/2` und `±(π/2 − 1e-4)` → `valid`, `k1 = k2 = 1/r` relativ 1e-3.
    - `degenerate_points_are_invalid` (Review Focus 2): NURBS-Kugel am Pol, Kegel bei `ρ = 0`, `FACE_MESH`, Flächenindex hinter der Tabelle → `valid == 0`.
    - `newton_reaches_the_true_point`: Torus- und NURBS-Kugel-Netz (Sehne 0,05) über `build_analysis`, Kantenmitten wie `newton_steps_remove_chord_error` → mit Newton Schranke wie oben gegen `curvature` an `surface.project(world)`.
    - `stub_curvature_is_invalid`: Probe mit `SURFACE_STUB_WGSL` → alle `valid == 0`.
  - `analysis_shader.rs` (naga): `surface_and_probe_are_valid_wgsl` (`ANALYSIS_PARAMS_WGSL + SURFACE_EVAL_WGSL + probe_curvature.wgsl`, ebenso mit Stub), `params_match_wgsl_layout` jetzt gegen `ANALYSIS_PARAMS_WGSL`, `params_module_has_no_globals`, `subsample_offsets_exist_once` (Literal `-0.375` nur in `analysis_params.wgsl`).
  - `analysis_scene.rs`: `degenerate_curvature_faces_counts_poles_and_apex`: NURBS-Kugel → 1, `make_cone` (Spitze) → 1, analytische Kugel, Zylinder, Quader → 0, Netzkörper → 0.
  - Bestehende Zebra-Tests (`zebra_stripes.rs`, `exact_normals_match_kernel_on_all_kinds`, `newton_steps_remove_chord_error`) bleiben grün.
- [ ] **Step 2:** `cargo test -p planora-render --test analysis_gpu --test analysis_shader --test analysis_scene` → FAIL.
- [ ] **Step 3: Umsetzen.** Analytisch geschlossen (Festlegungen), dann `sign`. NURBS rational zweiter Ordnung (`w`-Anteil von `A`):

  ```text
  S    = A.xyz / w
  S_u  = (A_u.xyz − w_u·S) / w,                S_v analog
  S_uu = (A_uu.xyz − 2·w_u·S_u − w_uu·S) / w,  S_vv analog
  S_uv = (A_uv.xyz − w_u·S_v − w_v·S_u − w_uv·S) / w
  ```
  dann Pol-/Winkeltest wie `normal_of`, Grundformen und `k1,2` wie im Kernel; nicht endlich → `valid = false`.
- [ ] **Step 4:** Tests grün unter Windows (GPU-Test läuft wirklich); `cargo test -p planora-render` grün.
- [ ] **Step 5:** Commit „Krümmung Task 5: Krümmung je Pixel auf der GPU“.

### Task 6: Farben und Analyse-Shader (planora-render)

**Files:**
- Create: `crates/planora-render/src/curvature.wgsl` (bindungsfrei), `crates/planora-render/tests/probe_curvature_colors.wgsl`
- Modify: `crates/planora-render/src/analysis.rs` (Konstanten, `CurvatureMode`, `CurvatureLook`, `AnalysisParams::curvature`, `gauss_factor`, Zusammensetzung), `crates/planora-render/src/analysis.wgsl` (`fs_analysis` verzweigt), `crates/planora-render/src/gpu.rs` (`TOO_LARGE_WARNING` „Surface analysis …“)
- Test: `crates/planora-render/tests/curvature_colors.rs` (GPU), `analysis_shader.rs` (naga), `analysis_pipeline.rs` (rein)

**Interfaces:**
- Consumes: Task 5 (`CurvEval`, `face_curvature`, `SUBSAMPLE_OFFSETS`, `ANALYSIS_PARAMS_WGSL`).
- Produces (in `analysis.rs`):
  - `pub const ANALYSIS_GAUSS: f32 = 1.0; ANALYSIS_PRINCIPAL_MIN: f32 = 2.0; ANALYSIS_PRINCIPAL_MAX: f32 = 3.0; ANALYSIS_MIN_RADIUS: f32 = 4.0;`
  - `pub const CURVATURE_PALETTE: [[f32; 3]; 7]` (violett … rot, Werte siehe Festlegungen), `pub const CURVATURE_GREY: [f32; 3] = [0.5, 0.5, 0.5]; pub const ANALYSIS_LIGHT: f32 = 0.5; pub const SHARP_EDGE_COLOR: [f32; 4] = [0.90, 0.10, 0.10, 1.0];`
  - `pub const CURVATURE_WGSL: &str = include_str!("curvature.wgsl");`; `analysis_shader_source(exact)` = `COMMON_WGSL` + `ANALYSIS_PARAMS_WGSL` + Flächenmodul + `STRIPES_WGSL` + `CURVATURE_WGSL` + `ANALYSIS_WGSL`
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub enum CurvatureMode { Gauss { bands: bool, factor: f32 }, PrincipalMin { limit: f32 }, PrincipalMax { limit: f32 }, MinRadius { min_radius: f32, tool_radius: f32 } }`
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub struct CurvatureLook { pub mode: CurvatureMode, pub opacity: f32, pub high_quality: bool }`
  - `impl AnalysisParams { pub fn curvature(look: &CurvatureLook) -> AnalysisParams }` (Layout siehe Festlegungen; `MinRadius` setzt `flags[0] = 0`)
  - `pub fn gauss_factor(reference_length: f64, scale: u32) -> f32` (`L² · 10^((scale − 50)/25)`, f64 gerechnet)
  - WGSL `curvature.wgsl`: `const CURVATURE_PALETTE = array<vec3<f32>, 7>(…)`, `const CURVATURE_GREY`, `fn gauss_c(k: f32, factor: f32) -> f32`, `fn palette_smooth(c: f32) -> vec3<f32>`, `fn palette_bands(c: f32) -> vec3<f32>`, `fn traffic(t: f32) -> vec3<f32>` (grün → gelb bei 0,5 → rot ab 1, geklemmt), `fn min_radius_rgb(kmax: f32, inv_min: f32, inv_tool: f32) -> vec3<f32>` (`kmax > inv_min` rot, sonst `kmax > inv_tool` gelb, sonst grün), `fn curvature_rgb(c: CurvEval, p: AnalysisParams) -> vec3<f32>` (ungültig oder nicht endlich → grau; sonst nach `p.mode.x`).
  - WGSL `analysis.wgsl`: `fn curvature_pixel(face: u32, uv: vec2<f32>, world: vec3<f32>, uv_dx: vec2<f32>, uv_dy: vec2<f32>, w_dx: vec3<f32>, w_dy: vec3<f32>, p: AnalysisParams) -> vec3<f32>` (hohe Qualität: Mittel über `SUBSAMPLE_OFFSETS`).
  - WGSL `probe_curvature_colors.wgsl`: `struct ColorQuery { k1: f32, k2: f32, gauss: f32, valid: u32 }`, Gruppe 0: `params: array<AnalysisParams>` (je Anfrage), `queries`, `out: array<vec4<f32>>`; `cs_colors` schreibt `[rgb, gauss_c(gauss, p.mode.z)]`.

- [ ] **Step 1: Tests schreiben**
  - `curvature_colors.rs` (GPU; Farbschranke 5e-3 wegen `atan` 4096 ULP, Eingaben ≥ 0,01 von Stufengrenzen):
    - `gauss_smooth_hits_palette_stops`: Faktor 1, `K = tan(c·π/2)` für `c = −1 + i/3` (Ränder als ±0,999) → `CURVATURE_PALETTE[i]`; Mitte zwischen zwei Stützstellen = Mittel der beiden.
    - `gauss_zero_is_green_for_any_factor`: `K = 0` bei Faktor 1e-6, 1, 1e6 → grün (1e-6).
    - `gauss_sign_picks_side`: `K = +1` → Index ≥ 4 (gelb/orange/rot-Seite: `r > b`), `K = −1` → `b > r`; Faktor aus `gauss_factor(10, 50)` → `c == (2/π)·atan(100·K)` (1e-3).
    - `bands_are_seven_hard_steps`: `c` in 2 000 Schritten über [−0,999; 0,999] → genau 7 verschiedene Farben in Palettenfolge, Wechsel bei `c = −1 + 2j/7` (±2e-3); glatt an denselben Stellen > 7 Farben.
    - `principal_uses_magnitudes`: `k1 = 0.3`, `k2 = −0.05`, Grenze 0,1 → Minimum gelb (`a = Grenze/2`), Maximum rot; mit `k1 = 0.05`, `k2 = −0.3` ebenso.
    - `principal_ramp_points`: `a = 0 / 0.025 / 0.05 / 0.1 / 0.2` → grün / Mitte grün–gelb / gelb / rot / rot.
    - `min_radius_three_colors_with_exact_boundaries`: `inv_min = 0.5`, `inv_tool = 0.25`: `kmax 0.6` rot, `0.5` gelb (R = Minimalradius), `0.3` gelb, `0.25` grün (R = Werkzeugradius), `0` grün; konkav `k2 = −0.6` rot.
    - `invalid_or_nan_is_grey` (Review Focus 2): `valid = 0` in allen vier Arten → `CURVATURE_GREY`; `valid = 1` mit `k1 = NaN` → grau.
  - `analysis_pipeline.rs` (rein): `gauss_factor_follows_scale`: `gauss_factor(10, 50) == 100`, `(10, 75) == 1000`, `(10, 0) == 0.01`, `(10, 100) == 10 000` (relativ 1e-6); `curvature_params_layout`: Gauß/Bänder → `mode == [1, 1, factor, op]`, Minimum/Maximum → `[2|3, 0, limit, op]`, Minimalradius 2/4 mm → `[4, 0.5, 0.25, op]`, `flags[0] == 0`; Zebra-Parameter unverändert.
  - `analysis_shader.rs`: `analysis_shaders_are_valid_wgsl` (beide Zusammensetzungen und `ANALYSIS_PARAMS_WGSL + SURFACE_STUB_WGSL + CURVATURE_WGSL + probe_curvature_colors.wgsl`), `curvature_module_has_no_globals`, `colors_match_cpu` (`CURVATURE_WGSL` enthält die Palette, `CURVATURE_GREY` und `ANALYSIS_LIGHT` als Text aus den Rust-Konstanten), `faces_and_analysis_share_clipped` erweitert: Krümmungszweig liegt hinter `clipped(input.world)`/`discard`, `dpdx(input.world)`, `dpdx(input.uv)` stehen vor `discard`.
  - `too_large_is_reported_once_per_geometry` (in `gpu.rs`) mit neuem Text grün.
- [ ] **Step 2:** `cargo test -p planora-render --test curvature_colors --test analysis_shader --test analysis_pipeline` → FAIL.
- [ ] **Step 3: Umsetzen.** `fs_analysis`: Ableitungen von `r`, `s`, `world`, `uv` zuerst, dann `clipped`/`discard`, dann `shaded = lit(body)`; `mode.x < 0.5` Zebra wie bisher, sonst `a = curvature_pixel(…)`, `rgb = mix(shaded, mix(a, lit(a, 0.0, n, world), ANALYSIS_LIGHT), p.mode.w)`; Auswahlton darüber wie Zebra.
- [ ] **Step 4:** Tests grün unter Windows; `cargo test -p planora-render` grün; `cargo check --workspace --all-targets`.
- [ ] **Step 5:** Commit „Krümmung Task 6: Farben und Analyse-Shader“.

### Task 7: Gemeinsame Zuordnung, Vorschau und Parameter (planora-app)

**Files:**
- Create: `crates/planora-app/src/curvature_map.rs` (Vorschau-Typen, Bezugslänge, Looks)
- Modify: `crates/planora-app/src/zebra.rs` (Zuordnung über `Analysis::surface`, `active_preview`, `params_for`, Protokoll), `crates/planora-app/src/state.rs` (Felder), `crates/planora-app/src/lib.rs`
- Test: `crates/planora-app/tests/curvature_view.rs`; `tests/zebra_view.rs` (Text der Platz-Meldung)

**Interfaces:**
- Consumes: Task 3 (`SurfaceRef`, `CurvatureDef`, `MinRadiusDef`, `Analysis::surface`), Task 5 (`degenerate_curvature_faces`), Task 6 (`CurvatureLook`, `CurvatureMode`, `AnalysisParams::curvature`, `gauss_factor`).
- Produces:
  - In `curvature_map.rs`: `#[derive(Clone, Debug, PartialEq)] pub struct CurvaturePreview { pub editing: Option<u32>, pub def: CurvatureDef }`, `#[derive(Clone, Debug, PartialEq)] pub struct MinRadiusPreview { pub editing: Option<u32>, pub def: MinRadiusDef }`, `pub fn reference_length(state: &AppState, bodies: &[BodyKey]) -> f64` (Diagonale der vereinigten `Body::bounds` der vorhandenen Körper; keine → 0), `pub fn curvature_look(state: &AppState, def: &CurvatureDef) -> CurvatureLook`, `pub fn min_radius_look(def: &MinRadiusDef) -> CurvatureLook`.
  - `AppState::curvature_preview: Option<CurvaturePreview>`, `AppState::min_radius_preview: Option<MinRadiusPreview>`.
  - In `zebra.rs`: `pub fn active_preview(state: &AppState) -> Option<(Option<u32>, SurfaceRef<'_>)>` (erste gesetzte von Zebra-, Krümmungs-, Minimalradius-Vorschau; `debug_assert!` höchstens eine), `assignment` über alle Analysen mit `surface()`, `fn params_for(state: &AppState, owner: Owner, camera: &OrbitCamera) -> AnalysisParams`, `has_warning`/`row_hint` für alle drei Arten; `Logged::degenerate_faces`.

- [ ] **Step 1: Tests schreiben** (`App::cubes`-Muster aus `tests/center_of_mass.rs`)
  - `visible_curvature_puts_its_bodies_into_the_analysis`: Krümmung auf Würfel A → `zebra::draw` mit A, `params[slot].mode[0] == ANALYSIS_GAUSS`, `mode[2] == gauss_factor(L_A, 50)`.
  - `reference_length_follows_selection_and_geometry`: Analyse über A und B → `L` = Diagonale der gemeinsamen Hülle; B aus der Auswahl → `L_A`; A vergrößern (Feature ändern) → neuer Wert; nur andere Analysen ändern `L` nicht.
  - `newest_wins_across_kinds`: Zebra (1) auf A, B; Krümmung (2) auf B; Minimalradius (3) auf A → A gehört 3, B gehört 2; 3 ausblenden → A Zebra.
  - `preview_of_each_dialog_wins`: neue Krümmungsvorschau auf A schlägt Analyse 3; Vorschau mit `editing = Some(2)` hat das Alter von 2.
  - `more_than_32_mixed_analyses_keep_the_newest`: 20 Zebras und 20 Krümmungen, je eigener Körper → 32 Plätze, die 8 ältesten Körper normal (nicht in `data.bodies`), Protokoll einmal `"Surface analysis: 8 analyses exceed the 32 slots; the oldest are not shown"`.
  - `min_radius_params_hold_inverse_radii`: 1/25 → `mode == [4, 1.0, 0.04, 1.0]`.
  - `mesh_body_stays_in_the_analysis`: Netzkörper in einer Krümmung → in `data.bodies` (wird grau gezeichnet, nicht unsichtbar), `analysed_for_paint` überspringt ihn nur bei hochgeladener Analyse.
  - `degenerate_faces_are_logged_once`: Körper mit Kegelspitze (Kegel wie in vorhandenen App-Tests, `grep -rn "Cone" crates/planora-app/tests`) in einer Krümmung → genau ein `diag::info` `"Curvature analysis: 1 faces have degenerate points drawn grey"`; zweiter `sync` ohne Änderung kein weiterer; als Zebra-Analyse nie.
  - `deleted_body_is_skipped_and_warns_when_none_left` und `rolled_back_body_is_skipped` für Krümmung und Minimalradius (Muster `zebra_view.rs`).
  - `zebra_view.rs` bleibt grün (Platz-Meldung mit neuem Text).
- [ ] **Step 2:** `cargo test -p planora-app --test curvature_view` → FAIL.
- [ ] **Step 3: Umsetzen.** `Owner` bleibt; `def_of` liefert `SurfaceRef`; `draw` baut je Platz `params_for`. `rebuild` zählt `degenerate_curvature_faces` nur für Körper, deren Besitzer Krümmung oder Minimalradius ist; `log_changes` meldet bei geänderter Zahl.
- [ ] **Step 4:** Tests grün; `cargo test -p planora-app` grün.
- [ ] **Step 5:** Commit „Krümmung Task 7: Gemeinsame Zuordnung der Flächenanalysen“.

### Task 8: Kleinster Radius im Hintergrund (planora-app)

**Files:**
- Create: `crates/planora-app/src/min_radius_cache.rs`
- Modify: `crates/planora-app/src/state.rs` (`min_radius_cache: MinRadiusCache`), `crates/planora-app/src/viewport.rs` (je Bild `min_radius_cache::update` vor `zebra::sync`, neu zeichnen solange `true`), `crates/planora-app/src/lib.rs`, `de.ftl`/`en.ftl` (`min-radius-computing = wird berechnet …`/`computing …`)
- Test: `crates/planora-app/tests/min_radius_view.rs`

**Interfaces:**
- Consumes: Task 2 (`min_radius`, `MinRadius`, `Cancelled`), Task 3 (`MinRadiusDef`, `Analysis::min_radius`), Task 7 (`MinRadiusPreview`), `jobs::{Job, Poll}`.
- Produces:
  - `#[derive(Clone, Copy, Debug, PartialEq)] pub enum RadiusStatus { NoBodies, Computing, Flat, Radius(f64) }`
  - `#[derive(Default)] pub struct MinRadiusCache { … }` (je `(BodyKey, bodies_revision)` Auftrag oder Ergebnis)
  - `pub fn update(state: &mut AppState) -> bool`, `pub fn status(state: &AppState, bodies: &[BodyKey]) -> RadiusStatus`, `pub fn settle(state: &mut AppState)` (für Tests), `pub fn radius_text(status: RadiusStatus) -> String` (`fmt_len` / „–“ bei `Flat` und `NoBodies` / `tr!("min-radius-computing")`)

- [ ] **Step 1: Tests schreiben**
  - `status_computes_then_reports_radius`: Zylinder r 5 in einer Minimalradius-Analyse → `Computing`, nach `settle` `Radius(5.0)` (1e-9); `radius_text` == `fmt_len(5.0)`.
  - `planar_bodies_report_flat`: Würfel → `Flat`, Text „–“.
  - `several_bodies_take_the_minimum`: Zylinder r 5 und r 2 → `Radius(2.0)`.
  - `no_bodies_left`: Körper gelöscht → `NoBodies`.
  - `geometry_change_discards_old_result`: Radius des Zylinders auf 3 ändern → `Computing`, dann `3.0`, nie das alte 5 (veraltetes Ergebnis verworfen).
  - `unused_jobs_are_cancelled`: Vorschau weg, keine Analyse mehr → Cache leer, laufender Auftrag abgebrochen (`Job::fraction` egal; Eintrag fehlt).
  - `hidden_analysis_is_still_computed`: ausgeblendete Minimalradius-Analyse → `settle` liefert einen Wert (für die Eigenschaften).
- [ ] **Step 2:** `cargo test -p planora-app --test min_radius_view` → FAIL.
- [ ] **Step 3: Umsetzen** nach „Kleinster Radius in der App“ (Festlegungen), Muster `section_cache.rs` (Kopie des Körpers im Auftrag, Schlüsselvergleich, `settle` über blockierendes `fetch`); Netzkörper zählen nicht (keine Fläche); Abbruch über `Progress::is_cancelled`.
- [ ] **Step 4:** Tests grün; `cargo test -p planora-app` grün.
- [ ] **Step 5:** Commit „Krümmung Task 8: Kleinster Radius im Hintergrund“.

### Task 9: Scharfe Kanten rot (planora-render, planora-app)

**Files:**
- Modify: `crates/planora-render/src/scene.rs` (`BodyStyle::edges`, Farbregel in `build_scene_styled`; `layered`/`dimmed` übernehmen das Feld), alle Struktur-Literale von `BodyStyle` (`grep -rn "BodyStyle {" crates`)
- Create: `crates/planora-app/src/sharp_edges.rs`
- Modify: `crates/planora-app/src/state.rs` (Feld `sharp_edges`, `body_styles` füllt `edges`), `crates/planora-app/src/viewport.rs` (je Bild `sharp_edges::sync` vor `sync_scene_styles`), `crates/planora-app/src/lib.rs`
- Test: `crates/planora-render/tests/scene_style.rs`, `crates/planora-app/tests/min_radius_view.rs`

**Interfaces:**
- Consumes: Task 2 (`sharp_edges`), Task 6 (`SHARP_EDGE_COLOR`), Task 7 (`zebra::assignment`, `Owner`, `active_preview`).
- Produces:
  - `BodyStyle::edges: Vec<(Id<Edge>, [f32; 4])>` (Kantenfarbe je Kante; Auswahl, Markierung, Hover gehen vor; `Default` leer).
  - In `sharp_edges.rs`: `#[derive(Debug, Default, PartialEq)] pub struct SharpEdges { pub revision: u64, pub bodies: Vec<(usize, Vec<Id<Edge>>)> }`, `pub fn wanted(state: &AppState) -> Vec<usize>` (Körper, deren Besitzer laut Zuordnung eine Minimalradius-Analyse oder -Vorschau mit `sharp_edges` ist, nicht ausgeblendet), `pub fn sync(state: &mut AppState)` (Kantenlisten je `(bodies_revision, Körper)` zwischengespeichert; bei Änderung `rebuild_scene`).

- [ ] **Step 1: Tests schreiben**
  - `scene_style.rs`: `edge_override_colors_the_edge`: Würfel mit `edges = [(e, SHARP_EDGE_COLOR)]` → genau die Linienpunkte von `e` haben die Farbe; `selected_edge_beats_override` und `hover_beats_override`; ohne Eintrag bitgleich zu heute.
  - `min_radius_view.rs`:
    - `sharp_edges_turn_red_only_while_shown`: Würfel, Minimalradius mit Kanten an → 12 Kanten rot in `state.scene.line_vertices`; Kanten aus → keine; Analyse ausblenden → keine; neuere Zebra auf demselben Körper → keine.
    - `preview_toggles_sharp_edges`: Vorschau mit `sharp_edges = true` → rot, `false` → nicht, ohne Dokumentänderung (`edit_count` gleich).
    - `sharp_edges_do_not_touch_faces_or_radius`: Flächenfarben der Szene unverändert, `status` unverändert.
- [ ] **Step 2:** `cargo test -p planora-render --test scene_style` und `cargo test -p planora-app --test min_radius_view` → FAIL.
- [ ] **Step 3: Umsetzen.** In `build_scene_styled` Kantenfarbe: gewählt/markiert → `edge_selected`, Hover → `edge_hover`, sonst Eintrag in `style.edges`, sonst `edge_base`. `body_styles` hängt `(edge, SHARP_EDGE_COLOR)` für Körper aus `state.sharp_edges` an (auch im gedimmten Skizzenmodus unverändert rot).
- [ ] **Step 4:** Tests grün; `cargo test -p planora-render`, `cargo test -p planora-app` grün; `cargo check --workspace --all-targets`.
- [ ] **Step 5:** Commit „Krümmung Task 9: Scharfe Kanten rot“.

### Task 10: Befehl und Fenster „Krümmungskarte“, Browser, Eigenschaften

**Files:**
- Create: `crates/planora-app/src/curvature_map_dialog.rs`
- Modify: `app.rs` (Prüfen-Menü nach „Zebra-Analyse …“), `commands.rs`, `keymap/defaults.rs`, `detach/place.rs` (`"curvature_map"`), `workspace.rs` (`curvature_map_dialog`), `state.rs` (`curvature_pick: Option<ComPick>`, `curvature_edit_request: Option<u32>`), `viewport.rs` (Klicks, `pick_outlines`), `browser.rs` (`AnalysisRow::Curvature`: Symbol, Warnung, Hinweis, Bearbeiten, Körperklick), `properties.rs`, `zebra_dialog.rs`/`center_of_mass.rs`/`section_analysis.rs`/`interference.rs` (schließen sich gegenseitig, prüfen `curvature_pick`), `lib.rs`, `de.ftl`, `en.ftl`
- Test: `crates/planora-app/tests/curvature_map_dialog.rs` (ganze App bei 1920 × 1080, Muster `tests/zebra_dialog.rs`)

**Interfaces:**
- Consumes: Task 3 (`add_curvature`, `edit_curvature`, `CurvatureDef`, Enums), Task 7 (`CurvaturePreview`, `has_warning`, `row_hint`), `Workspace::analysis_exact`, `center_of_mass::ComPick`.
- Produces:
  - `#[derive(Clone, Debug, PartialEq)] pub struct CurvatureMapDialog { pub def: CurvatureDef, pub editing: Option<u32> }` mit `new(bodies: Vec<BodyKey>)`, `edit(id: u32, def: CurvatureDef)`, `toggle(&mut self, key: BodyKey)`, `can_apply(&self) -> bool`, `set_kind(&mut self, k: CurvatureKind)`, `set_style(&mut self, s: CurvatureStyle)`, `set_scale(&mut self, n: i64)` (klemmt 0–100), `set_upper_limit(&mut self, value: f64, unit: DisplayUnit)`, `set_lower_limit(&mut self, value: f64, unit: DisplayUnit)`, `set_opacity(&mut self, pct: i64)`, `set_high_quality(&mut self, on: bool)`, `apply(&self, state: &mut AppState) -> u32`.
  - `pub fn curvature_in_unit(k_per_mm: f64, unit: DisplayUnit) -> f64`, `pub fn curvature_from_unit(value: f64, unit: DisplayUnit) -> f64`, `pub fn curvature_symbol(unit: DisplayUnit) -> String` („1/mm“, „1/in“).
  - `pub fn open(ws: &mut Workspace)`, `open_edit(ws, id)`, `close(tab: &mut DocTab)`, `show_in_ws(ctx, ws)`, `pick_input(response, rect, state)`, `pick_outlines(state, rect) -> Vec<Shape>`, `paint_row_glyph(p, rect, dark)` (Farbverlauf grün–gelb–rot in drei Streifen).
  - `Action::CurvatureMap` (`"pruefen.kruemmung"`, `"action-curvature-map"`, `All`, `[]`).
  - Texte (de / en): `menu-inspect-curvature` „Krümmungskarte …“/„Curvature Map …“; `action-curvature-map` und `curvature-title` „Krümmungskarte“/„Curvature Map“; `curvature-kind` „Art“/„Type“; `curvature-gauss` „Gauß“/„Gaussian“; `curvature-principal-min` „Hauptkrümmung Minimum“/„Minimum principal curvature“; `curvature-principal-max` „Hauptkrümmung Maximum“/„Maximum principal curvature“; `curvature-style` „Darstellung“/„Display“; `curvature-smooth` „Glatt“/„Smooth“; `curvature-bands` „Bänder“/„Bands“; `curvature-scale` „Skala“/„Scale“; `curvature-upper-limit` „Höchstgrenze“/„Upper limit“; `curvature-lower-limit` „Mindestgrenze“/„Lower limit“; `analysis-opacity` „Deckkraft“/„Opacity“; `analysis-high-quality` „Hohe Qualität“/„High quality“; `curvature-unsupported` „Diese Grafikkarte unterstützt die Krümmungsanalyse nicht.“/„This graphics card does not support the curvature analysis.“; `curvature-mesh-bodies` „Netzkörper haben keine Flächengleichung und erscheinen grau.“/„Mesh bodies have no surface equation and appear grey.“; `tree-curvature-hint` „Krümmungskarte: Klick wählt sie; Doppelklick öffnet „Bearbeiten“; Rechtsklick zeigt weitere Befehle.“/sinngemäß englisch. Körperliste, OK, Abbrechen über die vorhandenen `analysis-*`/`common-cancel`.

- [ ] **Step 1: Tests schreiben**
  - `menu_opens_window_with_preselected_bodies_and_defaults`: zwei Würfel gewählt → Fenster „Krümmungskarte“ mit beiden, Gauß, Glatt, 50, Deckkraft 100, hohe Qualität aus; Höchst-/Mindestgrenze nicht sichtbar.
  - `fields_follow_the_kind`: Gauß → Darstellung und Skala sichtbar; Minimum → nur Höchstgrenze; Maximum → nur Mindestgrenze (Fenstertext).
  - `switching_kind_keeps_values_and_updates_preview` (Review Focus 3): Skala 70, Bänder; `set_kind(PrincipalMin)`, Höchstgrenze 0,2; `set_kind(PrincipalMax)`; `set_kind(Gauss)` → Skala 70 und Bänder noch da, `upper_limit == 0.2`; nach jedem Wechsel im selben Bild `zebra::draw` → `mode[0]` der neuen Art; OK speichert Gauß mit allen Werten.
  - `ok_creates_entry_with_one_undo_step`: Zeile `tr("analysis-curvature-name", n)`, Rückgängig-Text „Krümmungskarte anlegen“, Rückgängig/Wiederholen.
  - `cancel_and_escape_change_nothing`: Marker, `edit_count`, Rückgängig-Liste gleich, `curvature_preview == None`, `zebra::draw == None`.
  - `input_bounds_are_clamped`: Skala −1 → 0, 101 → 100; Deckkraft wie Zebra; Grenze 0, −1, NaN → unverändert; 2e6 1/mm → 1e6.
  - `limits_show_and_parse_in_document_unit` (Review Focus 5): Einheit Zoll → Feld zeigt 2,54 mit „1/in“; `set_upper_limit(5.08, Zoll)` → `upper_limit == 0.2` (1e-12); Millimeter → 0,1 „1/mm“.
  - `unsupported_hint_only_without_fragment_storage`: `ws.analysis_exact = false` → `tr("curvature-unsupported")` im Fenster; `true` → nicht. `mesh_hint_for_mesh_bodies`: Netzkörper gewählt → `tr("curvature-mesh-bodies")`.
  - `edit_reopens_with_saved_values_and_replaces_in_one_step` (Doppelklick, Rechtsklick → Bearbeiten; „Krümmungskarte bearbeiten“).
  - `rename_delete_and_eye_from_browser`; `row_warns_when_no_body_is_left` (rot, Warnsymbol, `analysis-no-bodies`); `deleting_a_body_while_the_window_is_open`.
  - `properties_show_inputs`: Krümmung gewählt → Name, Art, je nach Art Darstellung/Skala oder Grenze in Dokumenteinheit, Deckkraft, hohe Qualität.
  - `command_has_no_default_key_and_a_dock_key`; `disabled_in_drawing_and_old_versions`; `other_inspect_windows_close_the_curvature_window` (Schwerpunkt, Querschnitt, Interferenz, Zebra, Minimalradius – sobald vorhanden – und umgekehrt).
- [ ] **Step 2:** `cargo test -p planora-app --test curvature_map_dialog` → FAIL.
- [ ] **Step 3: Umsetzen** nach dem Muster `zebra_dialog.rs`; Fenster `Dialog::new(tr!("curvature-title"), DialogSize::Normal).dock_key("curvature_map")`; Art als drei Optionsknöpfe, Darstellung als zwei, Skala und Deckkraft als `egui::Slider` mit Zahleneingabe, Grenzen als `DragValue` in Dokumenteinheit mit Zeichen `curvature_symbol`. `show_in_ws` schreibt je Bild `tab.state.curvature_preview`, Schließen setzt `None`.
- [ ] **Step 4:** Tests grün; `dialog_dock_keys`, `shell_english`, `modelling_english`, Keymap- und i18n-Tests grün; `cargo test -p planora-app` grün.
- [ ] **Step 5:** Commit „Krümmung Task 10: Fenster Krümmungskarte“.

### Task 11: Befehl und Fenster „Minimalradius“, Browser, Eigenschaften

**Files:**
- Create: `crates/planora-app/src/min_radius_dialog.rs`
- Modify: wie Task 10 (`app.rs` Menü nach „Krümmungskarte …“, `commands.rs`, `keymap/defaults.rs`, `detach/place.rs` `"min_radius"`, `workspace.rs` `min_radius_dialog`, `state.rs` `min_radius_pick`, `min_radius_edit_request`, `viewport.rs`, `browser.rs` `AnalysisRow::MinRadius`, `properties.rs`, die anderen Prüfen-Fenster einschließlich `curvature_map_dialog.rs`, `lib.rs`, `de.ftl`, `en.ftl`)
- Test: `crates/planora-app/tests/min_radius_dialog.rs`

**Interfaces:**
- Consumes: Task 3 (`add_min_radius`, `edit_min_radius`, `MinRadiusDef`), Task 7 (`MinRadiusPreview`), Task 8 (`status`, `radius_text`, `update`), Task 9 (rote Kanten über die Vorschau), Task 10 (`analysis-opacity`, `curvature-unsupported`, `curvature-mesh-bodies`).
- Produces:
  - `#[derive(Clone, Debug, PartialEq)] pub struct MinRadiusDialog { pub def: MinRadiusDef, pub editing: Option<u32> }` mit `new`, `edit`, `toggle`, `can_apply`, `set_tool_radius(&mut self, value: f64, unit: DisplayUnit)`, `set_min_radius(&mut self, value: f64, unit: DisplayUnit)`, `set_opacity(&mut self, pct: i64)`, `set_sharp_edges(&mut self, on: bool)`, `apply(&self, state: &mut AppState) -> u32`.
  - `open`, `open_edit`, `close`, `show_in_ws`, `pick_input`, `pick_outlines`, `paint_row_glyph` (Kreisbogen mit rotem Innenteil).
  - `Action::MinimumRadius` (`"pruefen.minimalradius"`, `"action-minimum-radius"`, `All`, `[]`).
  - Texte (de / en): `menu-inspect-min-radius` „Minimalradius …“/„Minimum Radius …“; `action-minimum-radius` und `min-radius-title` „Minimalradius“/„Minimum Radius“; `min-radius-tool` „Größter Werkzeugradius“/„Largest tool radius“; `min-radius-min` „Minimalradius“/„Minimum radius“; `min-radius-sharp` „Scharfe Kanten“/„Sharp edges“; `min-radius-smallest` „Kleinster Radius“/„Smallest radius“; `tree-min-radius-hint` wie Task 10 sinngemäß.

- [ ] **Step 1: Tests schreiben**
  - `menu_opens_window_with_defaults`: 25 mm, 1 mm, 100, Kanten aus; „Kleinster Radius“ zeigt „wird berechnet …“, nach `min_radius_cache::settle` den Wert.
  - `smallest_radius_text`: Würfel → „–“; Zylinder r 5 → `fmt_len(5.0)`; gilt auch bei `ws.analysis_exact = false` (CPU-Wert), dann zusätzlich `curvature-unsupported`.
  - `min_not_above_tool`: `set_min_radius(30)` bei Werkzeug 25 → 25; `set_tool_radius(0.5)` bei Minimum 1 → beide 0,5; Werte ≤ 0/NaN → unverändert.
  - `radii_show_and_parse_in_document_unit` (Review Focus 5): Zoll → Werkzeugradius zeigt 25/25,4 in, Minimalradius 1/25,4 in (je 1e-12); `set_tool_radius(1.0, Zoll)` → 25,4 mm; „Kleinster Radius“ über `fmt_len` in in.
  - `ok_creates_entry_with_one_undo_step` („Minimalradius-Analyse anlegen“), `cancel_and_escape_change_nothing` (auch keine roten Kanten mehr), `preview_params_follow_inputs` (`mode == [4, 1/min, 1/tool, op]`).
  - `edit_reopens_with_saved_values_and_replaces_in_one_step`, `rename_delete_and_eye_from_browser`, `row_warns_when_no_body_is_left`.
  - `properties_show_smallest_radius`: Analyse gewählt → Eigenschaften mit Werkzeugradius, Minimalradius, Deckkraft, Scharfe Kanten, „Kleinster Radius“ (auch ausgeblendet).
  - `command_has_no_default_key_and_a_dock_key`; `other_inspect_windows_close_the_min_radius_window` (einschließlich Krümmungskarte und Zebra, beidseitig).
- [ ] **Step 2:** `cargo test -p planora-app --test min_radius_dialog` → FAIL.
- [ ] **Step 3: Umsetzen** wie Task 10; Radien als `DragValue` in Dokumenteinheit (`mm_per_unit`), „Kleinster Radius“ als nur lesbare Zeile aus `radius_text(status(…))`, das Fenster fordert solange `Computing` ein Neuzeichnen an.
- [ ] **Step 4:** Tests grün; `dialog_dock_keys`, Keymap- und i18n-Tests grün; `cargo test -p planora-app` grün.
- [ ] **Step 5:** Commit „Krümmung Task 11: Fenster Minimalradius“.

### Task 12: Doku

**Files:**
- Modify: `docs/superpowers/offene-punkte.md` (neuer Abschnitt „Krümmung (10f) (2026-12-07, Zweig feature/kruemmung)“: Plugin-Schnittstelle für Krümmungsanalysen nicht in 1.0; Festlegungen der Spec und dieses Plans zum Gegenlesen (Farben, Formeln, Eingabegrenzen 1e-6…1e6, Werkzeug-/Minimalradius-Regel, Einheit nur mm/in statt „1/cm“, scharfe Kanten nur am Körper der gewinnenden Analyse, Prüfpunkte 0,1…0,9); NURBS-Pol grau je Pixel, gezählt je Fläche; kleinster Radius bei NURBS ohne beweisbare Schranke, Raster 64 × 64 und Mustersuche; Torus über `patch`-Bereich (konservativ); GL-Geräte grau; Netzkörper grau; höchstens 32 Flächenanalysen gemeinsam; gemeinsame Meldungstexte „Surface analysis …“; Restfälle der GPU-Ausnahmeliste aus Task 5 mit Messwert, falls es welche gibt)
- Modify: `CHANGELOG.md`, `README.md`, `README.en.md` (Prüfen-Befehle nach dem Zebra-Eintrag; Plattformen Windows und Ubuntu unverändert nennen), `docs/funktionen.md` (Inhaltsverzeichnis und zwei Abschnitte nach „Zebra-Analyse“)

- [ ] **Step 1:** Texte in Laiensprache ergänzen (Muster: Zebra-Einträge): was die Farben zeigen (gewölbt, flach, sattelförmig; zu enge Stellen für den Fräser), wo die Befehle liegen, „Kleinster Radius“, scharfe Kanten, Hinweis zu älteren Grafikkarten und Netzkörpern, Dateiformat 31.
- [ ] **Step 2:** `cargo test -p planora-i18n` grün.
- [ ] **Step 3:** Commit „Krümmung Task 12: Doku“.

---

## Selbstprüfung

- **Spec-Abdeckung:** Befehl/Fenster/Eingaben/Vorschau/Abbrechen → Task 10, 11; Werte in Dokumenteinheit → Task 10, 11; Ordner, Namen, Auge, Umbenennen, Löschen, Bearbeiten, Rückgängig mit eigenem Text → Task 3, 10, 11; mehrere sichtbar, zuletzt angelegte gewinnt über alle Arten, 32 Plätze gemeinsam → Task 7; gelöschter/zurückgerollter Körper, rote Zeile → Task 7, 10, 11; Format 31/30 → Task 4; keine Färbung in Zeichnung/Export/Vorschaubild → nur `ViewportCallback`/`state.scene` (Task 7, 9); Querschnitt zusammen → Task 6 (`clipped` vor dem Krümmungszweig); zweite Ableitungen, K, H, k1 ≥ k2, Vorzeichen, Newton → Task 5; Entartung grau und Protokoll → Task 5, 7; GL grau mit Hinweis, Kleinster Radius trotzdem → Task 5, 10, 11; Netzkörper grau mit Hinweis → Task 5, 7, 10; Gauß-Formel, Glatt/Bänder, Hauptkrümmungen, Deckkraft, leichte Beleuchtung, hohe Qualität → Task 6; Minimalradius-Farben → Task 6; scharfe Kanten → Task 2, 9; `Surface::curvature` → Task 1; kleinster Radius je Flächenart, Hintergrund, abbrechbar, je Geometriestand → Task 2, 8; Eigenschaften → Task 10, 11; Pflichttests → Tasks 1, 2, 4, 5, 6, 10, 11; Anti-Ziele (Kugel einfarbig, Zylinder grün, nicht analysierte Körper gleich, Radius nie zu groß) → Task 5 (`analytic_sphere_pole_is_valid`), Task 6 (`gauss_zero_is_green_for_any_factor`), Task 9 (`ohne Eintrag bitgleich`), Task 2 (`step_nurbs_never_exceeds_fine_sampling`); Plugin-Punkt, Doku → Task 12. Ruckeln ohne hohe Qualität: nur Handtest (Controller).
- **Typen:** `Curvature`, `Face::curvature`, `Surface::curvature` (Task 1) → Task 2, 5; `min_radius`, `sharp_edges`, `MinRadius`, `Cancelled`, `SHARP_EDGE_PROBES` (Task 2) → Task 8, 9; `CurvatureDef`, `MinRadiusDef`, `CurvatureKind`, `CurvatureStyle`, `SurfaceRef`, `Analysis::surface` (Task 3) → Task 4, 7–11; `ANALYSIS_PARAMS_WGSL`, `CurvEval`, `face_curvature`, `SUBSAMPLE_OFFSETS`, `degenerate_curvature_faces` (Task 5) → Task 6, 7; `CurvatureLook`, `CurvatureMode`, `AnalysisParams::curvature`, `gauss_factor`, `ANALYSIS_*`, `SHARP_EDGE_COLOR` (Task 6) → Task 7, 9; `CurvaturePreview`, `MinRadiusPreview`, `active_preview`, `curvature_look` (Task 7) → Task 9, 10, 11; `RadiusStatus`, `status`, `radius_text` (Task 8) → Task 11; `BodyStyle::edges` (Task 9) → nur App.
- **Reihenfolge:** Jeder Task baut und ist grün: Task 3 ergänzt alle erschöpfenden `match`; Task 5 verschiebt `struct AnalysisParams` und passt die Zebra-Zusammensetzung im selben Task an; Task 6 ändert nur die Quelle, nicht das Layout; die Fenster (10, 11) bauen auf der fertigen Anzeige, Task 11 auf dem Hintergrundcache (8) und den Kanten (9).
