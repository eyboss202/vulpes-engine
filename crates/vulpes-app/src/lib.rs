//! Application-shell services shared by every Vulpes binary (ADR 0006):
//! OS directories, logging, the launch contract and the Hub's data.
//! No GUI code lives here.

pub mod dirs;
pub mod hub;
pub mod launch;
pub mod logging;
pub mod os;
pub mod settings;

pub use dirs::AppDirs;
pub use launch::{AppId, LaunchArgs, LaunchError};
