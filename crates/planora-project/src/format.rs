//! Die Typen der Versionsdatei (Format 1 bis 11). Unabhängig von den internen Strukturen.
//! Absichtlich ohne `deny_unknown_fields`: unbekannte Felder in bekannten Versionen werden
//! ignoriert (unbekannte **Feldschlüssel** in einer Formeltabelle sind dagegen Daten und werden
//! beim Lesen abgelehnt, siehe `convert.rs`).

use planora_i18n::tr;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct VersionFile {
    pub format: u32,
    pub marker: usize,
    pub naechste_id: u64,
    pub features: Vec<FeatureDto>,
    /// Netze der Netz-Körper (ab Format 3, Plan P12). Fehlt das Feld oder ist die Liste leer,
    /// bleibt die Datei Byte für Byte wie in Format 1 und 2.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub netze: Vec<MeshDto>,
    /// Zeichnungen (ab Format 4, Teilprojekt 11). Fehlt das Feld oder ist die Liste leer,
    /// bleibt die Datei Byte für Byte wie in Format 1 bis 3. Schon beim Lesen begrenzt, damit
    /// eine feindliche Datei keine riesige Liste anlegen lässt.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_drawings"
    )]
    pub zeichnungen: Vec<ZeichnungDto>,
    /// Nächste Zeichnungskennung; 0 oder fehlend heißt „aus den Kennungen ableiten“.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechste_zeichnung: u64,
    /// Projektangaben für das Schriftfeld (ab Format 6). Fehlt das Feld, bleibt die Datei Byte
    /// für Byte wie in Format 1 bis 5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projektangaben: Option<ProjektangabenDto>,
    /// Eigene Texte der Stücklistenzeilen (ab Format 7). Leer heißt: fehlt, damit alte Dateien
    /// Byte für Byte bleiben. Schon beim Lesen begrenzt.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_overrides"
    )]
    pub stueckliste: Vec<StuecklisteZeileDto>,
    /// Parametertabelle (ab Format 9). Leer heißt: fehlt, damit alte Dateien Byte für Byte
    /// bleiben. Beim Lesen auf eins über dem Höchstwert begrenzt, die Prüfung danach meldet die
    /// zu lange Tabelle im Klartext.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_parameters"
    )]
    pub parameter: Vec<ParameterDto>,
    /// Nächste Parameterkennung (ab Format 9); nur mit Parametern geschrieben, 0 oder fehlend
    /// heißt „aus den Kennungen ableiten“.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechster_parameter: u64,
    /// Rückrollstellen je Körper (nur Format 11, Verlaufsleiste; es gibt sie nicht mehr). Wird
    /// nur noch gelesen und gezählt, nie geschrieben; leer heißt: fehlt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rueckrollstellen: Vec<u64>,
    /// Was im Browser ausgeblendet ist (ab Format 16). Fehlt im Grundzustand, damit alte Dateien
    /// Byte für Byte bleiben.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sichtbarkeit: Option<SichtbarkeitDto>,
    /// Skizzengruppen im Browser (ab Format 22, Skizzen 11b) in Browser-Reihenfolge. Leer heißt:
    /// fehlt, damit alte Dateien Byte für Byte bleiben. Schon beim Lesen begrenzt.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_sketch_groups"
    )]
    pub skizzengruppen: Vec<SkizzengruppeDto>,
    /// Nächste Kennung einer Skizzengruppe (ab Format 22); 0 oder fehlend heißt „aus den
    /// Kennungen ableiten“ (größte + 1). Fehlt ohne Gruppen, damit alte Dateien Byte für Byte
    /// bleiben.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechste_gruppe: u64,
    /// Anzeigeschalter je Skizze (ab Format 23, Skizzen 12), aufsteigend nach Skizze; nur
    /// Skizzen, bei denen ein Schalter von der Vorgabe abweicht. Leer heißt: fehlt, damit alte
    /// Dateien Byte für Byte bleiben. Schon beim Lesen begrenzt.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_sketch_display"
    )]
    pub skizzenanzeige: Vec<SkizzenanzeigeDto>,
    /// Plug-in-Abschnitte (ab Format 24, Plug-ins Etappe 2) je Plug-in-Kennung: nur ein Verweis,
    /// die Bytes liegen in `plugin-daten/<sha256>.bin` im Dokumentordner. Leer heißt: fehlt,
    /// damit alte Dateien Byte für Byte bleiben.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub plugin_abschnitte: BTreeMap<String, PluginAbschnittDto>,
    /// Material und Schwerpunkt-Analysen (ab Format 25, Material 10b). Fehlt im Grundzustand,
    /// damit alte Dateien Byte für Byte bleiben; Listen schon beim Lesen begrenzt, unbekannte
    /// Felder werden ignoriert.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub materialien: Option<MaterialienDto>,
    /// Erscheinungsbilder (ab Format 27, Erscheinungsbild §9): Kopien, eigene Farben, Körper-
    /// und Flächen-Überschreibungen. Fehlt im Grundzustand, damit alte Dateien Byte für Byte
    /// bleiben; Listen schon beim Lesen begrenzt, unbekannte Felder werden ignoriert.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub erscheinungsbilder: Option<ErscheinungsbilderDto>,
    /// Zeitleistengruppen (ab Format 28) in Listenordnung: Name und Schritte, keine Kennungen
    /// (die vergibt das Lesen). Leer heißt: fehlt, damit alte Dateien Byte für Byte bleiben.
    /// Schon beim Lesen begrenzt.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_timeline_groups"
    )]
    pub zeitleistengruppen: Vec<ZeitleistengruppeDto>,
    /// Auswahlsätze (ab Format 37, TP 8) in Browser-Reihenfolge. Leer heißt: fehlt, damit alte
    /// Dateien Byte für Byte bleiben. Schon beim Lesen begrenzt.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_selection_sets"
    )]
    pub auswahlsaetze: Vec<AuswahlsatzDto>,
    /// Nächste Kennung eines Auswahlsatzes (ab Format 37); nur mit Sätzen geschrieben, 0 oder
    /// fehlend heißt „aus den Kennungen ableiten“ (größte + 1).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechster_auswahlsatz: u64,
    /// Benannte Ansichten, Home-Ansicht und Rahmen „Vorne“ (ab Format 40, TP 8 Etappe 2). Fehlt
    /// ohne diese Inhalte, damit alte Dateien Byte für Byte bleiben.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benannte_ansichten: Option<AnsichtenDto>,
    /// Bilder der Leinwände (ab Format 19, Skizzen 9): Kennung, Format und Base64 der Datei-Bytes,
    /// in jeder Version erneut (wie `netze`). Leer heißt: fehlt, damit alte Dateien Byte für Byte
    /// bleiben. Steht hinten, weil die Daten lang sind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bilder: Vec<ImageDto>,
    /// Formen der STEP-Körper (ab Format 10, Teilprojekt STEP-Import): je benutzte Form der
    /// normalisierte STEP-Text, in jeder Version erneut. Leer heißt: fehlt, damit alte Dateien
    /// Byte für Byte bleiben. Steht am Ende, weil die Texte lang sind.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub step_formen: Vec<StepFormDto>,
}

/// Verweis auf einen Plug-in-Abschnitt (ab Format 24): Schema-Version des Plug-ins, Dateiname
/// `<sha256-hex>.bin` in `plugin-daten/` und Länge in Bytes.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PluginAbschnittDto {
    pub schema: u32,
    pub datei: String,
    pub groesse: u64,
}

/// Höchstzahl der Plug-in-Abschnitte, die beim Lesen angenommen wird.
pub const MAX_FILE_PLUGIN_SECTIONS: usize = 10_000;

/// Eine Skizzengruppe (ab Format 22): Kennung, Name, übergeordnete Gruppe (fehlt oben),
/// ausgeblendet (`aus`, fehlt, wenn sichtbar) und die Feature-Kennungen der Skizzen darin.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SkizzengruppeDto {
    pub kennung: u64,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eltern: Option<u64>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
    #[serde(default)]
    pub skizzen: Vec<u64>,
}

/// Eine Zeitleistengruppe (ab Format 28): Name und die Feature-Kennungen ihrer Schritte in
/// Listenordnung.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ZeitleistengruppeDto {
    pub name: String,
    #[serde(default)]
    pub schritte: Vec<u64>,
}

/// Höchstzahl der Zeitleistengruppen, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_TIMELINE_GROUPS: usize = 10_000;

fn de_timeline_groups<'de, D>(d: D) -> Result<Vec<ZeitleistengruppeDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_TIMELINE_GROUPS, || {
        tr!("proj-l-timeline-groups")
    })
}

/// Ein Auswahlsatz (ab Format 37): Kennung, Name und Elemente in der Reihenfolge der Auswahl.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AuswahlsatzDto {
    pub kennung: u64,
    pub name: String,
    #[serde(default, deserialize_with = "de_selection_set_items")]
    pub elemente: Vec<SatzelementDto>,
}

/// Ansichten des Dokuments (ab Format 40): Home, Rahmen „Vorne“ und die benannten Ansichten.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AnsichtenDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<HomeAnsichtDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vorne: Option<FrameDto>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_named_views"
    )]
    pub benannt: Vec<BenannteAnsichtDto>,
    /// Nächste Kennung einer benannten Ansicht; 0 oder fehlend heißt „aus den Kennungen
    /// ableiten“ (größte + 1).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechste_kennung: u64,
}

/// Die Home-Ansicht: Kamera und ob beim Aufrufen eingepasst wird.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct HomeAnsichtDto {
    pub kamera: KameraDto,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub einpassen: bool,
}

/// Eine benannte Ansicht: Kennung, Name und Kamera.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BenannteAnsichtDto {
    pub kennung: u64,
    pub name: String,
    pub kamera: KameraDto,
}

/// Eine gespeicherte Kamera: Ziel, Abstand, Drehung (x, y, z, w) und Kameraart.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KameraDto {
    pub ziel: V3,
    pub abstand: f64,
    pub drehung: [f64; 4],
    pub art: KameraartDto,
}

/// Kameraart einer gespeicherten Ansicht.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KameraartDto {
    Orthografisch,
    Perspektivisch,
    PerspektivischOrthoFlaechen,
}

/// Höchstzahl der benannten Ansichten, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_NAMED_VIEWS: usize = 10_000;

fn de_named_views<'de, D>(d: D) -> Result<Vec<BenannteAnsichtDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_NAMED_VIEWS, || tr!("proj-l-named-views"))
}

/// Ein Element eines Auswahlsatzes (ab Format 37): stabile Bezüge wie in den Features.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum SatzelementDto {
    Koerper {
        koerper: BodyRefDto,
    },
    Flaeche {
        flaeche: FaceRefDto,
    },
    Kante {
        kante: EdgeRefDto,
    },
    Ecke {
        kante: EdgeRefDto,
        ende: bool,
    },
    Skizzenkurve {
        skizze: u64,
        kurve: usize,
    },
    Skizzenpunkt {
        skizze: u64,
        punkt: usize,
    },
    /// Konstruktionsebene (Feature).
    Ebene {
        feature: u64,
    },
    /// Konstruktionsachse (Feature).
    Achse {
        feature: u64,
    },
    /// Grundebene des Ursprungs: `"xy"`, `"xz"` oder `"yz"`.
    Ursprungsebene {
        ebene: String,
    },
    /// Achse des Ursprungs: `"x"`, `"y"` oder `"z"`.
    Ursprungsachse {
        achse: String,
    },
    Leinwand {
        feature: u64,
    },
    Netz {
        netz: u64,
    },
}

/// Höchstzahl der Auswahlsätze, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_SELECTION_SETS: usize = 10_000;
/// Höchstzahl der Elemente eines Auswahlsatzes, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_SELECTION_SET_ITEMS: usize = 1_000_000;

fn de_selection_sets<'de, D>(d: D) -> Result<Vec<AuswahlsatzDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_SELECTION_SETS, || tr!("proj-l-selection-sets"))
}

fn de_selection_set_items<'de, D>(d: D) -> Result<Vec<SatzelementDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_SELECTION_SET_ITEMS, || {
        tr!("proj-l-selection-sets")
    })
}

/// Höchstzahl der Skizzengruppen, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_SKETCH_GROUPS: usize = 10_000;

fn de_sketch_groups<'de, D>(d: D) -> Result<Vec<SkizzengruppeDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_SKETCH_GROUPS, || tr!("proj-l-sketch-groups"))
}

/// Höchstzahl der Materialien im Entwurf, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_MATERIALS: usize = 1_000;
/// Höchstzahl der Materialzuweisungen, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_MATERIAL_ASSIGNED: usize = 100_000;
/// Höchstzahl der Analysen (Schwerpunkte, Querschnitte, Zebras, Krümmungskarten und
/// Minimalradius-Analysen zusammen), die beim Lesen überhaupt angenommen wird; jede der fünf
/// Listen für sich ist ebenfalls darauf begrenzt.
pub const MAX_FILE_ANALYSES: usize = 10_000;

fn de_materials<'de, D>(d: D) -> Result<Vec<MaterialDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_MATERIALS, || tr!("proj-l-materials"))
}

fn de_material_assigned<'de, D>(d: D) -> Result<Vec<MaterialZuweisungDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_MATERIAL_ASSIGNED, || {
        tr!("proj-l-material-assigned")
    })
}

fn de_analyses<'de, D>(d: D) -> Result<Vec<AnalyseDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSES, || tr!("proj-l-material-analyses"))
}

fn de_sections<'de, D>(d: D) -> Result<Vec<QuerschnittDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSES, || tr!("proj-l-material-sections"))
}

fn de_zebras<'de, D>(d: D) -> Result<Vec<ZebraDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSES, || tr!("proj-l-material-zebras"))
}

fn de_kruemmungen<'de, D>(d: D) -> Result<Vec<KruemmungDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSES, || tr!("proj-l-material-curvatures"))
}

fn de_minimalradien<'de, D>(d: D) -> Result<Vec<MinimalradiusDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSES, || tr!("proj-l-material-min-radii"))
}

fn de_entformungen<'de, D>(d: D) -> Result<Vec<EntformungDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSES, || tr!("proj-l-material-drafts"))
}

fn de_zugaenglichkeiten<'de, D>(d: D) -> Result<Vec<ZugaenglichkeitDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSES, || tr!("proj-l-material-accesses"))
}

fn de_isokurven<'de, D>(d: D) -> Result<Vec<IsokurvenDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSES, || tr!("proj-l-material-isocurves"))
}

fn de_kruemmungskaemme<'de, D>(d: D) -> Result<Vec<KruemmungskammDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSES, || tr!("proj-l-material-combs"))
}

/// Höchstzahl der Körper einer Schwerpunkt-Analyse, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_ANALYSIS_BODIES: usize = planora_feature::MAX_ANALYSIS_BODIES;

/// Höchstzahl der Ziele einer Isokurven-Analyse, die beim Lesen überhaupt angenommen wird:
/// alle Körper und alle einzeln gewählten Flächen. Was die Grenzen der Analyse überschreitet,
/// verwirft das Lesen als ungültigen Eintrag.
pub const MAX_FILE_ISO_TARGETS: usize =
    planora_feature::MAX_ANALYSIS_BODIES + planora_feature::MAX_ANALYSIS_FACES;

fn de_iso_targets<'de, D>(d: D) -> Result<Vec<ZielDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ISO_TARGETS, || {
        tr!("proj-l-material-iso-targets")
    })
}

/// Höchstzahl der Kanten einer Krümmungskamm-Analyse, die beim Lesen überhaupt angenommen wird:
/// die Grenze der Analyse plus eine kleine Reserve, damit ein Eintrag knapp darüber noch als
/// ungültiger Eintrag verworfen wird. Darüber ist die Datei ein Strukturfehler.
pub const MAX_FILE_ANALYSIS_EDGES: usize = planora_feature::MAX_ANALYSIS_EDGES + 16;

