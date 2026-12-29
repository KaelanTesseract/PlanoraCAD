//! Namen der rücknehmbaren Schritte („Rückgängig: Quader anlegen“): rein, aus dem Vergleich
//! zweier Zustandsbilder. Die Regeln gelten der Reihe nach, die erste passende gewinnt; passt
//! keine, steht [`fallback`] da. Alle Texte nur mit Zeichen, die die Schriften haben.

use planora_drawing::Drawing;
use planora_drawing::model::{Balloon, DrawingKind, ViewSpec};
use planora_drawing::sheet_text::SheetText;
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::PatternStep;
use planora_feature::{FeatureKind, Parameter, Snapshot, SnapshotFeature};
use planora_i18n::tr;
use planora_kernel::boolean::BoolOp;
use planora_sketch::CurveKind;
use planora_sketch::constraint::ConstraintKind;
use planora_sketch::model::PointId;

/// Name, wenn keine Regel passt.
pub fn fallback() -> String {
    tr!("undo-change")
}

/// Name des Schritts, der das Bild `before` in das Bild `after` verwandelt hat.
pub fn describe_change(before: &Snapshot, after: &Snapshot) -> String {
    parameters(before, after)
        .or_else(|| features(before, after))
        .or_else(|| timeline_groups(before, after))
        .or_else(|| selection_sets(before, after))
        .or_else(|| named_views(before, after))
        .or_else(|| drawings(before, after))
        .or_else(|| sketch_groups(before, after))
        .or_else(|| (before.project_info != after.project_info).then_some(tr!("undo-sheet-info")))
        .or_else(|| {
            (before.parts_overrides != after.parts_overrides).then_some(tr!("undo-parts-text"))
        })
        .or_else(|| appearances(before, after))
        .or_else(|| materials(before, after))
        .or_else(|| (before.visibility != after.visibility).then_some(tr!("undo-visibility")))
        .or_else(|| {
            (before.sketch_display != after.sketch_display).then_some(tr!("undo-sketch-display"))
        })
        .unwrap_or_else(fallback)
}

/// Erscheinungsbild (Spec §9): nur weggenommene Körper- oder Flächen-Überschreibungen
/// „Erscheinungsbild entfernen“, neue oder geänderte Flächen-Überschreibung „Erscheinungsbild
/// der Fläche zuweisen“, andere Körper-Überschreibung „Erscheinungsbild zuweisen“, eine Kopie
/// (oder Material-Kopie) mit anderer Farbe oder anderem Glanz bei gleichem Namen
/// „Erscheinungsbild ersetzen“, eine neue eigene Farbe „Eigene Farbe anlegen“, eine mit anderem
/// Namen „Eigene Farbe bearbeiten“, eine fehlende Kopie „Erscheinungsbild aus dem Entwurf entfernen“.
fn appearances(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let (b, a) = (&before.appearances, &after.appearances);
    if b.bodies != a.bodies || b.faces != a.faces {
        let bodies_removed_only = a.bodies.len() <= b.bodies.len()
            && a.bodies.iter().all(|(k, id)| b.bodies.get(k) == Some(id));
        let faces_removed_only =
            a.faces.len() <= b.faces.len() && a.faces.iter().all(|f| b.faces.contains(f));
        if bodies_removed_only && faces_removed_only {
            return Some(tr!("undo-appearance-remove"));
        }
        if b.faces != a.faces && !faces_removed_only {
            return Some(tr!("undo-appearance-face"));
        }
        return Some(tr!("undo-appearance-assign"));
    }
    // Ersetzen an einem Material-Eintrag: nur Farbe/Glanz einer Material-Kopie anders.
    let look_only = |x: &planora_material::Material, y: &planora_material::Material| {
        x.id == y.id
            && x.name == y.name
            && x.density == y.density
            && (x.color, x.gloss) != (y.color, y.gloss)
    };
    let (bm, am) = (&before.materials, &after.materials);
    if bm.in_design.len() == am.in_design.len()
        && bm.default == am.default
        && bm.assigned == am.assigned
        && bm
            .in_design
            .iter()
            .zip(&am.in_design)
            .any(|(x, y)| look_only(x, y))
    {
        return Some(tr!("undo-appearance-replace"));
    }
    if b.in_design == a.in_design {
        return None;
    }
    let find =
        |list: &[planora_material::Appearance], id: &str| list.iter().find(|x| x.id == id).cloned();
    if b.in_design
        .iter()
        .any(|x| find(&a.in_design, &x.id).is_none())
    {
        return Some(tr!("undo-appearance-unused-remove"));
    }
    for x in &b.in_design {
        let y = find(&a.in_design, &x.id)?;
        if y != *x {
            // Gleicher Name: Ersetzen (auch an einer eigenen Farbe); anderer: Bearbeiten.
            return Some(if y.name != x.name {
                tr!("undo-appearance-custom-edit")
            } else {
                tr!("undo-appearance-replace")
            });
        }
    }
    // Nur neue Einträge: eine eigene Farbe angelegt (sonst eine Kopie beim Zuweisen).
    if a.in_design.iter().any(|x| {
        planora_feature::is_custom_appearance(&x.id) && find(&b.in_design, &x.id).is_none()
    }) {
        return Some(tr!("undo-appearance-custom-add"));
    }
    Some(tr!("undo-appearance-assign"))
}

