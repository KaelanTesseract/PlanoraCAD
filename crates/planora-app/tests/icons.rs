use egui::{Color32, Rect, Shape, pos2, vec2};
use planora_app::icons::{self, ALL, HAND_DRAWN, Icon};
use planora_app::state::BodyKind;
use planora_app::{fonts, theme};
use planora_drawing::dimension::DimKind;

/// Hat die Schrift in ihrer Zeichentabelle einen Eintrag für `c`? (Wie in tests/fonts.rs: die
/// egui-Abfrage `has_glyph` ist hier nicht verlässlich.)
fn font_has_char(bytes: &[u8], c: char) -> bool {
    use skrifa::MetadataProvider;
    skrifa::FontRef::new(bytes)
        .expect("gültige Schriftdatei")
        .charmap()
        .map(c)
        .is_some()
}

fn icon_font_bytes() -> Vec<u8> {
    let defs = fonts::definitions();
    let chain = &defs.families[&fonts::icons()];
    assert_eq!(chain.len(), 1, "Symbolfamilie hat genau eine Schrift");
    (*defs.font_data[&chain[0]].font).as_ref().to_vec()
}

#[test]
fn every_icon_has_a_glyph_in_the_icon_font() {
    let bytes = icon_font_bytes();
    assert!(ALL.len() >= 50, "zu wenige Symbole: {}", ALL.len());
    for &icon in ALL {
        let c = icons::glyph(icon);
        assert!(
            ('\u{E000}'..='\u{F8FF}').contains(&c),
            "{icon:?}: {c:?} liegt nicht im privaten Bereich"
        );
        assert!(
            font_has_char(&bytes, c),
            "{icon:?}: {c:?} fehlt in Phosphor-Light.ttf"
        );
    }
}

#[test]
fn glyphs_are_unique() {
    let mut seen = std::collections::BTreeMap::new();
    for &icon in ALL {
        if let Some(other) = seen.insert(icons::glyph(icon), icon) {
            panic!("{icon:?} und {other:?} teilen {:?}", icons::glyph(icon));
        }
    }
}

#[test]
fn every_icon_is_listed_once_in_all() {
    let mut names = std::collections::BTreeSet::new();
    for &icon in ALL {
        assert!(names.insert(format!("{icon:?}")), "{icon:?} doppelt in ALL");
        assert!(!icons::phosphor_name(icon).is_empty());
    }
}

/// Die Codepunkte stammen aus der mitgelieferten CSS-Datei, nicht aus dem Gedächtnis: Zu jedem
/// Symbol steht der Phosphor-Name in der Tabelle, und die CSS-Datei muss dafür denselben
/// Codepunkt liefern.
#[test]
fn glyphs_match_the_phosphor_stylesheet() {
    let css = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets/fonts/Phosphor-Light-style.css"),
    )
    .unwrap();
    let marker = "content: \"\\";
    for &icon in ALL {
        let name = icons::phosphor_name(icon);
        let rule = format!(".ph-light.ph-{name}:before");
        let at = css
            .find(&rule)
            .unwrap_or_else(|| panic!("{icon:?}: {name} nicht in der CSS-Datei"));
        let rest = &css[at..];
        let start = rest.find(marker).expect("content") + marker.len();
        let hex: String = rest[start..]
            .chars()
            .take_while(char::is_ascii_hexdigit)
            .collect();
        let code = u32::from_str_radix(&hex, 16).unwrap();
        assert_eq!(
            icons::glyph(icon) as u32,
            code,
            "{icon:?} ({name}): falscher Codepunkt"
        );
    }
}

fn section_text(job: &egui::text::LayoutJob, i: usize) -> &str {
    let r = &job.sections[i].byte_range;
    &job.text[r.start.0..r.end.0]
}

#[test]
fn icon_label_text_contains_the_label() {
    let w = icons::label(Icon::New, "Neu");
    let egui::WidgetText::LayoutJob(job) = &w else {
        panic!("label liefert einen LayoutJob");
    };
    assert!(job.text.contains("Neu"), "{:?}", job.text);
    assert_eq!(job.sections.len(), 2);
    let glyph = section_text(job, 0);
    assert_eq!(glyph, icons::glyph(Icon::New).to_string());
    let icon_fmt = &job.sections[0].format;
    assert_eq!(icon_fmt.font_id.size, 16.0);
    assert_eq!(icon_fmt.font_id.family, fonts::icons());
    // Abstand 8 px zwischen Symbol und Text
    assert_eq!(job.sections[1].leading_space, 8.0);
    assert_eq!(section_text(job, 1), "Neu");
}

