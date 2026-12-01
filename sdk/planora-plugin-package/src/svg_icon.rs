//! Prüfung eines SVG-Symbols (Restpunkte Task 13, K-002), gemeinsam für das Programm (vor dem
//! Rastern) und `cargo planora check`: Ein Symbol eines Plug-ins oder des Katalogs ist ein
//! einfaches SVG ohne alles, was etwas von außen laden oder die Rechnung beim Rastern sprengen
//! könnte.
//!
//! Erlaubt sind Formen, Pfade, Gruppen, Verläufe, Masken und Beschnitt sowie `<use>` auf ein
//! Element derselben Datei. Abgelehnt werden:
//! - Dateien über [`MAX_SVG_BYTES`], kein UTF-8 (auch SVGZ), DTD und kaputtes XML;
//! - eine Wurzel, die kein `<svg>` im SVG-Namensraum ist;
//! - die Elemente `image`, `filter`, `pattern`, `foreignObject` und `script` ([`FORBIDDEN`]);
//! - jeder Verweis nach außen: `href` (auch `xlink:href`), der nicht mit `#` beginnt, `url(…)`
//!   in einem Attribut oder Stil, das nicht auf `#…` zeigt, und `@import` in `<style>`;
//! - mehr als [`MAX_SVG_NODES`] XML-Knoten oder mehr als [`MAX_SVG_EXPANDED`] Elemente nach dem
//!   Auflösen aller `<use>` (eine Kette von `<use>` auf Gruppen voller `<use>` wüchse sonst
//!   exponentiell), ebenso ein `<use>`, das sich selbst enthält.

use std::collections::HashMap;

/// Größte Datei eines SVG-Symbols (wie bei PNG).
pub const MAX_SVG_BYTES: u64 = 256 << 10;
/// Höchstens so viele XML-Knoten (Elemente, Texte, Kommentare).
pub const MAX_SVG_NODES: u32 = 10_000;
/// Höchstens so viele Elemente nach dem Auflösen aller `<use>`.
pub const MAX_SVG_EXPANDED: u64 = 20_000;
/// Elemente, die ein Symbol nicht enthalten darf (Bilder und Fremdinhalt laden etwas, Filter und
/// Muster kosten beim Rastern unbegrenzt Rechenzeit).
pub const FORBIDDEN: [&str; 5] = ["image", "filter", "pattern", "foreignObject", "script"];

const SVG_NS: &str = "http://www.w3.org/2000/svg";

/// Warum ein SVG-Symbol abgelehnt wird.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SvgIconError {
    /// Größer als [`MAX_SVG_BYTES`].
    TooLarge,
    /// Zu viele Knoten oder Elemente nach dem Auflösen von `<use>`, oder ein `<use>` im Kreis.
    TooComplex,
    /// Kein lesbares SVG (kein UTF-8, DTD, kaputtes XML, falsche Wurzel).
    NotSvg,
    /// Verbotenes Element oder Verweis nach außen; der Wert nennt es (gekürzt).
    Unsafe(String),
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
    for node in doc.descendants() {
        if node.is_text() {
            // Text in `<style>` (CSS): kein `@import`, nur interne `url(#…)`.
            let in_style = node
                .parent_element()
                .is_some_and(|p| p.tag_name().name() == "style");
            if in_style {
                let css = node.text().unwrap_or_default();
                if css.to_ascii_lowercase().contains("@import") {
                    return Err(SvgIconError::Unsafe("@import".into()));
                }
                check_urls(css)?;
            }
            continue;
        }
        if !node.is_element() {
            continue;
        }
        let name = node.tag_name().name();
        if FORBIDDEN.contains(&name) {
            return Err(SvgIconError::Unsafe(name.to_string()));
        }
        for a in node.attributes() {
            if a.name() == "href" && !a.value().trim_start().starts_with('#') {
                return Err(SvgIconError::Unsafe(clip(&format!("href={}", a.value()))));
            }
            check_urls(a.value())?;
        }
    }
    if expanded(&doc)? > MAX_SVG_EXPANDED {
        return Err(SvgIconError::TooComplex);
    }
    Ok(())
}

/// Jedes `url(…)` in `text` muss auf ein Element derselben Datei zeigen (`#…`).
fn check_urls(text: &str) -> Result<(), SvgIconError> {
    let lower = text.to_ascii_lowercase();
    let mut rest = lower.as_str();
    while let Some(at) = rest.find("url(") {
        let inner = rest[at + 4..].trim_start().trim_start_matches(['"', '\'']);
        if !inner.starts_with('#') {
            return Err(SvgIconError::Unsafe(clip(&format!("url({inner}"))));
        }
        rest = &rest[at + 4..];
    }
    Ok(())
}

/// Höchstens 64 Zeichen eines Werts für die Meldung.
fn clip(s: &str) -> String {
    s.chars().take(64).collect()
}

