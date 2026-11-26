//! Zeichenbefehle als Bytes: das Format hinter `list<u8>` der Schnittstelle `canvas`.
//!
//! Alle Zahlen sind little-endian. Jeder Aufruf beginnt mit einem Kopf von 8 Bytes: Kennung
//! (`PD` Elemente, `PI` Kennungen, `PP` Punkte), `u16` Formatversion, `u32` Anzahl. Der Leser prüft
//! zuerst die Gesamtgröße, dann die Anzahl gegen Obergrenze **und** gegen die vorhandenen Bytes,
//! erst danach wird Speicher reserviert; jede innere Länge wird vor dem Lesen gegen die restlichen
//! Bytes geprüft. Jeder Wert hat genau eine Kodierung: unbekannte Schalter-Bits, Ja/Nein-Bytes
//! außer 0 und 1, eine Füllfarbe ohne Füll-Bit (dann fünf Nullbytes) und ein Wert ungleich 0 bei
//! der Farbe der Ebene sind Fehler; Strichbreite (bei Flächen auch 0), Texthöhe, Bildgröße und
//! Radien müssen größer als 0 sein. Das Modul braucht keine Abhängigkeiten (auch Plug-ins binden
//! es ein). Die Texte der Fehler sind englisch wie Protokolle; der Host übersetzt selbst.

use core::fmt;

/// Version des Byteformats.
pub const FORMAT_VERSION: u16 = 1;
/// Obergrenze für die Bytes eines einzelnen Aufrufs.
pub const MAX_CALL_BYTES: usize = 16 << 20;
/// Obergrenze für die Elemente einer Arbeitsfläche.
pub const MAX_WORKSPACE_ELEMENTS: usize = 1_000_000;
/// Obergrenze für die Länge eines Textes in Bytes.
pub const MAX_TEXT_BYTES: usize = 4 << 10;
/// Obergrenze für die Länge eines Bildpfads in Bytes.
pub const MAX_PATH_BYTES: usize = 256;
/// Kleinste mögliche Größe eines Elements (Kreis); begrenzt die Anzahl nach der Länge.
pub const MIN_ELEMENT_BYTES: usize = 48;

const HEADER: usize = 8;
const MAGIC_ELEMENTS: [u8; 2] = *b"PD";
const MAGIC_IDS: [u8; 2] = *b"PI";
const MAGIC_POINTS: [u8; 2] = *b"PP";

/// Farbrolle: der Host setzt sie in die Farbe des aktuellen Themas um.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorRole {
    Foreground,
    Muted,
    Selection,
    Highlight,
    Grid,
    Warning,
    Error,
}

const ROLES: [ColorRole; 7] = [
    ColorRole::Foreground,
    ColorRole::Muted,
    ColorRole::Selection,
    ColorRole::Highlight,
    ColorRole::Grid,
    ColorRole::Warning,
    ColorRole::Error,
];

/// Eine Farbe: Rolle, feste RGBA-Farbe oder die Farbe der Ebene des Elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    Role(ColorRole),
    /// `[R, G, B, A]`, nicht vormultipliziert. In den Bytes steht sie als `u32` little-endian
    /// (`u32::from_le_bytes([r, g, b, a])`, R im niedrigsten Byte); genauso liest das Programm
    /// `layer-color::rgba(u32)` aus `set-layers` (`to_le_bytes` = `[R, G, B, A]`).
    Rgba([u8; 4]),
    Layer,
}

/// Einheit einer Länge: Weltmaß (mm) oder Bildschirmpunkte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    World,
    Screen,
}

/// Aussehen eines Elements.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Style {
    pub color: Color,
    pub width: f32,
    pub width_units: Units,
    pub dashed: bool,
    /// Füllung (nur bei Flächen und geschlossenen Formen); `None` = ungefüllt.
    pub fill: Option<Color>,
}

/// Ausrichtung eines Textes am Ankerpunkt.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

const ALIGNS: [Align; 9] = [
    Align::TopLeft,
    Align::Top,
    Align::TopRight,
    Align::Left,
    Align::Center,
    Align::Right,
    Align::BottomLeft,
    Align::Bottom,
    Align::BottomRight,
];

/// Die Form eines Elements; Maße in mm, y nach oben, Winkel in Grad gegen den Uhrzeigersinn.
#[derive(Clone, Debug, PartialEq)]
pub enum Geometry {
    Line {
        a: [f64; 2],
        b: [f64; 2],
    },
    Polyline {
        points: Vec<[f64; 2]>,
        closed: bool,
    },
    /// Bogen gegen den Uhrzeigersinn von `start_deg` nach `end_deg`. Ist `end == start`, ist der
    /// Bogen leer (ein Punkt); ist `|end - start| >= 360`, gilt er als voller Kreis.
    Arc {
        center: [f64; 2],
        radius: f64,
        start_deg: f64,
        end_deg: f64,
    },
    Circle {
        center: [f64; 2],
        radius: f64,
    },
    Area {
        outer: Vec<[f64; 2]>,
        holes: Vec<Vec<[f64; 2]>>,
    },
    Text {
        at: [f64; 2],
        text: String,
        height: f32,
        height_units: Units,
        align: Align,
        rotation_deg: f32,
    },
    Image {
        path: String,
        min: [f64; 2],
        size: [f64; 2],
    },
}

/// Ein Zeichenelement; Kennung 0 heißt „nicht wählbar“.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    pub id: u64,
    pub style: Style,
    pub geometry: Geometry,
}

fn grow(b: &mut [[f64; 2]; 2], p: [f64; 2]) {
    for i in 0..2 {
        b[0][i] = b[0][i].min(p[i]);
        b[1][i] = b[1][i].max(p[i]);
    }
}

fn bounds_of(points: &[[f64; 2]]) -> [[f64; 2]; 2] {
    let first = points.first().copied().unwrap_or([0.0, 0.0]);
    let mut b = [first, first];
    for p in points {
        grow(&mut b, *p);
    }
    b
}