#[test]
fn icon_text_uses_the_icon_family() {
    let t = icons::text(Icon::Save, 14.0, Color32::RED);
    assert_eq!(t.text(), icons::glyph(Icon::Save).to_string());
    let w: egui::WidgetText = t.into();
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut o = ctx.run_ui(egui::RawInput::default(), |ui| {
        let galley = w
            .clone()
            .into_galley(ui, None, f32::INFINITY, egui::TextStyle::Button);
        let fmt = &galley.job.sections[0].format;
        assert_eq!(fmt.font_id.family, fonts::icons());
        assert_eq!(fmt.font_id.size, 14.0);
        assert_eq!(fmt.color, Color32::RED);
    });
    o.textures_delta.clear();
}

/// Alle Strichbreiten, die ein Zeichenaufruf erzeugt (Linien, Pfade, Rechtecke, Kreise,
/// Ellipsen; gefüllte Punkte ohne Strich zählen nicht).
fn widths(paint: impl Fn(&egui::Painter, Rect)) -> Vec<f32> {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut out = Vec::new();
    let mut o = ctx.run_ui(egui::RawInput::default(), |ui| {
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(16.0, 16.0));
        paint(ui.painter(), rect);
    });
    o.textures_delta.clear();
    fn walk(s: &Shape, out: &mut Vec<f32>) {
        match s {
            Shape::LineSegment { stroke, .. } => out.push(stroke.width),
            Shape::Path(p) => out.push(p.stroke.width),
            Shape::Rect(r) => out.push(r.stroke.width),
            Shape::Circle(c) => out.push(c.stroke.width),
            Shape::Ellipse(e) => out.push(e.stroke.width),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            _ => {}
        }
    }
    for c in &o.shapes {
        walk(&c.shape, &mut out);
    }
    out.retain(|w| *w > 0.0);
    out
}

#[test]
fn hand_drawn_icons_use_theme_stroke() {
    for dark in [true, false] {
        for active in [false, true] {
            let color = icons::stroke_color(dark, active);
            let p = theme::palette(dark);
            assert_eq!(
                color,
                if active {
                    p.text_primary
                } else {
                    p.text_secondary
                }
            );
        }
    }
    let color = icons::stroke_color(true, false);
    for kind in [
        BodyKind::Box,
        BodyKind::Cylinder,
        BodyKind::Sphere,
        BodyKind::Cone,
        BodyKind::Extrusion,
        BodyKind::Revolution,
        BodyKind::Combined,
        BodyKind::Mesh,
    ] {
        let w = widths(|p, r| icons::paint_body_icon(p, r, kind, color));
        assert!(!w.is_empty(), "{kind:?} zeichnet nichts");
        assert!(w.iter().all(|w| *w == 1.5), "{kind:?}: {w:?}");
    }
    assert_eq!(icons::STROKE_WIDTH, 1.5);
}

