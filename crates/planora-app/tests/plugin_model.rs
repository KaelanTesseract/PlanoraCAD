//! Plug-ins Etappe 2, Task 9: „Modell lesen“. Die Dienste liefern die Skizzen des aktiven Tabs
//! (Name, Lage der Ebene in mm) und ihre geschlossenen Profile (Linien und Bögen exakt, Splines
//! als Polylinie mit 0,01 mm); Änderungen an Geometrie, Ebene oder Name melden sich höchstens
//! einmal je Bild über `on-model`, nur an Plug-ins mit `model-read`, nur für das aktive Tab.
//!
//! Das Test-Plug-in `test-faelle` wird in Temp-Fundorte installiert; Konfiguration liegt in Temp
//! (nie in AppData).

mod common;

use egui::{Pos2, Rect, vec2};
use planora_app::plugin_document;
use planora_app::plugins::{self, Plugins};
use planora_app::state::{ModelPicked, StandardPlane};
use planora_app::workspace::Workspace;
use planora_app::{fonts, theme};
use planora_feature::{
    ExtrudeDirection, FeatureId, NewPluginBody, NewRecipe, PluginBodyOp, SketchPlane,
};
use planora_kernel::{Profile as KProfile, ProfileLoop};
use planora_math::Frame;
use planora_math::{DVec2, DVec3};
use planora_plugin_host::manifest::Right;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self as plugin_places, Places};
use planora_plugin_host::rights::Answer;
use planora_plugin_host::runtime::{Placement, Profile, Segment};
use planora_plugin_host::{EntryState, HostEvent, HostServices};
use planora_project::config::Config;
use planora_sketch::model::Sketch;
use std::path::PathBuf;
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";
/// Toleranz der Prüfungen (mm).
const TOL: f64 = 0.01;

/// Wie weit `test-faelle` `model-read` hat.
#[derive(Clone, Copy, PartialEq)]
enum Recht {
    /// Nicht im Manifest.
    Keins,
    /// Im Manifest, noch nicht beantwortet (fragt nach).
    Deklariert,
    /// Im Manifest und dauerhaft erlaubt.
    Erlaubt,
}

/// Arbeitsbereich mit laufendem `test-faelle` und den echten Diensten des Programms.
fn arbeitsbereich(name: &str, recht: Recht) -> (Workspace, egui::Context) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugin-model-{name}"));
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/test-faelle.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    if recht != Recht::Keins {
        let toml = p.user.join(FAELLE).join("plugin.toml");
        let text = std::fs::read_to_string(&toml).unwrap();
        std::fs::write(
            &toml,
            text.replace("rights = [\"net\"]", "rights = [\"net\", \"model-read\"]"),
        )
        .unwrap();
    }
    let mut config = Config::default();
    if recht == Recht::Erlaubt {
        config.plugins.insert(
            FAELLE.to_string(),
            planora_project::config::PluginConfig {
                enabled: true,
                rights: std::collections::BTreeMap::from([(
                    "model-read".to_string(),
                    "allowed".to_string(),
                )]),
                author: Some("Dennis Guse".to_string()),
                net_hosts: Vec::new(),
                source: Some("file".to_string()),
                folder: None,
                folder_write: false,
                settings: Default::default(),
            },
        );
    }
    let mut ws = Workspace::new(None, config.clone());
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(p, &config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let start = Instant::now();
    loop {
        bild(&mut ws, &ctx);
        let busy = ws
            .plugins
            .host
            .entries()
            .iter()
            .any(|e| e.state == EntryState::Loading);
        if !busy {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    let running = ws
        .plugins
        .host
        .entries()
        .iter()
        .any(|e| e.id == FAELLE && e.state == EntryState::Running);
    assert!(running, "test-faelle läuft");
    (ws, ctx)
}

/// Ein Bild der Plug-ins ([`plugins::show`]).
fn bild(ws: &mut Workspace, ctx: &egui::Context) {
    let raw = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1920.0, 1080.0))),
        ..Default::default()
    };
    let out = ctx.run_ui(raw, |ui| plugins::show(ui.ctx(), ws));
    out.drop_without_applying_deltas();
}

/// Ein Bild und die Meldungen der Plug-ins: die wartenden vorher und nachher direkt aus dem Host
/// (damit keine von der Statuszeile verdeckt wird), dazu die in der Statuszeile.
fn bild_meldungen(ws: &mut Workspace, ctx: &egui::Context) -> Vec<String> {
    // Was seit dem letzten Bild wartet (etwa die Meldung eines Befehls).
    let mut seen = abholen(ws);
    ws.active_tab_mut().state.message = None;
    bild(ws, ctx);
    // Was das Bild selbst abgeholt hat (nur die letzte steht in der Statuszeile) und was danach
    // kam (`on-model` läuft am Ende des Bilds).
    seen.extend(
        ws.active_tab()
            .state
            .message
            .as_deref()
            .map(|m| m.trim_start_matches("Test-Fälle: ").to_string()),
    );
    seen.extend(abholen(ws));
    seen
}

