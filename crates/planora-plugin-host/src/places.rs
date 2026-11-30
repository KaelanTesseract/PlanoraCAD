//! Fundorte der Plug-ins: mitgeliefert (vom Installer, nur lesbar) und vom Nutzer installiert;
//! dazu Installieren, Entfernen und der Zwischenspeicher für übersetzten Maschinencode.
//!
//! Ordnernamen: `planora-cad` wie bei `config.json` (Abweichung von der Spec, die `planoracad`
//! nennt), unter Windows `PlanoraCAD`.

use crate::manifest::Manifest;
use crate::package::{MAX_WASM, Package};
use crate::rights::Source;
use crate::runtime::{Component, Engine, PluginError};
use planora_i18n::tr;
use planora_plugin_package::{Licenses, read_licenses};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::hash::{Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Ordnername unter Windows (`%APPDATA%`, `%LOCALAPPDATA%`).
const WINDOWS_DIR: &str = "PlanoraCAD";
/// Ordnername unter Linux (XDG-Ordner, `share`).
const LINUX_DIR: &str = "planora-cad";

/// Wo Plug-ins liegen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Places {
    /// Mitgelieferte Plug-ins (nur lesbar), in dieser Reihenfolge durchsucht.
    pub bundled: Vec<PathBuf>,
    /// Vom Nutzer installierte Plug-ins.
    pub user: PathBuf,
    /// Zwischenspeicher für übersetzten Maschinencode (`.cwasm`).
    pub cache: PathBuf,
}

impl Places {
    /// Die Fundorte dieses Programms (Programmordner und Umgebung des Prozesses).
    pub fn system() -> Places {
        let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("planora-cad"));
        Places::from_env(&exe, &|k| std::env::var_os(k), cfg!(windows))
    }

    /// Berechnet die Fundorte aus dem Pfad des Programms und den Umgebungswerten `env`
    /// (leere Werte zählen als nicht gesetzt). `windows` wählt die Ordner des Betriebssystems.
    pub fn from_env(exe: &Path, env: &dyn Fn(&str) -> Option<OsString>, windows: bool) -> Places {
        let var = |k: &str| env(k).filter(|v| !v.is_empty()).map(PathBuf::from);
        let exe_dir = exe
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        let home = || {
            var(if windows { "USERPROFILE" } else { "HOME" }).unwrap_or_else(|| PathBuf::from("."))
        };
        let mut bundled = vec![exe_dir.join("plugins")];
        if windows {
            let roaming = var("APPDATA").unwrap_or_else(|| home().join("AppData").join("Roaming"));
            let local = var("LOCALAPPDATA").unwrap_or_else(|| home().join("AppData").join("Local"));
            Places {
                bundled,
                user: roaming.join(WINDOWS_DIR).join("plugins"),
                cache: local.join(WINDOWS_DIR).join("plugin-cache"),
            }
        } else {
            bundled.push(
                exe_dir
                    .join("..")
                    .join("share")
                    .join(LINUX_DIR)
                    .join("plugins"),
            );
            let data = var("XDG_DATA_HOME").unwrap_or_else(|| home().join(".local").join("share"));
            let cache = var("XDG_CACHE_HOME").unwrap_or_else(|| home().join(".cache"));
            Places {
                bundled,
                user: data.join(LINUX_DIR).join("plugins"),
                cache: cache.join(LINUX_DIR).join("plugin-cache"),
            }
        }
    }

    /// Die eigenen Datenordner der Plug-ins (`plugin-data`, Vertrag 0.5): Geschwister des
    /// Plug-in-Ordners [`Places::user`], damit `scan` ihn nie als Plug-in sieht. Darunter je
    /// Plug-in `<id>/data` und `<id>/cache`.
    pub fn data(&self) -> PathBuf {
        self.user
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf)
            .join("plugin-data")
    }
}

/// Die Wurzel der eigenen Datenordner dieses Programms: `<Profil>\PlanoraCAD\plugin-data`
/// (Windows, Roaming), unter Linux neben dem Plug-in-Ordner (siehe [`Places::data`]).
pub fn plugin_data_root() -> PathBuf {
    Places::system().data()
}

/// Woher ein Plug-in kommt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Origin {
    /// Vom Installer mitgeliefert.
    Bundled,
    /// Vom Nutzer installiert.
    User,
    /// Ein Entwicklungsordner (Entwicklermodus): gewinnt gegen jeden anderen Fundort derselben
    /// Kennung, solange er startbar ist.
    Dev,
}