/// Material (Material 10b): anderes Standardmaterial „Standardmaterial ändern“, weggenommenes
/// „Standardmaterial entfernen“, nur weggenommene Zuweisungen „Material entfernen“
/// (Erscheinungsbild, Spec §9), andere Zuweisung „Material zuweisen“, eine Kopie im Entwurf mit
/// anderem Namen oder anderer Dichte „Material bearbeiten“, eine fehlende Kopie „Material aus dem Entwurf entfernen“. Analysen (Schwerpunkt,
/// Task 6): neue „Schwerpunkt anlegen“, fehlende „Analyse löschen“, andere Körper „Schwerpunkt
/// bearbeiten“, anderer Name „Analyse umbenennen“, anderes Auge „Analyse ein- oder ausblenden“.
fn materials(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let (b, a) = (&before.materials, &after.materials);
    if b.analyses != a.analyses {
        return Some(analyses(&b.analyses, &a.analyses));
    }
    if b.default != a.default {
        if a.default.is_none() {
            return Some(tr!("undo-material-default-remove"));
        }
        return Some(tr!("undo-material-default"));
    }
    if b.assigned != a.assigned {
        // Nur Einträge weg, keiner neu oder geändert: „Material entfernen“.
        let only_removed = a.assigned.len() < b.assigned.len()
            && a.assigned
                .iter()
                .all(|(k, id)| b.assigned.get(k) == Some(id));
        if only_removed {
            return Some(tr!("undo-material-unassign"));
        }
        return Some(tr!("undo-material-assign"));
    }
    let find =
        |list: &[planora_material::Material], id: &str| list.iter().find(|m| m.id == id).cloned();
    if b.in_design
        .iter()
        .any(|m| find(&a.in_design, &m.id).is_none())
    {
        return Some(tr!("undo-material-remove"));
    }
    if b.in_design
        .iter()
        .any(|m| find(&a.in_design, &m.id).as_ref() != Some(m))
    {
        return Some(tr!("undo-material-edit"));
    }
    // Nur eine neue Kopie (etwa beim Ziehen auf den Dokumentknoten ohne Wirkung): Zuweisen.
    (b.in_design.len() != a.in_design.len()).then_some(tr!("undo-material-assign"))
}

/// Art einer Analyse für den Namen des Schritts (ausdrücklich je Art).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AnalysisArt {
    CenterOfMass,
    Section,
    Zebra,
    Curvature,
    MinRadius,
    Draft,
    Access,
    Isocurve,
    CurvatureComb,
}

fn art_of(x: &planora_feature::Analysis) -> AnalysisArt {
    use planora_feature::AnalysisKind;
    match x.kind {
        AnalysisKind::CenterOfMass { .. } => AnalysisArt::CenterOfMass,
        AnalysisKind::Section(_) => AnalysisArt::Section,
        AnalysisKind::Zebra(_) => AnalysisArt::Zebra,
        AnalysisKind::Curvature(_) => AnalysisArt::Curvature,
        AnalysisKind::MinRadius(_) => AnalysisArt::MinRadius,
        AnalysisKind::Draft(_) => AnalysisArt::Draft,
        AnalysisKind::Accessibility(_) => AnalysisArt::Access,
        AnalysisKind::Isocurve(_) => AnalysisArt::Isocurve,
        AnalysisKind::CurvatureComb(_) => AnalysisArt::CurvatureComb,
    }
}

