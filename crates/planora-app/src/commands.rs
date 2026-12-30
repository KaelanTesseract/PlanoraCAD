//! Befehle aus Menü, Befehlsfeld und Tasten: eine gemeinsame Ausführung je Aktion
//! ([`run_action`]; über eine Taste zuerst deren Vorbedingungen, [`run_key`]) und das
//! Gedächtnis für „Letzten Befehl wiederholen“ ([`LastCommand`]).
//!
//! Gemerkt wird ein wiederholbarer Befehl ([`Action::repeatable`]) erst, wenn er abgeschlossen
//! ist: Sein Fenster ist zu und dabei ist ein neues Feature seiner Art entstanden ([`observe`]).
//! Abbrechen, Schließen oder ein anderes Fenster an seiner Stelle ersetzen den zuvor gemerkten
//! Befehl also nicht, ebenso wenig ein anderer Befehl, der nebenher ein Feature anlegt. Die
//! Leertaste startet den gemerkten Befehl wie sein Menüeintrag.
//!
//! Skizzenwerkzeuge haben ein eigenes Gedächtnis (die Leertaste in der Skizze wählt das zuletzt
//! benutzte wieder): gemerkt, sobald das Werkzeug eine Kurve angelegt hat ([`observe`]). Ein
//! gewähltes und mit Esc verlassenes Werkzeug ersetzt so nichts, und das Gedächtnis des Modells
//! (etwa eine Extrusion) bleibt neben dem der Skizze bestehen.

use crate::app::{self, CreateKind, MenuRequest};
use crate::axis_info::AxisCommand;
use crate::create_dialog::CreateDialog;
use crate::keymap::{Action, Area};
use crate::plane_dialog::PlaneCommand;
use crate::point_info::PointCommand;
use crate::state::AppState;
use crate::workspace::{DocTab, Workspace};
use planora_feature::{FeatureId, FeatureKind, Motion};
use planora_i18n::tr;
use planora_kernel::BoolOp;

/// Hinweis, wenn „Skizze extrudieren“ über die Taste keine passende Skizze findet.
pub fn need_sketch() -> String {
    tr!("cmd-need-sketch")
}
/// Hinweis, wenn „Ein-/Ausblenden“ keinen gewählten Körper findet.
/// Hinweis, wenn „Ein-/Ausblenden“ (V) nichts Gewähltes findet.
pub fn need_visible() -> String {
    tr!("cmd-need-visible")
}
pub fn need_body() -> String {
    tr!("cmd-need-body")
}
/// Hinweis, wenn „Löschen“ nichts Gewähltes findet.
pub fn need_selection() -> String {
    tr!("cmd-need-selection")
}

/// Der zuletzt abgeschlossene wiederholbare Befehl und der gerade laufende (Fenster offen),
/// getrennt davon das zuletzt benutzte Skizzenwerkzeug.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LastCommand {
    last: Option<Action>,
    pending: Option<Pending>,
    /// Zuletzt benutztes Skizzenwerkzeug (Leertaste in der Skizze).
    sketch_last: Option<Action>,
    /// Stand der offenen Skizze im vorigen Bild (für [`observe`]).
    sketch_seen: Option<SketchSeen>,
}

/// Was [`observe`] von der offenen Skizze zuletzt gesehen hat: ein Bild später mehr Kurven in
/// derselben Skizze (bei Stutzen, Dehnen und Brechen: eine Änderung durch sie), ohne
/// Rückgängig/Wiederholen dazwischen, heißt „das Werkzeug wurde benutzt“.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SketchSeen {
    tab: u64,
    sketch: FeatureId,
    jumps: u64,
    curves: usize,
    /// Zähler der Änderungen durch Stutzen, Dehnen und Brechen
    /// ([`SketchSession::modify_edits`](crate::sketch_state::SketchSession::modify_edits)).
    modify_edits: u64,
}

/// Ein gestarteter Befehl, dessen Fenster noch offen ist.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Pending {
    action: Action,
    /// Tab, in dem das Fenster offen ist.
    tab: u64,
    /// Die Features beim Öffnen des Fensters: ein neues Feature der Art des Befehls beim
    /// Schließen heißt „ausgeführt“.
    before: Vec<FeatureId>,
    /// Stand des Modells beim Öffnen ([`planora_feature::Document::model_edit_count`]).
    edits: u64,
}

impl LastCommand {
    /// Merkt sich `a`, wenn sie wiederholbar ist; sonst bleibt der bisherige Befehl. Ein
    /// Skizzenwerkzeug kommt ins eigene Gedächtnis der Skizze und ersetzt den Befehl des Modells
    /// nicht.
    pub fn remember(&mut self, a: Action) {
        if a.sketch_tool().is_some() {
            self.sketch_last = Some(a);
        } else if a.repeatable() {
            self.last = Some(a);
        }
    }

    /// Der gemerkte Befehl des Modells (bleibt gemerkt).
    pub fn last(&self) -> Option<Action> {
        self.last
    }

    /// Das gemerkte Skizzenwerkzeug (bleibt gemerkt, auch über das Ende der Skizze hinaus).
    pub fn sketch_tool(&self) -> Option<Action> {
        self.sketch_last
    }
}

/// Führt `a` aus wie Menüeintrag oder Knopf. „Projekte“, „Tastenkürzel anzeigen“ und
/// „Rückmeldung geben“ öffnen ein Fenster der App und kommen als [`MenuRequest`] zurück. Die
/// Befehle des Modells tun in alten Versionen nichts (dort sind Menü und Befehlsfeld gesperrt);
/// die Übersicht der Tastenkürzel ändert nichts und öffnet auch dort.
///
/// Im ausführlichen Protokoll ([`crate::diag::detail`]) steht danach eine Zeile mit dem festen
/// englischen Namen der Aktion und der Dauer (`Command Undo: 3 ms`), nie Projektinhalt.
pub fn run_action(ws: &mut Workspace, a: Action) -> MenuRequest {
    run_action_from(ws, a, Origin::Key)
}

/// Woher ein Befehl kommt. Wo Taste und Menü sich unterscheiden (Extrusion), gilt die Regel der
/// Herkunft: die Taste braucht eine gewählte Skizze, das Menü nimmt ohne Wahl die geöffnete oder
/// letzte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// Taste (und alles, was wie eine Taste läuft).
    Key,
    /// Menü, Werkzeugleiste, Befehlsfeld, Markierungsmenü, Befehlsbox.
    Menu,
}

/// Wie [`run_action`], mit der Herkunft des Befehls (Befehlskatalog, TP 8 E3).
pub fn run_action_from(ws: &mut Workspace, a: Action, origin: Origin) -> MenuRequest {
    // Jeder andere Befehl beendet ein Navigationswerkzeug (wie Fusion); Ansichtsbefehle nicht
    // (ein anderes Werkzeug ersetzt es selbst), auch die Mausgesten nicht.
    if !a.keeps_nav_tool() {
        ws.active_tab_mut().state.end_nav_tool();
    }
    let request = timed(&crate::diag::in_english(|| a.label()), || {
        run_action_inner(ws, a, origin)
    });
    // Ein Befehl, der eine Skizze öffnet oder einen Wahlmodus beginnt, beendet einen offenen langen
    // Schritt eines Plug-ins gleich (wie in Fusion), nicht erst im nächsten Bild.
    crate::plugin_document::cancel_stale_long_steps(ws);
    request
}

/// Führt `f` aus und schreibt danach die Detailzeile `Command <name>: <n> ms` ins ausführliche
/// Protokoll. Die gemeinsame Stelle für Tasten, Menü und Werkzeugleiste: jede Aktion ruft sie
/// genau einmal auf (Aktionen der Tastenbelegung über [`run_action`], die übrigen Einträge
/// direkt). `name` ist ein fester englischer Aktionsname, nie Projektinhalt.
pub fn timed<R>(name: &str, f: impl FnOnce() -> R) -> R {
    let start = std::time::Instant::now();
    let result = f();
    crate::diag::detail(&format!(
        "Command {name}: {}",
        duration_text(start.elapsed())
    ));
    result
}

