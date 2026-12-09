//! Die Dienste des Programms für Plug-ins: Dokument-Abschnitt, gewählte Dateien,
//! freigegebener Ordner, Modell lesen, Körper schreiben (`bodies`, Vertrag 0.6) und die
//! Zeichenfläche ([`HostServices::canvas`]).
//! Das Programm setzt [`HostServices`] um und übergibt es mit
//! [`PluginHost::set_services`](crate::PluginHost::set_services); ohne Dienste antworten die
//! Aufrufe mit einem Fehler, und `fs-folder`/`model-read`/`model-write` gelten als nicht
//! verfügbar.
//!
//! Der Host ruft die Dienste nur auf dem Oberflächen-Thread auf, synchron aus einem Aufruf des
//! Plug-ins heraus (nie während `init` im Hintergrund). Vorher prüft er Rechte, Transaktion und
//! Größen ([`MAX_BYTES`], Pfade); die Zeit in den Diensten zählt nicht zur Frist des Plug-ins.

use crate::canvas::CanvasCall;
use crate::manifest::Right;
use crate::runtime::{
    BodyInfo, BodyProps, BodyRecipe, CompoundRecipe, Profile, Section, SketchInfo, TreeNode,
};
use planora_i18n::tr;
use planora_plugin_package::is_device_name;
use std::collections::BTreeMap;

/// Höchste Länge einer Profil-Kennung (`model.profile`) in Bytes; längere Kennungen sind
/// verloren (`None`), ohne das Programm zu fragen. Gleicher Wert wie
/// `planora_sketch::MAX_PROFILE_KEY_BYTES` (das Programm prüft die Gleichheit beim Übersetzen).
/// Der Text ist beim Heben schon kopiert; das ist durch den Speicher des Aufrufs begrenzt.
pub const MAX_PROFILE_KEY_BYTES: usize = 1_000_000;

/// Größte Datenmenge je Abschnitt und je Aufruf von `files`/`folder` (64 MiB).
pub const MAX_BYTES: usize = 64 << 20;
/// Höchstzahl der Knoten im Baum eines Plug-ins.
pub const MAX_TREE_NODES: usize = 10_000;
/// Größte Tiefe des Baums (eine Wurzel hat Tiefe 1).
pub const MAX_TREE_DEPTH: usize = 32;
/// Längster Text im Baum (Kennung, Beschriftung, Symbol, Befehl; Bytes).
pub const MAX_TREE_STRING: usize = 256;
/// Höchstzahl der Befehle je Baumknoten.
pub const MAX_TREE_COMMANDS: usize = 32;
/// Größte Datenmenge eines Baums (16 MiB, wie ein Dialog; Teil des Vertrags, siehe
/// `wit/plugin.wit` und `docs/plugins/entwickler.md`): Texte plus Verwaltung im Programm
/// (`size_of::<TreeNode>()` je Knoten, `size_of::<String>()` je Befehl). Ein größerer Baum wird
/// nicht gehoben: ein Ausfall mit dem Grund `plugin-tree-too-large-bytes`.
pub const MAX_TREE_BYTES: usize = 16 << 20;
/// Längster relativer Pfad im freigegebenen Ordner (Bytes).
pub const MAX_PATH: usize = 1 << 10;

/// Kennung und Stand des aktiven Dokuments (`document.state`). Die Zahlen gelten nur in dieser
/// Sitzung: `doc` kennzeichnet das Dokument (den Tab), `section` zählt die Änderungen am Abschnitt
/// des Plug-ins, `model` die Änderungen am Dokument überhaupt.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DocState {
    pub doc: u64,
    pub section: u64,
    pub model: u64,
}

/// Was das Programm den Plug-ins bereitstellt. Jeder Aufruf nennt die Kennung des Plug-ins.
///
/// Dokument: `document_begin` merkt sich den aktiven Tab; `set`/`remove` ändern nur innerhalb der
/// Transaktion, `commit` macht daraus genau einen Rückgängig-Schritt, `rollback` verwirft. Der Host
/// sorgt dafür, dass `set`/`remove`/`commit` nur in einer offenen Transaktion ankommen, dass eine
/// beim Ende des Aufrufs offene Transaktion zurückgerollt wird (außer einem langen Schritt aus
/// `begin-long`), dass ein langer Schritt beim Ende der Instanz (Ausfall, Neustart, Abschalten,
/// Entfernen, Update) mit `rollback` verworfen wird und dass ein `commit` ohne Änderung als
/// `rollback` ankommt (kein Schritt).
pub trait HostServices: Send {
    /// Setzt das Programm das Recht um (`fs-folder`, `model-read`, `model-write`)? `net` setzt der
    /// Host selbst um.
    fn offers(&self, _right: Right) -> bool {
        false
    }