/// Name des Schritts, der die Analysen `b` in `a` verwandelt hat (sie unterscheiden sich).
/// Querschnitte haben eigene Texte; Zebra-Analysen eigene fürs Anlegen und Bearbeiten, sonst die
/// allgemeinen. Ein Schritt, der Analysen verschiedener Art zugleich ändert (Auge am Ordner),
/// heißt allgemein.
fn analyses(b: &[planora_feature::Analysis], a: &[planora_feature::Analysis]) -> String {
    use planora_feature::Analysis;
    if let Some(x) = a.iter().find(|x| !b.iter().any(|y| y.id == x.id)) {
        return match art_of(x) {
            AnalysisArt::Section => tr!("undo-section-add"),
            AnalysisArt::Zebra => tr!("undo-zebra-add"),
            AnalysisArt::Curvature => tr!("undo-curvature-add"),
            AnalysisArt::MinRadius => tr!("undo-min-radius-add"),
            AnalysisArt::Draft => tr!("undo-draft-add"),
            AnalysisArt::Access => tr!("undo-access-add"),
            AnalysisArt::Isocurve => tr!("undo-iso-add"),
            AnalysisArt::CurvatureComb => tr!("undo-comb-add"),
            AnalysisArt::CenterOfMass => tr!("undo-analysis-add"),
        };
    }
    if let Some(y) = b.iter().find(|y| !a.iter().any(|x| x.id == y.id)) {
        return match art_of(y) {
            AnalysisArt::Section => tr!("undo-section-delete"),
            AnalysisArt::Zebra
            | AnalysisArt::Curvature
            | AnalysisArt::MinRadius
            | AnalysisArt::Draft
            | AnalysisArt::Access
            | AnalysisArt::Isocurve
            | AnalysisArt::CurvatureComb
            | AnalysisArt::CenterOfMass => tr!("undo-analysis-delete"),
        };
    }
    // Die Art der geänderten Paare (neu, alt) nach Merkmal, wenn alle von einer Art sind; bei
    // gemischten Arten `None` (allgemeiner Text).
    let changed = |f: &dyn Fn(&Analysis, &Analysis) -> bool| -> Option<Option<AnalysisArt>> {
        let arts: Vec<AnalysisArt> = a
            .iter()
            .filter_map(|x| b.iter().find(|y| y.id == x.id).map(|y| (x, y)))
            .filter(|(x, y)| f(x, y))
            .map(|(x, _)| art_of(x))
            .collect();
        let first = *arts.first()?;
        Some(arts.iter().all(|&k| k == first).then_some(first))
    };
    if let Some(art) = changed(&|x, y| x.kind != y.kind) {
        return match art {
            Some(AnalysisArt::Section) => tr!("undo-section-edit"),
            Some(AnalysisArt::Zebra) => tr!("undo-zebra-edit"),
            Some(AnalysisArt::Curvature) => tr!("undo-curvature-edit"),
            Some(AnalysisArt::MinRadius) => tr!("undo-min-radius-edit"),
            Some(AnalysisArt::Draft) => tr!("undo-draft-edit"),
            Some(AnalysisArt::Access) => tr!("undo-access-edit"),
            Some(AnalysisArt::Isocurve) => tr!("undo-iso-edit"),
            Some(AnalysisArt::CurvatureComb) => tr!("undo-comb-edit"),
            Some(AnalysisArt::CenterOfMass) | None => tr!("undo-analysis-edit"),
        };
    }
    if let Some(art) = changed(&|x, y| x.name != y.name) {
        return match art {
            Some(AnalysisArt::Section) => tr!("undo-section-rename"),
            Some(
                AnalysisArt::Zebra
                | AnalysisArt::Curvature
                | AnalysisArt::MinRadius
                | AnalysisArt::Draft
                | AnalysisArt::Access
                | AnalysisArt::Isocurve
                | AnalysisArt::CurvatureComb
                | AnalysisArt::CenterOfMass,
            )
            | None => {
                tr!("undo-analysis-rename")
            }
        };
    }
    if let Some(art) = changed(&|x, y| x.visible != y.visible) {
        return match art {
            Some(AnalysisArt::Section) => tr!("undo-section-visible"),
            Some(
                AnalysisArt::Zebra
                | AnalysisArt::Curvature
                | AnalysisArt::MinRadius
                | AnalysisArt::Draft
                | AnalysisArt::Access
                | AnalysisArt::Isocurve
                | AnalysisArt::CurvatureComb
                | AnalysisArt::CenterOfMass,
            )
            | None => {
                tr!("undo-analysis-visible")
            }
        };
    }
    fallback()
}

/// Parametertabelle (vor allen anderen Regeln: eine Parameteränderung ändert meist auch Felder
/// und Körper, der Schritt heißt trotzdem nach dem Parameter). Eine neue Kennung: „Parameter
/// anlegen“; eine fehlende (Löschen, auch „Durch den Wert ersetzen“): „Parameter löschen“; sonst
/// eine andere Zeile oder ein anderer Zähler: „Parameter ändern“.
fn parameters(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let missing = |list: &[Parameter], p: &Parameter| list.iter().all(|q| q.id != p.id);
    if after
        .parameters
        .iter()
        .any(|p| missing(&before.parameters, p))
    {
        return Some(tr!("undo-param-add"));
    }
    if before
        .parameters
        .iter()
        .any(|p| missing(&after.parameters, p))
    {
        return Some(tr!("undo-param-delete"));
    }
    (before.parameters != after.parameters || before.next_param != after.next_param)
        .then_some(tr!("undo-param-change"))
}

/// Skizzengruppen (Skizzen 11b): eine neue Gruppe „Gruppe erstellen“, eine fehlende „Gruppe
/// auflösen“ (auch „Löschen“), ein anderer Name „Gruppe umbenennen“, ein anderes Auge „Gruppe
/// ein-/ausblenden“, sonst (Zuordnung oder übergeordnete Gruppe) „In Gruppe verschieben“.
fn sketch_groups(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let (b, a) = (&before.sketch_groups, &after.sketch_groups);
    if b == a {
        return None;
    }
    fn find(
        list: &[planora_feature::SketchGroup],
        id: planora_feature::SketchGroupId,
    ) -> Option<&planora_feature::SketchGroup> {
        list.iter().find(|g| g.id == id)
    }
    if a.groups.iter().any(|g| find(&b.groups, g.id).is_none()) {
        return Some(tr!("undo-group-create"));
    }
    if b.groups.iter().any(|g| find(&a.groups, g.id).is_none()) {
        return Some(tr!("undo-group-ungroup"));
    }
    let pairs = || {
        b.groups
            .iter()
            .filter_map(|x| find(&a.groups, x.id).map(|y| (x, y)))
    };
    if pairs().any(|(x, y)| x.name != y.name) {
        return Some(tr!("undo-group-rename"));
    }
    if pairs().any(|(x, y)| x.hidden != y.hidden) {
        return Some(tr!("undo-group-visibility"));
    }
    Some(tr!("undo-group-move"))
}

