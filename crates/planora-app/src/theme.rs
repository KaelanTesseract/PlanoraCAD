//! Graphit-Theme: Farben, Schrift, Abstände, Rundungen und Rahmen für Hell und Dunkel an einer
//! Stelle. Dunkel nach dem Designsystem Graphit (`graphit-tokens.json`), Hell als eigener Entwurf
//! mit denselben Regeln (grau zuerst, Farbe nur mit Bedeutung, Rand statt Schatten).

use egui::{
    Color32, CornerRadius, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Visuals, vec2,
};

use crate::fonts;
pub(crate) use planora_style::{DARK, LIGHT, rgb};
pub use planora_style::{Palette, palette};

/// Farbe eines Körpers (Verlaufsleiste, Feature-Baum) in beiden Themen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyColor {
    pub dark: Color32,
    pub light: Color32,
}

impl BodyColor {
    /// Die Farbe im gewünschten Thema.
    pub fn get(self, dark: bool) -> Color32 {
        if dark { self.dark } else { self.light }
    }
}

/// Feste Reihe der Körperfarben, der Reihe nach vergeben. Töne wie die Text- und Chipfarben der
/// Palette (Blau wie `marker`, Grün wie `ok`, Bernstein wie `chip_bridge`); jede erreicht auf
/// `bg_panel` mindestens 3 : 1 (Symbole, keine Fließtexte).
pub const BODY_COLORS: [BodyColor; 8] = [
    // Blau
    BodyColor {
        dark: rgb(0x5a96e6),
        light: rgb(0x1a5cc4),
    },
    // Grün
    BodyColor {
        dark: rgb(0x6ecd62),
        light: rgb(0x2d7a22),
    },
    // Bernstein
    BodyColor {
        dark: rgb(0xe2ab63),
        light: rgb(0x8a5a13),
    },
    // Violett
    BodyColor {
        dark: rgb(0xa98be8),
        light: rgb(0x6a3fc0),
    },
    // Türkis
    BodyColor {
        dark: rgb(0x4fc1c4),
        light: rgb(0x0f7478),
    },
    // Magenta
    BodyColor {
        dark: rgb(0xe57ab0),
        light: rgb(0xb0306e),
    },
    // Orange
    BodyColor {
        dark: rgb(0xe8865a),
        light: rgb(0xb04a18),
    },
    // Oliv
    BodyColor {
        dark: rgb(0xb8c25a),
        light: rgb(0x66701a),
    },
];

/// Farbe der Schritte ohne Körper in der Zeitleiste (Skizzen, Ebenen, Leinwände): Graphit-Grau
/// wie `text_secondary` der Palette, auf `bg_panel` in beiden Themen mindestens 3 : 1.
pub const STEP_NEUTRAL: BodyColor = BodyColor {
    dark: rgb(0x939393),
    light: rgb(0x5f5f66),
};

/// Abstand 4.
pub const SPACE_1: f32 = 4.0;
/// Abstand 8.
pub const SPACE_2: f32 = 8.0;
/// Abstand 12 (Innenabstand der Felder).
pub const SPACE_3: f32 = 12.0;
/// Abstand 16.
pub const SPACE_4: f32 = 16.0;
/// Abstand 24 (Einzug schwebender Felder vom Fensterrand).
pub const SPACE_6: f32 = 24.0;

/// Rundung 4 (Chips, Tastenkürzel).
pub const RADIUS_XS: u8 = 4;
/// Rundung 6 (Zahlenfelder, Symbolknöpfe).
pub const RADIUS_SM: u8 = 6;
/// Rundung 10 (Abschnittsköpfe, Suchfeld).
pub const RADIUS_MD: u8 = 10;
/// Rundung 14 (schwebende Felder, Menüs).
pub const RADIUS_LG: u8 = 14;

/// Breite der Seitenfelder.
pub const PANEL_WIDTH: f32 = 250.0;
/// Zeilenhöhe.
pub const ROW_H: f32 = 24.0;
/// Höhe eines Zahlenfelds.
pub const FIELD_H: f32 = 26.0;
/// Größe eines Steuerelements (Symbolknopf).
pub const CONTROL: f32 = 32.0;
/// Höhe eines Abschnittskopfs.
pub const HEADER_H: f32 = 40.0;
/// Höhe eines Unterabschnittskopfs (Abschnitt innerhalb eines Bereichs).
pub const SUB_HEADER_H: f32 = 28.0;
/// Höhe der oberen Leiste.
pub const TOOLBAR_H: f32 = 48.0;
/// Höhe des unteren Werkzeugfelds.
pub const DOCK_H: f32 = 56.0;

/// Neutraler Grund hinter Symbolen von Zusatzmodulen, die sich vom Fenster kaum abheben.
pub const SYMBOL_GROUND_LIGHT: Color32 = Color32::from_gray(225);
pub const SYMBOL_GROUND_DARK: Color32 = Color32::from_gray(45);

/// Die mittlere Farbe der deckenden Teile eines Bildes (nach Deckkraft gewichtet).
pub fn mean_color(image: &egui::ColorImage) -> Color32 {
    let (mut sum, mut alpha) = ([0u64; 3], 0u64);
    for p in &image.pixels {
        // Die Farben sind schon mit der Deckkraft malgenommen.
        for (s, c) in sum.iter_mut().zip([p.r(), p.g(), p.b()]) {
            *s += u64::from(c);
        }
        alpha += u64::from(p.a());
    }
    let [r, g, b] = sum.map(|s| (s * 255 / alpha.max(1)).min(255) as u8);
    Color32::from_rgb(r, g, b)
}

/// Rand eines Pfeils der Farbe `color`: Schwarz oder Weiß, was sich stärker abhebt. So bleibt er auch auf
/// einer gewählten Fläche in fast derselben Farbe zu sehen.
pub(crate) fn rim_color(color: Color32) -> Color32 {
    let against = |c: Color32| contrast_ratio(c, color);
    if against(Color32::BLACK) >= against(Color32::WHITE) {
        Color32::BLACK
    } else {
        Color32::WHITE
    }
}

