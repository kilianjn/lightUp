//! Geometrie-Erzeugung für alle Lampenteile.

pub mod lithophane;
pub mod parts;
pub mod polar;
pub mod sweep;

pub use parts::{generate, Generated, ImageCache, ImageInputs, Part, PartKind, Quality, ThicknessTexture};
