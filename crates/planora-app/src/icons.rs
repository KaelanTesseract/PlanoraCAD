use crate::state::BodyKind;
use crate::{fonts, theme};
use egui::{Color32, Painter, Pos2, Rect, Stroke, pos2, vec2};

// ---------------------------------------------------------------------------------------------
// Symbole aus der Symbolschrift (Phosphor Light, MIT)
// ---------------------------------------------------------------------------------------------

/// Ein Symbol je Menüpunkt und Leistenschalter. Die Zuordnung zu Phosphor-Namen steht in
/// `TABLE`; die Codepunkte stammen aus `assets/fonts/Phosphor-Light-style.css`, und der Test
/// `glyphs_match_the_phosphor_stylesheet` prüft sie dagegen. Aktionen ohne passendes
/// Phosphor-Symbol stehen unter `HandIcon` bzw. bei den gezeichneten Funktionen weiter unten.
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Icon {
    /// Phosphor `file-plus`.
    New,
    /// Phosphor `floppy-disk`.
    Save,
    /// Phosphor `floppy-disk-back`.
    SaveAs,
    /// Phosphor `x`.
    Close,
    /// Phosphor `export`.
    Export,
    /// Phosphor `download-simple`.
    Import,
    /// Phosphor `sign-out`.
    Quit,
    /// Phosphor `info`.
    About,
    /// Phosphor `cube`.
    Box,
    /// Phosphor `cylinder`.
    Cylinder,
    /// Phosphor `sphere`.
    Sphere,
    /// Phosphor `pencil-simple-line`.
    SketchOnPlane,
    /// Phosphor `arrow-line-up`.
    Extrude,
    /// Phosphor `arrow-arc-right`.
    Revolve,
    /// Phosphor `union`.
    Union,
    /// Phosphor `subtract`.
    Subtract,
    /// Phosphor `intersect`.
    Intersect,
    /// Phosphor `arrows-out-cardinal`.
    Move,
    /// Phosphor `skip-forward`.
    ToTimelineEnd,
    /// Phosphor `cube-focus`.
    ViewFace,
    /// Phosphor `cube-transparent`.
    ViewIso,
    /// Phosphor `corners-out`.
    FitAll,
    /// Phosphor `moon`.
    ThemeDark,
    /// Phosphor `sun`.
    ThemeLight,
    /// Phosphor `clock-counter-clockwise`.
    PanelVersions,
    /// Phosphor `eye`.
    Visible,
    /// Phosphor `eye-slash`.
    Hidden,
    /// Phosphor `pencil-ruler`.
    NewDrawing,
    /// Phosphor `file-text`.
    OpenDrawing,
    /// Phosphor `arrow-u-up-left`.
    ToModel,
    /// Phosphor `plus-square`.
    AddView,
    /// Phosphor `magic-wand`.
    SuggestDimensions,
    /// Phosphor `ruler`.
    DimensionTool,
    /// Phosphor `frame-corners`.
    FitSheet,
    /// Phosphor `magnifying-glass-plus`.
    ZoomIn,
    /// Phosphor `magnifying-glass-minus`.
    ZoomOut,
    /// Phosphor `trash`.
    Delete,
    /// Phosphor `cursor`.
    ToolSelect,
    /// Phosphor `dot`.
    ToolPoint,
    /// Phosphor `line-segment`.
    ToolLine,
    /// Phosphor `rectangle`.
    ToolRectangle,
    /// Phosphor `circle`.
    ToolCircle,
    /// Phosphor `bezier-curve`.
    ToolSpline,
    /// Phosphor `copy-simple`.
    ToolProjectEdge,
    /// Phosphor `crosshair-simple`.
    Coincident,
    /// Phosphor `arrows-horizontal`.
    Horizontal,
    /// Phosphor `arrows-vertical`.
    Vertical,
    /// Phosphor `equals`.
    Equal,
    /// Phosphor `lock-simple`.
    Fixed,
    /// Phosphor `align-center-vertical-simple`.
    Symmetric,
    /// Phosphor `arrows-left-right`.
    Distance,
    /// Phosphor `angle`.
    Angle,
    /// Phosphor `circle-dashed`.
    ToggleConstruction,
    /// Phosphor `link-break` (Skizzen 6, „Verknüpfung aufheben“).
    BreakLink,
    /// Phosphor `flip-horizontal`.
    Mirror,
    /// Phosphor `dots-nine`.
    Pattern,
    /// Phosphor `check-circle`.
    EndSketch,
    /// Phosphor `plus`.
    NewTab,
    /// Phosphor `house-simple`.
    Home,
    /// Phosphor `note-pencil`.
    SheetInfo,
    /// Phosphor `number-circle-one`.
    PositionTool,
    /// Phosphor `projector-screen`.
    ProjectedViewTool,
    /// Phosphor `dots-three`.
    MoreTools,
    /// Phosphor `text-t`.
    SheetTextTool,
    /// Phosphor `crosshair`.
    CenterMarkTool,
    /// Phosphor `scissors`.
    SectionTool,
    /// Phosphor `arrow-counter-clockwise`.
    Undo,
    /// Phosphor `arrow-clockwise`.
    Redo,
    /// Phosphor `function`.
    Parameters,
    /// Phosphor `file-arrow-down` (STEP-Körper im Feature-Baum).
    StepBody,
    /// Phosphor `folder` (Ordner in der Dateiauswahl).
    Folder,
    /// Phosphor `file` (Datei in der Dateiauswahl).
    File,
    /// Phosphor `desktop` (Schnellzugriff Desktop).
    Desktop,
    /// Phosphor `image` (Schnellzugriff Bilder).
    Pictures,
    /// Phosphor `hard-drive` (Laufwerk).
    Drive,
    /// Phosphor `star` (Favorit).
    Favorite,
    /// Phosphor `files` (Schnellzugriff Dokumente).
    Documents,
    /// Phosphor `briefcase` (Schnellzugriff Projekte).
    Projects,
    /// Phosphor `caret-left` (eine Ebene hinauf im Pfad des Fensters „Projekte“).
    Back,
    /// Phosphor `caret-right` (Trenner im Pfad des Fensters „Projekte“).
    PathSeparator,
    /// Phosphor `gear-six` (Menüeintrag „Einstellungen …“).
    Settings,
    /// Phosphor `skip-back` (Verlaufsleiste: zum Anfang).
    HistoryStart,
    /// Phosphor `rewind` (Verlaufsleiste: ein Schritt zurück).
    HistoryBack,
    /// Phosphor `play` (Verlaufsleiste: abspielen).
    HistoryPlay,
    /// Phosphor `pause` (Verlaufsleiste: anhalten).
    HistoryPause,
    /// Phosphor `fast-forward` (Verlaufsleiste: ein Schritt vor).
    HistoryForward,
    /// Phosphor `warning` (Verlaufsleiste: Schritt mit Fehler).
    Warning,
    /// Phosphor `keyboard` (Menüeintrag „Tastenkürzel …“).
    Keyboard,
    /// Phosphor `chat-circle-text` (Menüeintrag „Rückmeldung …“).
    Feedback,
    /// Phosphor `question` (Menüeintrag „Häufige Probleme“).
    Help,
    /// Phosphor `arrow-square-in` (abgedocktes Fenster wieder andocken).
    Dock,
    /// Phosphor `arrow-square-out` (Fenster abdocken).
    Undock,
    /// Phosphor `lock` (`lock-simple` gehört schon zu Fixed): das rote Schloss einer voll bestimmten Skizze.
    Lock,
    /// Phosphor `sliders-horizontal`: Anzeigeoptionen im Skizzenfeld (Skizzen 12).
    Display,
    /// Phosphor `drop-half`: Physisches Material (10b).
    Material,
}

/// Alle Einträge von [`Icon`].
pub const ALL: &[Icon] = &[
    Icon::New,
    Icon::Save,
    Icon::SaveAs,
    Icon::Close,
    Icon::Export,
    Icon::Import,
    Icon::Quit,
    Icon::About,
    Icon::Box,
    Icon::Cylinder,
    Icon::Sphere,
    Icon::SketchOnPlane,
    Icon::Extrude,
    Icon::Revolve,
    Icon::Union,
    Icon::Subtract,
    Icon::Intersect,
    Icon::Move,
    Icon::ToTimelineEnd,
    Icon::ViewFace,
    Icon::ViewIso,
    Icon::FitAll,
    Icon::ThemeDark,
    Icon::ThemeLight,
    Icon::PanelVersions,
    Icon::Visible,
    Icon::Hidden,
    Icon::NewDrawing,
    Icon::OpenDrawing,
    Icon::ToModel,
    Icon::AddView,
    Icon::SuggestDimensions,
    Icon::DimensionTool,
    Icon::FitSheet,
    Icon::ZoomIn,
    Icon::ZoomOut,
    Icon::Delete,
    Icon::ToolSelect,
    Icon::ToolPoint,
    Icon::ToolLine,
    Icon::ToolRectangle,
    Icon::ToolCircle,
    Icon::ToolSpline,
    Icon::ToolProjectEdge,
    Icon::Coincident,
    Icon::Horizontal,
    Icon::Vertical,
    Icon::Equal,
    Icon::Fixed,
    Icon::Symmetric,
    Icon::Distance,
    Icon::Angle,
    Icon::ToggleConstruction,
    Icon::BreakLink,
    Icon::Mirror,
    Icon::Pattern,
    Icon::EndSketch,
    Icon::NewTab,
    Icon::Home,
    Icon::SheetInfo,
    Icon::PositionTool,
    Icon::ProjectedViewTool,
    Icon::MoreTools,
    Icon::SheetTextTool,
    Icon::CenterMarkTool,
    Icon::SectionTool,
    Icon::Undo,
    Icon::Redo,
    Icon::Parameters,
    Icon::StepBody,
    Icon::Folder,
    Icon::File,
    Icon::Desktop,
    Icon::Pictures,
    Icon::Drive,
    Icon::Favorite,
    Icon::Documents,
    Icon::Projects,
    Icon::Back,
    Icon::PathSeparator,
    Icon::Settings,
    Icon::HistoryStart,
    Icon::HistoryBack,
    Icon::HistoryPlay,
    Icon::HistoryPause,
    Icon::HistoryForward,
    Icon::Warning,
    Icon::Keyboard,
    Icon::Feedback,
    Icon::Help,
    Icon::Dock,
    Icon::Undock,
    Icon::Lock,
    Icon::Display,
    Icon::Material,
];

/// Symbol, Codepunkt in Phosphor-Light.ttf und Phosphor-Name (Quelle: Phosphor-Light-style.css).
const TABLE: &[(Icon, char, &str)] = &[
    (Icon::New, '\u{e236}', "file-plus"),
    (Icon::Save, '\u{e248}', "floppy-disk"),
    (Icon::SaveAs, '\u{eaf4}', "floppy-disk-back"),
    (Icon::Close, '\u{e4f6}', "x"),
    (Icon::Export, '\u{eaf0}', "export"),
    (Icon::Import, '\u{e20c}', "download-simple"),
    (Icon::Quit, '\u{e42a}', "sign-out"),
    (Icon::About, '\u{e2ce}', "info"),
    (Icon::Box, '\u{e1da}', "cube"),
    (Icon::Cylinder, '\u{e8fc}', "cylinder"),
    (Icon::Sphere, '\u{ee66}', "sphere"),
    (Icon::SketchOnPlane, '\u{ebc6}', "pencil-simple-line"),
    (Icon::Extrude, '\u{e066}', "arrow-line-up"),
    (Icon::Revolve, '\u{e016}', "arrow-arc-right"),
    (Icon::Union, '\u{edbe}', "union"),
    (Icon::Subtract, '\u{ebd6}', "subtract"),
    (Icon::Intersect, '\u{e2d2}', "intersect"),
    (Icon::Move, '\u{e0a4}', "arrows-out-cardinal"),
    (Icon::ToTimelineEnd, '\u{e5a6}', "skip-forward"),
    (Icon::ViewFace, '\u{ed0a}', "cube-focus"),
    (Icon::ViewIso, '\u{ec7c}', "cube-transparent"),
    (Icon::FitAll, '\u{e1d0}', "corners-out"),
    (Icon::ThemeDark, '\u{e330}', "moon"),
    (Icon::ThemeLight, '\u{e472}', "sun"),
    (Icon::PanelVersions, '\u{e1a0}', "clock-counter-clockwise"),
    (Icon::Visible, '\u{e220}', "eye"),
    (Icon::Hidden, '\u{e224}', "eye-slash"),
    (Icon::NewDrawing, '\u{e906}', "pencil-ruler"),
    (Icon::OpenDrawing, '\u{e23a}', "file-text"),
    (Icon::ToModel, '\u{e08a}', "arrow-u-up-left"),
    (Icon::AddView, '\u{ed4a}', "plus-square"),
    (Icon::SuggestDimensions, '\u{e6b6}', "magic-wand"),
    (Icon::DimensionTool, '\u{e6b8}', "ruler"),
    (Icon::FitSheet, '\u{e626}', "frame-corners"),
    (Icon::ZoomIn, '\u{e310}', "magnifying-glass-plus"),
    (Icon::ZoomOut, '\u{e30e}', "magnifying-glass-minus"),
    (Icon::Delete, '\u{e4a6}', "trash"),
    (Icon::ToolSelect, '\u{e1dc}', "cursor"),
    (Icon::ToolPoint, '\u{ecde}', "dot"),
    (Icon::ToolLine, '\u{e6d2}', "line-segment"),
    (Icon::ToolRectangle, '\u{e3f0}', "rectangle"),
    (Icon::ToolCircle, '\u{e18a}', "circle"),
    (Icon::ToolSpline, '\u{eb00}', "bezier-curve"),
    (Icon::ToolProjectEdge, '\u{e1cc}', "copy-simple"),
    (Icon::Coincident, '\u{e1d8}', "crosshair-simple"),
    (Icon::Horizontal, '\u{eb06}', "arrows-horizontal"),
    (Icon::Vertical, '\u{eb04}', "arrows-vertical"),
    (Icon::Equal, '\u{e21c}', "equals"),
    (Icon::Fixed, '\u{e308}', "lock-simple"),
    (Icon::Symmetric, '\u{eb10}', "align-center-vertical-simple"),
    (Icon::Distance, '\u{e0a0}', "arrows-left-right"),
    (Icon::Angle, '\u{e7bc}', "angle"),
    (Icon::ToggleConstruction, '\u{e602}', "circle-dashed"),
    (Icon::BreakLink, '\u{e2e4}', "link-break"),
    (Icon::Mirror, '\u{ed6a}', "flip-horizontal"),
    (Icon::Pattern, '\u{e1fc}', "dots-nine"),
    (Icon::EndSketch, '\u{e184}', "check-circle"),
    (Icon::NewTab, '\u{e3d4}', "plus"),
    (Icon::Home, '\u{e2c6}', "house-simple"),
    (Icon::SheetInfo, '\u{e34c}', "note-pencil"),
    (Icon::PositionTool, '\u{e36a}', "number-circle-one"),
    (Icon::ProjectedViewTool, '\u{e658}', "projector-screen"),
    (Icon::MoreTools, '\u{e1fe}', "dots-three"),
    (Icon::SheetTextTool, '\u{e48a}', "text-t"),
    (Icon::CenterMarkTool, '\u{e1d6}', "crosshair"),
    (Icon::SectionTool, '\u{eae0}', "scissors"),
    (Icon::Undo, '\u{e038}', "arrow-counter-clockwise"),
    (Icon::Redo, '\u{e036}', "arrow-clockwise"),
    (Icon::Parameters, '\u{ebe4}', "function"),
    (Icon::StepBody, '\u{e232}', "file-arrow-down"),
    (Icon::Folder, '\u{e24a}', "folder"),
    (Icon::File, '\u{e230}', "file"),
    (Icon::Desktop, '\u{e560}', "desktop"),
    (Icon::Pictures, '\u{e2ca}', "image"),
    (Icon::Drive, '\u{e29e}', "hard-drive"),
    (Icon::Favorite, '\u{e46a}', "star"),
    (Icon::Documents, '\u{e710}', "files"),
    (Icon::Projects, '\u{e0ee}', "briefcase"),
    (Icon::Back, '\u{e138}', "caret-left"),
    (Icon::PathSeparator, '\u{e13a}', "caret-right"),
    (Icon::Settings, '\u{e272}', "gear-six"),
    (Icon::HistoryStart, '\u{e5a4}', "skip-back"),
    (Icon::HistoryBack, '\u{e6a8}', "rewind"),
    (Icon::HistoryPlay, '\u{e3d0}', "play"),
    (Icon::HistoryPause, '\u{e39e}', "pause"),
    (Icon::HistoryForward, '\u{e6a6}', "fast-forward"),
    (Icon::Warning, '\u{e4e0}', "warning"),
    (Icon::Keyboard, '\u{e2d8}', "keyboard"),
    (Icon::Feedback, '\u{e16e}', "chat-circle-text"),
    (Icon::Help, '\u{e3e8}', "question"),
    (Icon::Dock, '\u{e5dc}', "arrow-square-in"),
    (Icon::Undock, '\u{e5de}', "arrow-square-out"),
    (Icon::Lock, '\u{e2fa}', "lock"),
    (Icon::Display, '\u{e434}', "sliders-horizontal"),
    (Icon::Material, '\u{e566}', "drop-half"),
];