/// Die wartenden Meldungen der Plug-ins, direkt aus dem Host.
fn abholen(ws: &mut Workspace) -> Vec<String> {
    ws.plugins
        .host
        .poll()
        .into_iter()
        .filter_map(|e| match e {
            HostEvent::Message { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

/// Die Meldungen von `on-model` (beginnen mit „modell [“).
fn modell(meldungen: &[String]) -> Vec<String> {
    meldungen
        .iter()
        .filter(|m| m.starts_with("modell ["))
        .cloned()
        .collect()
}

/// Neue Skizze im aktiven Tab; `f` zeichnet hinein.
fn skizze(ws: &mut Workspace, plane: SketchPlane, f: impl FnOnce(&mut Sketch)) -> FeatureId {
    let s = &mut ws.active_tab_mut().state;
    let id = s.add_sketch(plane).unwrap();
    s.open_sketch(id).unwrap();
    f(s.session_sketch_mut().unwrap().1);
    s.close_sketch();
    id
}

/// Ändert die Skizze `id` im aktiven Tab.
fn aendern(ws: &mut Workspace, id: FeatureId, f: impl FnOnce(&mut Sketch)) {
    let s = &mut ws.active_tab_mut().state;
    s.open_sketch(id).unwrap();
    f(s.session_sketch_mut().unwrap().1);
    s.close_sketch();
}

fn xy() -> SketchPlane {
    SketchPlane::Standard(StandardPlane::XY)
}

fn rechteck(sk: &mut Sketch, a: (f64, f64), b: (f64, f64)) {
    sk.add_rectangle(DVec2::new(a.0, a.1), DVec2::new(b.0, b.1))
        .unwrap();
}

fn kreis(sk: &mut Sketch, c: (f64, f64), r: f64) {
    let m = sk.add_point(c.0, c.1).unwrap();
    sk.add_circle(m, r).unwrap();
}

/// Die Dienste des Programms für ein Plug-in, mit dem aktiven Tab bereitgelegt.
fn dienste(ws: &mut Workspace) -> impl HostServices {
    plugin_document::publish(ws);
    ws.plugins.document.services()
}

fn nah(a: f64, b: f64) -> bool {
    (a - b).abs() <= TOL
}

fn nah3(a: (f64, f64, f64), b: planora_math::DVec3) -> bool {
    nah(a.0, b.x) && nah(a.1, b.y) && nah(a.2, b.z)
}

/// Fläche einer Schleife mit Vorzeichen (Polylinien über ihre Punkte, Bögen mit 1024 Schritten
/// abgetastet).
fn flaeche(segs: &[Segment]) -> f64 {
    let mut pts = Vec::new();
    for s in segs {
        match s {
            Segment::Line((x1, y1, _, _)) => pts.push((*x1, *y1)),
            Segment::Arc((cx, cy, r, a0, a1, ccw)) => {
                let mut sweep = a1 - a0;
                if (sweep.abs() - 360.0).abs() < 1e-9 {
                    // Vollkreis 0–360°: die Richtung gibt `ccw` an.
                    sweep = if *ccw { 360.0 } else { -360.0 };
                } else if *ccw && sweep <= 0.0 {
                    sweep += 360.0;
                } else if !*ccw && sweep >= 0.0 {
                    sweep -= 360.0;
                }
                for k in 0..1024 {
                    let a = (a0 + sweep * k as f64 / 1024.0).to_radians();
                    pts.push((cx + r * a.cos(), cy + r * a.sin()));
                }
            }
            Segment::Polyline(p) => pts.extend(p.iter().take(p.len().saturating_sub(1))),
        }
    }
    let n = pts.len();
    (0..n)
        .map(|i| {
            let (a, b) = (pts[i], pts[(i + 1) % n]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum::<f64>()
        / 2.0
}

fn profile(ws: &mut Workspace, id: FeatureId) -> Vec<Profile> {
    dienste(ws).model_profiles(FAELLE, id.0).unwrap()
}

#[test]
fn sketches_listed_with_plane() {
    let (mut ws, _ctx) = arbeitsbereich("liste", Recht::Erlaubt);
    let a = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 5.0)));
    let b = skizze(&mut ws, SketchPlane::Standard(StandardPlane::XZ), |sk| {
        kreis(sk, (0.0, 0.0), 3.0)
    });
    let list = dienste(&mut ws).model_sketches(FAELLE).unwrap();
    assert_eq!(list.len(), 2, "zwei Skizzen");
    let doc = &ws.active_tab().state.document;
    for (info, id) in list.iter().zip([a, b]) {
        assert_eq!(info.id, id.0);
        assert_eq!(info.name, doc.feature(id).unwrap().name);
        let f = doc.sketch_of(id).unwrap().frame();
        let Placement {
            origin,
            x_dir,
            normal,
        } = info.plane;
        assert!(nah3(origin, f.origin), "{origin:?} / {:?}", f.origin);
        assert!(nah3(x_dir, f.x), "{x_dir:?} / {:?}", f.x);
        assert!(nah3(normal, f.z), "{normal:?} / {:?}", f.z);
    }
    // XY: Normale z; XZ: Normale entlang ±y.
    assert!(nah(list[0].plane.normal.2, 1.0), "{:?}", list[0].plane);
    assert!(
        nah(list[1].plane.normal.1.abs(), 1.0),
        "{:?}",
        list[1].plane
    );
    // Unbekannte Skizze: Fehlertext, keine Panik.
    assert!(dienste(&mut ws).model_profiles(FAELLE, 999_999).is_err());
}

/// Eine Skizze auf der Kinderebene eines BKS meldet dasselbe wie eine auf einer
/// Konstruktionsebene an derselben Stelle (TP 7 E3; der Vertrag bleibt unverändert).
#[test]
fn sketch_on_a_ucs_child_reports_like_one_on_a_construction_plane() {
    use planora_feature::planes::{PlaneBase, PlaneDef, PointRef};
    use planora_feature::points::{PointDef, PointFeature};
    use planora_feature::{FeatureKind, Formulas, SnapRef, UcsFeature};
    let (mut ws, _ctx) = arbeitsbereich("bks", Recht::Erlaubt);
    let s = &mut ws.active_tab_mut().state;
    let mut offset = |base, distance| {
        s.add_plane(PlaneDef::Offset {
            base: PlaneBase::Standard(base),
            distance,
            to: None,
        })
        .unwrap()
    };
    let level = offset(StandardPlane::XY, 7.0);
    let def = PointDef::ThreePlanes([
        PlaneBase::Plane(level),
        PlaneBase::Standard(StandardPlane::YZ),
        PlaneBase::Standard(StandardPlane::XZ),
    ]);
    let point = FeatureKind::Point(PointFeature { def });
    let p = s.add_feature_with(None, point, Formulas::new()).unwrap();
    let at = SnapRef::Point(PointRef::Construction(p));
    let u = s
        .add_feature_with(None, FeatureKind::Ucs(UcsFeature::new(at)), Formulas::new())
        .unwrap();
    let draw = |sk: &mut Sketch| rechteck(sk, (0.0, 0.0), (10.0, 5.0));
    let a = skizze(&mut ws, SketchPlane::OnPlane(level), draw);
    let b = skizze(&mut ws, SketchPlane::OnUcs(u, StandardPlane::XY), draw);
    let list = dienste(&mut ws).model_sketches(FAELLE).unwrap();
    let [on_plane, on_child] = &list[..] else {
        panic!("zwei Skizzen erwartet: {}", list.len());
    };
    assert_eq!((on_plane.id, on_child.id), (a.0, b.0));
    let Placement {
        origin,
        x_dir,
        normal,
    } = on_child.plane;
    assert!(nah(origin.2, 7.0), "{origin:?}");
    let same =
        |x: (f64, f64, f64), y: (f64, f64, f64)| nah(x.0, y.0) && nah(x.1, y.1) && nah(x.2, y.2);
    assert!(same(origin, on_plane.plane.origin), "{origin:?}");
    assert!(same(x_dir, on_plane.plane.x_dir), "{x_dir:?}");
    assert!(same(normal, on_plane.plane.normal), "{normal:?}");
    assert_eq!(
        format!("{:?}", profile(&mut ws, a)),
        format!("{:?}", profile(&mut ws, b))
    );
}

#[test]
fn rectangle_profile_four_lines() {
    let (mut ws, _ctx) = arbeitsbereich("rechteck", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (20.0, 10.0)));
    let p = profile(&mut ws, id);
    assert_eq!(p.len(), 1, "{p:?}");
    assert!(p[0].holes.is_empty());
    assert_eq!(p[0].outer.len(), 4, "{:?}", p[0].outer);
    let ecken = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)];
    for s in &p[0].outer {
        let Segment::Line((x1, y1, x2, y2)) = *s else {
            panic!("Linie erwartet: {s:?}");
        };
        for (x, y) in [(x1, y1), (x2, y2)] {
            assert!(
                ecken.iter().any(|e| nah(e.0, x) && nah(e.1, y)),
                "Ecke ({x}, {y})"
            );
        }
    }
    // Geschlossen: jedes Ende ist der Anfang des nächsten.
    for i in 0..4 {
        let (Segment::Line((_, _, x2, y2)), Segment::Line((x1, y1, _, _))) =
            (&p[0].outer[i], &p[0].outer[(i + 1) % 4])
        else {
            unreachable!()
        };
        assert!(nah(*x2, *x1) && nah(*y2, *y1), "Lücke nach Segment {i}");
    }
    // Außen gegen den Uhrzeigersinn, Fläche 200 mm².
    assert!(nah(flaeche(&p[0].outer), 200.0), "{}", flaeche(&p[0].outer));
}

#[test]
fn circle_hole_profile() {
    let (mut ws, _ctx) = arbeitsbereich("kreisloch", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| {
        rechteck(sk, (0.0, 0.0), (40.0, 30.0));
        kreis(sk, (20.0, 15.0), 5.0);
    });
    let p = profile(&mut ws, id);
    assert_eq!(p.len(), 2, "Ring und Scheibe: {p:?}");
    let ring = p.iter().find(|p| !p.holes.is_empty()).expect("Ring");
    let scheibe = p.iter().find(|p| p.holes.is_empty()).expect("Scheibe");
    assert_eq!(ring.outer.len(), 4);
    assert_eq!(ring.holes.len(), 1);
    // Vollkreis: ein Bogen 0–360°; das Loch im Uhrzeigersinn, außen gegen ihn.
    let [Segment::Arc((cx, cy, r, a0, a1, ccw))] = ring.holes[0][..] else {
        panic!("ein Bogen als Loch: {:?}", ring.holes[0]);
    };
    assert!(nah(cx, 20.0) && nah(cy, 15.0) && nah(r, 5.0));
    assert!(nah(a0, 0.0) && nah(a1, 360.0), "{a0} {a1}");
    assert!(!ccw, "Loch im Uhrzeigersinn");
    let [Segment::Arc((cx, cy, r, a0, a1, ccw))] = scheibe.outer[..] else {
        panic!("ein Bogen außen: {:?}", scheibe.outer);
    };
    assert!(nah(cx, 20.0) && nah(cy, 15.0) && nah(r, 5.0));
    assert!(nah(a0, 0.0) && nah(a1, 360.0), "{a0} {a1}");
    assert!(ccw, "außen gegen den Uhrzeigersinn");
    let kreis_flaeche = std::f64::consts::PI * 25.0;
    assert!((flaeche(&ring.holes[0]) + kreis_flaeche).abs() < 0.1);
    // Die Reihenfolge ist die von `profiles()` der gebauten Skizze (wie „Im Modell wählen“).
    let sk = ws.active_tab().state.document.sketch_of(id).unwrap();
    let ex = sk.profiles();
    assert_eq!(ex.profiles.len(), 2);
    for (k, kp) in ex.profiles.iter().enumerate() {
        assert_eq!(kp.holes.len(), p[k].holes.len(), "Reihenfolge bei {k}");
    }
}

/// Abstand von `q` zur Polylinie `pts`.
fn abstand(q: DVec2, pts: &[(f64, f64)]) -> f64 {
    pts.windows(2)
        .map(|w| {
            let (a, b) = (DVec2::new(w[0].0, w[0].1), DVec2::new(w[1].0, w[1].1));
            let d = b - a;
            let t = if d.length_squared() > 0.0 {
                ((q - a).dot(d) / d.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (a + d * t).distance(q)
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn spline_polyline_tolerance() {
    let (mut ws, _ctx) = arbeitsbereich("spline", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| {
        let pts: Vec<_> = [
            (0.0, 0.0),
            (10.0, 12.0),
            (20.0, 4.0),
            (35.0, 9.0),
            (40.0, 0.0),
        ]
        .iter()
        .map(|&(x, y)| sk.add_point(x, y).unwrap())
        .collect();
        sk.add_spline(&pts).unwrap();
        sk.add_line(pts[4], pts[0]).unwrap();
    });
    let p = profile(&mut ws, id);
    assert_eq!(p.len(), 1, "{p:?}");
    let polys: Vec<&Vec<(f64, f64)>> = p[0]
        .outer
        .iter()
        .filter_map(|s| match s {
            Segment::Polyline(v) => Some(v),
            _ => None,
        })
        .collect();
    assert_eq!(
        polys.len(),
        1,
        "Spline als eine Polylinie: {:?}",
        p[0].outer
    );
    let poly = polys[0];
    assert!(poly.len() > 8, "fein genug: {}", poly.len());
    // Die echte Kurve: das Freiformsegment des Profils aus `profiles()`, dicht abgetastet.
    let sk = ws.active_tab().state.document.sketch_of(id).unwrap();
    let ex = sk.profiles();
    let curve = ex.profiles[0]
        .outer
        .segments
        .iter()
        .find_map(|s| match s {
            planora_kernel::Segment::Nurbs { curve } => Some(curve.clone()),
            _ => None,
        })
        .expect("Freiformsegment");
    let (u0, u1) = curve.domain();
    let n = 5000;
    let mut max = 0.0f64;
    for k in 0..=n {
        let q = curve.point(u0 + (u1 - u0) * k as f64 / n as f64);
        max = max.max(abstand(DVec2::new(q.x, q.y), poly));
    }
    assert!(max <= TOL, "Sehnenabweichung {max} mm");
    // Die Polylinie schließt an die Linie an (Anfang und Ende auf den Punkten der Linie).
    let ends = [poly[0], *poly.last().unwrap()];
    for (x, y) in ends {
        assert!(
            (nah(x, 0.0) && nah(y, 0.0)) || (nah(x, 40.0) && nah(y, 0.0)),
            "Ende ({x}, {y})"
        );
    }
}

/// Restpunkte Task 13 (E2-038): Die Toleranz gilt auch zwischen den Stützstellen. Eine Spitze
/// (1 mm hoch) in dicht beieinander liegenden Knoten fällt zwischen die gleichmäßigen
/// Anfangsstücke und die Prüfpunkte bei ¼, ½ und ¾; die Polylinie muss sie trotzdem treffen.
#[test]
fn spline_tolerance_between_knots() {
    let curve = planora_math::nurbs::NurbsCurve::new(
        1,
        vec![0.0, 0.0, 0.5, 0.5001, 0.5002, 1.0, 1.0],
        vec![
            DVec3::new(0.0, 0.0, 0.0),
            DVec3::new(5.0, 0.0, 0.0),
            DVec3::new(5.0005, 1.0, 0.0),
            DVec3::new(5.001, 0.0, 0.0),
            DVec3::new(10.0, 0.0, 0.0),
        ],
        vec![1.0; 5],
    )
    .unwrap();
    let poly = planora_app::plugin_model::polyline_of(&curve);
    let mut us: Vec<f64> = (0..=5000).map(|k| k as f64 / 5000.0).collect();
    us.extend([0.5, 0.50005, 0.5001, 0.50015, 0.5002]);
    let max = us
        .iter()
        .map(|&u| {
            let q = curve.point(u);
            abstand(DVec2::new(q.x, q.y), &poly)
        })
        .fold(0.0f64, f64::max);
    assert!(max <= TOL, "Sehnenabweichung {max} mm: {poly:?}");
}

/// Restpunkte Task 13 (E2-039): Ändert sich eine Skizze in jedem Bild (Ziehen), rechnet das
/// Programm ihre Profile nicht jedes Bild um: Der erste neue Stand wird gemessen und gemeldet,
/// die folgenden warten, bis die Skizze ein Bild lang ruht; dann genau eine Messung und Meldung.
#[test]
fn dimension_drag_no_per_frame_recompute() {
    let (mut ws, ctx) = arbeitsbereich("ziehen", Recht::Erlaubt);
    let a = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (40.0, 40.0)));
    assert_eq!(
        modell(&bild_meldungen(&mut ws, &ctx)).len(),
        1,
        "neue Skizze"
    );
    let vorher = planora_app::plugin_model::profile_runs(&ws.plugins.document);
    let mut gemeldet = Vec::new();
    for k in 0..6 {
        aendern(&mut ws, a, |sk| {
            kreis(sk, (5.0 + 4.0 * k as f64, 20.0), 1.0)
        });
        gemeldet.extend(modell(&bild_meldungen(&mut ws, &ctx)));
    }
    let beim_ziehen = planora_app::plugin_model::profile_runs(&ws.plugins.document) - vorher;
    assert!(beim_ziehen <= 1, "{beim_ziehen} Umrechnungen beim Ziehen");
    assert_eq!(gemeldet.len(), 1, "nur der Anfang gemeldet: {gemeldet:?}");
    // Loslassen: die Skizze ruht, eine Messung, eine Meldung; danach Ruhe.
    let m = modell(&bild_meldungen(&mut ws, &ctx));
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(m[0].starts_with(&format!("modell [{}]", a.0)), "{m:?}");
    assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
    let gesamt = planora_app::plugin_model::profile_runs(&ws.plugins.document) - vorher;
    assert!(gesamt <= 2, "{gesamt} Umrechnungen");
}

#[test]
fn change_notifies_once_per_frame() {
    let (mut ws, ctx) = arbeitsbereich("einmal", Recht::Erlaubt);
    let a = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 10.0)));
    let b = skizze(&mut ws, xy(), |sk| rechteck(sk, (20.0, 0.0), (30.0, 10.0)));
    // Neue Skizzen melden sich (einmal, gemeinsam).
    let m = modell(&bild_meldungen(&mut ws, &ctx));
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(
        m[0].starts_with(&format!("modell [{}, {}]", a.0, b.0)),
        "{m:?}"
    );
    // Nichts geändert: keine Meldung.
    for _ in 0..3 {
        assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
    }
    // Zwei Änderungen vor einem Bild: genau eine Meldung mit beiden.
    aendern(&mut ws, a, |sk| kreis(sk, (5.0, 5.0), 2.0));
    aendern(&mut ws, b, |sk| kreis(sk, (25.0, 5.0), 2.0));
    let m = modell(&bild_meldungen(&mut ws, &ctx));
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(
        m[0].starts_with(&format!("modell [{}, {}]", a.0, b.0)),
        "{m:?}"
    );
    assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
    // Öffnen und ohne Änderung schließen: kein neuer Inhalt, keine Meldung.
    aendern(&mut ws, a, |_| {});
    assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
    // Gelöscht: meldet sich auch (das Plug-in findet sie in `sketches()` nicht mehr).
    ws.active_tab_mut().state.delete_feature(b).unwrap();
    let m = modell(&bild_meldungen(&mut ws, &ctx));
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(m[0].starts_with(&format!("modell [{}]", b.0)), "{m:?}");
}

#[test]
fn rename_notifies() {
    let (mut ws, ctx) = arbeitsbereich("umbenennen", Recht::Erlaubt);
    let a = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 10.0)));
    let _ = bild_meldungen(&mut ws, &ctx);
    assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
    ws.active_tab_mut()
        .state
        .rename_feature(a, "Platine")
        .unwrap();
    let m = modell(&bild_meldungen(&mut ws, &ctx));
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(m[0].starts_with(&format!("modell [{}]", a.0)), "{m:?}");
    let list = dienste(&mut ws).model_sketches(FAELLE).unwrap();
    assert_eq!(list[0].name, "Platine");
}