/// Ein gefundener Plug-in-Ordner. Mit `problem` ist er nicht startbar; `manifest` ist dann ein
/// Platzhalter (Kennung und Name = Ordnername, Version 0.0.0), damit die Verwaltung ihn zeigen kann.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub dir: PathBuf,
    pub origin: Origin,
    pub manifest: Manifest,
    pub problem: Option<String>,
    /// `herkunft.json` eines vom Nutzer installierten Ordners (beim Durchsuchen gelesen; so bleibt
    /// die Herkunft des vorigen Stands bekannt, auch wenn der Ordner inzwischen ersetzt ist).
    pub provenance: Option<Provenance>,
    /// Die Lizenzliste (`licenses.toml`) des Ordners; fehlt oder ist sie kaputt, bleibt das
    /// Plug-in trotzdem startbar (die Verwaltung zeigt dann „keine Angaben“).
    pub licenses: Licenses,
}

impl Found {
    /// Die Herkunft für [`Rights::carry_over`](crate::rights::Rights::carry_over): mitgeliefert,
    /// über einen Repo-Link oder aus einer Datei installiert.
    pub fn source(&self) -> Source {
        match (self.origin, &self.provenance) {
            (Origin::Bundled, _) => Source::Bundled,
            (Origin::User, Some(p)) => Source::link(&p.link),
            (Origin::User, None) => Source::File,
            (Origin::Dev, _) => Source::Dev,
        }
    }
}

const MANIFEST_FILE: &str = "plugin.toml";
const WASM_FILE: &str = "plugin.wasm";

/// Ein Platzhalter-Manifest für einen kaputten Ordner.
fn placeholder(dir_name: &str) -> Manifest {
    Manifest {
        id: dir_name.to_string(),
        name: dir_name.to_string(),
        version: semver::Version::new(0, 0, 0),
        api: String::new(),
        author: String::new(),
        license: String::new(),
        description: String::new(),
        rights: Default::default(),
        net_hosts: Vec::new(),
        memory_mb: 0,
        data_mb: 0,
        document_schema: None,
    }
}

/// Ist `api` keine unterstützte Fassung des Vertrags, die Meldung für Verwaltung und Installation
/// (Schlüssel `plugin-api-incompatible`); sonst `None`. Die einzige Stelle für diesen Text.
pub fn api_incompatible(api: &str) -> Option<String> {
    if planora_plugin_package::api_supported(api) {
        return None;
    }
    Some(tr!(
        "plugin-api-incompatible",
        api = api,
        needed = planora_plugin_api::API_VERSION
    ))
}

/// Liest einen Plug-in-Ordner ein (nur das Manifest; `plugin.wasm` muss da sein). `hint` ist die
/// Kennung, die ein Platzhalter bekommt (statt des Ordnernamens); das Entwicklungs-Plug-in bleibt
/// so bei seinem Eintrag, auch wenn sein Ordner verschwunden oder das Manifest kaputt ist. Bei
/// einem Entwicklungsordner muss der Ordnername nicht zur Kennung passen.
fn examine(dir: &Path, origin: Origin, hint: Option<&str>) -> Found {
    let dir_name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let broken = |problem: String| Found {
        dir: dir.to_path_buf(),
        origin,
        manifest: placeholder(hint.unwrap_or(&dir_name)),
        problem: Some(problem),
        provenance: None,
        licenses: read_licenses(dir),
    };
    let text = match std::fs::read_to_string(dir.join(MANIFEST_FILE)) {
        Ok(t) => t,
        Err(e) => {
            return broken(tr!(
                "plugin-dir-unreadable",
                file = MANIFEST_FILE,
                error = e.to_string()
            ));
        }
    };
    let manifest = match Manifest::parse(&text) {
        Ok(m) => m,
        Err(e) => return broken(crate::texts::coded(&e)),
    };
    let problem = if let Some(text) = api_incompatible(&manifest.api) {
        Some(text)
    } else if origin != Origin::Dev && manifest.id != dir_name {
        Some(tr!(
            "plugin-dir-id-mismatch",
            dir = dir_name,
            id = &manifest.id
        ))
    } else if !dir.join(WASM_FILE).is_file() {
        Some(tr!("plugin-dir-missing-file", file = WASM_FILE))
    } else {
        None
    };
    Found {
        dir: dir.to_path_buf(),
        origin,
        manifest,
        problem,
        provenance: match origin {
            Origin::User => read_provenance(dir),
            Origin::Bundled | Origin::Dev => None,
        },
        licenses: read_licenses(dir),
    }
}

