use crate::icons::{self, Icon};
use crate::keymap::{self, Action};
use crate::selection::SelectMode;
use crate::state::AppState;
use crate::{fonts, sketch_view, theme};
use egui::epaint::Vertex;
use egui::{Align2, Color32, FontId, Mesh, Pos2, Rect, Sense, Shape, Stroke, pos2, vec2};
use glam::{Vec2, Vec3};
use planora_render::gpu::ViewportCallback;
use planora_render::{
    CubePiece, CubeRegion, INSET, LineVertex, OrbitCamera, Palette, Pick, ViewFace, axis_lines,
    cube_pieces_visible, current_region, face_text_frame, grid_lines, pieces_hit_test,
};

/// Ab hier zeigt eine Achse fast auf den Betrachter (cos 15°).
const AXIS_TOWARD_VIEWER: f32 = 0.966;
/// Kantenlänge des Würfelfelds.
pub const CUBE_SIZE: f32 = 100.0;
/// Abstand des Würfelfelds zum Rand der freien Fläche (rechts und oben).
const CUBE_MARGIN: f32 = 12.0;
/// Durchmesser des runden Home-Knopfs.
const HOME_SIZE: f32 = 26.0;
/// So weit ragt der Home-Knopf in das Würfelfeld hinein.
const HOME_OVERLAP: f32 = 2.0;
/// Höhe des Streifens mit dem Namen der Ansicht unter dem Würfel.
const NAME_H: f32 = 16.0;
/// Bildpunkte je Würfeleinheit (Würfel ±1). Die äußerste Ecke liegt höchstens √3 Einheiten von
/// der Mitte entfernt, also etwa 48,5 px: der Würfel bleibt im 100-px-Feld.
pub(crate) const CUBE_SCALE: f32 = CUBE_SIZE * 0.28;
/// Beschriftet wird nur eine Fläche, die mindestens so stark zur Kamera zeigt.
pub(crate) const LABEL_MIN_FACING: f32 = 0.5;
/// Ab hier ist die Beschriftung voll deckend; darunter blendet sie bis `LABEL_MIN_FACING` aus.
pub(crate) const LABEL_FULL_FACING: f32 = 0.7;
/// Bereiche des Würfels, die höchstens so stark zur Kamera zeigen, werden weder gemalt noch
/// angeklickt: Fast flach gesehen wären sie nur ein 1–2 px schmaler Streifen, dessen Umriss beim
/// Drehen als Linie aufblitzt. Bei 0,15 ist der schmalste Bereich (Eckendreieck) noch etwa
/// 1,7 px breit.
pub(crate) const PIECE_MIN_FACING: f32 = 0.15;
/// Ab hier ist ein Bereich voll deckend; darunter blenden Füllung und Umriss bis
/// `PIECE_MIN_FACING` aus, damit beim Drehen nichts schlagartig erscheint oder verschwindet.
pub(crate) const PIECE_FULL_FACING: f32 = 0.3;
/// Das längste Wort nimmt höchstens diesen Anteil der Flächenbreite ein.
const LABEL_FILL: f32 = 0.95;
/// Kleinste Schriftgröße der Flächenbeschriftung (Punkt).
const LABEL_MIN_SIZE: f32 = 9.0;
/// Größte Schriftgröße der Flächenbeschriftung (Punkt).
const LABEL_MAX_SIZE: f32 = 20.0;
/// Bewegung in Bildpunkten, ab der ein Zug auf dem Würfel die Ansicht dreht (darunter ein Klick).
const CUBE_DRAG_THRESHOLD: f32 = 4.0;

/// Mausgesten der Tastenbelegung, die Ansicht und Würfel als Ziehen auswerten (Schwenken,
/// Drehen); das Zoomen läuft über das Rad.
const NAV_DRAGS: &[Action] = &[Action::ViewPan, Action::ViewOrbit];
/// Abweichung in Grad, bis zu der eine Blickrichtung als Ansicht eines Bereichs gilt.
pub(crate) const REGION_TOLERANCE_DEG: f32 = 2.0;

/// Farben der 3D-Szene im Graphit-Theme: Bodenraster (`viewport_grid`), Achsen und Auswahl aus
/// der Palette, damit sie zum Hintergrund `bg_viewport` passen. Auswahl der Flächen in
/// `selection`, gewählte Kanten wie die Skizzen-Auswahl (hell ein dunkleres Bernstein, das auf
/// dem hellen Grund als Linie lesbar bleibt). Flächen, Kanten und Hover behält
/// `planora_render`.
pub fn render_palette(dark: bool) -> Palette {
    let p = theme::palette(dark);
    let rgba = |c: Color32| {
        let f = |v: u8| f32::from(v) / 255.0;
        [f(c.r()), f(c.g()), f(c.b()), 1.0]
    };
    let base = if dark {
        Palette::dark()
    } else {
        Palette::light()
    };
    Palette {
        face_selected: rgba(p.selection),
        edge_selected: rgba(theme::sketch_colors(dark).selected),
        grid: rgba(p.viewport_grid),
        grid_major: rgba(p.viewport_grid_major),
        axis_x: rgba(p.axis_x),
        axis_y: rgba(p.axis_y),
        axis_z: rgba(p.axis_z),
        ..base
    }
}

/// Ansicht für die Skizzenlinien der GPU ([`planora_render::push_stroke`]) im Viewport `rect`
/// (logische Punkte) bei `ppp` Pixeln je Punkt, mit der Kamera `cam` des Fensters.
pub fn stroke_view(cam: &OrbitCamera, rect: Rect, ppp: f32) -> planora_render::StrokeView {
    planora_render::StrokeView {
        view_proj: cam.view_proj(),
        size_px: Vec2::new(rect.width() * ppp, rect.height() * ppp),
        depth_bias: planora_render::STROKE_DEPTH_BIAS,
        pixels_per_point: ppp,
        // Parallel ist die Tiefe linear: eigener Versatz (TP 8 Etappe 2 Task 8).
        ortho_bias: planora_render::ortho_stroke_bias(cam, planora_render::STROKE_DEPTH_BIAS),
    }
}

/// Linien der 3D-Szene: Bodenraster und Achsen; im Skizzenmodus nur die Achsen, das Raster zeichnet
/// dort die Skizze in ihrer Ebene ([`sketch_view::sketch_grid_lines`]). Eine Achse, die fast auf
/// den Betrachter zeigt, entfällt dort: Perspektivisch liefe sie sonst als lange Linie vom Ursprung
/// quer durchs Bild und sähe aus wie Geometrie der Skizze.
pub fn scene_lines(state: &AppState, cam: &OrbitCamera) -> Vec<LineVertex> {
    if state.sketch_session.is_some() {
        let view = cam.back();
        axis_lines(cam.target, cam.distance, &state.palette())
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|[from, to]| {
                let along = Vec3::from(to.position) - Vec3::from(from.position);
                along.normalize_or_zero().dot(view).abs() < AXIS_TOWARD_VIEWER
            })
            .flatten()
            .copied()
            .collect()
    } else {
        grid_lines(
            cam.target,
            cam.distance,
            planora_i18n::current_unit().mm_per_unit() as f32,
            &state.palette(),
        )
    }
}

/// Navigationswürfel rechts oben im freien Rechteck `free` (Rand 12 px, 100 × 100).
pub fn cube_rect(free: Rect) -> Rect {
    Rect::from_min_size(
        pos2(
            free.right() - CUBE_SIZE - CUBE_MARGIN,
            free.top() + CUBE_MARGIN,
        ),
        vec2(CUBE_SIZE, CUBE_SIZE),
    )
}

/// Runder Home-Knopf (26 × 26) links oben am Würfel, oben bündig, 2 px in das Würfelfeld hinein.
pub fn home_rect(cube: Rect) -> Rect {
    Rect::from_min_size(
        pos2(cube.left() - HOME_SIZE + HOME_OVERLAP, cube.top()),
        vec2(HOME_SIZE, HOME_SIZE),
    )
}

/// Streifen unter dem Würfel (100 × 16) für den Namen der aktuellen Ansicht.
pub(crate) fn name_rect(cube: Rect) -> Rect {
    Rect::from_min_size(cube.left_bottom(), vec2(cube.width(), NAME_H))
}

/// Würfeleinheiten (x rechts, y oben, Mitte 0) → Bildschirm im Würfelfeld `cube`.
pub(crate) fn cube_to_screen(cube: Rect, p: Vec2) -> Pos2 {
    let c = cube.center();
    pos2(c.x + p.x * CUBE_SCALE, c.y - p.y * CUBE_SCALE)
}

/// Bildschirm → Würfeleinheiten (Umkehrung von [`cube_to_screen`]).
fn screen_to_cube(cube: Rect, p: Pos2) -> Vec2 {
    let c = cube.center();
    Vec2::new((p.x - c.x) / CUBE_SCALE, -(p.y - c.y) / CUBE_SCALE)
}

/// Affine Abbildung der Flächenebene auf den Bildschirm: Punkt `(u, v)` der Fläche (Würfel-
/// einheiten, `u` entlang der Leserichtung „rechts“, `v` entlang „oben“, Mitte der Fläche 0)
/// liegt bei `origin + right·u + up·v`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FaceFrame {
    /// Mitte der Fläche auf dem Bildschirm.
    pub(crate) origin: Pos2,
    /// Bild von „rechts“ (eine Würfeleinheit), Bildschirm-y nach unten.
    pub(crate) right: egui::Vec2,
    /// Bild von „oben“ (eine Würfeleinheit), Bildschirm-y nach unten.
    pub(crate) up: egui::Vec2,
    /// Wie stark die Fläche zur Kamera zeigt (1 = frontal, ≤ 0 = abgewandt).
    pub(crate) facing: f32,
}

impl FaceFrame {
    /// Bildschirmpunkt zum Flächenpunkt `(u, v)`.
    pub(crate) fn apply(&self, u: f32, v: f32) -> Pos2 {
        self.origin + self.right * u + self.up * v
    }
}

/// Abbildung der Fläche `face` auf den Bildschirm: Leserichtungen aus `face_text_frame`, dieselbe
/// orthografische Projektion wie die Würfelstücke (`visible_pieces`). Die Schrift liegt damit auf der Fläche, wird mit
/// ihr gedreht und verkürzt und ist nie gespiegelt (`rechts × oben` = Normale).
pub(crate) fn face_label_transform(camera: &OrbitCamera, face: ViewFace, cube: Rect) -> FaceFrame {
    let view = camera.view();
    let to_view = |v: Vec3| view.transform_vector3(v);
    let dir = |v: Vec3| {
        let w = to_view(v);
        vec2(w.x * CUBE_SCALE, -w.y * CUBE_SCALE)
    };
    let (right, up) = face_text_frame(face);
    let center = to_view(CubeRegion::Face(face).normal());
    FaceFrame {
        origin: cube_to_screen(cube, Vec2::new(center.x, center.y)),
        right: dir(right),
        up: dir(up),
        facing: center.z,
    }
}

/// Gemalte und anklickbare Bereiche: deutlich zugewandt (`PIECE_MIN_FACING`) und mit endlichen
/// Zahlen (eine ungültige Kamera liefert NaN-Stücke). Malen und Klicken nutzen dieselbe Liste,
/// ein nicht gemalter Bereich lässt sich also auch nicht treffen.
pub(crate) fn visible_pieces(camera: &OrbitCamera) -> Vec<CubePiece> {
    cube_pieces_visible(camera, PIECE_MIN_FACING)
        .into_iter()
        .filter(|p| p.depth.is_finite() && p.corners.iter().all(|c| c.is_finite()))
        .collect()
}

/// Anklickbare Bereiche: die gemalten ([`visible_pieces`]), die mindestens halb deckend zu sehen
/// sind (`piece_opacity` ≥ 0,5). Ein gerade erst einblendender, kaum sichtbarer Bereich am Rand
/// fängt also keinen Klick und kein Hover.
pub(crate) fn clickable_pieces(camera: &OrbitCamera) -> Vec<CubePiece> {
    visible_pieces(camera)
        .into_iter()
        .filter(|p| piece_opacity(p.depth) >= 0.5)
        .collect()
}

/// Bereich des Würfels unter dem Bildschirmpunkt `p` (Würfelfeld `cube`), aus derselben Liste
/// wie Hover und Klick in der Ansicht ([`clickable_pieces`]).
pub(crate) fn cube_region_at(camera: &OrbitCamera, cube: Rect, p: Pos2) -> Option<CubeRegion> {
    pieces_hit_test(&clickable_pieces(camera), screen_to_cube(cube, p))
}

