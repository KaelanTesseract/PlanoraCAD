//! PlanoraCAD – Anwendungslogik und Oberfläche.

pub mod about_dialog;
pub mod access_dialog;
pub mod access_layers;
pub mod addins_window;
pub mod align_dialog;
pub mod app;
pub mod appearance_dialog;
pub mod axis_dialog;
pub mod axis_info;
pub mod background;
pub mod balloon_browser;
pub mod balloon_tool;
pub mod blend_dialog;
mod body_clipboard;
mod body_delete;
pub mod body_picks;
pub mod browser;
pub mod build_info;
pub mod canvas;
pub mod cards;
pub mod catalog_hint;
pub mod center_of_mass;
pub mod comb_dialog;
pub mod combine_dialog;
pub mod command_box;
pub mod command_catalog;
pub mod commands;
pub mod compound_build;
pub mod construct_dialog;
pub mod construct_object;
pub mod crash;
pub mod crash_addr;
pub mod crash_dialog;
pub mod create_dialog;
pub mod curvature_dialog;
pub mod curvature_map;
pub mod curvature_map_dialog;
pub mod detach;
pub mod diag;
pub mod dialog;
mod dialog_enter;
pub mod dimension_browser;
pub mod dimension_dialog;
pub mod dimension_state;
pub mod dimension_tool;
pub mod direction_cache;
pub mod draft_dialog;
pub mod drawing_browser;
pub mod drawing_dialog;
pub mod drawing_state;
pub mod drawing_view;
mod edit_leave;
pub mod exit;
pub mod export_dialog;
pub mod extrude_dialog;
pub mod extrude_grip;
pub mod extrude_preview;
pub mod face_edit_info;
pub mod face_edit_step;
pub mod face_picks;
pub mod face_source;
pub mod feature_dialog;
pub mod feedback;
pub mod feedback_dialog;
pub mod feedback_shot;
pub mod file_chooser;
pub mod find_in;
pub mod finished_cache;
pub mod fonts;
pub mod fonts_library;
pub mod formula_field;
pub mod gl_start;
pub mod grip_set;
pub mod hard_crash;
pub mod history;
pub mod history_bar;
pub mod hold_menu;
mod hole_choice;
pub mod hole_dialog;
pub mod hole_grip;
pub mod hole_pick;
pub mod hole_state;
pub mod icons;
pub mod import_dialog;
pub mod insert;
pub mod inspect_windows;
pub mod install_mode;
pub mod interference;
pub mod interference_job;
pub mod interference_mesh;
pub mod iso_dialog;
pub mod isocurve_cache;
pub mod isolate;
pub mod isoparametric_dialog;
pub mod jobs;
pub mod keymap;
pub mod local_time;
pub mod logo;
pub mod lost_projections_dialog;
pub mod main_window;
pub mod marking_menu;
pub mod mass_cache;
pub mod material_dialog;
pub mod measure_dialog;
pub mod measure_format;
pub mod measure_overlay;
pub mod measure_target;
pub mod measure_topo;
pub mod mesh_body;
pub(crate) mod method_fields;
pub mod min_radius_cache;
pub mod min_radius_dialog;
pub mod mirror_dialog;
pub mod move_dialog;
pub mod move_triad;
pub mod msg;
pub mod named_views;
pub mod nav_bar;
pub mod nav_tool;
pub mod object_visibility;
pub mod offset_face_dialog;
pub mod opening;
pub mod operation_ui;
pub mod parameter_dialog;
pub mod parts_section;
pub mod pattern_dialog;
pub mod pattern_grip;
pub mod places;
pub mod plane_dialog;
pub mod plane_grip;
pub mod plugin_bodies;
pub mod plugin_canvas;
pub mod plugin_catalog;
pub mod plugin_contract;
pub mod plugin_dialog;
pub mod plugin_document;
pub mod plugin_files;
pub mod plugin_icons;
pub mod plugin_log;
pub mod plugin_log_window;
pub mod plugin_look;
pub mod plugin_model;
pub mod plugin_places;
pub mod plugin_prompts;
pub mod plugin_repo;
pub mod plugin_settings;
pub mod plugin_status;
pub mod plugin_tree;
pub mod plugin_watch;
pub mod plugins;
pub mod point_dialog;
pub mod point_info;
mod popup_escape;
pub mod press_pull;
pub mod profile_pick;
pub mod profile_pick_ui;
pub mod project_actions;
pub mod project_tiles;
pub mod projects_window;
pub mod prompts;
pub mod properties;
pub mod properties_dialog;
pub mod pull_arrow;
pub mod pull_dialog;
pub mod pull_pick;
#[cfg(any(test, feature = "fernsteuerung-test"))]
pub mod remote_test;
pub mod replace_face_dialog;
pub mod revolve_dialog;
pub mod revolve_grip;
pub mod running_command;
mod same_solid;
pub mod scale_dialog;
pub mod scale_grip;
pub mod section_analysis;
pub mod section_cache;
pub mod section_tool;
pub mod select_boundary;
pub mod select_drag;
pub mod select_filter;
pub mod select_seed;
pub mod select_tools;
pub mod selectable;
pub mod selection;
pub mod selection_sets;
pub mod settings_window;
pub mod shape_targets;
pub mod shape_view;
pub mod sharp_edges;
pub mod sheet_dialog;
pub mod sheet_tool;
pub mod shell;
pub mod shell_dialog;
pub mod shell_info;
pub mod shell_panels;
pub mod shell_step;
pub mod silhouette_dialog;
pub mod sketch_blend;
pub mod sketch_cursor;
pub mod sketch_dimension;
pub mod sketch_drag3;
pub mod sketch_draw3;
pub mod sketch_dxf_dialog;
pub mod sketch_grips;
pub mod sketch_handles;
pub mod sketch_inline;
pub mod sketch_input;
pub mod sketch_kinds;
pub mod sketch_panel;
pub mod sketch_pattern;
pub mod sketch_project;
pub mod sketch_state;
pub mod sketch_text;
pub mod sketch_tree;
pub mod sketch_triad;
pub mod sketch_under;
pub mod sketch_view;
pub mod snap_pick;
pub mod split_body_dialog;
pub mod split_face_dialog;
pub mod split_info;
pub mod spun_profile_dialog;
pub mod state;
pub(crate) mod step_edit;
pub mod step_import_dialog;
pub mod surface_project_dialog;
pub mod system_language;
pub mod tabs;
pub mod taper_dialog;
pub mod taper_grip;
pub mod theme;
pub mod thread_choice;
pub mod thread_dialog;
pub mod thread_strokes;
pub mod thumbnail;
pub mod thumbnail_cache;
pub mod thumbnail_worker;
pub mod tool_picks;
mod touch_probe;
pub mod ucs_dialog;
pub mod ucs_grip;
pub mod ucs_part;
pub mod undo_labels;
pub mod update_check;
pub mod update_dialog;
pub mod update_install;
pub mod versions_panel;
pub mod view_panes;
mod view_spot;
pub mod viewport;
pub(crate) mod window_escape;
pub mod window_select;
pub mod window_target;
pub mod workarea_switcher;
pub mod workspace;
pub mod zebra;
pub mod zebra_dialog;
pub mod zip_store;

