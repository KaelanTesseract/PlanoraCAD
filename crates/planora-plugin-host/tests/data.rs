//! Eigener Datenordner je Plug-in (Plug-ins Etappe 5, Task 6): `data.*` ohne Recht, Grenze
//! `data-mb` samt Zwischendateien, kein Ausbruch, Aufräumen beim Start, Entfernen und Update.
//! Alles in Temp-Fundorten (die Datenordner liegen neben `user`, nie im echten Profil).

use planora_plugin_host::data::{self, DATA_FULL, Datenordner};
use planora_plugin_host::manifest::Manifest;
use planora_plugin_host::package::Package;
use planora_plugin_host::places::{self, Places};
use planora_plugin_host::runtime::{Area, CommandContext, Level};
use planora_plugin_host::{EntryState, HostEvent, PluginHost};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FAELLE: &str = "planora.test-faelle";
/// Fälle des Befehls `vertrag` von test-faelle (Ziel des Aufrufs; gleiche Namen im Plug-in).
const VERTRAG_DATEN: u64 = 4;
const VERTRAG_BEENDEN: u64 = 11;

fn wurzel(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("planora-data-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    root
}

fn paket() -> Package {
    let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/data/test-faelle.pcplugin");
    Package::read(&std::fs::read(file).unwrap()).unwrap()
}

fn orte(name: &str) -> Places {
    let root = wurzel(name);
    let p = Places {
        bundled: vec![root.join("mitgeliefert")],
        user: root.join("benutzer"),
        cache: root.join("cache"),
    };
    places::install(&p, &paket(), None).unwrap();
    p
}

fn state(h: &PluginHost) -> EntryState {
    h.entries()
        .iter()
        .find(|e| e.id == FAELLE)
        .unwrap()
        .state
        .clone()
}

fn warten(h: &mut PluginHost) {
    let start = Instant::now();
    loop {
        h.poll();
        if state(h) != EntryState::Loading {
            assert_eq!(state(h), EntryState::Running);
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(60), "lädt zu lange");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn gestartet(p: &Places) -> PluginHost {
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    warten(&mut h);
    h
}

/// Führt `befehl` aus und gibt die Meldungen von test-faelle zurück.
fn befehl(h: &mut PluginHost, befehl: &str) -> Vec<(Level, String)> {
    h.run_command(FAELLE, befehl);
    h.poll()
        .into_iter()
        .filter_map(|e| match e {
            HostEvent::Message {
                plugin,
                level,
                text,
            } if plugin == FAELLE => Some((level, text)),
            _ => None,
        })
        .collect()
}

/// Führt den Fall `fall` des Befehls `vertrag` aus (Ziel des Aufrufs) und gibt die Meldungen
/// zurück.
fn vertrag(h: &mut PluginHost, fall: u64) -> Vec<(Level, String)> {
    h.run_command_in(
        FAELLE,
        "vertrag",
        CommandContext {
            workspace: None,
            target: Some(fall),
        },
    );
    h.poll()
        .into_iter()
        .filter_map(|e| match e {
            HostEvent::Message {
                plugin,
                level,
                text,
            } if plugin == FAELLE => Some((level, text)),
            _ => None,
        })
        .collect()
}

fn eine(m: Vec<(Level, String)>) -> String {
    assert_eq!(m.len(), 1, "{m:?}");
    m.into_iter().next().unwrap().1
}

/// Ruft `poll`, bis der Host nichts mehr vorhat (etwa das Löschen eines Datenordners im
/// Hintergrund); gibt die Ereignisse zurück.
fn bis_ruhig(h: &mut PluginHost) -> Vec<HostEvent> {
    let start = Instant::now();
    let mut events = h.poll();
    while h.has_pending() {
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "Host wird nicht ruhig"
        );
        std::thread::sleep(Duration::from_millis(10));
        events.extend(h.poll());
    }
    events
}

fn daten(p: &Places) -> PathBuf {
    p.data().join(FAELLE)
}

fn manifest_aendern(p: &Places, zusatz: &str) {
    let toml = p.user.join(FAELLE).join("plugin.toml");
    let text = std::fs::read_to_string(&toml).unwrap();
    std::fs::write(&toml, format!("{text}{zusatz}\n")).unwrap();
}

/// Alle Dateinamen unter `dir` (rekursiv, relativ, sortiert).
fn dateien(dir: &Path) -> Vec<String> {
    fn gehen(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let m = std::fs::symlink_metadata(e.path()).unwrap();
            if m.is_dir() && !m.file_type().is_symlink() {
                gehen(base, &e.path(), out);
            } else {
                let rel = e.path().strip_prefix(base).unwrap().to_path_buf();
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    let mut out = Vec::new();
    gehen(dir, dir, &mut out);
    out.sort();
    out
}

/// Legt in `dir` einen Verweis `name` auf den Ordner `target` an: Windows eine Junction
/// (`mklink /J`, braucht keine Rechte), sonst einen symbolischen Link.
fn junction(dir: &Path, name: &str, target: &Path) {
    #[cfg(windows)]
    {
        // `mklink` liest „/“ als Schalter: nur „\“ als Trenner.
        let link: PathBuf = dir.join(name).components().collect();
        let target: PathBuf = target.components().collect();
        let out = std::process::Command::new("cmd")
            .arg("/C")
            .arg("mklink")
            .arg("/J")
            .arg(link)
            .arg(target)
            .output()
            .unwrap();
        assert!(out.status.success(), "mklink /J: {out:?}");
    }
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, dir.join(name)).unwrap();
}

/// Ein symbolischer Link auf den Ordner `target`; unter Windows nur mit Entwicklermodus oder
/// Rechten (sonst `false`, der Fall wird übersprungen).
fn symlink(dir: &Path, name: &str, target: &Path) -> bool {
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_dir(target, dir.join(name)).is_ok()
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, dir.join(name)).is_ok()
    }
}

#[test]
fn data_mb_in_manifest() {
    const M: &str =
        "id = \"a.b\"\nname = \"A\"\nversion = \"0.1.0\"\napi = \"1.0\"\nlicense = \"MIT\"\n";
    assert_eq!(Manifest::parse(M).unwrap().data_mb, 1024);
    assert_eq!(
        Manifest::parse(&format!("{M}data-mb = 16384\n"))
            .unwrap()
            .data_mb,
        16384
    );
    for bad in [0, 16385] {
        let e = Manifest::parse(&format!("{M}data-mb = {bad}\n")).unwrap_err();
        assert!(
            planora_plugin_host::texts::coded(&e).contains("data-mb"),
            "{e}"
        );
    }
}

#[test]
fn data_root_is_sibling_of_plugin_folder() {
    let p = Places::from_env(
        Path::new("C:/Programme/PlanoraCAD/planora-cad.exe"),
        &|k| (k == "APPDATA").then(|| "C:/Nutzer/x/AppData/Roaming".into()),
        true,
    );
    assert_eq!(
        p.data(),
        Path::new("C:/Nutzer/x/AppData/Roaming/PlanoraCAD/plugin-data")
    );
    let l = Places::from_env(
        Path::new("/usr/bin/planora-cad"),
        &|k| (k == "XDG_DATA_HOME").then(|| "/home/x/.local/share".into()),
        false,
    );
    assert_eq!(
        l.data(),
        Path::new("/home/x/.local/share/planora-cad/plugin-data")
    );
}

#[test]
fn data_survives_restart() {
    let p = orte("neustart");
    let mut h = gestartet(&p);
    assert_eq!(
        eine(befehl(&mut h, "daten-schreiben")),
        "daten-schreiben ok"
    );
    assert!(daten(&p).join("data/sub/a.txt").is_file());
    assert!(daten(&p).join("cache/c.bin").is_file());
    h.restart(FAELLE);
    warten(&mut h);
    assert_eq!(
        eine(befehl(&mut h, "daten-lesen")),
        "daten-lesen daten bleiben | sub/ | cache 100"
    );
    // Auch über einen neuen Host (Programmneustart).
    drop(h);
    let mut h = gestartet(&p);
    assert_eq!(
        eine(befehl(&mut h, "daten-lesen")),
        "daten-lesen daten bleiben | sub/ | cache 100"
    );
}

/// Review Focus 4: kein Ausbruch über `..`, absolute Pfade, Laufwerk, `\\?\`, Gerätenamen,
/// Verknüpfungen und Junctions; außerhalb entsteht nichts.
#[test]
fn data_paths_cannot_escape() {
    // Direkt am Datenordner.
    let root = wurzel("ausbruch");
    let draussen = root.join("draussen");
    std::fs::create_dir_all(&draussen).unwrap();
    std::fs::write(draussen.join("geheim.txt"), "geheim").unwrap();
    let d = Datenordner::in_root(&root.join("plugin-data"), "a.b", 1);
    let bereich = root.join("plugin-data/a.b/data");
    assert!(bereich.is_dir() && root.join("plugin-data/a.b/cache").is_dir());
    junction(&bereich, "junction", &draussen);
    let mit_link = symlink(&bereich, "link", &draussen);
    let pfade = [
        "../x",
        "/x",
        "C:/x",
        r"\\?\C:\x",
        "con",
        "nul.txt",
        "a/../../x",
        "x.planora-part",
    ];
    let mut verweise = vec!["junction/neu.txt", "junction/geheim.txt", "junction"];
    if mit_link {
        verweise.extend(["link/neu.txt", "link/geheim.txt", "link"]);
    }
    let faelle = pfade
        .iter()
        .flat_map(|r| [(Area::Data, *r), (Area::Cache, *r)])
        .chain(verweise.iter().map(|r| (Area::Data, *r)));
    // Verweise nur im Bereich `data` (im Zwischenspeicher wäre `junction/` ein neuer Ordner).
    for (a, rel) in faelle {
        assert!(d.write(a, rel, b"raus").is_err(), "write {rel}");
        assert!(d.append(a, rel, b"raus").is_err(), "append {rel}");
        assert!(d.finish(a, rel).is_err(), "finish {rel}");
        assert!(d.read(a, rel).is_err(), "read {rel}");
        assert!(d.read_at(a, rel, 0, 4).is_err(), "read-at {rel}");
        assert!(d.size(a, rel).is_err(), "size {rel}");
        assert!(d.remove(a, rel).is_err(), "remove {rel}");
        d.abort(a, rel);
    }
    assert!(d.list(Area::Data, "junction").is_err());
    // Verweise fehlen in der Liste.
    assert_eq!(d.list(Area::Data, "").unwrap(), Vec::<String>::new());
    assert_eq!(dateien(&draussen), ["geheim.txt"]);
    assert_eq!(
        std::fs::read_to_string(draussen.join("geheim.txt")).unwrap(),
        "geheim"
    );
    assert!(!root.join("x").exists() && !root.join("plugin-data/x").exists());
    // Ein Verweis anstelle des Bereichs selbst gilt auch nicht.
    let d2 = Datenordner::in_root(&root.join("plugin-data"), "c.d", 1);
    let cache2 = root.join("plugin-data/c.d/cache");
    std::fs::remove_dir(&cache2).unwrap();
    junction(&root.join("plugin-data/c.d"), "cache", &draussen);
    assert!(d2.write(Area::Cache, "neu.txt", b"raus").is_err());
    assert!(d2.read(Area::Cache, "geheim.txt").is_err());
    assert!(d2.clear_cache().is_err());
    assert_eq!(dateien(&draussen), ["geheim.txt"]);

    // Über das Plug-in (dieselben Pfade aus `data.*`).
    let p = orte("ausbruch-plugin");
    let mut h = gestartet(&p);
    let bereich = daten(&p).join("data");
    let draussen = p.user.parent().unwrap().join("draussen");
    std::fs::create_dir_all(&draussen).unwrap();
    junction(&bereich, "verweis", &draussen);
    for n in 1..=6 {
        let m = eine(befehl(&mut h, &format!("daten-ausbruch-{n}")));
        assert!(m.starts_with(&format!("daten-ausbruch-{n}: ")), "{m}");
        for teil in ["write ok", "append ok", "read ok"] {
            assert!(!m.contains(teil), "{m}");
        }
    }
    assert_eq!(dateien(&draussen), Vec::<String>::new());
    assert!(!p.user.parent().unwrap().join("aussen.txt").exists());
    assert!(!daten(&p).join("aussen.txt").exists());
}

#[test]
fn data_mb_limit_counts_parts() {
    let root = wurzel("grenze");
    let d = Datenordner::in_root(&root, "a.b", 1);
    d.write(Area::Data, "a.bin", &vec![1u8; 512 << 10]).unwrap();
    // Zwischendatei mit 300 KiB: zählt mit.
    d.append(Area::Cache, "t.bin", &vec![2u8; 300 << 10])
        .unwrap();
    assert_eq!(d.usage(), (812u64) << 10);
    assert_eq!(
        d.append(Area::Data, "b.bin", &vec![3u8; 300 << 10]),
        Err(DATA_FULL.to_string())
    );
    assert_eq!(
        d.write(Area::Data, "c.bin", &vec![3u8; 300 << 10]),
        Err(DATA_FULL.to_string())
    );
    // Der abgelehnte Aufruf lässt den offenen Anhang gültig.
    d.abort(Area::Cache, "t.bin");
    assert_eq!(d.usage(), 512 << 10);
    assert_eq!(
        d.append(Area::Data, "b.bin", &vec![3u8; 600 << 10]),
        Err(DATA_FULL.to_string())
    );
    // Ersetzen zählt die alte Datei nicht doppelt.
    d.write(Area::Data, "a.bin", &vec![1u8; 1000 << 10])
        .unwrap();
    d.append(Area::Data, "b.bin", &vec![3u8; 24 << 10]).unwrap();
    d.finish(Area::Data, "b.bin").unwrap();
    assert_eq!(d.usage(), 1 << 20);
    assert_eq!(d.write(Area::Data, "c", b"x"), Err(DATA_FULL.to_string()));
    assert_eq!(dateien(&root.join("a.b")), ["data/a.bin", "data/b.bin"]);

    // Über das Plug-in mit `data-mb = 1`: schreibt bis „data-full“.
    let p = orte("grenze-plugin");
    manifest_aendern(&p, "data-mb = 1");
    let mut h = gestartet(&p);
    let m = eine(befehl(&mut h, "daten-voll"));
    assert_eq!(
        m,
        format!(
            "daten-voll 4 {DATA_FULL} | append {DATA_FULL} | usage {}",
            1 << 20
        )
    );
}

#[test]
fn leftover_parts_are_swept_on_start() {
    let p = orte("fegen");
    let bereich = daten(&p);
    std::fs::create_dir_all(bereich.join("data/tief")).unwrap();
    std::fs::create_dir_all(bereich.join("cache")).unwrap();
    std::fs::write(bereich.join("data/x.planora-part"), "rest").unwrap();
    std::fs::write(bereich.join("data/tief/y.txt.123-4.planora-part"), "rest").unwrap();
    std::fs::write(bereich.join("cache/z.planora-part"), "rest").unwrap();
    std::fs::write(bereich.join("data/bleibt.txt"), "1").unwrap();
    let mut h = gestartet(&p);
    assert_eq!(dateien(&bereich), ["data/bleibt.txt"]);
    // Eine offene Zwischendatei verschwindet, wenn die Instanz endet (Neustart, Abschalten);
    // das Ziel bleibt unverändert.
    std::fs::write(bereich.join("data/halb.txt"), "alt").unwrap();
    assert_eq!(eine(befehl(&mut h, "daten-halb")), "daten-halb ok");
    assert!(bereich.join("data/halb.txt.planora-part").is_file());
    h.restart(FAELLE);
    assert!(!bereich.join("data/halb.txt.planora-part").exists());
    warten(&mut h);
    assert_eq!(eine(befehl(&mut h, "daten-halb")), "daten-halb ok");
    h.set_enabled(FAELLE, false);
    assert!(!bereich.join("data/halb.txt.planora-part").exists());
    assert_eq!(
        std::fs::read_to_string(bereich.join("data/halb.txt")).unwrap(),
        "alt"
    );
    // Direkt: `sweep_parts` lässt Verweise in Ruhe.
    let root = wurzel("fegen-direkt");
    let draussen = root.join("draussen");
    std::fs::create_dir_all(&draussen).unwrap();
    std::fs::write(draussen.join("fremd.planora-part"), "fremd").unwrap();
    let d = Datenordner::in_root(&root.join("pd"), "a.b", 1);
    junction(&root.join("pd/a.b/data"), "j", &draussen);
    d.sweep_parts();
    assert!(draussen.join("fremd.planora-part").is_file());
}

#[test]
fn clear_cache_keeps_data() {
    let root = wurzel("leeren");
    let d = Datenordner::in_root(&root, "a.b", 16);
    d.write(Area::Data, "d/a.txt", b"daten").unwrap();
    d.write(Area::Cache, "c/b.txt", b"cache").unwrap();
    d.write(Area::Cache, "c.txt", b"cache").unwrap();
    d.append(Area::Cache, "offen.bin", b"teil").unwrap();
    assert_eq!(data::usage_in(&root, "a.b"), (5, 14));
    d.clear_cache().unwrap();
    assert_eq!(data::usage_in(&root, "a.b"), (5, 0));
    assert_eq!(d.list(Area::Cache, "").unwrap(), Vec::<String>::new());
    assert_eq!(d.read(Area::Data, "d/a.txt").unwrap(), b"daten");
    // Der verworfene Anhang ist fort; ein neuer beginnt von vorn.
    assert_eq!(
        d.finish(Area::Cache, "offen.bin"),
        Err("not-appending".into())
    );
    d.write(Area::Cache, "neu.txt", b"x").unwrap();
    // Ohne Instanz (Verwaltung): dieselbe Wirkung.
    data::clear_cache_in(&root, "a.b").unwrap();
    assert_eq!(data::usage_in(&root, "a.b"), (5, 0));
    assert!(root.join("a.b/cache").is_dir());
    // Ein Verweis im Zwischenspeicher wird nur entfernt, nicht verfolgt.
    let draussen = root.join("draussen");
    std::fs::create_dir_all(&draussen).unwrap();
    std::fs::write(draussen.join("x.txt"), "x").unwrap();
    junction(&root.join("a.b/cache"), "j", &draussen);
    data::clear_cache_in(&root, "a.b").unwrap();
    assert!(draussen.join("x.txt").is_file());
    assert_eq!(dateien(&root.join("a.b")), ["data/d/a.txt"]);
    // Ein fehlender Datenordner ist kein Fehler.
    assert_eq!(data::usage_in(&root, "x.y"), (0, 0));
    data::clear_cache_in(&root, "x.y").unwrap();
}

#[test]
fn remove_deletes_data_update_keeps_it() {
    let p = orte("entfernen");
    let mut h = gestartet(&p);
    assert_eq!(
        eine(befehl(&mut h, "daten-schreiben")),
        "daten-schreiben ok"
    );
    // Update (dasselbe Paket neu installiert): der Datenordner bleibt.
    places::install(&p, &paket(), None).unwrap();
    h.rescan(&BTreeMap::new());
    h.replaced(FAELLE, None);
    warten(&mut h);
    assert_eq!(
        eine(befehl(&mut h, "daten-lesen")),
        "daten-lesen daten bleiben | sub/ | cache 100"
    );
    // Mit offener Zwischendatei entfernen: Instanz endet, Plug-in und Datenordner sind fort.
    assert_eq!(eine(befehl(&mut h, "daten-halb")), "daten-halb ok");
    h.uninstall(FAELLE).unwrap();
    assert!(!p.user.join(FAELLE).exists());
    // Der Datenordner geht im Hintergrund.
    bis_ruhig(&mut h);
    assert!(!daten(&p).exists(), "{:?}", dateien(&daten(&p)));
    h.rescan(&BTreeMap::new());
    assert!(h.entries().iter().all(|e| e.id != FAELLE));
    // Nicht installiert: ein Fehler, nichts gelöscht.
    std::fs::create_dir_all(p.data().join("x.y/data")).unwrap();
    assert!(h.uninstall("x.y").is_err());
    assert!(p.data().join("x.y/data").is_dir());
    // Ohne Ordner ist `delete_all_in` kein Fehler.
    data::delete_all_in(&p.data(), "nie.da").unwrap();
}

// Task 9 (Nachträge aus Task 6): Zähler statt Neuzählen, Reservierung, Namen der Zwischendateien.

/// Mehrere Schreiber gleichzeitig (wie Jobs): zusammen nie über `data-mb`, und der Zähler stimmt
/// danach mit der Platte überein.
#[test]
fn concurrent_writes_stay_under_limit() {
    let root = wurzel("gleichzeitig");
    let d = std::sync::Arc::new(Datenordner::in_root(&root, "a.b", 1));
    let faeden: Vec<_> = (0..8)
        .map(|n| {
            let d = std::sync::Arc::clone(&d);
            std::thread::spawn(move || {
                d.write(Area::Data, &format!("f{n}.bin"), &vec![1u8; 300 << 10])
                    .is_ok()
            })
        })
        .collect();
    let gut = faeden
        .into_iter()
        .map(|f| f.join().unwrap())
        .filter(|ok| *ok)
        .count();
    // 1 MiB fasst drei Dateien zu 300 KiB, nie vier.
    assert_eq!(gut, 3);
    assert_eq!(d.usage(), 3 * (300 << 10));
    assert_eq!(data::usage_in(&root, "a.b"), (3 * (300 << 10), 0));
}

/// Der Zähler folgt Ersetzen, Anhängen, Abschließen, Verwerfen und Löschen, ohne die Platte neu zu
/// lesen; was von außen gelöscht wurde, zählt er vor `data-full` neu (von außen Geschriebenes
/// sieht er erst beim nächsten Neuzählen).
#[test]
fn usage_counter_follows_writes() {
    let root = wurzel("zaehler");
    std::fs::create_dir_all(root.join("a.b/data")).unwrap();
    std::fs::write(root.join("a.b/data/alt.bin"), vec![0u8; 100 << 10]).unwrap();
    let d = Datenordner::in_root(&root, "a.b", 1);
    assert_eq!(d.usage(), 100 << 10);
    d.write(Area::Data, "alt.bin", &vec![1u8; 50 << 10])
        .unwrap();
    assert_eq!(d.usage(), 50 << 10);
    d.append(Area::Cache, "t.bin", &vec![2u8; 10 << 10])
        .unwrap();
    d.append(Area::Cache, "t.bin", &vec![2u8; 10 << 10])
        .unwrap();
    assert_eq!(d.usage(), 70 << 10);
    d.finish(Area::Cache, "t.bin").unwrap();
    assert_eq!(d.usage(), 70 << 10);
    d.append(Area::Data, "alt.bin", &vec![3u8; 5 << 10])
        .unwrap();
    d.finish(Area::Data, "alt.bin").unwrap();
    assert_eq!(d.usage(), 25 << 10);
    d.append(Area::Data, "weg.bin", &vec![3u8; 5 << 10])
        .unwrap();
    d.abort(Area::Data, "weg.bin");
    assert_eq!(d.usage(), 25 << 10);
    d.remove(Area::Cache, "t.bin").unwrap();
    assert_eq!(d.usage(), 5 << 10);
    // Von außen gelöscht: der Zähler hat zu viel, zählt aber vor dem Ablehnen neu.
    std::fs::write(root.join("a.b/data/fremd.bin"), vec![0u8; 900 << 10]).unwrap();
    let d2 = Datenordner::in_root(&root, "a.b", 1);
    assert_eq!(d2.usage(), 905 << 10);
    assert_eq!(
        d2.write(Area::Data, "neu.bin", &vec![1u8; 200 << 10]),
        Err(DATA_FULL.to_string())
    );
    std::fs::remove_file(root.join("a.b/data/fremd.bin")).unwrap();
    d2.write(Area::Data, "neu.bin", &vec![1u8; 200 << 10])
        .unwrap();
    assert_eq!(d2.usage(), 205 << 10);
}

/// Zwischendateien sind auch mit anderer Schreibweise der Endung für das Plug-in unsichtbar und
/// nicht beschreibbar.
#[test]
fn part_names_ignore_case() {
    let root = wurzel("teil-gross");
    let d = Datenordner::in_root(&root, "a.b", 1);
    std::fs::write(root.join("a.b/data/x.PLANORA-PART"), "rest").unwrap();
    std::fs::write(root.join("a.b/data/y.Planora-Part"), "rest").unwrap();
    d.write(Area::Data, "z.txt", b"z").unwrap();
    assert_eq!(d.list(Area::Data, "").unwrap(), ["z.txt"]);
    for name in ["x.PLANORA-PART", "neu.Planora-part"] {
        assert!(d.write(Area::Data, name, b"x").is_err(), "{name}");
        assert!(d.read(Area::Data, name).is_err(), "{name}");
    }
    d.sweep_parts();
    assert_eq!(dateien(&root.join("a.b")), ["data/z.txt"]);
}

/// Entfernen, während das Plug-in noch lädt: Der Start-Faden legt den Datenordner nicht hinterher
/// wieder an (das Löschen wartet im Hintergrund auf ihn).
#[test]
fn remove_while_loading_leaves_no_data_folder() {
    let p = orte("entfernen-beim-laden");
    let mut h = PluginHost::new(p.clone());
    h.start_all(&BTreeMap::new());
    assert_eq!(state(&h), EntryState::Loading);
    h.uninstall(FAELLE).unwrap();
    bis_ruhig(&mut h);
    // Auch ein verspäteter Start-Faden hätte jetzt längst geschrieben.
    std::thread::sleep(Duration::from_millis(300));
    bis_ruhig(&mut h);
    assert!(!daten(&p).exists(), "{:?}", dateien(&daten(&p)));
}

/// Beweis vor dem Einfrieren (Task 18): `data.finish` nach zwei `append`, `data.read-at`,
/// `data.abort` (die Zwischendatei ist weg, die Datei gibt es nicht) und `data.remove`; danach
/// liegt nichts mehr im Ordner, und der Zähler steht wieder auf 0.
#[test]
fn data_chunks_abort_and_remove() {
    let p = orte("vertrag-daten");
    let mut h = gestartet(&p);
    let m = eine(vertrag(&mut h, VERTRAG_DATEN));
    let (vorn, rest) = m.split_once(" | abort ").unwrap();
    assert_eq!(vorn, "vertrag-daten cde", "{m}");
    let (abort, liste) = rest.split_once(" | liste ").unwrap();
    // Nach `abort` gibt es die Datei nicht (kein Teil wurde fertig).
    assert_eq!(
        abort,
        planora_i18n::tr!("plugin-folder-not-found", path = "vertrag/weg.bin"),
        "{m}"
    );
    assert_eq!(liste, "[]", "{m}");
    let ordner = daten(&p).join("data/vertrag");
    assert!(ordner.is_dir());
    assert_eq!(
        std::fs::read_dir(&ordner).unwrap().count(),
        0,
        "keine Datei, kein Teil"
    );
    assert_eq!(h.data_folder(FAELLE).unwrap().usage(), 0);
}

/// Beweis vor dem Einfrieren (Task 18): Das Programm ruft `on-shutdown` beim Beenden der Instanz
/// (hier ein Neustart); test-faelle schreibt dann nach `vertrag` Fall 11 eine Datei.
#[test]
fn shutdown_is_called_on_stop() {
    let p = orte("vertrag-beenden");
    let mut h = gestartet(&p);
    let datei = daten(&p).join("data/vertrag/beendet.txt");
    assert!(vertrag(&mut h, VERTRAG_BEENDEN).is_empty());
    assert!(!datei.exists());
    h.restart(FAELLE);
    warten(&mut h);
    assert_eq!(std::fs::read(&datei).unwrap(), b"beendet");
    // Ohne Fall 11 schreibt die neue Instanz beim Ende nichts.
    std::fs::remove_file(&datei).unwrap();
    h.set_enabled(FAELLE, false);
    bis_ruhig(&mut h);
    assert_eq!(state(&h), EntryState::Off);
    assert!(!datei.exists());
}

// Plug-in-Restpunkte Task 3: Datenordner und Anhänge.

/// E5-013: Nach dem Umbenennen (`finish`, `write`) wird unter Unix auch der Ordner fest
/// geschrieben, sonst kann der neue Name nach einem Stromausfall fehlen. Gezählt über den
/// Zähler-Haken je Faden.
#[cfg(unix)]
#[test]
fn dir_synced_after_rename() {
    use planora_plugin_host::stuecke;
    let root = wurzel("ordner-sync");
    let d = Datenordner::in_root(&root, "a.b", 1);
    let vor = stuecke::dir_syncs();
    d.append(Area::Data, "x.bin", b"1").unwrap();
    assert_eq!(stuecke::dir_syncs(), vor);
    d.finish(Area::Data, "x.bin").unwrap();
    assert_eq!(stuecke::dir_syncs(), vor + 1);
    d.write(Area::Data, "y.bin", b"2").unwrap();
    assert_eq!(stuecke::dir_syncs(), vor + 2);
}

/// E5-014: Zwei Namen, die sich nur in der Schreibweise unterscheiden, sind unter Windows und
/// macOS dieselbe Datei und damit ein Anhang; unter Linux zwei.
#[test]
fn case_variants_share_one_append() {
    let root = wurzel("schreibweise");
    let d = Datenordner::in_root(&root, "a.b", 1);
    d.append(Area::Data, "Gross.bin", b"ab").unwrap();
    let zweites = d.append(Area::Data, "gross.bin", b"cd");
    if cfg!(any(windows, target_os = "macos")) {
        zweites.unwrap();
        assert_eq!(d.bytes_pending(), 4);
        d.finish(Area::Data, "GROSS.bin").unwrap();
        assert_eq!(d.bytes_pending(), 0);
        assert_eq!(dateien(&root.join("a.b")), ["data/Gross.bin"]);
        assert_eq!(d.read(Area::Data, "gross.bin").unwrap(), b"abcd");
        // Abbrechen trifft den Anhang auch in anderer Schreibweise.
        d.append(Area::Data, "x.bin", b"1").unwrap();
        d.abort(Area::Data, "X.BIN");
        assert_eq!(d.bytes_pending(), 0);
        assert_eq!(dateien(&root.join("a.b")), ["data/Gross.bin"]);
    } else {
        zweites.unwrap();
        assert_eq!(d.bytes_pending(), 4);
        d.finish(Area::Data, "Gross.bin").unwrap();
        d.finish(Area::Data, "gross.bin").unwrap();
        assert_eq!(
            dateien(&root.join("a.b")),
            ["data/Gross.bin", "data/gross.bin"]
        );
    }
}

/// E5-016: Liegt an Stelle der Zwischendatei `<rel>.planora-part` ein Verweis, lehnt `append` ab:
/// Der Verweis wird weder verfolgt noch entfernt, draußen landet nichts.
#[test]
fn part_link_is_refused() {
    let root = wurzel("teil-verweis");
    let draussen = root.join("draussen");
    std::fs::create_dir_all(&draussen).unwrap();
    std::fs::write(draussen.join("fremd.txt"), "fremd").unwrap();
    let d = Datenordner::in_root(&root.join("pd"), "a.b", 1);
    let bereich = root.join("pd/a.b/data");
    junction(&bereich, "x.bin.planora-part", &draussen);
    assert!(d.append(Area::Data, "x.bin", b"neu").is_err());
    let m = std::fs::symlink_metadata(bereich.join("x.bin.planora-part")).unwrap();
    assert!(m.file_type().is_symlink());
    assert_eq!(dateien(&draussen), ["fremd.txt"]);
    assert_eq!(d.bytes_pending(), 0);
    assert!(!bereich.join("x.bin").exists());
    // `finish` hat nichts offen und ändert nichts.
    assert!(d.finish(Area::Data, "x.bin").is_err());
    assert_eq!(dateien(&draussen), ["fremd.txt"]);
}

/// E5-019: Bleibt nach dem Entfernen eine mitgelieferte Kopie derselben Kennung, behält sie den
/// gemeinsamen Datenordner (Daten je Kennung wie bei Fusion-Add-ins).
#[test]
fn remove_keeps_data_of_bundled_copy() {
    let p = orte("entfernen-mitgeliefert");
    // Dieselbe Kennung auch mitgeliefert.
    let mit = Places {
        bundled: Vec::new(),
        user: p.bundled[0].clone(),
        cache: p.cache.clone(),
    };
    places::install(&mit, &paket(), None).unwrap();
    let mut h = gestartet(&p);
    assert_eq!(
        eine(befehl(&mut h, "daten-schreiben")),
        "daten-schreiben ok"
    );
    let vorher = dateien(&daten(&p));
    assert!(!vorher.is_empty());
    h.uninstall(FAELLE).unwrap();
    bis_ruhig(&mut h);
    assert!(!p.user.join(FAELLE).exists());
    assert_eq!(dateien(&daten(&p)), vorher);
    // Die mitgelieferte Kopie bleibt und liest dieselben Daten.
    h.rescan(&BTreeMap::new());
    assert!(h.entries().iter().any(|e| e.id == FAELLE));
}

/// E5-020: Ein `write` oder `append`, das an `data-full` scheitert, hinterlässt keine leeren
/// Ordner; vorhandene Ordner bleiben.
#[test]
fn data_full_leaves_no_empty_dirs() {
    let root = wurzel("voll-ordner");
    let d = Datenordner::in_root(&root, "a.b", 1);
    d.write(Area::Data, "a.bin", &vec![1u8; 1000 << 10])
        .unwrap();
    std::fs::create_dir_all(root.join("a.b/data/leer")).unwrap();
    let gross = vec![2u8; 100 << 10];
    assert_eq!(
        d.write(Area::Data, "neu/tief/b.bin", &gross),
        Err(DATA_FULL.to_string())
    );
    assert_eq!(
        d.append(Area::Data, "neu2/c.bin", &gross),
        Err(DATA_FULL.to_string())
    );
    assert_eq!(
        d.write(Area::Cache, "leer/innen/d.bin", &gross),
        Err(DATA_FULL.to_string())
    );
    assert_eq!(
        d.write(Area::Data, "leer/innen/d.bin", &gross),
        Err(DATA_FULL.to_string())
    );
    assert!(!root.join("a.b/data/neu").exists());
    assert!(!root.join("a.b/data/neu2").exists());
    assert!(!root.join("a.b/cache/leer").exists());
    assert!(!root.join("a.b/data/leer/innen").exists());
    assert!(root.join("a.b/data/leer").is_dir());
    assert_eq!(d.list(Area::Data, "").unwrap(), ["a.bin", "leer/"]);
    // Was passt, legt seine Ordner weiter an.
    d.write(Area::Data, "neu/klein.bin", b"1").unwrap();
    assert_eq!(d.read(Area::Data, "neu/klein.bin").unwrap(), b"1");
}

/// E5-050: Das Wettrennen Entfernen gegen Start-Faden, festgelegt über den Start-Haken: Der
/// Start-Faden hält an, nachdem er den Datenordner angelegt hat; jetzt wird entfernt. Das Löschen
/// wartet auf ihn (der Ordner steht noch), erst nach seinem Ende ist der Ordner fort.
#[test]
fn remove_races_start_thread_deterministic() {
    use std::sync::{Arc, Mutex, mpsc};
    let p = orte("entfernen-wettrennen");
    let mut h = PluginHost::new(p.clone());
    let (an_tx, an_rx) = mpsc::channel::<()>();
    let (weiter_tx, weiter_rx) = mpsc::channel::<()>();
    let weiter_rx = Mutex::new(weiter_rx);
    h.set_start_hook(Arc::new(move || {
        let _ = an_tx.send(());
        let _ = weiter_rx.lock().unwrap().recv();
    }));
    h.start_all(&BTreeMap::new());
    an_rx.recv_timeout(Duration::from_secs(60)).unwrap();
    assert!(daten(&p).join("data").is_dir());
    h.uninstall(FAELLE).unwrap();
    assert!(!p.user.join(FAELLE).exists());
    // Der Start-Faden steht: das Löschen wartet, der Ordner bleibt.
    h.poll();
    assert!(h.has_pending());
    assert!(daten(&p).join("data").is_dir());
    weiter_tx.send(()).unwrap();
    bis_ruhig(&mut h);
    assert!(!daten(&p).exists(), "{:?}", dateien(&daten(&p)));
}

/// E5-035, Review-Fund 2 (Etappe 5 T9, Runde 1): Scheitert das Umbenennen in `write`, wird die
/// Reservierung genau einmal frei. Wurde sie doppelt frei, nähme sie einem gleichzeitigen
/// Schreiber seine Reservierung weg, und die Grenze `data-mb` ließe zu viel zu.
#[test]
fn review_find_2_reservation_freed_once_when_rename_fails() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex, mpsc};
    let root = wurzel("fund-2");
    let d = Arc::new(Datenordner::in_root(&root, "a.b", 1));
    let (an_tx, an_rx) = mpsc::channel::<()>();
    let (weiter_tx, weiter_rx) = mpsc::channel::<()>();
    let weiter_rx = Mutex::new(weiter_rx);
    let aufrufe = AtomicUsize::new(0);
    let ziel_b = root.join("a.b/data/b.bin");
    d.set_write_hook(Arc::new(move || {
        match aufrufe.fetch_add(1, Ordering::SeqCst) {
            // Der erste Schreiber hält seine Reservierung offen.
            0 => {
                let _ = an_tx.send(());
                let _ = weiter_rx.lock().unwrap().recv();
            }
            // Dem zweiten wird das Ziel nach der Prüfung zum Ordner: das Umbenennen scheitert.
            1 => std::fs::create_dir_all(&ziel_b).unwrap(),
            _ => {}
        }
    }));
    let d1 = Arc::clone(&d);
    let a = std::thread::spawn(move || d1.write(Area::Data, "a.bin", &vec![1u8; 300 << 10]));
    an_rx.recv_timeout(Duration::from_secs(30)).unwrap();
    // Zweiter Schreiber: das Umbenennen scheitert.
    assert!(d.write(Area::Data, "b.bin", &vec![2u8; 300 << 10]).is_err());
    // Die 300 KiB des ersten stehen noch: 800 KiB passen nicht in 1 MiB.
    assert_eq!(
        d.write(Area::Data, "c.bin", &vec![3u8; 800 << 10]),
        Err(DATA_FULL.to_string())
    );
    weiter_tx.send(()).unwrap();
    a.join().unwrap().unwrap();
    assert_eq!(d.usage(), 300 << 10);
    // Jetzt ist alles frei: 700 KiB passen.
    d.write(Area::Data, "c.bin", &vec![3u8; 700 << 10]).unwrap();
    let _ = std::fs::remove_dir_all(&root);
}