/// Weicher Übergang 0 → 1 für `x` von `lo` bis `hi` (Smoothstep, außerhalb geklemmt).
fn fade(x: f32, lo: f32, hi: f32) -> f32 {
    let t = ((x - lo) / (hi - lo)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Deckkraft eines Bereichs, der `facing` zur Kamera zeigt (0 an der Schwelle, 1 ab
/// `PIECE_FULL_FACING`).
pub(crate) fn piece_opacity(facing: f32) -> f32 {
    fade(facing, PIECE_MIN_FACING, PIECE_FULL_FACING)
}

/// Deckkraft der Beschriftung einer Fläche, die `facing` zur Kamera zeigt.
pub(crate) fn label_opacity(facing: f32) -> f32 {
    fade(facing, LABEL_MIN_FACING, LABEL_FULL_FACING)
}

/// Schrift der Flächenbeschriftung, ihr Maßstab und die Größen, für die sie gerechnet wurde.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LabelFont {
    /// `pixels_per_point` (Bitmuster) und Größe des Schriftatlas, für die gerechnet wurde.
    key: (u32, [usize; 2]),
    pub(crate) font: FontId,
    /// Würfeleinheiten je Schriftpunkt.
    pub(crate) k: f32,
}

fn label_font_id() -> egui::Id {
    egui::Id::unique("planora-cube-label-font")
}

/// Schrift der Flächenbeschriftung und ihr Maßstab (Würfeleinheiten je Schriftpunkt): So groß,
/// dass das längste der sechs Wörter höchstens `LABEL_FILL` der Flächenbreite einnimmt (nie unter
/// `LABEL_MIN_SIZE`). Das Ergebnis wird je (`pixels_per_point`, Größe des Schriftatlas) in den
/// Kontextdaten gemerkt; die Breitenmessung läuft also nicht in jedem Bild.
pub(crate) fn label_font(painter: &egui::Painter) -> LabelFont {
    let ctx = painter.ctx();
    let ppp = ctx.pixels_per_point().to_bits();
    let atlas = || painter.fonts(|f| f.font_image_size());
    if let Some(cached) = ctx.data(|d| d.get_temp::<LabelFont>(label_font_id()))
        && cached.key == (ppp, atlas())
    {
        return cached;
    }
    let widest = |size: f32| {
        let font = FontId::new(size, fonts::medium());
        ViewFace::ALL
            .iter()
            .map(|f| {
                painter
                    .layout_no_wrap(f.label().to_string(), font.clone(), Color32::PLACEHOLDER)
                    .mesh_bounds
                    .width()
            })
            .fold(1.0_f32, f32::max)
    };
    let face_width = LABEL_FILL * 2.0 * INSET;
    let limit = face_width * CUBE_SCALE;
    // Schätzung aus einer Probe, dann in halben Punkten nachstellen (die Breite ist wegen des
    // Pixelrasters der Schrift nicht ganz linear in der Größe).
    let mut size =
        ((12.0 * limit / widest(12.0) * 2.0).floor() / 2.0).clamp(LABEL_MIN_SIZE, LABEL_MAX_SIZE);
    while size > LABEL_MIN_SIZE && widest(size) > limit {
        size -= 0.5;
    }
    while size + 0.5 <= LABEL_MAX_SIZE && widest(size + 0.5) <= limit {
        size += 0.5;
    }
    let k = face_width / widest(size);
    // Der Atlas kann beim Messen gewachsen sein; der Schlüssel gilt für den Stand danach.
    let result = LabelFont {
        key: (ppp, atlas()),
        font: FontId::new(size, fonts::medium()),
        k,
    };
    ctx.data_mut(|d| d.insert_temp(label_font_id(), result.clone()));
    result
}

/// Beschriftung `text` als Netz auf der Fläche: Die Glyphen-Netze der egui-Textanordnung werden
/// Eckpunkt für Eckpunkt durch die Flächenabbildung `frame` gelegt (Textmitte = Flächenmitte).
/// Wächst dabei der Schriftatlas über den Stand von `label` hinaus, sind die Texturkoordinaten
/// schon gemalter Beschriftungen veraltet: Das Bild wird verworfen und neu aufgebaut.
fn face_label_mesh(
    painter: &egui::Painter,
    frame: &FaceFrame,
    text: &str,
    color: Color32,
    label: &LabelFont,
) -> Mesh {
    let galley = painter.layout_no_wrap(text.to_string(), label.font.clone(), color);
    let k = label.k;
    let center = galley.mesh_bounds.center();
    // Die Netze tragen Texel-Koordinaten; die Zeichenfläche erwartet 0…1.
    let size = painter.fonts(|f| f.font_image_size());
    if size != label.key.1 {
        painter
            .ctx()
            .request_discard("Cube labels: font atlas grew");
    }
    let uv_scale = vec2(1.0 / size[0].max(1) as f32, 1.0 / size[1].max(1) as f32);
    let mut mesh = Mesh::default();
    for row in &galley.rows {
        let visuals = &row.visuals;
        let base = mesh.vertices.len() as u32;
        mesh.indices
            .extend(visuals.mesh.indices.iter().map(|i| i + base));
        for (i, v) in visuals.mesh.vertices.iter().enumerate() {
            let g = row.pos + v.pos.to_vec2();
            let (u, up) = ((g.x - center.x) * k, -(g.y - center.y) * k);
            mesh.vertices.push(Vertex {
                pos: frame.apply(u, up),
                uv: (v.uv.to_vec2() * uv_scale).to_pos2(),
                color: if visuals.glyph_vertex_range.contains(&i) {
                    color
                } else {
                    v.color
                },
            });
        }
    }
    mesh
}

/// Grundfarbe eines Bereichs: Flächen in ihrer Achse getönt, Kanten und Ecken neutral.
fn region_fill(colors: &theme::CubeColors, region: CubeRegion) -> Color32 {
    match region {
        CubeRegion::Face(ViewFace::Left | ViewFace::Right) => colors.face[0],
        CubeRegion::Face(ViewFace::Front | ViewFace::Back) => colors.face[1],
        CubeRegion::Face(ViewFace::Top | ViewFace::Bottom) => colors.face[2],
        CubeRegion::Edge { .. } => colors.edge,
        CubeRegion::Corner { .. } => colors.corner,
    }
}

/// Malt Würfel, Beschriftung, Namen der Ansicht und Home-Knopf.
fn paint_cube(
    painter: &egui::Painter,
    camera: &OrbitCamera,
    dark: bool,
    cube: Rect,
    hover: Option<Pos2>,
    home_hovered: bool,
) {
    let colors = theme::cube_colors(dark);
    let pieces = visible_pieces(camera);
    // Schrift und Maßstab der Beschriftung einmal je Bild (gemerkt, siehe `label_font`).
    let label = pieces
        .iter()
        .any(|p| matches!(p.region, CubeRegion::Face(_)))
        .then(|| label_font(painter));
    let hovered = hover.and_then(|p| cube_region_at(camera, cube, p));
    let current = current_region(camera, REGION_TOLERANCE_DEG);
    for piece in &pieces {
        let is_hovered = hovered == Some(piece.region);
        let is_current = current == Some(piece.region);
        let fill = match (is_current, is_hovered) {
            (true, true) => colors.highlight_hover,
            (true, false) => colors.highlight,
            (false, true) => theme::cube_hover_fill(dark, region_fill(&colors, piece.region)),
            (false, false) => region_fill(&colors, piece.region),
        };
        let points: Vec<Pos2> = piece
            .corners
            .iter()
            .map(|c| cube_to_screen(cube, *c))
            .collect();
        // Flach gesehene Bereiche blenden mit Füllung und Umriss ein und aus (kein Aufblitzen).
        let opacity = piece_opacity(piece.depth);
        painter.add(Shape::convex_polygon(
            points,
            fill.gamma_multiply(opacity),
            Stroke::new(1.0, colors.line.gamma_multiply(opacity)),
        ));
        if let CubeRegion::Face(face) = piece.region {
            let frame = face_label_transform(camera, face, cube);
            if frame.facing >= LABEL_MIN_FACING
                && let Some(label) = &label
            {
                let color = if is_current {
                    colors.text_on_highlight
                } else {
                    colors.text
                };
                painter.add(Shape::mesh(face_label_mesh(
                    painter,
                    &frame,
                    &face.label(),
                    color.gamma_multiply(label_opacity(frame.facing)),
                    label,
                )));
            }
        }
    }
    if let Some(region) = current {
        painter.text(
            name_rect(cube).center(),
            Align2::CENTER_CENTER,
            region.name(),
            FontId::proportional(10.0),
            colors.text,
        );
    }
    let home = home_rect(cube);
    painter.circle(
        home.center(),
        HOME_SIZE / 2.0 - 0.5,
        if home_hovered {
            colors.home_hover
        } else {
            colors.home_fill
        },
        Stroke::new(1.0, colors.line),
    );
    painter.text(
        home.center(),
        Align2::CENTER_CENTER,
        icons::glyph(Icon::Home),
        FontId::new(16.0, fonts::icons()),
        colors.text,
    );
}

/// Inhalt des Würfelmenüs (wie Fusion): „Start“, die Kameraart des Fensters `pane`, Start des
/// Dokuments festlegen (Einpassen / Fester Abstand) und zurücksetzen, Vorne/Oben aus der aktuellen
/// Ansicht festlegen und Vorne zurücksetzen. Die ändernden Einträge sind auf einer alten Version
/// gesperrt; Fehler stehen in der Statuszeile.
pub fn cube_menu(ui: &mut egui::Ui, state: &mut AppState, pane: usize) {
    use crate::named_views::FrontOrTop;
    use planora_feature::CameraMode;
    use planora_i18n::tr;
    if ui.button(tr!("cube-menu-home")).clicked() {
        state.go_home();
        ui.close();
    }
    ui.separator();
    let current = state.panes().panes()[pane].mode;
    for (mode, text) in [
        (CameraMode::Orthographic, tr!("camera-orthographic")),
        (CameraMode::Perspective, tr!("camera-perspective")),
        (
            CameraMode::PerspectiveOrthoFaces,
            tr!("camera-perspective-ortho-faces"),
        ),
    ] {
        if ui.radio(current == mode, text).clicked() {
            state.set_camera_mode(mode);
            ui.close();
        }
    }
    ui.separator();
    // Gesperrt wie die Befehle selbst (alte Version, Schritt in Bearbeitung).
    let editable = state.view_edit_lock().is_none();
    let views = state.document.named_views();
    let (has_home, has_front) = (views.home.is_some(), views.front_frame.is_some());
    ui.add_enabled_ui(editable, |ui| {
        ui.menu_button(tr!("cube-menu-set-home"), |ui| {
            for (fit, text) in [
                (true, tr!("cube-menu-home-fit")),
                (false, tr!("cube-menu-home-fixed")),
            ] {
                if ui.button(text).clicked() {
                    let _ = state.set_home_from_view(fit);
                    ui.close();
                }
            }
        });
    });
    if ui
        .add_enabled(
            editable && has_home,
            egui::Button::new(tr!("cube-menu-reset-home")),
        )
        .clicked()
    {
        let _ = state.reset_home();
        ui.close();
    }
    ui.separator();
    for (which, text) in [
        (FrontOrTop::Front, tr!("cube-menu-set-front")),
        (FrontOrTop::Top, tr!("cube-menu-set-top")),
    ] {
        if ui.add_enabled(editable, egui::Button::new(text)).clicked() {
            let _ = state.set_front_from_view(which);
            ui.close();
        }
    }
    if ui
        .add_enabled(
            editable && has_front,
            egui::Button::new(tr!("cube-menu-reset-front")),
        )
        .clicked()
    {
        let _ = state.reset_front();
        ui.close();
    }
}

/// Merker des Zugs am Würfel des Fensters `pane` (das erste behält den der Einzelansicht).
fn cube_drag_id(pane: usize) -> egui::Id {
    match pane {
        0 => egui::Id::unique("planora-view-cube-dragged"),
        _ => egui::Id::unique(("planora-view-cube-dragged", pane)),
    }
}

/// Hat die Primärtaste auf dem Würfel gedrückt gehalten und der Zeiger sich dabei mehr als
/// `CUBE_DRAG_THRESHOLD` vom Druckpunkt entfernt? Das Ergebnis bleibt bis zum Loslassen wahr (auch
/// wenn der Zeiger zurückkehrt) und ist im Bild des Loslassens noch wahr, damit der Zug nicht als
/// Klick zählt; danach wird es zurückgesetzt. Die Schwelle ist kleiner als die von egui (6 px),
/// deshalb wird sie hier selbst geprüft statt über `Response::dragged`.
fn cube_drag_active(ui: &egui::Ui, response: &egui::Response, pane: usize) -> bool {
    let ctx = ui.ctx();
    let mut active = ctx
        .data(|d| d.get_temp::<bool>(cube_drag_id(pane)))
        .unwrap_or(false);
    // Ein Rest aus einem früheren Zug (z. B. nach übersprungenen Bildern) gilt nicht: ohne Druck
    // auf dem Würfel (und ohne Loslassen in diesem Bild) ist nichts mehr gezogen.
    // Ein neuer Druck beginnt immer frisch.
    let (pressed, released) =
        ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released()));
    if pressed || (!response.is_pointer_button_down_on() && !released) {
        active = false;
    }
    let held = ui.input(|i| i.pointer.primary_down());
    if held && response.is_pointer_button_down_on() && !active {
        active = ui.input(|i| {
            matches!(
                (i.pointer.press_origin(), i.pointer.latest_pos()),
                (Some(a), Some(b)) if (b - a).length() > CUBE_DRAG_THRESHOLD
            )
        });
    }
    ctx.data_mut(|d| d.insert_temp(cube_drag_id(pane), active && held));
    active
}

/// Bildschirmpunkt in der Mitte des anklickbaren Stücks `region` im Würfelfeld `cube`; `None`,
/// wenn das Stück nicht zu sehen ist. Nur als Testhaken für Klicktests der Integrationstests.
#[doc(hidden)]
pub fn region_point(camera: &OrbitCamera, cube: Rect, region: CubeRegion) -> Option<Pos2> {
    let piece = clickable_pieces(camera)
        .into_iter()
        .find(|p| p.region == region)?;
    let n = piece.corners.len() as f32;
    let sum = piece
        .corners
        .iter()
        .map(|c| cube_to_screen(cube, *c).to_vec2())
        .fold(egui::Vec2::ZERO, |a, b| a + b);
    Some((sum / n).to_pos2())
}

