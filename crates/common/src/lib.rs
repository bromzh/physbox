//! Shared Physbox utilities independent of physical models.

extern crate self as physbox_common;

pub mod i18n;
pub use physbox_i18n_macros::tr_format;

/// Translate an English source message using the current application locale.
#[macro_export]
macro_rules! tr {
    ($message:literal) => {
        $crate::i18n::translate($message)
    };
}

pub mod cloud;
pub mod exposure;
pub mod inspection;
pub mod isosurface;
pub mod latex;
pub mod linear;
pub mod noise;
pub mod ui;
pub mod viewport;

pub mod profile;

pub mod workspace;

pub mod navigation;