#[test]
fn tab_switch_no_model_event() {
    let (mut ws, ctx) = arbeitsbereich("tabwechsel", Recht::Erlaubt);
    skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 10.0)));
    let _ = bild_meldungen(&mut ws, &ctx);
    ws.new_tab();
    let b = skizze(&mut ws, xy(), |sk| kreis(sk, (0.0, 0.0), 4.0));
    // Neuer Tab, andere Skizzen: nur `switched`, kein `on-model`.
    let alle = bild_meldungen(&mut ws, &ctx);
    assert_eq!(modell(&alle), Vec::<String>::new(), "{alle:?}");
    assert!(
        alle.iter().any(|m| m.starts_with("dokument switched")),
        "{alle:?}"
    );
    ws.activate(0);
    let alle = bild_meldungen(&mut ws, &ctx);
    assert_eq!(modell(&alle), Vec::<String>::new(), "{alle:?}");
    assert!(
        alle.iter().any(|m| m.starts_with("dokument switched")),
        "{alle:?}"
    );
    // Im aktiven Tab meldet sich eine Änderung wieder; eine im anderen nicht.
    ws.activate(1);
    let _ = bild_meldungen(&mut ws, &ctx);
    aendern(&mut ws, b, |sk| kreis(sk, (10.0, 0.0), 2.0));
    let m = modell(&bild_meldungen(&mut ws, &ctx));
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(m[0].starts_with(&format!("modell [{}]", b.0)), "{m:?}");
    let s = &mut ws.tabs[0].state;
    let a = s.sketch_features()[0].0;
    s.open_sketch(a).unwrap();
    kreis(s.session_sketch_mut().unwrap().1, (5.0, 5.0), 1.0);
    s.close_sketch();
    assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
}