fn de_comb_edges<'de, D>(d: D) -> Result<Vec<EdgeRefDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSIS_EDGES, || {
        tr!("proj-l-material-comb-edges")
    })
}

fn de_analysis_bodies<'de, D>(d: D) -> Result<Vec<[u64; 2]>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_ANALYSIS_BODIES, || {
        tr!("proj-l-material-analysis-bodies")
    })
}

/// Material und Analysen (ab Format 25). Jede Liste steht nur, wenn sie nicht leer ist.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct MaterialienDto {
    /// Bewusst gesetztes Standardmaterial (auch Stahl); fehlt es, gibt es keines.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard: Option<String>,
    /// „In diesem Entwurf“: Kopien der benutzten Materialien.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_materials"
    )]
    pub entwurf: Vec<MaterialDto>,
    /// Zuweisung je Körper, aufsteigend nach Körper.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_material_assigned"
    )]
    pub zuweisungen: Vec<MaterialZuweisungDto>,
    /// Schwerpunkt-Analysen in Listenordnung.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_analyses"
    )]
    pub analysen: Vec<AnalyseDto>,
    /// Querschnittanalysen in Listenordnung (ab Format 29). Kennungen und Zähler teilen sich
    /// mit den Schwerpunkt-Analysen.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_sections"
    )]
    pub querschnitte: Vec<QuerschnittDto>,
    /// Zebra-Analysen in Listenordnung (ab Format 30). Kennungen und Zähler teilen sich mit den
    /// anderen Analysen.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_zebras"
    )]
    pub zebras: Vec<ZebraDto>,
    /// Krümmungskarten in Listenordnung (ab Format 31). Kennungen und Zähler teilen sich mit den
    /// anderen Analysen.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_kruemmungen"
    )]
    pub kruemmungen: Vec<KruemmungDto>,
    /// Minimalradius-Analysen in Listenordnung (ab Format 31). Kennungen und Zähler teilen sich
    /// mit den anderen Analysen.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_minimalradien"
    )]
    pub minimalradien: Vec<MinimalradiusDto>,
    /// Entformschrägen-Analysen in Listenordnung (ab Format 32). Kennungen und Zähler teilen sich
    /// mit den anderen Analysen.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_entformungen"
    )]
    pub entformungen: Vec<EntformungDto>,
    /// Zugänglichkeitsanalysen in Listenordnung (ab Format 32). Kennungen und Zähler teilen sich
    /// mit den anderen Analysen.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_zugaenglichkeiten"
    )]
    pub zugaenglichkeiten: Vec<ZugaenglichkeitDto>,
    /// Isokurven-Analysen in Listenordnung (ab Format 34). Kennungen und Zähler teilen sich mit
    /// den anderen Analysen.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_isokurven"
    )]
    pub isokurven: Vec<IsokurvenDto>,
    /// Krümmungskamm-Analysen in Listenordnung (ab Format 34). Kennungen und Zähler teilen sich
    /// mit den anderen Analysen.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_kruemmungskaemme"
    )]
    pub kruemmungskaemme: Vec<KruemmungskammDto>,
    /// Nächste Analysekennung; 0 oder fehlend heißt „aus den Kennungen ableiten“.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechste_analyse: u64,
}

/// Kopie eines Materials: Kennung, Dichte in kg/m³ und bei eigenen Materialien der Name. Bei
/// Bibliotheksmaterialien fehlt der Name (er kommt in der Sprache des Programms aus der
/// Bibliothek).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MaterialDto {
    pub kennung: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub dichte: f64,
    /// Farbe `#rrggbb` (ab Format 27); steht nur, wenn Farbe oder Glanz vom Bibliothekswert
    /// (eigene Materialien: Grau, Seidig) abweichen. Fehlt sie, gilt der Bibliothekswert.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub farbe: Option<String>,
    /// Glanzstufe (`matt`, `seidig`, `glaenzend` wie `Gloss::id`, ab Format 27); wie `farbe`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glanz: Option<String>,
}

/// Höchstzahl der Erscheinungsbilder im Entwurf, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_APPEARANCES: usize = planora_feature::MAX_DESIGN_APPEARANCES;
/// Höchstzahl der Körper-Überschreibungen, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_APPEARANCE_BODIES: usize = planora_feature::MAX_ASSIGNED;
/// Höchstzahl der Flächen-Überschreibungen, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_APPEARANCE_FACES: usize = planora_feature::MAX_FACE_APPEARANCES;

fn de_appearances<'de, D>(d: D) -> Result<Vec<ErscheinungsbildDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_APPEARANCES, || tr!("proj-l-appearances"))
}

fn de_appearance_bodies<'de, D>(d: D) -> Result<Vec<ErscheinungsbildKoerperDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_APPEARANCE_BODIES, || {
        tr!("proj-l-appearance-bodies")
    })
}

fn de_appearance_faces<'de, D>(d: D) -> Result<Vec<ErscheinungsbildFlaecheDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_APPEARANCE_FACES, || {
        tr!("proj-l-appearance-faces")
    })
}

/// Erscheinungsbilder (ab Format 27). Jede Liste steht nur, wenn sie nicht leer ist.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ErscheinungsbilderDto {
    /// „In diesem Entwurf“: Kopien der benutzten Bibliotheks-Erscheinungsbilder und eigene
    /// Farben (nie Material-Einträge `mat:`).
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_appearances"
    )]
    pub entwurf: Vec<ErscheinungsbildDto>,
    /// Überschreibung je Körper, aufsteigend nach Körper.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_appearance_bodies"
    )]
    pub koerper: Vec<ErscheinungsbildKoerperDto>,
    /// Überschreibungen je Fläche in der Reihenfolge des Zuweisens.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_appearance_faces"
    )]
    pub flaechen: Vec<ErscheinungsbildFlaecheDto>,
}

/// Kopie eines Erscheinungsbilds: Kennung, Farbe `#rrggbb`, Glanzstufe und bei eigenen der
/// Name (Bibliotheks-Erscheinungsbilder ohne Namen, er kommt aus der Sprache).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ErscheinungsbildDto {
    pub kennung: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub farbe: String,
    pub glanz: String,
}

/// Erscheinungsbild eines Körpers: Körper `[Feature, Index]` und Kennung.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ErscheinungsbildKoerperDto {
    pub koerper: [u64; 2],
    pub erscheinungsbild: String,
}

/// Erscheinungsbild einer Fläche: Körper, stabile Flächenmarke und Kennung.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ErscheinungsbildFlaecheDto {
    pub koerper: [u64; 2],
    pub flaeche: FaceRefDto,
    pub erscheinungsbild: String,
}

/// Material eines Körpers: Körper `[Feature, Index]` und Materialkennung.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MaterialZuweisungDto {
    pub koerper: [u64; 2],
    pub material: String,
}

/// Eine Schwerpunkt-Analyse.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AnalyseDto {
    pub kennung: u64,
    pub name: String,
    #[serde(default, deserialize_with = "de_analysis_bodies")]
    pub koerper: Vec<[u64; 2]>,
    /// Sichtbar; fehlt, wenn sichtbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
}

fn true_() -> bool {
    true
}

/// Eine Querschnittanalyse (ab Format 29). Längen in mm, Winkel in Grad.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct QuerschnittDto {
    pub kennung: u64,
    pub name: String,
    /// Ausgeblendet; fehlt, wenn sichtbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
    pub ebene: PlaneDto,
    pub abstand: f64,
    pub winkel: f64,
    /// Wechselt die ausgeblendete Seite; fehlt, wenn nicht.
    #[serde(default, skip_serializing_if = "is_false")]
    pub umgekehrt: bool,
    /// Eigene Schnittfarbe (RGB); fehlt, wenn die Farbe des Körpers gilt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub farbe: Option<[u8; 3]>,
    #[serde(default = "true_")]
    pub schraffur: bool,
}

/// Eine Zebra-Analyse (ab Format 30). Jedes Schalterfeld steht nur, wenn es von der Vorgabe
/// abweicht (Vorgabe: sichtbar, senkrecht, nicht fixiert, normale Qualität).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ZebraDto {
    pub kennung: u64,
    pub name: String,
    /// Ausgeblendet; fehlt, wenn sichtbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
    #[serde(default, deserialize_with = "de_analysis_bodies")]
    pub koerper: Vec<[u64; 2]>,
    /// Waagrechte Streifen; fehlt bei senkrechten.
    #[serde(default, skip_serializing_if = "is_false")]
    pub waagerecht: bool,
    /// Streifenwiederholungen, 1 bis 100.
    pub wiederholungen: u32,
    /// Deckkraft der Streifen in Prozent, 0 bis 100.
    pub deckkraft: u32,
    /// Eingefrorene Kamera („Streifen fixieren“); fehlt, wenn die Streifen der Ansicht folgen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixiert: Option<ZebraBlickDto>,
    /// „Hohe Qualität“; fehlt, wenn aus.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hohe_qualitaet: bool,
}

/// Art einer Krümmungskarte (ab Format 31): Gaußsche, kleinere oder größere Hauptkrümmung.
/// Ein unbekannter Wert lässt das Lesen scheitern (kein stilles Gauß).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "lowercase")]
pub enum KruemmungArtDto {
    #[default]
    Gauss,
    Minimum,
    Maximum,
}

fn is_gauss(a: &KruemmungArtDto) -> bool {
    *a == KruemmungArtDto::Gauss
}

/// Eine Krümmungskarte (ab Format 31). Jedes Schalterfeld steht nur, wenn es von der Vorgabe
/// abweicht (Vorgabe: sichtbar, Gauß, glatt, normale Qualität). Grenzen in 1/mm.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KruemmungDto {
    pub kennung: u64,
    pub name: String,
    /// Ausgeblendet; fehlt, wenn sichtbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
    #[serde(default, deserialize_with = "de_analysis_bodies")]
    pub koerper: Vec<[u64; 2]>,
    /// Art der Karte; fehlt bei Gauß.
    #[serde(default, skip_serializing_if = "is_gauss")]
    pub art: KruemmungArtDto,
    /// Farbbänder statt Farbverlauf; fehlt bei glatt.
    #[serde(default, skip_serializing_if = "is_false")]
    pub baender: bool,
    /// Skala, 0 bis 100.
    pub skala: u32,
    pub hoechstgrenze: f64,
    pub mindestgrenze: f64,
    /// Deckkraft in Prozent, 0 bis 100.
    pub deckkraft: u32,
    /// „Hohe Qualität“; fehlt, wenn aus.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hohe_qualitaet: bool,
}

/// Eine Minimalradius-Analyse (ab Format 31). Radien in mm.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MinimalradiusDto {
    pub kennung: u64,
    pub name: String,
    /// Ausgeblendet; fehlt, wenn sichtbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
    #[serde(default, deserialize_with = "de_analysis_bodies")]
    pub koerper: Vec<[u64; 2]>,
    pub werkzeugradius: f64,
    pub minimalradius: f64,
    /// Deckkraft in Prozent, 0 bis 100.
    pub deckkraft: u32,
    /// „Scharfe Kanten“; fehlt, wenn aus.
    #[serde(default, skip_serializing_if = "is_false")]
    pub scharfe_kanten: bool,
}

/// Richtungsachse des Ursprungs in einer Richtung (ab Format 32).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum RichtungsachseDto {
    X,
    Y,
    Z,
}

/// Bezug einer Entformungs- oder Blickrichtung (ab Format 32): Ursprungsachse, Ebene, gerade
/// Kante oder Fläche. Außen getaggt, z. B. `{"achse":"x"}`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum RichtungDto {
    Achse(RichtungsachseDto),
    Ebene(PlaneDto),
    Kante(EdgeRefDto),
    Flaeche(FaceRefDto),
    /// Berechnete Konstruktionsachse (Feature, ab Format 36).
    Konstruktionsachse(u64),
    /// Kinderachse (`x`, `y`, `z`) eines Benutzerkoordinatensystems (ab Format 41).
    #[serde(rename = "bks_achse")]
    BksAchse {
        bks: u64,
        achse: String,
    },
}

/// Eine Entformschrägen-Analyse (ab Format 32). Winkel in Grad, auch bei ausgeschalteter
/// Toleranzzone gespeichert; Schalterfelder stehen nur, wenn sie von der Vorgabe abweichen
/// (sichtbar, nicht umgekehrt, Toleranz aus, normale Qualität).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EntformungDto {
    pub kennung: u64,
    pub name: String,
    /// Ausgeblendet; fehlt, wenn sichtbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
    #[serde(default, deserialize_with = "de_analysis_bodies")]
    pub koerper: Vec<[u64; 2]>,
    pub richtung: RichtungDto,
    /// Richtung umgekehrt; fehlt, wenn nicht.
    #[serde(default, skip_serializing_if = "is_false")]
    pub umkehren: bool,
    pub winkel_start: f64,
    pub winkel_stopp: f64,
    /// Toleranzzone eingeschaltet; fehlt, wenn aus.
    #[serde(default, skip_serializing_if = "is_false")]
    pub toleranz: bool,
    pub toleranz_start: f64,
    pub toleranz_stopp: f64,
    /// Deckkraft in Prozent, 0 bis 100.
    pub deckkraft: u32,
    /// „Hohe Qualität“; fehlt, wenn aus.
    #[serde(default, skip_serializing_if = "is_false")]
    pub hohe_qualitaet: bool,
}

/// Welche Seiten eine Zugänglichkeitsanalyse prüft (ab Format 32).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ZugaenglichkeitSeitenDto {
    Eins,
    Umgekehrt,
    Beide,
}

/// Eine Zugänglichkeitsanalyse (ab Format 32).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ZugaenglichkeitDto {
    pub kennung: u64,
    pub name: String,
    /// Ausgeblendet; fehlt, wenn sichtbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
    #[serde(default, deserialize_with = "de_analysis_bodies")]
    pub koerper: Vec<[u64; 2]>,
    pub richtung: RichtungDto,
    pub seiten: ZugaenglichkeitSeitenDto,
    /// Deckkraft in Prozent, 0 bis 100.
    pub deckkraft: u32,
}

/// Ziel einer Isokurven-Analyse (ab Format 34): ein Körper (Merkmal und Index) oder eine
/// Fläche. Außen getaggt, z. B. `{"koerper":[3,0]}`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum ZielDto {
    Koerper([u64; 2]),
    Flaeche(FaceRefDto),
}

/// Welche Richtungen eine Isokurven-Analyse zeichnet (ab Format 34).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IsoTypDto {
    Uv,
    U,
    V,
}

/// Eine Isokurven-Analyse (ab Format 34); `kamm` ist der schon aus den Skizzen bekannte
/// [`KammDto`].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct IsokurvenDto {
    pub kennung: u64,
    pub name: String,
    /// Ausgeblendet; fehlt, wenn sichtbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
    #[serde(default, deserialize_with = "de_iso_targets")]
    pub ziele: Vec<ZielDto>,
    pub typ: IsoTypDto,
    /// Linien je Richtung, 1 bis 20 (breit gelesen, damit ein Wert außerhalb des Bereichs nur
    /// diesen Eintrag verwirft).
    pub anzahl: u32,
    /// Krümmungskamm; fehlt ohne Kamm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kamm: Option<KammDto>,
}

/// Eine Krümmungskamm-Analyse (ab Format 34).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KruemmungskammDto {
    pub kennung: u64,
    pub name: String,
    /// Ausgeblendet; fehlt, wenn sichtbar.
    #[serde(default, skip_serializing_if = "is_false")]
    pub aus: bool,
    #[serde(default, deserialize_with = "de_comb_edges")]
    pub kanten: Vec<EdgeRefDto>,
    /// Zähne je Kurve, 2 bis 100.
    pub dichte: u32,
    /// Maßstab der Zahnlänge, 0 bis 100 (bis Task 12 von TP 10 Paket 3: 0,01 bis 100).
    pub massstab: f64,
}

