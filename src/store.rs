// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Configurazione e dati: ~/.local/share/cyclist-rs (Linux), %APPDATA%\cyclist-rs (Windows).
//! Ricerca dei programmi esterni (ffmpeg, ffprobe, gpsbabel) inclusi nel pacchetto.

use crate::i18n::Lang;
use crate::model::User;
use crate::model::{DeviceRef, Role};

use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub trainer: Option<DeviceRef>,
    #[serde(default)]
    pub cadence: Option<DeviceRef>,
    #[serde(default)]
    pub heart_rate: Option<DeviceRef>,
    #[serde(default = "default_true")]
    pub ant_enabled: bool,
    #[serde(default = "default_true")]
    pub ble_enabled: bool,
    #[serde(default)]
    pub lang: Lang,
}

fn default_true() -> bool {
    true
}

impl Default for Config {
    fn default() -> Self {
        Self {
            trainer: None,
            cadence: None,
            heart_rate: None,
            ant_enabled: true,
            ble_enabled: true,
            lang: Lang::It,
        }
    }
}

#[cfg(windows)]
pub fn data_dir() -> PathBuf {
    std::env::var_os("APPDATA")
        .or_else(|| std::env::var_os("LOCALAPPDATA"))
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|h| PathBuf::from(h).join("AppData\\Roaming")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cyclist-rs")
}

#[cfg(not(windows))]
pub fn data_dir() -> PathBuf {
    std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cyclist-rs")
}

/// Percorso di un programma esterno: prima accanto all'eseguibile
/// (`<dir>/nome[.exe]` o `<dir>/nome/nome[.exe]`, come nell'installer Windows),
/// altrimenti il solo nome, cercato nel PATH (pacchetto .deb).
pub fn tool_path(name: &str) -> PathBuf {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        for p in [dir.join(&file), dir.join(name).join(&file)] {
            if p.is_file() {
                return p;
            }
        }
    }
    PathBuf::from(file)
}

/// `Command` per un programma esterno; su Windows non apre la finestra della console.
pub fn tool_command(name: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(tool_path(name));
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Suggerimento di installazione per un programma mancante.
pub fn install_hint(pkg: &str) -> String {
    if cfg!(windows) {
        format!("{pkg} non trovato: reinstalla cyclist-rs")
    } else {
        format!("{pkg} non trovato: installa con `sudo apt install {pkg}`")
    }
}

pub fn routes_dir() -> PathBuf {
    data_dir().join("routes")
}

/// Percorsi inclusi nel pacchetto (sola lettura):
/// Linux `/usr/share/rustcyclist/routes` (o `<exe>/../share/rustcyclist/routes`),
/// Windows `<cartella del programma>\routes`. None se la cartella non esiste.
pub fn system_routes_dir() -> Option<PathBuf> {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf));
    let mut candidates: Vec<PathBuf> = Vec::new();
    if cfg!(windows) {
        if let Some(d) = &exe_dir {
            candidates.push(d.join("routes"));
        }
    } else {
        if let Some(d) = &exe_dir {
            candidates.push(d.join("../share/rustcyclist/routes"));
        }
        candidates.push(PathBuf::from("/usr/share/rustcyclist/routes"));
    }
    candidates.into_iter().find(|p| p.is_dir())
}

impl Config {
    pub fn load() -> Self {
        fs::read_to_string(data_dir().join("config.json"))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self) {
        let _ = fs::create_dir_all(data_dir());
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = fs::write(data_dir().join("config.json"), s);
        }
    }

    pub fn device(&self, r: Role) -> Option<&DeviceRef> {
        match r {
            Role::Trainer => self.trainer.as_ref(),
            Role::Cadence => self.cadence.as_ref(),
            Role::HeartRate => self.heart_rate.as_ref(),
        }
    }

    pub fn set_device(&mut self, r: Role, d: Option<DeviceRef>) {
        match r {
            Role::Trainer => self.trainer = d,
            Role::Cadence => self.cadence = d,
            Role::HeartRate => self.heart_rate = d,
        }
    }
}

/// Converte un file `.fit` in `.gpx` usando `gpsbabel` (deve essere installato).
pub fn convert_fit_to_gpx(src: &Path, dst: &Path) -> Result<()> {
    let status = tool_command("gpsbabel")
        .args([
            "-i",
            "garmin_fit",
            "-f",
            &src.to_string_lossy(),
            "-o",
            "gpx",
            "-F",
            &dst.to_string_lossy(),
        ])
        .status()
        .map_err(|e| anyhow!("{} ({e})", install_hint("gpsbabel")))?;
    if !status.success() {
        return Err(anyhow!("conversione FIT->GPX fallita"));
    }
    Ok(())
}
pub fn load_user() -> User {
    fs::read_to_string(data_dir().join("user.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_user(u: &User) {
    let _ = fs::create_dir_all(data_dir());
    if let Ok(s) = serde_json::to_string_pretty(u) {
        let _ = fs::write(data_dir().join("user.json"), s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_roundtrip() {
        let mut c = Config::default();
        c.set_device(
            Role::Trainer,
            Some(DeviceRef {
                transport: crate::model::Transport::Ant,
                id: "17:123".into(),
                name: "T".into(),
            }),
        );
        let s = serde_json::to_string(&c).unwrap();
        let d: Config = serde_json::from_str(&s).unwrap();
        assert_eq!(d.device(Role::Trainer).unwrap().id, "17:123");
        assert!(d.device(Role::Cadence).is_none());
        assert!(d.ant_enabled && d.ble_enabled);
        assert_eq!(d.lang, Lang::It);
        let e: Config = serde_json::from_str("{}").unwrap();
        assert!(e.trainer.is_none());
        assert!(e.ant_enabled && e.ble_enabled);
        assert_eq!(e.lang, Lang::It);
    }
}