/// Zeitleistengruppen bei gleichen Schritten (Spec §5.5): mehr Gruppen „Gruppe erstellen“,
/// weniger „Gruppe auflösen“, gleiche Kennungen mit anderem Namen „Gruppe umbenennen“, sonst
/// (gleiche Gruppen, andere Mitglieder) „Schritte verschieben“.
fn timeline_groups(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let (b, a) = (&before.timeline_groups, &after.timeline_groups);
    if b == a {
        return None;
    }
    if a.groups.len() > b.groups.len() {
        return Some(tr!("undo-timeline-group-create"));
    }
    if a.groups.len() < b.groups.len() {
        return Some(tr!("undo-timeline-group-dissolve"));
    }
    let renamed = b
        .groups
        .iter()
        .any(|x| a.groups.iter().any(|y| y.id == x.id && y.name != x.name));
    if renamed {
        return Some(tr!("undo-timeline-group-rename"));
    }
    Some(tr!("undo-timeline-move"))
}

/// Auswahlsätze (TP 8): mehr Sätze „Auswahlsatz erstellen“, weniger „Auswahlsatz löschen“, ein
/// anderer Name „Auswahlsatz umbenennen“, sonst (andere Elemente) „Auswahlsatz aktualisieren“.
fn selection_sets(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let (b, a) = (&before.selection_sets.sets, &after.selection_sets.sets);
    if b == a {
        return None;
    }
    if a.len() > b.len() {
        return Some(tr!("undo-selection-set-create"));
    }
    if a.len() < b.len() {
        return Some(tr!("undo-selection-set-delete"));
    }
    let renamed = b
        .iter()
        .any(|x| a.iter().any(|y| y.id == x.id && y.name != x.name));
    if renamed {
        return Some(tr!("undo-selection-set-rename"));
    }
    Some(tr!("undo-selection-set-update"))
}

/// Benannte Ansichten, Start und Würfelrahmen (TP 8 E2): mehr Ansichten „Neue benannte Ansicht“,
/// weniger „Benannte Ansicht löschen“, sonst geänderte „Benannte Ansicht umbenennen“; ein neuer
/// Start „Aktuelle Ansicht als Start festlegen“, keiner mehr „Start zurücksetzen“; ebenso der
/// Rahmen „Vorne/Oben festlegen“ und „Vorne zurücksetzen“.
fn named_views(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let (b, a) = (&before.views, &after.views);
    if b == a {
        return None;
    }
    if a.user.len() != b.user.len() {
        return Some(if a.user.len() > b.user.len() {
            tr!("undo-named-view-create")
        } else {
            tr!("undo-named-view-delete")
        });
    }
    if a.user != b.user {
        return Some(tr!("undo-named-view-rename"));
    }
    if a.home != b.home {
        return Some(match a.home {
            Some(_) => tr!("undo-home-set"),
            None => tr!("undo-home-reset"),
        });
    }
    (a.front_frame != b.front_frame).then(|| match a.front_frame {
        Some(_) => tr!("undo-front-set"),
        None => tr!("undo-front-reset"),
    })
}

fn has(list: &[SnapshotFeature], f: &SnapshotFeature) -> bool {
    list.iter().any(|g| g.id == f.id)
}

