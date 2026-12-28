//! Fernsteuerung für Handtests: Ein Testprogramm (`egui-mcp`) bedient die App über eine lokale
//! Verbindung, Maus und Tastatur des Rechners bleiben frei.
//!
//! Doppelt gesichert: Es braucht den Schalter `fernsteuerung-test` beim Bauen (standardmäßig AUS,
//! nie in Release-Builds; `tools/build-installer.ps1` prüft das) und beim Start die Variable
//! `EGUI_INSPECTION=127.0.0.1:PORT`. Die Verbindung hat kein Passwort, darum sind andere Adressen
//! als dieser Rechner nicht erlaubt. Gestartet wird mit `tools/fern-test.ps1`.

use std::net::{Ipv4Addr, SocketAddrV4};

/// Umgebungsvariable, die `eframe` für die Fernsteuerung auswertet.
pub const ADDR_ENV: &str = "EGUI_INSPECTION";

/// Innengröße des Fensters im Test (Standardauflösung für Handtests).
pub const WINDOW_SIZE: [f32; 2] = [1920.0, 1080.0];

/// Liest den Wert von [`ADDR_ENV`]: `None` heißt aus, sonst die Adresse. Erlaubt ist nur
/// `127.0.0.1:PORT` mit festem Port. Alles andere ist ein Fehler: `eframe` würde es annehmen und
/// die App womöglich im Netz freigeben.
pub fn parse_addr(value: Option<&str>) -> Result<Option<SocketAddrV4>, String> {
    let value = value.unwrap_or_default().trim();
    if value.is_empty() || value == "0" || value.eq_ignore_ascii_case("false") {
        return Ok(None);
    }
    match value.parse::<SocketAddrV4>() {
        Ok(addr) if *addr.ip() == Ipv4Addr::LOCALHOST && addr.port() != 0 => Ok(Some(addr)),
        _ => Err(format!(
            "{ADDR_ENV} must be 127.0.0.1:PORT, but is {value:?}"
        )),
    }
}

/// Wie [`parse_addr`], mit dem Wert aus der Umgebung.
pub fn addr_from_env() -> Result<Option<SocketAddrV4>, String> {
    match std::env::var_os(ADDR_ENV) {
        None => Ok(None),
        Some(v) => parse_addr(Some(&v.to_string_lossy())),
    }
}

/// Verwirft echte Eingaben und meldet das Fenster als aktiv (sonst nähme die App im Hintergrund
/// keine Tasten an). Läuft in `raw_input_hook`, also bevor die ferngesteuerten Eingaben dazukommen.
pub fn block_real_input(raw_input: &mut egui::RawInput) {
    raw_input.events.clear();
    raw_input.hovered_files.clear();
    raw_input.dropped_files.clear();
    raw_input.focused = true;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unset_and_falsy_values_mean_off() {
        for value in [
            None,
            Some(""),
            Some("  "),
            Some("0"),
            Some("false"),
            Some("FALSE"),
        ] {
            assert_eq!(parse_addr(value), Ok(None), "{value:?}");
        }
    }

    #[test]
    fn only_this_computer_with_a_fixed_port_is_allowed() {
        let addr = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 5719);
        assert_eq!(parse_addr(Some("127.0.0.1:5719")), Ok(Some(addr)));
        for value in [
            "1",
            "true",
            "0.0.0.0:5719",
            "192.168.0.10:5719",
            "127.0.0.2:5719",
            "127.0.0.1:0",
            "127.0.0.1",
            "localhost:5719",
            "[::1]:5719",
        ] {
            assert!(parse_addr(Some(value)).is_err(), "{value}");
        }
    }

    #[test]
    fn real_input_is_dropped_and_the_window_counts_as_active() {
        let mut raw = egui::RawInput {
            focused: false,
            events: vec![
                egui::Event::PointerMoved(egui::pos2(10.0, 20.0)),
                egui::Event::Text("x".to_owned()),
            ],
            hovered_files: vec![Default::default()],
            ..Default::default()
        };
        block_real_input(&mut raw);
        assert!(raw.events.is_empty());
        assert!(raw.hovered_files.is_empty());
        assert!(raw.focused);
    }
}