fn entry(icon: Icon) -> &'static (Icon, char, &'static str) {
    TABLE
        .iter()
        .find(|(i, ..)| *i == icon)
        .expect("jedes Symbol steht in TABLE")
}

/// Codepunkt des Symbols in der Symbolschrift (`fonts::icons()`).
pub fn glyph(icon: Icon) -> char {
    entry(icon).1
}

/// Name des Symbols bei Phosphor (z. B. `file-plus`).
pub fn phosphor_name(icon: Icon) -> &'static str {
    entry(icon).2
}

/// Das Symbol als Text in der Symbolfamilie.
pub fn text(icon: Icon, size: f32, color: Color32) -> egui::RichText {
    egui::RichText::new(glyph(icon).to_string())
        .family(fonts::icons())
        .size(size)
        .color(color)
}

/// Größe des Symbols in Beschriftungen.
pub const LABEL_ICON_SIZE: f32 = 16.0;
/// Abstand zwischen Symbol und Text in Beschriftungen.
pub const LABEL_GAP: f32 = 8.0;

/// Symbol (16 px) + 8 px Abstand + Text, für Menüpunkte und Knöpfe. Das Symbol hat die Farbe
/// `Color32::PLACEHOLDER`: egui setzt dafür die Textfarbe des Knopfs ein, im Ruhezustand also
/// `text_secondary` des Themes (siehe `theme::apply`), beim Überfahren `text_primary`. So
/// stimmt die Farbe in beiden Themes, ohne dass der Aufrufer sie kennen muss.
pub fn label(icon: Icon, label: &str) -> egui::WidgetText {
    label_colored(icon, label, Color32::PLACEHOLDER)
}

/// Das Symbol als eigener Baustein eines Knopfs (16 px, Farbe folgt dem Knopftext). Anders als
/// [`label`] bleiben Symbol und Text getrennte Texte; der Abstand dazwischen ist der
/// Elementabstand (`item_spacing.x` = 8 px = [`LABEL_GAP`]).
pub fn atom(icon: Icon) -> egui::RichText {
    text(icon, LABEL_ICON_SIZE, Color32::PLACEHOLDER)
}

/// Untermenü-Knopf mit Symbol und Text. egui setzt den Pfeil am rechten Rand als Zeichen `⏵`, das
/// die Schriften der App nicht haben (es erschiene als „?“); hier steht dafür das Phosphor-Symbol
/// in der Farbe des Knopftexts (dasselbe Symbol wie der Pfadtrenner).
pub fn submenu<R>(
    ui: &mut egui::Ui,
    atoms: impl egui::IntoAtoms<'static>,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::InnerResponse<Option<R>> {
    let button = egui::Button::new(atoms).right_text(atom(Icon::PathSeparator));
    let (response, inner) =
        egui::containers::menu::SubMenuButton::from_button(button).ui(ui, add_contents);
    egui::InnerResponse::new(inner.map(|i| i.inner), response)
}

/// Knopf mit Symbol und Text (Menüeinträge, Leistenschalter).
pub fn button<'a>(icon: Icon, label: impl Into<egui::WidgetText>) -> egui::Button<'a> {
    egui::Button::new((atom(icon), label.into()))
}

/// Wählbarer Knopf mit Symbol und Text (Werkzeug, Tab, Schalter einer Leiste).
pub fn selectable<'a>(
    selected: bool,
    icon: Icon,
    label: impl Into<egui::WidgetText>,
) -> egui::Button<'a> {
    egui::Button::selectable(selected, (atom(icon), label.into()))
}

/// Menüeintrag mit Symbol beliebiger Herkunft: Schriftsymbole als Text, gezeichnete Symbole in
/// einem 16-px-Feld vor dem Text (gleiche Lage wie bei [`button`]).
pub fn source_entry(
    ui: &mut egui::Ui,
    source: IconSource,
    label: &str,
    enabled: bool,
) -> egui::Response {
    source_entry_keys(ui, source, label, "", enabled)
}

/// Wie [`source_entry`], rechtsbündig mit der Taste `keys` (`kbd`-Schrift, schwach; leer:
/// keine), wie die Einträge des Menüs „Datei“.
pub fn source_entry_keys(
    ui: &mut egui::Ui,
    source: IconSource,
    label: &str,
    keys: &str,
    enabled: bool,
) -> egui::Response {
    let with_keys = |b: egui::Button<'static>| {
        if keys.is_empty() {
            b
        } else {
            b.shortcut_text(egui::RichText::new(keys).font(theme::kbd_font()))
        }
    };
    if let IconSource::Font(icon) = source {
        return theme::entry(ui, enabled, with_keys(button(icon, label.to_owned())));
    }
    // Die Stelle im Ui gehört in den Salt: zwei Einträge mit gleicher Beschriftung (etwa zweimal
    // „Löschen“ aus verschiedenen Plug-ins) sollen sich nicht dieselbe Kennung teilen.
    let id = egui::IdSalt::new(("planora-icon", label, ui.next_auto_id()));
    // Gesperrt zeichnet der Maler blass, auch das Symbol.
    ui.add_enabled(enabled, |ui: &mut egui::Ui| {
        let result = with_keys(egui::Button::new((
            egui::Atom::custom(id, vec2(LABEL_ICON_SIZE, LABEL_ICON_SIZE)),
            label.to_owned(),
        )))
        .atom_ui(ui);
        if let Some(rect) = result.rect(id) {
            let active = result.response.hovered();
            paint_source(
                ui.painter(),
                rect,
                source,
                stroke_color(ui.visuals().dark_mode, active),
            );
        }
        theme::focus_ring(ui, &result.response);
        result.response
    })
}

/// Wie [`label`], mit fester Symbolfarbe (z. B. `theme::palette(dark).text_secondary`).
pub fn label_colored(icon: Icon, label: &str, color: Color32) -> egui::WidgetText {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        &glyph(icon).to_string(),
        0.0,
        egui::TextFormat::simple(egui::FontId::new(LABEL_ICON_SIZE, fonts::icons()), color),
    );
    job.append(
        label,
        LABEL_GAP,
        egui::TextFormat::simple(
            egui::FontId::new(12.0, fonts::medium()),
            Color32::PLACEHOLDER,
        ),
    );
    job.into()
}

// ---------------------------------------------------------------------------------------------
// Gezeichnete Symbole
// ---------------------------------------------------------------------------------------------

/// Strichbreite aller gezeichneten Symbole.
pub const STROKE_WIDTH: f32 = 1.5;

/// Strichfarbe der gezeichneten Symbole: `text_secondary` in Ruhe, `text_primary` wenn aktiv.
pub fn stroke_color(dark: bool, active: bool) -> Color32 {
    let p = theme::palette(dark);
    if active {
        p.text_primary
    } else {
        p.text_secondary
    }
}

/// Strich der gezeichneten Symbole in Themenfarbe.
pub fn stroke(dark: bool, active: bool) -> Stroke {
    Stroke::new(STROKE_WIDTH, stroke_color(dark, active))
}

/// Linie mit runden Enden (egui kennt keine Linienkappen: an beiden Enden ein kleiner Kreis).
fn seg(painter: &Painter, points: [Pos2; 2], stroke: Stroke) {
    painter.line_segment(points, stroke);
    for p in points {
        painter.circle_filled(p, stroke.width / 2.0, stroke.color);
    }
}

/// Zeichnet ein kleines Körpersymbol in `rect`.
pub fn paint_body_icon(painter: &Painter, rect: Rect, kind: BodyKind, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    match kind {
        BodyKind::Box => {
            let front =
                Rect::from_center_size(c + vec2(-r * 0.15, r * 0.15), vec2(r * 1.4, r * 1.4));
            let off = vec2(r * 0.4, -r * 0.4);
            painter.rect_stroke(front, 1.0, stroke, egui::StrokeKind::Inside);
            seg(painter, [front.left_top(), front.left_top() + off], stroke);
            seg(
                painter,
                [front.right_top(), front.right_top() + off],
                stroke,
            );
            seg(
                painter,
                [front.right_bottom(), front.right_bottom() + off],
                stroke,
            );
            seg(
                painter,
                [front.left_top() + off, front.right_top() + off],
                stroke,
            );
            seg(
                painter,
                [front.right_top() + off, front.right_bottom() + off],
                stroke,
            );
        }
        BodyKind::Cylinder | BodyKind::Extrusion => {
            let top = c + vec2(0.0, -r * 0.7);
            let bottom = c + vec2(0.0, r * 0.7);
            let rx = r * 0.8;
            let ry = r * 0.3;
            painter.add(egui::Shape::ellipse_stroke(top, vec2(rx, ry), stroke));
            painter.add(egui::Shape::ellipse_stroke(bottom, vec2(rx, ry), stroke));
            seg(
                painter,
                [pos2(c.x - rx, top.y), pos2(c.x - rx, bottom.y)],
                stroke,
            );
            seg(
                painter,
                [pos2(c.x + rx, top.y), pos2(c.x + rx, bottom.y)],
                stroke,
            );
        }
        BodyKind::Sphere | BodyKind::Revolution => {
            painter.circle_stroke(c, r, stroke);
            painter.add(egui::Shape::ellipse_stroke(c, vec2(r, r * 0.35), stroke));
        }
        BodyKind::Cone => {
            let apex: Pos2 = c + vec2(0.0, -r);
            let base_y = c.y + r * 0.7;
            let rx = r * 0.85;
            seg(painter, [apex, pos2(c.x - rx, base_y)], stroke);
            seg(painter, [apex, pos2(c.x + rx, base_y)], stroke);
            painter.add(egui::Shape::ellipse_stroke(
                pos2(c.x, base_y),
                vec2(rx, r * 0.28),
                stroke,
            ));
        }
        BodyKind::Combined => {
            // zwei überlappende Quadrate: aus zwei Körpern entstanden
            let side = vec2(r * 1.2, r * 1.2);
            let back = Rect::from_center_size(c + vec2(r * 0.3, -r * 0.3), side);
            let front = Rect::from_center_size(c + vec2(-r * 0.3, r * 0.3), side);
            painter.rect_stroke(back, 1.0, stroke, egui::StrokeKind::Inside);
            painter.rect_stroke(front, 1.0, stroke, egui::StrokeKind::Inside);
        }
        BodyKind::Mesh => {
            // Dreiecksnetz: ein großes Dreieck mit eingeschriebenem Dreieck
            let a = c + vec2(0.0, -r);
            let b = c + vec2(-r, r * 0.8);
            let d = c + vec2(r, r * 0.8);
            painter.add(egui::Shape::closed_line(vec![a, b, d], stroke));
            painter.add(egui::Shape::closed_line(
                vec![a.lerp(b, 0.5), b.lerp(d, 0.5), d.lerp(a, 0.5)],
                stroke,
            ));
        }
        BodyKind::Step => {
            // Aus der Symbolschrift (Phosphor `file-arrow-down`), in der Größe des Feldes.
            painter.text(
                c,
                egui::Align2::CENTER_CENTER,
                glyph(Icon::StepBody),
                egui::FontId::new(rect.height().min(rect.width()), fonts::icons()),
                color,
            );
        }
    }
}

/// Symbol einer Zeile im Feature-Baum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeatureIcon {
    Sketch,
    Body(BodyKind),
    Move,
    /// „Ausrichten“ (TP 9).
    Align,
    /// „Maßstab“ (TP 9), dasselbe Zeichen wie der Skizzenmaßstab.
    Scale,
    /// Bohrung (TP 11).
    Hole,
    /// Gewinde an Flächen (TP 11 Etappe 2): Bolzen mit drei schrägen Gängen.
    Thread,
    Blend,
    Chamfer,
    /// Schale (TP 13): offener Kasten mit Wandstärke im Schnitt.
    Shell,
    /// Fläche versetzen (TP 13 E2): Körper, darüber die versetzte Fläche und ein Pfeil.
    OffsetFaces,
    /// Fläche ersetzen (TP 13 E2): Körper, dessen Oberseite an einer schrägen Fläche endet.
    ReplaceFaces,
    /// Körper teilen (TP 13 E3): ein Körper in zwei Stücken mit der Trennlinie dazwischen.
    SplitBody,
    /// Verjüngung (TP 13 E4): ein Körper, dessen Wände sich nach oben neigen.
    Taper,
    /// Fläche teilen (TP 13 E3): eine Fläche mit einer Linie darin.
    SplitFace,
    /// Silhouette geteilt (TP 13 E3): ein runder Körper mit seiner Umrisslinie.
    SilhouetteSplit,
    /// Rechteckige Anordnung (TP 12), dasselbe Zeichen wie in der Skizze.
    PatternRect,
    /// Runde Anordnung (TP 12), dasselbe Zeichen wie in der Skizze.
    PatternCircle,
    /// Fusion „Anordnung auf Pfad“ (TP 12).
    PatternPath,
    /// Spiegeln (TP 12): ein Körper und sein dünnes Spiegelbild an einer Linie.
    Mirror,
    /// Konstruktionsebene (Skizzen 6).
    Plane,
    /// Konstruktionsachse (TP 5c): eine Gerade mit zwei Endpunkten.
    Axis,
    /// Konstruktionspunkt (TP 7 E2): ein kleiner Kreis mit Mittelpunkt.
    Point,
    /// Benutzerkoordinatensystem (TP 7 E3): drei Achsen aus einem Ursprung.
    Ucs,
    /// Kind eines Benutzerkoordinatensystems (TP 7 E3): das Achsenkreuz dünn, das Kind darin
    /// hervorgehoben.
    UcsPart(planora_feature::UcsPart),
    /// Leinwand (Skizzen 9): ein Bild im Rahmen.
    Canvas,
}

impl FeatureIcon {
    /// Symbol für Verrunden (`chamfer == false`) oder Fase (Menü, Befehlsfeld, Baumzeile).
    pub fn for_blend(chamfer: bool) -> FeatureIcon {
        if chamfer {
            FeatureIcon::Chamfer
        } else {
            FeatureIcon::Blend
        }
    }

    /// Symbol zur Art eines Features.
    pub fn of(kind: &planora_feature::FeatureKind) -> FeatureIcon {
        use planora_feature::FeatureKind as K;
        match kind {
            K::Sketch(_) => FeatureIcon::Sketch,
            K::Box { .. } => FeatureIcon::Body(BodyKind::Box),
            K::Cylinder { .. } => FeatureIcon::Body(BodyKind::Cylinder),
            K::Sphere { .. } => FeatureIcon::Body(BodyKind::Sphere),
            K::Cone { .. } => FeatureIcon::Body(BodyKind::Cone),
            K::Extrude { .. } => FeatureIcon::Body(BodyKind::Extrusion),
            K::Revolve { .. } => FeatureIcon::Body(BodyKind::Revolution),
            K::Hole(_) => FeatureIcon::Hole,
            K::Thread(_) => FeatureIcon::Thread,
            K::Boolean { .. } => FeatureIcon::Body(BodyKind::Combined),
            K::MoveBodies(m) if matches!(m.motion, planora_feature::Motion::Align { .. }) => {
                FeatureIcon::Align
            }
            K::Move { .. } | K::MoveBodies(_) | K::MoveFaces(_) => FeatureIcon::Move,
            K::ScaleBodies(_) => FeatureIcon::Scale,
            K::CopyBodies(_) | K::RemoveBody { .. } => FeatureIcon::Body(BodyKind::Combined),
            K::Verrunden { art, .. } => FeatureIcon::for_blend(art.is_chamfer()),
            K::Shell(_) => FeatureIcon::Shell,
            K::OffsetFaces(_) => FeatureIcon::OffsetFaces,
            K::ReplaceFaces(_) => FeatureIcon::ReplaceFaces,
            K::Combine(_) => FeatureIcon::Body(BodyKind::Combined),
            K::SplitBody(_) => FeatureIcon::SplitBody,
            K::SplitFace(_) => FeatureIcon::SplitFace,
            K::Taper(_) => FeatureIcon::Taper,
            K::SilhouetteSplit(_) => FeatureIcon::SilhouetteSplit,
            K::Pattern(p) if p.layout.is_circle() => FeatureIcon::PatternCircle,
            K::Pattern(p) if p.layout.is_path() => FeatureIcon::PatternPath,
            K::Pattern(_) => FeatureIcon::PatternRect,
            K::Mirror(_) => FeatureIcon::Mirror,
            K::MeshBody { .. } => FeatureIcon::Body(BodyKind::Mesh),
            K::StepBody { .. } => FeatureIcon::Body(BodyKind::Step),
            K::PluginBody(b) => FeatureIcon::Body(crate::plugin_look::recipe_kind(&b.recipe)),
            K::Plane(_) => FeatureIcon::Plane,
            K::Axis(_) => FeatureIcon::Axis,
            K::Point(_) => FeatureIcon::Point,
            K::Ucs(_) => FeatureIcon::Ucs,
            K::Canvas(_) => FeatureIcon::Canvas,
        }
    }
}