    /// Der Abschnitt des Plug-ins im aktiven Dokument (in einer Transaktion mit deren Änderungen);
    /// `None` ohne Dokument, ohne Abschnitt oder bei einem beschädigten Abschnitt.
    fn document_get(&mut self, plugin: &str) -> Option<Section>;
    /// Kennung und Stand des aktiven Dokuments für dieses Plug-in; `None` ohne Dokument. Muss zum
    /// Zeitpunkt des Aufrufs stimmen, auch nach einem `commit` im selben Aufruf.
    fn document_state(&mut self, _plugin: &str) -> Option<DocState> {
        None
    }
    /// Beginnt eine Transaktion im aktiven Tab. `label_key` ist der Schlüssel des Plug-ins,
    /// `label` der fertige Name des Rückgängig-Schritts (beim Aufruf übersetzt; ohne Übersetzung
    /// „{Name}: {Schlüssel}“, bei leerem Schlüssel der Name des Plug-ins). Fehler ohne offenes
    /// Dokument. `long` (`begin-long`): Die Transaktion bleibt über das Ende des Aufrufs offen,
    /// bis `commit`/`rollback` des Plug-ins oder bis das Programm sie verwirft.
    fn document_begin(
        &mut self,
        plugin: &str,
        label_key: &str,
        label: &str,
        long: bool,
    ) -> Result<(), String>;
    /// Setzt den Abschnitt (höchstens [`MAX_BYTES`], vom Host geprüft).
    fn document_set(&mut self, plugin: &str, section: Section) -> Result<(), String>;
    /// Entfernt den Abschnitt.
    fn document_remove(&mut self, plugin: &str) -> Result<(), String>;
    /// Übernimmt die Transaktion als einen Schritt; Fehler (und keine Änderung), wenn der Tab
    /// inzwischen gewechselt oder geschlossen wurde. Danach ist die Transaktion in jedem Fall
    /// beendet (nach einem Fehler verworfen).
    fn document_commit(&mut self, plugin: &str) -> Result<(), String>;
    /// Verwirft die Transaktion.
    fn document_rollback(&mut self, plugin: &str);

    /// Liest die Datei hinter einem Griff aus dem Datei-Dialog (der Host prüft, dass der Griff
    /// dieser Instanz gehört). Eine Datei über [`MAX_BYTES`] muss das Programm ablehnen, bevor es
    /// sie lädt (der Host prüft danach nur noch einmal nach).
    fn files_read(&mut self, plugin: &str, handle: u64) -> Result<Vec<u8>, String>;
    /// Schreibt die Datei hinter einem Griff (höchstens [`MAX_BYTES`]).
    fn files_write(&mut self, plugin: &str, handle: u64, bytes: &[u8]) -> Result<(), String>;
    /// Die Größe der Datei hinter einem Griff (Vertrag 0.5).
    fn files_size(&mut self, _plugin: &str, _handle: u64) -> Result<u64, String> {
        Err(unavailable())
    }
    /// Liest höchstens `len` Bytes ab `offset` (`len` ≤ [`MAX_BYTES`], vom Host geprüft); am Ende
    /// kürzer, dahinter leer (siehe [`crate::stuecke::read_at`]).
    fn files_read_at(
        &mut self,
        _plugin: &str,
        _handle: u64,
        _offset: u64,
        _len: u32,
    ) -> Result<Vec<u8>, String> {
        Err(unavailable())
    }
    /// Hängt an die Zwischendatei des Griffs an (nur Griffe aus „Speichern“, nur in schreibenden
    /// Aufrufen – das prüft der Host; je Aufruf höchstens [`MAX_BYTES`]). Das Ziel bleibt
    /// unverändert bis `files_finish`; endet die Instanz vorher, löscht das Programm die
    /// Zwischendatei ([`crate::stuecke::Anhaenge`]).
    fn files_append(&mut self, _plugin: &str, _handle: u64, _bytes: &[u8]) -> Result<(), String> {
        Err(unavailable())
    }
    /// Ersetzt das Ziel atomar durch die Zwischendatei; ohne `append` der Fehler `not-appending`.
    fn files_finish(&mut self, _plugin: &str, _handle: u64) -> Result<(), String> {
        Err(unavailable())
    }
    /// Verwirft die Zwischendatei des Griffs.
    fn files_abort(&mut self, _plugin: &str, _handle: u64) {}
    /// Vor jedem `append`/`finish`/`abort` (Datei und Ordner): die rufende Instanz von `plugin`
    /// hat die Generation `generation` (wächst mit jedem Start). Das Programm ordnet seine offenen
    /// Anhänge so der Instanz zu: Anhänge einer älteren Generation verwirft es, die der laufenden
    /// nie (auch nicht, wenn ein Ereignis der neuen Instanz erst später ankommt).
    fn chunk_instance(&mut self, _plugin: &str, _generation: u64) {}

