//! Anordnungen und Spiegeln im Modell (TP 12).

mod bodies;
pub mod construct;
mod exits;
pub mod faces;
pub mod features;
pub(crate) mod home;
mod kin;
pub mod layout;
pub mod mirror;
pub(crate) mod places;
mod smooth;
pub mod step;
mod threads;

pub(crate) use bodies::{copy_names, copy_names_mut, placed_parts};
