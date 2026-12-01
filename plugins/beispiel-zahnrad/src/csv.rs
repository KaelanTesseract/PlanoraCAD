//! Die Zahnradliste: eine CSV-Datei, ein Zahnrad je Zeile.
//!
//! ```text
//! modul;zaehne;dicke;x;y
//! 2;20;10;0;0
//! 2;24;10;44;0
//! ```
//!
//! - Spalten: Modul (mm), Zähne, Dicke (mm), Mitte x und y (mm) in der XY-Ebene.
//! - Trenner `;` oder `,` (je Zeile: steht ein `;` in ihr, gilt `;`); bei `;` darf das Komma das
//!   Dezimalzeichen sein (`2,5;20;10;0;0`), bei `,` nur der Punkt.
//! - Eine Kopfzeile ist erlaubt: die erste nicht leere Zeile, in der keine Spalte eine Zahl ist.
//! - Leere Zeilen und Zeilen mit `#` am Anfang zählen mit, werden aber übersprungen.
//! - Höchstens [`MAX_RAEDER`] Zahnräder.
//!
//! Gelesen wird in Stücken ([`Leser::stueck`]): Eine Zeile darf über eine Stückgrenze reichen,
//! ausgewertet werden nur ganze Zeilen. Ein Fehler nennt die Zeilennummer (ab 1, mit Kopfzeile,
//! leeren und Kommentarzeilen gezählt), unter der er in der Datei steht.

use crate::Werte;
use planora_plugin::tr;

/// Mehr Zahnräder passen nicht in einen Schritt: so viele Änderungen an Körpern erlaubt das
/// Programm je Schritt (`max-body-ops`).
pub const MAX_RAEDER: usize = 1000;
/// Längere Zeilen (in Zeichen, ohne Zeilenende) sind kein Zahnrad (und schützen vor Dateien ohne
/// Zeilenumbruch).
const MAX_ZEILE: usize = 4096;
/// Spalten einer Zeile.
const SPALTEN: usize = 5;

/// Ein Zahnrad der Liste.
#[derive(Clone, Debug, PartialEq)]
pub struct Rad {
    /// Modul in mm.
    pub modul: f64,
    pub zaehne: u32,
    /// Dicke in mm.
    pub dicke: f64,
    /// Mitte in der Ebene (mm).
    pub x: f64,
    pub y: f64,
}

/// Was an einer Zeile nicht stimmt.
#[derive(Clone, Debug, PartialEq)]
pub enum Art {
    /// Die Zeile hat nicht fünf Spalten (so viele hat sie).
    Spalten(usize),
    /// Die Spalte (ab 1) ist keine Zahl.
    Zahl(usize),
    /// Ein Wert außerhalb der Grenzen (Schlüssel der Meldung wie bei den Dialogwerten).
    Wert(&'static str),
    /// Mehr als [`MAX_RAEDER`] Zahnräder.
    ZuViele,
    /// Die Zeile ist länger als [`MAX_ZEILE`] Zeichen.
    ZuLang,
}

/// Ein Fehler in der Zeile `zeile` (ab 1).
#[derive(Clone, Debug, PartialEq)]
pub struct Fehler {
    pub zeile: usize,
    pub art: Art,
}

impl Fehler {
    /// Die Meldung für den Nutzer, mit der Zeilennummer. Braucht den Übersetzer (`tr!`).
    pub fn text(&self) -> String {
        let grund = match &self.art {
            Art::Spalten(n) => tr!("satz-grund-spalten", anzahl = n),
            Art::Zahl(s) => tr!("satz-grund-zahl", spalte = s),
            Art::Wert(key) => tr!(key),
            Art::ZuViele => tr!("satz-grund-zu-viele", max = MAX_RAEDER),
            Art::ZuLang => tr!("satz-grund-zu-lang", max = MAX_ZEILE),
        };
        tr!("satz-fehler-zeile", zeile = self.zeile, grund = grund)
    }
}

/// Liest die Liste Stück für Stück.
#[derive(Default)]
pub struct Leser {
    /// Der Anfang einer Zeile, deren Ende noch nicht da ist.
    rest: Vec<u8>,
    /// So viele Bytes des Rests hat die Suche nach dem Zeilenumbruch schon gesehen.
    gescannt: usize,
    /// Die Nummer der letzten ganz gelesenen Zeile.
    zeile: usize,
    /// Hat die Liste schon eine Zeile mit Inhalt gehabt (danach ist keine Kopfzeile mehr möglich)?
    inhalt: bool,
    raeder: Vec<Rad>,
}

impl Leser {
    pub fn new() -> Leser {
        Leser::default()
    }

    /// Das nächste Stück der Datei. Die ganzen Zeilen darin werden ausgewertet; der Rest wartet
    /// auf das nächste Stück. Der erste Fehler beendet das Lesen.
    pub fn stueck(&mut self, bytes: &[u8]) -> Result<(), Fehler> {
        self.rest.extend_from_slice(bytes);
        let puffer = std::mem::take(&mut self.rest);
        // Ein Lesezeiger statt `drain` je Zeile: der Aufwand wächst nur mit der Länge des Stücks.
        // Im Rest vor `gescannt` steht kein Zeilenumbruch, dort muss nicht noch einmal gesucht werden.
        let (mut start, mut suche) = (0, self.gescannt.min(puffer.len()));
        while let Some(p) = puffer[suche..].iter().position(|b| *b == b'\n') {
            let ende = suche + p;
            self.zeile += 1;
            // Jede Zeile gleich lang begrenzt, gleich wo die Stückgrenze liegt.
            if zu_lang(&puffer[start..ende]) {
                return Err(Fehler {
                    zeile: self.zeile,
                    art: Art::ZuLang,
                });
            }
            self.auswerten(&puffer[start..ende])?;
            start = ende + 1;
            suche = start;
        }
        if zu_lang(&puffer[start..]) {
            return Err(Fehler {
                zeile: self.zeile + 1,
                art: Art::ZuLang,
            });
        }
        self.rest = puffer[start..].to_vec();
        self.gescannt = self.rest.len();
        Ok(())
    }