/// Zahl der Elemente nach dem Auflösen aller `<use>` (gesättigt), ohne Rekursion: Jedes Element
/// zählt sich, seine Kinder und bei `<use>` das Ziel. Ein `<use>`, das (über Umwege) sich selbst
/// enthält, ist [`SvgIconError::TooComplex`].
fn expanded(doc: &roxmltree::Document) -> Result<u64, SvgIconError> {
    let ids: HashMap<&str, roxmltree::NodeId> = doc
        .descendants()
        .filter(|n| n.is_element())
        .filter_map(|n| n.attribute("id").map(|id| (id, n.id())))
        .collect();
    // Die Elemente, von denen ein Element abhängt: seine Kinder und das Ziel eines `<use>`.
    let deps = |n: roxmltree::Node| -> Vec<roxmltree::NodeId> {
        let mut v: Vec<roxmltree::NodeId> = n
            .children()
            .filter(|c| c.is_element())
            .map(|c| c.id())
            .collect();
        if n.tag_name().name() == "use" {
            let target = n
                .attributes()
                .find(|a| a.name() == "href")
                .and_then(|a| a.value().trim().strip_prefix('#'))
                .and_then(|id| ids.get(id));
            v.extend(target.copied());
        }
        v
    };
    let mut size: HashMap<roxmltree::NodeId, u64> = HashMap::new();
    let mut open: std::collections::HashSet<roxmltree::NodeId> = Default::default();
    let root = doc.root_element().id();
    let mut stack = vec![(root, false)];
    while let Some((id, done)) = stack.pop() {
        if size.contains_key(&id) {
            continue;
        }
        let node = doc.get_node(id).ok_or(SvgIconError::NotSvg)?;
        let d = deps(node);
        if done {
            let sum = d.iter().fold(1u64, |acc, c| {
                acc.saturating_add(size.get(c).copied().unwrap_or(0))
            });
            open.remove(&id);
            size.insert(id, sum.min(MAX_SVG_EXPANDED + 1));
            continue;
        }
        if !open.insert(id) {
            // Schon in Arbeit und wieder erreicht: ein Kreis über `<use>`.
            return Err(SvgIconError::TooComplex);
        }
        stack.push((id, true));
        for c in d {
            if open.contains(&c) {
                return Err(SvgIconError::TooComplex);
            }
            if !size.contains_key(&c) {
                stack.push((c, false));
            }
        }
    }
    Ok(size.get(&root).copied().unwrap_or(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="16" height="16"><defs><rect id="r" width="4" height="4" fill="url(#g)"/><linearGradient id="g"/></defs><use xlink:href="#r"/><use href="#r" x="5"/></svg>"##;

    #[test]
    fn simple_icon_passes() {
        assert_eq!(check_svg_icon(OK.as_bytes()), Ok(()));
    }

    #[test]
    fn refusals() {
        let svg = |inner: &str| {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16">{inner}</svg>"#
            )
        };
        let unsafe_ =
            |s: String| matches!(check_svg_icon(s.as_bytes()), Err(SvgIconError::Unsafe(_)));
        assert!(unsafe_(svg(r#"<image href="a.png"/>"#)));
        assert!(unsafe_(svg(r#"<filter id="f"/>"#)));
        assert!(unsafe_(svg(r#"<pattern id="p"/>"#)));
        assert!(unsafe_(svg(r#"<use href="other.svg#a"/>"#)));
        assert!(unsafe_(svg(r#"<rect fill="url(http://x/y)"/>"#)));
        assert!(unsafe_(svg(r#"<rect style="fill:url( 'file:///a' )"/>"#)));
        assert!(unsafe_(svg("<style>@import 'a.css';</style>")));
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
        let kreis = svg(r##"<g id="a"><use href="#b"/></g><g id="b"><use href="#a"/></g>"##);
        assert_eq!(
            check_svg_icon(kreis.as_bytes()),
            Err(SvgIconError::TooComplex)
        );
        let selbst = svg(r##"<g id="a"><use href="#a"/></g>"##);
        assert_eq!(
            check_svg_icon(selbst.as_bytes()),
            Err(SvgIconError::TooComplex)
        );
    }

    /// Zehn Stufen mit je zehn `<use>`: 10^10 Elemente nach dem Auflösen; drei Stufen (1 111
    /// Elemente) gehen durch.
    #[test]
    fn use_chain_is_counted_expanded() {
        let chain = |levels: usize| {
            let mut s =
                String::from(r#"<svg xmlns="http://www.w3.org/2000/svg"><defs><rect id="a0"/>"#);
            for i in 1..=levels {
                s.push_str(&format!(r#"<g id="a{i}">"#));
                for _ in 0..10 {
                    s.push_str(&format!(r##"<use href="#a{}"/>"##, i - 1));
                }
                s.push_str("</g>");
            }
            s.push_str(&format!(r##"</defs><use href="#a{levels}"/></svg>"##));
            s
        };
        assert_eq!(check_svg_icon(chain(3).as_bytes()), Ok(()));
        assert_eq!(
            check_svg_icon(chain(10).as_bytes()),
            Err(SvgIconError::TooComplex)
        );
    }
}