/// Einträge Verrunden und Fase für Menü und Befehlsfeld: Beschriftung, Symbol, `chamfer`.
pub fn blend_entries() -> [(String, IconSource, bool); 2] {
    [
        (planora_i18n::tr!("menu-blend-fillet"), false),
        (planora_i18n::tr!("menu-blend-chamfer"), true),
    ]
    .map(|(label, chamfer)| {
        (
            label,
            IconSource::Feature(FeatureIcon::for_blend(chamfer)),
            chamfer,
        )
    })
}

/// Eintrag „Schale“ für Menü und Befehlsfeld: Beschriftung und Symbol.
pub fn shell_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-shell"),
        IconSource::Feature(FeatureIcon::Shell),
    )
}

/// Eintrag „Drücken/Ziehen“ für das Menü.
pub fn press_pull_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-press-pull"),
        IconSource::Font(Icon::Extrude),
    )
}

/// Eintrag „Fläche versetzen“ für das Menü.
pub fn offset_face_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-offset-face"),
        IconSource::Feature(FeatureIcon::OffsetFaces),
    )
}

/// Eintrag „Fläche ersetzen“ für das Menü.
pub fn replace_face_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-replace-face"),
        IconSource::Feature(FeatureIcon::ReplaceFaces),
    )
}

/// Eintrag „Körper teilen“ für das Menü.
pub fn split_body_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-split-body"),
        IconSource::Feature(FeatureIcon::SplitBody),
    )
}

/// Eintrag „Verjüngung“ für das Menü.
pub fn taper_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-taper"),
        IconSource::Feature(FeatureIcon::Taper),
    )
}

/// Eintrag „Fläche teilen“ für das Menü.
pub fn split_face_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-split-face"),
        IconSource::Feature(FeatureIcon::SplitFace),
    )
}

/// Eintrag „Silhouette geteilt“ für das Menü.
pub fn silhouette_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-silhouette-split"),
        IconSource::Feature(FeatureIcon::SilhouetteSplit),
    )
}

/// Eintrag „Verschieben/Kopieren“ für die Menüs.
pub fn move_copy_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-move-copy"),
        IconSource::Hand(HandIcon::MoveCopy),
    )
}

/// Eintrag „Ausrichten“ für die Menüs.
pub fn align_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-align"),
        IconSource::Hand(HandIcon::Align),
    )
}

/// Eintrag „Maßstab“ für die Menüs.
pub fn scale_entry() -> (String, IconSource) {
    (
        planora_i18n::tr!("menu-scale"),
        IconSource::Hand(HandIcon::Scale),
    )
}

/// Eintrag einer Anordnung oder des Spiegelns für das Menü (TP 12).
pub fn pattern_entry(action: crate::keymap::Action) -> (String, IconSource) {
    use crate::keymap::Action;
    let (label, icon) = match action {
        Action::PatternRect => (
            planora_i18n::tr!("menu-pattern-rect"),
            FeatureIcon::PatternRect,
        ),
        Action::PatternCircle => (
            planora_i18n::tr!("menu-pattern-circle"),
            FeatureIcon::PatternCircle,
        ),
        Action::PatternPath => (
            planora_i18n::tr!("menu-pattern-path"),
            FeatureIcon::PatternPath,
        ),
        _ => (planora_i18n::tr!("menu-mirror-bodies"), FeatureIcon::Mirror),
    };
    (label, IconSource::Feature(icon))
}

/// Zeichnet das Symbol eines Features in `rect`.
pub fn paint_feature_icon(painter: &Painter, rect: Rect, icon: FeatureIcon, color: Color32) {
    match icon {
        FeatureIcon::Sketch => paint_sketch_icon(painter, rect, color),
        FeatureIcon::Body(kind) => paint_body_icon(painter, rect, kind, color),
        FeatureIcon::Move => paint_move_icon(painter, rect, color),
        FeatureIcon::Align => paint_align_icon(painter, rect, color),
        FeatureIcon::Scale => paint_hand_icon(painter, rect, HandIcon::Scale, color),
        FeatureIcon::Hole => paint_hole_icon(painter, rect, HoleIcon::Simple, color),
        FeatureIcon::Thread => paint_thread_icon(painter, rect, color),
        FeatureIcon::Blend => paint_blend_icon(painter, rect, color),
        FeatureIcon::Chamfer => paint_chamfer_icon(painter, rect, color),
        FeatureIcon::Shell => paint_shell_icon(painter, rect, color),
        FeatureIcon::OffsetFaces => paint_offset_faces_icon(painter, rect, color),
        FeatureIcon::ReplaceFaces => paint_replace_faces_icon(painter, rect, color),
        FeatureIcon::SplitBody => paint_split_body_icon(painter, rect, color),
        FeatureIcon::SplitFace => paint_split_face_icon(painter, rect, color),
        FeatureIcon::Taper => paint_taper_icon(painter, rect, color),
        FeatureIcon::SilhouetteSplit => paint_silhouette_icon(painter, rect, color),
        FeatureIcon::PatternRect => paint_hand_icon(painter, rect, HandIcon::PatternRect, color),
        FeatureIcon::PatternCircle => {
            paint_hand_icon(painter, rect, HandIcon::PatternCircular, color)
        }
        FeatureIcon::PatternPath => paint_hand_icon(painter, rect, HandIcon::PatternPath, color),
        FeatureIcon::Mirror => paint_mirror_icon(painter, rect, color),
        FeatureIcon::Plane => paint_plane_icon(painter, rect, None, color),
        FeatureIcon::Axis => paint_axis_icon(painter, rect, color),
        FeatureIcon::Point => paint_point_icon(painter, rect, color),
        FeatureIcon::Ucs => paint_ucs_icon(painter, rect, UcsLook::Feature, color),
        FeatureIcon::UcsPart(part) => paint_ucs_icon(painter, rect, UcsLook::Part(part), color),
        FeatureIcon::Canvas => paint_canvas_icon(painter, rect, color),
    }
}

/// Allgemeines Plug-in-Symbol (Verlauf, wenn ein Plug-in kein eigenes Symbol `icons/plugin.png`
/// mitbringt): ein Stecker, selbst gezeichnet.
pub fn paint_plugin_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    // Gehäuse und zwei Stifte oben, Zuleitung unten.
    let shell = Rect::from_center_size(c + vec2(0.0, r * 0.1), vec2(1.5 * r, 1.1 * r));
    painter.rect_stroke(shell, 2.0, stroke, egui::StrokeKind::Middle);
    for dx in [-0.35, 0.35] {
        let x = c.x + dx * r;
        painter.line_segment(
            [
                egui::pos2(x, shell.top()),
                egui::pos2(x, shell.top() - r * 0.7),
            ],
            stroke,
        );
    }
    painter.line_segment(
        [
            egui::pos2(c.x, shell.bottom()),
            egui::pos2(c.x, shell.bottom() + r * 0.6),
        ],
        stroke,
    );
}

/// Symbol einer Konstruktionsachse: eine schräge Gerade mit Punkten an beiden Enden.
fn paint_axis_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    let (a, b) = (c + vec2(-r, r * 0.8), c + vec2(r, -r * 0.8));
    painter.line_segment([a, b], stroke);
    painter.circle_filled(a, STROKE_WIDTH * 1.2, color);
    painter.circle_filled(b, STROKE_WIDTH * 1.2, color);
}

/// Symbol eines Konstruktionspunkts: ein kleiner Kreis mit Mittelpunkt (wie sein Symbol in der
/// Ansicht).
fn paint_point_icon(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.34;
    painter.circle_stroke(c, r, Stroke::new(STROKE_WIDTH, color));
    painter.circle_filled(c, STROKE_WIDTH * 1.2, color);
}

/// Was das Achsenkreuz eines Benutzerkoordinatensystems zeigt.
#[derive(Clone, Copy)]
enum UcsLook {
    /// Befehl „Benutzerkoordinatensystem (BKS)“: das Kreuz mit dem Fangring am Ursprung.
    Command,
    /// Feature in Baum und Zeitachse: das Kreuz mit Punkt am Ursprung.
    Feature,
    /// Ein Kind: das Kreuz dünn, das Kind in voller Breite.
    Part(planora_feature::UcsPart),
}

/// Symbol eines Benutzerkoordinatensystems (TP 7 E3, selbst gezeichnet): ein Achsenkreuz in
/// Schrägsicht, X nach links unten, Y nach rechts unten, Z nach oben, je nach `look` mit
/// Fangring, Ursprungspunkt oder einem hervorgehobenen Kind (Ursprung, Achse oder Ebene).
fn paint_ucs_icon(painter: &Painter, rect: Rect, look: UcsLook, color: Color32) {
    use planora_feature::planes::StdAxis;
    use planora_feature::{StandardPlane, UcsPart};
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let thin = Stroke::new(1.0, color);
    let r = rect.width().min(rect.height()) * 0.42;
    let o = rect.center() + vec2(0.0, r * 0.1);
    let dir = |a: StdAxis| match a {
        StdAxis::X => vec2(-r * 0.85, r * 0.5),
        StdAxis::Y => vec2(r * 0.85, r * 0.5),
        StdAxis::Z => vec2(0.0, -r),
    };
    let dot = |p: Pos2| painter.circle_filled(p, STROKE_WIDTH * 1.2, color);
    let axes = [StdAxis::X, StdAxis::Y, StdAxis::Z];
    let cross = |s: Stroke| {
        for a in axes {
            painter.line_segment([o, o + dir(a)], s);
        }
    };
    match look {
        UcsLook::Command => {
            cross(stroke);
            painter.circle_stroke(o, r * 0.3, stroke);
        }
        UcsLook::Feature => {
            cross(stroke);
            dot(o);
        }
        UcsLook::Part(UcsPart::Origin) => {
            cross(thin);
            painter.circle_stroke(o, r * 0.3, stroke);
            dot(o);
        }
        UcsLook::Part(UcsPart::Axis(a)) => {
            cross(thin);
            painter.line_segment([o, o + dir(a)], stroke);
            dot(o + dir(a));
        }
        UcsLook::Part(UcsPart::Plane(p)) => {
            cross(thin);
            let (u, v) = match p {
                StandardPlane::XY => (dir(StdAxis::X), dir(StdAxis::Y)),
                StandardPlane::XZ => (dir(StdAxis::X), dir(StdAxis::Z)),
                StandardPlane::YZ => (dir(StdAxis::Y), dir(StdAxis::Z)),
            };
            let (u, v) = (u * 0.75, v * 0.75);
            painter.add(egui::Shape::closed_line(
                vec![o, o + u, o + u + v, o + v],
                stroke,
            ));
        }
    }
}

/// Symbol einer Punktmethode im Menü „Konstruieren“: der Konstruktionspunkt (Kreis mit
/// Mittelpunkt) zusammen mit dem Bezug der Methode (selbst gezeichnet).
fn paint_point_method_icon(
    painter: &Painter,
    rect: Rect,
    command: crate::point_info::PointCommand,
    color: Color32,
) {
    use crate::point_info::PointCommand as C;
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let thin = Stroke::new(1.0, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    let dot = |p: Pos2| painter.circle_filled(p, STROKE_WIDTH * 1.2, color);
    let ring = |p: Pos2| {
        painter.circle_stroke(p, r * 0.26, stroke);
        dot(p);
    };
    match command {
        // Eckpunkt eines Würfels, der Punkt sitzt auf der Ecke.
        C::AtPoint => {
            let o = c + vec2(-r * 0.2, r * 0.2);
            painter.line_segment([o, o + vec2(r * 1.1, 0.0)], thin);
            painter.line_segment([o, o + vec2(0.0, -r * 1.1)], thin);
            painter.line_segment([o, o + vec2(-r * 0.7, r * 0.7)], thin);
            ring(o);
        }
        // Zwei sich kreuzende Kanten, der Punkt im Schnitt.
        C::TwoEdges => {
            painter.line_segment([c + vec2(-r, r * 0.9), c + vec2(r, -r * 0.9)], thin);
            painter.line_segment([c + vec2(-r, -r * 0.9), c + vec2(r, r * 0.9)], thin);
            ring(c);
        }
        // Drei Ebenen (zwei Parallelogramme und eine Gerade) um den gemeinsamen Punkt.
        C::ThreePlanes => {
            let h = r * 0.5;
            painter.add(egui::Shape::closed_line(
                vec![
                    c + vec2(-r, h),
                    c + vec2(r * 0.6, h),
                    c + vec2(r, -h * 0.2),
                    c + vec2(-r * 0.6, -h * 0.2),
                ],
                thin,
            ));
            painter.line_segment([c + vec2(0.0, -r), c + vec2(0.0, r)], thin);
            painter.line_segment([c + vec2(-r, -h * 0.2), c + vec2(r, h)], thin);
            ring(c);
        }
        // Kreis mit Mittelpunkt.
        C::Center => {
            painter.circle_stroke(c, r, thin);
            ring(c);
        }
        // Kante, die eine Ebene (Parallelogramm) durchstößt.
        C::EdgePlane => {
            painter.add(egui::Shape::closed_line(
                plane_outline(c + vec2(0.0, r * 0.2), r, 0.0),
                thin,
            ));
            painter.line_segment([c + vec2(-r * 0.6, -r), c + vec2(r * 0.6, r)], thin);
            ring(c + vec2(0.0, r * 0.2));
        }
        // Gebogener Pfad mit dem Punkt darauf.
        C::AlongPath => {
            let pts: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    c + vec2(
                        -r + 2.0 * r * t,
                        (t * std::f32::consts::TAU).sin() * r * 0.45,
                    )
                })
                .collect();
            let p = pts[8];
            painter.add(egui::Shape::line(pts, thin));
            ring(p);
        }
    }
}

/// Leinwand: ein Bilderrahmen mit Berg und Sonne (selbst gezeichnet).
fn paint_canvas_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    let frame = Rect::from_center_size(c, vec2(2.0 * r, 1.6 * r));
    painter.rect_stroke(frame, 1.0, stroke, egui::StrokeKind::Middle);
    let base = frame.bottom() - r * 0.2;
    painter.add(egui::Shape::line(
        vec![
            egui::pos2(frame.left() + r * 0.2, base),
            egui::pos2(c.x - r * 0.25, c.y - r * 0.2),
            egui::pos2(c.x + r * 0.2, base - r * 0.35),
            egui::pos2(c.x + r * 0.45, base - r * 0.55),
            egui::pos2(frame.right() - r * 0.2, base),
        ],
        stroke,
    ));
    painter.circle_filled(
        egui::pos2(frame.right() - r * 0.5, frame.top() + r * 0.45),
        STROKE_WIDTH * 1.2,
        color,
    );
}

/// Parallelogramm einer Ebene in Schrägsicht um `c` mit halber Breite `r`, um `dy` verschoben.
fn plane_outline(c: Pos2, r: f32, dy: f32) -> Vec<Pos2> {
    let h = r * 0.42;
    vec![
        c + vec2(-r, h + dy),
        c + vec2(r * 0.45, h + dy),
        c + vec2(r, -h + dy),
        c + vec2(-r * 0.45, -h + dy),
    ]
}