    /// Listet einen Unterordner des freigegebenen Ordners. Der Host prüft den Pfad vor (relativ,
    /// ohne `..`, ohne Windows-Gerätenamen, siehe `check_rel_path`); das Programm muss den Pfad
    /// trotzdem kanonisieren (Verweise, Junctions auflösen) und prüfen, dass er unter dem Ordner
    /// bleibt. Mehr als 10 000 Einträge lehnt der Host ab.
    fn folder_list(&mut self, _plugin: &str, _rel: &str) -> Result<Vec<String>, String> {
        Err(unavailable())
    }
    /// Liest eine Datei im freigegebenen Ordner (kanonisieren und prüfen wie bei `folder_list`;
    /// eine Datei über [`MAX_BYTES`] ablehnen, bevor sie geladen wird).
    fn folder_read(&mut self, _plugin: &str, _rel: &str) -> Result<Vec<u8>, String> {
        Err(unavailable())
    }
    /// Schreibt eine Datei im freigegebenen Ordner (nur mit Schreib-Freigabe; kanonisieren und
    /// prüfen wie bei `folder_list`).
    fn folder_write(&mut self, _plugin: &str, _rel: &str, _bytes: &[u8]) -> Result<(), String> {
        Err(unavailable())
    }
    /// Die Größe einer Datei im freigegebenen Ordner (Vertrag 0.5; kanonisieren und prüfen wie bei
    /// `folder_list`).
    fn folder_size(&mut self, _plugin: &str, _rel: &str) -> Result<u64, String> {
        Err(unavailable())
    }
    /// Liest einen Ausschnitt einer Datei im freigegebenen Ordner (wie `files_read_at`).
    fn folder_read_at(
        &mut self,
        _plugin: &str,
        _rel: &str,
        _offset: u64,
        _len: u32,
    ) -> Result<Vec<u8>, String> {
        Err(unavailable())
    }
    /// Hängt an die Zwischendatei von `rel` an (nur mit Schreib-Freigabe; wie `files_append`).
    fn folder_append(&mut self, _plugin: &str, _rel: &str, _bytes: &[u8]) -> Result<(), String> {
        Err(unavailable())
    }
    /// Ersetzt `rel` atomar durch seine Zwischendatei (nur mit Schreib-Freigabe).
    fn folder_finish(&mut self, _plugin: &str, _rel: &str) -> Result<(), String> {
        Err(unavailable())
    }
    /// Verwirft die Zwischendatei von `rel`.
    fn folder_abort(&mut self, _plugin: &str, _rel: &str) {}

    /// Die Skizzen des aktiven Dokuments.
    fn model_sketches(&mut self, _plugin: &str) -> Result<Vec<SketchInfo>, String> {
        Err(unavailable())
    }
    /// Die Profile einer Skizze des aktiven Dokuments.
    fn model_profiles(&mut self, _plugin: &str, _sketch: u64) -> Result<Vec<Profile>, String> {
        Err(unavailable())
    }

    /// Das Profil mit der Kennung `key` (Vertrag 0.6, `model.profile`); `None`, wenn es verloren
    /// ist oder die Kennung nicht lesbar ist (eine Warnung für das Plug-in, kein Fehler).
    fn model_profile(
        &mut self,
        _plugin: &str,
        _sketch: u64,
        _key: &str,
    ) -> Result<Option<Profile>, String> {
        Err(unavailable())
    }

