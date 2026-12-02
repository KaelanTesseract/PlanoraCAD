//! Prüfung eines SVG-Symbols (Restpunkte Task 13, K-002), gemeinsam für das Programm (vor dem
//! Rastern) und `cargo planora check`. Ein Symbol eines Plug-ins oder des Katalogs ist eine
//! einfache Grafik; die Prüfung ist darum eine strenge **Positivliste** für Elemente und
//! Attribute (Fix-Runden 1 und 2): Was nicht ausdrücklich erlaubt ist, wird abgelehnt. So kann
//! nichts von außen laden und nichts beim Rastern vervielfacht werden (kein `<use>`, keine
//! Marker, Masken, Beschnitte, Muster, Filter, Filterfunktionen, Strichelung).
//!
//! Erlaubt sind:
//! - nur die Elemente aus [`ALLOWED`] im SVG-Namensraum, höchstens [`MAX_SVG_DEPTH`] tief
//!   verschachtelt;
//! - nur die Attribute aus [`ATTRS`] (überall), [`SVG_ATTRS`] (an `<svg>`), [`GRADIENT_ATTRS`]
//!   (an Verläufen) und [`STOP_ATTRS`] (an `<stop>`), ohne Namensraum; einzige Ausnahme ist
//!   `xlink:href` an Verläufen. Namensraum-Deklarationen (`xmlns`, `xmlns:xlink`) sind keine
//!   Attribute und gehen;
//! - jede `id` höchstens einmal;
//! - `url(#…)` nur in `fill` und `stroke`, und das Ziel ist ein Verlauf (`linearGradient`,
//!   `radialGradient`) derselben Datei; in keinem anderen Attribut steht `url(`;
//! - `href` nur an Verläufen, mit dem Ziel `#…` auf einen anderen Verlauf, ohne Kreis und
//!   höchstens [`MAX_GRADIENT_CHAIN`] Schritte tief;
//! - `<svg>` nur als Wurzel (ein verschachteltes `<svg>` wäre eine eigene Ebene mit Beschnitt);
//!   kein `opacity` (jede Gruppe mit `opacity` rastert resvg in eine eigene Pixmap),
//!   `fill-opacity`, `stroke-opacity` und `stop-opacity` gehen (sie wirken nur auf die Farbe);
//! - kein Attributwert `inherit` (Fix-Runde 4): usvg ersetzt ihn schon beim Einlesen durch den
//!   Wert eines Vorfahren, sodass ein Kind mit `fill="inherit"` einen Verlauf trüge, den die
//!   Zählung für [`MAX_PAINT_REFS`] nicht sähe;
//! - höchstens [`MAX_GRADIENTS`] Verläufe mit je höchstens [`MAX_GRADIENT_STOPS`] `<stop>`,
//!   höchstens [`MAX_DRAWING_ELEMENTS`] zeichnende Elemente, zusammen höchstens
//!   [`MAX_GEOMETRY_BYTES`] in `d` und `points`, und höchstens [`MAX_PAINT_REFS`] zeichnende
//!   Elemente, deren wirksames `fill` oder `stroke` (selbst gesetzt oder geerbt) ein Verlauf ist,
//!   und höchstens [`MAX_PAINT_LAYERS`] Malschichten (Füllung und Strich je eine).
//!
//! Dazu: höchstens [`MAX_SVG_BYTES`], UTF-8 (also kein SVGZ), keine DTD, höchstens
//! [`MAX_SVG_NODES`] XML-Knoten, Wurzel `<svg>`.

use std::collections::HashMap;