fn features(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let added: Vec<&SnapshotFeature> = after
        .features
        .iter()
        .filter(|f| !has(&before.features, f))
        .collect();
    // 1. Genau ein Feature neu (hat Vorrang vor allem anderen); mehrere neu: Ändern, außer es sind
    //    lauter STEP-Körper (ein Import legt alle Körper der Datei in einem Schritt an) oder lauter
    //    „Entfernen“ (je Körper ein Schritt). Mit gelöschten Schritten zusammen zählt „Entfernen“
    //    zum Löschen (eine von mehreren Kopien, `body_delete`).
    let removes = |f: &&SnapshotFeature| matches!(f.kind, FeatureKind::RemoveBody { .. });
    let deleted = before.features.iter().any(|f| !has(&after.features, f));
    match added.as_slice() {
        [] => {}
        many if many.iter().all(removes) => {
            if !deleted {
                return Some(created_label(&many[0].kind));
            }
        }
        [f] => return Some(created_label(&f.kind)),
        // „Verschieben/Kopieren“ mit „Kopie erstellen“ legt beide Schritte in einem Zug an.
        [copy, moved]
            if matches!(copy.kind, FeatureKind::CopyBodies(_))
                && matches!(moved.kind, FeatureKind::MoveBodies(_)) =>
        {
            return Some(created_label(&moved.kind));
        }
        many if many
            .iter()
            .all(|f| matches!(f.kind, FeatureKind::StepBody { .. })) =>
        {
            return Some(created_label(&many[0].kind));
        }
        _ => return Some(fallback()),
    }
    // 2. Features fehlen.
    if deleted {
        return Some(tr!("undo-feature-delete"));
    }
    // 3. Gleiche Kennungen: das erste geänderte Feature je Art der Änderung.
    let pairs: Vec<(&SnapshotFeature, &SnapshotFeature)> = before
        .features
        .iter()
        .filter_map(|b| after.features.iter().find(|a| a.id == b.id).map(|a| (b, a)))
        .collect();
    if pairs.iter().any(|(b, a)| b.name != a.name) {
        return Some(tr!("undo-rename"));
    }
    if let Some((_, a)) = pairs.iter().find(|(b, a)| b.suppressed != a.suppressed) {
        return Some(if a.suppressed {
            tr!("undo-suppress")
        } else {
            tr!("undo-unsuppress")
        });
    }
    if before.marker != after.marker {
        return Some(tr!("undo-timeline-marker"));
    }
    // Gleiche Kennungen in anderer Reihenfolge: Umordnen in der Zeitleiste (vor dem Vergleich der
    // Arten, Spec Zeitleiste wie Fusion §5.5).
    if before
        .features
        .iter()
        .zip(&after.features)
        .any(|(b, a)| b.id != a.id)
    {
        return Some(tr!("undo-timeline-move"));
    }
    // Gleiche Art, aber andere Formeln (etwa nur der Formeltext, der Wert bleibt): benannt wie
    // eine Änderung der Art.
    if let Some((b, a)) = pairs
        .iter()
        .find(|(b, a)| b.kind != a.kind || b.formulas != a.formulas)
    {
        return Some(match (&b.kind, &a.kind) {
            // Skizzen 6: nur die Ebene der Skizze geändert.
            (FeatureKind::Sketch(bs), FeatureKind::Sketch(as_)) if bs.plane != as_.plane => {
                tr!("undo-sketch-redefine-plane")
            }
            // Nur der Name einer Kopie geändert (`Document::rename_body`).
            (FeatureKind::CopyBodies(b), FeatureKind::CopyBodies(a))
                if b.bodies().eq(a.bodies()) =>
            {
                tr!("undo-rename")
            }
            (FeatureKind::Pattern(b), FeatureKind::Pattern(a))
                if b.names != a.names
                    && **a
                        == PatternStep {
                            names: a.names.clone(),
                            ..(**b).clone()
                        } =>
            {
                tr!("undo-rename")
            }
            (FeatureKind::Mirror(b), FeatureKind::Mirror(a))
                if b.names != a.names
                    && **a
                        == MirrorStep {
                            names: a.names.clone(),
                            ..(**b).clone()
                        } =>
            {
                tr!("undo-rename")
            }
            (_, kind) => match kind {
                FeatureKind::MoveBodies(m) => m.motion.label(),
                FeatureKind::MoveFaces(s) => s.motion.label(),
                FeatureKind::ScaleBodies(_) => tr!("feature-label-scale"),
                FeatureKind::Move { .. } | FeatureKind::MeshBody { .. } => tr!("undo-move"),
                FeatureKind::Sketch(_) => tr!("undo-sketch-edit"),
                FeatureKind::Plane(_) => tr!("undo-plane-edit"),
                FeatureKind::Axis(_) => tr!("undo-axis-edit"),
                FeatureKind::Point(_) => tr!("undo-point-edit"),
                FeatureKind::Ucs(_) => tr!("undo-ucs-edit"),
                FeatureKind::Canvas(_) => tr!("undo-canvas-edit"),
                FeatureKind::Extrude { .. } => tr!("undo-extrude-edit"),
                FeatureKind::Revolve { .. } => tr!("undo-revolve-edit"),
                FeatureKind::Hole(_) => tr!("undo-hole-edit"),
                _ => tr!("undo-feature-change"),
            },
        });
    }
    None
}

