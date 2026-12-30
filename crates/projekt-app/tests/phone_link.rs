//! Builds and tests the `phone_link` module of the application on its own, as long as
//! `src/lib.rs` does not declare it. Once it does (`pub mod phone_link;`, with the calibration
//! window), this file only runs the same tests a second time: delete it.

/// The folder of the application sources.
#[allow(dead_code)]
#[path = "../src"]
mod source {
    pub mod instance_lock;
    pub mod phone_link;
}

// The module reaches it from the root of its crate.
use source::instance_lock;