impl Element {
    /// Umgebendes Rechteck `[min, max]` in mm. Text und Bildschirmbreiten zählen ohne Rand
    /// (Text: nur der Ankerpunkt).
    pub fn bounds(&self) -> [[f64; 2]; 2] {
        match &self.geometry {
            Geometry::Line { a, b } => bounds_of(&[*a, *b]),
            Geometry::Polyline { points, .. } => bounds_of(points),
            Geometry::Circle { center, radius } => [
                [center[0] - radius, center[1] - radius],
                [center[0] + radius, center[1] + radius],
            ],
            Geometry::Arc {
                center,
                radius,
                start_deg,
                end_deg,
            } => {
                let at = |deg: f64| {
                    let r = deg.to_radians();
                    [center[0] + radius * r.cos(), center[1] + radius * r.sin()]
                };
                let mut b = bounds_of(&[at(*start_deg), at(*end_deg)]);
                // Achsenpunkte (0, 90, 180, 270 Grad), die im Bogen liegen
                // |Ende - Anfang| >= 360 ist der volle Kreis; Ende == Anfang ein Punkt
                let sweep = if (end_deg - start_deg).abs() >= 360.0 {
                    360.0
                } else {
                    (end_deg - start_deg).rem_euclid(360.0)
                };
                for k in 0..4 {
                    let axis = 90.0 * k as f64;
                    if (axis - start_deg).rem_euclid(360.0) <= sweep {
                        grow(&mut b, at(axis));
                    }
                }
                b
            }
            Geometry::Area { outer, .. } => bounds_of(outer),
            Geometry::Text { at, .. } => [*at, *at],
            Geometry::Image { min, size, .. } => [*min, [min[0] + size[0], min[1] + size[1]]],
        }
    }
}

/// Fehler beim Lesen; die Anzeigetexte ([`fmt::Display`]) sind englisch wie Protokolle, der Host
/// übersetzt selbst.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DrawError {
    Truncated,
    BadMagic,
    BadVersion(u16),
    UnknownKind(u8),
    /// Unbekannte Farbart oder Rolle außerhalb der Liste (Art und ganzer Wert).
    BadColor {
        kind: u8,
        value: u32,
    },
    /// Unbekannte Bits im Schalter-Byte oder ein Ja/Nein-Byte (geschlossen, Texteinheit) außer
    /// 0 und 1; der Wert des Bytes.
    BadFlags(u8),
    /// Füllfarbe ohne gesetztes Füll-Bit: dann müssen ihre fünf Bytes 0 sein (eine Kodierung).
    UnusedFill,
    /// Strichbreite, Radius, Texthöhe oder Bildgröße nicht größer als 0. Strichbreite 0 nur bei
    /// einer gefüllten Fläche ohne Umriss: genau +0.0 (nicht -0.0), Füll-Bit gesetzt, weder
    /// Bildschirmbreite noch gestrichelt.
    NotPositive,
    TooMany {
        count: u64,
        max: usize,
    },
    TooLarge {
        len: usize,
        max: usize,
    },
    /// Nicht endliche Zahl.
    NotFinite,
    TooFewPoints,
    /// Text oder Bildpfad über der Obergrenze.
    TextTooLong,
    BadUtf8,
    TrailingBytes,
}

// Englisch wie Protokolle (Wächter `no_german_literals`); dieses Crate hat keine Übersetzungen.
// Zeigt der Host einen solchen Fehler an, gehört der Text in seine Sprachdateien (tr!).
impl fmt::Display for DrawError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DrawError::Truncated => write!(f, "The drawing data is too short."),
            DrawError::BadMagic => write!(f, "The drawing data has the wrong magic."),
            DrawError::BadVersion(v) => write!(f, "Unknown drawing data version {v}."),
            DrawError::UnknownKind(k) => write!(f, "Unknown element kind {k} in the drawing data."),
            DrawError::BadColor { kind, value } => {
                write!(
                    f,
                    "Invalid color (kind {kind}, value {value}) in the drawing data."
                )
            }
            DrawError::BadFlags(v) => write!(f, "Invalid switch byte {v} in the drawing data."),
            DrawError::UnusedFill => {
                write!(f, "A fill color is given without the fill switch.")
            }
            DrawError::NotPositive => {
                write!(
                    f,
                    "A width, radius, text height or image size is not greater than 0."
                )
            }
            DrawError::TooMany { count, max } => {
                write!(f, "Too many entries: {count} (at most {max}).")
            }
            DrawError::TooLarge { len, max } => {
                write!(f, "The call is too large: {len} bytes (at most {max}).")
            }
            DrawError::NotFinite => write!(f, "Invalid number (not finite)."),
            DrawError::TooFewPoints => write!(f, "Too few points in a shape."),
            DrawError::TextTooLong => write!(f, "A text or path is too long."),
            DrawError::BadUtf8 => write!(f, "A text is not valid UTF-8."),
            DrawError::TrailingBytes => {
                write!(f, "Extra bytes follow the drawing data.")
            }
        }
    }
}

impl std::error::Error for DrawError {}

// ---------------------------------------------------------------- Schreiben

/// Sammelt Elemente und schreibt sie als Bytes.
pub struct Writer {
    body: Vec<u8>,
    count: u32,
}

impl Default for Writer {
    fn default() -> Self {
        Self::new()
    }
}

fn put_header(out: &mut Vec<u8>, magic: [u8; 2], count: u32) {
    out.extend(magic);
    out.extend(FORMAT_VERSION.to_le_bytes());
    out.extend(count.to_le_bytes());
}

fn put_f64(out: &mut Vec<u8>, v: f64) {
    out.extend(v.to_le_bytes());
}

fn put_f32(out: &mut Vec<u8>, v: f32) {
    out.extend(v.to_le_bytes());
}