/// WCAG-Kontrast zweier deckender Farben, von 1,0 (gleich) bis 21,0 (Schwarz auf Weiß).
pub fn contrast_ratio(a: Color32, b: Color32) -> f32 {
    fn channel(c: u8) -> f32 {
        let c = f32::from(c) / 255.0;
        if c <= 0.04045 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    fn luminance(c: Color32) -> f32 {
        0.2126 * channel(c.r()) + 0.7152 * channel(c.g()) + 0.0722 * channel(c.b())
    }
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Deckkraft gesperrter Elemente (`Visuals::disabled_alpha`).
pub const DISABLED_ALPHA: f32 = 0.75;

/// Deckkraft abgeblendeter Schritte der Verlaufsleiste (hinter dem Marker).
pub const HISTORY_DIM_ALPHA: f32 = 0.35;

/// Dauer der Übergänge (Aufklappen, Hover-Wechsel), 120 ms.
pub const ANIMATION_TIME: f32 = 0.12;

fn visuals(dark: bool) -> Visuals {
    let p = palette(dark);
    let mut v = if dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    v.override_text_color = None;
    v.panel_fill = p.bg_viewport;
    v.window_fill = p.bg_panel;
    v.window_stroke = Stroke::new(1.0, p.border_subtle);
    v.window_corner_radius = CornerRadius::same(RADIUS_LG);
    v.menu_corner_radius = CornerRadius::same(RADIUS_LG);
    // Rand statt Schatten.
    v.window_shadow = Shadow::NONE;
    v.popup_shadow = Shadow::NONE;
    v.extreme_bg_color = p.bg_inset;
    v.faint_bg_color = p.bg_section;
    v.code_bg_color = p.bg_field;
    v.error_fg_color = p.error;
    v.warn_fg_color = p.warning;
    // Verweise in normaler Textfarbe (die Akzentfarbe hätte als Text zu wenig Kontrast).
    v.hyperlink_color = p.text_primary;
    // Schwache Texte (Hinweise) in text_tertiary statt halb durchsichtig (das unterschritte den
    // Kontrast auf den Flächen).
    v.weak_text_color = Some(p.text_tertiary);
    // Neutrale Auswahl, kein Blau.
    v.selection.bg_fill = p.bg_active;
    v.selection.stroke = Stroke::new(1.0, p.text_primary);
    v.text_cursor.stroke.color = p.accent;
    // Gesperrte Elemente blasser, aber lesbar: Nebentext erreicht so in beiden Themen 3 : 1 auf
    // Fenster, Feld, Abschnitt und Eingabe (egui-Vorgabe 0,5 ergäbe nur etwa 2 : 1).
    v.disabled_alpha = DISABLED_ALPHA;

    let w = &mut v.widgets;
    w.noninteractive.bg_fill = p.bg_panel;
    w.noninteractive.weak_bg_fill = p.bg_panel;
    w.noninteractive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    w.noninteractive.fg_stroke = Stroke::new(1.0, p.text_secondary);
    // Ruhe: Knöpfe ohne Fläche (`weak_bg_fill`), aber mit 1-px-Rand, damit Knöpfe, Zahlenfelder,
    // Auswahllisten und Textfelder sichtbar bleiben (Symbolknöpfe der Leisten schalten den
    // Rahmen selbst ab). Kästchen, Optionsfelder und Schieberspur (`bg_fill`) behalten die
    // Spur-Fläche bg_field. Hover: Rand border_subtle → text_tertiary (Graphit-Zustandstabelle).
    w.inactive.weak_bg_fill = Color32::TRANSPARENT;
    w.inactive.bg_fill = p.bg_field;
    w.inactive.bg_stroke = Stroke::new(1.0, p.border_subtle);
    w.inactive.fg_stroke = Stroke::new(1.5, p.text_secondary);
    w.hovered.weak_bg_fill = p.bg_field;
    w.hovered.bg_fill = p.bg_field;
    w.hovered.bg_stroke = Stroke::new(1.0, p.text_tertiary);
    w.hovered.fg_stroke = Stroke::new(1.5, p.text_primary);
    w.active.weak_bg_fill = p.bg_active;
    w.active.bg_fill = p.bg_active;
    w.active.bg_stroke = Stroke::NONE;
    w.active.fg_stroke = Stroke::new(1.5, p.text_primary);
    w.open = w.active;
    for s in [
        &mut w.noninteractive,
        &mut w.inactive,
        &mut w.hovered,
        &mut w.active,
        &mut w.open,
    ] {
        s.corner_radius = CornerRadius::same(RADIUS_SM);
        s.expansion = 0.0;
    }
    v
}

/// Schrift `heading` (13 px halbfett): Abschnittsköpfe, Fenstertitel.
pub fn heading_font() -> FontId {
    FontId::new(13.0, fonts::semibold())
}

/// Schrift `label` (13 px mittel): Zeilen im Browser und in den Bereichen.
pub fn label_font() -> FontId {
    FontId::new(13.0, fonts::medium())
}

/// Farbe aus RGBA-Bytes (nicht vormultipliziert), etwa die Farbe eines Plug-in-Körpers. Feste
/// Farben gehören in dieses Modul ([`crate`]-Test `no_hard_coded_colors`).
pub fn color_from_rgba(r: u8, g: u8, b: u8, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Angedeutetes Glanzlicht auf einem Farbfeld (Erscheinungsbild, Material): Weiß mit der
/// Deckkraft `alpha`.
pub fn shine(alpha: u8) -> Color32 {
    Color32::from_white_alpha(alpha)
}

/// Schrift `value` (11 px mittel): Werte, Statuswörter, Zusätze.
pub fn value_font() -> FontId {
    FontId::new(11.0, fonts::medium())
}

/// Schrift `kbd` (10 px halbfett): Tastenkürzel.
pub fn kbd_font() -> FontId {
    FontId::new(10.0, fonts::semibold())
}

fn text_styles() -> std::collections::BTreeMap<TextStyle, FontId> {
    let named = |n: &str| TextStyle::Name(n.into());
    [
        (TextStyle::Heading, heading_font()),
        (TextStyle::Body, FontId::new(12.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(12.0, fonts::medium())),
        (TextStyle::Small, FontId::new(10.0, fonts::semibold())),
        (
            TextStyle::Monospace,
            FontId::new(11.0, FontFamily::Monospace),
        ),
        (named("label"), label_font()),
        (named("value"), value_font()),
        (named("kbd"), kbd_font()),
        (named("axis"), FontId::new(15.0, fonts::medium())),
    ]
    .into()
}

/// Setzt Farben (Hell und Dunkel), Textstile, Rundungen und Abstände und wählt das Thema.
pub fn apply(ctx: &egui::Context, dark: bool) {
    ctx.set_visuals_of(egui::Theme::Dark, visuals(true));
    ctx.set_visuals_of(egui::Theme::Light, visuals(false));
    ctx.set_theme(if dark {
        egui::ThemePreference::Dark
    } else {
        egui::ThemePreference::Light
    });
    ctx.all_styles_mut(|style| {
        style.text_styles = text_styles();
        style.animation_time = ANIMATION_TIME;
        let s = &mut style.spacing;
        s.item_spacing = vec2(SPACE_2, SPACE_1);
        s.button_padding = vec2(SPACE_2, SPACE_1);
        s.interact_size = vec2(CONTROL, ROW_H);
        s.window_margin = Margin::same(SPACE_3 as i8);
        s.menu_margin = Margin::same(SPACE_4 as i8);
        s.scroll = scroll_style();
        // Auswahllisten zeigen alle Einträge, solange der Platz reicht (ab Werk 200 Punkte).
        s.combo_height = f32::INFINITY;
    });
}

/// Rollbalken: schwebend über dem Inhalt (belegen keinen Platz), in Ruhe unsichtbar. Über der
/// Fläche erscheint ein schmaler, halb deckender Griff ohne Spur, über dem Griff wird er etwas
/// breiter. Die Farben setzt [`scroll_area`] aus der Palette ([`scroll_handle_colors`]).
pub fn scroll_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        floating: true,
        bar_width: 8.0,
        floating_width: 6.0,
        floating_allocated_width: 0.0,
        handle_min_length: 24.0,
        bar_inner_margin: SPACE_1,
        bar_outer_margin: 2.0,
        foreground_color: true,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.0,
        interact_background_opacity: 0.0,
        dormant_handle_opacity: 0.0,
        active_handle_opacity: 0.6,
        interact_handle_opacity: 1.0,
        ..egui::style::ScrollStyle::floating()
    }
}

/// Farben des Rollbalken-Griffs `(in Ruhe über der Fläche, beim Überfahren oder Ziehen)`.
pub fn scroll_handle_colors(dark: bool) -> (Color32, Color32) {
    let p = palette(dark);
    (p.text_tertiary, p.text_secondary)
}

/// Zeigt `area` mit Griff in den Farben aus [`scroll_handle_colors`] (egui nimmt die Schriftfarbe
/// der Knöpfe, beim Überfahren wäre das text_primary, also ein weißer Balken im dunklen Thema).
/// Der Inhalt behält den Stil des Aufrufers.
pub fn scroll_area<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    add_contents: impl FnOnce(&mut egui::Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let saved = ui.style().clone();
    let (rest, hover) = scroll_handle_colors(ui.visuals().dark_mode);
    let w = &mut ui.style_mut().visuals.widgets;
    w.inactive.fg_stroke.color = rest;
    w.hovered.fg_stroke.color = hover;
    w.active.fg_stroke.color = hover;
    let content_style = saved.clone();
    let out = area.show(ui, |ui| {
        ui.set_style(content_style);
        add_contents(ui)
    });
    ui.set_style(saved);
    out
}

/// Wie [`scroll_area`], der Inhalt bekommt aber den sichtbaren Ausschnitt (Punkte ab dem
/// Inhaltsanfang) und zeichnet nur, was er braucht (`ScrollArea::show_viewport`).
pub fn scroll_area_viewport<R>(
    ui: &mut egui::Ui,
    area: egui::ScrollArea,
    add_contents: impl FnOnce(&mut egui::Ui, egui::Rect) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let saved = ui.style().clone();
    let (rest, hover) = scroll_handle_colors(ui.visuals().dark_mode);
    let w = &mut ui.style_mut().visuals.widgets;
    w.inactive.fg_stroke.color = rest;
    w.hovered.fg_stroke.color = hover;
    w.active.fg_stroke.color = hover;
    let content_style = saved.clone();
    let out = area.show_viewport(ui, |ui, viewport| {
        ui.set_style(content_style);
        add_contents(ui, viewport)
    });
    ui.set_style(saved);
    out
}

/// Rahmen schwebender Felder, Leisten und Menüs: bg_panel, 1 px Rand, Rundung 14, kein Schatten.
pub fn panel_frame(dark: bool) -> egui::Frame {
    let p = palette(dark);
    egui::Frame::new()
        .fill(p.bg_panel)
        .stroke(Stroke::new(1.0, p.border_subtle))
        .corner_radius(CornerRadius::same(RADIUS_LG))
        .inner_margin(Margin::same(SPACE_3 as i8))
}

/// Wie [`panel_frame`], die Fläche aber zu `percent` Prozent durchsichtig (auf 0 bis 80
/// begrenzt): Deckkraft = 255 · (100 − p) / 100, gerundet. Rand, Rundung und Innenabstand bleiben;
/// bei 0 % ist es genau [`panel_frame`].
pub fn panel_frame_translucent(dark: bool, percent: u8) -> egui::Frame {
    panel_frame(dark).fill(with_alpha(palette(dark).bg_panel, panel_alpha(percent)))
}

/// Deckkraft (0 bis 255) der Panel-Fläche bei `percent` Prozent Durchsichtigkeit.
fn panel_alpha(percent: u8) -> u8 {
    let p = planora_project::config::clamp_panel_transparency(percent);
    (255.0 * f32::from(100 - p) / 100.0).round() as u8
}

/// Schriftfarben im durchsichtigen Feature-Baum. Kräftiger als die Palette, damit die Zeilen auch
/// mit wenig Fläche dahinter über jedem 3D-Hintergrund 4,5 : 1 erreichen und der Regler im
/// Zeilenbereich sichtbar wirkt (das Grau der Palette, #939393 bzw. #5f5f66, bräuchte über
/// weißem bzw. schwarzem Grund rund 90 % Deckung).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TreeInk {
    /// Ordner, Dokument, gewählte und überfahrene Zeilen (`text_primary`).
    pub active: Color32,
    /// Zeilen in Ruhe (statt `text_secondary`).
    pub rest: Color32,
    /// Schwacher Text: Statuswörter wie „unterdrückt“, ausgeblendete Körper, Leer-Hinweise
    /// (statt `text_tertiary`).
    pub weak: Color32,
    /// Fehler und verlorene Bezüge (statt `error`).
    pub error: Color32,
}

/// Dunkel: Ruhe fast weiß, schwach etwas grauer, Fehler ein helles Rot; in der Palette gibt es
/// zwischen `text_primary` (#ffffff) und `text_secondary` (#939393) keinen passenden Wert.
const DARK_TREE_INK: TreeInk = TreeInk {
    active: DARK.text_primary,
    rest: rgb(0xf0f0f0),
    weak: rgb(0xe2e2e2),
    error: rgb(0xffd6d6),
};

/// Hell: Ruhe fast schwarz, schwach etwas heller, Fehler ein dunkles Rot; zwischen
/// `text_primary` (#151515) und `text_secondary` (#5f5f66) fehlt ein passender Palettenwert.
const LIGHT_TREE_INK: TreeInk = TreeInk {
    active: LIGHT.text_primary,
    rest: rgb(0x2a2a2e),
    weak: rgb(0x38383e),
    error: rgb(0x7a1414),
};

/// Schriftfarben des durchsichtigen Feature-Baums ([`TreeInk`]).
pub fn tree_ink(dark: bool) -> TreeInk {
    if dark { DARK_TREE_INK } else { LIGHT_TREE_INK }
}

/// Kleinste Gesamtdeckung (0 bis 1) von `bg_panel` hinter den Zeilen, bei der jede Farbe aus
/// [`tree_ink`] über weißem und über schwarzem 3D-Bereich mindestens 4,5 : 1 erreicht. Aus den
/// Farben berechnet (Mischung im Gamma-Raum wie egui), mit einem Schritt (1/255) Reserve für das
/// Runden beim Zeichnen.
pub fn tree_min_opacity(dark: bool) -> f32 {
    let ink = tree_ink(dark);
    let panel = palette(dark).bg_panel;
    let inks = [ink.active, ink.rest, ink.weak, ink.error];
    let readable = |cov: f32| {
        [Color32::WHITE, Color32::BLACK].into_iter().all(|bg| {
            let surface = mix(bg, panel, cov);
            inks.iter().all(|&c| contrast_ratio(c, surface) >= 4.5)
        })
    };
    let step = (0..=255u16)
        .find(|&i| readable(f32::from(i) / 255.0))
        .unwrap_or(255);
    (f32::from(step + 1) / 255.0).min(1.0)
}

/// Gesamtdeckung hinter den Zeilen bei `percent` Prozent: 1 bei 0 %, [`tree_min_opacity`] bei
/// 80 %, dazwischen gleichmäßig mit der Deckkraft des Panels. So wirkt jeder Reglerschritt auch
/// im Zeilenbereich.
fn row_opacity(dark: bool, percent: u8) -> f32 {
    let panel = f32::from(panel_alpha(percent)) / 255.0;
    let thinnest = f32::from(panel_alpha(planora_project::config::MAX_PANEL_TRANSPARENCY)) / 255.0;
    let min = tree_min_opacity(dark);
    let t = ((panel - thinnest) / (1.0 - thinnest)).clamp(0.0, 1.0);
    (min + (1.0 - min) * t).max(panel)
}

/// Fläche, die hinter die Zeilen eines zu `percent` Prozent durchsichtigen Panels gelegt wird:
/// Farbe `bg_panel`, so deckend, dass Panel und Fläche zusammen [`row_opacity`] erreichen. Bei
/// 0 % durchsichtig ([`Color32::TRANSPARENT`]).
pub fn row_backing(dark: bool, percent: u8) -> Color32 {
    let panel = f32::from(panel_alpha(percent)) / 255.0;
    let total = row_opacity(dark, percent);
    if panel >= total {
        return Color32::TRANSPARENT;
    }
    let alpha = 1.0 - (1.0 - total) / (1.0 - panel);
    with_alpha(palette(dark).bg_panel, (alpha * 255.0).ceil() as u8)
}

/// Abschnittskopf innerhalb eines Felds.
pub fn section_frame(dark: bool) -> egui::Frame {
    egui::Frame::new()
        .fill(palette(dark).bg_section)
        .corner_radius(CornerRadius::same(RADIUS_MD))
        .inner_margin(Margin::symmetric(SPACE_2 as i8, SPACE_1 as i8))
}

/// Vertiefte Fläche (Zahlenfeld, Befehlszeile).
pub fn inset_frame(dark: bool) -> egui::Frame {
    egui::Frame::new()
        .fill(palette(dark).bg_inset)
        .corner_radius(CornerRadius::same(RADIUS_SM))
        .inner_margin(Margin::symmetric(SPACE_2 as i8, SPACE_1 as i8))
}

/// Fläche eines Chips: beim Überfahren ein Stück, beim Drücken stärker zur Schriftfarbe `ink`
/// hin gemischt (beide aus den Chip-Farben der Palette).
pub fn chip_fill(fill: Color32, ink: Color32, hovered: bool, pressed: bool) -> Color32 {
    if pressed {
        fill.lerp_to_gamma(ink, 0.3)
    } else if hovered {
        fill.lerp_to_gamma(ink, 0.15)
    } else {
        fill
    }
}

/// Tastaturfokus: zeichnet 2 px in Akzentfarbe außen um ein Element, das gerade den Fokus hat.
/// Nach dem Element aufrufen, z. B. `theme::focus_ring(ui, &ui.text_edit_singleline(..))`.
pub fn focus_ring(ui: &egui::Ui, response: &egui::Response) {
    if !response.has_focus() {
        return;
    }
    let dark = ui.visuals().dark_mode;
    let radius = ui.visuals().widgets.inactive.corner_radius;
    ui.painter().rect_stroke(
        response.rect.expand(1.0),
        radius,
        Stroke::new(2.0, accent(dark)),
        egui::StrokeKind::Outside,
    );
}

/// Menüeintrag oder randloser Knopf (gesperrt, wenn nicht `enabled`) mit sichtbarem
/// Tastaturfokus: ohne Rand zeigt sich der Fokus nur als [`focus_ring`].
pub fn entry(ui: &mut egui::Ui, enabled: bool, widget: impl egui::Widget) -> egui::Response {
    let response = ui.add_enabled(enabled, widget);
    focus_ring(ui, &response);
    response
}

/// Schwebendes Feld an fester Stelle `pos`: `Order::Middle` (Dialoge aus `Dialog` liegen
/// darüber), nicht verschiebbar, ohne Einblenden. Das Feld nimmt Zeigereingaben an, damit Klicks,
/// Ziehen und Mausrad auf ihm den 3D-Bereich darunter nicht erreichen.
///
/// Ohne egui-Einpassen ins Fenster: Die Lage rechnet die Geometrie (`shell::layout`) schon im
/// Fenster aus. egui passte sonst mit der Größe des vorigen Durchgangs ein; nach dem ersten,
/// verworfenen Größen-Durchgang (Feld noch so breit wie möglich) schob das das schmalere obere
/// Feld im ersten Bild nach links (Sprung im zweiten Bild, bei 1920 × 1080).
pub fn field_area(id: egui::Id, pos: egui::Pos2) -> egui::Area {
    egui::Area::new(id)
        .order(egui::Order::Middle)
        .movable(false)
        .fixed_pos(pos)
        .constrain(false)
        .fade_in(false)
}

/// Abschnittskopf über die ganze Breite: Fläche aus [`section_frame`], Titel als Überschrift in
/// `text_primary`. `height` ist [`HEADER_H`] (Kopf eines Bereichs) oder [`SUB_HEADER_H`].
pub fn section_header(ui: &mut egui::Ui, title: &str, height: f32) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let frame = section_frame(dark);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::hover());
    // Selbst gezeichnet: die Überschrift für Bildschirmleser als Beschriftung melden.
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, enabled, title));
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, frame.corner_radius, frame.fill);
        let galley = ui.painter().layout_no_wrap(
            title.to_owned(),
            heading_font(),
            palette(dark).text_primary,
        );
        let pos = egui::pos2(
            rect.left() + f32::from(frame.inner_margin.left),
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter()
            .with_clip_rect(rect.intersect(ui.clip_rect()))
            .galley(pos, galley, palette(dark).text_primary);
    }
    response
}

