//! Speicherspitze beim Lesen von Elementen: Ein Kopf, der so viele Elemente verspricht, wie die
//! Bytes gerade zulassen (Länge / 48), darf vor dem ersten Fehler nicht Platz für alle
//! reservieren (ein Element im Speicher ist größer als seine kleinste Kodierung).
//!
//! Eigene Testdatei, weil der zählende Allokator für den ganzen Prozess gilt; nur ein Test.

use planora_plugin_api::draw::{
    self, Color, Element, Geometry, MIN_ELEMENT_BYTES, Style, Units, Writer,
};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct Zaehler;

static JETZT: AtomicUsize = AtomicUsize::new(0);
static SPITZE: AtomicUsize = AtomicUsize::new(0);

impl Zaehler {
    fn mehr(n: usize) {
        let jetzt = JETZT.fetch_add(n, Ordering::SeqCst) + n;
        SPITZE.fetch_max(jetzt, Ordering::SeqCst);
    }

    fn weniger(n: usize) {
        JETZT.fetch_sub(n, Ordering::SeqCst);
    }
}

// SAFETY: reicht alles an `System` weiter und zählt nur mit.
unsafe impl GlobalAlloc for Zaehler {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            Self::mehr(layout.size());
        }
        p
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            Self::mehr(layout.size());
        }
        p
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        Self::weniger(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size >= layout.size() {
                Self::mehr(new_size - layout.size());
            } else {
                Self::weniger(layout.size() - new_size);
            }
        }
        p
    }
}

#[global_allocator]
static ALLOC: Zaehler = Zaehler;

#[test]
fn header_count_does_not_reserve_for_all_elements() {
    // Ein gültiger Kreis (48 Bytes, die kleinste Kodierung), danach Nullbytes bis knapp 16 MiB;
    // der Kopf verspricht so viele Elemente, wie hineinpassen. Das zweite scheitert sofort.
    let kreis = Element {
        id: 1,
        style: Style {
            color: Color::Layer,
            width: 1.0,
            width_units: Units::World,
            dashed: false,
            fill: None,
        },
        geometry: Geometry::Circle {
            center: [0.0, 0.0],
            radius: 1.0,
        },
    };
    let mut bytes = Writer::from(&[kreis]).finish();
    assert_eq!(bytes.len(), 8 + MIN_ELEMENT_BYTES);
    bytes.resize(draw::MAX_CALL_BYTES - 8, 0);
    let count = ((bytes.len() - 8) / MIN_ELEMENT_BYTES) as u32;
    bytes[4..8].copy_from_slice(&count.to_le_bytes());
    SPITZE.store(JETZT.load(Ordering::SeqCst), Ordering::SeqCst);
    let vorher = JETZT.load(Ordering::SeqCst);
    let r = draw::read_elements(&bytes, usize::MAX);
    let spitze = SPITZE.load(Ordering::SeqCst) - vorher;
    assert_eq!(r, Err(draw::DrawError::UnknownKind(0)));
    // Höchstens die feste Reserve (4096 Elemente), nicht count × Größe eines Elements
    // (≈ 349 000 × size_of::<Element>()).
    let reserve = 4096 * std::mem::size_of::<Element>();
    assert!(
        spitze <= reserve + (64 << 10),
        "Spitze {spitze} Bytes, Reserve {reserve}, versprochen {count} Elemente"
    );
    assert!((count as usize) * std::mem::size_of::<Element>() > 4 * reserve);
}