fn put_u32(out: &mut Vec<u8>, v: usize) {
    out.extend((v as u32).to_le_bytes());
}

fn put_pt(out: &mut Vec<u8>, p: [f64; 2]) {
    put_f64(out, p[0]);
    put_f64(out, p[1]);
}

fn put_pts(out: &mut Vec<u8>, pts: &[[f64; 2]]) {
    put_u32(out, pts.len());
    for p in pts {
        put_pt(out, *p);
    }
}

/// Farbe als Art (`u8`) und Wert (`u32`); keine Farbe wird als Rolle 0 geschrieben.
fn put_color(out: &mut Vec<u8>, c: Option<Color>) {
    let (kind, v) = match c {
        None => (0u8, 0u32),
        Some(Color::Layer) => (2, 0),
        Some(Color::Role(r)) => (0, ROLES.iter().position(|x| *x == r).unwrap_or(0) as u32),
        Some(Color::Rgba(b)) => (1, u32::from_le_bytes(b)),
    };
    out.push(kind);
    out.extend(v.to_le_bytes());
}

fn put_str(out: &mut Vec<u8>, s: &str) {
    put_u32(out, s.len());
    out.extend(s.as_bytes());
}

impl Writer {
    pub fn new() -> Writer {
        Writer {
            body: Vec::new(),
            count: 0,
        }
    }

    /// Bequemlichkeit: alle Elemente einer Liste.
    pub fn from(elements: &[Element]) -> Writer {
        let mut w = Writer::new();
        for e in elements {
            w.push(e);
        }
        w
    }

    /// Hängt `e` an. Der Writer prüft nicht: Ein Element, das die Regeln des Lesers verletzt
    /// (siehe [`Writer::check`]), lässt den ganzen Aufruf im Programm scheitern. In Debug-Builds
    /// schlägt ein `debug_assert!` an.
    pub fn push(&mut self, e: &Element) {
        debug_assert!(
            Writer::check(e).is_ok(),
            "element breaks the rules of the reader: {:?}",
            Writer::check(e)
        );
        encode(&mut self.body, e);
        self.count += 1;
    }

    /// Prüft `e` nach genau den Regeln des Lesers (endliche Zahlen, Größen größer als 0,
    /// Strichbreite 0 nur bei gefüllter Fläche, Mindestzahl der Punkte, Längen der Texte): kodiert
    /// es allein und liest es zurück.
    pub fn check(e: &Element) -> Result<(), DrawError> {
        let mut out = Vec::new();
        encode(&mut out, e);
        let mut r = Reader { b: &out, pos: 0 };
        read_element(&mut r)?;
        if r.left() != 0 {
            return Err(DrawError::TrailingBytes);
        }
        Ok(())
    }

    pub fn finish(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER + self.body.len());
        put_header(&mut out, MAGIC_ELEMENTS, self.count);
        out.extend(self.body);
        out
    }
}

/// Kodiert ein Element (ohne Prüfung) an das Ende von `o`.
fn encode(o: &mut Vec<u8>, e: &Element) {
    o.extend(e.id.to_le_bytes());
    o.push(match e.geometry {
        Geometry::Line { .. } => 1,
        Geometry::Polyline { .. } => 2,
        Geometry::Arc { .. } => 3,
        Geometry::Circle { .. } => 4,
        Geometry::Area { .. } => 5,
        Geometry::Text { .. } => 6,
        Geometry::Image { .. } => 7,
    });
    let s = &e.style;
    put_color(o, Some(s.color));
    put_f32(o, s.width);
    o.push(
        (s.width_units == Units::Screen) as u8
            | (s.dashed as u8) << 1
            | (s.fill.is_some() as u8) << 2,
    );
    put_color(o, s.fill);
    match &e.geometry {
        Geometry::Line { a, b } => {
            put_pt(o, *a);
            put_pt(o, *b);
        }
        Geometry::Polyline { points, closed } => {
            o.push(*closed as u8);
            put_pts(o, points);
        }
        Geometry::Arc {
            center,
            radius,
            start_deg,
            end_deg,
        } => {
            put_pt(o, *center);
            put_f64(o, *radius);
            put_f64(o, *start_deg);
            put_f64(o, *end_deg);
        }
        Geometry::Circle { center, radius } => {
            put_pt(o, *center);
            put_f64(o, *radius);
        }
        Geometry::Area { outer, holes } => {
            put_u32(o, 1 + holes.len());
            put_pts(o, outer);
            for h in holes {
                put_pts(o, h);
            }
        }
        Geometry::Text {
            at,
            text,
            height,
            height_units,
            align,
            rotation_deg,
        } => {
            put_pt(o, *at);
            put_f32(o, *height);
            o.push((*height_units == Units::Screen) as u8);
            o.push(ALIGNS.iter().position(|x| x == align).unwrap_or(0) as u8);
            put_f32(o, *rotation_deg);
            put_str(o, text);
        }
        Geometry::Image { path, min, size } => {
            put_str(o, path);
            put_pt(o, *min);
            put_pt(o, *size);
        }
    }
}

/// Kennungen als Bytes (`remove`, `set-selection`, `set-drag-layer`).
pub fn write_ids(ids: &[u64]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + ids.len() * 8);
    put_header(&mut out, MAGIC_IDS, ids.len() as u32);
    for id in ids {
        out.extend(id.to_le_bytes());
    }
    out
}

/// Punkte als Bytes.
pub fn write_points(p: &[[f64; 2]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER + p.len() * 16);
    put_header(&mut out, MAGIC_POINTS, p.len() as u32);
    for q in p {
        put_pt(&mut out, *q);
    }
    out
}

// ------------------------------------------------------------------ Lesen