/// Stil der Menüeinträge: ohne Rand und Fläche in Ruhe, `bg_field` beim Überfahren (egui-Menüstil),
/// aber mit Graphit-Innenabstand 8/4 statt 2/0.
pub fn menu_style(style: &mut egui::Style) {
    egui::containers::menu::menu_style(style);
    style.spacing.button_padding = vec2(SPACE_2, SPACE_1);
}

/// Stil für Symbol- und Leistenknöpfe (Tab-Leiste, Werkzeugleisten): wie [`menu_style`] ohne Rand
/// in Ruhe und beim Überfahren; Abstände bleiben.
pub fn frameless(style: &mut egui::Style) {
    let w = &mut style.visuals.widgets;
    w.inactive.weak_bg_fill = Color32::TRANSPARENT;
    w.inactive.bg_stroke = Stroke::NONE;
    w.hovered.bg_stroke = Stroke::NONE;
    w.active.bg_stroke = Stroke::NONE;
    w.open.bg_stroke = Stroke::NONE;
}

/// Wert (Zahl, Name, Ergebnis) im Textstil `value` und in `text_primary`.
pub fn value(text: impl Into<String>) -> egui::RichText {
    egui::RichText::new(text).font(value_font()).strong()
}

/// Einzeiliges Textfeld im Graphit-Stil: mindestens 26 px hoch, Text senkrecht mittig, sonst
/// wie [`field`].
pub fn text_field(ui: &mut egui::Ui, edit: egui::TextEdit<'_>) -> egui::Response {
    text_field_enabled(ui, true, edit)
}