/// Größte Datei eines SVG-Symbols (wie bei PNG).
pub const MAX_SVG_BYTES: u64 = 256 << 10;
/// Höchstens so viele XML-Knoten (Elemente, Texte, Kommentare).
pub const MAX_SVG_NODES: u32 = 10_000;
/// Höchstens so tief verschachtelte Elemente (die Wurzel `<svg>` hat Tiefe 1).
pub const MAX_SVG_DEPTH: usize = 32;
/// Höchstens so viele `href`-Schritte von Verlauf zu Verlauf.
pub const MAX_GRADIENT_CHAIN: usize = 4;
/// Höchstens so viele Verläufe je Symbol.
pub const MAX_GRADIENTS: usize = 16;
/// Höchstens so viele `<stop>` je Verlauf.
pub const MAX_GRADIENT_STOPS: usize = 8;
/// Höchstens so viele zeichnende Elemente mit Verlauf als wirksamem `fill` oder `stroke` (auch
/// geerbt).
pub const MAX_PAINT_REFS: usize = 32;
/// Höchstens so viele zeichnende Elemente ([`DRAWING`]).
pub const MAX_DRAWING_ELEMENTS: usize = 200;
/// Höchstens so viele Bytes in allen `d`- und `points`-Werten zusammen.
pub const MAX_GEOMETRY_BYTES: usize = 16 << 10;
/// Höchstens so viele Malschichten: je zeichnendes Element eine für die wirksame Füllung (ohne
/// Angabe schwarz) und eine für den wirksamen Strich, sofern nicht `none` (Fix-Runde 4). Jede
/// Schicht kostet beim Rastern höchstens etwa eine Bildfläche, egal wie breit der Strich über
/// `stroke-width` oder `transform` wird.
pub const MAX_PAINT_LAYERS: usize = 200;
/// Die zeichnenden Elemente (für [`MAX_DRAWING_ELEMENTS`], [`MAX_PAINT_REFS`] und
/// [`MAX_PAINT_LAYERS`]).
pub const DRAWING: [&str; 7] = [
    "path", "rect", "circle", "ellipse", "line", "polyline", "polygon",
];
/// Die erlaubten Elemente (Positivliste).
pub const ALLOWED: [&str; 15] = [
    "svg",
    "g",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "defs",
    "linearGradient",
    "radialGradient",
    "stop",
    "title",
    "desc",
];
/// Die an jedem erlaubten Element erlaubten Attribute: Darstellung, Geometrie und `id`. Kein
/// `opacity`: resvg rastert jede Gruppe damit in eine eigene Pixmap (Fix-Runde 3).
pub const ATTRS: [&str; 26] = [
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-opacity",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "transform",
    "d",
    "x",
    "y",
    "width",
    "height",
    "rx",
    "ry",
    "cx",
    "cy",
    "r",
    "x1",
    "y1",
    "x2",
    "y2",
    "points",
    "id",
];
/// Zusätzlich an `<svg>` erlaubt.
pub const SVG_ATTRS: [&str; 3] = ["viewBox", "preserveAspectRatio", "version"];
/// Zusätzlich an `linearGradient` und `radialGradient` erlaubt (`href` auch als `xlink:href`).
pub const GRADIENT_ATTRS: [&str; 7] = [
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
    "fx",
    "fy",
    "fr",
    "href",
];
/// Zusätzlich an `<stop>` erlaubt.
pub const STOP_ATTRS: [&str; 3] = ["offset", "stop-color", "stop-opacity"];

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";

/// Warum ein SVG-Symbol abgelehnt wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SvgIconError {
    /// Größer als [`MAX_SVG_BYTES`].
    TooLarge,
    /// Zu viele Knoten, Verläufe, Stopps oder Verweise, oder zu tief verschachtelt.
    TooComplex,
    /// Kein lesbares SVG (kein UTF-8, DTD, kaputtes XML, falsche Wurzel).
    NotSvg,
    /// Nicht auf der Positivliste: Element, Attribut oder Verweis; der Wert nennt es (gekürzt).
    Unsafe(String),
}

fn is_gradient(n: roxmltree::Node) -> bool {
    matches!(n.tag_name().name(), "linearGradient" | "radialGradient")
}

/// Ist das Attribut `a` am Element `n` erlaubt?
fn attr_allowed(n: roxmltree::Node, a: &roxmltree::Attribute) -> bool {
    let name = a.name();
    match a.namespace() {
        None => {}
        Some(XLINK_NS) => return name == "href" && is_gradient(n),
        Some(_) => return false,
    }
    ATTRS.contains(&name)
        || (n.tag_name().name() == "svg" && SVG_ATTRS.contains(&name))
        || (is_gradient(n) && GRADIENT_ATTRS.contains(&name))
        || (n.tag_name().name() == "stop" && STOP_ATTRS.contains(&name))
}