/// Liest den Entwicklungsordner `dir` ein (Fundort [`Origin::Dev`]). `hint` ist die zuletzt
/// bekannte Kennung (für den Platzhalter, siehe oben).
pub fn examine_dev(dir: &Path, hint: Option<&str>) -> Found {
    examine(dir, Origin::Dev, hint)
}

/// Die Plug-in-Ordner direkt unter `root`, nach Namen sortiert. Versteckte Ordner (`.tmp-…`,
/// `.alt-…` einer laufenden oder abgebrochenen Installation) zählen nicht.
fn plugin_dirs(root: &Path) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter(|e| !e.file_name().to_string_lossy().starts_with('.'))
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs
}

/// Alle Plug-in-Ordner: erst die mitgelieferten, dann die installierten. Fehlende Fundorte sind
/// kein Fehler.
pub fn scan(places: &Places) -> Vec<Found> {
    let mut found = Vec::new();
    for root in &places.bundled {
        found.extend(
            plugin_dirs(root)
                .iter()
                .map(|d| examine(d, Origin::Bundled, None)),
        );
    }
    found.extend(
        plugin_dirs(&places.user)
            .iter()
            .map(|d| examine(d, Origin::User, None)),
    );
    found
}

/// Welcher von mehreren Fundorten derselben Kennung läuft: ein startbarer Entwicklungsordner immer
/// (er gewinnt gegen jede Version); sonst der startbare mit der höchsten Version, bei gleicher
/// Version der installierte (der Nutzer hat ihn bewusst eingespielt). Ist der Entwicklungsordner
/// nicht startbar (Ordner weg, Manifest kaputt), läuft der beste andere.
pub fn pick_active(found: &[Found]) -> Option<usize> {
    found
        .iter()
        .enumerate()
        .filter(|(_, f)| f.problem.is_none())
        .max_by(|(_, a), (_, b)| {
            (a.origin == Origin::Dev)
                .cmp(&(b.origin == Origin::Dev))
                .then(a.manifest.version.cmp(&b.manifest.version))
                .then(a.origin.cmp(&b.origin))
        })
        .map(|(i, _)| i)
}

/// Datei mit der Herkunft eines über den Repo-Link installierten Plug-ins.
const PROVENANCE_FILE: &str = "herkunft.json";

/// Woher ein über den Repo-Link installiertes Plug-in kommt: der Link
/// (`https://github.com/<besitzer>/<repo>`) und der Tag des installierten Releases. Steht in
/// `herkunft.json` im Plug-in-Ordner; ohne die Datei wird das Plug-in nie auf Updates geprüft.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Provenance {
    pub link: String,
    pub tag: String,
    /// Aus dem Plug-in-Katalog installiert (nur dann steht das Feld in der Datei; ein fehlender
    /// oder unlesbarer Wert gilt als falsch).
    #[serde(
        default,
        skip_serializing_if = "is_false",
        deserialize_with = "lenient_bool"
    )]
    pub catalog: bool,
}

fn is_false(b: &bool) -> bool {
    !*b
}

/// Liest einen Wahrheitswert nachsichtig: alles außer `true` gilt als falsch.
fn lenient_bool<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    let v = <serde_json::Value as serde::Deserialize>::deserialize(d)?;
    Ok(v.as_bool().unwrap_or(false))
}

/// Liest `herkunft.json` aus dem Plug-in-Ordner `dir` nachsichtig: fehlt die Datei, ist sie
/// kaputt oder fehlt ein Text (oder ist leer), gibt es keine Herkunft; weitere Felder werden
/// übergangen. Das Plug-in selbst bleibt davon unberührt.
pub fn read_provenance(dir: &Path) -> Option<Provenance> {
    let text = std::fs::read_to_string(dir.join(PROVENANCE_FILE)).ok()?;
    let p: Provenance = serde_json::from_str(&text).ok()?;
    (!p.link.is_empty() && !p.tag.is_empty()).then_some(p)
}

/// Schreibt `herkunft.json` in den Plug-in-Ordner `dir`.
pub fn write_provenance(dir: &Path, p: &Provenance) -> io::Result<()> {
    let text = serde_json::to_string_pretty(p).map_err(io::Error::other)?;
    std::fs::write(dir.join(PROVENANCE_FILE), text)
}