/// Wie [`text_field`], gesperrt (nur lesbar, blass), wenn `enabled` falsch ist.
pub fn text_field_enabled(
    ui: &mut egui::Ui,
    enabled: bool,
    edit: egui::TextEdit<'_>,
) -> egui::Response {
    field_enabled(
        ui,
        enabled,
        edit.min_size(vec2(0.0, FIELD_H))
            .align(egui::Align2::LEFT_CENTER),
    )
}

/// Feld im Graphit-Stil: Zahlenfelder (`DragValue`) 26 px hoch mit mittigem Wert, vertiefte
/// Fläche `bg_inset`, 2-px-Fokusring in Akzentfarbe, Wert bzw. eingegebener Text in
/// `text_primary` (Hinweistext schwach, gesperrte Felder gedämpft). Textfelder über [`text_field`], das die
/// Höhe von 26 px am Feld selbst setzt (egui misst Textfelder nicht an `interact_size`).
pub fn field(ui: &mut egui::Ui, widget: impl egui::Widget) -> egui::Response {
    field_enabled(ui, true, widget)
}

fn field_enabled(ui: &mut egui::Ui, enabled: bool, widget: impl egui::Widget) -> egui::Response {
    let dark = ui.visuals().dark_mode;
    let p = palette(dark);
    // Stil nur für dieses Feld ändern, ohne eigenen Bereich (der bräche in umbrechenden Zeilen
    // nicht um).
    let saved = ui.style().clone();
    let s = ui.style_mut();
    s.spacing.interact_size.y = FIELD_H;
    s.visuals.widgets.inactive.weak_bg_fill = p.bg_inset;
    s.visuals.extreme_bg_color = p.bg_inset;
    if enabled {
        // Eingegebener Text und Werte in `text_primary`: egui malt Textfelder und Zahlenfelder in
        // Ruhe in der Schriftfarbe `inactive`, die das Thema grau (`text_secondary`) setzt – im
        // hellen Thema zu blass auf der Feldfläche. Hinweistext bleibt schwach (egui nimmt dafür
        // `weak_text_color`, ausdrücklich `text_tertiary`); gesperrte Felder bleiben gedämpft.
        s.visuals.widgets.inactive.fg_stroke.color = p.text_primary;
    }
    let response = ui.add_enabled(enabled, widget);
    ui.set_style(saved);
    focus_ring(ui, &response);
    response
}

