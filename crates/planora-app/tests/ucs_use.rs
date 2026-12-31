//! TP 7 E3, Task 7: Die Kinder eines Benutzerkoordinatensystems (O, X, Y, Z, XY, XZ, YZ) in den
//! Fenstern und Skizzen der App. Jedes Feld, das eine Konstruktionsebene, -achse oder einen
//! Konstruktionspunkt nimmt, nimmt auch das passende Kind: per Klick in der Ansicht (Auge an) und
//! per Klick im Baum (Auge egal). [`dialog_fields`] und [`sketch_fields`] zählen die Felder auf.
//! 1920×1080, ohne Fenster.

use egui::{Event, Modifiers, PointerButton, Pos2, Rect, pos2};
use glam::{Vec2, Vec3};
use planora_app::axis_dialog::AxisDialog;
use planora_app::axis_info::AxisCommand;
use planora_app::extrude_dialog::{ActiveField, DirectionKind, ExtentKind, ExtrudeForm, StartKind};
use planora_app::insert::canvas_dialog::{self, CanvasDialog};
use planora_app::insert::pick::{InsertTarget, TargetPick};
use planora_app::lost_projections_dialog::{LostAction, LostProjectionsDialog};
use planora_app::plane_dialog::{
    ExtentChoice, PlaneClick, PlaneCommand, PlaneDialog, PlanePick, SlotKind, SlotValue, describe,
};
use planora_app::point_dialog::PointDialog;
use planora_app::point_info::PointCommand;
use planora_app::pull_dialog::describe_direction;
use planora_app::pull_pick::{self, PickField, PullPick};
use planora_app::revolve_dialog::{
    AxisChoice, RevolveDirectionKind, RevolveField, RevolveForm, RevolveKind,
};
use planora_app::section_analysis::SectionDialog;
use planora_app::sketch_kinds::ToolKind;
use planora_app::sketch_view::{self, Mapper};
use planora_app::spun_profile_dialog::SpunField;
use planora_app::state::{AppState, IncludePick, PickFilter, StandardPlane};
use planora_app::surface_project_dialog::{self as spd, Field, ProjectKind, SurfaceDialog};
use planora_app::ucs_dialog::{UcsDialog, UcsSlot};
use planora_app::ucs_part::{ORIGIN, part_label};
use planora_app::{browser, fonts, theme};
use planora_feature::planes::{AxisRef, PathRef, PlaneBase, PlaneDef, PointRef, StdAxis};
use planora_feature::points::{PointDef, PointFeature};
use planora_feature::{
    CanvasBase, CanvasFeature, CanvasImage, CopySource, CopyTarget, CurveSource, DirRef,
    DirectionRef, Extent, ExtentTarget, ExtrudeDirection2, ExtrudeStart, FaceTarget, FeatureId,
    FeatureKind, Formulas, IncludeRef, IntersectTarget, PlaneId, RevolveAxisRef, SketchPlane,
    SnapRef, SpunAxis, UcsFeature, UcsPart, image_hash,
};
use planora_i18n::tr;
use planora_math::{DVec2, DVec3};
use planora_render::{OrbitCamera, Pick};
use std::sync::Arc;

const SCREEN: Rect = Rect {
    min: pos2(0.0, 0.0),
    max: pos2(1920.0, 1080.0),
};
const VIEW: Vec2 = Vec2::new(1920.0, 1080.0);

const O: UcsPart = UcsPart::Origin;
const X: UcsPart = UcsPart::Axis(StdAxis::X);
const XY: UcsPart = UcsPart::Plane(StandardPlane::XY);
/// Ursprung des BKS der Szene.
const AT: DVec3 = DVec3::new(30.0, 20.0, 10.0);

fn look(s: &mut AppState) {
    s.set_camera_mode(planora_feature::CameraMode::Perspective);
    *s.camera_mut() = OrbitCamera::from_yaw_pitch(
        Vec3::new(20.0, 15.0, 5.0),
        200.0,
        OrbitCamera::DEFAULT_YAW,
        OrbitCamera::DEFAULT_PITCH,
    );
    s.camera_mut()
        .look_along(Vec3::new(0.6, -0.8, 0.9), Vec3::Z);
    s.camera_mut().set_viewport(VIEW.x, VIEW.y);
}

fn add(s: &mut AppState, kind: FeatureKind) -> FeatureId {
    let id = s.add_feature_with(None, kind, Formulas::new()).unwrap();
    s.selected_feature = None;
    id
}

fn offset(s: &mut AppState, base: PlaneBase, distance: f64) -> FeatureId {
    s.add_plane(PlaneDef::Offset {
        base,
        distance,
        to: None,
    })
    .unwrap()
}

/// Konstruktionspunkt bei `p` als Schnitt dreier Versatzebenen; alles ausgeblendet.
fn point_at(s: &mut AppState, p: DVec3) -> FeatureId {
    let mut plane = |base, distance| {
        let id = offset(s, PlaneBase::Standard(base), distance);
        s.set_feature_hidden(id, true);
        PlaneBase::Plane(id)
    };
    let planes = [
        plane(StandardPlane::XY, p.z),
        plane(StandardPlane::YZ, p.x),
        plane(StandardPlane::XZ, -p.y),
    ];
    let def = PointDef::ThreePlanes(planes);
    let id = add(s, FeatureKind::Point(PointFeature { def }));
    s.set_feature_hidden(id, true);
    id
}

fn ucs_on(s: &mut AppState, at: PointRef) -> FeatureId {
    add(s, FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(at))))
}

/// „BKS 1“ bei [`AT`] (nicht gedreht), im Baum aufgeklappt, alle Kinder ausgeblendet.
fn scene() -> (AppState, FeatureId) {
    let mut s = AppState::new();
    look(&mut s);
    let p = point_at(&mut s, AT);
    let u = ucs_on(&mut s, PointRef::Construction(p));
    s.tree_ucs_open.insert(u);
    (s, u)
}

/// Skizze auf XY mit dem Rechteck (0,0)–(5,10) und einer Konstruktionslinie als Achse.
fn profile_sketch(s: &mut AppState) -> FeatureId {
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XY))
        .unwrap();
    s.open_sketch(id).unwrap();
    let sk = s.session_sketch_mut().unwrap().1;
    sk.add_rectangle(DVec2::ZERO, DVec2::new(5.0, 10.0))
        .unwrap();
    let a = sk.add_point(0.0, -2.0).unwrap();
    let b = sk.add_point(0.0, 12.0).unwrap();
    let axis = sk.add_line(a, b).unwrap();
    sk.set_construction(axis, true).unwrap();
    s.close_sketch();
    look(s);
    id
}

/// Eine Stelle, an der nur das Kind `part` liegt (abseits der übrigen Geometrie).
fn spot(part: UcsPart) -> DVec3 {
    AT + match part {
        UcsPart::Origin => DVec3::ZERO,
        UcsPart::Axis(StdAxis::X) => DVec3::X * 18.0,
        UcsPart::Axis(StdAxis::Y) => DVec3::Y * 18.0,
        UcsPart::Axis(StdAxis::Z) => DVec3::Z * 18.0,
        UcsPart::Plane(StandardPlane::XY) => DVec3::new(15.0, 12.0, 0.0),
        UcsPart::Plane(StandardPlane::XZ) => DVec3::new(15.0, 0.0, 12.0),
        UcsPart::Plane(StandardPlane::YZ) => DVec3::new(0.0, 15.0, 12.0),
    }
}

fn screen(s: &AppState, p: DVec3) -> Vec2 {
    s.camera().project(p.as_vec3(), VIEW).unwrap()
}

// ---- Baum und Oberfläche ohne Fenster --------------------------------------------------------

struct Ui {
    ctx: egui::Context,
    time: f64,
}