struct Reader<'a> {
    b: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn left(&self) -> usize {
        self.b.len() - self.pos
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], DrawError> {
        if n > self.left() {
            return Err(DrawError::Truncated);
        }
        let s = &self.b[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn u8(&mut self) -> Result<u8, DrawError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, DrawError> {
        Ok(u32::from_le_bytes(self.take(4)?.try_into().unwrap()))
    }

    fn u64(&mut self) -> Result<u64, DrawError> {
        Ok(u64::from_le_bytes(self.take(8)?.try_into().unwrap()))
    }

    fn f64(&mut self) -> Result<f64, DrawError> {
        let v = f64::from_le_bytes(self.take(8)?.try_into().unwrap());
        if v.is_finite() {
            Ok(v)
        } else {
            Err(DrawError::NotFinite)
        }
    }

    fn f32(&mut self) -> Result<f32, DrawError> {
        let v = f32::from_le_bytes(self.take(4)?.try_into().unwrap());
        if v.is_finite() {
            Ok(v)
        } else {
            Err(DrawError::NotFinite)
        }
    }

    fn pt(&mut self) -> Result<[f64; 2], DrawError> {
        Ok([self.f64()?, self.f64()?])
    }

    /// Ein Radius größer als 0 (wie Strichbreiten; -0.0 ist nicht größer als 0).
    fn radius(&mut self) -> Result<f64, DrawError> {
        let r = self.f64()?;
        if r > 0.0 {
            Ok(r)
        } else {
            Err(DrawError::NotPositive)
        }
    }

    /// Punkteliste mit Längenprüfung vor dem Reservieren; `min` = kleinste erlaubte Anzahl.
    fn pts(&mut self, min: usize) -> Result<Vec<[f64; 2]>, DrawError> {
        let n = self.u32()? as usize;
        if n.checked_mul(16).is_none_or(|need| need > self.left()) {
            return Err(DrawError::Truncated);
        }
        let mut v = Vec::with_capacity(n);
        for _ in 0..n {
            v.push(self.pt()?);
        }
        if n < min {
            return Err(DrawError::TooFewPoints);
        }
        Ok(v)
    }

    fn string(&mut self, max: usize) -> Result<String, DrawError> {
        let n = self.u32()? as usize;
        if n > max {
            return Err(DrawError::TextTooLong);
        }
        let s = self.take(n)?;
        String::from_utf8(s.to_vec()).map_err(|_| DrawError::BadUtf8)
    }

    /// Ein Ja/Nein-Byte: nur 0 oder 1.
    fn bool(&mut self) -> Result<bool, DrawError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            v => Err(DrawError::BadFlags(v)),
        }
    }

    /// Eine Zahl größer als 0 (`f32`: Strichbreite, Texthöhe).
    fn positive_f32(&mut self) -> Result<f32, DrawError> {
        let v = self.f32()?;
        if v > 0.0 {
            Ok(v)
        } else {
            Err(DrawError::NotPositive)
        }
    }

    /// Ein Punkt mit beiden Werten größer als 0 (Bildgröße).
    fn positive_pt(&mut self) -> Result<[f64; 2], DrawError> {
        let p = self.pt()?;
        if p[0] > 0.0 && p[1] > 0.0 {
            Ok(p)
        } else {
            Err(DrawError::NotPositive)
        }
    }

    /// Farbe als Art und Wert (roh, für die Prüfung der ungenutzten Füllfarbe).
    fn color_raw(&mut self) -> Result<(u8, u32), DrawError> {
        let kind = self.u8()?;
        let value = u32::from_le_bytes(self.take(4)?.try_into().unwrap());
        Ok((kind, value))
    }

    fn color(&mut self) -> Result<Color, DrawError> {
        let (kind, value) = self.color_raw()?;
        color_of(kind, value)
    }
}

/// Farbe aus Art und Wert; die Farbe der Ebene hat den Wert 0.
fn color_of(kind: u8, value: u32) -> Result<Color, DrawError> {
    let bad = DrawError::BadColor { kind, value };
    match kind {
        0 => ROLES
            .get(value as usize)
            .map(|r| Color::Role(*r))
            .ok_or(bad),
        1 => Ok(Color::Rgba(value.to_le_bytes())),
        2 if value == 0 => Ok(Color::Layer),
        _ => Err(bad),
    }
}

/// Prüft Gesamtgröße, Kennung, Version und Anzahl (gegen `max` und die vorhandenen Bytes) und
/// liefert den Leser hinter dem Kopf und die Anzahl; `min_item` ist die kleinste Größe eines
/// Eintrags.
fn check_header(
    bytes: &[u8],
    magic: [u8; 2],
    max: usize,
    min_item: usize,
) -> Result<(Reader<'_>, usize), DrawError> {
    if bytes.len() > MAX_CALL_BYTES {
        return Err(DrawError::TooLarge {
            len: bytes.len(),
            max: MAX_CALL_BYTES,
        });
    }
    let mut r = Reader { b: bytes, pos: 0 };
    if r.take(2)? != magic {
        return Err(DrawError::BadMagic);
    }
    let version = u16::from_le_bytes(r.take(2)?.try_into().unwrap());
    if version != FORMAT_VERSION {
        return Err(DrawError::BadVersion(version));
    }
    let count = r.u32()? as u64;
    let limit = max.min(r.left() / min_item);
    if count > limit as u64 {
        return Err(DrawError::TooMany { count, max: limit });
    }
    Ok((r, count as usize))
}

/// Darf ein Element der Art `kind` mit den Schaltern `flags` die Strichbreite `width` = 0 haben?
/// Nur eine Fläche (Art 5) mit Füll-Bit, ohne Bildschirmbreite und Strichelung, Breite genau +0.0.
fn zero_width_ok(width: f32, kind: u8, flags: u8) -> bool {
    width.to_bits() == 0 && kind == 5 && flags & 4 != 0 && flags & 3 == 0
}