/// Laufende Version des Programms (aus `Cargo.toml`).
pub const RUNNING_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Laufende Version für Updates und Anzeige. Eine ungeeignete Versionsnummer in `Cargo.toml`
/// lässt das abbrechen; ein Test deckt das schon beim Bauen auf.
pub fn running_version() -> planora_update::Version {
    planora_update::Version::from_cargo(RUNNING_VERSION)
}

/// Hilfen für die fensterlosen Oberflächentests.
#[doc(hidden)]
pub mod testing {
    /// Bildschirm der fensterlosen Oberflächentests (1920 × 1080).
    pub const SCREEN: egui::Rect = egui::Rect {
        min: egui::pos2(0.0, 0.0),
        max: egui::pos2(1920.0, 1080.0),
    };

    /// egui-Kontext mit den Schriften und dem dunklen Stil der App.
    pub fn ui_context() -> egui::Context {
        let c = egui::Context::default();
        c.set_fonts(crate::fonts::definitions());
        crate::theme::apply(&c, true);
        c
    }

    /// Eingabe eines Bildes auf [`SCREEN`] mit `events`.
    pub fn raw_input(events: Vec<egui::Event>) -> egui::RawInput {
        egui::RawInput {
            screen_rect: Some(SCREEN),
            events,
            ..Default::default()
        }
    }

