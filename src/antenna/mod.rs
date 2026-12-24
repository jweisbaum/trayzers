//! Antenna library: imported wire-antenna models, the method-of-moments
//! solver that turns them into far-field patterns, their on-disk store and
//! the pattern views.
//!
//! Coordinates follow the modelling programs: metres, x/y horizontal, z up,
//! z = 0 the ground surface. Model azimuth φ is measured from +x towards +y
//! (anticlockwise seen from above); a placement maps +x onto a true bearing.

pub mod catalog;
pub mod formats;
pub mod model;
pub mod mom;
pub mod pattern;
pub mod store;
pub mod view;

pub use pattern::Pattern;