/// Symbol einer Konstruktionsebene (`None`, Baumzeile) oder eines Befehls aus dem Menü
/// „Konstruieren“: ein Parallelogramm, je Befehl mit seinem Bezug (selbst gezeichnet).
pub fn paint_plane_icon(
    painter: &Painter,
    rect: Rect,
    command: Option<crate::plane_dialog::PlaneCommand>,
    color: Color32,
) {
    use crate::plane_dialog::PlaneCommand as C;
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let thin = Stroke::new(1.0, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    let closed = |pts: Vec<Pos2>, s: Stroke| {
        painter.add(egui::Shape::closed_line(pts, s));
    };
    match command {
        None => closed(plane_outline(c, r, 0.0), stroke),
        // Bezugsebene dünn, darauf senkrecht stehend die neue Ebene.
        Some(C::Perpendicular) => {
            closed(plane_outline(c, r * 0.9, r * 0.5), thin);
            let base = c + vec2(0.0, r * 0.5);
            closed(
                vec![
                    base + vec2(-r * 0.25, r * 0.3),
                    base + vec2(r * 0.55, r * 0.3),
                    base + vec2(r * 0.55, -r * 1.7),
                    base + vec2(-r * 0.25, -r * 1.7),
                ],
                stroke,
            );
        }
        // Zwei Kanten (dünn, windschief) und die Ebene durch beide.
        Some(C::TwoEdges) => {
            closed(plane_outline(c, r, 0.0), thin);
            seg(
                painter,
                [c + vec2(-r * 0.9, r * 0.35), c + vec2(r * 0.1, r * 0.35)],
                stroke,
            );
            seg(
                painter,
                [c + vec2(-r * 0.1, -r * 0.35), c + vec2(r * 0.9, -r * 0.35)],
                stroke,
            );
        }
        // Gebogener Pfad und die Ebene, die quer an seinem Ende steht.
        Some(C::AlongPath) => {
            let mut pts: Vec<Pos2> = Vec::new();
            for i in 0..=8 {
                let t = i as f32 / 8.0;
                pts.push(
                    c + vec2(
                        -r + 1.6 * r * t,
                        r * 0.6 - r * 0.8 * (t * std::f32::consts::PI).sin(),
                    ),
                );
            }
            painter.add(egui::Shape::line(pts, thin));
            let end = c + vec2(r * 0.6, r * 0.6);
            closed(
                vec![
                    end + vec2(-r * 0.25, r * 0.3),
                    end + vec2(r * 0.25, r * 0.3),
                    end + vec2(r * 0.25, -r * 1.3),
                    end + vec2(-r * 0.25, -r * 1.3),
                ],
                stroke,
            );
        }
        // Zwei parallele Ebenen übereinander.
        Some(C::Offset) => {
            closed(plane_outline(c, r * 0.9, r * 0.4), thin);
            closed(plane_outline(c, r * 0.9, -r * 0.4), stroke);
        }
        // Liegende Bezugsebene und eine schräg aufgestellte durch ihre Vorderkante.
        Some(C::Angle) => {
            closed(plane_outline(c, r * 0.9, r * 0.45), thin);
            let base = c + vec2(0.0, r * 0.83);
            closed(
                vec![
                    base + vec2(-r * 0.9, 0.0),
                    base + vec2(r * 0.4, 0.0),
                    base + vec2(r, -r * 1.5),
                    base + vec2(-r * 0.3, -r * 1.5),
                ],
                stroke,
            );
        }
        // Zwei Ebenen dünn, die mittlere kräftig.
        Some(C::Mid) => {
            closed(plane_outline(c, r * 0.8, r * 0.6), thin);
            closed(plane_outline(c, r * 0.8, -r * 0.6), thin);
            closed(plane_outline(c, r, 0.0), stroke);
        }
        // Ebene mit drei Punkten.
        Some(C::ThreePoints) => {
            let pts = plane_outline(c, r, 0.0);
            closed(pts.clone(), stroke);
            for p in [pts[0], pts[1], pts[3]] {
                painter.circle_filled(p, STROKE_WIDTH * 1.4, color);
            }
        }
        // Zylinder im Querschnitt (Kreis) und die Ebene, die ihn oben berührt.
        Some(C::Tangent) => {
            let radius = r * 0.55;
            let center = c + vec2(0.0, r * 0.4);
            painter.circle_stroke(center, radius, thin);
            closed(plane_outline(c, r, -r * 0.15), stroke);
        }
    }
}

/// Verschieben: ein Pfeil nach rechts oben mit Spitze.
fn paint_move_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let from = c + vec2(-r, r);
    let to = c + vec2(r, -r);
    seg(painter, [from, to], stroke);
    seg(painter, [to, to + vec2(-r * 0.7, 0.0)], stroke);
    seg(painter, [to, to + vec2(0.0, r * 0.7)], stroke);
}

/// Ausrichten: links das Ziel als Linie, daran ein Kästchen, das ein Pfeil von rechts heranschiebt.
fn paint_align_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    seg(painter, [c + vec2(-r, -r), c + vec2(-r, r)], stroke);
    let part = Rect::from_min_max(c + vec2(-r, -r * 0.8), c + vec2(r * 0.1, r * 0.1));
    painter.rect_stroke(part, 0.0, stroke, egui::StrokeKind::Middle);
    let tip = c + vec2(-r * 0.4, r * 0.65);
    seg(painter, [c + vec2(r, r * 0.65), tip], stroke);
    for up in [-1.0, 1.0] {
        seg(painter, [tip, tip + vec2(r * 0.4, up * r * 0.35)], stroke);
    }
}

/// Verrunden: Winkel mit abgerundeter Ecke (die Fase hat ein eigenes Symbol).
fn paint_blend_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let corner = c + vec2(-r, r);
    let bend = r * 0.9;
    let mut pts: Vec<Pos2> = vec![c + vec2(-r, -r), corner + vec2(0.0, -bend)];
    for i in 1..8 {
        let a = std::f32::consts::FRAC_PI_2 * i as f32 / 8.0;
        pts.push(corner + vec2(bend * (1.0 - a.cos()), -bend * (1.0 - a.sin())));
    }
    pts.push(corner + vec2(bend, 0.0));
    pts.push(c + vec2(r, r));
    painter.add(egui::Shape::line(pts, stroke));
}

/// Fase: Winkel mit gerade abgeschrägter Ecke.
fn paint_chamfer_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let corner = c + vec2(-r, r);
    let bend = r * 0.9;
    let pts: Vec<Pos2> = vec![
        c + vec2(-r, -r),
        corner + vec2(0.0, -bend),
        corner + vec2(bend, 0.0),
        c + vec2(r, r),
    ];
    painter.add(egui::Shape::line(pts, stroke));
}

/// Zeichnet das Symbol „Schale“ in `rect`: oben offener Kasten im Schnitt, die Wand als Doppellinie.
fn paint_shell_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let (wall, top) = (r * 0.55, -r * 0.8);
    let pts: Vec<Pos2> = vec![
        c + vec2(-r, top),
        c + vec2(-r, r),
        c + vec2(r, r),
        c + vec2(r, top),
        c + vec2(r - wall, top),
        c + vec2(r - wall, r - wall),
        c + vec2(wall - r, r - wall),
        c + vec2(wall - r, top),
    ];
    painter.add(egui::Shape::closed_line(pts, stroke));
}

/// Zeichnet „Gewinde“: ein Bolzen mit Kopf und drei schrägen Gängen, der letzte ist sein Ende.
fn paint_thread_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let (shaft, neck, rise) = (r * 0.6, -r * 0.6, r * 0.16);
    let head = Rect::from_min_max(c + vec2(-r, -r), c + vec2(r, neck));
    painter.rect_stroke(head, 0.0, stroke, egui::StrokeKind::Middle);
    let line = |a, b| painter.line_segment([c + a, c + b], stroke);
    let end = r * 0.95;
    line(vec2(-shaft, neck), vec2(-shaft, end + rise));
    line(vec2(shaft, neck), vec2(shaft, end - rise));
    for y in [end - r, end - r * 0.5, end] {
        line(vec2(-shaft, y + rise), vec2(shaft, y - rise));
    }
}

/// Zeichnet „Fläche versetzen“: ein Körper, darüber die versetzte Fläche, dazwischen ein Pfeil.
fn paint_offset_faces_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let body = Rect::from_min_max(c + vec2(-r, r * 0.25), c + vec2(r, r));
    painter.rect_stroke(body, 0.0, stroke, egui::StrokeKind::Middle);
    let line = |a, b| painter.line_segment([c + a, c + b], stroke);
    line(vec2(-r, -r), vec2(r, -r));
    let tip = -r * 0.65;
    line(vec2(0.0, r * 0.25), vec2(0.0, tip));
    for side in [-1.0, 1.0] {
        line(vec2(0.0, tip), vec2(side * r * 0.35, tip + r * 0.35));
    }
}

/// Zeichnet „Fläche ersetzen“: ein Körper, dessen Oberseite an einer schrägen Fläche endet.
fn paint_replace_faces_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    // Die Zielfläche ragt beidseits über den Körper hinaus.
    let height = |x: f32| -r * 0.35 - x * 0.45;
    let (left, right) = (-r * 0.6, r * 0.6);
    let pts = vec![
        c + vec2(left, height(left)),
        c + vec2(left, r),
        c + vec2(right, r),
        c + vec2(right, height(right)),
    ];
    painter.add(egui::Shape::line(pts, stroke));
    painter.line_segment([c + vec2(-r, height(-r)), c + vec2(r, height(r))], stroke);
}

/// Zeichnet „Körper teilen“: zwei Hälften mit Abstand, dazwischen die überstehende Trennlinie.
fn paint_split_body_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let half = |y: f32| Rect::from_center_size(c + vec2(0.0, y), vec2(r * 1.3, r * 0.6));
    for y in [-r * 0.65, r * 0.65] {
        painter.rect_stroke(half(y), 0.0, stroke, egui::StrokeKind::Middle);
    }
    painter.line_segment([c + vec2(-r, 0.0), c + vec2(r, 0.0)], stroke);
}

/// Zeichnet „Fläche teilen“: eine Fläche in Schrägsicht mit einer geschwungenen Linie darin.
fn paint_split_face_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let corners = [(-0.5, -0.6), (1.0, -0.6), (0.5, 0.6), (-1.0, 0.6)];
    let pts = corners.map(|(x, y)| c + vec2(x * r, y * r)).to_vec();
    painter.add(egui::Shape::closed_line(pts, stroke));
    let line = [(0.25, -0.6), (0.3, -0.2), (-0.3, 0.2), (-0.25, 0.6)];
    let pts = line.map(|(x, y)| c + vec2(x * r, y * r)).to_vec();
    painter.add(egui::Shape::line(pts, stroke));
}

/// Zeichnet „Verjüngung“: ein Trapez und gestrichelt die senkrechten Wände davor.
fn paint_taper_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let at = |(x, y): (f32, f32)| c + vec2(x * r, y * r);
    let pts = [(-0.45, -0.8), (0.45, -0.8), (0.95, 0.8), (-0.95, 0.8)].map(at);
    painter.add(egui::Shape::closed_line(pts.to_vec(), stroke));
    for x in [-0.95, 0.95] {
        let wall = [at((x, 0.4)), at((x, -0.8))];
        painter.extend(egui::Shape::dashed_line(&wall, stroke, r * 0.25, r * 0.25));
    }
}

/// Zeichnet „Silhouette geteilt“: ein runder Körper mit seiner Umrisslinie als flacher Ellipse.
fn paint_silhouette_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    painter.circle_stroke(c, r, stroke);
    painter.add(egui::Shape::ellipse_stroke(c, vec2(r, r * 0.32), stroke));
}

/// Zeichnet „Spiegeln“: ein Dreieck, die Spiegellinie und das dünne Spiegelbild.
fn paint_mirror_icon(painter: &Painter, rect: Rect, color: Color32) {
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let thin = Stroke::new(1.0, color);
    painter.line_segment([c + vec2(0.0, -r), c + vec2(0.0, r)], thin);
    for (side, width) in [(-1.0, STROKE_WIDTH), (1.0, 1.0)] {
        let points = [(0.25, 0.65), (1.0, 0.65), (0.25, -0.65)];
        let points = points.map(|(x, y)| c + vec2(side * x * r, y * r));
        let stroke = Stroke::new(width, color);
        painter.add(egui::Shape::closed_line(points.to_vec(), stroke));
    }
}

/// Zeichnet das Skizzensymbol in `rect`: ein Rechteck mit Eckpunkten und ein Kreis.
pub fn paint_sketch_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let frame = Rect::from_center_size(c + vec2(-r * 0.2, r * 0.2), vec2(r * 1.4, r * 1.1));
    painter.rect_stroke(frame, 0.0, stroke, egui::StrokeKind::Middle);
    for corner in [
        frame.left_top(),
        frame.right_top(),
        frame.left_bottom(),
        frame.right_bottom(),
    ] {
        painter.circle_filled(corner, 1.8, color);
    }
    painter.circle_stroke(
        frame.right_top() + vec2(-r * 0.1, r * 0.1),
        r * 0.45,
        stroke,
    );
}

/// Zeichnungssymbol: ein Blatt mit Innenrahmen und Schriftfeld.
pub fn paint_drawing_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let thin = Stroke::new(1.0, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let sheet = Rect::from_center_size(c, vec2(r * 1.7, r * 1.3));
    painter.rect_stroke(sheet, 1.0, stroke, egui::StrokeKind::Middle);
    let inner = sheet.shrink(r * 0.22);
    painter.rect_stroke(inner, 0.0, thin, egui::StrokeKind::Middle);
    let block = Rect::from_min_max(
        pos2(inner.right() - r * 0.6, inner.bottom() - r * 0.3),
        inner.right_bottom(),
    );
    painter.rect_stroke(block, 0.0, thin, egui::StrokeKind::Middle);
}

/// Ansichtssymbol: ein kleines Rechteck mit Mittellinien.
pub fn paint_view_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.3;
    let frame = Rect::from_center_size(c, vec2(r * 2.0, r * 1.6));
    painter.rect_stroke(frame, 1.0, stroke, egui::StrokeKind::Middle);
    seg(
        painter,
        [
            pos2(c.x, frame.top() - 2.0),
            pos2(c.x, frame.bottom() + 2.0),
        ],
        Stroke::new(1.0, color),
    );
    seg(
        painter,
        [
            pos2(frame.left() - 2.0, c.y),
            pos2(frame.right() + 2.0, c.y),
        ],
        Stroke::new(1.0, color),
    );
}

/// Symbol einer Positionsnummer für die Zeilen im Abschnitt „Positionen“: Kreis mit
/// Hinweislinie und Punkt.
pub fn paint_balloon_icon(painter: &Painter, rect: Rect, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.22;
    let centre = c + vec2(r * 0.6, -r * 0.6);
    painter.circle_stroke(centre, r, stroke);
    let dot = c + vec2(-r * 1.5, r * 1.5);
    let dir = (centre - dot).normalized();
    seg(painter, [dot, centre - dir * r], Stroke::new(1.0, color));
    painter.circle_filled(dot, 1.5, color);
}

/// Symbol einer Maßart für die Zeilen im Abschnitt „Maße“: Maßlinie mit Pfeilspitzen
/// (waagerecht, senkrecht, schräg), Kreis mit Strich (Durchmesser), Kreisbogen mit Strecke
/// (Radius), zwei Strahlen mit Bogen (Winkel).
pub fn paint_dimension_icon(
    kind: planora_drawing::dimension::DimKind,
) -> impl FnOnce(&Painter, Rect, Color32) {
    use planora_drawing::dimension::DimKind;
    move |painter, rect, color| {
        let stroke = Stroke::new(STROKE_WIDTH, color);
        let thin = Stroke::new(1.0, color);
        let c = rect.center();
        let r = rect.width().min(rect.height()) * 0.36;
        // Maßlinie von `a` nach `b` mit kleinen Pfeilspitzen an beiden Enden.
        let dim_line = |a: Pos2, b: Pos2| {
            seg(painter, [a, b], stroke);
            let d = (b - a).normalized();
            let n = vec2(-d.y, d.x) * 2.5;
            for (tip, back) in [(a, d), (b, -d)] {
                let base = tip + back * 4.0;
                seg(painter, [tip, base + n], stroke);
                seg(painter, [tip, base - n], stroke);
            }
        };
        match kind {
            DimKind::Horizontal => {
                dim_line(c + vec2(-r, 0.0), c + vec2(r, 0.0));
                seg(
                    painter,
                    [c + vec2(-r, -r * 0.8), c + vec2(-r, r * 0.8)],
                    thin,
                );
                seg(painter, [c + vec2(r, -r * 0.8), c + vec2(r, r * 0.8)], thin);
            }
            DimKind::Vertical => {
                dim_line(c + vec2(0.0, -r), c + vec2(0.0, r));
                seg(
                    painter,
                    [c + vec2(-r * 0.8, -r), c + vec2(r * 0.8, -r)],
                    thin,
                );
                seg(painter, [c + vec2(-r * 0.8, r), c + vec2(r * 0.8, r)], thin);
            }
            DimKind::Aligned => {
                dim_line(c + vec2(-r, r * 0.7), c + vec2(r, -r * 0.7));
            }
            DimKind::Diameter => {
                painter.circle_stroke(c, r, stroke);
                seg(
                    painter,
                    [c + vec2(-r, r) * 1.15, c + vec2(r, -r) * 1.15],
                    thin,
                );
            }
            DimKind::Radius => {
                painter.circle_stroke(c, r, thin);
                seg(painter, [c, c + vec2(r, -r) * 0.99], stroke);
            }
            DimKind::Angle => {
                let o = c + vec2(-r, r * 0.8);
                seg(painter, [o, o + vec2(r * 2.0, 0.0)], stroke);
                seg(painter, [o, o + vec2(r * 1.6, -r * 1.4)], stroke);
                let pts: Vec<Pos2> = (0..=6_i32)
                    .map(|i| {
                        let t = -0.72 * (i as f32) / 6.0;
                        o + vec2(t.cos(), t.sin()) * r
                    })
                    .collect();
                painter.add(egui::Shape::line(pts, thin));
            }
        }
    }
}