    /// Ein Klick mit der Taste `b` an `pos` (Zeiger hin, drücken, loslassen).
    pub fn click(pos: egui::Pos2, b: egui::PointerButton) -> Vec<egui::Event> {
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: b,
            pressed,
            modifiers: egui::Modifiers::default(),
        };
        vec![egui::Event::PointerMoved(pos), button(true), button(false)]
    }

    /// Mitte des ersten gezeichneten Textes, der mit `prefix` beginnt.
    pub fn find_text(out: &egui::FullOutput, prefix: &str) -> Option<egui::Pos2> {
        fn walk(shape: &egui::epaint::Shape, prefix: &str) -> Option<egui::Pos2> {
            match shape {
                egui::epaint::Shape::Text(t) if t.galley.text().starts_with(prefix) => {
                    Some(t.visual_bounding_rect().center())
                }
                egui::epaint::Shape::Vec(v) => v.iter().find_map(|s| walk(s, prefix)),
                _ => None,
            }
        }
        out.shapes.iter().find_map(|c| walk(&c.shape, prefix))
    }

    /// Ein Bild des Browsers (`browser::show`) mit `events`; liefert alle Texte und die Lage von
    /// `prefix`.
    pub fn tree_frame(
        c: &egui::Context,
        s: &mut crate::state::AppState,
        events: Vec<egui::Event>,
        prefix: &str,
    ) -> (String, Option<egui::Pos2>) {
        let out = c.run_ui(raw_input(events), |ui| crate::browser::show(ui, s));
        let r = (collect_texts(&out), find_text(&out, prefix));
        out.drop_without_applying_deltas();
        r
    }

    /// Rechtsklick auf die Browserzeile `row`; liefert die Texte des offenen Kontextmenüs (mit
    /// dem Baum) und die Lage von `entry` darin.
    pub fn tree_menu(
        c: &egui::Context,
        s: &mut crate::state::AppState,
        row: &str,
        entry: &str,
    ) -> (String, Option<egui::Pos2>) {
        let (texts, pos) = tree_frame(c, s, vec![], row);
        let pos = pos.unwrap_or_else(|| panic!("Zeile {row}:\n{texts}"));
        tree_frame(c, s, click(pos, egui::PointerButton::Secondary), "");
        tree_frame(c, s, vec![], entry)
    }

    /// Alle Texte der gezeichneten Formen eines Bildes (auch verschachtelte), je Zeile einer.
    pub fn collect_texts(out: &egui::FullOutput) -> String {
        fn walk(shape: &egui::epaint::Shape, seen: &mut String) {
            match shape {
                egui::epaint::Shape::Text(t) => {
                    seen.push_str(t.galley.text());
                    seen.push('\n');
                }
                egui::epaint::Shape::Vec(v) => v.iter().for_each(|s| walk(s, seen)),
                _ => {}
            }
        }
        let mut seen = String::new();
        for clipped in &out.shapes {
            walk(&clipped.shape, &mut seen);
        }
        seen
    }

    use planora_render::StrokeVertex;

    /// Ist das Dreieck eine Fläche (alle Ecken mit `edge` 0) statt eines Linienstücks?
    fn is_fill(t: &[StrokeVertex]) -> bool {
        t.iter().all(|v| v.edge == 0.0)
    }

    /// Zahl der Flächendreiecke in der Farbe `color`.
    pub fn fill_triangles(v: &[StrokeVertex], color: egui::Color32) -> usize {
        v.chunks(3)
            .filter(|t| is_fill(t) && t[0].color == crate::sketch_view::stroke_rgba(color))
            .count()
    }

    /// Zahl der Liniendreiecke in der Farbe `color`.
    pub fn line_triangles(v: &[StrokeVertex], color: egui::Color32) -> usize {
        v.chunks(3)
            .filter(|t| !is_fill(t) && t[0].color == crate::sketch_view::stroke_rgba(color))
            .count()
    }

    /// Farben der Linienstücke als GPU-Farben (jede einmal, in der Reihenfolge des ersten
    /// Auftretens); vergleichen mit [`crate::sketch_view::stroke_rgba`].
    pub fn line_colors(v: &[StrokeVertex]) -> Vec<[f32; 4]> {
        let mut out = Vec::new();
        for t in v.chunks(3).filter(|t| !is_fill(t)) {
            let c = t[0].color;
            if !out.contains(&c) {
                out.push(c);
            }
        }
        out
    }

    /// GPU-Linien und -Flächen der geöffneten Skizze im Viewport `rect` bei 1 Pixel je Punkt.
    pub fn open_strokes(state: &crate::state::AppState, rect: egui::Rect) -> Vec<StrokeVertex> {
        let mut out = Vec::new();
        let cam = *state.camera();
        let view = crate::viewport::stroke_view(&cam, rect, 1.0);
        crate::sketch_view::open_sketch_strokes(state, &cam, &view, &mut out);
        out
    }

    /// Bildschirmlage (logische Punkte in `rect`) einer Ecke, wie die GPU sie zeichnet; zum
    /// Vergleich mit Lagen auf dem egui-Bildschirm.
    pub fn stroke_point(p: &StrokeVertex, rect: egui::Rect) -> egui::Pos2 {
        egui::pos2(
            rect.left() + (p.ndc[0] + 1.0) * 0.5 * rect.width(),
            rect.top() + (1.0 - p.ndc[1]) * 0.5 * rect.height(),
        )
    }

    /// Die Liniendreiecke als (Bildschirmecken, GPU-Farbe wie [`crate::sketch_view::stroke_rgba`]);
    /// Flächen mit `fills`.
    pub fn stroke_triangles(
        v: &[StrokeVertex],
        rect: egui::Rect,
        fills: bool,
    ) -> Vec<([egui::Pos2; 3], [f32; 4])> {
        v.chunks(3)
            .filter(|t| t.len() == 3 && (fills || !is_fill(t)))
            .map(|t| ([0, 1, 2].map(|i| stroke_point(&t[i], rect)), t[0].color))
            .collect()
    }

    /// GPU-Linien und -Flächen der fertigen Skizzen im Viewport `rect` bei 1 Pixel je Punkt.
    pub fn finished_strokes(state: &crate::state::AppState, rect: egui::Rect) -> Vec<StrokeVertex> {
        let mut out = Vec::new();
        let view = crate::viewport::stroke_view(state.camera(), rect, 1.0);
        crate::sketch_view::finished_sketch_strokes(state, &view, &mut out);
        out
    }

    /// GPU-Flächen und -Ränder der Konstruktionsebenen im Viewport `rect` bei 1 Pixel je Punkt.
    pub fn plane_strokes(state: &crate::state::AppState, rect: egui::Rect) -> Vec<StrokeVertex> {
        let mut out = Vec::new();
        let view = crate::viewport::stroke_view(state.camera(), rect, 1.0);
        crate::sketch_view::plane_strokes(state, &view, &mut out);
        out
    }

    /// GPU-Linien der Konstruktionsachsen im Viewport `rect` bei 1 Pixel je Punkt.
    pub fn axis_strokes(state: &crate::state::AppState, rect: egui::Rect) -> Vec<StrokeVertex> {
        let mut out = Vec::new();
        let view = crate::viewport::stroke_view(state.camera(), rect, 1.0);
        crate::sketch_view::construction_axis_strokes(state, &view, &mut out);
        out
    }

    /// GPU-Linien der Konstruktionspunkte im Viewport `rect` bei 1 Pixel je Punkt.
    pub fn point_strokes(state: &crate::state::AppState, rect: egui::Rect) -> Vec<StrokeVertex> {
        let mut out = Vec::new();
        let view = crate::viewport::stroke_view(state.camera(), rect, 1.0);
        crate::sketch_view::construction_point_strokes(state, state.camera(), &view, &mut out);
        out
    }

    /// GPU-Linien der Dreibeine der Benutzerkoordinatensysteme im Viewport `rect` bei 1 Pixel je
    /// Punkt.
    pub fn ucs_strokes(state: &crate::state::AppState, rect: egui::Rect) -> Vec<StrokeVertex> {
        let mut out = Vec::new();
        let view = crate::viewport::stroke_view(state.camera(), rect, 1.0);
        crate::sketch_view::ucs_strokes(state, state.camera(), &view, &mut out);
        out
    }

    /// Zahl der gezeichneten Konstruktionsebenen (je Rechteck zwei Flächendreiecke).
    pub fn plane_count(state: &crate::state::AppState, rect: egui::Rect) -> usize {
        plane_strokes(state, rect)
            .chunks(3)
            .filter(|t| is_fill(t))
            .count()
            / 2
    }
}
