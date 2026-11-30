//! Das Modell im Test-Host (`model.*`): Skizzen mit Profilen, Körper mit Hülle und die Maße,
//! die der Test vorgibt, wie im Programm.
//!
//! - Jeder Aufruf braucht das Recht `model-read`; danach die Programmdienste (in `init` fehlen
//!   sie) und ein offenes Dokument (`sketches`, `bodies`, `distance`, `interference`).
//! - `profile` mit zu langer Kennung (`max-profile-key-bytes`) ist `none`, noch vor dem Recht.
//! - `distance` und `interference` rechnen nicht: Der Test setzt die Werte
//!   ([`TestHost::set_distance`], [`TestHost::set_interference`]); ohne Wert `unsupported: …`.
//!   Ein unbekannter Körper ist `unknown-body`, `distance(a, a)` ist 0, ein Netz-Körper hat
//!   keine Überschneidung (`unsupported: …`).
//! - `highlight` ohne Recht oder Dokument tut nichts; unbekannte Kennungen fallen weg.

use super::koerper::Koerper;
use super::texte::t;
use super::{TestHost, Zustand, grenze_usize, kennung};
use crate::Result;
use crate::text::with_text;
use crate::types::{BodyInfo, BodyRecipe, Placement, Profile, Right, SketchInfo};
use std::collections::BTreeMap;

/// Eine Skizze mit ihren Profilen.
pub(crate) struct Skizze {
    pub(crate) info: SketchInfo,
    pub(crate) profile: Vec<Profile>,
}

/// Das Modell eines Dokuments.
#[derive(Default)]
pub(crate) struct Modell {
    /// Die letzte vergebene Kennung (Skizzen und Körper teilen sie, wie Features im Programm).
    letzte_id: u64,
    pub(crate) skizzen: Vec<Skizze>,
    pub(crate) koerper: Vec<Koerper>,
    /// Abstände und Überschneidungen je Paar (kleinere Kennung zuerst).
    abstaende: BTreeMap<(u64, u64), f64>,
    ueberschneidungen: BTreeMap<(u64, u64), f64>,
    pub(crate) hervorgehoben: Vec<u64>,
    /// `distance` und `interference` enden mit `cancelled` ([`TestHost::cancel_model_calls`]).
    abbruch: bool,
}

/// Der Fehler einer abgebrochenen Rechnung: `cancelled` mit dem Text des Programms.
fn abgebrochen() -> String {
    with_text(kennung("cancelled"), &t("abgebrochen", &[]))
}

/// Das Paar ohne Reihenfolge.
fn paar(a: u64, b: u64) -> (u64, u64) {
    (a.min(b), a.max(b))
}

impl Modell {
    /// Eine neue Kennung für eine Skizze oder einen Körper.
    pub(crate) fn neue_id(&mut self) -> u64 {
        self.letzte_id += 1;
        self.letzte_id
    }

    pub(crate) fn koerper(&self, id: u64) -> Option<&Koerper> {
        self.koerper.iter().find(|k| k.id == id)
    }

    pub(crate) fn koerper_mut(&mut self, id: u64) -> Option<&mut Koerper> {
        self.koerper.iter_mut().find(|k| k.id == id)
    }

    fn skizze(&self, id: u64) -> Result<&Skizze> {
        self.skizzen
            .iter()
            .find(|s| s.info.id == id)
            .ok_or_else(|| t("keine-skizze", &[("id", &id.to_string())]))
    }

    /// Der Körper für eine Messung oder `unknown-body`.
    fn seite(&self, id: u64) -> Result<&Koerper> {
        self.koerper(id)
            .ok_or_else(|| kennung("unknown-body").to_string())
    }
}

impl Zustand {
    /// Recht `model-read`, Programmdienste und das Modell des offenen Dokuments.
    fn modell_lesen(&self) -> Result<Option<&Modell>> {
        self.recht_noetig(Right::ModelRead)?;
        self.dienste_noetig()?;
        Ok(self.dokument.as_ref().map(|d| &d.modell))
    }

    /// Wie [`Self::modell_lesen`], ohne Dokument ein Fehler.
    fn modell_mit_dokument(&self) -> Result<&Modell> {
        self.modell_lesen()?.ok_or_else(|| t("kein-dokument", &[]))
    }

    pub(crate) fn modell_skizzen(&self) -> Result<Vec<SketchInfo>> {
        let m = self.modell_mit_dokument()?;
        Ok(m.skizzen.iter().map(|s| s.info.clone()).collect())
    }

    pub(crate) fn modell_profile(&self, sketch: u64) -> Result<Vec<Profile>> {
        // Ohne Dokument gibt es keine Skizze (wie im Programm).
        let Some(m) = self.modell_lesen()? else {
            return Err(t("keine-skizze", &[("id", &sketch.to_string())]));
        };
        Ok(m.skizze(sketch)?.profile.clone())
    }

    pub(crate) fn modell_profil(&self, sketch: u64, key: &str) -> Result<Option<Profile>> {
        if key.len() > grenze_usize("max-profile-key-bytes") {
            return Ok(None);
        }
        let Some(m) = self.modell_lesen()? else {
            return Err(t("keine-skizze", &[("id", &sketch.to_string())]));
        };
        Ok(m.skizze(sketch)?
            .profile
            .iter()
            .find(|p| p.key == key)
            .cloned())
    }

    pub(crate) fn modell_koerper(&self) -> Result<Vec<BodyInfo>> {
        let m = self.modell_mit_dokument()?;
        Ok(m.koerper.iter().map(Koerper::info).collect())
    }