/// Gezeichnete Symbole für Aktionen, zu denen Phosphor kein passendes Symbol hat (geprüft in
/// `Phosphor-Light-style.css`: es gibt weder Bogen, Ellipse, Parallel, Senkrecht, Tangente,
/// Mittelpunkt noch Punkt-auf-Kurve oder Punkt-Linie-Abstand). Radius, Durchmesser und Winkel
/// zeichnet weiter [`paint_dimension_icon`], Verrunden [`FeatureIcon::Blend`], Fase [`FeatureIcon::Chamfer`].
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HandIcon {
    Arc,
    Ellipse,
    Parallel,
    Perpendicular,
    Tangent,
    Midpoint,
    PointOnCurve,
    DistancePointLine,
    /// Stutzen: zwei gekreuzte Linien, ein Arm fehlt (nur angedeutet, dünn gestrichelt).
    Trim,
    /// Dehnen: eine Linie, gestrichelt verlängert bis an eine senkrechte Grenze.
    Extend,
    /// Brechen: eine Linie mit einer Lücke an einer kreuzenden Linie.
    Break,
    /// Blick auf: die Skizzenebene als Quadrat mit Fadenkreuz, senkrecht gesehen.
    LookAt,
    /// Mittellinie: Strich, Punkt, Strich in einer Linie.
    Centerline,
    /// Polygon: ein Sechseck.
    Polygon,
    /// Langloch: zwei Seiten, zwei halbrunde Enden.
    Slot,
    /// Skizzenrundung: zwei Linien, die Ecke ist ein Viertelbogen.
    Fillet,
    /// Skizzenfase: zwei Linien, die Ecke ist eine schräge Linie.
    Chamfer,
    /// Versatz: eine Linie und ihre parallele Kopie in Abstand.
    Offset,
    /// Verschieben/Kopieren: ein Kreuz mit vier Pfeilspitzen.
    MoveCopy,
    /// Ausrichten: dasselbe Symbol wie der Schritt ([`FeatureIcon::Align`]).
    Align,
    /// Skizzenmaßstab: ein kleines Quadrat in einem großen, mit Pfeil nach außen.
    Scale,
    /// Konzentrisch: zwei Kreise um dieselbe Mitte.
    Concentric,
    /// Kollinear: zwei Strecken mit Lücke auf einer schrägen Geraden.
    Collinear,
    /// Glatt: eine Linie, die ohne Knick in eine Kurve übergeht, Punkt am Übergang.
    Smooth,
    /// Rechteckige Anordnung: 2 × 2 kleine Quadrate, das erste (die Vorlage) kräftig, die
    /// Kopien dünn.
    PatternRect,
    /// Runde Anordnung: kleine Kreise auf einem Kreis um eine Mitte, der erste (die
    /// Vorlage) kräftig.
    PatternCircular,
    /// Fusion „Anordnung auf Pfad“ (TP 12).
    PatternPath,
    /// Skizzenbemaßung: zwei Hilfslinien, dazwischen die Maßlinie mit zwei Pfeilspitzen.
    SketchDimension,
    /// Schneiden (Skizzen 6): ein Körper als dünner Kreis, die Skizzenebene als dünne
    /// Waagerechte; die Schnittstrecke im Körper kräftig, ihre Enden als Punkte.
    SketchIntersect,
    /// Silhouette (Skizzen 6): eine Kugel mit dünnem Äquator, ihr Umriss kräftig.
    SketchSilhouette,
    /// 3D-Geometrie einbeziehen (Skizzen 10): ein Würfel dünn, eine Kante kräftig mit ihren
    /// Enden als Punkte (sie kommt in die Skizze).
    SketchInclude3d,
    /// Auf Fläche projizieren (Skizzen 10): eine gewölbte Fläche dünn, darüber eine dünne
    /// Strecke mit zwei Pfeilen nach unten; die Kurve auf der Fläche kräftig.
    SketchProjectToSurface,
    /// Schnittkurve (Skizzen 10): zwei sich kreuzende Flächen als dünne Vierecke, ihr Schnitt
    /// kräftig mit den Enden als Punkte.
    SketchIntersectionCurve,
    /// Drehprofil (Skizzen 11b): die Achse als dünne Strichlinie senkrecht in der Mitte, rechts
    /// davon der Umriss einer Welle kräftig, links dünn sein Spiegelbild (er wird um die Achse
    /// in die Ebene gedreht).
    SketchSpunProfile,
    /// Isoparametrische Kurve (Skizzen 11b): eine gewölbte Fläche als dünner Umriss, darauf eine
    /// U- und eine V-Linie kräftig.
    SketchIsoparametric,
    /// Spline mit Kontrollpunkten (Skizzen 7): die Kurve kräftig, ihr Kontrollpolygon dünn, die
    /// Kontrollpunkte als Punkte.
    SketchSplineControl,
    /// Kegelschnitt (Skizzen 7): zwei dünne Hilfslinien zum Scheitel, die Kurve kräftig, ein Punkt
    /// auf der Schulter.
    SketchConic,
    /// Text (Skizzen 8): ein großes „A“ kräftig, darunter dünn die Grundlinie des Rahmens.
    Text,
    /// Text auflösen (Skizzen 8): das „A“ in zwei Teile auseinandergerückt, dazwischen kleine
    /// Punkte (aus dem Text werden einzelne Kurven).
    ExplodeText,
    /// Auswahl neu (Messen, P1-2): ein fast geschlossener Kreis mit Pfeilspitze am oberen Ende,
    /// darin zwei Punkte für die beiden Auswahlen, der zweite nur als dünner Ring (er ist nach
    /// dem Neustart noch leer).
    RestartSelection,
    /// Schwerpunkt (P1-14): ein Kreis mit dünnem Achsenkreuz, zwei gegenüberliegende Viertel
    /// gefüllt (das übliche Zeichen für einen Massenmittelpunkt).
    CenterOfMass,
    /// Zebra-Analyse (10e): runder Ausschnitt mit drei schrägen Streifen (Menü „Prüfen“, TP 10 Paket 3).
    Zebra,
    /// Krümmungsanalyse: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“ (Menü „Prüfen“, TP 10 Paket 3).
    CurvatureMap,
    /// Minimalradius: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“ (Menü „Prüfen“, TP 10 Paket 3).
    MinRadius,
    /// Entformungsanalyse: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“ (Menü „Prüfen“, TP 10 Paket 3).
    Draft,
    /// Zugänglichkeitsanalyse: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“ (Menü „Prüfen“, TP 10 Paket 3).
    Accessibility,
    /// Isokurven: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“ (Menü „Prüfen“, TP 10 Paket 3).
    Isocurves,
    /// Krümmungskamm: dieselbe Zeichnung wie die Zeile im Ordner „Analyse“ (Menü „Prüfen“, TP 10 Paket 3).
    CurvatureComb,
    /// Navigationsleiste: freier Orbit, eine geneigte Bahn mit Mittelpunkt.
    NavOrbit,
    /// Navigationsleiste: eingeschränkter Orbit, senkrechte Achse mit waagerechter Bahn.
    NavOrbitConstrained,
    /// Navigationsleiste: Schwenken, Pfeilkreuz.
    NavPan,
    /// Navigationsleiste: Zoom, Lupe mit Plus.
    NavZoom,
    /// Navigationsleiste: Fenster-Zoom, Lupe vor einem Rahmen.
    NavWindowZoom,
    /// Navigationsleiste: Anzeigeeinstellungen, ein Bildschirm.
    NavDisplay,
    /// Navigationsleiste: Ansichtsfenster, vier Felder.
    NavViewports,
}

/// Alle gezeichneten Symbole aus [`HandIcon`].
pub const HAND_DRAWN: &[HandIcon] = &[
    HandIcon::Arc,
    HandIcon::Ellipse,
    HandIcon::Parallel,
    HandIcon::Perpendicular,
    HandIcon::Tangent,
    HandIcon::Midpoint,
    HandIcon::PointOnCurve,
    HandIcon::DistancePointLine,
    HandIcon::Trim,
    HandIcon::Extend,
    HandIcon::Break,
    HandIcon::LookAt,
    HandIcon::Centerline,
    HandIcon::Polygon,
    HandIcon::Slot,
    HandIcon::Fillet,
    HandIcon::Chamfer,
    HandIcon::Offset,
    HandIcon::MoveCopy,
    HandIcon::Align,
    HandIcon::Scale,
    HandIcon::Concentric,
    HandIcon::Collinear,
    HandIcon::Smooth,
    HandIcon::PatternRect,
    HandIcon::PatternCircular,
    HandIcon::PatternPath,
    HandIcon::SketchDimension,
    HandIcon::SketchIntersect,
    HandIcon::SketchSilhouette,
    HandIcon::SketchInclude3d,
    HandIcon::SketchProjectToSurface,
    HandIcon::SketchIntersectionCurve,
    HandIcon::SketchSpunProfile,
    HandIcon::SketchIsoparametric,
    HandIcon::SketchSplineControl,
    HandIcon::SketchConic,
    HandIcon::Text,
    HandIcon::ExplodeText,
    HandIcon::RestartSelection,
    HandIcon::CenterOfMass,
    HandIcon::Zebra,
    HandIcon::CurvatureMap,
    HandIcon::MinRadius,
    HandIcon::Draft,
    HandIcon::Accessibility,
    HandIcon::Isocurves,
    HandIcon::CurvatureComb,
    HandIcon::NavOrbit,
    HandIcon::NavOrbitConstrained,
    HandIcon::NavPan,
    HandIcon::NavZoom,
    HandIcon::NavWindowZoom,
    HandIcon::NavDisplay,
    HandIcon::NavViewports,
];

