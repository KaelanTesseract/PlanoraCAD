//! Benannte Ansichten, Start und Vorne/Oben in der Oberfläche (TP 8 E2, Spec §5.5, §5.7):
//! anlegen, umbenennen, löschen, Start festlegen oder zurücksetzen, Vorne/Oben aus der aktuellen
//! Ansicht festlegen oder zurücksetzen – je ein Rückgängig-Schritt, auf einer alten Version
//! gesperrt. Anwenden, Standardansichten und „Start“ ändern nur die Kamera (kein Schritt).

use crate::state::AppState;
use crate::view_panes::view_cam;
use planora_feature::{FeatureError, HomeView, NamedViewId};
use planora_i18n::tr;
use planora_math::{DVec3, Frame};
use planora_render::ViewFace;

/// Welche Würfelseite die aktuelle Ansicht werden soll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FrontOrTop {
    Front,
    Top,
}

/// Text eines Fehlers für die Statuszeile: bei ungültiger Eingabe nur der Grund.
fn plain(e: FeatureError) -> String {
    match e {
        FeatureError::InvalidInput(why) => why,
        e => e.to_string(),
    }
}

/// `v` gerundet auf die Weltachse mit dem größten Betrag der Komponente (mit Vorzeichen); Achsen
/// in `except` (auch mit anderem Vorzeichen) scheiden aus. Gleichstand: x vor y vor z.
fn round_to_axis(v: DVec3, except: Option<DVec3>) -> DVec3 {
    let axes = [DVec3::X, DVec3::Y, DVec3::Z];
    let mut best: Option<(f64, DVec3)> = None;
    for a in axes {
        if except.is_some_and(|e| e.dot(a).abs() > 0.5) {
            continue;
        }
        let c = v.dot(a);
        if best.is_none_or(|(m, _)| c.abs() > m) {
            best = Some((c.abs(), if c < 0.0 { -a } else { a }));
        }
    }
    best.map_or(DVec3::Z, |(_, a)| a)
}

/// Rahmen des Würfels (Spec §5.5), wenn die Kamera mit Blick vom Ziel `back` und Bild-oben `up`
/// zur Seite `which` werden soll; beide Richtungen auf Weltachsen gerundet. Einheitsrahmen →
/// `None` (Weltachsen).
pub fn front_frame_from(back: DVec3, up: DVec3, which: FrontOrTop) -> Option<Frame> {
    let b = round_to_axis(back, None);
    let u = round_to_axis(up - b * up.dot(b), Some(b));
    // Spalten R·X, R·Y, R·Z des Rahmens (Würfel nach Welt).
    let (y, z) = match which {
        // Vorne-Normale des Würfels ist −Y: R·(−Y) = b, R·Z = u.
        FrontOrTop::Front => (-b, u),
        // Oben: R·Z = b; die Oben-Ansicht hat +Y oben: R·Y = u.
        FrontOrTop::Top => (u, b),
    };
    let x = y.cross(z);
    let frame = Frame {
        origin: DVec3::ZERO,
        x,
        y,
        z,
    };
    (frame != Frame::WORLD).then_some(frame)
}

impl AppState {
    /// Warum Ansichten des Dokuments gerade nicht geändert werden dürfen: alte Version (nur
    /// ansehen) oder ein Schritt wird bearbeitet (wie die Auswahlsätze).
    pub(crate) fn view_edit_lock(&self) -> Option<String> {
        if self.read_only_view {
            return Some(tr!("shell-old-version-readonly"));
        }
        self.edit_lock()
    }

    /// „Neue benannte Ansicht“: die Kamera des aktiven Fensters mit dem Vorgabenamen („Benannte
    /// Ansicht1“ …), danach direkt in der Browserzeile umbenennbar. Ein Rückgängig-Schritt.
    pub fn create_named_view(&mut self) -> Result<NamedViewId, String> {
        self.message = None;
        if let Some(why) = self.view_edit_lock() {
            return self.fail(why);
        }
        let name = self
            .document
            .named_views()
            .next_default_name(&tr!("named-view-name-stem"));
        let cam = view_cam(self.panes().active());
        match self.document.create_named_view(&name, cam) {
            Ok(id) => {
                self.named_view_rename = Some((id, name));
                Ok(id)
            }
            Err(e) => self.fail(plain(e)),
        }
    }

    /// Benennt die Ansicht um (ein Rückgängig-Schritt, wenn sich der Name ändert). Leer, zu lang
    /// oder doppelt: Der alte Name bleibt, der Grund steht in der Statuszeile.
    pub fn rename_named_view(&mut self, id: NamedViewId, name: &str) -> Result<(), String> {
        self.message = None;
        if let Some(why) = self.view_edit_lock() {
            return self.fail(why);
        }
        match self.document.rename_named_view(id, name) {
            Ok(_) => Ok(()),
            Err(e) => self.fail(plain(e)),
        }
    }

    /// Übernimmt den in der Zeile getippten Namen (Enter). Das Umbenennen endet in jedem Fall.
    pub fn commit_named_view_rename(&mut self) -> Result<(), String> {
        match self.named_view_rename.take() {
            Some((id, name)) => self.rename_named_view(id, &name),
            None => Ok(()),
        }
    }

    /// Löscht die benannte Ansicht. Ein Rückgängig-Schritt.
    pub fn delete_named_view(&mut self, id: NamedViewId) -> Result<(), String> {
        self.message = None;
        if let Some(why) = self.view_edit_lock() {
            return self.fail(why);
        }
        if !self.document.remove_named_view(id) {
            return self.fail(tr!("named-view-unknown"));
        }
        if self.named_view_rename.as_ref().is_some_and(|r| r.0 == id) {
            self.named_view_rename = None;
        }
        Ok(())
    }