fn created_label(kind: &FeatureKind) -> String {
    match kind {
        FeatureKind::Box { .. } => tr!("undo-box"),
        FeatureKind::Cylinder { .. } => tr!("undo-cylinder"),
        FeatureKind::Sphere { .. } => tr!("undo-sphere"),
        FeatureKind::Cone { .. } => tr!("undo-cone"),
        FeatureKind::Sketch(_) => tr!("undo-sketch-create"),
        FeatureKind::Extrude { .. } => tr!("undo-extrude"),
        FeatureKind::Revolve { .. } => tr!("undo-revolve"),
        FeatureKind::Hole(_) => tr!("undo-hole"),
        FeatureKind::Boolean { op, .. } => match op {
            BoolOp::Union => tr!("undo-union"),
            BoolOp::Difference => tr!("undo-subtract"),
            BoolOp::Intersection => tr!("undo-intersect"),
        },
        FeatureKind::Move { .. } => tr!("undo-move"),
        FeatureKind::MoveBodies(m) => m.motion.label(),
        FeatureKind::ScaleBodies(_) => tr!("feature-label-scale"),
        FeatureKind::CopyBodies(_) => tr!("feature-label-copy-bodies"),
        FeatureKind::RemoveBody { .. } => tr!("feature-label-remove-body"),
        FeatureKind::Verrunden { art, .. } => {
            if art.is_chamfer() {
                tr!("undo-chamfer")
            } else {
                tr!("undo-fillet")
            }
        }
        FeatureKind::Shell(_) => tr!("undo-shell"),
        FeatureKind::OffsetFaces(_) => tr!("undo-offset-faces"),
        FeatureKind::ReplaceFaces(_) => tr!("undo-replace-faces"),
        FeatureKind::Thread(_) => tr!("undo-thread"),
        FeatureKind::MoveFaces(s) => s.motion.label(),
        FeatureKind::Combine(s) => match s.op {
            BoolOp::Union => tr!("undo-union"),
            BoolOp::Difference => tr!("undo-subtract"),
            BoolOp::Intersection => tr!("undo-intersect"),
        },
        FeatureKind::SplitBody(_) => tr!("undo-split-body"),
        FeatureKind::SplitFace(_) => tr!("undo-split-face"),
        FeatureKind::Taper(_) => tr!("feature-label-taper"),
        FeatureKind::SilhouetteSplit(_) => tr!("undo-silhouette-split"),
        FeatureKind::Pattern(p) if p.layout.is_circle() => tr!("feature-label-pattern-circle"),
        FeatureKind::Pattern(p) if p.layout.is_path() => tr!("feature-label-pattern-path"),
        FeatureKind::Pattern(_) => tr!("feature-label-pattern"),
        FeatureKind::Mirror(_) => tr!("feature-label-mirror"),
        FeatureKind::MeshBody { .. } => tr!("undo-mesh-import"),
        FeatureKind::StepBody { .. } => tr!("undo-step-import"),
        // Plug-in-Körper legt die Oberfläche selbst an (Etappe 6, Task 6); bis dahin die Art.
        FeatureKind::PluginBody(_) => tr!("feature-label-plugin-body"),
        FeatureKind::Canvas(_) => tr!("undo-canvas"),
        FeatureKind::Ucs(_) => tr!("undo-ucs"),
        // Eigener Text je Achsart (wie die Ebenen).
        FeatureKind::Axis(af) => crate::axis_info::AxisCommand::of(&af.def).undo_label(),
        // Eigener Text je Punktart (wie Achsen und Ebenen, TP 7 E2).
        FeatureKind::Point(pf) => crate::point_info::PointCommand::of(&pf.def).undo_label(),
        // Skizzen 6: nach dem Befehl des Menüs „Konstruieren“.
        FeatureKind::Plane(pf) => {
            use planora_feature::planes::PlaneDef;
            match pf.def {
                PlaneDef::Offset { .. } => tr!("undo-plane-offset"),
                PlaneDef::Angle { .. } => tr!("undo-plane-angle"),
                PlaneDef::Mid { .. } => tr!("undo-plane-mid"),
                PlaneDef::ThreePoints(_) => tr!("undo-plane-three-points"),
                PlaneDef::Tangent { .. } => tr!("undo-plane-tangent"),
                PlaneDef::Perpendicular { .. } => tr!("undo-plane-perpendicular"),
                PlaneDef::TwoEdges { .. } => tr!("undo-plane-two-edges"),
                PlaneDef::AlongPath { .. } => tr!("undo-plane-along-path"),
            }
        }
    }
}

fn drawings(before: &Snapshot, after: &Snapshot) -> Option<String> {
    let new: Vec<&Drawing> = after
        .drawings
        .iter()
        .filter(|d| before.drawings.iter().all(|b| b.id != d.id))
        .collect();
    if !new.is_empty() {
        let only_parts = new
            .iter()
            .all(|d| matches!(d.kind, DrawingKind::PartsList { .. }));
        return Some(if only_parts {
            tr!("undo-parts-sheet")
        } else {
            tr!("undo-drawing-create")
        });
    }
    if before
        .drawings
        .iter()
        .any(|b| after.drawings.iter().all(|d| d.id != b.id))
    {
        return Some(tr!("undo-drawing-delete"));
    }
    let pairs: Vec<(&Drawing, &Drawing)> = before
        .drawings
        .iter()
        .filter_map(|b| after.drawings.iter().find(|a| a.id == b.id).map(|a| (b, a)))
        .filter(|(b, a)| b != a)
        .collect();
    if pairs.is_empty() {
        return None;
    }
    if pairs.iter().any(|(b, a)| b.name != a.name) {
        return Some(tr!("undo-drawing-rename"));
    }
    inside_drawings(&pairs)
}

/// Gleiche Ansicht in beiden Bildern (nur Ansichten, die es vorher und nachher gibt).
fn view_pairs<'a>(pairs: &[(&'a Drawing, &'a Drawing)]) -> Vec<(&'a ViewSpec, &'a ViewSpec)> {
    pairs
        .iter()
        .flat_map(|(b, a)| {
            b.views
                .iter()
                .filter_map(|bv| a.views.iter().find(|av| av.id == bv.id).map(|av| (bv, av)))
        })
        .collect()
}