/// Zeichnet ein [`HandIcon`] in `rect` (Strichbreite 1,5, runde Enden).
pub fn paint_hand_icon(painter: &Painter, rect: Rect, icon: HandIcon, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.38;
    let arc = |center: Pos2, radius: f32, from: f32, to: f32| {
        let pts: Vec<Pos2> = (0..=12_i32)
            .map(|i| {
                let a = from + (to - from) * (i as f32) / 12.0;
                center + vec2(a.cos(), -a.sin()) * radius
            })
            .collect();
        painter.add(egui::Shape::line(pts, stroke));
    };
    match icon {
        HandIcon::Arc => arc(
            c + vec2(0.0, r * 0.4),
            r * 1.1,
            0.4,
            std::f32::consts::PI - 0.4,
        ),
        HandIcon::Ellipse => {
            painter.add(egui::Shape::ellipse_stroke(
                c,
                vec2(r * 1.1, r * 0.65),
                stroke,
            ));
        }
        HandIcon::Parallel => {
            seg(
                painter,
                [c + vec2(-r, r * 0.9), c + vec2(r * 0.3, -r * 0.9)],
                stroke,
            );
            seg(
                painter,
                [c + vec2(-r * 0.2, r * 0.9), c + vec2(r * 1.1, -r * 0.9)],
                stroke,
            );
        }
        HandIcon::Perpendicular => {
            seg(painter, [c + vec2(-r, r), c + vec2(r, r)], stroke);
            seg(painter, [c + vec2(0.0, r), c + vec2(0.0, -r)], stroke);
            let m = r * 0.4;
            let corner = c + vec2(0.0, r);
            seg(
                painter,
                [corner + vec2(m, -m), corner + vec2(m, 0.0)],
                stroke,
            );
            seg(
                painter,
                [corner + vec2(m, -m), corner + vec2(0.0, -m)],
                stroke,
            );
        }
        HandIcon::Tangent => {
            painter.circle_stroke(c + vec2(0.0, -r * 0.2), r * 0.7, stroke);
            seg(
                painter,
                [c + vec2(-r, r * 0.5), c + vec2(r, r * 0.5)],
                stroke,
            );
        }
        HandIcon::Midpoint => {
            seg(painter, [c + vec2(-r, 0.0), c + vec2(r, 0.0)], stroke);
            painter.circle_filled(c, 2.2, color);
            seg(
                painter,
                [c + vec2(0.0, -r * 0.5), c + vec2(0.0, r * 0.5)],
                stroke,
            );
        }
        HandIcon::PointOnCurve => {
            arc(
                c + vec2(0.0, r * 0.6),
                r * 1.3,
                0.5,
                std::f32::consts::PI - 0.5,
            );
            painter.circle_filled(c + vec2(0.0, r * 0.6 - r * 1.3), 2.2, color);
        }
        HandIcon::DistancePointLine => {
            seg(
                painter,
                [c + vec2(-r, r * 0.8), c + vec2(r, r * 0.8)],
                stroke,
            );
            painter.circle_filled(c + vec2(0.0, -r * 0.8), 2.2, color);
            seg(
                painter,
                [c + vec2(0.0, -r * 0.5), c + vec2(0.0, r * 0.8)],
                stroke,
            );
        }
        HandIcon::Trim => {
            // Senkrechte Schneide, waagerechter Arm links; rechts der weggestutzte Arm dünn
            // gestrichelt.
            seg(painter, [c + vec2(0.0, -r), c + vec2(0.0, r)], stroke);
            seg(painter, [c + vec2(-r, 0.0), c], stroke);
            let thin = Stroke::new(1.0, color);
            painter.extend(egui::Shape::dashed_line(
                &[c + vec2(r * 0.25, 0.0), c + vec2(r, 0.0)],
                thin,
                2.0,
                2.0,
            ));
        }
        HandIcon::Extend => {
            // Grenze rechts, Linie von links, dünn gestrichelt bis an die Grenze verlängert.
            seg(painter, [c + vec2(r, -r), c + vec2(r, r)], stroke);
            seg(painter, [c + vec2(-r, 0.0), c + vec2(0.0, 0.0)], stroke);
            let thin = Stroke::new(1.0, color);
            painter.extend(egui::Shape::dashed_line(
                &[c + vec2(r * 0.15, 0.0), c + vec2(r * 0.9, 0.0)],
                thin,
                2.0,
                2.0,
            ));
        }
        HandIcon::Break => {
            // Kreuzende Linie schräg, die waagerechte Linie an ihr in zwei Teile gebrochen.
            seg(
                painter,
                [c + vec2(-r * 0.4, r), c + vec2(r * 0.4, -r)],
                stroke,
            );
            let gap = r * 0.3;
            seg(painter, [c + vec2(-r, 0.0), c + vec2(-gap, 0.0)], stroke);
            seg(painter, [c + vec2(gap, 0.0), c + vec2(r, 0.0)], stroke);
            painter.circle_filled(c + vec2(-gap, 0.0), 1.8, color);
            painter.circle_filled(c + vec2(gap, 0.0), 1.8, color);
        }
        HandIcon::Polygon => {
            let corner = |i: i32| {
                let a = std::f32::consts::FRAC_PI_3 * i as f32;
                c + vec2(a.cos(), -a.sin()) * r * 1.1
            };
            for i in 0..6 {
                seg(painter, [corner(i), corner(i + 1)], stroke);
            }
        }
        HandIcon::Slot => {
            let (half, h) = (r * 0.6, r * 0.5);
            let pi = std::f32::consts::PI;
            seg(painter, [c + vec2(-half, -h), c + vec2(half, -h)], stroke);
            seg(painter, [c + vec2(-half, h), c + vec2(half, h)], stroke);
            arc(c + vec2(-half, 0.0), h, pi / 2.0, pi * 1.5);
            arc(c + vec2(half, 0.0), h, -pi / 2.0, pi / 2.0);
        }
        HandIcon::Fillet => {
            // Senkrechte und waagerechte Linie, die Ecke rechts oben ein Viertelbogen.
            let k = r * 0.7;
            seg(painter, [c + vec2(-r, r), c + vec2(-r, -r + k)], stroke);
            arc(
                c + vec2(-r + k, -r + k),
                k,
                std::f32::consts::FRAC_PI_2,
                std::f32::consts::PI,
            );
            seg(painter, [c + vec2(-r + k, -r), c + vec2(r, -r)], stroke);
        }
        HandIcon::Chamfer => {
            let k = r * 0.7;
            seg(painter, [c + vec2(-r, r), c + vec2(-r, -r + k)], stroke);
            seg(
                painter,
                [c + vec2(-r, -r + k), c + vec2(-r + k, -r)],
                stroke,
            );
            seg(painter, [c + vec2(-r + k, -r), c + vec2(r, -r)], stroke);
        }
        HandIcon::Offset => {
            seg(
                painter,
                [c + vec2(-r, r * 0.5), c + vec2(r, r * 0.5)],
                stroke,
            );
            let thin = Stroke::new(1.0, color);
            painter.extend(egui::Shape::dashed_line(
                &[c + vec2(-r, -r * 0.5), c + vec2(r, -r * 0.5)],
                thin,
                2.0,
                2.0,
            ));
            seg(
                painter,
                [c + vec2(0.0, r * 0.3), c + vec2(0.0, -r * 0.3)],
                thin,
            );
        }
        HandIcon::MoveCopy => {
            seg(painter, [c + vec2(-r, 0.0), c + vec2(r, 0.0)], stroke);
            seg(painter, [c + vec2(0.0, -r), c + vec2(0.0, r)], stroke);
            let h = r * 0.35;
            for (d, p) in [
                (vec2(1.0, 0.0), vec2(0.0, 1.0)),
                (vec2(-1.0, 0.0), vec2(0.0, 1.0)),
                (vec2(0.0, 1.0), vec2(1.0, 0.0)),
                (vec2(0.0, -1.0), vec2(1.0, 0.0)),
            ] {
                let tip = c + d * r;
                seg(painter, [tip, tip - d * h + p * h], stroke);
                seg(painter, [tip, tip - d * h - p * h], stroke);
            }
        }
        HandIcon::Align => paint_align_icon(painter, rect, color),
        HandIcon::Scale => {
            painter.rect_stroke(
                Rect::from_center_size(c + vec2(-r * 0.35, r * 0.35), vec2(r * 0.9, r * 0.9)),
                0.0,
                stroke,
                egui::StrokeKind::Middle,
            );
            seg(
                painter,
                [c + vec2(-r * 0.1, r * 0.1), c + vec2(r, -r)],
                stroke,
            );
            seg(painter, [c + vec2(r, -r), c + vec2(r * 0.4, -r)], stroke);
            seg(painter, [c + vec2(r, -r), c + vec2(r, -r * 0.4)], stroke);
        }
        HandIcon::Concentric => {
            painter.circle_stroke(c, r, stroke);
            painter.circle_stroke(c, r * 0.45, stroke);
        }
        HandIcon::Collinear => {
            seg(
                painter,
                [c + vec2(-r, r), c + vec2(-r * 0.2, r * 0.2)],
                stroke,
            );
            seg(
                painter,
                [c + vec2(r * 0.2, -r * 0.2), c + vec2(r, -r)],
                stroke,
            );
        }
        HandIcon::Smooth => {
            // Linie bis zum Übergang, dann eine Kurve mit derselben Richtung (quadratisch).
            let joint = c + vec2(-r * 0.1, r * 0.6);
            seg(painter, [c + vec2(-r, r * 0.6), joint], stroke);
            let (ctrl, end) = (c + vec2(r * 0.8, r * 0.6), c + vec2(r, -r));
            let pts: Vec<Pos2> = (0..=12_i32)
                .map(|i| {
                    let t = i as f32 / 12.0;
                    let u = 1.0 - t;
                    (joint.to_vec2() * (u * u)
                        + ctrl.to_vec2() * (2.0 * u * t)
                        + end.to_vec2() * (t * t))
                        .to_pos2()
                })
                .collect();
            painter.add(egui::Shape::line(pts, stroke));
            painter.circle_filled(joint, 2.2, color);
        }
        HandIcon::PatternRect => {
            // Vorlage oben links kräftig, die drei Kopien dünn (wie Fusion).
            let (k, half) = (r * 0.55, r * 0.35);
            let thin = Stroke::new(1.0, color);
            for (i, d) in [vec2(-k, -k), vec2(k, -k), vec2(-k, k), vec2(k, k)]
                .into_iter()
                .enumerate()
            {
                painter.rect_stroke(
                    Rect::from_center_size(c + d, vec2(half * 2.0, half * 2.0)),
                    0.0,
                    if i == 0 { stroke } else { thin },
                    egui::StrokeKind::Middle,
                );
            }
        }
        HandIcon::PatternCircular => {
            // Sechs kleine Kreise um die Mitte, der obere (die Vorlage) kräftig.
            let thin = Stroke::new(1.0, color);
            painter.circle_filled(c, 1.6, color);
            for i in 0..6 {
                let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::FRAC_PI_3 * i as f32;
                let at = c + vec2(a.cos(), -a.sin()) * r * 0.8;
                painter.circle_stroke(at, r * 0.26, if i == 0 { stroke } else { thin });
            }
        }
        HandIcon::PatternPath => {
            // Ein Bogen und darauf drei kleine Quadrate, das linke (die Vorlage) kräftig.
            let thin = Stroke::new(1.0, color);
            let at = |deg: f32| {
                let a = deg.to_radians();
                c + vec2(a.cos() * r * 0.8, r * 0.5 - a.sin() * r * 1.1)
            };
            let line: Vec<_> = (0..=12).map(|i| at(180.0 - 15.0 * i as f32)).collect();
            painter.add(egui::Shape::line(line, thin));
            for (i, deg) in [180.0, 90.0, 0.0].into_iter().enumerate() {
                let half = vec2(r * 0.5, r * 0.5);
                let pen = if i == 0 { stroke } else { thin };
                let square = Rect::from_center_size(at(deg), half);
                painter.rect_stroke(square, 0.0, pen, egui::StrokeKind::Middle);
            }
        }
        HandIcon::SketchDimension => {
            // Unten die bemaßte Kante, darüber zwei dünne Hilfslinien und die Maßlinie mit
            // Pfeilspitzen nach außen.
            seg(painter, [c + vec2(-r, r), c + vec2(r, r)], stroke);
            let thin = Stroke::new(1.0, color);
            seg(painter, [c + vec2(-r, r * 0.6), c + vec2(-r, -r)], thin);
            seg(painter, [c + vec2(r, r * 0.6), c + vec2(r, -r)], thin);
            let y = -r * 0.45;
            seg(painter, [c + vec2(-r, y), c + vec2(r, y)], stroke);
            let h = r * 0.35;
            for (tip, d) in [(c + vec2(-r, y), 1.0), (c + vec2(r, y), -1.0)] {
                seg(painter, [tip, tip + vec2(d * h, -h * 0.7)], stroke);
                seg(painter, [tip, tip + vec2(d * h, h * 0.7)], stroke);
            }
        }
        HandIcon::SketchIntersect => {
            // Körper dünn, die Ebene dünn über die ganze Breite; was die Ebene im Körper trifft,
            // kräftig mit den beiden Randpunkten.
            let thin = Stroke::new(1.0, color);
            painter.circle_stroke(c, r * 0.8, thin);
            let y = r * 0.25;
            seg(painter, [c + vec2(-r * 1.2, y), c + vec2(r * 1.2, y)], thin);
            let half = ((r * 0.8).powi(2) - y * y).sqrt();
            seg(painter, [c + vec2(-half, y), c + vec2(half, y)], stroke);
            painter.circle_filled(c + vec2(-half, y), 1.6, color);
            painter.circle_filled(c + vec2(half, y), 1.6, color);
        }
        HandIcon::SketchSilhouette => {
            // Kugel: Äquator als flache dünne Ellipse, der Umriss kräftig.
            painter.add(egui::Shape::ellipse_stroke(
                c,
                vec2(r, r * 0.35),
                Stroke::new(1.0, color),
            ));
            painter.circle_stroke(c, r, stroke);
        }
        HandIcon::SketchInclude3d => {
            // Würfel schräg: Vorder- und Rückseite dünn, verbunden; die obere Vorderkante kräftig.
            let thin = Stroke::new(1.0, color);
            let (s, o) = (r * 0.65, vec2(r * 0.35, -r * 0.35));
            let front = [
                c + vec2(-s, -s) - o * 0.5,
                c + vec2(s, -s) - o * 0.5,
                c + vec2(s, s) - o * 0.5,
                c + vec2(-s, s) - o * 0.5,
            ];
            for k in 0..4 {
                let (a, b) = (front[k], front[(k + 1) % 4]);
                seg(painter, [a + o, b + o], thin);
                seg(painter, [a, a + o], thin);
                if k != 0 {
                    seg(painter, [a, b], thin);
                }
            }
            seg(painter, [front[0], front[1]], stroke);
            painter.circle_filled(front[0], 1.6, color);
            painter.circle_filled(front[1], 1.6, color);
        }
        HandIcon::SketchProjectToSurface => {
            // Oben die Quelle dünn mit zwei Pfeilen nach unten, unten die Fläche als flacher
            // Bogen dünn und die aufgelegte Kurve kräftig.
            let thin = Stroke::new(1.0, color);
            let arc = |k: i32, lift: f32| {
                let t = k as f32 / 16.0 * 2.0 - 1.0;
                c + vec2(t * r * 1.1, r * 0.75 - lift - (1.0 - t * t) * r * 0.45)
            };
            let surface: Vec<Pos2> = (0..=16).map(|k| arc(k, 0.0)).collect();
            painter.add(egui::Shape::line(surface, thin));
            let on: Vec<Pos2> = (3..=13).map(|k| arc(k, r * 0.2)).collect();
            painter.add(egui::Shape::line(on, stroke));
            let y = -r * 0.9;
            seg(painter, [c + vec2(-r * 0.6, y), c + vec2(r * 0.6, y)], thin);
            for x in [-r * 0.4, r * 0.4] {
                let (top, tip) = (c + vec2(x, y + r * 0.2), c + vec2(x, -r * 0.05));
                seg(painter, [top, tip], thin);
                seg(painter, [tip, tip + vec2(-r * 0.15, -r * 0.18)], thin);
                seg(painter, [tip, tip + vec2(r * 0.15, -r * 0.18)], thin);
            }
        }
        HandIcon::SketchIntersectionCurve => {
            // Zwei schräge Flächen als dünne Vierecke, die sich in der Mitte kreuzen; ihr Schnitt
            // kräftig.
            let thin = Stroke::new(1.0, color);
            let quad = |pts: [Pos2; 4]| {
                for k in 0..4 {
                    seg(painter, [pts[k], pts[(k + 1) % 4]], thin);
                }
            };
            quad([
                c + vec2(-r, -r * 0.2),
                c + vec2(r * 0.2, -r),
                c + vec2(r, r * 0.2),
                c + vec2(-r * 0.2, r),
            ]);
            quad([
                c + vec2(-r, r * 0.35),
                c + vec2(-r * 0.35, -r * 0.6),
                c + vec2(r, -r * 0.35),
                c + vec2(r * 0.35, r * 0.6),
            ]);
            let (a, b) = (c + vec2(-r * 0.55, r * 0.05), c + vec2(r * 0.55, -r * 0.05));
            seg(painter, [a, b], stroke);
            painter.circle_filled(a, 1.6, color);
            painter.circle_filled(b, 1.6, color);
        }
        HandIcon::SketchSpunProfile => {
            // Achse als Strichlinie in der Mitte; der Umriss einer gestuften Welle rechts
            // kräftig, links als dünnes Spiegelbild.
            let thin = Stroke::new(1.0, color);
            for k in 0..3 {
                let y = -r * 1.1 + k as f32 * r * 0.8;
                seg(
                    painter,
                    [c + vec2(0.0, y), c + vec2(0.0, y + r * 0.5)],
                    thin,
                );
            }
            let outline = [
                vec2(0.0, -r),
                vec2(r * 0.9, -r),
                vec2(r * 0.9, -r * 0.2),
                vec2(r * 0.45, -r * 0.2),
                vec2(r * 0.45, r),
                vec2(0.0, r),
            ];
            for w in outline.windows(2) {
                seg(painter, [c + w[0], c + w[1]], stroke);
            }
            let mirror = [
                vec2(-r * 0.9, -r),
                vec2(-r * 0.9, -r * 0.2),
                vec2(-r * 0.45, -r * 0.2),
            ];
            seg(painter, [c + vec2(0.0, -r), c + mirror[0]], thin);
            seg(painter, [c + mirror[0], c + mirror[1]], thin);
            seg(painter, [c + mirror[1], c + mirror[2]], thin);
            seg(painter, [c + mirror[2], c + vec2(-r * 0.45, r)], thin);
            seg(painter, [c + vec2(-r * 0.45, r), c + vec2(0.0, r)], thin);
        }
        HandIcon::SketchIsoparametric => {
            // Gewölbte Fläche: oben und unten nach oben gebogene Ränder (dünn), dazu eine
            // U-Linie (senkrecht, leicht gebogen) und eine V-Linie (quer, gebogen) kräftig.
            let thin = Stroke::new(1.0, color);
            let bow = |x: f32| -0.3 * r * (1.0 - x * x);
            let across = |y: f32| -> Vec<Pos2> {
                (0..=12_i32)
                    .map(|i| {
                        let x = -1.0 + 2.0 * i as f32 / 12.0;
                        c + vec2(x * r, y + bow(x))
                    })
                    .collect()
            };
            painter.add(egui::Shape::line(across(-r), thin));
            painter.add(egui::Shape::line(across(r), thin));
            seg(painter, [c + vec2(-r, -r), c + vec2(-r, r)], thin);
            seg(painter, [c + vec2(r, -r), c + vec2(r, r)], thin);
            painter.add(egui::Shape::line(across(0.0), stroke));
            let x = 0.2;
            let up: Vec<Pos2> = (0..=8_i32)
                .map(|i| {
                    let y = -r + 2.0 * r * i as f32 / 8.0;
                    c + vec2(x * r + 0.08 * r * (y / r) * (y / r), y + bow(x))
                })
                .collect();
            painter.add(egui::Shape::line(up, stroke));
        }
        HandIcon::SketchSplineControl => {
            // Bézier-Stück über vier Kontrollpunkte, dünn verbunden.
            let thin = Stroke::new(1.0, color);
            let ctrl = [
                c + vec2(-r * 1.1, r),
                c + vec2(-r * 0.5, -r),
                c + vec2(r * 0.5, r * 0.5),
                c + vec2(r * 1.1, -r * 0.8),
            ];
            for w in ctrl.windows(2) {
                seg(painter, [w[0], w[1]], thin);
            }
            let curve: Vec<Pos2> = (0..=16_i32)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    let s = 1.0 - t;
                    let (b0, b1) = (s * s * s, 3.0 * s * s * t);
                    let (b2, b3) = (3.0 * s * t * t, t * t * t);
                    Pos2::new(
                        b0 * ctrl[0].x + b1 * ctrl[1].x + b2 * ctrl[2].x + b3 * ctrl[3].x,
                        b0 * ctrl[0].y + b1 * ctrl[1].y + b2 * ctrl[2].y + b3 * ctrl[3].y,
                    )
                })
                .collect();
            painter.add(egui::Shape::line(curve, stroke));
            for p in ctrl {
                painter.circle_filled(p, 1.6, color);
            }
        }
        HandIcon::SketchConic => {
            // Start und Ende unten, der Scheitel oben: quadratische Kurve mit Gewicht, Rho 0,6.
            let thin = Stroke::new(1.0, color);
            let start = c + vec2(-r * 1.1, r);
            let apex = c + vec2(0.0, -r * 1.1);
            let end = c + vec2(r * 1.1, r);
            seg(painter, [start, apex], thin);
            seg(painter, [apex, end], thin);
            let w = 1.5_f32;
            let at = |t: f32| {
                let s = 1.0 - t;
                let (b0, b1, b2) = (s * s, 2.0 * w * s * t, t * t);
                let sum = b0 + b1 + b2;
                Pos2::new(
                    (b0 * start.x + b1 * apex.x + b2 * end.x) / sum,
                    (b0 * start.y + b1 * apex.y + b2 * end.y) / sum,
                )
            };
            let curve: Vec<Pos2> = (0..=16_i32).map(|i| at(i as f32 / 16.0)).collect();
            painter.add(egui::Shape::line(curve, stroke));
            painter.circle_filled(at(0.5), 1.6, color);
        }
        HandIcon::Text => {
            // „A“ aus zwei Schrägen und dem Querstrich, darunter dünn die Grundlinie.
            let (top, left, right) = (
                c + vec2(0.0, -r * 1.05),
                c + vec2(-r * 0.8, r * 0.75),
                c + vec2(r * 0.8, r * 0.75),
            );
            seg(painter, [left, top], stroke);
            seg(painter, [top, right], stroke);
            seg(
                painter,
                [c + vec2(-r * 0.45, r * 0.1), c + vec2(r * 0.45, r * 0.1)],
                stroke,
            );
            let thin = Stroke::new(1.0, color);
            seg(
                painter,
                [c + vec2(-r * 1.1, r * 1.05), c + vec2(r * 1.1, r * 1.05)],
                thin,
            );
        }
        HandIcon::ExplodeText => {
            // Linke Hälfte des „A“ nach links unten, rechte nach rechts unten gerückt, dazwischen
            // drei Punkte.
            let (dl, dr) = (vec2(-r * 0.3, r * 0.1), vec2(r * 0.3, r * 0.1));
            let top = c + vec2(0.0, -r * 1.05);
            seg(
                painter,
                [c + vec2(-r * 0.8, r * 0.75) + dl, top + dl],
                stroke,
            );
            seg(
                painter,
                [top + dr, c + vec2(r * 0.8, r * 0.75) + dr],
                stroke,
            );
            seg(
                painter,
                [
                    c + vec2(-r * 0.45, r * 0.1) + dl,
                    c + vec2(-r * 0.15, r * 0.1) + dl,
                ],
                stroke,
            );
            seg(
                painter,
                [
                    c + vec2(r * 0.15, r * 0.1) + dr,
                    c + vec2(r * 0.45, r * 0.1) + dr,
                ],
                stroke,
            );
            let thin = Stroke::new(1.0, color);
            seg(
                painter,
                [c + vec2(-r * 1.1, r * 1.05), c + vec2(r * 1.1, r * 1.05)],
                thin,
            );
            for y in [-0.5_f32, 0.0, 0.5] {
                painter.circle_filled(c + vec2(0.0, r * y), 1.2, color);
            }
        }
        HandIcon::RestartSelection => {
            // Kreis gegen den Uhrzeigersinn von rechts unten fast ganz herum bis rechts oben;
            // die Lücke liegt rechts, die Pfeilspitze am Ende zeigt nach unten in die Lücke.
            let radius = r * 1.05;
            let (from, to) = (-0.35_f32, std::f32::consts::TAU - 0.75);
            arc(c, radius, from, to);
            let tip = c + vec2(to.cos(), -to.sin()) * radius;
            // Laufrichtung am Ende (Ableitung von (cos a, −sin a)) und quer dazu.
            let dir = vec2(-to.sin(), -to.cos());
            let side = vec2(-dir.y, dir.x);
            let h = r * 0.45;
            seg(painter, [tip, tip - dir * h + side * h * 0.7], stroke);
            seg(painter, [tip, tip - dir * h - side * h * 0.7], stroke);
            // Auswahl 1 gefüllt, Auswahl 2 leer.
            painter.circle_filled(c + vec2(-r * 0.35, 0.0), 1.6, color);
            painter.circle_stroke(c + vec2(r * 0.35, 0.0), 1.6, Stroke::new(1.0, color));
        }
        HandIcon::CenterOfMass => {
            let radius = r * 0.95;
            // Viertel oben rechts und unten links gefüllt (Mitte und Bogenpunkte, konvex).
            for start in [0.0_f32, std::f32::consts::PI] {
                let mut pts = vec![c];
                pts.extend((0..=8_i32).map(|i| {
                    let a = start + std::f32::consts::FRAC_PI_2 * (i as f32) / 8.0;
                    c + vec2(a.cos(), -a.sin()) * radius
                }));
                painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
            }
            painter.circle_stroke(c, radius, stroke);
            // Achsenkreuz dünn, etwas über den Kreis hinaus.
            let thin = Stroke::new(1.0, color);
            let reach = r * 1.2;
            painter.line_segment([c + vec2(-reach, 0.0), c + vec2(reach, 0.0)], thin);
            painter.line_segment([c + vec2(0.0, -reach), c + vec2(0.0, reach)], thin);
        }
        // Die sieben Flächenanalysen zeichnen die Zeilensymbole der Fenstermodule: Menü und
        // Feature-Baum zeigen dasselbe Bild. Die Zeichnung hat eigene Farben und braucht nur das
        // Thema; es folgt aus der Helligkeit der Strichfarbe (helle Schrift = dunkles Thema).
        HandIcon::Zebra
        | HandIcon::CurvatureMap
        | HandIcon::MinRadius
        | HandIcon::Draft
        | HandIcon::Accessibility
        | HandIcon::Isocurves
        | HandIcon::CurvatureComb => {
            let dark = u32::from(color.r()) + u32::from(color.g()) + u32::from(color.b()) > 3 * 128;
            match icon {
                HandIcon::Zebra => crate::zebra_dialog::paint_row_glyph(painter, rect, dark),
                HandIcon::CurvatureMap => {
                    crate::curvature_map_dialog::paint_row_glyph(painter, rect, dark);
                }
                HandIcon::MinRadius => {
                    crate::min_radius_dialog::paint_row_glyph(painter, rect, dark)
                }
                HandIcon::Draft => crate::draft_dialog::paint_row_glyph(painter, rect, dark),
                HandIcon::Accessibility => {
                    crate::access_dialog::paint_row_glyph(painter, rect, dark)
                }
                HandIcon::Isocurves => crate::iso_dialog::paint_row_glyph(painter, rect, dark),
                _ => crate::comb_dialog::paint_row_glyph(painter, rect, dark),
            }
        }
        HandIcon::Centerline => {
            seg(
                painter,
                [c + vec2(-r, 0.0), c + vec2(-r * 0.45, 0.0)],
                stroke,
            );
            seg(
                painter,
                [c + vec2(-r * 0.1, 0.0), c + vec2(r * 0.1, 0.0)],
                stroke,
            );
            seg(painter, [c + vec2(r * 0.45, 0.0), c + vec2(r, 0.0)], stroke);
        }
        HandIcon::NavOrbit => {
            // Geneigte Bahn aus Strecken, in der Mitte ein Punkt, an der Bahn ein Pfeilkopf.
            let (rx, ry) = (r * 1.1, r * 0.55);
            let tilt = -0.5_f32;
            let pt = |a: f32| {
                let (x, y) = (rx * a.cos(), ry * a.sin());
                c + vec2(
                    x * tilt.cos() - y * tilt.sin(),
                    x * tilt.sin() + y * tilt.cos(),
                )
            };
            for i in 0..16 {
                let a = std::f32::consts::TAU * i as f32 / 16.0;
                let b = std::f32::consts::TAU * (i + 1) as f32 / 16.0;
                seg(painter, [pt(a), pt(b)], stroke);
            }
            painter.circle_filled(c, r * 0.22, color);
            let tip = pt(0.0);
            seg(painter, [tip, tip + vec2(-r * 0.3, -r * 0.35)], stroke);
            seg(painter, [tip, tip + vec2(r * 0.3, -r * 0.1)], stroke);
        }
        HandIcon::NavOrbitConstrained => {
            // Senkrechte Achse, die Bahn legt sich als flache Ellipse darum.
            seg(
                painter,
                [c + vec2(0.0, -r * 1.1), c + vec2(0.0, r * 1.1)],
                stroke,
            );
            let (rx, ry) = (r * 1.1, r * 0.4);
            for i in 0..16 {
                let a = std::f32::consts::TAU * i as f32 / 16.0;
                let b = std::f32::consts::TAU * (i + 1) as f32 / 16.0;
                seg(
                    painter,
                    [
                        c + vec2(rx * a.cos(), ry * a.sin()),
                        c + vec2(rx * b.cos(), ry * b.sin()),
                    ],
                    stroke,
                );
            }
        }
        HandIcon::NavPan => {
            let tip = r * 1.1;
            for d in [vec2(1.0, 0.0), vec2(0.0, 1.0)] {
                seg(painter, [c - d * tip, c + d * tip], stroke);
            }
            // Pfeilspitzen an den vier Enden.
            let k = r * 0.35;
            for d in [
                vec2(1.0, 0.0),
                vec2(-1.0, 0.0),
                vec2(0.0, 1.0),
                vec2(0.0, -1.0),
            ] {
                let n = vec2(-d.y, d.x);
                let end = c + d * tip;
                seg(painter, [end, end - d * k + n * k], stroke);
                seg(painter, [end, end - d * k - n * k], stroke);
            }
        }
        HandIcon::NavZoom | HandIcon::NavWindowZoom => {
            let window = icon == HandIcon::NavWindowZoom;
            let lens_c = c + vec2(-r * 0.15, -r * 0.15);
            let lens_r = r * 0.7;
            painter.circle_stroke(lens_c, lens_r, stroke);
            let dir = vec2(1.0, 1.0).normalized();
            seg(
                painter,
                [lens_c + dir * lens_r, lens_c + dir * (lens_r + r * 0.65)],
                stroke,
            );
            if window {
                painter.rect_stroke(
                    Rect::from_center_size(lens_c, vec2(lens_r * 1.0, lens_r * 0.8)),
                    0.0,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            } else {
                seg(
                    painter,
                    [
                        lens_c - vec2(lens_r * 0.5, 0.0),
                        lens_c + vec2(lens_r * 0.5, 0.0),
                    ],
                    stroke,
                );
                seg(
                    painter,
                    [
                        lens_c - vec2(0.0, lens_r * 0.5),
                        lens_c + vec2(0.0, lens_r * 0.5),
                    ],
                    stroke,
                );
            }
        }
        HandIcon::NavDisplay => {
            painter.rect_stroke(
                Rect::from_center_size(c + vec2(0.0, -r * 0.2), vec2(r * 2.2, r * 1.5)),
                1.0,
                stroke,
                egui::StrokeKind::Middle,
            );
            seg(
                painter,
                [c + vec2(0.0, r * 0.55), c + vec2(0.0, r * 0.95)],
                stroke,
            );
            seg(
                painter,
                [c + vec2(-r * 0.6, r * 0.95), c + vec2(r * 0.6, r * 0.95)],
                stroke,
            );
        }
        HandIcon::NavViewports => {
            let half = r * 0.95;
            let g = r * 0.15;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let center = c + vec2(sx * (half / 2.0 + g), sy * (half / 2.0 + g));
                painter.rect_stroke(
                    Rect::from_center_size(center, vec2(half, half)),
                    0.5,
                    stroke,
                    egui::StrokeKind::Middle,
                );
            }
        }
        HandIcon::LookAt => {
            painter.rect_stroke(
                Rect::from_center_size(c, vec2(r * 2.0, r * 2.0)),
                1.0,
                stroke,
                egui::StrokeKind::Middle,
            );
            seg(
                painter,
                [c + vec2(-r * 0.5, 0.0), c + vec2(r * 0.5, 0.0)],
                stroke,
            );
            seg(
                painter,
                [c + vec2(0.0, -r * 0.5), c + vec2(0.0, r * 0.5)],
                stroke,
            );
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Einheitlicher Zugriff: Symbolschrift oder gezeichnet
// ---------------------------------------------------------------------------------------------

/// Woher ein Symbol kommt: aus der Symbolschrift oder von einer Zeichenfunktion.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IconSource {
    Font(Icon),
    Hand(HandIcon),
    Feature(FeatureIcon),
    Body(BodyKind),
    Dimension(planora_drawing::dimension::DimKind),
    /// Befehl des Menüs „Konstruieren“ (Skizzen 6).
    Plane(crate::plane_dialog::PlaneCommand),
    /// Befehl der Konstruktionsachsen im Menü „Konstruieren“ (TP 5c): das Symbol der Achse.
    Axis,
    /// Befehl der Konstruktionspunkte im Menü „Konstruieren“ (TP 7 E2): je Methode ein Symbol.
    PointMethod(crate::point_info::PointCommand),
    /// Befehl „Benutzerkoordinatensystem (BKS)“ im Menü „Konstruieren“ (TP 7 E3).
    Ucs,
    /// Eintrag einer Auswahlliste des Fensters „Extrudieren“ (TP 5a, Handtest D4).
    Extrude(ExtrudeIcon),
    /// Eintrag einer Auswahlliste des Fensters „Bohrung“ (TP 11).
    Hole(HoleIcon),
}

