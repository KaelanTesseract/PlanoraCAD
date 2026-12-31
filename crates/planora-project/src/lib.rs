//! Dateiformat, Projektverwaltung und Versionsspeicher von PlanoraCAD (ohne Oberfläche).
pub mod base64;
pub mod config;
pub mod convert;
pub mod custom_threads;
pub mod docstore;
pub mod error;
pub mod format;
pub mod fsutil;
pub mod library;
pub mod plugin_blobs;
pub mod protokoll;
mod unknown_parts;

pub use convert::{
    CONTAINER_FORMAT, FORMAT_VERSION, decode_version, encode_version, needs_format_43,
    needs_format_44, needs_format_45, needs_format_46, needs_format_47, needs_format_48,
    needs_format_49, needs_format_50, needs_format_51, needs_format_52, needs_format_53,
    needs_format_54, required_format,
};
pub use error::{ProjectError, Result};