/// Prüft ein SVG-Symbol; `Ok` heißt: das Programm darf es rastern.
pub fn check_svg_icon(bytes: &[u8]) -> Result<(), SvgIconError> {
    if bytes.len() as u64 > MAX_SVG_BYTES {
        return Err(SvgIconError::TooLarge);
    }
    let text = std::str::from_utf8(bytes).map_err(|_| SvgIconError::NotSvg)?;
    let opt = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: MAX_SVG_NODES,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(text, opt).map_err(|e| match e {
        roxmltree::Error::NodesLimitReached => SvgIconError::TooComplex,
        _ => SvgIconError::NotSvg,
    })?;
    let root = doc.root_element();
    if root.tag_name().name() != "svg" || root.tag_name().namespace() != Some(SVG_NS) {
        return Err(SvgIconError::NotSvg);
    }
    // Elemente und Attribute gegen die Listen, bevor irgendein Verweis aufgelöst wird.
    let (mut gradients, mut drawing, mut geometry) = (0, 0, 0);
    for n in doc.descendants().filter(|n| n.is_element()) {
        let name = n.tag_name().name();
        if n.tag_name().namespace() != Some(SVG_NS) || !ALLOWED.contains(&name) {
            return Err(SvgIconError::Unsafe(clip(name)));
        }
        if name == "svg" && n != root {
            return Err(SvgIconError::Unsafe("svg (verschachtelt)".into()));
        }
        if n.ancestors().filter(|a| a.is_element()).count() > MAX_SVG_DEPTH {
            return Err(SvgIconError::TooComplex);
        }
        if let Some(a) = n.attributes().find(|a| !attr_allowed(n, a)) {
            let shown = match a.namespace() {
                Some(_) => format!("{{ns}}{}", a.name()),
                None => a.name().to_string(),
            };
            return Err(SvgIconError::Unsafe(clip(&shown)));
        }
        // `inherit` löst usvg beim Einlesen auf (svgtree/parse.rs, `resolve_inherit`); verboten
        // in jedem Attribut, damit die Zählungen unten den wirksamen Wert sehen.
        if let Some(a) = n
            .attributes()
            .find(|a| a.value().trim().eq_ignore_ascii_case("inherit"))
        {
            return Err(SvgIconError::Unsafe(clip(&format!("{}=inherit", a.name()))));
        }
        if is_gradient(n) {
            gradients += 1;
            let stops = n.children().filter(|c| c.is_element()).count();
            if gradients > MAX_GRADIENTS || stops > MAX_GRADIENT_STOPS {
                return Err(SvgIconError::TooComplex);
            }
        }
        if DRAWING.contains(&name) {
            drawing += 1;
        }
        geometry += ["d", "points"]
            .iter()
            .filter_map(|k| n.attribute(*k))
            .map(str::len)
            .sum::<usize>();
        if drawing > MAX_DRAWING_ELEMENTS || geometry > MAX_GEOMETRY_BYTES {
            return Err(SvgIconError::TooComplex);
        }
    }
    // Kennungen: jede höchstens einmal (sonst wäre das Ziel eines Verweises mehrdeutig).
    let mut ids: HashMap<&str, roxmltree::Node> = HashMap::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        if let Some(id) = n.attribute("id")
            && ids.insert(id, n).is_some()
        {
            return Err(SvgIconError::Unsafe(clip(&format!("id={id} doppelt"))));
        }
    }
    let (mut paint_refs, mut layers) = (0, 0);
    for n in doc.descendants().filter(|n| n.is_element()) {
        for a in n.attributes() {
            let (key, value) = (a.name(), a.value());
            if key == "href" {
                continue;
            }
            if value.to_ascii_lowercase().contains("url(") {
                let target = match key {
                    "fill" | "stroke" => paint_target(value),
                    _ => None,
                };
                let ok = target
                    .and_then(|id| ids.get(id))
                    .is_some_and(|t| is_gradient(*t));
                if !ok {
                    return Err(SvgIconError::Unsafe(clip(&format!("{key}={value}"))));
                }
            }
        }
        // Wirksame Farbe: selbst gesetzt oder vom nächsten Vorfahren, der sie setzt.
        let paint = |key: &str| n.ancestors().find_map(|a| a.attribute(key));
        let paints_gradient =
            |key: &str| paint(key).is_some_and(|v| v.to_ascii_lowercase().contains("url("));
        if DRAWING.contains(&n.tag_name().name()) {
            if paints_gradient("fill") || paints_gradient("stroke") {
                paint_refs += 1;
            }
            // Ohne Angabe füllt SVG schwarz und zeichnet keinen Strich. `none` genau wie svgtypes
            // (`Paint::from_str`: nach `trim`, nur klein); `NONE` ist ungültig und usvg füllt dann
            // schwarz (Fix-Runde 5). Jeder andere Wert zählt als Schicht, das ist höchstens zu
            // streng. Die übrigen Vergleiche ohne Groß-/Kleinschreibung (`inherit`, `url(`) zählen
            // oder verbieten mehr als svgtypes erkennt, sind also strenger und bleiben so.
            let painted = |v: Option<&str>| v.is_some_and(|v| v.trim() != "none");
            layers += usize::from(paint("fill").is_none() || painted(paint("fill")));
            layers += usize::from(painted(paint("stroke")));
            if paint_refs > MAX_PAINT_REFS || layers > MAX_PAINT_LAYERS {
                return Err(SvgIconError::TooComplex);
            }
        }
        if is_gradient(n) {
            gradient_chain(n, &ids)?;
        }
    }
    Ok(())
}