/// Symbol zu einer Körperart (Menü „Erzeugen“, Feature-Baum): wo Phosphor ein passendes Symbol
/// hat, die Schrift; sonst (Kegel, Netz, Kombination, ...) das Symbol des Feature-Baums.
pub fn body_icon(kind: BodyKind) -> IconSource {
    match kind {
        BodyKind::Box => IconSource::Font(Icon::Box),
        BodyKind::Cylinder => IconSource::Font(Icon::Cylinder),
        BodyKind::Sphere => IconSource::Font(Icon::Sphere),
        BodyKind::Extrusion => IconSource::Font(Icon::Extrude),
        BodyKind::Revolution => IconSource::Font(Icon::Revolve),
        BodyKind::Combined => IconSource::Font(Icon::Union),
        BodyKind::Step => IconSource::Font(Icon::StepBody),
        BodyKind::Cone | BodyKind::Mesh => IconSource::Body(kind),
    }
}

/// Symbol eines Skizzenwerkzeugs (`sketch_panel::TOOLS`).
pub fn sketch_tool_icon(tool: crate::sketch_state::Tool) -> IconSource {
    use crate::sketch_state::Tool as T;
    match tool {
        T::Select => IconSource::Font(Icon::ToolSelect),
        T::Point => IconSource::Font(Icon::ToolPoint),
        T::Line => IconSource::Font(Icon::ToolLine),
        T::Rectangle => IconSource::Font(Icon::ToolRectangle),
        T::Circle => IconSource::Font(Icon::ToolCircle),
        T::Arc => IconSource::Hand(HandIcon::Arc),
        T::Polygon => IconSource::Hand(HandIcon::Polygon),
        T::Slot => IconSource::Hand(HandIcon::Slot),
        T::Ellipse => IconSource::Hand(HandIcon::Ellipse),
        T::Spline => IconSource::Font(Icon::ToolSpline),
        T::ProjectEdge => IconSource::Font(Icon::ToolProjectEdge),
        T::Trim => IconSource::Hand(HandIcon::Trim),
        T::Extend => IconSource::Hand(HandIcon::Extend),
        T::Break => IconSource::Hand(HandIcon::Break),
        T::Fillet => IconSource::Hand(HandIcon::Fillet),
        T::Offset => IconSource::Hand(HandIcon::Offset),
        T::MoveCopy => IconSource::Hand(HandIcon::MoveCopy),
        T::Scale => IconSource::Hand(HandIcon::Scale),
        T::Dimension => IconSource::Hand(HandIcon::SketchDimension),
        // Der Knopf zeigt die zuletzt benutzte Art (`sketch_kind_icon`); das hier ist die erste.
        T::Pattern => IconSource::Hand(HandIcon::PatternRect),
        T::Constraint(action) => sketch_action_icon(action),
        T::InsertControlPoint => IconSource::Hand(HandIcon::SketchSplineControl),
        T::Text => IconSource::Hand(HandIcon::Text),
        // Wie der Spline mit Kontrollpunkten: Die Übergangskurve ist einer.
        T::BlendCurve => IconSource::Hand(HandIcon::SketchSplineControl),
    }
}

/// Symbol einer Art in der Liste eines Knopfs: die Fasen und die kreisförmige Anordnung haben
/// ihr eigenes, sonst das des Werkzeugs.
pub fn sketch_kind_icon(kind: crate::sketch_kinds::ToolKind) -> IconSource {
    use crate::sketch_kinds::ToolKind as K;
    match kind {
        K::ChamferEqual | K::ChamferDistanceAngle | K::ChamferTwoDistances => {
            IconSource::Hand(HandIcon::Chamfer)
        }
        K::PatternCircular => IconSource::Hand(HandIcon::PatternCircular),
        K::PatternPath => IconSource::Hand(HandIcon::PatternPath),
        K::Intersect => IconSource::Hand(HandIcon::SketchIntersect),
        K::Silhouette => IconSource::Hand(HandIcon::SketchSilhouette),
        K::Include3d => IconSource::Hand(HandIcon::SketchInclude3d),
        K::ProjectToSurface => IconSource::Hand(HandIcon::SketchProjectToSurface),
        K::IntersectionCurve => IconSource::Hand(HandIcon::SketchIntersectionCurve),
        K::SpunProfile => IconSource::Hand(HandIcon::SketchSpunProfile),
        K::Isoparametric => IconSource::Hand(HandIcon::SketchIsoparametric),
        K::SplineControl => IconSource::Hand(HandIcon::SketchSplineControl),
        K::Conic => IconSource::Hand(HandIcon::SketchConic),
        _ => sketch_tool_icon(kind.tool()),
    }
}

/// Symbol einer Abhängigkeit (`sketch_panel::ACTIONS`).
pub fn sketch_action_icon(action: crate::sketch_state::ConstraintAction) -> IconSource {
    use crate::sketch_state::ConstraintAction as A;
    use planora_drawing::dimension::DimKind;
    match action {
        A::Coincident => IconSource::Font(Icon::Coincident),
        A::Horizontal => IconSource::Font(Icon::Horizontal),
        A::Vertical => IconSource::Font(Icon::Vertical),
        A::Parallel => IconSource::Hand(HandIcon::Parallel),
        A::Perpendicular => IconSource::Hand(HandIcon::Perpendicular),
        A::Tangent => IconSource::Hand(HandIcon::Tangent),
        A::Equal => IconSource::Font(Icon::Equal),
        A::Fixed => IconSource::Font(Icon::Fixed),
        A::Midpoint => IconSource::Hand(HandIcon::Midpoint),
        A::Symmetric => IconSource::Font(Icon::Symmetric),
        A::PointOnCurve => IconSource::Hand(HandIcon::PointOnCurve),
        A::Distance => IconSource::Font(Icon::Distance),
        A::DistancePointLine => IconSource::Hand(HandIcon::DistancePointLine),
        A::Radius => IconSource::Dimension(DimKind::Radius),
        A::Diameter => IconSource::Dimension(DimKind::Diameter),
        A::Angle => IconSource::Font(Icon::Angle),
        A::Concentric => IconSource::Hand(HandIcon::Concentric),
        A::Collinear => IconSource::Hand(HandIcon::Collinear),
        A::Smooth => IconSource::Hand(HandIcon::Smooth),
    }
}

