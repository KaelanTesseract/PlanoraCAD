//! Gemeinsame Hilfen der Tests.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// Ein leerer Ordner unter dem Temp-Ordner, am Ende gelöscht.
pub struct Temp(pub PathBuf);

impl Temp {
    pub fn neu() -> Temp {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "cargo-planora-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        Temp(p)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Der Ordner des SDK `planora-plugin` in diesem Arbeitsbereich.
pub fn sdk_pfad() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../planora-plugin")
}

pub fn s(w: &[&str]) -> Vec<String> {
    w.iter().map(|s| s.to_string()).collect()
}