/// Kamera auf das ganze Fenster `rect` einstellen, die Bildmitte ins freie Rechteck `free`
/// legen. Reihenfolge wichtig: erst `set_viewport`, dann `set_visible`, denn `set_viewport`
/// setzt bei Versatz 0 das sichtbare Seitenverhältnis zurück. Nach jedem fremden
/// `set_viewport` (Skizzen-Overlay) erneut aufrufen. `free` = `None`: kein Versatz.
fn fit_camera(state: &mut AppState, rect: Rect, free: Option<Rect>) {
    fit_pane_camera(state.camera_mut(), rect, free);
}

/// Wie [`fit_camera`] für die Kamera `camera` eines Fensters mit dem Rechteck `rect`.
pub(crate) fn fit_pane_camera(camera: &mut OrbitCamera, rect: Rect, free: Option<Rect>) {
    camera.set_viewport(rect.width(), rect.height());
    match free {
        Some(f) => camera.set_visible(
            Vec2::new(rect.width(), rect.height()),
            (
                Vec2::new(f.min.x - rect.min.x, f.min.y - rect.min.y),
                Vec2::new(f.width(), f.height()),
            ),
        ),
        None => camera.clear_visible(),
    }
}

/// Je Fenster (Hauptfenster, abgedocktes Fenster): Fokus und Eingabe hat jedes für sich.
fn keyboard_focus_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("planora-keyboard-focus-last-frame", viewport))
}

fn not_typing_ids_key() -> egui::Id {
    egui::Id::unique("planora-focus-not-typing")
}

/// Meldet ein Widget, das den Tastaturfokus annimmt (Tab-Halt, z. B. die Statuszeile für die
/// Bedienhilfe), aber keine Eingabe liest: hat es den Fokus, bleiben Esc, Entf und Eingabe für
/// die Ansicht frei.
pub fn focus_is_not_typing(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| {
        let ids = d.get_temp_mut_or_default::<Vec<egui::Id>>(not_typing_ids_key());
        if !ids.contains(&id) {
            ids.push(id);
        }
    });
}

/// Hat ein Widget den Fokus, das Tasten liest (alles außer den mit [`focus_is_not_typing`]
/// gemeldeten)?
pub(crate) fn keyboard_taken(ctx: &egui::Context) -> bool {
    let Some(focused) = ctx.memory(|m| m.focused()) else {
        return false;
    };
    !ctx.data(|d| {
        d.get_temp::<Vec<egui::Id>>(not_typing_ids_key())
            .is_some_and(|ids| ids.contains(&focused))
    })
}

fn draw_field_ids_key() -> egui::Id {
    egui::Id::unique("planora-draw-field-ids")
}

fn history_focus_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("planora-history-focus-last-frame", viewport))
}

/// Meldet ein Feld am Zeiger beim Zeichnen ([`crate::sketch_inline`]): Es liest Tasten wie jedes
/// Eingabefeld, zählt für den Verlauf aber nicht als Geste ([`typing_for_history`]).
pub fn set_draw_field(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| {
        let ids = d.get_temp_mut_or_default::<Vec<egui::Id>>(draw_field_ids_key());
        if !ids.contains(&id) {
            ids.push(id);
        }
    });
}

/// Hat ein Feld am Zeiger gerade die Tastatur?
pub fn draw_field_has_keyboard(ctx: &egui::Context) -> bool {
    let Some(focused) = ctx.memory(|m| m.focused()) else {
        return false;
    };
    ctx.data(|d| {
        d.get_temp::<Vec<egui::Id>>(draw_field_ids_key())
            .is_some_and(|ids| ids.contains(&focused))
    })
}

/// Hat ein anderes Eingabefeld als die am Zeiger die Tastatur?
fn other_field_has_keyboard(ctx: &egui::Context) -> bool {
    keyboard_taken(ctx) && !draw_field_has_keyboard(ctx)
}

/// Merkt sich am Ende eines Frames, ob ein Eingabefeld die Tastatur hatte, je Fenster. Wird von
/// der App nach dem Aufbau aller Bereiche aufgerufen und von jedem abgedockten Fenster nach
/// seinem Inhalt ([`crate::detach`]).
pub fn remember_keyboard_focus(ctx: &egui::Context) {
    guard_focus(ctx);
    let focused = keyboard_taken(ctx);
    let other = other_field_has_keyboard(ctx);
    let viewport = ctx.viewport_id();
    let root_frame = ctx.cumulative_frame_nr_for(egui::ViewportId::ROOT);
    ctx.data_mut(|d| {
        let before = d
            .get_temp::<bool>(history_focus_id(viewport))
            .unwrap_or(false);
        d.insert_temp(keyboard_focus_id(viewport), focused);
        d.insert_temp(history_focus_id(viewport), other);
        if viewport != egui::ViewportId::ROOT {
            // Tippen im abgedockten Fenster zählt für den Verlauf des Hauptfensters mit
            // ([`typing_for_history`]); gemerkt mit dem Bild des Hauptfensters, damit ein
            // geschlossenes Fenster nichts zurücklässt.
            let list = d.get_temp_mut_or_default::<Vec<(egui::ViewportId, u64)>>(child_typing_id());
            list.retain(|(v, _)| *v != viewport);
            if other || before {
                list.push((viewport, root_frame));
            }
        }
    });
}

/// Wurde das Widget `id` in diesem Bild gezeichnet (im Fenster von `ctx`)?
pub fn drawn_this_frame(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.viewport(|v| v.this_pass.widgets.contains(id))
}

fn deferred_focus_id(viewport: egui::ViewportId) -> egui::Id {
    egui::Id::unique(("planora-deferred-focus", viewport))
}

/// Fokus-Schutz am Bildende (Ruling H1-5): egui 0.36 gibt den Fokus ungefiltert an den
/// Barrierefreiheitsbaum (accesskit) weiter. Steht er auf einem Widget, das in diesem Bild nicht
/// gezeichnet wurde (eine Anforderung für ein Feld, das erst noch erscheint oder eben verschwand),
/// bricht accesskit im Fenster ab. Darum gibt die App ihn hier ab und merkt ihn sich für das
/// nächste Bild: Wird das Widget dort gezeichnet und hat niemand sonst den Fokus, bekommt es ihn
/// dann (ein Bild später als von egui gedacht). Läuft am Ende jedes Bilds, im Hauptfenster und in
/// jedem abgedockten Fenster ([`remember_keyboard_focus`]).
///
/// Seit egui 0.37 (C13, 2026-11-23) filtert egui den Fokus für accesskit selbst; der Absturz
/// käme ohne diesen Schutz nicht mehr (geprüft mit `tests/focus_guard.rs`). Er bleibt trotzdem:
/// Ohne ihn hielte ein nicht gezeichnetes Feld die Tastatur, und die Tastenkürzel blieben gesperrt
/// (`keyboard_taken`).
fn guard_focus(ctx: &egui::Context) {
    let key = deferred_focus_id(ctx.viewport_id());
    let deferred: Option<egui::Id> = ctx.data_mut(|d| {
        let id = d.get_temp(key);
        d.remove::<egui::Id>(key);
        id
    });
    if let Some(id) = deferred
        && ctx.memory(|m| m.focused()).is_none()
        && drawn_this_frame(ctx, id)
    {
        ctx.memory_mut(|m| m.request_focus(id));
    }
    if let Some(id) = ctx.memory(|m| m.focused())
        && !drawn_this_frame(ctx, id)
    {
        ctx.memory_mut(|m| m.surrender_focus(id));
        // Nur eine verschobene Anforderung weitertragen, keine dauernde: Wer schon im Bild davor
        // nicht gezeichnet war, bekommt den Fokus nicht wieder.
        if deferred != Some(id) {
            ctx.data_mut(|d| d.insert_temp(key, id));
        }
    }
}

fn child_typing_id() -> egui::Id {
    egui::Id::unique("planora-child-typing-for-history")
}

/// Tippt in einem abgedockten Fenster ein Eingabefeld (in diesem oder im vorigen Bild des
/// Hauptfensters gemerkt)?
fn child_typing(ctx: &egui::Context) -> bool {
    let frame = ctx.cumulative_frame_nr_for(egui::ViewportId::ROOT);
    ctx.data(|d| {
        d.get_temp::<Vec<(egui::ViewportId, u64)>>(child_typing_id())
            .is_some_and(|l| l.iter().any(|(_, f)| f + 1 >= frame))
    })
}

/// Gibt den Tastaturfokus des Fensters von `ctx` ab und vergisst die Merkung „Feld hatte die
/// Tastatur“ (etwa wenn der Benutzer in ein anderes Fenster geklickt hat).
pub fn release_keyboard(ctx: &egui::Context) {
    ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    let viewport = ctx.viewport_id();
    ctx.data_mut(|d| {
        d.insert_temp(keyboard_focus_id(viewport), false);
        d.insert_temp(history_focus_id(viewport), false);
    });
}

/// Hatte im Hauptfenster im vorigen Bild ein Eingabefeld die Tastatur (oder erfassen die
/// Einstellungen gerade eine Belegung)? Für abgedockte Fenster, die Tasten des Hauptfensters
/// mitlesen (Esc bricht einen abgedockten Befehl ab): Den Fokus des Hauptfensters sehen sie
/// nicht, nur diese Merkung.
pub fn root_typing(ctx: &egui::Context) -> bool {
    crate::keymap::settings_ui::is_capturing(ctx)
        || ctx
            .data(|d| d.get_temp::<bool>(keyboard_focus_id(egui::ViewportId::ROOT)))
            .unwrap_or(false)
}

/// Hat ein Eingabefeld die Tastatur (in diesem oder im vorigen Frame)? Dann sind Tastenkürzel
/// der Ansicht gesperrt. egui nimmt bei Escape den Fokus schon zu Beginn des Frames weg; deshalb
/// zählt auch, ob im vorigen Frame ein Eingabefeld (z. B. der Name) die Tastatur hatte, solange
/// der Fokus nicht schon auf einer Fläche liegt, die keinen Text liest. Ebenso
/// gesperrt, solange die Einstellungen eine neue Belegung erfassen
/// ([`crate::keymap::settings_ui::is_capturing`]): die erfasste Taste löst nichts aus.
/// Hervorhebung für einen Treffer im Wahlmodus: eine Grundebene über `origin_hover`, sonst
/// wie gewohnt über `hover`.
pub(crate) fn hover_plane_click(
    state: &mut AppState,
    hit: Option<crate::plane_dialog::PlaneClick>,
) {
    use crate::plane_dialog::PlaneClick;
    match hit {
        Some(PlaneClick::Standard(p)) => {
            state.set_hover(None);
            state.origin_hover = Some(p);
        }
        Some(PlaneClick::View(h)) => state.set_hover(Some(h)),
        None => state.set_hover(None),
    }
}

pub fn typing(ctx: &egui::Context) -> bool {
    keyboard_taken(ctx)
        || crate::keymap::settings_ui::is_capturing(ctx)
        || (ctx.memory(|m| m.focused()).is_none() && {
            // Fensterkennung vor `data` holen: Eine zweite Lesesperre auf den Kontext innerhalb
            // der ersten hängt, sobald ein anderer Thread (etwa die Update-Prüfung mit
            // `request_repaint`) auf die Schreibsperre wartet; siehe Test `kontext_sperre`.
            let id = keyboard_focus_id(ctx.viewport_id());
            ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false)
        })
}

/// Wie [`typing`], aber ein Feld am Zeiger zählt nicht: Für den Verlauf ist Tippen dort keine
/// Geste, sonst wäre ein ganzer Linienzug ein einziger Schritt.
pub fn typing_for_history(ctx: &egui::Context) -> bool {
    other_field_has_keyboard(ctx)
        || child_typing(ctx)
        || crate::keymap::settings_ui::is_capturing(ctx)
        || {
            // Wie bei [`typing`]: keine verschachtelte Lesesperre auf den Kontext.
            let id = history_focus_id(ctx.viewport_id());
            ctx.data(|d| d.get_temp::<bool>(id)).unwrap_or(false)
        }
}

/// Profil der Skizze aus `state.profile_pick` unter dem Bildschirmpunkt `p` der Ansicht `rect`:
/// Sehstrahl ∩ Skizzenebene, dann [`planora_sketch::ExtractedProfiles::profile_at`].
pub fn profile_under(state: &AppState, cam: &OrbitCamera, rect: Rect, p: Pos2) -> Option<usize> {
    let pick = state.profile_pick.as_ref()?;
    let sk = state.document.sketch_of(pick.sketch)?;
    let at = sketch_view::screen_to_sketch(
        cam,
        sk.frame(),
        Vec2::new(rect.width(), rect.height()),
        Vec2::new(p.x - rect.left(), p.y - rect.top()),
    )?;
    state.profile_cache.get(sk).profile_at(at)
}

/// Profil einer fertigen, sichtbaren Skizze unter dem Bildschirmpunkt `p` der Ansicht `rect`
/// für den Wahlmodus [`crate::state::ModelPick`]: je Skizze Sehstrahl ∩ Skizzenebene, dann
/// [`planora_sketch::ExtractedProfiles::profile_at`]; treffen mehrere, gilt das der Kamera
/// nächste.
pub fn model_profile_under(
    state: &AppState,
    cam: &OrbitCamera,
    rect: Rect,
    p: Pos2,
) -> Option<crate::state::ProfileHover> {
    let pick = state.model_pick.as_ref()?;
    nearest_profile(state, cam, rect, p, |id, sk, at| {
        pick.profiles_of(id, sk).profile_at(at)
    })
}