#[test]
fn no_right_no_data() {
    let (mut ws, ctx) = arbeitsbereich("ohne-recht", Recht::Keins);
    skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 10.0)));
    let alle = bild_meldungen(&mut ws, &ctx);
    assert_eq!(modell(&alle), Vec::<String>::new(), "{alle:?}");
    plugin_document::run_command(&mut ws, FAELLE, "modell");
    let alle = bild_meldungen(&mut ws, &ctx);
    assert!(!alle.iter().any(|m| m.starts_with("skizzen:")), "{alle:?}");
    assert!(!alle.is_empty(), "ein Fehler kommt zurück");
    // Das Programm setzt `model-read` um, seit Etappe 6 auch `model-write`.
    assert!(ws.plugins.host.right_available(Right::ModelRead));
    assert!(ws.plugins.host.right_available(Right::ModelWrite));
    assert!(!ws.plugins.host.granted(FAELLE, Right::ModelRead));
}

/// Mit Recht liest der Befehl `modell` Skizzen und Profile.
#[test]
fn command_reads_model_with_right() {
    let (mut ws, ctx) = arbeitsbereich("mit-recht", Recht::Erlaubt);
    skizze(&mut ws, xy(), |sk| {
        rechteck(sk, (0.0, 0.0), (40.0, 30.0));
        kreis(sk, (20.0, 15.0), 5.0);
    });
    let _ = bild_meldungen(&mut ws, &ctx);
    plugin_document::run_command(&mut ws, FAELLE, "modell");
    let alle = bild_meldungen(&mut ws, &ctx);
    let name = ws.active_tab().state.sketch_features()[0].1.clone();
    assert!(
        alle.contains(&format!("skizzen: 1, {name}, profile: 2")),
        "{alle:?}"
    );
}

/// „Nur diesmal“ gilt für `model-read` bis zum Ende der Instanz: auch `on-model` kommt an.
#[test]
fn once_grant_notifies_while_instance_lives() {
    let (mut ws, ctx) = arbeitsbereich("nur-diesmal", Recht::Deklariert);
    let a = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 10.0)));
    // Noch nicht beantwortet: keine Meldung, auch nicht nach einer Änderung.
    assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
    aendern(&mut ws, a, |sk| kreis(sk, (2.0, 2.0), 1.0));
    assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
    ws.plugins.host.run_command(FAELLE, "modell-recht");
    let ask = ws
        .plugins
        .host
        .poll()
        .into_iter()
        .find_map(|e| match e {
            HostEvent::Ask {
                generation,
                request,
                right: Right::ModelRead,
                ..
            } => Some((generation, request)),
            _ => None,
        })
        .expect("fragt nach model-read");
    ws.plugins.host.answer(FAELLE, ask.0, ask.1, Answer::Once);
    let _ = bild_meldungen(&mut ws, &ctx);
    aendern(&mut ws, a, |sk| kreis(sk, (5.0, 5.0), 2.0));
    let m = modell(&bild_meldungen(&mut ws, &ctx));
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(m[0].starts_with(&format!("modell [{}]", a.0)), "{m:?}");
}

/// Von Anfang bis Ende: „Im Modell wählen“ wählt ein Profil (Index wie in der Ansicht aus
/// `profiles()`), das Plug-in liest es über `model.profiles` (Test-Fälle, `bausteine`).
#[test]
fn picked_profile_read_through_model() {
    let (mut ws, ctx) = arbeitsbereich("wahl-lesen", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| {
        rechteck(sk, (0.0, 0.0), (40.0, 30.0));
        kreis(sk, (20.0, 15.0), 5.0);
    });
    ws.plugins.host.run_command(FAELLE, "bausteine");
    for _ in 0..3 {
        bild(&mut ws, &ctx);
    }
    assert_eq!(ws.plugins.dialogs.len(), 1, "Dialog offen");
    // Wahlmodus des Felds „profil“; der Index kommt wie in der Ansicht aus `profile_at`.
    ws.plugins.dialogs[0].picking = Some("profil".into());
    bild(&mut ws, &ctx);
    assert!(
        ws.active_tab().state.model_pick.is_some(),
        "Wahlmodus läuft (model-read erteilt)"
    );
    let index = {
        let state = &ws.active_tab().state;
        let pick = state.model_pick.as_ref().unwrap();
        let sk = state.document.sketch_of(id).unwrap();
        pick.profiles_of(id, sk)
            .profile_at(DVec2::new(20.0, 15.0))
            .expect("Profil in der Kreismitte")
    };
    ws.active_tab_mut().state.model_pick.as_mut().unwrap().done =
        Some(ModelPicked::Profile(id, index, String::new()));
    let mut gesehen = Vec::new();
    for _ in 0..5 {
        gesehen.extend(bild_meldungen(&mut ws, &ctx));
    }
    let erwartet = format!(
        "changed profil: picked profile {} {index} (segmente 1 + 0)",
        id.0
    );
    assert!(gesehen.contains(&erwartet), "{erwartet} fehlt: {gesehen:?}");
}

// ---- Fix-Runde 1 (Task 9) -------------------------------------------------------------------

/// Bogen gegen und mit dem Uhrzeigersinn: Winkel in [0°, 360°) und Richtung. Ein „D“ (Halbkreis
/// rechts um (0, 5) und Linie zurück) als eigenes Profil (Bogen 270° → 90° gegen den
/// Uhrzeigersinn) und als Loch im Rechteck (90° → 270° mit dem Uhrzeigersinn).
#[test]
fn partial_arcs_angles_and_direction() {
    let (mut ws, _ctx) = arbeitsbereich("boegen", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| {
        rechteck(sk, (-20.0, -20.0), (20.0, 30.0));
        let m = sk.add_point(0.0, 5.0).unwrap();
        let a = sk.add_point(0.0, 0.0).unwrap();
        let b = sk.add_point(0.0, 10.0).unwrap();
        sk.add_arc(m, a, b).unwrap();
        sk.add_line(b, a).unwrap();
    });
    let p = profile(&mut ws, id);
    assert_eq!(p.len(), 2, "{p:?}");
    let bogen = |l: &[Segment]| {
        l.iter()
            .find_map(|s| match s {
                Segment::Arc(a) => Some(*a),
                _ => None,
            })
            .expect("Bogen")
    };
    let d = p.iter().find(|p| p.holes.is_empty()).expect("D");
    let (cx, cy, r, a0, a1, ccw) = bogen(&d.outer);
    assert!(nah(cx, 0.0) && nah(cy, 5.0) && nah(r, 5.0));
    assert!(nah(a0, 270.0) && nah(a1, 90.0) && ccw, "{a0} {a1} {ccw}");
    assert!(flaeche(&d.outer) > 0.0);
    let ring = p.iter().find(|p| !p.holes.is_empty()).expect("Ring");
    let (_, _, _, a0, a1, ccw) = bogen(&ring.holes[0]);
    assert!(nah(a0, 90.0) && nah(a1, 270.0) && !ccw, "{a0} {a1} {ccw}");
    assert!(flaeche(&ring.holes[0]) < 0.0);
    // Linie und Bogen schließen aneinander an.
    assert_eq!(d.outer.len(), 2, "{:?}", d.outer);
}