/// Das Ziel von `url(#id)` am Anfang eines Farbwerts (danach darf eine Ersatzfarbe stehen);
/// `None` für jede andere Form.
fn paint_target(value: &str) -> Option<&str> {
    let rest = value.trim_start().strip_prefix("url(")?;
    let end = rest.find(')')?;
    let inner = rest[..end].trim().trim_matches(['"', '\'']);
    let id = inner.strip_prefix('#')?;
    (!id.is_empty() && !rest[end + 1..].contains("url(")).then_some(id)
}

/// Folgt den `href` eines Verlaufs: jedes Ziel `#…` ist ein Verlauf, kein Kreis, höchstens
/// [`MAX_GRADIENT_CHAIN`] Schritte. Ein Verlauf trägt höchstens ein `href` (nicht `href` und
/// `xlink:href` zugleich).
fn gradient_chain(
    start: roxmltree::Node,
    ids: &HashMap<&str, roxmltree::Node>,
) -> Result<(), SvgIconError> {
    let mut seen = vec![start.id()];
    let mut cur = start;
    for _ in 0..=MAX_GRADIENT_CHAIN {
        let mut hrefs = cur.attributes().filter(|a| a.name() == "href");
        let Some(href) = hrefs.next().map(|a| a.value()) else {
            return Ok(());
        };
        if hrefs.next().is_some() {
            return Err(SvgIconError::Unsafe("href doppelt".into()));
        }
        let next = href
            .trim()
            .strip_prefix('#')
            .and_then(|id| ids.get(id))
            .filter(|t| is_gradient(**t) && !seen.contains(&t.id()));
        match next {
            Some(t) => {
                seen.push(t.id());
                cur = *t;
            }
            None => return Err(SvgIconError::Unsafe(clip(&format!("href={href}")))),
        }
    }
    Err(SvgIconError::Unsafe("href (Kette zu lang)".into()))
}