/// Schalter (Umschalter) statt Kästchen: Spur `bg_field`, bei „an“ Akzent mit weißem Knopf.
pub struct Toggle<'a> {
    on: &'a mut bool,
    label: egui::WidgetText,
}

impl<'a> Toggle<'a> {
    /// Schalter für `on` mit Beschriftung rechts daneben.
    pub fn new(on: &'a mut bool, label: impl Into<egui::WidgetText>) -> Self {
        Toggle {
            on,
            label: label.into(),
        }
    }
}

/// Breite und Höhe der Schalterspur.
const TOGGLE_TRACK: egui::Vec2 = vec2(28.0, 16.0);

impl egui::Widget for Toggle<'_> {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let Toggle { on, label } = self;
        let gap = ui.spacing().item_spacing.x;
        let galley = label.into_galley(
            ui,
            Some(egui::TextWrapMode::Extend),
            f32::INFINITY,
            egui::TextStyle::Button,
        );
        let size = vec2(
            TOGGLE_TRACK.x + gap + galley.size().x,
            galley.size().y.max(ui.spacing().interact_size.y),
        );
        let (rect, mut response) = ui.allocate_exact_size(size, egui::Sense::click());
        if response.clicked() {
            *on = !*on;
            response.mark_changed();
        }
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::CheckBox, ui.is_enabled(), *on, galley.text())
        });
        if ui.is_rect_visible(rect) {
            let p = palette(ui.visuals().dark_mode);
            let visuals = ui.style().interact(&response);
            let track = egui::Rect::from_min_size(
                egui::pos2(rect.left(), rect.center().y - TOGGLE_TRACK.y / 2.0),
                TOGGLE_TRACK,
            );
            let radius = TOGGLE_TRACK.y / 2.0;
            let (fill, stroke, knob, knob_x) = if *on {
                (p.accent, Stroke::NONE, p.on_accent, track.right() - radius)
            } else {
                (
                    p.bg_field,
                    Stroke::new(1.0, p.border_subtle),
                    visuals.text_color(),
                    track.left() + radius,
                )
            };
            let painter = ui.painter();
            painter.rect(track, radius, fill, stroke, egui::StrokeKind::Inside);
            painter.circle_filled(egui::pos2(knob_x, track.center().y), radius - 3.0, knob);
            let text_pos = egui::pos2(track.right() + gap, rect.center().y - galley.size().y / 2.0);
            painter.galley(text_pos, galley, visuals.text_color());
        }
        focus_ring(ui, &response);
        response
    }
}

/// Hauptknopf eines Fensters (etwa „Neues Projekt“): Fläche `accent`, Schrift `on_accent`. Rand
/// und Innenabstand kommen wie bei jedem Knopf aus dem Zustand (egui gleicht den Innenabstand
/// an die Strichbreite an); ein eigener Strich würde den Knopf beim Drücken wachsen lassen. So
/// ist er in Ruhe, beim Überfahren und beim Drücken gleich groß.
pub fn primary_button(text: &str, dark: bool) -> egui::Button<'_> {
    let p = palette(dark);
    egui::Button::new(egui::RichText::new(text).color(p.on_accent)).fill(p.accent)
}