/// 3D-Skizze: steht in der Liste; ihre Profile sind nur die ebenen in der Skizzenebene.
#[test]
fn sketch_3d_only_planar_profiles() {
    let (mut ws, _ctx) = arbeitsbereich("drei-d", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| {
        sk.set_three_d(true);
        rechteck(sk, (0.0, 0.0), (10.0, 10.0));
        // Ein geschlossenes Dreieck außerhalb der Ebene (z = 5).
        let q: Vec<_> = [(20.0, 0.0), (30.0, 0.0), (25.0, 8.0)]
            .iter()
            .map(|&(x, y)| sk.add_point3(planora_math::DVec3::new(x, y, 5.0)).unwrap())
            .collect();
        for i in 0..3 {
            sk.add_line(q[i], q[(i + 1) % 3]).unwrap();
        }
    });
    let list = dienste(&mut ws).model_sketches(FAELLE).unwrap();
    assert!(list.iter().any(|s| s.id == id.0), "3D-Skizze in der Liste");
    let p = profile(&mut ws, id);
    assert_eq!(p.len(), 1, "nur das Rechteck: {p:?}");
    assert_eq!(p[0].outer.len(), 4);
}

/// Unterdrückte Skizze: in der Liste, `profiles` mit Fehlertext.
#[test]
fn suppressed_sketch_listed_profiles_error() {
    let (mut ws, _ctx) = arbeitsbereich("unterdrueckt", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 10.0)));
    ws.active_tab_mut()
        .state
        .document
        .set_suppressed(id, true)
        .unwrap();
    let mut d = dienste(&mut ws);
    let list = d.model_sketches(FAELLE).unwrap();
    assert!(list.iter().any(|s| s.id == id.0), "{list:?}");
    let name = list.iter().find(|s| s.id == id.0).unwrap().name.clone();
    assert_eq!(
        d.model_profiles(FAELLE, id.0),
        Err(planora_i18n::tr!("plugin-model-not-built", name = name))
    );
}

/// Zu große Antworten: Fehlertext statt Daten (Grenze für die Prüfung auf 7 Punkte gesenkt; ein
/// Rechteck hat 8).
#[test]
fn profiles_over_the_cap_are_an_error() {
    let (mut ws, _ctx) = arbeitsbereich("grenze", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 10.0)));
    ws.plugins.document.set_model_point_limit(7);
    let e = dienste(&mut ws).model_profiles(FAELLE, id.0).unwrap_err();
    assert!(e.contains("zu groß") && e.contains('8'), "{e}");
    ws.plugins.document.set_model_point_limit(8);
    assert_eq!(profile(&mut ws, id).len(), 1);
    assert_eq!(
        planora_app::plugin_model::MAX_PROFILE_POINTS,
        1_000_000,
        "Vorgabe"
    );
}

/// Ein abgelehntes `model-read`: kein Speicher, keine Meldung.
#[test]
fn denied_right_no_cache() {
    let (mut ws, ctx) = arbeitsbereich("abgelehnt", Recht::Deklariert);
    skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 10.0)));
    ws.plugins.host.run_command(FAELLE, "modell-recht");
    let ask = ws
        .plugins
        .host
        .poll()
        .into_iter()
        .find_map(|e| match e {
            HostEvent::Ask {
                generation,
                request,
                right: Right::ModelRead,
                ..
            } => Some((generation, request)),
            _ => None,
        })
        .expect("fragt nach model-read");
    ws.plugins.host.answer(FAELLE, ask.0, ask.1, Answer::Deny);
    let _ = bild_meldungen(&mut ws, &ctx);
    // Die Dienste selbst (ohne Rechteprüfung des Hosts) haben nichts bereitliegen.
    assert!(dienste(&mut ws).model_sketches(FAELLE).is_err());
}

/// Die Grenzen, die der Plug-in-Host vor dem Kopieren prüft, sind dieselben wie im Programm
/// (`planora_feature::plugin_bodies`): sonst lehnte der Host ab, was das Programm nähme, oder
/// kopierte mehr, als es nimmt.
#[test]
fn host_grenzen_der_koerper_wie_im_programm() {
    use planora_feature::plugin_bodies as pb;
    assert_eq!(
        planora_plugin_host::MAX_RECIPE_POINTS,
        pb::MAX_PROFILE_POINTS
    );
    assert_eq!(planora_plugin_host::MAX_BODY_NAME_CHARS, pb::MAX_NAME_CHARS);
    assert_eq!(
        planora_plugin_host::MAX_BODY_FOLDER_CHARS,
        pb::MAX_FOLDER_CHARS
    );
    assert_eq!(planora_plugin_host::MAX_BODY_NOTE_CHARS, pb::MAX_NOTE_CHARS);
    assert_eq!(planora_plugin_host::MAX_BODY_PARAMS, pb::MAX_PARAMS_BYTES);
    assert_eq!(
        planora_plugin_host::MAX_STEP_BODY_BYTES,
        pb::MAX_STEP_BODY_BYTES
    );
    assert_eq!(pb::MAX_STEP_BODY_BYTES, 256 << 20);
}

/// Legt einen Plug-in-Körper des Plug-ins „planora.anderes“ direkt im Dokument an.
fn plugin_koerper(ws: &mut Workspace) -> FeatureId {
    let s = &mut ws.active_tab_mut().state;
    let id = FeatureId(s.document.next_id());
    let profil = KProfile {
        outer: ProfileLoop::polygon(&[
            DVec2::new(0.0, 0.0),
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(0.0, 10.0),
        ])
        .unwrap(),
        holes: Vec::new(),
    };
    s.document
        .apply_plugin_bodies(
            "planora.anderes",
            "Anderes",
            vec![PluginBodyOp::Insert {
                id,
                name: "Körper".into(),
                body: NewPluginBody {
                    recipe: NewRecipe::Extrude {
                        frame: Frame::WORLD,
                        profile: profil,
                        depth: 4.0,
                        direction: ExtrudeDirection::OneSide,
                    },
                    color: None,
                    folder: None,
                    note: None,
                    params: b"x".to_vec().into(),
                    probe: None,
                },
            }],
        )
        .unwrap();
    s.refresh();
    id
}

/// Körper werden unter der Kennung ihres Erstellers gemeldet: neu, gelöscht, nichts sonst.
#[test]
fn on_model_meldet_geloeschten_koerper() {
    let (mut ws, ctx) = arbeitsbereich("koerper", Recht::Erlaubt);
    let _ = bild_meldungen(&mut ws, &ctx);
    let id = plugin_koerper(&mut ws);
    let m = modell(&bild_meldungen(&mut ws, &ctx));
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(
        m[0].starts_with(&format!("modell [{}]", id.0)),
        "neu: {m:?}"
    );
    // Nichts geändert: keine Meldung.
    assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
    // Der Nutzer löscht den Körper: er meldet sich unter seiner Kennung.
    ws.active_tab_mut().state.delete_feature(id).unwrap();
    let m = modell(&bild_meldungen(&mut ws, &ctx));
    assert_eq!(m.len(), 1, "{m:?}");
    assert!(
        m[0].starts_with(&format!("modell [{}]", id.0)),
        "gelöscht: {m:?}"
    );
    assert_eq!(modell(&bild_meldungen(&mut ws, &ctx)), Vec::<String>::new());
}

// ---- Etappe 6, Task 8: Körper lesen und prüfen ----------------------------------------------

