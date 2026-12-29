//! Freie Texte auf dem Blatt (O-A9): ein Textfeld mit fester Breite, in dem der Text umbricht.

use crate::annotate::{Mark, MarkKind, TextAnchor, text_width};
use crate::model::Drawing;
use planora_math::DVec2;

/// Höchstzahl der freien Texte einer Zeichnung.
pub const MAX_TEXTS: usize = 500;
/// Höchstzahl der Zeichen eines Textes.
pub const MAX_SHEET_TEXT_CHARS: usize = 2000;
/// Zeilenabstand als Vielfaches der Schrifthöhe.
const LINE_SPACING: f64 = 1.5;
/// Kleinste und größte Schrifthöhe (mm).
pub const TEXT_HEIGHTS: (f64, f64) = (1.0, 100.0);
/// Kleinste Breite eines Textfelds (mm).
pub const MIN_TEXT_BOX_MM: f64 = 5.0;
/// Schrifthöhe eines neuen Textes (mm).
pub const DEFAULT_TEXT_HEIGHT: f64 = 3.5;

/// Kennung eines freien Textes innerhalb einer Zeichnung.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TextId(pub u64);

/// Ausrichtung der Zeilen im Textfeld.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
}

/// Ein freier Text: Textfeld ab der oberen linken Ecke `pos`, `width` breit (Blatt-mm).
#[derive(Clone, Debug, PartialEq)]
pub struct SheetText {
    pub id: TextId,
    pub pos: DVec2,
    pub width: f64,
    pub text: String,
    pub height: f64,
    pub align: TextAlign,
}

impl SheetText {
    /// Die Zeilen nach dem Umbruch: an Leerzeichen, zu lange Wörter mitten im Wort,
    /// spätestens dort, wo DXF keine längere Zeile mehr fasst. Eigene Zeilenwechsel bleiben.
    pub fn lines(&self) -> Vec<String> {
        let fits =
            |s: &str| text_width(s, self.height) <= self.width && crate::dxf::dxf_text_fits(s);
        let mut out = Vec::new();
        for paragraph in self.text.lines() {
            let mut line = String::new();
            for word in paragraph.split(' ') {
                let joined = if line.is_empty() {
                    word.to_string()
                } else {
                    format!("{line} {word}")
                };
                if fits(&joined) {
                    line = joined;
                    continue;
                }
                if !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                }
                for c in word.chars() {
                    line.push(c);
                    if !fits(&line) && line.chars().count() > 1 {
                        line.pop();
                        out.push(std::mem::replace(&mut line, c.to_string()));
                    }
                }
            }
            out.push(line);
        }
        out
    }

    /// Höhe des Textfelds: so viele Zeilen, wie der Text hat (mindestens eine).
    pub fn box_height(&self) -> f64 {
        let n = self.lines().len().max(1);
        self.height * (1.0 + LINE_SPACING * (n - 1) as f64) + 2.0 * self.margin()
    }

    /// Abstand der Schrift vom oberen und unteren Rand des Felds.
    fn margin(&self) -> f64 {
        0.25 * self.height
    }

    /// Textfeld auf dem Blatt: linke untere und rechte obere Ecke.
    pub fn bounds(&self) -> (DVec2, DVec2) {
        (
            self.pos - DVec2::new(0.0, self.box_height()),
            self.pos + DVec2::new(self.width, 0.0),
        )
    }

    /// Die Zeilen als Markierungen des Blatts.
    pub fn marks(&self) -> Vec<Mark> {
        let (dx, anchor) = match self.align {
            TextAlign::Left => (0.0, TextAnchor::Start),
            TextAlign::Center => (self.width / 2.0, TextAnchor::Middle),
            TextAlign::Right => (self.width, TextAnchor::End),
        };
        let first = self.pos.y - self.margin() - self.height;
        self.lines()
            .into_iter()
            .enumerate()
            .filter(|(_, t)| !t.trim().is_empty())
            .map(|(i, text)| Mark::Text {
                pos: DVec2::new(
                    self.pos.x + dx,
                    first - i as f64 * LINE_SPACING * self.height,
                ),
                height: self.height,
                angle: 0.0,
                anchor,
                text,
                kind: MarkKind::Note,
                fit_width: Some(self.width),
            })
            .collect()
    }

    /// Gültige Lage, Größe und Länge?
    pub fn is_valid(&self) -> bool {
        let n = self.text.chars().count();
        let ok = |x: f64| x.is_finite() && x.abs() <= 1.0e5;
        !self.text.trim().is_empty()
            && n <= MAX_SHEET_TEXT_CHARS
            && !self.text.chars().any(|c| c.is_control() && c != '\n')
            && ok(self.pos.x)
            && ok(self.pos.y)
            && ok(self.width)
            && self.width >= MIN_TEXT_BOX_MM
            && (TEXT_HEIGHTS.0..=TEXT_HEIGHTS.1).contains(&self.height)
    }
}

impl Drawing {
    /// Fügt einen Text hinzu; seine Kennung wird ersetzt und zurückgegeben.
    pub fn add_text(&mut self, mut t: SheetText) -> TextId {
        t.id = TextId(self.next_text);
        self.next_text += 1;
        let id = t.id;
        self.texts.push(t);
        id
    }

    /// Sucht einen Text.
    pub fn sheet_text(&self, id: TextId) -> Option<&SheetText> {
        self.texts.iter().find(|t| t.id == id)
    }

    /// Entfernt einen Text; `false`, wenn es die Kennung nicht gibt.
    pub fn remove_text(&mut self, id: TextId) -> bool {
        let before = self.texts.len();
        self.texts.retain(|t| t.id != id);
        self.texts.len() != before
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str, width: f64) -> SheetText {
        SheetText {
            id: TextId(1),
            pos: DVec2::new(10.0, 100.0),
            width,
            text: s.into(),
            height: 4.0,
            align: TextAlign::Left,
        }
    }

    #[test]
    fn lines_break_at_spaces_and_inside_long_words() {
        let w = text_width("12345678", 4.0);
        let t = text("eins zwei drei\n\nDonaudampfschiff", w);
        assert_eq!(
            t.lines(),
            ["eins", "zwei", "drei", "", "Donaudam", "pfschiff"]
        );
        assert_eq!(text("eins zwei", 100.0).lines(), ["eins zwei"]);
        let long = text(&"x".repeat(450), 1.0e4).lines();
        assert_eq!(long.iter().map(String::len).collect::<Vec<_>>(), [255, 195]);
    }

    #[test]
    fn marks_stay_in_the_box() {
        for align in [TextAlign::Left, TextAlign::Center, TextAlign::Right] {
            let t = SheetText {
                align,
                ..text("eins zwei drei\n\nvier", 20.0)
            };
            let (lo, hi) = t.bounds();
            let marks = t.marks();
            assert_eq!(
                marks.len(),
                t.lines().len() - 1,
                "leere Zeile ohne Markierung"
            );
            for m in marks {
                let Mark::Text { pos, height, .. } = m else {
                    panic!("{m:?}");
                };
                assert!(pos.y > lo.y && pos.y + height < hi.y);
                assert!((lo.x..=hi.x).contains(&pos.x));
            }
        }
    }

    #[test]
    fn broken_texts_are_not_valid() {
        assert!(text("a", 20.0).is_valid());
        assert!(!text(" \n", 20.0).is_valid());
        assert!(!text("a\u{7}", 20.0).is_valid());
        assert!(!text("a", 1.0).is_valid());
        assert!(!text("a", f64::NAN).is_valid());
        assert!(!text(&"a".repeat(MAX_SHEET_TEXT_CHARS + 1), 20.0).is_valid());
    }
}