/// Dauer für das Protokoll: ganze Millisekunden, unter einer Millisekunde „<1 ms“.
pub fn duration_text(d: std::time::Duration) -> String {
    match d.as_millis() {
        0 => "<1 ms".into(),
        n => format!("{n} ms"),
    }
}

fn run_action_inner(ws: &mut Workspace, a: Action, origin: Origin) -> MenuRequest {
    // Übersicht der Tasten, die Befehlsbox, die Auswahlwerkzeuge samt Suchen und die
    // Ansichtsbefehle (Einpassen) ändern nichts am Dokument: auch in alten Versionen.
    if a.area() == Area::Model
        && a != Action::ShowShortcuts
        && a != Action::CommandBox
        && !a.selection_tool()
        && a.view_command().is_none()
        && ws.active_tab().read_only
    {
        return MenuRequest::None;
    }
    if crate::command_catalog::inserts_step(a)
        && let Some(why) = ws.active_tab().state.insert_lock()
    {
        hint(&mut ws.active_tab_mut().state, &why);
        return MenuRequest::None;
    }
    // Das Öffnen der Rückmeldung ist kein Arbeitsschritt (das Menü legt auch keinen ab).
    if a == Action::FeedbackOpen {
        return MenuRequest::Feedback;
    }
    // „Speichern“ wird erst ein Schritt, wenn wirklich gespeichert wurde (`Workspace`); ein
    // abgebrochenes „Speichern unter“ soll in den letzten Schritten nicht stehen.
    if a != Action::Save {
        crate::diag::step(&crate::diag::in_english(|| a.label()));
    }
    match a {
        Action::ShowShortcuts | Action::SketchShowShortcuts => return MenuRequest::Shortcuts,
        Action::New => {
            ws.new_tab();
        }
        Action::Projects => return MenuRequest::Projects,
        Action::FeedbackOpen => return MenuRequest::Feedback,
        // Ohne Entwicklermodus ist kein Entwicklungs-Plug-in geladen: dann tut die Taste nichts.
        Action::PluginReload => ws.plugins.reload_all_dev(),
        Action::Save => app::begin_save(ws, false),
        Action::Close => {
            let i = ws.active;
            ws.request_close(i);
        }
        Action::Export => app::open_export(ws),
        Action::Undo => app::undo_active(ws),
        Action::Redo => app::redo_active(ws),
        // Die Ansicht hört auf Mausgesten (`keymap::mouse`).
        Action::ViewPan | Action::ViewOrbit | Action::ViewZoom => {}
        // Einpassen, Start, Kameraart und Stil im aktiven Fenster (Ansichtszustand).
        Action::ViewFit
        | Action::SketchFit
        | Action::ViewHome
        | Action::ViewOrbitFree
        | Action::ViewOrbitConstrained
        | Action::ViewPanTool
        | Action::ViewZoomTool
        | Action::ViewWindowZoom
        | Action::ViewLookAt
        | Action::ViewSetOrbitCenter
        | Action::ViewResetOrbitCenter
        | Action::CameraOrthographic
        | Action::CameraPerspective
        | Action::CameraPerspectiveOrthoFaces
        | Action::StyleShaded
        | Action::StyleShadedHidden
        | Action::StyleShadedVisible
        | Action::StyleWireframe
        | Action::StyleWireframeHidden
        | Action::StyleWireframeVisible
        | Action::ViewMultiToggle
        | Action::ViewSync
        | Action::ViewReset
        // Objektsichtbarkeit (TP 7 E3): Programmeinstellung, gilt für alle Fenster.
        | Action::ObjectVisibilityAll
        | Action::ObjectVisibilityOriginPlanes
        | Action::ObjectVisibilityOriginPlaneNames
        | Action::ObjectVisibilityConstructionPlanes
        | Action::ObjectVisibilityConstructionPlaneNames
        | Action::ObjectVisibilityConstructionAxes
        | Action::ObjectVisibilityConstructionPoints
        | Action::ObjectVisibilitySketches
        | Action::ObjectVisibilityUcs
        | Action::ObjectVisibilityCosmeticThreads => {
            if let Some(cmd) = a.view_command() {
                cmd.run(&mut ws.active_tab_mut().state);
            }
        }
        Action::SelectWindow
        | Action::SelectFreehand
        | Action::SelectPaint
        | Action::SelectPriorityBody
        | Action::SelectPriorityFace
        | Action::SelectPriorityEdge
        | Action::SelectThrough => {
            crate::select_drag::run_tool_action(&mut ws.active_tab_mut().state, a);
        }
        // Auswahlwerkzeuge (Spec §7): Auswahl ohne Rückgängig-Schritt.
        Action::SelectInvert => crate::select_tools::run_invert(ws),
        Action::SelectByName => crate::select_tools::open_name(ws),
        Action::SelectByBoundary => crate::select_boundary::open(ws),
        Action::SelectBySize => crate::select_tools::open(ws),
        // Legt mit OK einen Auswahlsatz an (ein Schritt); in alten Versionen kommt der Befehl
        // nicht bis hier (oben, kein `selection_tool`).
        Action::SelectSeedBoundary => crate::select_seed::open(ws),
        Action::ExtrudeSketch => {
            // Die Taste ist strenger als das Menü (dünn, wie Fusion): nur mit gewählter Skizze mit
            // Profil oder Kurven, sonst ein Hinweis.
            let tab = ws.active_tab_mut();
            if origin == Origin::Key
                && !tab.read_only
                && !selected_sketch_extrudable(&tab.state)
                && app::extrude_pick(&tab.state).is_none()
            {
                hint(&mut tab.state, &need_sketch());
                return MenuRequest::None;
            }
            // Ohne Skizze (etwa eine gemerkte Extrusion in einem Tab ohne Skizzen) ein Hinweis.
            match app::create_blocked(ws, CreateKind::Extrusion) {
                Some(why) => hint(&mut ws.active_tab_mut().state, &why),
                None => {
                    app::do_create(ws, CreateKind::Extrusion);
                    track(ws, a);
                }
            }
        }
        Action::RevolveSketch => match app::create_blocked(ws, CreateKind::Revolution) {
            Some(why) => hint(&mut ws.active_tab_mut().state, &why),
            None => {
                app::do_create(ws, CreateKind::Revolution);
                track(ws, a);
            }
        },
        // Gemerkt wird sie, sobald ihr Fenster offen ist (`app::dialog_for_request`).
        Action::Hole => match app::create_blocked(ws, CreateKind::Hole) {
            Some(why) => hint(&mut ws.active_tab_mut().state, &why),
            None => app::do_create(ws, CreateKind::Hole),
        },
        Action::Thread => match app::create_blocked(ws, CreateKind::Thread) {
            Some(why) => hint(&mut ws.active_tab_mut().state, &why),
            None => {
                app::create_with_log(ws, CreateKind::Thread);
                track(ws, a);
            }
        },
        Action::CreateSketch => {
            // Die Taste gilt überall außer in der Zeichnung (dort gibt es den Befehl nicht, wie in
            // Fusion); bei offener Skizze schließt der Befehl sie erst.
            // Alte Version: gesperrt wie die übrigen Modellbefehle (der Bereich ist „Überall“, die
            // Sperre oben greift hier nicht).
            if ws.active_tab().read_only
                || matches!(
                    ws.active_tab().state.drawing_ui.area,
                    crate::drawing_state::WorkArea::Drawing(_) | crate::drawing_state::WorkArea::Plugin(_)
                )
            {
                return MenuRequest::None;
            }
            // Fehler (offene Skizze nicht schließbar, gesperrte Vorauswahl) stehen in `message`.
            let tab = ws.active_tab_mut();
            let started = tab.state.start_create_sketch();
            tab.close_left_edit();
            match started {
                // Mit Vorauswahl: die Skizze ist schon da.
                Ok(Some(_)) => ws.last_command.remember(a),
                // Wahlmodus: gemerkt, sobald er eine Skizze angelegt hat ([`observe`]).
                Ok(None) => {
                    ws.active_tab_mut().exclude_pick_modes();
                    track(ws, a);
                }
                Err(_) => {}
            }
        }
        Action::Fillet => {
            let state = &mut ws.active_tab_mut().state;
            match state.blend_blocked() {
                Some(why) => hint(state, &why),
                None => {
                    app::open_blend(ws, false);
                    track(ws, a);
                }
            }
        }
        Action::CreateBox | Action::CreateCylinder | Action::CreateSphere | Action::CreateCone => {
            let kind = match a {
                Action::CreateBox => CreateKind::Box,
                Action::CreateCylinder => CreateKind::Cylinder,
                Action::CreateSphere => CreateKind::Sphere,
                _ => CreateKind::Cone,
            };
            app::create_with_log(ws, kind);
            track(ws, a);
        }
        Action::Chamfer => {
            let state = &mut ws.active_tab_mut().state;
            match state.blend_blocked() {
                Some(why) => hint(state, &why),
                None => {
                    timed("Create chamfer", || app::open_blend(ws, true));
                    track(ws, a);
                }
            }
        }
        Action::PressPull => {
            let state = &mut ws.active_tab_mut().state;
            match crate::press_pull::blocked(state) {
                Some(why) => hint(state, &why),
                None => {
                    timed("Press pull", || crate::press_pull::open(ws));
                    track(ws, a);
                }
            }
        }
        Action::OffsetFace | Action::ReplaceFace => {
            let state = &mut ws.active_tab_mut().state;
            match state.face_edit_blocked() {
                Some(why) => hint(state, &why),
                None => {
                    if a == Action::OffsetFace {
                        timed("Create offset face", || app::open_offset_face(ws));
                    } else {
                        timed("Create replace face", || app::open_replace_face(ws));
                    }
                    track(ws, a);
                }
            }
        }
        Action::SplitBody | Action::SplitFace | Action::SilhouetteSplit | Action::Taper => {
            let state = &mut ws.active_tab_mut().state;
            match state.face_edit_blocked() {
                Some(why) => hint(state, &why),
                None => {
                    let name = match a {
                        Action::SplitBody => "Create split body",
                        Action::SplitFace => "Create split face",
                        Action::Taper => "Create draft",
                        _ => "Create silhouette split",
                    };
                    timed(name, || app::open_split(ws, a));
                    track(ws, a);
                }
            }
        }
        Action::PatternRect
        | Action::PatternCircle
        | Action::PatternPath
        | Action::MirrorBodies => {
            let name = match a {
                Action::PatternRect => "Create rectangular pattern",
                Action::PatternCircle => "Create circular pattern",
                Action::PatternPath => "Create path pattern",
                _ => "Create mirror",
            };
            timed(name, || app::open_pattern(ws, a));
            track(ws, a);
        }
        Action::Shell => {
            let state = &mut ws.active_tab_mut().state;
            match state.shell_blocked() {
                Some(why) => hint(state, &why),
                None => {
                    timed("Create shell", || app::open_shell(ws));
                    track(ws, a);
                }
            }
        }
        Action::BooleanUnion | Action::BooleanSubtract | Action::BooleanIntersect => {
            let state = &mut ws.active_tab_mut().state;
            match state.boolean_blocked() {
                Some(why) => hint(state, &why),
                None => {
                    app::open_boolean(
                        ws,
                        match a {
                            Action::BooleanUnion => BoolOp::Union,
                            Action::BooleanSubtract => BoolOp::Difference,
                            _ => BoolOp::Intersection,
                        },
                    );
                    track(ws, a);
                }
            }
        }
        Action::Parameters => {
            let tab = ws.active_tab_mut();
            if tab.state.sketch_session.is_some() {
                hint(&mut tab.state, &crate::state::sketch_open_lock());
            } else {
                timed("Parameters", || crate::parameter_dialog::open(tab));
            }
        }
        Action::ImportMesh => timed("Import mesh", || app::open_import(ws)),
        Action::ImportStep => timed("Import STEP", || app::open_step_import(ws)),
        // Fenster „Verschieben/Kopieren“ (TP 9); geht es nicht, steht der Grund als Hinweis da.
        Action::MoveCopy => match crate::command_catalog::availability(ws, a) {
            Ok(()) => {
                app::open_move(ws);
                track(ws, a);
            }
            Err(why) => hint(&mut ws.active_tab_mut().state, &why),
        },
        // Fenster „Ausrichten“ (TP 9), ebenso.
        Action::Align => match crate::command_catalog::availability(ws, a) {
            Ok(()) => {
                app::open_align(ws);
                track(ws, a);
            }
            Err(why) => hint(&mut ws.active_tab_mut().state, &why),
        },
        // Fenster „Maßstab“ (TP 9), ebenso.
        Action::Scale => match crate::command_catalog::availability(ws, a) {
            Ok(()) => {
                app::open_scale(ws);
                track(ws, a);
            }
            Err(why) => hint(&mut ws.active_tab_mut().state, &why),
        },
        // Suchen (Spec §8): Ansicht, Browser oder Zeitleiste, ohne Rückgängig-Schritt; gesperrt
        // (`command_catalog::availability`) ohne Wirkung.
        Action::FindInBrowser | Action::FindInWindow | Action::FindInTimeline => {
            if let Some(to) = crate::find_in::FindIn::of(a) {
                let in_drawing = matches!(
                    crate::keymap::dispatch::current_area(&ws.active_tab().state),
                    Area::Drawing | Area::Canvas
                );
                crate::find_in::run(&mut ws.active_tab_mut().state, to, in_drawing);
            }
        }
        // Befehlsbox (Spec §6): öffnet am Zeiger (der Ort folgt im nächsten Bild); grau (laufender
        // Befehl, siehe Katalog) tut sie nichts.
        Action::CommandBox | Action::SketchCommandBox => {
            if crate::command_catalog::availability(ws, a).is_ok() {
                let area = if a == Action::SketchCommandBox {
                    Area::Sketch
                } else {
                    Area::Model
                };
                crate::command_box::open(&mut ws.active_tab_mut().state, area);
            }
        }
        // OK und Abbrechen des laufenden Befehls (Spec §5.2): wirken im nächsten Bild an dessen
        // Enter- bzw. Esc-Stelle; grau (siehe Katalog) tun sie nichts.
        Action::MarkingOk | Action::MarkingCancel => {
            if crate::command_catalog::availability(ws, a).is_ok() {
                let c = if a == Action::MarkingOk {
                    crate::running_command::Confirm::Ok
                } else {
                    crate::running_command::Confirm::Cancel
                };
                ws.active_tab_mut().state.request_confirm(c);
            }
        }
        Action::PlaneOffset
        | Action::PlaneAngle
        | Action::PlaneMid
        | Action::PlaneThreePoints
        | Action::PlaneTangent
        | Action::PlanePerpendicular
        | Action::PlaneEdges
        | Action::PlaneAlongPath => {
            if let Some(cmd) = PlaneCommand::for_action(a) {
                app::open_construct(ws, crate::construct_dialog::ConstructMethod::Plane(cmd));
                track(ws, a);
            }
        }
        Action::AxisRevolved
        | Action::AxisPerpAtPoint
        | Action::AxisTwoPlanes
        | Action::AxisTwoPoints
        | Action::AxisEdge
        | Action::AxisPerpToFace => {
            if let Some(cmd) = AxisCommand::for_action(a) {
                app::open_construct(ws, crate::construct_dialog::ConstructMethod::Axis(cmd));
                track(ws, a);
            }
        }
        // Konstruieren → Benutzerkoordinatensystem (BKS), TP 7 E3: eigenes Fenster.
        Action::Ucs => {
            app::open_ucs(ws);
            track(ws, a);
        }
        Action::PointAtPoint
        | Action::PointTwoEdges
        | Action::PointThreePlanes
        | Action::PointCenter
        | Action::PointEdgePlane
        | Action::PointAlongPath => {
            if let Some(cmd) = PointCommand::for_action(a) {
                app::open_construct(ws, crate::construct_dialog::ConstructMethod::Point(cmd));
                track(ws, a);
            }
        }
        // Prüfen → Messen: auch in alten Versionen und in der Skizze, in der Zeichnung nicht.
        Action::Measure => app::open_measure(ws),
        // Bearbeiten → Physisches Material (10b): auch in alten Versionen (nur ansehen).
        Action::PhysicalMaterial => crate::material_dialog::open(ws),
        // Bearbeiten → Erscheinungsbild (Taste A): auch in alten Versionen (nur ansehen, R3).
        Action::Appearance => crate::appearance_dialog::open(ws),
        Action::Properties => crate::properties_dialog::open(ws),
        Action::CenterOfMass => crate::center_of_mass::open(ws),
        Action::SectionAnalysis => crate::section_analysis::open(ws),
        Action::Interference => crate::interference::open(ws),
        Action::ZebraAnalysis => crate::zebra_dialog::open(ws),
        Action::CurvatureMap => crate::curvature_map_dialog::open(ws),
        Action::MinimumRadius => crate::min_radius_dialog::open(ws),
        Action::IsocurveAnalysis => crate::iso_dialog::open(ws),
        Action::CurvatureCombAnalysis => crate::comb_dialog::open(ws),
        Action::DraftAnalysis => crate::draft_dialog::open(ws),
        Action::AccessibilityAnalysis => crate::access_dialog::open(ws),
        Action::SketchRedefinePlane => {
            let state = &mut ws.active_tab_mut().state;
            let sketch = state
                .selected_feature
                .filter(|id| state.document.sketch_of(*id).is_some());
            match sketch {
                Some(id) => {
                    if state.start_redefine_sketch_plane(id).is_ok() {
                        ws.active_tab_mut().exclude_pick_modes();
                    }
                }
                None => hint(state, &tr!("cmd-need-any-sketch")),
            }
        }
        // „Überall“ heißt Modell und Skizze; in einer Zeichnung und in alten Versionen nicht.
        Action::InsertDxf | Action::InsertSvg | Action::InsertCanvas
            if ws.active_tab().read_only
                || crate::keymap::dispatch::current_area(&ws.active_tab().state)
                    == Area::Drawing => {}
        Action::InsertDxf => app::open_insert_dxf(ws),
        Action::InsertSvg => app::open_insert_svg(ws),
        Action::InsertCanvas => app::open_insert_canvas(ws),
        // Wie „Kalibrieren“ im Kontextmenü der gewählten Leinwand; die Sperre bei offener
        // Skizze und andere Gründe meldet `start_calibrate`.
        Action::CanvasCalibrate => {
            let state = &mut ws.active_tab_mut().state;
            match state.selected_feature.filter(|id| state.is_canvas(*id)) {
                Some(id) => {
                    let _ = state.start_calibrate(id);
                }
                None => match state.canvas_lock() {
                    Some(why) => hint(state, &why),
                    None => hint(state, &tr!("cmd-need-canvas")),
                },
            }
        }
        Action::ToggleVisibility => toggle_visibility(&mut ws.active_tab_mut().state),
        // TP 8 E3 (Spec §8): je ein Rückgängig-Schritt, nur die Ansicht.
        Action::Isolate => {
            let state = &mut ws.active_tab_mut().state;
            let targets = state.isolate_targets();
            if targets.is_empty() {
                hint(state, &need_body());
            } else {
                state.isolate(&targets);
            }
        }
        Action::Unisolate => ws.active_tab_mut().state.unisolate(),
        // Fusion „Element bearbeiten“ (Markierungsmenü einer Fläche): das Feature der Fläche
        // bearbeiten wie „Bearbeiten“ im Browser; erst OK im Fenster ist ein Schritt.
        Action::EditFeature => {
            let state = &mut ws.active_tab_mut().state;
            match crate::browser::face_feature(state) {
                Ok(id) => crate::browser::edit(state, id),
                Err(why) => hint(state, &why),
            }
        }
        Action::ShowAll => ws.active_tab_mut().state.show_all(),
        // Spec §8: sperrt die Auswahl für die Ansicht oder gibt sie frei; ein Schritt.
        Action::ToggleSelectable => {
            let state = &mut ws.active_tab_mut().state;
            let (bodies, features) = state.selectable_targets();
            if state.targets_selectable(&bodies, &features).is_none() {
                hint(state, &need_selection());
            } else {
                state.toggle_selectable_items(&bodies, &features);
            }
        }
        Action::BodyCopy | Action::BodyPaste | Action::RemoveBody => body_action(ws, a),
        Action::DeleteSelection => {
            let state = &mut ws.active_tab_mut().state;
            // In der offenen Skizze (Markierungsmenü, TP 8 E3): löscht die gewählten Kurven und
            // Punkte wie Entf in der Zeichnung.
            if let Some((se, sf)) = state.session_draft_mut() {
                if !se.in_gesture() && !se.runs_pattern() && !se.runs_text() {
                    se.delete_selection_in(sf);
                }
            } else {
                delete_selection(state);
            }
        }
        Action::RepeatLast => {
            if let Some(last) = ws.last_command.last() {
                return run_action_from(ws, last, Origin::Menu);
            }
        }
        Action::SketchRectangle
        | Action::SketchRect3P
        | Action::SketchRectCenter
        | Action::SketchCircle
        | Action::SketchCircle2P
        | Action::SketchCircle3P
        | Action::SketchCircle2T
        | Action::SketchCircle3T
        | Action::SketchArcCenter
        | Action::SketchArc3P
        | Action::SketchArcTangent
        | Action::SketchPolygonCircumscribed
        | Action::SketchPolygonInscribed
        | Action::SketchPolygonEdge
        | Action::SketchSlotCenterToCenter
        | Action::SketchSlotOverall
        | Action::SketchSlotCenterPoint
        | Action::SketchSlotThreePointArc
        | Action::SketchSlotCenterPointArc
        | Action::SketchFillet
        | Action::SketchChamferEqual
        | Action::SketchChamferDistanceAngle
        | Action::SketchChamferTwoDistances
        | Action::SketchPatternRect
        | Action::SketchPatternCircular
        | Action::SketchPatternPath
        // Skizzen 6: P wählt immer die Art „Projizieren“, auch wenn zuletzt „Schneiden“ oder
        // „Silhouette“ im Klappmenü gewählt war.
        | Action::SketchProjectEdge
        | Action::SketchIntersect
        | Action::SketchSilhouette
        | Action::SketchInclude3d
        | Action::SketchProjectToSurface
        | Action::SketchIntersectionCurve
        | Action::SketchSpunProfile
        | Action::SketchIsoparametric
        | Action::SketchSplineFit
        | Action::SketchSplineControl
        // Skizzen 11a: Linie und Mittelpunktlinie sind die beiden Arten des Linienwerkzeugs.
        | Action::SketchLine
        | Action::SketchMidpointLine
        | Action::SketchConic => {
            if let Some(kind) = a.sketch_kind()
                && let Some((se, sk)) = ws.active_tab_mut().state.session_sketch_mut()
            {
                se.choose_kind(sk, kind);
            }
        }
        Action::SketchTangentHandle
        | Action::SketchCurvatureHandle
        | Action::SketchSplineDegree => {
            // Fehler und Grund stehen in der Meldung der Sitzung.
            if let Some((se, sk)) = ws.active_tab_mut().state.session_sketch_mut() {
                let _ = match a {
                    Action::SketchTangentHandle => se.toggle_tangent_handle(sk),
                    Action::SketchCurvatureHandle => se.toggle_curvature_handle(sk),
                    _ => se.cycle_spline_degree(sk),
                };
            }
        }
        Action::SketchInsertControlPoint
        | Action::SketchTrim
        | Action::SketchExtend
        | Action::SketchBreak
        | Action::SketchOffset
        | Action::SketchMoveCopy
        | Action::SketchScale
        | Action::SketchBlendCurve
        | Action::SketchDimension
        | Action::SketchText => {
            if let Some(tool) = a.sketch_tool()
                && let Some((se, sk)) = ws.active_tab_mut().state.session_sketch_mut()
                // Die Übergangskurve gibt es nur in 2D-Skizzen (Ruling H1-5, wie Fusion).
                && !(tool == crate::sketch_state::Tool::BlendCurve && sk.three_d)
            {
                se.choose_tool(sk, tool);
            }
        }
        Action::SketchTextEdit => {
            if let Some((se, sk)) = ws.active_tab_mut().state.session_sketch_mut() {
                se.edit_selected_text(sk);
            }
        }
        Action::SketchTextExplode => {
            // Fehler und Grund (Schriftliste, kein Text gewählt) stehen in der Meldung.
            let state = &mut ws.active_tab_mut().state;
            let fonts = state.fonts().cloned();
            if let Some((se, sk)) = state.session_sketch_mut() {
                let _ = se.explode_selected_texts(sk, fonts.as_deref());
            }
        }
        Action::SketchLookAt => ws.active_tab_mut().state.look_at_sketch(),
        // Skizzen 10: Ebene und Griff der Triade wechseln nur den Zustand der Sitzung
        // (`SketchSession::triad`, gezeichnet und bedient in `sketch_triad`). „Z sperren“ gilt nur
        // gehalten (siehe `keymap::dispatch::held`) und tut hier nichts.
        Action::SketchTriadCyclePlane | Action::SketchTriadCycleHandle => {
            if let Some((se, sk)) = ws.active_tab_mut().state.session_sketch_mut() {
                if a == Action::SketchTriadCyclePlane {
                    se.cycle_triad_plane(sk);
                } else {
                    se.cycle_triad_handle(sk);
                }
            }
        }
        Action::SketchLockZ => {}
        Action::SketchToggleGrid | Action::SketchToggleSnap => {
            let state = &mut ws.active_tab_mut().state;
            if state.open_sketch_id().is_some() {
                if a == Action::SketchToggleGrid {
                    state.sketch_show_grid = !state.sketch_show_grid;
                } else {
                    state.sketch_snap_grid = !state.sketch_snap_grid;
                }
                state.sketch_grid_changed = true;
            }
        }
        // Tasten der Plug-in-Fläche (Bereich „Fläche“): wirken auf die Fläche des aktiven Tabs und
        // tun ohne eine (außerhalb eines Plug-in-Arbeitsbereichs) nichts.
        Action::CanvasToggleGridSnap | Action::CanvasFit => {
            let state = &mut ws.active_tab_mut().state;
            if let Some(w) = state.canvas_workspace() {
                let view = state.canvas_ui.views.entry(w).or_default();
                if a == Action::CanvasFit {
                    // Passt beim nächsten Bild ein (die Fläche kennt ihr Rechteck).
                    view.xform.fit_pending = true;
                } else {
                    view.snap.grid = !view.snap.grid;
                }
            }
        }
        Action::CanvasCopy => crate::plugin_canvas::clipboard(ws, crate::plugin_canvas::Clip::Copy),
        Action::CanvasCut => crate::plugin_canvas::clipboard(ws, crate::plugin_canvas::Clip::Cut),
        Action::CanvasPaste => {
            // Ohne Text (leere Systemzwischenablage) gibt es nichts einzufügen.
            if let Some(text) = ws.paste_text.take() {
                crate::plugin_canvas::clipboard(ws, crate::plugin_canvas::Clip::Paste(text));
            }
        }
        Action::SketchSlice => {
            // Wie der Haken: schaltet `SketchDisplay::slice` der geöffneten Skizze um (ein Schritt).
            let state = &mut ws.active_tab_mut().state;
            if let Some(id) = state.open_sketch_id() {
                let mut d = state.document.sketch_display(id);
                d.slice = !d.slice;
                state.document.set_sketch_display(id, d);
            }
        }
        Action::SketchDisplayMenu => {
            // Öffnet oder schließt das Aufklappfeld des Skizzenfelds (auch im eigenen Fenster).
            let state = &mut ws.active_tab_mut().state;
            if state.open_sketch_id().is_some() {
                state.sketch_display_menu_open = !state.sketch_display_menu_open;
            }
        }
        Action::SketchShowProfile
        | Action::SketchShowPoints
        | Action::SketchShowDimensions
        | Action::SketchShowConstraints
        | Action::SketchShowConstruction
        | Action::SketchShowProjected => {
            // Wie die Haken im Skizzenfeld (Skizzen 12): ein Schritt, die Skizze bleibt offen.
            let state = &mut ws.active_tab_mut().state;
            if let Some(id) = state.open_sketch_id() {
                let mut d = state.document.sketch_display(id);
                let flag = match a {
                    Action::SketchShowProfile => &mut d.profiles,
                    Action::SketchShowPoints => &mut d.points,
                    Action::SketchShowDimensions => &mut d.dimensions,
                    Action::SketchShowConstraints => &mut d.constraints,
                    Action::SketchShowConstruction => &mut d.construction,
                    _ => &mut d.projected,
                };
                *flag = !*flag;
                state.document.set_sketch_display(id, d);
                state.sync_sketch_display();
            }
        }
        Action::SketchConstruction => {
            if let Some((se, sk)) = ws.active_tab_mut().state.session_sketch_mut() {
                se.toggle_construction_if_possible(sk);
            }
        }
        Action::SketchCenterline => {
            if let Some((se, sk)) = ws.active_tab_mut().state.session_sketch_mut() {
                se.toggle_centerline_if_possible(sk);
            }
        }
        Action::ManageLostProjections => {
            // Für die gewählte Skizze (Baum, Verlaufsleiste oder offene Skizze); ohne verlorene
            // Projektion nichts.
            let state = &mut ws.active_tab_mut().state;
            if let Some(id) = state.open_sketch_id().or(state.selected_feature) {
                state.open_lost_projections(id);
            }
        }
        Action::TimelineStart
        | Action::TimelineBack
        | Action::TimelineForward
        | Action::TimelineEnd
        | Action::TimelineMarkerHere => {
            let state = &mut ws.active_tab_mut().state;
            let done = match a {
                Action::TimelineStart => crate::history_bar::to_start(state),
                Action::TimelineBack => crate::history_bar::step(state, false),
                Action::TimelineForward => crate::history_bar::step(state, true),
                Action::TimelineEnd => crate::history_bar::to_end(state),
                _ => match state.selected_feature {
                    Some(id) => crate::history_bar::marker_here(state, id),
                    None => {
                        hint(state, &need_selection());
                        Ok(())
                    }
                },
            };
            // Der Grund (gesperrt, offene Skizze) steht schon in `state.message`.
            let _ = done;
        }
        Action::TimelinePlay => ws.active_tab_mut().state.timeline_play_toggle = true,
        Action::TimelineGroupCreate => {
            // Aus der Zeitleistenwahl; Fehler (nicht zusammenhängend, verschachtelt) stehen in
            // der Meldung.
            let _ = crate::history_bar::create_group(&mut ws.active_tab_mut().state);
        }
        Action::SketchSaveAsDxf => {
            // Für die gewählte Skizze (Baum, Verlaufsleiste oder offene Skizze); ändert nichts.
            let state = &mut ws.active_tab_mut().state;
            if let Some(id) = state.open_sketch_id().or(state.selected_feature) {
                state.open_sketch_dxf(id);
            }
        }
        // Derselbe Weg wie der Knopf „Skizze fertig stellen“ unten im Skizzenfeld.
        Action::FinishSketch => ws.active_tab_mut().state.close_sketch(),
        Action::SketchEditPicked => ws.active_tab_mut().state.edit_picked_sketch(),
        Action::SketchHidePicked => ws.active_tab_mut().state.hide_picked_sketch(),
        Action::SketchShowDimensionFinished => {
            // Ein Schritt; die Skizze der Auswahl, nicht die geöffnete.
            let state = &mut ws.active_tab_mut().state;
            if let Some(id) = state.sketch_for_dimension_menu() {
                state.toggle_finished_dimensions(id);
            }
        }
        Action::SketchGroupCreate => {
            // Aus den im Ordner „Skizzen“ gewählten Skizzen; Fehler stehen in der Meldung.
            let _ = ws
                .active_tab_mut()
                .state
                .create_sketch_group_from_browser(None);
        }
        Action::SketchGroupUngroup => {
            let state = &mut ws.active_tab_mut().state;
            match state.selected_sketch_group() {
                Some(g) => {
                    let _ = state.ungroup_sketch_group(g);
                }
                None => hint(state, &need_selection()),
            }
        }
        Action::SketchToggleCurvature => {
            crate::curvature_dialog::toggle(&mut ws.active_tab_mut().state);
        }
        Action::SketchFindUnderConstrained => {
            if let Some((se, _)) = ws.active_tab_mut().state.session_sketch_mut() {
                se.open_under_list();
            }
        }
        Action::SketchCompute => {
            if let Some((se, sk)) = ws.active_tab_mut().state.session_sketch_mut() {
                se.compute_sketch(sk);
            }
        }
        Action::SketchBreakLink => {
            // Wie der Knopf: alle gewählten Projektionen in einem Schritt; ohne passende
            // Auswahl nichts (wie „Konstruktion umschalten“).
            let state = &mut ws.active_tab_mut().state;
            let curves = state.selected_projections();
            if !curves.is_empty() {
                let _ = state.break_projection_links(&curves);
            }
        }
        Action::SketchConcentric | Action::SketchCollinear | Action::SketchSmooth => {
            use crate::sketch_state::ConstraintAction as C;
            let action = match a {
                Action::SketchConcentric => C::Concentric,
                Action::SketchCollinear => C::Collinear,
                _ => C::Smooth,
            };
            if let Some((se, sk)) = ws.active_tab_mut().state.session_sketch_mut() {
                // Wie der Knopf: Passt die Auswahl, entsteht die Abhängigkeit, sonst startet der
                // Befehl, und passt sie gar nicht, steht der Grund in der Meldung des Skizzenfelds.
                let _ = se.constraint_button(sk, action);
            }
        }
        Action::SketchCopy | Action::SketchCut | Action::SketchPaste => {
            sketch_clipboard_action(ws, a);
        }
        Action::SketchRepeatLast => {
            if let Some(last) = ws.last_command.sketch_tool() {
                return run_action(ws, last);
            }
        }
        Action::DrawingCenterMark
        | Action::DrawingProjectedView
        | Action::DrawingText
        | Action::DrawingMove => {
            let tab = ws.active_tab_mut();
            let editable = !tab.read_only;
            if let Some(kind) = crate::sheet_tool::SheetToolKind::of_action(a) {
                crate::sheet_tool::key(&mut tab.state, kind, editable);
            }
        }
        Action::DrawingFit => crate::drawing_view::fit(&mut ws.active_tab_mut().state),
        Action::DrawingDimension | Action::DrawingBalloon => {
            let tab = ws.active_tab_mut();
            let editable = !tab.read_only;
            crate::drawing_view::tool_key(&mut tab.state, a == Action::DrawingBalloon, editable);
        }
    }
    MenuRequest::None
}