#[test]
fn every_hand_drawn_icon_draws_with_the_theme_width() {
    let color = icons::stroke_color(false, true);
    let mut all: Vec<(String, Vec<f32>)> = vec![
        (
            "sketch".into(),
            widths(|p, r| icons::paint_sketch_icon(p, r, color)),
        ),
        (
            "drawing".into(),
            widths(|p, r| icons::paint_drawing_icon(p, r, color)),
        ),
        (
            "view".into(),
            widths(|p, r| icons::paint_view_icon(p, r, color)),
        ),
    ];
    // TP 5a (Handtest D4): die Symbole der Auswahllisten von „Extrudieren“.
    for e in icons::ExtrudeIcon::ALL {
        all.push((
            format!("{e:?}"),
            widths(|p, r| icons::paint_source(p, r, icons::IconSource::Extrude(e), color)),
        ));
    }
    // TP 11: die Symbole der Auswahllisten von „Bohrung“.
    for h in icons::HoleIcon::ALL {
        all.push((
            format!("{h:?}"),
            widths(|p, r| icons::paint_source(p, r, icons::IconSource::Hole(h), color)),
        ));
    }
    // Skizzen 6: die Konstruktionsebene und die fünf Befehle des Menüs „Konstruieren“.
    for cmd in planora_app::plane_dialog::PlaneCommand::ALL {
        all.push((
            format!("{cmd:?}"),
            widths(|p, r| icons::paint_source(p, r, icons::IconSource::Plane(cmd), color)),
        ));
    }
    // TP 7 E2: die sechs Punktmethoden des Menüs „Konstruieren“.
    for cmd in planora_app::point_info::PointCommand::ALL {
        all.push((
            format!("{cmd:?}"),
            widths(|p, r| icons::paint_source(p, r, icons::IconSource::PointMethod(cmd), color)),
        ));
    }
    // TP 7 E3: der Befehl „Benutzerkoordinatensystem (BKS)“.
    all.push((
        "UcsCommand".into(),
        widths(|p, r| icons::paint_source(p, r, icons::IconSource::Ucs, color)),
    ));
    // TP 7 E3: die sieben Kinder des BKS.
    for part in planora_feature::UcsPart::ALL {
        let fi = icons::FeatureIcon::UcsPart(part);
        all.push((
            format!("{fi:?}"),
            widths(|p, r| icons::paint_feature_icon(p, r, fi, color)),
        ));
    }
    for fi in [
        icons::FeatureIcon::Sketch,
        icons::FeatureIcon::Move,
        icons::FeatureIcon::Scale,
        icons::FeatureIcon::Hole,
        icons::FeatureIcon::Thread,
        icons::FeatureIcon::Blend,
        icons::FeatureIcon::Chamfer,
        icons::FeatureIcon::Shell,
        icons::FeatureIcon::OffsetFaces,
        icons::FeatureIcon::ReplaceFaces,
        icons::FeatureIcon::Plane,
        icons::FeatureIcon::Axis,
        icons::FeatureIcon::Point,
        icons::FeatureIcon::Ucs,
    ] {
        all.push((
            format!("{fi:?}"),
            widths(|p, r| icons::paint_feature_icon(p, r, fi, color)),
        ));
    }
    for k in [
        DimKind::Horizontal,
        DimKind::Vertical,
        DimKind::Aligned,
        DimKind::Diameter,
        DimKind::Radius,
        DimKind::Angle,
    ] {
        all.push((
            format!("{k:?}"),
            widths(|p, r| icons::paint_dimension_icon(k)(p, r, color)),
        ));
    }
    assert!(!HAND_DRAWN.is_empty());
    for &h in HAND_DRAWN {
        all.push((
            format!("{h:?}"),
            widths(|p, r| icons::paint_hand_icon(p, r, h, color)),
        ));
    }
    for (name, w) in all {
        assert!(!w.is_empty(), "{name} zeichnet nichts");
        // Die sieben Flächenanalysen zeichnen die Zeilensymbole der Fenstermodule (eigene
        // Farben, Strichbreite nach Größe); ihr Bild prüft `inspect_menu_icon_matches_browser_row`.
        if matches!(
            name.as_str(),
            "Zebra"
                | "CurvatureMap"
                | "MinRadius"
                | "Draft"
                | "Accessibility"
                | "Isocurves"
                | "CurvatureComb"
        ) {
            continue;
        }
        assert!(
            w.contains(&1.5),
            "{name}: keine Linie der Breite 1,5: {w:?}"
        );
        // Feinere Hilfslinien (1,0) sind erlaubt, alles andere nicht.
        assert!(w.iter().all(|w| *w == 1.5 || *w == 1.0), "{name}: {w:?}");
    }
}