/// Installiert ein Paket für den Nutzer: entpackt nach `<user>/.tmp-<id>` (mit `herkunft.json`,
/// wenn `provenance` gegeben ist; aus einer Datei installiert ohne), schiebt ein altes
/// `<user>/<id>` nach `.alt-<id>`, benennt dann um und löscht das alte. Scheitert das Umbenennen,
/// kommt das alte zurück. Lässt sich das alte danach nicht löschen, gilt die Installation trotzdem
/// als gelungen: `.alt-<id>` bleibt liegen (siehe [`stale_old`], das Programm protokolliert es),
/// die nächste Installation und der nächste Programmstart ([`remove_stale_olds`]) versuchen es
/// erneut. Lässt sich ein solcher Rest auch dann nicht löschen, weicht die Installation auf
/// `.alt-<id>-<n>` aus, statt zu scheitern.
pub fn install(
    places: &Places,
    pkg: &Package,
    provenance: Option<&Provenance>,
) -> io::Result<PathBuf> {
    install_with(
        places,
        pkg,
        provenance,
        &|d| std::fs::remove_dir_all(d),
        &|from, to| std::fs::rename(from, to),
    )
}

/// Höchste Nummer `n` für ein ausweichendes `.alt-<id>-<n>`.
const MAX_OLD_SUFFIX: u32 = 100;

/// Die liegen gebliebenen alten Ordner einer Installation von `id`: `.alt-<id>` und
/// `.alt-<id>-<n>`, nach Namen sortiert. Endet eine andere Kennung auf `-<Zahl>`, kann ihr Rest
/// hier mitgezählt werden; das schadet nicht, Reste sind ohnehin zum Löschen da.
fn old_dirs(places: &Places, id: &str) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(&places.user) else {
        return Vec::new();
    };
    let base = format!(".alt-{id}");
    let mut dirs: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .filter(|e| {
            let name = e.file_name();
            let name = name.to_string_lossy();
            name == base.as_str()
                || name
                    .strip_prefix(base.as_str())
                    .and_then(|r| r.strip_prefix('-'))
                    .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
        })
        .map(|e| e.path())
        .collect();
    dirs.sort();
    dirs
}

/// Ein liegen gebliebener alter Ordner einer Installation (`.alt-<id>` oder `.alt-<id>-<n>`),
/// falls es einen gibt.
pub fn stale_old(places: &Places, id: &str) -> Option<PathBuf> {
    old_dirs(places, id).into_iter().next()
}

