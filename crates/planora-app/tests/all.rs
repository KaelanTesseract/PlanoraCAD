//! Alle Integrationstests dieses Crates in EINEM Testprogramm (schneller zu bauen und zu
//! linken). Die Dateien bleiben in `tests/`; neue Dateien mit
//! `python tools/bundle-tests.py` in die Liste unten eintragen.
//!
//! Einzelne Datei ausführen: `cargo nextest run -p planora-app -E 'test(/^datei::/)'`
//! oder `cargo test -p planora-app --test all datei::`.

// Jede Datei bindet ihre Hilfsmodule (`mod common;`) selbst ein, so wie früher als eigenes
// Programm. Gebündelt liegen sie darum mehrfach vor; das ist hier gewollt.
#![allow(clippy::duplicate_mod)]

// --- BEGIN Testliste (tools/bundle-tests.py) ---
#[path = "about_dialog.rs"]
mod about_dialog;
#[path = "access_dialog.rs"]
mod access_dialog;
#[path = "access_layers.rs"]
mod access_layers;
#[path = "addins_window.rs"]
mod addins_window;
#[path = "align_dialog.rs"]
mod align_dialog;
#[path = "analysis_undo.rs"]
mod analysis_undo;
#[path = "app_perf_timing.rs"]
mod app_perf_timing;
#[path = "appearance_dialog.rs"]
mod appearance_dialog;
#[path = "appearance_render.rs"]
mod appearance_render;
#[path = "axis_dialog.rs"]
mod axis_dialog;
#[path = "axis_state.rs"]
mod axis_state;
#[path = "axis_timing.rs"]
mod axis_timing;
#[path = "axis_use.rs"]
mod axis_use;
#[path = "background.rs"]
mod background;
#[path = "balloon_browser.rs"]
mod balloon_browser;
#[path = "balloon_tool.rs"]
mod balloon_tool;
#[path = "bedienung_timing.rs"]
mod bedienung_timing;
#[path = "beispiel_block.rs"]
mod beispiel_block;
#[path = "beispiel_flaeche.rs"]
mod beispiel_flaeche;
#[path = "beispiel_zahnrad.rs"]
mod beispiel_zahnrad;
#[path = "blend_edit.rs"]
mod blend_edit;
#[path = "blend_marks.rs"]
mod blend_marks;
#[path = "blend_state.rs"]
mod blend_state;
#[path = "blend_ui.rs"]
mod blend_ui;
#[path = "body_commands.rs"]
mod body_commands;
#[path = "body_extent.rs"]
mod body_extent;
#[path = "boolean_state.rs"]
mod boolean_state;
#[path = "boolean_ui.rs"]
mod boolean_ui;
#[path = "build_info.rs"]
mod build_info;
#[path = "camera_mode.rs"]
mod camera_mode;
#[path = "canvas_calibrate.rs"]
mod canvas_calibrate;
#[path = "canvas_drag.rs"]
mod canvas_drag;
#[path = "canvas_input.rs"]
mod canvas_input;
#[path = "canvas_perf.rs"]
mod canvas_perf;
#[path = "canvas_select.rs"]
mod canvas_select;
#[path = "canvas_store.rs"]
mod canvas_store;
#[path = "canvas_view.rs"]
mod canvas_view;
#[path = "center_of_mass.rs"]
mod center_of_mass;
#[path = "close_handling.rs"]
mod close_handling;
#[path = "comb_dialog.rs"]
mod comb_dialog;
#[path = "combine_dialog.rs"]
mod combine_dialog;
#[path = "command_box.rs"]
mod command_box;
#[path = "command_catalog.rs"]
mod command_catalog;
#[path = "construct_dialog.rs"]
mod construct_dialog;
#[path = "construction_point_sketch.rs"]
mod construction_point_sketch;
#[path = "context_menu_edges.rs"]
mod context_menu_edges;
#[path = "crash.rs"]
mod crash;
#[path = "crash_abort.rs"]
mod crash_abort;
#[path = "crash_addr.rs"]
mod crash_addr;
#[path = "crash_startup.rs"]
mod crash_startup;
#[path = "create_sketch.rs"]
mod create_sketch;
#[path = "create_sketch_keys.rs"]
mod create_sketch_keys;
#[path = "curvature_map_dialog.rs"]
mod curvature_map_dialog;
#[path = "curvature_view.rs"]
mod curvature_view;
#[path = "delete_prompt_idle.rs"]
mod delete_prompt_idle;
#[path = "detach_keys.rs"]
mod detach_keys;
#[path = "detach_panels.rs"]
mod detach_panels;
#[path = "detach_preview.rs"]
mod detach_preview;
#[path = "detach_window.rs"]
mod detach_window;
#[path = "diag.rs"]
mod diag;
#[path = "diag_steps.rs"]
mod diag_steps;
#[path = "dialog_dock_keys.rs"]
mod dialog_dock_keys;
#[path = "dialog_frame.rs"]
mod dialog_frame;
#[path = "dialogs.rs"]
mod dialogs;
#[path = "dimension_browser.rs"]
mod dimension_browser;
#[path = "dimension_dialog.rs"]
mod dimension_dialog;
#[path = "dimension_perf.rs"]
mod dimension_perf;
#[path = "dimension_state.rs"]
mod dimension_state;
#[path = "dimension_tool.rs"]
mod dimension_tool;
#[path = "dimension_view.rs"]
mod dimension_view;
#[path = "draft_assignment.rs"]
mod draft_assignment;
#[path = "draft_dialog.rs"]
mod draft_dialog;
#[path = "drawing_browser.rs"]
mod drawing_browser;
#[path = "drawing_fields.rs"]
mod drawing_fields;
#[path = "drawing_state.rs"]
mod drawing_state;
#[path = "drawing_ui.rs"]
mod drawing_ui;
#[path = "drawing_units.rs"]
mod drawing_units;
#[path = "drawings_english.rs"]
mod drawings_english;
#[path = "elliptic.rs"]
mod elliptic;
#[path = "exchange_infra.rs"]
mod exchange_infra;
#[path = "exit_during_build.rs"]
mod exit_during_build;
#[path = "export_dialog.rs"]
mod export_dialog;
#[path = "export_dimensions.rs"]
mod export_dimensions;
#[path = "export_drawing.rs"]
mod export_drawing;
#[path = "export_english.rs"]
mod export_english;
#[path = "export_language.rs"]
mod export_language;
#[path = "export_pdf.rs"]
mod export_pdf;
#[path = "export_step.rs"]
mod export_step;
#[path = "extrude_dialog.rs"]
mod extrude_dialog;
#[path = "extrude_grip.rs"]
mod extrude_grip;
#[path = "extrude_state.rs"]
mod extrude_state;
#[path = "extrude_taper.rs"]
mod extrude_taper;
#[path = "face_edit_info.rs"]
mod face_edit_info;
#[path = "face_edit_outputs.rs"]
mod face_edit_outputs;
#[path = "feature_dialog.rs"]
mod feature_dialog;
#[path = "feature_state.rs"]
mod feature_state;
#[path = "feature_tree.rs"]
mod feature_tree;
#[path = "feedback.rs"]
mod feedback;
#[path = "feedback_dialog.rs"]
mod feedback_dialog;
#[path = "feedback_shot.rs"]
mod feedback_shot;
#[path = "fenster_knoepfe.rs"]
mod fenster_knoepfe;
#[path = "fenster_nacheinander.rs"]
mod fenster_nacheinander;
#[path = "field_colors.rs"]
mod field_colors;
#[path = "file_chooser_folder.rs"]
mod file_chooser_folder;
#[path = "file_dialog_buttons.rs"]
mod file_dialog_buttons;
#[path = "file_dialog_size.rs"]
mod file_dialog_size;
#[path = "file_places.rs"]
mod file_places;
#[path = "file_places_layout.rs"]
mod file_places_layout;
#[path = "file_places_wiring.rs"]
mod file_places_wiring;
#[path = "find_in.rs"]
mod find_in;
#[path = "finished_sketch_cache.rs"]
mod finished_sketch_cache;
#[path = "finished_sketch_dimensions.rs"]
mod finished_sketch_dimensions;
#[path = "finished_sketch_pick.rs"]
mod finished_sketch_pick;
#[path = "finished_sketch_strokes.rs"]
mod finished_sketch_strokes;
#[path = "focus_guard.rs"]
mod focus_guard;
#[path = "fonts.rs"]
mod fonts;
#[path = "formula_dialogs.rs"]
mod formula_dialogs;
#[path = "formula_sketch_ui.rs"]
mod formula_sketch_ui;
#[path = "gewinde_bedienung.rs"]
mod gewinde_bedienung;
#[path = "graphit_style.rs"]
mod graphit_style;
#[path = "grip_steps.rs"]
mod grip_steps;
#[path = "hard_crash.rs"]
mod hard_crash;
#[path = "history.rs"]
mod history;
#[path = "history_bar.rs"]
mod history_bar;
#[path = "history_bar_actions.rs"]
mod history_bar_actions;
#[path = "history_bar_ui.rs"]
mod history_bar_ui;
#[path = "history_perf.rs"]
mod history_perf;
#[path = "hold_menu.rs"]
mod hold_menu;
#[path = "hole_and_moves.rs"]
mod hole_and_moves;
#[path = "hole_command.rs"]
mod hole_command;
#[path = "hole_dialog.rs"]
mod hole_dialog;
#[path = "hole_pick.rs"]
mod hole_pick;
#[path = "hole_state.rs"]
mod hole_state;
#[path = "hole_with_steps.rs"]
mod hole_with_steps;
#[path = "icons.rs"]
mod icons;
#[path = "import_dialog.rs"]
mod import_dialog;
#[path = "insert_canvas.rs"]
mod insert_canvas;
#[path = "insert_dxf.rs"]
mod insert_dxf;
#[path = "insert_place.rs"]
mod insert_place;
#[path = "insert_svg.rs"]
mod insert_svg;
#[path = "install_mode.rs"]
mod install_mode;
#[path = "interference_dialog.rs"]
mod interference_dialog;
#[path = "interference_job.rs"]
mod interference_job;
#[path = "interference_results.rs"]
mod interference_results;
#[path = "intersect.rs"]
mod intersect;
#[path = "iso_dialog.rs"]
mod iso_dialog;
#[path = "isocurve_cache.rs"]
mod isocurve_cache;
#[path = "isolate.rs"]
mod isolate;
#[path = "issue_templates.rs"]
mod issue_templates;
#[path = "keymap.rs"]
mod keymap;
#[path = "keymap_dispatch.rs"]
mod keymap_dispatch;
#[path = "keymap_model.rs"]
mod keymap_model;
#[path = "keymap_mouse.rs"]
mod keymap_mouse;
#[path = "keymap_overview.rs"]
mod keymap_overview;
#[path = "keymap_plugins.rs"]
mod keymap_plugins;
#[path = "keymap_settings.rs"]
mod keymap_settings;
#[path = "keymap_sketch_drawing.rs"]
mod keymap_sketch_drawing;
#[path = "koerper_nach_schritten.rs"]
mod koerper_nach_schritten;
#[path = "kontext_sperre.rs"]
mod kontext_sperre;
#[path = "language.rs"]
mod language;
#[path = "language_global.rs"]
mod language_global;
#[path = "local_time.rs"]
mod local_time;
#[path = "lost_projections_dialog.rs"]
mod lost_projections_dialog;
#[path = "main_window.rs"]
mod main_window;
#[path = "marking_list.rs"]
mod marking_list;
#[path = "marking_view.rs"]
mod marking_view;
#[path = "marking_wheel.rs"]
mod marking_wheel;
#[path = "material_dialog.rs"]
mod material_dialog;
#[path = "material_undo.rs"]
mod material_undo;
#[path = "measure_dialog.rs"]
mod measure_dialog;
#[path = "measure_format.rs"]
mod measure_format;
#[path = "measure_overlay.rs"]
mod measure_overlay;
#[path = "measure_sketch.rs"]
mod measure_sketch;
#[path = "measure_target.rs"]
mod measure_target;
#[path = "mesh_body_state.rs"]
mod mesh_body_state;
#[path = "mesh_body_ui.rs"]
mod mesh_body_ui;
#[path = "mesh_flow.rs"]
mod mesh_flow;
#[path = "min_radius_dialog.rs"]
mod min_radius_dialog;
#[path = "min_radius_view.rs"]
mod min_radius_view;
#[path = "modelling_english.rs"]
mod modelling_english;
#[path = "move_dialog.rs"]
mod move_dialog;
#[path = "move_edit.rs"]
mod move_edit;
#[path = "move_faces.rs"]
mod move_faces;
#[path = "move_triad.rs"]
mod move_triad;
#[path = "move_window_use.rs"]
mod move_window_use;
#[path = "named_views_ui.rs"]
mod named_views_ui;
#[path = "nav_bar.rs"]
mod nav_bar;
#[path = "nav_tools.rs"]
mod nav_tools;
#[path = "netz_nach_schritten.rs"]
mod netz_nach_schritten;
#[path = "no_hard_coded_colors.rs"]
mod no_hard_coded_colors;
#[path = "no_raw_text_edits.rs"]
mod no_raw_text_edits;
#[path = "no_raw_windows.rs"]
mod no_raw_windows;
#[path = "no_root_word.rs"]
mod no_root_word;
#[path = "nonmanifold_app.rs"]
mod nonmanifold_app;
#[path = "nurbs_app.rs"]
mod nurbs_app;
#[path = "object_visibility.rs"]
mod object_visibility;
#[path = "offset_face_dialog.rs"]
mod offset_face_dialog;
#[path = "open_sketch_strokes.rs"]
mod open_sketch_strokes;
#[path = "pane_camera_param.rs"]
mod pane_camera_param;
#[path = "parameter_state.rs"]
mod parameter_state;
#[path = "parameter_ui.rs"]
mod parameter_ui;
#[path = "parts_sheet.rs"]
mod parts_sheet;
#[path = "pattern_construct.rs"]
mod pattern_construct;
#[path = "pattern_dialog.rs"]
mod pattern_dialog;
#[path = "pattern_dialog_path.rs"]
mod pattern_dialog_path;
#[path = "pattern_features_dialog.rs"]
mod pattern_features_dialog;
#[path = "pattern_threads_dialog.rs"]
mod pattern_threads_dialog;
#[path = "plane_commands.rs"]
mod plane_commands;
#[path = "plane_dialog_sketch_refs.rs"]
mod plane_dialog_sketch_refs;
#[path = "plane_grip.rs"]
mod plane_grip;
#[path = "plane_methods.rs"]
mod plane_methods;
#[path = "plane_view.rs"]
mod plane_view;
#[path = "plugin_bodies.rs"]
mod plugin_bodies;
#[path = "plugin_canvas.rs"]
mod plugin_canvas;
#[path = "plugin_catalog.rs"]
mod plugin_catalog;
#[path = "plugin_clipboard.rs"]
mod plugin_clipboard;
#[path = "plugin_command_context.rs"]
mod plugin_command_context;
#[path = "plugin_compound.rs"]
mod plugin_compound;
#[path = "plugin_context_menu.rs"]
mod plugin_context_menu;
#[path = "plugin_contract.rs"]
mod plugin_contract;
#[path = "plugin_dev.rs"]
mod plugin_dev;
#[path = "plugin_dialog.rs"]
mod plugin_dialog;
#[path = "plugin_document.rs"]
mod plugin_document;
#[path = "plugin_environment.rs"]
mod plugin_environment;
#[path = "plugin_files.rs"]
mod plugin_files;
#[path = "plugin_jobs.rs"]
mod plugin_jobs;
#[path = "plugin_log.rs"]
mod plugin_log;
#[path = "plugin_model.rs"]
mod plugin_model;
#[path = "plugin_places.rs"]
mod plugin_places;
#[path = "plugin_publish_perf.rs"]
mod plugin_publish_perf;
#[path = "plugin_repo.rs"]
mod plugin_repo;
#[path = "plugin_save_as.rs"]
mod plugin_save_as;
#[path = "plugin_settings.rs"]
mod plugin_settings;
#[path = "plugin_status.rs"]
mod plugin_status;
#[path = "plugin_tooltip.rs"]
mod plugin_tooltip;
#[path = "plugin_tree.rs"]
mod plugin_tree;
#[path = "plugin_watch.rs"]
mod plugin_watch;
#[path = "plugin_workspace.rs"]
mod plugin_workspace;
#[path = "plugins.rs"]
mod plugins;
#[path = "plugins_language.rs"]
mod plugins_language;
#[path = "point_dialog.rs"]
mod point_dialog;
#[path = "point_state.rs"]
mod point_state;
#[path = "preselect_many.rs"]
mod preselect_many;
#[path = "press_pull.rs"]
mod press_pull;
#[path = "profile_pick.rs"]
mod profile_pick;
#[path = "profile_pick_text.rs"]
mod profile_pick_text;
#[path = "project.rs"]
mod project;
#[path = "project_actions.rs"]
mod project_actions;
#[path = "project_tiles.rs"]
mod project_tiles;
#[path = "projects_english.rs"]
mod projects_english;
#[path = "projects_menu.rs"]
mod projects_menu;
#[path = "projects_window.rs"]
mod projects_window;
#[path = "projects_window_layout.rs"]
mod projects_window_layout;
#[path = "projects_window_ui.rs"]
mod projects_window_ui;
#[path = "properties_dialog.rs"]
mod properties_dialog;
#[path = "redefine.rs"]
mod redefine;
#[path = "replace_face_dialog.rs"]
mod replace_face_dialog;
#[path = "reports_english.rs"]
mod reports_english;
#[path = "revolve_dialog.rs"]
mod revolve_dialog;
#[path = "revolve_grip.rs"]
mod revolve_grip;
#[path = "revolve_state.rs"]
mod revolve_state;
#[path = "rotate_grip_angle.rs"]
mod rotate_grip_angle;
#[path = "running_command.rs"]
mod running_command;
#[path = "save_step.rs"]
mod save_step;
#[path = "scale_dialog.rs"]
mod scale_dialog;
#[path = "scale_step.rs"]
mod scale_step;
#[path = "sdk_gleich.rs"]
mod sdk_gleich;
#[path = "section_analysis_view.rs"]
mod section_analysis_view;
#[path = "section_browser.rs"]
mod section_browser;
#[path = "section_cache.rs"]
mod section_cache;
#[path = "section_dialog.rs"]
mod section_dialog;
#[path = "section_dims.rs"]
mod section_dims;
#[path = "section_measure.rs"]
mod section_measure;
#[path = "section_tool.rs"]
mod section_tool;
#[path = "section_view.rs"]
mod section_view;
#[path = "select_boundary.rs"]
mod select_boundary;
#[path = "select_filter.rs"]
mod select_filter;
#[path = "select_gestures.rs"]
mod select_gestures;
#[path = "select_seed.rs"]
mod select_seed;
#[path = "select_tools.rs"]
mod select_tools;
#[path = "selectable.rs"]
mod selectable;
#[path = "selection_model.rs"]
mod selection_model;
#[path = "selection_sets_ui.rs"]
mod selection_sets_ui;
#[path = "selection_state.rs"]
mod selection_state;
#[path = "settings_author.rs"]
mod settings_author;
#[path = "settings_english.rs"]
mod settings_english;
#[path = "settings_help.rs"]
mod settings_help;
#[path = "settings_updates.rs"]
mod settings_updates;
#[path = "settings_window.rs"]
mod settings_window;
#[path = "shape_section.rs"]
mod shape_section;
#[path = "shape_view.rs"]
mod shape_view;
#[path = "sheet_dialog.rs"]
mod sheet_dialog;
#[path = "sheet_tool.rs"]
mod sheet_tool;
#[path = "sheet_view.rs"]
mod sheet_view;
#[path = "shell_app.rs"]
mod shell_app;
#[path = "shell_commands.rs"]
mod shell_commands;
#[path = "shell_dialog.rs"]
mod shell_dialog;
#[path = "shell_english.rs"]
mod shell_english;
#[path = "shell_info.rs"]
mod shell_info;
#[path = "shell_layout.rs"]
mod shell_layout;
#[path = "shell_outputs.rs"]
mod shell_outputs;
#[path = "shell_panels.rs"]
mod shell_panels;
#[path = "shell_preview.rs"]
mod shell_preview;
#[path = "side_field_width.rs"]
mod side_field_width;
#[path = "sketch_auto.rs"]
mod sketch_auto;
#[path = "sketch_blend_tool.rs"]
mod sketch_blend_tool;
#[path = "sketch_carried_s5.rs"]
mod sketch_carried_s5;
#[path = "sketch_centerline.rs"]
mod sketch_centerline;
#[path = "sketch_check_ui.rs"]
mod sketch_check_ui;
#[path = "sketch_clipboard.rs"]
mod sketch_clipboard;
#[path = "sketch_comb.rs"]
mod sketch_comb;
#[path = "sketch_constraint_command.rs"]
mod sketch_constraint_command;
#[path = "sketch_constraints_3d.rs"]
mod sketch_constraints_3d;
#[path = "sketch_constraints_s5.rs"]
mod sketch_constraints_s5;
#[path = "sketch_curve_drag.rs"]
mod sketch_curve_drag;
#[path = "sketch_delete_keep.rs"]
mod sketch_delete_keep;
#[path = "sketch_dialogs.rs"]
mod sketch_dialogs;
#[path = "sketch_dimension_tool.rs"]
mod sketch_dimension_tool;
#[path = "sketch_display_menu.rs"]
mod sketch_display_menu;
#[path = "sketch_display_switches.rs"]
mod sketch_display_switches;
#[path = "sketch_doc_undo.rs"]
mod sketch_doc_undo;
#[path = "sketch_draw_3d.rs"]
mod sketch_draw_3d;
#[path = "sketch_draw_timing.rs"]
mod sketch_draw_timing;
#[path = "sketch_dxf_export.rs"]
mod sketch_dxf_export;
#[path = "sketch_english.rs"]
mod sketch_english;
#[path = "sketch_features.rs"]
mod sketch_features;
#[path = "sketch_fields.rs"]
mod sketch_fields;
#[path = "sketch_fillet.rs"]
mod sketch_fillet;
#[path = "sketch_fix_toggle.rs"]
mod sketch_fix_toggle;
#[path = "sketch_flyout.rs"]
mod sketch_flyout;
#[path = "sketch_framing.rs"]
mod sketch_framing;
#[path = "sketch_free_parts.rs"]
mod sketch_free_parts;
#[path = "sketch_free_parts_view.rs"]
mod sketch_free_parts_view;
#[path = "sketch_grid.rs"]
mod sketch_grid;
#[path = "sketch_grips.rs"]
mod sketch_grips;
#[path = "sketch_groups_tree.rs"]
mod sketch_groups_tree;
#[path = "sketch_include_3d.rs"]
mod sketch_include_3d;
#[path = "sketch_inline_fields.rs"]
mod sketch_inline_fields;
#[path = "sketch_input.rs"]
mod sketch_input;
#[path = "sketch_isoparametric.rs"]
mod sketch_isoparametric;
#[path = "sketch_kinds.rs"]
mod sketch_kinds;
#[path = "sketch_kinds_arc.rs"]
mod sketch_kinds_arc;
#[path = "sketch_kinds_polygon.rs"]
mod sketch_kinds_polygon;
#[path = "sketch_kinds_rect_circle.rs"]
mod sketch_kinds_rect_circle;
#[path = "sketch_kinds_slot.rs"]
mod sketch_kinds_slot;
#[path = "sketch_labels.rs"]
mod sketch_labels;
#[path = "sketch_line_arc.rs"]
mod sketch_line_arc;
#[path = "sketch_look_at.rs"]
mod sketch_look_at;
#[path = "sketch_midpoint_line.rs"]
mod sketch_midpoint_line;
#[path = "sketch_modify_tools.rs"]
mod sketch_modify_tools;
#[path = "sketch_move_3d.rs"]
mod sketch_move_3d;
#[path = "sketch_move_copy.rs"]
mod sketch_move_copy;
#[path = "sketch_offset.rs"]
mod sketch_offset;
#[path = "sketch_pattern_circular.rs"]
mod sketch_pattern_circular;
#[path = "sketch_pattern_path.rs"]
mod sketch_pattern_path;
#[path = "sketch_pattern_reason.rs"]
mod sketch_pattern_reason;
#[path = "sketch_pattern_rect.rs"]
mod sketch_pattern_rect;
#[path = "sketch_projection_s6.rs"]
mod sketch_projection_s6;
#[path = "sketch_s5_commands.rs"]
mod sketch_s5_commands;
#[path = "sketch_scale.rs"]
mod sketch_scale;
#[path = "sketch_select.rs"]
mod sketch_select;
#[path = "sketch_slice.rs"]
mod sketch_slice;
#[path = "sketch_snap.rs"]
mod sketch_snap;
#[path = "sketch_snap_perf.rs"]
mod sketch_snap_perf;
#[path = "sketch_splines_handles.rs"]
mod sketch_splines_handles;
#[path = "sketch_splines_tools.rs"]
mod sketch_splines_tools;
#[path = "sketch_spun_profile.rs"]
mod sketch_spun_profile;
#[path = "sketch_state.rs"]
mod sketch_state;
#[path = "sketch_text_dependents.rs"]
mod sketch_text_dependents;
#[path = "sketch_text_edit.rs"]
mod sketch_text_edit;
#[path = "sketch_text_formula.rs"]
mod sketch_text_formula;
#[path = "sketch_text_load.rs"]
mod sketch_text_load;
#[path = "sketch_text_params.rs"]
mod sketch_text_params;
#[path = "sketch_text_rotate.rs"]
mod sketch_text_rotate;
#[path = "sketch_text_selection_perf.rs"]
mod sketch_text_selection_perf;
#[path = "sketch_text_tool.rs"]
mod sketch_text_tool;
#[path = "sketch_triad.rs"]
mod sketch_triad;
#[path = "sketch_trim.rs"]
mod sketch_trim;
#[path = "sketch_ui.rs"]
mod sketch_ui;
#[path = "sketch_under_list.rs"]
mod sketch_under_list;
#[path = "sketch_view.rs"]
mod sketch_view;
#[path = "sketch_view_3d.rs"]
mod sketch_view_3d;
#[path = "snap_timing.rs"]
mod snap_timing;
#[path = "split_dialogs.rs"]
mod split_dialogs;
#[path = "state.rs"]
mod state;
#[path = "step_import_ui.rs"]
mod step_import_ui;
#[path = "step_state.rs"]
mod step_state;
#[path = "stroke_timing.rs"]
mod stroke_timing;
#[path = "surface_project_dialog.rs"]
mod surface_project_dialog;
#[path = "tabs_ui.rs"]
mod tabs_ui;
#[path = "taper_dialog.rs"]
mod taper_dialog;
#[path = "theme.rs"]
mod theme;
#[path = "theme_persist.rs"]
mod theme_persist;
#[path = "thread_command.rs"]
mod thread_command;
#[path = "thread_dialog.rs"]
mod thread_dialog;
#[path = "thread_strokes.rs"]
mod thread_strokes;
#[path = "thumbnail_cache.rs"]
mod thumbnail_cache;
#[path = "thumbnail_files.rs"]
mod thumbnail_files;
#[path = "thumbnail_render.rs"]
mod thumbnail_render;
#[path = "thumbnail_worker.rs"]
mod thumbnail_worker;
#[path = "timeline_drag.rs"]
mod timeline_drag;
#[path = "timeline_edit.rs"]
mod timeline_edit;
#[path = "timeline_groups_ui.rs"]
mod timeline_groups_ui;
#[path = "timeline_no_lock.rs"]
mod timeline_no_lock;
#[path = "timeline_open.rs"]
mod timeline_open;
#[path = "timeline_select.rs"]
mod timeline_select;
#[path = "transparency.rs"]
mod transparency;
#[path = "tree_ui.rs"]
mod tree_ui;
#[path = "ucs_bedienung.rs"]
mod ucs_bedienung;
#[path = "ucs_dialog.rs"]
mod ucs_dialog;
#[path = "ucs_grip.rs"]
mod ucs_grip;
#[path = "ucs_state.rs"]
mod ucs_state;
#[path = "ucs_use.rs"]
mod ucs_use;
#[path = "undo_buttons.rs"]
mod undo_buttons;
#[path = "undo_flow.rs"]
mod undo_flow;
#[path = "undo_keys.rs"]
mod undo_keys;
#[path = "undo_labels.rs"]
mod undo_labels;
#[path = "undo_menu.rs"]
mod undo_menu;
#[path = "undo_sketch.rs"]
mod undo_sketch;
#[path = "undo_state.rs"]
mod undo_state;
#[path = "units_display_ui.rs"]
mod units_display_ui;
#[path = "units_formula_ui.rs"]
mod units_formula_ui;
#[path = "units_settings.rs"]
mod units_settings;
#[path = "update_check.rs"]
mod update_check;
#[path = "update_dialog.rs"]
mod update_dialog;
#[path = "update_install.rs"]
mod update_install;
#[path = "versions_ui.rs"]
mod versions_ui;
#[path = "view_commands.rs"]
mod view_commands;
#[path = "view_cube.rs"]
mod view_cube;
#[path = "view_panes.rs"]
mod view_panes;
#[path = "view_panes_timing.rs"]
mod view_panes_timing;
#[path = "viewport_shell.rs"]
mod viewport_shell;
#[path = "visibility.rs"]
mod visibility;
#[path = "visual_style.rs"]
mod visual_style;
#[path = "vorschau_am_gewinde.rs"]
mod vorschau_am_gewinde;
#[path = "wide_dialogs.rs"]
mod wide_dialogs;
#[path = "window_escape.rs"]
mod window_escape;
#[path = "window_pairs.rs"]
mod window_pairs;
#[path = "window_select.rs"]
mod window_select;
#[path = "window_select_ortho.rs"]
mod window_select_ortho;
#[path = "window_target.rs"]
mod window_target;
#[path = "workspace.rs"]
mod workspace;
#[path = "zebra_dialog.rs"]
mod zebra_dialog;
#[path = "zebra_view.rs"]
mod zebra_view;
#[path = "zip_store.rs"]
mod zip_store;
// --- END Testliste ---

/// Schlägt fehl, wenn eine Datei in `tests/` nicht in der Liste oben steht (sie liefe sonst
/// nie). Abhilfe: `python tools/bundle-tests.py`.
#[test]
fn all_test_files_are_listed() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let listed = include_str!("all.rs");
    let mut missing = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        let stem = path.file_stem().unwrap().to_str().unwrap().to_owned();
        if stem == "all" {
            continue;
        }
        let own_allocator = std::fs::read_to_string(&path)
            .unwrap()
            .contains("#[global_allocator]");
        if !own_allocator && !listed.contains(&format!("mod {stem};")) {
            missing.push(stem);
        }
    }
    assert!(
        missing.is_empty(),
        "nicht in tests/all.rs eingetragen: {missing:?} - bitte `python tools/bundle-tests.py`"
    );
}