/// Fixierte Kamera einer Zebra-Analyse in Weltkoordinaten (mm): Augpunkt und Blickbasis,
/// `hinten` zeigt vom Ziel zum Auge.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct ZebraBlickDto {
    pub auge: [f64; 3],
    pub rechts: [f64; 3],
    pub oben: [f64; 3],
    pub hinten: [f64; 3],
}

/// Höchstzahl der Skizzen-Anzeigeeinträge, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_SKETCH_DISPLAY: usize = 100_000;

fn de_sketch_display<'de, D>(d: D) -> Result<Vec<SkizzenanzeigeDto>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    de_bounded(d, MAX_FILE_SKETCH_DISPLAY, || tr!("proj-l-sketch-display"))
}

/// Anzeigeschalter einer Skizze (ab Format 23). Jedes Feld steht nur, wenn es von der Vorgabe
/// abweicht (Vorgabe: `slice` aus, `masse_fertig` aus, alle anderen an).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct SkizzenanzeigeDto {
    /// Feature-Kennung der Skizze.
    pub skizze: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profil: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub punkte: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masse: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub abhaengigkeiten: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub konstruktion: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projiziert: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub masse_fertig: Option<bool>,
}

/// Höhenformel eines Textes (ab Format 22): `text` ist der Index in `texte` (gleich
/// `TextId::index()`, auch gelöschte Texte zählen).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TextFormulaDto {
    pub text: usize,
    pub formel: String,
}

/// Sichtbarkeit im Browser (ab Format 16); jede Liste fehlt, wenn sie leer ist.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct SichtbarkeitDto {
    /// Ausgeblendete Körper als [Feature, Index], wie in der Stückliste.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub koerper: Vec<[u64; 2]>,
    /// Ausgeblendete Skizzen und Konstruktionsebenen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<u64>,
    /// Eingeblendete Grundebenen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grundebenen: Vec<GrundebeneDto>,
    /// Eingeblendeter Ursprungspunkt und eingeblendete Ursprungsachsen (ab Format 54); fehlt,
    /// solange keines davon an ist.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ursprung: Vec<BksTeilArtDto>,
    /// Eingeblendete Kinder der Benutzerkoordinatensysteme (ab Format 41).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bks_teile: Vec<BksTeilDto>,
    /// Ausgeblendete Ordner.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ordner: Vec<OrdnerDto>,
    /// Gesperrte Objekte („Nicht auswählbar“, ab Format 43); fehlt ohne Sperre.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gesperrt: Option<GesperrtDto>,
    /// Laufende Isolierung (ab Format 43); fehlt ohne Isolierung.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isolierung: Option<IsolierungDto>,
}

/// Gesperrte Körper und Features (ab Format 43); jede Liste fehlt, wenn sie leer ist.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct GesperrtDto {
    /// Gesperrte Körper als [Feature, Index].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub koerper: Vec<[u64; 2]>,
    /// Gesperrte Skizzen und Konstruktionsobjekte.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<u64>,
}

/// Isolierung (ab Format 43): isolierte Körper und was dadurch ausgeblendet ist; jede Liste
/// außer `isoliert` fehlt, wenn sie leer ist.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct IsolierungDto {
    /// Isolierte Körper als [Feature, Index].
    #[serde(default)]
    pub isoliert: Vec<[u64; 2]>,
    /// Durch die Isolierung ausgeblendete Körper.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub koerper: Vec<[u64; 2]>,
    /// Durch die Isolierung ausgeblendete Skizzen, Konstruktionsobjekte und Leinwände.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<u64>,
    /// Durch die Isolierung ausgeblendete Skizzengruppen (Kennungen).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gruppen: Vec<u64>,
    /// Durch die Isolierung ausgeblendete Grundebenen.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grundebenen: Vec<GrundebeneDto>,
    /// Durch die Isolierung ausgeblendeter Ursprungspunkt und Ursprungsachsen (ab Format 54).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ursprung: Vec<BksTeilArtDto>,
}

/// Ein Kind eines Benutzerkoordinatensystems (ab Format 41): das Feature und welches Kind.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct BksTeilDto {
    pub bks: u64,
    pub teil: BksTeilArtDto,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum BksTeilArtDto {
    Ursprung,
    X,
    Y,
    Z,
    Xy,
    Xz,
    Yz,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum GrundebeneDto {
    Xy,
    Xz,
    Yz,
}

#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum OrdnerDto {
    Koerper,
    Skizzen,
    Konstruktion,
    /// Ordner „Leinwände“ (ab Format 19); nur mit einer Leinwand im Dokument.
    Leinwaende,
}

/// Form eines STEP-Körpers (ab Format 10): Kennung (ab 1), Genauigkeit der Ursprungsdatei in mm
/// (1e-6 … 1e-3, für die Warnung „grob“) und der normalisierte STEP-Text (nur ASCII).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StepFormDto {
    pub id: u64,
    pub genauigkeit: f64,
    /// Die Ursprungsdatei nennt keine Genauigkeit, `genauigkeit` ist angenommen (fehlt sonst).
    #[serde(default, skip_serializing_if = "is_false")]
    pub genauigkeit_unbekannt: bool,
    pub text: String,
}

/// Ein Parameter (ab Format 9). `art`: `"laenge"`, `"winkel"` oder `"zahl"`; ein leerer
/// Kommentar fehlt.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ParameterDto {
    pub id: u64,
    pub name: String,
    pub formel: String,
    pub art: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kommentar: String,
}

/// Formel an einem Skizzenmaß (ab Format 9): `abhaengigkeit` ist der Index in
/// `abhaengigkeiten` (gleich `ConstraintId::index()`, auch gelöschte Abhängigkeiten zählen).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SketchFormulaDto {
    pub abhaengigkeit: usize,
    pub formel: String,
}

/// Höchstlänge eines Fremdtexts aus der Datei in einer Meldung (Zeichen, samt „…“).
pub(crate) const MAX_QUOTED_CHARS: usize = 40;

/// Kürzt einen Text aus der Datei für eine Meldung auf höchstens [`MAX_QUOTED_CHARS`] Zeichen
/// (39 Zeichen und „…“); zählt Zeichen, nicht Bytes, und schneidet nie mitten in einem Zeichen.
pub(crate) fn quoted(text: &str) -> String {
    if text.chars().count() <= MAX_QUOTED_CHARS {
        text.to_string()
    } else {
        let mut s: String = text.chars().take(MAX_QUOTED_CHARS - 1).collect();
        s.push('…');
        s
    }
}

/// Höchstzahl der Parameter beim Lesen (eine mehr, damit die Prüfung danach im Klartext meldet).
const MAX_FILE_PARAMETERS: usize = planora_feature::MAX_PARAMETERS + 1;

fn de_parameters<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ParameterDto>, D::Error> {
    de_capped(d, MAX_FILE_PARAMETERS)
}

/// Liest die Formeltabelle eines Features (Feldschlüssel → Formel); ein Schlüssel, der doppelt
/// vorkommt, ist ein Fehler (sonst gälte still der letzte).
fn de_formula_map<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<BTreeMap<String, String>, D::Error> {
    struct Map;
    impl<'de> serde::de::Visitor<'de> for Map {
        type Value = BTreeMap<String, String>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str(&tr!("proj-expect-formula-map"))
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> Result<Self::Value, A::Error> {
            let mut out = BTreeMap::new();
            while let Some((k, v)) = map.next_entry::<String, String>()? {
                if out.contains_key(&k) {
                    return Err(serde::de::Error::custom(tr!(
                        "proj-formula-field-twice",
                        key = quoted(&k)
                    )));
                }
                out.insert(k, v);
            }
            Ok(out)
        }
    }
    d.deserialize_map(Map)
}

/// Eigene Texte einer Stücklistenzeile (ab Format 7); `koerper` ist `[Feature, Ergebnis-Index]`
/// des ersten Körpers der Zeile, ein fehlender Text heißt automatisch.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct StuecklisteZeileDto {
    pub koerper: [u64; 2],
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub benennung: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub menge: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub werkstoff: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bemerkung: Option<String>,
}

/// Ein Nummernkreis (ab Format 7): Ansicht, Körper, Anker (relativ zur Hüllbox der Ansicht) und
/// Versatz zur Kreismitte (Blatt-mm).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PositionDto {
    pub id: u64,
    pub ansicht: u64,
    pub koerper: [u64; 2],
    pub anker: [f64; 2],
    pub versatz: [f64; 2],
}

/// Höchstzahl der Hinweiszeilen beim Lesen; eine mehr, damit die Prüfung danach mit dem Namen
/// der Zeichnung melden kann.
const MAX_FILE_NOTES: usize = planora_drawing::sheet_info::MAX_NOTES + 1;
/// Höchstzahl der Änderungen beim Lesen (eine mehr, aus demselben Grund).
const MAX_FILE_REVISIONS: usize = planora_drawing::sheet_info::MAX_REVISIONS + 1;

/// Wie `de_bounded`, nimmt aber nur die ersten `max` Einträge an und überliest den Rest, ohne ihn
/// zu speichern. Die Prüfung danach meldet die zu lange Liste mit dem richtigen Höchstwert und
/// dem Namen der Zeichnung.
fn de_capped<'de, D, T>(d: D, max: usize) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Capped<T> {
        max: usize,
        marker: std::marker::PhantomData<T>,
    }
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Capped<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str(&tr!("proj-expect-list"))
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(self.max));
            while out.len() < self.max {
                match seq.next_element()? {
                    Some(x) => out.push(x),
                    None => return Ok(out),
                }
            }
            while seq.next_element::<serde::de::IgnoredAny>()?.is_some() {}
            Ok(out)
        }
    }
    d.deserialize_seq(Capped {
        max,
        marker: std::marker::PhantomData,
    })
}

fn de_notes<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<String>>, D::Error> {
    struct Lines(Vec<String>);
    impl<'de> Deserialize<'de> for Lines {
        fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            de_capped(d, MAX_FILE_NOTES).map(Lines)
        }
    }
    Ok(Option::<Lines>::deserialize(d)?.map(|l| l.0))
}

/// Höchstzahl der Nummernkreise beim Lesen (eine mehr, aus demselben Grund).
const MAX_FILE_POSITIONS: usize = planora_drawing::parts::MAX_BALLOONS + 1;
/// Höchstzahl der Zeilentexte beim Lesen; mehr bricht das Lesen ab.
const MAX_FILE_OVERRIDES: usize = planora_drawing::parts::MAX_OVERRIDES;

fn de_texts<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<BlatttextDto>, D::Error> {
    de_capped(d, planora_drawing::sheet_text::MAX_TEXTS + 1)
}

fn de_center_marks<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<MittelpunktmarkeDto>, D::Error> {
    de_capped(d, planora_drawing::center_mark::MAX_CENTER_MARKS + 1)
}

fn de_positions<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<PositionDto>, D::Error> {
    de_capped(d, MAX_FILE_POSITIONS)
}

fn de_overrides<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<StuecklisteZeileDto>, D::Error> {
    de_bounded(d, MAX_FILE_OVERRIDES, || tr!("proj-l-parts-list"))
}

fn de_revisions<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<AenderungDto>, D::Error> {
    de_capped(d, MAX_FILE_REVISIONS)
}

/// Projektangaben (ab Format 6). `None` bei einem Eintrag heißt automatisch.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ProjektangabenDto {
    #[serde(default)]
    pub anmeldename: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub eigentuemer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ersteller: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub geprueft: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freigabe: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub werkstoff: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allgemeintoleranz: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "de_notes"
    )]
    pub hinweise: Option<Vec<String>>,
}

/// Blattangaben einer Zeichnung (ab Format 6). `None` bei einem Eintrag heißt automatisch.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BlattangabenDto {
    #[serde(default)]
    pub angelegt: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nummer: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub titel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zusatztitel: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dokumentart: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dokumentstatus: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ausgabedatum: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aenderungsstand: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blatt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub massstab: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gewicht: Option<String>,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "de_notes"
    )]
    pub hinweise: Option<Vec<String>>,
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_revisions"
    )]
    pub aenderungen: Vec<AenderungDto>,
    /// Stückliste auf dem Zeichnungsblatt (ab Format 7); aus heißt: fehlt.
    #[serde(default, skip_serializing_if = "is_false")]
    pub stueckliste: bool,
}

/// Eine Zeile der Änderungstabelle; fehlender Buchstabe heißt automatisch.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AenderungDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub buchstabe: Option<String>,
    #[serde(default)]
    pub beschreibung: String,
    #[serde(default)]
    pub datum: String,
    #[serde(default)]
    pub name: String,
}

fn is_false(x: &bool) -> bool {
    !*x
}

fn is_zero(x: &u64) -> bool {
    *x == 0
}

/// Höchstzahl der Zeichnungen, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_DRAWINGS: usize = planora_feature::MAX_DRAWINGS;
/// Höchstzahl der Ansichten je Zeichnung, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_VIEWS: usize = planora_feature::MAX_VIEWS;

/// Liest eine Liste, bricht aber ab, sobald sie mehr als `max` Einträge hat (vor dem Anlegen
/// weiterer Einträge; der Rest der Datei wird nicht mehr gelesen).
fn de_bounded<'de, D, T>(d: D, max: usize, what: fn() -> String) -> Result<Vec<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    struct Bounded<T> {
        max: usize,
        what: fn() -> String,
        marker: std::marker::PhantomData<T>,
    }
    impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Bounded<T> {
        type Value = Vec<T>;
        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str(&tr!("proj-expect-list-max", max = self.max.to_string()))
        }
        fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Vec<T>, A::Error> {
            let mut out = Vec::with_capacity(seq.size_hint().unwrap_or(0).min(self.max));
            while let Some(x) = seq.next_element()? {
                if out.len() == self.max {
                    return Err(serde::de::Error::custom(tr!(
                        "proj-list-too-many",
                        what = (self.what)(),
                        max = self.max.to_string()
                    )));
                }
                out.push(x);
            }
            Ok(out)
        }
    }
    d.deserialize_seq(Bounded {
        max,
        what,
        marker: std::marker::PhantomData,
    })
}

fn de_drawings<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ZeichnungDto>, D::Error> {
    de_bounded(d, MAX_FILE_DRAWINGS, || tr!("proj-l-drawings"))
}

fn de_views<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<AnsichtDto>, D::Error> {
    de_bounded(d, MAX_FILE_VIEWS, || tr!("proj-l-views"))
}

/// Höchstzahl der Maße je Zeichnung, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_DIMENSIONS: usize = planora_drawing::limits::MAX_DIMENSIONS;
/// Höchstzahl der Bezüge je Maß, die beim Lesen überhaupt angenommen wird.
pub const MAX_FILE_DIM_REFS: usize = 4;

fn de_dims<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<MassDto>, D::Error> {
    de_bounded(d, MAX_FILE_DIMENSIONS, || tr!("proj-l-dimensions"))
}

fn de_refs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<BezugDto>, D::Error> {
    de_bounded(d, MAX_FILE_DIM_REFS, || tr!("proj-l-references"))
}

/// Freier Text (ab Format 54): obere linke Ecke, Breite und Schrifthöhe in Blatt-mm;
/// `ausrichtung`: `"links"`, `"mitte"`, `"rechts"`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BlatttextDto {
    pub id: u64,
    pub ecke: [f64; 2],
    pub breite: f64,
    pub text: String,
    pub hoehe: f64,
    pub ausrichtung: String,
}

/// Mittelpunktmarke einer Ansicht (ab Format 54). `ueberstand`: rechts, oben, links, unten in
/// Blatt-mm.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MittelpunktmarkeDto {
    pub id: u64,
    pub ansicht: u64,
    pub bezug: BezugDto,
    pub ueberstand: [f64; 4],
}