    /// Die Körper des aktiven Dokuments, je Ersteller einer (Vertrag 0.6, `model.bodies`).
    fn model_bodies(&mut self, _plugin: &str) -> Result<Vec<BodyInfo>, String> {
        Err(unavailable())
    }
    /// Die harte Frist des Hauptaufrufs, vor jeder Modellabfrage gemeldet (`model_sketches`,
    /// `model_profiles`, `model_profile`, `model_bodies`, `model_distance`, `model_interference`):
    /// eine Abfrage mit Schleife bricht ab, sobald sie erreicht ist (während eines Dienstes greift
    /// die Epochen-Frist nicht). Ebenso vor `bodies_insert_compound`/`bodies_replace_compound`:
    /// Der Bau endet rechtzeitig vor der Frist mit `cancelled`.
    fn model_deadline(&mut self, _plugin: &str, _until: std::time::Instant) {}
    /// Kleinster Abstand zweier Körper in mm (0 bei Berührung und Durchdringung).
    fn model_distance(&mut self, _plugin: &str, _a: u64, _b: u64) -> Result<f64, String> {
        Err(unavailable())
    }
    /// Volumen des gemeinsamen Raums zweier Körper in mm³ (0 bei getrennten Körpern).
    fn model_interference(&mut self, _plugin: &str, _a: u64, _b: u64) -> Result<f64, String> {
        Err(unavailable())
    }
    /// Ersetzt die Hervorhebung des Plug-ins durch die Körper `bodies` (leer: löschen).
    fn model_highlight(&mut self, _plugin: &str, _bodies: Vec<u64>) {}

    // Körper schreiben (Vertrag 0.6, `bodies`). Der Host hat vorher geprüft: schreibender Aufruf,
    // Recht `model-write`, offener Schritt (nicht bei `own`), `params` höchstens 1 MiB, das
    // Byte-Budget des Schritts (`step-too-large`) und die Grenzen der Bauanleitung vor dem
    // Kopieren. Die Fehlertexte des Programms (`not-owner`,
    // `unknown-body`, `in-use: …`, `invalid-recipe: …`, `unsupported: …`, `params-too-large`,
    // `too-many-bodies`, `document-changed`) gibt der Host unverändert an das Plug-in weiter.
    // Die Änderungen gehören zum offenen Schritt: `commit` macht daraus einen Rückgängig-Schritt,
    // `rollback` verwirft sie.

