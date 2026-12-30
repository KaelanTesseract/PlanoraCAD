//! Der Befehlskatalog (TP 8 E3, Spec §4): je Aktion ein Eintrag mit Symbol, Bereichen und „in der
//! Suche zeigen“, dazu [`availability`] (Grund eines grauen Befehls in der Sprache der
//! Oberfläche). Rad, Liste, Befehlsbox und Menüs fragen dieselbe Prüfung.
//!
//! Es gilt die Regel der Menüs, nicht die strengere der Taste. Ausgeführt wird über
//! [`crate::commands::run_action_from`].

use crate::app::CreateKind;
use crate::icons::{FeatureIcon, HandIcon, Icon, IconSource};
use crate::keymap::dispatch::current_area;
use crate::keymap::{Action, Area};
use crate::state::BodyKind;
use crate::workspace::Workspace;
use planora_i18n::tr;

/// Ein Eintrag des Katalogs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CatalogEntry {
    /// Symbol (Rad, Liste, Box).
    pub icon: IconSource,
    /// Bereiche, in denen der Befehl vorkommt (Modell, Skizze).
    pub areas: &'static [Area],
    /// In der Suche der Befehlsbox zeigen?
    pub searchable: bool,
}

/// Aktionen ohne Eintrag, mit Grund (englisch, nur für Entwickler; Mausgesten, Tasten, die nur in einem Fenster oder Bereich
/// gelten, Bestandteile des Markierungsmenüs selbst).
pub const NOT_IN_CATALOG: &[(Action, &str)] = &[
    (Action::ViewPan, "mouse gesture"),
    (Action::ViewOrbit, "mouse gesture"),
    (Action::ViewZoom, "mouse gesture (wheel)"),
    (Action::DrawingDimension, "drawing tool, not in the model"),
    (Action::DrawingBalloon, "drawing tool, not in the model"),
    (
        Action::DrawingProjectedView,
        "drawing tool, not in the model",
    ),
    (Action::DrawingText, "drawing tool, not in the model"),
    (Action::DrawingMove, "drawing tool, not in the model"),
    (Action::DrawingCenterMark, "drawing tool, not in the model"),
    (Action::DrawingFit, "drawing view, not in the model"),
    (Action::CanvasToggleGridSnap, "key of the plug-in canvas"),
    (Action::CanvasFit, "key of the plug-in canvas"),
    (Action::CanvasCopy, "key of the plug-in canvas"),
    (Action::CanvasCut, "key of the plug-in canvas"),
    (Action::CanvasPaste, "key of the plug-in canvas"),
    (Action::SketchTriadCyclePlane, "hold key of the triad (Alt)"),
    (
        Action::SketchTriadCycleHandle,
        "triad key, only while drawing",
    ),
    (Action::SketchLockZ, "triad key, only while drawing"),
    (Action::CommandBox, "the command box does not list itself"),
    (
        Action::SketchCommandBox,
        "the command box does not list itself",
    ),
    (Action::MarkingOk, "part of the marking menu itself"),
    (Action::MarkingCancel, "part of the marking menu itself"),
];

const MODEL: &[Area] = &[Area::Model];
const SKETCH: &[Area] = &[Area::Sketch];
const BOTH: &[Area] = &[Area::Model, Area::Sketch];

/// Der Eintrag zu `a`; `None` bei den Aktionen aus [`NOT_IN_CATALOG`].
pub fn entry(a: Action) -> Option<CatalogEntry> {
    if NOT_IN_CATALOG.iter().any(|(x, _)| *x == a) {
        return None;
    }
    let areas = match a.area() {
        Area::Model => MODEL,
        Area::Sketch => SKETCH,
        _ => BOTH,
    };
    // „Letzten Befehl wiederholen“ steht an anderer Stelle (Spec §5), nicht in der Suche.
    let searchable = !matches!(a, Action::RepeatLast | Action::SketchRepeatLast);
    Some(CatalogEntry {
        icon: icon_of(a)?,
        areas,
        searchable,
    })
}

/// Weitere Wörter, unter denen die Suche den Befehl findet (durch Leerzeichen getrennt); leer,
/// wenn sein Name genügt.
pub fn search_words(a: Action) -> String {
    match a {
        Action::Shell => tr!("search-words-shell"),
        Action::Thread => tr!("search-words-thread"),
        // Das Fenster heißt „Kombinieren“, wie in Fusion.
        Action::BooleanUnion | Action::BooleanSubtract | Action::BooleanIntersect => {
            tr!("boolean-title")
        }
        // „Flächen“ ist eine Wahl im Fenster „Verschieben/Kopieren“, kein eigener Befehl.
        Action::MoveCopy => tr!("search-words-move"),
        _ => String::new(),
    }
}