/// Haken „OK“ im Markierungsmenü (TP 8 E3), eigene Grafik im Strichstil der Handsymbole.
pub fn paint_check(painter: &Painter, rect: Rect, color: Color32) {
    let s = rect.width().min(rect.height());
    let o = rect.center() - egui::vec2(s / 2.0, s / 2.0);
    let p = |x: f32, y: f32| o + egui::vec2(x * s, y * s);
    painter.add(egui::Shape::line(
        vec![p(0.15, 0.55), p(0.4, 0.8), p(0.85, 0.25)],
        egui::Stroke::new((s / 8.0).max(1.5), color),
    ));
}

/// Zeichnet ein Symbol beliebiger Herkunft in `rect` (Symbolschrift: Glyph mittig).
pub fn paint_source(painter: &Painter, rect: Rect, source: IconSource, color: Color32) {
    match source {
        IconSource::Font(icon) => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                glyph(icon),
                egui::FontId::new(rect.height().min(rect.width()), fonts::icons()),
                color,
            );
        }
        IconSource::Hand(h) => paint_hand_icon(painter, rect, h, color),
        IconSource::Feature(f) => paint_feature_icon(painter, rect, f, color),
        IconSource::Body(k) => paint_body_icon(painter, rect, k, color),
        IconSource::Dimension(k) => paint_dimension_icon(k)(painter, rect, color),
        IconSource::Plane(cmd) => paint_plane_icon(painter, rect, Some(cmd), color),
        IconSource::Axis => paint_axis_icon(painter, rect, color),
        IconSource::PointMethod(cmd) => paint_point_method_icon(painter, rect, cmd, color),
        IconSource::Ucs => paint_ucs_icon(painter, rect, UcsLook::Command, color),
        IconSource::Extrude(e) => paint_extrude_icon(painter, rect, e, color),
        IconSource::Hole(h) => paint_hole_icon(painter, rect, h, color),
    }
}

/// Symbol als Baustein eines Knopfs oder einer Auswahlliste (16 px): Schriftsymbole als Text,
/// gezeichnete in der Strichfarbe der Symbole (Theme).
pub fn source_atom<'a>(source: IconSource) -> egui::Atom<'a> {
    if let IconSource::Font(icon) = source {
        return atom(icon).into();
    }
    egui::Atom::paint(
        vec2(LABEL_ICON_SIZE, LABEL_ICON_SIZE),
        move |ui: &egui::Ui, args: egui::AtomPaintArgs| {
            paint_source(
                ui.painter(),
                args.rect,
                source,
                stroke_color(ui.visuals().dark_mode, false),
            );
        },
    )
}

// ---------------------------------------------------------------------------------------------
// Symbole der Auswahllisten von „Extrudieren“ (eigene Zeichnung, Handtest D4)
// ---------------------------------------------------------------------------------------------

/// Symbole der Auswahllisten Richtung, Start, Grenztyp und Wandposition des Fensters
/// „Extrudieren“. Schlicht gezeichnet: eine waagerechte Linie ist die Profilebene, der Pfeil die
/// Extrusionsrichtung. (Die Operationen nutzen die Schriftsymbole von „Kombinieren“.)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExtrudeIcon {
    /// Richtung: Eine Seite (ein Pfeil nach oben).
    OneSide,
    /// Richtung: Zwei Seiten (langer Pfeil nach oben, kurzer nach unten).
    TwoSides,
    /// Richtung: Symmetrisch (gleich lange Pfeile nach oben und unten).
    Symmetric,
    /// Start: Profilebene (Pfeil beginnt auf der Linie).
    StartProfile,
    /// Start: Versatz (Pfeil beginnt über der Linie, gestrichelter Abstand).
    StartOffset,
    /// Start: Objekt (Pfeil beginnt auf einem Körper).
    StartObject,
    /// Grenztyp: Abstand (Pfeil mit Maßstrich).
    ExtentDistance,
    /// Grenztyp: Auf Objekt (Pfeil endet an einer Zielebene).
    ExtentToObject,
    /// Grenztyp: Alle (Pfeil durch zwei Körper).
    ExtentAll,
    /// Wandposition: Seite 1 (Wand auf einer Seite der Kurve).
    WallSide1,
    /// Wandposition: Seite 2.
    WallSide2,
    /// Wandposition: Mittig.
    WallCenter,
}

impl ExtrudeIcon {
    /// Alle Symbole (für Tests).
    pub const ALL: [ExtrudeIcon; 12] = [
        ExtrudeIcon::OneSide,
        ExtrudeIcon::TwoSides,
        ExtrudeIcon::Symmetric,
        ExtrudeIcon::StartProfile,
        ExtrudeIcon::StartOffset,
        ExtrudeIcon::StartObject,
        ExtrudeIcon::ExtentDistance,
        ExtrudeIcon::ExtentToObject,
        ExtrudeIcon::ExtentAll,
        ExtrudeIcon::WallSide1,
        ExtrudeIcon::WallSide2,
        ExtrudeIcon::WallCenter,
    ];
}

/// Zeichnet ein [`ExtrudeIcon`] in `rect` (Strichbreite [`STROKE_WIDTH`], runde Enden).
pub fn paint_extrude_icon(painter: &Painter, rect: Rect, icon: ExtrudeIcon, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    let p = |x: f32, y: f32| c + vec2(x * r, y * r);
    // Pfeil von `a` nach `b` mit Spitze bei `b`.
    let arrow = |a: Pos2, b: Pos2| {
        seg(painter, [a, b], stroke);
        let d = (b - a).normalized() * (r * 0.45);
        let n = vec2(-d.y, d.x) * 0.8;
        seg(painter, [b, b - d + n], stroke);
        seg(painter, [b, b - d - n], stroke);
    };
    let line = |a: Pos2, b: Pos2| seg(painter, [a, b], stroke);
    let dashed = |a: Pos2, b: Pos2| {
        for k in 0..3 {
            let t0 = k as f32 / 3.0;
            let t1 = t0 + 1.0 / 6.0;
            painter.line_segment([a + (b - a) * t0, a + (b - a) * t1], stroke);
        }
    };
    let rect_at = |min: Pos2, max: Pos2| {
        painter.rect_stroke(
            Rect::from_min_max(min, max),
            0.0,
            stroke,
            egui::StrokeKind::Middle,
        );
    };
    match icon {
        ExtrudeIcon::OneSide => {
            line(p(-1.0, 0.8), p(1.0, 0.8));
            arrow(p(0.0, 0.8), p(0.0, -1.0));
        }
        ExtrudeIcon::TwoSides => {
            line(p(-1.0, 0.3), p(1.0, 0.3));
            arrow(p(0.0, 0.3), p(0.0, -1.0));
            arrow(p(0.0, 0.3), p(0.0, 1.0));
        }
        ExtrudeIcon::Symmetric => {
            line(p(-1.0, 0.0), p(1.0, 0.0));
            arrow(p(0.0, 0.0), p(0.0, -1.0));
            arrow(p(0.0, 0.0), p(0.0, 1.0));
        }
        ExtrudeIcon::StartProfile => {
            line(p(-1.0, 0.8), p(1.0, 0.8));
            arrow(p(0.0, 0.8), p(0.0, -1.0));
            // Der Startpunkt liegt auf der Profilebene.
            painter.circle_filled(p(0.0, 0.8), STROKE_WIDTH * 1.6, color);
        }
        ExtrudeIcon::StartOffset => {
            line(p(-1.0, 0.9), p(1.0, 0.9));
            dashed(p(-0.6, 0.9), p(-0.6, 0.2));
            line(p(-1.0, 0.2), p(1.0, 0.2));
            arrow(p(0.4, 0.2), p(0.4, -1.0));
        }
        ExtrudeIcon::StartObject => {
            rect_at(p(-1.0, 0.4), p(1.0, 1.0));
            arrow(p(0.0, 0.4), p(0.0, -1.0));
        }
        ExtrudeIcon::ExtentDistance => {
            line(p(-1.0, 0.9), p(0.4, 0.9));
            arrow(p(-0.3, 0.9), p(-0.3, -0.9));
            // Maßlinie mit Enden rechts daneben.
            line(p(0.8, 0.9), p(0.8, -0.9));
            line(p(0.55, -0.9), p(1.05, -0.9));
            line(p(0.55, 0.9), p(1.05, 0.9));
        }
        ExtrudeIcon::ExtentToObject => {
            line(p(-1.0, 0.9), p(1.0, 0.9));
            line(p(-1.0, -0.9), p(1.0, -0.9));
            arrow(p(0.0, 0.9), p(0.0, -0.75));
        }
        ExtrudeIcon::ExtentAll => {
            rect_at(p(-0.9, -0.55), p(0.9, -0.15));
            rect_at(p(-0.9, 0.15), p(0.9, 0.55));
            arrow(p(0.0, 1.0), p(0.0, -1.0));
        }
        ExtrudeIcon::WallSide1 | ExtrudeIcon::WallSide2 | ExtrudeIcon::WallCenter => {
            // Die Kurve senkrecht in der Mitte, die Wand als Rechteck daneben bzw. mittig.
            let (x0, x1) = match icon {
                ExtrudeIcon::WallSide1 => (-0.9, 0.0),
                ExtrudeIcon::WallSide2 => (0.0, 0.9),
                _ => (-0.45, 0.45),
            };
            rect_at(p(x0, -0.9), p(x1, 0.9));
            dashed(p(0.0, -1.1), p(0.0, 1.1));
        }
    }
}

/// Symbole der Auswahllisten des Fensters „Bohrung“ (TP 11), eigene Zeichnungen: die Bohrung im
/// Schnitt unter der Körperoberfläche, das Gewinde von oben (Kreis mit Dreiviertelbogen wie in
/// der technischen Zeichnung).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HoleIcon {
    /// Platzierung: ein Punkt auf einer Fläche.
    AtPoint,
    /// Platzierung: mehrere Punkte.
    FromSketch,
    Simple,
    Counterbore,
    Countersink,
    /// Gewindetyp „Einfach“: der Kreis der Bohrung.
    Plain,
    /// Durchgang: Bohrung mit Luft um den Schaft.
    Clearance,
    Tapped,
    Tapered,
    TipFlat,
    TipAngle,
}

impl HoleIcon {
    /// Alle Symbole (für Tests).
    pub const ALL: [HoleIcon; 11] = [
        HoleIcon::AtPoint,
        HoleIcon::FromSketch,
        HoleIcon::Simple,
        HoleIcon::Counterbore,
        HoleIcon::Countersink,
        HoleIcon::Plain,
        HoleIcon::Clearance,
        HoleIcon::Tapped,
        HoleIcon::Tapered,
        HoleIcon::TipFlat,
        HoleIcon::TipAngle,
    ];
}

/// Zeichnet ein [`HoleIcon`] in `rect`.
pub fn paint_hole_icon(painter: &Painter, rect: Rect, icon: HoleIcon, color: Color32) {
    let stroke = Stroke::new(STROKE_WIDTH, color);
    let c = rect.center();
    let r = rect.width().min(rect.height()) * 0.42;
    let p = |(x, y): (f32, f32)| c + vec2(x * r, y * r);
    let path = |pts: &[(f32, f32)]| {
        painter.add(egui::Shape::line(
            pts.iter().copied().map(p).collect(),
            stroke,
        ));
    };
    let dot = |at: (f32, f32)| {
        painter.circle_filled(p(at), STROKE_WIDTH * 1.3, color);
    };
    // Schnitt: links die Kontur, rechts gespiegelt, von der Oberfläche bis zur Achse.
    let section = |half: &[(f32, f32)]| {
        let right = half.iter().rev().map(|&(x, y)| (-x, y));
        path(&half.iter().copied().chain(right).collect::<Vec<_>>());
    };
    let plane = [
        (-1.0, 0.7),
        (-0.5, -0.6),
        (1.0, -0.6),
        (0.5, 0.7),
        (-1.0, 0.7),
    ];
    match icon {
        HoleIcon::AtPoint => {
            path(&plane);
            dot((0.0, 0.05));
        }
        HoleIcon::FromSketch => {
            path(&plane);
            dot((-0.4, 0.3));
            dot((0.0, -0.25));
            dot((0.35, 0.3));
        }
        HoleIcon::Simple => section(&[(-1.0, -0.8), (-0.4, -0.8), (-0.4, 0.5), (0.0, 0.85)]),
        HoleIcon::Counterbore => section(&[
            (-1.0, -0.8),
            (-0.7, -0.8),
            (-0.7, -0.2),
            (-0.3, -0.2),
            (-0.3, 0.6),
            (0.0, 0.85),
        ]),
        HoleIcon::Countersink => section(&[
            (-1.0, -0.8),
            (-0.8, -0.8),
            (-0.3, -0.2),
            (-0.3, 0.6),
            (0.0, 0.85),
        ]),
        HoleIcon::Plain => {
            painter.circle_stroke(c, 0.7 * r, stroke);
        }
        HoleIcon::Clearance => {
            painter.circle_stroke(c, 0.9 * r, stroke);
            painter.circle_stroke(c, 0.5 * r, stroke);
        }
        HoleIcon::Tapped => {
            painter.circle_stroke(c, 0.55 * r, stroke);
            let arc: Vec<(f32, f32)> = (0..=18)
                .map(|i| {
                    let a = (i as f32 * 15.0).to_radians();
                    (0.95 * a.cos(), 0.95 * a.sin())
                })
                .collect();
            path(&arc);
        }
        HoleIcon::Tapered => {
            section(&[(-1.0, -0.8), (-0.7, -0.8), (-0.35, 0.8), (0.0, 0.8)]);
            path(&[(-0.62, -0.4), (0.62, -0.4)]);
            path(&[(-0.52, 0.05), (0.52, 0.05)]);
        }
        HoleIcon::TipFlat => section(&[(-0.5, -0.9), (-0.5, 0.6), (0.0, 0.6)]),
        HoleIcon::TipAngle => section(&[(-0.5, -0.9), (-0.5, 0.3), (0.0, 0.8)]),
    }
}

/// Knopf mit Symbol (16 px) + 8 px Abstand + Text, für Symbole jeder Herkunft (Menüpunkte,
/// Leistenschalter). `selected` zeichnet den Knopf als aktiv (`bg_active`, `text_primary`).
pub fn source_button(
    ui: &mut egui::Ui,
    source: IconSource,
    text: &str,
    dark: bool,
    selected: bool,
) -> egui::Response {
    source_button_impl(ui, source, text, true, dark, selected)
}

/// Knopf nur mit Symbol (16 px); `label` benennt ihn für Bildschirmleser und gehört als
/// Hinweistext an die Antwort (`on_hover_text`).
pub fn source_icon_button(
    ui: &mut egui::Ui,
    source: IconSource,
    label: &str,
    dark: bool,
) -> egui::Response {
    source_button_impl(ui, source, label, false, dark, false)
}

/// Wie [`source_icon_button`] als Schalter einer Reihe; `selected` zeichnet ihn als aktiv.
pub fn source_toggle(
    ui: &mut egui::Ui,
    source: IconSource,
    label: &str,
    dark: bool,
    selected: bool,
) -> egui::Response {
    source_button_impl(ui, source, label, false, dark, selected)
}

fn source_button_impl(
    ui: &mut egui::Ui,
    source: IconSource,
    text: &str,
    show_text: bool,
    dark: bool,
    selected: bool,
) -> egui::Response {
    let pad = ui.spacing().button_padding;
    let galley = egui::WidgetText::from(egui::RichText::new(if show_text { text } else { "" }))
        .into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Button,
        );
    let gap = if show_text { LABEL_GAP } else { 0.0 };
    let size = vec2(
        pad.x * 2.0 + LABEL_ICON_SIZE + gap + galley.size().x,
        (LABEL_ICON_SIZE.max(galley.size().y) + pad.y * 2.0).max(ui.spacing().interact_size.y),
    );
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    // Selbst gezeichnet: Art, Beschriftung und Zustand für Bildschirmleser selbst melden.
    let enabled = ui.is_enabled();
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, selected, text));
    if ui.is_rect_visible(rect) {
        let p = theme::palette(dark);
        let visuals = ui.style().interact_selectable(&response, selected);
        // Gesperrte Knöpfe bekommen beim Überfahren keine Fläche (nur den Hinweis).
        let hovered = response.hovered() && ui.is_enabled();
        let active = selected || hovered;
        if active {
            ui.painter()
                .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        let color = if active {
            p.text_primary
        } else {
            p.text_secondary
        };
        let icon_rect = Rect::from_center_size(
            pos2(rect.left() + pad.x + LABEL_ICON_SIZE / 2.0, rect.center().y),
            vec2(LABEL_ICON_SIZE, LABEL_ICON_SIZE),
        );
        paint_source(ui.painter(), icon_rect, source, color);
        let text_pos = pos2(
            rect.left() + pad.x + LABEL_ICON_SIZE + LABEL_GAP,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(text_pos, galley, color);
    }
    // Ohne Rand: der Tastaturfokus zeigt sich als Ring.
    theme::focus_ring(ui, &response);
    response
}
