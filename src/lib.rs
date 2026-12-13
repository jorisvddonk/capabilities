// SPDX-FileCopyrightText: 2026 The capabilities authors
// SPDX-License-Identifier: MIT-0

//! Generate and verify SheetBot-style capability documents.
//!
//! The generated document intentionally mirrors the shape produced by
//! SheetBot's `scripts/lib/capabilities.ts` (the "dynamic capabilities"
//! library), because that is the shape tasks are currently written against.
//! Canonicalization is deliberately deferred; see `CANONICALIZATION.md`.

pub mod detect;
pub mod model;
pub mod verify;

pub use detect::{Options, WritableCheck, generate, generate_with};
pub use model::Capabilities;