/// Ein Quader des Nutzers (Eckpunkt `origin`, Maße `size`).
fn nutzer_quader(ws: &mut Workspace, origin: DVec3, size: DVec3) -> FeatureId {
    let t = ws.active_tab_mut();
    let id = t
        .state
        .add_feature(None, planora_feature::FeatureKind::Box { size, origin })
        .unwrap();
    t.observe_history(false);
    id
}

/// Ein Würfel als Netz-Körper (Kantenlänge 10 mm).
fn netz_wuerfel(ws: &mut Workspace) -> FeatureId {
    let cube = planora_exchange::ExchangeMesh {
        positions: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
        ],
        indices: vec![
            0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 1, 5, 0, 5, 4, 3, 7, 6, 3, 6, 2, 0, 4, 7, 0, 7,
            3, 1, 2, 6, 1, 6, 5,
        ],
    };
    let s = &mut ws.active_tab_mut().state;
    s.import_mesh("Würfel", std::sync::Arc::new(cube), 10.0)
        .unwrap();
    s.bodies.last().expect("Netz-Körper").source.feature
}

#[test]
fn liste_mit_huelle_und_volumen() {
    let (mut ws, _ctx) = arbeitsbereich("liste", Recht::Erlaubt);
    let quader = nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    let fremd = plugin_koerper(&mut ws);
    let liste = dienste(&mut ws).model_bodies(FAELLE).unwrap();
    assert_eq!(liste.len(), 2, "{liste:?}");
    let a = liste.iter().find(|b| b.id == quader.0).expect("Quader");
    assert_eq!(a.owner, None);
    assert!((a.volume.unwrap() - 500.0).abs() < 1e-6, "{:?}", a.volume);
    let breite = (a.max.0 - a.min.0, a.max.1 - a.min.1, a.max.2 - a.min.2);
    assert!(nah3(breite, DVec3::new(10.0, 10.0, 5.0)), "{breite:?}");
    let b = liste
        .iter()
        .find(|b| b.id == fremd.0)
        .expect("Plug-in-Körper");
    assert_eq!(b.owner.as_deref(), Some("planora.anderes"));
    assert_eq!(b.name, "Körper");
    assert!((b.volume.unwrap() - 400.0).abs() < 1e-6, "{:?}", b.volume);
    assert!(nah3(b.max, DVec3::new(10.0, 10.0, 4.0)), "{:?}", b.max);
}

#[test]
fn netz_koerper_hat_kein_volumen() {
    let (mut ws, _ctx) = arbeitsbereich("liste-netz", Recht::Erlaubt);
    let netz = netz_wuerfel(&mut ws);
    let liste = dienste(&mut ws).model_bodies(FAELLE).unwrap();
    assert_eq!(liste.len(), 1, "{liste:?}");
    assert_eq!(liste[0].id, netz.0);
    assert_eq!(liste[0].volume, None, "Netz-Körper: kein Volumen");
    assert!(nah3(
        (
            liste[0].max.0 - liste[0].min.0,
            liste[0].max.1 - liste[0].min.1,
            liste[0].max.2 - liste[0].min.2
        ),
        DVec3::new(10.0, 10.0, 10.0)
    ));
}

#[test]
fn abstand_und_beruehrung() {
    let (mut ws, _ctx) = arbeitsbereich("abstand", Recht::Erlaubt);
    let a = nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    let getrennt = nutzer_quader(
        &mut ws,
        DVec3::new(13.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 5.0),
    );
    let beruehrt = nutzer_quader(
        &mut ws,
        DVec3::new(0.0, 10.0, 0.0),
        DVec3::new(10.0, 10.0, 5.0),
    );
    let drin = nutzer_quader(
        &mut ws,
        DVec3::new(2.0, 2.0, 1.0),
        DVec3::new(3.0, 3.0, 2.0),
    );
    let mut s = dienste(&mut ws);
    let d = s.model_distance(FAELLE, a.0, getrennt.0).unwrap();
    assert!((d - 3.0).abs() < 1e-6, "getrennt: {d}");
    let d = s.model_distance(FAELLE, a.0, beruehrt.0).unwrap();
    assert!(d.abs() < 1e-6, "berührend: {d}");
    let d = s.model_distance(FAELLE, a.0, drin.0).unwrap();
    assert!(d.abs() < 1e-6, "ineinander: {d}");
    assert_eq!(
        s.model_distance(FAELLE, a.0, 987_654).unwrap_err(),
        "unknown-body"
    );
}

#[test]
fn ueberschneidung_volumen() {
    let (mut ws, _ctx) = arbeitsbereich("ueberschneidung", Recht::Erlaubt);
    let a = nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    let eins = nutzer_quader(
        &mut ws,
        DVec3::new(9.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 5.0),
    );
    let weit = nutzer_quader(
        &mut ws,
        DVec3::new(13.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 5.0),
    );
    let netz = netz_wuerfel(&mut ws);
    let mut s = dienste(&mut ws);
    let v = s.model_interference(FAELLE, a.0, eins.0).unwrap();
    assert!((v - 50.0).abs() < 1e-4, "1 mm überlappend: {v}");
    let v = s.model_interference(FAELLE, a.0, weit.0).unwrap();
    assert_eq!(v, 0.0, "getrennt");
    assert_eq!(
        s.model_interference(FAELLE, a.0, 987_654).unwrap_err(),
        "unknown-body"
    );
    // Ein Netz-Körper hat kein Volumen: Fehler.
    let e = s.model_interference(FAELLE, a.0, netz.0).unwrap_err();
    assert!(e.starts_with("unsupported: "), "{e}");
    assert!(e.contains("Netz-Körper"), "{e}");
}

/// Berührende, gekrümmte Körper: Scheitert die Überschneidungsrechnung des Kerns (etwa bei
/// einer Berührung), antwortet `distance` trotzdem mit dem Wert von `closest`.
#[test]
fn abstand_bei_beruehrenden_gekruemmten_koerpern() {
    let (mut ws, _ctx) = arbeitsbereich("abstand-rund", Recht::Erlaubt);
    let quader = nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    // Zylinder (Radius 2, Höhe 5) auf der Oberseite des Quaders, Mantel berührt die Kante x = 10.
    let t = ws.active_tab_mut();
    let zyl = t
        .state
        .add_feature(
            None,
            planora_feature::FeatureKind::Cylinder {
                radius: 2.0,
                height: 5.0,
                origin: DVec3::new(12.0, 5.0, 0.0),
            },
        )
        .unwrap();
    t.observe_history(false);
    let mut s = dienste(&mut ws);
    let d = s.model_distance(FAELLE, quader.0, zyl.0).unwrap();
    assert!(d.abs() < 1e-6, "berührend: {d}");
    // Mit Spalt von 1 mm.
    drop(s);
    let t = ws.active_tab_mut();
    let weit = t
        .state
        .add_feature(
            None,
            planora_feature::FeatureKind::Cylinder {
                radius: 2.0,
                height: 5.0,
                origin: DVec3::new(13.0, 5.0, 0.0),
            },
        )
        .unwrap();
    t.observe_history(false);
    let mut s = dienste(&mut ws);
    let d = s.model_distance(FAELLE, quader.0, weit.0).unwrap();
    assert!((d - 1.0).abs() < 1e-6, "Spalt: {d}");
}

#[test]
fn abbruch_ueber_die_frist() {
    let (mut ws, _ctx) = arbeitsbereich("frist", Recht::Erlaubt);
    let a = nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    let b = nutzer_quader(
        &mut ws,
        DVec3::new(13.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 5.0),
    );
    let mut s = dienste(&mut ws);
    s.model_deadline(FAELLE, Instant::now());
    let e = s.model_distance(FAELLE, a.0, b.0).unwrap_err();
    assert!(e.contains("abgebrochen"), "{e}");
    // Die Frist gilt nur für den einen Aufruf: der nächste ohne Meldung läuft durch.
    let d = s.model_distance(FAELLE, a.0, b.0).unwrap();
    assert!((d - 3.0).abs() < 1e-6, "{d}");
}