fn inside_drawings(pairs: &[(&Drawing, &Drawing)]) -> Option<String> {
    let new_views: Vec<&ViewSpec> = pairs
        .iter()
        .flat_map(|(b, a)| a.views.iter().filter(|v| b.view(v.id).is_none()))
        .collect();
    if !new_views.is_empty() {
        return Some(if new_views.iter().any(|v| v.section.is_some()) {
            tr!("undo-section-create")
        } else {
            tr!("undo-view-add")
        });
    }
    if pairs
        .iter()
        .any(|(b, a)| b.views.iter().any(|v| a.view(v.id).is_none()))
    {
        return Some(tr!("undo-view-delete"));
    }
    let vp = view_pairs(pairs);
    if vp.iter().any(|(b, a)| b.placement != a.placement) {
        return Some(tr!("undo-view-move"));
    }
    if vp.iter().any(|(b, a)| b.scale != a.scale) {
        return Some(tr!("undo-scale-change"));
    }
    if vp.iter().any(|(b, a)| b.section != a.section) {
        return Some(tr!("undo-section-change"));
    }
    if vp.iter().any(|(b, a)| b != a) {
        return Some(tr!("undo-view-change"));
    }
    if pairs
        .iter()
        .any(|(b, a)| a.dimensions.iter().any(|m| b.dimension(m.id).is_none()))
    {
        return Some(tr!("undo-dim-add"));
    }
    if pairs
        .iter()
        .any(|(b, a)| b.dimensions.iter().any(|m| a.dimension(m.id).is_none()))
    {
        return Some(tr!("undo-dim-delete"));
    }
    if pairs.iter().any(|(b, a)| b.dimensions != a.dimensions) {
        return Some(tr!("undo-dim-change"));
    }
    if pairs
        .iter()
        .any(|(b, a)| a.balloons.iter().any(|n| b.balloon(n.id).is_none()))
    {
        return Some(tr!("undo-balloon-add"));
    }
    if pairs
        .iter()
        .any(|(b, a)| b.balloons.iter().any(|n| a.balloon(n.id).is_none()))
    {
        return Some(tr!("undo-balloon-delete"));
    }
    if pairs
        .iter()
        .any(|(b, a)| balloons_differ(&b.balloons, &a.balloons))
    {
        return Some(tr!("undo-balloon-move"));
    }
    let marks = list_change(pairs, |d| &d.center_marks, |m| m.id);
    if let Some(change) = marks {
        return Some(match change {
            ListChange::Added => tr!("undo-center-mark-add"),
            ListChange::Removed => tr!("undo-center-mark-delete"),
            ListChange::Changed => tr!("undo-center-mark-change"),
        });
    }
    if let Some(change) = list_change(pairs, |d| &d.texts, |t| t.id) {
        // Nur die Stelle anders: verschoben.
        let moved = pairs.iter().all(|(b, a)| {
            let same = |(x, y): (&SheetText, &SheetText)| {
                let at = SheetText {
                    pos: y.pos,
                    ..x.clone()
                };
                at == *y
            };
            b.texts.iter().zip(&a.texts).all(same)
        });
        return Some(match change {
            ListChange::Added => tr!("undo-sheet-text-add"),
            ListChange::Removed => tr!("undo-sheet-text-delete"),
            ListChange::Changed if moved => tr!("undo-sheet-text-move"),
            ListChange::Changed => tr!("undo-sheet-text-change"),
        });
    }
    if pairs
        .iter()
        .any(|(b, a)| b.sheet != a.sheet || b.projection != a.projection || b.info != a.info)
    {
        return Some(tr!("undo-sheet-info"));
    }
    None
}

/// Was mit einer Liste (Mittelpunktmarken, Texte) einer Zeichnung geschah.
enum ListChange {
    Added,
    Removed,
    Changed,
}

/// Unterschied der Liste `list` in den Zeichnungen `pairs`; `None`, wenn sie gleich blieb.
fn list_change<T: PartialEq, I: PartialEq>(
    pairs: &[(&Drawing, &Drawing)],
    list: impl Fn(&Drawing) -> &Vec<T>,
    id: impl Fn(&T) -> I,
) -> Option<ListChange> {
    let missing = |from: &Drawing, to: &Drawing| {
        let mut all = list(from).iter();
        all.any(|x| list(to).iter().all(|y| id(y) != id(x)))
    };
    if pairs.iter().any(|(b, a)| missing(a, b)) {
        Some(ListChange::Added)
    } else if pairs.iter().any(|(b, a)| missing(b, a)) {
        Some(ListChange::Removed)
    } else {
        let mut all = pairs.iter();
        all.any(|(b, a)| list(b) != list(a))
            .then_some(ListChange::Changed)
    }
}

fn balloons_differ(b: &[Balloon], a: &[Balloon]) -> bool {
    b.iter().any(|x| a.iter().any(|y| y.id == x.id && y != x))
}

/// Name des Schritts, der die Skizze `before` in `after` verwandelt hat (Zeichnen, Löschen,
/// Maße, Hilfslinie ...).
pub fn describe_sketch_change(
    before: &planora_feature::SketchFeature,
    after: &planora_feature::SketchFeature,
) -> String {
    describe_sketch_change_beside(before, after, &[])
}