/// Kopieren, Ausschneiden, Einfügen in der offenen Skizze (Skizzen 11b). Ohne offene Skizze (und
/// in schreibgeschützten Ansichten) tut es nichts. Die Zwischenablage gehört dem Arbeitsbereich:
/// Sie bleibt über Tabs und Dokumente, solange das Programm läuft. Die Meldung steht in der
/// Sitzung der Skizze.
fn sketch_clipboard_action(ws: &mut Workspace, a: Action) {
    let stored = ws.sketch_clipboard.clone();
    let tab = ws.active_tab_mut();
    if tab.read_only || tab.state.sketch_session.is_none() {
        return;
    }
    let state = &mut tab.state;
    let mut made = None;
    match a {
        Action::SketchCopy => made = state.copy_sketch_selection().ok(),
        Action::SketchCut => made = state.cut_sketch_selection().ok(),
        _ => match stored {
            Some(clip) => {
                let _ = state.paste_sketch_clip(&clip);
            }
            None => {
                if let Some(se) = state.sketch_session.as_mut() {
                    se.message = Some(crate::msg!("sketch-paste-empty"));
                }
            }
        },
    }
    if made.is_some() {
        ws.sketch_clipboard = made;
    }
    ws.sync_sketch_clip_flag();
}

/// Wie [`run_key`] für eine Aktion, die eine Taste ausgelöst hat: sie beendet vorher ein laufendes
/// Werkzeug eines Plug-ins (wie ein anderes Werkzeugkürzel in der Skizze,
/// `tool-ended(switched)`); die Tasten der Fläche selbst ([`Action::ends_canvas_tool`]) nicht.
pub fn run_key_pressed(ws: &mut Workspace, a: Action) -> MenuRequest {
    if a.ends_canvas_tool() {
        let tab = ws.active_tab().id;
        crate::plugin_canvas::switch_tools(ws, tab);
    }
    run_key(ws, a)
}