/// Restpunkte Task 13 (E2-018): Auch `sketches`, `profiles`, `profile` und `bodies` brechen bei
/// der harten Frist des Aufrufs ab (`cancelled: …`); die Frist gilt nur für den einen Aufruf.
#[test]
fn model_queries_stop_at_deadline() {
    let (mut ws, _ctx) = arbeitsbereich("frist-abfragen", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 10.0)));
    nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    let mut s = dienste(&mut ws);
    let key = s.model_profiles(FAELLE, id.0).unwrap()[0].key.clone();
    let abgebrochen = |e: String| assert!(e.starts_with("cancelled: "), "{e}");
    s.model_deadline(FAELLE, Instant::now());
    abgebrochen(s.model_sketches(FAELLE).unwrap_err());
    s.model_deadline(FAELLE, Instant::now());
    abgebrochen(s.model_profiles(FAELLE, id.0).unwrap_err());
    s.model_deadline(FAELLE, Instant::now());
    abgebrochen(s.model_profile(FAELLE, id.0, &key).unwrap_err());
    s.model_deadline(FAELLE, Instant::now());
    abgebrochen(s.model_bodies(FAELLE).unwrap_err());
    // Ohne Meldung (oder mit einer Frist in der Zukunft) laufen sie durch.
    assert_eq!(s.model_sketches(FAELLE).unwrap().len(), 1);
    s.model_deadline(FAELLE, Instant::now() + Duration::from_secs(60));
    assert_eq!(s.model_profiles(FAELLE, id.0).unwrap().len(), 1);
    assert!(s.model_profile(FAELLE, id.0, &key).unwrap().is_some());
    assert_eq!(s.model_bodies(FAELLE).unwrap().len(), 1);
}

/// Der Befehl `koerper` von `test-faelle` mit dem Fall `fall` (siehe Modulbeschreibung).
fn koerper_fall(ws: &mut Workspace, ctx: &egui::Context, fall: u64) -> Vec<String> {
    plugin_document::run_command_in(
        ws,
        FAELLE,
        "koerper",
        planora_plugin_host::runtime::CommandContext {
            workspace: None,
            target: Some(fall),
        },
    );
    bild_meldungen(ws, ctx)
}

#[test]
fn plugin_liest_koerper_ueber_die_schnittstelle() {
    let (mut ws, ctx) = arbeitsbereich("schnittstelle", Recht::Erlaubt);
    let a = nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    nutzer_quader(
        &mut ws,
        DVec3::new(13.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 5.0),
    );
    let m = koerper_fall(&mut ws, &ctx, 15);
    let liste = m.iter().find(|t| t.starts_with("liste ")).expect("liste");
    assert!(
        liste.contains(&format!("{} ", a.0)) && liste.contains("500.000"),
        "{liste}"
    );
    let m = koerper_fall(&mut ws, &ctx, 16);
    assert!(m.iter().any(|t| t == "abstand 3.000000"), "{m:?}");
    let m = koerper_fall(&mut ws, &ctx, 17);
    assert!(m.iter().any(|t| t == "ueberschneidung 0.000000"), "{m:?}");
}

#[test]
fn hervorheben_bis_naechster_aufruf_oder_ende() {
    let (mut ws, ctx) = arbeitsbereich("hervor", Recht::Erlaubt);
    let a = nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    let b = nutzer_quader(
        &mut ws,
        DVec3::new(13.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 5.0),
    );
    let _ = bild_meldungen(&mut ws, &ctx);
    assert!(ws.active_tab().state.plugin_highlight.is_empty());
    assert!(ws.active_tab().state.plugin_marks().is_empty());
    // hervor: beide Körper, ihre Flächen (je 6) gehen in die Markierungen der Szene.
    let m = koerper_fall(&mut ws, &ctx, 18);
    assert!(m.iter().any(|t| t == "hervor 2"), "{m:?}");
    let _ = bild_meldungen(&mut ws, &ctx);
    assert_eq!(ws.active_tab().state.plugin_highlight, vec![a, b]);
    let marks = ws.active_tab().state.plugin_marks();
    assert_eq!(marks.len(), 12, "6 Flächen je Quader");
    assert!(
        marks
            .iter()
            .all(|p| matches!(p, planora_render::Pick::Face(_)))
    );
    // hervor-aus: leer.
    let _ = koerper_fall(&mut ws, &ctx, 19);
    let _ = bild_meldungen(&mut ws, &ctx);
    assert!(ws.active_tab().state.plugin_highlight.is_empty());
    assert!(ws.active_tab().state.plugin_marks().is_empty());
    // Wieder an, dann das Plug-in abschalten: die Hervorhebung endet mit der Instanz.
    let _ = koerper_fall(&mut ws, &ctx, 18);
    let _ = bild_meldungen(&mut ws, &ctx);
    assert_eq!(ws.active_tab().state.plugin_highlight.len(), 2);
    ws.plugins.host.set_enabled(FAELLE, false);
    let _ = bild_meldungen(&mut ws, &ctx);
    assert!(ws.active_tab().state.plugin_highlight.is_empty());
    assert!(ws.active_tab().state.plugin_marks().is_empty());
}

#[test]
fn hervorheben_ersetzt_und_verwirft_unbekannte() {
    let (mut ws, _ctx) = arbeitsbereich("hervor-ersetzt", Recht::Erlaubt);
    let a = nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    let b = nutzer_quader(
        &mut ws,
        DVec3::new(13.0, 0.0, 0.0),
        DVec3::new(10.0, 10.0, 5.0),
    );
    let mut s = dienste(&mut ws);
    s.model_highlight(FAELLE, vec![a.0, 987_654]);
    drop(s);
    plugin_document::sync(&mut ws);
    assert_eq!(
        ws.active_tab().state.plugin_highlight,
        vec![a],
        "unbekannte fallen weg"
    );
    // Der nächste Aufruf ersetzt, er ergänzt nicht.
    let mut s = dienste(&mut ws);
    s.model_highlight(FAELLE, vec![b.0]);
    drop(s);
    plugin_document::sync(&mut ws);
    assert_eq!(ws.active_tab().state.plugin_highlight, vec![b]);
}

#[test]
fn lesen_braucht_model_read() {
    // Im Manifest nicht verlangt: Lese-Aufrufe scheitern, `highlight` bleibt wirkungslos.
    let (mut ws, ctx) = arbeitsbereich("ohne-recht", Recht::Keins);
    nutzer_quader(&mut ws, DVec3::ZERO, DVec3::new(10.0, 10.0, 5.0));
    let m = koerper_fall(&mut ws, &ctx, 15);
    assert!(
        !m.iter().any(|t| t.starts_with("liste ")),
        "ohne Recht keine Liste: {m:?}"
    );
    let m = koerper_fall(&mut ws, &ctx, 18);
    assert!(!m.iter().any(|t| t.starts_with("hervor ")), "{m:?}");
    // `highlight` mit einer gültigen Kennung erreicht die Rechteprüfung des Hosts: ohne Recht
    // ohne Wirkung; das folgende `bodies` meldet den Rechtefehler.
    let id = ws.active_tab().state.bodies[0].source.feature.0;
    let m = koerper_fall(&mut ws, &ctx, id * 100 + 20);
    let fest = m
        .iter()
        .find(|t| t.starts_with("hervor-fest "))
        .unwrap_or_else(|| panic!("{m:?}"));
    assert!(
        fest.contains("model-read") && !fest.ends_with(" ok"),
        "Rechtefehler erwartet: {fest}"
    );
    let _ = bild_meldungen(&mut ws, &ctx);
    assert!(ws.active_tab().state.plugin_highlight.is_empty());
}

/// Profil-Kennungen (Etappe 6, Task 9): `key` ist gefüllt und `model.profile` findet das Profil
/// nach einer Maßänderung wieder; ein verlorenes Profil ist `Ok(None)`.
#[test]
fn profil_uebersteht_mass_aenderung() {
    let (mut ws, _ctx) = arbeitsbereich("profil-mass", Recht::Erlaubt);
    let mut ids = None;
    let id = skizze(&mut ws, xy(), |sk| {
        ids = Some(
            sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(20.0, 10.0))
                .unwrap(),
        );
    });
    let ids = ids.unwrap();
    let p = profile(&mut ws, id);
    assert_eq!(p.len(), 1);
    let key = p[0].key.clone();
    assert!(key.starts_with("p1:"), "{key}");
    // Breite ändern: die rechte Kante wandert von x = 20 nach x = 30
    aendern(&mut ws, id, |sk| {
        sk.set_point_xy(ids.points[1], 30.0, 0.0).unwrap();
        sk.set_point_xy(ids.points[2], 30.0, 10.0).unwrap();
    });
    let mut d = dienste(&mut ws);
    let found = d
        .model_profile(FAELLE, id.0, &key)
        .unwrap()
        .expect("gefunden");
    let xs: Vec<f64> = found
        .outer
        .iter()
        .flat_map(|s| match s {
            Segment::Line((a, _, c, _)) => vec![*a, *c],
            _ => vec![],
        })
        .collect();
    assert!(xs.iter().any(|x| nah(*x, 30.0)), "{xs:?}");
    assert!(!xs.iter().any(|x| nah(*x, 20.0)), "{xs:?}");
    // der heutige Schlüssel zeigt wieder auf dasselbe Profil
    let again = d.model_profile(FAELLE, id.0, &found.key).unwrap().unwrap();
    assert_eq!(again, found);
}