/// Fläche einer Karte (Kachel im Fenster „Projekte“): in Ruhe `bg_section`, gewählt in beiden
/// Themen leicht getönt (`accent_subtle`), damit sie sich auch im hellen Thema vom weißen Fenster
/// abhebt.
pub fn card_fill(dark: bool, selected: bool) -> Color32 {
    let p = palette(dark);
    if selected {
        p.accent_subtle
    } else {
        p.bg_section
    }
}

/// Feste Reihe gut unterscheidbarer Farben für die Gruppen der Interferenz (Kollision), beginnend
/// mit Rot. Die Farbe hängt an der Gruppennummer, nicht an der Sortierung der Liste.
pub const INTERFERENCE_COLORS: [Color32; 8] = [
    Color32::from_rgb(0xe5, 0x39, 0x35),
    Color32::from_rgb(0xfb, 0x8c, 0x00),
    Color32::from_rgb(0xfd, 0xd8, 0x35),
    Color32::from_rgb(0x43, 0xa0, 0x47),
    Color32::from_rgb(0x00, 0xac, 0xc1),
    Color32::from_rgb(0x1e, 0x88, 0xe5),
    Color32::from_rgb(0x8e, 0x24, 0xaa),
    Color32::from_rgb(0xd8, 0x1b, 0x60),
];

/// Farbe der Gruppe `number` (ab 1); nach der achten beginnt die Reihe von vorn.
pub fn interference_color(number: usize) -> Color32 {
    INTERFERENCE_COLORS[number.saturating_sub(1) % INTERFERENCE_COLORS.len()]
}

/// Grau für Berührungen (Gruppen ohne Volumen), solange sie nicht hervorgehoben sind.
pub const INTERFERENCE_CONTACT: Color32 = Color32::from_rgb(0x8c, 0x8c, 0x8c);

/// Akzentfarbe (Modus eingeschaltet, Tastaturfokus, aktive Auswahl); in beiden Themen gleich.
pub fn accent(dark: bool) -> Color32 {
    palette(dark).accent
}

/// Ordnersymbol der Dateiauswahl: ein heller Akzent (die Markierungsfarbe), der in beiden Themen
/// auf der Fläche der Fenster gut lesbar ist.
pub fn folder_icon_color(dark: bool) -> Color32 {
    palette(dark).marker
}

/// Dateisymbol der Dateiauswahl: ein ruhiges Grau.
pub fn file_icon_color(dark: bool) -> Color32 {
    palette(dark).text_secondary
}

/// Papier einer Zeichnung: auch im dunklen Thema weiß.
pub const PAPER: Color32 = Color32::WHITE;
/// Linien der Ansichten auf dem Papier.
pub const SHEET_INK: Color32 = Color32::from_rgb(0x14, 0x16, 0x1a);
/// Blattkante.
pub const SHEET_FRAME: Color32 = Color32::from_rgb(0x50, 0x55, 0x60);
/// Rahmen und Text einer Ansicht, die noch berechnet wird.
pub const SHEET_PENDING: Color32 = Color32::from_rgb(0x5a, 0x60, 0x6c);
/// Maße und Mittellinien auf dem Papier: schwarz wie die Linien der Ansichten, auch im dunklen
/// Thema.
pub const SHEET_DIM: Color32 = SHEET_INK;
/// Maße, die ihren Bezug verloren haben (rot auf dem weißen Papier).
pub const SHEET_LOST: Color32 = Color32::from_rgb(0xd0, 0x1c, 0x1c);
/// Gewähltes Maß auf dem Papier: ein kräftiges Blau, das auf Weiß gut lesbar ist (das Papier ist
/// in beiden Themen weiß).
pub const SHEET_SELECTED: Color32 = Color32::from_rgb(0x1f, 0x6f, 0xe0);
/// Pfeilgriffe auf dem Papier (Enden einer gewählten Mittelpunktmarke).
pub const SHEET_GRIP: Color32 = Color32::from_gray(110);
/// Leerer Fortschrittsbalken einer Ansicht auf dem Papier.
pub const SHEET_PROGRESS_TRACK: Color32 = Color32::from_gray(225);
/// Schatten unter dem Papier.
pub const PAPER_SHADOW: Color32 = Color32::from_rgba_premultiplied(0, 0, 0, 70);

/// Umfeld des Blatts im Zeichnungsbereich: ein ruhiges Neutral, von dem sich das weiße Papier
/// abhebt.
pub fn drawing_surround(dark: bool) -> Color32 {
    let p = palette(dark);
    if dark { p.bg_section } else { p.bg_active }
}

/// Genaue Konturen eines Querschnitts (10c): dunkel wie Körperkanten, in beiden Themen gleich,
/// damit sie sich von jeder Füllfarbe abheben.
pub const SECTION_CONTOUR: Color32 = Color32::from_rgb(0x14, 0x16, 0x1a);

/// Isokurven (10h): Linien konstanten u in Grün, konstanten v in Orange; in beiden Themen gleich.
pub const ISOCURVE_U: Color32 = Color32::from_rgb(0x3C, 0xC8, 0x64);
pub const ISOCURVE_V: Color32 = Color32::from_rgb(0xF0, 0xB4, 0x3C);
/// Breiten in Punkten: Isokurven, Zähne und Hülle des Kamms.
pub const ISOCURVE_WIDTH: f32 = 1.5;
pub const COMB_TOOTH_WIDTH: f32 = 1.0;
pub const COMB_HULL_WIDTH: f32 = 1.5;

/// Hintergrundfarbe des 3D-Viewports.
pub fn viewport_background(dark: bool) -> Color32 {
    palette(dark).bg_viewport
}

/// Trennlinie (1 px) zwischen den Ansichtsfenstern der 2×2-Aufteilung (Spec §5.8).
pub fn pane_separator(dark: bool) -> Color32 {
    palette(dark).border_subtle
}

/// Rahmen (2 px) des aktiven Ansichtsfensters bei vier Fenstern.
pub fn pane_active_frame(dark: bool) -> Color32 {
    accent(dark)
}

/// Hintergrund der Miniaturen im Projekte-Fenster (wie vertiefte Flächen).
pub fn thumbnail_background(dark: bool) -> Color32 {
    palette(dark).bg_inset
}

/// Füllung eines noch freien Skizzenpunkts (Ring) in der offenen und der fertigen Skizze.
pub fn point_fill(dark: bool) -> Color32 {
    palette(dark).bg_inset
}