/// Profil für das Fragefenster „Drücken/Ziehen“ unter `p`; `hit` ist, was sonst unter dem Zeiger
/// liegt. Kanten und Kurven gehen vor. Über einer Körperfläche zählt nur ein Profil, das auf ihr
/// liegt und noch keinen Schritt hat: Fertige Skizzen bleiben sichtbar und nähmen sonst dem Boden
/// ihrer Tasche den Klick weg.
fn press_pull_profile(
    state: &AppState,
    cam: &OrbitCamera,
    rect: Rect,
    p: Pos2,
    hit: Option<crate::plane_dialog::PlaneClick>,
) -> Option<crate::state::ProfileHover> {
    use crate::plane_dialog::PlaneClick;
    let on_face = match hit {
        None => None,
        Some(PlaneClick::View(Pick::Face(_))) => {
            let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
            let (_, _, at) =
                state.face_point_under(cursor, Vec2::new(rect.width(), rect.height()))?;
            Some(at)
        }
        Some(_) => return None,
    };
    nearest_profile(state, cam, rect, p, |id, sk, at| {
        if let Some(q) = on_face
            && (sk.frame().to_local(q).z.abs() > PROFILE_ON_FACE
                || !state.document.dependents(id).is_empty())
        {
            return None;
        }
        state.profile_cache.get(sk).profile_at(at)
    })
}

/// So nah (mm) an einer Körperfläche liegt ein Profil auf ihr (Genauigkeit des Anzeigenetzes).
const PROFILE_ON_FACE: f64 = 1e-3;

/// Das der Kamera nächste Profil aller sichtbaren fertigen Skizzen unter `p`; `find` sucht es in
/// einer Skizze an einem Punkt ihrer Ebene.
fn nearest_profile(
    state: &AppState,
    cam: &OrbitCamera,
    rect: Rect,
    p: Pos2,
    find: impl Fn(planora_feature::FeatureId, &planora_sketch::Sketch, glam::DVec2) -> Option<usize>,
) -> Option<crate::state::ProfileHover> {
    let open = state.open_sketch_id();
    let size = Vec2::new(rect.width(), rect.height());
    let local = Vec2::new(p.x - rect.left(), p.y - rect.top());
    // Der Sehstrahl durch `p` (beide Projektionen): das der Kamera nächste Profil hat die
    // kleinste Strahllänge; parallel liegt der Ursprung weit hinter dem virtuellen Auge.
    let (origin, dir) = cam.ray(Vec2::new(
        2.0 * local.x / size.x - 1.0,
        1.0 - 2.0 * local.y / size.y,
    ));
    let (origin, dir) = (origin.as_dvec3(), dir.as_dvec3());
    let mut best: Option<(f64, crate::state::ProfileHover)> = None;
    for (id, _) in state.sketch_features() {
        // Gesperrte Skizzen („Nicht auswählbar“, Spec §8) bieten keine Profile an.
        if open == Some(id) || state.feature_hidden_in_view(id) || state.is_feature_locked(id) {
            continue;
        }
        let Some(sk) = state.document.sketch_of(id) else {
            continue;
        };
        let Some(at) = sketch_view::screen_to_sketch(cam, sk.frame(), size, local) else {
            continue;
        };
        let Some(index) = find(id, sk, at) else {
            continue;
        };
        let dist = (sk.frame().point(at.x, at.y, 0.0) - origin).dot(dir);
        if best.as_ref().is_none_or(|(d, _)| dist < *d) {
            best = Some((dist, crate::state::ProfileHover { sketch: id, index }));
        }
    }
    best.map(|(_, h)| h)
}

/// Eingabe im Wahlmodus [`crate::state::ModelPick`]: Skizzen über ihre Kurven und Punkte
/// (hervorgehoben wie bei der Auswahl), Profile über ihre Fläche; ein Klick ohne Ziehen trägt
/// das Ergebnis ein, Esc (nicht beim Tippen) oder Rechtsklick den Abbruch.
fn model_pick_input(ui: &egui::Ui, rect: Rect, state: &mut AppState, response: &egui::Response) {
    use crate::state::{ModelPickKind, ModelPicked};
    use planora_render::Pick;
    let kind = state
        .model_pick
        .as_ref()
        .map_or(ModelPickKind::Sketch, |p| p.kind);
    let done = match kind {
        ModelPickKind::Profile => {
            state.set_hover(None);
            let hit = response
                .hover_pos()
                .and_then(|p| model_profile_under(state, state.camera(), rect, p));
            if let Some(pick) = state.model_pick.as_mut() {
                pick.hover = hit;
            }
            hit.filter(|_| response.clicked()).map(|h| {
                // Die stabile Kennung des Profils (Reihenfolge wie `profiles()`).
                let key = state
                    .document
                    .sketch_of(h.sketch)
                    .and_then(|sk| {
                        let ex = state.model_pick.as_ref()?.profiles_of(h.sketch, sk);
                        ex.refs.get(h.index).map(planora_sketch::profile_key)
                    })
                    .unwrap_or_default();
                ModelPicked::Profile(h.sketch, h.index, key)
            })
        }
        ModelPickKind::Body => {
            // Körper unter dem Mauszeiger (auch Netz-Körper): alle seine Flächen leuchten.
            let hit = response.hover_pos().and_then(|p| {
                let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
                let viewport = Vec2::new(rect.width(), rect.height());
                state.pick_face_under(cursor, viewport)
            });
            let creator = hit
                .and_then(|f| state.bodies.get(f.body))
                .map(|b| state.document.body_creator(b.source));
            state.set_hover(hit.map(Pick::Face));
            if let Some(pick) = state.model_pick.as_mut()
                && pick.body_hover != creator
            {
                pick.body_hover = creator;
                state.rebuild_scene();
            }
            creator
                .filter(|_| response.clicked())
                .map(ModelPicked::Body)
        }
        ModelPickKind::Sketch => {
            let hit = response.hover_pos().and_then(|p| {
                let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
                let viewport = Vec2::new(rect.width(), rect.height());
                match state.plane_click_at(cursor, viewport, crate::state::PickFilter::SKETCHES)? {
                    crate::plane_dialog::PlaneClick::View(
                        h @ (Pick::SketchCurve { .. } | Pick::SketchPoint { .. }),
                    ) => Some(h),
                    _ => None,
                }
            });
            state.set_hover(hit);
            match hit {
                Some(Pick::SketchCurve { sketch, .. } | Pick::SketchPoint { sketch, .. })
                    if response.clicked() =>
                {
                    Some(ModelPicked::Sketch(sketch))
                }
                _ => None,
            }
        }
    };
    // Esc oder „Abbrechen“ im Markierungsmenü (der Rechtsklick öffnet das Menü, TP 8 E3).
    let cancel = state.confirm_for(crate::running_command::RunningKind::PickMode)
        == Some(crate::running_command::Confirm::Cancel)
        || (!typing(ui.ctx()) && ui.input(|i| i.key_pressed(egui::Key::Escape)));
    if let Some(pick) = state.model_pick.as_mut() {
        if cancel {
            pick.done = Some(ModelPicked::Cancelled);
        } else if done.is_some() {
            pick.done = done;
        }
        if pick.done.is_some() {
            pick.hover = None;
        }
    }
    if state.model_pick.as_ref().is_some_and(|p| p.done.is_some()) {
        state.set_hover(None);
        if let Some(pick) = state.model_pick.as_mut()
            && pick.body_hover.take().is_some()
        {
            state.rebuild_scene();
        }
    }
}

/// 3D-Ansicht im ganzen verfügbaren Bereich ohne freies Rechteck (siehe [`show_in`]).
pub fn show(ui: &mut egui::Ui, state: &mut AppState) {
    show_in(ui, state, None);
}

