//! Das Manifest `plugin.toml` eines Plug-in-Pakets: Kennung, Version, gewünschte Rechte.
//!
//! Unbekannte Schlüssel werden bewusst nicht abgelehnt, damit neuere Pakete lesbar bleiben.

use crate::code::Coded;
use serde::Deserialize;
use std::collections::BTreeSet;

/// Ein Recht, das ein Plug-in beantragen kann.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Right {
    /// Zugriff auf die Rechner in `net-hosts`.
    Net,
    /// Zugriff auf einen vom Nutzer gewählten Ordner.
    FsFolder,
    /// Das Modell lesen.
    ModelRead,
    /// Das Modell ändern.
    ModelWrite,
}

impl Right {
    /// Die Kennung im Manifest.
    pub fn id(self) -> &'static str {
        match self {
            Right::Net => "net",
            Right::FsFolder => "fs-folder",
            Right::ModelRead => "model-read",
            Right::ModelWrite => "model-write",
        }
    }

    /// Das Recht zu einer Kennung aus dem Manifest oder der Konfiguration.
    pub fn from_id(id: &str) -> Option<Right> {
        [
            Right::Net,
            Right::FsFolder,
            Right::ModelRead,
            Right::ModelWrite,
        ]
        .into_iter()
        .find(|r| r.id() == id)
    }

    /// Setzt der Host das Recht ohne Programmdienste um? Nur `net`. `fs-folder`, `model-read` und
    /// `model-write` sind erst mit Programmdiensten (`HostServices` des Hosts), die sie anbieten,
    /// verfügbar (`PluginHost::right_available`).
    /// Ein nicht verfügbares Recht lehnt der Host ohne Nachfrage ab, der Installationsdialog zeigt
    /// es als „noch nicht verfügbar“.
    pub fn available(self) -> bool {
        self == Right::Net
    }
}

/// Warum ein Manifest nicht gelesen wurde. Die Kennung und die Werte stehen in [`Coded`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ManifestError {
    Toml(String),
    BadId(String),
    BadVersion(String),
    UnknownRight(String),
    NetWithoutHosts,
    HostsWithoutNet,
    BadHost(String),
    BadMemory(u32),
    BadData(u32),
    Empty(&'static str),
}

impl Coded for ManifestError {
    fn code(&self) -> &'static str {
        match self {
            ManifestError::Toml(_) => "manifest-toml",
            ManifestError::BadId(_) => "manifest-bad-id",
            ManifestError::BadVersion(_) => "manifest-bad-version",
            ManifestError::UnknownRight(_) => "manifest-unknown-right",
            ManifestError::NetWithoutHosts => "manifest-net-without-hosts",
            ManifestError::HostsWithoutNet => "manifest-hosts-without-net",
            ManifestError::BadHost(_) => "manifest-bad-host",
            ManifestError::BadMemory(_) => "manifest-bad-memory",
            ManifestError::BadData(_) => "manifest-bad-data",
            ManifestError::Empty(_) => "manifest-empty",
        }
    }

    fn args(&self) -> Vec<(&'static str, String)> {
        match self {
            ManifestError::Toml(e) => vec![("error", e.clone())],
            ManifestError::BadId(id) => vec![("id", id.clone())],
            ManifestError::BadVersion(v) => vec![("version", v.clone())],
            ManifestError::UnknownRight(r) => vec![("right", r.clone())],
            ManifestError::NetWithoutHosts | ManifestError::HostsWithoutNet => Vec::new(),
            ManifestError::BadHost(h) => vec![("host", h.clone())],
            ManifestError::BadMemory(m) | ManifestError::BadData(m) => {
                vec![("value", m.to_string())]
            }
            ManifestError::Empty(field) => vec![("field", (*field).to_string())],
        }
    }
}

/// Nur fürs Protokoll (Kennung und Werte); Nutzer sehen den übersetzten Text.
impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        crate::code::log_form(self, f)
    }
}

impl std::error::Error for ManifestError {}

/// Der Arbeitsspeicher, wenn das Manifest nichts angibt (in MiB).
const DEFAULT_MEMORY_MB: u32 = 512;
/// Größter erlaubter Arbeitsspeicher (in MiB).
const MAX_MEMORY_MB: u32 = 4096;
/// Platz im eigenen Datenordner, wenn das Manifest nichts angibt (in MiB, Daten und
/// Zwischenspeicher zusammen).
pub const DEFAULT_DATA_MB: u32 = 1024;
/// Größter erlaubter Platz im eigenen Datenordner (in MiB).
const MAX_DATA_MB: u32 = 16384;
/// Längste Kennung.
const MAX_ID_LEN: usize = 64;