/// Alle Befehle, die die Suche im Bereich `area` zeigt, in der Reihenfolge der Tabelle.
pub fn searchable(area: Area) -> impl Iterator<Item = Action> {
    Action::ALL
        .iter()
        .copied()
        .filter(move |a| entry(*a).is_some_and(|e| e.searchable && e.areas.contains(&area)))
}

/// Fügt `a` (selbst oder über sein Fenster) einen Schritt in die Zeitleiste ein? Solche Befehle
/// warten, solange ein Plug-in einen Körper bearbeitet ([`crate::state::AppState::insert_lock`]).
/// „Löschen“ zählt nicht: Es fügt nur bei einer von mehreren Kopien etwas ein und prüft das selbst.
pub(crate) fn inserts_step(a: Action) -> bool {
    use Action as A;
    matches!(
        a,
        A::CreateSketch
            | A::ExtrudeSketch
            | A::RevolveSketch
            | A::Hole
            | A::CreateBox
            | A::CreateCylinder
            | A::CreateSphere
            | A::CreateCone
            | A::Fillet
            | A::Chamfer
            | A::Shell
            | A::PressPull
            | A::OffsetFace
            | A::ReplaceFace
            | A::BooleanUnion
            | A::BooleanSubtract
            | A::BooleanIntersect
            | A::MoveCopy
            | A::Align
            | A::Scale
            | A::PatternRect
            | A::PatternCircle
            | A::PatternPath
            | A::MirrorBodies
            | A::BodyPaste
            | A::RemoveBody
            | A::Ucs
            | A::ImportMesh
            | A::ImportStep
            | A::InsertDxf
            | A::InsertSvg
            | A::InsertCanvas
    ) || crate::plane_dialog::PlaneCommand::for_action(a).is_some()
        || crate::axis_info::AxisCommand::for_action(a).is_some()
        || crate::point_info::PointCommand::for_action(a).is_some()
}

