#![cfg(all(target_os = "windows", target_arch = "x86_64"))]

#[cfg(any(feature = "core", feature = "loader"))]
#[allow(dead_code, non_camel_case_types, non_snake_case)]
mod bindings;
#[cfg(any(feature = "core", feature = "loader"))]
mod reload_api;

#[cfg(feature = "loader")]
mod loader;

#[cfg(all(feature = "core", not(feature = "loader")))]
mod abi;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod config;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod core;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod debug;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod dx12;
#[cfg(any(feature = "pack-cli", all(feature = "core", not(feature = "loader"))))]
#[cfg_attr(not(feature = "core"), allow(dead_code))]
mod fs_util;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod game;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod input;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod items;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod math;
#[cfg(any(feature = "pack-cli", all(feature = "core", not(feature = "loader"))))]
#[cfg_attr(not(feature = "core"), allow(dead_code))]
mod pack;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod screenshot;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod search;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod sound;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod terrain;
#[cfg(all(feature = "core", not(feature = "loader")))]
mod ui;

#[cfg(all(feature = "core", not(feature = "loader")))]
pub(crate) use core::{Phase, Snapshot};

#[cfg(feature = "pack-cli")]
pub use pack::authoring;