/// Eine Zeichnung (ab Format 4).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ZeichnungDto {
    pub id: u64,
    pub name: String,
    pub blatt: BlattDto,
    /// `"erst"` (Erstwinkel) oder `"dritt"` (Dritter Winkel).
    pub projektion: String,
    /// Nächste Ansichtskennung; 0 oder fehlend heißt „aus den Kennungen ableiten“.
    #[serde(default)]
    pub naechste_ansicht: u64,
    #[serde(deserialize_with = "de_views")]
    pub ansichten: Vec<AnsichtDto>,
    /// Maße (ab Format 5). Fehlt das Feld oder ist die Liste leer, bleibt die Zeichnung Byte
    /// für Byte wie in Format 4. Schon beim Lesen begrenzt.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_dims"
    )]
    pub masse: Vec<MassDto>,
    /// Nächste Maßkennung (ab Format 5); 0 oder fehlend heißt „aus den Kennungen ableiten“.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechstes_mass: u64,
    /// Blattangaben (ab Format 6). Fehlt das Feld, bleibt die Zeichnung Byte für Byte wie in
    /// Format 4 und 5.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blattangaben: Option<BlattangabenDto>,
    /// Seitennummer eines Stücklistenblatts (ab Format 7); fehlt bei Ansichtenzeichnungen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stuecklistenseite: Option<u32>,
    /// Nummernkreise (ab Format 7). Leer heißt: fehlt. Beim Lesen auf eins über dem Höchstwert
    /// begrenzt, die Prüfung danach meldet mit dem Namen der Zeichnung.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_positions"
    )]
    pub positionen: Vec<PositionDto>,
    /// Nächste Kennung eines Nummernkreises (ab Format 7); 0 oder fehlend heißt „aus den
    /// Kennungen ableiten“.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechste_position: u64,
    /// Einzeln gesetzte Mittelpunktmarken (ab Format 54). Leer heißt: fehlt.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_center_marks"
    )]
    pub mittelpunktmarken: Vec<MittelpunktmarkeDto>,
    /// Nächste Kennung einer Mittelpunktmarke (ab Format 54); 0 oder fehlend heißt „aus den
    /// Kennungen ableiten“.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechste_mittelpunktmarke: u64,
    /// Freie Texte (ab Format 54). Leer heißt: fehlt.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "de_texts"
    )]
    pub texte: Vec<BlatttextDto>,
    /// Nächste Kennung eines Textes (ab Format 54); 0 oder fehlend heißt „aus den Kennungen
    /// ableiten“.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub naechster_text: u64,
    /// Maßeinheit der Zeichnung (ab Format 12): `"in"` für Zoll. Fehlt bei Millimeter, damit
    /// Zeichnungen in mm Byte für Byte bleiben wie bisher.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub einheit: Option<String>,
}

/// Blatt: Papier `"A4"` bis `"A0"`, quer oder hoch.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BlattDto {
    pub papier: String,
    pub quer: bool,
}

/// Eine Ansicht. `art`: `"vorne"`, `"hinten"`, `"links"`, `"rechts"`, `"oben"`, `"unten"`,
/// `"iso"`; `massstab`: `[Zähler, Nenner]`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AnsichtDto {
    pub id: u64,
    pub art: String,
    pub massstab: [u32; 2],
    pub lage: LageDto,
    pub verdeckt_zeigen: bool,
    pub eltern: Option<u64>,
    /// Mittellinien zeigen (ab Format 5). Fehlt das Feld, gilt „aus“; in Format 1 bis 4 wird
    /// es nicht geschrieben (alte Dateien Byte für Byte).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mittellinien: Option<bool>,
    /// Schnittansicht (ab Format 8); fehlt bei allen anderen Ansichten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schnitt: Option<SchnittDto>,
}

/// Angaben einer Schnittansicht (ab Format 8): Lage der Ebene in mm (Weltkoordinate),
/// Buchstabe (genau ein Zeichen), Schraffur an/aus und ihr Abstand in A3-Millimetern.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SchnittDto {
    pub versatz: f64,
    pub buchstabe: String,
    pub schraffur: bool,
    pub schraffurabstand: f64,
}

/// Ein Maß (ab Format 5). `art`: `"waagerecht"`, `"senkrecht"`, `"schraeg"`,
/// `"durchmesser"`, `"radius"`, `"winkel"`; `abstand` und `textversatz` in Blatt-mm, `winkel`
/// (Führungslinie bei Ø/R) in Grad; `stellen`: Nachkommastellen; `text`: eigener Text statt
/// des Werts.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MassDto {
    pub id: u64,
    pub ansicht: u64,
    pub art: String,
    #[serde(deserialize_with = "de_refs")]
    pub bezuege: Vec<BezugDto>,
    pub abstand: f64,
    pub winkel: f64,
    pub textversatz: [f64; 2],
    pub toleranz: ToleranzDto,
    pub stellen: u8,
    pub text: Option<String>,
    pub kette: Option<KetteDto>,
    pub vorgeschlagen: bool,
}

/// Bezug eines Maßes: Kante (zwei Flächenmarken `a`, `b` und Hinweispunkt), Kantenende
/// (dazu `ende`: `"anfang"` oder `"ende"`), Mitte eines Kreises oder Bogens (Kante) oder
/// Fläche (eine Marke).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BezugDto {
    Kante {
        a: FaceRefDto,
        b: FaceRefDto,
        hinweis: V3,
    },
    Kantenende {
        a: FaceRefDto,
        b: FaceRefDto,
        hinweis: V3,
        ende: String,
    },
    Mitte {
        a: FaceRefDto,
        b: FaceRefDto,
        hinweis: V3,
    },
    Flaeche {
        marke: FaceRefDto,
    },
}

/// Toleranz eines Maßes in mm. `abmasse` und `grenzmasse` tragen beide die **Abweichungen**
/// vom Nennmaß (`oben`, `unten`); `grenzmasse` zeigt daraus Höchst- und Mindestmaß.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum ToleranzDto {
    Keine,
    Symmetrisch { wert: f64 },
    Abmasse { oben: f64, unten: f64 },
    Grenzmasse { oben: f64, unten: f64 },
    Passung { text: String },
}

/// Zugehörigkeit zu einer Maßkette: Gruppe, `modus` `"kette"` (gemeinsame Maßlinie) oder
/// `"bezug"` (gestapelte Maßlinien) und Stelle in der Gruppe.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KetteDto {
    pub gruppe: u64,
    pub modus: String,
    pub reihenfolge: u32,
}

/// Lage einer Ansicht in mm (eigenes Objekt mit Schlüssel `typ` wie die übrigen Arten).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ")]
pub enum LageDto {
    #[serde(rename = "frei")]
    Frei { x: f64, y: f64 },
    #[serde(rename = "ausgerichtet")]
    Ausgerichtet { abstand: f64 },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FeatureDto {
    pub id: u64,
    pub name: String,
    pub unterdrueckt: bool,
    pub art: KindDto,
    /// Formeln der Zahlenfelder (ab Format 9): Feldschlüssel (`FieldKey::file_key`) → Formel.
    /// Leer heißt: fehlt (alte Dateien Byte für Byte).
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "de_formula_map"
    )]
    pub formeln: BTreeMap<String, String>,
    /// Gemerkte Körperkennungen der Bezüge auf eine Extrusion mit Operation (ab Format 35, TP 5a
    /// Spec §6.1). Leer heißt: fehlt (alle anderen Dateien Byte für Byte).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub koerperkennungen: Vec<KoerperKennungDto>,
}

/// Ein Körperbezug mit der Kennung (`body_key`) seines Körpers bei der letzten gelungenen
/// Berechnung.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KoerperKennungDto {
    pub bezug: BodyRefDto,
    pub feature: u64,
    pub index: u32,
}

pub type V3 = [f64; 3];

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BodyRefDto {
    pub feature: u64,
    pub index: usize,
}

/// Ein Bild einer Leinwand (ab Format 19): Kennung (ab 1), Format (`"png"`, `"jpeg"`, `"tiff"`) und
/// Base64 der unveränderten Datei-Bytes. Maße und Prüfsumme stehen nicht in der Datei, sie werden
/// beim Laden aus den Bytes gerechnet.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ImageDto {
    pub id: u64,
    pub format: String,
    pub daten: String,
}

/// Leinwand (ab Format 19, Skizzen 9): Bild aus `bilder` auf einer Grundebene, ebenen Fläche oder
/// Konstruktionsebene. `versatz` in mm in der Trägerebene, `winkel` im Bogenmaß gegen den
/// Uhrzeigersinn, `massstab` je Achse, `deckkraft` in Prozent. `letzte_lage` ist das zuletzt
/// berechnete Koordinatensystem des Trägers; fehlt, wenn die Leinwand nie berechnet wurde.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct LeinwandDto {
    pub bild: u64,
    pub lage: PlaneDto,
    pub versatz: [f64; 2],
    pub winkel: f64,
    pub massstab: [f64; 2],
    pub spiegeln_waagerecht: bool,
    pub spiegeln_senkrecht: bool,
    pub deckkraft: u8,
    pub durch_objekte: bool,
    pub auswaehlbar: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letzte_lage: Option<FrameDto>,
}

/// Ein Netz: Kennung und Base64 der Bytes aus `ExchangeMesh::to_bytes`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct MeshDto {
    pub id: u64,
    pub daten: String,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FaceRefDto {
    pub herkunft: u64,
    pub rolle: String,
    pub hinweis: V3,
}

/// Ein Körper einer Schale mit seinen entfernten Flächen (leer: hohl ohne Öffnung).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SchaleZielDto {
    pub koerper: BodyRefDto,
    pub flaechen: Vec<FaceRefDto>,
}

/// Gewählte Flächen eines Körpers (Fläche versetzen, Fläche ersetzen).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FlaechenWahlDto {
    pub koerper: BodyRefDto,
    pub flaechen: Vec<FaceRefDto>,
}

/// Womit geteilt wird (Körper teilen, Fläche teilen).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum TeilungswerkzeugDto {
    Ebene {
        ebene: PlaneDto,
    },
    Flaeche {
        flaeche: FaceRefDto,
    },
    /// Skizzenkurve, mit `kette` der ganze verbundene Linienzug.
    Kurve {
        skizze: u64,
        kurve: usize,
        kette: bool,
    },
    Koerper {
        koerper: BodyRefDto,
    },
}

/// Trennwerkzeug der Verjüngung (ab Format 51).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum TrennwerkzeugDto {
    Werkzeug { werkzeug: TeilungswerkzeugDto },
    Kante { kante: EdgeRefDto },
}

/// Verjüngungstyp (ab Format 51); `seiten`: `eine`, `zwei`, `symmetrisch`; `seite`: `darueber`,
/// `darunter`, `beide`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum VerjuengungstypDto {
    Ebene {
        absolut: bool,
        seiten: String,
    },
    FugeFixieren {
        werkzeuge: Vec<TrennwerkzeugDto>,
        seiten: String,
    },
    FugeVerschieben {
        werkzeuge: Vec<TrennwerkzeugDto>,
        seite: String,
        feste_kanten: Vec<EdgeRefDto>,
    },
}

/// Teilungstyp von „Fläche teilen“.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum TeilungstypDto {
    Flaechenschnitt { erweitern: bool },
    Vektor { richtung: RichtungDto },
    NaechsterPunkt,
}

/// Womit „Fläche ersetzen“ ersetzt: Ebene oder Fläche eines Körpers.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum ErsatzDto {
    Ebene { ebene: PlaneDto },
    Flaeche { flaeche: FaceRefDto },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EdgeRefDto {
    pub a: FaceRefDto,
    pub b: FaceRefDto,
    pub hinweis: V3,
}

/// Lage einer Skizze und Bezug einer Konstruktionsebene: Grundebene, ebene Körperfläche oder
/// (ab Format 16) eine frühere Konstruktionsebene; ab Format 41 auch eine Kinderebene (`xy`, `xz`,
/// `yz`) eines Benutzerkoordinatensystems.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum PlaneDto {
    Standard { ebene: String },
    Flaeche { flaeche: FaceRefDto },
    Ebene { feature: u64 },
    BksEbene { bks: u64, ebene: String },
}

/// Optionen einer Extrusion (ab Format 35): jedes Feld fehlt, wenn es auf der Vorgabe steht.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct ExtrusionOptionenDto {
    #[serde(default, skip_serializing_if = "StartDto::is_default")]
    pub start: StartDto,
    /// Grenztyp der Seite 1 (der Abstand steht in `hoehe`).
    #[serde(default, skip_serializing_if = "GrenzeDto::is_default")]
    pub grenze: GrenzeDto,
    #[serde(default, skip_serializing_if = "ExtrRichtungDto::is_default")]
    pub richtung: ExtrRichtungDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duenn: Option<DuennDto>,
    #[serde(default, skip_serializing_if = "OperationDto::is_default")]
    pub operation: OperationDto,
    /// Die beteiligten Körper werden bei jeder Berechnung neu bestimmt (`Auto`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub automatisch: bool,
    /// Feste beteiligte Körper (leer bei `automatisch`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beteiligte: Vec<BodyRefDto>,
    /// Beim Verbinden gleiche Flächen an der Berührung zusammenführen (TP 5b, Fix-Runde 1 I1);
    /// fehlt bei älteren Dateien: Sie rechnen wie bisher ohne Zusammenführen.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flaechen_zusammenfuehren: bool,
    /// Dabei keine Naht stehen lassen (ab Format 54, M-E4).
    #[serde(default, skip_serializing_if = "is_false")]
    pub naehte_entfernen: bool,
}

/// Start der Extrusion (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum StartDto {
    #[default]
    Profilebene,
    Versatz {
        abstand: f64,
    },
    Objekt {
        basis: PlaneDto,
    },
}

impl StartDto {
    fn is_default(&self) -> bool {
        *self == StartDto::Profilebene
    }
}

/// Ziel von „Auf Objekt“ (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum ExtrZielDto {
    Basis { basis: PlaneDto },
    Ecke { kante: EdgeRefDto, ende: bool },
}

/// Wie weit „Auf Objekt“ reicht (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum ErweiternDto {
    #[default]
    Gewaehlte,
    Angrenzende,
}

impl ErweiternDto {
    fn is_default(&self) -> bool {
        *self == ErweiternDto::Gewaehlte
    }
}

/// Grenztyp einer Seite (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum GrenzeDto {
    #[default]
    Abstand,
    Objekt {
        ziel: ExtrZielDto,
        #[serde(default, skip_serializing_if = "ErweiternDto::is_default")]
        erweitern: ErweiternDto,
        #[serde(default, skip_serializing_if = "is_zero_f64")]
        versatz: f64,
    },
    Alle {
        #[serde(default, skip_serializing_if = "is_false")]
        umkehren: bool,
    },
}

impl GrenzeDto {
    fn is_default(&self) -> bool {
        *self == GrenzeDto::Abstand
    }
}

/// Richtung der Extrusion (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum ExtrRichtungDto {
    #[default]
    EineSeite,
    ZweiSeiten {
        #[serde(default, skip_serializing_if = "GrenzeDto::is_default")]
        grenze: GrenzeDto,
        abstand: f64,
        #[serde(default, skip_serializing_if = "is_zero_f64")]
        verjuengung: f64,
    },
    Symmetrisch {
        #[serde(default, skip_serializing_if = "is_false")]
        gesamte_laenge: bool,
    },
}

impl ExtrRichtungDto {
    fn is_default(&self) -> bool {
        *self == ExtrRichtungDto::EineSeite
    }
}

/// Lage der Wand bei „Dünn“ (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum WandLageDto {
    #[default]
    Seite1,
    Seite2,
    Mitte,
}

impl WandLageDto {
    fn is_default(&self) -> bool {
        *self == WandLageDto::Seite1
    }
}