/// Farben der Skizzen-Ansicht (Entwurf und fertige Skizzen in der 3D-Ansicht).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SketchColors {
    /// Frei bewegliche Geometrie.
    pub free: Color32,
    /// Voll bestimmte Geometrie.
    pub determined: Color32,
    /// Gewählte Geometrie.
    pub selected: Color32,
    /// Hilfsgeometrie.
    pub construction: Color32,
    /// Projizierte Geometrie, die ihrer Herkunft folgt (Skizzen 6, lila wie in Fusion; gleich
    /// der violetten Körperfarbe `BODY_COLORS[3]`).
    pub projected: Color32,
    /// Projizierte Geometrie mit verlorenem Bezug (Skizzen 11a): gelb wie die Warnung.
    pub lost: Color32,
    /// Kurven fertiger Skizzen in der 3D-Ansicht.
    pub finished: Color32,
    /// Widersprüchliche oder fehlerhafte Geometrie.
    pub error: Color32,
    /// Maßtext.
    pub text: Color32,
    /// Fläche hinter dem Maßtext (halbtransparent).
    pub label_bg: Color32,
    /// Vorschau beim Zeichnen.
    pub preview: Color32,
    /// Stück, das Stutzen oder Brechen unter dem Mauszeiger trifft, und Weg beim Dehnen (rot
    /// wie in Fusion).
    pub trim_highlight: Color32,
    /// Fläche eines Profils (geschlossene Fläche der Skizze), halbtransparent.
    pub profile_fill: Color32,
    /// Fläche eines gewählten Profils.
    pub profile_fill_selected: Color32,
    /// Fläche eines Profils unter dem Mauszeiger.
    pub profile_fill_hover: Color32,
    /// Fläche des Auswahlrahmens, halbtransparent.
    pub box_fill: Color32,
    /// X-Achse der Skizze.
    pub axis_x: Color32,
    /// Y-Achse der Skizze.
    pub axis_y: Color32,
    /// Z-Achse (Triade der 3D-Skizze).
    pub axis_z: Color32,
    /// Krümmungskamm (Skizzen 11a): Zähne und Hüllkurve, magentafarben wie in Fusion.
    pub comb: Color32,
    /// Fangzeichen am Zeiger.
    pub snap: Color32,
    /// Gestrichelte Ausrichtungslinien beim Zeichnen.
    pub guide: Color32,
    /// Fläche einer Konstruktionsebene in der 3D-Ansicht (Skizzen 6, orange wie in Fusion),
    /// halbtransparent.
    pub plane_fill: Color32,
    /// Fläche einer gewählten Ebene oder der Ebene unter dem Mauszeiger (heller).
    pub plane_fill_active: Color32,
    /// Rand einer Konstruktionsebene (deckend).
    pub plane_edge: Color32,
    /// Rand einer gewählten Ebene oder der Ebene unter dem Mauszeiger (heller).
    pub plane_edge_active: Color32,
    /// Fläche einer Ebene, die einen Körper trennt (T-A20).
    pub plane_fill_cut: Color32,
    /// Rand einer Ebene, die einen Körper trennt.
    pub plane_edge_cut: Color32,
    /// Körper, der von einem anderen abgezogen wird (T-A20).
    pub cut_tool: Color32,
    /// Zu teilende Fläche bei „Fläche teilen“ (T-A20, in Fusion blau).
    pub split_target: Color32,
    /// Teilungswerkzeug bei „Fläche teilen“ (T-A20, in Fusion hell violett, nicht rot).
    pub split_tool: Color32,
    /// Dasselbe als Linie (Skizzenkurve, Rand einer Ebene): auf hellem Grund kräftiger.
    pub split_tool_line: Color32,
    /// Fläche einer Ebene als Teilungswerkzeug bei „Fläche teilen“.
    pub plane_fill_split: Color32,
    /// Linie einer Konstruktionsachse in der 3D-Ansicht (TP 5c), wie die Ebenen orange.
    pub axis_line: Color32,
    /// Linie einer gewählten Achse oder der Achse unter dem Mauszeiger (heller).
    pub axis_line_active: Color32,
    /// Schraubenlinie eines kosmetischen Gewindes auf der Bohrungswand (TP 11): dünn und ruhig,
    /// ein gedämpftes Blaugrün, das sich von den Körperkanten abhebt.
    pub thread: Color32,
}

/// Skizzenfarben des Themas. Linien erreichen auf dem Viewport mindestens 3 : 1. Dunkel: Auswahl,
/// Achsen und Fehler stammen aus der Palette. Hell: das Auswahlgelb der Palette (#d9a400) ist auf
/// dem hellen Viewport zu schwach und wird für Linien zu einem dunkleren Bernstein.
pub fn sketch_colors(dark: bool) -> SketchColors {
    let p = palette(dark);
    if dark {
        SketchColors {
            free: rgb(0x4c9aff),
            determined: p.ok,
            selected: p.selection,
            construction: p.text_secondary,
            projected: BODY_COLORS[3].dark,
            lost: p.warning,
            finished: rgb(0x7fb4ff),
            error: p.error,
            text: p.text_primary,
            label_bg: with_alpha(p.bg_panel, 0xd8),
            preview: rgb(0xa8ccff),
            trim_highlight: p.error,
            profile_fill: with_alpha(rgb(0x4c9aff), 0x30),
            profile_fill_selected: with_alpha(p.selection, 0x50),
            profile_fill_hover: with_alpha(rgb(0x7fb4ff), 0x48),
            box_fill: with_alpha(p.selection, 0x20),
            axis_x: p.axis_x,
            axis_y: p.axis_y,
            axis_z: p.axis_z,
            comb: rgb(0xd070c8),
            snap: p.selection,
            guide: p.text_secondary,
            plane_fill: with_alpha(rgb(0xe8963c), 0x38),
            plane_fill_active: with_alpha(rgb(0xffbf73), 0xa0),
            plane_edge: rgb(0xe8963c),
            plane_edge_active: rgb(0xffe2b8),
            plane_fill_cut: with_alpha(rgb(0xe05050), 0xa0),
            plane_edge_cut: rgb(0xff8a80),
            cut_tool: rgb(0xd9534f),
            split_target: rgb(0x3f7fe8),
            split_tool: rgb(0xe3a6ea),
            split_tool_line: rgb(0xe3a6ea),
            plane_fill_split: with_alpha(rgb(0xe3a6ea), 0xa0),
            axis_line: rgb(0xe8963c),
            axis_line_active: rgb(0xffe2b8),
            thread: rgb(0x6cc3b4),
        }
    } else {
        SketchColors {
            free: p.accent,
            determined: p.ok,
            selected: rgb(0xa86a00),
            construction: p.text_tertiary,
            projected: BODY_COLORS[3].light,
            lost: p.warning,
            finished: p.chip_split.1,
            error: p.error,
            text: p.text_primary,
            label_bg: with_alpha(p.bg_panel, 0xe0),
            preview: p.axis_z,
            trim_highlight: p.error,
            profile_fill: with_alpha(p.accent, 0x20),
            profile_fill_selected: with_alpha(rgb(0xa86a00), 0x48),
            profile_fill_hover: with_alpha(p.accent, 0x40),
            box_fill: with_alpha(rgb(0xa86a00), 0x20),
            axis_x: p.axis_x,
            axis_y: p.axis_y,
            axis_z: p.axis_z,
            comb: rgb(0xa8349c),
            snap: rgb(0xa86a00),
            guide: p.text_tertiary,
            plane_fill: with_alpha(rgb(0xe07b10), 0x30),
            plane_fill_active: with_alpha(rgb(0xf59a3a), 0x90),
            plane_edge: rgb(0xd06e00),
            plane_edge_active: rgb(0xa84f00),
            plane_fill_cut: with_alpha(rgb(0xd93636), 0x90),
            plane_edge_cut: rgb(0xa31515),
            cut_tool: rgb(0xd9443f),
            split_target: rgb(0x2f6fdc),
            split_tool: rgb(0xd68fdf),
            split_tool_line: rgb(0xa02fb0),
            plane_fill_split: with_alpha(rgb(0xd68fdf), 0x90),
            axis_line: rgb(0xd06e00),
            axis_line_active: rgb(0xa84f00),
            thread: rgb(0x1d7f72),
        }
    }
}