/// 3D-Ansicht: Navigation, Auswahl, Zeichnen und Navigationswürfel. Im Skizzen-Modus übernimmt
/// [`sketch_view::show_overlay`] die Eingaben in der Ansicht (Verschieben und Zoomen; gedreht wird
/// durch Ziehen am Navigationswürfel).
///
/// Die Ansicht füllt den ganzen verfügbaren Bereich (unter den schwebenden Feldern); `free` ist
/// das freie Rechteck zwischen den Feldern in Bildschirmkoordinaten. Dort liegen die Bildmitte
/// der Kamera und der Würfel. Auswahl, Hover, Orbit, Zoom und Verschieben gelten im ganzen
/// Bereich; über einem Feld meldet egui die Ansicht nicht als „hovered“, ein dort begonnenes
/// Ziehen oder ein Klick erreicht sie also nicht. Ein in der Ansicht begonnenes Ziehen läuft
/// über Felder weiter.
///
/// Mit vier Fenstern (Spec §5.8) teilt sich die Fläche 2×2; jedes Fenster zeichnet mit seiner
/// Kamera und hat Würfel und Home-Knopf in seiner Schnittmenge mit `free`. Ein Druck oder das Rad
/// in einem Fenster macht es aktiv; Navigation, Klicks, Dialoge (auch ihr Hover), Griffe und
/// Skizze rechnen im aktiven. Nur der Hover der normalen Auswahl (über einem anderen Fenster mit
/// dessen Kamera, `select_click_at_in`) und das Ziel eines gezogenen Materials oder
/// Erscheinungsbilds gelten im Fenster unter dem Zeiger.
pub fn show_in(ui: &mut egui::Ui, state: &mut AppState, free: Option<Rect>) {
    // Esc schließt ein offenes Markierungsmenü, bevor Werkzeuge es sehen (TP 8 E3).
    crate::marking_menu::view::take_escape(ui.ctx(), state);
    // Kameraart je Fenster in die Projektion übersetzen, vor Eingabe und Zeichnen.
    let frame = state.cube_frame();
    for pane in state.panes_mut().panes_mut() {
        pane.sync_projection(frame);
    }
    let sketching = state.sketch_session.is_some();
    let sense = if sketching {
        Sense::hover()
    } else {
        Sense::click_and_drag()
    };
    let count = state.panes().panes().len();
    // Mit mehreren Fenstern nimmt jedes Fenster seine Eingabe selbst (unten); die ganze Fläche
    // belegt dann nur den Platz.
    let area_sense = if count > 1 { Sense::hover() } else { sense };
    let (area, area_response) = ui.allocate_exact_size(ui.available_size(), area_sense);
    // Die Ansicht kann den Fokus haben (Tab), liest aber keinen Text.
    focus_is_not_typing(ui.ctx(), area_response.id);
    if area.width() < 2.0 || area.height() < 2.0 {
        return;
    }
    // Schwerpunkt-Symbole (10b): aus Körpern und Material neu rechnen; läuft noch eine Rechnung,
    // folgt bald ein weiteres Bild. Vorher: Masse-Aufträge, die seit dem letzten Bild niemand
    // angefragt hat (Körper abgewählt), abbrechen.
    state.mass_cache.end_frame();
    if crate::center_of_mass::update(state) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
    }
    // Genaue Konturen des Querschnitts (10c): Auftrag im Hintergrund, bis dahin weiter zeichnen.
    if crate::section_cache::update_view(state, std::time::Instant::now()) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
    }
    let painter = ui.painter_at(area);
    painter.rect_filled(area, 0.0, theme::viewport_background(state.dark));
    // Freies Rechteck auf den Bereich begrenzen; leer oder zu klein zählt als „kein Feld“.
    let free = pane_free(area, free);
    // Ansichtsfenster (Spec §5.8): ein Rechteck je Fenster (2×2 mit Trennlinien) und dessen
    // Schnittmenge mit dem freien Rechteck für Bildmitte, Einpassen, Würfel und Home-Knopf.
    let (rects, frees) = layout_panes(state, area, free, count);
    // Eingabe je Fenster: Ein Ziehen bleibt bei dem Fenster, in dem es begann (egui hält es an
    // dessen Antwort). Mit einem Fenster die ganze Fläche wie bisher.
    let responses: Vec<egui::Response> = if count > 1 {
        rects
            .iter()
            .enumerate()
            .map(|(i, r)| ui.interact(*r, ui.scope_id().with(("planora-view-pane", i)), sense))
            .collect()
    } else {
        vec![area_response]
    };
    // Jeder Druck einer Maustaste und jedes Rad in einem Fenster macht es aktiv, vor der
    // Auswertung. Ab hier rechnet die Eingabe im aktiven Fenster: `rect`, `free` und `response`
    // sind seine.
    let activated_now = activate_pane_under_pointer(ui, state, &responses);
    let active = state.panes().active_index();
    let rect = rects.get(active).copied().unwrap_or(area);
    let area_free = free;
    let free = frees.get(active).copied().flatten();
    let response = responses.get(active).unwrap_or(&responses[0]).clone();
    // Neuer Tab oder geladener Stand: einmal in das jetzt bekannte freie Rechteck einpassen. Im
    // Skizzen-Modus bleibt die Skizzenansicht; nachgeholt wird dann nach dem Beenden.
    if state.fit_pending && area_free.is_some() && !sketching {
        state.frame_all();
        state.fit_pending = false;
    }
    // Gerade geöffnete Skizze: mit dem jetzt bekannten freien Rechteck des Skizzenmodus
    // nachpassen (endet von selbst, siehe `refit_sketch_view`).
    if sketching {
        state.refit_sketch_view();
    }
    // Je Fenster Platz für die 3D-Szene; sie wird am Ende mit der endgültigen Kamera eingesetzt,
    // damit die Skizze darüber liegt. Dazu Konstruktionsebenen und fertige Skizzen als dünne
    // Linien über der Szene; ihr Platz wird ebenfalls erst am Ende gefüllt. Platz für die größte
    // Aufteilung: Schaltet eine Aktion im Bild die Zahl der Fenster um, zeichnet dieses Bild
    // schon die neue (kein leeres Bild).
    let slots: Vec<_> = (0..planora_render::gpu::MAX_PANES)
        .map(|_| (painter.add(Shape::Noop), painter.add(Shape::Noop)))
        .collect();

    let cube = cube_rect(free.unwrap_or(rect));
    let mut over_view = responses.iter().any(egui::Response::hovered);
    // Mausgesten aus der Tastenbelegung (Schwenken, Drehen, Zoomen).
    let km = keymap::mouse::current(ui.ctx());
    // Ein Navigationswerkzeug ist aktiv: Linksziehen und Klick gehören ihm, nichts wird gewählt.
    let mut nav_tool_busy = false;
    // Griffe eines Einfügen-Fensters (SVG) im Modell; in der Skizze nimmt sie das Overlay.
    // Würfel und Home-Knopf gehen vor: über ihnen gibt es keinen Griff. Während einer
    // Ziehauswahl gibt es auch keinen: Der Rahmen darf über Griffe hinweg gezogen werden.
    let home = home_rect(cube);
    // Griffe gehören dem aktiven Fenster (Spec §5.8); der Druck, der ein Fenster erst aktiv
    // macht, greift noch keinen.
    let grip_hover = response
        .hover_pos()
        .filter(|p| !cube.contains(*p) && !home.contains(*p))
        .filter(|_| state.drag_select.is_none() && !activated_now);
    let grips_busy = !sketching
        && (sketch_view::insert_grips_input(ui, rect, state, grip_hover)
            | crate::plane_grip::input(ui, rect, state, grip_hover)
            | crate::extrude_grip::input(ui, rect, state, grip_hover)
            | crate::revolve_grip::input(ui, rect, state, grip_hover)
            | crate::hole_grip::input(ui, rect, state, grip_hover)
            | crate::taper_grip::input(ui, rect, state, grip_hover)
            | crate::pattern_grip::input(ui, rect, state, grip_hover)
            | crate::select_boundary::input(ui, rect, state, grip_hover)
            | crate::ucs_grip::input(ui, rect, state, grip_hover)
            | crate::move_triad::input(ui, rect, state, grip_hover)
            | crate::scale_grip::input(ui, rect, state, grip_hover));
    if sketching {
        // Die Skizzenflächen der anderen Fenster nur anmelden (gleiche Ids in jedem Bild): egui
        // trifft einen Druck gegen die Flächen des letzten Bildes, so landet er in der Fläche
        // des Fensters, das er oben aktiv gemacht hat, und wirkt sofort (Spec §5.8).
        for (i, r) in rects.iter().enumerate().filter(|(i, _)| *i != active) {
            ui.interact(*r, sketch_view::overlay_id(ui, i), Sense::click_and_drag());
        }
        // Das Overlay rechnet im ganzen Bereich (Auswahl und Fangen mit der vollen Größe) und
        // ruft selbst `set_viewport`; danach das freie Rechteck erneut setzen.
        over_view |= sketch_view::show_overlay_in(ui, active, rect, state);
        fit_camera(state, rect, free);
    } else if !grips_busy {
        // Navigation
        let d = response.drag_motion();
        nav_tool_busy = state.nav_tool.is_some();
        match keymap::mouse::drag_action(&km, ui, &response, NAV_DRAGS) {
            Some(Action::ViewPan) => state.pan_zoom(|c| c.pan(d.x, d.y, rect.height())),
            Some(Action::ViewOrbit) => {
                let free = state.orbit_kind == crate::nav_tool::OrbitKind::Free;
                crate::nav_tool::orbit(state.panes_mut().active_mut(), d.x, d.y, free);
            }
            // Linksziehen eines Navigationswerkzeugs (Orbit, Schwenken, Zoom).
            _ => {
                crate::nav_tool::input(ui, &response, rect, state);
            }
        }
        // Doppelklick nach der Belegung (Doppelklick Mitte passt ein, wie Fusion). Ein
        // Doppelklick ist kein Ziehen: Die Kamera steht vorher still. Nur in diesem Zweig (3D
        // ohne Skizze, kein Griff); die Skizze ruft es in `sketch_view::show_overlay` mit dem
        // Bereich Skizze.
        if let Some(cmd) =
            keymap::mouse::double_click_action(&km, ui, &response, keymap::Area::Model)
                .and_then(Action::view_command)
        {
            cmd.run(state);
        }
    }

    // Navigationswürfel und Home-Knopf: eigene Schaltflächen über der Ansicht (auch im
    // Skizzen-Modus). Sie nehmen Klicks auf, damit nichts dahinter gewählt wird. Linksziehen am
    // Würfel dreht fest (wie der ViewCube in Fusion, unabhängig von der Belegung; mit
    // Umschalttasten nichts), andere Tasten wirken wie in der Ansicht nach der Belegung. Mit der
    // Primärtaste gilt schon ab `CUBE_DRAG_THRESHOLD` als gezogen; das Loslassen löst dann
    // keinen Regionsklick aus.
    // Würfel und Home-Knopf stehen nur im aktiven Fenster (wie Fusion).
    let (cube_hover, cube_dragging, home_hovered) =
        cube_input(ui, state, &km, active, cube, rect.height());
    let over_cube = cube_hover.is_some() || home_hovered;
    // Markierungsmenü (TP 8 E3): Rechtsklick öffnet Rad und Liste, Rechtszug wählt einen Platz.
    // Würfel, Home-Knopf und Triade haben ihr eigenes Menü.
    let triad = sketching
        && ui
            .input(|i| i.pointer.latest_pos())
            .is_some_and(|p| crate::sketch_triad::takes_right_click(state, p));
    let marking_click =
        crate::marking_menu::view::input(ui, response.layer_id, rect, state, over_cube || triad);
    if sketching && let Some(at) = marking_click {
        sketch_view::marking_select(rect, state, at);
    }
    let cube_paint = (cube_hover.filter(|_| !cube_dragging), home_hovered);
    // Mausrad-Zoom (Modell und Skizze) auch über Würfel und Home-Knopf.
    if over_view || over_cube {
        let scroll = keymap::mouse::wheel(&km, ui);
        if scroll != 0.0 {
            // Auf den Zeiger zu, wie Fusion; ohne Zeiger auf die Bildmitte.
            // Bei einer Ziehauswahl kann der Zeiger über einem anderen Fenster stehen.
            let at = ui
                .input(|i| i.pointer.latest_pos())
                .filter(|p| rect.contains(*p));
            state.pan_zoom(|c| match at {
                Some(p) => c.zoom_at(
                    scroll,
                    Vec2::new(p.x - rect.left(), p.y - rect.top()),
                    Vec2::new(rect.width(), rect.height()),
                ),
                None => c.zoom(scroll),
            });
        }
    }
    // Navigationsleiste unten mittig im freien Rechteck des aktiven Fensters (wie Fusion), auch
    // bei offener Skizze (Spec §5.3).
    crate::nav_bar::show(ui, state, free.unwrap_or(rect));
    // Die Kamera kann oben im Bild geändert worden sein (Würfelklick, Drehen, Start): Projektion
    // nachziehen, bevor gewählt und gezeichnet wird. Der Würfelrahmen kann sich im Menü geändert
    // haben („Vorderseite festlegen“).
    let frame = state.cube_frame();
    for pane in state.panes_mut().panes_mut() {
        pane.sync_projection(frame);
    }

    // Grundebene und Leinwand unter dem Zeiger gelten nur für dieses Bild.
    state.origin_hover = None;
    state.canvas_hover = None;
    // Beginnt während einer Ziehauswahl ein Wahlmodus oder eine Skizze oder wechselt das Feld,
    // dem sie gehört, endet sie ohne Wirkung.
    if let Some(target) = state
        .drag_select
        .as_ref()
        .filter(|d| !d.cancelled)
        .map(|d| d.target)
        && (sketching
            || grips_busy
            || state.view_select_blocked()
            || target != state.active_multi_field())
    {
        state.cancel_drag_select();
    }
    if sketching {
        // Eine Skizze öffnet sich über der Liste von „Klicken und Halten“: Die Liste gilt nicht
        // mehr und nähme sonst das nächste Esc.
        state.hold_menu = None;
        state.hold_menu_rest = None;
    }
    if nav_tool_busy {
        // Ein Navigationswerkzeug ist aktiv (TP 8 E2): Klicks gehören ihm, nichts wird gewählt
        // oder hervorgehoben.
        hover_plane_click(state, None);
    } else if !sketching && !grips_busy && crate::hold_menu::input(ui, &response, rect, state) {
        // Klicken und Halten (4831): Das Fenster mit den Flächen unter dem Zeiger steht offen.
    } else if !sketching && state.material_drag.is_some() {
        // Ein Material aus „Physisches Material“ wird gezogen (10b): Körper unter dem Zeiger
        // hervorheben, Loslassen weist zu; sonst nichts (kein Wählen, kein Messen).
        // Ziel ist das Fenster unter dem Zeiger: Das Ziehen beginnt im Fenster „Physisches
        // Material“, kein Druck macht ein Ansichtsfenster aktiv (Spec §5.8).
        let (r, pv) = pane_under_pointer(&responses, state, active);
        crate::material_dialog::view_drop(ui, r, &pv, state);
    } else if !sketching && state.appearance_drag.is_some() {
        // Ein Erscheinungsbild wird gezogen (Task 5): Körper bzw. Fläche unter dem Zeiger
        // hervorheben, Loslassen weist zu.
        let (r, pv) = pane_under_pointer(&responses, state, active);
        crate::appearance_dialog::view_drop(ui, r, &pv, state);
    } else if !sketching && state.calibrate.is_some() {
        // „Kalibrieren“ (Skizzen 9): zwei Punkte auf der Leinwand, dann der Abstand im Feld;
        // nichts wird gewählt oder hervorgehoben.
        state.set_hover(None);
        crate::insert::calibrate::view_input(ui, rect, state, &response);
    } else if !sketching && state.model_pick.as_ref().is_some_and(|p| p.done.is_none()) {
        // „Im Modell wählen“ eines Plug-in-Dialogs: Klick wählt, Esc oder „Abbrechen“ bricht ab.
        model_pick_input(ui, rect, state, &response);
    } else if !sketching
        && !grips_busy
        && state.active_multi_field().is_some()
        && crate::select_drag::input(ui, &response, rect, state, &km)
    {
        // Fenster, Freihand, Malen in einem Dialogfeld mit mehreren Werten (TP 8 Task 6): Das
        // Ergebnis füllt das Feld; Klick und Hover des Felds gelten in diesem Bild nicht.
    } else if !sketching && state.profile_pick.is_some() {
        // Profilwahl eines Dialogs: Klick ohne Ziehen schaltet das Profil unter dem Zeiger um
        // (wie Fusion); Körper werden dabei nicht gewählt.
        state.set_hover(None);
        let at = response
            .hover_pos()
            .and_then(|p| profile_under(state, state.camera(), rect, p));
        // Strg beim Klick wählt ein einzelnes Profil eines Textes (Spec D2); sie zählt auch, wenn
        // sie nur beim Klick selbst gedrückt war (Ereignis und Loslassen im selben Bild).
        let modifiers = click_modifier_set(ui);
        // Hervorgehoben wird, was ein Klick jetzt umschalten würde (mit der gehaltenen Strg).
        let held = ui.input(|i| i.modifiers);
        let hover = match (at, state.profile_pick.as_ref()) {
            (Some(i), Some(pick)) => crate::profile_pick::targets(state, pick.sketch, i, held),
            _ => Vec::new(),
        };
        if let Some(pick) = state.profile_pick.as_mut() {
            pick.hover = hover;
            if response.clicked()
                && let Some(i) = at
            {
                pick.clicked = Some((i, modifiers));
            }
        }
        // Daneben wählt „Extrudieren“ ebene Flächen und Skizzenkurven (Handtest A6).
        if at.is_none()
            && state.extrude_view_pick
            && let Some(filter) = state.plane_pick.as_ref().map(|p| p.filter)
            && let Some(p) = response.hover_pos()
        {
            let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
            let viewport = Vec2::new(rect.width(), rect.height());
            let hit = state.plane_click_at(cursor, viewport, filter);
            hover_plane_click(state, hit);
            if response.clicked()
                && let Some(pp) = state.plane_pick.as_mut()
            {
                match hit {
                    Some(h) => pp.clicked = Some(h),
                    // Ins Leere (auch kein Profil): Das Fenster nimmt eine stehende Meldung zurück.
                    None => pp.missed = true,
                }
            }
        }
    } else if !sketching && state.pending_pick.is_some() {
        // Wahlmodus „Skizzenebene neu festlegen“ (Skizzen 6): Flächen und Ebenen, keine Kanten.
        // Ein Klick setzt die Skizze; Esc oder „Abbrechen“ beenden ohne Änderung.
        match response.hover_pos() {
            Some(p) => {
                let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
                let viewport = Vec2::new(rect.width(), rect.height());
                let hit = state.plane_click_at(cursor, viewport, crate::state::PickFilter::BASES);
                hover_plane_click(state, hit);
                if response.clicked()
                    && let Some(h) = hit
                {
                    state.pick_sketch_plane(h);
                }
            }
            None => hover_plane_click(state, None),
        }
        // „Abbrechen“ von außen (Rad, TP 8 E3) wirkt wie Esc; OK gibt es hier nicht.
        let cancel_request = state.confirm_for(crate::running_command::RunningKind::PickMode)
            == Some(crate::running_command::Confirm::Cancel);
        if cancel_request || (!typing(ui.ctx()) && ui.input(|i| i.key_pressed(egui::Key::Escape))) {
            state.cancel_pending_pick();
        }
    } else if !sketching && grips_busy {
        // Ein Griff des Einfügen-Fensters unter dem Zeiger oder im Zug: kein Klick in die Ansicht.
        hover_plane_click(state, None);
    } else if !sketching && state.com_pick.is_some() {
        // Befehlsfenster „Schwerpunkt“ (10b): Ein Klick auf einen Körper nimmt ihn in das Feld
        // „Körper“ auf oder heraus, statt zu wählen.
        crate::center_of_mass::pick_input(&response, rect, state);
    } else if !sketching && state.boundary_pick.is_some() {
        // Befehlsfenster „Nach Begrenzung auswählen“ (TP 8 E3): Ein Klick auf einen Körper setzt
        // den Schwerpunkt, statt zu wählen.
        crate::select_boundary::pick_input(&response, rect, state);
    } else if !sketching && state.seed_pick.is_some() {
        // Befehlsfenster „Anfangsknoten und Umgrenzung“ (TP 8 E3): Ein Klick auf eine Fläche oder
        // Kante füllt dessen aktives Feld, statt zu wählen.
        crate::select_seed::pick_input(&response, rect, state);
    } else if !sketching && state.interference_pick.is_some() {
        // Befehlsfenster „Interferenz“: wie „Schwerpunkt“ füllt ein Klick auf einen Körper dessen Feld.
        crate::interference::pick_input(&response, rect, state);
    } else if !sketching && state.zebra_pick.is_some() {
        // Befehlsfenster „Zebra-Analyse“ (10e): ebenso.
        crate::zebra_dialog::pick_input(&response, rect, state);
    } else if !sketching && state.curvature_pick.is_some() {
        // Befehlsfenster „Krümmungskarte“ (10f): ebenso.
        crate::curvature_map_dialog::pick_input(&response, rect, state);
    } else if !sketching && state.min_radius_pick.is_some() {
        // Befehlsfenster „Minimalradius“ (10f): ebenso.
        crate::min_radius_dialog::pick_input(&response, rect, state);
    } else if !sketching && state.iso_pick.is_some() {
        // Befehlsfenster „Isokurvenanalyse“ (10h): Klick wählt eine Fläche, Doppelklick den Körper.
        crate::iso_dialog::pick_input(&response, rect, state);
    } else if !sketching && state.comb_pick.is_some() {
        // Befehlsfenster „Krümmungskammanalyse“ (10h): Klick nimmt eine Kante auf oder heraus.
        crate::comb_dialog::pick_input(&response, rect, state);
    } else if !sketching && state.draft_pick.is_some() {
        // Befehlsfenster „Entformschräge“ (10g): Feld „Körper“ ebenso, Feld „Richtung“ nimmt
        // Kante, Fläche oder Ebene.
        crate::draft_dialog::pick_input(&response, rect, state);
    } else if !sketching && state.access_pick.is_some() {
        // Befehlsfenster „Zugänglichkeit“ (10g): ebenso.
        crate::access_dialog::pick_input(&response, rect, state);
    } else if !sketching && state.measure_pick.is_some() {
        // Fenster „Messen“ (10a): Ein Klick füllt dessen aktives Auswahlfeld statt zu wählen.
        measure_input(ui, &response, rect, state);
    } else if !sketching && state.align_dialog.is_some() {
        // Fenster „Ausrichten“ (TP 9): Ecke, Kante, Fangpunkt oder Fläche.
        crate::align_dialog::view_input(&response, rect, state);
    } else if !sketching && state.scale_dialog.as_ref().is_some_and(|d| d.picks_point()) {
        // Fenster „Maßstab“ (TP 9), Feld „Punkt“: Ecken und Punkte.
        crate::scale_dialog::view_input(&response, rect, state);
    } else if !sketching
        && state.plane_pick.is_some()
        && state.snap_pick.as_ref().is_some_and(|p| p.active)
    {
        // Fenster „Benutzerkoordinatensystem (BKS)“, Feld „Fangpunkt“ (TP 7 E3).
        crate::snap_pick::view_input(ui, &response, rect, state);
    } else if !sketching
        && state.plane_pick.is_some()
        && state.hole_pick.as_ref().is_some_and(|p| p.active)
    {
        // Fenster „Bohrung“, Fläche und Punkt (TP 11).
        crate::hole_pick::view_input(&response, rect, state);
    } else if !sketching && let Some(filter) = state.plane_pick.map(|p| p.filter) {
        // Fenster einer Konstruktionsebene (Skizzen 6): Ein Klick füllt dessen aktives
        // Auswahlfeld (mit dem Filter des Felds) statt zu wählen.
        match response.hover_pos() {
            Some(p) => {
                let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
                let viewport = Vec2::new(rect.width(), rect.height());
                let hit = state.plane_click_at(cursor, viewport, filter);
                // Im Fragefenster „Drücken/Ziehen“ hellt das Profil auf, das ein Klick nähme.
                state.press_pull_hover = (filter == crate::press_pull::FILTER)
                    .then(|| press_pull_profile(state, &{ *state.camera() }, rect, p, hit))
                    .flatten();
                let shown = hit.filter(|_| state.press_pull_hover.is_none());
                hover_plane_click(state, shown);
                if response.clicked() {
                    // Trifft der Klick eine Fläche, merkt er sich den Weltpunkt (Strahl und
                    // Abstand des Treffers): „Achse lotrecht an Punkt“ speichert ihn.
                    let at = match hit {
                        Some(crate::plane_dialog::PlaneClick::View(Pick::Face(_))) => state
                            .face_point_under(cursor, viewport)
                            .map(|(_, _, at)| at),
                        _ => None,
                    };
                    if filter == crate::press_pull::FILTER {
                        state.press_pull_profile = state.press_pull_hover.take();
                    }
                    if let Some(pick) = state.plane_pick.as_mut() {
                        pick.hit = at;
                        match hit {
                            Some(h) => pick.clicked = Some(h),
                            // Ins Leere: Das Fenster nimmt eine stehende Meldung zurück.
                            None => pick.missed = true,
                        }
                    }
                }
            }
            None => hover_plane_click(state, None),
        }
    } else if !sketching
        && !grips_busy
        && crate::select_drag::input(ui, &response, rect, state, &km)
    {
        // Ziehauswahl (Fenster, Freihand, Malen; TP 8): Klick, Hover, Esc und Rechtsklick der
        // Ansicht gelten in diesem Bild nicht.
    } else if !sketching {
        // Auswahl (nicht über dem Würfel; dort ist die Ansicht nicht „hovered“)
        match response.hover_pos() {
            // Das Schwerpunkt-Symbol liegt vorn: Ein Klick darauf wählt die Analyse (10b).
            // Beim Markieren von Kanten (Verrunden, Fase) gilt der Klick der Kante.
            Some(p)
                if !state.edge_picking
                    && crate::center_of_mass::glyph_under(state, rect, p).is_some() =>
            {
                hover_plane_click(state, None);
                if let Some(id) = crate::center_of_mass::glyph_under(state, rect, p) {
                    if response.clicked() {
                        state.select_analysis(id);
                    }
                    let tip = crate::center_of_mass::tooltip_text(state, id);
                    response.clone().on_hover_text(tip);
                }
            }
            Some(p) => {
                let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
                let viewport = Vec2::new(rect.width(), rect.height());
                // Klick und Hover folgen dem Auswahlfilter und der Priorität des Nutzers.
                let hit = state.select_click_at(cursor, viewport);
                // Eine auswählbare Leinwand vorn gewinnt beim Zeigen und beim Klick (nicht beim
                // Markieren von Kanten); der Filter „Leinwand“ kann sie ausschalten.
                let canvas = !state.edge_picking
                    && state.tools.filter.canvas
                    && state.hover_canvas(cursor, viewport);
                hover_plane_click(state, if canvas { None } else { hit });
                if response.clicked()
                    && canvas
                    && let Some(id) = state.canvas_hover
                {
                    let (ctrl, shift) = click_modifiers(ui);
                    state.select_canvas_with(id, SelectMode::from_modifiers(ctrl, shift));
                } else if response.clicked() {
                    use crate::plane_dialog::PlaneClick;
                    match hit {
                        Some(PlaneClick::View(Pick::Edge(e))) if state.edge_picking => {
                            let extend = ui.input(|i| i.modifiers.shift);
                            state.toggle_edge_mark(e, extend);
                        }
                        Some(PlaneClick::Standard(p)) => {
                            let (ctrl, shift) = click_modifiers(ui);
                            state.select_origin_plane_with(
                                p,
                                SelectMode::from_modifiers(ctrl, shift),
                            );
                        }
                        // Beim Markieren von Kanten (Dialoge) ersetzt der Klick immer.
                        Some(PlaneClick::View(h)) if state.edge_picking => {
                            state.set_selection(Some(h));
                        }
                        // Strg schaltet das getroffene Element um, Umschalt fügt hinzu (wie
                        // Fusion); Strg zählt auch, wenn es nur beim Klick selbst gedrückt war.
                        Some(PlaneClick::View(h)) => {
                            let (ctrl, shift) = click_modifiers(ui);
                            state.note_face_click(h, cursor, viewport);
                            state.apply_selection(&[h], SelectMode::from_modifiers(ctrl, shift));
                        }
                        // Ein Klick ins Leere hebt die Auswahl nur ohne Strg und Umschalt auf;
                        // wie in Fusion samt aktivem Körper (Baum, „Eigenschaften“), außer beim
                        // Markieren von Kanten (dort bleibt alles wie bisher).
                        None => {
                            let (ctrl, shift) = click_modifiers(ui);
                            if !ctrl && !shift {
                                if state.edge_picking {
                                    state.set_selection(None);
                                } else {
                                    state.apply_selection(&[], SelectMode::Replace);
                                }
                            }
                        }
                    }
                } else if let Some(at) = marking_click {
                    // Rechtsklick ohne Zug (Markierungsmenü, TP 8 E3, Spec §5.1): Ein nicht
                    // gewähltes Objekt unter dem Zeiger wird gewählt, die Liste zeigt seine Zeile;
                    // ein gewähltes behält die Auswahl, die leere Fläche auch.
                    use crate::plane_dialog::PlaneClick;
                    state.body_pick_face = None;
                    // Ebene, Achse, Grundebene oder Leinwand (TP 8).
                    let set_target = match hit {
                        _ if state.edge_picking => None,
                        _ if canvas => state.canvas_hover.map(Pick::Canvas),
                        Some(PlaneClick::View(h @ (Pick::Plane(_) | Pick::Axis(_)))) => Some(h),
                        Some(PlaneClick::Standard(p)) => Some(Pick::OriginPlane(p)),
                        _ => None,
                    };
                    match hit {
                        _ if set_target.is_some() => {
                            if let Some(pick) = set_target {
                                state.select_set_pick(pick);
                            }
                        }
                        // Fertige Skizzengeometrie (Skizzen 12).
                        Some(PlaneClick::View(
                            h @ (Pick::SketchCurve { .. } | Pick::SketchPoint { .. }),
                        )) => {
                            crate::marking_menu::list::select_under_pointer(state, Some(h));
                        }
                        // Körper (10b): Ein Körper der Mehrfachauswahl behält sie, ebenso ein
                        // Element, das schon zur Auswahl gehört (TP 8 §5.7).
                        Some(PlaneClick::View(
                            h @ (Pick::Face(_) | Pick::Edge(_) | Pick::Vertex { .. }),
                        )) if !state.edge_picking => {
                            let cursor = glam::Vec2::new(at.x - rect.left(), at.y - rect.top());
                            let view = glam::Vec2::new(rect.width(), rect.height());
                            state.note_face_click(h, cursor, view);
                            crate::marking_menu::list::select_under_pointer(state, Some(h));
                            // Fläche unter dem Rechtsklick („Erscheinungsbild der Fläche
                            // entfernen“).
                            state.body_pick_face = state
                                .pick_face_under(cursor, view)
                                .map(|f| (f.body, f.face));
                        }
                        _ => {}
                    }
                }
            }
            // Zeiger über einem anderen Fenster: Hover mit dessen Kamera (Spec §5.8).
            None => {
                let hit = responses
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| *i != active)
                    .find_map(|(i, r)| Some((i, r.hover_pos()?)))
                    .and_then(|(i, p)| {
                        let pv = state.panes().panes()[i].view();
                        let cursor = Vec2::new(p.x - pv.rect.left(), p.y - pv.rect.top());
                        let viewport = Vec2::new(pv.rect.width(), pv.rect.height());
                        state.select_click_at_in(&pv.camera, cursor, viewport)
                    });
                hover_plane_click(state, hit);
            }
        }
        // Esc leert die Auswahl wie ein Klick ins Leere, samt aktivem Körper (außer beim
        // Markieren von Kanten).
        if !typing(ui.ctx()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            if state.edge_picking {
                state.set_selection(None);
            } else {
                state.apply_selection(&[], SelectMode::Replace);
            }
            state.clear_edge_marks();
        }
    }
    // Rad und Liste des Markierungsmenüs über der Ansicht (TP 8 E3).
    crate::marking_menu::view::show(ui, state);
    // Eine mit Rechtsklick abgebrochene Ziehauswahl: Der Rechtsklick beim Loslassen ist oben
    // geschluckt; danach gilt die rechte Taste wieder.
    if state.drag_right_abort && !ui.input(|i| i.pointer.secondary_down()) {
        state.drag_right_abort = false;
    }

    // Eine Ansichtsaktion hat die Zahl der Fenster geändert (Leiste, Doppelklick „Mehrere
    // Ansichten“): Rechtecke und Einpassung neu, dann gleich mit der neuen Aufteilung zeichnen.
    let count = state.panes().panes().len();
    let (rects, frees) = if count == rects.len() {
        (rects, frees)
    } else {
        ui.ctx().request_repaint();
        layout_panes(state, area, area_free, count)
    };
    // Was in jedem Bild einmal abgeglichen wird, vor den Fenstern; alle Fenster bekommen
    // dieselben Leinwände (gemeinsame GPU-Puffer).
    let (canvases, canvas_textures) = sync_frame(ui, state);
    for (i, &(scene_slot, sketches_slot)) in slots.iter().enumerate().take(count) {
        // Der Würfel steht nur im aktiven Fenster; sein Hover gilt, wenn es noch dasselbe ist.
        let cube = (i == state.panes().active_index()).then_some(if i == active {
            cube_paint
        } else {
            (None, false)
        });
        paint_pane(
            ui,
            state,
            i,
            frees[i],
            &PaneFrame {
                painter: painter.with_clip_rect(rects[i]),
                scene_slot,
                sketches_slot,
                cube,
                sketching,
                canvases: canvases.clone(),
                canvas_textures: canvas_textures.clone(),
            },
        );
    }
    if count > 1 {
        paint_pane_lines(&painter, &rects, state.panes().active_index(), state.dark);
    }
}

