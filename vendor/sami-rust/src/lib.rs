#![forbid(unsafe_code)]
//! Native Rust numerical components for SAMI2/SAMI3. See PORT_STATUS.md.
pub mod chemistry;
pub mod numerics;
#[rustfmt::skip]
pub mod hwm93;
#[rustfmt::skip]
pub mod core;
mod igrf14;
pub mod inputs;
pub mod neutral;
#[rustfmt::skip]
pub mod grid_kernel;

#[rustfmt::skip]
pub mod chapman;

#[rustfmt::skip]
pub mod photo_kernel;
pub mod photo;

#[rustfmt::skip]
pub mod sami2_kernel;

pub mod sami2;

#[rustfmt::skip]
pub mod sami3_field;

#[rustfmt::skip]
pub mod sevp_kernel;
pub mod elliptic;

#[rustfmt::skip]
pub mod sami3_photo_kernel;
pub mod sami3_photo;

pub mod fism;

#[rustfmt::skip]
mod apex_kernel;
mod apex_basis;
pub mod apex;

pub mod sami3;