/// Handtest Skizzen 6: Projizieren, Schneiden und Silhouette haben im Klappmenü je ein eigenes
/// Symbol; Projizieren behält das des Leistenknopfs.
#[test]
fn project_intersect_and_silhouette_have_their_own_icons() {
    use icons::IconSource;
    use planora_app::sketch_kinds::ToolKind;
    use planora_app::sketch_state::Tool;
    let [p, i, s] =
        [ToolKind::Project, ToolKind::Intersect, ToolKind::Silhouette].map(icons::sketch_kind_icon);
    assert_eq!(p, icons::sketch_tool_icon(Tool::ProjectEdge));
    assert_ne!(p, i);
    assert_ne!(p, s);
    assert_ne!(i, s);
    for src in [i, s] {
        let IconSource::Hand(h) = src else {
            panic!("selbst gezeichnet erwartet: {src:?}");
        };
        assert!(HAND_DRAWN.contains(&h), "{h:?} fehlt in HAND_DRAWN");
    }
}

/// Skizzen 7: Spline mit Kontrollpunkten und Kegelschnitt haben je ein eigenes gezeichnetes Symbol;
/// der Spline durch Stützpunkte behält das des Leistenknopfs.
#[test]
fn new_icons_are_hand_drawn() {
    use icons::{HandIcon, IconSource};
    use planora_app::sketch_kinds::ToolKind;
    use planora_app::sketch_state::Tool;
    assert_eq!(
        icons::sketch_kind_icon(ToolKind::SplineFit),
        icons::sketch_tool_icon(Tool::Spline)
    );
    assert_eq!(
        icons::sketch_kind_icon(ToolKind::SplineControl),
        IconSource::Hand(HandIcon::SketchSplineControl)
    );
    assert_eq!(
        icons::sketch_kind_icon(ToolKind::Conic),
        IconSource::Hand(HandIcon::SketchConic)
    );
    for h in [HandIcon::SketchSplineControl, HandIcon::SketchConic] {
        assert!(HAND_DRAWN.contains(&h), "{h:?} fehlt in HAND_DRAWN");
    }
}

#[test]
fn every_sketch_tool_and_action_has_an_icon_source() {
    use icons::IconSource;
    use planora_app::sketch_panel::{ACTIONS, tools};
    // Skizzen 4: Rundung, Versatz, Verschieben/Kopieren und Maßstab kamen dazu.
    assert_eq!(
        tools().len(),
        18 + 2,
        "Skizzen 5: Muster und Skizzenbemaßung"
    );
    // Skizzen 5: Konzentrisch, Kollinear und Glatt kamen dazu.
    assert_eq!(ACTIONS.len(), 19);
    let mut sources = Vec::new();
    for (tool, ..) in tools() {
        sources.push((format!("{tool:?}"), icons::sketch_tool_icon(tool)));
    }
    for action in ACTIONS {
        sources.push((format!("{action:?}"), icons::sketch_action_icon(action)));
    }
    for (i, (name, src)) in sources.iter().enumerate() {
        for (other, o) in &sources[..i] {
            assert_ne!(src, o, "{name} und {other} haben dasselbe Symbol");
        }
    }
    for (name, src) in sources {
        match src {
            IconSource::Font(i) => assert!(ALL.contains(&i), "{name}: {i:?} nicht in ALL"),
            IconSource::Hand(h) => assert!(HAND_DRAWN.contains(&h), "{name}: {h:?}"),
            // Skizzen 6: die Symbole des Menüs „Konstruieren“ sind selbst gezeichnet.
            IconSource::Feature(_)
            | IconSource::Body(_)
            | IconSource::Dimension(_)
            | IconSource::Plane(_)
            | IconSource::Axis
            | IconSource::PointMethod(_)
            | IconSource::Ucs
            | IconSource::Extrude(_)
            | IconSource::Hole(_) => {}
        }
    }
    // Kegel: wie im Feature-Baum gezeichnet
    assert_eq!(
        icons::body_icon(BodyKind::Cone),
        IconSource::Body(BodyKind::Cone)
    );
    assert_eq!(icons::body_icon(BodyKind::Box), IconSource::Font(Icon::Box));
}

#[test]
fn source_button_draws_font_and_hand_icons() {
    use icons::IconSource;
    for src in [
        IconSource::Font(Icon::New),
        IconSource::Hand(icons::HandIcon::Arc),
        IconSource::Body(BodyKind::Cone),
        IconSource::Dimension(DimKind::Radius),
    ] {
        let ctx = egui::Context::default();
        ctx.set_fonts(fonts::definitions());
        let mut width = 0.0;
        let mut o = ctx.run_ui(egui::RawInput::default(), |ui| {
            width = icons::source_button(ui, src, "Text", true, false)
                .rect
                .width();
        });
        o.textures_delta.clear();
        assert!(width > 16.0 + 8.0, "{src:?}: {width}");
        assert!(!o.shapes.is_empty());
    }
}