/// Dünnwandige Extrusion (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct DuennDto {
    pub wandstaerke: f64,
    #[serde(default, skip_serializing_if = "WandLageDto::is_default")]
    pub lage: WandLageDto,
    #[serde(default, skip_serializing_if = "is_false")]
    pub tangentenkette: bool,
}

/// Operation der Extrusion (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum OperationDto {
    #[default]
    NeuerKoerper,
    Verbinden,
    Ausschneiden,
    Schnittmenge,
}

impl OperationDto {
    fn is_default(&self) -> bool {
        *self == OperationDto::NeuerKoerper
    }
}

/// Optionen einer Rotation (ab Format 35): jedes Feld fehlt, wenn es auf der Vorgabe steht.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct RotationOptionenDto {
    /// Überschreibt `achse` der Rotation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub achse: Option<AchseDto>,
    /// Achse in die Profilebene projizieren (Vorgabe: ja).
    #[serde(default = "default_true", skip_serializing_if = "is_true")]
    pub projizieren: bool,
    /// Grenztyp der Seite 1.
    #[serde(default, skip_serializing_if = "RotGrenzeDto::is_default")]
    pub grenze: RotGrenzeDto,
    /// Winkel der Seite 1 in Grad (Vorgabe 360).
    #[serde(default = "default_360", skip_serializing_if = "is_360")]
    pub winkel: f64,
    #[serde(default, skip_serializing_if = "RotRichtungDto::is_default")]
    pub richtung: RotRichtungDto,
    #[serde(default, skip_serializing_if = "OperationDto::is_default")]
    pub operation: OperationDto,
    /// Die beteiligten Körper werden bei jeder Berechnung neu bestimmt (`Auto`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub automatisch: bool,
    /// Feste beteiligte Körper (leer bei `automatisch`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beteiligte: Vec<BodyRefDto>,
    /// Beim Verbinden gleiche Flächen an der Berührung zusammenführen (TP 5b, Fix-Runde 1 I1);
    /// fehlt bei älteren Dateien: Sie rechnen wie bisher ohne Zusammenführen.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flaechen_zusammenfuehren: bool,
    /// Dabei keine Naht stehen lassen (ab Format 54, M-E4).
    #[serde(default, skip_serializing_if = "is_false")]
    pub naehte_entfernen: bool,
}

/// Grenztyp der Seite 1 einer Rotation (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum RotGrenzeDto {
    #[default]
    Vollstaendig,
    Winkel,
    Objekt {
        ziel: ExtrZielDto,
    },
}

impl RotGrenzeDto {
    fn is_default(&self) -> bool {
        *self == RotGrenzeDto::Vollstaendig
    }
}

/// Grenztyp der Seite 2 einer Rotation (ab Format 35): nur Winkel oder Objekt.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum RotGrenze2Dto {
    Winkel,
    Objekt { ziel: ExtrZielDto },
}

/// Richtung einer Rotation (ab Format 35).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum RotRichtungDto {
    #[default]
    EineSeite,
    ZweiSeiten {
        grenze: RotGrenze2Dto,
        #[serde(default, skip_serializing_if = "is_zero_f64")]
        winkel: f64,
    },
    Symmetrisch,
}

impl RotRichtungDto {
    fn is_default(&self) -> bool {
        *self == RotRichtungDto::EineSeite
    }
}

fn default_true() -> bool {
    true
}

fn is_true(x: &bool) -> bool {
    *x
}

fn default_360() -> f64 {
    360.0
}

fn is_360(v: &f64) -> bool {
    *v == 360.0
}

/// Fläche und Nummer des Stücks einer Schnitt- oder Silhouettenprojektion (ab Format 16).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FaceIndexDto {
    pub flaeche: FaceRefDto,
    pub index: usize,
}

/// Projizierte oder einbezogene Skizzengeometrie mit genau einem Ziel (`kurve` oder, ab Format
/// 20, `punkt`) und genau einer Herkunft: Kante (alle Formate), Schnitt oder Silhouette (ab
/// Format 16), dazu ab Format 20 `einbezug`, `skizzenkurve`, `auf_flaeche` und `schnittkurve`.
/// `stueck` ist der Stückindex in einer Gruppe gleicher Herkunft (weggelassen, wenn 0), `stuecke`
/// deren gespeicherte Stückzahl (weggelassen, wenn höchstens 1). Alte
/// Dateien haben nur `kurve` und `kante` (oder `schnitt`/`silhouette`) und schreiben sich gleich.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct EdgeCopyDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kurve: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub punkt: Option<usize>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub stueck: u32,
    /// Stückzahl der Gruppe; fehlt sie, ist sie 1 (weggelassen, wenn höchstens 1).
    #[serde(default = "one_u32", skip_serializing_if = "at_most_one")]
    pub stuecke: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kante: Option<EdgeRefDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schnitt: Option<FaceIndexDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub silhouette: Option<FaceIndexDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub einbezug: Option<EinbezugDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skizzenkurve: Option<SkizzenkurveDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auf_flaeche: Option<AufFlaecheDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub schnittkurve: Option<SchnittkurveDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drehprofil: Option<DrehprofilDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub isokurve: Option<IsokurveDto>,
    /// In die Skizzenebene projizierte Achse (ab Format 54): nur die Achsarten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projizierte_achse: Option<EinbezugDto>,
    /// In die Skizzenebene projizierter Punkt (ab Format 54): nur die Punktarten.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub projizierter_punkt: Option<EinbezugDto>,
}

/// „Drehprofil“ (ab Format 22): Auswahl (Körper oder Elemente), Achse, Toleranz in mm und
/// „Umkehren“.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct DrehprofilDto {
    pub auswahl: DrehauswahlDto,
    pub achse: DrehachseDto,
    pub toleranz: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub umkehren: bool,
    /// Um die in die Skizzenebene projizierte Achse gedreht (ab Format 54).
    #[serde(default, skip_serializing_if = "is_false")]
    pub achse_projiziert: bool,
}

/// Auswahl des Drehprofils (ab Format 22): ganze Körper oder bestimmte Elemente.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum DrehauswahlDto {
    Koerper {
        #[serde(default)]
        koerper: Vec<BodyRefDto>,
    },
    Elemente {
        #[serde(default)]
        elemente: Vec<KurvenquelleDto>,
    },
}

/// Achse des Drehprofils (ab Format 22): Linie (Kurvennummer) der eigenen Skizze oder ein
/// Achsbezug wie bei der Ebene unter Winkel.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum DrehachseDto {
    Eigene { kurve: usize },
    Bezug { achse: AchseDto },
}

/// Isoparametrische Kurve (ab Format 22): Fläche, Richtung (`"u"` oder `"v"`) und Anteil 0–1.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct IsokurveDto {
    pub flaeche: FaceRefDto,
    pub richtung: String,
    pub anteil: f64,
}

fn is_zero_f64(v: &f64) -> bool {
    *v == 0.0
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}

fn one_u32() -> u32 {
    1
}

fn at_most_one(v: &u32) -> bool {
    *v <= 1
}

/// Kurve (Kurvennummer) einer anderen Skizze (ab Format 20).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SkizzenkurveDto {
    pub skizze: u64,
    pub kurve: usize,
}

/// Was „3D-Geometrie einbeziehen“ einzieht (ab Format 20): Kante, Rand einer Fläche, Ecke
/// (Anfang oder Ende einer Kante), Grund- oder Konstruktionsebene, Ursprungsachse (`x`, `y`,
/// `z`), Konstruktionspunkt (Feature), Ursprung oder Kurve einer anderen Skizze; ab Format 41 auch
/// Achse oder Ursprung eines Benutzerkoordinatensystems, ab Format 42 eine Konstruktionsachse
/// (Feature).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum EinbezugDto {
    Kante { kante: EdgeRefDto },
    Flaechenrand { flaeche: FaceRefDto },
    Ecke { kante: EdgeRefDto, ende: bool },
    Ebene { ebene: PlaneDto },
    Achse { achse: String },
    Konstruktionspunkt { feature: u64 },
    Ursprung,
    Skizzenkurve { skizze: u64, kurve: usize },
    BksAchse { bks: u64, achse: String },
    BksUrsprung { bks: u64 },
    Konstruktionsachse { feature: u64 },
}

/// „Auf Fläche projizieren“ (ab Format 20): Quellkurven, Zielflächen und Projektionsart.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct AufFlaecheDto {
    #[serde(default)]
    pub quellen: Vec<KurvenquelleDto>,
    #[serde(default)]
    pub flaechen: Vec<FlaechenzielDto>,
    pub art: ProjektionsartDto,
    /// Achsen als Linie, Kreis oder Ellipse statt als Spline (ab Format 54).
    #[serde(default, skip_serializing_if = "is_false")]
    pub achsen_exakt: bool,
}

/// Quelle von „Auf Fläche projizieren“ (ab Format 20): Kurve einer anderen Skizze, Körperkante,
/// Ecke (Anfang oder Ende einer Kante) oder Konstruktionspunkt (Feature); ab Format 41 auch der
/// Ursprung eines Benutzerkoordinatensystems; ab Format 42 eine Achse: Konstruktionsachse
/// (Feature), Ursprungsachse (`x`, `y`, `z`) oder Achse eines Benutzerkoordinatensystems.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum KurvenquelleDto {
    Skizzenkurve { skizze: u64, kurve: usize },
    Kante { kante: EdgeRefDto },
    Ecke { kante: EdgeRefDto, ende: bool },
    Konstruktionspunkt { feature: u64 },
    BksUrsprung { bks: u64 },
    Konstruktionsachse { feature: u64 },
    Achse { achse: String },
    BksAchse { bks: u64, achse: String },
}

/// Zielfläche von „Auf Fläche projizieren“ (ab Format 20): Körperfläche oder Grund- bzw.
/// Konstruktionsebene.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum FlaechenzielDto {
    Flaeche { flaeche: FaceRefDto },
    Ebene { ebene: PlaneDto },
}

/// Projektionsart (ab Format 20): nächster Punkt oder entlang einer Richtung (Weltkoordinaten).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum ProjektionsartDto {
    NaechsterPunkt,
    EntlangVektor { richtung: V3 },
}

/// „Schnittkurve“ (ab Format 20): Kurven fertiger Skizzen und ihre Ziele.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Default)]
pub struct SchnittkurveDto {
    #[serde(default)]
    pub kurven: Vec<KurvenquelleDto>,
    #[serde(default)]
    pub ziele: Vec<SchnittzielDto>,
}

/// Ziel der „Schnittkurve“ (ab Format 20): Körperfläche, Grund- bzw. Konstruktionsebene oder
/// Kurve einer anderen Skizze.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum SchnittzielDto {
    Flaeche { flaeche: FaceRefDto },
    Ebene { ebene: PlaneDto },
    Skizzenkurve { skizze: u64, kurve: usize },
}

/// Drehachse einer Ebene unter Winkel (ab Format 16): Ursprungsachse (`x`, `y`, `z`), gerade
/// Körperkante oder Linie (Kurvennummer) einer Skizze.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum AchseDto {
    Standard {
        achse: String,
    },
    Kante {
        kante: EdgeRefDto,
    },
    Skizzenlinie {
        skizze: u64,
        kurve: usize,
    },
    /// Achse einer zylindrischen Körperfläche (nur als Drehachse einer Rotation, ab Format 35).
    Zylinderflaeche {
        flaeche: FaceRefDto,
    },
    /// Berechnete Achse eines früheren Features „Achse“ (ab Format 36).
    Konstruktionsachse {
        achse: u64,
    },
    /// Kinderachse (`x`, `y`, `z`) eines Benutzerkoordinatensystems (ab Format 41).
    BksAchse {
        bks: u64,
        achse: String,
    },
}

/// Punkt einer Ebene durch drei Punkte (ab Format 16): Ursprung, Anfang (`ende == false`) oder
/// Ende einer Körperkante, Punkt (Punktnummer) einer Skizze; ab Format 39 auch die berechnete Lage
/// eines früheren Features „Punkt“ (`konstruktionspunkt`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum PunktDto {
    Ursprung,
    Kantenende {
        kante: EdgeRefDto,
        ende: bool,
    },
    Skizzenpunkt {
        skizze: u64,
        punkt: usize,
    },
    /// Berechnete Lage eines früheren Features „Punkt“ (ab Format 39).
    Konstruktionspunkt {
        punkt: u64,
    },
    /// Ursprung eines Benutzerkoordinatensystems (ab Format 41).
    BksUrsprung {
        bks: u64,
    },
}

/// Konstruktionspunkt (ab Format 39, TP 7 Etappe 2): Art und Eingaben, Längen in mm.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum PunktFeatureDto {
    /// An einem Scheitelpunkt, Skizzenpunkt oder Konstruktionspunkt.
    AnScheitelpunkt { punkt: PunktDto },
    /// Schnittpunkt zweier gerader Kanten bzw. Achsen.
    DurchZweiKanten { a: AchseDto, b: AchseDto },
    /// Gemeinsamer Punkt dreier Ebenen.
    DurchDreiEbenen { ebenen: [PlaneDto; 3] },
    /// Mitte eines Kreises, Bogens, einer Ellipse, Kugel oder eines Torus.
    Mittelpunkt { mitte: PunktMitteDto },
    /// Schnitt der Geraden einer Kante mit einer Ebene.
    KanteUndEbene { kante: AchseDto, ebene: PlaneDto },
    /// Auf einem Pfad an der Stelle `wert` nach `ausdehnung` (wie die Ebene entlang Pfad).
    EntlangPfad {
        pfad: PfadDto,
        ausdehnung: AusdehnungDto,
        wert: f64,
    },
}

/// Quelle des Mittelpunkts (ab Format 39): Körperkante, Kurve einer Skizze oder Körperfläche.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum PunktMitteDto {
    Kante { kante: EdgeRefDto },
    Skizzenkurve { skizze: u64, kurve: usize },
    Flaeche { flaeche: FaceRefDto },
}

/// Benutzerkoordinatensystem (ab Format 41, TP 7 Etappe 3): Fangpunkt, wahlweise die Richtungen
/// für Z und X, Winkel in Grad und Versätze in mm.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BksDto {
    pub fang: BksFangDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z_achse: Option<BksRichtungDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x_achse: Option<BksRichtungDto>,
    pub winkel_x: f64,
    pub winkel_y: f64,
    pub winkel_z: f64,
    pub versatz_x: f64,
    pub versatz_y: f64,
    pub versatz_z: f64,
}

/// Fangpunkt eines Benutzerkoordinatensystems (ab Format 41). Beim Profil steht wie bei einer
/// Extrusion genau eins der Felder `profil`, `profile`, `flaechen` und `kurven`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BksFangDto {
    Punkt {
        punkt: PunktDto,
    },
    Kurve {
        kurve: AchsKanteDto,
        stelle: KurvenstelleDto,
    },
    Flaeche {
        flaeche: FaceRefDto,
        stelle: FlaechenstelleDto,
    },
    Profil {
        skizze: u64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profil: Option<usize>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<Vec<ProfilVerweisDto>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flaechen: Option<Vec<FaceRefDto>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kurven: Option<Vec<usize>>,
    },
}

/// Stelle auf einer Kurve oder Kante (ab Format 41).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KurvenstelleDto {
    Anfang,
    Mitte,
    Ende,
    Mittelpunkt,
}

/// Stelle auf einer Körperfläche (ab Format 41): Mitte, Stelle auf einer Randkante oder auf der
/// Achse einer Zylinder- oder Kegelfläche.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum FlaechenstelleDto {
    Mitte,
    Kante {
        kante: EdgeRefDto,
        stelle: KurvenstelleDto,
    },
    AchseAnfang,
    AchseMitte,
    AchseEnde,
}