/// Würfel und Home-Knopf des Fensters `pane` im Würfelfeld `cube` (Fensterhöhe `height` für
/// das Schwenken): Eingabe und Hover. Liefert den Zeiger über dem Würfel, ob am Würfel gezogen
/// wird und ob der Home-Knopf unter dem Zeiger liegt.
fn cube_input(
    ui: &mut egui::Ui,
    state: &mut AppState,
    km: &keymap::Keymap,
    pane: usize,
    cube: Rect,
    height: f32,
) -> (Option<Pos2>, bool, bool) {
    let cube_response = ui.interact(
        cube,
        pane_widget_id(ui, "planora-view-cube", pane),
        Sense::click_and_drag(),
    );
    let cube_dragging = cube_drag_active(ui, &cube_response, pane);
    let primary_held = ui.input(|i| i.pointer.primary_down());
    let cube_action = if cube_dragging && cube_response.is_pointer_button_down_on() {
        // Linksziehen ohne Umschalttasten dreht fest, unabhängig von der Belegung (TP 8);
        // mit Umschalttasten geschieht nichts.
        let plain = ui.input(|i| {
            let m = i.modifiers;
            !(m.ctrl || m.command || m.shift || m.alt)
        });
        plain.then_some(Action::ViewOrbit)
    } else if primary_held {
        None
    } else {
        // Andere Tasten (Mitte) wie in der Ansicht nach der Belegung.
        keymap::mouse::drag_action(km, ui, &cube_response, NAV_DRAGS)
    };
    let d = ui.input(|i| i.pointer.delta());
    match cube_action {
        // Der Druck hat das Fenster aktiv gemacht: Schwenken folgt „Ansichten synchronisieren“.
        Some(Action::ViewPan) if pane == state.panes().active_index() => {
            state.pan_zoom(|c| c.pan(d.x, d.y, height));
        }
        Some(Action::ViewPan) => state.panes_mut().panes_mut()[pane]
            .camera
            .pan(d.x, d.y, height),
        Some(Action::ViewOrbit) => state.panes_mut().panes_mut()[pane].camera.orbit(d.x, d.y),
        _ => {}
    }
    // Rechtsklick auf den Würfel: Start und Kameraart (wie in Fusion).
    cube_response.context_menu(|ui| cube_menu(ui, state, pane));
    let cube_hover = cube_response.hover_pos();
    // Der Würfel steht in seiner eigenen Ausrichtung (Rahmen „Vorne“ des Dokuments).
    let camera = state.panes().panes()[pane]
        .camera
        .in_frame(state.cube_frame());
    let region_at = |p: Pos2| cube_region_at(&camera, cube, p);
    let hovered_region = cube_hover.and_then(region_at);
    if cube_response.clicked()
        && !cube_dragging
        && let Some(region) = cube_response
            .interact_pointer_pos()
            .and_then(region_at)
            .or(hovered_region)
    {
        state.set_view_region(region);
    }
    if let Some(region) = hovered_region
        && !cube_dragging
    {
        cube_response.on_hover_text(planora_i18n::tr!("view-cube-hover", name = region.name()));
    }
    let home_response = ui.interact(
        home_rect(cube),
        pane_widget_id(ui, "planora-view-home", pane),
        Sense::click_and_drag(),
    );
    home_response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            planora_i18n::tr!("view-home-label"),
        )
    });
    if home_response.clicked() {
        state.go_home();
    }
    let home_hovered = home_response.hovered();
    home_response.on_hover_text(planora_i18n::tr!("view-home-hint"));
    (cube_hover, cube_dragging, home_hovered)
}