/// Gemalte Linienzüge (Punkte, Breite) eines Feature-Symbols; `arc` = Anzahl der Zwischenpunkte.
fn painted_paths(icon: icons::FeatureIcon) -> Vec<(Vec<egui::Pos2>, f32)> {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let color = icons::stroke_color(false, true);
    let mut o = ctx.run_ui(egui::RawInput::default(), |ui| {
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(16.0, 16.0));
        icons::paint_feature_icon(ui.painter(), rect, icon, color);
    });
    o.textures_delta.clear();
    let mut out = Vec::new();
    for c in &o.shapes {
        if let Shape::Path(p) = &c.shape {
            out.push((p.points.clone(), p.stroke.width));
        }
    }
    out
}

#[test]
fn chamfer_icon_uses_theme_stroke_and_differs_from_blend() {
    let chamfer = painted_paths(icons::FeatureIcon::Chamfer);
    let blend = painted_paths(icons::FeatureIcon::Blend);
    assert_eq!(chamfer.len(), 1);
    assert_eq!(blend.len(), 1);
    assert_eq!(chamfer[0].1, 1.5);
    // Fase: Winkel mit gerader Schräge (4 Punkte), Verrunden: Bogen aus vielen Punkten.
    assert_eq!(chamfer[0].0.len(), 4);
    assert!(blend[0].0.len() > 4);
    // Die Schräge ist gerade und diagonal.
    let (a, b) = (chamfer[0].0[1], chamfer[0].0[2]);
    assert!((b.x - a.x).abs() > 1.0 && (b.y - a.y).abs() > 1.0);
    assert!(((b.x - a.x).abs() - (b.y - a.y).abs()).abs() < 1e-3);
}

#[test]
fn blend_entries_use_chamfer_for_fase() {
    assert_eq!(
        icons::FeatureIcon::for_blend(true),
        icons::FeatureIcon::Chamfer
    );
    assert_eq!(
        icons::FeatureIcon::for_blend(false),
        icons::FeatureIcon::Blend
    );
    // Menü und Befehlsfeld beziehen beide Einträge aus `blend_entries`.
    let entries = icons::blend_entries();
    assert_eq!(entries[0].0, "Verrunden …");
    assert_eq!(entries[1].0, "Fase …");
    for (_, source, chamfer) in entries.iter().cloned() {
        assert_eq!(
            source,
            icons::IconSource::Feature(icons::FeatureIcon::for_blend(chamfer))
        );
    }
    assert!(!entries[0].2 && entries[1].2);
}

#[test]
fn tree_row_icon_for_chamfer_feature() {
    use planora_feature::{BlendArt, BodyRef, FeatureId, FeatureKind};
    let kind = |art| FeatureKind::Verrunden {
        body: BodyRef {
            feature: FeatureId(1),
            index: 0,
        },
        edges: Vec::new(),
        art,
        tangentenkette: true,
    };
    assert_eq!(
        icons::FeatureIcon::of(&kind(BlendArt::FaseGleich { abstand: 1.0 })),
        icons::FeatureIcon::Chamfer
    );
    assert_eq!(
        icons::FeatureIcon::of(&kind(BlendArt::Rundung { radius: 1.0 })),
        icons::FeatureIcon::Blend
    );
}

/// Werkzeug „Position“ (Stückliste, Aufgabe 7): eigenes Zeichen der Symbolschrift.
#[test]
fn position_tool_has_its_own_glyph() {
    assert!(ALL.contains(&Icon::PositionTool));
    assert_eq!(
        icons::phosphor_name(Icon::PositionTool),
        "number-circle-one"
    );
    assert_eq!(icons::glyph(Icon::PositionTool), '\u{e36a}');
}

