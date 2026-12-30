#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use anyhow::Context;
use mo_fence_core::AppConfig;
use std::{fs, path::PathBuf};
use tracing_subscriber::EnvFilter;

#[cfg(windows)]
mod shell;

fn config_path() -> anyhow::Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .context("Could not locate the user application-data directory")?;
    Ok(root.join("MOFence").join("config.json"))
}

fn load_config() -> anyhow::Result<AppConfig> {
    let path = config_path()?;
    if !path.exists() { return Ok(AppConfig::default()); }
    match serde_json::from_slice(&fs::read(&path)?) {
        Ok(config) => Ok(config),
        Err(error) => {
            // Keep the damaged file for recovery instead of overwriting it.
            fs::rename(&path, path.with_extension("broken.json"))?;
            tracing::warn!(%error, "configuration was unreadable; starting fresh");
            Ok(AppConfig::default())
        }
    }
}

/// Write to a temporary file first so a crash cannot leave half a configuration.
fn save_config(config: &AppConfig) -> anyhow::Result<()> {
    let path = config_path()?;
    fs::create_dir_all(path.parent().context("Invalid config path")?)?;
    let temp = path.with_extension("tmp");
    fs::write(&temp, serde_json::to_vec_pretty(config)?)?;
    fs::rename(temp, path)?;
    Ok(())
}

fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt().with_env_filter(EnvFilter::from_default_env()).init();
    #[cfg(windows)]
    shell::run()?;
    #[cfg(not(windows))]
    {
        let config = load_config()?;
        save_config(&config)?;
        println!("{}: run on Windows to launch the desktop shell.", mo_fence_platform::platform_name());
    }
    Ok(())
}