/// Richtung für Z oder X eines Benutzerkoordinatensystems (ab Format 41): gerade Kante oder Achse,
/// Normale einer Ebene oder Achse einer Rotationsfläche.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BksRichtungDto {
    Achse { achse: AchseDto },
    Ebene { ebene: PlaneDto },
    Rotationsflaeche { flaeche: FaceRefDto },
}

/// Bewegung von Körpern (ab Format 47): Längen in mm, Winkel in Grad, freie Drehung als
/// Quaternion [x, y, z, w].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BewegungDto {
    Frei {
        drehung: [f64; 4],
        versatz: V3,
    },
    Versatz {
        raum: RaumDto,
        versatz: V3,
    },
    EntlangRichtung {
        richtung: BksRichtungDto,
        abstand: f64,
    },
    Drehen {
        achse: DrehgeradeDto,
        winkel: f64,
    },
    PunktZuPunkt {
        von: BksFangDto,
        nach: BksFangDto,
    },
    PunktZuPosition {
        punkt: BksFangDto,
        raum: RaumDto,
        position: V3,
    },
    /// „Ausrichten“; `vierteldrehungen` (0 bis 3) sind je −90° um die Achse.
    Ausrichten {
        von: AusrichtBezugDto,
        nach: AusrichtBezugDto,
        umkehren: bool,
        vierteldrehungen: u8,
    },
}

/// Auswahl „Von“ oder „Nach“ beim Ausrichten (ab Format 47).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum AusrichtBezugDto {
    Punkt { punkt: PunktDto },
    Kante { kante: EdgeRefDto },
    Flaeche { flaeche: FaceRefDto },
    Fangpunkt { fang: BksFangDto },
}

/// Koordinatenraum einer Bewegung (ab Format 47).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum RaumDto {
    Komponente,
    Konstruktion,
}

/// Drehachse einer Bewegung (ab Format 47): Achse oder Kante, sonst die Achse einer Drehfläche.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum DrehgeradeDto {
    Achse { achse: AchseDto },
    Rotationsflaeche { flaeche: FaceRefDto },
}

/// Kante als Quelle einer Konstruktionsachse (ab Format 36): Körperkante oder Kurve einer Skizze.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum AchsKanteDto {
    Koerper { kante: EdgeRefDto },
    Skizze { skizze: u64, kurve: usize },
}

/// Konstruktionsachse (ab Format 36): Art und Eingaben, Längen in mm.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "steht in `KindDto` schon in einer Box; die Felder bleiben so lesbar wie im Modell"
)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum AxisFeatureDto {
    Rotationsflaeche {
        flaeche: FaceRefDto,
    },
    SenkrechtAnPunkt {
        flaeche: FaceRefDto,
        punkt: [f64; 3],
    },
    ZweiEbenen {
        a: PlaneDto,
        b: PlaneDto,
    },
    ZweiPunkte {
        punkte: [PunktDto; 2],
    },
    Kante {
        kante: AchsKanteDto,
    },
    SenkrechtZurFlaeche {
        ebene: PlaneDto,
        punkt: PunktDto,
    },
}

/// Konstruktionsebene (ab Format 16): die Art mit ihren Eingaben (`art` und deren Felder stehen
/// im selben Objekt) und ab Format 38 der zusätzliche Versatz entlang der Normalen der fertigen
/// Ebene (`versatz`, mm, fehlt bei 0) und die Anzeigegröße (`groesse`, fehlt bei der Vorgabe).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KonstruktionsebeneDto {
    #[serde(flatten)]
    pub art: PlaneFeatureDto,
    /// Ab Format 38: Versatz der fertigen Ebene entlang ihrer Normalen, mm; fehlt bei 0.
    #[serde(default, skip_serializing_if = "is_zero_f64")]
    pub versatz: f64,
    /// Ab Format 38: Größe der Ebenenanzeige; fehlt bei der Vorgabe (`standard`).
    #[serde(default, skip_serializing_if = "EbenenGroesseDto::ist_standard")]
    pub groesse: EbenenGroesseDto,
}

/// Größe der angezeigten Konstruktionsebene (ab Format 38): `standard` (Vorgabe, wird nie
/// geschrieben) oder `erweitert`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum EbenenGroesseDto {
    #[default]
    Standard,
    Erweitert,
}

impl EbenenGroesseDto {
    fn ist_standard(&self) -> bool {
        matches!(self, EbenenGroesseDto::Standard)
    }
}

/// Art einer Konstruktionsebene (ab Format 16): Eingaben, Längen in mm, Winkel in Grad. Ab
/// Format 38 dazu `bis` an der Versatzebene („Bis Objekt“, fehlt ohne) und die Arten `lotrecht`
/// (Fusion „Lotrechte Ebene“), `zwei_kanten` („Ebene durch zwei Kanten“) und `entlang_pfad`
/// („Ebene entlang Pfad“).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[allow(
    clippy::large_enum_variant,
    reason = "steht in `KindDto` schon in einer Box; die drei Punkte bleiben so lesbar wie im Modell"
)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum PlaneFeatureDto {
    Versatz {
        basis: PlaneDto,
        abstand: f64,
        /// Ab Format 38: „Bis Objekt“; die Ebene liegt durch diesen Punkt, `abstand` bleibt
        /// gespeichert. Fehlt ohne.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bis: Option<PunktDto>,
    },
    Winkel {
        achse: AchseDto,
        winkel: f64,
    },
    Mitte {
        a: PlaneDto,
        b: PlaneDto,
    },
    DreiPunkte {
        punkte: [PunktDto; 3],
    },
    Tangential {
        flaeche: FaceRefDto,
        basis: PlaneDto,
        winkel: f64,
    },
    /// Lotrechte Ebene (ab Format 38): senkrecht auf der Richtung `richtung` (`u`/`v`) der Basis,
    /// `abstand` mm entlang dieser Richtung; mit `bezug` („Auf Objekt“) durch diesen Punkt
    /// (`abstand` bleibt gespeichert). `bezug` fehlt ohne.
    Lotrecht {
        basis: LotBasisDto,
        richtung: UvRichtungDto,
        abstand: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bezug: Option<PunktDto>,
    },
    /// Ebene durch zwei gerade Kanten oder Achsen (ab Format 38).
    ZweiKanten {
        a: AchseDto,
        b: AchseDto,
    },
    /// Ebene entlang Pfad (ab Format 38): Stelle `wert` auf dem Pfad nach `ausdehnung`;
    /// `tangentenkette` ist der Haken der Auswahl im Fenster.
    EntlangPfad {
        pfad: PfadDto,
        ausdehnung: AusdehnungDto,
        wert: f64,
        tangentenkette: bool,
    },
}

/// Basis einer lotrechten Ebene (ab Format 38): ebene Basis (Grundebene, ebene Fläche,
/// Konstruktionsebene) oder gekrümmte Körperfläche (Zylinder, Kegel).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum LotBasisDto {
    Eben { ebene: PlaneDto },
    Gekruemmt { flaeche: FaceRefDto },
}

/// Richtung U oder V der Basis einer lotrechten Ebene (ab Format 38): `u` oder `v`.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UvRichtungDto {
    U,
    V,
}

/// Pfad einer Ebene entlang Pfad (ab Format 38): Kette aus Körperkanten und Skizzenkurven
/// (Laufrichtung = Richtung der ersten) oder eine Achse.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum PfadDto {
    Kanten { kanten: Vec<AchsKanteDto> },
    Achse { achse: AchseDto },
}

/// Lage auf dem Pfad (ab Format 38): `proportional` (`wert` als Anteil 0…1), `absolut`
/// (`wert` in mm vom Anfang) oder `bis_objekt` (der Pfadpunkt am nächsten zu `punkt`, `wert` als
/// Versatz entlang der Laufrichtung, mm).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum AusdehnungDto {
    Proportional,
    Absolut,
    BisObjekt { punkt: PunktDto },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FrameDto {
    pub ursprung: V3,
    pub x: V3,
    pub y: V3,
    pub z: V3,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PointDto {
    pub x: usize,
    pub y: usize,
    /// Ab Format 20: Index der z-Variable eines 3D-Punkts; fehlt bei einem 2D-Punkt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub z: Option<usize>,
    pub konstruktion: bool,
    pub aktiv: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum CurveKindDto {
    Linie {
        a: usize,
        b: usize,
    },
    Kreis {
        mitte: usize,
        radius: usize,
    },
    Bogen {
        mitte: usize,
        start: usize,
        ende: usize,
    },
    Ellipse {
        mitte: usize,
        ax: usize,
        ay: usize,
        /// Ab Format 20: z-Anteil der großen Halbachse einer Ellipse mit Normale.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        az: Option<usize>,
        klein: usize,
    },
    Spline {
        punkte: Vec<usize>,
        /// Ab Format 17: Griffe an Stützpunkten; fehlt, wenn es keine gibt.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        griffe: Vec<GriffDto>,
    },
    /// Ab Format 13: gegen den Uhrzeigersinn von `start` nach `ende` auf der Ellipse.
    Ellipsenbogen {
        mitte: usize,
        ax: usize,
        ay: usize,
        /// Ab Format 20: wie bei [`CurveKindDto::Ellipse`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        az: Option<usize>,
        klein: usize,
        start: usize,
        ende: usize,
    },
    /// Ab Format 17: Spline mit Kontrollpunkten; `grad` ist der wirksame Grad.
    KontrollSpline {
        punkte: Vec<usize>,
        grad: u8,
        knoten: Vec<f64>,
    },
    /// Ab Format 17: Kegelschnitt mit Scheitel und Rho.
    Kegelschnitt {
        start: usize,
        ende: usize,
        scheitel: usize,
        rho: f64,
    },
    /// Ab Format 17: projizierte Freiformkurve, unveränderlich; `punkte` in Skizzenkoordinaten.
    /// Geschlossen: `start == ende`.
    FesterSpline {
        start: usize,
        ende: usize,
        grad: usize,
        knoten: Vec<f64>,
        punkte: Vec<[f64; 2]>,
        gewichte: Vec<f64>,
        /// Ab Format 20: z der Kontrollpunkte einer Freiformkurve im Raum; fehlt, wenn alle
        /// null sind.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        hoehen: Vec<f64>,
    },
}

/// Griff an einem Stützpunkt eines Splines (ab Format 17).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GriffDto {
    pub an: usize,
    pub linie: usize,
    pub spitze: usize,
    #[serde(default, skip_serializing_if = "GriffKruemmungDto::ist_form")]
    pub kruemmung: GriffKruemmungDto,
}

/// Krümmung an einem Griff (ab Format 17); fehlt in der Datei, wenn sie aus der Form folgt.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Default)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum GriffKruemmungDto {
    #[default]
    Form,
    Gerade,
    Bogen {
        bogen: usize,
        mitte: usize,
        anderes: usize,
    },
}

impl GriffKruemmungDto {
    fn ist_form(&self) -> bool {
        matches!(self, GriffKruemmungDto::Form)
    }
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct CurveDto {
    pub art: CurveKindDto,
    pub konstruktion: bool,
    /// Mittellinie (ab Format 14); fehlt in Dateien ohne Mittellinie.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mittellinie: bool,
    pub aktiv: bool,
    /// Kontrollpunktrahmen (ab Format 19); fehlt, wenn aus.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub rahmen: bool,
    /// Ab Format 20: Normale einer ebenen Kurve außerhalb der Skizzenebene; fehlt in der
    /// Skizzenebene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normale: Option<V3>,
    /// Ab Format 21: Krümmungskamm der Kurve; fehlt ohne Kamm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kamm: Option<KammDto>,
}

/// Krümmungskamm einer Kurve (ab Format 21): Zahl der Zähne und Maßstab ihrer Länge.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
pub struct KammDto {
    pub dichte: u32,
    pub massstab: f64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum LineOrPointsDto {
    Linie { kurve: usize },
    Punkte { a: usize, b: usize },
}

/// Abhängigkeiten; Punkte und Kurven als Indizes, Maße als Zahlen.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum ConstraintKindDto {
    Deckungsgleich {
        a: usize,
        b: usize,
    },
    PunktAufKurve {
        punkt: usize,
        kurve: usize,
    },
    Waagerecht {
        ziel: LineOrPointsDto,
    },
    Senkrecht {
        ziel: LineOrPointsDto,
    },
    Parallel {
        a: usize,
        b: usize,
    },
    Rechtwinklig {
        a: usize,
        b: usize,
    },
    Tangential {
        a: usize,
        b: usize,
    },
    Gleich {
        a: usize,
        b: usize,
    },
    Fest {
        punkt: usize,
        x: f64,
        y: f64,
    },
    Symmetrisch {
        a: usize,
        b: usize,
        achse: usize,
    },
    Mittelpunkt {
        punkt: usize,
        kurve: usize,
    },
    Abstand {
        a: usize,
        b: usize,
        wert: f64,
    },
    AbstandPunktLinie {
        punkt: usize,
        kurve: usize,
        wert: f64,
    },
    Radius {
        kurve: usize,
        wert: f64,
    },
    Durchmesser {
        kurve: usize,
        wert: f64,
    },
    Winkel {
        a: usize,
        b: usize,
        wert: f64,
    },
    BogenRadius {
        kurve: usize,
    },
    EllipseGross {
        kurve: usize,
        wert: f64,
    },
    EllipseKlein {
        kurve: usize,
        wert: f64,
    },
    EllipseWinkel {
        kurve: usize,
        wert: f64,
    },
    /// Ab Format 13: intern, die Enden eines Ellipsenbogens liegen auf seiner Ellipse.
    EllipsenbogenEnden {
        kurve: usize,
    },
    /// Ab Format 15: zwei Linien auf derselben Geraden.
    Kollinear {
        a: usize,
        b: usize,
    },
    /// Ab Format 17, intern: Krümmungsgriff des Splines `kurve` am Stützpunkt `punkt`.
    KruemmungsGriff {
        kurve: usize,
        punkt: usize,
    },
    /// Ab Format 15: glatter Übergang, Kurve und ihr Ende, Kurve und ihr Ende.
    Glatt {
        a: usize,
        punkt_a: usize,
        b: usize,
        punkt_b: usize,
    },
    /// Ab Format 15: waagerechter Abstand zweier Punkte.
    AbstandWaagerecht {
        a: usize,
        b: usize,
        wert: f64,
    },
    /// Ab Format 15: senkrechter Abstand zweier Punkte.
    AbstandSenkrecht {
        a: usize,
        b: usize,
        wert: f64,
    },
    /// Ab Format 15: doppelter Abstand eines Punktes von einer Mittellinie.
    DurchmesserZurAchse {
        punkt: usize,
        kurve: usize,
        wert: f64,
    },
    /// Ab Format 15: Gesamtlänge eines geraden Langlochs (Mitten a, b, eine Kappe).
    LanglochGesamt {
        a: usize,
        b: usize,
        kappe: usize,
        wert: f64,
    },
    /// Ab Format 15: ein Wert eines Musters (Index des Musters, Feld, Wert).
    MusterWert {
        muster: usize,
        feld: MusterFeldDto,
        wert: f64,
    },
    /// Ab Format 20: Linie oder zwei Punkte parallel zur z-Achse der Skizze.
    EntlangZ {
        ziel: LineOrPointsDto,
    },
    /// Ab Format 20: fester Punkt im Raum.
    #[serde(rename = "fest3")]
    Fest3 {
        punkt: usize,
        x: f64,
        y: f64,
        z: f64,
    },
    /// Ab Format 20, intern: Eine Kurve mit Normale bleibt in ihrer Ebene.
    InEbene {
        kurve: usize,
    },
    /// Ab Format 20, intern: große Halbachse (x, y, z) und kleine Halbachse einer einbezogenen
    /// Ellipse im Raum.
    Ellipsenachsen3 {
        kurve: usize,
        x: f64,
        y: f64,
        z: f64,
        klein: f64,
    },
    /// Ab Format 21: Tangente am Ende, Kurve und ihr Ende, Kurve und ihr Ende; die Richtungen am
    /// gemeinsamen Punkt sind gleich oder entgegengesetzt.
    TangenteEnde {
        a: usize,
        punkt_a: usize,
        b: usize,
        punkt_b: usize,
    },
}

/// Feld eines Musterwerts.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum MusterFeldDto {
    Anzahl1,
    Abstand1,
    Anzahl2,
    Abstand2,
    Anzahl,
    Winkel,
    /// Startpunkt auf dem Pfad (ab Format 52).
    Start,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ConstraintDto {
    pub art: ConstraintKindDto,
    pub zweig: i8,
    pub gesteuert: bool,
    pub aktiv: bool,
    pub intern: bool,
    pub extra: Option<usize>,
    pub lebt: bool,
    /// Ab Format 21: Das Winkelmaß misst den Gegenwinkel; fehlt, wenn aus.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub gegenwinkel: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SketchDto {
    pub name: String,
    pub ebene: FrameDto,
    pub linear: f64,
    pub winkel: f64,
    pub werte: Vec<f64>,
    pub punkte: Vec<PointDto>,
    pub kurven: Vec<CurveDto>,
    pub abhaengigkeiten: Vec<ConstraintDto>,
    /// Muster (ab Format 15), auch aufgelöste; fehlt in Skizzen ohne Muster.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub muster: Vec<PatternDto>,
    /// Texte (ab Format 18), auch gelöschte; fehlt in Skizzen ohne Text.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub texte: Vec<TextDto>,
    /// Haken „3D-Skizze“ (ab Format 20); fehlt, wenn aus.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub drei_d: bool,
}

/// Waagerechte Ausrichtung eines Textes (ab Format 18).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WaagerechtDto {
    Links,
    Mitte,
    Rechts,
}