/// Werkzeug „Schnitt“ (Schnittansichten, Aufgabe 9): Schere der Symbolschrift.
#[test]
fn section_tool_has_its_own_glyph() {
    assert!(ALL.contains(&Icon::SectionTool));
    assert_eq!(icons::phosphor_name(Icon::SectionTool), "scissors");
    assert_eq!(icons::glyph(Icon::SectionTool), '\u{eae0}');
}

/// P1-2: „Auswahl neu“ im Fenster „Messen“ hat ein eigenes gezeichnetes Neustart-Symbol statt des
/// Wiederholen-Symbols; es zeichnet anders als jedes andere gezeichnete Symbol.
#[test]
fn restart_has_its_own_icon() {
    use icons::{HandIcon, IconSource};
    assert!(HAND_DRAWN.contains(&HandIcon::RestartSelection));
    let source = planora_app::measure_dialog::restart_icon();
    assert_eq!(source, IconSource::Hand(HandIcon::RestartSelection));
    assert_ne!(source, IconSource::Font(Icon::Redo));
    let color = icons::stroke_color(false, true);
    let shapes = |h: HandIcon| {
        let ctx = egui::Context::default();
        let mut o = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(16.0, 16.0));
            icons::paint_hand_icon(ui.painter(), rect, h, color);
        });
        o.textures_delta.clear();
        format!(
            "{:?}",
            o.shapes.iter().map(|c| &c.shape).collect::<Vec<_>>()
        )
    };
    let own = shapes(HandIcon::RestartSelection);
    for &h in HAND_DRAWN {
        if h != HandIcon::RestartSelection {
            assert_ne!(shapes(h), own, "{h:?} zeichnet dasselbe");
        }
    }
}

/// P1-14: „Prüfen → Schwerpunkt“ hat ein eigenes gezeichnetes Symbol, nicht das Messen-Symbol.
#[test]
fn center_of_mass_has_its_own_icon() {
    use icons::{HandIcon, IconSource};
    assert!(HAND_DRAWN.contains(&HandIcon::CenterOfMass));
    let source = planora_app::center_of_mass::menu_icon();
    assert_eq!(source, IconSource::Hand(HandIcon::CenterOfMass));
    assert_ne!(source, IconSource::Font(Icon::Distance));
    let color = icons::stroke_color(false, true);
    let shapes = |h: HandIcon| {
        let ctx = egui::Context::default();
        let mut o = ctx.run_ui(egui::RawInput::default(), |ui| {
            let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(16.0, 16.0));
            icons::paint_hand_icon(ui.painter(), rect, h, color);
        });
        o.textures_delta.clear();
        format!(
            "{:?}",
            o.shapes.iter().map(|c| &c.shape).collect::<Vec<_>>()
        )
    };
    let own = shapes(HandIcon::CenterOfMass);
    for &h in HAND_DRAWN {
        if h != HandIcon::CenterOfMass {
            assert_ne!(shapes(h), own, "{h:?} draws the same");
        }
    }
}

/// Die sieben Flächenanalysen im Menü „Prüfen“: Symbol je Modul, mit Menü- und Zeilenvariante.
fn inspect_menu_sources() -> Vec<(&'static str, icons::IconSource)> {
    vec![
        ("zebra", planora_app::zebra_dialog::menu_icon()),
        ("curvature", planora_app::curvature_map_dialog::menu_icon()),
        ("min_radius", planora_app::min_radius_dialog::menu_icon()),
        ("draft", planora_app::draft_dialog::menu_icon()),
        ("access", planora_app::access_dialog::menu_icon()),
        ("iso", planora_app::iso_dialog::menu_icon()),
        ("comb", planora_app::comb_dialog::menu_icon()),
    ]
}

#[test]
fn inspect_menu_entries_have_their_own_icons() {
    use icons::IconSource;
    let sources = inspect_menu_sources();
    for (i, (name, src)) in sources.iter().enumerate() {
        assert_ne!(
            *src,
            IconSource::Font(Icon::Distance),
            "{name} uses Distance"
        );
        match src {
            IconSource::Hand(h) => {
                assert!(HAND_DRAWN.contains(h), "{name}: {h:?} not in HAND_DRAWN")
            }
            other => panic!("{name}: expected a hand icon, got {other:?}"),
        }
        for (other, o) in &sources[..i] {
            assert_ne!(src, o, "{name} and {other} share an icon");
        }
    }
}