/// Höchstens 64 Zeichen eines Werts für die Meldung.
fn clip(s: &str) -> String {
    s.chars().take(64).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg(inner: &str) -> String {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="16" height="16" viewBox="0 0 16 16">{inner}</svg>"#
        )
    }

    fn unsafe_(s: &str) -> bool {
        matches!(check_svg_icon(s.as_bytes()), Err(SvgIconError::Unsafe(_)))
    }

    /// Ein normales Symbol mit Verlauf (auch über `href` auf einen zweiten Verlauf) geht durch.
    #[test]
    fn simple_icon_passes() {
        let ok = svg(
            r##"<title>Symbol</title><defs><linearGradient id="g" x1="0" x2="1" gradientUnits="objectBoundingBox"><stop offset="0" stop-color="#f00" stop-opacity="1"/><stop offset="1" stop-color="#00f"/></linearGradient><radialGradient id="h" xlink:href="#g" fx="0.5"/></defs><g fill-opacity="0.5" transform="translate(1 1)"><rect width="4" height="4" rx="1" fill="url(#g)"/><circle r="2" stroke="url('#h') red" stroke-width="0.5" stroke-opacity="0.7" stroke-linecap="round"/><path d="M0 0L4 4" fill-rule="evenodd"/></g>"##,
        );
        assert_eq!(check_svg_icon(ok.as_bytes()), Ok(()));
    }

    /// Fix-Runde 1, C1: `<use>`-Ketten, die usvg anders auflöst als eine Prüfung (doppelte `id`,
    /// `href` neben `xlink:href`), kommen gar nicht erst durch.
    #[test]
    fn use_chain_with_double_id_or_both_hrefs_refused() {
        let mut doppelt = String::from(r#"<defs><rect id="a0"/>"#);
        for i in 1..=10 {
            doppelt.push_str(&format!(r#"<g id="a{i}">"#));
            for _ in 0..10 {
                doppelt.push_str(&format!(r##"<use href="#a{}"/>"##, i - 1));
            }
            doppelt.push_str("</g>");
        }
        for i in 1..=10 {
            doppelt.push_str(&format!(r#"<rect id="a{i}"/>"#));
        }
        doppelt.push_str(r##"</defs><use href="#a10"/>"##);
        assert!(unsafe_(&svg(&doppelt)));
        let mut beide = String::from(r#"<defs><rect id="leer"/><rect id="b0"/>"#);
        for i in 1..=10 {
            beide.push_str(&format!(r#"<g id="b{i}">"#));
            for _ in 0..10 {
                beide.push_str(&format!(
                    r##"<use xlink:href="#leer" href="#b{}"/>"##,
                    i - 1
                ));
            }
            beide.push_str("</g>");
        }
        beide.push_str(r##"</defs><use href="#b10"/>"##);
        assert!(unsafe_(&svg(&beide)));
    }

    /// Fix-Runde 1, C2: Marker, Maske, Beschnitt, tiefe Verschachtelung.
    #[test]
    fn multiplying_content_refused() {
        assert!(unsafe_(&svg(
            r##"<defs><marker id="m"><path d="M0 0h1"/></marker></defs><path d="M0 0L1 1L2 2" marker-mid="url(#m)"/>"##
        )));
        assert!(unsafe_(&svg(
            r##"<defs><mask id="k"><rect width="9" height="9"/></mask></defs><rect width="9" height="9" mask="url(#k)"/>"##
        )));
        assert!(unsafe_(&svg(
            r##"<defs><clipPath id="c"><rect width="9" height="9"/></clipPath></defs><rect width="9" height="9" clip-path="url(#c)"/>"##
        )));
        // `fill` auf etwas anderes als einen Verlauf.
        assert!(unsafe_(&svg(
            r##"<defs><linearGradient id="g"/></defs><rect id="r" fill="url(#r)"/>"##
        )));
        let tief = |n: usize| svg(&format!("{}<rect/>{}", "<g>".repeat(n), "</g>".repeat(n)));
        assert_eq!(check_svg_icon(tief(30).as_bytes()), Ok(()));
        assert_eq!(
            check_svg_icon(tief(100).as_bytes()),
            Err(SvgIconError::TooComplex)
        );
    }

    /// Verläufe: `href` nur auf Verläufe, kein Kreis, höchstens vier Schritte.
    #[test]
    fn gradient_href_cycle_and_chain_refused() {
        assert!(unsafe_(&svg(
            r##"<defs><linearGradient id="a" href="#b"/><linearGradient id="b" href="#a"/></defs><rect fill="url(#a)"/>"##
        )));
        assert!(unsafe_(&svg(
            r##"<defs><linearGradient id="a" href="#a"/></defs>"##
        )));
        assert!(unsafe_(&svg(
            r##"<defs><linearGradient id="a" href="#r"/></defs><rect id="r"/>"##
        )));
        let kette = |n: usize| {
            let mut s = String::from("<defs>");
            for i in 0..n {
                s.push_str(&format!(
                    r##"<linearGradient id="g{i}" href="#g{}"/>"##,
                    i + 1
                ));
            }
            s.push_str(&format!(r#"<linearGradient id="g{n}"/></defs>"#));
            svg(&s)
        };
        assert_eq!(check_svg_icon(kette(4).as_bytes()), Ok(()));
        assert!(unsafe_(&kette(5)));
    }

    /// Fix-Runde 2, N1: Filterfunktionen ohne `url(` (`filter="blur(50)…"`).
    #[test]
    fn filter_functions_refused() {
        let blur = "blur(50)".repeat(1000);
        assert!(unsafe_(&svg(&format!(
            r#"<rect width="9" height="9" filter="{blur}"/>"#
        ))));
        assert!(unsafe_(&svg(
            r#"<g filter="drop-shadow(1 1 2)"><rect/></g>"#
        )));
    }

    /// Fix-Runde 2, N2a: Strichelung mit winzigen Werten.
    #[test]
    fn dash_array_refused() {
        assert!(unsafe_(&svg(
            r#"<path d="M0 0L16 16" stroke="red" stroke-dasharray="0.0001 0.0001"/>"#
        )));
        assert!(unsafe_(&svg(
            r#"<path d="M0 0L16 16" stroke="red" stroke-dashoffset="1"/>"#
        )));
    }

    /// Fix-Runde 2, N2b: zu viele Stopps, Verläufe oder Füllungen mit Verlauf.
    #[test]
    fn too_many_stops_gradients_or_paint_refs_refused() {
        let stops = |n: usize| {
            svg(&format!(
                r#"<defs><linearGradient id="g">{}</linearGradient></defs>"#,
                r##"<stop offset="0" stop-color="#000"/>"##.repeat(n)
            ))
        };
        assert_eq!(check_svg_icon(stops(8).as_bytes()), Ok(()));
        let verlaeufe = |n: usize| {
            svg(&format!(
                "<defs>{}</defs>",
                (0..n)
                    .map(|i| format!(r#"<linearGradient id="g{i}"/>"#))
                    .collect::<String>()
            ))
        };
        assert_eq!(check_svg_icon(verlaeufe(16).as_bytes()), Ok(()));
        assert_eq!(
            check_svg_icon(verlaeufe(17).as_bytes()),
            Err(SvgIconError::TooComplex)
        );
        let fuellungen = |n: usize| {
            svg(&format!(
                r#"<defs><linearGradient id="g"/></defs>{}"#,
                r##"<rect width="1" height="1" fill="url(#g)"/>"##.repeat(n)
            ))
        };
        assert_eq!(check_svg_icon(fuellungen(32).as_bytes()), Ok(()));
        assert_eq!(
            check_svg_icon(fuellungen(33).as_bytes()),
            Err(SvgIconError::TooComplex)
        );
    }

    /// Fix-Runde 2, N3: `xml:id` und `svg:id` (Kennungen, die usvg auch nimmt) sind verboten;
    /// damit lässt sich die Verlaufskette nicht über eine zweite Kennung verlängern.
    #[test]
    fn namespaced_ids_refused() {
        assert!(unsafe_(&svg(
            r##"<defs><linearGradient id="a" href="#b"/><linearGradient xml:id="b" href="#a"/></defs>"##
        )));
        assert!(unsafe_(
            r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:svg="http://www.w3.org/2000/svg"><defs><linearGradient svg:id="b"/></defs></svg>"##
        ));
    }

    /// Fix-Runde 2: ein unbekanntes Attribut, `style`, `class`, fremde Namensräume.
    #[test]
    fn unknown_attributes_refused() {
        for a in [
            r#"<rect foo="1"/>"#,
            r#"<rect style="fill:red"/>"#,
            r#"<rect class="a"/>"#,
            r#"<rect visibility="hidden"/>"#,
            r#"<stop offset="0"/>"#,
            r#"<rect offset="0"/>"#,
            r#"<rect gradientUnits="userSpaceOnUse"/>"#,
            r##"<rect xlink:href="#a"/>"##,
        ] {
            // `<stop>` außerhalb eines Verlaufs ist erlaubt (usvg übergeht ihn), aber `offset` an
            // `<rect>` nicht; die Liste gilt je Element.
            if a.starts_with("<stop") {
                assert_eq!(check_svg_icon(svg(a).as_bytes()), Ok(()), "{a}");
            } else {
                assert!(unsafe_(&svg(a)), "{a}");
            }
        }
        assert!(unsafe_(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:i="urn:x" i:label="x"/>"#
        ));
    }

    /// Fix-Runde 3: `opacity` (eigene Ebene je Element) verschachtelt und an vielen Geschwistern.
    #[test]
    fn opacity_refused() {
        let tief = format!(
            "{}<rect width=\"16\" height=\"16\"/>{}",
            r#"<g opacity="0.9">"#.repeat(31),
            "</g>".repeat(31)
        );
        assert!(unsafe_(&svg(&tief)));
        let viele = r#"<rect width="16" height="16" opacity="0.5"/>"#.repeat(5000);
        assert!(unsafe_(&svg(&viele)));
    }

    /// Fix-Runde 3: `<svg>` nur als Wurzel.
    #[test]
    fn nested_svg_refused() {
        assert!(unsafe_(&svg(
            r#"<svg width="16" height="16"><rect width="9" height="9"/></svg>"#
        )));
    }

    /// Fix-Runde 3/4: genau 200 zeichnende Elemente und genau 16 KiB in `d`/`points` gehen (die
    /// Überschreitung prüfen `too_many_drawing_elements_refused` und
    /// `geometry_over_16_kib_refused`).
    #[test]
    fn drawing_budget() {
        let rechtecke = |n: usize| svg(&r#"<rect width="16" height="16"/>"#.repeat(n));
        assert_eq!(check_svg_icon(rechtecke(200).as_bytes()), Ok(()));
        let pfad = |bytes: usize| {
            let mut d = String::from("M0 0");
            while d.len() + 6 <= bytes {
                d.push_str("L16 0 ");
            }
            while d.len() < bytes {
                d.push(' ');
            }
            svg(&format!(r#"<path d="{d}"/>"#))
        };
        assert_eq!(check_svg_icon(pfad(16 << 10).as_bytes()), Ok(()));
    }

    /// Fix-Runde 3: geerbte Verlaufsfüllungen zählen mit (`<g fill="url(#g)">` mit Kindern).
    #[test]
    fn inherited_gradient_paint_counted() {
        let geerbt = |n: usize| {
            svg(&format!(
                r##"<defs><linearGradient id="g"/></defs><g fill="url(#g)">{}</g>"##,
                r#"<rect width="16" height="16"/>"#.repeat(n)
            ))
        };
        assert_eq!(check_svg_icon(geerbt(32).as_bytes()), Ok(()));
        assert_eq!(
            check_svg_icon(geerbt(33).as_bytes()),
            Err(SvgIconError::TooComplex)
        );
        // Ein Kind mit eigener Farbe erbt den Verlauf nicht.
        let eigen = svg(&format!(
            r##"<defs><linearGradient id="g"/></defs><g fill="url(#g)">{}</g>"##,
            r##"<rect width="16" height="16" fill="#000"/>"##.repeat(100)
        ));
        assert_eq!(check_svg_icon(eigen.as_bytes()), Ok(()));
    }

    /// Fix-Runde 4: `inherit` ersetzt usvg schon beim Einlesen durch den Wert des Vorfahren; ein
    /// Kind mit `fill="inherit"` unter `<g fill="url(#g)">` würde sonst nicht als Verlaufsfüllung
    /// gezählt. Darum ist `inherit` in jedem Attribut verboten.
    #[test]
    fn inherit_refused() {
        let kinder = svg(&format!(
            r##"<defs><linearGradient id="g"/></defs><g fill="url(#g)">{}</g>"##,
            r#"<rect width="16" height="16" fill="inherit"/>"#.repeat(33)
        ));
        assert!(unsafe_(&kinder));
        for a in [
            r#"stroke="inherit""#,
            r#"stroke-width=" INHERIT ""#,
            r#"fill-opacity="inherit""#,
        ] {
            assert!(
                unsafe_(&svg(&format!(r#"<rect width="16" height="16" {a}/>"#))),
                "{a}"
            );
        }
    }

    /// Fix-Runde 4: mehr als 200 zeichnende Elemente.
    #[test]
    fn too_many_drawing_elements_refused() {
        let viele = svg(&r#"<rect width="16" height="16"/>"#.repeat(201));
        assert_eq!(
            check_svg_icon(viele.as_bytes()),
            Err(SvgIconError::TooComplex)
        );
    }

    /// Fix-Runde 4: mehr als 8 Stopps in einem Verlauf.
    #[test]
    fn nine_stops_refused() {
        let neun = svg(&format!(
            r#"<defs><linearGradient id="g">{}</linearGradient></defs>"#,
            r##"<stop offset="0" stop-color="#000"/>"##.repeat(9)
        ));
        assert_eq!(
            check_svg_icon(neun.as_bytes()),
            Err(SvgIconError::TooComplex)
        );
    }

    /// Fix-Runde 4: mehr als 16 KiB in `d` und `points` zusammen (auf zwei Elemente verteilt).
    #[test]
    fn geometry_over_16_kib_refused() {
        let haelfte = "L16 0 ".repeat((8 << 10) / 6 + 1);
        let zu_viel = svg(&format!(
            r#"<path d="M0 0{haelfte}"/><polyline points="0 0 {}"/>"#,
            "16 0 ".repeat((8 << 10) / 5 + 1)
        ));
        assert_eq!(
            check_svg_icon(zu_viel.as_bytes()),
            Err(SvgIconError::TooComplex)
        );
    }

    /// Fix-Runde 4: Füllung und Strich sind je eine Malschicht (auch geerbt, Füllung ohne Angabe
    /// schwarz); höchstens 200 zusammen. Ein Strich über `transform` beliebig breit kostet
    /// höchstens eine Bildfläche je Schicht.
    #[test]
    fn paint_layers_counted() {
        let gestrichen = |n: usize| {
            svg(&format!(
                r#"<g stroke="red" stroke-width="16">{}</g>"#,
                r#"<rect width="16" height="16"/>"#.repeat(n)
            ))
        };
        assert_eq!(check_svg_icon(gestrichen(100).as_bytes()), Ok(()));
        assert_eq!(
            check_svg_icon(gestrichen(101).as_bytes()),
            Err(SvgIconError::TooComplex)
        );
        // Nur Strich, keine Füllung: eine Schicht je Element.
        let nur_strich =
            svg(&r#"<rect width="16" height="16" fill="none" stroke="red"/>"#.repeat(200));
        assert_eq!(check_svg_icon(nur_strich.as_bytes()), Ok(()));
    }

    /// Fix-Runde 5: svgtypes erkennt nur kleingeschriebenes `none` (nach `trim`); `NONE` ist ein
    /// ungültiger Wert, und usvg füllt dann schwarz. Das zählt also als Schicht.
    #[test]
    fn uppercase_none_is_a_layer() {
        let gross = |n: usize| {
            svg(&format!(
                r#"<g stroke="red" stroke-width="16">{}</g>"#,
                r#"<rect width="16" height="16" fill="NONE"/>"#.repeat(n)
            ))
        };
        assert_eq!(check_svg_icon(gross(100).as_bytes()), Ok(()));
        assert_eq!(
            check_svg_icon(gross(101).as_bytes()),
            Err(SvgIconError::TooComplex)
        );
        // `none` mit Leerzeichen erkennt svgtypes (nach `trim`): keine Füllschicht.
        let klein =
            svg(&r#"<rect width="16" height="16" fill=" none " stroke="red"/>"#.repeat(200));
        assert_eq!(check_svg_icon(klein.as_bytes()), Ok(()));
    }

    /// Fix-Runde 4: ein typisches Symbol liegt deutlich unter allen Grenzen: 30 Formen,
    /// 3 Verläufe mit je 4 Stopps, `fill-opacity`, rund 8 KB Pfaddaten.
    #[test]
    fn typical_icon_passes() {
        let mut s = String::from("<defs>");
        for i in 0..3 {
            s.push_str(&format!(r#"<linearGradient id="g{i}" x1="0" x2="1">"#));
            for k in 0..4 {
                s.push_str(&format!(
                    r##"<stop offset="{}" stop-color="#{k}{k}{k}" stop-opacity="0.9"/>"##,
                    k as f32 / 3.0
                ));
            }
            s.push_str("</linearGradient>");
        }
        s.push_str(r#"</defs><g fill="url(#g0)" fill-opacity="0.8">"#);
        let mut pfade = 0;
        for i in 0..10 {
            let mut d = format!("M{i} 1");
            while d.len() < 800 {
                d.push_str("l0.25 0.125 c0.5 0.5 1 0 1.5 0.25 ");
            }
            pfade += d.len();
            s.push_str(&format!(r#"<path d="{d}" fill-rule="evenodd"/>"#));
        }
        s.push_str("</g>");
        for i in 0..10 {
            s.push_str(&format!(
                r##"<rect x="{i}" y="2" width="3" height="3" rx="0.5" fill="#{i}{i}0" fill-opacity="0.5"/>"##
            ));
            s.push_str(&format!(
                r#"<circle cx="{i}" cy="8" r="2" fill="url(#g1)" stroke="url(#g2)" stroke-width="0.5"/>"#
            ));
        }
        assert!((8000..9000).contains(&pfade), "{pfade}");
        assert_eq!(check_svg_icon(svg(&s).as_bytes()), Ok(()));
    }

    /// Kein Element außerhalb der Liste, nichts von außen.
    #[test]
    fn refusals() {
        for e in [
            r#"<image href="a.png"/>"#,
            r#"<filter id="f"/>"#,
            r#"<pattern id="p"/>"#,
            r#"<use href="other.svg#a"/>"#,
            r#"<symbol id="s"/>"#,
            "<text>x</text>",
            "<style>rect{fill:red}</style>",
            "<script>x</script>",
            "<foreignObject/>",
            r#"<a href="https://x"><rect/></a>"#,
        ] {
            assert!(unsafe_(&svg(e)), "{e}");
        }
        assert!(unsafe_(&svg(r#"<rect fill="url(http://x/y)"/>"#)));
        assert!(unsafe_(&svg(r#"<rect fill="url( 'file:///a' )"/>"#)));
        assert!(unsafe_(&svg(r#"<rect id="x"/><rect id="x"/>"#)));
        assert!(unsafe_(
            r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:i="urn:x"><i:meta/></svg>"#
        ));
        assert_eq!(
            check_svg_icon(b"<html xmlns=\"http://www.w3.org/1999/xhtml\"/>"),
            Err(SvgIconError::NotSvg)
        );
        assert_eq!(
            check_svg_icon(
                br#"<!DOCTYPE svg [<!ENTITY a "b">]><svg xmlns="http://www.w3.org/2000/svg"/>"#
            ),
            Err(SvgIconError::NotSvg)
        );
        assert_eq!(
            check_svg_icon(&[0x1f, 0x8b, 8, 0]),
            Err(SvgIconError::NotSvg)
        );
        let big = svg(&format!("<!-- {} -->", "x".repeat(MAX_SVG_BYTES as usize)));
        assert_eq!(check_svg_icon(big.as_bytes()), Err(SvgIconError::TooLarge));
    }
}