/// Id eines Widgets je Fenster; das erste Fenster behält die Id der Einzelansicht.
fn pane_widget_id(ui: &egui::Ui, name: &'static str, pane: usize) -> egui::Id {
    match pane {
        0 => ui.scope_id().with(name),
        _ => ui.scope_id().with((name, pane)),
    }
}

/// `free` auf das Rechteck `rect` begrenzt; leer oder zu klein zählt als „kein Feld“.
pub(crate) fn pane_free(rect: Rect, free: Option<Rect>) -> Option<Rect> {
    free.map(|f| f.intersect(rect))
        .filter(|f| f.width() >= 1.0 && f.height() >= 1.0)
}

/// Macht das Fenster unter dem Zeiger aktiv, wenn in diesem Bild eine Maustaste gedrückt oder
/// das Rad gedreht wurde (Spec §5.8), nicht aber während einer Ziehauswahl (sie bleibt in ihrem
/// Fenster). Über einem Feld oder Menü darüber liegt der Zeiger in keinem Fenster. `true`, wenn
/// dadurch ein anderes Fenster aktiv wurde.
fn activate_pane_under_pointer(
    ui: &egui::Ui,
    state: &mut AppState,
    responses: &[egui::Response],
) -> bool {
    if responses.len() < 2 || state.drag_select.is_some() {
        return false;
    }
    let pressed_or_wheel = ui.input(|i| {
        i.pointer.any_pressed()
            || i.events
                .iter()
                .any(|e| matches!(e, egui::Event::MouseWheel { .. } | egui::Event::Zoom(_)))
    });
    let Some(under) = responses
        .iter()
        .position(egui::Response::contains_pointer)
        .filter(|_| pressed_or_wheel)
    else {
        return false;
    };
    if under == state.panes().active_index() {
        return false;
    }
    state.activate_pane(under);
    true
}

/// Antwort und Ansicht des Fensters unter dem Zeiger; ohne eines das aktive `active`.
fn pane_under_pointer<'a>(
    responses: &'a [egui::Response],
    state: &AppState,
    active: usize,
) -> (&'a egui::Response, crate::view_panes::PaneView) {
    let i = responses
        .iter()
        .position(egui::Response::contains_pointer)
        .unwrap_or(active)
        .min(responses.len() - 1);
    // Die Zahl der Fenster kann sich in diesem Bild schon geändert haben (Leiste).
    let pane = i.min(state.panes().panes().len() - 1);
    (&responses[i], state.panes().panes()[pane].view())
}

/// Was die Zeichnung eines Fensters aus dem Bild des Ansichtsfeldes mitbringt: Maler, die beiden
/// reservierten Plätze (Szene, Skizzen) und der Zustand des Würfels unter dem Zeiger.
struct PaneFrame {
    painter: egui::Painter,
    scene_slot: egui::layers::ShapeIdx,
    sketches_slot: egui::layers::ShapeIdx,
    /// Nur im aktiven Fenster: Zeiger über dem Würfel (nicht während des Ziehens am Würfel) und
    /// ob der Home-Knopf unter dem Zeiger liegt. `None` = kein Würfel.
    cube: Option<(Option<Pos2>, bool)>,
    sketching: bool,
    /// Leinwände dieses Bildes, für alle Fenster dieselben ([`sync_frame`]).
    canvases: Vec<planora_render::CanvasDraw>,
    canvas_textures: Vec<planora_render::CanvasTexture>,
}

/// Was in jedem Bild einmal vor dem Zeichnen der Fenster abgeglichen wird (Stil und Marken der
/// Szene, Analysen im Hintergrund); liefert die Leinwände des Bildes mit ihren Bildern (Vertrag
/// mit der GPU), die jedes Fenster gleich bekommt.
fn sync_frame(
    ui: &egui::Ui,
    state: &mut AppState,
) -> (
    Vec<planora_render::CanvasDraw>,
    Vec<planora_render::CanvasTexture>,
) {
    // 3D-Szene mit den Leinwänden (je gezeichneter Leinwand ihr Bild, Vertrag mit der GPU).
    let (canvases, canvas_textures) = state.canvas_frame_data();
    // Ein Bild wird noch entschlüsselt: bald neu zeichnen, dann erscheint es.
    if state.canvas_textures.pending() {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
    // Material zugewiesen, entfernt oder rückgängig: Farbe und Glanz neu (Erscheinungsbild §8).
    state.sync_scene_styles();
    // Ziel beim Ziehen eines Materials und Mehrfachauswahl ganz gefärbt (Z-10b-3).
    state.sync_body_marks();
    // Kleinster Radius der Minimalradius-Analysen (10f): Aufträge im Hintergrund, bis dahin
    // weiter zeichnen.
    if crate::min_radius_cache::update(state) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
    }
    // Isokurven (10h): Aufträge je Fläche im Hintergrund, bis dahin weiter zeichnen.
    if crate::isocurve_cache::update(state) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
    }
    // Scharfe Kanten der Minimalradius-Analysen (10f): im Hintergrund gesucht, bis dahin weiter
    // zeichnen.
    if crate::sharp_edges::sync(state) {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(30));
    }
    // Zebra-Analysen: Zuordnung und Puffer nach dem Aussehen der Szene abstimmen (Task 8).
    crate::zebra::sync(state);
    // Linien und Kämme der Isokurven- und Kamm-Analysen (10h) nach dem Stand des Caches.
    crate::shape_view::sync(state);
    (canvases, canvas_textures)
}