fn read_element(r: &mut Reader) -> Result<Element, DrawError> {
    let id = r.u64()?;
    let kind = r.u8()?;
    if !(1..=7).contains(&kind) {
        return Err(DrawError::UnknownKind(kind));
    }
    let color = r.color()?;
    let width = r.f32()?;
    let flags = r.u8()?;
    if flags & !7 != 0 {
        return Err(DrawError::BadFlags(flags));
    }
    // Strichbreite > 0; 0 nur bei einer gefüllten Fläche ohne Umriss, und dann nur in einer
    // Kodierung: +0.0 (nicht -0.0), ohne Bildschirmbreite und ohne Strichelung.
    if !(width > 0.0 || zero_width_ok(width, kind, flags)) {
        return Err(DrawError::NotPositive);
    }
    let (fill_kind, fill_value) = r.color_raw()?;
    let fill = if flags & 4 != 0 {
        Some(color_of(fill_kind, fill_value)?)
    } else if (fill_kind, fill_value) != (0, 0) {
        return Err(DrawError::UnusedFill);
    } else {
        None
    };
    let style = Style {
        color,
        width,
        width_units: if flags & 1 != 0 {
            Units::Screen
        } else {
            Units::World
        },
        dashed: flags & 2 != 0,
        fill,
    };
    let geometry = match kind {
        1 => Geometry::Line {
            a: r.pt()?,
            b: r.pt()?,
        },
        2 => {
            let closed = r.bool()?;
            Geometry::Polyline {
                points: r.pts(2)?,
                closed,
            }
        }
        3 => Geometry::Arc {
            center: r.pt()?,
            radius: r.radius()?,
            start_deg: r.f64()?,
            end_deg: r.f64()?,
        },
        4 => Geometry::Circle {
            center: r.pt()?,
            radius: r.radius()?,
        },
        5 => {
            let rings = r.u32()? as usize;
            if rings == 0 {
                return Err(DrawError::TooFewPoints);
            }
            // jeder Ring braucht mindestens 4 + 3 * 16 Bytes
            if rings.checked_mul(52).is_none_or(|need| need > r.left()) {
                return Err(DrawError::Truncated);
            }
            let outer = r.pts(3)?;
            let mut holes = Vec::with_capacity(rings - 1);
            for _ in 1..rings {
                holes.push(r.pts(3)?);
            }
            Geometry::Area { outer, holes }
        }
        6 => {
            let at = r.pt()?;
            let height = r.positive_f32()?;
            let height_units = if r.bool()? {
                Units::Screen
            } else {
                Units::World
            };
            let a = r.u8()?;
            let align = *ALIGNS.get(a as usize).ok_or(DrawError::UnknownKind(a))?;
            let rotation_deg = r.f32()?;
            let text = r.string(MAX_TEXT_BYTES)?;
            Geometry::Text {
                at,
                text,
                height,
                height_units,
                align,
                rotation_deg,
            }
        }
        _ => {
            let path = r.string(MAX_PATH_BYTES)?;
            Geometry::Image {
                path,
                min: r.pt()?,
                size: r.positive_pt()?,
            }
        }
    };
    Ok(Element {
        id,
        style,
        geometry,
    })
}

/// Höchstens so viele Elemente reserviert [`read_elements`] im Voraus.
const RESERVE_ELEMENTS: usize = 4096;

/// Liest Elemente; `max` ist die Obergrenze für die Anzahl.
pub fn read_elements(bytes: &[u8], max: usize) -> Result<Vec<Element>, DrawError> {
    let (mut r, count) = check_header(bytes, MAGIC_ELEMENTS, max, MIN_ELEMENT_BYTES)?;
    // Ein Element im Speicher ist größer als seine kleinste Kodierung (48 Bytes): nicht schon
    // vor dem Lesen für die angegebene Anzahl reservieren, sonst kosten 16 MiB Unsinn ein
    // Vielfaches davon, bevor der erste Fehler auffällt.
    let mut out = Vec::with_capacity(count.min(RESERVE_ELEMENTS));
    for _ in 0..count {
        out.push(read_element(&mut r)?);
    }
    if r.left() != 0 {
        return Err(DrawError::TrailingBytes);
    }
    Ok(out)
}

/// Liest eine Kennungsliste.
pub fn read_ids(bytes: &[u8], max: usize) -> Result<Vec<u64>, DrawError> {
    let (mut r, count) = check_header(bytes, MAGIC_IDS, max, 8)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(r.u64()?);
    }
    if r.left() != 0 {
        return Err(DrawError::TrailingBytes);
    }
    Ok(out)
}