    /// „Anwenden“: Ziel, Abstand, Ausrichtung und Kameraart der Ansicht im aktiven Fenster. Nur
    /// Ansichtszustand (kein Schritt, auch auf einer alten Version); `false` bei unbekannter
    /// Ansicht.
    pub fn apply_named_view(&mut self, id: NamedViewId) -> bool {
        let Some(cam) = self.document.named_views().get(id).map(|v| v.cam) else {
            return false;
        };
        self.apply_cam_to_active(&cam);
        true
    }

    /// Standardansicht `face` aus dem Ordner „Benannte Ansichten“ (Oben, Vorne, Rechts): wie der
    /// Klick auf die Würfelseite, in der Ausrichtung des Würfels.
    pub fn apply_standard_named(&mut self, face: ViewFace) {
        self.set_view(face);
    }

    /// „Aktuelle Ansicht als Start festlegen ▸ Einpassen / Fester Abstand“: Die Kamera des aktiven
    /// Fensters wird Start des Dokuments; `fit` passt beim Anspringen ein. Ein Rückgängig-Schritt.
    pub fn set_home_from_view(&mut self, fit: bool) -> Result<(), String> {
        self.message = None;
        if let Some(why) = self.view_edit_lock() {
            return self.fail(why);
        }
        let cam = view_cam(self.panes().active());
        match self.document.set_home_view(Some(HomeView { cam, fit })) {
            Ok(_) => Ok(()),
            Err(e) => self.fail(plain(e)),
        }
    }

    /// „Start zurücksetzen“: wieder die Werkseinstellung (Isometrisch, Einpassen). Ein
    /// Rückgängig-Schritt, wenn ein Start gesetzt war.
    pub fn reset_home(&mut self) -> Result<(), String> {
        self.message = None;
        if let Some(why) = self.view_edit_lock() {
            return self.fail(why);
        }
        match self.document.set_home_view(None) {
            Ok(_) => Ok(()),
            Err(e) => self.fail(plain(e)),
        }
    }

    /// „Aktuelle Ansicht als Vorne/Oben festlegen“: dreht den Würfel so, dass die aktuelle
    /// Blickrichtung (auf eine Weltachse gerundet) seine Seite `which` ist (Spec §5.5). Welt,
    /// Modell und Kamera bleiben. Ein Rückgängig-Schritt, wenn sich die Ausrichtung ändert.
    pub fn set_front_from_view(&mut self, which: FrontOrTop) -> Result<(), String> {
        self.message = None;
        if let Some(why) = self.view_edit_lock() {
            return self.fail(why);
        }
        let cam = self.camera();
        let (back, up) = (cam.back().as_dvec3(), cam.up().as_dvec3());
        if !(back.is_finite() && up.is_finite()) || back.length_squared() < 0.5 {
            return self.fail(tr!("named-view-camera-invalid"));
        }
        let frame = front_frame_from(back, up, which);
        match self.document.set_front_frame(frame) {
            Ok(_) => Ok(()),
            Err(e) => self.fail(plain(e)),
        }
    }

    /// „Vorne zurücksetzen“: Der Würfel folgt wieder den Weltachsen. Ein Rückgängig-Schritt, wenn
    /// ein Rahmen gesetzt war.
    pub fn reset_front(&mut self) -> Result<(), String> {
        self.message = None;
        if let Some(why) = self.view_edit_lock() {
            return self.fail(why);
        }
        match self.document.set_front_frame(None) {
            Ok(_) => Ok(()),
            Err(e) => self.fail(plain(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounding_picks_axes_and_avoids_back() {
        // Blick leicht schräg von +x, oben fast +z.
        let back = DVec3::new(0.99, 0.1, -0.05).normalize();
        let up = DVec3::new(0.05, 0.0, 1.0).normalize();
        let f = front_frame_from(back, up, FrontOrTop::Front).unwrap();
        assert_eq!((f.x, f.y, f.z), (DVec3::Y, -DVec3::X, DVec3::Z));
        assert!(f.is_orthonormal(0.0));
        // „oben“ fast parallel zur Blickrichtung: die nächstbeste andere Achse.
        let f = front_frame_from(DVec3::Z, DVec3::new(0.2, 0.9, 0.0), FrontOrTop::Top);
        assert_eq!(f, None, "Oben aus der Weltansicht Oben: Einheitsrahmen");
        let f = front_frame_from(DVec3::X, DVec3::new(0.9, 0.0, 0.3), FrontOrTop::Front).unwrap();
        assert_eq!(f.z, DVec3::Z);
        // Aus der Weltansicht Vorne: kein Rahmen.
        assert_eq!(
            front_frame_from(-DVec3::Y, DVec3::Z, FrontOrTop::Front),
            None
        );
        // Jede Achsenwahl ergibt einen rechtshändigen Rahmen.
        for b in [
            DVec3::X,
            -DVec3::X,
            DVec3::Y,
            -DVec3::Y,
            DVec3::Z,
            -DVec3::Z,
        ] {
            for u in [
                DVec3::X,
                -DVec3::X,
                DVec3::Y,
                -DVec3::Y,
                DVec3::Z,
                -DVec3::Z,
            ] {
                if b.dot(u) != 0.0 {
                    continue;
                }
                for which in [FrontOrTop::Front, FrontOrTop::Top] {
                    let f = front_frame_from(b, u, which).unwrap_or(Frame::WORLD);
                    assert!(f.is_orthonormal(0.0), "{b} {u} {which:?}");
                }
            }
        }
    }
}