    pub(crate) fn modell_abstand(&self, a: u64, b: u64) -> Result<f64> {
        let m = self.modell_mit_dokument()?;
        m.seite(a)?;
        m.seite(b)?;
        if a == b {
            return Ok(0.0);
        }
        if m.abbruch {
            return Err(abgebrochen());
        }
        m.abstaende.get(&paar(a, b)).copied().ok_or_else(|| {
            let (a, b) = (a.to_string(), b.to_string());
            with_text(
                kennung("unsupported"),
                &t("abstand-fehlt", &[("a", &a), ("b", &b)]),
            )
        })
    }

    pub(crate) fn modell_ueberschneidung(&self, a: u64, b: u64) -> Result<f64> {
        let m = self.modell_mit_dokument()?;
        let (ka, kb) = (m.seite(a)?, m.seite(b)?);
        let netz = |k: &Koerper| matches!(k.recipe, Some(BodyRecipe::Mesh(_)));
        if netz(ka) || netz(kb) {
            return Err(with_text(
                kennung("unsupported"),
                &t("netz-kein-volumen", &[]),
            ));
        }
        let fehlt = || {
            let (a, b) = (a.to_string(), b.to_string());
            with_text(
                kennung("unsupported"),
                &t("ueberschneidung-fehlt", &[("a", &a), ("b", &b)]),
            )
        };
        if a == b {
            // Mit sich selbst: das eigene Volumen.
            return ka.volume.ok_or_else(fehlt);
        }
        if m.abbruch {
            return Err(abgebrochen());
        }
        m.ueberschneidungen
            .get(&paar(a, b))
            .copied()
            .ok_or_else(fehlt)
    }

    pub(crate) fn modell_hervorheben(&mut self, bodies: &[u64]) {
        if self.recht_noetig(Right::ModelRead).is_err() || self.dienste_noetig().is_err() {
            return;
        }
        let Some(d) = self.dokument.as_mut() else {
            return;
        };
        let ids = bodies
            .iter()
            .copied()
            .filter(|id| d.modell.koerper(*id).is_some())
            .collect();
        d.modell.hervorgehoben = ids;
    }

    /// Das Modell des offenen Dokuments für die Treiber des Tests (ohne Dokument eine Panik).
    pub(crate) fn test_modell(&mut self) -> &mut Modell {
        match self.dokument.as_mut() {
            Some(d) => &mut d.modell,
            None => panic!("{}", t("test-kein-dokument", &[])),
        }
    }
}

impl TestHost {
    /// Legt im offenen Dokument eine Skizze an (für `model.sketches`); gibt ihre Kennung zurück.
    pub fn add_sketch(&mut self, name: &str, plane: Placement) -> u64 {
        let m = self.z_mut().test_modell();
        let id = m.neue_id();
        m.skizzen.push(Skizze {
            info: SketchInfo {
                id,
                name: name.to_string(),
                plane,
            },
            profile: Vec::new(),
        });
        id
    }

    /// Fügt der Skizze `sketch` ein Profil an (für `model.profiles`; `model.profile` findet es
    /// über `profile.key`); gibt seinen Index zurück.
    pub fn add_profile(&mut self, sketch: u64, profile: Profile) -> u32 {
        let m = self.z_mut().test_modell();
        let Some(s) = m.skizzen.iter_mut().find(|s| s.info.id == sketch) else {
            panic!("{}", t("skizze-fehlt", &[("id", &sketch.to_string())]));
        };
        s.profile.push(profile);
        u32::try_from(s.profile.len() - 1).unwrap_or(u32::MAX)
    }

    /// Setzt Hülle und Volumen eines Körpers (`model.bodies`, `bodies.own`).
    pub fn set_hull(
        &mut self,
        body: u64,
        min: (f64, f64, f64),
        max: (f64, f64, f64),
        volume: Option<f64>,
    ) {
        let m = self.z_mut().test_modell();
        let Some(k) = m.koerper_mut(body) else {
            panic!("{}", t("koerper-fehlt", &[("id", &body.to_string())]));
        };
        k.min = min;
        k.max = max;
        k.volume = volume;
    }

    /// Die folgenden Aufrufe von `model.distance` und `model.interference` (für zwei verschiedene
    /// Körper) enden wie bei der harten Frist des Programms mit `cancelled`; `false` nimmt es
    /// zurück.
    pub fn cancel_model_calls(&mut self, on: bool) {
        self.z_mut().test_modell().abbruch = on;
    }

    /// Der Abstand von `a` und `b` in mm für `model.distance` (in beide Richtungen).
    pub fn set_distance(&mut self, a: u64, b: u64, mm: f64) {
        self.z_mut().test_modell().abstaende.insert(paar(a, b), mm);
    }

    /// Das Volumen des gemeinsamen Raums von `a` und `b` in mm³ für `model.interference`.
    pub fn set_interference(&mut self, a: u64, b: u64, mm3: f64) {
        self.z_mut()
            .test_modell()
            .ueberschneidungen
            .insert(paar(a, b), mm3);
    }

    /// Die Körper, die das Plug-in zuletzt hervorhob (`model.highlight`).
    pub fn highlighted(&self) -> &[u64] {
        self.z()
            .dokument
            .as_ref()
            .map_or(&[][..], |d| &d.modell.hervorgehoben[..])
    }

    /// Das Modell hat sich geändert: `on-model` mit den geänderten Skizzen (lesender Aufruf, wie
    /// im Programm). Der Test-Host meldet Änderungen nie von selbst.
    pub fn model_changed(&mut self, changed: &[u64]) {
        self.gestartet_pruefen();
        let changed = changed.to_vec();
        self.aufruf(super::LESEN, |p| p.on_model(changed));
        self.zustellen();
    }
}