#[test]
fn inspect_menu_icon_matches_browser_row() {
    type RowGlyph = fn(&egui::Painter, Rect, bool);
    let rows: [(&str, RowGlyph); 7] = [
        ("zebra", planora_app::zebra_dialog::paint_row_glyph),
        (
            "curvature",
            planora_app::curvature_map_dialog::paint_row_glyph,
        ),
        (
            "min_radius",
            planora_app::min_radius_dialog::paint_row_glyph,
        ),
        ("draft", planora_app::draft_dialog::paint_row_glyph),
        ("access", planora_app::access_dialog::paint_row_glyph),
        ("iso", planora_app::iso_dialog::paint_row_glyph),
        ("comb", planora_app::comb_dialog::paint_row_glyph),
    ];
    let sources = inspect_menu_sources();
    for dark in [false, true] {
        let color = icons::stroke_color(dark, true);
        for ((name, row), (_, src)) in rows.iter().zip(&sources) {
            let paint = |f: &dyn Fn(&egui::Painter, Rect)| {
                let ctx = egui::Context::default();
                let mut o = ctx.run_ui(egui::RawInput::default(), |ui| {
                    let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(16.0, 16.0));
                    f(ui.painter(), rect);
                });
                o.textures_delta.clear();
                format!(
                    "{:?}",
                    o.shapes.iter().map(|c| &c.shape).collect::<Vec<_>>()
                )
            };
            let menu = paint(&|p, r| icons::paint_source(p, r, *src, color));
            let browser = paint(&|p, r| row(p, r, dark));
            assert_eq!(menu, browser, "{name} (dark={dark}) differs from its row");
        }
    }
}

/// Alle Formen eines Symbols (Art, Punkte, Strichbreite), zum Vergleich zweier Symbole.
fn painted_shapes(paint: impl Fn(&egui::Painter, Rect)) -> String {
    let ctx = egui::Context::default();
    ctx.set_fonts(fonts::definitions());
    let mut o = ctx.run_ui(egui::RawInput::default(), |ui| {
        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(16.0, 16.0));
        paint(ui.painter(), rect);
    });
    o.textures_delta.clear();
    o.shapes
        .iter()
        .map(|c| format!("{:?}", c.shape))
        .collect::<Vec<_>>()
        .join("|")
}

/// TP 7 E3: Das Benutzerkoordinatensystem hat eigene Symbole für Befehl, Feature (Baum und
/// Zeitachse) und seine sieben Kinder; keins gleicht einem anderen oder dem Punkt, der Achse oder
/// der Ebene.
#[test]
fn ucs_command_feature_and_children_have_their_own_icons() {
    use icons::{FeatureIcon, IconSource};
    use planora_feature::{FeatureKind, SnapRef, UcsFeature, planes::PointRef};
    let color = icons::stroke_color(false, true);
    let kind = FeatureKind::Ucs(UcsFeature::new(SnapRef::Point(PointRef::Origin)));
    assert_eq!(FeatureIcon::of(&kind), FeatureIcon::Ucs);
    let mut all: Vec<(String, String)> = vec![
        (
            "Befehl".into(),
            painted_shapes(|p, r| icons::paint_source(p, r, IconSource::Ucs, color)),
        ),
        (
            "Feature".into(),
            painted_shapes(|p, r| icons::paint_feature_icon(p, r, FeatureIcon::Ucs, color)),
        ),
    ];
    for part in planora_feature::UcsPart::ALL {
        all.push((
            format!("{part:?}"),
            painted_shapes(|p, r| {
                icons::paint_feature_icon(p, r, FeatureIcon::UcsPart(part), color)
            }),
        ));
    }
    for fi in [FeatureIcon::Point, FeatureIcon::Axis, FeatureIcon::Plane] {
        all.push((
            format!("{fi:?}"),
            painted_shapes(|p, r| icons::paint_feature_icon(p, r, fi, color)),
        ));
    }
    for (i, (name, shapes)) in all.iter().enumerate() {
        assert!(!shapes.is_empty(), "{name} zeichnet nichts");
        for (other, o) in &all[..i] {
            assert_ne!(shapes, o, "{name} und {other} haben dasselbe Symbol");
        }
    }
}