impl Ui {
    fn new() -> Ui {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        theme::apply(&ctx, true);
        Ui { ctx, time: 0.0 }
    }

    fn frame(&mut self, events: Vec<Event>, draw: &mut dyn FnMut(&mut egui::Ui)) {
        self.time += 0.05;
        let raw = egui::RawInput {
            screen_rect: Some(SCREEN),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let out = self.ctx.run_ui(raw, |ui| draw(ui));
        out.drop_without_applying_deltas();
    }

    fn click(&mut self, at: Pos2, draw: &mut dyn FnMut(&mut egui::Ui)) {
        let button = |pressed| Event::PointerButton {
            pos: at,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.time += 1.0;
        for events in [
            vec![Event::PointerMoved(at)],
            vec![Event::PointerMoved(at)],
            vec![button(true)],
            vec![button(false)],
            vec![],
        ] {
            self.frame(events, draw);
        }
    }
}

/// Klickt im Baum auf die Zeile des Kinds `part` des aufgeklappten BKS.
fn tree_click(s: &mut AppState, part: UcsPart) {
    let name = browser::ucs_part_name(part);
    let mut ui = Ui::new();
    for _ in 0..3 {
        ui.frame(vec![], &mut |u| browser::show(u, s));
    }
    let row = browser::row_rects(&ui.ctx)
        .into_iter()
        .find(|(n, _)| *n == name)
        .unwrap_or_else(|| panic!("Zeile „{name}“ fehlt"))
        .1;
    ui.click(row.center(), &mut |u| browser::show(u, s));
}

/// Klickt in der Ansicht der offenen Skizze auf den Weltpunkt `p`.
fn sketch_click(s: &mut AppState, p: DVec3) {
    let map = Mapper {
        camera: *s.camera(),
        frame: *s.session_sketch().unwrap().frame(),
        rect: SCREEN,
    };
    let at = map.to_screen3(map.frame.to_local(p)).unwrap();
    let mut ui = Ui::new();
    for _ in 0..3 {
        ui.frame(vec![], &mut |u| {
            sketch_view::show_overlay(u, SCREEN, s);
        });
    }
    ui.click(at, &mut |u| {
        sketch_view::show_overlay(u, SCREEN, s);
    });
}

/// Achse und Punkt des BKS `u` oder des Ursprungs ([`ORIGIN`]) als Bezug.
fn axis_of(u: FeatureId, a: StdAxis) -> AxisRef {
    match u {
        ORIGIN => AxisRef::Standard(a),
        _ => AxisRef::Ucs(u, a),
    }
}

fn point_of(u: FeatureId) -> PointRef {
    match u {
        ORIGIN => PointRef::Origin,
        _ => PointRef::Ucs(u),
    }
}

fn include_of(u: FeatureId, part: UcsPart) -> IncludeRef {
    match part {
        UcsPart::Origin if u == ORIGIN => IncludeRef::Origin,
        UcsPart::Axis(a) if u == ORIGIN => IncludeRef::Axis(a),
        UcsPart::Origin => IncludeRef::UcsOrigin(u),
        UcsPart::Axis(a) => IncludeRef::UcsAxis(u, a),
        UcsPart::Plane(p) => IncludeRef::Plane(PlaneId::Ucs(u, p)),
    }
}

fn curve_of(u: FeatureId, part: UcsPart) -> CurveSource {
    match part {
        UcsPart::Axis(a) if u == ORIGIN => CurveSource::OriginAxis(a),
        UcsPart::Axis(a) => CurveSource::UcsAxis(u, a),
        _ => CurveSource::UcsOrigin(u),
    }
}

// ---- Felder der Fenster ----------------------------------------------------------------------

/// Ein Bild des offenen Fensters: holt den Klick ab, meldet das Wahlfeld an und sagt, ob das Feld
/// mit dem erwarteten Kind gefüllt ist.
type Probe = Box<dyn FnMut(&mut AppState) -> bool>;
/// Öffnet das Fenster mit dem Feld aktiv, für das BKS.
type Open = Box<dyn Fn(&mut AppState, FeatureId) -> Probe>;

struct DialogField {
    name: &'static str,
    part: UcsPart,
    open: Open,
}

fn field(
    name: &'static str,
    part: UcsPart,
    open: impl Fn(&mut AppState, FeatureId) -> Probe + 'static,
) -> DialogField {
    DialogField {
        name,
        part,
        open: Box::new(open),
    }
}

/// Was ein Auswahlfeld der Konstruktionsfenster mit dem Kind `part` enthält.
fn slot_value(kind: SlotKind, u: FeatureId, part: UcsPart) -> SlotValue {
    match part {
        UcsPart::Origin => SlotValue::Point(point_of(u)),
        UcsPart::Axis(a) if kind == SlotKind::Path => SlotValue::Path(PathRef::Axis(axis_of(u, a))),
        UcsPart::Axis(a) => SlotValue::Axis(axis_of(u, a)),
        UcsPart::Plane(p) => SlotValue::Base(PlaneBase::Ucs(u, p)),
    }
}

/// Das Kind, das ein Auswahlfeld der Art `kind` nimmt; `None` für Felder ohne Konstruktion.
fn part_for(kind: SlotKind) -> Option<UcsPart> {
    match kind {
        SlotKind::Base | SlotKind::PerpFace | SlotKind::Direction => Some(XY),
        SlotKind::Axis | SlotKind::Line | SlotKind::Path => Some(X),
        SlotKind::Point | SlotKind::ReferencePoint => Some(O),
        SlotKind::Face
        | SlotKind::Revolved
        | SlotKind::FacePoint
        | SlotKind::Edge
        | SlotKind::CenterObject => None,
    }
}

fn slot_kind(slots: &[SlotKind], slot: usize) -> SlotKind {
    slots.get(slot).copied().unwrap_or(SlotKind::ReferencePoint)
}

fn plane(name: &'static str, c: PlaneCommand, slot: usize, e: Option<ExtentChoice>) -> DialogField {
    let kind = slot_kind(c.slots(), slot);
    let part = part_for(kind).unwrap();
    field(name, part, move |_, u| {
        let mut d = PlaneDialog::new(c);
        if let Some(e) = e {
            d.set_extent(e);
        }
        assert_eq!(d.kinds()[slot], kind);
        d.set_active(slot);
        let want = slot_value(kind, u, part);
        Box::new(move |s| {
            let _ = d.sync(s);
            d.slot(slot) == Some(&want)
        })
    })
}

fn axis(name: &'static str, c: AxisCommand, slot: usize) -> DialogField {
    let kind = c.slots()[slot];
    let part = part_for(kind).unwrap();
    field(name, part, move |_, u| {
        let mut d = AxisDialog::new(c);
        d.set_active(slot);
        let want = slot_value(kind, u, part);
        Box::new(move |s| {
            let _ = d.sync(s);
            d.slot(slot) == Some(&want)
        })
    })
}

fn point(name: &'static str, c: PointCommand, slot: usize, e: Option<ExtentChoice>) -> DialogField {
    let kind = slot_kind(c.slots(), slot);
    let part = part_for(kind).unwrap();
    field(name, part, move |_, u| {
        let mut d = PointDialog::new(c);
        if let Some(e) = e {
            d.set_extent(e);
        }
        assert_eq!(d.kinds()[slot], kind);
        d.set_active(slot);
        let want = slot_value(kind, u, part);
        Box::new(move |s| {
            let _ = d.sync(s);
            d.slot(slot) == Some(&want)
        })
    })
}

/// Ein Bild eines Fensters in egui.
fn in_frame(mut show: impl FnMut(&egui::Context)) {
    Ui::new().frame(vec![], &mut |ui| show(ui.ctx()));
}

fn target(u: FeatureId) -> ExtentTarget {
    ExtentTarget::Base(PlaneBase::Ucs(u, StandardPlane::XY))
}

fn extrude(name: &'static str, active: ActiveField) -> DialogField {
    field(name, XY, move |s, u| {
        let sk = profile_sketch(s);
        let mut f = ExtrudeForm::new_create(s, sk, None);
        match active {
            ActiveField::StartObject => f.set_start(StartKind::Object),
            ActiveField::Target(side) => {
                f.set_direction(DirectionKind::TwoSides);
                f.set_extent(side, ExtentKind::ToObject);
            }
            ActiveField::Profiles => unreachable!(),
        }
        f.set_active(active);
        Box::new(move |s| {
            in_frame(|ctx| {
                f.show(ctx, s);
            });
            let Ok(spec) = f.spec(s) else {
                return false;
            };
            let o = &spec.options;
            let hit =
                |e: &Extent| matches!(e, Extent::ToObject { target: t, .. } if *t == target(u));
            let start = PlaneBase::Ucs(u, StandardPlane::XY);
            match active {
                ActiveField::StartObject => {
                    matches!(&o.start, ExtrudeStart::Object(b) if *b == start)
                }
                ActiveField::Target(0) => hit(&o.extent),
                _ => matches!(&o.direction, ExtrudeDirection2::TwoSides(b) if hit(&b.extent)),
            }
        })
    })
}

fn revolve(name: &'static str, part: UcsPart, active: RevolveField) -> DialogField {
    field(name, part, move |s, u| {
        let sk = profile_sketch(s);
        let mut f = RevolveForm::new_create(s, sk, None);
        if let RevolveField::Target(side) = active {
            f.set_kind(RevolveKind::ToObject);
            if side == 1 {
                f.set_direction(RevolveDirectionKind::TwoSides);
            }
        }
        f.set_active(active);
        Box::new(move |s| {
            in_frame(|ctx| {
                f.show(ctx, s);
            });
            match active {
                RevolveField::Target(side) => f.target(side) == Some(&target(u)),
                _ => {
                    let a = axis_of(u, StdAxis::X);
                    *f.axis() == AxisChoice::Other(RevolveAxisRef::Axis(a))
                }
            }
        })
    })
}

fn ucs(name: &'static str, part: UcsPart, slot: UcsSlot) -> DialogField {
    field(name, part, move |_, u| {
        let mut d = UcsDialog::new();
        d.set_active(slot);
        let want = match part {
            UcsPart::Axis(a) => Some(DirRef::Axis(axis_of(u, a))),
            UcsPart::Plane(p) => Some(DirRef::Plane(PlaneBase::Ucs(u, p))),
            UcsPart::Origin => None,
        };
        Box::new(move |s| {
            let _ = d.sync(s);
            if slot == UcsSlot::Snap {
                d.snap() == Some(&SnapRef::Point(point_of(u)))
            } else {
                want.is_some() && d.axis(slot) == want.as_ref()
            }
        })
    })
}

/// Entformschräge und Zugänglichkeit wählen die Richtung über denselben Wahlmodus.
fn pull(name: &'static str, part: UcsPart) -> DialogField {
    field(name, part, move |s, u| {
        s.pull_pick = Some(PullPick::new(PickField::Direction));
        let want = match part {
            UcsPart::Axis(a) if u == ORIGIN => DirectionRef::Axis(a),
            UcsPart::Axis(a) => DirectionRef::UcsAxis(u, a),
            UcsPart::Plane(p) => DirectionRef::Plane(PlaneBase::Ucs(u, p)),
            UcsPart::Origin => unreachable!(),
        };
        Box::new(move |s| {
            // Ein Klick der Ansicht geht hier durch `direction_from_pick`.
            if let Some(PlaneClick::View(p)) = s.plane_pick.take().and_then(|p| p.clicked) {
                let found = pull_pick::direction_from_pick(s, p);
                s.pull_pick.as_mut().unwrap().clicked = found;
            }
            s.pull_pick.as_ref().unwrap().clicked.as_ref() == Some(&want)
        })
    })
}

fn bare_pick(filter: PickFilter) -> PlanePick {
    PlanePick {
        filter,
        clicked: None,
        hit: None,
        missed: false,
        preview: None,
        axis_preview: None,
        point_preview: None,
        grip: None,
        second: None,
    }
}

/// Alle Felder der Fenster, die Konstruktionsgeometrie nehmen.
fn dialog_fields() -> Vec<DialogField> {
    use {AxisCommand as A, PlaneCommand as P, PointCommand as Q};
    let to = Some(ExtentChoice::ToObject);
    vec![
        // Konstruktionsebene
        plane("Versatzebene: Ebene", P::Offset, 0, None),
        plane("Versatzebene: Objekt", P::Offset, 1, to),
        plane("Ebene unter Winkel: Linie", P::Angle, 0, None),
        plane("Tangentialebene: Referenzebene", P::Tangent, 1, None),
        plane("Mittelebene: erste Ebene", P::Mid, 0, None),
        plane("Mittelebene: zweite Ebene", P::Mid, 1, None),
        plane("Lotrechte Ebene: Fläche", P::Perpendicular, 0, None),
        plane("Lotrechte Ebene: Objekt", P::Perpendicular, 1, to),
        plane("Ebene durch zwei Kanten: Kante 1", P::TwoEdges, 0, None),
        plane("Ebene durch zwei Kanten: Kante 2", P::TwoEdges, 1, None),
        plane("Ebene durch drei Punkte: Punkt 1", P::ThreePoints, 0, None),
        plane("Ebene durch drei Punkte: Punkt 2", P::ThreePoints, 1, None),
        plane("Ebene durch drei Punkte: Punkt 3", P::ThreePoints, 2, None),
        plane("Ebene entlang Pfad: Pfad", P::AlongPath, 0, None),
        plane("Ebene entlang Pfad: Objekt", P::AlongPath, 1, to),
        // Konstruktionsachse
        axis("Achse durch zwei Ebenen: erste", A::TwoPlanes, 0),
        axis("Achse durch zwei Ebenen: zweite", A::TwoPlanes, 1),
        axis("Achse durch zwei Punkte: Punkt 1", A::TwoPoints, 0),
        axis("Achse durch zwei Punkte: Punkt 2", A::TwoPoints, 1),
        axis("Achse lotrecht zur Fläche: Ebene", A::PerpToFace, 0),
        axis("Achse lotrecht zur Fläche: Punkt", A::PerpToFace, 1),
        // Konstruktionspunkt
        point("Punkt an Scheitelpunkt: Punkt", Q::AtPoint, 0, None),
        point("Punkt durch zwei Kanten: Kante 1", Q::TwoEdges, 0, None),
        point("Punkt durch zwei Kanten: Kante 2", Q::TwoEdges, 1, None),
        point("Punkt durch drei Ebenen: Ebene 1", Q::ThreePlanes, 0, None),
        point("Punkt durch drei Ebenen: Ebene 2", Q::ThreePlanes, 1, None),
        point("Punkt durch drei Ebenen: Ebene 3", Q::ThreePlanes, 2, None),
        point("Punkt an Kante und Ebene: Kante", Q::EdgePlane, 0, None),
        point("Punkt an Kante und Ebene: Ebene", Q::EdgePlane, 1, None),
        point("Punkt entlang Pfad: Pfad", Q::AlongPath, 0, None),
        point("Punkt entlang Pfad: Objekt", Q::AlongPath, 1, to),
        // Benutzerkoordinatensystem
        ucs("BKS: Fangpunkt", O, UcsSlot::Snap),
        ucs("BKS: Z-Achse (Achse)", X, UcsSlot::ZAxis),
        ucs("BKS: Z-Achse (Ebene)", XY, UcsSlot::ZAxis),
        ucs("BKS: X-Achse (Achse)", X, UcsSlot::XAxis),
        ucs("BKS: X-Achse (Ebene)", XY, UcsSlot::XAxis),
        // Extrusion, Drehen
        extrude("Extrusion: Startobjekt", ActiveField::StartObject),
        extrude("Extrusion: Auf Objekt, Seite 1", ActiveField::Target(0)),
        extrude("Extrusion: Auf Objekt, Seite 2", ActiveField::Target(1)),
        revolve("Drehen: Achse", X, RevolveField::Axis),
        revolve("Drehen: Achse bei Profilwahl", X, RevolveField::Profiles),
        revolve("Drehen: Auf Objekt, Seite 1", XY, RevolveField::Target(0)),
        revolve("Drehen: Auf Objekt, Seite 2", XY, RevolveField::Target(1)),
        // Prüfen
        field("Querschnittanalyse: Ebene", XY, |s, u| {
            let mut d = SectionDialog::new(s, None);
            Box::new(move |s| {
                if let Some(c) = s.plane_pick.take().and_then(|p| p.clicked) {
                    d.take_click(s, c);
                }
                s.plane_pick = Some(bare_pick(PickFilter::BASES));
                d.base == Some(PlaneBase::Ucs(u, StandardPlane::XY))
            })
        }),
        pull("Entformschräge, Zugänglichkeit: Richtung (Achse)", X),
        pull("Entformschräge, Zugänglichkeit: Richtung (Ebene)", XY),
        // Einfügen: Leinwand, SVG und DXF teilen das Wahlfeld.
        field("Leinwand, SVG, DXF: Ebene", XY, |s, u| {
            let mut t = TargetPick::new(s);
            Box::new(move |s| {
                t.sync(s);
                let want = SketchPlane::OnUcs(u, StandardPlane::XY);
                t.target() == Some(InsertTarget::Plane(want))
            })
        }),
    ]
}

/// Was die Ansicht am Kind `part` trifft, wie sie fragt: mit dem Filter des aktiven Felds.
fn view_hit(s: &AppState, part: UcsPart) -> Option<PlaneClick> {
    let filter = match (s.pull_pick.as_ref(), s.plane_pick.as_ref()) {
        (Some(p), _) => pull_pick::filter_for(p.field),
        (None, Some(p)) => p.filter,
        _ => panic!("kein Wahlfeld angemeldet"),
    };
    s.plane_click_at(screen(s, spot(part)), VIEW, filter)
}

#[test]
fn every_dialog_field_takes_the_visible_child_in_the_view() {
    for f in dialog_fields() {
        let (mut s, u) = scene();
        let mut probe = (f.open)(&mut s, u);
        assert!(!probe(&mut s), "{}: schon gefüllt", f.name);
        // Ausgeblendet trifft der Klick das Kind nicht.
        let child = PlaneClick::View(Pick::UcsPart(u, f.part));
        assert_ne!(view_hit(&s, f.part), Some(child), "{}", f.name);
        s.set_ucs_part_shown(u, f.part, true);
        assert_eq!(view_hit(&s, f.part), Some(child), "{}", f.name);
        s.plane_pick
            .get_or_insert(bare_pick(PickFilter::BASES))
            .clicked = Some(child);
        assert!(probe(&mut s), "{}: Klick in der Ansicht", f.name);
    }
}

#[test]
fn every_dialog_field_takes_the_child_in_the_tree_whatever_its_eye() {
    for f in dialog_fields() {
        for shown in [false, true] {
            let (mut s, u) = scene();
            s.set_ucs_part_shown(u, f.part, shown);
            let mut probe = (f.open)(&mut s, u);
            probe(&mut s);
            tree_click(&mut s, f.part);
            assert_eq!(s.primary_pick(), None, "{}: füllt statt zu wählen", f.name);
            assert!(probe(&mut s), "{}: Klick im Baum, Auge {shown}", f.name);
        }
    }
}

/// Die Tabelle nennt jedes Auswahlfeld der Konstruktionsfenster, das ein Kind nehmen kann.
#[test]
fn the_table_covers_every_slot_of_the_construction_windows() {
    let takes = |kinds: &[SlotKind]| kinds.iter().filter(|k| part_for(**k).is_some()).count();
    let object = |e: &[ExtentChoice]| usize::from(e.contains(&ExtentChoice::ToObject));
    let mut n = 0;
    for c in PlaneCommand::ALL {
        n += takes(c.slots()) + object(c.extents());
    }
    for c in AxisCommand::ALL {
        n += takes(c.slots());
    }
    for c in PointCommand::ALL {
        n += takes(c.slots()) + object(c.extents());
    }
    let windows = [
        "Versatzebene",
        "Ebene ",
        "Tangentialebene",
        "Mittelebene",
        "Lotrechte Ebene",
        "Achse ",
        "Punkt ",
    ];
    let rows = dialog_fields()
        .iter()
        .filter(|f| windows.iter().any(|w| f.name.starts_with(w)))
        .count();
    assert_eq!(rows, n);
}

/// Alle sieben Kinder, nicht nur je eines: O, X, Y, Z, XY, XZ, YZ.
#[test]
fn all_seven_children_are_delivered_from_view_and_tree() {
    for part in UcsPart::ALL {
        let (mut s, u) = scene();
        s.set_ucs_part_shown(u, part, true);
        let filter = PickFilter {
            axes: true,
            points: true,
            ..PickFilter::BASES
        };
        s.plane_pick = Some(bare_pick(filter));
        let child = PlaneClick::View(Pick::UcsPart(u, part));
        assert_eq!(view_hit(&s, part), Some(child), "{part:?}");
        s.set_ucs_part_shown(u, part, false);
        tree_click(&mut s, part);
        assert_eq!(s.plane_pick.unwrap().clicked, Some(child), "{part:?}");
    }
}

/// Ohne passendes Feld wählt der Klick im Baum das Kind wie bisher.
#[test]
fn without_a_matching_field_the_tree_selects_the_child() {
    let (mut s, u) = scene();
    tree_click(&mut s, X);
    assert_eq!(s.primary_pick(), Some(Pick::UcsPart(u, X)));
    // Ein Ebenenfeld nimmt weder Achse noch Punkt.
    let (mut s, _) = scene();
    s.plane_pick = Some(bare_pick(PickFilter::BASES));
    tree_click(&mut s, X);
    tree_click(&mut s, O);
    assert_eq!(s.plane_pick.unwrap().clicked, None);
}

// ---- Texte -----------------------------------------------------------------------------------

#[test]
fn one_text_per_child_with_the_name_of_the_ucs() {
    let (s, u) = scene();
    let name = s.document.feature(u).unwrap().name.clone();
    for part in UcsPart::ALL {
        let own = browser::ucs_part_name(part);
        let text = tr!("ucs-value-part", name = name.clone(), part = own.clone());
        assert!(text.contains(&name) && text.ends_with(&own), "{text}");
        assert_eq!(part_label(&s, u, part), text);
        assert_eq!(describe(&s, &slot_value(SlotKind::Base, u, part)), text);
    }
    let x = part_label(&s, u, X);
    assert_eq!(describe(&s, &slot_value(SlotKind::Path, u, X)), x);
    let along = DirectionRef::UcsAxis(u, StdAxis::X);
    assert_eq!(describe_direction(&s, &along), x);
    let yz = StandardPlane::YZ;
    let t = TargetPick::with_plane(
        &s,
        SketchPlane::OnUcs(u, yz),
        s.document.ucs_plane(u, yz).unwrap(),
    );
    assert_eq!(t.label(&s), part_label(&s, u, UcsPart::Plane(yz)));
}

// ---- Bearbeiten: nur frühere, berechnete BKS ---------------------------------------------------

fn click(u: FeatureId, part: UcsPart) -> PlaneClick {
    PlaneClick::View(Pick::UcsPart(u, part))
}

/// Eigene Kinder und die eines späteren BKS sind nicht wählbar.
#[test]
fn editing_construction_refuses_own_and_later_children() {
    let (mut s, early) = scene();
    let own = offset(&mut s, PlaneBase::Standard(StandardPlane::XY), 5.0);
    let late = ucs_on(&mut s, PointRef::Origin);
    let mut d = PlaneDialog::edit(&s, own).unwrap();
    assert!(!d.take_click(&s, click(late, XY)));
    assert_eq!(d.error(), Some(tr!("plane-later-geometry")));
    assert!(d.take_click(&s, click(early, XY)));

    let axis = s
        .add_axis(planora_feature::axes::AxisDef::TwoPoints(
            PointRef::Origin,
            PointRef::Ucs(early),
        ))
        .unwrap();
    let last = ucs_on(&mut s, PointRef::Origin);
    let mut d = AxisDialog::edit(&s, axis).unwrap();
    d.set_active(0);
    assert!(!d.take_click(&s, click(last, O)));
    assert_eq!(d.error(), Some(tr!("axis-later-geometry")));
    assert!(d.take_click(&s, click(late, O)));

    let p = add(
        &mut s,
        FeatureKind::Point(PointFeature {
            def: PointDef::AtPoint(PointRef::Ucs(early)),
        }),
    );
    let after = ucs_on(&mut s, PointRef::Origin);
    let mut d = PointDialog::edit(&s, p).unwrap();
    d.set_active(0);
    assert!(!d.take_click(&s, click(after, O)));
    assert_eq!(d.error(), Some(tr!("point-later-geometry")));
    assert!(d.take_click(&s, click(last, O)));

    // BKS: die eigenen Kinder als Richtung.
    let mut d = UcsDialog::edit(&s, after).unwrap();
    d.set_active(UcsSlot::ZAxis);
    assert!(!d.take_click(&s, click(after, X)));
    assert!(d.error().is_some());
    assert!(d.take_click(&s, click(early, X)));
}

#[test]
fn editing_an_extrusion_or_revolve_refuses_a_later_ucs() {
    let (mut s, early) = scene();
    let sk = profile_sketch(&mut s);
    let mut f = RevolveForm::new_create(&s, sk, None);
    assert!(f.run(&mut s), "{:?}", s.message);
    let rev = s.document.features().last().unwrap().id;
    let mut f = ExtrudeForm::new_create(&s, sk, None);
    assert!(f.run(&mut s), "{:?}", s.message);
    let ext = s.document.features().last().unwrap().id;
    let late = ucs_on(&mut s, PointRef::Origin);

    let mut f = RevolveForm::edit(&s, rev).unwrap();
    f.set_active(RevolveField::Axis);
    f.take_click(&s, click(late, X));
    let wrong = AxisChoice::Other(RevolveAxisRef::Axis(AxisRef::Ucs(late, StdAxis::X)));
    assert_ne!(*f.axis(), wrong);
    f.set_active(RevolveField::Axis);
    f.take_click(&s, click(early, X));
    let right = AxisChoice::Other(RevolveAxisRef::Axis(AxisRef::Ucs(early, StdAxis::X)));
    assert_eq!(*f.axis(), right);
    f.set_kind(RevolveKind::ToObject);
    f.set_active(RevolveField::Target(0));
    f.take_click(&s, click(late, XY));
    assert_eq!(f.target(0), None);
    f.set_active(RevolveField::Target(0));
    f.take_click(&s, click(early, XY));
    assert_eq!(f.target(0), Some(&target(early)));

    let start = |f: &ExtrudeForm, s: &AppState| f.spec(s).ok().map(|x| x.options.start);
    let mut f = ExtrudeForm::edit(&s, ext).unwrap();
    f.set_start(StartKind::Object);
    f.set_active(ActiveField::StartObject);
    f.take_click(&s, click(late, XY));
    assert_eq!(start(&f, &s), None);
    f.set_active(ActiveField::StartObject);
    f.take_click(&s, click(early, XY));
    assert_eq!(
        start(&f, &s),
        Some(ExtrudeStart::Object(PlaneBase::Ucs(
            early,
            StandardPlane::XY
        )))
    );
}

#[test]
fn a_ucs_behind_the_marker_or_suppressed_gives_no_children() {
    for suppress in [false, true] {
        let (mut s, u) = scene();
        if suppress {
            s.document.set_suppressed(u, true).unwrap();
        } else {
            let at = s.document.index_of(u).unwrap();
            s.document.set_marker(at).unwrap();
        }
        s.refresh();
        let mut d = PlaneDialog::new(PlaneCommand::Offset);
        assert!(!d.take_click(&s, click(u, XY)));
        assert_eq!(d.error(), Some(tr!("ucs-part-failed")));
        let mut d = SectionDialog::new(&s, None);
        d.take_click(&s, click(u, XY));
        assert_eq!(d.base, None);
        let mut t = TargetPick::new(&s);
        t.take_click(&s, click(u, XY));
        assert_eq!(t.target(), None);
        for part in [X, XY] {
            let found = pull_pick::direction_from_pick(&mut s, Pick::UcsPart(u, part));
            assert_eq!(found, None, "{part:?}");
        }
    }
}

// ---- Leinwand --------------------------------------------------------------------------------

fn image() -> CanvasImage {
    let bytes = b"bild".to_vec();
    CanvasImage {
        hash: image_hash(&bytes),
        bytes: Arc::from(bytes),
        format: planora_exchange::ImageFormat::Png,
        width: 20,
        height: 10,
    }
}

#[test]
fn a_canvas_sits_on_a_child_plane_and_moves_to_an_earlier_one_only() {
    let (mut s, u) = scene();
    let xz = StandardPlane::XZ;
    let base = canvas_dialog::base_of(&SketchPlane::OnUcs(u, xz));
    assert_eq!(base, CanvasBase::Ucs(u, xz));
    let feature = CanvasFeature::new(planora_feature::ImageId(0), base);
    let id = s.insert_canvas(image(), feature).unwrap();
    let f = s.document.canvas_frame(id).unwrap();
    assert!(f.origin.distance(AT) < 1e-9, "{f:?}");
    assert!(f.z.distance(-DVec3::Y) < 1e-9, "{f:?}");
    let late = ucs_on(&mut s, PointRef::Origin);
    let mut d = CanvasDialog::edit(std::env::temp_dir(), &s, id).unwrap();
    let on = |u, p| Some(InsertTarget::Plane(SketchPlane::OnUcs(u, p)));
    assert_eq!(d.target.target(), on(u, xz));
    assert_eq!(d.target.label(&s), part_label(&s, u, UcsPart::Plane(xz)));
    d.target.take_click(&s, click(late, XY));
    assert_ne!(d.target.target(), on(late, StandardPlane::XY));
    d.target.take_click(&s, click(u, XY));
    assert_eq!(d.target.target(), on(u, StandardPlane::XY));
}

// ---- Skizze erstellen ------------------------------------------------------------------------

/// Die offene Skizze liegt auf der Kinderebene `p`: Lage und Achsen, Blick senkrecht darauf.
fn assert_sketch_on(s: &AppState, u: FeatureId, p: StandardPlane) {
    let id = s.open_sketch_id().expect("Skizze offen");
    let FeatureKind::Sketch(sf) = &s.document.feature(id).unwrap().kind else {
        panic!("keine Skizze");
    };
    assert_eq!(sf.plane, SketchPlane::OnUcs(u, p));
    let want = s.document.ucs_plane(u, p).unwrap();
    let f = *s.session_sketch().unwrap().frame();
    for (a, b) in [
        (f.origin, want.origin),
        (f.x, want.x),
        (f.y, want.y),
        (f.z, want.z),
    ] {
        assert!(a.distance(b) < 1e-9, "{f:?} {want:?}");
    }
    let look = (s.camera().eye() - s.camera().target)
        .normalize()
        .as_dvec3();
    assert!(look.distance(want.z) < 2e-2, "{look:?} {:?}", want.z);
}

/// BKS bei [`AT`], um X 30° und um Z 20° gedreht.
fn turned() -> (AppState, FeatureId) {
    let (mut s, u) = scene();
    s.document
        .update(u, |k| match k {
            FeatureKind::Ucs(f) => f.angles = [30.0, 0.0, 20.0],
            k => panic!("kein BKS: {k:?}"),
        })
        .unwrap();
    s.refresh();
    (s, u)
}

#[test]
fn create_sketch_on_a_preselected_child_plane() {
    for p in [StandardPlane::XY, StandardPlane::XZ, StandardPlane::YZ] {
        let (mut s, u) = turned();
        s.select_ucs_part(u, UcsPart::Plane(p));
        s.start_create_sketch().unwrap();
        assert_eq!(s.pending_pick, None);
        assert_sketch_on(&s, u, p);
    }
    // Achse und Ursprung sind keine Vorauswahl: Der Wahlmodus beginnt.
    for part in [X, O] {
        let (mut s, u) = turned();
        s.select_ucs_part(u, part);
        s.start_create_sketch().unwrap();
        assert!(s.pending_pick.is_some());
    }
}

#[test]
fn create_sketch_pick_mode_takes_a_child_plane_from_view_and_tree() {
    let (mut s, u) = scene();
    s.set_ucs_part_shown(u, XY, true);
    s.start_create_sketch().unwrap();
    let hit = s.plane_click_at(screen(&s, spot(XY)), VIEW, PickFilter::BASES);
    assert_eq!(hit, Some(click(u, XY)));
    s.pick_sketch_plane(hit.unwrap());
    assert_eq!(s.pending_pick, None);
    assert_sketch_on(&s, u, StandardPlane::XY);
    // Baum, Auge aus.
    let (mut s, u) = scene();
    s.start_create_sketch().unwrap();
    tree_click(&mut s, UcsPart::Plane(StandardPlane::YZ));
    assert_eq!(s.pending_pick, None);
    assert_sketch_on(&s, u, StandardPlane::YZ);
}

// ---- Felder in der offenen Skizze --------------------------------------------------------------

struct SketchField {
    name: &'static str,
    part: UcsPart,
    tool: ToolKind,
    /// Macht das Feld des Dialogs aktiv.
    focus: fn(&mut AppState),
    /// Steht das Kind im Feld bzw. in der Skizze?
    filled: fn(&AppState, FeatureId) -> bool,
}

fn included(s: &AppState, want: &IncludeRef) -> bool {
    let copies = &s.sketch_draft.as_ref().unwrap().copies;
    !copies.is_empty()
        && copies
            .iter()
            .all(|c| c.source == CopySource::Include(want.clone()))
}

fn project(s: &AppState) -> &spd::SurfaceProjectDialog {
    match s.surface_dialog.as_ref() {
        Some(SurfaceDialog::Project(d)) => d,
        other => panic!("{other:?}"),
    }
}

fn focus_project(s: &mut AppState, f: Field) {
    let Some(SurfaceDialog::Project(d)) = s.surface_dialog.as_mut() else {
        panic!("kein Dialog");
    };
    if f == Field::Direction {
        d.kind = ProjectKind::AlongVector;
    }
    d.focus = f;
}

fn xy_of(u: FeatureId) -> PlaneId {
    PlaneId::Ucs(u, StandardPlane::XY)
}

/// Steht im Feld „Richtung“ genau die Normale der Kinderebene XY des BKS `u`?
fn along_child_xy(s: &AppState, u: FeatureId) -> bool {
    let z = s.document.ucs_plane(u, StandardPlane::XY).unwrap().z;
    project(s).direction.as_ref().is_some_and(|d| {
        d.source == spd::DirectionSource::Plane(xy_of(u)) && d.vector.distance(z) < 1e-9
    })
}

/// Alle Felder und Werkzeuge der offenen Skizze, die Konstruktionsgeometrie nehmen.
fn sketch_fields() -> Vec<SketchField> {
    vec![
        SketchField {
            name: "3D-Geometrie einbeziehen: O",
            part: O,
            tool: ToolKind::Include3d,
            focus: |_| {},
            filled: |s, u| included(s, &include_of(u, O)),
        },
        SketchField {
            name: "3D-Geometrie einbeziehen: X",
            part: X,
            tool: ToolKind::Include3d,
            focus: |_| {},
            filled: |s, u| included(s, &include_of(u, X)),
        },
        SketchField {
            name: "3D-Geometrie einbeziehen: XY",
            part: XY,
            tool: ToolKind::Include3d,
            focus: |_| {},
            filled: |s, u| included(s, &IncludeRef::Plane(xy_of(u))),
        },
        SketchField {
            name: "Auf Fläche projizieren: Flächen",
            part: XY,
            tool: ToolKind::ProjectToSurface,
            focus: |s| focus_project(s, Field::Faces),
            filled: |s, u| project(s).faces == [FaceTarget::Plane(xy_of(u))],
        },
        SketchField {
            name: "Auf Fläche projizieren: Kurven",
            part: O,
            tool: ToolKind::ProjectToSurface,
            focus: |s| focus_project(s, Field::Curves),
            filled: |s, u| project(s).curves == [curve_of(u, O)],
        },
        SketchField {
            name: "Auf Fläche projizieren: Kurven (Achse)",
            part: X,
            tool: ToolKind::ProjectToSurface,
            focus: |s| focus_project(s, Field::Curves),
            filled: |s, u| project(s).curves == [curve_of(u, X)],
        },
        SketchField {
            name: "Auf Fläche projizieren: Richtung",
            part: XY,
            tool: ToolKind::ProjectToSurface,
            focus: |s| focus_project(s, Field::Direction),
            filled: |s, u| along_child_xy(s, u),
        },
        SketchField {
            name: "Schnittkurve: Kurven/Flächen",
            part: XY,
            tool: ToolKind::IntersectionCurve,
            focus: |s| match s.surface_dialog.as_mut() {
                Some(SurfaceDialog::Intersection(d)) => d.focus = Field::Targets,
                other => panic!("{other:?}"),
            },
            filled: |s, u| {
                matches!(s.surface_dialog.as_ref(), Some(SurfaceDialog::Intersection(d))
                    if d.targets == [IntersectTarget::Plane(xy_of(u))])
            },
        },
        SketchField {
            name: "Drehprofil: Achse",
            part: X,
            tool: ToolKind::SpunProfile,
            focus: |s| match s.surface_dialog.as_mut() {
                Some(SurfaceDialog::Spun(d)) => d.focus = SpunField::Axis,
                other => panic!("{other:?}"),
            },
            filled: |s, u| {
                let want = SpunAxis::Ref(axis_of(u, StdAxis::X));
                matches!(s.surface_dialog.as_ref(), Some(SurfaceDialog::Spun(d))
                    if d.axis.as_ref() == Some(&want))
            },
        },
    ]
}

/// Neue offene Skizze auf XZ mit dem Werkzeug `tool`; die Ansicht steht wie in [`scene`].
fn open_with(s: &mut AppState, tool: ToolKind) -> FeatureId {
    let id = s
        .add_sketch(SketchPlane::Standard(StandardPlane::XZ))
        .unwrap();
    s.open_sketch(id).unwrap();
    s.observe_sketch(false);
    let (se, sk) = s.session_sketch_mut().unwrap();
    se.choose_kind(sk, tool);
    spd::sync(s);
    look(s);
    id
}

#[test]
fn every_sketch_field_takes_the_child_in_view_and_tree() {
    for f in sketch_fields() {
        for tree in [false, true] {
            let (mut s, u) = scene();
            open_with(&mut s, f.tool);
            (f.focus)(&mut s);
            assert!(!(f.filled)(&s, u), "{}", f.name);
            if tree {
                tree_click(&mut s, f.part);
            } else {
                s.set_ucs_part_shown(u, f.part, true);
                sketch_click(&mut s, spot(f.part));
            }
            assert!(
                (f.filled)(&s, u),
                "{} (Baum: {tree}): {:?}",
                f.name,
                s.message
            );
        }
    }
}

/// Wie [`scene`], aber das BKS ist um X 30°, Y 40°, Z 50° gedreht (Werte wie U30 der Feature-Tests).
fn turned_scene() -> (AppState, FeatureId) {
    let mut s = AppState::new();
    look(&mut s);
    let p = point_at(&mut s, AT);
    let mut uf = UcsFeature::new(SnapRef::Point(PointRef::Construction(p)));
    uf.angles = [30.0, 40.0, 50.0];
    let u = add(&mut s, FeatureKind::Ucs(uf));
    s.tree_ucs_open.insert(u);
    (s, u)
}

/// Z des um X 30°, Y 40°, Z 50° gedrehten BKS (Fusion-Tabelle U30).
const TURNED_Z: DVec3 = DVec3::new(0.6428, -0.383, 0.6634);

#[test]
fn the_projection_direction_follows_a_turned_ucs() {
    for tree in [false, true] {
        let (mut s, u) = turned_scene();
        open_with(&mut s, ToolKind::ProjectToSurface);
        focus_project(&mut s, Field::Direction);
        if tree {
            tree_click(&mut s, XY);
        } else {
            s.set_ucs_part_shown(u, XY, true);
            let at = s.document.ucs_plane(u, StandardPlane::XY).unwrap();
            sketch_click(&mut s, at.point(15.0, 12.0, 0.0));
        }
        let d = project(&s).direction.clone().expect("Richtung");
        assert_eq!(
            d.source,
            spd::DirectionSource::Plane(xy_of(u)),
            "Baum: {tree}"
        );
        assert!(
            d.vector.distance(TURNED_Z) < 1e-3,
            "Baum: {tree}: {} statt {TURNED_Z}",
            d.vector
        );
    }
}

/// „Blick auf“ auf eine Kinderebene blickt senkrecht auf sie, wie auf eine Konstruktionsebene.
#[test]
fn look_at_a_child_plane_looks_along_its_normal() {
    let (mut s, u) = turned_scene();
    s.set_ucs_part_shown(u, XY, true);
    let frame = s.document.ucs_plane(u, StandardPlane::XY).unwrap();
    let at = screen(&s, frame.point(15.0, 12.0, 0.0));
    let target = s.look_target_at(at, VIEW).expect("Ziel unter dem Zeiger");
    assert!(s.look_at(target));
    let n = frame.z.as_vec3();
    assert!(
        s.camera().back().dot(n).abs() > 0.9999,
        "back {:?} statt {n:?}",
        s.camera().back()
    );
    // Aus der Auswahl ebenso.
    let (mut s, u) = turned_scene();
    s.set_selection(Some(Pick::UcsPart(u, XY)));
    let target = s
        .look_target_from_selection()
        .expect("Ziel aus der Auswahl");
    assert!(s.look_at(target));
    assert!(s.camera().back().dot(n).abs() > 0.9999);
}

/// Eine eingeschaltete Achse des BKS verdeckt beim Einbeziehen keine Skizzenkurve.
#[test]
fn a_visible_child_axis_does_not_hide_a_curve_of_an_earlier_sketch() {
    let (mut s, u) = scene();
    let sk = s
        .add_sketch(SketchPlane::OnUcs(u, StandardPlane::XY))
        .unwrap();
    s.open_sketch(sk).unwrap();
    let draft = s.session_sketch_mut().unwrap().1;
    let a = draft.add_point(5.0, 0.0).unwrap();
    let b = draft.add_point(25.0, 0.0).unwrap();
    let line = draft.add_line(a, b).unwrap();
    s.close_sketch();
    open_with(&mut s, ToolKind::Include3d);
    s.set_ucs_part_shown(u, X, true);
    sketch_click(&mut s, spot(X));
    let want = IncludeRef::SketchCurve {
        sketch: sk,
        curve: line,
    };
    assert!(
        included(&s, &want),
        "{:?}",
        s.sketch_draft.as_ref().unwrap().copies
    );
}

fn child_picks(u: FeatureId) -> [IncludePick; 3] {
    [
        IncludePick::UcsOrigin(u),
        IncludePick::UcsAxis(u, StdAxis::X),
        IncludePick::Plane(xy_of(u)),
    ]
}

#[test]
fn include_refuses_a_later_ucs() {
    let (mut s, u) = scene();
    let sk = open_with(&mut s, ToolKind::Include3d);
    s.close_sketch();
    let late = ucs_on(&mut s, PointRef::Origin);
    s.open_sketch(sk).unwrap();
    for pick in child_picks(late) {
        assert!(s.include_into_sketch(pick.clone()).is_err(), "{pick:?}");
    }
    for pick in child_picks(u) {
        s.include_into_sketch(pick).unwrap();
    }
}

// ---- Verlorene Projektionen (Review Focus 4) ---------------------------------------------------

/// Skizze mit eingezogenem O, X und XY; liefert die Ziele der drei Herkünfte (je das erste).
fn sketch_with_children(s: &mut AppState, u: FeatureId) -> (FeatureId, [CopyTarget; 3]) {
    let sk = open_with(s, ToolKind::Include3d);
    for pick in child_picks(u) {
        s.include_into_sketch(pick).unwrap();
        s.observe_sketch(false);
    }
    let copies = s.sketch_draft.as_ref().unwrap().copies.clone();
    s.close_sketch();
    let refs = [
        IncludeRef::UcsOrigin(u),
        IncludeRef::UcsAxis(u, StdAxis::X),
        IncludeRef::Plane(xy_of(u)),
    ];
    let targets = refs.map(|r| {
        let from = CopySource::Include(r);
        copies.iter().find(|c| c.source == from).unwrap().target
    });
    (sk, targets)
}

#[test]
fn deleting_the_ucs_keeps_the_curves_with_a_warning_and_lists_them_as_lost() {
    let (mut s, u) = scene();
    let (sk, [origin, axis, plane]) = sketch_with_children(&mut s, u);
    let count = s.document.sketch_of(sk).unwrap().curves().count();
    assert_eq!(count, 5, "Achse und vier Ränder");
    s.delete_feature(u).unwrap();
    let f = s.document.feature(sk).expect("die Skizze bleibt");
    assert!(f.warning().is_some(), "Warnung am Feature");
    let sketch = s.document.sketch_of(sk).unwrap();
    assert_eq!(sketch.curves().count(), count, "die Kurven bleiben");
    let CopyTarget::Point(p) = origin else {
        panic!("{origin:?}");
    };
    let l = sketch.point_xyz(p).unwrap();
    assert!(sketch.frame().point(l.x, l.y, l.z).distance(AT) < 1e-6);
    let mut d = LostProjectionsDialog::new(sk);
    let rows = d.rows(&s);
    for t in [origin, axis, plane] {
        let row = rows.iter().find(|r| r.target == t).expect("Zeile");
        assert!(row.relinkable, "{row:?}");
    }
    // Lösen: Die Kurve bleibt, der Bezug geht.
    d.act(&mut s, LostAction::Unlink(axis));
    assert!(d.rows(&s).iter().all(|r| r.target != axis));
    d.act(&mut s, LostAction::UnlinkAll);
    s.close_sketch();
    assert_eq!(s.document.sketch_of(sk).unwrap().curves().count(), count);
    assert!(s.document.feature(sk).unwrap().warning().is_none());
}

/// Neu verknüpfen: mit dem Kind eines anderen BKS, im Baum wie in der Ansicht.
#[test]
fn a_lost_child_is_relinked_to_another_ucs() {
    let up = DVec3::Z * 8.0;
    let (mut s, u) = scene();
    let p = point_at(&mut s, AT + up);
    let second = ucs_on(&mut s, PointRef::Construction(p));
    let (sk, targets) = sketch_with_children(&mut s, u);
    s.delete_feature(u).unwrap();
    s.tree_ucs_open.insert(second);
    let mut d = LostProjectionsDialog::new(sk);
    for (t, part) in targets.into_iter().zip([O, X, XY]) {
        d.act(&mut s, LostAction::Relink(t));
        look(&mut s);
        if part == X {
            s.set_ucs_part_shown(second, part, true);
            sketch_click(&mut s, spot(part) + up);
            s.set_ucs_part_shown(second, part, false);
        } else {
            tree_click(&mut s, part);
        }
        assert!(
            s.sketch_session.as_ref().unwrap().relink.is_none(),
            "{part:?}: {:?}",
            s.message
        );
        s.observe_sketch(false);
    }
    s.close_sketch();
    let f = s.document.feature(sk).unwrap();
    assert!(f.warning().is_none(), "{:?}", f.warning());
    assert_eq!(f.kind.weak_dependencies(), vec![second]);
}

/// Der Rand einer Kinderebene lässt sich auch mit einer Konstruktionsebene neu verknüpfen.
#[test]
fn a_lost_child_plane_is_relinked_to_a_construction_plane() {
    let (mut s, u) = scene();
    let other = offset(&mut s, PlaneBase::Standard(StandardPlane::XY), 25.0);
    let (sk, [_, _, plane]) = sketch_with_children(&mut s, u);
    s.delete_feature(u).unwrap();
    let mut d = LostProjectionsDialog::new(sk);
    d.act(&mut s, LostAction::Relink(plane));
    s.relink_include_pick(IncludePick::Plane(PlaneId::Feature(other)))
        .unwrap();
    s.close_sketch();
    let deps = s.document.feature(sk).unwrap().kind.weak_dependencies();
    assert!(deps.contains(&other), "{deps:?}");
}

// ---- Punkt und Achsen des Ursprungs (Handtest dev.10, Teil 3) ------------------------------------

/// Leeres Modell mit aufgeklapptem Ordner „Ursprung“.
fn origin_scene() -> AppState {
    let mut s = AppState::new();
    look(&mut s);
    s.tree_folders.set_open(browser::Folder::Origin, true);
    s
}

/// Jedes Feld, das Punkt oder Achse eines BKS nimmt, nimmt auch die des Ursprungs, aus dem Baum
/// (ohne auf das Auge zu achten) und eingeblendet in der Ansicht; gespeichert wird der alte Bezug.
#[test]
fn every_dialog_field_takes_the_origin_point_and_axes() {
    let mut seen = 0;
    for f in dialog_fields() {
        if matches!(f.part, UcsPart::Plane(_)) {
            continue;
        }
        seen += 1;
        let mut s = origin_scene();
        let mut probe = (f.open)(&mut s, ORIGIN);
        probe(&mut s);
        tree_click(&mut s, f.part);
        assert_eq!(s.primary_pick(), None, "{}: füllt statt zu wählen", f.name);
        assert!(probe(&mut s), "{}: Klick im Baum", f.name);

        let mut s = origin_scene();
        let mut probe = (f.open)(&mut s, ORIGIN);
        probe(&mut s);
        let child = PlaneClick::View(Pick::UcsPart(ORIGIN, f.part));
        let hit = |s: &AppState| {
            let filter = match (s.pull_pick.as_ref(), s.plane_pick.as_ref()) {
                (Some(p), _) => pull_pick::filter_for(p.field),
                (None, Some(p)) => p.filter,
                _ => panic!("kein Wahlfeld angemeldet"),
            };
            s.plane_click_at(screen(s, spot(f.part) - AT), VIEW, filter)
        };
        assert_ne!(hit(&s), Some(child), "{}: ausgeblendet", f.name);
        s.set_ucs_part_shown(ORIGIN, f.part, true);
        assert_eq!(hit(&s), Some(child), "{}: Ansicht", f.name);
        s.plane_pick
            .get_or_insert(bare_pick(PickFilter::BASES))
            .clicked = Some(child);
        assert!(probe(&mut s), "{}: Klick in der Ansicht", f.name);
    }
    assert!(seen > 10, "{seen}");
}

#[test]
fn every_sketch_field_takes_the_origin_axes_from_the_tree() {
    for f in sketch_fields() {
        // „Auf Fläche projizieren“ nimmt den Ursprungspunkt auch in der Ansicht nicht.
        if matches!(f.part, UcsPart::Plane(_)) || f.name == "Auf Fläche projizieren: Kurven" {
            continue;
        }
        let mut s = origin_scene();
        open_with(&mut s, f.tool);
        (f.focus)(&mut s);
        tree_click(&mut s, f.part);
        assert!((f.filled)(&s, ORIGIN), "{}: {:?}", f.name, s.message);
    }
}

/// „Projizieren“ nimmt Punkt und Achse des Ursprungs und eines BKS aus dem Baum.
#[test]
fn project_takes_point_and_axis_from_the_tree() {
    for part in [O, X] {
        for of_ucs in [false, true] {
            let (mut s, u) = if of_ucs {
                scene()
            } else {
                (origin_scene(), ORIGIN)
            };
            open_with(&mut s, ToolKind::Project);
            tree_click(&mut s, part);
            let copies = &s.sketch_draft.as_ref().unwrap().copies;
            let want = CopySource::Projected(include_of(u, part));
            assert_eq!(copies.len(), 1, "{part:?}, BKS: {of_ucs}");
            assert_eq!(copies[0].source, want);
        }
    }
}

/// Ohne wartendes Feld wählt der Klick; das Auge zeigt und verbirgt, auch über den Ordner; jede
/// Änderung ist rückgängig zu machen.
#[test]
fn origin_rows_select_and_have_an_eye() {
    let mut s = origin_scene();
    let mut ui = Ui::new();
    for _ in 0..3 {
        ui.frame(vec![], &mut |u| browser::show(u, &mut s));
    }
    let rows: Vec<String> = browser::row_rects(&ui.ctx)
        .into_iter()
        .map(|(n, _)| n)
        .collect();
    let at = rows.iter().position(|n| n == "O").expect("Zeile „O“");
    let want = ["O", "X", "Y", "Z", "XY-Ebene", "XZ-Ebene", "YZ-Ebene"];
    assert_eq!(rows[at..at + 7], want, "Reihenfolge wie in Fusion");
    for part in [O, X] {
        tree_click(&mut s, part);
        assert_eq!(s.primary_pick(), Some(Pick::UcsPart(ORIGIN, part)));
        assert!(s.ucs_part_highlighted(ORIGIN, part));
    }
    let shown = |s: &AppState| (s.ucs_origins().len(), s.ucs_axis_segments().len());
    assert_eq!(shown(&s), (0, 0), "anfangs aus");
    s.set_ucs_part_shown(ORIGIN, X, true);
    assert_eq!(shown(&s), (0, 1));
    let (_, axis, a, b) = s.ucs_axis_segments()[0];
    assert_eq!(axis, StdAxis::X);
    assert!((a + b).length() < 1e-9 && a.y.abs() + a.z.abs() < 1e-9);
    // Das Auge am Ordner: etwas ist an, also alles aus; dann alles an.
    s.toggle_folder_hidden(browser::Folder::Origin);
    assert_eq!(shown(&s), (0, 0));
    s.toggle_folder_hidden(browser::Folder::Origin);
    assert_eq!(shown(&s), (1, 3));
    assert_eq!(s.origin_plane_rects().len(), 3);
    let snap = s.snapshot();
    let mut back = AppState::new();
    back.restore_document(snap).unwrap();
    assert_eq!(shown(&back), (1, 3));
}