/// Versucht beim Programmstart, alle liegen gebliebenen alten Ordner (`.alt-…`) im
/// Benutzerordner zu löschen; was gesperrt ist, bleibt bis zum nächsten Versuch liegen. Nur
/// aufrufen, solange keine Installation läuft.
pub fn remove_stale_olds(places: &Places) {
    let Ok(read) = std::fs::read_dir(&places.user) else {
        return;
    };
    for e in read.filter_map(Result::ok) {
        if e.file_type().is_ok_and(|t| t.is_dir())
            && e.file_name().to_string_lossy().starts_with(".alt-")
        {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// [`install`] mit einstellbarem Löschen des alten Ordners und Umbenennen (für die Tests, in
/// denen das misslingt).
fn install_with(
    places: &Places,
    pkg: &Package,
    provenance: Option<&Provenance>,
    remove_old: &dyn Fn(&Path) -> io::Result<()>,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> io::Result<PathBuf> {
    // Vor dem Kopieren ablehnen: ein Paket mit fremdem `api` hinterlässt nichts im Plug-in-Ordner.
    if let Some(text) = api_incompatible(&pkg.manifest.api) {
        return Err(io::Error::new(io::ErrorKind::InvalidData, text));
    }
    let id = &pkg.manifest.id;
    std::fs::create_dir_all(&places.user)?;
    let target = places.user.join(id);
    let tmp = places.user.join(format!(".tmp-{id}"));
    if tmp.exists() {
        std::fs::remove_dir_all(&tmp)?;
    }
    let old = free_old(places, id, remove_old)?;
    let unpacked = pkg
        .unpack_to(&tmp)
        .and_then(|()| provenance.map_or(Ok(()), |p| write_provenance(&tmp, p)));
    if let Err(e) = unpacked {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    let had_old = target.exists();
    if had_old && let Err(e) = rename(&target, &old) {
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    if let Err(e) = rename(&tmp, &target) {
        if had_old {
            let _ = rename(&old, &target);
        }
        let _ = std::fs::remove_dir_all(&tmp);
        return Err(e);
    }
    if had_old {
        // Das neue ist schon an seinem Platz: ein Fehler beim Aufräumen macht es nicht ungültig.
        let _ = remove_old(&old);
    }
    Ok(target)
}

/// Räumt die liegen gebliebenen alten Ordner von `id` weg (was gesperrt ist, bleibt) und gibt
/// den freien Namen für den alten Stand zurück: `.alt-<id>`, sonst `.alt-<id>-<n>`. Ist keiner
/// frei, kommt der Fehler beim Löschen von `.alt-<id>`.
fn free_old(
    places: &Places,
    id: &str,
    remove_old: &dyn Fn(&Path) -> io::Result<()>,
) -> io::Result<PathBuf> {
    let base = places.user.join(format!(".alt-{id}"));
    let mut base_error = None;
    for left in old_dirs(places, id) {
        if let Err(e) = remove_old(&left)
            && left == base
        {
            base_error = Some(e);
        }
    }
    std::iter::once(base.clone())
        .chain((2..=MAX_OLD_SUFFIX).map(|n| places.user.join(format!(".alt-{id}-{n}"))))
        .find(|p| !p.exists())
        .ok_or_else(|| base_error.unwrap_or_else(|| io::Error::from(io::ErrorKind::AlreadyExists)))
}

/// Entfernt ein vom Nutzer installiertes Plug-in. Mitgelieferte lassen sich nicht entfernen.
pub fn uninstall(places: &Places, id: &str) -> io::Result<()> {
    let installed = scan(places)
        .into_iter()
        .find(|f| f.origin == Origin::User && f.manifest.id == id);
    match installed {
        Some(f) => std::fs::remove_dir_all(f.dir),
        None => Err(io::Error::new(
            io::ErrorKind::NotFound,
            tr!("plugin-not-user-installed", id = id),
        )),
    }
}

/// Liest `plugin.wasm` und die Sprachdateien (`languages/<id>.ftl`) eines Plug-in-Ordners.
pub fn read_files(dir: &Path) -> io::Result<(Vec<u8>, BTreeMap<String, String>)> {
    let wasm_path = dir.join(WASM_FILE);
    if std::fs::metadata(&wasm_path)?.len() > MAX_WASM {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            tr!(
                "plugin-wasm-too-large",
                file = WASM_FILE,
                max_mib = (MAX_WASM >> 20).to_string()
            ),
        ));
    }
    let wasm = std::fs::read(wasm_path)?;
    let mut languages = BTreeMap::new();
    if let Ok(read) = std::fs::read_dir(dir.join("languages")) {
        for entry in read.filter_map(Result::ok) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Some(id) = name.strip_suffix(".ftl")
                && !id.is_empty()
                && let Ok(text) = std::fs::read_to_string(entry.path())
            {
                languages.insert(id.to_string(), text);
            }
        }
    }
    Ok((wasm, languages))
}

/// Ein `Hasher`, der alle Bytes in SHA-256 schreibt (für den Verträglichkeits-Hash der Engine,
/// der nur `Hash` anbietet).
struct ShaHasher(Sha256);

impl Hasher for ShaHasher {
    fn write(&mut self, bytes: &[u8]) {
        self.0.update(bytes);
    }

    fn finish(&self) -> u64 {
        0
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Der Schlüssel im Zwischenspeicher: SHA-256 des WebAssembly-Codes und der
/// Verträglichkeits-Hash der Engine (wasmtime-Version, Einstellungen, Prozessor).
fn cache_key(engine: &wasmtime::Engine, wasm: &[u8]) -> String {
    let mut compat = ShaHasher(Sha256::new());
    engine.precompile_compatibility_hash().hash(&mut compat);
    let compat = compat.0.finalize();
    format!("{}-{}", hex(&Sha256::digest(wasm)), hex(&compat[..8]))
}

/// Lädt die Komponente zu `wasm` aus dem Zwischenspeicher `cache` oder übersetzt sie und legt sie
/// dort ab (`<cache>/<schlüssel>.cwasm`). Eine kaputte oder unlesbare Datei wird neu übersetzt;
/// lässt sich der Zwischenspeicher nicht schreiben, läuft das Plug-in trotzdem.
pub fn load_component(
    engine: &Engine,
    cache: &Path,
    wasm: &[u8],
) -> Result<Component, PluginError> {
    load_component_in(engine, Some(cache), wasm)
}

/// Wie [`load_component`], ohne Zwischenspeicher (`cache` = `None`): so landet ein Entwicklungsstand,
/// der sich ständig ändert, nicht im Zwischenspeicher.
pub fn load_component_in(
    engine: &Engine,
    cache: Option<&Path>,
    wasm: &[u8],
) -> Result<Component, PluginError> {
    let inner = engine.wasmtime();
    let file = cache.map(|c| c.join(format!("{}.cwasm", cache_key(inner, wasm))));
    // Die Datei wird ganz gelesen statt eingeblendet: so bleibt sie unter Windows nicht gesperrt,
    // solange die Instanz läuft, und lässt sich reparieren oder aufräumen.
    if let Some(file) = &file
        && let Ok(bytes) = std::fs::read(file)
    {
        // SAFETY: `deserialize` vertraut den Bytes als Maschinencode und prüft sie nicht gegen
        // Manipulation. Das ist nur vertretbar, weil ausschließlich unser eigener
        // Zwischenspeicher-Ordner im Benutzerprofil gelesen wird: Die Datei wurde von `serialize`
        // dieser Funktion geschrieben (atomar: Temp-Datei und Umbenennen), ihr Name enthält
        // SHA-256 des Codes und den Verträglichkeits-Hash der Engine. Wer dort schreiben kann,
        // kann auch das Programm selbst austauschen. wasmtime prüft Kopf und Einstellungen nur
        // gegen Versehen (andere Version, abgeschnittene Datei), nicht gegen Angriffe; dann wird
        // neu übersetzt.
        if let Ok(c) = unsafe { Component::deserialize(inner, &bytes) } {
            return Ok(c);
        }
    }
    let component = Component::new(inner, wasm)
        .map_err(|e| PluginError::Load(tr!("plugin-compile-failed", error = format!("{e:#}"))))?;
    if let Some(file) = &file
        && let Ok(bytes) = component.serialize()
    {
        let _ = write_atomic(file, &bytes);
    }
    Ok(component)
}

/// Räumt den Zwischenspeicher `cache` auf: löscht jede Datei `<schlüssel>.cwasm`, die zu keinem
/// `plugin.wasm` der Plug-in-Ordner `dirs` gehört. Verglichen wird der SHA-256 des Codes (erster
/// Teil des Schlüssels); mit `engine` der ganze Schlüssel, so fallen auch Einträge einer anderen
/// wasmtime-Version oder Einstellung weg. Fehler werden übergangen (dann bleibt der Eintrag).
/// Liest alle `plugin.wasm`: nur in einem Hintergrund-Thread rufen.
pub fn prune_cache(engine: Option<&Engine>, cache: &Path, dirs: &[PathBuf]) {
    let Ok(read) = std::fs::read_dir(cache) else {
        return;
    };
    let mut keep = std::collections::BTreeSet::new();
    for dir in dirs {
        let Ok(wasm) = std::fs::read(dir.join(WASM_FILE)) else {
            continue;
        };
        keep.insert(match engine {
            Some(e) => cache_key(e.wasmtime(), &wasm),
            None => hex(&Sha256::digest(&wasm)),
        });
    }
    for entry in read.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(key) = name.strip_suffix(".cwasm") else {
            continue;
        };
        if key.starts_with('.') {
            continue;
        }
        let wanted = match engine {
            Some(_) => keep.contains(key),
            None => key.split('-').next().is_some_and(|sha| keep.contains(sha)),
        };
        if !wanted {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Schreibt `bytes` über eine Temp-Datei im selben Ordner und benennt sie dann um.
fn write_atomic(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let dir = file.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let tmp = dir.join(format!(
        ".tmp-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        file.file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default()
    ));
    let result = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, file));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paket() -> Package {
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/data/beispiel-hallo.pcplugin"
        );
        Package::read(&std::fs::read(file).unwrap()).unwrap()
    }

    #[test]
    fn failed_cleanup_still_installs() {
        let root = std::env::temp_dir().join(format!(
            "planora-plugin-places-aufraeumen-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let p = Places {
            bundled: Vec::new(),
            user: root.join("benutzer"),
            cache: root.join("cache"),
        };
        let pkg = paket();
        install(&p, &pkg, None).unwrap();
        let fail = |_: &Path| -> io::Result<()> { Err(io::Error::other("gesperrt")) };
        // Das alte lässt sich nicht löschen: trotzdem installiert, das neue liegt am Platz.
        let prov = Provenance {
            link: "https://github.com/a/b".into(),
            tag: "v0.1.0".into(),
            catalog: false,
        };
        let dir = install_with(&p, &pkg, Some(&prov), &fail, &rename_ok).unwrap();
        assert_eq!(read_provenance(&dir), Some(prov));
        assert!(stale_old(&p, &pkg.manifest.id).is_some());
        // Die nächste Installation räumt es weg.
        install(&p, &pkg, None).unwrap();
        assert_eq!(stale_old(&p, &pkg.manifest.id), None);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn rename_ok(from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    fn orte(name: &str) -> (PathBuf, Places) {
        let root = std::env::temp_dir().join(format!(
            "planora-plugin-places-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        let p = Places {
            bundled: Vec::new(),
            user: root.join("benutzer"),
            cache: root.join("cache"),
        };
        (root, p)
    }

    #[test]
    fn undeletable_stale_old_does_not_block_install() {
        let (root, p) = orte("alt-gesperrt");
        let pkg = paket();
        let id = pkg.manifest.id.clone();
        install(&p, &pkg, None).unwrap();
        let fail = |_: &Path| -> io::Result<()> { Err(io::Error::other("gesperrt")) };
        // Erste Neuinstallation: das alte bleibt als `.alt-<id>` liegen.
        install_with(&p, &pkg, None, &fail, &rename_ok).unwrap();
        assert_eq!(stale_old(&p, &id), Some(p.user.join(format!(".alt-{id}"))));
        // Zweite: `.alt-<id>` lässt sich weiter nicht löschen, die Installation weicht aus.
        let dir = install_with(&p, &pkg, None, &fail, &rename_ok).unwrap();
        assert!(dir.join("plugin.toml").is_file());
        assert!(p.user.join(format!(".alt-{id}-2")).is_dir());
        // Eine spätere Installation ohne Sperre räumt alle Reste weg.
        install(&p, &pkg, None).unwrap();
        assert_eq!(stale_old(&p, &id), None);
        assert!(!p.user.join(format!(".alt-{id}-2")).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn stale_olds_removed_at_start() {
        let (root, p) = orte("alt-start");
        let pkg = paket();
        let id = pkg.manifest.id.clone();
        install(&p, &pkg, None).unwrap();
        let fail = |_: &Path| -> io::Result<()> { Err(io::Error::other("gesperrt")) };
        install_with(&p, &pkg, None, &fail, &rename_ok).unwrap();
        install_with(&p, &pkg, None, &fail, &rename_ok).unwrap();
        assert_eq!(old_dirs(&p, &id).len(), 2);
        remove_stale_olds(&p);
        assert_eq!(stale_old(&p, &id), None);
        assert!(
            p.user.join(&id).join("plugin.toml").is_file(),
            "das Plug-in bleibt"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn failed_install_rolls_back() {
        let (root, p) = orte("rueckbau");
        let pkg = paket();
        let id = pkg.manifest.id.clone();
        install(&p, &pkg, None).unwrap();
        std::fs::write(p.user.join(&id).join("marker.txt"), "alt").unwrap();
        // Das zweite Umbenennen (der neue Stand an seinen Platz) scheitert; das dritte bringt den
        // alten Stand zurück.
        let calls = std::cell::Cell::new(0);
        let rename = |from: &Path, to: &Path| -> io::Result<()> {
            calls.set(calls.get() + 1);
            if calls.get() == 2 {
                Err(io::Error::other("gesperrt"))
            } else {
                std::fs::rename(from, to)
            }
        };
        let remove = |d: &Path| std::fs::remove_dir_all(d);
        assert!(install_with(&p, &pkg, None, &remove, &rename).is_err());
        assert_eq!(
            calls.get(),
            3,
            "umbenannt: alt weg, neu (scheitert), alt zurück"
        );
        assert_eq!(
            std::fs::read_to_string(p.user.join(&id).join("marker.txt")).unwrap(),
            "alt",
            "der alte Stand liegt wieder an seinem Ort"
        );
        assert_eq!(stale_old(&p, &id), None, "kein Rest von .alt");
        assert!(
            !p.user.join(format!(".tmp-{id}")).exists(),
            "kein Rest von .tmp"
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