/// Wie [`describe_sketch_change`]; die offenen Punkte `open` eines laufenden Werkzeugs (erster
/// Klick, samt ihrer Fangbindung) zählen nicht als „Punkt setzen“ bzw. neue Abhängigkeit: Sie
/// gehören zum nächsten Element, der Name beschreibt die übrige Änderung.
pub fn describe_sketch_change_beside(
    before: &planora_feature::SketchFeature,
    after: &planora_feature::SketchFeature,
    open: &[PointId],
) -> String {
    let (bs, as_) = (&before.sketch, &after.sketch);
    if after.copies.len() > before.copies.len() {
        // Skizzen 6: der Befehl nach der Herkunft der neuen Kurven.
        use planora_feature::CopySource;
        return match after.copies.last().map(|c| &c.source) {
            Some(CopySource::Section { .. }) => tr!("undo-sketch-intersect"),
            Some(CopySource::Silhouette { .. }) => tr!("undo-silhouette"),
            _ => tr!("undo-edge-project"),
        };
    }
    // Gelöscht heißt: eine Kennung von vorher gibt es nachher nicht mehr (nicht nur: weniger).
    let removed = bs.curves().any(|(id, _)| as_.curve(id).is_none())
        || bs
            .points()
            .any(|(id, _)| as_.points().all(|(p, _)| p != id))
        || bs.constraints().any(|(id, _)| as_.constraint(id).is_none());
    if removed {
        return tr!("undo-delete");
    }
    // Griffe sind Kurven, aber kein Zeichenbefehl.
    if let Some((id, _)) = as_
        .curves()
        .find(|(id, _)| bs.curve(*id).is_none() && as_.is_handle_curve(*id))
    {
        return if matches!(as_.curve(id).map(|d| &d.kind), Some(CurveKind::Arc { .. })) {
            tr!("undo-handle-curvature")
        } else {
            tr!("undo-handle-tangent")
        };
    }
    let new_curves: Vec<&CurveKind> = as_
        .curves()
        .filter(|(id, _)| bs.curve(*id).is_none())
        .map(|(_, c)| &c.kind)
        .collect();
    match new_curves.as_slice() {
        [] => {}
        [one] => {
            return match one {
                CurveKind::Line { .. } => tr!("undo-line"),
                CurveKind::Circle { .. } => tr!("undo-circle"),
                CurveKind::Arc { .. } => tr!("undo-arc"),
                CurveKind::Ellipse { .. } => tr!("undo-ellipse"),
                CurveKind::Spline { .. }
                | CurveKind::ControlSpline { .. }
                | CurveKind::FixedSpline { .. } => tr!("undo-spline"),
                CurveKind::EllipticArc { .. } => tr!("undo-elliptic-arc"),
                CurveKind::Conic { .. } => tr!("undo-conic"),
            };
        }
        many => {
            let lines = many.iter().all(|k| matches!(k, CurveKind::Line { .. }));
            return if many.len() == 4 && lines {
                tr!("undo-rectangle")
            } else {
                tr!("undo-draw")
            };
        }
    }
    if as_
        .points()
        .any(|(id, _)| !open.contains(&id) && bs.points().all(|(p, _)| p != id))
    {
        return tr!("undo-point");
    }
    let open_snap = |k: &ConstraintKind| match k {
        ConstraintKind::PointOnCurve(p, _)
        | ConstraintKind::Midpoint(p, _)
        | ConstraintKind::Fixed(p, ..)
        | ConstraintKind::Fixed3(p, ..) => open.contains(p),
        _ => false,
    };
    let new_constraints: Vec<&ConstraintKind> = as_
        .constraints()
        .filter(|(id, c)| bs.constraint(*id).is_none() && !open_snap(&c.kind))
        .map(|(_, c)| &c.kind)
        .collect();
    if !new_constraints.is_empty() {
        let any_dim = new_constraints.iter().any(|k| k.is_dimension());
        return if any_dim {
            tr!("undo-dim-set")
        } else {
            tr!("undo-constraint")
        };
    }
    // Krümmungskamm (Skizzen 11a): ein- oder ausgeschaltet, sonst nur Dichte/Maßstab geändert.
    let comb_changed =
        |id, c: &planora_sketch::model::CurveData| bs.curve(id).is_some_and(|o| o.comb != c.comb);
    if as_.curves().any(|(id, c)| comb_changed(id, c)) {
        let toggled = as_
            .curves()
            .any(|(id, c)| comb_changed(id, c) && bs.comb(id).is_some() != c.comb.is_some());
        return if toggled {
            tr!("undo-comb-toggle")
        } else {
            tr!("undo-comb-settings")
        };
    }
    if as_
        .curves()
        .any(|(id, c)| bs.curve(id).is_some_and(|o| o.centerline != c.centerline))
    {
        return tr!("undo-centerline");
    }
    if as_.curves().any(|(id, c)| {
        bs.curve(id)
            .is_some_and(|o| o.construction != c.construction)
    }) {
        return tr!("undo-construction");
    }
    // Nach allen Strukturregeln: eine Formel neu, anders oder entfernt (auch wenn sich dabei der
    // Wert des Maßes ändert).
    if before.formulas != after.formulas {
        return tr!("undo-formula");
    }
    tr!("undo-sketch-change")
}