/// Senkrechte Ausrichtung eines Textes im Rahmen (ab Format 18).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SenkrechtDto {
    Oben,
    Mitte,
    Unten,
}

/// Wo ein Text steht (ab Format 18): im Rahmen aus vier Linien zwischen vier Ecken (Linie `i`
/// von Ecke `i` nach Ecke `i + 1`, Linie 0 ist die Grundlinie) oder auf einer Kurve.
///
/// Bewusst extern getaggt (`"lage": {"rahmen": {…}}`), anders als die übrigen Arten mit
/// `tag = "typ"`: So stehen in der Datei genau die Schlüssel, die Spec G2 nennt (`rahmen` oder
/// `pfad` mit ihren Feldern), ohne zusätzlichen `typ`. Ändern hieße ein neues Format.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TextLageDto {
    Rahmen {
        linien: [usize; 4],
        ecken: [usize; 4],
        waagerecht: WaagerechtDto,
        senkrecht: SenkrechtDto,
    },
    Pfad {
        kurve: usize,
        oberhalb: bool,
        anpassen: bool,
        waagerecht: WaagerechtDto,
    },
}

/// Ein Text einer Skizze (ab Format 18, Skizzen 8). Nur der Familienname, Fett und Kursiv, nie
/// Schriftdaten; die erzeugten Kurven und Punkte stehen als normale Einträge in der Skizze.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct TextDto {
    pub inhalt: String,
    pub schrift: String,
    pub fett: bool,
    pub kursiv: bool,
    /// Höhe in mm (Geviert der Schrift).
    pub hoehe: f64,
    /// Zeichenabstand in Prozent.
    pub abstand: f64,
    pub umkehren_waagerecht: bool,
    pub umkehren_senkrecht: bool,
    pub lage: TextLageDto,
    /// Ab Format 20: Normale der Ebene eines Textes in 3D; fehlt in der Skizzenebene.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normale: Option<V3>,
    pub kurven: Vec<usize>,
    pub punkte: Vec<usize>,
    pub lebt: bool,
}

/// Richtung eines Rechteckmusters (ab Format 15).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum MusterRichtungDto {
    SkizzeX,
    SkizzeY,
    Linie {
        kurve: usize,
    },
    /// Senkrecht zur ersten Richtung (nur als zweite Richtung).
    Senkrecht,
}

/// Art eines Kreismusters (ab Format 15).
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum KreisArtDto {
    Voll,
    Winkel,
    Symmetrisch,
}

/// Art eines Musters (ab Format 15). `gesamt`: der Wert ist die Gesamtlänge statt des Abstands.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum MusterArtDto {
    Rechteck {
        richtungen: [MusterRichtungDto; 2],
        gesamt: [bool; 2],
        symmetrisch: [bool; 2],
    },
    Kreis {
        mitte: usize,
        art: KreisArtDto,
    },
    /// Ab Format 52 (TP 12).
    Pfad {
        kurven: Vec<usize>,
        gesamt: bool,
        symmetrisch: bool,
        umgekehrt: bool,
        entlang: bool,
    },
}

/// Ein Exemplar eines Musters an seiner Lage im Gitter: Punkte parallel zu den Vorlagenpunkten,
/// Kurven parallel zu den Vorlagen (ab Format 15).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ExemplarDto {
    pub lage: [i32; 2],
    pub punkte: Vec<usize>,
    pub kurven: Vec<usize>,
}

/// Ein Muster (ab Format 15): Punkte, Kurven und Werte (`muster_wert`) als Indizes. Die Exemplare
/// stehen mit ihren Ids in der Datei, damit Bindungen an sie bleiben.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PatternDto {
    pub art: MusterArtDto,
    pub vorlagen: Vec<usize>,
    pub vorlagenpunkte: Vec<usize>,
    pub werte: Vec<usize>,
    pub exemplare: Vec<ExemplarDto>,
    /// Abgewählte Lagen im Gitter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub abgewaehlt: Vec<[i32; 2]>,
    pub lebt: bool,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SketchFeatureDto {
    pub skizze: SketchDto,
    pub lage: PlaneDto,
    pub kopien: Vec<EdgeCopyDto>,
    /// Formeln der bestimmenden Maße (ab Format 9), aufsteigend nach Abhängigkeit. Leer heißt:
    /// fehlt (alte Dateien Byte für Byte).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formeln: Vec<SketchFormulaDto>,
    /// Höhenformeln der Texte (ab Format 22), aufsteigend nach Text. Leer heißt: fehlt (alte
    /// Dateien Byte für Byte).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hoehenformeln: Vec<TextFormulaDto>,
}

/// Art einer Verrundung (Grad, Prozent und Millimeter wie im Feature).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BlendArtDto {
    Rundung { radius: f64 },
    RundungVariabel { punkte: Vec<[f64; 2]> },
    FaseGleich { abstand: f64 },
    FaseZwei { abstand1: f64, abstand2: f64 },
    FaseWinkel { abstand: f64, winkel: f64 },
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum KindDto {
    Skizze(Box<SketchFeatureDto>),
    Quader {
        groesse: V3,
        ursprung: V3,
    },
    Zylinder {
        radius: f64,
        hoehe: f64,
        ursprung: V3,
    },
    Kugel {
        radius: f64,
        ursprung: V3,
    },
    Kegel {
        radius: f64,
        hoehe: f64,
        ursprung: V3,
    },
    Extrusion {
        skizze: u64,
        /// Alte Profilnummer (bisherige Extraktion); genau eins von `profil` und `profile`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profil: Option<usize>,
        /// Profil-Verweise (ab Format 13, Teilprojekt Skizzen 1), nur wenn sie sich nicht als
        /// alte Profilnummer schreiben lassen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<Vec<ProfilVerweisDto>>,
        hoehe: f64,
        /// Verjüngungswinkel in Grad (ab Format 33), nur wenn ≠ 0.
        #[serde(default, skip_serializing_if = "is_zero_f64")]
        verjuengung: f64,
        /// Ebene Körperflächen als Profil (ab Format 35); genau eins von `profil`, `profile`,
        /// `flaechen` und `kurven`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flaechen: Option<Vec<FaceRefDto>>,
        /// Kurven der Skizze als Profil für „Dünn“ (ab Format 35).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kurven: Option<Vec<usize>>,
        /// Start, Grenztypen, Richtung, Dünn, Operation und Körper (ab Format 35); fehlt, wenn
        /// alles auf der Vorgabe steht.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        optionen: Option<Box<ExtrusionOptionenDto>>,
    },
    Rotation {
        skizze: u64,
        /// Alte Profilnummer (bisherige Extraktion); genau eins von `profil` und `profile`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profil: Option<usize>,
        /// Profil-Verweise (ab Format 13, Teilprojekt Skizzen 1), nur wenn sie sich nicht als
        /// alte Profilnummer schreiben lassen.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<Vec<ProfilVerweisDto>>,
        achse: usize,
        /// Ebene Körperflächen als Profil (ab Format 35).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flaechen: Option<Vec<FaceRefDto>>,
        /// Kurven der Skizze als Profil (ab Format 35).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kurven: Option<Vec<usize>>,
        /// Achse, Grenztypen, Richtung, Operation und Körper (ab Format 35); fehlt, wenn alles
        /// auf der Vorgabe steht.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        optionen: Option<Box<RotationOptionenDto>>,
    },
    Boolesch {
        ziel: BodyRefDto,
        werkzeug: BodyRefDto,
        operation: String,
    },
    Verschieben {
        koerper: BodyRefDto,
        versatz: V3,
    },
    /// Mehrere Körper bewegen (ab Format 47, TP 9).
    KoerperVerschieben {
        koerper: Vec<BodyRefDto>,
        bewegung: Box<BewegungDto>,
    },
    /// Körper skalieren (ab Format 47, TP 9); `punkt` bleibt liegen.
    KoerperSkalieren {
        koerper: Vec<BodyRefDto>,
        punkt: Box<PunktDto>,
        faktoren: FaktorenDto,
    },
    /// Körper kopieren/einfügen (ab Format 47, TP 9).
    KoerperKopieren {
        kopien: Vec<KopieDto>,
    },
    /// Rechteckige Anordnung, runde oder auf einem Pfad (ab Format 52, TP 12): entweder Körper,
    /// Arbeitsschritte, Flächen oder ein Stück Konstruktionsgeometrie.
    Anordnung {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        koerper: Vec<BodyRefDto>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        konstruktion: Option<Box<KonstruktionDto>>,
        /// Arbeitsschritte statt Körper; dann steht `berechnen` dabei: `identisch`,
        /// `angepasst` oder `optimiert`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        schritte: Vec<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        berechnen: Option<String>,
        /// Flächen statt Körper, je Körper zusammengefasst.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        flaechen: Vec<FlaechenWahlDto>,
        lage: Box<AnordnungslageDto>,
        /// Abgewählte Exemplare, Nummer je Richtung.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        abgewaehlt: Vec<[i32; 2]>,
        /// Name je Kopie, nach der Nummer ihrer Kennung.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        #[serde(deserialize_with = "number_keys")]
        namen: BTreeMap<u32, String>,
    },
    /// Körper, Arbeitsschritte, Flächen oder ein Stück Konstruktionsgeometrie spiegeln (ab
    /// Format 52, TP 12).
    Spiegeln {
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        koerper: Vec<BodyRefDto>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        konstruktion: Option<Box<KonstruktionDto>>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        schritte: Vec<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        berechnen: Option<String>,
        /// Flächen statt Körper, je Körper zusammengefasst.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        flaechen: Vec<FlaechenWahlDto>,
        ebene: PlaneDto,
        verbinden: bool,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        #[serde(deserialize_with = "number_keys")]
        namen: BTreeMap<u32, String>,
    },
    /// Körper entfernen (ab Format 47, TP 9).
    KoerperEntfernen {
        koerper: BodyRefDto,
    },
    Verrunden {
        koerper: BodyRefDto,
        kanten: Vec<EdgeRefDto>,
        art: BlendArtDto,
        tangentenkette: bool,
    },
    /// Schale (ab Format 44), Dicken in mm; `wandungstyp`: `scharf`, `abgerundet`; `richtung`:
    /// `innen`, `aussen`, `beide`.
    Schale {
        ziele: Vec<SchaleZielDto>,
        tangentenkette: bool,
        wandungstyp: String,
        richtung: String,
        innere_dicke: f64,
        aeussere_dicke: f64,
    },
    /// Fläche versetzen (ab Format 45), Abstand in mm.
    FlaecheVersetzen {
        auswahl: Vec<FlaechenWahlDto>,
        abstand: f64,
    },
    /// Flächen verschieben (ab Format 50, TP 13); die Bewegung wie bei Körpern, ohne Ausrichten.
    FlaechenVerschieben {
        auswahl: Vec<FlaechenWahlDto>,
        bewegung: Box<BewegungDto>,
    },
    /// Verjüngung (ab Format 51, TP 13 Etappe 4), Winkel in Grad.
    Verjuengung {
        auswahl: Vec<FlaechenWahlDto>,
        tangentenkette: bool,
        zugrichtung: PlaneDto,
        umkehren: bool,
        verjuengungstyp: VerjuengungstypDto,
        winkel: f64,
        winkel2: f64,
    },
    /// Fläche ersetzen (ab Format 45).
    FlaecheErsetzen {
        auswahl: Vec<FlaechenWahlDto>,
        tangentenkette: bool,
        ziel: ErsatzDto,
    },
    /// Kombinieren (ab Format 48); `operation`: `vereinigen`, `abziehen`, `schneiden`.
    Kombinieren {
        ziel: BodyRefDto,
        werkzeuge: Vec<BodyRefDto>,
        operation: String,
        werkzeuge_behalten: bool,
    },
    /// Körper teilen (ab Format 48).
    KoerperTeilen {
        koerper: Vec<BodyRefDto>,
        werkzeuge: Vec<TeilungswerkzeugDto>,
        erweitern: bool,
    },
    /// Fläche teilen (ab Format 48).
    FlaecheTeilen {
        auswahl: Vec<FlaechenWahlDto>,
        werkzeuge: Vec<TeilungswerkzeugDto>,
        teilungstyp: TeilungstypDto,
    },
    /// Silhouette geteilt (ab Format 48); `vorgang`: `flaechen`, `wandung`, `volumen`.
    SilhouetteTeilen {
        koerper: BodyRefDto,
        richtung: RichtungDto,
        vorgang: String,
    },
    /// Netz-Körper (ab Format 3): Netz aus `netze`, Lage in mm, Drehung als Quaternion
    /// [x, y, z, w], Maßstab.
    NetzKoerper {
        netz: u64,
        versatz: V3,
        drehung: [f64; 4],
        massstab: f64,
    },
    /// STEP-Körper (ab Format 10): Form aus `step_formen`. Keine Lagefelder (Plan P6).
    StepKoerper {
        form: u64,
    },
    /// Konstruktionsebene (ab Format 16, Skizzen 6).
    Konstruktionsebene(Box<KonstruktionsebeneDto>),
    /// Konstruktionsachse (ab Format 36, TP 5c).
    Konstruktionsachse(Box<AxisFeatureDto>),
    /// Konstruktionspunkt (ab Format 39, TP 7 Etappe 2).
    Konstruktionspunkt(Box<PunktFeatureDto>),
    /// Benutzerkoordinatensystem (ab Format 41, TP 7 Etappe 3).
    Benutzerkoordinatensystem(Box<BksDto>),
    /// Leinwand (ab Format 19, Skizzen 9).
    Leinwand(Box<LeinwandDto>),
    /// Bohrung (ab Format 46, TP 11).
    Bohrung(Box<BohrungDto>),
    /// Gewinde an zylindrischen Flächen (ab Format 49, TP 11 Etappe 2).
    Gewinde(Box<GewindeDto>),
    /// Körper eines Plug-ins (ab Format 26, Plug-ins Etappe 6).
    PluginKoerper(Box<PluginKoerperDto>),
}

/// Faktoren beim Skalieren von Körpern (ab Format 47), ohne Einheit.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum FaktorenDto {
    Einheitlich {
        faktor: f64,
    },
    /// Je Weltachse X, Y, Z.
    NichtEinheitlich {
        achsen: V3,
    },
}