/// Wie [`run_action`], über eine Taste: „Skizze extrudieren“ braucht dann eine gewählte Skizze
/// mit geschlossenem Profil oder offenen Kurven (dünn, wie Fusion; sonst ein Hinweis in der
/// Statuszeile und nichts weiter); das Menü nimmt ohne Wahl die geöffnete oder letzte Skizze.
pub fn run_key(ws: &mut Workspace, a: Action) -> MenuRequest {
    run_action_from(ws, a, Origin::Key)
}

/// Ist eine Skizze gewählt, die ein geschlossenes Profil oder offene Kurven hat (Handtest 3 K5)?
pub(crate) fn selected_sketch_extrudable(state: &AppState) -> bool {
    state.selected_feature.is_some_and(|id| {
        state
            .document
            .sketch_of(id)
            .is_some_and(|sk| !state.profile_cache.get(sk).profiles.is_empty())
            || !state.open_extrude_curves(id).is_empty()
    })
}

/// Hinweis in der Statuszeile (normale Farbe), ohne etwas zu ändern.
fn hint(state: &mut AppState, text: &str) {
    state.message = None;
    state.info = Some(text.into());
}

/// Das Auge des gewählten Körpers ([`AppState::chosen_body`]), wie im Feature-Baum.
/// Taste V: die gewählte Skizze oder Konstruktionsebene, sonst der gewählte Körper.
fn toggle_visibility(state: &mut AppState) {
    if !state.toggle_selected_visibility() {
        hint(state, &need_visible());
    }
}

