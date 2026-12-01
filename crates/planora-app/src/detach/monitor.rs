//! Monitorprüfung und Umrechnung zwischen Punkten und physischen Pixeln.

use super::*;

thread_local! {
    /// Wie oft [`on_screen`] in diesem Thread gefragt wurde (für Tests: die Prüfung läuft nicht je
    /// Bild).
    static SCREEN_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };

    /// Nachgebildete Monitore (physische Pixel) für Tests, je Thread; `None`: echte Prüfung.
    pub(super) static TEST_MONITORS: std::cell::RefCell<Option<Vec<egui::Rect>>> =
        const { std::cell::RefCell::new(None) };
}

/// Setzt für diesen Thread nachgebildete Monitore (für Tests): [`on_screen`] fragt dann nicht
/// das System, sondern prüft, ob der Kopfstreifen einen davon schneidet. So hängen die Tests
/// nicht vom echten Bildschirm des Rechners ab. `None` stellt die echte Prüfung wieder her.
#[doc(hidden)]
pub fn set_test_monitors(monitors: Option<Vec<egui::Rect>>) {
    TEST_MONITORS.with(|m| *m.borrow_mut() = monitors);
}

/// Prüft, ob der Kopfstreifen des Fensters (physische Pixel) auf einem Monitor liegt.
/// `None`, wenn die Plattform das nicht beantworten kann.
pub fn on_screen(rect_px: egui::Rect) -> Option<bool> {
    SCREEN_CHECKS.with(|c| c.set(c.get() + 1));
    let head = egui::Rect::from_min_size(rect_px.min, egui::vec2(64.0, 24.0));
    // Wie `MonitorFromRect` mit `MONITOR_DEFAULTTONULL`: Ein Schnitt reicht.
    if let Some(hit) = TEST_MONITORS.with(|m| {
        m.borrow()
            .as_ref()
            .map(|ms| ms.iter().any(|s| s.intersects(head)))
    }) {
        return Some(hit);
    }
    system_on_screen(head)
}

/// Wie oft [`on_screen`] in diesem Thread bisher gefragt wurde (für Tests).
#[doc(hidden)]
pub fn screen_checks() -> usize {
    SCREEN_CHECKS.with(std::cell::Cell::get)
}

/// Ein Wert für die Liste der Monitore (Lage und Größe jedes Monitors): Er ändert sich, wenn ein
/// Monitor kommt, geht oder verschoben wird. Wer abgedockte Fenster nur dann gegen die Monitore
/// prüft, wenn sich der Wert ändert, fragt das System nicht in jedem Bild je Fenster. Mit
/// nachgebildeten Monitoren ([`set_test_monitors`]) gilt deren Liste; wo die Plattform die Liste
/// nicht kennt, ist der Wert immer 0.
pub fn monitor_signature() -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let test = TEST_MONITORS.with(|m| {
        m.borrow().as_ref().map(|ms| {
            ms.iter()
                .map(|r| [r.min.x, r.min.y, r.max.x, r.max.y].map(f32::to_bits))
                .collect::<Vec<_>>()
        })
    });
    match test {
        Some(list) => list.hash(&mut h),
        None => system_monitors().hash(&mut h),
    }
    h.finish()
}

/// Die Monitore des Systems als (links, oben, rechts, unten) in physischen Pixeln.
#[cfg(windows)]
fn system_monitors() -> Vec<[i32; 4]> {
    use windows_sys::Win32::Foundation::{LPARAM, RECT};
    use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    unsafe extern "system" fn collect(
        _monitor: HMONITOR,
        _dc: HDC,
        rect: *mut RECT,
        data: LPARAM,
    ) -> i32 {
        // SAFETY: `data` ist der Zeiger auf den Vektor aus `system_monitors`, der den Aufruf
        // überlebt; `rect` zeigt auf ein gültiges RECT.
        let (list, r) = unsafe { (&mut *(data as *mut Vec<[i32; 4]>), &*rect) };
        list.push([r.left, r.top, r.right, r.bottom]);
        1
    }
    let mut list: Vec<[i32; 4]> = Vec::new();
    // SAFETY: Der Zeiger auf `list` gilt für die Dauer des Aufrufs; `collect` liest ihn nur dort.
    unsafe {
        EnumDisplayMonitors(
            std::ptr::null_mut(),
            std::ptr::null(),
            Some(collect),
            std::ptr::addr_of_mut!(list) as LPARAM,
        );
    }
    list
}

#[cfg(not(windows))]
fn system_monitors() -> Vec<[i32; 4]> {
    Vec::new()
}

#[cfg(windows)]
pub(super) fn system_on_screen(head: egui::Rect) -> Option<bool> {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
    let r = RECT {
        left: head.min.x.round() as i32,
        top: head.min.y.round() as i32,
        right: head.max.x.round() as i32,
        bottom: head.max.y.round() as i32,
    };
    // SAFETY: `r` ist ein gültiger Zeiger auf ein lokales RECT.
    let monitor = unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONULL) };
    Some(!monitor.is_null())
}

#[cfg(not(windows))]
pub(super) fn system_on_screen(_head: egui::Rect) -> Option<bool> {
    None
}

/// Rechteck in Punkten nach physischen Pixeln.
pub fn to_physical(rect_points: egui::Rect, pixels_per_point: f32) -> DetachedWindow {
    DetachedWindow {
        x: rect_points.min.x * pixels_per_point,
        y: rect_points.min.y * pixels_per_point,
        width: rect_points.width() * pixels_per_point,
        height: rect_points.height() * pixels_per_point,
    }
}

/// Physische Pixel nach Punkten.
pub fn to_points(w: DetachedWindow, pixels_per_point: f32) -> egui::Rect {
    egui::Rect::from_min_size(
        egui::pos2(w.x / pixels_per_point, w.y / pixels_per_point),
        egui::vec2(w.width / pixels_per_point, w.height / pixels_per_point),
    )
}
