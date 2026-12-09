// SPDX-License-Identifier: GPL-3.0-only
//! OmniDoc core: document model, editing engine, commands and format I/O.
//! No GUI code lives here; the UI crate only renders and forwards input.
pub mod cmd;
pub mod docwrite;
pub mod docx;
pub mod odt;
pub mod edit;
pub mod extra;
pub mod formats;
pub mod legacy;
pub mod pdf;
pub mod manuscript;
pub mod model;
pub mod spell;
pub mod symbols;
pub use omni_common::{cfb, xml, zipio};
pub use omni_common::BUILD_ID as VERSION;