    /// Das Ende der Datei: die letzte Zeile ohne Zeilenumbruch, dann die Zahnräder.
    pub fn ende(mut self) -> Result<Vec<Rad>, Fehler> {
        if !self.rest.is_empty() {
            let zeile = std::mem::take(&mut self.rest);
            self.zeile += 1;
            self.auswerten(&zeile)?;
        }
        Ok(self.raeder)
    }

    /// Eine ganze Zeile (ohne Zeilenumbruch).
    fn auswerten(&mut self, bytes: &[u8]) -> Result<(), Fehler> {
        let fehler = |art| Fehler {
            zeile: self.zeile,
            art,
        };
        let text = String::from_utf8_lossy(bytes);
        // Die Marke der Reihenfolge der Bytes (UTF-8) am Anfang der Datei.
        let text = if self.zeile == 1 {
            text.trim_start_matches('\u{feff}')
        } else {
            &text
        };
        let text = text.trim();
        if text.is_empty() || text.starts_with('#') {
            return Ok(());
        }
        let erste_inhaltszeile = !self.inhalt;
        self.inhalt = true;
        let trenner = if text.contains(';') { ';' } else { ',' };
        // Bei `;` darf das Komma das Dezimalzeichen sein.
        let zellen: Vec<String> = text
            .split(trenner)
            .map(|z| {
                let z = z.trim();
                if trenner == ';' {
                    z.replace(',', ".")
                } else {
                    z.to_string()
                }
            })
            .collect();
        if erste_inhaltszeile && zellen.iter().all(|z| z.parse::<f64>().is_err()) {
            return Ok(()); // Kopfzeile
        }
        if zellen.len() != SPALTEN {
            return Err(fehler(Art::Spalten(zellen.len())));
        }
        let mut zahlen = [0.0f64; SPALTEN];
        for (i, z) in zellen.iter().enumerate() {
            zahlen[i] = z
                .parse::<f64>()
                .ok()
                .filter(|x| x.is_finite())
                .ok_or_else(|| fehler(Art::Zahl(i + 1)))?;
        }
        let [modul, zaehne, dicke, x, y] = zahlen;
        // Nur ganze Zahlen im Bereich; alles andere meldet `Werte::pruefen` als falsche Zähne.
        let zaehne = if zaehne.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&zaehne) {
            zaehne as u32
        } else {
            0
        };
        let rad = Rad {
            modul,
            zaehne,
            dicke,
            x,
            y,
        };
        if let Err(key) = Werte::von(&rad).pruefen() {
            return Err(fehler(Art::Wert(key)));
        }
        if self.raeder.len() >= MAX_RAEDER {
            return Err(fehler(Art::ZuViele));
        }
        self.raeder.push(rad);
        Ok(())
    }
}

/// Ist die Zeile (ohne `\n`) länger als [`MAX_ZEILE`] Zeichen? Gezählt werden Zeichen wie in
/// der Meldung, nicht Bytes: jedes Byte, das kein Folgebyte von UTF-8 ist (bei gültigem UTF-8 so
/// viele wie `chars().count()`; ein Zeichen über einer Stückgrenze zählt einmal). Ein `\r` am Ende
/// gehört zum Zeilenende (CRLF) und zählt nicht mit.
fn zu_lang(zeile: &[u8]) -> bool {
    // Schnell: Bytes sind nie weniger als Zeichen.
    if zeile.len() <= MAX_ZEILE {
        return false;
    }
    let zeile = zeile.strip_suffix(b"\r").unwrap_or(zeile);
    zeile.iter().filter(|b| (**b & 0xC0) != 0x80).count() > MAX_ZEILE
}

/// Die ganze Liste aus einem Text.
pub fn parse(text: &str) -> Result<Vec<Rad>, Fehler> {
    let mut leser = Leser::new();
    leser.stueck(text.as_bytes())?;
    leser.ende()
}

/// Die Zahnräder als Ergebnis des Jobs: je Rad fünf f64 (Little Endian).
pub fn kodieren(raeder: &[Rad]) -> Vec<u8> {
    raeder
        .iter()
        .flat_map(|r| [r.modul, f64::from(r.zaehne), r.dicke, r.x, r.y])
        .flat_map(f64::to_le_bytes)
        .collect()
}

/// Umkehrung von [`kodieren`]; ein Rest unter 40 Bytes fällt weg.
pub fn dekodieren(bytes: &[u8]) -> Vec<Rad> {
    bytes
        .as_chunks::<{ SPALTEN * 8 }>()
        .0
        .iter()
        .map(|c| {
            let z = |i: usize| f64::from_le_bytes(c[i * 8..i * 8 + 8].try_into().unwrap_or([0; 8]));
            Rad {
                modul: z(0),
                zaehne: z(1) as u32,
                dicke: z(2),
                x: z(3),
                y: z(4),
            }
        })
        .collect()
}