/// Der Inhalt von `plugin.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: semver::Version,
    pub api: String,
    pub author: String,
    pub license: String,
    pub description: String,
    pub rights: BTreeSet<Right>,
    pub net_hosts: Vec<String>,
    pub memory_mb: u32,
    /// Platz im eigenen Datenordner (`data-mb`, Vertrag 0.5): Daten, Zwischenspeicher und offene
    /// Zwischendateien zusammen, in MiB.
    pub data_mb: u32,
    /// Schema der Daten, die das Plug-in im Dokument ablegt (`document-schema`, Vertrag 0.2).
    /// Ein älteres Schema im Dokument stellt das Plug-in beim Öffnen um (`section-upgrade`), ein
    /// neueres macht den Abschnitt nur lesbar; ohne Angabe prüft das Programm das Schema nicht.
    pub document_schema: Option<u32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Raw {
    id: String,
    name: String,
    version: String,
    api: String,
    #[serde(default)]
    author: String,
    license: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    rights: Vec<String>,
    #[serde(default)]
    net_hosts: Vec<String>,
    #[serde(default = "default_memory")]
    memory_mb: u32,
    #[serde(default = "default_data")]
    data_mb: u32,
    #[serde(default)]
    document_schema: Option<u32>,
}

fn default_memory() -> u32 {
    DEFAULT_MEMORY_MB
}

fn default_data() -> u32 {
    DEFAULT_DATA_MB
}

/// Muster `^[a-z0-9]+(\.[a-z0-9-]+)+$`, höchstens 64 Zeichen.
fn valid_id(id: &str) -> bool {
    if id.is_empty() || id.len() > MAX_ID_LEN {
        return false;
    }
    let mut parts = id.split('.');
    let first = parts.next().unwrap_or("");
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    if first.is_empty() || !first.chars().all(plain) {
        return false;
    }
    let mut rest = 0;
    for part in parts {
        rest += 1;
        if part.is_empty() || !part.chars().all(|c| plain(c) || c == '-') {
            return false;
        }
    }
    rest > 0
}

/// Nur ein Rechnername: Buchstaben, Ziffern, Punkte, Bindestriche; keine leeren Teile. Keine
/// Zahlen-Adressen: das letzte Label weder nur Ziffern noch `0x` mit Hexziffern (Schreibweisen einer
/// IP-Adresse wie `127.0x1`), nicht nur Ziffern und Punkte.
fn valid_host(host: &str) -> bool {
    let last = host.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let hex = last
        .strip_prefix("0x")
        .is_some_and(|h| h.chars().all(|c| c.is_ascii_hexdigit()));
    let numeric = last.chars().all(|c| c.is_ascii_digit())
        || hex
        || host.chars().all(|c| c.is_ascii_digit() || c == '.');
    !numeric
        && !host.is_empty()
        && host.len() <= 253
        && host
            .split('.')
            .all(|l| !l.is_empty() && !l.starts_with('-') && !l.ends_with('-'))
        && host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
}

impl Manifest {
    /// Liest und prüft den Text von `plugin.toml`.
    pub fn parse(text: &str) -> Result<Manifest, ManifestError> {
        let raw: Raw = toml::from_str(text).map_err(|e| ManifestError::Toml(e.to_string()))?;
        if !valid_id(&raw.id) {
            return Err(ManifestError::BadId(raw.id));
        }
        if raw.name.trim().is_empty() {
            return Err(ManifestError::Empty("name"));
        }
        let version = semver::Version::parse(&raw.version)
            .map_err(|_| ManifestError::BadVersion(raw.version.clone()))?;
        if raw.api.trim().is_empty() {
            return Err(ManifestError::Empty("api"));
        }
        if raw.license.trim().is_empty() {
            return Err(ManifestError::Empty("license"));
        }
        let mut rights = BTreeSet::new();
        for id in &raw.rights {
            rights
                .insert(Right::from_id(id).ok_or_else(|| ManifestError::UnknownRight(id.clone()))?);
        }
        let has_net = rights.contains(&Right::Net);
        if has_net && raw.net_hosts.is_empty() {
            return Err(ManifestError::NetWithoutHosts);
        }
        if !has_net && !raw.net_hosts.is_empty() {
            return Err(ManifestError::HostsWithoutNet);
        }
        if let Some(bad) = raw.net_hosts.iter().find(|h| !valid_host(h)) {
            return Err(ManifestError::BadHost(bad.clone()));
        }
        if raw.memory_mb == 0 || raw.memory_mb > MAX_MEMORY_MB {
            return Err(ManifestError::BadMemory(raw.memory_mb));
        }
        if raw.data_mb == 0 || raw.data_mb > MAX_DATA_MB {
            return Err(ManifestError::BadData(raw.data_mb));
        }
        Ok(Manifest {
            id: raw.id,
            name: raw.name,
            version,
            api: raw.api,
            author: raw.author,
            license: raw.license,
            description: raw.description,
            rights,
            net_hosts: raw.net_hosts,
            memory_mb: raw.memory_mb,
            data_mb: raw.data_mb,
            document_schema: raw.document_schema,
        })
    }
}
