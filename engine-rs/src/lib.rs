//! AeroFast Pro fastener engineering engine, used by the app in app-rs/. A port of the engine of the earlier
//! Kotlin app: every module mirrors one Kotlin file of its `app/src/main/java/com/aistudio/aerofast/trmst/data`
//! (in git history up to commit 1c04b3d) and is checked against that engine's own results (see tests/parity.rs
//! and golden/).
#![forbid(unsafe_code)]
#![allow(non_camel_case_types, clippy::too_many_arguments)]

pub mod jfmt;
pub mod pairs;
pub mod gen_enums;
mod gen_materials;
pub mod catalog;
pub mod thread;
pub mod tensile;
pub mod steel;
pub mod poka_yoke;
pub mod dimensions;
pub mod bolt_forging;
pub mod heading;
pub mod part_geometry;
pub mod soft_anneal;
pub mod heat_treat_cycle;
pub mod tooling;
pub mod calculation;
pub mod raw_material;
pub mod production_report;
pub mod quality;
pub mod heading_animation;
pub mod selection_filter;
pub mod drawing_scan;

pub use gen_enums::*;
