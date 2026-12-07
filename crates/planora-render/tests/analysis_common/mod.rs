//! Gemeinsame Körper der Analyse-Tests (Zebra, `analysis_scene.rs` und folgende). Die
//! NURBS-Körper stehen nur einmal in `planora-mesh/tests/nurbs_common/mod.rs` und werden hier
//! eingebunden, nicht kopiert.

#![allow(dead_code, unused_imports)]

#[path = "../../../planora-mesh/tests/nurbs_common/mod.rs"]
mod nurbs_common;

pub use nurbs_common::*;