    /// Fügt einen Körper ein; liefert seine Kennung (die Kennung des Features).
    fn bodies_insert(
        &mut self,
        _plugin: &str,
        _recipe: BodyRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<u64, String> {
        Err(unavailable())
    }
    /// Ersetzt Bauanleitung, Eigenschaften und Werte eines eigenen Körpers (Kennung bleibt).
    fn bodies_replace(
        &mut self,
        _plugin: &str,
        _body: u64,
        _recipe: BodyRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<(), String> {
        Err(unavailable())
    }
    /// Fügt einen Verbund-Körper ein (Vertrag 1.1); sonst wie [`Self::bodies_insert`].
    fn bodies_insert_compound(
        &mut self,
        _plugin: &str,
        _recipe: CompoundRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<u64, String> {
        Err(unavailable())
    }
    /// Ersetzt einen eigenen Körper durch einen Verbund (Vertrag 1.1); sonst wie
    /// [`Self::bodies_replace`]. Auch ein Körper aus `insert` darf so ersetzt werden.
    fn bodies_replace_compound(
        &mut self,
        _plugin: &str,
        _body: u64,
        _recipe: CompoundRecipe,
        _props: BodyProps,
        _params: Vec<u8>,
    ) -> Result<(), String> {
        Err(unavailable())
    }
    /// Entfernt einen eigenen Körper.
    fn bodies_remove(&mut self, _plugin: &str, _body: u64) -> Result<(), String> {
        Err(unavailable())
    }
    /// Die eigenen Körper des Plug-ins im aktiven Dokument.
    fn bodies_own(&mut self, _plugin: &str) -> Result<Vec<BodyInfo>, String> {
        Err(unavailable())
    }

    /// Ein Aufruf an die Zeichenfläche (Vertrag 0.3). Der Host hat die Bytes gelesen und den
    /// Arbeitsbereich gegen die Anmeldung des Plug-ins geprüft; erlaubt auch in Lese-Aufrufen
    /// (die Fläche ist ein Zwischenspeicher, kein Dokument).
    fn canvas(&mut self, _plugin: &str, _call: CanvasCall) -> Result<(), String> {
        Err(unavailable())
    }
}

/// `service-unavailable: <Text>` (feste Kennung, dann „In dieser Programmversion nicht verfügbar.“).
pub(crate) fn unavailable() -> String {
    crate::codes::with_text(
        crate::codes::SERVICE_UNAVAILABLE,
        &tr!("plugin-service-unavailable"),
    )
}

/// Prüft eine Datenmenge gegen [`MAX_BYTES`].
pub fn check_size(len: usize) -> Result<(), String> {
    if len > MAX_BYTES {
        return Err(tr!(
            "plugin-data-too-large",
            max = (MAX_BYTES >> 20).to_string()
        ));
    }
    Ok(())
}

/// Prüft einen Pfad im freigegebenen Ordner: relativ, nur `/` als Trenner, keine Teile `..`, `.`
/// oder leer, keine Laufwerksangabe, keine Steuerzeichen, keine Windows-Gerätenamen und kein Teil
/// mit Punkt oder Leerzeichen am Ende (Windows schneidet sie ab).
pub fn check_rel_path(rel: &str) -> Result<(), String> {
    let bad = || Err(tr!("plugin-folder-bad-path", path = rel));
    if rel.len() > MAX_PATH || rel.contains('\\') || rel.contains(':') {
        return bad();
    }
    if rel.chars().any(char::is_control) {
        return bad();
    }
    // Leer heißt: der Ordner selbst (nur für `list` sinnvoll).
    if rel.is_empty() {
        return Ok(());
    }
    let bad_part = |part: &str| {
        part.is_empty()
            || part == "."
            || part == ".."
            || part.ends_with('.')
            || part.ends_with(' ')
            || is_device_name(part)
    };
    if rel.split('/').any(bad_part) {
        return bad();
    }
    Ok(())
}

/// Kürzt die Tooltips der Knoten auf [`crate::MAX_TOOLTIP`] Bytes (wie den der Fläche; ein langer
/// Tooltip ist kein Fehler).
pub(crate) fn clip_tooltips(nodes: &mut [TreeNode]) {
    for n in nodes {
        if let Some(t) = &mut n.tooltip
            && t.len() > crate::MAX_TOOLTIP
        {
            *t = crate::raw::clip_to(t, crate::MAX_TOOLTIP);
        }
    }
}

/// Prüft den Baum eines Plug-ins: höchstens [`MAX_TREE_NODES`] Knoten und [`MAX_TREE_DEPTH`]
/// Ebenen, Texte höchstens [`MAX_TREE_STRING`] Bytes, höchstens [`MAX_TREE_COMMANDS`] Befehle je
/// Knoten, Kennungen nicht leer und eindeutig, `parent` nennt einen früheren Knoten. Die
/// Gesamtgrenze [`MAX_TREE_BYTES`] gilt schon beim Heben, vor dieser Prüfung.
pub(crate) fn check_tree(nodes: &[TreeNode]) -> Result<(), String> {
    if nodes.len() > MAX_TREE_NODES {
        return Err(tr!(
            "plugin-tree-too-many-nodes",
            max = MAX_TREE_NODES.to_string()
        ));
    }
    let mut depth: BTreeMap<&str, usize> = BTreeMap::new();
    for n in nodes {
        let too_long = [
            Some(&n.id),
            Some(&n.label),
            n.icon.as_ref(),
            n.parent.as_ref(),
        ]
        .into_iter()
        .flatten()
        .chain(n.commands.iter())
        .any(|s| s.len() > MAX_TREE_STRING);
        if too_long {
            return Err(tr!(
                "plugin-tree-string-too-long",
                max = MAX_TREE_STRING.to_string()
            ));
        }
        if n.commands.len() > MAX_TREE_COMMANDS {
            return Err(tr!(
                "plugin-tree-too-many-commands",
                max = MAX_TREE_COMMANDS.to_string()
            ));
        }
        if n.id.is_empty() {
            return Err(tr!("plugin-tree-empty-id"));
        }
        let d = match &n.parent {
            None => 1,
            Some(p) => match depth.get(p.as_str()) {
                Some(d) => d + 1,
                None => return Err(tr!("plugin-tree-bad-parent", id = n.id.as_str())),
            },
        };
        if d > MAX_TREE_DEPTH {
            return Err(tr!(
                "plugin-tree-too-deep",
                max = MAX_TREE_DEPTH.to_string()
            ));
        }
        if depth.insert(n.id.as_str(), d).is_some() {
            return Err(tr!("plugin-tree-duplicate-id", id = n.id.as_str()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knoten(id: &str, parent: Option<&str>) -> TreeNode {
        TreeNode {
            id: id.into(),
            parent: parent.map(Into::into),
            label: id.into(),
            icon: None,
            visible: None,
            commands: Vec::new(),
            tooltip: None,
        }
    }

    #[test]
    fn service_unavailable_has_fixed_code() {
        let e = unavailable();
        assert!(e.starts_with("service-unavailable: "), "{e}");
        assert!(e.len() > "service-unavailable: ".len());
    }

    #[test]
    fn tree_is_checked() {
        assert!(check_tree(&[knoten("a", None), knoten("b", Some("a"))]).is_ok());
        // Eltern müssen vorher stehen (so gibt es keine Zyklen).
        assert!(check_tree(&[knoten("b", Some("a")), knoten("a", None)]).is_err());
        assert!(check_tree(&[knoten("a", None), knoten("a", None)]).is_err());
        assert!(check_tree(&[knoten("", None)]).is_err());
        let mut lang = knoten("a", None);
        lang.label = "x".repeat(MAX_TREE_STRING + 1);
        assert!(check_tree(&[lang]).is_err());
        let mut befehle = knoten("a", None);
        befehle.commands = vec!["c".into(); MAX_TREE_COMMANDS + 1];
        assert!(check_tree(&[befehle]).is_err());
        // Ein langer Tooltip ist kein Fehler, er wird auf MAX_TOOLTIP gekürzt.
        let mut tip = vec![knoten("a", None)];
        tip[0].tooltip = Some("x".repeat(crate::MAX_TEXT + 1));
        assert!(check_tree(&tip).is_ok());
        clip_tooltips(&mut tip);
        assert!(tip[0].tooltip.as_ref().unwrap().len() <= crate::MAX_TOOLTIP);
        tip[0].tooltip = Some("kurz".into());
        clip_tooltips(&mut tip);
        assert_eq!(tip[0].tooltip.as_deref(), Some("kurz"));
        // Tiefe 32 geht, 33 nicht.
        let mut kette = vec![knoten("0", None)];
        for i in 1..MAX_TREE_DEPTH {
            kette.push(knoten(&i.to_string(), Some(&(i - 1).to_string())));
        }
        assert!(check_tree(&kette).is_ok());
        let n = MAX_TREE_DEPTH;
        kette.push(knoten(&n.to_string(), Some(&(n - 1).to_string())));
        assert!(check_tree(&kette).is_err());
        let viele: Vec<TreeNode> = (0..=MAX_TREE_NODES)
            .map(|i| knoten(&i.to_string(), None))
            .collect();
        assert!(check_tree(&viele).is_err());
    }

    #[test]
    fn folder_paths_are_relative() {
        for ok in [
            "",
            "a.txt",
            "unter/a.txt",
            "a..b",
            "console.txt",
            "com10",
            "nul_x",
            "conin",
            "com⁴",
        ] {
            assert!(check_rel_path(ok).is_ok(), "{ok}");
        }
        for bad in [
            "../a",
            "a/../b",
            "..",
            "/a",
            "a//b",
            "a/",
            "./a",
            "C:/a",
            "c:a",
            "a\\b",
            "\\\\srv\\x",
            "a\nb",
            "CON",
            "nul.txt",
            "Aux.tar.gz",
            "unter/com1",
            "LPT9.x",
            "a.",
            "a ",
            "unter./b",
            "nul .txt",
            "CONIN$",
            "conout$.log",
            "COM¹",
            "com².txt",
            "unter/Com³",
            "lpt¹",
            "LPT².x",
            "Lpt³.tar.gz",
        ] {
            assert!(check_rel_path(bad).is_err(), "{bad}");
        }
        assert!(check_rel_path(&"a".repeat(MAX_PATH + 1)).is_err());
    }

    #[test]
    fn sizes_are_capped() {
        assert!(check_size(MAX_BYTES).is_ok());
        assert!(check_size(MAX_BYTES + 1).is_err());
    }
}