#[test]
fn verlorenes_profil_ist_none() {
    let (mut ws, _ctx) = arbeitsbereich("profil-weg", Recht::Erlaubt);
    let mut lines = None;
    let id = skizze(&mut ws, xy(), |sk| {
        lines = Some(
            sk.add_rectangle(DVec2::new(0.0, 0.0), DVec2::new(20.0, 10.0))
                .unwrap()
                .lines,
        );
    });
    let key = profile(&mut ws, id)[0].key.clone();
    aendern(&mut ws, id, |sk| {
        sk.remove_curve(lines.unwrap()[0]).unwrap()
    });
    let mut d = dienste(&mut ws);
    assert_eq!(d.model_profile(FAELLE, id.0, &key), Ok(None));
    // kaputte Kennung ist ebenfalls keine Fehlermeldung
    assert_eq!(d.model_profile(FAELLE, id.0, "kaputt"), Ok(None));
    // unbekannte Skizze ist ein Fehler wie bei `profiles`
    assert!(d.model_profile(FAELLE, 999_999, &key).is_err());
}

#[test]
fn riesige_kennung_ist_none() {
    let (mut ws, _ctx) = arbeitsbereich("profil-riesig", Recht::Erlaubt);
    let id = skizze(&mut ws, xy(), |sk| kreis(sk, (0.0, 0.0), 1.0));
    let key = profile(&mut ws, id)[0].key.clone();
    let piece = key.strip_prefix("p1:").unwrap().split('|').next().unwrap();
    let riesig = format!("p1:{}|", vec![piece; 20_000].join(","));
    let mut d = dienste(&mut ws);
    assert_eq!(d.model_profile(FAELLE, id.0, &riesig), Ok(None));
    assert!(d.model_profile(FAELLE, id.0, &key).unwrap().is_some());
}

// ---- Restpunkte Task 13 (E2-040): „Profil lesen“ des Beispiel-Plug-ins --------------------------

const HALLO: &str = "planora.beispiel-hallo";

/// Arbeitsbereich mit dem laufenden Beispiel-Plug-in 0.2 (`model-read` dauerhaft erlaubt).
fn arbeitsbereich_hallo(name: &str) -> (Workspace, egui::Context) {
    planora_i18n::set_global(planora_i18n::german());
    let root = common::temp_root(&format!("planora-plugin-model-{name}"));
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../planora-plugin-host/tests/data/beispiel-hallo.pcplugin");
    let pkg = Package::read(&std::fs::read(file).unwrap()).unwrap();
    plugin_places::install(&p, &pkg, None).unwrap();
    let mut config = Config::default();
    config.plugins.insert(
        HALLO.to_string(),
        planora_project::config::PluginConfig {
            enabled: true,
            rights: std::collections::BTreeMap::from([(
                "model-read".to_string(),
                "allowed".to_string(),
            )]),
            author: Some("Dennis Guse".to_string()),
            net_hosts: Vec::new(),
            source: Some("file".to_string()),
            folder: None,
            folder_write: false,
            settings: Default::default(),
        },
    );
    let mut ws = Workspace::new(None, config.clone());
    std::fs::create_dir_all(root.join("cfg")).unwrap();
    ws.config_path = root.join("cfg").join("config.json");
    ws.plugins = Plugins::new(p, &config);
    ws.plugins.host.set_language("de");
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    theme::apply(&ctx, true);
    let start = Instant::now();
    while ws
        .plugins
        .host
        .entries()
        .iter()
        .any(|e| e.state == EntryState::Loading)
    {
        bild(&mut ws, &ctx);
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
    let running = ws
        .plugins
        .host
        .entries()
        .iter()
        .any(|e| e.id == HALLO && e.state == EntryState::Running);
    assert!(running, "Beispiel-Hallo läuft");
    (ws, ctx)
}

/// „Profil lesen“: Der Befehl öffnet den Dialog mit dem Profil-Feld; „OK“ mit einem gewählten
/// Profil liest es über `model.profiles` und meldet die Segmente; ohne Wahl „Kein Profil
/// gewählt.“
#[test]
fn hallo_profile_read() {
    use planora_plugin_host::runtime::{DialogEvent, FieldValue, Picked};
    let (mut ws, ctx) = arbeitsbereich_hallo("hallo-profil");
    let id = skizze(&mut ws, xy(), |sk| {
        rechteck(sk, (0.0, 0.0), (40.0, 30.0));
        kreis(sk, (20.0, 15.0), 5.0);
    });
    ws.plugins.host.run_command(HALLO, "profil-lesen");
    for _ in 0..3 {
        bild(&mut ws, &ctx);
    }
    assert_eq!(ws.plugins.dialogs.len(), 1, "Dialog offen");
    assert_eq!(ws.plugins.dialogs[0].spec.id, "profil");
    // Das Rechteck mit Loch (Index wie in `profiles()` der Skizze).
    let (index, key) = {
        let sk = ws.active_tab().state.document.sketch_of(id).unwrap();
        let ex = sk.profiles();
        let i = ex
            .profiles
            .iter()
            .position(|p| p.holes.len() == 1)
            .expect("Rechteck mit Loch");
        (i, planora_sketch::profile_key(&ex.refs[i]))
    };
    ws.plugins.dialogs.clear();
    plugin_document::publish(&mut ws);
    ws.plugins.host.dialog_event(
        HALLO,
        "profil",
        DialogEvent::Ok(vec![(
            "profil".into(),
            FieldValue::Picked(Picked::Profile((id.0, index as u32, key))),
        )]),
    );
    let mut gesehen = Vec::new();
    for _ in 0..3 {
        gesehen.extend(bild_meldungen(&mut ws, &ctx));
    }
    assert!(
        gesehen
            .iter()
            .any(|m| m.ends_with("Profil: 4 Segmente außen, 1 Löcher mit 1 Segmenten.")),
        "{gesehen:?}"
    );
    // OK ohne gewähltes Profil.
    ws.plugins.host.dialog_event(
        HALLO,
        "profil",
        DialogEvent::Ok(vec![("profil".into(), FieldValue::Picked(Picked::None))]),
    );
    let mut gesehen = Vec::new();
    for _ in 0..3 {
        gesehen.extend(bild_meldungen(&mut ws, &ctx));
    }
    assert!(
        gesehen.iter().any(|m| m.ends_with("Kein Profil gewählt.")),
        "{gesehen:?}"
    );
}

/// Umordnen in der Zeitleiste (Task 8) zählt als Modelländerung: Der Zwischenspeicher der
/// Dienste ist danach ungültig und liefert die Skizzen in der neuen Reihenfolge.
#[test]
fn model_cache_ist_nach_umordnen_ungueltig() {
    use planora_feature::{DropGroup, DropTarget};
    let (mut ws, _ctx) = arbeitsbereich("umordnen", Recht::Erlaubt);
    let a = skizze(&mut ws, xy(), |sk| rechteck(sk, (0.0, 0.0), (10.0, 5.0)));
    let b = skizze(&mut ws, xy(), |sk| kreis(sk, (0.0, 0.0), 3.0));
    let ids = |ws: &mut Workspace| -> Vec<u64> {
        dienste(ws)
            .model_sketches(FAELLE)
            .unwrap()
            .iter()
            .map(|i| i.id)
            .collect()
    };
    assert_eq!(ids(&mut ws), vec![a.0, b.0]);
    let doc = &mut ws.active_tab_mut().state.document;
    let m = doc.model_edit_count();
    doc.move_steps(&[b], DropTarget::Before(a), DropGroup::Outside)
        .unwrap();
    assert_eq!(doc.model_edit_count(), m + 1);
    assert_eq!(ids(&mut ws), vec![b.0, a.0]);
}