/// Farbe der Messlinie (hebt sich von Auswahl und Achsfarben ab): dunkel gelb, hell violett.
pub fn measure_line(dark: bool) -> Color32 {
    if dark {
        Color32::from_rgb(255, 240, 100)
    } else {
        Color32::from_rgb(150, 0, 130)
    }
}

/// Farben der Zeilensymbole der Flächenanalysen (10f): Grün, Gelb, Rot wie die Farbskala der
/// Krümmungskarte und des Minimalradius.
pub fn analysis_glyph_colors() -> [Color32; 3] {
    [
        Color32::from_rgb(26, 179, 51),
        Color32::from_rgb(242, 217, 26),
        Color32::from_rgb(230, 26, 26),
    ]
}

/// Farben des Schwerpunktsymbols (10b): Tinte für Rand und gefüllte Viertel, helle Fläche für die
/// übrigen Viertel; hell auf dunkel und umgekehrt.
pub fn center_of_mass_colors(dark: bool) -> (Color32, Color32) {
    if dark {
        (
            Color32::from_rgb(235, 235, 235),
            Color32::from_rgb(45, 45, 45),
        )
    } else {
        (
            Color32::from_rgb(30, 30, 30),
            Color32::from_rgb(245, 245, 245),
        )
    }
}

/// Farbe der Messauswahl 1 bzw. 2 (die zweite etwas heller).
pub fn measure_selection(i: usize) -> Color32 {
    if i == 0 {
        Color32::from_rgb(255, 140, 26)
    } else {
        Color32::from_rgb(255, 205, 140)
    }
}

/// Wandelt eine Farbe der Szenen-Palette (Gleitkomma, 0..1) in eine deckende `Color32`.
pub fn scene_color(c: [f32; 4]) -> Color32 {
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(byte(c[0]), byte(c[1]), byte(c[2]))
}

/// Farben des Navigationswürfels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CubeColors {
    /// Flächen, leicht in der Achsenfarbe getönt: `[X (Rechts/Links), Y (Vorne/Hinten),
    /// Z (Oben/Unten)]`.
    pub face: [Color32; 3],
    /// Kantenstreifen (neutral, dunkler als die Flächen).
    pub edge: Color32,
    /// Eckendreiecke (neutral, am dunkelsten).
    pub corner: Color32,
    /// Umrisslinien aller Bereiche.
    pub line: Color32,
    /// Bereich der aktuellen Ansicht.
    pub highlight: Color32,
    /// Bereich der aktuellen Ansicht unter dem Mauszeiger.
    pub highlight_hover: Color32,
    /// Beschriftung auf den Flächen und Name der Ansicht.
    pub text: Color32,
    /// Beschriftung auf der hervorgehobenen Fläche.
    pub text_on_highlight: Color32,
    /// Home-Knopf in Ruhe.
    pub home_fill: Color32,
    /// Home-Knopf unter dem Mauszeiger.
    pub home_hover: Color32,
}

/// Mischt `a` und `b` im sRGB-Raum: `t` = 0 ergibt `a`, `t` = 1 ergibt `b` (deckend).
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Dunkelt `c` um den Anteil `t` ab (alle Kanäle skaliert).
fn darken(c: Color32, t: f32) -> Color32 {
    let m = |x: u8| (f32::from(x) * (1.0 - t)).round() as u8;
    Color32::from_rgb(m(c.r()), m(c.g()), m(c.b()))
}

/// Farben des Navigationswürfels: Flächen = `bg_field` mit 28 % Achsenfarbe, Kanten
/// `bg_section`, Ecken `bg_inset`, aktuelle Ansicht in der Akzentfarbe. Hell genauso; die
/// Kontraste prüft der Test `colours_in_both_themes` (tests/view_cube.rs).
pub fn cube_colors(dark: bool) -> CubeColors {
    let p = palette(dark);
    let tint = |axis: Color32| mix(p.bg_field, axis, 0.28);
    CubeColors {
        face: [tint(p.axis_x), tint(p.axis_y), tint(p.axis_z)],
        edge: p.bg_section,
        corner: p.bg_inset,
        line: p.text_tertiary,
        highlight: p.accent,
        // Etwas dunkler als der Akzent: Weiß darauf bleibt über 4,5 : 1 (nur beim Überfahren).
        highlight_hover: darken(p.accent, 0.12),
        text: p.text_primary,
        text_on_highlight: p.on_accent,
        home_fill: p.bg_field,
        home_hover: p.bg_active,
    }
}

/// Füllung eines Würfelbereichs unter dem Mauszeiger: heller als `fill`, die Beschriftung
/// (`CubeColors::text`) bleibt lesbar (dunkel 15 % zu Weiß, hell 45 % zu Weiß).
pub fn cube_hover_fill(dark: bool, fill: Color32) -> Color32 {
    let white = palette(false).bg_panel;
    mix(fill, white, if dark { 0.15 } else { 0.45 })
}

/// Dieselbe Farbe mit anderem Alpha (nicht vormultipliziert).
/// Dieselbe Farbe mit der Deckkraft `alpha`.
pub fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

/// Heller (für die Hervorhebung unter dem Mauszeiger).
pub fn lighten(c: Color32) -> Color32 {
    let mix = |v: u8| v.saturating_add(((255 - u16::from(v)) * 2 / 5) as u8);
    Color32::from_rgba_unmultiplied(mix(c.r()), mix(c.g()), mix(c.b()), c.a())
}
