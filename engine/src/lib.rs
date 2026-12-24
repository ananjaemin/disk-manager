//! Finds what fills a developer Mac, explains it, and deletes it only after a person confirms.
//! The engine runs on demand and exits: nothing here stays in memory between scans.

pub mod advise;
pub mod ai;
pub mod clean;
pub mod collect;
pub mod config;
pub mod containers;
pub mod events;
pub mod history;
pub mod measure;
pub mod process;
pub mod render;
pub mod scan;
pub mod sizes;
pub mod store;
pub mod text;
pub mod timer;
pub mod types;
pub mod usage;
pub mod util;