/// Körper kopieren, einfügen oder entfernen (TP 9); geht es nicht, steht der Grund als Hinweis da.
fn body_action(ws: &mut Workspace, a: Action) {
    let ready = crate::command_catalog::availability(ws, a);
    let state = &mut ws.active_tab_mut().state;
    if let Err(why) = ready {
        hint(state, &why);
        return;
    }
    state.message = None;
    // Einen Fehler zeigt die Statuszeile (`message`).
    match a {
        Action::BodyCopy => {
            state.copy_bodies();
        }
        Action::BodyPaste => app::paste_bodies(ws),
        _ => {
            let _ = state.remove_bodies();
            ws.active_tab_mut().close_left_edit();
        }
    }
}

/// „Löschen“ wie im Kontextmenü ([`crate::browser::request_delete`]): die gewählte Analyse, der
/// gewählte Schritt (Baum, Verlaufsleiste), sonst der gewählte Körper (sein Ursprung, wie die Körperzeile im
/// Baum). Zurückgesetzte Körper sind nicht gesperrt.
fn delete_selection(state: &mut AppState) {
    // Skizzen 12: Eine gewählte Skizzenkurve oder ein gewählter Skizzenpunkt der 3D-Ansicht
    // löscht nichts (weder die Skizze noch einen Körper); ob Fusion hier Geometrie löscht, ist
    // offen (offene-punkte.md).
    if state.picked_sketch().is_some() {
        return;
    }
    // Skizzen 11b: Eine gewählte Skizzengruppe wird aufgelöst (keine Skizze gelöscht).
    if let Some(g) = state.selected_sketch_group() {
        let _ = state.ungroup_sketch_group(g);
        return;
    }
    // Material 10b: Eine gewählte Analyse (Schwerpunkt) wird gelöscht, wie im Kontextmenü.
    if let Some(id) = state.selected_analysis_id() {
        crate::browser::delete_analysis(state, id);
        return;
    }
    // P1-10: Eine Mehrfachauswahl von Körpern (Strg-Klick, auch Netzkörper und im Browser
    // gewählte ausgeblendete Körper) löscht alle ihre Ursprünge, mit einer gemeinsamen
    // Rückfrage und einem Rückgängig-Schritt.
    let bodies: Vec<_> = state
        .body_selection()
        .into_iter()
        .filter_map(|j| state.bodies.get(j))
        .map(|b| b.source)
        .collect();
    // 4832: Körper, Skizzen und Konstruktionsobjekte zusammen gehen auf einmal.
    let steps = state.selected_steps();
    if !steps.is_empty() && steps.len() + bodies.len() > 1 {
        if let Some(text) = steps.iter().find_map(|id| state.copy_delete_hint(*id)) {
            hint(state, &text);
            return;
        }
        crate::background::run(state, move |state| {
            crate::browser::request_delete_mixed(state, &steps, &bodies);
        });
        return;
    }
    if bodies.len() > 1 {
        crate::browser::request_delete_bodies(state, &bodies);
        return;
    }
    // Zeitleiste (Spec §4.9): Entf löscht die ganze Auswahl, mit einer gemeinsamen Rückfrage.
    let picked = crate::history_bar::effective_selection(state);
    if picked.len() > 1 {
        crate::background::run(state, move |state| {
            crate::browser::request_delete_many(state, &picked);
        });
        return;
    }
    let copy = state.selected_feature;
    if let Some(text) = copy.and_then(|id| state.copy_delete_hint(id)) {
        hint(state, &text);
        return;
    }
    let step = state
        .selected_feature
        .filter(|id| state.document.feature(*id).is_some());
    if let Some(id) = step {
        crate::background::run(state, move |state| {
            crate::browser::request_delete(state, id);
        });
        return;
    }
    let body = state.chosen_body().and_then(|j| state.bodies.get(j));
    match body.map(|b| b.source) {
        Some(r) => crate::browser::request_delete_bodies(state, &[r]),
        None => hint(state, &need_selection()),
    }
}