/// Liest eine Punktliste.
pub fn read_points(bytes: &[u8], max: usize) -> Result<Vec<[f64; 2]>, DrawError> {
    let (mut r, count) = check_header(bytes, MAGIC_POINTS, max, 16)?;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        out.push(r.pt()?);
    }
    if r.left() != 0 {
        return Err(DrawError::TrailingBytes);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const STYLE_AT: usize = HEADER + 8 + 1; // Beginn des Stils im ersten Element
    const GEO_AT: usize = STYLE_AT + 15; // Beginn der Geometrie

    fn style(color: Color) -> Style {
        Style {
            color,
            width: 1.5,
            width_units: Units::Screen,
            dashed: true,
            fill: Some(Color::Rgba([1, 2, 3, 4])),
        }
    }

    fn el(id: u64, color: Color, geometry: Geometry) -> Element {
        Element {
            id,
            style: style(color),
            geometry,
        }
    }

    fn alle_arten() -> Vec<Element> {
        vec![
            el(
                1,
                Color::Role(ColorRole::Error),
                Geometry::Line {
                    a: [0.0, 1.0],
                    b: [2.0, 3.0],
                },
            ),
            el(
                2,
                Color::Rgba([9, 8, 7, 6]),
                Geometry::Polyline {
                    points: vec![[0.0, 0.0], [1.0, 1.0], [2.0, 0.5]],
                    closed: true,
                },
            ),
            el(
                3,
                Color::Layer,
                Geometry::Arc {
                    center: [1.0, 1.0],
                    radius: 2.0,
                    start_deg: 10.0,
                    end_deg: 200.0,
                },
            ),
            el(
                4,
                Color::Role(ColorRole::Grid),
                Geometry::Circle {
                    center: [-1.0, 2.0],
                    radius: 3.5,
                },
            ),
            Element {
                id: 5,
                style: Style {
                    color: Color::Role(ColorRole::Muted),
                    width: 0.0,
                    width_units: Units::World,
                    dashed: false,
                    fill: Some(Color::Role(ColorRole::Muted)),
                },
                geometry: Geometry::Area {
                    outer: vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0]],
                    holes: vec![vec![[1.0, 1.0], [2.0, 1.0], [2.0, 2.0]]],
                },
            },
            el(
                6,
                Color::Role(ColorRole::Foreground),
                Geometry::Text {
                    at: [5.0, 5.0],
                    text: "Grüße ☃".into(),
                    height: 3.0,
                    height_units: Units::Screen,
                    align: Align::BottomRight,
                    rotation_deg: 45.0,
                },
            ),
            el(
                7,
                Color::Role(ColorRole::Highlight),
                Geometry::Image {
                    path: "bild/a.png".into(),
                    min: [0.0, 0.0],
                    size: [4.0, 2.0],
                },
            ),
        ]
    }

    fn kreis_roh() -> Vec<u8> {
        Writer::from(&[el(
            1,
            Color::Layer,
            Geometry::Circle {
                center: [0.0, 0.0],
                radius: 1.0,
            },
        )])
        .finish()
    }

    /// Wie `Writer::from(..).finish()`, aber ohne die Prüfung von `push` (für absichtlich
    /// ungültige Elemente).
    fn roh(els: &[Element]) -> Vec<u8> {
        let mut out = Vec::new();
        put_header(&mut out, MAGIC_ELEMENTS, els.len() as u32);
        for e in els {
            encode(&mut out, e);
        }
        out
    }

    fn polylinie(n: usize) -> Vec<u8> {
        let points = (0..n).map(|i| [i as f64, 0.0]).collect();
        roh(&[el(
            1,
            Color::Layer,
            Geometry::Polyline {
                points,
                closed: false,
            },
        )])
    }

    fn text_von(n: usize) -> Vec<u8> {
        roh(&[el(
            1,
            Color::Layer,
            Geometry::Text {
                at: [0.0, 0.0],
                text: "a".repeat(n),
                height: 1.0,
                height_units: Units::World,
                align: Align::Center,
                rotation_deg: 0.0,
            },
        )])
    }

    #[test]
    fn roundtrip_every_kind() {
        let els = alle_arten();
        assert_eq!(
            read_elements(&Writer::from(&els).finish(), 100).unwrap(),
            els
        );
    }

    #[test]
    fn smallest_element_is_min_element_bytes() {
        assert_eq!(kreis_roh().len() - HEADER, MIN_ELEMENT_BYTES);
    }

    #[test]
    fn header_count_is_checked_before_alloc() {
        let mut b = Writer::new().finish();
        b[4..8].copy_from_slice(&10_000_000u32.to_le_bytes());
        assert!(matches!(
            read_elements(&b, MAX_WORKSPACE_ELEMENTS),
            Err(DrawError::TooMany { .. })
        ));
        b.extend([0u8; 64]); // 64 Bytes können höchstens 1 Element sein
        assert!(matches!(
            read_elements(&b, MAX_WORKSPACE_ELEMENTS),
            Err(DrawError::TooMany { .. })
        ));
    }

    #[test]
    fn inner_lengths_bounded() {
        let mut b = polylinie(2);
        let n_at = GEO_AT + 1;
        b[n_at..n_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(read_elements(&b, 10), Err(DrawError::Truncated));
        // Ringzahl einer Fläche
        let mut a = Writer::from(&[alle_arten()[4].clone()]).finish();
        a[GEO_AT..GEO_AT + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(read_elements(&a, 10), Err(DrawError::Truncated));
        // Textlänge
        let mut t = text_von(3);
        let l_at = GEO_AT + 16 + 4 + 1 + 1 + 4;
        t[l_at..l_at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(read_elements(&t, 10), Err(DrawError::TextTooLong));
    }

    #[test]
    fn too_large_call() {
        assert!(matches!(
            read_elements(&vec![0; MAX_CALL_BYTES + 1], 1),
            Err(DrawError::TooLarge { .. })
        ));
    }

    #[test]
    fn rejects_bad_values() {
        let radius_at = GEO_AT + 16;
        let mut nan = kreis_roh();
        nan[radius_at..radius_at + 8].copy_from_slice(&f64::NAN.to_le_bytes());
        let mut art = kreis_roh();
        art[HEADER + 8] = 99;
        let mut null_radius = kreis_roh();
        null_radius[radius_at..radius_at + 8].copy_from_slice(&0.0f64.to_le_bytes());
        let mut rest = kreis_roh();
        rest.push(0);
        let mut ver = kreis_roh();
        ver[2..4].copy_from_slice(&2u16.to_le_bytes());
        let mut magic = kreis_roh();
        magic[..2].copy_from_slice(b"PI");
        let mut farbe = kreis_roh();
        farbe[STYLE_AT] = 7;
        let mut rolle = kreis_roh();
        rolle[STYLE_AT] = 0;
        rolle[STYLE_AT + 1] = 7;
        let mut utf8 = text_von(2);
        let l = utf8.len();
        utf8[l - 2] = 0xff;
        let mut ausricht = text_von(1);
        ausricht[GEO_AT + 16 + 4 + 1] = 9;
        let mut ein_punkt = polylinie(2);
        let n_at = GEO_AT + 1;
        ein_punkt[n_at..n_at + 4].copy_from_slice(&1u32.to_le_bytes());
        let cases = [
            (nan, DrawError::NotFinite),
            (art, DrawError::UnknownKind(99)),
            (null_radius, DrawError::NotPositive),
            (text_von(MAX_TEXT_BYTES + 1), DrawError::TextTooLong),
            (rest, DrawError::TrailingBytes),
            (ver, DrawError::BadVersion(2)),
            (magic, DrawError::BadMagic),
            (farbe, DrawError::BadColor { kind: 7, value: 0 }),
            (rolle, DrawError::BadColor { kind: 0, value: 7 }),
            (utf8, DrawError::BadUtf8),
            (ausricht, DrawError::UnknownKind(9)),
            (ein_punkt, DrawError::TooFewPoints),
        ];
        for (b, e) in cases {
            assert_eq!(read_elements(&b, 100), Err(e));
        }
    }

    fn bild() -> Vec<u8> {
        Writer::from(&[el(
            1,
            Color::Layer,
            Geometry::Image {
                path: "a.png".into(),
                min: [0.0, 0.0],
                size: [2.0, 1.0],
            },
        )])
        .finish()
    }

    /// Setzt ein `f32` an `at`.
    fn mit_f32(mut b: Vec<u8>, at: usize, v: f32) -> Vec<u8> {
        b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        b
    }

    /// Die strengen Regeln von 0.3: eine Kodierung je Wert, Größen größer als 0.
    #[test]
    fn rejects_non_canonical_and_non_positive() {
        let width_at = STYLE_AT + 5;
        let flags_at = STYLE_AT + 9;
        let fill_at = STYLE_AT + 10;
        // Die ganze Rolle steht in der Meldung, nicht nur ihr unteres Byte.
        let mut rolle = kreis_roh();
        rolle[STYLE_AT] = 0;
        rolle[STYLE_AT + 1..STYLE_AT + 5].copy_from_slice(&0x0100_0007u32.to_le_bytes());
        // Die Farbe der Ebene hat den Wert 0.
        let mut ebene = kreis_roh();
        ebene[STYLE_AT + 1] = 1;
        let mut bits = kreis_roh();
        bits[flags_at] |= 8;
        // Füll-Bit aus, aber Bytes einer Füllfarbe stehen da.
        let mut fuellung = kreis_roh();
        fuellung[flags_at] &= !4;
        let mut geschlossen = polylinie(2);
        geschlossen[GEO_AT] = 2;
        let mut einheit = text_von(1);
        einheit[GEO_AT + 16 + 4] = 2;
        let mut bild_null = bild();
        let size_at = GEO_AT + 4 + 5 + 16;
        bild_null[size_at..size_at + 8].copy_from_slice(&0.0f64.to_le_bytes());
        let mut bild_neg = bild();
        bild_neg[size_at + 8..size_at + 16].copy_from_slice(&(-1.0f64).to_le_bytes());
        let cases = [
            (
                rolle,
                DrawError::BadColor {
                    kind: 0,
                    value: 0x0100_0007,
                },
            ),
            (ebene, DrawError::BadColor { kind: 2, value: 1 }),
            (bits, DrawError::BadFlags(15)),
            (fuellung, DrawError::UnusedFill),
            (geschlossen, DrawError::BadFlags(2)),
            (einheit, DrawError::BadFlags(2)),
            (mit_f32(kreis_roh(), width_at, 0.0), DrawError::NotPositive),
            (mit_f32(kreis_roh(), width_at, -1.0), DrawError::NotPositive),
            (
                mit_f32(kreis_roh(), width_at, f32::NAN),
                DrawError::NotFinite,
            ),
            (
                mit_f32(text_von(1), GEO_AT + 16, 0.0),
                DrawError::NotPositive,
            ),
            (
                mit_f32(text_von(1), GEO_AT + 16, f32::NAN),
                DrawError::NotFinite,
            ),
            (bild_null, DrawError::NotPositive),
            (bild_neg, DrawError::NotPositive),
        ];
        for (b, e) in cases {
            assert_eq!(read_elements(&b, 100), Err(e.clone()), "{e}");
        }
        // Gültig: Füll-Bit aus mit Nullbytes (so schreibt es der Writer), Fläche mit Breite 0.
        let mut ohne = kreis_roh();
        ohne[flags_at] &= !4;
        ohne[fill_at..fill_at + 5].fill(0);
        assert_eq!(read_elements(&ohne, 100).unwrap()[0].style.fill, None);
        let flaeche = gefuellt();
        let b = Writer::from(std::slice::from_ref(&flaeche)).finish();
        assert_eq!(read_elements(&b, 100), Ok(vec![flaeche]));
    }

    /// Gefüllte Fläche ohne Umriss (Strichbreite 0, Weltbreite, nicht gestrichelt).
    fn gefuellt() -> Element {
        Element {
            id: 1,
            style: Style {
                width: 0.0,
                width_units: Units::World,
                dashed: false,
                ..style(Color::Layer)
            },
            geometry: Geometry::Area {
                outer: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
                holes: Vec::new(),
            },
        }
    }

    /// Strichbreite 0 hat genau eine Kodierung: +0.0 bei einer gefüllten Fläche ohne
    /// Bildschirmbreite und Strichelung; -0.0 gilt nirgends; Radien ≤ 0 sind „nicht größer als 0“.
    #[test]
    fn zero_width_has_one_encoding() {
        let width_at = STYLE_AT + 5;
        let flags_at = STYLE_AT + 9;
        let gut = Writer::from(&[gefuellt()]).finish();
        assert!(read_elements(&gut, 1).is_ok());
        let mut minus = gut.clone();
        minus[width_at..width_at + 4].copy_from_slice(&(-0.0f32).to_le_bytes());
        let mut ohne_fuellung = gut.clone();
        ohne_fuellung[flags_at] &= !4;
        ohne_fuellung[STYLE_AT + 10..STYLE_AT + 15].fill(0);
        let mut bildschirm = gut.clone();
        bildschirm[flags_at] |= 1;
        let mut gestrichelt = gut.clone();
        gestrichelt[flags_at] |= 2;
        let kreis_minus = mit_f32(kreis_roh(), width_at, -0.0);
        for (name, b) in [
            ("-0.0", minus),
            ("ohne Füll-Bit", ohne_fuellung),
            ("Bildschirmbreite", bildschirm),
            ("gestrichelt", gestrichelt),
            ("Kreis -0.0", kreis_minus),
        ] {
            assert_eq!(read_elements(&b, 1), Err(DrawError::NotPositive), "{name}");
        }
        // Radius -0.0 und negativ: wie Breiten „nicht größer als 0“.
        let radius_at = GEO_AT + 16;
        for r in [-0.0f64, -1.0] {
            let mut b = kreis_roh();
            b[radius_at..radius_at + 8].copy_from_slice(&r.to_le_bytes());
            assert_eq!(read_elements(&b, 1), Err(DrawError::NotPositive), "{r}");
        }
    }

    /// `Writer::check` prüft wie der Leser; `push` lässt gültige Elemente durch.
    #[test]
    fn writer_check_follows_the_reader() {
        for e in alle_arten() {
            assert_eq!(Writer::check(&e), Ok(()), "{e:?}");
        }
        let schlecht = |f: &dyn Fn(&mut Element)| {
            let mut e = gefuellt();
            f(&mut e);
            Writer::check(&e)
        };
        assert_eq!(
            schlecht(&|e| e.style.fill = None),
            Err(DrawError::NotPositive)
        );
        assert_eq!(
            schlecht(&|e| e.style.width = -0.0),
            Err(DrawError::NotPositive)
        );
        assert_eq!(
            schlecht(&|e| e.style.width = f32::NAN),
            Err(DrawError::NotFinite)
        );
        assert_eq!(
            schlecht(&|e| {
                e.style.width = 1.0;
                e.geometry = Geometry::Circle {
                    center: [0.0, 0.0],
                    radius: 0.0,
                };
            }),
            Err(DrawError::NotPositive)
        );
        assert_eq!(
            schlecht(&|e| {
                e.style.width = 1.0;
                e.geometry = Geometry::Polyline {
                    points: vec![[0.0, 0.0]],
                    closed: false,
                };
            }),
            Err(DrawError::TooFewPoints)
        );
    }

    /// In Debug-Builds schlägt `push` bei einem ungültigen Element an.
    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "rules of the reader")]
    fn writer_push_asserts_in_debug() {
        let mut e = gefuellt();
        e.style.fill = None;
        Writer::new().push(&e);
    }

    #[test]
    fn text_at_the_limit_is_fine() {
        let b = text_von(MAX_TEXT_BYTES);
        assert_eq!(read_elements(&b, 1).unwrap().len(), 1);
    }

    #[test]
    fn every_prefix_fails_cleanly() {
        let b = Writer::from(&alle_arten()).finish();
        for n in 0..b.len() {
            assert!(read_elements(&b[..n], 100).is_err(), "Präfix {n}");
        }
    }

    #[test]
    fn ids_and_points_roundtrip() {
        assert_eq!(
            read_ids(&write_ids(&[1, 2, u64::MAX]), 3).unwrap(),
            [1, 2, u64::MAX]
        );
        assert!(read_ids(&write_ids(&[1, 2]), 1).is_err());
        assert_eq!(
            read_points(&write_points(&[[0.5, -1.0]]), 1).unwrap(),
            [[0.5, -1.0]]
        );
        let mut b = write_ids(&[1]);
        b.push(0);
        assert_eq!(read_ids(&b, 5), Err(DrawError::TrailingBytes));
        assert_eq!(read_ids(&write_points(&[]), 5), Err(DrawError::BadMagic));
        assert_eq!(
            read_points(&write_points(&[[0.0, f64::INFINITY]]), 5),
            Err(DrawError::NotFinite)
        );
    }

    #[test]
    fn bounds_cover_the_shapes() {
        let els = alle_arten();
        assert_eq!(els[0].bounds(), [[0.0, 1.0], [2.0, 3.0]]);
        assert_eq!(els[3].bounds(), [[-4.5, -1.5], [2.5, 5.5]]);
        // Bogen 10..200 Grad enthält die Achsenpunkte 90 und 180
        let b = els[2].bounds();
        assert!((b[1][1] - 3.0).abs() < 1e-9 && (b[0][0] + 1.0).abs() < 1e-9);
        assert_eq!(els[5].bounds(), [[5.0, 5.0], [5.0, 5.0]]);
        assert_eq!(els[6].bounds(), [[0.0, 0.0], [4.0, 2.0]]);
    }

    #[test]
    fn arc_bounds_full_circle_and_empty() {
        let arc = |start_deg: f64, end_deg: f64| {
            let e = el(
                1,
                Color::Layer,
                Geometry::Arc {
                    center: [0.0, 0.0],
                    radius: 1.0,
                    start_deg,
                    end_deg,
                },
            );
            let b = e.bounds();
            [b[0][0], b[0][1], b[1][0], b[1][1]]
        };
        let close = |a: [f64; 4], w: [f64; 4]| a.iter().zip(w).all(|(x, y)| (x - y).abs() < 1e-9);
        let full = [-1.0, -1.0, 1.0, 1.0];
        assert!(close(arc(0.0, 360.0), full));
        assert!(close(arc(90.0, 450.0), full));
        assert!(close(arc(-180.0, 180.0), full));
        assert!(close(
            arc(30.0, 30.0),
            [0.866_025_403_784_438_6, 0.5, 0.866_025_403_784_438_6, 0.5]
        ));
    }
}