/// Zeichnet Szene, Overlays und Würfel des Fensters `pane` mit dessen Kamera und Bereich
/// (`ViewPane::rect`). Griffe und Eingabefelder gehören dem aktiven Fenster und zeichnen nur
/// dort. `free` ist das freie Rechteck des Fensters für den Würfel.
fn paint_pane(
    ui: &mut egui::Ui,
    state: &mut AppState,
    pane: usize,
    free: Option<Rect>,
    frame: &PaneFrame,
) {
    let pv = state.panes().panes()[pane].view();
    let cam = pv.camera;
    let rect = pv.rect;
    let PaneFrame {
        painter,
        scene_slot,
        sketches_slot,
        cube: cube_paint,
        sketching,
        canvases,
        canvas_textures,
    } = frame;
    let active = pane == state.panes().active_index();
    let (scene_slot, sketches_slot) = (*scene_slot, *sketches_slot);
    let cube = cube_rect(free.unwrap_or(rect));
    // Fertige Skizzen, Profile eines Dialogs, Konstruktionsebenen und die geöffnete Skizze mit
    // Tiefenprüfung auf der GPU (Skizzen 12): Körper verdecken sie. Ebenen zuerst, darüber die
    // fertigen Skizzen, zuletzt die geöffnete (Kurven, Vorschau, Profilflächen).
    let view = stroke_view(&cam, rect, ui.ctx().pixels_per_point());
    let mut strokes = Vec::new();
    sketch_view::plane_strokes(state, &view, &mut strokes);
    sketch_view::construction_axis_strokes(state, &view, &mut strokes);
    sketch_view::construction_point_strokes(state, &cam, &view, &mut strokes);
    sketch_view::ucs_strokes(state, &cam, &view, &mut strokes);
    // Genaue Konturen des Querschnitts liegen in der Schnittfläche (10c).
    sketch_view::section_contour_strokes(state, &view, &mut strokes);
    // Isokurven und Krümmungskämme (10h) laufen als Weltstriche über den Shader-Weg.
    sketch_view::finished_sketch_strokes(state, &view, &mut strokes);
    // Kosmetische Gewinde der Bohrungen (TP 11).
    crate::thread_strokes::thread_strokes(state, &view, &mut strokes);
    sketch_view::open_sketch_strokes(state, &cam, &view, &mut strokes);
    // Messlinien des Fensters „Messen“ (10a), zuletzt, damit sie über den Skizzen liegen.
    if let Some(v) = &state.measure_view {
        crate::measure_overlay::strokes_of(v, state, &view, &mut strokes);
    }
    // Form des Fensters „Nach Begrenzung auswählen“ (TP 8 E3); Körper verdecken sie.
    crate::select_boundary::strokes(state, &view, &mut strokes);
    let moved = state.moved_bodies();
    painter.set(
        scene_slot,
        eframe::egui_wgpu::Callback::new_paint_callback(
            rect,
            ViewportCallback {
                view_proj: cam.view_proj().to_cols_array_2d(),
                light_dir: cam.light_dir().to_array(),
                // Glanzlicht: parallel weit entlang der Blickachse (gleiche Blickrichtung).
                eye: cam.shading_eye().to_array(),
                scene: state.scene.clone(),
                scene_version: state.scene_version,
                // Raster und Achsen folgen der Kamera: je Bild neu, ohne die Szene anzufassen.
                grid: scene_lines(state, &cam),
                canvases: canvases.clone(),
                canvas_textures: canvas_textures.clone(),
                strokes,
                world_strokes: crate::shape_view::world_strokes(state).map(|strokes| {
                    planora_render::WorldStrokeDraw {
                        strokes,
                        uniform: planora_render::WorldStrokeUniform::new(
                            &view,
                            crate::shape_view::section_cut(state),
                        ),
                    }
                }),
                // Slice und Querschnitt schneiden nur die Körper (Skizzen 12, Spec 3; 10c).
                // Slice je Fenster für dessen Kameraseite (Spec §5.8).
                slice: state.active_slice(&cam),
                section: crate::section_analysis::section_draw(state),
                // Überschneidungen der Interferenz: durchscheinend über dem Modell.
                overlay: overlay_with_extrude(state, cam.shading_eye().as_dvec3()),
                // Zebra-Analysen der Modellansicht (nie Zeichnungen, Exporte, Vorschaubilder).
                // Während der Vorschau beim Verschieben entfallen sie: Sie zeichnen die Körper an
                // der alten Stelle.
                analysis: crate::zebra::draw(state, &cam).filter(|_| moved.is_none()),
                moved,
                // Darstellungsstil dieses Fensters.
                style: state.panes().panes()[pane].style,
                viewport_px: (rect.size() * ui.ctx().pixels_per_point()).into(),
                // Eigene GPU-Puffer je Fenster (Task 19).
                pane,
            },
        ),
    );
    // Rahmen der gewählten Leinwand (Hervorhebung wie die Zeile im Baum).
    let mut overlay = crate::canvas::canvas_outlines(state, &pv);
    // Was von den fertigen Skizzen obenauf bleibt (Krümmungskamm).
    overlay.extend(sketch_view::finished_sketch_shapes(state, &pv));
    // Maße fertiger Skizzen mit „Maße anzeigen“ (Skizzen 12, Task 9): nur zur Ansicht.
    overlay.extend(sketch_view::finished_dimension_shapes(
        painter.ctx(),
        state,
        &pv,
    ));
    overlay.extend(sketch_view::insert_preview_shapes(state, &pv));
    // Vorschau der Isokurven (Skizzen 11b).
    overlay.extend(sketch_view::iso_preview_shapes(state, &pv));
    // Namen der Ebenen (Objektsichtbarkeit, TP 7 E3): nur gemalt, sie fangen keine Klicks ab.
    overlay.extend(crate::object_visibility::label_shapes(
        painter.ctx(),
        state,
        &pv,
    ));
    // Ecken und Achsen, die ein offener Dialog gewählt hat (Task H3).
    overlay.extend(sketch_view::dialog_mark_shapes(state, &pv));
    // Schilder, Endpunkte und Fangsymbole des Messens: immer obenauf, nie verdeckt (10a).
    if let Some(v) = &state.measure_view {
        overlay.extend(crate::measure_overlay::labels_of(
            painter.ctx(),
            v,
            state,
            &pv,
        ));
    }
    // Fangsymbole nur bei eingeschaltetem Fangen und ohne Umschalt (Spec §7).
    let shift = ui.input(|i| i.modifiers.shift);
    if let Some(h) = state
        .measure_pick
        .filter(|p| p.snap_on && !shift)
        .and_then(|p| p.hover)
    {
        overlay.extend(crate::measure_overlay::snap_marks(state, &h, &pv));
    }
    // Punkte und Linie des Kalibrierens über allem anderen der Szene.
    overlay.extend(crate::insert::calibrate::shapes(state, &pv));
    // Körper unter dem Zeiger beim Ziehen eines Materials (10b).
    overlay.extend(crate::material_dialog::drop_outline(state, &pv));
    overlay.extend(crate::appearance_dialog::drop_outline(state, &pv));
    overlay.extend(crate::material_dialog::selection_outline(state, &pv));
    // Körper im Feld des Befehlsfensters „Schwerpunkt“ und die Symbole selbst: ganz vorn (10b).
    overlay.extend(crate::center_of_mass::pick_outlines(state, &pv));
    overlay.extend(crate::interference::pick_outlines(state, &pv));
    overlay.extend(crate::zebra_dialog::pick_outlines(state, &pv));
    overlay.extend(crate::curvature_map_dialog::pick_outlines(state, &pv));
    overlay.extend(crate::min_radius_dialog::pick_outlines(state, &pv));
    overlay.extend(crate::iso_dialog::pick_outlines(state, &pv));
    overlay.extend(crate::comb_dialog::pick_outlines(state, &pv));
    overlay.extend(crate::draft_dialog::pick_outlines(state, &pv));
    overlay.extend(crate::access_dialog::pick_outlines(state, &pv));
    overlay.extend(crate::select_boundary::pick_outlines(state, &pv));
    overlay.extend(crate::select_seed::pick_outlines(state, &pv));
    overlay.extend(crate::hold_menu::outlines(state, &pv));
    overlay.extend(crate::center_of_mass::glyph_shapes(state, &pv));
    // Rahmen, Linienzug oder Weg einer laufenden Ziehauswahl (TP 8) obenauf, nur im Fenster, in
    // dem sie begann (ohne Ziehauswahl der Rahmen des Fenster-Zooms im aktiven).
    let drag_pane = state
        .drag_select
        .as_ref()
        .map_or(state.panes().active_index(), |d| d.pane);
    if pane == drag_pane {
        overlay.extend(crate::select_drag::shapes(state, &pv));
    }
    painter.set(sketches_slot, Shape::Vec(overlay));
    // Die offene Skizze in den anderen Fenstern (Spec §5.8): Punkte, Zeichen und Maße mit der
    // Kamera dieses Fensters, nur gemalt; im aktiven zeichnet `sketch_view::show_overlay_in`.
    if *sketching && !active {
        sketch_view::paint_inactive(ui, painter, rect, &cam, state);
    }
    // Griffe zeichnen nur im aktiven Fenster (Spec §5.8).
    if active {
        // Griffe eines Einfügen-Fensters über allem (Modell und Skizze).
        sketch_view::paint_insert_grips(painter, rect, state);
        // Griffe von Rundung und Fase in der Skizze (wie Fusion).
        sketch_view::paint_kind_grips(painter, rect, state);
    }
    // Ziehgriff eines Ebenen-Fensters (Abstand oder Winkel).
    if !*sketching && active {
        crate::plane_grip::paint(painter, rect, state);
        // Griffe des Fensters „Extrudieren“ (Abstand je Seite, Konuswinkel).
        crate::extrude_grip::paint(painter, rect, state);
        // Winkelgriffe des Fensters „Drehen“.
        crate::revolve_grip::paint(painter, rect, state);
        // Griffe des Fensters „Bohrung“ (Tiefe, Durchmesser).
        crate::hole_grip::paint(painter, rect, state);
        crate::hole_pick::paint_edges(painter, rect, state);
        crate::taper_grip::paint(painter, rect, state);
        // Griffe und Kästchen des Fensters „Anordnung“ (TP 12).
        crate::pattern_grip::paint(painter, rect, state);
        // Maßgriffe des Fensters „Nach Begrenzung auswählen“.
        crate::select_boundary::paint(painter, rect, state);
        // Versatzpfeile und Winkelbögen des Fensters „Benutzerkoordinatensystem (BKS)“.
        crate::ucs_grip::paint(painter, rect, state);
        // Triade der freien Verschiebung (TP 9).
        crate::move_triad::paint(painter, rect, state);
        // Pfeile des Fensters „Maßstab“ (TP 9).
        crate::scale_grip::paint(painter, rect, state);
        // Pfeil der Zugrichtung des Fensters „Entformschräge“ (10g).
        crate::draft_dialog::paint_arrow(painter, rect, state);
    }

    // Drehpunkt des Orbits als kleiner Kreis (nur im Modell, solange einer gesetzt ist).
    if !*sketching
        && let Some(p) = state
            .panes()
            .panes()
            .get(pane)
            .and_then(|v| crate::nav_tool::pivot_mark(v, rect))
    {
        let accent = crate::theme::sketch_colors(state.dark).selected;
        painter.circle_stroke(
            p,
            crate::nav_tool::PIVOT_MARK_RADIUS,
            egui::Stroke::new(1.5, accent),
        );
    }

    // Würfel mit der endgültigen Kamera zeichnen (nach einem Klick schon in der neuen Ansicht).
    // Der Würfel in seiner Ausrichtung (Rahmen „Vorne“ des Dokuments).
    if let Some((hover, home_hovered)) = *cube_paint {
        let cube_cam = cam.in_frame(state.cube_frame());
        paint_cube(painter, &cube_cam, state.dark, cube, hover, home_hovered);
    }
}

/// Trennlinien (1 px) zwischen den Fenstern `rects` (2×2) und der Rahmen (2 px, Akzentfarbe)
/// des aktiven Fensters `active` (Spec §5.8).
fn paint_pane_lines(painter: &egui::Painter, rects: &[Rect], active: usize, dark: bool) {
    let line = theme::pane_separator(dark);
    let area = rects.iter().fold(Rect::NOTHING, |a, r| a.union(*r));
    if let Some(tl) = rects.first() {
        // Senkrecht zwischen linker und rechter Spalte, waagerecht zwischen den Zeilen.
        let (x, y) = (tl.max.x, tl.max.y);
        let vertical = Rect::from_x_y_ranges(x..=x + 1.0, area.y_range());
        let horizontal = Rect::from_x_y_ranges(area.x_range(), y..=y + 1.0);
        painter.rect_filled(vertical, 0.0, line);
        painter.rect_filled(horizontal, 0.0, line);
    }
    if let Some(r) = rects.get(active) {
        let stroke = egui::Stroke::new(2.0, theme::pane_active_frame(dark));
        painter.rect_stroke(*r, 0.0, stroke, egui::StrokeKind::Inside);
    }
}

/// Umschalttasten beim Klick in diesem Bild: gehalten oder nur beim Klickereignis gedrückt
/// (Ereignis und Loslassen im selben Bild).
fn click_modifier_set(ui: &egui::Ui) -> egui::Modifiers {
    ui.input(|i| {
        i.events.iter().fold(i.modifiers, |m, e| match e {
            egui::Event::PointerButton { modifiers, .. } => m | *modifiers,
            _ => m,
        })
    })
}

/// Strg (oder Befehl) und Umschalt beim Klick in diesem Bild ([`click_modifier_set`]).
fn click_modifiers(ui: &egui::Ui) -> (bool, bool) {
    let m = click_modifier_set(ui);
    (m.command || m.ctrl, m.shift)
}

/// Rechtecke der `count` Fenster in `area` (2×2 mit Trennlinien) und ihre Schnittmengen mit dem
/// freien Rechteck `free` (Bildmitte, Einpassen, Würfel, Home-Knopf); setzt sie in die Fenster
/// und passt deren Kameras daran an.
fn layout_panes(
    state: &mut AppState,
    area: Rect,
    free: Option<Rect>,
    count: usize,
) -> (Vec<Rect>, Vec<Option<Rect>>) {
    state.panes_mut().free = free;
    let rects = crate::view_panes::pane_rects(area, count);
    let frees: Vec<Option<Rect>> = rects.iter().map(|r| pane_free(*r, free)).collect();
    for (i, (pane, r)) in state
        .panes_mut()
        .panes_mut()
        .iter_mut()
        .zip(&rects)
        .enumerate()
    {
        pane.rect = *r;
        fit_pane_camera(&mut pane.camera, *r, frees[i]);
    }
    (rects, frees)
}

/// Eingabe der Ansicht für das Fenster „Messen“ (10a), im Modell und in der offenen Skizze
/// (Task 8): Was der Zeiger trifft, wird Hover, ein Klick füllt das aktive Auswahlfeld statt zu
/// wählen. Strg rastet auf den nächsten Fangpunkt ein, Umschalt blendet Fangpunkte aus; beide
/// zählen auch, wenn sie nur beim Klick selbst gedrückt waren. Ohne offenes Fenster nichts.
pub(crate) fn measure_input(
    ui: &egui::Ui,
    response: &egui::Response,
    rect: Rect,
    state: &mut AppState,
) {
    let Some(pick) = state.measure_pick else {
        return;
    };
    let clicked_mods = click_modifier_set(ui);
    let held = ui.input(|i| i.modifiers);
    let mods = |m: egui::Modifiers| crate::measure_target::Mods {
        ctrl: m.command || m.ctrl,
        shift: m.shift,
    };
    let (mut hover, mut clicked) = (None, None);
    if let Some(p) = response.hover_pos() {
        let cursor = Vec2::new(p.x - rect.left(), p.y - rect.top());
        let viewport = Vec2::new(rect.width(), rect.height());
        let at = |m| {
            crate::measure_target::measure_pick(
                state,
                cursor,
                viewport,
                pick.filter,
                pick.snap_on,
                m,
            )
        };
        hover = at(mods(held));
        if response.clicked() {
            clicked = at(mods(clicked_mods));
        }
    }
    state.set_hover(crate::measure_dialog::highlight(hover));
    if let Some(p) = state.measure_pick.as_mut() {
        p.hover = hover;
        if clicked.is_some() {
            p.clicked = clicked;
        }
    }
}

#[cfg(test)]
#[path = "viewport_cube_tests.rs"]
mod cube_tests;

/// Überlagerung des Bildes: die Überschneidungen der Interferenz, dazu die Vorschau des
/// Fensters „Extrudieren“ (durchscheinend über dem Modell).
fn overlay_with_extrude(state: &AppState, eye: glam::DVec3) -> planora_render::OverlayDraw {
    let mut out = crate::interference::overlay_of(state, eye);
    if let Some(pv) = state.extrude_preview.as_ref() {
        let more = pv.overlay(state.dark, eye);
        out.triangles.extend(more.triangles);
        out.lines.extend(more.lines);
    }
    out
}