/// Ist das Fenster des Befehls `a` im Tab offen?
fn window_open(tab: &DocTab, a: Action) -> bool {
    match a {
        Action::ExtrudeSketch => matches!(
            tab.dialog,
            Some(CreateDialog::ExtrudeSketch { .. } | CreateDialog::Extrude(_))
        ),
        Action::RevolveSketch => matches!(
            tab.dialog,
            Some(CreateDialog::RevolveSketch { .. } | CreateDialog::Revolve(_))
        ),
        Action::Hole => matches!(tab.dialog, Some(CreateDialog::Hole(_))),
        Action::Thread => matches!(tab.dialog, Some(CreateDialog::Thread(_))),
        Action::Fillet | Action::Chamfer => tab.blend_dialog.is_some(),
        Action::Shell => matches!(tab.dialog, Some(CreateDialog::Shell(_))),
        // Je nach Auswahl eines dieser Fenster ([`crate::press_pull`]).
        Action::PressPull => {
            window_open(tab, Action::ExtrudeSketch)
                || tab.blend_dialog.is_some()
                || matches!(
                    tab.dialog,
                    Some(CreateDialog::OffsetFace(_) | CreateDialog::PressPull)
                )
        }
        Action::OffsetFace => matches!(tab.dialog, Some(CreateDialog::OffsetFace(_))),
        Action::ReplaceFace => matches!(tab.dialog, Some(CreateDialog::ReplaceFace(_))),
        Action::SplitBody => matches!(tab.dialog, Some(CreateDialog::SplitBody(_))),
        Action::SplitFace => matches!(tab.dialog, Some(CreateDialog::SplitFace(_))),
        Action::Taper => matches!(tab.dialog, Some(CreateDialog::Taper(_))),
        Action::SilhouetteSplit => matches!(tab.dialog, Some(CreateDialog::Silhouette(_))),
        Action::PatternRect | Action::PatternCircle | Action::PatternPath => {
            matches!(tab.dialog, Some(CreateDialog::Pattern(_)))
        }
        Action::MirrorBodies => matches!(tab.dialog, Some(CreateDialog::Mirror(_))),
        Action::CreateBox => matches!(tab.dialog, Some(CreateDialog::Box { .. })),
        Action::CreateCylinder => matches!(tab.dialog, Some(CreateDialog::Cylinder { .. })),
        Action::CreateSphere => matches!(tab.dialog, Some(CreateDialog::Sphere { .. })),
        Action::CreateCone => matches!(tab.dialog, Some(CreateDialog::Cone { .. })),
        Action::BooleanUnion | Action::BooleanSubtract | Action::BooleanIntersect => {
            matches!(tab.dialog, Some(CreateDialog::Combine(_)))
        }
        // Das Fenster „Benutzerkoordinatensystem (BKS)“ zum Anlegen (TP 7 E3); Bearbeiten ist
        // kein neuer Befehl.
        Action::Ucs => tab
            .ucs_dialog
            .as_ref()
            .is_some_and(|d| d.editing().is_none()),
        Action::Align => {
            let dialog = tab.state.align_dialog.as_ref();
            dialog.is_some_and(|d| d.editing().is_none())
        }
        Action::Scale => {
            let dialog = tab.state.scale_dialog.as_ref();
            dialog.is_some_and(|d| d.editing().is_none())
        }
        Action::MoveCopy => {
            let dialog = tab.state.move_dialog.as_ref();
            dialog.is_some_and(|d| d.editing().is_none())
        }
        Action::CreateSketch => matches!(
            tab.state.pending_pick,
            Some(crate::state::PendingPick::NewSketch)
        ),
        // Konstruktionsgeometrie: offen, solange das Fenster zum Anlegen offen ist, auch nach
        // einem Wechsel von Methode oder Typ (TP 7).
        _ => {
            is_construct(a)
                && tab
                    .construct_dialog
                    .as_ref()
                    .is_some_and(|d| d.editing().is_none())
        }
    }
}

