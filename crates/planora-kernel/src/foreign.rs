//! Was geschieht, wenn eine Kennung nicht zum Körper gehört ([`crate::Arena`]).
//!
//! `arena[id]` kann kein Element liefern und bricht den Rechenschritt ab. Wer einen Rechenschritt
//! startet, fängt das mit [`catch_foreign`] ab und meldet einen gewöhnlichen Fehler; der Körper
//! davor bleibt, wie er war. Ohne Fänger ist es eine gewöhnliche Panik. Wo Kennungen aus einer
//! Auswahl kommen, wird vorher mit [`crate::Arena::get`] gefragt.

use std::any::Any;
use std::cell::Cell;
use std::panic::{AssertUnwindSafe, Location, catch_unwind, resume_unwind};

/// Anfang der Meldung; an ihm erkennt [`catch_foreign`] den Abbruch.
const PREFIX: &str = "id does not belong to this body: ";

thread_local! {
    /// So viele [`catch_foreign`] umgeben diesen Faden gerade.
    static CAUGHT: Cell<u32> = const { Cell::new(0) };
}

/// Der Rechenschritt benutzte eine Kennung, die nicht zu seinem Körper gehört.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ForeignId(pub String);

struct Depth(u32);

impl Depth {
    fn enter(depth: u32) -> Self {
        Self(CAUGHT.replace(depth))
    }
}

impl Drop for Depth {
    fn drop(&mut self) {
        CAUGHT.set(self.0);
    }
}

/// Führt `f` aus; bricht es an einer fremden Kennung ab, kommt [`ForeignId`]. Jede andere Panik
/// läuft unverändert weiter.
pub fn catch_foreign<R>(f: impl FnOnce() -> R) -> Result<R, ForeignId> {
    let run = {
        let _depth = Depth::enter(CAUGHT.get() + 1);
        catch_unwind(AssertUnwindSafe(f))
    };
    run.map_err(|payload| match message(payload.as_ref()) {
        Some(text) => ForeignId(text.to_owned()),
        None => resume_unwind(payload),
    })
}

fn message(payload: &(dyn Any + Send)) -> Option<&str> {
    payload.downcast_ref::<String>()?.strip_prefix(PREFIX)
}

/// Gibt [`catch_foreign`] an die Rechenfäden weiter, die `f` für diesen Faden aufrufen.
pub(crate) fn carried<A, R>(f: impl Fn(A) -> R) -> impl Fn(A) -> R {
    let depth = CAUGHT.get();
    move |a| {
        let _depth = Depth::enter(depth.max(CAUGHT.get()));
        f(a)
    }
}

/// Bricht den Rechenschritt ab. In Testständen immer laut (mit Panik-Meldung), im ausgelieferten
/// Programm still, wenn jemand abfängt: Sonst schriebe die App einen Absturzbericht für einen
/// Fehler, den sie anzeigt.
#[cold]
#[inline(never)]
pub(crate) fn raise<T>(index: usize, len: usize, place: &Location) -> ! {
    let what = std::any::type_name::<T>();
    let what = what.rsplit("::").next().unwrap_or(what);
    let text = format!("{PREFIX}{what} {index} of {len} ({place})");
    if !cfg!(debug_assertions) && CAUGHT.get() > 0 {
        resume_unwind(Box::new(text));
    }
    panic!("{text}")
}