/// Geht `a` jetzt? `Err` trägt den Grund in der Sprache der Oberfläche (Tooltip am grauen
/// Eintrag). Die Menüs fragen dieselbe Prüfung, wo sie für denselben Befehl eine eigene hatten.
pub fn availability(ws: &Workspace, a: Action) -> Result<(), String> {
    let tab = ws.active_tab();
    let state = &tab.state;
    let read_only = tab.read_only;
    let old = || Err(tr!("shell-old-version-readonly"));
    let area = current_area(state);
    let in_drawing = matches!(area, Area::Drawing | Area::Canvas);
    let not_in_drawing = || Err(tr!("catalog-not-in-drawing"));
    if !read_only
        && inserts_step(a)
        && let Some(why) = state.insert_lock()
    {
        return Err(why);
    }
    match a {
        // Verschieben/Kopieren (TP 9): braucht einen Körper, der kein Netz-Körper ist; gewählt
        // sein muss er noch nicht.
        Action::MoveCopy => {
            if read_only {
                old()
            } else if in_drawing {
                not_in_drawing()
            } else {
                state.move_bodies_blocked().map_or(Ok(()), Err)
            }
        }
        // Ausrichten (TP 9): ebenso, gewählt wird erst im Fenster.
        Action::Align => {
            if read_only {
                old()
            } else if in_drawing {
                not_in_drawing()
            } else {
                state.align_blocked().map_or(Ok(()), Err)
            }
        }
        // Maßstab (TP 9): wie Verschieben/Kopieren.
        Action::Scale => {
            if read_only {
                old()
            } else if in_drawing {
                not_in_drawing()
            } else {
                state.scale_blocked().map_or(Ok(()), Err)
            }
        }
        // Körper kopieren, einfügen, entfernen (TP 9): Netz-Körper zählen nicht.
        Action::BodyCopy | Action::BodyPaste | Action::RemoveBody => {
            if read_only {
                old()
            } else if in_drawing {
                not_in_drawing()
            } else if a == Action::BodyPaste {
                if state.can_paste_bodies() {
                    Ok(())
                } else if ws.tabs.iter().any(|t| t.state.can_paste_bodies()) {
                    // Die gemerkten Körper gehören ihrem Dokument.
                    Err(tr!("body-paste-other-document"))
                } else {
                    Err(tr!("sketch-paste-empty"))
                }
            } else {
                state.body_command_blocked().map_or(Ok(()), Err)
            }
        }
        // Suchen (Spec §8): ohne Ziel grau; ändern das Dokument nicht, gelten also auch in alten
        // Versionen (`Action::selection_tool`).
        Action::FindInBrowser | Action::FindInWindow | Action::FindInTimeline => {
            let to = crate::find_in::FindIn::of(a).unwrap_or(crate::find_in::FindIn::Window);
            crate::find_in::availability(state, to, in_drawing)
        }
        // Auswahlwerkzeuge (Spec §7): nicht in der Zeichnung, nicht bei offener Skizze; in alten
        // Versionen schon (sie ändern das Dokument nicht).
        Action::SelectByName
        | Action::SelectByBoundary
        | Action::SelectInvert
        | Action::SelectBySize => crate::select_tools::block(state, in_drawing).map_or(Ok(()), Err),
        // „Anfangsknoten und Umgrenzung“ legt mit OK einen Auswahlsatz an: in alten Versionen
        // gesperrt wie „Auswahlsatz erstellen“ (`commands::run_action` führt dort nichts aus).
        Action::SelectSeedBoundary => {
            if read_only {
                old()
            } else {
                crate::select_tools::block(state, in_drawing).map_or(Ok(()), Err)
            }
        }
        // Befehlsbox (Spec §6): nicht in der Zeichnung, die der Skizze nur bei offener Skizze,
        // nicht während ein Befehl läuft (ein Zeichenwerkzeug ohne begonnene Form zählt nicht).
        Action::CommandBox | Action::SketchCommandBox => {
            if in_drawing {
                not_in_drawing()
            } else if a == Action::SketchCommandBox && state.sketch_session.is_none() {
                Err(tr!("catalog-needs-sketch-open"))
            } else {
                crate::command_box::open_block(state).map_or(Ok(()), Err)
            }
        }
        // OK und Abbrechen des laufenden Befehls (Spec §5.2): ohne Befehl grau; OK auch, wenn der
        // Befehl so noch nicht übernehmen kann (wie sein OK-Knopf).
        Action::MarkingOk => match state.running_command() {
            None => Err(tr!("catalog-no-running-command")),
            Some(r) if !r.ok_ready => Err(tr!("catalog-ok-not-ready")),
            Some(_) => Ok(()),
        },
        Action::MarkingCancel => match state.running_command() {
            None => Err(tr!("catalog-no-running-command")),
            Some(_) => Ok(()),
        },
        // TP 8 E3 (Spec §8): ändern nur die Ansicht, sind aber ein Schritt (alte Version grau).
        Action::Isolate => {
            crate::isolate::isolate_block(state, read_only, in_drawing).map_or(Ok(()), Err)
        }
        Action::Unisolate => {
            crate::isolate::unisolate_block(state, read_only, in_drawing).map_or(Ok(()), Err)
        }
        Action::ToggleSelectable => {
            crate::selectable::selectable_block(state, read_only, in_drawing).map_or(Ok(()), Err)
        }
        Action::ShowAll => {
            if read_only {
                old()
            } else if in_drawing {
                not_in_drawing()
            } else {
                Ok(())
            }
        }
        // „Element bearbeiten“: ändert das Dokument (alte Version grau), braucht eine gewählte
        // Fläche mit Feature.
        Action::EditFeature => {
            if read_only {
                old()
            } else if in_drawing {
                not_in_drawing()
            } else {
                crate::browser::face_feature(state).map(|_| ())
            }
        }
        Action::Undo => tab.undo_blocked().map_or(Ok(()), Err),
        Action::Redo => tab.redo_blocked().map_or(Ok(()), Err),
        Action::Save => {
            if read_only {
                old()
            } else {
                Ok(())
            }
        }
        Action::Export => {
            if state.bodies.is_empty() {
                Err(tr!("menu-file-export-disabled"))
            } else {
                Ok(())
            }
        }
        Action::ExtrudeSketch | Action::RevolveSketch | Action::Hole | Action::Thread => {
            if read_only {
                return old();
            }
            let kind = match a {
                Action::ExtrudeSketch => CreateKind::Extrusion,
                Action::RevolveSketch => CreateKind::Revolution,
                Action::Hole => CreateKind::Hole,
                _ => CreateKind::Thread,
            };
            crate::app::create_blocked(ws, kind).map_or(Ok(()), Err)
        }
        Action::Fillet | Action::Chamfer => {
            if read_only {
                old()
            } else {
                state.blend_blocked().map_or(Ok(()), Err)
            }
        }
        Action::PressPull => {
            if read_only {
                old()
            } else {
                crate::press_pull::blocked(state).map_or(Ok(()), Err)
            }
        }
        Action::Shell
        | Action::OffsetFace
        | Action::ReplaceFace
        | Action::SplitBody
        | Action::SplitFace
        | Action::Taper
        | Action::SilhouetteSplit => {
            if read_only {
                old()
            } else {
                state.shell_blocked().map_or(Ok(()), Err)
            }
        }
        // Auch ohne Körper: Ebenen, Achsen und Punkte (samt Ursprung) lassen sich anordnen.
        Action::PatternRect
        | Action::PatternCircle
        | Action::PatternPath
        | Action::MirrorBodies => {
            if read_only {
                old()
            } else {
                Ok(())
            }
        }
        Action::BooleanUnion | Action::BooleanSubtract | Action::BooleanIntersect => {
            if read_only {
                old()
            } else {
                state.boolean_blocked().map_or(Ok(()), Err)
            }
        }
        Action::Parameters => {
            if read_only {
                old()
            } else if state.sketch_session.is_some() {
                Err(crate::state::sketch_open_lock())
            } else {
                Ok(())
            }
        }
        Action::ImportMesh | Action::ImportStep => {
            if read_only {
                Err(tr!("menu-old-version-add"))
            } else {
                Ok(())
            }
        }
        Action::InsertDxf | Action::InsertSvg | Action::InsertCanvas => {
            if read_only {
                Err(tr!("menu-old-version-add"))
            } else if in_drawing {
                not_in_drawing()
            } else if a == Action::InsertCanvas {
                state.canvas_lock().map_or(Ok(()), Err)
            } else {
                Ok(())
            }
        }
        Action::CreateSketch => {
            if read_only {
                old()
            } else if in_drawing {
                not_in_drawing()
            } else {
                Ok(())
            }
        }
        Action::Measure | Action::Properties | Action::PhysicalMaterial | Action::Appearance => {
            if in_drawing {
                not_in_drawing()
            } else {
                Ok(())
            }
        }
        Action::SectionAnalysis
        | Action::Interference
        | Action::ZebraAnalysis
        | Action::DraftAnalysis
        | Action::AccessibilityAnalysis
        | Action::CurvatureMap
        | Action::MinimumRadius
        | Action::IsocurveAnalysis
        | Action::CurvatureCombAnalysis
        | Action::CenterOfMass => {
            if in_drawing {
                not_in_drawing()
            } else if read_only {
                old()
            } else {
                Ok(())
            }
        }
        // Ohne gesetzten Punkt im aktiven Fenster gibt es nichts zurückzusetzen (O-A8).
        Action::ViewResetOrbitCenter if state.panes().active().pivot.is_none() => {
            Err(tr!("catalog-no-orbit-center"))
        }
        // Übrige Befehle des Modells ändern das Dokument: in alten Versionen gesperrt (wie
        // `commands::run_action`), ausgenommen Tasten, Auswahlwerkzeuge und Ansichtsbefehle.
        _ if a.area() == Area::Model => {
            if read_only
                && a != Action::ShowShortcuts
                && !a.selection_tool()
                && a.view_command().is_none()
            {
                old()
            } else {
                Ok(())
            }
        }
        // Skizzenbefehle gibt es nur in der offenen Skizze.
        _ if a.area() == Area::Sketch => {
            if state.sketch_session.is_none() {
                Err(tr!("catalog-needs-sketch-open"))
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

/// Symbol zu `a`: wo ein Menü schon eins zeigt, dasselbe; sonst das nächstliegende vorhandene.
fn icon_of(a: Action) -> Option<IconSource> {
    use Action as A;
    let font = |i| Some(IconSource::Font(i));
    let hand = |h| Some(IconSource::Hand(h));
    if let Some(kind) = a.sketch_kind() {
        return Some(crate::icons::sketch_kind_icon(kind));
    }
    if let Some(tool) = a.sketch_tool() {
        return Some(crate::icons::sketch_tool_icon(tool));
    }
    if let Some(cmd) = crate::plane_dialog::PlaneCommand::for_action(a) {
        return Some(IconSource::Plane(cmd));
    }
    if crate::axis_info::AxisCommand::for_action(a).is_some() {
        return Some(IconSource::Axis);
    }
    if let Some(cmd) = crate::point_info::PointCommand::for_action(a) {
        return Some(IconSource::PointMethod(cmd));
    }
    // Benutzerkoordinatensystem (TP 7 E3): das Symbol aus dem Menü „Konstruieren“.
    if a == A::Ucs {
        return Some(IconSource::Ucs);
    }
    if a.view_command().is_some() {
        return match a {
            A::ViewFit | A::SketchFit => font(Icon::FitAll),
            A::ViewHome => font(Icon::Home),
            A::ViewOrbitFree | A::ViewOrbit | A::ViewSetOrbitCenter | A::ViewResetOrbitCenter => {
                hand(HandIcon::NavOrbit)
            }
            A::ViewOrbitConstrained => hand(HandIcon::NavOrbitConstrained),
            A::ViewPanTool | A::ViewPan => hand(HandIcon::NavPan),
            A::ViewZoomTool | A::ViewZoom => hand(HandIcon::NavZoom),
            A::ViewWindowZoom => hand(HandIcon::NavWindowZoom),
            A::ViewLookAt | A::SketchLookAt => hand(HandIcon::LookAt),
            A::ViewMultiToggle | A::ViewSync | A::ViewReset => hand(HandIcon::NavViewports),
            _ => hand(HandIcon::NavDisplay),
        };
    }
    match a {
        A::New => font(Icon::New),
        A::Projects => font(Icon::Projects),
        A::Save => font(Icon::Save),
        A::Close => font(Icon::Close),
        A::Export => font(Icon::Export),
        A::FeedbackOpen => font(Icon::Feedback),
        A::Undo => font(Icon::Undo),
        A::Redo => font(Icon::Redo),
        A::ExtrudeSketch => font(Icon::Extrude),
        A::RevolveSketch => font(Icon::Revolve),
        A::Fillet => Some(IconSource::Feature(FeatureIcon::Blend)),
        A::Chamfer => Some(IconSource::Feature(FeatureIcon::Chamfer)),
        A::Shell => Some(IconSource::Feature(FeatureIcon::Shell)),
        A::OffsetFace => Some(IconSource::Feature(FeatureIcon::OffsetFaces)),
        A::ReplaceFace => Some(IconSource::Feature(FeatureIcon::ReplaceFaces)),
        A::SplitBody => Some(IconSource::Feature(FeatureIcon::SplitBody)),
        A::SplitFace => Some(IconSource::Feature(FeatureIcon::SplitFace)),
        A::Taper => Some(IconSource::Feature(FeatureIcon::Taper)),
        A::SilhouetteSplit => Some(IconSource::Feature(FeatureIcon::SilhouetteSplit)),
        A::PatternRect => Some(IconSource::Feature(FeatureIcon::PatternRect)),
        A::PatternCircle => Some(IconSource::Feature(FeatureIcon::PatternCircle)),
        A::PatternPath => Some(IconSource::Feature(FeatureIcon::PatternPath)),
        A::MirrorBodies => Some(IconSource::Feature(FeatureIcon::Mirror)),
        A::CreateBox => Some(crate::icons::body_icon(BodyKind::Box)),
        A::CreateCylinder => Some(crate::icons::body_icon(BodyKind::Cylinder)),
        A::CreateSphere => Some(crate::icons::body_icon(BodyKind::Sphere)),
        A::CreateCone => Some(crate::icons::body_icon(BodyKind::Cone)),
        A::BooleanUnion => font(Icon::Union),
        A::BooleanSubtract => font(Icon::Subtract),
        A::BooleanIntersect => font(Icon::Intersect),
        A::Parameters => font(Icon::Parameters),
        A::ImportMesh | A::ImportStep | A::InsertDxf | A::InsertSvg => font(Icon::Import),
        A::InsertCanvas | A::CanvasCalibrate => Some(IconSource::Feature(FeatureIcon::Canvas)),
        A::CreateSketch | A::SketchRedefinePlane => font(Icon::SketchOnPlane),
        A::MoveCopy => hand(HandIcon::MoveCopy),
        A::Align => hand(HandIcon::Align),
        A::Scale => hand(HandIcon::Scale),
        A::BodyCopy | A::BodyPaste => font(Icon::File),
        A::RemoveBody => font(Icon::Close),
        A::PressPull => font(Icon::Extrude),
        A::Hole => Some(IconSource::Feature(FeatureIcon::Hole)),
        A::Thread => Some(IconSource::Feature(FeatureIcon::Thread)),
        A::ToggleVisibility | A::Isolate | A::Unisolate | A::ShowAll => font(Icon::Visible),
        A::ToggleSelectable => font(Icon::Lock),
        // Stift auf Blatt (Phosphor `note-pencil`): Bearbeiten.
        A::EditFeature => font(Icon::SheetInfo),
        A::DeleteSelection => font(Icon::Delete),
        A::RepeatLast | A::SketchRepeatLast => font(Icon::Redo),
        A::ShowShortcuts | A::SketchShowShortcuts => font(Icon::Keyboard),
        A::Measure | A::Interference => font(Icon::Distance),
        A::SectionAnalysis => font(Icon::SectionTool),
        A::CenterOfMass => hand(HandIcon::CenterOfMass),
        A::ZebraAnalysis => hand(HandIcon::Zebra),
        A::DraftAnalysis => hand(HandIcon::Draft),
        A::AccessibilityAnalysis => hand(HandIcon::Accessibility),
        A::CurvatureMap => hand(HandIcon::CurvatureMap),
        A::MinimumRadius => hand(HandIcon::MinRadius),
        A::IsocurveAnalysis => hand(HandIcon::Isocurves),
        A::CurvatureCombAnalysis | A::SketchToggleCurvature => hand(HandIcon::CurvatureComb),
        A::PhysicalMaterial | A::Appearance => font(Icon::Material),
        A::Properties => font(Icon::Settings),
        A::TimelineStart => font(Icon::HistoryStart),
        A::TimelineBack => font(Icon::HistoryBack),
        A::TimelineForward => font(Icon::HistoryForward),
        A::TimelineEnd => font(Icon::ToTimelineEnd),
        A::TimelinePlay => font(Icon::HistoryPlay),
        A::TimelineMarkerHere => font(Icon::ToTimelineEnd),
        A::TimelineGroupCreate | A::SketchGroupCreate | A::SketchGroupUngroup => font(Icon::Folder),
        A::SketchConcentric => hand(HandIcon::Concentric),
        A::SketchCollinear => hand(HandIcon::Collinear),
        A::SketchSmooth => hand(HandIcon::Smooth),
        A::SketchConstruction => font(Icon::ToggleConstruction),
        A::SketchCenterline => hand(HandIcon::Centerline),
        A::SketchBreakLink => font(Icon::BreakLink),
        A::SketchTextEdit | A::SketchTextExplode => hand(HandIcon::ExplodeText),
        A::SketchDisplayMenu
        | A::SketchShowProfile
        | A::SketchShowPoints
        | A::SketchShowDimensions
        | A::SketchShowConstraints
        | A::SketchShowConstruction
        | A::SketchShowProjected
        | A::SketchHidePicked
        | A::SketchShowDimensionFinished => font(Icon::Display),
        A::SketchEditPicked | A::SketchSaveAsDxf => font(Icon::SketchOnPlane),
        A::FinishSketch => font(Icon::EndSketch),
        A::SketchLookAt => hand(HandIcon::LookAt),
        A::PluginReload | A::SketchCompute => font(Icon::Settings),
        A::ManageLostProjections => font(Icon::Warning),
        A::SketchTangentHandle | A::SketchCurvatureHandle | A::SketchSplineDegree => {
            hand(HandIcon::SketchSplineControl)
        }
        A::SketchToggleGrid | A::SketchToggleSnap => font(Icon::Display),
        A::SketchSlice => font(Icon::SectionTool),
        A::SketchCopy | A::SketchCut | A::SketchPaste => font(Icon::File),
        A::SelectWindow
        | A::SelectFreehand
        | A::SelectPaint
        | A::SelectByName
        | A::SelectByBoundary
        | A::SelectBySize
        | A::SelectInvert
        | A::SelectSeedBoundary
        | A::SelectPriorityBody
        | A::SelectPriorityFace
        | A::SelectPriorityEdge
        | A::SelectThrough
        | A::FindInBrowser
        | A::FindInWindow
        | A::FindInTimeline
        | A::SketchFindUnderConstrained => font(Icon::ToolSelect),
        A::CommandBox | A::SketchCommandBox | A::MarkingOk | A::MarkingCancel => {
            font(Icon::Settings)
        }
        // Keine stille Vorgabe: eine neue Aktion ohne Symbol fällt im Test `every_catalog_entry_has_an_icon` auf.
        _ => None,
    }
}
