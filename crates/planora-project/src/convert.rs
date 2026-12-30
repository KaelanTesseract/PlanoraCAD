//! Umwandlung zwischen Snapshot und den Format-Typen. `encode_version` schreibt nur, was sich
//! wieder lesen lässt; `decode_version` prüft alles, bevor etwas entsteht.

use crate::base64;
use crate::error::{ProjectError, Result};
use crate::format::*;
use crate::plugin_blobs;
use crate::protokoll;
use planora_compound as pc;
use planora_drawing::center_mark::{CenterMark, CenterMarkId};
use planora_drawing::dimension::{
    ChainMode, ChainSpec, DimId, DimKind, DimSpec, EndSel, GeoRef, GeoRefData, TagData,
    Tolerance as DimTolerance, ref_count,
};
use planora_drawing::limits::MAX_DIMENSIONS;
use planora_drawing::parts::{MAX_BALLOONS, validate_override};
use planora_drawing::sheet_info::{
    FieldValue, NotesValue, ProjectInfo, Revision, SheetInfo, validate_project_info,
    validate_sheet_info,
};
use planora_drawing::sheet_text::{SheetText, TextAlign, TextId as SheetTextId};
use planora_drawing::{
    Balloon, BalloonId, BodyKey, Drawing, DrawingId, DrawingKind, HatchSpec, Paper, Placement,
    Projection, RowOverride, Scale, SectionSpec, Sheet, ViewId, ViewKind, ViewSpec,
};
use planora_exchange::{
    ExchangeError, ExchangeMesh, ImageFormat, MAX_FILE_BYTES, MAX_IMAGE_BYTES,
    MAX_IMAGES_TOTAL_BYTES, probe_image,
};
use planora_feature::align::AlignRef;
use planora_feature::axes::{AxisDef, AxisEdgeRef, AxisFeature};
use planora_feature::body_copy::{BodyCopy, CopyItem};
use planora_feature::body_scale::{BodyScale, ScaleFactors};
use planora_feature::clearance::{ClearanceStandard, Fastener, Fit};
use planora_feature::pattern::construct::ConstructionRef;
use planora_feature::pattern::features::{Compute, FeatureSet};
use planora_feature::pattern::layout::{Spread, Way};
use planora_feature::pattern::mirror::MirrorStep;
use planora_feature::pattern::step::{
    CircleSpread, PathRow, PatternLayout, PatternStep, PlacedObjects, Row,
};
use planora_feature::placement::{BodyMove, LineRef, Motion, Space};
use planora_feature::planes::{
    AxisRef, PathExtent, PathRef, PerpBase, PlaneBase, PlaneDef, PlaneFeature, PlaneSize, PointRef,
    StdAxis, UvDirection,
};
use planora_feature::points::{CenterRef, PointDef, PointFeature};
use planora_feature::thread_library::{
    MAX_THREAD_NAME_CHARS, TaperDims, ThreadDims, ThreadStandard,
};
use planora_feature::ucs::{CurveAt, DirRef, FaceAt, SnapRef, UcsFeature, UcsPart};
use planora_feature::{
    AccessSides, AccessibilityDef, CombAnalysisDef, CombDef, CurvatureDef, CurvatureKind,
    CurvatureStyle, DirectionRef, DraftDef, IsoUv, IsocurveDef, MinRadiusDef, PullDirection,
    SurfaceTarget,
};
use planora_feature::{
    Analysis, AnalysisKind, BlendArt, BodyRef, CameraMode, CanvasBase, CanvasFeature, CanvasImage,
    CopySource, CopyTarget, CurveSource, DocAppearances, DocMaterials, EdgeCopy, EdgeRef,
    FaceAppearance, FaceRef, FaceTarget, FeatureId, FeatureKind, FieldKey, Formulas, HomeView,
    ImageId, IncludeRef, IntersectTarget, IntersectionSpec, Isolation, LockedSet,
    MAX_COMMENT_CHARS, MAX_COORD_MM, MAX_DECIMALS, MAX_DIM_TEXT_CHARS, MAX_DRAWINGS, MAX_FIT_CHARS,
    MAX_FORMULA_CHARS, MAX_NAMED_VIEW_NAME_CHARS, MAX_PARAM_NAME_CHARS, MAX_PARAMETERS, MAX_POS_MM,
    MAX_ROLE_CHARS, MAX_SELECTION_SET_NAME_CHARS, MAX_TIMELINE_GROUP_NAME_CHARS, MAX_TOL_MM,
    MAX_VIEWS, MeshId, NamedView, NamedViewId, NamedViews, ParamId, ParamUnit, Parameter, PlaneId,
    ProfileSel, ProjectType, SelectionSet, SelectionSetId, SelectionSets, SetItem, SketchFeature,
    SketchFormulas, SketchPlane, Snapshot, SnapshotFeature, StandardPlane, StepShape, StepShapeId,
    SurfaceProjection, VertexRef, ViewCam, Visibility, field_keys, image_hash, step_text_megabytes,
    step_text_sum_limit, validate_drawing,
};
use planora_feature::{
    BodyOp, ExtendMode, Extent, ExtentTarget, ExtrudeDirection2, ExtrudeOptions, ExtrudeStart,
    Participants, RevolveAxisRef, RevolveDirection, RevolveExtent, RevolveOptions, RevolveSide2,
    Side2, Thin, WallLocation,
};
use planora_feature::{
    CombineSpec, FaceSplitKind, MAX_SPLIT_PICKS, SilhouetteSpec, SplitBodySpec, SplitFaceSpec,
    SplitTool,
};
use planora_feature::{
    ExtrudeDirection, IsoDirection, MAX_ANALYSIS_BODIES, MAX_ANALYSIS_EDGES, MAX_ANALYSIS_FACES,
    MAX_MATERIAL_TEXT_CHARS, MAX_PROFILE_POINTS, MAX_SHELL_PICKS, PluginBody, PluginRecipe,
    PluginSection, SectionColor, SectionData, SectionDef, ShellDirection, ShellKind, ShellSpec,
    ShellTarget, SketchDisplay, SketchGroup, SketchGroupId, SketchGroups, SpunAxis, SpunSelection,
    SpunSpec, TextFormulas, TimelineGroup, TimelineGroupId, TimelineGroups, UserPose, UserSet,
    ZebraDef, ZebraDirection, ZebraView, check_compound_recipe, check_props,
};
use planora_feature::{
    FacePick, MAX_FACE_PICKS, MoveFacesSpec, OffsetFacesSpec, PartingTool, ReplaceFacesSpec,
    ReplaceWith, TaperExtent, TaperSpec, TaperType,
};
use planora_feature::{
    HoleEdge, HoleExtent, HoleFeature, HolePlacement, HolePoint, HoleShape, HoleTap, HoleTarget,
    KeptPoint, ThreadEnd, ThreadFeature, ThreadPart, ThreadRange, ThreadSpec,
};
use planora_i18n::{DisplayUnit, tr};
use planora_kernel::face_ops::MovingSide;
use planora_kernel::face_ops::SilhouetteKind;
use planora_kernel::{BoolOp, Id, Profile, ProfileLoop, Segment};
use planora_material::{
    Appearance, AppearanceGroup, Gloss, Material, MaterialGroup, builtin, builtin_appearance,
    format_color, parse_color,
};
use planora_math::nurbs::NurbsCurve;
use planora_math::{DQuat, DVec2, DVec3, Frame, Tolerance};
use planora_sketch::comb::CombSettings;
use planora_sketch::pattern::{CircularMode, PatternDir, PatternInstance, PatternKind};
use planora_sketch::text::{HAlign, TextId, TextPlacement, VAlign};
use planora_sketch::text_shape::TextStyle;
use planora_sketch::{
    ConstraintId, ConstraintKind, ConstraintRecord, CurveId, CurveKind, CurveRecord,
    HandleCurvature, LegacyMigration, LineOrPoints, PatternRecord, PatternSlot, PieceRef, PointId,
    PointRecord, ProfileRef, Sketch, SketchData, SplineHandle, TextRecord,
};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

/// Höchste lesbare Formatnummer der Versionsdateien (P7, P12, F7).
pub const FORMAT_VERSION: u32 = 54;

/// Stammt eine Datei mit dieser Formatnummer aus einem neueren Programm?
pub(crate) fn is_too_new(format: u32) -> bool {
    format > FORMAT_VERSION
}

/// Formatnummer der Rahmendateien `dokument.json` und `.autosave.json`; ihre Struktur ist seit
/// Format 1 unverändert, ältere Programme öffnen das Projekt deshalb weiter (P7).
pub const CONTAINER_FORMAT: u32 = 1;
/// Größte Summe der dekodierten Netzdaten eines Dokuments (wie die Dateigrenze beim Import).
const MAX_MESH_BYTES: u64 = MAX_FILE_BYTES;
/// Größte Summe der Bildbytes eines Dokuments (Leinwände, Format 19): 1 GiB
/// ([`MAX_IMAGES_TOTAL_BYTES`], Festlegung Task 9; dieselbe Grenze prüft die App schon beim
/// Einfügen). Ein einzelnes Bild ist zusätzlich auf `MAX_IMAGE_BYTES` begrenzt.
const MAX_IMAGES_BYTES: u64 = MAX_IMAGES_TOTAL_BYTES;

/// Kleinste Formatnummer, die den Stand darstellt (die Regeln in dieser Reihenfolge geprüft): 54
/// mit einer projizierten Achse ([`needs_format_54`], Restpunkte M-B1), 53
/// mit einem modellierten Gewinde ([`needs_format_53`], TP 11 Etappe 3), 52
/// mit einer Anordnung oder Spiegelung ([`needs_format_52`], TP 12), 51
/// mit einer Verjüngung ([`needs_format_51`], TP 13 Etappe 4), 50
/// mit verschobenen Flächen ([`needs_format_50`], TP 13), 49
/// mit dem Schritt „Gewinde“ oder einem eigenen Gewinde ([`needs_format_49`], TP 11 Etappe 2), 48
/// mit Kombinieren oder einem Teilen-Schritt ([`needs_format_48`], TP 13 Etappe 3), 47
/// mit einem Schritt, der Körper bewegt, skaliert, kopiert oder entfernt ([`needs_format_47`],
/// TP 9), 46 mit einer Bohrung ([`needs_format_46`], TP 11), 45 mit einer versetzten oder
/// ersetzten Fläche ([`needs_format_45`], TP 13 Etappe 2), 44 mit einer Schale
/// ([`needs_format_44`], TP 13 Etappe 1), 43 mit
/// einem gesperrten Objekt oder einer Isolierung ([`needs_format_43`], TP 8 Etappe 3), 42
/// mit einer Achse als neuer Quelle ([`needs_format_42`], TP 7 Nachtrag Achsstrecken), 41
/// mit einem Benutzerkoordinatensystem (BKS), einem Bezug auf eines seiner Kinder oder einem
/// eingeblendeten Kind ([`needs_format_41`], TP 7 Etappe 3), 40
/// mit einer benannten Ansicht, einer Home-Ansicht oder einem Rahmen „Vorne“
/// ([`needs_format_40`], TP 8 Etappe 2), 39
/// mit einem Konstruktionspunkt oder einem Bezug darauf in einer Ebene oder Achse
/// ([`needs_format_39`], TP 7 Etappe 2), 38 mit einer Konstruktionsebene mit Versatz,
/// erweiterter Größe, „Bis Objekt“ oder einer der Arten Lotrechte Ebene, Durch zwei Kanten,
/// Entlang Pfad ([`needs_format_38`], TP 7 Etappe 1), 37 mit mindestens einem Auswahlsatz
/// (TP 8; der Zähler allein zählt nicht), 36
/// mit mindestens einer Konstruktionsachse ([`needs_format_36`], TP 5c; die Bezüge darauf stehen
/// nur in Dokumenten mit einer Achse), 35
/// mit einer Extrusion mit Optionen jenseits der Vorgabe oder mit Flächen oder Kurven als Profil
/// einer Extrusion oder Rotation ([`needs_format_35`], TP 5a), 34 mit mindestens einer Isokurven- oder Krümmungskamm-Analyse (Isokurven 10h;
/// [`needs_format_34`]), 33
/// mit einer Extrusion mit Verjüngungswinkel ≠ 0 oder einer Formel dafür oder mit einem
/// Verbund-Körper ([`needs_format_33`], Plug-in-Schnittstelle 1.1), 32
/// mit mindestens einer Entformschrägen- oder Zugänglichkeitsanalyse (Entformung 10g), 31
/// mit mindestens einer Krümmungskarte oder Minimalradius-Analyse (Krümmung 10f), 30
/// mit mindestens einer Zebra-Analyse (Zebra 10e), 29 mit mindestens einer Querschnittanalyse
/// (Querschnitt 10c; Schwerpunkte allein bleiben bei 25), 28 mit mindestens einer
/// Zeitleistengruppe (Kennungen und `next` gehen nie in die Datei), 27
/// mit Erscheinungsbild-Daten oder einer Material-Kopie, deren Farbe oder Glanz vom
/// Bibliothekswert abweicht ([`needs_appearances`], Erscheinungsbild §9), 26
/// mit einem Plug-in-Körper (auch unterdrückt: seine Anleitung muss in der Datei stehen;
/// [`needs_format_26`], Plug-ins Etappe 6), 25
/// mit Material- oder Analysedaten (Zuweisung, jedes gesetzte Standardmaterial auch Stahl, jede
/// Kopie, Zuweisung oder Analyse; Material 10b, `needs_materials`), 24 mit einem Plug-in-Abschnitt (Plug-ins Etappe 2), 23 mit einer vom Grundzustand abweichenden
/// Skizzenanzeige, 22
/// mit einer Skizzengruppe (oder einer vergebenen Gruppenkennung), einer Höhenformel an einem
/// Text, einem Drehprofil oder einer Isokurve ([`needs_format_22`]; ein `{Name}`-Verweis im Text
/// zählt nicht, Korrekturrunde 1), 21
/// mit Krümmungskamm, Gegenwinkel, Tangente am Ende oder Glatt am Ellipsenbogen in einer Skizze
/// ([`needs_format_21`], auch in gelöschten Einträgen) oder einer Kopie mit fehlender oder
/// dahinterstehender Quelle ([`has_lost_source`]), 20
/// mit 3D-Geometrie oder dem Haken „3D-Skizze“ in einer Skizze ([`needs_format_20`]), 19
/// mit einer Leinwand (auch unterdrückt: ihr Bild muss in der Datei stehen) oder einem
/// Kontrollpunktrahmen an einer Skizzenkurve ([`needs_format_19`], auch an einem gelöschten
/// Kurveneintrag), 18
/// mit einem Text in einer Skizze ([`needs_format_18`], auch einem gelöschten Texteintrag), 17
/// mit einer der neuen Kurvenarten aus Skizzen 7 ([`needs_format_17`], auch einem gelöschten
/// Kurveneintrag), 16 mit einer Konstruktionsebene, einer Skizze auf einer Konstruktionsebene,
/// einer Schnitt- oder Silhouettenprojektion ([`needs_format_16`]) oder einer vom Grundzustand abweichenden
/// Sichtbarkeit, 15 mit einem Muster oder einer der
/// Abhängigkeitsarten aus Skizzen 5 in einer Skizze (auch einem aufgelösten Muster oder
/// gelöschten Eintrag), 14 mit einer Mittellinie in einer Skizze (auch
/// einem gelöschten Kurveneintrag), 13 mit einem Ellipsenbogen in einer Skizze (auch einem
/// gelöschten Kurveneintrag) oder mit Profil-Verweisen,
/// die sich nicht als alte Profilnummer schreiben lassen ([`ProfileField`]), 12 mit einer Zeichnung in
/// Zoll, 10 mit einem STEP-Körper (auch unterdrückt: sein Text muss in der Datei stehen; die Nummer 11
/// gab es nur für Rückrollstellen, die werden nur noch gelesen),
/// 9 mit Parametern, Feature-Formeln oder Skizzenformeln, 8 mit Schnittansichten, 7 mit
/// Stücklisten-Daten (eigene Zeilentexte, Stücklistenblatt, Nummernkreise oder eingeschalteter
/// Stückliste auf einem Blatt), 6 mit Blatt- oder Projektangaben, 5 mit Maßen oder
/// eingeschalteten Mittellinien, 4 mit Zeichnungen, 3 mit Netz-Körpern, 2 mit Rundungen oder
/// Fasen, sonst 1 (P7, P12, F7, Teilprojekt 12 P11, Teilprojekt STEP-Import, Verlaufsleiste,
/// Teilprojekt Zoll, Teilprojekte Skizzen 1, 3, 5, 6, 7, 8, 9, 10, 11a, 11b und 12).
pub fn required_format(s: &Snapshot) -> u32 {
    format_with(s, &profile_fields(s))
}

/// [`required_format`] mit den schon bestimmten Profilfeldern `fields` (eins je Feature).
fn format_with(s: &Snapshot, fields: &[ProfileField]) -> u32 {
    let has = |f: fn(&FeatureKind) -> bool| s.features.iter().any(|x| f(&x.kind));
    // Der Ordner „Leinwände“ kann nur mit einer Leinwand ausgeblendet sein (das Dokument räumt
    // ihn mit der letzten Leinwand weg); er braucht darum keine eigene Regel.
    // Isokurven- und Krümmungskamm-Analysen (34) stehen vor Verbund-Körpern und Verjüngung (33),
    // diese vor den Entformschrägen- und Zugänglichkeitsanalysen (32), diese vor den
    // Krümmungskarten und Minimalradius-Analysen (31), diese vor den Zebras (30).
    if needs_format_54(s) {
        54
    } else if needs_format_53(s) {
        53
    } else if needs_format_52(s) {
        52
    } else if needs_format_51(s) {
        51
    } else if needs_format_50(s) {
        50
    } else if needs_format_49(s) {
        49
    } else if needs_format_48(s) {
        48
    } else if needs_format_47(s) {
        47
    } else if needs_format_46(s) {
        46
    } else if needs_format_45(s) {
        45
    } else if needs_format_44(s) {
        44
    } else if needs_format_43(s) {
        43
    } else if needs_format_42(s) {
        42
    } else if needs_format_41(s) {
        41
    } else if needs_format_40(s) {
        40
    } else if needs_format_39(s) {
        39
    } else if needs_format_38(s) {
        38
    } else if needs_format_37(s) {
        37
    } else if needs_format_36(s) {
        36
    } else if s.features.iter().any(needs_format_35) {
        35
    } else if needs_format_34(s) {
        34
    } else if s.features.iter().any(needs_format_33) {
        33
    } else if s
        .materials
        .analyses
        .iter()
        .any(|a| a.draft().is_some() || a.accessibility().is_some())
    {
        32
    } else if s
        .materials
        .analyses
        .iter()
        .any(|a| a.curvature().is_some() || a.min_radius().is_some())
    {
        31
    } else if s.materials.analyses.iter().any(|a| a.zebra().is_some()) {
        30
    } else if s.materials.analyses.iter().any(|a| a.section().is_some()) {
        29
    } else if !s.timeline_groups.groups.is_empty() {
        28
    } else if needs_appearances(s) {
        27
    } else if s.features.iter().any(|x| needs_format_26(&x.kind)) {
        26
    } else if needs_materials(&s.materials) {
        25
    } else if !s.plugin_sections.is_empty() {
        24
    } else if !s.sketch_display.is_empty() {
        23
    } else if has(needs_format_22) || !s.sketch_groups.is_empty() || s.sketch_groups.next != 0 {
        22
    } else if has(needs_format_21) || has_lost_source(&s.features) {
        21
    } else if has(needs_format_20) {
        20
    } else if has(needs_format_19) {
        19
    } else if has(needs_format_18) {
        18
    } else if has(needs_format_17) {
        17
    } else if has(needs_format_16) || !written_visibility(&s.visibility).is_default() {
        16
    } else if has(|k| matches!(k, FeatureKind::Sketch(sf) if sf.sketch.needs_format_15())) {
        15
    } else if has(|k| matches!(k, FeatureKind::Sketch(sf) if sf.sketch.has_centerline_entry())) {
        14
    } else if has(|k| matches!(k, FeatureKind::Sketch(sf) if has_elliptic_arc(&sf.sketch)))
        || fields.iter().any(|f| f.profile.is_some())
    {
        13
    } else if s.drawings.iter().any(|d| d.unit != DisplayUnit::Millimeter) {
        12
    } else if has(|k| matches!(k, FeatureKind::StepBody { .. })) {
        10
    } else if !s.parameters.is_empty()
        || s.features.iter().any(|f| !f.formulas.is_empty())
        || has(|k| matches!(k, FeatureKind::Sketch(sf) if !sf.formulas.is_empty()))
    {
        9
    } else if s
        .drawings
        .iter()
        .any(|d| d.views.iter().any(|v| v.section.is_some()))
    {
        8
    } else if !s.parts_overrides.is_empty() || s.drawings.iter().any(has_parts_data) {
        7
    } else if s.project_info.is_some() || s.drawings.iter().any(|d| d.info.is_some()) {
        6
    } else if s.drawings.iter().any(needs_format_5) {
        5
    } else if !s.drawings.is_empty() {
        4
    } else if has(|k| matches!(k, FeatureKind::MeshBody { .. })) {
        3
    } else if has(|k| matches!(k, FeatureKind::Verrunden { .. })) {
        2
    } else {
        1
    }
}

/// Braucht der Stand Format 54? Eine Skizze mit einer projizierten Achse
/// ([`CopySource::Projected`]), auch wenn die Achse selbst gelöscht ist, mit einem Drehprofil um
/// die projizierte Achse oder mit einer exakt auf Flächen projizierten Achse; dazu
/// jede Anordnung auf einem geschlossenen Pfad ([`PathRow::closed`]), jedes Verbinden ohne Nähte
/// ([`ExtrudeOptions::merge_whole`]) und jede Bohrung, die an einem gelöschten Skizzenpunkt stehen
/// bleibt ([`HoleFeature::kept`]), sowie ein eingeblendeter Ursprungspunkt oder eine eingeblendete
/// Ursprungsachse ([`Visibility::origin_parts`]). [`decode_version`]
/// prüft damit auch gelesene Dateien.
pub fn needs_format_54(s: &Snapshot) -> bool {
    s.drawings.iter().any(has_drawing_tools)
        || shows_origin_parts(&s.visibility)
        || s.features.iter().any(|f| match &f.kind {
            FeatureKind::Sketch(sf) => sf.copies.iter().any(|c| match &c.source {
                CopySource::Projected(_) => true,
                CopySource::SpunProfile(p) => p.project,
                CopySource::OnSurface(p) => p.exact,
                _ => false,
            }),
            FeatureKind::Pattern(p) => matches!(&p.layout, PatternLayout::Path(p) if p.closed),
            FeatureKind::Hole(h) => !h.kept.is_empty(),
            FeatureKind::Extrude { options, .. } => options
                .as_ref()
                .is_some_and(|o| o.op == BodyOp::Join && o.merge_faces && o.merge_whole),
            FeatureKind::Revolve { options, .. } => options
                .as_ref()
                .is_some_and(|o| o.op == BodyOp::Join && o.merge_faces && o.merge_whole),
            _ => false,
        })
}

/// Ist der Ursprungspunkt oder eine Ursprungsachse eingeblendet (oder nur durch die Isolierung aus)?
fn shows_origin_parts(v: &Visibility) -> bool {
    let layer = v.isolation.as_ref().map(|i| i.hidden_origin_parts);
    v.origin_parts.contains(&true) || layer.is_some_and(|l| l.contains(&true))
}

/// Ursprungspunkt und Ursprungsachsen in der Reihenfolge von [`Visibility::origin_parts`].
const ORIGIN_PARTS: [BksTeilArtDto; 4] = [
    BksTeilArtDto::Ursprung,
    BksTeilArtDto::X,
    BksTeilArtDto::Y,
    BksTeilArtDto::Z,
];

fn origin_parts_dto(parts: [bool; 4]) -> Vec<BksTeilArtDto> {
    let all = ORIGIN_PARTS.into_iter().zip(parts);
    all.filter(|(_, on)| *on).map(|(d, _)| d).collect()
}

fn origin_parts_from(list: &[BksTeilArtDto]) -> [bool; 4] {
    ORIGIN_PARTS.map(|d| list.contains(&d))
}

/// Enthält die Zeichnung etwas aus den Werkzeugen von O-A9 (Mittelpunktmarken, Texte,
/// projizierte Isometrien)?
fn has_drawing_tools(d: &Drawing) -> bool {
    !d.center_marks.is_empty()
        || !d.texts.is_empty()
        || d.views.iter().any(|v| {
            matches!(v.kind, ViewKind::Corner(_)) || (!v.kind.is_normal() && v.parent.is_some())
        })
}

/// Braucht der Stand Format 53? Mindestens ein Schritt „Gewinde“ oder eine Bohrung mit Gewinde, in
/// dem „Modelliert“ an ist (TP 11 Etappe 3), auch unterdrückt oder hinter der Verlaufsmarke.
/// Muster und Spiegelungen tragen keine eigenen Schritte, sie verweisen nur auf Körper: Ein Gewinde
/// steht immer als eigener Schritt in der Liste. [`decode_version`] prüft damit auch gelesene
/// Dateien.
pub fn needs_format_53(s: &Snapshot) -> bool {
    s.features.iter().any(|f| match &f.kind {
        FeatureKind::Thread(t) => t.modeled,
        FeatureKind::Hole(h) => matches!(h.tap, HoleTap::Tapped { modeled: true, .. }),
        _ => false,
    })
}

/// Braucht der Stand Format 52? Mindestens ein Schritt „Anordnung“ oder „Spiegeln“ (TP 12), auch
/// unterdrückt, oder eine Skizze mit einer Anordnung auf einem Pfad. [`decode_version`] prüft damit auch gelesene Dateien.
pub fn needs_format_52(s: &Snapshot) -> bool {
    s.features.iter().any(|f| match &f.kind {
        FeatureKind::Pattern(_) | FeatureKind::Mirror(_) => true,
        FeatureKind::Sketch(s) => s.sketch.uses_path_patterns(),
        _ => false,
    })
}

/// Braucht der Stand Format 51? Mindestens ein Schritt „Verjüngung“ (TP 13 Etappe 4), auch
/// unterdrückt. [`decode_version`] prüft damit auch gelesene Dateien.
pub fn needs_format_51(s: &Snapshot) -> bool {
    s.features
        .iter()
        .any(|f| matches!(f.kind, FeatureKind::Taper(_)))
}

/// Braucht der Stand Format 50? Mindestens ein Schritt „Flächen verschieben“ (TP 13), auch
/// unterdrückt. [`decode_version`] prüft damit auch gelesene Dateien.
pub fn needs_format_50(s: &Snapshot) -> bool {
    s.features
        .iter()
        .any(|f| matches!(f.kind, FeatureKind::MoveFaces(_)))
}

/// Braucht der Stand Format 49? Mindestens ein Schritt „Gewinde“ oder eine Bohrung mit eigenem
/// Gewinde, auch unterdrückt.
pub fn needs_format_49(s: &Snapshot) -> bool {
    let new = |k: &FeatureKind| match k {
        FeatureKind::Thread(_) => true,
        FeatureKind::Hole(h) => match &h.tap {
            HoleTap::Tapped { thread, .. } => thread.standard == ThreadStandard::Custom,
            HoleTap::Tapered { standard, .. } => *standard == ThreadStandard::Custom,
            HoleTap::None | HoleTap::Clearance { .. } => false,
        },
        _ => false,
    };
    s.features.iter().any(|f| new(&f.kind))
}

/// Braucht der Stand Format 48? Mindestens ein Schritt Kombinieren, Körper teilen, Fläche teilen
/// oder Silhouette geteilt (TP 13 Etappe 3), auch unterdrückt.
pub fn needs_format_48(s: &Snapshot) -> bool {
    s.features.iter().any(|f| {
        matches!(
            f.kind,
            FeatureKind::Combine(_)
                | FeatureKind::SplitBody(_)
                | FeatureKind::SplitFace(_)
                | FeatureKind::SilhouetteSplit(_)
        )
    })
}

/// Braucht der Stand Format 46? Mindestens eine Bohrung (auch unterdrückt: ihre Anleitung muss in
/// der Datei stehen). Nach dem Löschen der letzten fällt die Datei auf das alte Format zurück. Die
/// Regeln für ältere Formate sehen nicht in die Bohrung: Was sie an Bezügen kennt (BKS,
/// Konstruktionspunkte und -achsen), ist mit 46 schon abgedeckt.
pub fn needs_format_46(s: &Snapshot) -> bool {
    s.features
        .iter()
        .any(|f| matches!(f.kind, FeatureKind::Hole(_)))
}

/// Braucht der Stand Format 47? Ein Schritt aus TP 9, der Körper bewegt, skaliert, kopiert oder
/// entfernt, auch unterdrückt oder hinter dem Marker. [`decode_version`] prüft damit auch gelesene
/// Dateien: Eine Liste für beide Richtungen.
pub fn needs_format_47(s: &Snapshot) -> bool {
    s.features.iter().any(|f| {
        matches!(
            f.kind,
            FeatureKind::MoveBodies(_)
                | FeatureKind::ScaleBodies(_)
                | FeatureKind::CopyBodies(_)
                | FeatureKind::RemoveBody { .. }
        )
    })
}

/// Braucht der Stand Format 45? Mindestens eine versetzte oder ersetzte Fläche (TP 13 Etappe 2),
/// auch unterdrückt.
pub fn needs_format_45(s: &Snapshot) -> bool {
    let new = |k: &FeatureKind| {
        matches!(
            k,
            FeatureKind::OffsetFaces(_) | FeatureKind::ReplaceFaces(_)
        )
    };
    s.features.iter().any(|f| new(&f.kind))
}

/// Braucht der Stand Format 44? Mindestens eine Schale (TP 13 Etappe 1), auch unterdrückt.
pub fn needs_format_44(s: &Snapshot) -> bool {
    s.features
        .iter()
        .any(|f| matches!(f.kind, FeatureKind::Shell(_)))
}

/// Braucht der Stand Format 43? Mindestens ein gesperrtes Objekt („Nicht auswählbar“) oder eine
/// laufende Isolierung (TP 8 Etappe 3). Nach dem Entsperren bzw. Aufheben fällt die Datei auf das
/// alte Format zurück. Eine Isolierung ohne isolierten Körper zählt nicht (sie wird nie
/// geschrieben, [`visibility_to`]). Gegenstück beim Lesen: [`visibility_from`].
pub fn needs_format_43(s: &Snapshot) -> bool {
    !s.visibility.locked.is_empty()
        || s.visibility
            .isolation
            .as_ref()
            .is_some_and(|i| !i.isolated.is_empty())
}

/// Braucht der Stand Format 42? Eine Achse als neue Quelle: eine eingezogene Konstruktionsachse
/// oder irgendeine Achse als Quelle von „Auf Fläche projizieren“ (auch in Schnittkurve und
/// Drehprofil), auch wenn die Achse selbst gelöscht ist (die Skizze behält den Bezug als
/// verlorenen Bezug mit Warnung). Genau das lehnt [`has_axis_42_data`] in einer älteren Datei ab.
/// Eingezogene Ursprungs- und BKS-Achsen gab es schon vorher; sie zählen nicht.
fn needs_format_42(s: &Snapshot) -> bool {
    let source = |c: &CurveSource| {
        matches!(
            c,
            CurveSource::ConstructionAxis(_)
                | CurveSource::OriginAxis(_)
                | CurveSource::UcsAxis(..)
        )
    };
    let copy = |c: &EdgeCopy| match &c.source {
        CopySource::Include(r) => matches!(r, IncludeRef::ConstructionAxis(_)),
        CopySource::OnSurface(p) => p.sources.iter().any(source),
        CopySource::Intersection(p) => p.curves.iter().any(source),
        CopySource::SpunProfile(p) => {
            matches!(&p.selection, SpunSelection::Elements(e) if e.iter().any(source))
        }
        _ => false,
    };
    s.features.iter().any(|f| match &f.kind {
        FeatureKind::Sketch(sf) => sf.copies.iter().any(copy),
        _ => false,
    })
}

/// Braucht der Stand Format 41? Ein Benutzerkoordinatensystem (auch unterdrückt), ein Bezug auf
/// eines seiner Kinder oder ein eingeblendetes Kind. Der Bezug zählt auch, wenn das BKS selbst
/// gelöscht ist (eingezogene Geometrie behält ihn als verlorenen Bezug mit Warnung): Genau das
/// lehnt [`has_ucs_41_data`] in einer älteren Datei ab.
fn needs_format_41(s: &Snapshot) -> bool {
    let base = |b: &PlaneBase| matches!(b, PlaneBase::Ucs(..));
    let axis = |a: &AxisRef| matches!(a, AxisRef::Ucs(..));
    let point = |p: &PointRef| matches!(p, PointRef::Ucs(_));
    let plane = |p: &PlaneId| matches!(p, PlaneId::Ucs(..));
    let path = |p: &PathRef| matches!(p, PathRef::Axis(a) if axis(a));
    let path_extent = |e: &PathExtent| matches!(e, PathExtent::ToObject(p) if point(p));
    let target = |t: &ExtentTarget| matches!(t, ExtentTarget::Base(b) if base(b));
    let extent = |e: &Extent| matches!(e, Extent::ToObject { target: t, .. } if target(t));
    let revolve_extent = |e: &RevolveExtent| matches!(e, RevolveExtent::ToObject(t) if target(t));
    let direction = |d: &DirectionRef| match d {
        DirectionRef::Plane(b) => base(b),
        DirectionRef::UcsAxis(..) => true,
        _ => false,
    };
    let source = |c: &CurveSource| matches!(c, CurveSource::UcsOrigin(_));
    let copy = |c: &EdgeCopy| match &c.source {
        CopySource::Include(r) => match r {
            IncludeRef::UcsAxis(..) | IncludeRef::UcsOrigin(_) => true,
            IncludeRef::Plane(p) => plane(p),
            _ => false,
        },
        CopySource::OnSurface(p) => {
            p.sources.iter().any(source)
                || p.faces
                    .iter()
                    .any(|f| matches!(f, FaceTarget::Plane(p) if plane(p)))
        }
        CopySource::Intersection(p) => {
            p.curves.iter().any(source)
                || p.targets
                    .iter()
                    .any(|t| matches!(t, IntersectTarget::Plane(p) if plane(p)))
        }
        CopySource::SpunProfile(p) => {
            matches!(&p.axis, SpunAxis::Ref(a) if axis(a))
                || matches!(&p.selection, SpunSelection::Elements(e) if e.iter().any(source))
        }
        _ => false,
    };
    !s.visibility.ucs_parts.is_empty()
        || s.features.iter().any(|f| match &f.kind {
            FeatureKind::Ucs(_) => true,
            FeatureKind::Canvas(c) => matches!(c.base, CanvasBase::Ucs(..)),
            FeatureKind::Sketch(sf) => {
                matches!(sf.plane, SketchPlane::OnUcs(..)) || sf.copies.iter().any(copy)
            }
            FeatureKind::Extrude { options, .. } => options.as_deref().is_some_and(|o| {
                matches!(&o.start, ExtrudeStart::Object(b) if base(b))
                    || extent(&o.extent)
                    || matches!(&o.direction, ExtrudeDirection2::TwoSides(s) if extent(&s.extent))
            }),
            FeatureKind::Revolve { options, .. } => options.as_deref().is_some_and(|o| {
                matches!(&o.axis, Some(RevolveAxisRef::Axis(a)) if axis(a))
                    || revolve_extent(&o.extent)
                    || matches!(&o.direction, RevolveDirection::TwoSides(s)
                        if revolve_extent(&s.extent))
            }),
            FeatureKind::Plane(p) => match &p.def {
                PlaneDef::Offset { base: b, to, .. } => base(b) || to.as_ref().is_some_and(point),
                PlaneDef::Angle { axis: a, .. } => axis(a),
                PlaneDef::Mid { a, b } => base(a) || base(b),
                PlaneDef::ThreePoints(points) => points.iter().any(point),
                PlaneDef::Tangent { base: b, .. } => base(b),
                PlaneDef::Perpendicular {
                    base: b, reference, ..
                } => {
                    matches!(b, PerpBase::Flat(b) if base(b))
                        || reference.as_ref().is_some_and(point)
                }
                PlaneDef::TwoEdges { a, b } => axis(a) || axis(b),
                PlaneDef::AlongPath {
                    path: p, extent: e, ..
                } => path(p) || path_extent(e),
            },
            FeatureKind::Axis(a) => match &a.def {
                AxisDef::TwoPlanes(a, b) => base(a) || base(b),
                AxisDef::TwoPoints(a, b) => point(a) || point(b),
                AxisDef::PerpToFace { plane: b, point: p } => base(b) || point(p),
                AxisDef::Revolved(_) | AxisDef::PerpAtPoint { .. } | AxisDef::Edge(_) => false,
            },
            FeatureKind::Point(p) => match &p.def {
                PointDef::AtPoint(p) => point(p),
                PointDef::TwoEdges(a, b) => axis(a) || axis(b),
                PointDef::ThreePlanes(planes) => planes.iter().any(base),
                PointDef::Center(_) => false,
                PointDef::EdgePlane(a, b) => axis(a) || base(b),
                PointDef::AlongPath {
                    path: p, mode: e, ..
                } => path(p) || path_extent(e),
            },
            _ => false,
        })
        || s.materials.analyses.iter().any(|a| {
            a.section().is_some_and(|d| base(&d.base))
                || a.draft().is_some_and(|d| direction(&d.direction.reference))
                || a.accessibility().is_some_and(|d| direction(&d.direction))
        })
}

/// Braucht der Stand Format 40? Mindestens eine benannte Ansicht, eine Home-Ansicht oder ein
/// Rahmen „Vorne“ (TP 8 Etappe 2). Der Zähler allein zählt nicht: Nach dem Löschen der letzten
/// Ansicht fällt die Datei auf das alte Format zurück. Gegenstück beim Lesen: [`views_from`].
pub fn needs_format_40(s: &Snapshot) -> bool {
    !s.views.is_default()
}

/// Braucht der Stand Format 39? Ein Konstruktionspunkt (auch unterdrückt: seine Anleitung muss in
/// der Datei stehen) oder ein Bezug darauf in einer Ebene oder Achse
/// ([`PointRef::Construction`]), auch wenn der Punkt selbst gelöscht ist: Genau das lehnt
/// [`has_point_39_data`] in einer älteren Datei ab.
///
/// Eingezogene oder projizierte Punkte (`IncludeRef::ConstructionPoint`,
/// `CurveSource::ConstructionPoint`) zählen nur über das Punkt-Feature: Zeigt der Verweis auf einen
/// Punkt des Stands, braucht schon dieser Format 39. Ohne ihn ist es der Platzhalter aus Format 20
/// (immer verloren), den ältere Programme genauso lesen; solche Dateien bleiben bytegleich.
fn needs_format_39(s: &Snapshot) -> bool {
    let point = |p: &PointRef| matches!(p, PointRef::Construction(_));
    s.features.iter().any(|f| match &f.kind {
        FeatureKind::Point(_) => true,
        FeatureKind::Plane(p) => match &p.def {
            PlaneDef::Offset { to, .. } => to.as_ref().is_some_and(point),
            PlaneDef::ThreePoints(points) => points.iter().any(point),
            PlaneDef::Perpendicular { reference, .. } => reference.as_ref().is_some_and(point),
            PlaneDef::AlongPath { extent, .. } => {
                matches!(extent, PathExtent::ToObject(p) if point(p))
            }
            PlaneDef::Angle { .. }
            | PlaneDef::Mid { .. }
            | PlaneDef::Tangent { .. }
            | PlaneDef::TwoEdges { .. } => false,
        },
        FeatureKind::Axis(a) => match &a.def {
            AxisDef::TwoPoints(a, b) => point(a) || point(b),
            AxisDef::PerpToFace { point: p, .. } => point(p),
            AxisDef::Revolved(_)
            | AxisDef::PerpAtPoint { .. }
            | AxisDef::TwoPlanes(..)
            | AxisDef::Edge(_) => false,
        },
        _ => false,
    })
}

/// Braucht der Stand Format 38? Eine Konstruktionsebene (auch unterdrückt) mit Versatz ≠ 0,
/// erweiterter Größe, „Bis Objekt“ an einer Versatzebene oder eine lotrechte Ebene, Ebene durch
/// zwei Kanten oder Ebene entlang Pfad; oder eine Formel für den Versatz oder den Anteil (auch
/// eine, die 0 ergibt: der Schlüssel muss gelesen werden können). Gegenstück beim Lesen:
/// [`has_plane_38_data`].
fn needs_format_38(s: &Snapshot) -> bool {
    s.features.iter().any(|f| {
        f.formulas
            .keys()
            .any(|k| matches!(k, FieldKey::Versatz | FieldKey::Anteil))
    }) || s.features.iter().any(|f| match &f.kind {
        FeatureKind::Plane(p) => {
            p.offset != 0.0
                || p.size != PlaneSize::Standard
                || matches!(
                    &p.def,
                    PlaneDef::Offset { to: Some(_), .. }
                        | PlaneDef::Perpendicular { .. }
                        | PlaneDef::TwoEdges { .. }
                        | PlaneDef::AlongPath { .. }
                )
        }
        _ => false,
    })
}

/// Braucht der Stand Format 37? Mindestens ein Auswahlsatz (TP 8). Der Zähler allein zählt nicht:
/// Nach dem Löschen des letzten Satzes fällt die Datei auf das alte Format zurück.
fn needs_format_37(s: &Snapshot) -> bool {
    !s.selection_sets.is_empty()
}

/// Braucht der Stand Format 36? Mindestens eine Konstruktionsachse (auch unterdrückt: ihre
/// Anleitung muss in der Datei stehen) oder ein Bezug darauf (Ebene unter Winkel, Drehoptionen,
/// Drehprofil, Zugrichtung einer Entformungs- oder Zugänglichkeitsanalyse), auch wenn die Achse
/// selbst gelöscht ist: Genau das lehnt [`has_axis_data`] in einer älteren Datei ab.
fn needs_format_36(s: &Snapshot) -> bool {
    let axis = |a: &AxisRef| matches!(a, AxisRef::Construction(_));
    let direction = |d: &DirectionRef| matches!(d, DirectionRef::ConstructionAxis(_));
    s.features.iter().any(|f| match &f.kind {
        FeatureKind::Axis(_) => true,
        FeatureKind::Plane(p) => matches!(&p.def, PlaneDef::Angle { axis: a, .. } if axis(a)),
        FeatureKind::Revolve { options, .. } => options
            .as_ref()
            .is_some_and(|o| matches!(&o.axis, Some(RevolveAxisRef::Axis(a)) if axis(a))),
        FeatureKind::Sketch(sf) => sf.copies.iter().any(|c| {
            matches!(&c.source, CopySource::SpunProfile(p)
                if matches!(&p.axis, SpunAxis::Ref(a) if axis(a)))
        }),
        _ => false,
    }) || s.materials.analyses.iter().any(|a| {
        a.draft().is_some_and(|d| direction(&d.direction.reference))
            || a.accessibility().is_some_and(|d| direction(&d.direction))
    })
}

/// Braucht das Feature Format 35? Eine Extrusion mit Optionen, die nicht alle auf der Vorgabe
/// stehen (`Some` mit lauter Vorgaben wird als `None` geschrieben), mit Flächen oder Kurven als
/// Profil (auch eine Rotation), eine Rotation mit Optionen, die nicht alle auf der Vorgabe
/// stehen, oder mit einer Formel für eines der neuen Felder.
fn needs_format_35(f: &SnapshotFeature) -> bool {
    let new_profile = |p: &ProfileSel| matches!(p, ProfileSel::Faces(_) | ProfileSel::Curves(_));
    let own = match &f.kind {
        FeatureKind::Extrude {
            profiles, options, ..
        } => new_profile(profiles) || options.as_deref().is_some_and(|o| !o.is_default()),
        FeatureKind::Revolve {
            profiles, options, ..
        } => {
            new_profile(profiles)
                || options
                    .as_deref()
                    .is_some_and(|o| !o.clone().normalized().is_default())
        }
        _ => false,
    };
    own || !f.body_keys.is_empty() || f.formulas.keys().any(|k| is_format_35_key(*k))
}

/// Ist `k` ein Formelfeld, das es erst ab Format 35 gibt?
fn is_format_35_key(k: FieldKey) -> bool {
    matches!(
        k,
        FieldKey::StartVersatz
            | FieldKey::ZielVersatz
            | FieldKey::ZielVersatz2
            | FieldKey::Wandstaerke
            | FieldKey::Verjuengung2
            | FieldKey::Winkel2
    )
}

/// Braucht der Stand Format 34? Mindestens eine Isokurven- oder Krümmungskamm-Analyse (Isokurven
/// 10h); die Listen `isokurven` und `kruemmungskaemme` im Material-/Analyse-Teil kennen ältere
/// Programme nicht.
fn needs_format_34(s: &Snapshot) -> bool {
    s.materials
        .analyses
        .iter()
        .any(|a| a.isocurve().is_some() || a.curvature_comb().is_some())
}

/// Braucht das Feature Format 33? Eine Extrusion mit Verjüngungswinkel ≠ 0 oder mit einer Formel
/// für den Winkel (auch eine, die 0 ergibt: der Schlüssel `verjuengung` muss gelesen werden
/// können), oder ein Verbund-Körper (auch unterdrückt: seine Anleitung muss in der Datei stehen).
fn needs_format_33(f: &SnapshotFeature) -> bool {
    matches!(&f.kind, FeatureKind::Extrude { taper, .. } if *taper != 0.0)
        || f.formulas.contains_key(&FieldKey::Verjuengung)
        || matches!(&f.kind, FeatureKind::PluginBody(b)
            if matches!(b.recipe, PluginRecipe::Compound(_)))
}

/// Braucht die Art Format 26? Ein Plug-in-Körper (auch unterdrückt).
fn needs_format_26(k: &FeatureKind) -> bool {
    matches!(k, FeatureKind::PluginBody(_))
}

/// Braucht die Art Format 22 (Skizzen 11b)? Eine Skizze mit Höhenformel an einem Text oder einer
/// Kopie mit Drehprofil oder Isokurve. Die Skizzengruppen prüft [`format_with`] am Snapshot.
/// `{Name}` im Text braucht kein neues Format: Die Datenform des Textes bleibt, ältere Programme
/// zeigen die Klammern wörtlich (Korrekturrunde 1).
fn needs_format_22(k: &FeatureKind) -> bool {
    matches!(k, FeatureKind::Sketch(sf) if !sf.text_formulas.is_empty()
    || sf.copies.iter().any(|c| matches!(
        c.source,
        CopySource::SpunProfile(_) | CopySource::Isoparametric { .. }
    )))
}
/// Braucht die Art Format 21 (Skizzen 11a)? Eine Skizze mit Krümmungskamm, Tangente am Ende,
/// Gegenwinkel oder Glatt an einem Ellipsenbogen, auch in einem gelöschten Eintrag: Er steht in
/// der Datei ([`Sketch::needs_format_21`]).
fn needs_format_21(k: &FeatureKind) -> bool {
    matches!(k, FeatureKind::Sketch(sf) if sf.sketch.needs_format_21())
}
/// Hat eine Skizze eine Kopie, deren Herkunft (die Features aus [`CopySource::origins`], ohne
/// die losen Quellskizzen) im Verlauf fehlt oder nicht vor der Skizze steht (Skizzen 11a,
/// verlorene Projektion; Schlussprüfung I-2)? Ältere Programme prüfen diese Bezüge beim Laden
/// hart und brächen ab; die Datei braucht darum Format 21.
fn has_lost_source(features: &[SnapshotFeature]) -> bool {
    features.iter().enumerate().any(|(i, f)| {
        let FeatureKind::Sketch(sf) = &f.kind else {
            return false;
        };
        sf.copies
            .iter()
            .flat_map(|c| c.source.origins())
            .any(|o| !features[..i].iter().any(|g| g.id == o))
    })
}
/// Braucht die Art Format 20 (Skizzen 10)? Eine Skizze mit 3D-Geometrie (3D-Punkt, Kurve mit
/// Normale, Freiformkurve im Raum, `AlongZ`, `Fixed3`, die internen `InPlane`/`EllipseAxes3`)
/// oder dem Haken „3D-Skizze“, auch in einem gelöschten Eintrag: Er steht in der Datei
/// ([`Sketch::has_3d_entry`]); dazu eine Kopie mit einer der neuen Herkunftsarten, einem
/// Stückindex oder einem Punkt als Ziel (Ruling R3).
fn needs_format_20(k: &FeatureKind) -> bool {
    matches!(k, FeatureKind::Sketch(sf) if sf.sketch.has_3d_entry()
    || sf.copies.iter().any(|c| {
        c.source.is_3d_kind() || c.piece != 0 || c.of > 1 || c.point().is_some()
    }))
}
/// Braucht die Art Format 19 (Skizzen 9)? Eine Leinwand oder eine Skizze mit einem
/// Kontrollpunktrahmen, auch an einem gelöschten Kurveneintrag: Er steht in der Datei.
fn needs_format_19(k: &FeatureKind) -> bool {
    match k {
        FeatureKind::Canvas(_) => true,
        FeatureKind::Sketch(sf) => sf.sketch.has_frame_entry(),
        _ => false,
    }
}
/// Braucht die Art Format 18 (Skizzen 8)? Eine Skizze mit einem Text, auch einem gelöschten
/// Eintrag: Er steht in der Datei.
fn needs_format_18(k: &FeatureKind) -> bool {
    matches!(k, FeatureKind::Sketch(sf) if sf.sketch.has_text_entry())
}
/// Braucht die Art Format 17 (Skizzen 7)? Eine Skizze mit einem Spline mit Kontrollpunkten, einem
/// Kegelschnitt, einem festen Spline oder einem Griff, auch einem gelöschten Eintrag: Er steht in der Datei.
fn needs_format_17(k: &FeatureKind) -> bool {
    matches!(k, FeatureKind::Sketch(sf) if sf
    .sketch
    .curve_entries()
    .any(|c| match c {
        CurveKind::ControlSpline { .. } | CurveKind::Conic { .. } | CurveKind::FixedSpline { .. } => {
            true
        }
        CurveKind::Spline { handles, .. } => !handles.is_empty(),
        _ => false,
    }) || sf
        .sketch
        .constraint_entries()
        .any(|c| matches!(c, ConstraintKind::SplineCurvatureHandle(..))))
}
/// Braucht die Art Format 16 (Skizzen 6)? Konstruktionsebenen, Skizzen auf ihnen und Schnitt-
/// oder Silhouettenprojektionen. Kantenprojektionen gibt es schon länger, auch verknüpfte, nicht
/// zur Konstruktion gemachte Kurven (das steht an der Kurve, nicht an der Kopie).
fn needs_format_16(k: &FeatureKind) -> bool {
    match k {
        FeatureKind::Plane(_) => true,
        FeatureKind::Sketch(sf) => {
            matches!(sf.plane, SketchPlane::OnPlane(_))
                || sf
                    .copies
                    .iter()
                    .any(|c| !matches!(c.source, CopySource::Edge(_)))
        }
        _ => false,
    }
}
/// Hat die Skizze einen Ellipsenbogen (auch einen gelöschten Kurveneintrag, er steht in der
/// Datei)?
fn has_elliptic_arc(s: &Sketch) -> bool {
    s.curve_entries()
        .any(|k| matches!(k, CurveKind::EllipticArc { .. }))
}
/// Eine Zeichnung braucht Format 7, wenn sie ein Stücklistenblatt ist, Nummernkreise hat oder die
/// Stückliste auf dem Blatt eingeschaltet ist.
fn has_parts_data(d: &Drawing) -> bool {
    matches!(d.kind, DrawingKind::PartsList { .. })
        || !d.balloons.is_empty()
        || d.info.as_ref().is_some_and(|i| i.parts_list)
}
/// Eine Zeichnung braucht Format 5, wenn sie Maße hat oder eine Ansicht Mittellinien zeigt.
fn needs_format_5(d: &Drawing) -> bool {
    !d.dimensions.is_empty() || d.views.iter().any(|v| v.centerlines)
}

/// Längste erlaubte Liste (Features, Punkte, Kurven, Abhängigkeiten, Werte) in einer Datei.
const MAX_LIST: usize = 1_000_000;

fn v3(v: DVec3) -> V3 {
    [v.x, v.y, v.z]
}

/// Prueft eine Zahl aus der Datei: endlich und im Betrag hoechstens `2 * MAX_COORD_MM`. Der
/// Faktor 2 laesst Ursprung plus Groesse (z. B. ein Quader am Rand des Raums) zu, waehrend
/// Werte weit ueber dem Rechenbereich abgelehnt werden.
fn num(origin: &str, what: What, x: f64) -> Result<f64> {
    if x.is_finite() && x.abs() <= MAX_COORD_MM * 2.0 {
        Ok(x)
    } else {
        Err(ProjectError::corrupt(
            origin,
            tr!("proj-number-invalid", what = what()),
        ))
    }
}

/// Bezeichnung des Werts für Fehlermeldungen. Der Text entsteht erst im Fehlerfall, denn die
/// Prüfungen laufen für jede Zahl einer Datei.
type What<'a> = &'a dyn Fn() -> String;

/// Bezeichnung eines Feldes allein (ohne Namen), z. B. „Radius“.
type Label = fn() -> String;

/// `„Name“ Feld`, z. B. `„Quader 1“ Radius`.
fn field_label(name: &str, label: String) -> String {
    tr!("proj-field", name = name, label = label)
}

/// `Skizze „Name“ Feld`.
fn sketch_label(feature: &str, label: String) -> String {
    tr!(
        "proj-what-label",
        what = tr!("proj-w-sketch", name = feature),
        label = label
    )
}

/// `Zeichnung „Name“ Feld`.
fn drawing_label(drawing: &str, label: String) -> String {
    tr!(
        "proj-what-label",
        what = tr!("proj-w-drawing", name = drawing),
        label = label
    )
}

fn dv3(origin: &str, what: What, v: V3) -> Result<DVec3> {
    Ok(DVec3::new(
        num(origin, what, v[0])?,
        num(origin, what, v[1])?,
        num(origin, what, v[2])?,
    ))
}

fn check_len(origin: &str, what: What, n: usize) -> Result<()> {
    if n > MAX_LIST {
        Err(ProjectError::corrupt(
            origin,
            tr!("proj-too-many", what = what()),
        ))
    } else {
        Ok(())
    }
}

// ---- Verweise ---------------------------------------------------------------------------

fn face_to(r: &FaceRef) -> FaceRefDto {
    FaceRefDto {
        herkunft: r.origin,
        rolle: r.role.clone(),
        hinweis: v3(r.hint),
    }
}

fn face_from(origin: &str, name: &str, d: &FaceRefDto) -> Result<FaceRef> {
    Ok(FaceRef {
        origin: d.herkunft,
        role: d.rolle.clone(),
        hint: dv3(origin, &|| field_label(name, tr!("proj-l-hint")), d.hinweis)?,
    })
}

fn edge_to(r: &EdgeRef) -> EdgeRefDto {
    EdgeRefDto {
        a: face_to(&r.a),
        b: face_to(&r.b),
        hinweis: v3(r.hint),
    }
}

fn edge_from(origin: &str, name: &str, d: &EdgeRefDto) -> Result<EdgeRef> {
    Ok(EdgeRef {
        a: face_from(origin, name, &d.a)?,
        b: face_from(origin, name, &d.b)?,
        hint: dv3(origin, &|| field_label(name, tr!("proj-l-hint")), d.hinweis)?,
    })
}

fn body_to(b: &BodyRef) -> BodyRefDto {
    BodyRefDto {
        feature: b.feature.0,
        index: b.index,
    }
}

fn body_from(d: &BodyRefDto) -> BodyRef {
    BodyRef {
        feature: FeatureId(d.feature),
        index: d.index,
    }
}

/// Die Körperliste eines Schritts aus Format 47 ist weder leer noch übergroß.
fn check_bodies(origin: &str, name: &str, n: usize) -> Result<()> {
    check_len(origin, &|| field_label(name, tr!("props-body")), n)?;
    if n == 0 {
        return Err(feature_corrupt(origin, name, tr!("move-error-no-body")));
    }
    Ok(())
}

/// [`body_from`] für die Schritte aus Format 47, mit Grenze für die Körpernummer.
fn step_body_from(origin: &str, name: &str, d: &BodyRefDto) -> Result<BodyRef> {
    if d.index >= MAX_LIST {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-number-invalid",
                what = field_label(name, tr!("props-body"))
            ),
        ));
    }
    Ok(body_from(d))
}

// ---- Skizze -----------------------------------------------------------------------------

fn frame_to(f: &Frame) -> FrameDto {
    FrameDto {
        ursprung: v3(f.origin),
        x: v3(f.x),
        y: v3(f.y),
        z: v3(f.z),
    }
}

fn lop_to(l: &LineOrPoints) -> LineOrPointsDto {
    match l {
        LineOrPoints::Line(c) => LineOrPointsDto::Linie { kurve: c.index() },
        LineOrPoints::Points(a, b) => LineOrPointsDto::Punkte {
            a: a.index(),
            b: b.index(),
        },
    }
}

fn lop_from(d: &LineOrPointsDto) -> std::result::Result<LineOrPoints, String> {
    let wrong = || tr!("sketch-err-data-constraint-object");
    Ok(match d {
        LineOrPointsDto::Linie { kurve } => LineOrPoints::Line(file_id(*kurve, wrong)?),
        LineOrPointsDto::Punkte { a, b } => {
            LineOrPoints::Points(file_id(*a, wrong)?, file_id(*b, wrong)?)
        }
    })
}

/// Typisierte Id aus einem Index der Datei. Passt er nicht in 32 Bit, ist die Datei beschädigt
/// (`wrong` nennt den Grund); `from_index` träfe sonst kein oder ein falsches Objekt. Ob das
/// Objekt da ist, prüft danach `Sketch::from_data`.
fn file_id<T>(i: usize, wrong: impl Fn() -> String) -> std::result::Result<Id<T>, String> {
    Id::try_from_index(i).ok_or_else(wrong)
}

fn curve_to(k: &CurveKind) -> CurveKindDto {
    match k {
        CurveKind::Line { a, b } => CurveKindDto::Linie {
            a: a.index(),
            b: b.index(),
        },
        CurveKind::Circle { center, radius } => CurveKindDto::Kreis {
            mitte: center.index(),
            radius: *radius,
        },
        CurveKind::Arc { center, start, end } => CurveKindDto::Bogen {
            mitte: center.index(),
            start: start.index(),
            ende: end.index(),
        },
        CurveKind::Ellipse {
            center,
            ax,
            ay,
            az,
            minor,
        } => CurveKindDto::Ellipse {
            mitte: center.index(),
            ax: *ax,
            ay: *ay,
            az: *az,
            klein: *minor,
        },
        CurveKind::Spline { points, handles } => CurveKindDto::Spline {
            punkte: points.iter().map(|p| p.index()).collect(),
            griffe: handles.iter().map(griff_dto).collect(),
        },
        CurveKind::EllipticArc {
            center,
            ax,
            ay,
            az,
            minor,
            start,
            end,
        } => CurveKindDto::Ellipsenbogen {
            mitte: center.index(),
            ax: *ax,
            ay: *ay,
            az: *az,
            klein: *minor,
            start: start.index(),
            ende: end.index(),
        },
        CurveKind::ControlSpline {
            points,
            degree,
            knots,
        } => CurveKindDto::KontrollSpline {
            punkte: points.iter().map(|p| p.index()).collect(),
            grad: *degree,
            knoten: knots.clone(),
        },
        CurveKind::Conic {
            start,
            end,
            apex,
            rho,
        } => CurveKindDto::Kegelschnitt {
            start: start.index(),
            ende: end.index(),
            scheitel: apex.index(),
            rho: *rho,
        },
        CurveKind::FixedSpline { start, end, curve } => CurveKindDto::FesterSpline {
            start: start.index(),
            ende: end.index(),
            grad: curve.degree(),
            knoten: curve.knots().knots().to_vec(),
            punkte: curve.control_points().iter().map(|q| [q.x, q.y]).collect(),
            gewichte: curve.weights().to_vec(),
            // Höhen nur bei einer Freiformkurve im Raum (Format 20, Skizzen 10).
            hoehen: if curve.control_points().iter().any(|q| q.z != 0.0) {
                curve.control_points().iter().map(|q| q.z).collect()
            } else {
                Vec::new()
            },
        },
    }
}

fn griff_dto(h: &SplineHandle) -> GriffDto {
    GriffDto {
        an: h.at.index(),
        linie: h.line.index(),
        spitze: h.tip.index(),
        kruemmung: match h.curvature {
            HandleCurvature::Form => GriffKruemmungDto::Form,
            HandleCurvature::Straight => GriffKruemmungDto::Gerade,
            HandleCurvature::Arc { arc, center, other } => GriffKruemmungDto::Bogen {
                bogen: arc.index(),
                mitte: center.index(),
                anderes: other.index(),
            },
        },
    }
}

fn griff_from(d: &GriffDto) -> std::result::Result<SplineHandle, String> {
    let wrong = || tr!("sketch-err-data-handle");
    let p = |i: usize| -> std::result::Result<PointId, String> { file_id(i, wrong) };
    let c = |i: usize| -> std::result::Result<CurveId, String> { file_id(i, wrong) };
    Ok(SplineHandle {
        at: p(d.an)?,
        line: c(d.linie)?,
        tip: p(d.spitze)?,
        curvature: match d.kruemmung {
            GriffKruemmungDto::Form => HandleCurvature::Form,
            GriffKruemmungDto::Gerade => HandleCurvature::Straight,
            GriffKruemmungDto::Bogen {
                bogen,
                mitte,
                anderes,
            } => HandleCurvature::Arc {
                arc: c(bogen)?,
                center: p(mitte)?,
                other: p(anderes)?,
            },
        },
    })
}

fn curve_from(d: &CurveKindDto) -> std::result::Result<CurveKind, String> {
    let p = |i: usize| -> std::result::Result<PointId, String> {
        file_id(i, || tr!("sketch-err-data-curve-point"))
    };
    Ok(match d {
        CurveKindDto::Linie { a, b } => CurveKind::Line {
            a: p(*a)?,
            b: p(*b)?,
        },
        CurveKindDto::Kreis { mitte, radius } => CurveKind::Circle {
            center: p(*mitte)?,
            radius: *radius,
        },
        CurveKindDto::Bogen { mitte, start, ende } => CurveKind::Arc {
            center: p(*mitte)?,
            start: p(*start)?,
            end: p(*ende)?,
        },
        CurveKindDto::Ellipse {
            mitte,
            ax,
            ay,
            az,
            klein,
        } => CurveKind::Ellipse {
            center: p(*mitte)?,
            ax: *ax,
            ay: *ay,
            az: *az,
            minor: *klein,
        },
        CurveKindDto::Spline { punkte, griffe } => CurveKind::Spline {
            points: punkte
                .iter()
                .map(|i| p(*i))
                .collect::<std::result::Result<_, _>>()?,
            handles: griffe
                .iter()
                .map(griff_from)
                .collect::<std::result::Result<_, _>>()?,
        },
        CurveKindDto::Ellipsenbogen {
            mitte,
            ax,
            ay,
            az,
            klein,
            start,
            ende,
        } => CurveKind::EllipticArc {
            center: p(*mitte)?,
            ax: *ax,
            ay: *ay,
            az: *az,
            minor: *klein,
            start: p(*start)?,
            end: p(*ende)?,
        },
        CurveKindDto::KontrollSpline {
            punkte,
            grad,
            knoten,
        } => CurveKind::ControlSpline {
            points: punkte
                .iter()
                .map(|i| p(*i))
                .collect::<std::result::Result<_, _>>()?,
            degree: *grad,
            knots: knoten.clone(),
        },
        CurveKindDto::Kegelschnitt {
            start,
            ende,
            scheitel,
            rho,
        } => CurveKind::Conic {
            start: p(*start)?,
            end: p(*ende)?,
            apex: p(*scheitel)?,
            rho: *rho,
        },
        CurveKindDto::FesterSpline {
            start,
            ende,
            grad,
            knoten,
            punkte,
            gewichte,
            hoehen,
        } => {
            // Ohne Höhen liegt die Kurve in der Skizzenebene; sonst je Kontrollpunkt eine.
            if !hoehen.is_empty() && hoehen.len() != punkte.len() {
                return Err(tr!("sketch-err-data-fixed-spline"));
            }
            let z = |i: usize| hoehen.get(i).copied().unwrap_or(0.0);
            CurveKind::FixedSpline {
                start: p(*start)?,
                end: p(*ende)?,
                curve: Arc::new(
                    NurbsCurve::new(
                        *grad,
                        knoten.clone(),
                        punkte
                            .iter()
                            .enumerate()
                            .map(|(i, q)| DVec3::new(q[0], q[1], z(i)))
                            .collect(),
                        gewichte.clone(),
                    )
                    .map_err(|e| e.to_string())?,
                ),
            }
        }
    })
}

/// Eintrag einer Abhängigkeit in der Datei. Alle Einträge kommen hinein, auch die internen
/// (`InPlane` und `EllipseAxes3` wie `ArcRadius`, ab Format 20): So behalten alle Abhängigkeiten
/// beim Laden ihre Ids.
fn constraint_to(k: &ConstraintKind) -> ConstraintKindDto {
    use ConstraintKind as K;
    use ConstraintKindDto as D;
    let (p, c) = (|x: &PointId| x.index(), |x: &CurveId| x.index());
    match k {
        K::Coincident(a, b) => D::Deckungsgleich { a: p(a), b: p(b) },
        K::PointOnCurve(a, k) => D::PunktAufKurve {
            punkt: p(a),
            kurve: c(k),
        },
        K::Horizontal(l) => D::Waagerecht { ziel: lop_to(l) },
        K::Vertical(l) => D::Senkrecht { ziel: lop_to(l) },
        K::Parallel(a, b) => D::Parallel { a: c(a), b: c(b) },
        K::Perpendicular(a, b) => D::Rechtwinklig { a: c(a), b: c(b) },
        K::Tangent(a, b) => D::Tangential { a: c(a), b: c(b) },
        K::Equal(a, b) => D::Gleich { a: c(a), b: c(b) },
        K::Fixed(a, x, y) => D::Fest {
            punkt: p(a),
            x: *x,
            y: *y,
        },
        K::Symmetric(a, b, axis) => D::Symmetrisch {
            a: p(a),
            b: p(b),
            achse: c(axis),
        },
        K::Midpoint(a, k) => D::Mittelpunkt {
            punkt: p(a),
            kurve: c(k),
        },
        K::Distance(a, b, v) => D::Abstand {
            a: p(a),
            b: p(b),
            wert: *v,
        },
        K::DistancePointLine(a, k, v) => D::AbstandPunktLinie {
            punkt: p(a),
            kurve: c(k),
            wert: *v,
        },
        K::Radius(k, v) => D::Radius {
            kurve: c(k),
            wert: *v,
        },
        K::Diameter(k, v) => D::Durchmesser {
            kurve: c(k),
            wert: *v,
        },
        K::Angle(a, b, v) => D::Winkel {
            a: c(a),
            b: c(b),
            wert: *v,
        },
        K::ArcRadius(k) => D::BogenRadius { kurve: c(k) },
        K::SplineCurvatureHandle(k, a) => D::KruemmungsGriff {
            kurve: c(k),
            punkt: p(a),
        },
        K::EllipticArcEnds(k) => D::EllipsenbogenEnden { kurve: c(k) },
        K::EllipseMajor(k, v) => D::EllipseGross {
            kurve: c(k),
            wert: *v,
        },
        K::EllipseMinor(k, v) => D::EllipseKlein {
            kurve: c(k),
            wert: *v,
        },
        K::EllipseAngle(k, v) => D::EllipseWinkel {
            kurve: c(k),
            wert: *v,
        },
        K::Collinear(a, b) => D::Kollinear { a: c(a), b: c(b) },
        K::Smooth(a, pa, b, pb) => D::Glatt {
            a: c(a),
            punkt_a: p(pa),
            b: c(b),
            punkt_b: p(pb),
        },
        K::EndTangent(a, pa, b, pb) => D::TangenteEnde {
            a: c(a),
            punkt_a: p(pa),
            b: c(b),
            punkt_b: p(pb),
        },
        K::DistanceX(a, b, v) => D::AbstandWaagerecht {
            a: p(a),
            b: p(b),
            wert: *v,
        },
        K::DistanceY(a, b, v) => D::AbstandSenkrecht {
            a: p(a),
            b: p(b),
            wert: *v,
        },
        K::CenterlineDiameter(a, k, v) => D::DurchmesserZurAchse {
            punkt: p(a),
            kurve: c(k),
            wert: *v,
        },
        K::SlotOverall(a, b, k, v) => D::LanglochGesamt {
            a: p(a),
            b: p(b),
            kappe: c(k),
            wert: *v,
        },
        K::PatternValue(m, slot, v) => D::MusterWert {
            muster: m.index(),
            feld: match slot {
                PatternSlot::Count1 => MusterFeldDto::Anzahl1,
                PatternSlot::Spacing1 => MusterFeldDto::Abstand1,
                PatternSlot::Count2 => MusterFeldDto::Anzahl2,
                PatternSlot::Spacing2 => MusterFeldDto::Abstand2,
                PatternSlot::Count => MusterFeldDto::Anzahl,
                PatternSlot::Angle => MusterFeldDto::Winkel,
                PatternSlot::Start => MusterFeldDto::Start,
            },
            wert: *v,
        },
        K::AlongZ(l) => D::EntlangZ { ziel: lop_to(l) },
        K::Fixed3(a, x, y, z) => D::Fest3 {
            punkt: p(a),
            x: *x,
            y: *y,
            z: *z,
        },
        K::InPlane(k) => D::InEbene { kurve: c(k) },
        K::EllipseAxes3(k, x, y, z, m) => D::Ellipsenachsen3 {
            kurve: c(k),
            x: *x,
            y: *y,
            z: *z,
            klein: *m,
        },
    }
}

fn constraint_from(d: &ConstraintKindDto) -> std::result::Result<ConstraintKind, String> {
    use ConstraintKind as K;
    use ConstraintKindDto as D;
    let wrong = || tr!("sketch-err-data-constraint-object");
    let p = |i: usize| -> std::result::Result<PointId, String> { file_id(i, wrong) };
    let c = |i: usize| -> std::result::Result<CurveId, String> { file_id(i, wrong) };
    Ok(match d {
        D::Deckungsgleich { a, b } => K::Coincident(p(*a)?, p(*b)?),
        D::PunktAufKurve { punkt, kurve } => K::PointOnCurve(p(*punkt)?, c(*kurve)?),
        D::Waagerecht { ziel } => K::Horizontal(lop_from(ziel)?),
        D::Senkrecht { ziel } => K::Vertical(lop_from(ziel)?),
        D::Parallel { a, b } => K::Parallel(c(*a)?, c(*b)?),
        D::Rechtwinklig { a, b } => K::Perpendicular(c(*a)?, c(*b)?),
        D::Tangential { a, b } => K::Tangent(c(*a)?, c(*b)?),
        D::Gleich { a, b } => K::Equal(c(*a)?, c(*b)?),
        D::Fest { punkt, x, y } => K::Fixed(p(*punkt)?, *x, *y),
        D::Symmetrisch { a, b, achse } => K::Symmetric(p(*a)?, p(*b)?, c(*achse)?),
        D::Mittelpunkt { punkt, kurve } => K::Midpoint(p(*punkt)?, c(*kurve)?),
        D::Abstand { a, b, wert } => K::Distance(p(*a)?, p(*b)?, *wert),
        D::AbstandPunktLinie { punkt, kurve, wert } => {
            K::DistancePointLine(p(*punkt)?, c(*kurve)?, *wert)
        }
        D::Radius { kurve, wert } => K::Radius(c(*kurve)?, *wert),
        D::Durchmesser { kurve, wert } => K::Diameter(c(*kurve)?, *wert),
        D::Winkel { a, b, wert } => K::Angle(c(*a)?, c(*b)?, *wert),
        D::BogenRadius { kurve } => K::ArcRadius(c(*kurve)?),
        D::KruemmungsGriff { kurve, punkt } => K::SplineCurvatureHandle(c(*kurve)?, p(*punkt)?),
        D::EllipsenbogenEnden { kurve } => K::EllipticArcEnds(c(*kurve)?),
        D::EllipseGross { kurve, wert } => K::EllipseMajor(c(*kurve)?, *wert),
        D::EllipseKlein { kurve, wert } => K::EllipseMinor(c(*kurve)?, *wert),
        D::EllipseWinkel { kurve, wert } => K::EllipseAngle(c(*kurve)?, *wert),
        D::Kollinear { a, b } => K::Collinear(c(*a)?, c(*b)?),
        D::Glatt {
            a,
            punkt_a,
            b,
            punkt_b,
        } => K::Smooth(c(*a)?, p(*punkt_a)?, c(*b)?, p(*punkt_b)?),
        D::TangenteEnde {
            a,
            punkt_a,
            b,
            punkt_b,
        } => K::EndTangent(c(*a)?, p(*punkt_a)?, c(*b)?, p(*punkt_b)?),
        D::AbstandWaagerecht { a, b, wert } => K::DistanceX(p(*a)?, p(*b)?, *wert),
        D::AbstandSenkrecht { a, b, wert } => K::DistanceY(p(*a)?, p(*b)?, *wert),
        D::DurchmesserZurAchse { punkt, kurve, wert } => {
            K::CenterlineDiameter(p(*punkt)?, c(*kurve)?, *wert)
        }
        D::LanglochGesamt { a, b, kappe, wert } => {
            K::SlotOverall(p(*a)?, p(*b)?, c(*kappe)?, *wert)
        }
        D::MusterWert { muster, feld, wert } => K::PatternValue(
            file_id(*muster, wrong)?,
            match feld {
                MusterFeldDto::Anzahl1 => PatternSlot::Count1,
                MusterFeldDto::Abstand1 => PatternSlot::Spacing1,
                MusterFeldDto::Anzahl2 => PatternSlot::Count2,
                MusterFeldDto::Abstand2 => PatternSlot::Spacing2,
                MusterFeldDto::Anzahl => PatternSlot::Count,
                MusterFeldDto::Winkel => PatternSlot::Angle,
                MusterFeldDto::Start => PatternSlot::Start,
            },
            *wert,
        ),
        D::EntlangZ { ziel } => K::AlongZ(lop_from(ziel)?),
        D::Fest3 { punkt, x, y, z } => K::Fixed3(p(*punkt)?, *x, *y, *z),
        D::InEbene { kurve } => K::InPlane(c(*kurve)?),
        D::Ellipsenachsen3 {
            kurve,
            x,
            y,
            z,
            klein,
        } => K::EllipseAxes3(c(*kurve)?, *x, *y, *z, *klein),
    })
}

fn pattern_to(m: &PatternRecord) -> PatternDto {
    let dir = |d: PatternDir| match d {
        PatternDir::SketchX => MusterRichtungDto::SkizzeX,
        PatternDir::SketchY => MusterRichtungDto::SkizzeY,
        PatternDir::Line(l) => MusterRichtungDto::Linie { kurve: l.index() },
        PatternDir::Perpendicular => MusterRichtungDto::Senkrecht,
    };
    PatternDto {
        art: match &m.kind {
            &PatternKind::Rect {
                dirs,
                extent,
                symmetric,
            } => MusterArtDto::Rechteck {
                richtungen: dirs.map(dir),
                gesamt: extent,
                symmetrisch: symmetric,
            },
            PatternKind::Path {
                curves,
                extent,
                symmetric,
                flip,
                along,
            } => MusterArtDto::Pfad {
                kurven: curves.iter().map(|c| c.index()).collect(),
                gesamt: *extent,
                symmetrisch: *symmetric,
                umgekehrt: *flip,
                entlang: *along,
            },
            PatternKind::Circular { center, mode } => MusterArtDto::Kreis {
                mitte: center.index(),
                art: match mode {
                    CircularMode::Full => KreisArtDto::Voll,
                    CircularMode::Angle => KreisArtDto::Winkel,
                    CircularMode::Symmetric => KreisArtDto::Symmetrisch,
                },
            },
        },
        vorlagen: m.sources.iter().map(|c| c.index()).collect(),
        vorlagenpunkte: m.source_points.iter().map(|p| p.index()).collect(),
        werte: m.values.iter().map(|c| c.index()).collect(),
        exemplare: m
            .instances
            .iter()
            .map(|i| ExemplarDto {
                lage: i.at,
                punkte: i.points.iter().map(|p| p.index()).collect(),
                kurven: i.curves.iter().map(|c| c.index()).collect(),
            })
            .collect(),
        abgewaehlt: m.suppressed.clone(),
        lebt: m.alive,
    }
}

/// Muster einer Skizze aus der Datei. Indizes werden hier gegen die Listen der Skizze geprüft
/// (`from_index` schnitte große Zahlen sonst ab); alles Weitere prüft `Sketch::from_data`.
fn patterns_from(origin: &str, feature: &str, d: &SketchDto) -> Result<Vec<PatternRecord>> {
    let missing = || {
        ProjectError::corrupt(
            origin,
            tr!(
                "proj-ctx-sketch",
                name = feature,
                msg = tr!("sketch-err-data-pattern-object")
            ),
        )
    };
    let (np, nc, nk) = (d.punkte.len(), d.kurven.len(), d.abhaengigkeiten.len());
    let point = |i: usize| {
        if i < np {
            Ok(PointId::from_index(i))
        } else {
            Err(missing())
        }
    };
    let curve = |i: usize| {
        if i < nc {
            Ok(CurveId::from_index(i))
        } else {
            Err(missing())
        }
    };
    let dir = |r: MusterRichtungDto| -> Result<PatternDir> {
        Ok(match r {
            MusterRichtungDto::SkizzeX => PatternDir::SketchX,
            MusterRichtungDto::SkizzeY => PatternDir::SketchY,
            MusterRichtungDto::Linie { kurve } => PatternDir::Line(curve(kurve)?),
            MusterRichtungDto::Senkrecht => PatternDir::Perpendicular,
        })
    };
    check_len(origin, &|| tr!("proj-l-patterns"), d.muster.len())?;
    let mut out = Vec::with_capacity(d.muster.len());
    for m in &d.muster {
        check_len(origin, &|| tr!("proj-l-instances"), m.exemplare.len())?;
        check_len(origin, &|| tr!("proj-l-instances"), m.abgewaehlt.len())?;
        check_len(origin, &|| tr!("proj-l-curves"), m.vorlagen.len())?;
        check_len(origin, &|| tr!("proj-l-points"), m.vorlagenpunkte.len())?;
        check_len(origin, &|| tr!("proj-l-constraints"), m.werte.len())?;
        for e in &m.exemplare {
            check_len(origin, &|| tr!("proj-l-points"), e.punkte.len())?;
            check_len(origin, &|| tr!("proj-l-curves"), e.kurven.len())?;
        }
        let kind = match m.art.clone() {
            MusterArtDto::Rechteck {
                richtungen,
                gesamt,
                symmetrisch,
            } => PatternKind::Rect {
                dirs: [dir(richtungen[0])?, dir(richtungen[1])?],
                extent: gesamt,
                symmetric: symmetrisch,
            },
            MusterArtDto::Pfad {
                kurven,
                gesamt,
                symmetrisch,
                umgekehrt,
                entlang,
            } => PatternKind::Path {
                curves: kurven.iter().map(|&i| curve(i)).collect::<Result<_>>()?,
                extent: gesamt,
                symmetric: symmetrisch,
                flip: umgekehrt,
                along: entlang,
            },
            MusterArtDto::Kreis { mitte, art } => PatternKind::Circular {
                center: point(mitte)?,
                mode: match art {
                    KreisArtDto::Voll => CircularMode::Full,
                    KreisArtDto::Winkel => CircularMode::Angle,
                    KreisArtDto::Symmetrisch => CircularMode::Symmetric,
                },
            },
        };
        let values = m
            .werte
            .iter()
            .map(|&i| {
                if i < nk {
                    Ok(ConstraintId::from_index(i))
                } else {
                    Err(missing())
                }
            })
            .collect::<Result<Vec<_>>>()?;
        let mut instances = Vec::with_capacity(m.exemplare.len());
        for e in &m.exemplare {
            instances.push(PatternInstance {
                at: e.lage,
                points: e.punkte.iter().map(|&i| point(i)).collect::<Result<_>>()?,
                curves: e.kurven.iter().map(|&i| curve(i)).collect::<Result<_>>()?,
            });
        }
        out.push(PatternRecord {
            kind,
            sources: m
                .vorlagen
                .iter()
                .map(|&i| curve(i))
                .collect::<Result<_>>()?,
            source_points: m
                .vorlagenpunkte
                .iter()
                .map(|&i| point(i))
                .collect::<Result<_>>()?,
            values,
            instances,
            suppressed: m.abgewaehlt.clone(),
            alive: m.lebt,
        });
    }
    Ok(out)
}

fn h_align_to(h: HAlign) -> WaagerechtDto {
    match h {
        HAlign::Left => WaagerechtDto::Links,
        HAlign::Center => WaagerechtDto::Mitte,
        HAlign::Right => WaagerechtDto::Rechts,
    }
}

fn h_align_from(h: WaagerechtDto) -> HAlign {
    match h {
        WaagerechtDto::Links => HAlign::Left,
        WaagerechtDto::Mitte => HAlign::Center,
        WaagerechtDto::Rechts => HAlign::Right,
    }
}

fn text_to(t: &TextRecord) -> TextDto {
    TextDto {
        inhalt: t.content.clone(),
        schrift: t.style.font.clone(),
        fett: t.style.bold,
        kursiv: t.style.italic,
        hoehe: t.height,
        abstand: t.style.spacing,
        umkehren_waagerecht: t.flip_h,
        umkehren_senkrecht: t.flip_v,
        lage: match t.placement {
            TextPlacement::Box {
                lines,
                corners,
                h,
                v,
            } => TextLageDto::Rahmen {
                linien: lines.map(|c| c.index()),
                ecken: corners.map(|p| p.index()),
                waagerecht: h_align_to(h),
                senkrecht: match v {
                    VAlign::Top => SenkrechtDto::Oben,
                    VAlign::Middle => SenkrechtDto::Mitte,
                    VAlign::Bottom => SenkrechtDto::Unten,
                },
            },
            TextPlacement::Path {
                path,
                above,
                fit,
                h,
            } => TextLageDto::Pfad {
                kurve: path.index(),
                oberhalb: above,
                anpassen: fit,
                waagerecht: h_align_to(h),
            },
        },
        normale: t.normal.map(v3),
        kurven: t.curves.iter().map(|c| c.index()).collect(),
        punkte: t.points.iter().map(|p| p.index()).collect(),
        lebt: t.alive,
    }
}

/// Texte einer Skizze aus der Datei (Skizzen 8). Indizes werden hier gegen die Listen der Skizze
/// geprüft (`from_index` schnitte große Zahlen sonst ab); Werte, Rahmen, Pfad und Zuordnung prüft
/// `Sketch::from_data` (Spec G5). Das gesetzte `TextShape` fehlt: Geladene Texte sind „noch nicht
/// gesetzt“ (Spec G4).
fn texts_from(origin: &str, feature: &str, d: &SketchDto) -> Result<Vec<TextRecord>> {
    let missing = || {
        ProjectError::corrupt(
            origin,
            tr!(
                "proj-ctx-sketch",
                name = feature,
                msg = tr!(
                    "sketch-err-text-data",
                    reason = tr!("sketch-err-text-data-object")
                )
            ),
        )
    };
    let (np, nc) = (d.punkte.len(), d.kurven.len());
    let point = |i: usize| {
        if i < np {
            Ok(PointId::from_index(i))
        } else {
            Err(missing())
        }
    };
    let curve = |i: usize| {
        if i < nc {
            Ok(CurveId::from_index(i))
        } else {
            Err(missing())
        }
    };
    check_len(origin, &|| tr!("proj-l-texts"), d.texte.len())?;
    let mut out = Vec::with_capacity(d.texte.len());
    for t in &d.texte {
        check_len(origin, &|| tr!("proj-l-curves"), t.kurven.len())?;
        check_len(origin, &|| tr!("proj-l-points"), t.punkte.len())?;
        let placement = match t.lage {
            TextLageDto::Rahmen {
                linien,
                ecken,
                waagerecht,
                senkrecht,
            } => TextPlacement::Box {
                lines: [
                    curve(linien[0])?,
                    curve(linien[1])?,
                    curve(linien[2])?,
                    curve(linien[3])?,
                ],
                corners: [
                    point(ecken[0])?,
                    point(ecken[1])?,
                    point(ecken[2])?,
                    point(ecken[3])?,
                ],
                h: h_align_from(waagerecht),
                v: match senkrecht {
                    SenkrechtDto::Oben => VAlign::Top,
                    SenkrechtDto::Mitte => VAlign::Middle,
                    SenkrechtDto::Unten => VAlign::Bottom,
                },
            },
            TextLageDto::Pfad {
                kurve,
                oberhalb,
                anpassen,
                waagerecht,
            } => TextPlacement::Path {
                path: curve(kurve)?,
                above: oberhalb,
                fit: anpassen,
                h: h_align_from(waagerecht),
            },
        };
        out.push(TextRecord {
            content: t.inhalt.clone(),
            style: TextStyle {
                font: t.schrift.clone(),
                bold: t.fett,
                italic: t.kursiv,
                spacing: t.abstand,
            },
            height: t.hoehe,
            flip_h: t.umkehren_waagerecht,
            flip_v: t.umkehren_senkrecht,
            placement,
            // Normiert und in der Ebene prüft `Sketch::from_data`.
            normal: t
                .normale
                .map(|n| dv3(origin, &|| sketch_label(feature, tr!("proj-l-normal")), n))
                .transpose()?,
            curves: t.kurven.iter().map(|&i| curve(i)).collect::<Result<_>>()?,
            points: t.punkte.iter().map(|&i| point(i)).collect::<Result<_>>()?,
            alive: t.lebt,
        });
    }
    Ok(out)
}

fn sketch_to(s: &Sketch) -> SketchDto {
    let d = s.to_data();
    SketchDto {
        name: d.name,
        ebene: frame_to(&d.frame),
        linear: d.tolerance.linear,
        winkel: d.tolerance.angular,
        werte: d.vars,
        punkte: d
            .points
            .iter()
            .map(|p| PointDto {
                x: p.x,
                y: p.y,
                z: p.z,
                konstruktion: p.construction,
                aktiv: p.alive,
            })
            .collect(),
        kurven: d
            .curves
            .iter()
            .map(|c| CurveDto {
                art: curve_to(&c.kind),
                konstruktion: c.construction,
                mittellinie: c.centerline,
                aktiv: c.alive,
                rahmen: c.show_frame,
                normale: c.normal.map(v3),
                kamm: c.comb.map(|k| KammDto {
                    dichte: k.density,
                    massstab: k.scale,
                }),
            })
            .collect(),
        abhaengigkeiten: d
            .constraints
            .iter()
            .map(|c| ConstraintDto {
                art: constraint_to(&c.kind),
                zweig: c.branch,
                gesteuert: c.driven,
                aktiv: c.enabled,
                intern: c.internal,
                extra: c.extra,
                lebt: c.alive,
                gegenwinkel: c.supplement,
            })
            .collect(),
        muster: d.patterns.iter().map(pattern_to).collect(),
        texte: d.texts.iter().map(text_to).collect(),
        drei_d: d.three_d,
    }
}

/// Liest eine Skizze; dazu die Zahl der Muster, die beim Laden aufgelöst wurden, weil sie in einer
/// Schleife lagen (`Sketch::from_data_counted`, Skizzen 5).
fn sketch_from(origin: &str, feature: &str, d: &SketchDto) -> Result<(Sketch, usize)> {
    let ctx =
        |m: String| ProjectError::corrupt(origin, tr!("proj-ctx-sketch", name = feature, msg = m));
    check_len(origin, &|| tr!("proj-l-values"), d.werte.len())?;
    check_len(origin, &|| tr!("proj-l-points"), d.punkte.len())?;
    check_len(origin, &|| tr!("proj-l-curves"), d.kurven.len())?;
    check_len(
        origin,
        &|| tr!("proj-l-constraints"),
        d.abhaengigkeiten.len(),
    )?;
    let data = SketchData {
        name: d.name.clone(),
        frame: Frame {
            origin: dv3(
                origin,
                &|| sketch_label(feature, tr!("proj-l-origin")),
                d.ebene.ursprung,
            )?,
            x: dv3(
                origin,
                &|| sketch_label(feature, tr!("proj-l-x-axis")),
                d.ebene.x,
            )?,
            y: dv3(
                origin,
                &|| sketch_label(feature, tr!("proj-l-y-axis")),
                d.ebene.y,
            )?,
            z: dv3(
                origin,
                &|| sketch_label(feature, tr!("proj-l-z-axis")),
                d.ebene.z,
            )?,
        },
        tolerance: Tolerance {
            linear: d.linear,
            angular: d.winkel,
        },
        vars: d.werte.clone(),
        points: d
            .punkte
            .iter()
            .map(|p| PointRecord {
                x: p.x,
                y: p.y,
                z: p.z,
                construction: p.konstruktion,
                alive: p.aktiv,
            })
            .collect(),
        curves: d
            .kurven
            .iter()
            .map(|c| {
                Ok(CurveRecord {
                    kind: curve_from(&c.art).map_err(ctx)?,
                    construction: c.konstruktion,
                    centerline: c.mittellinie,
                    show_frame: c.rahmen,
                    // Normiert prüft `Sketch::from_data`.
                    normal: c
                        .normale
                        .map(|n| dv3(origin, &|| sketch_label(feature, tr!("proj-l-normal")), n))
                        .transpose()?,
                    // Werte und Kurvenart prüft `Sketch::from_data`.
                    comb: c.kamm.map(|k| CombSettings {
                        density: k.dichte,
                        scale: k.massstab,
                    }),
                    alive: c.aktiv,
                })
            })
            .collect::<Result<Vec<_>>>()?,
        constraints: d
            .abhaengigkeiten
            .iter()
            .map(|c| {
                Ok(ConstraintRecord {
                    kind: constraint_from(&c.art).map_err(ctx)?,
                    branch: c.zweig,
                    supplement: c.gegenwinkel,
                    driven: c.gesteuert,
                    enabled: c.aktiv,
                    internal: c.intern,
                    extra: c.extra,
                    alive: c.lebt,
                })
            })
            .collect::<Result<Vec<_>>>()?,
        patterns: patterns_from(origin, feature, d)?,
        texts: texts_from(origin, feature, d)?,
        three_d: d.drei_d,
    };
    Sketch::from_data_counted(data).map_err(|e| ctx(e.to_string()))
}

// ---- Feature-Arten ----------------------------------------------------------------------

fn plane_name(p: StandardPlane) -> &'static str {
    match p {
        StandardPlane::XY => "xy",
        StandardPlane::XZ => "xz",
        StandardPlane::YZ => "yz",
    }
}

/// Profilfelder einer Extrusion oder Rotation in der Datei: genau eins von `profil` (alte
/// Profilnummer), `profile` (Verweise, ab Format 13), `flaechen` und `kurven` (ab Format 35);
/// bei anderen Features alle leer.
#[derive(Clone, Debug, Default)]
struct ProfileField {
    profil: Option<usize>,
    profile: Option<Vec<ProfilVerweisDto>>,
    /// Ebene Körperflächen (ab Format 35).
    flaechen: Option<Vec<FaceRefDto>>,
    /// Kurven der Skizze (ab Format 35).
    kurven: Option<Vec<usize>>,
}

/// Übergang alter Profilnummern je Skizzen-Feature, für einen Lade- oder Speichervorgang einmal
/// berechnet (die Profile einer Skizze werden nicht je Feature neu bestimmt). Verwendet wird
/// immer die gespeicherte Skizze des Skizzen-Features, beim Laden wie beim Speichern.
struct Migrations<'a> {
    sketches: HashMap<FeatureId, &'a Sketch>,
    cache: HashMap<FeatureId, LegacyMigration>,
}

impl<'a> Migrations<'a> {
    fn new(features: &'a [SnapshotFeature]) -> Self {
        let sketches = features
            .iter()
            .filter_map(|f| match &f.kind {
                FeatureKind::Sketch(sf) => Some((f.id, &sf.sketch)),
                _ => None,
            })
            .collect();
        Self {
            sketches,
            cache: HashMap::new(),
        }
    }

    /// Übergang der Skizze `id`; `None`, wenn `id` kein Skizzen-Feature ist.
    fn of(&mut self, id: FeatureId) -> Option<&LegacyMigration> {
        let sketch = *self.sketches.get(&id)?;
        Some(
            self.cache
                .entry(id)
                .or_insert_with(|| sketch.legacy_migration()),
        )
    }

    /// Profilfelder für die gewählten Profile `sel` der Skizze `sketch`: `Index(n)` als
    /// `profil: n`; Verweise, die heute dieselben Flächen wählen wie ein altes Profil `n`, auch
    /// als `profil: n` (die Datei bleibt auf ihrem Format); sonst als `profile`.
    fn field(&mut self, sketch: FeatureId, sel: &ProfileSel) -> ProfileField {
        if let ProfileSel::Refs(refs) = sel
            && let Some(n) = self.of(sketch).and_then(|m| m.legacy_index_of(refs))
        {
            return profile_field_direct(&ProfileSel::Index(n));
        }
        profile_field_direct(sel)
    }
}

/// Profilfelder für `sel`, wie es ist (Verweise bleiben Verweise).
fn profile_field_direct(sel: &ProfileSel) -> ProfileField {
    let mut field = ProfileField::default();
    match sel {
        ProfileSel::Index(n) => field.profil = Some(*n),
        ProfileSel::Refs(refs) => {
            field.profile = Some(refs.iter().map(profile_ref_to).collect());
        }
        ProfileSel::Faces(faces) => field.flaechen = Some(faces.iter().map(face_to).collect()),
        ProfileSel::Curves(curves) => {
            field.kurven = Some(curves.iter().map(|c| c.index()).collect());
        }
    }
    field
}

/// Profilfelder jedes Features des Stands (in derselben Reihenfolge).
fn profile_fields(s: &Snapshot) -> Vec<ProfileField> {
    let mut migrations = Migrations::new(&s.features);
    s.features
        .iter()
        .map(|f| match &f.kind {
            FeatureKind::Extrude {
                sketch, profiles, ..
            }
            | FeatureKind::Revolve {
                sketch, profiles, ..
            } => migrations.field(*sketch, profiles),
            _ => ProfileField::default(),
        })
        .collect()
}

fn piece_to(p: &PieceRef) -> StueckDto {
    (p.curve.index(), p.u0, p.u1, p.left, p.len)
}

fn profile_ref_to(r: &ProfileRef) -> ProfilVerweisDto {
    ProfilVerweisDto {
        aussen: r.outer.iter().map(piece_to).collect(),
        loecher: r.holes.iter().map(piece_to).collect(),
    }
}

/// Gewählte Profile aus den Feldern `profil`/`profile` (genau eins muss da sein). Geprüft werden
/// hier die Anzahl der Stücke und ihre Zahlen (endlich, `u0 < u1 ≤ u0 + 1`, Länge nicht
/// negativ); die Kurven-Indizes prüft [`migrate_profiles`] gegen die Skizze.
fn profile_sel_from(
    origin: &str,
    name: &str,
    profil: Option<usize>,
    profile: Option<&[ProfilVerweisDto]>,
    flaechen: Option<&[FaceRefDto]>,
    kurven: Option<&[usize]>,
) -> Result<ProfileSel> {
    let err = |msg: String| {
        ProjectError::corrupt(origin, tr!("proj-ctx-feature", name = name, msg = msg))
    };
    let list = match (profil, profile, flaechen, kurven) {
        (Some(n), None, None, None) => return Ok(ProfileSel::Index(n)),
        (None, Some(list), None, None) => list,
        (None, None, Some(faces), None) => {
            check_len(origin, &|| tr!("proj-l-extrude-faces"), faces.len())?;
            return Ok(ProfileSel::Faces(
                faces
                    .iter()
                    .map(|f| face_from(origin, name, f))
                    .collect::<Result<_>>()?,
            ));
        }
        (None, None, None, Some(curves)) => {
            check_len(origin, &|| tr!("proj-l-extrude-curves"), curves.len())?;
            // Größer als jede erlaubte Liste: `from_index` träfe sonst keine Kurve.
            if curves.iter().any(|&c| c >= MAX_LIST) {
                return Err(err(tr!("proj-profile-piece-invalid")));
            }
            return Ok(ProfileSel::Curves(
                curves.iter().map(|&c| CurveId::from_index(c)).collect(),
            ));
        }
        _ => return Err(err(tr!("proj-err-profile-field"))),
    };
    let pieces = list.iter().fold(list.len(), |sum, r| {
        sum.saturating_add(r.aussen.len())
            .saturating_add(r.loecher.len())
    });
    check_len(origin, &|| tr!("proj-l-profile-pieces"), pieces)?;
    let piece = |&(curve, u0, u1, left, len): &StueckDto| -> Result<PieceRef> {
        let ok = u0.is_finite()
            && u1.is_finite()
            && len.is_finite()
            && u0 < u1
            // Dateien vor der Nachbesserung schrieben einen vollen Umlauf mitunter ein ulp zu lang
            && u1 <= u0 + 1.0 + 1e-9
            && len >= 0.0
            // Größer als jede erlaubte Liste: `from_index` träfe sonst keine Kurve.
            && curve < MAX_LIST;
        if !ok {
            return Err(err(tr!("proj-profile-piece-invalid")));
        }
        Ok(PieceRef {
            curve: CurveId::from_index(curve),
            u0,
            u1: u1.min(u0 + 1.0),
            left,
            len,
        })
    };
    let refs = list
        .iter()
        .map(|r| {
            Ok(ProfileRef {
                outer: r.aussen.iter().map(piece).collect::<Result<_>>()?,
                holes: r.loecher.iter().map(piece).collect::<Result<_>>()?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(ProfileSel::Refs(refs))
}

/// Die Fangpunkte eines Schritts, die ein Profil nennen können.
fn snaps_of(kind: &FeatureKind) -> Vec<&SnapRef> {
    fn aligned(r: &AlignRef) -> Option<&SnapRef> {
        match r {
            AlignRef::Snap(s) => Some(s),
            _ => None,
        }
    }
    match kind {
        FeatureKind::Ucs(u) => vec![&u.snap],
        FeatureKind::MoveBodies(BodyMove { motion, .. })
        | FeatureKind::MoveFaces(MoveFacesSpec { motion, .. }) => match motion {
            Motion::PointToPoint { from, to } => vec![from, to],
            Motion::PointToPosition { point, .. } => vec![point],
            Motion::Align { from, to, .. } => [from, to].into_iter().filter_map(aligned).collect(),
            Motion::Free { .. }
            | Motion::Translate { .. }
            | Motion::Along { .. }
            | Motion::Rotate { .. } => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// Nennt `refs` nur Kurven, die es in der Skizze gibt? Ohne Skizze meldet
/// `Document::from_snapshot` den Fehler.
fn check_profile_curves(
    origin: &str,
    name: &str,
    sketch: Option<&&Sketch>,
    refs: &[ProfileRef],
) -> Result<()> {
    let Some(sk) = sketch else {
        return Ok(());
    };
    let count = sk.curve_entries().count();
    let unknown = refs
        .iter()
        .flat_map(|r| r.outer.iter().chain(&r.holes))
        .find(|p| p.curve.index() >= count);
    let Some(p) = unknown else {
        return Ok(());
    };
    let msg = tr!(
        "proj-profile-curve-unknown",
        curve = p.curve.index().to_string()
    );
    Err(ProjectError::corrupt(
        origin,
        tr!("proj-ctx-feature", name = name, msg = msg),
    ))
}

/// Nach dem Lesen aller Features: Verweise müssen Kurven ihrer (gespeicherten) Skizze nennen;
/// alte Profilnummern `Index(n)` werden auf Verweise der heutigen Flächen umgerechnet
/// ([`LegacyMigration::resolvable`]). Lässt sich ein altes Profil nicht umrechnen, bleibt
/// `Index(n)` (beim Berechnen gilt dann das alte Profil selbst).
fn migrate_profiles(origin: &str, features: &mut [SnapshotFeature]) -> Result<()> {
    let mut replace: Vec<(usize, ProfileSel)> = Vec::new();
    let mut migrations = Migrations::new(features);
    for (i, f) in features.iter().enumerate() {
        // Fangpunkte (BKS, Verschieben, Ausrichten) schreiben nie alte Profilnummern; eine von
        // Hand gesetzte bleibt stehen.
        for snap in snaps_of(&f.kind) {
            if let SnapRef::Profile {
                sketch,
                profile: ProfileSel::Refs(refs),
            } = snap
            {
                check_profile_curves(origin, &f.name, migrations.sketches.get(sketch), refs)?;
            }
        }
        let (FeatureKind::Extrude {
            sketch, profiles, ..
        }
        | FeatureKind::Revolve {
            sketch, profiles, ..
        }) = &f.kind
        else {
            continue;
        };
        match profiles {
            ProfileSel::Refs(refs) => {
                check_profile_curves(origin, &f.name, migrations.sketches.get(sketch), refs)?;
            }
            ProfileSel::Index(n) => {
                if let Some(refs) = migrations.of(*sketch).and_then(|m| m.resolvable(*n)) {
                    replace.push((i, ProfileSel::Refs(refs.to_vec())));
                }
            }
            // Flächen und Kurven (ab Format 35) sind keine alten Profilnummern; ein Verweis auf
            // fehlende Flächen oder Skizzen meldet `Document::from_snapshot`/die Berechnung.
            ProfileSel::Faces(_) | ProfileSel::Curves(_) => {}
        }
    }
    drop(migrations);
    for (i, sel) in replace {
        if let FeatureKind::Extrude { profiles, .. } | FeatureKind::Revolve { profiles, .. } =
            &mut features[i].kind
        {
            *profiles = sel;
        }
    }
    Ok(())
}

// ---- Extrusionsoptionen (Format 35) ------------------------------------------------------

fn extent_target_to(t: &ExtentTarget) -> ExtrZielDto {
    match t {
        ExtentTarget::Base(b) => ExtrZielDto::Basis { basis: base_to(b) },
        ExtentTarget::Vertex(v) => ExtrZielDto::Ecke {
            kante: edge_to(&v.edge),
            ende: v.end,
        },
    }
}

fn extent_to(e: &Extent) -> GrenzeDto {
    match e {
        Extent::Distance => GrenzeDto::Abstand,
        Extent::ToObject {
            target,
            extend,
            offset,
        } => GrenzeDto::Objekt {
            ziel: extent_target_to(target),
            erweitern: match extend {
                ExtendMode::SelectedFace => ErweiternDto::Gewaehlte,
                ExtendMode::AdjacentFaces => ErweiternDto::Angrenzende,
            },
            versatz: *offset,
        },
        Extent::All { flip } => GrenzeDto::Alle { umkehren: *flip },
    }
}

fn options_to(o: &ExtrudeOptions) -> ExtrusionOptionenDto {
    ExtrusionOptionenDto {
        start: match &o.start {
            ExtrudeStart::ProfilePlane => StartDto::Profilebene,
            ExtrudeStart::Offset(d) => StartDto::Versatz { abstand: *d },
            ExtrudeStart::Object(b) => StartDto::Objekt { basis: base_to(b) },
        },
        grenze: extent_to(&o.extent),
        richtung: match &o.direction {
            ExtrudeDirection2::OneSide => ExtrRichtungDto::EineSeite,
            ExtrudeDirection2::TwoSides(s) => ExtrRichtungDto::ZweiSeiten {
                grenze: extent_to(&s.extent),
                abstand: s.distance,
                verjuengung: s.taper,
            },
            ExtrudeDirection2::Symmetric { full_length } => ExtrRichtungDto::Symmetrisch {
                gesamte_laenge: *full_length,
            },
        },
        duenn: o.thin.as_ref().map(|t| DuennDto {
            wandstaerke: t.thickness,
            lage: match t.location {
                WallLocation::Side1 => WandLageDto::Seite1,
                WallLocation::Side2 => WandLageDto::Seite2,
                WallLocation::Center => WandLageDto::Mitte,
            },
            tangentenkette: t.tangent_chain,
        }),
        operation: match o.op {
            BodyOp::NewBody => OperationDto::NeuerKoerper,
            BodyOp::Join => OperationDto::Verbinden,
            BodyOp::Cut => OperationDto::Ausschneiden,
            BodyOp::Intersect => OperationDto::Schnittmenge,
        },
        automatisch: matches!(o.participants, Participants::Auto),
        // Nur beim Verbinden von Bedeutung.
        flaechen_zusammenfuehren: o.merge_faces && o.op == BodyOp::Join,
        naehte_entfernen: o.merge_faces && o.merge_whole && o.op == BodyOp::Join,
        beteiligte: match &o.participants {
            Participants::Auto => Vec::new(),
            Participants::Fixed(list) => list.iter().map(body_to).collect(),
        },
    }
}

fn extent_from(origin: &str, name: &str, d: &GrenzeDto) -> Result<Extent> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    Ok(match d {
        GrenzeDto::Abstand => Extent::Distance,
        GrenzeDto::Objekt {
            ziel,
            erweitern,
            versatz,
        } => Extent::ToObject {
            target: match ziel {
                ExtrZielDto::Basis { basis } => ExtentTarget::Base(base_from(origin, name, basis)?),
                ExtrZielDto::Ecke { kante, ende } => ExtentTarget::Vertex(VertexRef {
                    edge: edge_from(origin, name, kante)?,
                    end: *ende,
                }),
            },
            extend: match erweitern {
                ErweiternDto::Gewaehlte => ExtendMode::SelectedFace,
                ErweiternDto::Angrenzende => ExtendMode::AdjacentFaces,
            },
            offset: n(|| tr!("extrude-field-target-offset"), *versatz)?,
        },
        GrenzeDto::Alle { umkehren } => Extent::All { flip: *umkehren },
    })
}

// ---- Drehoptionen (Format 35) -------------------------------------------------------------

fn revolve_axis_to(a: &RevolveAxisRef) -> AchseDto {
    match a {
        RevolveAxisRef::Axis(a) => axis_ref_to(a),
        RevolveAxisRef::CylinderFace(f) => AchseDto::Zylinderflaeche {
            flaeche: face_to(f),
        },
    }
}

fn revolve_axis_from(origin: &str, name: &str, d: &AchseDto) -> Result<RevolveAxisRef> {
    Ok(match d {
        AchseDto::Zylinderflaeche { flaeche } => {
            RevolveAxisRef::CylinderFace(face_from(origin, name, flaeche)?)
        }
        other => RevolveAxisRef::Axis(axis_ref_from(origin, name, other)?),
    })
}

fn revolve_extent_to(e: &RevolveExtent) -> RotGrenzeDto {
    match e {
        RevolveExtent::Full => RotGrenzeDto::Vollstaendig,
        RevolveExtent::Angle => RotGrenzeDto::Winkel,
        RevolveExtent::ToObject(t) => RotGrenzeDto::Objekt {
            ziel: extent_target_to(t),
        },
    }
}

fn extent_target_from(origin: &str, name: &str, d: &ExtrZielDto) -> Result<ExtentTarget> {
    Ok(match d {
        ExtrZielDto::Basis { basis } => ExtentTarget::Base(base_from(origin, name, basis)?),
        ExtrZielDto::Ecke { kante, ende } => ExtentTarget::Vertex(VertexRef {
            edge: edge_from(origin, name, kante)?,
            end: *ende,
        }),
    })
}

fn revolve_options_to(o: &RevolveOptions) -> RotationOptionenDto {
    RotationOptionenDto {
        achse: o.axis.as_ref().map(revolve_axis_to),
        projizieren: o.project_axis,
        grenze: revolve_extent_to(&o.extent),
        winkel: o.angle,
        richtung: match &o.direction {
            RevolveDirection::OneSide => RotRichtungDto::EineSeite,
            RevolveDirection::TwoSides(s) => RotRichtungDto::ZweiSeiten {
                // Die zweite Seite kennt kein „Vollständig“; ein solcher Wert kommt aus dem
                // Modell nie (der Dialog bietet ihn nicht an), wird aber als Winkel gesichert.
                grenze: match &s.extent {
                    RevolveExtent::ToObject(t) => RotGrenze2Dto::Objekt {
                        ziel: extent_target_to(t),
                    },
                    RevolveExtent::Angle | RevolveExtent::Full => RotGrenze2Dto::Winkel,
                },
                winkel: s.angle,
            },
            RevolveDirection::Symmetric => RotRichtungDto::Symmetrisch,
        },
        operation: match o.op {
            BodyOp::NewBody => OperationDto::NeuerKoerper,
            BodyOp::Join => OperationDto::Verbinden,
            BodyOp::Cut => OperationDto::Ausschneiden,
            BodyOp::Intersect => OperationDto::Schnittmenge,
        },
        automatisch: matches!(o.participants, Participants::Auto),
        // Nur beim Verbinden von Bedeutung.
        flaechen_zusammenfuehren: o.merge_faces && o.op == BodyOp::Join,
        naehte_entfernen: o.merge_faces && o.merge_whole && o.op == BodyOp::Join,
        beteiligte: match &o.participants {
            Participants::Auto => Vec::new(),
            Participants::Fixed(list) => list.iter().map(body_to).collect(),
        },
    }
}

fn revolve_options_from(
    origin: &str,
    name: &str,
    d: &RotationOptionenDto,
) -> Result<RevolveOptions> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    check_len(origin, &|| tr!("proj-l-revolve-bodies"), d.beteiligte.len())?;
    Ok(RevolveOptions {
        axis: match &d.achse {
            Some(a) => Some(revolve_axis_from(origin, name, a)?),
            None => None,
        },
        project_axis: d.projizieren,
        extent: match &d.grenze {
            RotGrenzeDto::Vollstaendig => RevolveExtent::Full,
            RotGrenzeDto::Winkel => RevolveExtent::Angle,
            RotGrenzeDto::Objekt { ziel } => {
                RevolveExtent::ToObject(extent_target_from(origin, name, ziel)?)
            }
        },
        angle: n(|| tr!("proj-l-angle"), d.winkel)?,
        direction: match &d.richtung {
            RotRichtungDto::EineSeite => RevolveDirection::OneSide,
            RotRichtungDto::ZweiSeiten { grenze, winkel } => {
                RevolveDirection::TwoSides(RevolveSide2 {
                    extent: match grenze {
                        RotGrenze2Dto::Winkel => RevolveExtent::Angle,
                        RotGrenze2Dto::Objekt { ziel } => {
                            RevolveExtent::ToObject(extent_target_from(origin, name, ziel)?)
                        }
                    },
                    angle: n(|| tr!("proj-l-angle-2"), *winkel)?,
                })
            }
            RotRichtungDto::Symmetrisch => RevolveDirection::Symmetric,
        },
        op: match d.operation {
            OperationDto::NeuerKoerper => BodyOp::NewBody,
            OperationDto::Verbinden => BodyOp::Join,
            OperationDto::Ausschneiden => BodyOp::Cut,
            OperationDto::Schnittmenge => BodyOp::Intersect,
        },
        participants: if d.automatisch {
            Participants::Auto
        } else {
            Participants::Fixed(d.beteiligte.iter().map(body_from).collect())
        },
        merge_faces: d.flaechen_zusammenfuehren,
        merge_whole: d.naehte_entfernen,
    })
}

fn options_from(origin: &str, name: &str, d: &ExtrusionOptionenDto) -> Result<ExtrudeOptions> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    check_len(origin, &|| tr!("proj-l-extrude-bodies"), d.beteiligte.len())?;
    Ok(ExtrudeOptions {
        start: match &d.start {
            StartDto::Profilebene => ExtrudeStart::ProfilePlane,
            StartDto::Versatz { abstand } => {
                ExtrudeStart::Offset(n(|| tr!("extrude-field-start-offset"), *abstand)?)
            }
            StartDto::Objekt { basis } => ExtrudeStart::Object(base_from(origin, name, basis)?),
        },
        extent: extent_from(origin, name, &d.grenze)?,
        direction: match &d.richtung {
            ExtrRichtungDto::EineSeite => ExtrudeDirection2::OneSide,
            ExtrRichtungDto::ZweiSeiten {
                grenze,
                abstand,
                verjuengung,
            } => ExtrudeDirection2::TwoSides(Side2 {
                extent: extent_from(origin, name, grenze)?,
                distance: n(|| tr!("proj-l-distance-2"), *abstand)?,
                taper: n(|| tr!("extrude-field-taper-2"), *verjuengung)?,
            }),
            ExtrRichtungDto::Symmetrisch { gesamte_laenge } => ExtrudeDirection2::Symmetric {
                full_length: *gesamte_laenge,
            },
        },
        thin: match &d.duenn {
            Some(t) => Some(Thin {
                thickness: n(|| tr!("extrude-field-wall"), t.wandstaerke)?,
                location: match t.lage {
                    WandLageDto::Seite1 => WallLocation::Side1,
                    WandLageDto::Seite2 => WallLocation::Side2,
                    WandLageDto::Mitte => WallLocation::Center,
                },
                tangent_chain: t.tangentenkette,
            }),
            None => None,
        },
        op: match d.operation {
            OperationDto::NeuerKoerper => BodyOp::NewBody,
            OperationDto::Verbinden => BodyOp::Join,
            OperationDto::Ausschneiden => BodyOp::Cut,
            OperationDto::Schnittmenge => BodyOp::Intersect,
        },
        participants: if d.automatisch {
            Participants::Auto
        } else {
            Participants::Fixed(d.beteiligte.iter().map(body_from).collect())
        },
        merge_faces: d.flaechen_zusammenfuehren,
        merge_whole: d.naehte_entfernen,
    })
}

/// Art eines Features für die Datei; `forms` ordnet jeder Formkennung des Dokuments die
/// Kennung zu, unter der ihr Text in der Datei steht (siehe [`step_forms_to`]); `profile` sind
/// die Profilfelder einer Extrusion oder Rotation ([`profile_fields`]).
fn kind_to(
    k: &FeatureKind,
    forms: &BTreeMap<StepShapeId, u64>,
    profile: ProfileField,
) -> Result<KindDto> {
    Ok(match k {
        FeatureKind::Sketch(s) => KindDto::Skizze(Box::new(SketchFeatureDto {
            skizze: sketch_to(&s.sketch),
            lage: base_to(&match &s.plane {
                SketchPlane::Standard(p) => PlaneBase::Standard(*p),
                SketchPlane::OnFace(r) => PlaneBase::Face(r.clone()),
                SketchPlane::OnPlane(id) => PlaneBase::Plane(*id),
                SketchPlane::OnUcs(id, p) => PlaneBase::Ucs(*id, *p),
            }),
            kopien: s.copies.iter().map(copy_to).collect(),
            formeln: s
                .formulas
                .iter()
                .map(|(id, text)| SketchFormulaDto {
                    abhaengigkeit: id.index(),
                    formel: text.clone(),
                })
                .collect(),
            hoehenformeln: s
                .text_formulas
                .iter()
                .map(|(id, text)| TextFormulaDto {
                    text: id.index(),
                    formel: text.clone(),
                })
                .collect(),
        })),
        FeatureKind::Box { size, origin } => KindDto::Quader {
            groesse: v3(*size),
            ursprung: v3(*origin),
        },
        FeatureKind::Cylinder {
            radius,
            height,
            origin,
        } => KindDto::Zylinder {
            radius: *radius,
            hoehe: *height,
            ursprung: v3(*origin),
        },
        FeatureKind::Sphere { radius, origin } => KindDto::Kugel {
            radius: *radius,
            ursprung: v3(*origin),
        },
        FeatureKind::Cone {
            radius,
            height,
            origin,
        } => KindDto::Kegel {
            radius: *radius,
            hoehe: *height,
            ursprung: v3(*origin),
        },
        FeatureKind::Extrude {
            sketch,
            height,
            taper,
            options,
            ..
        } => KindDto::Extrusion {
            skizze: sketch.0,
            profil: profile.profil,
            profile: profile.profile,
            hoehe: *height,
            verjuengung: *taper,
            flaechen: profile.flaechen,
            kurven: profile.kurven,
            // Lauter Vorgaben schreiben sich wie `None` (die Datei bleibt im alten Format).
            optionen: options
                .as_deref()
                .filter(|o| !o.is_default())
                .map(|o| Box::new(options_to(o))),
        },
        FeatureKind::Hole(h) => KindDto::Bohrung(Box::new(hole_to(h))),
        FeatureKind::Thread(t) => KindDto::Gewinde(Box::new(thread_to(t))),
        FeatureKind::Revolve {
            sketch,
            axis,
            options,
            ..
        } => KindDto::Rotation {
            skizze: sketch.0,
            profil: profile.profil,
            profile: profile.profile,
            achse: axis.index(),
            flaechen: profile.flaechen,
            kurven: profile.kurven,
            // Bei voller Drehung gelten Richtung und Winkel nicht; lauter Vorgaben schreiben
            // sich wie `None` (die Datei bleibt im alten Format).
            optionen: options
                .as_deref()
                .map(|o| o.clone().normalized())
                .filter(|o| !o.is_default())
                .map(|o| Box::new(revolve_options_to(&o))),
        },
        FeatureKind::Boolean { target, tool, op } => KindDto::Boolesch {
            ziel: body_to(target),
            werkzeug: body_to(tool),
            operation: bool_op_to(*op),
        },
        FeatureKind::MoveBodies(m) => KindDto::KoerperVerschieben {
            koerper: m.bodies.iter().map(body_to).collect(),
            bewegung: Box::new(motion_to(&m.motion)),
        },
        FeatureKind::ScaleBodies(s) => KindDto::KoerperSkalieren {
            koerper: s.bodies.iter().map(body_to).collect(),
            punkt: Box::new(point_to(&s.point)),
            faktoren: factors_to(s.factors),
        },
        FeatureKind::CopyBodies(c) => KindDto::KoerperKopieren {
            kopien: c
                .items
                .iter()
                .map(|i| KopieDto {
                    koerper: body_to(&i.body),
                    name: i.name.clone(),
                })
                .collect(),
        },
        FeatureKind::Pattern(p) => KindDto::Anordnung {
            koerper: p.objects.bodies().iter().map(body_to).collect(),
            konstruktion: construction_to(&p.objects),
            schritte: placed_steps_to(&p.objects),
            berechnen: compute_to(&p.objects),
            flaechen: p.objects.faces().iter().map(pick_to).collect(),
            lage: Box::new(pattern_layout_to(&p.layout)),
            abgewaehlt: p.suppressed.clone(),
            namen: p.names.clone(),
        },
        FeatureKind::Mirror(m) => KindDto::Spiegeln {
            koerper: m.objects.bodies().iter().map(body_to).collect(),
            konstruktion: construction_to(&m.objects),
            schritte: placed_steps_to(&m.objects),
            berechnen: compute_to(&m.objects),
            flaechen: m.objects.faces().iter().map(pick_to).collect(),
            ebene: base_to(&m.plane),
            verbinden: m.join,
            namen: m.names.clone(),
        },
        FeatureKind::RemoveBody { body } => KindDto::KoerperEntfernen {
            koerper: body_to(body),
        },
        FeatureKind::Move { body, delta } => KindDto::Verschieben {
            koerper: body_to(body),
            versatz: v3(*delta),
        },
        FeatureKind::Verrunden {
            body,
            edges,
            art,
            tangentenkette,
        } => KindDto::Verrunden {
            koerper: body_to(body),
            kanten: edges.iter().map(edge_to).collect(),
            art: art_to(art),
            tangentenkette: *tangentenkette,
        },
        FeatureKind::Shell(s) => shell_to(s),
        FeatureKind::Combine(s) => KindDto::Kombinieren {
            ziel: body_to(&s.target),
            werkzeuge: s.tools.iter().map(body_to).collect(),
            operation: bool_op_to(s.op),
            werkzeuge_behalten: s.keep_tools,
        },
        FeatureKind::SplitBody(s) => KindDto::KoerperTeilen {
            koerper: s.bodies.iter().map(body_to).collect(),
            werkzeuge: s.tools.iter().map(split_tool_to).collect(),
            erweitern: s.extend,
        },
        FeatureKind::SplitFace(s) => KindDto::FlaecheTeilen {
            auswahl: s.faces.iter().map(pick_to).collect(),
            werkzeuge: s.tools.iter().map(split_tool_to).collect(),
            teilungstyp: match &s.kind {
                FaceSplitKind::Surface { extend } => {
                    TeilungstypDto::Flaechenschnitt { erweitern: *extend }
                }
                FaceSplitKind::Vector(d) => TeilungstypDto::Vektor {
                    richtung: direction_to(d),
                },
                FaceSplitKind::Closest => TeilungstypDto::NaechsterPunkt,
            },
        },
        FeatureKind::SilhouetteSplit(s) => KindDto::SilhouetteTeilen {
            koerper: body_to(&s.body),
            richtung: direction_to(&s.view),
            vorgang: match s.kind {
                SilhouetteKind::Faces => "flaechen",
                SilhouetteKind::Shell => "wandung",
                SilhouetteKind::Solid => "volumen",
            }
            .into(),
        },
        FeatureKind::OffsetFaces(s) => KindDto::FlaecheVersetzen {
            auswahl: s.picks.iter().map(pick_to).collect(),
            abstand: s.distance,
        },
        FeatureKind::Taper(s) => taper_to(s),
        FeatureKind::MoveFaces(s) => KindDto::FlaechenVerschieben {
            auswahl: s.picks.iter().map(pick_to).collect(),
            bewegung: Box::new(motion_to(&s.motion)),
        },
        FeatureKind::ReplaceFaces(s) => KindDto::FlaecheErsetzen {
            auswahl: s.picks.iter().map(pick_to).collect(),
            tangentenkette: s.tangent_chain,
            ziel: match &s.target {
                ReplaceWith::Plane(b) => ErsatzDto::Ebene { ebene: base_to(b) },
                ReplaceWith::Face(f) => ErsatzDto::Flaeche {
                    flaeche: face_to(f),
                },
            },
        },
        FeatureKind::MeshBody {
            mesh,
            offset,
            rotation,
            scale,
        } => KindDto::NetzKoerper {
            netz: mesh.0,
            versatz: v3(*offset),
            drehung: rotation.to_array(),
            massstab: *scale,
        },
        FeatureKind::StepBody { shape } => KindDto::StepKoerper {
            // Fehlt die Form im Bild, bleibt die Kennung; das Selbstlesen meldet sie dann.
            form: forms.get(shape).copied().unwrap_or(shape.0),
        },
        FeatureKind::Plane(p) => KindDto::Konstruktionsebene(Box::new(plane_to(p))),
        FeatureKind::Axis(a) => KindDto::Konstruktionsachse(Box::new(axis_to(a))),
        FeatureKind::Point(p) => KindDto::Konstruktionspunkt(Box::new(construction_point_to(p))),
        FeatureKind::Ucs(u) => KindDto::Benutzerkoordinatensystem(Box::new(ucs_to(u))),
        FeatureKind::Canvas(c) => KindDto::Leinwand(Box::new(canvas_to(c))),
        FeatureKind::PluginBody(b) => KindDto::PluginKoerper(Box::new(plugin_body_to(b, forms)?)),
    })
}

// ---- Plug-in-Körper (Format 26) ---------------------------------------------------------

/// Netz, auf das die Art in der Datei verweist (Netz-Körper und Plug-in-Körper `netz`).
fn mesh_of(art: &KindDto) -> Option<u64> {
    match art {
        KindDto::NetzKoerper { netz, .. } => Some(*netz),
        KindDto::PluginKoerper(p) => match &p.anleitung {
            AnleitungDto::Netz { netz, .. } => Some(*netz),
            _ => None,
        },
        _ => None,
    }
}

/// STEP-Form, auf die die Art in der Datei verweist (STEP-Körper und Plug-in-Körper `step`).
fn step_form_of(art: &KindDto) -> Option<u64> {
    match art {
        KindDto::StepKoerper { form } => Some(*form),
        KindDto::PluginKoerper(p) => match &p.anleitung {
            AnleitungDto::Step { form, .. } => Some(*form),
            _ => None,
        },
        _ => None,
    }
}

fn profile_to(p: &Profile) -> Result<ProfilDto> {
    let lop = |l: &ProfileLoop| -> Result<SchleifeDto> {
        Ok(SchleifeDto {
            start: [l.start.x, l.start.y],
            segmente: l
                .segments
                .iter()
                .map(|s| match s {
                    Segment::Line { to } => Ok(SegmentDto::Linie { bis: [to.x, to.y] }),
                    Segment::Arc { center, sweep } => Ok(SegmentDto::Bogen {
                        mitte: [center.x, center.y],
                        winkel: *sweep,
                    }),
                    Segment::Nurbs { .. } => {
                        Err(ProjectError::Invalid(tr!("proj-plugin-body-freeform")))
                    }
                })
                .collect::<Result<_>>()?,
        })
    };
    Ok(ProfilDto {
        aussen: lop(&p.outer)?,
        loecher: p.holes.iter().map(lop).collect::<Result<_>>()?,
    })
}

fn plugin_body_to(b: &PluginBody, forms: &BTreeMap<StepShapeId, u64>) -> Result<PluginKoerperDto> {
    let anleitung = match &b.recipe {
        PluginRecipe::Extrude {
            frame,
            profile,
            depth,
            direction,
        } => AnleitungDto::Extrudieren {
            ebene: frame_to(frame),
            profil: profile_to(profile)?,
            tiefe: *depth,
            richtung: match direction {
                ExtrudeDirection::OneSide => "einseitig",
                ExtrudeDirection::Symmetric => "symmetrisch",
                ExtrudeDirection::Reverse => "umgekehrt",
            }
            .to_string(),
        },
        PluginRecipe::Revolve {
            frame,
            profile,
            axis,
            angle_deg,
        } => AnleitungDto::Drehen {
            ebene: frame_to(frame),
            profil: profile_to(profile)?,
            achse: [axis.0.x, axis.0.y, axis.1.x, axis.1.y],
            winkel: *angle_deg,
        },
        PluginRecipe::Step {
            shape,
            rotation,
            offset,
        } => AnleitungDto::Step {
            // Fehlt die Form im Bild, bleibt die Kennung; das Selbstlesen meldet sie dann.
            form: forms.get(shape).copied().unwrap_or(shape.0),
            drehung: rotation.to_array(),
            versatz: v3(*offset),
        },
        PluginRecipe::Mesh {
            mesh,
            rotation,
            offset,
        } => AnleitungDto::Netz {
            netz: mesh.0,
            drehung: rotation.to_array(),
            versatz: v3(*offset),
        },
        PluginRecipe::Compound(r) => compound_to(r)?,
    };
    Ok(PluginKoerperDto {
        besitzer: b.owner.clone(),
        besitzer_name: b.owner_name.clone(),
        anleitung,
        farbe: b.color,
        ordner: b.folder.clone(),
        bemerkung: b.note.clone(),
        vom_nutzer: NutzerDto {
            name: b.user_set.name,
            farbe: b.user_set.color,
            ordner: b.user_set.folder,
            bemerkung: b.user_set.note,
        },
        params: base64::encode(&b.params),
        nutzer_lage: b.user_pose.map(|p| NutzerLageDto {
            drehung: p.rotation.to_array(),
            versatz: v3(p.offset),
        }),
    })
}

/// Liest eine Schleife; `points` zählt die Punkte aller Schleifen des Profils (Linie 2, Bogen 1)
/// gegen `MAX_PROFILE_POINTS`, bevor etwas gebaut wird.
fn plugin_loop_from(
    origin: &str,
    name: &str,
    d: &SchleifeDto,
    points: &mut usize,
) -> Result<ProfileLoop> {
    let n = |x: f64| {
        num(
            origin,
            &|| field_label(name, tr!("proj-l-plugin-recipe")),
            x,
        )
    };
    let pt = |p: [f64; 2]| -> Result<DVec2> { Ok(DVec2::new(n(p[0])?, n(p[1])?)) };
    let mut segments = Vec::new();
    for s in &d.segmente {
        *points = points.saturating_add(match s {
            SegmentDto::Linie { .. } => 2,
            SegmentDto::Bogen { .. } => 1,
        });
        if *points > MAX_PROFILE_POINTS {
            return Err(feature_corrupt(
                origin,
                name,
                tr!(
                    "proj-plugin-body-profile-too-big",
                    max = MAX_PROFILE_POINTS.to_string()
                ),
            ));
        }
        segments.push(match s {
            SegmentDto::Linie { bis } => Segment::Line { to: pt(*bis)? },
            SegmentDto::Bogen { mitte, winkel } => Segment::Arc {
                center: pt(*mitte)?,
                sweep: n(*winkel)?,
            },
        });
    }
    Ok(ProfileLoop {
        start: pt(d.start)?,
        segments,
    })
}

fn plugin_profile_from(origin: &str, name: &str, d: &ProfilDto) -> Result<Profile> {
    // Der Zähler gilt für das ganze Profil: auch die Löcher sind begrenzt.
    plugin_profile_counted(origin, name, d, &mut 0)
}

/// Liest ein Profil; `points` zählt weiter (beim Verbund über alle Schritte, wie beim
/// Plug-in-Weg).
fn plugin_profile_counted(
    origin: &str,
    name: &str,
    d: &ProfilDto,
    points: &mut usize,
) -> Result<Profile> {
    let outer = plugin_loop_from(origin, name, &d.aussen, points)?;
    let holes = d
        .loecher
        .iter()
        .map(|l| plugin_loop_from(origin, name, l, points))
        .collect::<Result<Vec<_>>>()?;
    Ok(Profile { outer, holes })
}

/// Liest einen Plug-in-Körper mit den Grenzen des Dokuments (Name, Ordner, Bemerkung, `params`,
/// Profilpunkte). Verweise auf Form und Netz prüft `decode_version` gegen die Tabellen.
fn plugin_body_from(origin: &str, name: &str, d: &PluginKoerperDto) -> Result<PluginBody> {
    let bad = |msg: String| feature_corrupt(origin, name, msg);
    let n = |x: f64| {
        num(
            origin,
            &|| field_label(name, tr!("proj-l-plugin-recipe")),
            x,
        )
    };
    let v = |x: V3| {
        dv3(
            origin,
            &|| field_label(name, tr!("proj-l-plugin-recipe")),
            x,
        )
    };
    let frame = |f: &FrameDto| -> Result<Frame> {
        Ok(Frame {
            origin: v(f.ursprung)?,
            x: v(f.x)?,
            y: v(f.y)?,
            z: v(f.z)?,
        })
    };
    let quat = |q: [f64; 4]| -> Result<DQuat> {
        Ok(DQuat::from_xyzw(n(q[0])?, n(q[1])?, n(q[2])?, n(q[3])?))
    };
    // Länge von `params` aus dem Text, ohne zu dekodieren.
    let params_len = base64::decoded_len(&d.params).map_err(|e| bad(e.to_string()))?;
    check_props(
        name,
        d.ordner.as_deref(),
        d.bemerkung.as_deref(),
        params_len,
    )
    .map_err(|e| bad(e.to_string()))?;
    if d.besitzer.trim().is_empty() {
        return Err(bad(tr!("proj-plugin-body-owner-bad")));
    }
    let params = base64::decode(&d.params).map_err(|e| bad(e.to_string()))?;
    let recipe = match &d.anleitung {
        AnleitungDto::Extrudieren {
            ebene,
            profil,
            tiefe,
            richtung,
        } => PluginRecipe::Extrude {
            frame: frame(ebene)?,
            profile: plugin_profile_from(origin, name, profil)?,
            depth: n(*tiefe)?,
            direction: match richtung.as_str() {
                "einseitig" => ExtrudeDirection::OneSide,
                "symmetrisch" => ExtrudeDirection::Symmetric,
                "umgekehrt" => ExtrudeDirection::Reverse,
                other => {
                    return Err(bad(tr!("proj-plugin-body-bad-direction", text = other)));
                }
            },
        },
        AnleitungDto::Drehen {
            ebene,
            profil,
            achse,
            winkel,
        } => PluginRecipe::Revolve {
            frame: frame(ebene)?,
            profile: plugin_profile_from(origin, name, profil)?,
            axis: (
                DVec2::new(n(achse[0])?, n(achse[1])?),
                DVec2::new(n(achse[2])?, n(achse[3])?),
            ),
            angle_deg: n(*winkel)?,
        },
        AnleitungDto::Step {
            form,
            drehung,
            versatz,
        } => PluginRecipe::Step {
            shape: StepShapeId(*form),
            rotation: quat(*drehung)?,
            offset: v(*versatz)?,
        },
        AnleitungDto::Netz {
            netz,
            drehung,
            versatz,
        } => PluginRecipe::Mesh {
            mesh: MeshId(*netz),
            rotation: quat(*drehung)?,
            offset: v(*versatz)?,
        },
        AnleitungDto::Verbund { schritte } => {
            PluginRecipe::Compound(compound_from(origin, name, schritte)?)
        }
    };
    // Eine Lage des Nutzers gibt es nur an einem Netz (Ruling 20).
    let user_pose = match &d.nutzer_lage {
        None => None,
        Some(_) if !matches!(recipe, PluginRecipe::Mesh { .. }) => {
            return Err(bad(tr!("proj-plugin-body-pose-not-mesh")));
        }
        Some(l) => Some(UserPose {
            offset: v(l.versatz)?,
            rotation: quat(l.drehung)?,
        }),
    };
    Ok(PluginBody {
        owner: d.besitzer.clone(),
        owner_name: d.besitzer_name.clone(),
        recipe,
        color: d.farbe,
        folder: d.ordner.clone(),
        note: d.bemerkung.clone(),
        user_set: UserSet {
            name: d.vom_nutzer.name,
            color: d.vom_nutzer.farbe,
            folder: d.vom_nutzer.ordner,
            note: d.vom_nutzer.bemerkung,
        },
        params: Arc::from(params),
        user_pose,
    })
}

// ---- Verbund-Körper (Format 33) -----------------------------------------------------------

/// Richtung einer Extrusion in der Datei (wie bei `extrudieren` der einfachen Anleitung).
fn compound_direction_to(d: pc::Direction) -> String {
    match d {
        pc::Direction::OneSide => "einseitig",
        pc::Direction::Symmetric => "symmetrisch",
        pc::Direction::Reverse => "umgekehrt",
    }
    .to_string()
}

fn face_pick_to(p: &pc::FacePick) -> FlaechenwahlDto {
    FlaechenwahlDto {
        schluessel: p.key.clone(),
        kopie: p.instance,
        flaeche: match p.face {
            pc::FaceKind::Top => FlaechenartDto::Deckel,
            pc::FaceKind::Bottom => FlaechenartDto::Boden,
            pc::FaceKind::Side(nr) => FlaechenartDto::Wand { nr },
            pc::FaceKind::HoleSide(loch, wand) => FlaechenartDto::LochWand { loch, wand },
            pc::FaceKind::AllSides => FlaechenartDto::AlleWaende,
            pc::FaceKind::Any => FlaechenartDto::Beliebig,
        },
    }
}

fn edges_to(edges: &[pc::EdgePick]) -> Vec<KantenwahlDto> {
    edges
        .iter()
        .map(|e| KantenwahlDto {
            a: face_pick_to(&e.a),
            b: face_pick_to(&e.b),
        })
        .collect()
}

/// Verbund als Anleitung `verbund`; jeder Fall der Schnittstelle hat sein Gegenstück.
fn compound_to(r: &pc::CompoundRecipe) -> Result<AnleitungDto> {
    let schritte = r
        .steps
        .iter()
        .map(|step| {
            Ok(match step {
                pc::Step::Shape(s) => SchrittDto::Form {
                    schluessel: s.key.clone(),
                    op: match s.op {
                        pc::StepOp::New => "neu",
                        pc::StepOp::Join => "verbinden",
                        pc::StepOp::Cut => "ausschneiden",
                        pc::StepOp::Intersect => "schnittmenge",
                    }
                    .to_string(),
                    form: Box::new(match &s.shape {
                        pc::Shape::Extrude {
                            frame,
                            profile,
                            depth,
                            direction,
                            taper_deg,
                        } => FormDto::Extrudieren {
                            ebene: frame_to(frame),
                            profil: profile_to(profile)?,
                            tiefe: *depth,
                            richtung: compound_direction_to(*direction),
                            verjuengung: *taper_deg,
                        },
                        pc::Shape::Revolve {
                            frame,
                            profile,
                            axis,
                            angle_deg,
                        } => FormDto::Drehen {
                            ebene: frame_to(frame),
                            profil: profile_to(profile)?,
                            achse: [axis.0.x, axis.0.y, axis.1.x, axis.1.y],
                            winkel: *angle_deg,
                        },
                    }),
                    kopien: match &s.copies {
                        pc::Copies::Once => KopienDto::Einmal,
                        pc::Copies::Grid {
                            count1,
                            count2,
                            step1,
                            step2,
                        } => KopienDto::Raster {
                            anzahl1: *count1,
                            anzahl2: *count2,
                            abstand1: *step1,
                            abstand2: *step2,
                        },
                        pc::Copies::At(list) => KopienDto::An {
                            punkte: list.iter().map(|p| v3(*p)).collect(),
                        },
                    },
                },
                pc::Step::Fillet(b) => SchrittDto::Verrunden {
                    schluessel: b.key.clone(),
                    kanten: edges_to(&b.edges),
                    groesse: b.size,
                },
                pc::Step::Chamfer(b) => SchrittDto::Fase {
                    schluessel: b.key.clone(),
                    kanten: edges_to(&b.edges),
                    groesse: b.size,
                },
            })
        })
        .collect::<Result<_>>()?;
    Ok(AnleitungDto::Verbund { schritte })
}

fn face_pick_from(d: &FlaechenwahlDto) -> pc::FacePick {
    pc::FacePick {
        key: d.schluessel.clone(),
        instance: d.kopie,
        face: match d.flaeche {
            FlaechenartDto::Deckel => pc::FaceKind::Top,
            FlaechenartDto::Boden => pc::FaceKind::Bottom,
            FlaechenartDto::Wand { nr } => pc::FaceKind::Side(nr),
            FlaechenartDto::LochWand { loch, wand } => pc::FaceKind::HoleSide(loch, wand),
            FlaechenartDto::AlleWaende => pc::FaceKind::AllSides,
            FlaechenartDto::Beliebig => pc::FaceKind::Any,
        },
    }
}

fn edges_from(kanten: &[KantenwahlDto]) -> Vec<pc::EdgePick> {
    kanten
        .iter()
        .map(|k| pc::EdgePick {
            a: face_pick_from(&k.a),
            b: face_pick_from(&k.b),
        })
        .collect()
}

/// Liest einen Verbund. Jede Zahl liegt im Bereich der Datei, die Profilpunkte zählen über alle
/// Schritte; danach prüft [`check_compound_recipe`] dieselben Grenzen wie der Plug-in-Weg
/// (Aufbau, Kopien, Kantenwahlen, Verjüngung, geschlossene Konturen), bevor etwas gebaut wird.
fn compound_from(origin: &str, name: &str, schritte: &[SchrittDto]) -> Result<pc::CompoundRecipe> {
    let bad = |msg: String| feature_corrupt(origin, name, msg);
    let what = || field_label(name, tr!("proj-l-plugin-recipe"));
    let n = |x: f64| num(origin, &what, x);
    let v = |x: V3| dv3(origin, &what, x);
    let frame = |f: &FrameDto| -> Result<Frame> {
        Ok(Frame {
            origin: v(f.ursprung)?,
            x: v(f.x)?,
            y: v(f.y)?,
            z: v(f.z)?,
        })
    };
    let mut points = 0usize;
    let mut steps = Vec::with_capacity(schritte.len().min(pc::MAX_STEPS + 1));
    for d in schritte {
        steps.push(match d {
            SchrittDto::Form {
                schluessel,
                op,
                form,
                kopien,
            } => pc::Step::Shape(pc::ShapeStep {
                key: schluessel.clone(),
                op: match op.as_str() {
                    "neu" => pc::StepOp::New,
                    "verbinden" => pc::StepOp::Join,
                    "ausschneiden" => pc::StepOp::Cut,
                    "schnittmenge" => pc::StepOp::Intersect,
                    other => return Err(bad(tr!("proj-plugin-body-bad-op", text = other))),
                },
                shape: match &**form {
                    FormDto::Extrudieren {
                        ebene,
                        profil,
                        tiefe,
                        richtung,
                        verjuengung,
                    } => pc::Shape::Extrude {
                        frame: frame(ebene)?,
                        profile: plugin_profile_counted(origin, name, profil, &mut points)?,
                        depth: n(*tiefe)?,
                        direction: match richtung.as_str() {
                            "einseitig" => pc::Direction::OneSide,
                            "symmetrisch" => pc::Direction::Symmetric,
                            "umgekehrt" => pc::Direction::Reverse,
                            other => {
                                return Err(bad(tr!(
                                    "proj-plugin-body-bad-direction",
                                    text = other
                                )));
                            }
                        },
                        taper_deg: n(*verjuengung)?,
                    },
                    FormDto::Drehen {
                        ebene,
                        profil,
                        achse,
                        winkel,
                    } => pc::Shape::Revolve {
                        frame: frame(ebene)?,
                        profile: plugin_profile_counted(origin, name, profil, &mut points)?,
                        axis: (
                            DVec2::new(n(achse[0])?, n(achse[1])?),
                            DVec2::new(n(achse[2])?, n(achse[3])?),
                        ),
                        angle_deg: n(*winkel)?,
                    },
                },
                copies: match kopien {
                    KopienDto::Einmal => pc::Copies::Once,
                    KopienDto::Raster {
                        anzahl1,
                        anzahl2,
                        abstand1,
                        abstand2,
                    } => pc::Copies::Grid {
                        count1: *anzahl1,
                        count2: *anzahl2,
                        step1: n(*abstand1)?,
                        step2: n(*abstand2)?,
                    },
                    KopienDto::An { punkte } => {
                        pc::Copies::At(punkte.iter().map(|p| v(*p)).collect::<Result<_>>()?)
                    }
                },
            }),
            SchrittDto::Verrunden {
                schluessel,
                kanten,
                groesse,
            } => pc::Step::Fillet(pc::BlendStep {
                key: schluessel.clone(),
                edges: edges_from(kanten),
                size: n(*groesse)?,
            }),
            SchrittDto::Fase {
                schluessel,
                kanten,
                groesse,
            } => pc::Step::Chamfer(pc::BlendStep {
                key: schluessel.clone(),
                edges: edges_from(kanten),
                size: n(*groesse)?,
            }),
        });
    }
    let r = pc::CompoundRecipe { steps };
    check_compound_recipe(&r).map_err(|e| bad(e.to_string()))?;
    Ok(r)
}

// ---- Leinwände und Bilder (Format 19) ---------------------------------------------------

fn canvas_to(c: &CanvasFeature) -> LeinwandDto {
    LeinwandDto {
        bild: c.image.0,
        lage: base_to(&match &c.base {
            CanvasBase::Standard(p) => PlaneBase::Standard(*p),
            CanvasBase::Face(r) => PlaneBase::Face(r.clone()),
            CanvasBase::Plane(id) => PlaneBase::Plane(*id),
            CanvasBase::Ucs(id, p) => PlaneBase::Ucs(*id, *p),
        }),
        versatz: c.offset.to_array(),
        winkel: c.angle,
        massstab: c.scale.to_array(),
        spiegeln_waagerecht: c.flip_h,
        spiegeln_senkrecht: c.flip_v,
        deckkraft: c.opacity,
        durch_objekte: c.display_through,
        auswaehlbar: c.selectable,
        letzte_lage: c.last_base.as_ref().map(frame_to),
    }
}

/// Liest eine Leinwand. Zahlen werden wie überall geprüft (endlich, im Rechenbereich); ob
/// Maßstab, Winkel und Deckkraft passen, prüft das Dokument beim Rechnen (wie bei Netz-Körpern:
/// Die Leinwand bekommt dann den Fehlerstatus).
fn canvas_from(origin: &str, name: &str, d: &LeinwandDto) -> Result<CanvasFeature> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    let v = |label: Label, x: V3| dv3(origin, &|| field_label(name, label()), x);
    let last_base = match &d.letzte_lage {
        Some(f) => Some(Frame {
            origin: v(|| tr!("proj-l-origin"), f.ursprung)?,
            x: v(|| tr!("proj-l-x-axis"), f.x)?,
            y: v(|| tr!("proj-l-y-axis"), f.y)?,
            z: v(|| tr!("proj-l-z-axis"), f.z)?,
        }),
        None => None,
    };
    Ok(CanvasFeature {
        image: ImageId(d.bild),
        base: match base_from(origin, name, &d.lage)? {
            PlaneBase::Standard(p) => CanvasBase::Standard(p),
            PlaneBase::Face(r) => CanvasBase::Face(r),
            PlaneBase::Plane(id) => CanvasBase::Plane(id),
            PlaneBase::Ucs(id, p) => CanvasBase::Ucs(id, p),
        },
        offset: DVec2::new(
            n(|| tr!("proj-l-position"), d.versatz[0])?,
            n(|| tr!("proj-l-position"), d.versatz[1])?,
        ),
        angle: n(|| tr!("proj-l-rotation"), d.winkel)?,
        scale: DVec2::new(
            n(|| tr!("proj-l-scale"), d.massstab[0])?,
            n(|| tr!("proj-l-scale"), d.massstab[1])?,
        ),
        flip_h: d.spiegeln_waagerecht,
        flip_v: d.spiegeln_senkrecht,
        opacity: d.deckkraft,
        display_through: d.durch_objekte,
        selectable: d.auswaehlbar,
        last_base,
    })
}

fn image_format_name(f: ImageFormat) -> &'static str {
    match f {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpeg",
        ImageFormat::Tiff => "tiff",
    }
}

/// Bilder für die Datei, aufsteigend nach Kennung. Vorher die Gesamtgrenze, damit ein zu großes
/// Dokument eine klare Meldung bekommt und nicht erst riesige Texte entstehen.
fn images_to(s: &Snapshot) -> Result<Vec<ImageDto>> {
    images_to_limited(s, MAX_IMAGES_BYTES)
}

/// Wie [`images_to`] mit eigener Gesamtgrenze (Tests ohne riesige Bilder).
fn images_to_limited(s: &Snapshot, max: u64) -> Result<Vec<ImageDto>> {
    let total = s
        .images
        .values()
        .fold(0u64, |sum, i| sum.saturating_add(i.bytes.len() as u64));
    if total > max {
        let mb = |b: u64| (b / (1024 * 1024)).to_string();
        return Err(ProjectError::Invalid(tr!(
            "proj-images-too-large-to-save",
            size = mb(total),
            max = mb(max)
        )));
    }
    Ok(s.images
        .iter()
        .map(|(id, i)| ImageDto {
            id: id.0,
            format: image_format_name(i.format).into(),
            daten: base64::encode(&i.bytes),
        })
        .collect())
}

/// Liest die Bilder einer Datei. Vor dem Dekodieren wird die Länge (einzeln und in Summe)
/// gegen die Grenzen geprüft; danach prüft `probe_image` Format, Inhalt und Kantenlänge. Maße
/// und Prüfsumme kommen aus den Bytes, nicht aus der Datei.
fn images_from(origin: &str, list: &[ImageDto]) -> Result<BTreeMap<ImageId, Arc<CanvasImage>>> {
    images_from_limited(origin, list, MAX_IMAGES_BYTES)
}

/// Wie [`images_from`] mit eigener Gesamtgrenze (Tests ohne riesige Bilder).
fn images_from_limited(
    origin: &str,
    list: &[ImageDto],
    max: u64,
) -> Result<BTreeMap<ImageId, Arc<CanvasImage>>> {
    let mut total: u64 = 0;
    let mut out = BTreeMap::new();
    for d in list {
        let bad = |m: &str| {
            ProjectError::corrupt(
                origin,
                tr!("proj-ctx-image", id = d.id.to_string(), msg = m),
            )
        };
        if d.id == 0 {
            return Err(bad(&tr!("proj-bad-id")));
        }
        let format = match d.format.as_str() {
            "png" => ImageFormat::Png,
            "jpeg" => ImageFormat::Jpeg,
            "tiff" => ImageFormat::Tiff,
            other => {
                return Err(bad(&tr!(
                    "proj-unknown-image-format",
                    value = quoted(other)
                )));
            }
        };
        let len = base64::decoded_len(&d.daten).map_err(|e| bad(&e.to_string()))? as u64;
        if len > MAX_IMAGE_BYTES {
            return Err(bad(&tr!("proj-image-too-big")));
        }
        total = total.saturating_add(len);
        if total > max {
            return Err(bad(&tr!("proj-images-too-big")));
        }
        let bytes = base64::decode(&d.daten).map_err(|e| bad(&e.to_string()))?;
        // Die Endung zum Format in der Datei: `probe_image` lehnt ab, wenn der Inhalt ein
        // anderes Format ist.
        let info = probe_image(image_format_name(format), &bytes).map_err(|e| match e {
            ExchangeError::ImageWrongExtension => bad(&tr!(
                "proj-image-format-mismatch",
                format = image_format_name(format)
            )),
            other => bad(&other.to_string()),
        })?;
        let img = CanvasImage {
            hash: image_hash(&bytes),
            bytes: Arc::from(bytes),
            format: info.format,
            width: info.width,
            height: info.height,
        };
        if out.insert(ImageId(d.id), Arc::new(img)).is_some() {
            return Err(bad(&tr!("proj-duplicate-id")));
        }
    }
    Ok(out)
}

// ---- Ebenen und Projektionen (Format 16) ------------------------------------------------

fn base_to(b: &PlaneBase) -> PlaneDto {
    match b {
        PlaneBase::Standard(p) => PlaneDto::Standard {
            ebene: plane_name(*p).into(),
        },
        PlaneBase::Face(r) => PlaneDto::Flaeche {
            flaeche: face_to(r),
        },
        PlaneBase::Plane(id) => PlaneDto::Ebene { feature: id.0 },
        PlaneBase::Ucs(id, p) => PlaneDto::BksEbene {
            bks: id.0,
            ebene: plane_name(*p).into(),
        },
    }
}

/// Fehler „beschädigt“ mit dem Feature `name` im Text.
fn feature_corrupt(origin: &str, name: &str, msg: String) -> ProjectError {
    ProjectError::corrupt(origin, tr!("proj-ctx-feature", name = name, msg = msg))
}

/// Ebene XY, XZ oder YZ aus ihrem Namen (Gegenstück zu [`plane_name`]).
fn plane_from_name(origin: &str, name: &str, value: &str) -> Result<StandardPlane> {
    match value {
        "xy" => Ok(StandardPlane::XY),
        "xz" => Ok(StandardPlane::XZ),
        "yz" => Ok(StandardPlane::YZ),
        other => Err(feature_corrupt(
            origin,
            name,
            tr!("proj-unknown-plane", value = quoted(other)),
        )),
    }
}

/// Achse X, Y oder Z aus ihrem Namen (Gegenstück zu [`axis_name`]).
fn axis_from_name(origin: &str, name: &str, value: &str) -> Result<StdAxis> {
    match value {
        "x" => Ok(StdAxis::X),
        "y" => Ok(StdAxis::Y),
        "z" => Ok(StdAxis::Z),
        other => Err(feature_corrupt(
            origin,
            name,
            tr!("proj-unknown-axis", value = quoted(other)),
        )),
    }
}

fn base_from(origin: &str, name: &str, d: &PlaneDto) -> Result<PlaneBase> {
    Ok(match d {
        PlaneDto::Standard { ebene } => PlaneBase::Standard(plane_from_name(origin, name, ebene)?),
        PlaneDto::Flaeche { flaeche } => PlaneBase::Face(face_from(origin, name, flaeche)?),
        PlaneDto::Ebene { feature } => PlaneBase::Plane(FeatureId(*feature)),
        PlaneDto::BksEbene { bks, ebene } => {
            PlaneBase::Ucs(FeatureId(*bks), plane_from_name(origin, name, ebene)?)
        }
    })
}

fn copy_to(c: &EdgeCopy) -> EdgeCopyDto {
    let mut d = EdgeCopyDto {
        kurve: c.curve().map(|id| id.index()),
        punkt: c.point().map(|id| id.index()),
        stueck: c.piece,
        stuecke: c.of,
        kante: None,
        schnitt: None,
        silhouette: None,
        einbezug: None,
        skizzenkurve: None,
        auf_flaeche: None,
        schnittkurve: None,
        drehprofil: None,
        isokurve: None,
        projizierte_achse: None,
        projizierter_punkt: None,
    };
    match &c.source {
        CopySource::Edge(e) => d.kante = Some(edge_to(e)),
        CopySource::Section { face, index } => {
            d.schnitt = Some(FaceIndexDto {
                flaeche: face_to(face),
                index: *index,
            });
        }
        CopySource::Silhouette { face, index } => {
            d.silhouette = Some(FaceIndexDto {
                flaeche: face_to(face),
                index: *index,
            });
        }
        CopySource::Include(r) => d.einbezug = Some(include_to(r)),
        CopySource::Projected(r) if r.is_point() => d.projizierter_punkt = Some(include_to(r)),
        CopySource::Projected(r) => d.projizierte_achse = Some(include_to(r)),
        CopySource::SketchCurve { sketch, curve } => {
            d.skizzenkurve = Some(SkizzenkurveDto {
                skizze: sketch.0,
                kurve: curve.index(),
            });
        }
        CopySource::OnSurface(p) => d.auf_flaeche = Some(on_surface_to(p)),
        CopySource::Intersection(p) => d.schnittkurve = Some(intersection_to(p)),
        CopySource::SpunProfile(p) => d.drehprofil = Some(spun_to(p)),
        CopySource::Isoparametric {
            face,
            direction,
            value,
        } => {
            d.isokurve = Some(IsokurveDto {
                flaeche: face_to(face),
                richtung: match direction {
                    IsoDirection::U => "u",
                    IsoDirection::V => "v",
                }
                .into(),
                anteil: *value,
            });
        }
    }
    d
}

fn axis_ref_to(a: &AxisRef) -> AchseDto {
    match a {
        AxisRef::Standard(a) => AchseDto::Standard {
            achse: axis_name(*a).into(),
        },
        AxisRef::Edge(e) => AchseDto::Kante { kante: edge_to(e) },
        AxisRef::SketchLine { sketch, curve } => AchseDto::Skizzenlinie {
            skizze: sketch.0,
            kurve: curve.index(),
        },
        AxisRef::Construction(id) => AchseDto::Konstruktionsachse { achse: id.0 },
        AxisRef::Ucs(id, a) => AchseDto::BksAchse {
            bks: id.0,
            achse: axis_name(*a).into(),
        },
    }
}

fn axis_ref_from(origin: &str, name: &str, d: &AchseDto) -> Result<AxisRef> {
    Ok(match d {
        AchseDto::Standard { achse } => AxisRef::Standard(axis_from_name(origin, name, achse)?),
        AchseDto::BksAchse { bks, achse } => {
            AxisRef::Ucs(FeatureId(*bks), axis_from_name(origin, name, achse)?)
        }
        AchseDto::Kante { kante } => AxisRef::Edge(edge_from(origin, name, kante)?),
        AchseDto::Skizzenlinie { skizze, kurve } => AxisRef::SketchLine {
            sketch: FeatureId(*skizze),
            curve: CurveId::from_index(sketch_index(origin, name, *kurve)?),
        },
        AchseDto::Konstruktionsachse { achse } => AxisRef::Construction(FeatureId(*achse)),
        // Die Achse einer Zylinderfläche gibt es nur bei den Drehoptionen.
        AchseDto::Zylinderflaeche { .. } => {
            return Err(feature_corrupt(
                origin,
                name,
                tr!("proj-unknown-axis", value = quoted("zylinderflaeche")),
            ));
        }
    })
}

fn spun_to(p: &SpunSpec) -> DrehprofilDto {
    DrehprofilDto {
        auswahl: match &p.selection {
            SpunSelection::Bodies(b) => DrehauswahlDto::Koerper {
                koerper: b.iter().map(body_to).collect(),
            },
            SpunSelection::Elements(e) => DrehauswahlDto::Elemente {
                elemente: e.iter().map(curve_source_to).collect(),
            },
        },
        achse: match &p.axis {
            SpunAxis::Own(c) => DrehachseDto::Eigene { kurve: c.index() },
            SpunAxis::Ref(a) => DrehachseDto::Bezug {
                achse: axis_ref_to(a),
            },
        },
        toleranz: p.tolerance,
        umkehren: p.flip,
        achse_projiziert: p.project,
    }
}

/// Liest ein Drehprofil (ab Format 22); die Toleranz muss positiv und endlich sein.
fn spun_from(origin: &str, name: &str, d: &DrehprofilDto) -> Result<SpunSpec> {
    let selection = match &d.auswahl {
        DrehauswahlDto::Koerper { koerper } => {
            check_len(origin, &|| tr!("proj-l-edge-copies"), koerper.len())?;
            SpunSelection::Bodies(koerper.iter().map(body_from).collect())
        }
        DrehauswahlDto::Elemente { elemente } => {
            check_len(origin, &|| tr!("proj-l-edge-copies"), elemente.len())?;
            SpunSelection::Elements(
                elemente
                    .iter()
                    .map(|s| curve_source_from(origin, name, s))
                    .collect::<Result<Vec<_>>>()?,
            )
        }
    };
    let axis = match &d.achse {
        DrehachseDto::Eigene { kurve } => {
            SpunAxis::Own(CurveId::from_index(sketch_index(origin, name, *kurve)?))
        }
        DrehachseDto::Bezug { achse } => SpunAxis::Ref(axis_ref_from(origin, name, achse)?),
    };
    let tolerance = num(
        origin,
        &|| field_label(name, tr!("proj-l-tolerance")),
        d.toleranz,
    )?;
    if tolerance <= 0.0 {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-number-invalid",
                what = field_label(name, tr!("proj-l-tolerance"))
            ),
        ));
    }
    Ok(SpunSpec {
        selection,
        axis,
        tolerance,
        flip: d.umkehren,
        project: d.achse_projiziert,
    })
}

/// Liest eine Isokurve (ab Format 22): Richtung `u` oder `v`, Anteil endlich in 0–1.
fn iso_from(origin: &str, name: &str, d: &IsokurveDto) -> Result<CopySource> {
    let direction = match d.richtung.as_str() {
        "u" => IsoDirection::U,
        "v" => IsoDirection::V,
        other => {
            return Err(feature_corrupt(
                origin,
                name,
                tr!("proj-unknown-iso-direction", value = quoted(other)),
            ));
        }
    };
    if !(d.anteil.is_finite() && (0.0..=1.0).contains(&d.anteil)) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-number-invalid",
                what = field_label(name, tr!("proj-l-iso-share"))
            ),
        ));
    }
    Ok(CopySource::Isoparametric {
        face: face_from(origin, name, &d.flaeche)?,
        direction,
        value: d.anteil,
    })
}

fn axis_name(a: StdAxis) -> &'static str {
    match a {
        StdAxis::X => "x",
        StdAxis::Y => "y",
        StdAxis::Z => "z",
    }
}

fn include_to(r: &IncludeRef) -> EinbezugDto {
    match r {
        IncludeRef::Edge(e) => EinbezugDto::Kante { kante: edge_to(e) },
        IncludeRef::FaceBoundary(f) => EinbezugDto::Flaechenrand {
            flaeche: face_to(f),
        },
        IncludeRef::Vertex(v) => EinbezugDto::Ecke {
            kante: edge_to(&v.edge),
            ende: v.end,
        },
        IncludeRef::Plane(p) => EinbezugDto::Ebene {
            ebene: match p {
                PlaneId::Standard(s) => base_to(&PlaneBase::Standard(*s)),
                PlaneId::Feature(id) => base_to(&PlaneBase::Plane(*id)),
                PlaneId::Ucs(id, p) => base_to(&PlaneBase::Ucs(*id, *p)),
            },
        },
        IncludeRef::Axis(a) => EinbezugDto::Achse {
            achse: axis_name(*a).into(),
        },
        IncludeRef::UcsAxis(id, a) => EinbezugDto::BksAchse {
            bks: id.0,
            achse: axis_name(*a).into(),
        },
        IncludeRef::UcsOrigin(id) => EinbezugDto::BksUrsprung { bks: id.0 },
        IncludeRef::ConstructionPoint(id) => EinbezugDto::Konstruktionspunkt { feature: id.0 },
        IncludeRef::ConstructionAxis(id) => EinbezugDto::Konstruktionsachse { feature: id.0 },
        IncludeRef::Origin => EinbezugDto::Ursprung,
        IncludeRef::SketchCurve { sketch, curve } => EinbezugDto::Skizzenkurve {
            skizze: sketch.0,
            kurve: curve.index(),
        },
    }
}

fn include_from(origin: &str, name: &str, d: &EinbezugDto) -> Result<IncludeRef> {
    Ok(match d {
        EinbezugDto::Kante { kante } => IncludeRef::Edge(edge_from(origin, name, kante)?),
        EinbezugDto::Flaechenrand { flaeche } => {
            IncludeRef::FaceBoundary(face_from(origin, name, flaeche)?)
        }
        EinbezugDto::Ecke { kante, ende } => IncludeRef::Vertex(VertexRef {
            edge: edge_from(origin, name, kante)?,
            end: *ende,
        }),
        EinbezugDto::Ebene { ebene } => IncludeRef::Plane(match base_from(origin, name, ebene)? {
            PlaneBase::Standard(s) => PlaneId::Standard(s),
            PlaneBase::Plane(id) => PlaneId::Feature(id),
            PlaneBase::Ucs(id, p) => PlaneId::Ucs(id, p),
            // Eine Fläche ist keine Ebene zum Einbeziehen (dafür gibt es den Flächenrand).
            PlaneBase::Face(_) => {
                return Err(feature_corrupt(origin, name, tr!("proj-copy-source-count")));
            }
        }),
        EinbezugDto::Achse { achse } => IncludeRef::Axis(axis_from_name(origin, name, achse)?),
        EinbezugDto::BksAchse { bks, achse } => {
            IncludeRef::UcsAxis(FeatureId(*bks), axis_from_name(origin, name, achse)?)
        }
        EinbezugDto::BksUrsprung { bks } => IncludeRef::UcsOrigin(FeatureId(*bks)),
        EinbezugDto::Konstruktionspunkt { feature } => {
            IncludeRef::ConstructionPoint(FeatureId(*feature))
        }
        EinbezugDto::Konstruktionsachse { feature } => {
            IncludeRef::ConstructionAxis(FeatureId(*feature))
        }
        EinbezugDto::Ursprung => IncludeRef::Origin,
        EinbezugDto::Skizzenkurve { skizze, kurve } => IncludeRef::SketchCurve {
            sketch: FeatureId(*skizze),
            curve: CurveId::from_index(sketch_index(origin, name, *kurve)?),
        },
    })
}

fn curve_source_to(s: &CurveSource) -> KurvenquelleDto {
    match s {
        CurveSource::SketchCurve { sketch, curve } => KurvenquelleDto::Skizzenkurve {
            skizze: sketch.0,
            kurve: curve.index(),
        },
        CurveSource::Edge(e) => KurvenquelleDto::Kante { kante: edge_to(e) },
        CurveSource::Vertex(v) => KurvenquelleDto::Ecke {
            kante: edge_to(&v.edge),
            ende: v.end,
        },
        CurveSource::ConstructionPoint(id) => KurvenquelleDto::Konstruktionspunkt { feature: id.0 },
        CurveSource::UcsOrigin(id) => KurvenquelleDto::BksUrsprung { bks: id.0 },
        CurveSource::ConstructionAxis(id) => KurvenquelleDto::Konstruktionsachse { feature: id.0 },
        CurveSource::OriginAxis(a) => KurvenquelleDto::Achse {
            achse: axis_name(*a).into(),
        },
        CurveSource::UcsAxis(id, a) => KurvenquelleDto::BksAchse {
            bks: id.0,
            achse: axis_name(*a).into(),
        },
    }
}

fn curve_source_from(origin: &str, name: &str, s: &KurvenquelleDto) -> Result<CurveSource> {
    Ok(match s {
        KurvenquelleDto::Skizzenkurve { skizze, kurve } => CurveSource::SketchCurve {
            sketch: FeatureId(*skizze),
            curve: CurveId::from_index(sketch_index(origin, name, *kurve)?),
        },
        KurvenquelleDto::Kante { kante } => CurveSource::Edge(edge_from(origin, name, kante)?),
        KurvenquelleDto::Ecke { kante, ende } => CurveSource::Vertex(VertexRef {
            edge: edge_from(origin, name, kante)?,
            end: *ende,
        }),
        KurvenquelleDto::Konstruktionspunkt { feature } => {
            CurveSource::ConstructionPoint(FeatureId(*feature))
        }
        KurvenquelleDto::BksUrsprung { bks } => CurveSource::UcsOrigin(FeatureId(*bks)),
        KurvenquelleDto::Konstruktionsachse { feature } => {
            CurveSource::ConstructionAxis(FeatureId(*feature))
        }
        KurvenquelleDto::Achse { achse } => {
            CurveSource::OriginAxis(axis_from_name(origin, name, achse)?)
        }
        KurvenquelleDto::BksAchse { bks, achse } => {
            CurveSource::UcsAxis(FeatureId(*bks), axis_from_name(origin, name, achse)?)
        }
    })
}

/// Liest eine Ebene als Ziel; eine Körperfläche steht als `flaeche`, nicht als Ebene.
fn plane_id_from(origin: &str, name: &str, ebene: &PlaneDto) -> Result<PlaneId> {
    match base_from(origin, name, ebene)? {
        PlaneBase::Standard(s) => Ok(PlaneId::Standard(s)),
        PlaneBase::Plane(id) => Ok(PlaneId::Feature(id)),
        PlaneBase::Ucs(id, p) => Ok(PlaneId::Ucs(id, p)),
        PlaneBase::Face(_) => Err(feature_corrupt(origin, name, tr!("proj-copy-source-count"))),
    }
}

fn plane_id_to(p: &PlaneId) -> PlaneDto {
    match p {
        PlaneId::Standard(s) => base_to(&PlaneBase::Standard(*s)),
        PlaneId::Feature(id) => base_to(&PlaneBase::Plane(*id)),
        PlaneId::Ucs(id, p) => base_to(&PlaneBase::Ucs(*id, *p)),
    }
}

fn intersection_to(p: &IntersectionSpec) -> SchnittkurveDto {
    SchnittkurveDto {
        kurven: p.curves.iter().map(curve_source_to).collect(),
        ziele: p
            .targets
            .iter()
            .map(|t| match t {
                IntersectTarget::Face(r) => SchnittzielDto::Flaeche {
                    flaeche: face_to(r),
                },
                IntersectTarget::Plane(p) => SchnittzielDto::Ebene {
                    ebene: plane_id_to(p),
                },
                IntersectTarget::SketchCurve { sketch, curve } => SchnittzielDto::Skizzenkurve {
                    skizze: sketch.0,
                    kurve: curve.index(),
                },
            })
            .collect(),
    }
}

/// Liest die „Schnittkurve“ mit der Längengrenze der Listen.
fn intersection_from(origin: &str, name: &str, d: &SchnittkurveDto) -> Result<IntersectionSpec> {
    check_len(origin, &|| tr!("proj-l-edge-copies"), d.kurven.len())?;
    check_len(origin, &|| tr!("proj-l-edge-copies"), d.ziele.len())?;
    let curves = d
        .kurven
        .iter()
        .map(|s| curve_source_from(origin, name, s))
        .collect::<Result<Vec<_>>>()?;
    let targets = d
        .ziele
        .iter()
        .map(|t| {
            Ok(match t {
                SchnittzielDto::Flaeche { flaeche } => {
                    IntersectTarget::Face(face_from(origin, name, flaeche)?)
                }
                SchnittzielDto::Ebene { ebene } => {
                    IntersectTarget::Plane(plane_id_from(origin, name, ebene)?)
                }
                SchnittzielDto::Skizzenkurve { skizze, kurve } => IntersectTarget::SketchCurve {
                    sketch: FeatureId(*skizze),
                    curve: CurveId::from_index(sketch_index(origin, name, *kurve)?),
                },
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(IntersectionSpec { curves, targets })
}

fn on_surface_to(p: &SurfaceProjection) -> AufFlaecheDto {
    AufFlaecheDto {
        quellen: p.sources.iter().map(curve_source_to).collect(),
        flaechen: p
            .faces
            .iter()
            .map(|f| match f {
                FaceTarget::Face(r) => FlaechenzielDto::Flaeche {
                    flaeche: face_to(r),
                },
                FaceTarget::Plane(p) => FlaechenzielDto::Ebene {
                    ebene: plane_id_to(p),
                },
            })
            .collect(),
        art: match p.kind {
            ProjectType::ClosestPoint => ProjektionsartDto::NaechsterPunkt,
            ProjectType::AlongVector(d) => ProjektionsartDto::EntlangVektor { richtung: v3(d) },
        },
        achsen_exakt: p.exact,
    }
}

/// Liest „Auf Fläche projizieren“ mit der Längengrenze der Listen.
fn on_surface_from(origin: &str, name: &str, d: &AufFlaecheDto) -> Result<SurfaceProjection> {
    check_len(origin, &|| tr!("proj-l-edge-copies"), d.quellen.len())?;
    check_len(origin, &|| tr!("proj-l-edge-copies"), d.flaechen.len())?;
    let sources = d
        .quellen
        .iter()
        .map(|s| curve_source_from(origin, name, s))
        .collect::<Result<Vec<_>>>()?;
    let faces = d
        .flaechen
        .iter()
        .map(|f| {
            Ok(match f {
                FlaechenzielDto::Flaeche { flaeche } => {
                    FaceTarget::Face(face_from(origin, name, flaeche)?)
                }
                FlaechenzielDto::Ebene { ebene } => {
                    FaceTarget::Plane(plane_id_from(origin, name, ebene)?)
                }
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let kind = match &d.art {
        ProjektionsartDto::NaechsterPunkt => ProjectType::ClosestPoint,
        ProjektionsartDto::EntlangVektor { richtung } => ProjectType::AlongVector(dv3(
            origin,
            &|| field_label(name, tr!("proj-l-direction")),
            *richtung,
        )?),
    };
    Ok(SurfaceProjection {
        sources,
        faces,
        kind,
        exact: d.achsen_exakt,
    })
}

/// Liest eine Projektion; genau ein Ziel (`kurve` oder `punkt`) und genau eine Herkunft müssen
/// stehen.
fn copy_from(origin: &str, name: &str, d: &EdgeCopyDto) -> Result<EdgeCopy> {
    let corrupt = || feature_corrupt(origin, name, tr!("proj-copy-source-count"));
    let sources = [
        d.kante.is_some(),
        d.schnitt.is_some(),
        d.silhouette.is_some(),
        d.einbezug.is_some(),
        d.skizzenkurve.is_some(),
        d.auf_flaeche.is_some(),
        d.schnittkurve.is_some(),
        d.drehprofil.is_some(),
        d.isokurve.is_some(),
        d.projizierte_achse.is_some(),
        d.projizierter_punkt.is_some(),
    ];
    if sources.iter().filter(|s| **s).count() != 1 {
        return Err(corrupt());
    }
    let source = if let Some(e) = &d.kante {
        CopySource::Edge(edge_from(origin, name, e)?)
    } else if let Some(f) = &d.schnitt {
        CopySource::Section {
            face: face_from(origin, name, &f.flaeche)?,
            index: f.index,
        }
    } else if let Some(f) = &d.silhouette {
        CopySource::Silhouette {
            face: face_from(origin, name, &f.flaeche)?,
            index: f.index,
        }
    } else if let Some(r) = &d.einbezug {
        CopySource::Include(include_from(origin, name, r)?)
    } else if let Some(k) = &d.skizzenkurve {
        CopySource::SketchCurve {
            sketch: FeatureId(k.skizze),
            curve: CurveId::from_index(sketch_index(origin, name, k.kurve)?),
        }
    } else if let Some(p) = &d.auf_flaeche {
        CopySource::OnSurface(on_surface_from(origin, name, p)?)
    } else if let Some(p) = &d.schnittkurve {
        CopySource::Intersection(intersection_from(origin, name, p)?)
    } else if let Some(p) = &d.drehprofil {
        CopySource::SpunProfile(spun_from(origin, name, p)?)
    } else if let Some(p) = &d.isokurve {
        iso_from(origin, name, p)?
    } else if let Some(r) = &d.projizierte_achse {
        let axis = include_from(origin, name, r)?;
        if !axis.is_axis() {
            return Err(corrupt());
        }
        CopySource::Projected(axis)
    } else if let Some(r) = &d.projizierter_punkt {
        let point = include_from(origin, name, r)?;
        if !point.is_point() || d.punkt.is_none() {
            return Err(corrupt());
        }
        CopySource::Projected(point)
    } else {
        return Err(corrupt());
    };
    let target = match (d.kurve, d.punkt) {
        (Some(k), None) => CopyTarget::Curve(CurveId::from_index(sketch_index(origin, name, k)?)),
        (None, Some(p)) => CopyTarget::Point(PointId::from_index(sketch_index(origin, name, p)?)),
        _ => return Err(corrupt()),
    };
    Ok(EdgeCopy {
        target,
        source,
        piece: d.stueck,
        // 0 ist keine Stückzahl; sie wird wie eine fehlende (1) gelesen.
        of: d.stuecke.max(1),
    })
}

/// Nummer einer Kurve oder eines Punkts in einer anderen Skizze. Größer als jede erlaubte Liste
/// ist sie beschädigt (`from_index` schnitte sie sonst ab und träfe womöglich eine andere Kurve).
fn sketch_index(origin: &str, name: &str, i: usize) -> Result<usize> {
    if i >= MAX_LIST {
        return Err(feature_corrupt(
            origin,
            name,
            tr!("proj-plane-ref-index", value = i.to_string()),
        ));
    }
    Ok(i)
}

fn point_to(p: &PointRef) -> PunktDto {
    match p {
        PointRef::Origin => PunktDto::Ursprung,
        PointRef::EdgeEnd { edge, end } => PunktDto::Kantenende {
            kante: edge_to(edge),
            ende: *end,
        },
        PointRef::SketchPoint { sketch, point } => PunktDto::Skizzenpunkt {
            skizze: sketch.0,
            punkt: point.index(),
        },
        PointRef::Construction(id) => PunktDto::Konstruktionspunkt { punkt: id.0 },
        PointRef::Ucs(id) => PunktDto::BksUrsprung { bks: id.0 },
    }
}

fn point_from(origin: &str, name: &str, p: &PunktDto) -> Result<PointRef> {
    Ok(match p {
        PunktDto::Ursprung => PointRef::Origin,
        PunktDto::Kantenende { kante, ende } => PointRef::EdgeEnd {
            edge: edge_from(origin, name, kante)?,
            end: *ende,
        },
        PunktDto::Skizzenpunkt { skizze, punkt } => PointRef::SketchPoint {
            sketch: FeatureId(*skizze),
            point: PointId::from_index(sketch_index(origin, name, *punkt)?),
        },
        PunktDto::Konstruktionspunkt { punkt } => PointRef::Construction(FeatureId(*punkt)),
        PunktDto::BksUrsprung { bks } => PointRef::Ucs(FeatureId(*bks)),
    })
}

// ---- Konstruktionsachsen (Format 36) -----------------------------------------------------

fn axis_to(a: &AxisFeature) -> AxisFeatureDto {
    match &a.def {
        AxisDef::Revolved(f) => AxisFeatureDto::Rotationsflaeche {
            flaeche: face_to(f),
        },
        AxisDef::PerpAtPoint { face, at } => AxisFeatureDto::SenkrechtAnPunkt {
            flaeche: face_to(face),
            punkt: [at.x, at.y, at.z],
        },
        AxisDef::TwoPlanes(a, b) => AxisFeatureDto::ZweiEbenen {
            a: base_to(a),
            b: base_to(b),
        },
        AxisDef::TwoPoints(a, b) => AxisFeatureDto::ZweiPunkte {
            punkte: [point_to(a), point_to(b)],
        },
        AxisDef::Edge(e) => AxisFeatureDto::Kante {
            kante: axis_edge_to(e),
        },
        AxisDef::PerpToFace { plane, point } => AxisFeatureDto::SenkrechtZurFlaeche {
            ebene: base_to(plane),
            punkt: point_to(point),
        },
    }
}

fn axis_from(origin: &str, name: &str, d: &AxisFeatureDto) -> Result<AxisFeature> {
    let def = match d {
        AxisFeatureDto::Rotationsflaeche { flaeche } => {
            AxisDef::Revolved(face_from(origin, name, flaeche)?)
        }
        AxisFeatureDto::SenkrechtAnPunkt { flaeche, punkt } => AxisDef::PerpAtPoint {
            face: face_from(origin, name, flaeche)?,
            at: dv3(
                origin,
                &|| field_label(name, tr!("proj-l-position")),
                *punkt,
            )?,
        },
        AxisFeatureDto::ZweiEbenen { a, b } => {
            AxisDef::TwoPlanes(base_from(origin, name, a)?, base_from(origin, name, b)?)
        }
        AxisFeatureDto::ZweiPunkte { punkte: [a, b] } => {
            AxisDef::TwoPoints(point_from(origin, name, a)?, point_from(origin, name, b)?)
        }
        AxisFeatureDto::Kante { kante } => AxisDef::Edge(axis_edge_from(origin, name, kante)?),
        AxisFeatureDto::SenkrechtZurFlaeche { ebene, punkt } => AxisDef::PerpToFace {
            plane: base_from(origin, name, ebene)?,
            point: point_from(origin, name, punkt)?,
        },
    };
    Ok(AxisFeature { def })
}

fn axis_edge_to(e: &AxisEdgeRef) -> AchsKanteDto {
    match e {
        AxisEdgeRef::Body(e) => AchsKanteDto::Koerper { kante: edge_to(e) },
        AxisEdgeRef::Sketch { sketch, curve } => AchsKanteDto::Skizze {
            skizze: sketch.0,
            kurve: curve.index(),
        },
    }
}

fn axis_edge_from(origin: &str, name: &str, d: &AchsKanteDto) -> Result<AxisEdgeRef> {
    Ok(match d {
        AchsKanteDto::Koerper { kante } => AxisEdgeRef::Body(edge_from(origin, name, kante)?),
        AchsKanteDto::Skizze { skizze, kurve } => AxisEdgeRef::Sketch {
            sketch: FeatureId(*skizze),
            curve: CurveId::from_index(sketch_index(origin, name, *kurve)?),
        },
    })
}

fn plane_to(p: &PlaneFeature) -> KonstruktionsebeneDto {
    let art = match &p.def {
        PlaneDef::Offset { base, distance, to } => PlaneFeatureDto::Versatz {
            basis: base_to(base),
            abstand: *distance,
            bis: to.as_ref().map(point_to),
        },
        PlaneDef::Angle { axis, angle } => PlaneFeatureDto::Winkel {
            achse: axis_ref_to(axis),
            winkel: *angle,
        },
        PlaneDef::Mid { a, b } => PlaneFeatureDto::Mitte {
            a: base_to(a),
            b: base_to(b),
        },
        PlaneDef::ThreePoints(points) => PlaneFeatureDto::DreiPunkte {
            punkte: points.each_ref().map(point_to),
        },
        PlaneDef::Tangent { face, base, angle } => PlaneFeatureDto::Tangential {
            flaeche: face_to(face),
            basis: base_to(base),
            winkel: *angle,
        },
        PlaneDef::Perpendicular {
            base,
            direction,
            distance,
            reference,
        } => PlaneFeatureDto::Lotrecht {
            basis: match base {
                PerpBase::Flat(b) => LotBasisDto::Eben { ebene: base_to(b) },
                PerpBase::Curved(f) => LotBasisDto::Gekruemmt {
                    flaeche: face_to(f),
                },
            },
            richtung: match direction {
                UvDirection::U => UvRichtungDto::U,
                UvDirection::V => UvRichtungDto::V,
            },
            abstand: *distance,
            bezug: reference.as_ref().map(point_to),
        },
        PlaneDef::TwoEdges { a, b } => PlaneFeatureDto::ZweiKanten {
            a: axis_ref_to(a),
            b: axis_ref_to(b),
        },
        PlaneDef::AlongPath {
            path,
            extent,
            value,
            tangent_chain,
        } => PlaneFeatureDto::EntlangPfad {
            pfad: path_to(path),
            ausdehnung: path_extent_to(extent),
            wert: *value,
            tangentenkette: *tangent_chain,
        },
    };
    KonstruktionsebeneDto {
        art,
        versatz: p.offset,
        groesse: match p.size {
            PlaneSize::Standard => EbenenGroesseDto::Standard,
            PlaneSize::Extended => EbenenGroesseDto::Erweitert,
        },
    }
}

fn plane_from(origin: &str, name: &str, dto: &KonstruktionsebeneDto) -> Result<PlaneFeature> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    let point = |p: &PunktDto| point_from(origin, name, p);
    let def = match &dto.art {
        PlaneFeatureDto::Versatz {
            basis,
            abstand,
            bis,
        } => PlaneDef::Offset {
            base: base_from(origin, name, basis)?,
            distance: n(|| tr!("proj-l-distance"), *abstand)?,
            to: bis.as_ref().map(point).transpose()?,
        },
        PlaneFeatureDto::Winkel { achse, winkel } => PlaneDef::Angle {
            axis: axis_ref_from(origin, name, achse)?,
            angle: n(|| tr!("proj-l-angle"), *winkel)?,
        },
        PlaneFeatureDto::Mitte { a, b } => PlaneDef::Mid {
            a: base_from(origin, name, a)?,
            b: base_from(origin, name, b)?,
        },
        PlaneFeatureDto::DreiPunkte { punkte: [a, b, c] } => {
            PlaneDef::ThreePoints([point(a)?, point(b)?, point(c)?])
        }
        PlaneFeatureDto::Tangential {
            flaeche,
            basis,
            winkel,
        } => PlaneDef::Tangent {
            face: face_from(origin, name, flaeche)?,
            base: base_from(origin, name, basis)?,
            angle: n(|| tr!("proj-l-angle"), *winkel)?,
        },
        PlaneFeatureDto::Lotrecht {
            basis,
            richtung,
            abstand,
            bezug,
        } => PlaneDef::Perpendicular {
            base: match basis {
                LotBasisDto::Eben { ebene } => PerpBase::Flat(base_from(origin, name, ebene)?),
                LotBasisDto::Gekruemmt { flaeche } => {
                    PerpBase::Curved(face_from(origin, name, flaeche)?)
                }
            },
            direction: match richtung {
                UvRichtungDto::U => UvDirection::U,
                UvRichtungDto::V => UvDirection::V,
            },
            distance: n(|| tr!("proj-l-distance"), *abstand)?,
            reference: bezug.as_ref().map(point).transpose()?,
        },
        PlaneFeatureDto::ZweiKanten { a, b } => PlaneDef::TwoEdges {
            a: axis_ref_from(origin, name, a)?,
            b: axis_ref_from(origin, name, b)?,
        },
        PlaneFeatureDto::EntlangPfad {
            pfad,
            ausdehnung,
            wert,
            tangentenkette,
        } => PlaneDef::AlongPath {
            path: path_from(origin, name, pfad)?,
            extent: path_extent_from(origin, name, ausdehnung)?,
            value: n(|| tr!("proj-l-position"), *wert)?,
            tangent_chain: *tangentenkette,
        },
    };
    Ok(PlaneFeature {
        def,
        offset: n(|| tr!("proj-l-offset"), dto.versatz)?,
        size: match dto.groesse {
            EbenenGroesseDto::Standard => PlaneSize::Standard,
            EbenenGroesseDto::Erweitert => PlaneSize::Extended,
        },
    })
}

/// Pfad einer Ebene oder eines Punkts entlang Pfad.
fn path_to(path: &PathRef) -> PfadDto {
    match path {
        PathRef::Edges(edges) => PfadDto::Kanten {
            kanten: edges.iter().map(axis_edge_to).collect(),
        },
        PathRef::Axis(a) => PfadDto::Achse {
            achse: axis_ref_to(a),
        },
    }
}

fn path_from(origin: &str, name: &str, d: &PfadDto) -> Result<PathRef> {
    Ok(match d {
        PfadDto::Kanten { kanten } => {
            check_len(origin, &|| tr!("proj-l-path-edges"), kanten.len())?;
            PathRef::Edges(
                kanten
                    .iter()
                    .map(|k| axis_edge_from(origin, name, k))
                    .collect::<Result<Vec<_>>>()?,
            )
        }
        PfadDto::Achse { achse } => PathRef::Axis(axis_ref_from(origin, name, achse)?),
    })
}

/// Lage auf dem Pfad (Ebene und Punkt entlang Pfad).
fn path_extent_to(e: &PathExtent) -> AusdehnungDto {
    match e {
        PathExtent::Proportional => AusdehnungDto::Proportional,
        PathExtent::Absolute => AusdehnungDto::Absolut,
        PathExtent::ToObject(pt) => AusdehnungDto::BisObjekt {
            punkt: point_to(pt),
        },
    }
}

fn path_extent_from(origin: &str, name: &str, d: &AusdehnungDto) -> Result<PathExtent> {
    Ok(match d {
        AusdehnungDto::Proportional => PathExtent::Proportional,
        AusdehnungDto::Absolut => PathExtent::Absolute,
        AusdehnungDto::BisObjekt { punkt } => {
            PathExtent::ToObject(point_from(origin, name, punkt)?)
        }
    })
}

// ---- Konstruktionspunkte (Format 39) -----------------------------------------------------

/// Quelle eines Mittelpunkts (Konstruktionspunkt und Bohrung „An Punkt“).
fn center_to(c: &CenterRef) -> PunktMitteDto {
    match c {
        CenterRef::Edge(e) => PunktMitteDto::Kante { kante: edge_to(e) },
        CenterRef::SketchCurve { sketch, curve } => PunktMitteDto::Skizzenkurve {
            skizze: sketch.0,
            kurve: curve.index(),
        },
        CenterRef::Face(f) => PunktMitteDto::Flaeche {
            flaeche: face_to(f),
        },
    }
}

fn center_from(origin: &str, name: &str, d: &PunktMitteDto) -> Result<CenterRef> {
    Ok(match d {
        PunktMitteDto::Kante { kante } => CenterRef::Edge(edge_from(origin, name, kante)?),
        PunktMitteDto::Skizzenkurve { skizze, kurve } => CenterRef::SketchCurve {
            sketch: FeatureId(*skizze),
            curve: CurveId::from_index(sketch_index(origin, name, *kurve)?),
        },
        PunktMitteDto::Flaeche { flaeche } => CenterRef::Face(face_from(origin, name, flaeche)?),
    })
}

fn construction_point_to(p: &PointFeature) -> PunktFeatureDto {
    match &p.def {
        PointDef::AtPoint(pt) => PunktFeatureDto::AnScheitelpunkt {
            punkt: point_to(pt),
        },
        PointDef::TwoEdges(a, b) => PunktFeatureDto::DurchZweiKanten {
            a: axis_ref_to(a),
            b: axis_ref_to(b),
        },
        PointDef::ThreePlanes(planes) => PunktFeatureDto::DurchDreiEbenen {
            ebenen: planes.each_ref().map(base_to),
        },
        PointDef::Center(c) => PunktFeatureDto::Mittelpunkt {
            mitte: center_to(c),
        },
        PointDef::EdgePlane(a, b) => PunktFeatureDto::KanteUndEbene {
            kante: axis_ref_to(a),
            ebene: base_to(b),
        },
        PointDef::AlongPath { path, mode, value } => PunktFeatureDto::EntlangPfad {
            pfad: path_to(path),
            ausdehnung: path_extent_to(mode),
            wert: *value,
        },
    }
}

fn construction_point_from(origin: &str, name: &str, d: &PunktFeatureDto) -> Result<PointFeature> {
    let def = match d {
        PunktFeatureDto::AnScheitelpunkt { punkt } => {
            PointDef::AtPoint(point_from(origin, name, punkt)?)
        }
        PunktFeatureDto::DurchZweiKanten { a, b } => PointDef::TwoEdges(
            axis_ref_from(origin, name, a)?,
            axis_ref_from(origin, name, b)?,
        ),
        PunktFeatureDto::DurchDreiEbenen { ebenen: [a, b, c] } => PointDef::ThreePlanes([
            base_from(origin, name, a)?,
            base_from(origin, name, b)?,
            base_from(origin, name, c)?,
        ]),
        PunktFeatureDto::Mittelpunkt { mitte } => {
            PointDef::Center(center_from(origin, name, mitte)?)
        }
        PunktFeatureDto::KanteUndEbene { kante, ebene } => PointDef::EdgePlane(
            axis_ref_from(origin, name, kante)?,
            base_from(origin, name, ebene)?,
        ),
        PunktFeatureDto::EntlangPfad {
            pfad,
            ausdehnung,
            wert,
        } => PointDef::AlongPath {
            path: path_from(origin, name, pfad)?,
            mode: path_extent_from(origin, name, ausdehnung)?,
            value: num(origin, &|| field_label(name, tr!("proj-l-position")), *wert)?,
        },
    };
    Ok(PointFeature { def })
}

// ---- Benutzerkoordinatensysteme (Format 41) ----------------------------------------------

fn ucs_to(u: &UcsFeature) -> BksDto {
    let [winkel_x, winkel_y, winkel_z] = u.angles;
    let [versatz_x, versatz_y, versatz_z] = u.offsets;
    BksDto {
        fang: snap_to(&u.snap),
        z_achse: u.z_axis.as_ref().map(ucs_direction_to),
        x_achse: u.x_axis.as_ref().map(ucs_direction_to),
        winkel_x,
        winkel_y,
        winkel_z,
        versatz_x,
        versatz_y,
        versatz_z,
    }
}

fn ucs_from(origin: &str, name: &str, d: &BksDto) -> Result<UcsFeature> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    let direction = |d: &Option<BksRichtungDto>| {
        d.as_ref()
            .map(|d| ucs_direction_from(origin, name, d))
            .transpose()
    };
    Ok(UcsFeature {
        snap: snap_from(origin, name, &d.fang)?,
        z_axis: direction(&d.z_achse)?,
        x_axis: direction(&d.x_achse)?,
        angles: [
            n(|| tr!("ucs-field-angle-x"), d.winkel_x)?,
            n(|| tr!("ucs-field-angle-y"), d.winkel_y)?,
            n(|| tr!("ucs-field-angle-z"), d.winkel_z)?,
        ],
        offsets: [
            n(|| tr!("ucs-field-offset-x"), d.versatz_x)?,
            n(|| tr!("ucs-field-offset-y"), d.versatz_y)?,
            n(|| tr!("ucs-field-offset-z"), d.versatz_z)?,
        ],
    })
}

fn ucs_direction_to(d: &DirRef) -> BksRichtungDto {
    match d {
        DirRef::Axis(a) => BksRichtungDto::Achse {
            achse: axis_ref_to(a),
        },
        DirRef::Plane(b) => BksRichtungDto::Ebene { ebene: base_to(b) },
        DirRef::Revolved(f) => BksRichtungDto::Rotationsflaeche {
            flaeche: face_to(f),
        },
    }
}

fn ucs_direction_from(origin: &str, name: &str, d: &BksRichtungDto) -> Result<DirRef> {
    Ok(match d {
        BksRichtungDto::Achse { achse } => DirRef::Axis(axis_ref_from(origin, name, achse)?),
        BksRichtungDto::Ebene { ebene } => DirRef::Plane(base_from(origin, name, ebene)?),
        BksRichtungDto::Rotationsflaeche { flaeche } => {
            DirRef::Revolved(face_from(origin, name, flaeche)?)
        }
    })
}

fn line_to(l: &LineRef) -> DrehgeradeDto {
    match l {
        LineRef::Axis(a) => DrehgeradeDto::Achse {
            achse: axis_ref_to(a),
        },
        LineRef::Revolved(f) => DrehgeradeDto::Rotationsflaeche {
            flaeche: face_to(f),
        },
    }
}

fn line_from(origin: &str, name: &str, d: &DrehgeradeDto) -> Result<LineRef> {
    Ok(match d {
        DrehgeradeDto::Achse { achse } => LineRef::Axis(axis_ref_from(origin, name, achse)?),
        DrehgeradeDto::Rotationsflaeche { flaeche } => {
            LineRef::Revolved(face_from(origin, name, flaeche)?)
        }
    })
}

fn spread_name(s: Spread) -> &'static str {
    match s {
        Spread::Spacing => "abstand",
        Spread::Extent => "ausdehnung",
    }
}

fn spread_from(origin: &str, name: &str, d: &str) -> Result<Spread> {
    match d {
        "abstand" => Ok(Spread::Spacing),
        "ausdehnung" => Ok(Spread::Extent),
        other => Err(pattern_spread_invalid(origin, name, other)),
    }
}

fn way_from(symmetric: bool) -> Way {
    if symmetric { Way::Symmetric } else { Way::One }
}

fn pattern_row_to(r: &Row) -> ReiheDto {
    ReiheDto {
        achse: r.axis.as_ref().map(axis_ref_to),
        anzahl: r.count,
        verteilung: spread_name(r.spread).to_string(),
        wert: r.value,
        symmetrisch: r.way == Way::Symmetric,
    }
}

fn pattern_row_from(origin: &str, name: &str, d: &ReiheDto) -> Result<Row> {
    let achse = d.achse.as_ref();
    Ok(Row {
        axis: achse.map(|a| axis_ref_from(origin, name, a)).transpose()?,
        count: num(origin, &|| tr!("pattern-field-count"), d.anzahl)?,
        spread: spread_from(origin, name, &d.verteilung)?,
        value: num(origin, &|| tr!("proj-l-distance"), d.wert)?,
        way: way_from(d.symmetrisch),
    })
}

fn pattern_spread_invalid(origin: &str, name: &str, value: &str) -> ProjectError {
    let text = tr!("proj-pattern-spread-unknown", value = value);
    feature_corrupt(origin, name, text)
}

fn pattern_layout_to(l: &PatternLayout) -> AnordnungslageDto {
    match l {
        PatternLayout::Rect { first, second } => AnordnungslageDto::Rechteckig {
            richtung1: pattern_row_to(first),
            richtung2: pattern_row_to(second),
        },
        PatternLayout::Circle {
            axis,
            count,
            angle,
            spread,
        } => AnordnungslageDto::Rund {
            achse: line_to(axis),
            anzahl: *count,
            winkel: *angle,
            verteilung: match spread {
                CircleSpread::Full => "voll",
                CircleSpread::Angle => "winkel",
                CircleSpread::Symmetric => "symmetrisch",
            }
            .to_string(),
        },
        PatternLayout::Path(p) => AnordnungslageDto::Pfad {
            kanten: p.edges.iter().map(axis_edge_to).collect(),
            umgekehrt: p.flip,
            geschlossen: p.closed,
            anzahl: p.count,
            verteilung: spread_name(p.spread).to_string(),
            wert: p.value,
            start: p.start,
            symmetrisch: p.way == Way::Symmetric,
            entlang: p.along,
        },
    }
}

fn pattern_layout_from(origin: &str, name: &str, d: &AnordnungslageDto) -> Result<PatternLayout> {
    Ok(match d {
        AnordnungslageDto::Rechteckig {
            richtung1,
            richtung2,
        } => PatternLayout::Rect {
            first: pattern_row_from(origin, name, richtung1)?,
            second: pattern_row_from(origin, name, richtung2)?,
        },
        AnordnungslageDto::Rund {
            achse,
            anzahl,
            winkel,
            verteilung,
        } => PatternLayout::Circle {
            axis: line_from(origin, name, achse)?,
            count: num(origin, &|| tr!("pattern-field-count"), *anzahl)?,
            angle: num(origin, &|| tr!("proj-l-angle"), *winkel)?,
            spread: match verteilung.as_str() {
                "voll" => CircleSpread::Full,
                "winkel" => CircleSpread::Angle,
                "symmetrisch" => CircleSpread::Symmetric,
                other => return Err(pattern_spread_invalid(origin, name, other)),
            },
        },
        AnordnungslageDto::Pfad {
            kanten,
            umgekehrt,
            geschlossen,
            anzahl,
            verteilung,
            wert,
            start,
            symmetrisch,
            entlang,
        } => {
            check_len(origin, &|| tr!("proj-l-path-edges"), kanten.len())?;
            let edge = |k| axis_edge_from(origin, name, k);
            PatternLayout::Path(PathRow {
                edges: kanten.iter().map(edge).collect::<Result<_>>()?,
                flip: *umgekehrt,
                closed: *geschlossen,
                count: num(origin, &|| tr!("pattern-field-count"), *anzahl)?,
                spread: spread_from(origin, name, verteilung)?,
                value: num(origin, &|| tr!("proj-l-distance"), *wert)?,
                start: num(origin, &|| tr!("pattern-field-start"), *start)?,
                way: way_from(*symmetrisch),
                along: *entlang,
            })
        }
    })
}

fn construction_to(o: &PlacedObjects) -> Option<Box<KonstruktionDto>> {
    Some(Box::new(match o.construction()? {
        ConstructionRef::Plane(b) => KonstruktionDto::Ebene(base_to(b)),
        ConstructionRef::Axis(a) => KonstruktionDto::Achse(axis_ref_to(a)),
        ConstructionRef::Point(p) => KonstruktionDto::Punkt(point_to(p)),
    }))
}

fn placed_steps_to(o: &PlacedObjects) -> Vec<u64> {
    let steps = o.features().map(|s| s.steps.as_slice());
    steps.unwrap_or_default().iter().map(|s| s.0).collect()
}

fn compute_to(o: &PlacedObjects) -> Option<String> {
    let word = match o.features()?.compute {
        Compute::Identical => "identisch",
        Compute::Adjusted => "angepasst",
        Compute::Optimized => "optimiert",
    };
    Some(word.into())
}

fn construction_from(origin: &str, name: &str, d: &KonstruktionDto) -> Result<ConstructionRef> {
    Ok(match d {
        KonstruktionDto::Ebene(b) => ConstructionRef::Plane(base_from(origin, name, b)?),
        KonstruktionDto::Achse(a) => ConstructionRef::Axis(axis_ref_from(origin, name, a)?),
        KonstruktionDto::Punkt(p) => ConstructionRef::Point(point_from(origin, name, p)?),
    })
}

/// Die Originale einer Anordnung oder Spiegelung, entweder Körper, Arbeitsschritte (`steps` mit
/// der Berechnung), Flächen oder Konstruktionsgeometrie; prüft auch die Namen der Kopien.
fn placed_objects_from(
    origin: &str,
    name: &str,
    bodies: &[BodyRefDto],
    construction: Option<&KonstruktionDto>,
    steps: (&[u64], Option<&str>),
    faces: &[FlaechenWahlDto],
    names: &BTreeMap<u32, String>,
) -> Result<PlacedObjects> {
    check_len(
        origin,
        &|| field_label(name, tr!("props-body")),
        names.len(),
    )?;
    if names.values().any(|n| n.trim().is_empty()) {
        return Err(feature_corrupt(origin, name, tr!("feature-name-empty")));
    }
    if !faces.is_empty() {
        let other = steps.1.is_some() || !steps.0.is_empty() || construction.is_some();
        if other || !bodies.is_empty() {
            return Err(feature_corrupt(origin, name, tr!("proj-pattern-mixed")));
        }
        return Ok(PlacedObjects::Faces(picks_from(origin, name, faces)?));
    }
    if let Some(compute) = steps.1 {
        if !bodies.is_empty() || construction.is_some() {
            return Err(feature_corrupt(origin, name, tr!("proj-pattern-mixed")));
        }
        let compute = match compute {
            "identisch" => Compute::Identical,
            "angepasst" => Compute::Adjusted,
            "optimiert" => Compute::Optimized,
            _ => return Err(feature_corrupt(origin, name, tr!("proj-pattern-compute"))),
        };
        check_bodies(origin, name, steps.0.len())?;
        return Ok(PlacedObjects::Features(FeatureSet {
            steps: steps.0.iter().map(|s| FeatureId(*s)).collect(),
            compute,
        }));
    }
    if !steps.0.is_empty() {
        return Err(feature_corrupt(origin, name, tr!("proj-pattern-compute")));
    }
    if let Some(c) = construction {
        if !bodies.is_empty() {
            return Err(feature_corrupt(origin, name, tr!("proj-pattern-mixed")));
        }
        let source = construction_from(origin, name, c)?;
        return Ok(PlacedObjects::Construction(source));
    }
    check_bodies(origin, name, bodies.len())?;
    let body = |b| step_body_from(origin, name, b);
    let bodies: Result<_> = bodies.iter().map(body).collect();
    Ok(PlacedObjects::Bodies(bodies?))
}

fn motion_to(m: &Motion) -> BewegungDto {
    match m {
        Motion::Free {
            rotation,
            translation,
        } => BewegungDto::Frei {
            // Gespeichert wird nach derselben Regel wie beim Lesen, sonst läse sich eine
            // nicht normierte Drehung nicht mehr.
            drehung: near_unit(*rotation).to_array(),
            versatz: v3(*translation),
        },
        Motion::Translate { space, delta } => BewegungDto::Versatz {
            raum: space_to(*space),
            versatz: v3(*delta),
        },
        Motion::Along { dir, distance } => BewegungDto::EntlangRichtung {
            richtung: ucs_direction_to(dir),
            abstand: *distance,
        },
        Motion::Rotate { axis, angle_deg } => BewegungDto::Drehen {
            achse: line_to(axis),
            winkel: *angle_deg,
        },
        Motion::PointToPoint { from, to } => BewegungDto::PunktZuPunkt {
            von: snap_to(from),
            nach: snap_to(to),
        },
        Motion::PointToPosition {
            point,
            space,
            position,
        } => BewegungDto::PunktZuPosition {
            punkt: snap_to(point),
            raum: space_to(*space),
            position: v3(*position),
        },
        Motion::Align {
            from,
            to,
            flip,
            quarter_turns,
        } => BewegungDto::Ausrichten {
            von: align_ref_to(from),
            nach: align_ref_to(to),
            umkehren: *flip,
            // Gerechnet wird modulo 4; gelesen werden nur 0 bis 3.
            vierteldrehungen: *quarter_turns % 4,
        },
    }
}

fn align_ref_to(r: &AlignRef) -> AusrichtBezugDto {
    match r {
        AlignRef::Point(p) => AusrichtBezugDto::Punkt { punkt: point_to(p) },
        AlignRef::Edge(e) => AusrichtBezugDto::Kante { kante: edge_to(e) },
        AlignRef::Face(f) => AusrichtBezugDto::Flaeche {
            flaeche: face_to(f),
        },
        AlignRef::Snap(s) => AusrichtBezugDto::Fangpunkt { fang: snap_to(s) },
    }
}

fn align_ref_from(origin: &str, name: &str, d: &AusrichtBezugDto) -> Result<AlignRef> {
    Ok(match d {
        AusrichtBezugDto::Punkt { punkt } => AlignRef::Point(point_from(origin, name, punkt)?),
        AusrichtBezugDto::Kante { kante } => AlignRef::Edge(edge_from(origin, name, kante)?),
        AusrichtBezugDto::Flaeche { flaeche } => AlignRef::Face(face_from(origin, name, flaeche)?),
        AusrichtBezugDto::Fangpunkt { fang } => AlignRef::Snap(snap_from(origin, name, fang)?),
    })
}

fn factors_to(f: ScaleFactors) -> FaktorenDto {
    match f {
        ScaleFactors::Uniform(faktor) => FaktorenDto::Einheitlich { faktor },
        ScaleFactors::Axes(f) => FaktorenDto::NichtEinheitlich { achsen: v3(f) },
    }
}

/// Die Faktoren müssen nur endlich sein: Eine Null (etwa aus einer Formel) oder ein sehr großer
/// Faktor steht als Fehler am Schritt und darf die Datei nicht unlesbar machen.
fn factors_from(origin: &str, name: &str, d: &FaktorenDto) -> Result<ScaleFactors> {
    let (factors, all) = match d {
        FaktorenDto::Einheitlich { faktor } => (ScaleFactors::Uniform(*faktor), [*faktor; 3]),
        FaktorenDto::NichtEinheitlich { achsen } => {
            (ScaleFactors::Axes(DVec3::from_array(*achsen)), *achsen)
        }
    };
    if all.into_iter().all(f64::is_finite) {
        Ok(factors)
    } else {
        Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-number-invalid",
                what = field_label(name, tr!("proj-l-scale"))
            ),
        ))
    }
}

fn motion_from(origin: &str, name: &str, d: &BewegungDto) -> Result<Motion> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    let v = |label: Label, x: V3| dv3(origin, &|| field_label(name, label()), x);
    Ok(match d {
        BewegungDto::Frei { drehung, versatz } => Motion::Free {
            rotation: rotation_from(origin, name, *drehung)?,
            translation: v(|| tr!("proj-l-offset"), *versatz)?,
        },
        BewegungDto::Versatz { raum, versatz } => Motion::Translate {
            space: space_from(*raum),
            delta: v(|| tr!("proj-l-offset"), *versatz)?,
        },
        BewegungDto::EntlangRichtung { richtung, abstand } => Motion::Along {
            dir: ucs_direction_from(origin, name, richtung)?,
            distance: n(|| tr!("proj-l-distance"), *abstand)?,
        },
        BewegungDto::Drehen { achse, winkel } => Motion::Rotate {
            axis: line_from(origin, name, achse)?,
            angle_deg: n(|| tr!("proj-l-angle"), *winkel)?,
        },
        BewegungDto::PunktZuPunkt { von, nach } => Motion::PointToPoint {
            from: snap_from(origin, name, von)?,
            to: snap_from(origin, name, nach)?,
        },
        BewegungDto::PunktZuPosition {
            punkt,
            raum,
            position,
        } => Motion::PointToPosition {
            point: snap_from(origin, name, punkt)?,
            space: space_from(*raum),
            position: v(|| tr!("proj-l-position"), *position)?,
        },
        BewegungDto::Ausrichten {
            von,
            nach,
            umkehren,
            vierteldrehungen,
        } => {
            if *vierteldrehungen > 3 {
                let value = vierteldrehungen.to_string();
                let msg = tr!("proj-align-turns", value = value);
                return Err(feature_corrupt(origin, name, msg));
            }
            Motion::Align {
                from: align_ref_from(origin, name, von)?,
                to: align_ref_from(origin, name, nach)?,
                flip: *umkehren,
                quarter_turns: *vierteldrehungen,
            }
        }
    })
}

/// Freie Drehung aus vier Zahlen: Länge 1 ± 1e-6, sonst Fehler, dann [`near_unit`].
fn rotation_from(origin: &str, name: &str, q: [f64; 4]) -> Result<DQuat> {
    let rotation = DQuat::from_array(q);
    let length = rotation.length();
    // Ein NaN fällt durch den Bereich und wird damit auch abgelehnt.
    if !(1.0 - 1e-6..=1.0 + 1e-6).contains(&length) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-number-invalid",
                what = field_label(name, tr!("proj-l-rotation"))
            ),
        ));
    }
    Ok(near_unit(rotation))
}

/// Normiert nur bei mehr als Rundungsabweichung, damit erneutes Speichern dieselben Bytes
/// schreibt.
fn near_unit(q: DQuat) -> DQuat {
    if (q.length() - 1.0).abs() > 1e-12 {
        q.normalize()
    } else {
        q
    }
}

fn space_to(s: Space) -> RaumDto {
    match s {
        Space::Component => RaumDto::Komponente,
        Space::Design => RaumDto::Konstruktion,
    }
}

fn space_from(d: RaumDto) -> Space {
    match d {
        RaumDto::Komponente => Space::Component,
        RaumDto::Konstruktion => Space::Design,
    }
}

fn snap_to(s: &SnapRef) -> BksFangDto {
    match s {
        SnapRef::Point(p) => BksFangDto::Punkt { punkt: point_to(p) },
        SnapRef::Curve { curve, at } => BksFangDto::Kurve {
            kurve: axis_edge_to(curve),
            stelle: curve_at_to(*at),
        },
        SnapRef::Face { face, at } => BksFangDto::Flaeche {
            flaeche: face_to(face),
            stelle: match at {
                FaceAt::Center => FlaechenstelleDto::Mitte,
                FaceAt::OnEdge { edge, at } => FlaechenstelleDto::Kante {
                    kante: edge_to(edge),
                    stelle: curve_at_to(*at),
                },
                FaceAt::AxisStart => FlaechenstelleDto::AchseAnfang,
                FaceAt::AxisMiddle => FlaechenstelleDto::AchseMitte,
                FaceAt::AxisEnd => FlaechenstelleDto::AchseEnde,
            },
        },
        SnapRef::Profile { sketch, profile } => {
            let field = profile_field_direct(profile);
            BksFangDto::Profil {
                skizze: sketch.0,
                profil: field.profil,
                profile: field.profile,
                flaechen: field.flaechen,
                kurven: field.kurven,
            }
        }
    }
}

/// Die Kurven-Indizes eines Profils prüft [`migrate_profiles`] gegen die Skizze.
fn snap_from(origin: &str, name: &str, d: &BksFangDto) -> Result<SnapRef> {
    Ok(match d {
        BksFangDto::Punkt { punkt } => SnapRef::Point(point_from(origin, name, punkt)?),
        BksFangDto::Kurve { kurve, stelle } => SnapRef::Curve {
            curve: axis_edge_from(origin, name, kurve)?,
            at: curve_at_from(*stelle),
        },
        BksFangDto::Flaeche { flaeche, stelle } => SnapRef::Face {
            face: face_from(origin, name, flaeche)?,
            at: match stelle {
                FlaechenstelleDto::Mitte => FaceAt::Center,
                FlaechenstelleDto::Kante { kante, stelle } => FaceAt::OnEdge {
                    edge: edge_from(origin, name, kante)?,
                    at: curve_at_from(*stelle),
                },
                FlaechenstelleDto::AchseAnfang => FaceAt::AxisStart,
                FlaechenstelleDto::AchseMitte => FaceAt::AxisMiddle,
                FlaechenstelleDto::AchseEnde => FaceAt::AxisEnd,
            },
        },
        BksFangDto::Profil {
            skizze,
            profil,
            profile,
            flaechen,
            kurven,
        } => SnapRef::Profile {
            sketch: FeatureId(*skizze),
            profile: profile_sel_from(
                origin,
                name,
                *profil,
                profile.as_deref(),
                flaechen.as_deref(),
                kurven.as_deref(),
            )?,
        },
    })
}

// ---- Bohrung (Format 46) ------------------------------------------------------------------

fn thread_standard_to(s: ThreadStandard) -> GewindeNormDto {
    match s {
        ThreadStandard::IsoMetric => GewindeNormDto::IsoMetrisch,
        ThreadStandard::Unified => GewindeNormDto::Unified,
        ThreadStandard::PipeParallel => GewindeNormDto::RohrZylindrisch,
        ThreadStandard::Npt => GewindeNormDto::Npt,
        ThreadStandard::RcTaper => GewindeNormDto::Rc,
        ThreadStandard::Custom => GewindeNormDto::Eigene,
    }
}

fn thread_standard_from(d: GewindeNormDto) -> ThreadStandard {
    match d {
        GewindeNormDto::IsoMetrisch => ThreadStandard::IsoMetric,
        GewindeNormDto::Unified => ThreadStandard::Unified,
        GewindeNormDto::RohrZylindrisch => ThreadStandard::PipeParallel,
        GewindeNormDto::Npt => ThreadStandard::Npt,
        GewindeNormDto::Rc => ThreadStandard::RcTaper,
        GewindeNormDto::Eigene => ThreadStandard::Custom,
    }
}

fn thread_dims_to(d: &ThreadDims) -> GewindeMasseDto {
    GewindeMasseDto {
        aussen: d.major,
        flanke: d.pitch_diameter,
        kern: d.minor,
        steigung: d.pitch,
    }
}

/// Gewindemaß aus der Datei: endlich, im Rechenbereich und größer als 0.
fn thread_dim_from(origin: &str, name: &str, x: f64) -> Result<f64> {
    let x = num(origin, &|| field_label(name, tr!("proj-l-thread-dim")), x)?;
    if x > 0.0 {
        Ok(x)
    } else {
        Err(feature_corrupt(origin, name, tr!("thread-error-dims")))
    }
}

/// Bezeichnung oder Klasse eines Gewindes aus der Datei.
fn thread_name_from(origin: &str, name: &str, text: &str) -> Result<String> {
    if text.chars().count() > MAX_THREAD_NAME_CHARS {
        let msg = tr!("proj-thread-name-too-long", max = MAX_THREAD_NAME_CHARS);
        return Err(feature_corrupt(origin, name, msg));
    }
    Ok(text.to_string())
}

/// Gewinde aus der Datei. Die Maße gelten, wie sie dastehen: Eine andere Bibliothek auf diesem
/// Rechner ändert den Schritt nicht.
fn thread_spec_from(
    origin: &str,
    name: &str,
    standard: GewindeNormDto,
    [designation, class]: [&str; 2],
    left_handed: bool,
    d: &GewindeMasseDto,
) -> Result<ThreadSpec> {
    let dim = |x: f64| thread_dim_from(origin, name, x);
    Ok(ThreadSpec {
        standard: thread_standard_from(standard),
        designation: thread_name_from(origin, name, designation)?,
        class: thread_name_from(origin, name, class)?,
        right_handed: !left_handed,
        dims: ThreadDims {
            major: dim(d.aussen)?,
            pitch_diameter: dim(d.flanke)?,
            minor: dim(d.kern)?,
            pitch: dim(d.steigung)?,
        },
    })
}

fn hole_tap_to(t: &HoleTap) -> BohrGewindeDto {
    match t {
        HoleTap::None => BohrGewindeDto::Ohne,
        HoleTap::Clearance {
            standard,
            fastener,
            size,
            fit,
        } => BohrGewindeDto::Durchgang {
            norm: match standard {
                ClearanceStandard::Iso => DurchgangNormDto::Iso,
                ClearanceStandard::Asme => DurchgangNormDto::Asme,
            },
            schraube: match fastener {
                Fastener::SocketHead => SchraubeDto::Zylinderkopf,
                Fastener::Countersunk => SchraubeDto::Senkkopf,
                Fastener::HexHead => SchraubeDto::Sechskant,
            },
            groesse: size.clone(),
            passung: match fit {
                Fit::Close => PassungDto::Eng,
                Fit::Normal => PassungDto::Normal,
                Fit::Loose => PassungDto::Weit,
            },
        },
        HoleTap::Tapped {
            thread,
            range,
            modeled,
        } => BohrGewindeDto::Gewinde {
            norm: thread_standard_to(thread.standard),
            bezeichnung: thread.designation.clone(),
            klasse: thread.class.clone(),
            linksgewinde: !thread.right_handed,
            masse: thread_dims_to(&thread.dims),
            bereich: range.map(|r| GewindeBereichDto {
                laenge: r.length,
                versatz: r.offset,
            }),
            modelliert: *modeled,
        },
        HoleTap::Tapered {
            standard,
            designation,
            dims,
        } => BohrGewindeDto::Verjuengt {
            norm: thread_standard_to(*standard),
            bezeichnung: designation.clone(),
            masse: KegelgewindeMasseDto {
                kernloch: dims.drill,
                nutzlaenge: dims.useful_length,
                steigung: dims.pitch,
                halber_winkel: dims.half_angle,
            },
        },
    }
}

/// Gewindetyp aus der Datei.
fn hole_tap_from(origin: &str, name: &str, d: &BohrGewindeDto) -> Result<HoleTap> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    let dim = |x: f64| thread_dim_from(origin, name, x);
    Ok(match d {
        BohrGewindeDto::Ohne => HoleTap::None,
        BohrGewindeDto::Durchgang {
            norm,
            schraube,
            groesse,
            passung,
        } => HoleTap::Clearance {
            standard: match norm {
                DurchgangNormDto::Iso => ClearanceStandard::Iso,
                DurchgangNormDto::Asme => ClearanceStandard::Asme,
            },
            fastener: match schraube {
                SchraubeDto::Zylinderkopf => Fastener::SocketHead,
                SchraubeDto::Senkkopf => Fastener::Countersunk,
                SchraubeDto::Sechskant => Fastener::HexHead,
            },
            size: groesse.clone(),
            fit: match passung {
                PassungDto::Eng => Fit::Close,
                PassungDto::Normal => Fit::Normal,
                PassungDto::Weit => Fit::Loose,
            },
        },
        BohrGewindeDto::Gewinde {
            norm,
            bezeichnung,
            klasse,
            linksgewinde,
            masse,
            bereich,
            modelliert,
        } => HoleTap::Tapped {
            thread: thread_spec_from(
                origin,
                name,
                *norm,
                [bezeichnung, klasse],
                *linksgewinde,
                masse,
            )?,
            range: match bereich {
                Some(b) => Some(ThreadRange {
                    length: n(|| tr!("hole-field-thread-length"), b.laenge)?,
                    offset: n(|| tr!("hole-field-thread-offset"), b.versatz)?,
                }),
                None => None,
            },
            modeled: *modelliert,
        },
        BohrGewindeDto::Verjuengt {
            norm,
            bezeichnung,
            masse,
        } => HoleTap::Tapered {
            standard: thread_standard_from(*norm),
            designation: thread_name_from(origin, name, bezeichnung)?,
            dims: TaperDims {
                drill: dim(masse.kernloch)?,
                useful_length: dim(masse.nutzlaenge)?,
                pitch: dim(masse.steigung)?,
                half_angle: dim(masse.halber_winkel)?,
            },
        },
    })
}

fn hole_placement_to(p: &HolePlacement) -> BohrPlatzierungDto {
    match p {
        HolePlacement::AtPoint {
            plane,
            point,
            edges,
        } => BohrPlatzierungDto::AnPunkt {
            ebene: base_to(plane),
            punkt: match point {
                HolePoint::Free(p) => BohrPunktDto::Frei { x: p.x, y: p.y },
                HolePoint::At(p) => BohrPunktDto::Bezug { punkt: point_to(p) },
                HolePoint::Center(c) => BohrPunktDto::Mitte {
                    mitte: center_to(c),
                },
                HolePoint::EdgeMid(e) => BohrPunktDto::Kantenmitte { kante: edge_to(e) },
            },
            kanten: edges
                .iter()
                .map(|e| BezugskanteDto {
                    kante: edge_to(&e.edge),
                    abstand: e.distance,
                    andere_seite: e.opposite,
                })
                .collect(),
        },
        HolePlacement::FromSketch(points) => BohrPlatzierungDto::AusSkizze {
            punkte: points
                .iter()
                .map(|(sketch, point)| BohrSkizzenpunktDto {
                    skizze: sketch.0,
                    punkt: point.index(),
                })
                .collect(),
        },
    }
}

fn hole_placement_from(origin: &str, name: &str, d: &BohrPlatzierungDto) -> Result<HolePlacement> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    Ok(match d {
        BohrPlatzierungDto::AnPunkt {
            ebene,
            punkt,
            kanten,
        } => {
            if kanten.len() > 2 {
                return Err(feature_corrupt(origin, name, tr!("hole-error-edges-count")));
            }
            HolePlacement::AtPoint {
                plane: base_from(origin, name, ebene)?,
                point: match punkt {
                    BohrPunktDto::Frei { x, y } => HolePoint::Free(DVec2::new(
                        n(|| tr!("proj-l-position"), *x)?,
                        n(|| tr!("proj-l-position"), *y)?,
                    )),
                    BohrPunktDto::Bezug { punkt } => {
                        HolePoint::At(point_from(origin, name, punkt)?)
                    }
                    BohrPunktDto::Mitte { mitte } => {
                        HolePoint::Center(center_from(origin, name, mitte)?)
                    }
                    BohrPunktDto::Kantenmitte { kante } => {
                        HolePoint::EdgeMid(edge_from(origin, name, kante)?)
                    }
                },
                edges: kanten
                    .iter()
                    .map(|k| {
                        Ok(HoleEdge {
                            edge: edge_from(origin, name, &k.kante)?,
                            distance: n(|| tr!("proj-l-distance"), k.abstand)?,
                            opposite: k.andere_seite,
                        })
                    })
                    .collect::<Result<_>>()?,
            }
        }
        BohrPlatzierungDto::AusSkizze { punkte } => {
            check_len(origin, &|| tr!("proj-l-points"), punkte.len())?;
            HolePlacement::FromSketch(
                punkte
                    .iter()
                    .map(|p| {
                        Ok((
                            FeatureId(p.skizze),
                            PointId::from_index(sketch_index(origin, name, p.punkt)?),
                        ))
                    })
                    .collect::<Result<_>>()?,
            )
        }
    })
}

fn hole_to(h: &HoleFeature) -> BohrungDto {
    BohrungDto {
        platzierung: hole_placement_to(&h.placement),
        form: match h.shape {
            HoleShape::Simple => BohrFormDto::Einfach,
            HoleShape::Counterbore { diameter, depth } => BohrFormDto::ZylindrischeSenkung {
                durchmesser: diameter,
                tiefe: depth,
            },
            HoleShape::Countersink { diameter, angle } => BohrFormDto::KonischeSenkung {
                durchmesser: diameter,
                winkel: angle,
            },
        },
        gewindetyp: hole_tap_to(&h.tap),
        durchmesser: h.diameter,
        spitze: match h.tip_angle {
            None => BohrSpitzeDto::Flach,
            Some(winkel) => BohrSpitzeDto::Winkel { winkel },
        },
        grenze: match &h.extent {
            HoleExtent::Distance(tiefe) => BohrGrenzeDto::Abstand { tiefe: *tiefe },
            HoleExtent::To { target } => BohrGrenzeDto::Bis {
                ziel: match target {
                    HoleTarget::Base(b) => BohrZielDto::Basis { basis: base_to(b) },
                    HoleTarget::Point(p) => BohrZielDto::Punkt { punkt: point_to(p) },
                },
            },
            HoleExtent::All => BohrGrenzeDto::Alle,
        },
        umkehren: h.flip,
        automatisch: matches!(h.participants, Participants::Auto),
        beteiligte: match &h.participants {
            Participants::Auto => Vec::new(),
            Participants::Fixed(list) => list.iter().map(body_to).collect(),
        },
        verlorene_punkte: h
            .kept
            .iter()
            .map(|k| VerlorenerPunktDto {
                skizze: k.sketch.0,
                punkt: k.point.index(),
                lage: [k.at.x, k.at.y, k.at.z],
            })
            .collect(),
    }
}

/// Bohrung aus der Datei: Zahlen endlich und im Rechenbereich, Gewindemaße größer als 0, höchstens
/// zwei Bezugskanten. Ob die Maße eine Bohrung ergeben, meldet das Feature beim Berechnen.
fn hole_from(origin: &str, name: &str, d: &BohrungDto) -> Result<HoleFeature> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    check_len(origin, &|| tr!("proj-l-hole-bodies"), d.beteiligte.len())?;
    check_len(origin, &|| tr!("proj-l-points"), d.verlorene_punkte.len())?;
    Ok(HoleFeature {
        placement: hole_placement_from(origin, name, &d.platzierung)?,
        shape: match &d.form {
            BohrFormDto::Einfach => HoleShape::Simple,
            BohrFormDto::ZylindrischeSenkung { durchmesser, tiefe } => HoleShape::Counterbore {
                diameter: n(|| tr!("hole-field-sink-diameter"), *durchmesser)?,
                depth: n(|| tr!("hole-field-sink-depth"), *tiefe)?,
            },
            BohrFormDto::KonischeSenkung {
                durchmesser,
                winkel,
            } => HoleShape::Countersink {
                diameter: n(|| tr!("hole-field-sink-diameter"), *durchmesser)?,
                angle: n(|| tr!("hole-field-sink-angle"), *winkel)?,
            },
        },
        tap: hole_tap_from(origin, name, &d.gewindetyp)?,
        diameter: n(|| tr!("hole-field-diameter"), d.durchmesser)?,
        tip_angle: match &d.spitze {
            BohrSpitzeDto::Flach => None,
            BohrSpitzeDto::Winkel { winkel } => Some(n(|| tr!("hole-field-tip-angle"), *winkel)?),
        },
        extent: match &d.grenze {
            BohrGrenzeDto::Abstand { tiefe } => {
                HoleExtent::Distance(n(|| tr!("feature-field-depth"), *tiefe)?)
            }
            BohrGrenzeDto::Bis { ziel } => HoleExtent::To {
                target: match ziel {
                    BohrZielDto::Basis { basis } => {
                        HoleTarget::Base(base_from(origin, name, basis)?)
                    }
                    BohrZielDto::Punkt { punkt } => {
                        HoleTarget::Point(point_from(origin, name, punkt)?)
                    }
                },
            },
            BohrGrenzeDto::Alle => HoleExtent::All,
        },
        flip: d.umkehren,
        participants: if d.automatisch {
            Participants::Auto
        } else {
            Participants::Fixed(d.beteiligte.iter().map(body_from).collect())
        },
        kept: d
            .verlorene_punkte
            .iter()
            .map(|k| {
                let mut at = k.lage;
                for x in &mut at {
                    *x = n(|| tr!("hole-point"), *x)?;
                }
                Ok(KeptPoint {
                    sketch: FeatureId(k.skizze),
                    point: PointId::from_index(sketch_index(origin, name, k.punkt)?),
                    at: DVec3::new(at[0], at[1], at[2]),
                })
            })
            .collect::<Result<_>>()?,
    })
}

fn curve_at_to(at: CurveAt) -> KurvenstelleDto {
    match at {
        CurveAt::Start => KurvenstelleDto::Anfang,
        CurveAt::Middle => KurvenstelleDto::Mitte,
        CurveAt::End => KurvenstelleDto::Ende,
        CurveAt::Center => KurvenstelleDto::Mittelpunkt,
    }
}

fn curve_at_from(d: KurvenstelleDto) -> CurveAt {
    match d {
        KurvenstelleDto::Anfang => CurveAt::Start,
        KurvenstelleDto::Mitte => CurveAt::Middle,
        KurvenstelleDto::Ende => CurveAt::End,
        KurvenstelleDto::Mittelpunkt => CurveAt::Center,
    }
}

fn art_to(a: &BlendArt) -> BlendArtDto {
    match a {
        BlendArt::Rundung { radius } => BlendArtDto::Rundung { radius: *radius },
        BlendArt::RundungVariabel { punkte } => BlendArtDto::RundungVariabel {
            punkte: punkte.iter().map(|(p, r)| [*p, *r]).collect(),
        },
        BlendArt::FaseGleich { abstand } => BlendArtDto::FaseGleich { abstand: *abstand },
        BlendArt::FaseZwei { abstand1, abstand2 } => BlendArtDto::FaseZwei {
            abstand1: *abstand1,
            abstand2: *abstand2,
        },
        BlendArt::FaseWinkel { abstand, winkel } => BlendArtDto::FaseWinkel {
            abstand: *abstand,
            winkel: *winkel,
        },
    }
}

fn art_from(origin: &str, name: &str, d: &BlendArtDto) -> Result<BlendArt> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    Ok(match d {
        BlendArtDto::Rundung { radius } => BlendArt::Rundung {
            radius: n(|| tr!("proj-l-radius"), *radius)?,
        },
        BlendArtDto::RundungVariabel { punkte } => {
            check_len(origin, &|| tr!("proj-l-radius-points"), punkte.len())?;
            BlendArt::RundungVariabel {
                punkte: punkte
                    .iter()
                    .map(|[p, r]| {
                        Ok((
                            n(|| tr!("proj-l-position"), *p)?,
                            n(|| tr!("proj-l-radius"), *r)?,
                        ))
                    })
                    .collect::<Result<Vec<_>>>()?,
            }
        }
        BlendArtDto::FaseGleich { abstand } => BlendArt::FaseGleich {
            abstand: n(|| tr!("proj-l-distance"), *abstand)?,
        },
        BlendArtDto::FaseZwei { abstand1, abstand2 } => BlendArt::FaseZwei {
            abstand1: n(|| tr!("proj-l-distance-1"), *abstand1)?,
            abstand2: n(|| tr!("proj-l-distance-2"), *abstand2)?,
        },
        BlendArtDto::FaseWinkel { abstand, winkel } => BlendArt::FaseWinkel {
            abstand: n(|| tr!("proj-l-distance"), *abstand)?,
            winkel: n(|| tr!("proj-l-angle"), *winkel)?,
        },
    })
}

fn shell_to(s: &ShellSpec) -> KindDto {
    KindDto::Schale {
        ziele: s
            .targets
            .iter()
            .map(|t| SchaleZielDto {
                koerper: body_to(&t.body),
                flaechen: t.faces.iter().map(face_to).collect(),
            })
            .collect(),
        tangentenkette: s.tangent_chain,
        wandungstyp: match s.kind {
            ShellKind::Sharp => "scharf",
            ShellKind::Rounded => "abgerundet",
        }
        .into(),
        richtung: match s.direction {
            ShellDirection::Inside => "innen",
            ShellDirection::Outside => "aussen",
            ShellDirection::Both => "beide",
        }
        .into(),
        innere_dicke: s.inside,
        aeussere_dicke: s.outside,
    }
}

fn shell_targets_from(origin: &str, name: &str, d: &[SchaleZielDto]) -> Result<Vec<ShellTarget>> {
    if d.is_empty() {
        return Err(feature_corrupt(origin, name, tr!("feature-shell-no-body")));
    }
    if d.len() > MAX_SHELL_PICKS || d.iter().any(|t| t.flaechen.len() > MAX_SHELL_PICKS) {
        let max = MAX_SHELL_PICKS.to_string();
        let msg = tr!("feature-shell-too-many", max = max);
        return Err(feature_corrupt(origin, name, msg));
    }
    d.iter()
        .map(|t| {
            Ok(ShellTarget {
                body: body_from(&t.koerper),
                faces: t
                    .flaechen
                    .iter()
                    .map(|f| face_from(origin, name, f))
                    .collect::<Result<Vec<_>>>()?,
            })
        })
        .collect()
}

fn thread_to(t: &ThreadFeature) -> GewindeDto {
    GewindeDto {
        auswahl: t.picks.iter().map(pick_to).collect(),
        norm: thread_standard_to(t.thread.standard),
        bezeichnung: t.thread.designation.clone(),
        klasse: t.thread.class.clone(),
        linksgewinde: !t.thread.right_handed,
        masse: thread_dims_to(&t.thread.dims),
        innen: t.internal,
        bereich: t.part.map(|p| GewindeTeilDto {
            ende: match p.end {
                ThreadEnd::Low => GewindeEndeDto::Unten,
                ThreadEnd::High => GewindeEndeDto::Oben,
            },
            laenge: p.length,
            versatz: p.offset,
        }),
        modelliert: t.modeled,
    }
}

/// Schritt „Gewinde“ aus der Datei. Negative Länge und negativen Versatz prüft
/// [`check_thread_part`], sobald die Formeln gelesen sind.
fn thread_from(origin: &str, name: &str, d: &GewindeDto) -> Result<ThreadFeature> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    Ok(ThreadFeature {
        picks: picks_from(origin, name, &d.auswahl)?,
        thread: thread_spec_from(
            origin,
            name,
            d.norm,
            [&d.bezeichnung, &d.klasse],
            d.linksgewinde,
            &d.masse,
        )?,
        internal: d.innen,
        part: match &d.bereich {
            Some(b) => Some(ThreadPart {
                end: match b.ende {
                    GewindeEndeDto::Unten => ThreadEnd::Low,
                    GewindeEndeDto::Oben => ThreadEnd::High,
                },
                length: n(|| tr!("hole-field-thread-length"), b.laenge)?,
                offset: n(|| tr!("hole-field-thread-offset"), b.versatz)?,
            }),
            None => None,
        },
        modeled: d.modelliert,
    })
}

/// Länge und Versatz eines Teilgewindes sind nicht negativ. Ein Wert aus einer Formel darf es sein:
/// Er entsteht im Programm (Fehler am Schritt), und das Projekt muss speicherbar bleiben.
fn check_thread_part(
    origin: &str,
    name: &str,
    kind: &FeatureKind,
    formulas: &Formulas,
) -> Result<()> {
    let FeatureKind::Thread(t) = kind else {
        return Ok(());
    };
    let Some(p) = &t.part else {
        return Ok(());
    };
    let bad = |x: f64, key: FieldKey| x < 0.0 && !formulas.contains_key(&key);
    if bad(p.length, FieldKey::GewindeLaenge) {
        let msg = tr!("thread-error-length-value");
        return Err(feature_corrupt(origin, name, msg));
    }
    if bad(p.offset, FieldKey::GewindeVersatz) {
        let msg = tr!("thread-error-offset-value");
        return Err(feature_corrupt(origin, name, msg));
    }
    Ok(())
}

fn bool_op_to(op: BoolOp) -> String {
    match op {
        BoolOp::Union => "vereinigen",
        BoolOp::Difference => "abziehen",
        BoolOp::Intersection => "schneiden",
    }
    .into()
}

fn bool_op_from(origin: &str, name: &str, d: &str) -> Result<BoolOp> {
    match d {
        "vereinigen" => Ok(BoolOp::Union),
        "abziehen" => Ok(BoolOp::Difference),
        "schneiden" => Ok(BoolOp::Intersection),
        other => {
            let msg = tr!("proj-unknown-operation", value = other);
            Err(feature_corrupt(origin, name, msg))
        }
    }
}

/// Zahl der Einträge einer Auswahl: mindestens einer, höchstens [`MAX_SPLIT_PICKS`].
fn check_pick_count(origin: &str, name: &str, n: usize) -> Result<()> {
    let msg = match n {
        0 => tr!("proj-pick-empty"),
        n if n > MAX_SPLIT_PICKS => {
            tr!("feature-shell-too-many", max = MAX_SPLIT_PICKS.to_string())
        }
        _ => return Ok(()),
    };
    Err(feature_corrupt(origin, name, msg))
}

fn bodies_from(origin: &str, name: &str, d: &[BodyRefDto]) -> Result<Vec<BodyRef>> {
    check_pick_count(origin, name, d.len())?;
    Ok(d.iter().map(body_from).collect())
}

fn split_tool_to(t: &SplitTool) -> TeilungswerkzeugDto {
    match t {
        SplitTool::Plane(b) => TeilungswerkzeugDto::Ebene { ebene: base_to(b) },
        SplitTool::Face(f) => TeilungswerkzeugDto::Flaeche {
            flaeche: face_to(f),
        },
        SplitTool::Curve {
            sketch,
            curve,
            chain,
        } => TeilungswerkzeugDto::Kurve {
            skizze: sketch.0,
            kurve: curve.index(),
            kette: *chain,
        },
        SplitTool::Body(b) => TeilungswerkzeugDto::Koerper {
            koerper: body_to(b),
        },
    }
}

fn split_tools_from(origin: &str, name: &str, d: &[TeilungswerkzeugDto]) -> Result<Vec<SplitTool>> {
    check_pick_count(origin, name, d.len())?;
    d.iter().map(|t| split_tool_from(origin, name, t)).collect()
}

fn split_tool_from(origin: &str, name: &str, t: &TeilungswerkzeugDto) -> Result<SplitTool> {
    Ok(match t {
        TeilungswerkzeugDto::Ebene { ebene } => SplitTool::Plane(base_from(origin, name, ebene)?),
        TeilungswerkzeugDto::Flaeche { flaeche } => {
            SplitTool::Face(face_from(origin, name, flaeche)?)
        }
        TeilungswerkzeugDto::Kurve {
            skizze,
            kurve,
            kette,
        } => SplitTool::Curve {
            sketch: FeatureId(*skizze),
            curve: CurveId::from_index(sketch_index(origin, name, *kurve)?),
            chain: *kette,
        },
        TeilungswerkzeugDto::Koerper { koerper } => SplitTool::Body(body_from(koerper)),
    })
}

fn taper_to(s: &TaperSpec) -> KindDto {
    let tools = |list: &[PartingTool]| {
        let tool = |t: &PartingTool| match t {
            PartingTool::Tool(t) => TrennwerkzeugDto::Werkzeug {
                werkzeug: split_tool_to(t),
            },
            PartingTool::Edge(e) => TrennwerkzeugDto::Kante { kante: edge_to(e) },
        };
        list.iter().map(tool).collect()
    };
    let sides = |e: TaperExtent| -> String {
        match e {
            TaperExtent::One => "eine",
            TaperExtent::Two => "zwei",
            TaperExtent::Symmetric => "symmetrisch",
        }
        .into()
    };
    KindDto::Verjuengung {
        auswahl: s.picks.iter().map(pick_to).collect(),
        tangentenkette: s.tangent_chain,
        zugrichtung: base_to(&s.pull),
        umkehren: s.flip,
        verjuengungstyp: match &s.kind {
            TaperType::Plane { absolute, sides: e } => VerjuengungstypDto::Ebene {
                absolut: *absolute,
                seiten: sides(*e),
            },
            TaperType::Fixed { tools: t, sides: e } => VerjuengungstypDto::FugeFixieren {
                werkzeuge: tools(t),
                seiten: sides(*e),
            },
            TaperType::Moving {
                tools: t,
                side,
                fixed,
            } => VerjuengungstypDto::FugeVerschieben {
                werkzeuge: tools(t),
                seite: match side {
                    MovingSide::Above => "darueber",
                    MovingSide::Below => "darunter",
                    MovingSide::Both => "beide",
                }
                .into(),
                feste_kanten: fixed.iter().map(edge_to).collect(),
            },
        },
        winkel: s.angle,
        winkel2: s.angle2,
    }
}

fn taper_type_from(origin: &str, name: &str, d: &VerjuengungstypDto) -> Result<TaperType> {
    let unknown = |v: &str| feature_corrupt(origin, name, tr!("proj-unknown-operation", value = v));
    let tools = |list: &[TrennwerkzeugDto]| {
        check_pick_count(origin, name, list.len())?;
        let tool = |t: &TrennwerkzeugDto| {
            Ok(match t {
                TrennwerkzeugDto::Werkzeug { werkzeug } => {
                    PartingTool::Tool(split_tool_from(origin, name, werkzeug)?)
                }
                TrennwerkzeugDto::Kante { kante } => {
                    PartingTool::Edge(edge_from(origin, name, kante)?)
                }
            })
        };
        list.iter().map(tool).collect::<Result<Vec<_>>>()
    };
    let sides = |v: &str| match v {
        "eine" => Ok(TaperExtent::One),
        "zwei" => Ok(TaperExtent::Two),
        "symmetrisch" => Ok(TaperExtent::Symmetric),
        other => Err(unknown(other)),
    };
    Ok(match d {
        VerjuengungstypDto::Ebene { absolut, seiten } => TaperType::Plane {
            absolute: *absolut,
            sides: sides(seiten)?,
        },
        VerjuengungstypDto::FugeFixieren { werkzeuge, seiten } => TaperType::Fixed {
            tools: tools(werkzeuge)?,
            sides: sides(seiten)?,
        },
        VerjuengungstypDto::FugeVerschieben {
            werkzeuge,
            seite,
            feste_kanten,
        } => {
            // Feste Kanten sind freiwillig.
            check_pick_count(origin, name, feste_kanten.len().max(1))?;
            TaperType::Moving {
                tools: tools(werkzeuge)?,
                side: match seite.as_str() {
                    "darueber" => MovingSide::Above,
                    "darunter" => MovingSide::Below,
                    "beide" => MovingSide::Both,
                    other => return Err(unknown(other)),
                },
                fixed: feste_kanten
                    .iter()
                    .map(|k| edge_from(origin, name, k))
                    .collect::<Result<_>>()?,
            }
        }
    })
}

fn pick_to(p: &FacePick) -> FlaechenWahlDto {
    FlaechenWahlDto {
        koerper: body_to(&p.body),
        flaechen: p.faces.iter().map(face_to).collect(),
    }
}

fn picks_from(origin: &str, name: &str, d: &[FlaechenWahlDto]) -> Result<Vec<FacePick>> {
    if d.is_empty() || d.iter().any(|p| p.flaechen.is_empty()) {
        return Err(feature_corrupt(
            origin,
            name,
            tr!("feature-face-edit-no-face"),
        ));
    }
    if d.len() > MAX_FACE_PICKS || d.iter().any(|p| p.flaechen.len() > MAX_FACE_PICKS) {
        let max = MAX_FACE_PICKS.to_string();
        let msg = tr!("feature-shell-too-many", max = max);
        return Err(feature_corrupt(origin, name, msg));
    }
    d.iter()
        .map(|p| {
            Ok(FacePick {
                body: body_from(&p.koerper),
                faces: p
                    .flaechen
                    .iter()
                    .map(|f| face_from(origin, name, f))
                    .collect::<Result<_>>()?,
            })
        })
        .collect()
}

fn shell_kind_from(origin: &str, name: &str, d: &str) -> Result<ShellKind> {
    match d {
        "scharf" => Ok(ShellKind::Sharp),
        "abgerundet" => Ok(ShellKind::Rounded),
        other => Err(feature_corrupt(
            origin,
            name,
            tr!("proj-unknown-shell-kind", value = other),
        )),
    }
}

fn shell_direction_from(origin: &str, name: &str, d: &str) -> Result<ShellDirection> {
    match d {
        "innen" => Ok(ShellDirection::Inside),
        "aussen" => Ok(ShellDirection::Outside),
        "beide" => Ok(ShellDirection::Both),
        other => Err(feature_corrupt(
            origin,
            name,
            tr!("proj-unknown-shell-direction", value = other),
        )),
    }
}

/// Liest die Art eines Features; `dissolved` zählt die beim Laden aufgelösten Muster mit.
fn kind_from(origin: &str, name: &str, d: &KindDto, dissolved: &mut usize) -> Result<FeatureKind> {
    let n = |label: Label, x: f64| num(origin, &|| field_label(name, label()), x);
    let v = |label: Label, x: V3| dv3(origin, &|| field_label(name, label()), x);
    Ok(match d {
        KindDto::Skizze(s) => {
            check_len(origin, &|| tr!("proj-l-edge-copies"), s.kopien.len())?;
            let (sketch, n) = sketch_from(origin, name, &s.skizze)?;
            *dissolved += n;
            let formulas = sketch_formulas_from(origin, name, s, &sketch)?;
            let text_formulas = text_formulas_from(origin, name, s, &sketch)?;
            let mut sf = SketchFeature {
                sketch,
                plane: match base_from(origin, name, &s.lage)? {
                    PlaneBase::Standard(p) => SketchPlane::Standard(p),
                    PlaneBase::Face(r) => SketchPlane::OnFace(r),
                    PlaneBase::Plane(id) => SketchPlane::OnPlane(id),
                    PlaneBase::Ucs(id, p) => SketchPlane::OnUcs(id, p),
                },
                copies: s
                    .kopien
                    .iter()
                    .map(|c| copy_from(origin, name, c))
                    .collect::<Result<Vec<_>>>()?,
                formulas,
                text_formulas,
            };
            // Eine Projektion, deren Kurve in der Skizze nicht mehr lebt, ist tot und fällt beim
            // Laden weg (wie beim Bearbeiten).
            sf.prune_copies();
            FeatureKind::Sketch(sf)
        }
        KindDto::Quader { groesse, ursprung } => FeatureKind::Box {
            size: v(|| tr!("proj-l-size"), *groesse)?,
            origin: v(|| tr!("proj-l-origin"), *ursprung)?,
        },
        KindDto::Zylinder {
            radius,
            hoehe,
            ursprung,
        } => FeatureKind::Cylinder {
            radius: n(|| tr!("proj-l-radius"), *radius)?,
            height: n(|| tr!("proj-l-height"), *hoehe)?,
            origin: v(|| tr!("proj-l-origin"), *ursprung)?,
        },
        KindDto::Kugel { radius, ursprung } => FeatureKind::Sphere {
            radius: n(|| tr!("proj-l-radius"), *radius)?,
            origin: v(|| tr!("proj-l-origin"), *ursprung)?,
        },
        KindDto::Kegel {
            radius,
            hoehe,
            ursprung,
        } => FeatureKind::Cone {
            radius: n(|| tr!("proj-l-radius"), *radius)?,
            height: n(|| tr!("proj-l-height"), *hoehe)?,
            origin: v(|| tr!("proj-l-origin"), *ursprung)?,
        },
        KindDto::Extrusion {
            skizze,
            profil,
            profile,
            hoehe,
            verjuengung,
            flaechen,
            kurven,
            optionen,
        } => FeatureKind::Extrude {
            sketch: FeatureId(*skizze),
            profiles: profile_sel_from(
                origin,
                name,
                *profil,
                profile.as_deref(),
                flaechen.as_deref(),
                kurven.as_deref(),
            )?,
            height: n(|| tr!("proj-l-height"), *hoehe)?,
            taper: n(|| tr!("extrude-taper"), *verjuengung)?,
            options: match optionen {
                Some(o) => Some(options_from(origin, name, o)?).filter(|o| !o.is_default()),
                None => None,
            }
            .map(Box::new),
        },
        KindDto::Rotation {
            skizze,
            profil,
            profile,
            achse,
            flaechen,
            kurven,
            optionen,
        } => FeatureKind::Revolve {
            sketch: FeatureId(*skizze),
            profiles: profile_sel_from(
                origin,
                name,
                *profil,
                profile.as_deref(),
                flaechen.as_deref(),
                kurven.as_deref(),
            )?,
            axis: CurveId::from_index(sketch_index(origin, name, *achse)?),
            options: match optionen {
                Some(o) => Some(revolve_options_from(origin, name, o)?.normalized())
                    .filter(|o| !o.is_default()),
                None => None,
            }
            .map(Box::new),
        },
        KindDto::Boolesch {
            ziel,
            werkzeug,
            operation,
        } => FeatureKind::Boolean {
            target: body_from(ziel),
            tool: body_from(werkzeug),
            op: bool_op_from(origin, name, operation)?,
        },
        KindDto::KoerperVerschieben { koerper, bewegung } => {
            check_bodies(origin, name, koerper.len())?;
            FeatureKind::MoveBodies(BodyMove {
                bodies: koerper
                    .iter()
                    .map(|b| step_body_from(origin, name, b))
                    .collect::<Result<_>>()?,
                motion: motion_from(origin, name, bewegung)?,
            })
        }
        KindDto::KoerperSkalieren {
            koerper,
            punkt,
            faktoren,
        } => {
            check_bodies(origin, name, koerper.len())?;
            FeatureKind::ScaleBodies(BodyScale {
                bodies: koerper
                    .iter()
                    .map(|b| step_body_from(origin, name, b))
                    .collect::<Result<_>>()?,
                point: point_from(origin, name, punkt)?,
                factors: factors_from(origin, name, faktoren)?,
            })
        }
        KindDto::KoerperKopieren { kopien } => {
            check_bodies(origin, name, kopien.len())?;
            let item = |k: &KopieDto| {
                if k.name.trim().is_empty() {
                    return Err(feature_corrupt(origin, name, tr!("feature-name-empty")));
                }
                Ok(CopyItem {
                    body: step_body_from(origin, name, &k.koerper)?,
                    name: k.name.clone(),
                })
            };
            FeatureKind::CopyBodies(BodyCopy {
                items: kopien.iter().map(item).collect::<Result<_>>()?,
            })
        }
        KindDto::Anordnung {
            koerper,
            konstruktion,
            schritte,
            berechnen,
            flaechen,
            lage,
            abgewaehlt,
            namen,
        } => FeatureKind::Pattern(Box::new(PatternStep {
            objects: placed_objects_from(
                origin,
                name,
                koerper,
                konstruktion.as_deref(),
                (schritte, berechnen.as_deref()),
                flaechen,
                namen,
            )?,
            layout: pattern_layout_from(origin, name, lage)?,
            suppressed: {
                let what = || field_label(name, tr!("feature-label-pattern"));
                check_len(origin, &what, abgewaehlt.len())?;
                abgewaehlt.clone()
            },
            names: namen.clone(),
        })),
        KindDto::Spiegeln {
            koerper,
            konstruktion,
            schritte,
            berechnen,
            flaechen,
            ebene,
            verbinden,
            namen,
        } => FeatureKind::Mirror(Box::new(MirrorStep {
            objects: placed_objects_from(
                origin,
                name,
                koerper,
                konstruktion.as_deref(),
                (schritte, berechnen.as_deref()),
                flaechen,
                namen,
            )?,
            plane: base_from(origin, name, ebene)?,
            join: *verbinden,
            names: namen.clone(),
        })),
        KindDto::KoerperEntfernen { koerper } => FeatureKind::RemoveBody {
            body: step_body_from(origin, name, koerper)?,
        },
        KindDto::Verschieben { koerper, versatz } => FeatureKind::Move {
            body: body_from(koerper),
            delta: v(|| tr!("proj-l-offset"), *versatz)?,
        },
        KindDto::Verrunden {
            koerper,
            kanten,
            art,
            tangentenkette,
        } => {
            check_len(origin, &|| tr!("proj-l-edges"), kanten.len())?;
            if kanten.is_empty() {
                return Err(ProjectError::corrupt(
                    origin,
                    tr!(
                        "proj-ctx-feature",
                        name = name,
                        msg = tr!("proj-no-edge-selected")
                    ),
                ));
            }
            FeatureKind::Verrunden {
                body: body_from(koerper),
                edges: kanten
                    .iter()
                    .map(|k| edge_from(origin, name, k))
                    .collect::<Result<Vec<_>>>()?,
                art: art_from(origin, name, art)?,
                tangentenkette: *tangentenkette,
            }
        }
        KindDto::Kombinieren {
            ziel,
            werkzeuge,
            operation,
            werkzeuge_behalten,
        } => FeatureKind::Combine(CombineSpec {
            target: body_from(ziel),
            tools: bodies_from(origin, name, werkzeuge)?,
            op: bool_op_from(origin, name, operation)?,
            keep_tools: *werkzeuge_behalten,
        }),
        KindDto::KoerperTeilen {
            koerper,
            werkzeuge,
            erweitern,
        } => FeatureKind::SplitBody(SplitBodySpec {
            bodies: bodies_from(origin, name, koerper)?,
            tools: split_tools_from(origin, name, werkzeuge)?,
            extend: *erweitern,
        }),
        KindDto::FlaecheTeilen {
            auswahl,
            werkzeuge,
            teilungstyp,
        } => FeatureKind::SplitFace(SplitFaceSpec {
            faces: picks_from(origin, name, auswahl)?,
            tools: split_tools_from(origin, name, werkzeuge)?,
            kind: match teilungstyp {
                TeilungstypDto::Flaechenschnitt { erweitern } => {
                    FaceSplitKind::Surface { extend: *erweitern }
                }
                TeilungstypDto::Vektor { richtung } => {
                    FaceSplitKind::Vector(direction_from(origin, name, richtung)?)
                }
                TeilungstypDto::NaechsterPunkt => FaceSplitKind::Closest,
            },
        }),
        KindDto::SilhouetteTeilen {
            koerper,
            richtung,
            vorgang,
        } => FeatureKind::SilhouetteSplit(SilhouetteSpec {
            body: body_from(koerper),
            view: direction_from(origin, name, richtung)?,
            kind: match vorgang.as_str() {
                "flaechen" => SilhouetteKind::Faces,
                "wandung" => SilhouetteKind::Shell,
                "volumen" => SilhouetteKind::Solid,
                other => {
                    let msg = tr!("proj-unknown-operation", value = other);
                    return Err(feature_corrupt(origin, name, msg));
                }
            },
        }),
        KindDto::FlaecheVersetzen { auswahl, abstand } => {
            FeatureKind::OffsetFaces(OffsetFacesSpec {
                picks: picks_from(origin, name, auswahl)?,
                distance: n(|| tr!("proj-l-distance"), *abstand)?,
            })
        }
        KindDto::Verjuengung {
            auswahl,
            tangentenkette,
            zugrichtung,
            umkehren,
            verjuengungstyp,
            winkel,
            winkel2,
        } => {
            // Ein Winkel über der Grenze (aus einer Formel) ist ein Fehler des Schritts, nicht der
            // Datei: Das Dokument muss sich weiter speichern und öffnen lassen.
            let angle = |v: f64| n(|| tr!("feature-unit-angle"), v);
            FeatureKind::Taper(TaperSpec {
                picks: picks_from(origin, name, auswahl)?,
                tangent_chain: *tangentenkette,
                pull: base_from(origin, name, zugrichtung)?,
                flip: *umkehren,
                kind: taper_type_from(origin, name, verjuengungstyp)?,
                angle: angle(*winkel)?,
                angle2: angle(*winkel2)?,
            })
        }
        KindDto::FlaechenVerschieben { auswahl, bewegung } => {
            let motion = motion_from(origin, name, bewegung)?;
            if matches!(motion, Motion::Align { .. }) {
                let msg = tr!("feature-move-faces-align");
                return Err(feature_corrupt(origin, name, msg));
            }
            FeatureKind::MoveFaces(MoveFacesSpec {
                picks: picks_from(origin, name, auswahl)?,
                motion,
            })
        }
        KindDto::FlaecheErsetzen {
            auswahl,
            tangentenkette,
            ziel,
        } => FeatureKind::ReplaceFaces(ReplaceFacesSpec {
            picks: picks_from(origin, name, auswahl)?,
            tangent_chain: *tangentenkette,
            target: match ziel {
                ErsatzDto::Ebene { ebene } => ReplaceWith::Plane(base_from(origin, name, ebene)?),
                ErsatzDto::Flaeche { flaeche } => {
                    ReplaceWith::Face(face_from(origin, name, flaeche)?)
                }
            },
        }),
        KindDto::Schale {
            ziele,
            tangentenkette,
            wandungstyp,
            richtung,
            innere_dicke,
            aeussere_dicke,
        } => FeatureKind::Shell(ShellSpec {
            targets: shell_targets_from(origin, name, ziele)?,
            tangent_chain: *tangentenkette,
            kind: shell_kind_from(origin, name, wandungstyp)?,
            direction: shell_direction_from(origin, name, richtung)?,
            inside: n(|| tr!("proj-l-shell-inside"), *innere_dicke)?,
            outside: n(|| tr!("proj-l-shell-outside"), *aeussere_dicke)?,
        }),
        KindDto::NetzKoerper {
            netz,
            versatz,
            drehung,
            massstab,
        } => {
            let [x, y, z, w] = *drehung;
            FeatureKind::MeshBody {
                mesh: MeshId(*netz),
                offset: v(|| tr!("proj-l-position"), *versatz)?,
                rotation: DQuat::from_xyzw(
                    n(|| tr!("proj-l-rotation"), x)?,
                    n(|| tr!("proj-l-rotation"), y)?,
                    n(|| tr!("proj-l-rotation"), z)?,
                    n(|| tr!("proj-l-rotation"), w)?,
                ),
                scale: n(|| tr!("proj-l-scale"), *massstab)?,
            }
        }
        KindDto::StepKoerper { form } => FeatureKind::StepBody {
            shape: StepShapeId(*form),
        },
        KindDto::Konstruktionsebene(p) => FeatureKind::Plane(plane_from(origin, name, p)?),
        KindDto::Konstruktionsachse(a) => FeatureKind::Axis(axis_from(origin, name, a)?),
        KindDto::Konstruktionspunkt(p) => {
            FeatureKind::Point(construction_point_from(origin, name, p)?)
        }
        KindDto::Bohrung(h) => FeatureKind::Hole(Box::new(hole_from(origin, name, h)?)),
        KindDto::Gewinde(t) => FeatureKind::Thread(Box::new(thread_from(origin, name, t)?)),
        KindDto::Benutzerkoordinatensystem(b) => FeatureKind::Ucs(ucs_from(origin, name, b)?),
        KindDto::Leinwand(c) => FeatureKind::Canvas(canvas_from(origin, name, c)?),
        KindDto::PluginKoerper(p) => {
            FeatureKind::PluginBody(Box::new(plugin_body_from(origin, name, p)?))
        }
    })
}

// ---- Parameter und Formeln (Format 9) ---------------------------------------------------

const PARAM_UNITS: [(ParamUnit, &str); 3] = [
    (ParamUnit::Length, "laenge"),
    (ParamUnit::Angle, "winkel"),
    (ParamUnit::Number, "zahl"),
];

fn too_long(text: &str, max: usize) -> bool {
    text.chars().count() > max
}

/// Prüft die Länge einer Formel aus der Datei; ob sie sich auswerten lässt, entscheidet erst
/// das Dokument (eine kaputte Feature-Formel lädt, Spec §4a.7).
fn formula_from(origin: &str, what: &str, text: &str) -> Result<String> {
    if too_long(text, MAX_FORMULA_CHARS) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-formula-too-long",
                what = what,
                max = MAX_FORMULA_CHARS.to_string()
            ),
        ));
    }
    Ok(text.to_string())
}

/// Formeln einer Skizze: nur an lebenden, bestimmenden Maßen (Index in `abhaengigkeiten`),
/// jede Abhängigkeit höchstens einmal. An abgeschalteten Maßen bleiben Formeln erlaubt.
fn sketch_formulas_from(
    origin: &str,
    feature: &str,
    d: &SketchFeatureDto,
    sketch: &Sketch,
) -> Result<SketchFormulas> {
    let bad =
        |m: &str| ProjectError::corrupt(origin, tr!("proj-ctx-feature", name = feature, msg = m));
    let mut out = SketchFormulas::new();
    for f in &d.formeln {
        // Erst gegen die Länge der Liste prüfen: `from_index` schneidet sonst große Zahlen ab.
        if f.abhaengigkeit >= d.skizze.abhaengigkeiten.len() {
            return Err(bad(&tr!("proj-formula-missing-constraint")));
        }
        let id = ConstraintId::from_index(f.abhaengigkeit);
        match sketch.constraint(id) {
            None => return Err(bad(&tr!("proj-formula-missing-constraint"))),
            Some(c) if !c.kind.is_dimension() || c.driven => {
                return Err(bad(&tr!("proj-formula-not-driving")));
            }
            Some(_) => {}
        }
        let text = formula_from(origin, &tr!("proj-w-quoted", name = feature), &f.formel)?;
        if out.insert(id, text).is_some() {
            return Err(bad(&tr!("proj-formula-twice")));
        }
    }
    Ok(out)
}

/// Höhenformeln der Texte einer Skizze (ab Format 22): nur an lebenden Texten (Index in
/// `texte`), jeder Text höchstens einmal.
fn text_formulas_from(
    origin: &str,
    feature: &str,
    d: &SketchFeatureDto,
    sketch: &Sketch,
) -> Result<TextFormulas> {
    let bad =
        |m: &str| ProjectError::corrupt(origin, tr!("proj-ctx-feature", name = feature, msg = m));
    let mut out = TextFormulas::new();
    for f in &d.hoehenformeln {
        // Erst gegen die Länge der Liste prüfen: `from_index` schneidet sonst große Zahlen ab.
        if f.text >= d.skizze.texte.len() {
            return Err(bad(&tr!("proj-text-formula-missing-text")));
        }
        let id = TextId::from_index(f.text);
        if sketch.text(id).is_none() {
            return Err(bad(&tr!("proj-text-formula-missing-text")));
        }
        let text = formula_from(origin, &tr!("proj-w-quoted", name = feature), &f.formel)?;
        if out.insert(id, text).is_some() {
            return Err(bad(&tr!("proj-text-formula-twice")));
        }
    }
    Ok(out)
}

/// Liest die Skizzengruppen (ab Format 22): Kennungen eindeutig, die übergeordnete Gruppe steht
/// in der Datei (ohne Kreis), jede genannte Skizze ist ein Skizzen-Feature der Datei und steht
/// in höchstens einer Gruppe. Die nächste Kennung (`naechste_gruppe`) ist mindestens größte + 1;
/// fehlt sie, ist sie größte + 1 (ohne Gruppen 0).
fn sketch_groups_from(origin: &str, file: &VersionFile) -> Result<SketchGroups> {
    let bad = |m: String| ProjectError::corrupt(origin, m);
    let sketches: HashSet<u64> = file
        .features
        .iter()
        .filter(|f| matches!(f.art, KindDto::Skizze(_)))
        .map(|f| f.id)
        .collect();
    let mut out = SketchGroups::default();
    let mut parent_of: HashMap<u64, Option<u64>> = HashMap::new();
    for g in &file.skizzengruppen {
        if parent_of.insert(g.kennung, g.eltern).is_some() {
            return Err(bad(tr!(
                "proj-sketch-group-twice",
                id = g.kennung.to_string()
            )));
        }
    }
    for g in &file.skizzengruppen {
        // Der Weg nach oben muss nach höchstens so vielen Schritten, wie es Gruppen gibt, oben
        // ankommen; sonst fehlt eine Gruppe oder es gibt einen Kreis.
        let mut at = g.eltern;
        let mut steps = 0;
        while let Some(p) = at {
            match parent_of.get(&p) {
                Some(next) if steps < parent_of.len() && p != g.kennung => {
                    at = *next;
                    steps += 1;
                }
                _ => {
                    return Err(bad(tr!(
                        "proj-sketch-group-parent",
                        id = g.kennung.to_string()
                    )));
                }
            }
        }
        check_len(origin, &|| tr!("proj-l-sketch-groups"), g.skizzen.len())?;
        for s in &g.skizzen {
            if !sketches.contains(s) {
                return Err(bad(tr!(
                    "proj-sketch-group-not-sketch",
                    id = g.kennung.to_string(),
                    feature = s.to_string()
                )));
            }
            if out
                .member
                .insert(FeatureId(*s), SketchGroupId(g.kennung))
                .is_some()
            {
                return Err(bad(tr!(
                    "proj-sketch-group-member-twice",
                    feature = s.to_string()
                )));
            }
        }
        out.groups.push(SketchGroup {
            id: SketchGroupId(g.kennung),
            name: g.name.clone(),
            parent: g.eltern.map(SketchGroupId),
            hidden: g.aus,
        });
    }
    let min = match out.groups.iter().map(|g| g.id.0).max() {
        Some(m) => m
            .checked_add(1)
            .ok_or_else(|| bad(tr!("proj-sketch-group-id-max")))?,
        None => 0,
    };
    out.next = match file.naechste_gruppe {
        0 => min,
        n if n < min => {
            return Err(bad(tr!(
                "proj-sketch-group-next-small",
                next = n.to_string(),
                min = min.to_string()
            )));
        }
        n => n,
    };
    Ok(out)
}

/// Ob der Stand Material- oder Analysedaten braucht (Format 25): eine Zuweisung, ein bewusst
/// gesetztes Standardmaterial (auch Stahl, Spec §6), eine Kopie im Entwurf oder eine Analyse
/// (auch ein vergebener Analysezähler). „Kein Eintrag“ heißt kein Material.
fn needs_materials(m: &DocMaterials) -> bool {
    !m.is_default()
}

/// Material und Analysen für die Datei; `None`, wenn der Stand sie nicht braucht (das Feld fehlt
/// dann, alte Dateien bleiben Byte für Byte).
fn materials_to(m: &DocMaterials) -> Option<MaterialienDto> {
    if !needs_materials(m) {
        return None;
    }
    let key = |k: &BodyKey| [k.feature, u64::from(k.index)];
    Some(MaterialienDto {
        standard: m.default.clone(),
        entwurf: m
            .in_design
            .iter()
            .map(|x| {
                // Farbe und Glanz nur, wenn sie vom Bibliothekswert abweichen (Format 27).
                let own = material_look_differs(x);
                MaterialDto {
                    kennung: x.id.clone(),
                    name: (!x.name.is_empty()).then(|| x.name.clone()),
                    dichte: x.density,
                    farbe: own.then(|| format_color(x.color)),
                    glanz: own.then(|| x.gloss.id().to_string()),
                }
            })
            .collect(),
        zuweisungen: m
            .assigned
            .iter()
            .map(|(k, id)| MaterialZuweisungDto {
                koerper: key(k),
                material: id.clone(),
            })
            .collect(),
        // Querschnitte (Format 29), Zebras (30), Krümmungskarten und Minimalradius-Analysen (31)
        // stehen nur in ihren eigenen Listen, nie hier.
        analysen: m
            .analyses
            .iter()
            .filter(|a| a.is_center_of_mass())
            .map(|a| AnalyseDto {
                kennung: u64::from(a.id),
                name: a.name.clone(),
                koerper: a.bodies().iter().map(key).collect(),
                aus: !a.visible,
            })
            .collect(),
        querschnitte: m
            .analyses
            .iter()
            .filter_map(|a| a.section().map(|def| section_to(a, def)))
            .collect(),
        zebras: m
            .analyses
            .iter()
            .filter_map(|a| a.zebra().map(|def| zebra_to(a, def)))
            .collect(),
        kruemmungen: m
            .analyses
            .iter()
            .filter_map(|a| a.curvature().map(|def| curvature_to(a, def)))
            .collect(),
        minimalradien: m
            .analyses
            .iter()
            .filter_map(|a| a.min_radius().map(|def| min_radius_to(a, def)))
            .collect(),
        entformungen: m
            .analyses
            .iter()
            .filter_map(|a| a.draft().map(|def| draft_to(a, def)))
            .collect(),
        zugaenglichkeiten: m
            .analyses
            .iter()
            .filter_map(|a| a.accessibility().map(|def| access_to(a, def)))
            .collect(),
        isokurven: m
            .analyses
            .iter()
            .filter_map(|a| a.isocurve().map(|def| isocurve_to(a, def)))
            .collect(),
        kruemmungskaemme: m
            .analyses
            .iter()
            .filter_map(|a| a.curvature_comb().map(|def| comb_to(a, def)))
            .collect(),
        naechste_analyse: u64::from(m.next_analysis),
    })
}

fn section_to(a: &Analysis, def: &SectionDef) -> QuerschnittDto {
    QuerschnittDto {
        kennung: u64::from(a.id),
        name: a.name.clone(),
        aus: !a.visible,
        ebene: base_to(&def.base),
        abstand: def.offset_mm,
        winkel: def.angle_deg,
        umgekehrt: def.flipped,
        farbe: match def.color {
            SectionColor::FromBody => None,
            SectionColor::Custom(c) => Some(c),
        },
        schraffur: def.hatch,
    }
}

fn zebra_to(a: &Analysis, def: &ZebraDef) -> ZebraDto {
    ZebraDto {
        kennung: u64::from(a.id),
        name: a.name.clone(),
        aus: !a.visible,
        koerper: def
            .bodies
            .iter()
            .map(|k| [k.feature, u64::from(k.index)])
            .collect(),
        waagerecht: def.direction == ZebraDirection::Horizontal,
        wiederholungen: def.repetitions,
        deckkraft: def.opacity_pct,
        fixiert: def.fixed.map(|v| ZebraBlickDto {
            auge: v.eye.to_array(),
            rechts: v.right.to_array(),
            oben: v.up.to_array(),
            hinten: v.back.to_array(),
        }),
        hohe_qualitaet: def.high_quality,
    }
}

fn body_keys_to(bodies: &[BodyKey]) -> Vec<[u64; 2]> {
    bodies
        .iter()
        .map(|k| [k.feature, u64::from(k.index)])
        .collect()
}

fn curvature_to(a: &Analysis, def: &CurvatureDef) -> KruemmungDto {
    KruemmungDto {
        kennung: u64::from(a.id),
        name: a.name.clone(),
        aus: !a.visible,
        koerper: body_keys_to(&def.bodies),
        art: match def.kind {
            CurvatureKind::Gauss => KruemmungArtDto::Gauss,
            CurvatureKind::PrincipalMin => KruemmungArtDto::Minimum,
            CurvatureKind::PrincipalMax => KruemmungArtDto::Maximum,
        },
        baender: def.style == CurvatureStyle::Bands,
        skala: def.scale,
        hoechstgrenze: def.upper_limit,
        mindestgrenze: def.lower_limit,
        deckkraft: def.opacity_pct,
        hohe_qualitaet: def.high_quality,
    }
}

fn min_radius_to(a: &Analysis, def: &MinRadiusDef) -> MinimalradiusDto {
    MinimalradiusDto {
        kennung: u64::from(a.id),
        name: a.name.clone(),
        aus: !a.visible,
        koerper: body_keys_to(&def.bodies),
        werkzeugradius: def.tool_radius_mm,
        minimalradius: def.min_radius_mm,
        deckkraft: def.opacity_pct,
        scharfe_kanten: def.sharp_edges,
    }
}

fn direction_to(d: &DirectionRef) -> RichtungDto {
    match d {
        DirectionRef::Axis(a) => RichtungDto::Achse(match a {
            StdAxis::X => RichtungsachseDto::X,
            StdAxis::Y => RichtungsachseDto::Y,
            StdAxis::Z => RichtungsachseDto::Z,
        }),
        DirectionRef::Plane(b) => RichtungDto::Ebene(base_to(b)),
        DirectionRef::Edge(e) => RichtungDto::Kante(edge_to(e)),
        DirectionRef::Face(f) => RichtungDto::Flaeche(face_to(f)),
        DirectionRef::ConstructionAxis(id) => RichtungDto::Konstruktionsachse(id.0),
        DirectionRef::UcsAxis(id, a) => RichtungDto::BksAchse {
            bks: id.0,
            achse: axis_name(*a).into(),
        },
    }
}

fn direction_from(origin: &str, name: &str, d: &RichtungDto) -> Result<DirectionRef> {
    Ok(match d {
        RichtungDto::Achse(a) => DirectionRef::Axis(match a {
            RichtungsachseDto::X => StdAxis::X,
            RichtungsachseDto::Y => StdAxis::Y,
            RichtungsachseDto::Z => StdAxis::Z,
        }),
        RichtungDto::Ebene(b) => DirectionRef::Plane(base_from(origin, name, b)?),
        RichtungDto::Kante(e) => DirectionRef::Edge(edge_from(origin, name, e)?),
        RichtungDto::Flaeche(f) => DirectionRef::Face(face_from(origin, name, f)?),
        RichtungDto::Konstruktionsachse(id) => DirectionRef::ConstructionAxis(FeatureId(*id)),
        RichtungDto::BksAchse { bks, achse } => {
            DirectionRef::UcsAxis(FeatureId(*bks), axis_from_name(origin, name, achse)?)
        }
    })
}

fn draft_to(a: &Analysis, def: &DraftDef) -> EntformungDto {
    EntformungDto {
        kennung: u64::from(a.id),
        name: a.name.clone(),
        aus: !a.visible,
        koerper: body_keys_to(&def.bodies),
        richtung: direction_to(&def.direction.reference),
        umkehren: def.direction.flip,
        winkel_start: def.angle_neg,
        winkel_stopp: def.angle_pos,
        toleranz: def.tolerance,
        toleranz_start: def.tolerance_neg,
        toleranz_stopp: def.tolerance_pos,
        deckkraft: def.opacity_pct,
        hohe_qualitaet: def.high_quality,
    }
}

fn access_to(a: &Analysis, def: &AccessibilityDef) -> ZugaenglichkeitDto {
    ZugaenglichkeitDto {
        kennung: u64::from(a.id),
        name: a.name.clone(),
        aus: !a.visible,
        koerper: body_keys_to(&def.bodies),
        richtung: direction_to(&def.direction),
        seiten: match def.sides {
            AccessSides::One => ZugaenglichkeitSeitenDto::Eins,
            AccessSides::Flipped => ZugaenglichkeitSeitenDto::Umgekehrt,
            AccessSides::Both => ZugaenglichkeitSeitenDto::Beide,
        },
        deckkraft: def.opacity_pct,
    }
}

fn isocurve_to(a: &Analysis, def: &IsocurveDef) -> IsokurvenDto {
    IsokurvenDto {
        kennung: u64::from(a.id),
        name: a.name.clone(),
        aus: !a.visible,
        ziele: def
            .targets
            .iter()
            .map(|t| match t {
                SurfaceTarget::Body(b) => ZielDto::Koerper([b.feature, u64::from(b.index)]),
                SurfaceTarget::Face(f) => ZielDto::Flaeche(face_to(f)),
            })
            .collect(),
        typ: match def.uv {
            IsoUv::Both => IsoTypDto::Uv,
            IsoUv::U => IsoTypDto::U,
            IsoUv::V => IsoTypDto::V,
        },
        anzahl: u32::from(def.count),
        kamm: def.comb.map(|c| KammDto {
            dichte: c.density,
            massstab: c.scale,
        }),
    }
}

fn comb_to(a: &Analysis, def: &CombAnalysisDef) -> KruemmungskammDto {
    KruemmungskammDto {
        kennung: u64::from(a.id),
        name: a.name.clone(),
        aus: !a.visible,
        kanten: def.edges.iter().map(edge_to).collect(),
        dichte: def.comb.density,
        massstab: def.comb.scale,
    }
}

/// Liest eine Isokurven-Analyse. Strukturfehler (Körperindex, Verweise, Zahlen) lehnen die Datei
/// ab; ein ungültiger Wert ([`IsocurveDef::is_valid`], auch eine Anzahl außerhalb von `u8`) oder
/// ein zu langer Name verwirft nur diesen Eintrag (`None`, mit Hinweis im Protokoll).
fn isocurve_from(origin: &str, id: u32, e: &IsokurvenDto) -> Result<Option<Analysis>> {
    // Vor dem Entfernen der Doppelten zählen: Mehr Körper oder Flächen, als eine Analyse haben
    // darf, verwirft den Eintrag, ohne dass irgendetwas quadratisch verglichen wird.
    let faces = e
        .ziele
        .iter()
        .filter(|z| matches!(z, ZielDto::Flaeche(_)))
        .count();
    if faces > MAX_ANALYSIS_FACES || e.ziele.len() - faces > MAX_ANALYSIS_BODIES {
        protokoll::warn(|| tr!("proj-isocurve-dropped", id = id));
        return Ok(None);
    }
    let mut targets: Vec<SurfaceTarget> = Vec::with_capacity(e.ziele.len());
    let mut seen_bodies: HashSet<BodyKey> = HashSet::new();
    for z in &e.ziele {
        let t = match z {
            ZielDto::Koerper(k) => {
                let key = body_key_from(*k)
                    .ok_or_else(|| ProjectError::corrupt(origin, tr!("proj-materials-bad-body")))?;
                if !seen_bodies.insert(key) {
                    continue;
                }
                SurfaceTarget::Body(key)
            }
            ZielDto::Flaeche(f) => {
                let t = SurfaceTarget::Face(face_from(origin, &e.name, f)?);
                // Höchstens MAX_ANALYSIS_FACES Flächen: der quadratische Vergleich ist klein.
                if targets.contains(&t) {
                    continue;
                }
                t
            }
        };
        targets.push(t);
    }
    // `u8::try_from`: 261 darf nicht zu 5 umbrechen, sondern ist ein ungültiger Eintrag.
    let def = u8::try_from(e.anzahl).ok().map(|count| IsocurveDef {
        targets,
        uv: match e.typ {
            IsoTypDto::Uv => IsoUv::Both,
            IsoTypDto::U => IsoUv::U,
            IsoTypDto::V => IsoUv::V,
        },
        count,
        comb: e.kamm.map(|k| CombDef {
            density: k.dichte,
            scale: k.massstab,
        }),
    });
    match def {
        Some(def) if def.is_valid() && e.name.chars().count() <= MAX_MATERIAL_TEXT_CHARS => {
            Ok(Some(Analysis {
                id,
                name: e.name.clone(),
                visible: !e.aus,
                kind: AnalysisKind::Isocurve(def),
            }))
        }
        _ => {
            protokoll::warn(|| tr!("proj-isocurve-dropped", id = id));
            Ok(None)
        }
    }
}

/// Liest eine Krümmungskamm-Analyse wie [`isocurve_from`] eine Isokurven-Analyse.
fn comb_from(origin: &str, id: u32, e: &KruemmungskammDto) -> Result<Option<Analysis>> {
    // Vor dem Entfernen der Doppelten zählen (der Vergleich ist quadratisch).
    if e.kanten.len() > MAX_ANALYSIS_EDGES {
        protokoll::warn(|| tr!("proj-comb-dropped", id = id));
        return Ok(None);
    }
    let mut edges: Vec<EdgeRef> = Vec::with_capacity(e.kanten.len());
    for k in &e.kanten {
        let k = edge_from(origin, &e.name, k)?;
        if !edges.contains(&k) {
            edges.push(k);
        }
    }
    let def = CombAnalysisDef {
        edges,
        comb: CombDef {
            density: e.dichte,
            scale: e.massstab,
        },
    };
    if def.is_valid() && e.name.chars().count() <= MAX_MATERIAL_TEXT_CHARS {
        Ok(Some(Analysis {
            id,
            name: e.name.clone(),
            visible: !e.aus,
            kind: AnalysisKind::CurvatureComb(def),
        }))
    } else {
        protokoll::warn(|| tr!("proj-comb-dropped", id = id));
        Ok(None)
    }
}

/// Liest eine Entformschrägen-Analyse wie [`curvature_from`] eine Krümmungskarte; ungültige
/// Winkel ([`DraftDef::is_valid`]) oder ein zu langer Name lehnen die Datei ab.
fn draft_from(origin: &str, id: u32, e: &EntformungDto, bodies: Vec<BodyKey>) -> Result<Analysis> {
    let mut seen = HashSet::new();
    let def = DraftDef {
        bodies: bodies.into_iter().filter(|b| seen.insert(*b)).collect(),
        direction: PullDirection {
            reference: direction_from(origin, &e.name, &e.richtung)?,
            flip: e.umkehren,
        },
        angle_neg: e.winkel_start,
        angle_pos: e.winkel_stopp,
        tolerance: e.toleranz,
        tolerance_neg: e.toleranz_start,
        tolerance_pos: e.toleranz_stopp,
        opacity_pct: e.deckkraft,
        high_quality: e.hohe_qualitaet,
    };
    if !def.is_valid() || e.name.chars().count() > MAX_MATERIAL_TEXT_CHARS {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-draft-bad", name = e.name.as_str()),
        ));
    }
    Ok(Analysis {
        id,
        name: e.name.clone(),
        visible: !e.aus,
        kind: AnalysisKind::Draft(def),
    })
}

/// Liest eine Zugänglichkeitsanalyse wie [`draft_from`] eine Entformschrägen-Analyse.
fn access_from(
    origin: &str,
    id: u32,
    z: &ZugaenglichkeitDto,
    bodies: Vec<BodyKey>,
) -> Result<Analysis> {
    let mut seen = HashSet::new();
    let def = AccessibilityDef {
        bodies: bodies.into_iter().filter(|b| seen.insert(*b)).collect(),
        direction: direction_from(origin, &z.name, &z.richtung)?,
        sides: match z.seiten {
            ZugaenglichkeitSeitenDto::Eins => AccessSides::One,
            ZugaenglichkeitSeitenDto::Umgekehrt => AccessSides::Flipped,
            ZugaenglichkeitSeitenDto::Beide => AccessSides::Both,
        },
        opacity_pct: z.deckkraft,
    };
    if !def.is_valid() || z.name.chars().count() > MAX_MATERIAL_TEXT_CHARS {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-access-bad", name = z.name.as_str()),
        ));
    }
    Ok(Analysis {
        id,
        name: z.name.clone(),
        visible: !z.aus,
        kind: AnalysisKind::Accessibility(def),
    })
}

/// Liest eine Krümmungskarte wie das Dokumentmodell sie hält: doppelte Körper zählen einmal
/// (Reihenfolge des ersten Auftretens). Ungültige Werte ([`CurvatureDef::is_valid`]) oder ein zu
/// langer Name lehnen die Datei mit dem Namen der Analyse ab.
fn curvature_from(
    origin: &str,
    id: u32,
    c: &KruemmungDto,
    bodies: Vec<BodyKey>,
) -> Result<Analysis> {
    let mut seen = HashSet::new();
    let def = CurvatureDef {
        bodies: bodies.into_iter().filter(|b| seen.insert(*b)).collect(),
        kind: match c.art {
            KruemmungArtDto::Gauss => CurvatureKind::Gauss,
            KruemmungArtDto::Minimum => CurvatureKind::PrincipalMin,
            KruemmungArtDto::Maximum => CurvatureKind::PrincipalMax,
        },
        style: if c.baender {
            CurvatureStyle::Bands
        } else {
            CurvatureStyle::Smooth
        },
        scale: c.skala,
        upper_limit: c.hoechstgrenze,
        lower_limit: c.mindestgrenze,
        opacity_pct: c.deckkraft,
        high_quality: c.hohe_qualitaet,
    };
    if !def.is_valid() || c.name.chars().count() > MAX_MATERIAL_TEXT_CHARS {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-curvature-bad", name = c.name.as_str()),
        ));
    }
    Ok(Analysis {
        id,
        name: c.name.clone(),
        visible: !c.aus,
        kind: AnalysisKind::Curvature(def),
    })
}

/// Liest eine Minimalradius-Analyse wie [`curvature_from`] eine Krümmungskarte.
fn min_radius_from(
    origin: &str,
    id: u32,
    r: &MinimalradiusDto,
    bodies: Vec<BodyKey>,
) -> Result<Analysis> {
    let mut seen = HashSet::new();
    let def = MinRadiusDef {
        bodies: bodies.into_iter().filter(|b| seen.insert(*b)).collect(),
        tool_radius_mm: r.werkzeugradius,
        min_radius_mm: r.minimalradius,
        opacity_pct: r.deckkraft,
        sharp_edges: r.scharfe_kanten,
    };
    if !def.is_valid() || r.name.chars().count() > MAX_MATERIAL_TEXT_CHARS {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-min-radius-bad", name = r.name.as_str()),
        ));
    }
    Ok(Analysis {
        id,
        name: r.name.clone(),
        visible: !r.aus,
        kind: AnalysisKind::MinRadius(def),
    })
}

/// Liest eine Zebra-Analyse wie das Dokumentmodell sie hält: doppelte Körper zählen einmal
/// (Reihenfolge des ersten Auftretens). Ungültige Werte ([`ZebraDef::is_valid`]) oder ein zu
/// langer Name lehnen die Datei mit dem Namen der Analyse ab.
fn zebra_from(origin: &str, id: u32, z: &ZebraDto, bodies: Vec<BodyKey>) -> Result<Analysis> {
    let mut seen = HashSet::new();
    let def = ZebraDef {
        bodies: bodies.into_iter().filter(|b| seen.insert(*b)).collect(),
        direction: if z.waagerecht {
            ZebraDirection::Horizontal
        } else {
            ZebraDirection::Vertical
        },
        repetitions: z.wiederholungen,
        opacity_pct: z.deckkraft,
        fixed: z.fixiert.map(|v| ZebraView {
            eye: DVec3::from_array(v.auge),
            right: DVec3::from_array(v.rechts),
            up: DVec3::from_array(v.oben),
            back: DVec3::from_array(v.hinten),
        }),
        high_quality: z.hohe_qualitaet,
    };
    if !def.is_valid() || z.name.chars().count() > MAX_MATERIAL_TEXT_CHARS {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-zebra-bad", name = z.name.as_str()),
        ));
    }
    Ok(Analysis {
        id,
        name: z.name.clone(),
        visible: !z.aus,
        kind: AnalysisKind::Zebra(def),
    })
}

fn section_from(origin: &str, id: u32, q: &QuerschnittDto) -> Result<Analysis> {
    let label = || tr!("proj-l-material-sections");
    let offset_mm = num(origin, &label, q.abstand)?;
    if !q.winkel.is_finite() || q.winkel.abs() > 180.0 {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-section-bad-angle", name = q.name.as_str()),
        ));
    }
    Ok(Analysis {
        id,
        name: q.name.clone(),
        visible: !q.aus,
        kind: AnalysisKind::Section(SectionDef {
            base: base_from(origin, &q.name, &q.ebene)?,
            offset_mm,
            angle_deg: q.winkel,
            flipped: q.umgekehrt,
            color: q.farbe.map_or(SectionColor::FromBody, SectionColor::Custom),
            hatch: q.schraffur,
        }),
    })
}

/// Liest Material und Analysen (ab Format 25). Nachsichtig: unbekannte Felder werden überhört,
/// ein Bibliotheksmaterial übernimmt Gruppe und Quelle aus der Bibliothek, ein unbekanntes ohne
/// Namen zeigt seine Kennung. Die Dichte der Kopie gilt (die Datei rechnet überall gleich).
fn materials_from(origin: &str, file: &VersionFile) -> Result<DocMaterials> {
    let bad = |m: String| ProjectError::corrupt(origin, m);
    let Some(d) = &file.materialien else {
        return Ok(DocMaterials::default());
    };
    let body = |k: [u64; 2]| body_key_from(k).ok_or_else(|| bad(tr!("proj-materials-bad-body")));
    let mut in_design = Vec::with_capacity(d.entwurf.len());
    for m in &d.entwurf {
        if !m.dichte.is_finite() {
            return Err(bad(tr!(
                "proj-materials-bad-density",
                id = m.kennung.clone()
            )));
        }
        let lib = builtin(&m.kennung);
        in_design.push(Material {
            id: m.kennung.clone(),
            name: match (lib, &m.name) {
                (Some(_), _) => String::new(),
                // Ein leerer Name gilt wie ein fehlender: die Kennung zeigen.
                (None, Some(n)) if !n.trim().is_empty() => n.clone(),
                (None, _) => m.kennung.clone(),
            },
            group: lib.map_or(MaterialGroup::Custom, |l| l.group),
            density: m.dichte,
            source: lib.and_then(|l| l.source.clone()),
            // Ruling R1: ohne Angabe (bis Format 26 immer) gilt der Bibliothekswert, bei
            // eigenen Materialien Grau/Seidig; ab Format 27 steht eine Abweichung in der Datei.
            // In älteren Dateien sind die Felder unbekannt und werden überhört.
            color: match m.farbe.as_ref().filter(|_| file.format >= 27) {
                Some(c) => color_from(origin, c)?,
                None => reference_look(&m.kennung).0,
            },
            gloss: match m.glanz.as_ref().filter(|_| file.format >= 27) {
                Some(g) => gloss_from(origin, g)?,
                None => reference_look(&m.kennung).1,
            },
        });
    }
    let mut assigned = BTreeMap::new();
    for z in &d.zuweisungen {
        if assigned
            .insert(body(z.koerper)?, z.material.clone())
            .is_some()
        {
            return Err(bad(tr!("proj-materials-body-twice")));
        }
    }
    let total = d.analysen.len()
        + d.querschnitte.len()
        + d.zebras.len()
        + d.kruemmungen.len()
        + d.minimalradien.len()
        + d.entformungen.len()
        + d.zugaenglichkeiten.len()
        + d.isokurven.len()
        + d.kruemmungskaemme.len();
    if total > MAX_FILE_ANALYSES {
        return Err(bad(tr!(
            "proj-too-many",
            what = tr!("proj-l-material-analyses")
        )));
    }
    let mut analyses = Vec::with_capacity(total);
    let bad_id = || bad(tr!("proj-materials-bad-analysis-id"));
    // Kennungen beginnen bei 1 (das Programm vergibt 0 nie).
    let id_of = |k: u64| {
        u32::try_from(k)
            .ok()
            .filter(|&id| id != 0)
            .ok_or_else(bad_id)
    };
    // Die neun Listen sind nach Kennung geordnet (gemeinsamer Zähler); gemischt wird nach
    // Kennung: Immer kommt der Listenkopf mit der kleinsten Kennung (bei Gleichstand die frühere
    // Liste), die Reihenfolge je Liste bleibt.
    let (mut i, mut j, mut k, mut u, mut v, mut w, mut x) = (0, 0, 0, 0, 0, 0, 0);
    let (mut y, mut c) = (0, 0);
    // Kennungen verworfener Einträge (Isokurven, Krümmungskamm): Sie zählen in der Doppelprüfung.
    let mut discarded: Vec<u32> = Vec::new();
    loop {
        let heads = [
            d.analysen.get(i).map(|a| a.kennung),
            d.querschnitte.get(j).map(|q| q.kennung),
            d.zebras.get(k).map(|z| z.kennung),
            d.kruemmungen.get(u).map(|c| c.kennung),
            d.minimalradien.get(v).map(|r| r.kennung),
            d.entformungen.get(w).map(|e| e.kennung),
            d.zugaenglichkeiten.get(x).map(|z| z.kennung),
            d.isokurven.get(y).map(|e| e.kennung),
            d.kruemmungskaemme.get(c).map(|e| e.kennung),
        ];
        let Some((list, _)) = heads
            .iter()
            .enumerate()
            .filter_map(|(n, h)| h.map(|h| (n, h)))
            .min_by_key(|&(_, h)| h)
        else {
            break;
        };
        match list {
            0 => {
                let a = &d.analysen[i];
                i += 1;
                analyses.push(Analysis::center_of_mass(
                    id_of(a.kennung)?,
                    a.name.clone(),
                    a.koerper.iter().map(|b| body(*b)).collect::<Result<_>>()?,
                    !a.aus,
                ));
            }
            1 => {
                let q = &d.querschnitte[j];
                j += 1;
                analyses.push(section_from(origin, id_of(q.kennung)?, q)?);
            }
            2 => {
                let z = &d.zebras[k];
                k += 1;
                let bodies = z.koerper.iter().map(|b| body(*b)).collect::<Result<_>>()?;
                analyses.push(zebra_from(origin, id_of(z.kennung)?, z, bodies)?);
            }
            3 => {
                let c = &d.kruemmungen[u];
                u += 1;
                let bodies = c.koerper.iter().map(|b| body(*b)).collect::<Result<_>>()?;
                analyses.push(curvature_from(origin, id_of(c.kennung)?, c, bodies)?);
            }
            4 => {
                let r = &d.minimalradien[v];
                v += 1;
                let bodies = r.koerper.iter().map(|b| body(*b)).collect::<Result<_>>()?;
                analyses.push(min_radius_from(origin, id_of(r.kennung)?, r, bodies)?);
            }
            5 => {
                let e = &d.entformungen[w];
                w += 1;
                let bodies = e.koerper.iter().map(|b| body(*b)).collect::<Result<_>>()?;
                analyses.push(draft_from(origin, id_of(e.kennung)?, e, bodies)?);
            }
            6 => {
                let z = &d.zugaenglichkeiten[x];
                x += 1;
                let bodies = z.koerper.iter().map(|b| body(*b)).collect::<Result<_>>()?;
                analyses.push(access_from(origin, id_of(z.kennung)?, z, bodies)?);
            }
            7 => {
                let e = &d.isokurven[y];
                y += 1;
                let id = id_of(e.kennung)?;
                match isocurve_from(origin, id, e)? {
                    Some(a) => analyses.push(a),
                    None => discarded.push(id),
                }
            }
            _ => {
                let e = &d.kruemmungskaemme[c];
                c += 1;
                let id = id_of(e.kennung)?;
                match comb_from(origin, id, e)? {
                    Some(a) => analyses.push(a),
                    None => discarded.push(id),
                }
            }
        }
    }
    // Die gespeicherte Sichtbarkeit bleibt für alle Querschnitte erhalten (auch mehrere
    // sichtbare); die Ansicht schneidet mit dem ersten sichtbaren in Listenordnung.
    // Mit Querschnitten, Zebras, Krümmungs-, Minimalradius-, Entformungs- oder Zugänglichkeits-
    // analysen muss jede Kennung
    // einmalig sein (die Listen teilen sich den Zähler); reine Schwerpunkt-Dateien (Format 25)
    // bleiben so nachsichtig wie bisher. Verworfene Einträge zählen mit, auch wenn danach alle
    // Listen leer sind: Eine doppelte Kennung ist ein Fehler der Datei, kein ungültiger Wert.
    if !d.querschnitte.is_empty()
        || !d.zebras.is_empty()
        || !d.kruemmungen.is_empty()
        || !d.minimalradien.is_empty()
        || !d.entformungen.is_empty()
        || !d.zugaenglichkeiten.is_empty()
        || !d.isokurven.is_empty()
        || !d.kruemmungskaemme.is_empty()
    {
        let mut ids = HashSet::new();
        if !analyses
            .iter()
            .map(|a| a.id)
            .chain(discarded.iter().copied())
            .all(|id| ids.insert(id))
        {
            return Err(bad_id());
        }
    }
    // Zähler: nie kleiner als die größte Kennung + 1 (fehlend heißt: aus den Kennungen ableiten).
    let mut derived = 0u32;
    for a in &analyses {
        let next = a.id.checked_add(1).ok_or_else(bad_id)?;
        derived = derived.max(next);
    }
    let next_analysis = u32::try_from(d.naechste_analyse)
        .map_err(|_| bad_id())?
        .max(derived);
    Ok(DocMaterials {
        in_design,
        // Fehlender Standard heißt keiner (nicht mehr Stahl).
        default: d.standard.clone(),
        assigned,
        analyses,
        next_analysis,
    })
}

/// Farbe und Glanz, die eine Material-Kopie ohne Angabe in der Datei hat: die des
/// Bibliotheksmaterials gleicher Kennung, sonst Grau/Seidig (Ruling R1).
fn reference_look(id: &str) -> ([u8; 3], Gloss) {
    builtin(id).map_or(
        (
            planora_material::DEFAULT_COLOR,
            planora_material::DEFAULT_GLOSS,
        ),
        |l| (l.color, l.gloss),
    )
}

/// Ob Farbe oder Glanz der Material-Kopie `m` vom Bibliothekswert abweichen (dann Format 27).
fn material_look_differs(m: &Material) -> bool {
    (m.color, m.gloss) != reference_look(&m.id)
}

/// Ob der Stand Format 27 braucht (Erscheinungsbild §9): Überschreibungen, Kopien oder eigene
/// Farben, oder eine Material-Kopie mit abweichender Farbe/Glanz. Reine Material-Zuweisungen
/// bleiben Format 25.
fn needs_appearances(s: &Snapshot) -> bool {
    !s.appearances.is_default() || s.materials.in_design.iter().any(material_look_differs)
}

fn color_from(origin: &str, text: &str) -> Result<[u8; 3]> {
    parse_color(text).ok_or_else(|| {
        ProjectError::corrupt(
            origin,
            tr!("proj-appearance-bad-color", value = quoted(text)),
        )
    })
}

fn gloss_from(origin: &str, text: &str) -> Result<Gloss> {
    Gloss::from_id(text).ok_or_else(|| {
        ProjectError::corrupt(
            origin,
            tr!("proj-appearance-bad-gloss", value = quoted(text)),
        )
    })
}

/// Erscheinungsbilder für die Datei; `None` im Grundzustand (das Feld fehlt dann, alte Dateien
/// bleiben Byte für Byte).
fn appearances_to(a: &DocAppearances) -> Option<ErscheinungsbilderDto> {
    if a.is_default() {
        return None;
    }
    let key = |k: &BodyKey| [k.feature, u64::from(k.index)];
    Some(ErscheinungsbilderDto {
        entwurf: a
            .in_design
            .iter()
            .map(|x| ErscheinungsbildDto {
                kennung: x.id.clone(),
                name: (!x.name.is_empty()).then(|| x.name.clone()),
                farbe: format_color(x.color),
                glanz: x.gloss.id().to_string(),
            })
            .collect(),
        koerper: a
            .bodies
            .iter()
            .map(|(k, id)| ErscheinungsbildKoerperDto {
                koerper: key(k),
                erscheinungsbild: id.clone(),
            })
            .collect(),
        flaechen: a
            .faces
            .iter()
            .map(|f| ErscheinungsbildFlaecheDto {
                koerper: key(&f.body),
                flaeche: face_to(&f.face),
                erscheinungsbild: f.appearance.clone(),
            })
            .collect(),
    })
}

/// Liest die Erscheinungsbilder (ab Format 27). Nachsichtig: unbekannte Felder werden
/// überhört; eine Bibliotheks-Kopie übernimmt die Gruppe der Bibliothek, eine andere ohne Namen
/// zeigt ihre Kennung. Ungültige Farben, Glanzstufen und Körper sind ein Formfehler; ob jede
/// Kennung auflösbar ist, prüft das Dokument beim Bauen.
fn appearances_from(origin: &str, file: &VersionFile) -> Result<DocAppearances> {
    let bad = |m: String| ProjectError::corrupt(origin, m);
    let Some(d) = &file.erscheinungsbilder else {
        return Ok(DocAppearances::default());
    };
    let body = |k: [u64; 2]| body_key_from(k).ok_or_else(|| bad(tr!("proj-appearance-bad-body")));
    let mut in_design = Vec::with_capacity(d.entwurf.len());
    for e in &d.entwurf {
        let lib = builtin_appearance(&e.kennung);
        in_design.push(Appearance {
            id: e.kennung.clone(),
            name: match (lib, &e.name) {
                (Some(_), _) => String::new(),
                (None, Some(n)) if !n.trim().is_empty() => n.clone(),
                (None, _) => e.kennung.clone(),
            },
            group: lib.map_or(AppearanceGroup::Custom, |l| l.group),
            color: color_from(origin, &e.farbe)?,
            gloss: gloss_from(origin, &e.glanz)?,
        });
    }
    let mut bodies = BTreeMap::new();
    for k in &d.koerper {
        if bodies
            .insert(body(k.koerper)?, k.erscheinungsbild.clone())
            .is_some()
        {
            return Err(bad(tr!("proj-appearance-body-twice")));
        }
    }
    let mut faces = Vec::with_capacity(d.flaechen.len());
    let what = tr!("proj-l-appearance-faces");
    for f in &d.flaechen {
        faces.push(FaceAppearance {
            body: body(f.koerper)?,
            face: face_from(origin, &what, &f.flaeche)?,
            appearance: f.erscheinungsbild.clone(),
        });
    }
    Ok(DocAppearances {
        in_design,
        bodies,
        faces,
    })
}

/// Liest die Anzeigeschalter der Skizzen (ab Format 23): jede Kennung ist eine Skizze der Datei,
/// kommt nur einmal vor und der Eintrag weicht in mindestens einem Feld von der Vorgabe ab.
fn sketch_display_from(
    origin: &str,
    file: &VersionFile,
) -> Result<BTreeMap<FeatureId, SketchDisplay>> {
    let bad = |m: String| ProjectError::corrupt(origin, m);
    let sketches: HashSet<u64> = file
        .features
        .iter()
        .filter(|f| matches!(f.art, KindDto::Skizze(_)))
        .map(|f| f.id)
        .collect();
    let def = SketchDisplay::default();
    let mut out = BTreeMap::new();
    for e in &file.skizzenanzeige {
        if !sketches.contains(&e.skizze) {
            return Err(bad(tr!(
                "proj-sketch-display-unknown",
                feature = e.skizze.to_string()
            )));
        }
        let d = SketchDisplay {
            slice: e.slice.unwrap_or(def.slice),
            profiles: e.profil.unwrap_or(def.profiles),
            points: e.punkte.unwrap_or(def.points),
            dimensions: e.masse.unwrap_or(def.dimensions),
            constraints: e.abhaengigkeiten.unwrap_or(def.constraints),
            construction: e.konstruktion.unwrap_or(def.construction),
            projected: e.projiziert.unwrap_or(def.projected),
            dimensions_finished: e.masse_fertig.unwrap_or(def.dimensions_finished),
        };
        if d.is_default() {
            return Err(bad(tr!(
                "proj-sketch-display-default",
                feature = e.skizze.to_string()
            )));
        }
        if out.insert(FeatureId(e.skizze), d).is_some() {
            return Err(bad(tr!(
                "proj-sketch-display-twice",
                feature = e.skizze.to_string()
            )));
        }
    }
    Ok(out)
}

/// Anzeigeschalter für die Datei, aufsteigend nach Skizze; nur Abweichungen von der Vorgabe,
/// und jedes Feld nur, wenn es abweicht.
fn sketch_display_to(m: &BTreeMap<FeatureId, SketchDisplay>) -> Vec<SkizzenanzeigeDto> {
    let def = SketchDisplay::default();
    let diff = |v: bool, d: bool| (v != d).then_some(v);
    m.iter()
        .filter(|(_, d)| !d.is_default())
        .map(|(id, d)| SkizzenanzeigeDto {
            skizze: id.0,
            slice: diff(d.slice, def.slice),
            profil: diff(d.profiles, def.profiles),
            punkte: diff(d.points, def.points),
            masse: diff(d.dimensions, def.dimensions),
            abhaengigkeiten: diff(d.constraints, def.constraints),
            konstruktion: diff(d.construction, def.construction),
            projiziert: diff(d.projected, def.projected),
            masse_fertig: diff(d.dimensions_finished, def.dimensions_finished),
        })
        .collect()
}

/// Skizzengruppen für die Datei, in Browser-Reihenfolge; die Skizzen je Gruppe aufsteigend.
fn sketch_groups_to(g: &SketchGroups) -> Vec<SkizzengruppeDto> {
    g.groups
        .iter()
        .map(|grp| SkizzengruppeDto {
            kennung: grp.id.0,
            name: grp.name.clone(),
            eltern: grp.parent.map(|p| p.0),
            aus: grp.hidden,
            skizzen: g
                .member
                .iter()
                .filter(|(_, m)| **m == grp.id)
                .map(|(f, _)| f.0)
                .collect(),
        })
        .collect()
}

/// Liest die Zeitleistengruppen (ab Format 28). Die Kennungen werden hier vergeben (1..n in
/// Listenordnung), die nächste ist n + 1; ohne Gruppen bleibt der Zustand leer. Prüfung in dieser
/// Reihenfolge: Anzahl, je Gruppe Name (nicht leer, höchstens 200 Zeichen) und Schritte (nicht
/// leer, bekannt, nicht doppelt, lückenlos hintereinander), Gruppen in Listenordnung, zuletzt
/// [`TimelineGroups::check`].
fn timeline_groups_from(origin: &str, file: &VersionFile) -> Result<TimelineGroups> {
    let bad = |m: String| ProjectError::corrupt(origin, m);
    if file.zeitleistengruppen.is_empty() {
        return Ok(TimelineGroups::default());
    }
    check_len(
        origin,
        &|| tr!("proj-l-timeline-groups"),
        file.zeitleistengruppen.len(),
    )?;
    let order: Vec<FeatureId> = file.features.iter().map(|f| FeatureId(f.id)).collect();
    let pos: HashMap<u64, usize> = file
        .features
        .iter()
        .enumerate()
        .map(|(i, f)| (f.id, i))
        .collect();
    let mut seen: HashSet<u64> = HashSet::new();
    let mut out = TimelineGroups::default();
    let mut last_start: Option<usize> = None;
    for (n, g) in file.zeitleistengruppen.iter().enumerate() {
        let nr = (n + 1).to_string();
        if g.name.trim().is_empty() {
            return Err(bad(tr!("proj-timeline-group-name", n = nr)));
        }
        if g.name.chars().count() > MAX_TIMELINE_GROUP_NAME_CHARS {
            return Err(bad(tr!(
                "proj-timeline-group-name-long",
                n = nr,
                max = MAX_TIMELINE_GROUP_NAME_CHARS
            )));
        }
        if g.schritte.is_empty() {
            return Err(bad(tr!("proj-timeline-group-empty", n = nr)));
        }
        check_len(origin, &|| tr!("proj-l-timeline-groups"), g.schritte.len())?;
        let mut at: Option<usize> = None;
        for st in &g.schritte {
            let Some(&p) = pos.get(st) else {
                return Err(bad(tr!(
                    "proj-timeline-group-unknown",
                    n = nr,
                    feature = st.to_string()
                )));
            };
            if !seen.insert(*st) {
                return Err(bad(tr!(
                    "proj-timeline-group-member-twice",
                    feature = st.to_string()
                )));
            }
            if at.is_some_and(|a| p != a + 1) {
                return Err(bad(tr!("proj-timeline-group-not-contiguous", n = nr)));
            }
            at = Some(p);
        }
        // Die Schritte stehen lückenlos; ihr Beginn ist der der ersten.
        let start = pos[&g.schritte[0]];
        if last_start.is_some_and(|l| start <= l) {
            return Err(bad(tr!("proj-timeline-group-order", n = nr)));
        }
        last_start = Some(start);
        out.groups.push(TimelineGroup {
            id: TimelineGroupId(n as u64 + 1),
            name: g.name.clone(),
            members: g.schritte.iter().map(|s| FeatureId(*s)).collect(),
        });
    }
    out.next = out.groups.len() as u64 + 1;
    out.check(&order)
        .map_err(|e| bad(tr!("proj-timeline-group-check", msg = e.to_string())))?;
    Ok(out)
}

/// Zeitleistengruppen für die Datei in Listenordnung: nur Name und Schritte, keine Kennungen.
fn timeline_groups_to(g: &TimelineGroups) -> Vec<ZeitleistengruppeDto> {
    g.groups
        .iter()
        .map(|grp| ZeitleistengruppeDto {
            name: grp.name.clone(),
            schritte: grp.members.iter().map(|m| m.0).collect(),
        })
        .collect()
}

/// Liest die Auswahlsätze (ab Format 37). Prüfung in dieser Reihenfolge: Anzahl, je Satz Kennung
/// (≥ 1, nicht doppelt), Name (nicht leer, höchstens [`MAX_SELECTION_SET_NAME_CHARS`] Zeichen),
/// Elemente (Anzahl, Werte), zuletzt der Zähler (fehlt er, größte Kennung + 1). Die Bezüge selbst
/// werden nicht aufgelöst: Ein verlorener Bezug ist eine Warnung, kein Fehler.
fn selection_sets_from(origin: &str, file: &VersionFile) -> Result<SelectionSets> {
    let bad = |m: String| ProjectError::corrupt(origin, m);
    if file.auswahlsaetze.is_empty() {
        return Ok(SelectionSets::default());
    }
    check_len(
        origin,
        &|| tr!("proj-l-selection-sets"),
        file.auswahlsaetze.len(),
    )?;
    let mut seen: HashSet<u64> = HashSet::new();
    let mut out = SelectionSets::default();
    for (n, d) in file.auswahlsaetze.iter().enumerate() {
        let nr = (n + 1).to_string();
        if d.kennung == 0 || d.kennung == u64::MAX || !seen.insert(d.kennung) {
            return Err(bad(tr!("proj-selection-set-id", n = nr)));
        }
        if d.name.trim().is_empty() {
            return Err(bad(tr!("proj-selection-set-name", n = nr)));
        }
        if d.name.chars().count() > MAX_SELECTION_SET_NAME_CHARS {
            return Err(bad(tr!(
                "proj-selection-set-name-long",
                n = nr,
                max = MAX_SELECTION_SET_NAME_CHARS
            )));
        }
        check_len(origin, &|| tr!("proj-l-selection-sets"), d.elemente.len())?;
        let items = d
            .elemente
            .iter()
            .map(|e| set_item_from(origin, &d.name, e))
            .collect::<Result<Vec<_>>>()?;
        out.sets.push(SelectionSet {
            id: SelectionSetId(d.kennung),
            name: d.name.clone(),
            items,
        });
    }
    let max = seen.iter().copied().max().unwrap_or(0);
    out.next_id = match file.naechster_auswahlsatz {
        0 => max + 1,
        // u64::MAX ließe keine weitere Kennung zu.
        n if n > max && n < u64::MAX => n,
        _ => return Err(bad(tr!("proj-selection-set-counter"))),
    };
    out.check().map_err(|e| bad(e.to_string()))?;
    Ok(out)
}

/// Liest die Ansichten (ab Format 40). Prüfung: Anzahl, je Ansicht Kennung (≥ 1, nicht doppelt),
/// Name (nicht leer, nicht zu lang, nicht doppelt), Kamera (endlich, Abstand > 0, Drehung von
/// Länge 1), Home und „Vorne“ (orthonormal), zuletzt der Zähler (fehlt er, größte Kennung + 1).
fn views_from(origin: &str, file: &VersionFile) -> Result<NamedViews> {
    let bad = |m: String| ProjectError::corrupt(origin, m);
    let Some(d) = &file.benannte_ansichten else {
        return Ok(NamedViews::default());
    };
    let what = || tr!("proj-l-named-views");
    let cam = |k: &KameraDto| -> Result<ViewCam> {
        let rotation = DQuat::from_xyzw(
            num(origin, &what, k.drehung[0])?,
            num(origin, &what, k.drehung[1])?,
            num(origin, &what, k.drehung[2])?,
            num(origin, &what, k.drehung[3])?,
        );
        let distance = num(origin, &what, k.abstand)?;
        // Die Regeln der Kamera (Abstand > 0, Einheits-Drehung, Zahlenbereich) stehen in
        // `ViewCam::check`; die Länge der Drehung wird nicht stillschweigend korrigiert, damit
        // Lesen und Schreiben dieselben Zahlen behalten.
        let cam = ViewCam {
            target: dv3(origin, &what, k.ziel)?,
            distance,
            rotation,
            mode: match k.art {
                KameraartDto::Orthografisch => CameraMode::Orthographic,
                KameraartDto::Perspektivisch => CameraMode::Perspective,
                KameraartDto::PerspektivischOrthoFlaechen => CameraMode::PerspectiveOrthoFaces,
            },
        };
        cam.check()
            .map_err(|_| bad(tr!("proj-named-view-camera")))?;
        Ok(cam)
    };
    let mut out = NamedViews::default();
    if let Some(h) = &d.home {
        out.home = Some(HomeView {
            cam: cam(&h.kamera)?,
            fit: h.einpassen,
        });
    }
    if let Some(f) = &d.vorne {
        out.front_frame = Some(Frame {
            origin: dv3(origin, &what, f.ursprung)?,
            x: dv3(origin, &what, f.x)?,
            y: dv3(origin, &what, f.y)?,
            z: dv3(origin, &what, f.z)?,
        });
    }
    check_len(origin, &what, d.benannt.len())?;
    let mut seen: HashSet<u64> = HashSet::new();
    let mut names: HashSet<String> = HashSet::new();
    for (n, v) in d.benannt.iter().enumerate() {
        let nr = (n + 1).to_string();
        if v.kennung == 0 || v.kennung == u64::MAX || !seen.insert(v.kennung) {
            return Err(bad(tr!("proj-named-view-id", n = nr)));
        }
        let name = v.name.trim();
        if name.is_empty() || !names.insert(name.to_lowercase()) {
            return Err(bad(tr!("proj-named-view-name", n = nr)));
        }
        if name.chars().count() > MAX_NAMED_VIEW_NAME_CHARS {
            return Err(bad(tr!(
                "proj-named-view-name-long",
                n = nr,
                max = MAX_NAMED_VIEW_NAME_CHARS
            )));
        }
        out.user.push(NamedView {
            id: NamedViewId(v.kennung),
            // Wie beim Anlegen getrimmt; ein Name mit Leerzeichen am Rand wird so zu dem, den
            // `NamedViews::create` zugelassen hätte.
            name: name.to_string(),
            cam: cam(&v.kamera)?,
        });
    }
    let max = seen.iter().copied().max().unwrap_or(0);
    out.next_id = match d.naechste_kennung {
        // Ohne benannte Ansicht bleibt der Zähler 0 (so schreibt ihn `views_to`).
        0 if seen.is_empty() => 0,
        0 => max + 1,
        // u64::MAX ließe keine weitere Kennung zu.
        n if n > max && n < u64::MAX => n,
        _ => return Err(bad(tr!("proj-named-view-counter"))),
    };
    // Rahmen „Vorne“ und die übrigen Regeln (Kennungen, Namen, Kameras) wie beim Anlegen.
    out.check().map_err(|e| bad(e.to_string()))?;
    Ok(out)
}

/// Schreibt die Ansichten; `None` (Feld fehlt), wenn nichts zu schreiben ist.
fn views_to(v: &NamedViews) -> Option<AnsichtenDto> {
    if v.is_default() {
        return None;
    }
    let cam = |c: &ViewCam| KameraDto {
        ziel: v3(c.target),
        abstand: c.distance,
        drehung: [c.rotation.x, c.rotation.y, c.rotation.z, c.rotation.w],
        art: match c.mode {
            CameraMode::Orthographic => KameraartDto::Orthografisch,
            CameraMode::Perspective => KameraartDto::Perspektivisch,
            CameraMode::PerspectiveOrthoFaces => KameraartDto::PerspektivischOrthoFlaechen,
        },
    };
    Some(AnsichtenDto {
        home: v.home.as_ref().map(|h| HomeAnsichtDto {
            kamera: cam(&h.cam),
            einpassen: h.fit,
        }),
        vorne: v.front_frame.as_ref().map(frame_to),
        benannt: v
            .user
            .iter()
            .map(|n| BenannteAnsichtDto {
                kennung: n.id.0,
                name: n.name.clone(),
                kamera: cam(&n.cam),
            })
            .collect(),
        naechste_kennung: v.next_id,
    })
}

fn set_item_from(origin: &str, name: &str, d: &SatzelementDto) -> Result<SetItem> {
    Ok(match d {
        SatzelementDto::Koerper { koerper } => SetItem::Body(body_from(koerper)),
        SatzelementDto::Flaeche { flaeche } => SetItem::Face(face_from(origin, name, flaeche)?),
        SatzelementDto::Kante { kante } => SetItem::Edge(edge_from(origin, name, kante)?),
        SatzelementDto::Ecke { kante, ende } => SetItem::Vertex(VertexRef {
            edge: edge_from(origin, name, kante)?,
            end: *ende,
        }),
        SatzelementDto::Skizzenkurve { skizze, kurve } => SetItem::SketchCurve {
            sketch: FeatureId(*skizze),
            curve: CurveId::from_index(sketch_index(origin, name, *kurve)?),
        },
        SatzelementDto::Skizzenpunkt { skizze, punkt } => SetItem::SketchPoint {
            sketch: FeatureId(*skizze),
            point: PointId::from_index(sketch_index(origin, name, *punkt)?),
        },
        SatzelementDto::Ebene { feature } => SetItem::Plane(FeatureId(*feature)),
        SatzelementDto::Achse { feature } => SetItem::Axis(FeatureId(*feature)),
        SatzelementDto::Ursprungsebene { ebene } => SetItem::OriginPlane(match ebene.as_str() {
            "xy" => StandardPlane::XY,
            "xz" => StandardPlane::XZ,
            "yz" => StandardPlane::YZ,
            other => {
                return Err(feature_corrupt(
                    origin,
                    name,
                    tr!("proj-unknown-plane", value = other),
                ));
            }
        }),
        SatzelementDto::Ursprungsachse { achse } => SetItem::OriginAxis(match achse.as_str() {
            "x" => StdAxis::X,
            "y" => StdAxis::Y,
            "z" => StdAxis::Z,
            other => {
                return Err(feature_corrupt(
                    origin,
                    name,
                    tr!("proj-unknown-axis", value = other),
                ));
            }
        }),
        SatzelementDto::Leinwand { feature } => SetItem::Canvas(FeatureId(*feature)),
        SatzelementDto::Netz { netz } => SetItem::Mesh(MeshId(*netz)),
    })
}

/// Auswahlsätze für die Datei in Browser-Reihenfolge, mit Kennungen.
fn selection_sets_to(s: &SelectionSets) -> Vec<AuswahlsatzDto> {
    s.sets
        .iter()
        .map(|set| AuswahlsatzDto {
            kennung: set.id.0,
            name: set.name.clone(),
            elemente: set.items.iter().map(set_item_to).collect(),
        })
        .collect()
}

fn set_item_to(i: &SetItem) -> SatzelementDto {
    match i {
        SetItem::Body(b) => SatzelementDto::Koerper {
            koerper: body_to(b),
        },
        SetItem::Face(f) => SatzelementDto::Flaeche {
            flaeche: face_to(f),
        },
        SetItem::Edge(e) => SatzelementDto::Kante { kante: edge_to(e) },
        SetItem::Vertex(v) => SatzelementDto::Ecke {
            kante: edge_to(&v.edge),
            ende: v.end,
        },
        SetItem::SketchCurve { sketch, curve } => SatzelementDto::Skizzenkurve {
            skizze: sketch.0,
            kurve: curve.index(),
        },
        SetItem::SketchPoint { sketch, point } => SatzelementDto::Skizzenpunkt {
            skizze: sketch.0,
            punkt: point.index(),
        },
        SetItem::Plane(f) => SatzelementDto::Ebene { feature: f.0 },
        SetItem::Axis(f) => SatzelementDto::Achse { feature: f.0 },
        SetItem::OriginPlane(p) => SatzelementDto::Ursprungsebene {
            ebene: plane_name(*p).to_string(),
        },
        SetItem::OriginAxis(a) => SatzelementDto::Ursprungsachse {
            achse: axis_name(*a).to_string(),
        },
        SetItem::Canvas(f) => SatzelementDto::Leinwand { feature: f.0 },
        SetItem::Mesh(m) => SatzelementDto::Netz { netz: m.0 },
    }
}

/// Formeln der Zahlenfelder eines Features: bekannte Schlüssel, die die Art auch hat.
fn feature_formulas_from(origin: &str, f: &FeatureDto, kind: &FeatureKind) -> Result<Formulas> {
    let bad = |m: String| {
        ProjectError::corrupt(
            origin,
            tr!("proj-ctx-feature", name = f.name.as_str(), msg = m),
        )
    };
    let keys = field_keys(kind);
    let mut out = Formulas::new();
    for (key, text) in &f.formeln {
        let k = FieldKey::from_file_key(key)
            .ok_or_else(|| bad(tr!("proj-formula-unknown-field", key = quoted(key))))?;
        // Zwischenstände der Entwicklung tragen bei „Alle“ auch die Formel der wirkungslosen Spitze.
        if k == FieldKey::SpitzenWinkel
            && matches!(kind, FeatureKind::Hole(h) if h.tip_angle.is_some())
            && !keys.contains(&k)
        {
            continue;
        }
        if !keys.contains(&k) {
            return Err(bad(tr!("proj-formula-field-none", key = quoted(key))));
        }
        out.insert(
            k,
            formula_from(origin, &tr!("proj-w-quoted", name = f.name.as_str()), text)?,
        );
    }
    Ok(out)
}

/// Parametertabelle samt Zähler. Hier geprüft: Anzahl, Längen, Art, Kennungen; die Tabelle
/// selbst (Namensregeln, doppelte Namen, Kreise, unbekannte Namen) prüft
/// `Document::from_snapshot`.
fn parameters_from(origin: &str, file: &VersionFile) -> Result<(Vec<Parameter>, u64)> {
    if file.parameter.len() > MAX_PARAMETERS {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-too-many-parameters", max = MAX_PARAMETERS.to_string()),
        ));
    }
    let next = counter(
        origin,
        &tr!("proj-w-parameter-counter"),
        file.naechster_parameter,
        file.parameter.iter().map(|p| p.id),
    )?;
    let mut ids = HashSet::with_capacity(file.parameter.len());
    let mut out = Vec::with_capacity(file.parameter.len());
    for p in &file.parameter {
        if too_long(&p.name, MAX_PARAM_NAME_CHARS) {
            return Err(ProjectError::corrupt(
                origin,
                tr!(
                    "proj-param-name-too-long",
                    max = MAX_PARAM_NAME_CHARS.to_string()
                ),
            ));
        }
        let bad = |m: String| {
            ProjectError::corrupt(
                origin,
                tr!("proj-ctx-parameter", name = p.name.as_str(), msg = m),
            )
        };
        if !ids.insert(p.id) {
            return Err(bad(tr!("proj-duplicate-id")));
        }
        let unit = value_of(&PARAM_UNITS, &p.art)
            .ok_or_else(|| bad(tr!("proj-param-unknown-unit", value = quoted(&p.art))))?;
        if too_long(&p.kommentar, MAX_COMMENT_CHARS) {
            return Err(bad(tr!(
                "proj-param-comment-too-long",
                max = MAX_COMMENT_CHARS.to_string()
            )));
        }
        out.push(Parameter {
            id: ParamId(p.id),
            name: p.name.clone(),
            formula: formula_from(
                origin,
                &tr!("proj-w-parameter", name = p.name.as_str()),
                &p.formel,
            )?,
            unit,
            comment: p.kommentar.clone(),
        });
    }
    Ok((out, next))
}

fn parameter_to(p: &Parameter) -> ParameterDto {
    ParameterDto {
        id: p.id.0,
        name: p.name.clone(),
        formel: p.formula.clone(),
        art: name_of(&PARAM_UNITS, p.unit),
        kommentar: p.comment.clone(),
    }
}

/// Hat die Datei Parameter oder Formeln (erst ab Format 9)?
fn has_format_9_data(file: &VersionFile) -> bool {
    !file.parameter.is_empty()
        || file.naechster_parameter != 0
        || file.features.iter().any(|f| {
            !f.formeln.is_empty() || matches!(&f.art, KindDto::Skizze(s) if !s.formeln.is_empty())
        })
}

// ---- Netze ------------------------------------------------------------------------------

/// Liest die Netze einer Datei. Vor dem Dekodieren werden Länge der Zeichenkette (auch in
/// Summe) und der Kopf gegen die Grenzen und gegen die Gesamtlänge geprüft (Spec §7).
fn meshes_from(origin: &str, list: &[MeshDto]) -> Result<BTreeMap<MeshId, Arc<ExchangeMesh>>> {
    let mut total: u64 = 0;
    let mut out = BTreeMap::new();
    for d in list {
        let bad = |m: &str| {
            ProjectError::corrupt(origin, tr!("proj-ctx-mesh", id = d.id.to_string(), msg = m))
        };
        if d.id == 0 {
            return Err(bad(&tr!("proj-bad-id")));
        }
        let len = base64::decoded_len(&d.daten).map_err(|e| bad(&e.to_string()))? as u64;
        total = total.saturating_add(len);
        if len > MAX_MESH_BYTES || total > MAX_MESH_BYTES {
            return Err(bad(&tr!("proj-mesh-too-big")));
        }
        let head = base64::decode_prefix(&d.daten, 8).map_err(|e| bad(&e.to_string()))?;
        let expected =
            ExchangeMesh::byte_len_from_header(&head).map_err(|e| bad(&e.to_string()))?;
        if expected != len {
            return Err(bad(&tr!("proj-mesh-length-mismatch")));
        }
        let bytes = base64::decode(&d.daten).map_err(|e| bad(&e.to_string()))?;
        let mesh = ExchangeMesh::from_bytes(&bytes).map_err(|e| bad(&e.to_string()))?;
        if out.insert(MeshId(d.id), Arc::new(mesh)).is_some() {
            return Err(bad(&tr!("proj-duplicate-id")));
        }
    }
    Ok(out)
}

// ---- STEP-Formen (Format 10) ------------------------------------------------------------

/// Formen für die Datei: nur die von STEP-Körpern benutzten, aufsteigend nach Kennung. Zeigen
/// mehrere Kennungen auf dieselbe Form (dasselbe `Arc`, etwa zwei Körper aus einem Eintrag),
/// steht der Text nur einmal in der Datei, unter der kleinsten dieser Kennungen. Liefert die
/// Einträge und die Zuordnung Formkennung → Kennung in der Datei. Baut keinen Körper.
fn step_forms_to(s: &Snapshot) -> (Vec<StepFormDto>, BTreeMap<StepShapeId, u64>) {
    let used: HashSet<StepShapeId> = s
        .features
        .iter()
        .filter_map(|f| f.kind.step_shape_ref())
        .collect();
    let mut written: Vec<(&Arc<StepShape>, u64)> = Vec::new();
    let mut forms = Vec::new();
    let mut map = BTreeMap::new();
    for (id, shape) in s.step_shapes.iter().filter(|(id, _)| used.contains(id)) {
        if let Some((_, file_id)) = written.iter().find(|(w, _)| Arc::ptr_eq(w, shape)) {
            map.insert(*id, *file_id);
            continue;
        }
        written.push((shape, id.0));
        map.insert(*id, id.0);
        forms.push(StepFormDto {
            id: id.0,
            genauigkeit: shape.tolerance_mm(),
            genauigkeit_unbekannt: !shape.tolerance_known(),
            text: shape.text().to_string(),
        });
    }
    (forms, map)
}

/// Liest die STEP-Formen einer Datei. Geprüft werden Kennung (nicht 0, nicht doppelt), die
/// Summe der Textlängen (`planora_feature::MAX_STEP_TEXT_SUM_BYTES`, dieselbe Grenze wie beim
/// Import) und je Form nur Kopf und Genauigkeit (`StepShape::new`, Plan P14);
/// gebaut wird erst beim Rechnen, ein kaputter Körpertext lädt mit Fehlerstatus am Feature.
fn step_forms_from(
    origin: &str,
    list: Vec<StepFormDto>,
) -> Result<BTreeMap<StepShapeId, Arc<StepShape>>> {
    check_len(origin, &|| tr!("proj-l-step-shapes"), list.len())?;
    let total = list
        .iter()
        .fold(0usize, |sum, f| sum.saturating_add(f.text.len()));
    if total > step_text_sum_limit() {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-step-forms-too-big"),
        ));
    }
    let mut out = BTreeMap::new();
    for f in list {
        let bad = |m: &str| {
            ProjectError::corrupt(
                origin,
                tr!("proj-ctx-step-form", id = f.id.to_string(), msg = m),
            )
        };
        if f.id == 0 {
            return Err(bad(&tr!("proj-bad-id")));
        }
        if out.contains_key(&StepShapeId(f.id)) {
            return Err(bad(&tr!("proj-duplicate-id")));
        }
        let mut shape = StepShape::new(f.text, f.genauigkeit).map_err(|m| bad(&m))?;
        if f.genauigkeit_unbekannt {
            shape = shape.accuracy_unknown();
        }
        out.insert(StepShapeId(f.id), Arc::new(shape));
    }
    Ok(out)
}

// ---- Zeichnungen (Format 4 und 5) -------------------------------------------------------------

/// Ausrichtung freier Texte.
const TEXT_ALIGNS: [(TextAlign, &str); 3] = [
    (TextAlign::Left, "links"),
    (TextAlign::Center, "mitte"),
    (TextAlign::Right, "rechts"),
];

/// Isometrie aus einer Ecke (rechts, vorn, oben).
const fn corner(right: bool, front: bool, above: bool) -> ViewKind {
    ViewKind::Corner(planora_drawing::model::Corner {
        right,
        front,
        above,
    })
}

const PAPERS: [(Paper, &str); 5] = [
    (Paper::A4, "A4"),
    (Paper::A3, "A3"),
    (Paper::A2, "A2"),
    (Paper::A1, "A1"),
    (Paper::A0, "A0"),
];
const PROJECTIONS: [(Projection, &str); 2] =
    [(Projection::First, "erst"), (Projection::Third, "dritt")];
const VIEW_KINDS: [(ViewKind, &str); 14] = [
    (ViewKind::Front, "vorne"),
    (ViewKind::Back, "hinten"),
    (ViewKind::Left, "links"),
    (ViewKind::Right, "rechts"),
    (ViewKind::Top, "oben"),
    (ViewKind::Bottom, "unten"),
    (ViewKind::Isometric, "iso"),
    // Ecke des Auges: links/rechts, vorn/hinten, oben/unten (ab Format 54).
    (corner(false, false, false), "iso-links-hinten-unten"),
    (corner(false, false, true), "iso-links-hinten-oben"),
    (corner(false, true, false), "iso-links-vorn-unten"),
    (corner(false, true, true), "iso-links-vorn-oben"),
    (corner(true, false, false), "iso-rechts-hinten-unten"),
    (corner(true, false, true), "iso-rechts-hinten-oben"),
    (corner(true, true, false), "iso-rechts-vorn-unten"),
];

fn name_of<T: PartialEq + Copy>(table: &[(T, &'static str)], x: T) -> String {
    table
        .iter()
        .find(|(v, _)| *v == x)
        .map(|(_, n)| (*n).to_string())
        .unwrap_or_default()
}

fn value_of<T: Copy>(table: &[(T, &'static str)], s: &str) -> Option<T> {
    table.iter().find(|(_, n)| *n == s).map(|(v, _)| *v)
}

/// Lageangabe auf dem Blatt: endlich und im Betrag höchstens `MAX_POS_MM`.
fn pos(origin: &str, what: What, x: f64) -> Result<f64> {
    if x.is_finite() && x.abs() <= MAX_POS_MM {
        Ok(x)
    } else {
        Err(ProjectError::corrupt(
            origin,
            tr!("proj-number-invalid", what = what()),
        ))
    }
}

/// Zähler aus der Datei: 0 heißt „größte Kennung + 1“ (bzw. 1 ohne Kennungen). Jede Kennung
/// muss größer als 0 und kleiner als der Zähler sein; `u64::MAX` ist kein gültiger Zähler.
fn counter(
    origin: &str,
    what: &str,
    stored: u64,
    ids: impl Iterator<Item = u64> + Clone,
) -> Result<u64> {
    let bad_id = || ProjectError::corrupt(origin, tr!("proj-counter-bad-id", what = what));
    let next = if stored == 0 {
        match ids.clone().max() {
            Some(m) => m.checked_add(1).ok_or_else(bad_id)?,
            None => 1,
        }
    } else {
        stored
    };
    if next == u64::MAX {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-counter-invalid", what = what),
        ));
    }
    if ids.into_iter().any(|id| id == 0 || id >= next) {
        return Err(bad_id());
    }
    Ok(next)
}

// ---- Maße (Format 5) --------------------------------------------------------------------

const DIM_KINDS: [(DimKind, &str); 6] = [
    (DimKind::Horizontal, "waagerecht"),
    (DimKind::Vertical, "senkrecht"),
    (DimKind::Aligned, "schraeg"),
    (DimKind::Diameter, "durchmesser"),
    (DimKind::Radius, "radius"),
    (DimKind::Angle, "winkel"),
];
const END_SELS: [(EndSel, &str); 2] = [(EndSel::Start, "anfang"), (EndSel::End, "ende")];
const CHAIN_MODES: [(ChainMode, &str); 2] =
    [(ChainMode::Chain, "kette"), (ChainMode::Baseline, "bezug")];

fn tag_to(t: &TagData) -> FaceRefDto {
    FaceRefDto {
        herkunft: t.origin,
        rolle: t.role.clone(),
        hinweis: v3(t.hint),
    }
}

/// Bezug in der Datei; `None`, wenn die Daten nicht zur Art passen (Kantenbezug mit
/// Flächendaten oder umgekehrt), was die Prüfung des Dokuments ausschließt.
fn georef_to(r: &GeoRef) -> Option<BezugDto> {
    Some(match r {
        GeoRef::Edge(GeoRefData::Edge { a, b, hint }) => BezugDto::Kante {
            a: tag_to(a),
            b: tag_to(b),
            hinweis: v3(*hint),
        },
        GeoRef::EdgeEnd {
            edge: GeoRefData::Edge { a, b, hint },
            end,
        } => BezugDto::Kantenende {
            a: tag_to(a),
            b: tag_to(b),
            hinweis: v3(*hint),
            ende: name_of(&END_SELS, *end),
        },
        GeoRef::Center(GeoRefData::Edge { a, b, hint }) => BezugDto::Mitte {
            a: tag_to(a),
            b: tag_to(b),
            hinweis: v3(*hint),
        },
        GeoRef::Face(GeoRefData::Face(t)) => BezugDto::Flaeche { marke: tag_to(t) },
        _ => return None,
    })
}

fn tolerance_to(t: &DimTolerance) -> ToleranzDto {
    match t {
        DimTolerance::None => ToleranzDto::Keine,
        DimTolerance::Symmetric(wert) => ToleranzDto::Symmetrisch { wert: *wert },
        DimTolerance::Limits { upper, lower } => ToleranzDto::Abmasse {
            oben: *upper,
            unten: *lower,
        },
        DimTolerance::LimitSizes { upper, lower } => ToleranzDto::Grenzmasse {
            oben: *upper,
            unten: *lower,
        },
        DimTolerance::Fit(text) => ToleranzDto::Passung { text: text.clone() },
    }
}

fn dimension_to(m: &DimSpec) -> Result<MassDto> {
    let bezuege = m
        .refs
        .iter()
        .map(|r| {
            georef_to(r).ok_or_else(|| {
                ProjectError::Invalid(tr!("proj-dim-ref-mismatch", id = m.id.0.to_string()))
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(MassDto {
        id: m.id.0,
        ansicht: m.view.0,
        art: name_of(&DIM_KINDS, m.kind),
        bezuege,
        abstand: m.offset,
        winkel: m.angle,
        textversatz: [m.text_shift.0, m.text_shift.1],
        toleranz: tolerance_to(&m.tolerance),
        stellen: m.decimals,
        text: m.text_override.clone(),
        kette: m.chain.map(|c| KetteDto {
            gruppe: c.group,
            modus: name_of(&CHAIN_MODES, c.mode),
            reihenfolge: c.order,
        }),
        vorgeschlagen: m.suggested,
    })
}

/// Hinweispunkt eines Maßbezugs: dieselbe Regel wie bei den übrigen Verweisen ([`num`]:
/// endlich, Betrag höchstens `2·MAX_COORD_MM` = `MAX_HINT_MM`), denn es ist ein Modellpunkt,
/// kein Blattwert.
fn hint_from(origin: &str, what: &str, v: V3) -> Result<DVec3> {
    dv3(
        origin,
        &|| tr!("proj-what-label", what = what, label = tr!("proj-l-hint")),
        v,
    )
}

/// Liest eine Flächenmarke eines Maßbezugs: Rolle höchstens [`MAX_ROLE_CHARS`] Zeichen,
/// Hinweispunkt wie in [`hint_from`].
fn tag_from(origin: &str, what: &str, d: &FaceRefDto) -> Result<TagData> {
    if d.rolle.chars().count() > MAX_ROLE_CHARS {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-role-too-long",
                what = what,
                max = MAX_ROLE_CHARS.to_string()
            ),
        ));
    }
    Ok(TagData {
        origin: d.herkunft,
        role: d.rolle.clone(),
        hint: hint_from(origin, what, d.hinweis)?,
    })
}

fn edge_data_from(
    origin: &str,
    what: &str,
    a: &FaceRefDto,
    b: &FaceRefDto,
    hinweis: V3,
) -> Result<GeoRefData> {
    Ok(GeoRefData::Edge {
        a: tag_from(origin, what, a)?,
        b: tag_from(origin, what, b)?,
        hint: hint_from(origin, what, hinweis)?,
    })
}

fn georef_from(origin: &str, what: &str, d: &BezugDto) -> Result<GeoRef> {
    Ok(match d {
        BezugDto::Kante { a, b, hinweis } => {
            GeoRef::Edge(edge_data_from(origin, what, a, b, *hinweis)?)
        }
        BezugDto::Kantenende {
            a,
            b,
            hinweis,
            ende,
        } => GeoRef::EdgeEnd {
            end: value_of(&END_SELS, ende).ok_or_else(|| {
                ProjectError::corrupt(
                    origin,
                    tr!("proj-edge-end-unknown", what = what, value = ende.as_str()),
                )
            })?,
            edge: edge_data_from(origin, what, a, b, *hinweis)?,
        },
        BezugDto::Mitte { a, b, hinweis } => {
            GeoRef::Center(edge_data_from(origin, what, a, b, *hinweis)?)
        }
        BezugDto::Flaeche { marke } => {
            GeoRef::Face(GeoRefData::Face(tag_from(origin, what, marke)?))
        }
    })
}

fn tolerance_from(origin: &str, what: &str, d: &ToleranzDto) -> Result<DimTolerance> {
    let t = |x: f64| {
        if x.is_finite() && x.abs() <= MAX_TOL_MM {
            Ok(x)
        } else {
            Err(ProjectError::corrupt(
                origin,
                tr!("proj-tolerance-number-invalid", what = what),
            ))
        }
    };
    Ok(match d {
        ToleranzDto::Keine => DimTolerance::None,
        ToleranzDto::Symmetrisch { wert } => DimTolerance::Symmetric(t(*wert)?),
        ToleranzDto::Abmasse { oben, unten } => DimTolerance::Limits {
            upper: t(*oben)?,
            lower: t(*unten)?,
        },
        ToleranzDto::Grenzmasse { oben, unten } => DimTolerance::LimitSizes {
            upper: t(*oben)?,
            lower: t(*unten)?,
        },
        ToleranzDto::Passung { text } => {
            if text.chars().count() > MAX_FIT_CHARS {
                return Err(ProjectError::corrupt(
                    origin,
                    tr!(
                        "proj-fit-too-long",
                        what = what,
                        max = MAX_FIT_CHARS.to_string()
                    ),
                ));
            }
            DimTolerance::Fit(text.clone())
        }
    })
}

/// Liest ein Maß. `views`: Ansichten der Zeichnung mit ihrer Art (das Maß muss zu einer
/// Normansicht gehören).
fn dimension_from(
    origin: &str,
    drawing: &str,
    views: &HashMap<ViewId, ViewKind>,
    d: &MassDto,
) -> Result<DimSpec> {
    let what = tr!("proj-w-dimension", drawing = drawing, id = d.id.to_string());
    let bad = |m: String| {
        ProjectError::corrupt(origin, tr!("proj-ctx-what", what = what.as_str(), msg = m))
    };
    let kind = value_of(&DIM_KINDS, &d.art)
        .ok_or_else(|| bad(tr!("proj-dim-unknown-kind", value = d.art.as_str())))?;
    match views.get(&ViewId(d.ansicht)) {
        None => return Err(bad(tr!("proj-dim-no-view"))),
        Some(k) if !k.is_normal() => {
            return Err(bad(tr!("proj-dim-iso-view")));
        }
        Some(_) => {}
    }
    let (lo, hi) = ref_count(kind);
    if d.bezuege.len() < lo || d.bezuege.len() > hi {
        return Err(bad(tr!("proj-dim-wrong-refs")));
    }
    let refs = d
        .bezuege
        .iter()
        .map(|r| georef_from(origin, &what, r))
        .collect::<Result<Vec<_>>>()?;
    if d.stellen > MAX_DECIMALS {
        return Err(bad(tr!(
            "proj-dim-decimals",
            max = MAX_DECIMALS.to_string()
        )));
    }
    if d.text
        .as_ref()
        .is_some_and(|t| t.chars().count() > MAX_DIM_TEXT_CHARS)
    {
        return Err(bad(tr!(
            "proj-dim-text-too-long",
            max = MAX_DIM_TEXT_CHARS.to_string()
        )));
    }
    // Eine Stelle in einer Kette ist höchstens so groß wie die Zahl der Maße einer Zeichnung
    // (gestapelte Bezugsmaße liegen sonst unbegrenzt weit draußen).
    if let Some(k) = &d.kette
        && k.reihenfolge as usize >= MAX_DIMENSIONS
    {
        return Err(bad(tr!(
            "proj-dim-chain-order",
            max = (MAX_DIMENSIONS - 1).to_string()
        )));
    }
    let chain = match &d.kette {
        None => None,
        Some(k) => Some(ChainSpec {
            group: k.gruppe,
            mode: value_of(&CHAIN_MODES, &k.modus)
                .ok_or_else(|| bad(tr!("proj-dim-unknown-chain", value = k.modus.as_str())))?,
            order: k.reihenfolge,
        }),
    };
    let p = |label: Label, x: f64| {
        pos(
            origin,
            &|| tr!("proj-what-label", what = what.as_str(), label = label()),
            x,
        )
    };
    Ok(DimSpec {
        id: DimId(d.id),
        view: ViewId(d.ansicht),
        kind,
        refs,
        offset: p(|| tr!("proj-l-distance"), d.abstand)?,
        angle: p(|| tr!("proj-l-angle"), d.winkel)?,
        text_shift: (
            p(|| tr!("proj-l-text-shift"), d.textversatz[0])?,
            p(|| tr!("proj-l-text-shift"), d.textversatz[1])?,
        ),
        tolerance: tolerance_from(origin, &what, &d.toleranz)?,
        decimals: d.stellen,
        text_override: d.text.clone(),
        chain,
        suggested: d.vorgeschlagen,
    })
}

/// Liest die Maße einer Zeichnung samt Maßzähler: Anzahl begrenzt, Kennungen größer als 0,
/// kleiner als der Zähler und eindeutig, Maße einer Gruppe mit derselben Kettenart. Die
/// übrigen Regeln (gleiche Art und Ansicht in einer Gruppe, Stellen eindeutig) prüft danach
/// `validate_drawing` beim Laden des Dokuments.
fn dimensions_from(
    origin: &str,
    d: &ZeichnungDto,
    views: &HashMap<ViewId, ViewKind>,
) -> Result<(Vec<DimSpec>, u64)> {
    let ctx = |m: &str| {
        ProjectError::corrupt(
            origin,
            tr!("proj-ctx-drawing", name = d.name.as_str(), msg = m),
        )
    };
    if d.masse.len() > MAX_DIMENSIONS {
        return Err(ctx(&tr!("proj-dim-too-many")));
    }
    let next = counter(
        origin,
        &tr!("proj-w-dimension-counter", name = d.name.as_str()),
        d.naechstes_mass,
        d.masse.iter().map(|m| m.id),
    )?;
    let mut ids = HashSet::with_capacity(d.masse.len());
    let mut modes: HashMap<u64, ChainMode> = HashMap::new();
    let mut out = Vec::with_capacity(d.masse.len());
    for m in &d.masse {
        if !ids.insert(m.id) {
            return Err(ctx(&tr!("proj-dim-id-twice")));
        }
        let spec = dimension_from(origin, &d.name, views, m)?;
        if let Some(c) = spec.chain
            && *modes.entry(c.group).or_insert(c.mode) != c.mode
        {
            return Err(ctx(&tr!("proj-dim-chain-mixed")));
        }
        out.push(spec);
    }
    Ok((out, next))
}

fn field_to(v: &FieldValue) -> Option<String> {
    match v {
        FieldValue::Auto => None,
        FieldValue::Text(t) => Some(t.clone()),
    }
}

fn field_from(v: &Option<String>) -> FieldValue {
    v.as_ref()
        .map_or(FieldValue::Auto, |t| FieldValue::Text(t.clone()))
}

fn notes_to(n: &NotesValue) -> Option<Vec<String>> {
    match n {
        NotesValue::Auto => None,
        NotesValue::Lines(l) => Some(l.clone()),
    }
}

fn notes_from(n: &Option<Vec<String>>) -> NotesValue {
    n.as_ref()
        .map_or(NotesValue::Auto, |l| NotesValue::Lines(l.clone()))
}

fn project_to(p: &ProjectInfo) -> ProjektangabenDto {
    ProjektangabenDto {
        anmeldename: p.login.clone(),
        eigentuemer: field_to(&p.owner),
        ersteller: field_to(&p.creator),
        geprueft: field_to(&p.checked),
        freigabe: field_to(&p.approved),
        werkstoff: field_to(&p.material),
        allgemeintoleranz: field_to(&p.tolerance),
        hinweise: notes_to(&p.notes),
    }
}

fn project_from(origin: &str, p: &ProjektangabenDto) -> Result<ProjectInfo> {
    let info = ProjectInfo {
        login: p.anmeldename.clone(),
        owner: field_from(&p.eigentuemer),
        creator: field_from(&p.ersteller),
        checked: field_from(&p.geprueft),
        approved: field_from(&p.freigabe),
        material: field_from(&p.werkstoff),
        tolerance: field_from(&p.allgemeintoleranz),
        notes: notes_from(&p.hinweise),
    };
    validate_project_info(&info)
        .map_err(|e| ProjectError::corrupt(origin, tr!("proj-ctx-project-info", msg = e)))?;
    Ok(info)
}

fn sheet_info_to(i: &SheetInfo) -> BlattangabenDto {
    BlattangabenDto {
        angelegt: i.created.clone(),
        nummer: field_to(&i.number),
        titel: field_to(&i.title),
        zusatztitel: field_to(&i.subtitle),
        dokumentart: field_to(&i.doc_type),
        dokumentstatus: field_to(&i.status),
        ausgabedatum: field_to(&i.issued),
        aenderungsstand: field_to(&i.revision),
        blatt: field_to(&i.sheet_of),
        format: field_to(&i.format),
        massstab: field_to(&i.scale),
        gewicht: field_to(&i.weight),
        hinweise: notes_to(&i.notes),
        aenderungen: i
            .revisions
            .iter()
            .map(|r| AenderungDto {
                buchstabe: field_to(&r.letter),
                beschreibung: r.description.clone(),
                datum: r.date.clone(),
                name: r.name.clone(),
            })
            .collect(),
        stueckliste: i.parts_list,
    }
}

fn sheet_info_from(origin: &str, name: &str, b: &BlattangabenDto) -> Result<SheetInfo> {
    let info = SheetInfo {
        created: b.angelegt.clone(),
        number: field_from(&b.nummer),
        title: field_from(&b.titel),
        subtitle: field_from(&b.zusatztitel),
        doc_type: field_from(&b.dokumentart),
        status: field_from(&b.dokumentstatus),
        issued: field_from(&b.ausgabedatum),
        revision: field_from(&b.aenderungsstand),
        sheet_of: field_from(&b.blatt),
        format: field_from(&b.format),
        scale: field_from(&b.massstab),
        weight: field_from(&b.gewicht),
        notes: notes_from(&b.hinweise),
        revisions: b
            .aenderungen
            .iter()
            .map(|a| Revision {
                letter: field_from(&a.buchstabe),
                description: a.beschreibung.clone(),
                date: a.datum.clone(),
                name: a.name.clone(),
            })
            .collect(),
        parts_list: b.stueckliste,
    };
    validate_sheet_info(&info).map_err(|e| {
        ProjectError::corrupt(origin, tr!("proj-ctx-drawing", name = name, msg = e))
    })?;
    Ok(info)
}

fn body_key_from(k: [u64; 2]) -> Option<BodyKey> {
    Some(BodyKey {
        feature: k[0],
        index: u32::try_from(k[1]).ok()?,
    })
}

/// Sichtbarkeit für die Datei; `None` im Grundzustand (das Feld fehlt dann).
/// Die Sichtbarkeit, wie sie in die Datei geht: Eine Isolierung ohne isolierten Körper gibt es
/// nicht (das Dokument beendet sie mit dem letzten); ein solcher Stand gilt als ohne Isolierung.
fn written_visibility(v: &Visibility) -> std::borrow::Cow<'_, Visibility> {
    if v.isolation.as_ref().is_some_and(|i| i.isolated.is_empty()) {
        std::borrow::Cow::Owned(Visibility {
            isolation: None,
            ..v.clone()
        })
    } else {
        std::borrow::Cow::Borrowed(v)
    }
}

fn visibility_to(v: &Visibility) -> Option<SichtbarkeitDto> {
    let v = &*written_visibility(v);
    if v.is_default() {
        return None;
    }
    let keys = |set: &BTreeSet<BodyKey>| -> Vec<[u64; 2]> {
        set.iter()
            .map(|k| [k.feature, u64::from(k.index)])
            .collect()
    };
    let planes = [
        (StandardPlane::XY, GrundebeneDto::Xy),
        (StandardPlane::XZ, GrundebeneDto::Xz),
        (StandardPlane::YZ, GrundebeneDto::Yz),
    ];
    let folders = [
        (v.folders.bodies, OrdnerDto::Koerper),
        (v.folders.sketches, OrdnerDto::Skizzen),
        (v.folders.planes, OrdnerDto::Konstruktion),
        // Nur mit einer Leinwand gesetzt (Format 19 kommt dann von der Leinwand).
        (v.folders.canvases, OrdnerDto::Leinwaende),
    ];
    Some(SichtbarkeitDto {
        koerper: v
            .bodies
            .iter()
            .map(|k| [k.feature, u64::from(k.index)])
            .collect(),
        features: v.features.iter().map(|f| f.0).collect(),
        grundebenen: planes
            .into_iter()
            .filter(|(p, _)| v.origin_shown(*p))
            .map(|(_, d)| d)
            .collect(),
        ursprung: origin_parts_dto(v.origin_parts),
        bks_teile: v
            .ucs_parts
            .iter()
            .map(|(id, part)| BksTeilDto {
                bks: id.0,
                teil: match part {
                    UcsPart::Origin => BksTeilArtDto::Ursprung,
                    UcsPart::Axis(StdAxis::X) => BksTeilArtDto::X,
                    UcsPart::Axis(StdAxis::Y) => BksTeilArtDto::Y,
                    UcsPart::Axis(StdAxis::Z) => BksTeilArtDto::Z,
                    UcsPart::Plane(StandardPlane::XY) => BksTeilArtDto::Xy,
                    UcsPart::Plane(StandardPlane::XZ) => BksTeilArtDto::Xz,
                    UcsPart::Plane(StandardPlane::YZ) => BksTeilArtDto::Yz,
                },
            })
            .collect(),
        ordner: folders
            .into_iter()
            .filter(|(hidden, _)| *hidden)
            .map(|(_, d)| d)
            .collect(),
        // Sperre und Isolierung (Format 43) nur, wenn vorhanden: sonst bleibt die Datei
        // bytegleich.
        gesperrt: (!v.locked.is_empty()).then(|| GesperrtDto {
            koerper: keys(&v.locked.bodies),
            features: v.locked.features.iter().map(|f| f.0).collect(),
        }),
        isolierung: v.isolation.as_ref().map(|i| IsolierungDto {
            isoliert: keys(&i.isolated),
            koerper: keys(&i.hidden_bodies),
            features: i.hidden_features.iter().map(|f| f.0).collect(),
            gruppen: i.hidden_groups.iter().map(|g| g.0).collect(),
            grundebenen: planes
                .into_iter()
                .filter(|(p, _)| i.hidden_origin[origin_slot(*p)])
                .map(|(_, d)| d)
                .collect(),
            ursprung: origin_parts_dto(i.hidden_origin_parts),
        }),
    })
}

/// Platz einer Grundebene in `[XY, XZ, YZ]`.
fn origin_slot(p: StandardPlane) -> usize {
    match p {
        StandardPlane::XY => 0,
        StandardPlane::XZ => 1,
        StandardPlane::YZ => 2,
    }
}

/// Grundebene aus der Datei.
fn origin_plane_from(p: GrundebeneDto) -> StandardPlane {
    match p {
        GrundebeneDto::Xy => StandardPlane::XY,
        GrundebeneDto::Xz => StandardPlane::XZ,
        GrundebeneDto::Yz => StandardPlane::YZ,
    }
}

/// Körperschlüssel aus der Datei; ein Index jenseits von `u32` nennt keinen Körper und entfällt.
fn body_keys_from(list: &[[u64; 2]]) -> BTreeSet<BodyKey> {
    list.iter().filter_map(|k| body_key_from(*k)).collect()
}

/// Sichtbarkeit aus der Datei. Verweise auf fehlende Features fallen beim Bauen des Dokuments
/// weg ([`planora_feature::Document::set_visibility`]); ein Körperindex jenseits von `u32` nennt
/// keinen Körper und entfällt hier.
fn visibility_from(d: Option<&SichtbarkeitDto>) -> Visibility {
    let mut v = Visibility::default();
    let Some(d) = d else {
        return v;
    };
    v.bodies = body_keys_from(&d.koerper);
    v.features = d.features.iter().map(|f| FeatureId(*f)).collect();
    for p in &d.grundebenen {
        v.set_origin_shown(origin_plane_from(*p), true);
    }
    if let Some(g) = &d.gesperrt {
        v.locked = LockedSet {
            bodies: body_keys_from(&g.koerper),
            features: g.features.iter().map(|f| FeatureId(*f)).collect(),
        };
    }
    // Eine Isolierung ohne isolierten Körper gibt es nicht (das Dokument beendet sie mit dem
    // letzten): Sie entfällt.
    v.isolation = d.isolierung.as_ref().and_then(|i| {
        let isolated = body_keys_from(&i.isoliert);
        if isolated.is_empty() {
            return None;
        }
        let mut hidden_origin = [false; 3];
        for p in &i.grundebenen {
            hidden_origin[origin_slot(origin_plane_from(*p))] = true;
        }
        Some(Isolation {
            isolated,
            hidden_bodies: body_keys_from(&i.koerper),
            hidden_features: i.features.iter().map(|f| FeatureId(*f)).collect(),
            hidden_groups: i.gruppen.iter().map(|g| SketchGroupId(*g)).collect(),
            hidden_origin,
            hidden_origin_parts: origin_parts_from(&i.ursprung),
        })
    });
    v.origin_parts = origin_parts_from(&d.ursprung);
    v.ucs_parts = d
        .bks_teile
        .iter()
        .map(|t| {
            let part = match t.teil {
                BksTeilArtDto::Ursprung => UcsPart::Origin,
                BksTeilArtDto::X => UcsPart::Axis(StdAxis::X),
                BksTeilArtDto::Y => UcsPart::Axis(StdAxis::Y),
                BksTeilArtDto::Z => UcsPart::Axis(StdAxis::Z),
                BksTeilArtDto::Xy => UcsPart::Plane(StandardPlane::XY),
                BksTeilArtDto::Xz => UcsPart::Plane(StandardPlane::XZ),
                BksTeilArtDto::Yz => UcsPart::Plane(StandardPlane::YZ),
            };
            (FeatureId(t.bks), part)
        })
        .collect();
    for f in &d.ordner {
        match f {
            OrdnerDto::Koerper => v.folders.bodies = true,
            OrdnerDto::Skizzen => v.folders.sketches = true,
            OrdnerDto::Konstruktion => v.folders.planes = true,
            OrdnerDto::Leinwaende => v.folders.canvases = true,
        }
    }
    v
}

fn overrides_to(o: &BTreeMap<BodyKey, RowOverride>) -> Vec<StuecklisteZeileDto> {
    o.iter()
        .map(|(k, v)| StuecklisteZeileDto {
            koerper: [k.feature, u64::from(k.index)],
            benennung: field_to(&v.name),
            menge: field_to(&v.qty),
            werkstoff: field_to(&v.material),
            bemerkung: field_to(&v.note),
        })
        .collect()
}

fn overrides_from(
    origin: &str,
    list: &[StuecklisteZeileDto],
) -> Result<BTreeMap<BodyKey, RowOverride>> {
    let bad = |m: String| ProjectError::corrupt(origin, tr!("proj-ctx-parts-list", msg = m));
    // Die Länge ist beim Lesen schon auf MAX_OVERRIDES begrenzt (`de_overrides`).
    let mut out = BTreeMap::new();
    for z in list {
        let key = body_key_from(z.koerper).ok_or_else(|| bad(tr!("proj-parts-bad-body")))?;
        let o = RowOverride {
            name: field_from(&z.benennung),
            qty: field_from(&z.menge),
            material: field_from(&z.werkstoff),
            note: field_from(&z.bemerkung),
        };
        validate_override(&o).map_err(bad)?;
        if o.is_auto() {
            return Err(bad(tr!("proj-parts-no-texts")));
        }
        if out.insert(key, o).is_some() {
            return Err(bad(tr!("proj-parts-body-twice")));
        }
    }
    Ok(out)
}

fn drawing_to(d: &Drawing, with_marks: bool, with_parts: bool) -> Result<ZeichnungDto> {
    Ok(ZeichnungDto {
        id: d.id.0,
        name: d.name.clone(),
        blatt: BlattDto {
            papier: name_of(&PAPERS, d.sheet.paper),
            quer: d.sheet.landscape,
        },
        projektion: name_of(&PROJECTIONS, d.projection),
        naechste_ansicht: d.next_view,
        ansichten: d
            .views
            .iter()
            .map(|v| AnsichtDto {
                id: v.id.0,
                art: name_of(&VIEW_KINDS, v.kind),
                massstab: [v.scale.num, v.scale.den],
                lage: match v.placement {
                    Placement::Free { x, y } => LageDto::Frei { x, y },
                    Placement::Aligned { distance } => LageDto::Ausgerichtet { abstand: distance },
                },
                verdeckt_zeigen: v.show_hidden,
                eltern: v.parent.map(|p| p.0),
                mittellinien: with_marks.then_some(v.centerlines),
                schnitt: v.section.map(|s| SchnittDto {
                    versatz: s.offset,
                    buchstabe: s.letter.to_string(),
                    schraffur: s.hatch.on,
                    schraffurabstand: s.hatch.spacing,
                }),
            })
            .collect(),
        masse: if with_marks {
            d.dimensions
                .iter()
                .map(dimension_to)
                .collect::<Result<Vec<_>>>()?
        } else {
            Vec::new()
        },
        // Bis Format 4 fehlt der Zähler, damit diese Dateien unverändert bleiben; ohne Maße und
        // Mittellinien geht er beim Speichern verloren (Kennungen beginnen dann wieder bei 1).
        naechstes_mass: if with_marks { d.next_dim } else { 0 },
        blattangaben: d.info.as_ref().map(sheet_info_to),
        stuecklistenseite: match d.kind {
            DrawingKind::PartsList { page } => Some(page),
            DrawingKind::Views => None,
        },
        positionen: d
            .balloons
            .iter()
            .map(|b| PositionDto {
                id: b.id.0,
                ansicht: b.view.0,
                koerper: [b.body.feature, u64::from(b.body.index)],
                anker: [b.anchor.0, b.anchor.1],
                versatz: [b.offset.0, b.offset.1],
            })
            .collect(),
        // Der Zähler bleibt auch ohne Kreise erhalten (gelöschte Kennungen werden nicht
        // wiederverwendet), aber nur in Dateien, die ohnehin Format 7 haben.
        naechste_position: if with_parts && (!d.balloons.is_empty() || d.next_balloon > 1) {
            d.next_balloon
        } else {
            0
        },
        mittelpunktmarken: d
            .center_marks
            .iter()
            .map(|m| {
                Ok(MittelpunktmarkeDto {
                    id: m.id.0,
                    ansicht: m.view.0,
                    bezug: georef_to(&m.geo)
                        .ok_or_else(|| ProjectError::Invalid(tr!("feature-dim-ref-invalid")))?,
                    ueberstand: m.over,
                })
            })
            .collect::<Result<Vec<_>>>()?,
        // Der Zähler geht mit der letzten Marke verloren: Ohne Marken bleibt die Datei wie bisher.
        naechste_mittelpunktmarke: if d.center_marks.is_empty() {
            0
        } else {
            d.next_center_mark
        },
        texte: d
            .texts
            .iter()
            .map(|t| BlatttextDto {
                id: t.id.0,
                ecke: [t.pos.x, t.pos.y],
                breite: t.width,
                text: t.text.clone(),
                hoehe: t.height,
                ausrichtung: name_of(&TEXT_ALIGNS, t.align),
            })
            .collect(),
        naechster_text: if d.texts.is_empty() { 0 } else { d.next_text },
        einheit: match d.unit {
            DisplayUnit::Millimeter => None,
            u => Some(u.id().to_string()),
        },
    })
}

fn drawing_from(origin: &str, d: &ZeichnungDto) -> Result<Drawing> {
    let ctx = |m: String| {
        ProjectError::corrupt(
            origin,
            tr!("proj-ctx-drawing", name = d.name.as_str(), msg = m),
        )
    };
    if d.ansichten.len() > MAX_VIEWS {
        return Err(ctx(tr!("proj-views-too-many")));
    }
    let paper = value_of(&PAPERS, &d.blatt.papier)
        .ok_or_else(|| ctx(tr!("proj-unknown-paper", value = d.blatt.papier.as_str())))?;
    let projection = value_of(&PROJECTIONS, &d.projektion).ok_or_else(|| {
        ctx(tr!(
            "proj-unknown-projection",
            value = d.projektion.as_str()
        ))
    })?;
    let what = tr!("proj-w-view-counter", name = d.name.as_str());
    let next_view = counter(
        origin,
        &what,
        d.naechste_ansicht,
        d.ansichten.iter().map(|v| v.id),
    )?;
    let mut views = Vec::with_capacity(d.ansichten.len());
    for v in &d.ansichten {
        let kind = value_of(&VIEW_KINDS, &v.art)
            .ok_or_else(|| ctx(tr!("proj-unknown-view-kind", value = v.art.as_str())))?;
        let [num, den] = v.massstab;
        if !(1..=1000).contains(&num) || !(1..=1000).contains(&den) {
            return Err(ctx(tr!(
                "proj-scale-range",
                num = num.to_string(),
                den = den.to_string()
            )));
        }
        let p = |label: Label, x: f64| pos(origin, &|| drawing_label(d.name.as_str(), label()), x);
        let placement = match v.lage {
            LageDto::Frei { x, y } => Placement::Free {
                x: p(|| tr!("proj-l-placement"), x)?,
                y: p(|| tr!("proj-l-placement"), y)?,
            },
            LageDto::Ausgerichtet { abstand } => Placement::Aligned {
                distance: p(|| tr!("proj-l-distance"), abstand)?,
            },
        };
        let section = v
            .schnitt
            .as_ref()
            .map(|s| -> Result<SectionSpec> {
                let what = drawing_label(d.name.as_str(), tr!("proj-l-section"));
                let mut chars = s.buchstabe.chars();
                let (Some(letter), None) = (chars.next(), chars.next()) else {
                    return Err(ctx(tr!("proj-section-letter")));
                };
                Ok(SectionSpec {
                    offset: pos(origin, &|| what.clone(), s.versatz)?,
                    letter,
                    hatch: HatchSpec {
                        on: s.schraffur,
                        spacing: pos(origin, &|| what.clone(), s.schraffurabstand)?,
                    },
                })
            })
            .transpose()?;
        views.push(ViewSpec {
            id: ViewId(v.id),
            kind,
            scale: Scale { num, den },
            placement,
            show_hidden: v.verdeckt_zeigen,
            parent: v.eltern.map(ViewId),
            centerlines: v.mittellinien.unwrap_or(false),
            section,
        });
    }
    let kinds: HashMap<ViewId, ViewKind> = views.iter().map(|v| (v.id, v.kind)).collect();
    let (dimensions, next_dim) = dimensions_from(origin, d, &kinds)?;
    if d.positionen.len() > MAX_BALLOONS {
        return Err(ctx(tr!(
            "proj-balloons-max",
            max = MAX_BALLOONS.to_string()
        )));
    }
    let next_balloon = counter(
        origin,
        &tr!("proj-w-balloon-counter", name = d.name.as_str()),
        d.naechste_position,
        d.positionen.iter().map(|b| b.id),
    )?;
    let mut balloons = Vec::with_capacity(d.positionen.len());
    for b in &d.positionen {
        balloons.push(Balloon {
            id: BalloonId(b.id),
            view: ViewId(b.ansicht),
            body: body_key_from(b.koerper).ok_or_else(|| ctx(tr!("proj-balloon-bad-body")))?,
            anchor: (b.anker[0], b.anker[1]),
            offset: (b.versatz[0], b.versatz[1]),
        });
    }
    let mark_label = tr!("proj-w-center-mark-counter", name = d.name.as_str());
    let next_center_mark = counter(
        origin,
        &mark_label,
        d.naechste_mittelpunktmarke,
        d.mittelpunktmarken.iter().map(|m| m.id),
    )?;
    let center_marks = d
        .mittelpunktmarken
        .iter()
        .map(|m| {
            Ok(CenterMark {
                id: CenterMarkId(m.id),
                view: ViewId(m.ansicht),
                geo: georef_from(origin, &mark_label, &m.bezug)?,
                over: m.ueberstand,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let next_text = counter(
        origin,
        &tr!("proj-w-text-counter", name = d.name.as_str()),
        d.naechster_text,
        d.texte.iter().map(|t| t.id),
    )?;
    let texts = d
        .texte
        .iter()
        .map(|t| {
            Ok(SheetText {
                id: SheetTextId(t.id),
                pos: DVec2::new(t.ecke[0], t.ecke[1]),
                width: t.breite,
                text: t.text.clone(),
                height: t.hoehe,
                align: value_of(&TEXT_ALIGNS, &t.ausrichtung)
                    .ok_or_else(|| ctx(tr!("feature-text-invalid")))?,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    // Fehlt die Einheit (Dateien bis Format 11, Zeichnungen in mm), gilt Millimeter.
    let unit = match d.einheit.as_deref() {
        None => DisplayUnit::Millimeter,
        Some(id) => {
            DisplayUnit::from_id(id).ok_or_else(|| ctx(tr!("proj-unknown-unit", value = id)))?
        }
    };
    let drawing = Drawing {
        id: DrawingId(d.id),
        name: d.name.clone(),
        sheet: Sheet {
            paper,
            landscape: d.blatt.quer,
        },
        projection,
        views,
        next_view,
        dimensions,
        next_dim,
        info: d
            .blattangaben
            .as_ref()
            .map(|b| sheet_info_from(origin, &d.name, b))
            .transpose()?,
        kind: match d.stuecklistenseite {
            Some(page) => DrawingKind::PartsList { page },
            None => DrawingKind::Views,
        },
        balloons,
        next_balloon,
        center_marks,
        next_center_mark,
        texts,
        next_text,
        unit,
    };
    // Stücklistenblätter und Nummernkreise prüft dieselbe Regel wie beim Anlegen im Dokument;
    // die Meldung nennt die Zeichnung.
    if drawing.balloons.is_empty()
        && !has_drawing_tools(&drawing)
        && drawing.kind == DrawingKind::Views
        && drawing.views.iter().all(|v| v.section.is_none())
    {
        return Ok(drawing);
    }
    validate_drawing(&drawing).map_err(ctx)?;
    Ok(drawing)
}

/// Liest die Zeichnungen und den Zeichnungszähler. Weitere Prüfungen (doppelte Kennungen und
/// Namen, Ausgangsansichten) macht `Document::from_snapshot`.
fn drawings_from(origin: &str, file: &VersionFile) -> Result<(Vec<Drawing>, u64)> {
    if file.format < 4 && (!file.zeichnungen.is_empty() || file.naechste_zeichnung != 0) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-drawings"),
                format = "4"
            ),
        ));
    }
    let has_marks = |z: &ZeichnungDto| {
        !z.masse.is_empty()
            || z.naechstes_mass != 0
            || z.ansichten.iter().any(|v| v.mittellinien.is_some())
    };
    if file.format < 5 && file.zeichnungen.iter().any(has_marks) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-dims"),
                format = "5"
            ),
        ));
    }
    if file.format < 6 && file.zeichnungen.iter().any(|z| z.blattangaben.is_some()) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-sheet"),
                format = "6"
            ),
        ));
    }
    if file.format < 8
        && file
            .zeichnungen
            .iter()
            .any(|z| z.ansichten.iter().any(|v| v.schnitt.is_some()))
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-sections"),
                format = "8"
            ),
        ));
    }
    check_len(origin, &|| tr!("proj-l-drawings"), file.zeichnungen.len())?;
    if file.zeichnungen.len() > MAX_DRAWINGS {
        return Err(ProjectError::corrupt(origin, tr!("proj-drawings-too-many")));
    }
    let next = counter(
        origin,
        &tr!("proj-w-drawing-counter"),
        file.naechste_zeichnung,
        file.zeichnungen.iter().map(|z| z.id),
    )?;
    let drawings = file
        .zeichnungen
        .iter()
        .map(|z| drawing_from(origin, z))
        .collect::<Result<Vec<_>>>()?;
    Ok((drawings, next))
}

// ---- Öffentliche Funktionen -------------------------------------------------------------

/// Megabyte für die Meldung, mit dem Dezimaltrenner der aktuellen Sprache.
fn mb_text(bytes: usize) -> String {
    planora_i18n::localize_decimal(&step_text_megabytes(bytes).replace(',', "."))
}

/// JSON-Text einer Versionsdatei. Enthält der Snapshot eine nicht endliche Zahl, ist das ein
/// Fehler (das Dokument wird dann nicht geschrieben).
pub fn encode_version(s: &Snapshot) -> Result<String> {
    // Skizzengruppen müssen stimmig sein: Eine Zuordnung zu einer unbekannten Gruppe fiele beim
    // Schreiben still weg, eine zu einer fehlenden Skizze ließe sich nicht mehr laden.
    s.sketch_groups
        .check(&|f| {
            s.features
                .iter()
                .any(|x| x.id == f && matches!(x.kind, FeatureKind::Sketch(_)))
        })
        .map_err(|e| ProjectError::Invalid(tr!("proj-invalid-values", msg = e.to_string())))?;
    let profiles = profile_fields(s);
    let format = format_with(s, &profiles);
    let (step_formen, forms) = step_forms_to(s);
    // Mehr STEP-Text, als sich lesen ließe: eigene Meldung statt „ungültige Werte“. Der Import
    // lässt das nicht zu; die Prüfung hier schützt vor jedem anderen Weg dorthin.
    let total = step_formen
        .iter()
        .fold(0usize, |sum, f| sum.saturating_add(f.text.len()));
    let limit = step_text_sum_limit();
    if total > limit {
        return Err(ProjectError::Invalid(tr!(
            "proj-step-too-large-to-save",
            size = mb_text(total),
            max = mb_text(limit)
        )));
    }
    let bilder = images_to(s)?;
    let file = VersionFile {
        format,
        marker: s.marker,
        naechste_id: s.next_id,
        features: s
            .features
            .iter()
            .zip(profiles)
            .map(|(f, profile)| {
                Ok(FeatureDto {
                    id: f.id.0,
                    name: f.name.clone(),
                    unterdrueckt: f.suppressed,
                    art: kind_to(&f.kind, &forms, profile)?,
                    formeln: f
                        .formulas
                        .iter()
                        .map(|(k, t)| (k.file_key().to_string(), t.clone()))
                        .collect(),
                    koerperkennungen: f
                        .body_keys
                        .iter()
                        .map(|(r, k)| KoerperKennungDto {
                            bezug: body_to(r),
                            feature: k.feature,
                            index: k.index,
                        })
                        .collect(),
                })
            })
            .collect::<Result<_>>()?,
        netze: s
            .meshes
            .iter()
            .map(|(id, m)| MeshDto {
                id: id.0,
                daten: base64::encode(&m.to_bytes()),
            })
            .collect(),
        zeichnungen: s
            .drawings
            .iter()
            .map(|d| drawing_to(d, format >= 5, format >= 7))
            .collect::<Result<Vec<_>>>()?,
        // Ohne Zeichnungen fehlt der Zähler, damit alte Dateien unverändert bleiben (F7).
        naechste_zeichnung: if s.drawings.is_empty() {
            0
        } else {
            s.next_drawing
        },
        projektangaben: s.project_info.as_ref().map(project_to),
        skizzengruppen: sketch_groups_to(&s.sketch_groups),
        naechste_gruppe: s.sketch_groups.next,
        skizzenanzeige: sketch_display_to(&s.sketch_display),
        plugin_abschnitte: plugin_sections_to(s),
        materialien: materials_to(&s.materials),
        erscheinungsbilder: appearances_to(&s.appearances),
        zeitleistengruppen: timeline_groups_to(&s.timeline_groups),
        auswahlsaetze: selection_sets_to(&s.selection_sets),
        benannte_ansichten: views_to(&s.views),
        // Der Zähler steht nur mit Sätzen in der Datei (ohne bleibt sie Byte für Byte).
        naechster_auswahlsatz: if s.selection_sets.is_empty() {
            0
        } else {
            s.selection_sets.next_id
        },
        stueckliste: overrides_to(&s.parts_overrides),
        parameter: s.parameters.iter().map(parameter_to).collect(),
        // Der Zähler steht nur mit Parametern in der Datei (ohne fehlt er, alte Dateien bleiben
        // Byte für Byte); ohne Parameter beginnen Kennungen nach dem Laden wieder bei 1.
        naechster_parameter: if s.parameters.is_empty() {
            0
        } else {
            s.next_param
        },
        rueckrollstellen: Vec::new(),
        sichtbarkeit: visibility_to(&s.visibility),
        bilder,
        step_formen,
    };
    let text = serde_json::to_string_pretty(&file)
        .map_err(|e| ProjectError::Invalid(tr!("proj-write-failed", msg = e.to_string())))?;
    // Nur schreiben, was sich wieder lesen lässt (nicht endliche Zahlen schreibt serde_json
    // als `null`; das fällt beim Lesen auf).
    decode_version(&text, &tr!("proj-origin-output"))
        .map_err(|e| ProjectError::Invalid(tr!("proj-invalid-values", msg = e.to_string())))?;
    Ok(text)
}

/// Steht in der Datei eine Konstruktionsebene mit Inhalt aus Format 38 (Gegenstück zu
/// [`needs_format_38`])?
fn has_plane_38_data(file: &VersionFile) -> bool {
    let key_38 = |k: &String| {
        matches!(
            FieldKey::from_file_key(k),
            Some(FieldKey::Versatz | FieldKey::Anteil)
        )
    };
    file.features.iter().any(|f| f.formeln.keys().any(key_38))
        || file.features.iter().any(|f| match &f.art {
            KindDto::Konstruktionsebene(p) => {
                p.versatz != 0.0
                    || p.groesse != EbenenGroesseDto::Standard
                    || matches!(
                        &p.art,
                        PlaneFeatureDto::Versatz { bis: Some(_), .. }
                            | PlaneFeatureDto::Lotrecht { .. }
                            | PlaneFeatureDto::ZweiKanten { .. }
                            | PlaneFeatureDto::EntlangPfad { .. }
                    )
            }
            _ => false,
        })
}

/// Schritt „Gewinde“ oder Bohrung mit eigenem Gewinde (Gegenstück zu [`needs_format_49`])?
fn has_format_49_data(k: &KindDto) -> bool {
    match k {
        KindDto::Gewinde(_) => true,
        KindDto::Bohrung(h) => matches!(
            h.gewindetyp,
            BohrGewindeDto::Gewinde {
                norm: GewindeNormDto::Eigene,
                ..
            } | BohrGewindeDto::Verjuengt {
                norm: GewindeNormDto::Eigene,
                ..
            }
        ),
        _ => false,
    }
}

/// Steht in der Datei eine Achse als neue Quelle (Gegenstück zu [`needs_format_42`])?
fn has_axis_42_data(file: &VersionFile) -> bool {
    let source = |q: &KurvenquelleDto| {
        matches!(
            q,
            KurvenquelleDto::Konstruktionsachse { .. }
                | KurvenquelleDto::Achse { .. }
                | KurvenquelleDto::BksAchse { .. }
        )
    };
    let copy = |c: &EdgeCopyDto| {
        matches!(c.einbezug, Some(EinbezugDto::Konstruktionsachse { .. }))
            || c.auf_flaeche
                .as_ref()
                .is_some_and(|p| p.quellen.iter().any(source))
            || c.schnittkurve
                .as_ref()
                .is_some_and(|p| p.kurven.iter().any(source))
            || c.drehprofil.as_ref().is_some_and(|p| {
                matches!(&p.auswahl, DrehauswahlDto::Elemente { elemente }
                    if elemente.iter().any(source))
            })
    };
    file.features.iter().any(|f| match &f.art {
        KindDto::Skizze(s) => s.kopien.iter().any(copy),
        _ => false,
    })
}

/// Steht in der Datei ein Benutzerkoordinatensystem, ein Bezug auf eines seiner Kinder oder ein
/// eingeblendetes Kind (Gegenstück zu [`needs_format_41`])?
fn has_ucs_41_data(file: &VersionFile) -> bool {
    let base = |b: &PlaneDto| matches!(b, PlaneDto::BksEbene { .. });
    let axis = |a: &AchseDto| matches!(a, AchseDto::BksAchse { .. });
    let point = |p: &PunktDto| matches!(p, PunktDto::BksUrsprung { .. });
    let path = |p: &PfadDto| matches!(p, PfadDto::Achse { achse } if axis(achse));
    let path_extent =
        |e: &AusdehnungDto| matches!(e, AusdehnungDto::BisObjekt { punkt } if point(punkt));
    let target = |t: &ExtrZielDto| matches!(t, ExtrZielDto::Basis { basis } if base(basis));
    let extent = |g: &GrenzeDto| matches!(g, GrenzeDto::Objekt { ziel, .. } if target(ziel));
    let direction = |d: &RichtungDto| match d {
        RichtungDto::Ebene(b) => base(b),
        RichtungDto::BksAchse { .. } => true,
        _ => false,
    };
    let source = |q: &KurvenquelleDto| matches!(q, KurvenquelleDto::BksUrsprung { .. });
    let copy = |c: &EdgeCopyDto| {
        c.einbezug.as_ref().is_some_and(|r| match r {
            EinbezugDto::BksAchse { .. } | EinbezugDto::BksUrsprung { .. } => true,
            EinbezugDto::Ebene { ebene } => base(ebene),
            _ => false,
        }) || c.auf_flaeche.as_ref().is_some_and(|p| {
            p.quellen.iter().any(source)
                || p.flaechen
                    .iter()
                    .any(|f| matches!(f, FlaechenzielDto::Ebene { ebene } if base(ebene)))
        }) || c.schnittkurve.as_ref().is_some_and(|p| {
            p.kurven.iter().any(source)
                || p.ziele
                    .iter()
                    .any(|t| matches!(t, SchnittzielDto::Ebene { ebene } if base(ebene)))
        }) || c.drehprofil.as_ref().is_some_and(|p| {
            matches!(&p.achse, DrehachseDto::Bezug { achse } if axis(achse))
                || matches!(&p.auswahl, DrehauswahlDto::Elemente { elemente }
                    if elemente.iter().any(source))
        })
    };
    let kind = |k: &KindDto| match k {
        KindDto::Benutzerkoordinatensystem(_) => true,
        KindDto::Leinwand(l) => base(&l.lage),
        KindDto::Skizze(s) => base(&s.lage) || s.kopien.iter().any(copy),
        KindDto::Extrusion { optionen, .. } => optionen.as_ref().is_some_and(|o| {
            matches!(&o.start, StartDto::Objekt { basis } if base(basis))
                || extent(&o.grenze)
                || matches!(&o.richtung, ExtrRichtungDto::ZweiSeiten { grenze, .. }
                    if extent(grenze))
        }),
        KindDto::Rotation { optionen, .. } => optionen.as_ref().is_some_and(|o| {
            o.achse.as_ref().is_some_and(axis)
                || matches!(&o.grenze, RotGrenzeDto::Objekt { ziel } if target(ziel))
                || matches!(&o.richtung, RotRichtungDto::ZweiSeiten {
                    grenze: RotGrenze2Dto::Objekt { ziel }, ..
                } if target(ziel))
        }),
        KindDto::Konstruktionsebene(p) => match &p.art {
            PlaneFeatureDto::Versatz { basis, bis, .. } => {
                base(basis) || bis.as_ref().is_some_and(point)
            }
            PlaneFeatureDto::Winkel { achse, .. } => axis(achse),
            PlaneFeatureDto::Mitte { a, b } => base(a) || base(b),
            PlaneFeatureDto::DreiPunkte { punkte } => punkte.iter().any(point),
            PlaneFeatureDto::Tangential { basis, .. } => base(basis),
            PlaneFeatureDto::Lotrecht { basis, bezug, .. } => {
                matches!(basis, LotBasisDto::Eben { ebene } if base(ebene))
                    || bezug.as_ref().is_some_and(point)
            }
            PlaneFeatureDto::ZweiKanten { a, b } => axis(a) || axis(b),
            PlaneFeatureDto::EntlangPfad {
                pfad, ausdehnung, ..
            } => path(pfad) || path_extent(ausdehnung),
        },
        KindDto::Konstruktionsachse(a) => match a.as_ref() {
            AxisFeatureDto::ZweiEbenen { a, b } => base(a) || base(b),
            AxisFeatureDto::ZweiPunkte { punkte } => punkte.iter().any(point),
            AxisFeatureDto::SenkrechtZurFlaeche { ebene, punkt } => base(ebene) || point(punkt),
            AxisFeatureDto::Rotationsflaeche { .. }
            | AxisFeatureDto::SenkrechtAnPunkt { .. }
            | AxisFeatureDto::Kante { .. } => false,
        },
        KindDto::Konstruktionspunkt(p) => match p.as_ref() {
            PunktFeatureDto::AnScheitelpunkt { punkt } => point(punkt),
            PunktFeatureDto::DurchZweiKanten { a, b } => axis(a) || axis(b),
            PunktFeatureDto::DurchDreiEbenen { ebenen } => ebenen.iter().any(base),
            PunktFeatureDto::Mittelpunkt { .. } => false,
            PunktFeatureDto::KanteUndEbene { kante, ebene } => axis(kante) || base(ebene),
            PunktFeatureDto::EntlangPfad {
                pfad, ausdehnung, ..
            } => path(pfad) || path_extent(ausdehnung),
        },
        _ => false,
    };
    file.sichtbarkeit
        .as_ref()
        .is_some_and(|v| !v.bks_teile.is_empty())
        || file.features.iter().any(|f| kind(&f.art))
        || file.materialien.as_ref().is_some_and(|m| {
            m.querschnitte.iter().any(|q| base(&q.ebene))
                || m.entformungen.iter().any(|d| direction(&d.richtung))
                || m.zugaenglichkeiten.iter().any(|d| direction(&d.richtung))
        })
}

/// Steht in der Datei ein Konstruktionspunkt oder ein Bezug darauf in einer Ebene oder Achse
/// (Gegenstück zu [`needs_format_39`])? Eingezogene Punkte zählen nicht: Den Verweis gibt es als
/// Platzhalter seit Format 20.
fn has_point_39_data(file: &VersionFile) -> bool {
    let point = |p: &PunktDto| matches!(p, PunktDto::Konstruktionspunkt { .. });
    file.features.iter().any(|f| match &f.art {
        KindDto::Konstruktionspunkt(_) => true,
        KindDto::Konstruktionsebene(p) => match &p.art {
            PlaneFeatureDto::Versatz { bis, .. } => bis.as_ref().is_some_and(point),
            PlaneFeatureDto::DreiPunkte { punkte } => punkte.iter().any(point),
            PlaneFeatureDto::Lotrecht { bezug, .. } => bezug.as_ref().is_some_and(point),
            PlaneFeatureDto::EntlangPfad { ausdehnung, .. } => {
                matches!(ausdehnung, AusdehnungDto::BisObjekt { punkt } if point(punkt))
            }
            PlaneFeatureDto::Winkel { .. }
            | PlaneFeatureDto::Mitte { .. }
            | PlaneFeatureDto::Tangential { .. }
            | PlaneFeatureDto::ZweiKanten { .. } => false,
        },
        KindDto::Konstruktionsachse(a) => match a.as_ref() {
            AxisFeatureDto::ZweiPunkte { punkte } => punkte.iter().any(point),
            AxisFeatureDto::SenkrechtZurFlaeche { punkt, .. } => point(punkt),
            AxisFeatureDto::Rotationsflaeche { .. }
            | AxisFeatureDto::SenkrechtAnPunkt { .. }
            | AxisFeatureDto::ZweiEbenen { .. }
            | AxisFeatureDto::Kante { .. } => false,
        },
        _ => false,
    })
}

/// Steht in der Datei eine Konstruktionsachse oder ein Bezug darauf (Format 36)?
fn has_axis_data(file: &VersionFile) -> bool {
    let axis = |a: &AchseDto| matches!(a, AchseDto::Konstruktionsachse { .. });
    let direction = |d: &RichtungDto| matches!(d, RichtungDto::Konstruktionsachse(_));
    let in_kind = |k: &KindDto| match k {
        KindDto::Konstruktionsachse(_) => true,
        KindDto::Konstruktionsebene(p) => {
            matches!(&p.art, PlaneFeatureDto::Winkel { achse, .. } if axis(achse))
        }
        KindDto::Rotation { optionen, .. } => optionen
            .as_ref()
            .is_some_and(|o| o.achse.as_ref().is_some_and(axis)),
        KindDto::Skizze(s) => s.kopien.iter().any(|c| {
            c.drehprofil
                .as_ref()
                .is_some_and(|d| matches!(&d.achse, DrehachseDto::Bezug { achse } if axis(achse)))
        }),
        _ => false,
    };
    file.features.iter().any(|f| in_kind(&f.art))
        || file.materialien.as_ref().is_some_and(|m| {
            m.entformungen.iter().any(|d| direction(&d.richtung))
                || m.zugaenglichkeiten.iter().any(|d| direction(&d.richtung))
        })
}

/// Inhalt aus Format 16 in einer Feature-Art der Datei (Gegenstück zu [`needs_format_16`]).
fn has_format_16_data(k: &KindDto) -> bool {
    match k {
        KindDto::Konstruktionsebene(_) => true,
        KindDto::Skizze(s) => {
            matches!(s.lage, PlaneDto::Ebene { .. })
                || s.kopien
                    .iter()
                    .any(|c| c.schnitt.is_some() || c.silhouette.is_some())
        }
        _ => false,
    }
}

/// Inhalt aus Format 17 in einer Feature-Art der Datei (Gegenstück zu [`needs_format_17`]).
fn has_format_17_data(k: &KindDto) -> bool {
    matches!(k, KindDto::Skizze(s) if s
    .skizze
    .kurven
    .iter()
    .any(|c| match &c.art {
        CurveKindDto::KontrollSpline { .. }
        | CurveKindDto::Kegelschnitt { .. }
        | CurveKindDto::FesterSpline { .. } => true,
        CurveKindDto::Spline { griffe, .. } => !griffe.is_empty(),
        _ => false,
    }) || s
        .skizze
        .abhaengigkeiten
        .iter()
        .any(|c| matches!(c.art, ConstraintKindDto::KruemmungsGriff { .. })))
}

/// Inhalt aus Format 18 in einer Feature-Art der Datei (Gegenstück zu [`needs_format_18`]).
fn has_format_18_data(k: &KindDto) -> bool {
    matches!(k, KindDto::Skizze(s) if !s.skizze.texte.is_empty())
}

/// Kontrollpunktrahmen an einer Skizzenkurve der Datei (Gegenstück zu [`needs_format_19`]).
fn has_control_frame(k: &KindDto) -> bool {
    matches!(k, KindDto::Skizze(s) if s.skizze.kurven.iter().any(|c| c.rahmen))
}

/// Inhalt aus Format 21 in einer Feature-Art der Datei (Gegenstück zu [`needs_format_21`]):
/// Kamm, Gegenwinkel, Tangente am Ende oder Glatt an einem Ellipsenbogen.
fn has_format_21_data(k: &KindDto) -> bool {
    let KindDto::Skizze(s) = k else {
        return false;
    };
    let s = &s.skizze;
    let elliptic = |i: usize| {
        s.kurven
            .get(i)
            .is_some_and(|c| matches!(c.art, CurveKindDto::Ellipsenbogen { .. }))
    };
    s.kurven.iter().any(|c| c.kamm.is_some())
        || s.abhaengigkeiten.iter().any(|c| {
            c.gegenwinkel
                || match &c.art {
                    ConstraintKindDto::TangenteEnde { .. } => true,
                    ConstraintKindDto::Glatt { a, b, .. } => elliptic(*a) || elliptic(*b),
                    _ => false,
                }
        })
}

/// Inhalt aus Format 22 in einer Feature-Art der Datei (Gegenstück zu [`needs_format_22`]):
/// Höhenformel, Drehprofil oder Isokurve. Die Skizzengruppen prüft [`decode_version`] an der
/// Datei.
fn has_format_22_data(k: &KindDto) -> bool {
    let KindDto::Skizze(s) = k else {
        return false;
    };
    !s.hoehenformeln.is_empty()
        || s.kopien
            .iter()
            .any(|c| c.drehprofil.is_some() || c.isokurve.is_some())
}

/// 3D-Geometrie in einer Skizze der Datei (Gegenstück zu [`needs_format_20`]).
fn has_format_20_data(k: &KindDto) -> bool {
    let KindDto::Skizze(s) = k else {
        return false;
    };
    let copies_20 = s.kopien.iter().any(|c| {
        c.punkt.is_some()
            || c.stueck != 0
            || c.stuecke > 1
            || c.einbezug.is_some()
            || c.skizzenkurve.is_some()
            || c.auf_flaeche.is_some()
            || c.schnittkurve.is_some()
    });
    let s = &s.skizze;
    copies_20
        || s.drei_d
        || s.punkte.iter().any(|p| p.z.is_some())
        || s.texte.iter().any(|t| t.normale.is_some())
        || s.kurven.iter().any(|c| {
            c.normale.is_some()
                || match &c.art {
                    CurveKindDto::Ellipse { az, .. } | CurveKindDto::Ellipsenbogen { az, .. } => {
                        az.is_some()
                    }
                    CurveKindDto::FesterSpline { hoehen, .. } => !hoehen.is_empty(),
                    _ => false,
                }
        })
        || s.abhaengigkeiten.iter().any(|c| {
            matches!(
                c.art,
                ConstraintKindDto::EntlangZ { .. }
                    | ConstraintKindDto::Fest3 { .. }
                    | ConstraintKindDto::InEbene { .. }
                    | ConstraintKindDto::Ellipsenachsen3 { .. }
            )
        })
}

/// Liest eine Versionsdatei. `origin` ist der Dateiname für Meldungen.
pub fn decode_version(text: &str, origin: &str) -> Result<Snapshot> {
    // Erst nur das Format lesen, damit eine neuere Datei auch bei geänderter Struktur die
    // richtige Meldung bekommt.
    #[derive(serde::Deserialize)]
    struct Head {
        format: u32,
    }
    // Ein vorangestelltes UTF-8-Byte-Order-Mark ist harmlos und wird uebergangen.
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let head: Head =
        serde_json::from_str(text).map_err(|e| ProjectError::corrupt(origin, e.to_string()))?;
    if head.format == 0 {
        return Err(ProjectError::corrupt(origin, tr!("proj-format-zero")));
    }
    if is_too_new(head.format) {
        return Err(ProjectError::TooNew {
            path: origin.into(),
            found: head.format,
        });
    }
    let mut file: VersionFile =
        serde_json::from_str(text).map_err(|e| ProjectError::corrupt(origin, e.to_string()))?;
    if file.format < 2
        && file
            .features
            .iter()
            .any(|f| matches!(f.art, KindDto::Verrunden { .. }))
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-blends"),
                format = "2"
            ),
        ));
    }
    let has_mesh_body = file
        .features
        .iter()
        .any(|f| matches!(f.art, KindDto::NetzKoerper { .. }));
    if file.format < 3 && (has_mesh_body || !file.netze.is_empty()) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-mesh"),
                format = "3"
            ),
        ));
    }
    if file.format < 6 && file.projektangaben.is_some() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-sheet"),
                format = "6"
            ),
        ));
    }
    let has_parts = |z: &ZeichnungDto| {
        z.stuecklistenseite.is_some()
            || !z.positionen.is_empty()
            || z.naechste_position != 0
            || z.blattangaben.as_ref().is_some_and(|b| b.stueckliste)
    };
    if file.format < 7 && (!file.stueckliste.is_empty() || file.zeichnungen.iter().any(has_parts)) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-parts"),
                format = "7"
            ),
        ));
    }
    if file.format < 9 && has_format_9_data(&file) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-params"),
                format = "9"
            ),
        ));
    }
    let has_step_body = file
        .features
        .iter()
        .any(|f| matches!(f.art, KindDto::StepKoerper { .. }));
    if file.format < 10 && (has_step_body || !file.step_formen.is_empty()) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-step"),
                format = "10"
            ),
        ));
    }
    let has_profile_refs = file.features.iter().any(|f| {
        matches!(
            f.art,
            KindDto::Extrusion {
                profile: Some(_),
                ..
            } | KindDto::Rotation {
                profile: Some(_),
                ..
            }
        )
    });
    if file.format < 13 && has_profile_refs {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-profile-refs"),
                format = "13"
            ),
        ));
    }
    if file.format < 16 && file.features.iter().any(|f| has_format_16_data(&f.art)) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-planes"),
                format = "16"
            ),
        ));
    }
    if file.format < 16 && file.sichtbarkeit.is_some() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-visibility"),
                format = "16"
            ),
        ));
    }
    if file.format < 17 && file.features.iter().any(|f| has_format_17_data(&f.art)) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-control-spline"),
                format = "17"
            ),
        ));
    }
    if file.format < 18 && file.features.iter().any(|f| has_format_18_data(&f.art)) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-text"),
                format = "18"
            ),
        ));
    }
    let has_canvas = file
        .features
        .iter()
        .any(|f| matches!(f.art, KindDto::Leinwand(_)));
    let canvas_folder = file
        .sichtbarkeit
        .as_ref()
        .is_some_and(|v| v.ordner.contains(&OrdnerDto::Leinwaende));
    if file.format < 19 && (has_canvas || !file.bilder.is_empty() || canvas_folder) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-canvas"),
                format = "19"
            ),
        ));
    }
    if file.format < 19 && file.features.iter().any(|f| has_control_frame(&f.art)) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-control-frame"),
                format = "19"
            ),
        ));
    }
    if file.format < 20 && file.features.iter().any(|f| has_format_20_data(&f.art)) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-3d-sketch"),
                format = "20"
            ),
        ));
    }
    if file.format < 21 && file.features.iter().any(|f| has_format_21_data(&f.art)) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-sketch-check"),
                format = "21"
            ),
        ));
    }
    if file.format < 22
        && (!file.skizzengruppen.is_empty()
            || file.naechste_gruppe != 0
            || file.features.iter().any(|f| has_format_22_data(&f.art)))
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-sketch-transfer"),
                format = "22"
            ),
        ));
    }
    if file.format < 23 && !file.skizzenanzeige.is_empty() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-sketch-display"),
                format = "23"
            ),
        ));
    }
    if file.format < 24 && !file.plugin_abschnitte.is_empty() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-plugin-sections"),
                format = "24"
            ),
        ));
    }
    if file.format < 25 && file.materialien.is_some() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-materials"),
                format = "25"
            ),
        ));
    }
    if file.format < 26
        && file
            .features
            .iter()
            .any(|f| matches!(f.art, KindDto::PluginKoerper(_)))
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-plugin-bodies"),
                format = "26"
            ),
        ));
    }
    if file.format < 27 && file.erscheinungsbilder.is_some() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-appearances"),
                format = "27"
            ),
        ));
    }
    // Ein Gewinde an einer Fläche oder ein eigenes Gewinde in einer Datei vor Format 49 ebenso.
    if file.format < 49 && file.features.iter().any(|f| has_format_49_data(&f.art)) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-threads"),
                format = "49"
            ),
        ));
    }
    if file.format < 46
        && file
            .features
            .iter()
            .any(|f| matches!(f.art, KindDto::Bohrung(_)))
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-holes"),
                format = "46"
            ),
        ));
    }
    if file.format < 43
        && file
            .sichtbarkeit
            .as_ref()
            .is_some_and(|v| v.gesperrt.is_some() || v.isolierung.is_some())
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-visibility-layers"),
                format = "43"
            ),
        ));
    }
    if file.format < 40 && file.benannte_ansichten.is_some() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-named-views"),
                format = "40"
            ),
        ));
    }
    if file.format < 37 && !file.auswahlsaetze.is_empty() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-selection-sets"),
                format = "37"
            ),
        ));
    }
    if file.format < 28 && !file.zeitleistengruppen.is_empty() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-timeline-groups"),
                format = "28"
            ),
        ));
    }
    if file.format < 29
        && file
            .materialien
            .as_ref()
            .is_some_and(|m| !m.querschnitte.is_empty())
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-section-analyses"),
                format = "29"
            ),
        ));
    }
    if file.format < 30
        && file
            .materialien
            .as_ref()
            .is_some_and(|m| !m.zebras.is_empty())
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-material-zebras"),
                format = "30"
            ),
        ));
    }
    // Ein Verjüngungswinkel (oder seine Formel) in einer Datei vor Format 33 ist kein gültiger
    // Stand: Ältere Dateien kennen das Feld nicht.
    if file.format < 33
        && file.features.iter().any(|f| {
            f.formeln.contains_key("verjuengung")
                || matches!(&f.art, KindDto::Extrusion { verjuengung, .. } if *verjuengung != 0.0)
        })
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-extrude-taper"),
                format = "33"
            ),
        ));
    }
    // Extrusionsoptionen, Flächen oder Kurven als Profil und ihre Formelfelder in einer Datei vor
    // Format 35 ebenso.
    if file.format < 35
        && file.features.iter().any(|f| {
            !f.koerperkennungen.is_empty()
                || f.formeln
                    .keys()
                    .any(|k| FieldKey::from_file_key(k).is_some_and(is_format_35_key))
                || match &f.art {
                    KindDto::Extrusion {
                        flaechen,
                        kurven,
                        optionen,
                        ..
                    } => flaechen.is_some() || kurven.is_some() || optionen.is_some(),
                    KindDto::Rotation {
                        flaechen, kurven, ..
                    } => flaechen.is_some() || kurven.is_some(),
                    _ => false,
                }
        })
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-extrude-options"),
                format = "35"
            ),
        ));
    }
    // Kombinieren und die Teilen-Schritte in einer Datei vor Format 48 ebenso.
    if file.format < 48
        && file.features.iter().any(|f| {
            matches!(
                f.art,
                KindDto::Kombinieren { .. }
                    | KindDto::KoerperTeilen { .. }
                    | KindDto::FlaecheTeilen { .. }
                    | KindDto::SilhouetteTeilen { .. }
            )
        })
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-split-steps"),
                format = "48"
            ),
        ));
    }
    // Eine versetzte oder ersetzte Fläche in einer Datei vor Format 45 ebenso.
    if file.format < 45
        && file.features.iter().any(|f| {
            matches!(
                f.art,
                KindDto::FlaecheVersetzen { .. } | KindDto::FlaecheErsetzen { .. }
            )
        })
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-face-edit"),
                format = "45"
            ),
        ));
    }
    // Eine Schale in einer Datei vor Format 44 ebenso.
    if file.format < 44
        && file
            .features
            .iter()
            .any(|f| matches!(f.art, KindDto::Schale { .. }))
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-shell"),
                format = "44"
            ),
        ));
    }
    // Achsen als neue Quelle in einer Datei vor Format 42 ebenso.
    if file.format < 42 && has_axis_42_data(&file) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-axis-source"),
                format = "42"
            ),
        ));
    }
    // Benutzerkoordinatensysteme, Bezüge auf ihre Kinder und deren Augen in einer Datei vor
    // Format 41 ebenso.
    if file.format < 41 && has_ucs_41_data(&file) {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-since-format", what = tr!("proj-l-ucs"), format = "41"),
        ));
    }
    // Konstruktionspunkte und Bezüge darauf (Ebene, Achse) in einer Datei vor Format 39 ebenso.
    if file.format < 39 && has_point_39_data(&file) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-construction-points"),
                format = "39"
            ),
        ));
    }
    // Versatz, Größe, „Bis Objekt“ und die neuen Arten einer Konstruktionsebene in einer Datei
    // vor Format 38 ebenso.
    if file.format < 38 && has_plane_38_data(&file) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-plane-options"),
                format = "38"
            ),
        ));
    }
    // Konstruktionsachsen und Bezüge darauf (Ebene unter Winkel, Drehoptionen, Drehprofil,
    // Zugrichtung einer Analyse) in einer Datei vor Format 36 ebenso.
    if file.format < 36 && has_axis_data(&file) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-axes"),
                format = "36"
            ),
        ));
    }
    // Drehoptionen in einer Datei vor Format 35 ebenso.
    if file.format < 35
        && file.features.iter().any(|f| {
            matches!(
                &f.art,
                KindDto::Rotation {
                    optionen: Some(_),
                    ..
                }
            )
        })
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-revolve-options"),
                format = "35"
            ),
        ));
    }
    // Ein Verbund-Körper in einer Datei vor Format 33 ebenso.
    if file.format < 33
        && file.features.iter().any(|f| {
            matches!(&f.art, KindDto::PluginKoerper(p)
                if matches!(p.anleitung, AnleitungDto::Verbund { .. }))
        })
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-plugin-compound"),
                format = "33"
            ),
        ));
    }
    if file.format < 31
        && let Some(what) = file.materialien.as_ref().and_then(|m| {
            if !m.kruemmungen.is_empty() {
                Some(tr!("proj-l-material-curvatures"))
            } else if !m.minimalradien.is_empty() {
                Some(tr!("proj-l-material-min-radii"))
            } else {
                None
            }
        })
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-since-format", what = what, format = "31"),
        ));
    }
    if file.format < 32
        && let Some(what) = file.materialien.as_ref().and_then(|m| {
            if !m.entformungen.is_empty() {
                Some(tr!("proj-l-material-drafts"))
            } else if !m.zugaenglichkeiten.is_empty() {
                Some(tr!("proj-l-material-accesses"))
            } else {
                None
            }
        })
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-since-format", what = what, format = "32"),
        ));
    }
    if file.format < 34
        && let Some(what) = file.materialien.as_ref().and_then(|m| {
            if !m.isokurven.is_empty() {
                Some(tr!("proj-l-material-isocurves"))
            } else if !m.kruemmungskaemme.is_empty() {
                Some(tr!("proj-l-material-combs"))
            } else {
                None
            }
        })
    {
        return Err(ProjectError::corrupt(
            origin,
            tr!("proj-since-format", what = what, format = "34"),
        ));
    }
    let timeline_groups = timeline_groups_from(origin, &file)?;
    let selection_sets = selection_sets_from(origin, &file)?;
    let views = views_from(origin, &file)?;
    let materials = materials_from(origin, &file)?;
    let appearances = appearances_from(origin, &file)?;
    let plugin_sections = plugin_sections_from(origin, &file)?;
    let visibility = visibility_from(file.sichtbarkeit.as_ref());
    let sketch_display = sketch_display_from(origin, &file)?;
    let sketch_groups = sketch_groups_from(origin, &file)?;
    let dropped_rollbacks = count_rollbacks(origin, &file)?;
    let (parameters, next_param) = parameters_from(origin, &file)?;
    let parts_overrides = overrides_from(origin, &file.stueckliste)?;
    let (drawings, next_drawing) = drawings_from(origin, &file)?;
    let project_info = file
        .projektangaben
        .as_ref()
        .map(|p| project_from(origin, p))
        .transpose()?;
    check_len(origin, &|| tr!("proj-l-meshes"), file.netze.len())?;
    let meshes = meshes_from(origin, &file.netze)?;
    for f in &file.features {
        if let Some(netz) = mesh_of(&f.art)
            && !meshes.contains_key(&MeshId(netz))
        {
            return Err(ProjectError::corrupt(
                origin,
                tr!(
                    "proj-ctx-feature",
                    name = f.name.as_str(),
                    msg = tr!("proj-mesh-missing", id = netz.to_string())
                ),
            ));
        }
    }
    let step_shapes = step_forms_from(origin, std::mem::take(&mut file.step_formen))?;
    for f in &file.features {
        if let Some(form) = step_form_of(&f.art)
            && !step_shapes.contains_key(&StepShapeId(form))
        {
            return Err(ProjectError::corrupt(
                origin,
                tr!(
                    "proj-ctx-feature",
                    name = f.name.as_str(),
                    msg = tr!("proj-step-form-missing", id = form.to_string())
                ),
            ));
        }
    }
    check_len(origin, &|| tr!("proj-l-images"), file.bilder.len())?;
    let images = images_from(origin, &std::mem::take(&mut file.bilder))?;
    for f in &file.features {
        if let KindDto::Leinwand(c) = &f.art
            && !images.contains_key(&ImageId(c.bild))
        {
            return Err(ProjectError::corrupt(
                origin,
                tr!(
                    "proj-ctx-feature",
                    name = f.name.as_str(),
                    msg = tr!("proj-image-missing", id = c.bild.to_string())
                ),
            ));
        }
    }
    check_len(origin, &|| tr!("proj-l-features"), file.features.len())?;
    let mut features = Vec::with_capacity(file.features.len());
    let mut dissolved_patterns = 0;
    for f in &file.features {
        let kind = kind_from(origin, &f.name, &f.art, &mut dissolved_patterns)?;
        let formulas = feature_formulas_from(origin, f, &kind)?;
        check_thread_part(origin, &f.name, &kind, &formulas)?;
        features.push(SnapshotFeature {
            id: FeatureId(f.id),
            name: f.name.clone(),
            suppressed: f.unterdrueckt,
            kind,
            formulas,
            body_keys: f
                .koerperkennungen
                .iter()
                .map(|k| {
                    (
                        body_from(&k.bezug),
                        BodyKey {
                            feature: k.feature,
                            index: k.index,
                        },
                    )
                })
                .collect(),
        });
    }
    migrate_profiles(origin, &mut features)?;
    // Eine Kopie mit fehlender oder dahinterstehender Quelle gibt es erst ab Format 21 (I-2).
    if file.format < 21 && has_lost_source(&features) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-lost-source"),
                format = "21"
            ),
        ));
    }
    let snapshot = Snapshot {
        features,
        marker: file.marker,
        next_id: file.naechste_id,
        meshes,
        step_shapes,
        drawings,
        next_drawing,
        project_info,
        parts_overrides,
        materials,
        appearances,
        visibility,
        sketch_display,
        parameters,
        next_param,
        dropped_rollbacks,
        images,
        dissolved_patterns,
        sketch_groups,
        timeline_groups,
        selection_sets,
        views,
        plugin_sections,
    };
    if file.format < 54 && needs_format_54(&snapshot) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = if snapshot.drawings.iter().any(has_drawing_tools) {
                    tr!("proj-l-drawing-tools")
                } else if shows_origin_parts(&snapshot.visibility) {
                    tr!("proj-l-origin-parts")
                } else {
                    tr!("proj-l-projected-axis")
                },
                format = "54"
            ),
        ));
    }
    if file.format < 53 && needs_format_53(&snapshot) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-modeled-thread"),
                format = "53"
            ),
        ));
    }
    if file.format < 52 && needs_format_52(&snapshot) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-pattern"),
                format = "52"
            ),
        ));
    }
    if file.format < 51 && needs_format_51(&snapshot) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-taper"),
                format = "51"
            ),
        ));
    }
    if file.format < 50 && needs_format_50(&snapshot) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-move-faces"),
                format = "50"
            ),
        ));
    }
    // Schritte aus Format 47 in einer älteren Datei: erst am fertigen Stand geprüft, damit es nur
    // die eine Liste in [`needs_format_47`] gibt.
    if file.format < 47 && needs_format_47(&snapshot) {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-l-body-steps"),
                format = "47"
            ),
        ));
    }
    Ok(snapshot)
}

/// Verweise der Plug-in-Abschnitte für die Versionsdatei: ein geladener Abschnitt mit dem Namen
/// aus seiner Prüfsumme, ein beschädigter mit seinem alten Verweis (unverändert). Die
/// Laufzeitsperre `read_only` gehört nicht in die Datei.
fn plugin_sections_to(s: &Snapshot) -> BTreeMap<String, PluginAbschnittDto> {
    s.plugin_sections
        .iter()
        .map(|(id, sec)| {
            let (datei, groesse) = match &sec.data {
                SectionData::Loaded { bytes, hash } => {
                    (plugin_blobs::file_name(hash), bytes.len() as u64)
                }
                SectionData::Damaged { file, size, .. } => (file.clone(), *size),
            };
            (
                id.clone(),
                PluginAbschnittDto {
                    schema: sec.schema,
                    datei,
                    groesse,
                },
            )
        })
        .collect()
}

/// Größte Länge einer Plug-in-Kennung und eines Dateiverweises in der Datei (Bytes).
const MAX_FILE_PLUGIN_TEXT: usize = 256;

/// Liest die Verweise der Plug-in-Abschnitte (ab Format 24) als Platzhalter
/// (`SectionData::Damaged` mit dem Verweis); die Bytes lädt erst `plugin_blobs::load_into`,
/// hier wird keine Datei geöffnet.
fn plugin_sections_from(
    origin: &str,
    file: &VersionFile,
) -> Result<BTreeMap<String, Arc<PluginSection>>> {
    if file.plugin_abschnitte.len() > MAX_FILE_PLUGIN_SECTIONS {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-list-too-many",
                what = tr!("proj-l-plugin-sections"),
                max = MAX_FILE_PLUGIN_SECTIONS.to_string()
            ),
        ));
    }
    let mut out = BTreeMap::new();
    for (id, a) in &file.plugin_abschnitte {
        if id.is_empty()
            || id.len() > MAX_FILE_PLUGIN_TEXT
            || a.datei.is_empty()
            || a.datei.len() > MAX_FILE_PLUGIN_TEXT
        {
            return Err(ProjectError::corrupt(
                origin,
                tr!("proj-plugin-section-bad-ref", id = quoted(id)),
            ));
        }
        let hash_hex = a.datei.strip_suffix(".bin").unwrap_or(&a.datei).to_string();
        out.insert(
            id.clone(),
            Arc::new(PluginSection {
                schema: a.schema,
                data: SectionData::Damaged {
                    file: a.datei.clone(),
                    size: a.groesse,
                    hash_hex,
                },
                read_only: false,
            }),
        );
    }
    Ok(out)
}

/// Zählt die Rückrollstellen einer Datei ab Format 11. Es gibt sie nicht mehr; sie werden nicht
/// übernommen, nur gezählt (Meldung nach dem Öffnen). Eine Stelle, die keinen Schritt der Datei
/// nennt, ist kein Fehler.
fn count_rollbacks(origin: &str, file: &VersionFile) -> Result<usize> {
    if file.format < 11 && !file.rueckrollstellen.is_empty() {
        return Err(ProjectError::corrupt(
            origin,
            tr!(
                "proj-since-format",
                what = tr!("proj-feat-rollbacks"),
                format = "11"
            ),
        ));
    }
    check_len(
        origin,
        &|| tr!("proj-l-rollbacks"),
        file.rueckrollstellen.len(),
    )?;
    Ok(file.rueckrollstellen.len())
}

#[cfg(test)]
mod image_limit_tests {
    //! Gesamtgrenze der Bildbytes (Gesamtprüfung I5) mit kleiner Grenze statt 1 GiB.
    use super::*;
    use planora_feature::Document;

    fn image(n: usize, fill: u8) -> Arc<CanvasImage> {
        let bytes: Arc<[u8]> = vec![fill; n].into();
        Arc::new(CanvasImage {
            hash: image_hash(&bytes),
            bytes,
            format: ImageFormat::Png,
            width: 1,
            height: 1,
        })
    }

    #[test]
    fn the_constant_is_one_gib() {
        assert_eq!(MAX_IMAGES_BYTES, 1024 * 1024 * 1024);
    }

    #[test]
    fn saving_refuses_images_over_the_total_limit() {
        let mut s = Document::new().snapshot();
        s.images.insert(ImageId(1), image(60, 1));
        s.images.insert(ImageId(2), image(60, 2));
        assert!(images_to_limited(&s, 120).is_ok());
        let e = images_to_limited(&s, 119).unwrap_err();
        assert!(e.to_string().contains("MB"), "{e}");
    }

    #[test]
    fn loading_refuses_images_over_the_total_limit_before_decoding() {
        let dto = |id: u64| ImageDto {
            id,
            format: "png".into(),
            daten: base64::encode(&[7u8; 60]),
        };
        let list = [dto(1), dto(2)];
        // Geprüft wird je Bild vor dem Entschlüsseln: schon das erste liegt über 59 Bytes.
        let over = images_from_limited("t", &list, 59).unwrap_err().to_string();
        assert!(over.contains(&tr!("proj-images-too-big")), "{over}");
        // Innerhalb der Grenze kommt der Inhalt dran (hier kein echtes PNG).
        let inside = images_from_limited("t", &list, 120)
            .unwrap_err()
            .to_string();
        assert!(!inside.contains(&tr!("proj-images-too-big")), "{inside}");
    }
}