/// Öffnet `a` das Fenster „Konstruktionsgeometrie“ (eine Methode der Ebenen oder Achsen)?
fn is_construct(a: Action) -> bool {
    PlaneCommand::for_action(a).is_some()
        || AxisCommand::for_action(a).is_some()
        || PointCommand::for_action(a).is_some()
}

/// Der Befehl, der gemerkt wird, wenn der laufende Befehl `a` das Feature `kind` angelegt hat:
/// bei der Konstruktionsgeometrie die tatsächlich benutzte Methode (das Fenster erlaubt den
/// Wechsel), sonst `a` selbst; `None`, wenn `kind` kein Ergebnis von `a` ist.
fn made_action(a: Action, kind: &FeatureKind) -> Option<Action> {
    if is_construct(a) {
        return match kind {
            FeatureKind::Plane(pf) => Some(PlaneCommand::of(&pf.def).action()),
            FeatureKind::Axis(af) => Some(AxisCommand::of(&af.def).action()),
            FeatureKind::Point(pf) => Some(PointCommand::of(&pf.def).action()),
            _ => None,
        };
    }
    // Boolesche Operation: das Fenster erlaubt den Wechsel der Art; gemerkt wird die benutzte.
    if matches!(
        a,
        Action::BooleanUnion | Action::BooleanSubtract | Action::BooleanIntersect
    ) {
        return match kind {
            FeatureKind::Boolean { op, .. }
            | FeatureKind::Combine(planora_feature::CombineSpec { op, .. }) => Some(match op {
                BoolOp::Union => Action::BooleanUnion,
                BoolOp::Difference => Action::BooleanSubtract,
                BoolOp::Intersection => Action::BooleanIntersect,
            }),
            _ => None,
        };
    }
    // Verrunden und Fase teilen sich das Fenster; gemerkt wird, was angelegt wurde.
    if let (Action::Fillet | Action::Chamfer, FeatureKind::Verrunden { art, .. }) = (a, kind) {
        return Some(if art.is_chamfer() {
            Action::Chamfer
        } else {
            Action::Fillet
        });
    }
    made_by(a, kind).then_some(a)
}