/// Lage der Exemplare einer Anordnung (ab Format 52); `verteilung`: `voll`, `winkel`,
/// `symmetrisch`, Winkel in Grad.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "art", rename_all = "snake_case")]
pub enum AnordnungslageDto {
    Rechteckig {
        richtung1: ReiheDto,
        richtung2: ReiheDto,
    },
    Rund {
        achse: DrehgeradeDto,
        anzahl: f64,
        winkel: f64,
        verteilung: String,
    },
    /// `start` als Anteil der Pfadlänge (0 bis 1); ohne `entlang` behalten die Exemplare ihre
    /// Ausrichtung.
    Pfad {
        kanten: Vec<AchsKanteDto>,
        umgekehrt: bool,
        /// Beim Wählen geschlossen (ab Format 54).
        #[serde(default, skip_serializing_if = "is_false")]
        geschlossen: bool,
        anzahl: f64,
        verteilung: String,
        wert: f64,
        start: f64,
        symmetrisch: bool,
        entlang: bool,
    },
}

/// Ebene, Achse oder Punkt als Quelle einer Anordnung oder Spiegelung (ab Format 52). Eine Kopie
/// davon steht in Verweisen als `Schritt + Nummer · 2³²`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum KonstruktionDto {
    Ebene(PlaneDto),
    Achse(AchseDto),
    Punkt(PunktDto),
}

/// Eine Richtung der rechteckigen Anordnung (ab Format 52), `wert` in mm; `verteilung`: `abstand`,
/// `ausdehnung`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ReiheDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub achse: Option<AchseDto>,
    pub anzahl: f64,
    pub verteilung: String,
    pub wert: f64,
    pub symmetrisch: bool,
}

/// Ein kopierter Körper (ab Format 47): Original und fester Name der Kopie.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KopieDto {
    pub koerper: BodyRefDto,
    pub name: String,
}

/// Bohrung (ab Format 46, TP 11). Längen in mm, Winkel in Grad. Gewinde tragen Bezeichnung, Klasse
/// und die gerechneten Maße; beim Laden gelten die Maße, die Bibliothek wird nicht befragt.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BohrungDto {
    pub platzierung: BohrPlatzierungDto,
    pub form: BohrFormDto,
    pub gewindetyp: BohrGewindeDto,
    pub durchmesser: f64,
    pub spitze: BohrSpitzeDto,
    pub grenze: BohrGrenzeDto,
    /// „Richtung umkehren“.
    #[serde(default, skip_serializing_if = "is_false")]
    pub umkehren: bool,
    /// Die beteiligten Körper werden bei jeder Berechnung neu bestimmt (`Auto`).
    #[serde(default, skip_serializing_if = "is_false")]
    pub automatisch: bool,
    /// Feste beteiligte Körper (leer bei `automatisch`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub beteiligte: Vec<BodyRefDto>,
    /// Letzte Lage gelöschter Skizzenpunkte (ab Format 54). Leer heißt: fehlt.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verlorene_punkte: Vec<VerlorenerPunktDto>,
}

/// Ein gelöschter Skizzenpunkt einer Bohrung mit seiner letzten Lage in der Skizze.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct VerlorenerPunktDto {
    pub skizze: u64,
    pub punkt: usize,
    pub lage: [f64; 3],
}

/// Lage der Bohrungen: „An Punkt“ oder „Aus Skizze“ (je Skizzenpunkt eine).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BohrPlatzierungDto {
    AnPunkt {
        ebene: PlaneDto,
        punkt: BohrPunktDto,
        /// Bezugskanten, höchstens zwei.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        kanten: Vec<BezugskanteDto>,
    },
    AusSkizze {
        punkte: Vec<BohrSkizzenpunktDto>,
    },
}

/// Punkt der Platzierung „An Punkt“; `frei` in Koordinaten der Platzierungsebene.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BohrPunktDto {
    Frei { x: f64, y: f64 },
    Bezug { punkt: PunktDto },
    Mitte { mitte: PunktMitteDto },
    Kantenmitte { kante: EdgeRefDto },
}

/// Bezugskante der Platzierung „An Punkt“; `andere_seite` zählt den Abstand von der Fläche weg.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BezugskanteDto {
    pub kante: EdgeRefDto,
    pub abstand: f64,
    #[serde(default, skip_serializing_if = "is_false")]
    pub andere_seite: bool,
}

/// Punkt einer Skizze als Lage einer Bohrung.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct BohrSkizzenpunktDto {
    pub skizze: u64,
    pub punkt: usize,
}

/// Bohrungstyp.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BohrFormDto {
    Einfach,
    ZylindrischeSenkung { durchmesser: f64, tiefe: f64 },
    KonischeSenkung { durchmesser: f64, winkel: f64 },
}

/// Bohrungspunkt. Eigene Art statt eines wahlweisen Winkels: Eine nicht endliche Zahl schreibt
/// serde_json als `null`, sie läse sich sonst still als „Flach“.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BohrSpitzeDto {
    Flach,
    Winkel { winkel: f64 },
}

/// Grenze der Bohrung.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BohrGrenzeDto {
    Abstand { tiefe: f64 },
    Bis { ziel: BohrZielDto },
    Alle,
}

/// Ziel der Grenze „Bis“.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BohrZielDto {
    Basis { basis: PlaneDto },
    Punkt { punkt: PunktDto },
}

/// Gewindetyp der Bohrung.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum BohrGewindeDto {
    Ohne,
    Durchgang {
        norm: DurchgangNormDto,
        schraube: SchraubeDto,
        groesse: String,
        passung: PassungDto,
    },
    Gewinde {
        norm: GewindeNormDto,
        bezeichnung: String,
        klasse: String,
        /// Fehlt bei einem Rechtsgewinde.
        #[serde(default, skip_serializing_if = "is_false")]
        linksgewinde: bool,
        masse: GewindeMasseDto,
        /// Fehlt bei voller Länge.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bereich: Option<GewindeBereichDto>,
        /// Echte Gänge am Körper (ab Format 53); fehlt bei einem kosmetischen Gewinde.
        #[serde(default, skip_serializing_if = "is_false")]
        modelliert: bool,
    },
    Verjuengt {
        norm: GewindeNormDto,
        bezeichnung: String,
        masse: KegelgewindeMasseDto,
    },
}

/// Gewindefamilie.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GewindeNormDto {
    IsoMetrisch,
    Unified,
    RohrZylindrisch,
    Npt,
    Rc,
    /// Eigenes Gewinde des Nutzers (ab Format 49).
    Eigene,
}

/// Norm der Durchgangslöcher.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DurchgangNormDto {
    Iso,
    Asme,
}

/// Schraubenart eines Durchgangslochs.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum SchraubeDto {
    Zylinderkopf,
    Senkkopf,
    Sechskant,
}

/// Passung eines Durchgangslochs.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PassungDto {
    Eng,
    Normal,
    Weit,
}

/// Gerechnete Maße eines zylindrischen Gewindes in mm.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GewindeMasseDto {
    pub aussen: f64,
    pub flanke: f64,
    pub kern: f64,
    pub steigung: f64,
}

/// Gerechnete Maße eines kegeligen Gewindes in mm, `halber_winkel` in Grad.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KegelgewindeMasseDto {
    pub kernloch: f64,
    pub nutzlaenge: f64,
    pub steigung: f64,
    pub halber_winkel: f64,
}

/// Gewindebereich: Länge ab der Platzierungsebene, Versatz ab dem Boden der Senkung.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GewindeBereichDto {
    pub laenge: f64,
    pub versatz: f64,
}

/// Schritt „Gewinde“ (ab Format 49, TP 11 Etappe 2). Längen in mm; beim Laden gelten die Maße, die
/// Bibliothek wird nicht befragt.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GewindeDto {
    pub auswahl: Vec<FlaechenWahlDto>,
    pub norm: GewindeNormDto,
    pub bezeichnung: String,
    pub klasse: String,
    /// Fehlt bei einem Rechtsgewinde.
    #[serde(default, skip_serializing_if = "is_false")]
    pub linksgewinde: bool,
    pub masse: GewindeMasseDto,
    /// Innengewinde (Lochwand), sonst Außengewinde.
    pub innen: bool,
    /// Fehlt bei voller Länge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bereich: Option<GewindeTeilDto>,
    /// Echte Gänge am Körper (ab Format 53); fehlt bei einem kosmetischen Gewinde.
    #[serde(default, skip_serializing_if = "is_false")]
    pub modelliert: bool,
}

/// Teilgewinde: Länge und Versatz zählen beide ab `ende`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct GewindeTeilDto {
    pub ende: GewindeEndeDto,
    pub laenge: f64,
    pub versatz: f64,
}

/// Ende der Zylinderfläche entlang der Achse ihres Rahmens.
#[derive(Serialize, Deserialize, Debug, Clone, Copy, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum GewindeEndeDto {
    Unten,
    Oben,
}

/// Körper eines Plug-ins (ab Format 26): Besitzer, Bauanleitung, Eigenschaften und `params`.
/// Der Name steht am Feature.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct PluginKoerperDto {
    /// Plug-in-Kennung des Besitzers.
    pub besitzer: String,
    /// Name des Plug-ins beim letzten Schreiben.
    pub besitzer_name: String,
    pub anleitung: AnleitungDto,
    /// RGBA.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub farbe: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ordner: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bemerkung: Option<String>,
    /// Was der Nutzer nach dem Anlegen selbst gesetzt hat; fehlt, wenn nichts.
    #[serde(default, skip_serializing_if = "NutzerDto::is_empty")]
    pub vom_nutzer: NutzerDto,
    /// Base64 der Bytes von `params`, wie die Bilder.
    pub params: String,
    /// Lage, in die der Nutzer einen Netzkörper verschoben hat (Ruling 20); fehlt, wenn er es
    /// nicht tat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nutzer_lage: Option<NutzerLageDto>,
}

/// Lage des Nutzers an einem Plug-in-Netzkörper: `drehung` als Quaternion [x, y, z, w].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct NutzerLageDto {
    pub drehung: [f64; 4],
    pub versatz: V3,
}

/// Je Wert: hat der Nutzer ihn selbst gesetzt? Fehlende Felder gelten als falsch.
#[derive(Serialize, Deserialize, Debug, Clone, Default, PartialEq)]
pub struct NutzerDto {
    #[serde(default, skip_serializing_if = "is_false")]
    pub name: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub farbe: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub ordner: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub bemerkung: bool,
}

impl NutzerDto {
    fn is_empty(&self) -> bool {
        !(self.name || self.farbe || self.ordner || self.bemerkung)
    }
}

/// Bauanleitung eines Plug-in-Körpers (Kernsegmente; Freiform kommt von Plug-ins nicht vor).
/// `richtung`: `einseitig`, `symmetrisch` oder `umgekehrt`; `achse` = [x1, y1, x2, y2];
/// `winkel` in Grad; `drehung` als Quaternion [x, y, z, w].
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum AnleitungDto {
    Extrudieren {
        ebene: FrameDto,
        profil: ProfilDto,
        tiefe: f64,
        richtung: String,
    },
    Drehen {
        ebene: FrameDto,
        profil: ProfilDto,
        achse: [f64; 4],
        winkel: f64,
    },
    /// Form aus `step_formen`.
    Step {
        form: u64,
        drehung: [f64; 4],
        versatz: V3,
    },
    /// Netz aus `netze`.
    Netz {
        netz: u64,
        drehung: [f64; 4],
        versatz: V3,
    },
    /// Verbund-Körper aus mehreren Schritten (ab Format 33, Plug-in-Schnittstelle 1.1).
    Verbund { schritte: Vec<SchrittDto> },
}

/// Ein Schritt eines Verbunds (`schluessel`: 1–64 Zeichen aus `a-z 0-9 - _`, eindeutig).
/// `op`: `neu`, `verbinden`, `ausschneiden` oder `schnittmenge`.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum SchrittDto {
    Form {
        schluessel: String,
        op: String,
        /// Verpackt, damit die Schrittarten ähnlich groß bleiben; die Datei ändert sich nicht.
        form: Box<FormDto>,
        kopien: KopienDto,
    },
    Verrunden {
        schluessel: String,
        kanten: Vec<KantenwahlDto>,
        groesse: f64,
    },
    Fase {
        schluessel: String,
        kanten: Vec<KantenwahlDto>,
        groesse: f64,
    },
}

/// Formteil eines Verbund-Schritts; Felder wie bei [`AnleitungDto`], dazu der
/// Verjüngungswinkel in Grad (nur wenn ≠ 0).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum FormDto {
    Extrudieren {
        ebene: FrameDto,
        profil: ProfilDto,
        tiefe: f64,
        richtung: String,
        #[serde(default, skip_serializing_if = "is_zero_f64")]
        verjuengung: f64,
    },
    Drehen {
        ebene: FrameDto,
        profil: ProfilDto,
        achse: [f64; 4],
        winkel: f64,
    },
}

/// Lagen eines Formteils: einmal, als Raster (erst Richtung 1, dann 2) oder an Versätzen.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum KopienDto {
    Einmal,
    Raster {
        anzahl1: u32,
        anzahl2: u32,
        abstand1: f64,
        abstand2: f64,
    },
    An {
        punkte: Vec<V3>,
    },
}

/// Kante als Schnitt zweier Flächen früherer Formteile.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct KantenwahlDto {
    pub a: FlaechenwahlDto,
    pub b: FlaechenwahlDto,
}

/// Fläche eines früheren Formteils; `kopie` (ab 1) fehlt, wenn alle Kopien gemeint sind.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct FlaechenwahlDto {
    pub schluessel: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kopie: Option<u32>,
    pub flaeche: FlaechenartDto,
}

/// Art der Fläche: Deckel, Boden, Wand `nr`, Wand `wand` von Loch `loch`, alle Wände oder
/// beliebig.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum FlaechenartDto {
    Deckel,
    Boden,
    Wand { nr: u32 },
    LochWand { loch: u32, wand: u32 },
    AlleWaende,
    Beliebig,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ProfilDto {
    pub aussen: SchleifeDto,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loecher: Vec<SchleifeDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct SchleifeDto {
    pub start: [f64; 2],
    pub segmente: Vec<SegmentDto>,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
#[serde(tag = "typ", rename_all = "snake_case")]
pub enum SegmentDto {
    Linie {
        bis: [f64; 2],
    },
    /// Kreisbogen um `mitte`; `winkel` im Bogenmaß, positiv gegen den Uhrzeigersinn.
    Bogen {
        mitte: [f64; 2],
        winkel: f64,
    },
}

/// Ein Profil-Verweis: Stücke des äußeren Rands in Umlaufreihenfolge, danach die Stücke aller
/// Löcher (siehe `planora_sketch::ProfileRef`).
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub struct ProfilVerweisDto {
    pub aussen: Vec<StueckDto>,
    pub loecher: Vec<StueckDto>,
}

/// Ein Stück eines Profilrands als Tupel: Kurven-Index, normierter Parameterbereich `u0`, `u1`,
/// liegt die Fläche links der Kurvenrichtung, Länge in mm.
pub type StueckDto = (usize, f64, f64, bool, f64);

/// Liest eine Tabelle mit Zahlen als Schlüssel. In JSON sind Schlüssel Texte, und in einem
/// Schritt (nach seiner Art getrennt gelesen) wandelt serde sie nicht selbst um.
fn number_keys<'de, D: serde::Deserializer<'de>>(
    from: D,
) -> std::result::Result<BTreeMap<u32, String>, D::Error> {
    let texts = BTreeMap::<String, String>::deserialize(from)?;
    let number = |(key, value): (String, String)| {
        let n = key.parse::<u32>().map_err(serde::de::Error::custom)?;
        Ok((n, value))
    };
    texts.into_iter().map(number).collect()
}