/// Ist `kind` ein Ergebnis des Befehls `a`?
fn made_by(a: Action, kind: &FeatureKind) -> bool {
    match a {
        Action::ExtrudeSketch => matches!(kind, FeatureKind::Extrude { .. }),
        Action::RevolveSketch => matches!(kind, FeatureKind::Revolve { .. }),
        Action::Hole => matches!(kind, FeatureKind::Hole(_)),
        Action::Thread => matches!(kind, FeatureKind::Thread(_)),
        Action::Fillet | Action::Chamfer => matches!(kind, FeatureKind::Verrunden { .. }),
        Action::Shell => matches!(kind, FeatureKind::Shell(_)),
        Action::PressPull => matches!(
            kind,
            FeatureKind::Extrude { .. }
                | FeatureKind::Verrunden { .. }
                | FeatureKind::OffsetFaces(_)
        ),
        Action::OffsetFace => matches!(kind, FeatureKind::OffsetFaces(_)),
        Action::ReplaceFace => matches!(kind, FeatureKind::ReplaceFaces(_)),
        Action::SplitBody => matches!(kind, FeatureKind::SplitBody(_)),
        Action::SplitFace => matches!(kind, FeatureKind::SplitFace(_)),
        Action::Taper => matches!(kind, FeatureKind::Taper(_)),
        Action::SilhouetteSplit => matches!(kind, FeatureKind::SilhouetteSplit(_)),
        Action::PatternRect | Action::PatternCircle | Action::PatternPath => match kind {
            FeatureKind::Pattern(p) => {
                use planora_feature::pattern::step::PatternLayout as L;
                a == match p.layout {
                    L::Rect { .. } => Action::PatternRect,
                    L::Circle { .. } => Action::PatternCircle,
                    L::Path { .. } => Action::PatternPath,
                }
            }
            _ => false,
        },
        Action::MirrorBodies => matches!(kind, FeatureKind::Mirror(_)),
        Action::CreateBox => matches!(kind, FeatureKind::Box { .. }),
        Action::CreateCylinder => matches!(kind, FeatureKind::Cylinder { .. }),
        Action::CreateSphere => matches!(kind, FeatureKind::Sphere { .. }),
        Action::CreateCone => matches!(kind, FeatureKind::Cone { .. }),
        Action::Ucs => matches!(kind, FeatureKind::Ucs(_)),
        Action::MoveCopy => match kind {
            FeatureKind::MoveBodies(m) => !matches!(m.motion, Motion::Align { .. }),
            kind => matches!(kind, FeatureKind::CopyBodies(_) | FeatureKind::MoveFaces(_)),
        },
        Action::Align => matches!(kind, FeatureKind::MoveBodies(m)
            if matches!(m.motion, Motion::Align { .. })),
        Action::Scale => matches!(kind, FeatureKind::ScaleBodies(_)),
        Action::CreateSketch => matches!(kind, FeatureKind::Sketch(_)),
        _ => false,
    }
}

/// Nach dem Start von `a` (Menü, Knopf, Taste, Kontextmenü im Baum): ist sein Fenster jetzt
/// offen, wartet [`observe`] auf dessen Abschluss. Hat der Befehl kein Fenster geöffnet (nur
/// ein Hinweis), läuft ein schon laufender Befehl weiter.
pub(crate) fn track(ws: &mut Workspace, a: Action) {
    let tab = ws.active_tab();
    if window_open(tab, a) {
        ws.last_command.pending = Some(Pending {
            action: a,
            tab: tab.id,
            before: tab.state.document.features().iter().map(|f| f.id).collect(),
            edits: tab.state.document.model_edit_count(),
        });
    }
}

/// Einmal je Bild nach den Fenstern: Ist das Fenster des laufenden Befehls zu (auch ersetzt
/// durch ein anderes), wird er gemerkt, wenn seither ein Feature seiner Art entstand, sonst
/// vergessen. Ein Fenster
/// in einem anderen Tab wartet, bis der Tab wieder vorn ist; ist der Tab zu, entfällt es.
pub fn observe(ws: &mut Workspace) {
    // Ein Wahlmodus der 3D-Ansicht (etwa „Skizze erstellen“) endet, sobald die Zeichnung vorn ist
    // (Menü, Baum oder neue Zeichnung): Dort gibt es nichts zu wählen, und sein Hinweis stünde
    // sonst in der Statuszeile.
    let st = &mut ws.active_tab_mut().state;
    if st.pending_pick.is_some()
        && matches!(
            st.drawing_ui.area,
            crate::drawing_state::WorkArea::Drawing(_) | crate::drawing_state::WorkArea::Plugin(_)
        )
    {
        st.cancel_pending_pick();
    }
    ws.sync_sketch_grid();
    ws.sync_triad_view();
    ws.sync_object_visibility();
    ws.sync_selection_tools();
    observe_sketch(ws);
    let Some(p) = ws.last_command.pending.clone() else {
        return;
    };
    let Some(tab) = ws.tabs.iter().find(|t| t.id == p.tab) else {
        ws.last_command.pending = None;
        return;
    };
    if ws.active_tab().id != p.tab || window_open(tab, p.action) {
        return;
    }
    let done = tab
        .state
        .document
        .features()
        .iter()
        .filter(|f| !p.before.contains(&f.id))
        .find_map(|f| made_action(p.action, &f.kind))
        // „Drücken/Ziehen“ ändert auch einen vorhandenen Schritt, ohne einen anzulegen.
        .or_else(|| {
            let edited = tab.state.document.model_edit_count() != p.edits;
            (p.action == Action::PressPull && edited).then_some(p.action)
        });
    ws.last_command.pending = None;
    if let Some(a) = done {
        ws.last_command.remember(a);
    }
}

/// Abschluss der Skizzenwerkzeuge (sie haben kein Fenster): gemerkt wird ein Werkzeug mit
/// Eintrag in der Tabelle, sobald es in der offenen Skizze eine Kurve angelegt hat, gleich ob
/// es über Taste, Knopf oder Leertaste gewählt wurde. Nur wählen und mit Esc oder einem anderen
/// Werkzeug verlassen merkt nichts (wie ein abgebrochenes Fenster); Rückgängig/Wiederholen in
/// der Skizze zählt nicht als Benutzen. Eine Form merkt sich ihre aktive Art
/// ([`Action::for_kind`]); auch der Mittelpunkt-Bogen wird gemerkt (Skizzen 3). Ein Werkzeug ohne
/// Eintrag in der Tabelle (Ellipse, …) ersetzt das Gedächtnis nicht. Das Gedächtnis des Modells
/// bleibt in jedem Fall.
fn observe_sketch(ws: &mut Workspace) {
    let tab = ws.active_tab();
    let (Some(se), Some(sk)) = (
        tab.state.sketch_session.as_ref(),
        tab.state.session_sketch(),
    ) else {
        ws.last_command.sketch_seen = None;
        return;
    };
    let now = SketchSeen {
        tab: tab.id,
        sketch: se.sketch,
        jumps: se.history_jumps,
        curves: sk.curves().count(),
        modify_edits: se.modify_edits.0,
    };
    let same = ws.last_command.sketch_seen.filter(|before| {
        before.tab == now.tab && before.sketch == now.sketch && before.jumps == now.jumps
    });
    // Stutzen, Dehnen, Brechen und die Werkzeuge von Skizzen 4 zählen, sobald sie etwas geändert haben (die Kurvenzahl
    // sinkt oder bleibt dabei oft); die Zeichenwerkzeuge, sobald eine Kurve dazukam.
    let tool = match same {
        Some(before) if now.modify_edits > before.modify_edits => se.modify_edits.1,
        Some(before) if now.curves > before.curves && !se.tool.is_modify() => Some(se.tool),
        _ => None,
    };
    let action = tool.and_then(|t| {
        se.kind_of(t)
            .map(Action::for_kind)
            .or_else(|| Action::for_sketch_tool(t))
    });
    if let Some(a) = action {
        ws.last_command.remember(a);
    }
    ws.last_command.sketch_seen = Some(now);
}
