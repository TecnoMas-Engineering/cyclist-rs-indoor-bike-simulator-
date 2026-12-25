// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Formato .rcx: ZIP con route.gpx + video.<ext> + meta.json.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::{Path, PathBuf},
};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

pub const MAGIC_EXT: &str = "rcx";
pub const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Meta {
    pub format_version: u32,
    pub name: String,
    #[serde(default)]
    pub start_km: f64,
    #[serde(default = "default_reality")]
    pub reality: f64,
    #[serde(default)]
    pub video_file: Option<String>,
    #[serde(default)]
    pub created: Option<String>,
    /// Km del GPX in cui inizia il video (default 0 = il video parte con il GPX).
    #[serde(default)]
    pub video_start_km: f64,
    /// Km del GPX in cui finisce il video (None = fine del GPX).
    #[serde(default)]
    pub video_end_km: Option<f64>,
    /// Percorso gratuito (i .rcx creati in locale lo sono sempre; quelli a pagamento
    /// arriveranno dal server).
    #[serde(default = "default_true")]
    pub free: bool,
    /// Prezzo in euro dei percorsi a pagamento (None = non indicato).
    #[serde(default)]
    pub price: Option<f64>,
}

fn default_true() -> bool {
    true
}

fn default_reality() -> f64 {
    100.0
}

/// Crea un file .rcx combinando GPX e (opzionale) video.
pub fn create_rcx(gpx: &Path, video: Option<&Path>, meta: &Meta, dest: &Path) -> Result<()> {
    if !gpx.exists() {
        return Err(anyhow!("GPX non trovato: {}", gpx.display()));
    }
    if let Some(v) = video {
        if !v.exists() {
            return Err(anyhow!("video non trovato: {}", v.display()));
        }
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).ok();
    }

    let f = File::create(dest).with_context(|| format!("creo {}", dest.display()))?;
    let mut zip = ZipWriter::new(f);

    // GPX: Deflated (è XML, si comprime bene)
    let gpx_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("route.gpx", gpx_opts)?;
    let mut gpx_data = Vec::new();
    File::open(gpx)?.read_to_end(&mut gpx_data)?;
    zip.write_all(&gpx_data)?;

    // Video: Stored (è già compresso, inutile ricomprimerlo)
    let mut meta = meta.clone();
    if let Some(v) = video {
        let ext = v
            .extension()
            .and_then(|s| s.to_str())
            .unwrap_or("mp4")
            .to_ascii_lowercase();
        let name = format!("video.{ext}");
        let vid_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        zip.start_file(&name, vid_opts)?;
        std::io::copy(&mut File::open(v)?, &mut zip)?;
        meta.video_file = Some(name);
    }

    // meta.json: Deflated
    let meta_opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    zip.start_file("meta.json", meta_opts)?;
    zip.write_all(serde_json::to_string_pretty(&meta)?.as_bytes())?;

    zip.finish()?;
    Ok(())
}

/// Posizione nel video (secondi) per la distanza `dist_m` lungo il GPX.
/// Il video copre solo il tratto [`start_km`, `end_km`] del GPX (end None = fine GPX):
/// prima resta sul primo fotogramma, dopo sull'ultimo.
pub fn video_time(
    dist_m: f64,
    total_m: f64,
    start_km: f64,
    end_km: Option<f64>,
    duration: f64,
) -> f64 {
    let s = (start_km * 1000.0).clamp(0.0, total_m);
    let e = end_km
        .map(|k| k * 1000.0)
        .unwrap_or(total_m)
        .clamp(0.0, total_m);
    if e <= s {
        return 0.0;
    }
    ((dist_m - s) / (e - s)).clamp(0.0, 1.0) * duration
}

/// Riscrive meta.json dentro un .rcx esistente. Gli altri file (anche il video)
/// vengono copiati senza ricomprimerli.
pub fn update_meta(path: &Path, meta: &Meta) -> Result<()> {
    let tmp = path.with_extension("rcx.tmp");
    {
        let mut zin = ZipArchive::new(File::open(path)?)?;
        let mut zout = ZipWriter::new(File::create(&tmp)?);
        for i in 0..zin.len() {
            let entry = zin.by_index_raw(i)?;
            if entry.name() == "meta.json" {
                continue;
            }
            zout.raw_copy_file(entry)?;
        }
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zout.start_file("meta.json", opts)?;
        zout.write_all(serde_json::to_string_pretty(meta)?.as_bytes())?;
        zout.finish()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Legge solo i metadati da un .rcx senza estrarre il video.
pub fn read_meta(src: &Path) -> Result<Meta> {
    let f = File::open(src)?;
    let mut zip = ZipArchive::new(f)?;
    let mut m = zip.by_name("meta.json").context("meta.json mancante")?;
    let mut s = String::new();
    m.read_to_string(&mut s)?;
    Ok(serde_json::from_str(&s)?)
}

/// Contenuto estratto di un .rcx: la temp dir viene cancellata quando
/// l'oggetto esce di scope (Drop).
pub struct Extracted {
    pub dir: PathBuf,
    pub gpx: PathBuf,
    pub video: Option<PathBuf>,
    /// Metadati letti dal bundle. Utile in futuro, al momento non consumato
    /// direttamente (i metadati vengono già letti con `read_meta`).
    #[allow(dead_code)]
    pub meta: Meta,
}

impl Drop for Extracted {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Estrae un .rcx in una temp dir e ritorna i path utili.
pub fn extract_rcx(src: &Path) -> Result<Extracted> {
    let f = File::open(src).with_context(|| format!("apro {}", src.display()))?;
    let mut zip = ZipArchive::new(f)?;

    let stem = src
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("route")
        .to_string();
    let dir = std::env::temp_dir().join(format!("cyclist-rs-{}-{}", stem, std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;

    let mut meta: Option<Meta> = None;
    let mut gpx: Option<PathBuf> = None;
    let mut video: Option<PathBuf> = None;

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i)?;
        let name = entry.name().to_string();
        if name.ends_with('/') {
            continue;
        }
        let dest = dir.join(&name);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&dest)?;
        std::io::copy(&mut entry, &mut out)?;
        drop(out);

        match name.as_str() {
            "route.gpx" => gpx = Some(dest),
            "meta.json" => {
                let s = fs::read_to_string(&dest)?;
                meta = Some(serde_json::from_str(&s)?);
            }
            _ if name.starts_with("video.") => video = Some(dest),
            _ => {}
        }
    }

    let gpx = gpx.ok_or_else(|| anyhow!("route.gpx mancante nello .rcx"))?;
    let meta = meta.ok_or_else(|| anyhow!("meta.json mancante nello .rcx"))?;
    Ok(Extracted {
        dir,
        gpx,
        video,
        meta,
    })
}

/// Elenca i `.rcx` in una cartella, ordinati alfabeticamente.
pub fn list_rcx(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .map(|x| x.eq_ignore_ascii_case(MAGIC_EXT))
                        .unwrap_or(false)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_meta() {
        let m = Meta {
            format_version: FORMAT_VERSION,
            name: "Test".into(),
            start_km: 1.5,
            reality: 80.0,
            video_file: None,
            created: Some("unix:0".into()),
            video_start_km: 10.0,
            video_end_km: Some(42.5),
            free: false,
            price: Some(4.99),
        };
        let s = serde_json::to_string(&m).unwrap();
        let d: Meta = serde_json::from_str(&s).unwrap();
        assert_eq!(d.name, "Test");
        assert_eq!(d.start_km, 1.5);
        assert!((d.reality - 80.0).abs() < 1e-9);
        assert_eq!(d.video_start_km, 10.0);
        assert_eq!(d.video_end_km, Some(42.5));
        assert!(!d.free);
        assert_eq!(d.price, Some(4.99));
        // vecchi .rcx senza i nuovi campi: video allineato all'intero GPX
        let old: Meta = serde_json::from_str(r#"{"format_version":1,"name":"x"}"#).unwrap();
        assert_eq!(old.video_start_km, 0.0);
        assert_eq!(old.video_end_km, None);
        assert!(old.free);
        assert_eq!(old.price, None);
    }

    #[test]
    fn video_time_con_offset() {
        // GPX 30 km, video lungo 1000 s che copre dal km 10 alla fine
        let t = |d: f64| video_time(d, 30_000.0, 10.0, None, 1000.0);
        assert_eq!(t(0.0), 0.0); // prima del video: primo fotogramma
        assert_eq!(t(10_000.0), 0.0);
        assert!((t(20_000.0) - 500.0).abs() < 1e-9);
        assert!((t(30_000.0) - 1000.0).abs() < 1e-9);
        // con fine esplicita al km 25: oltre resta sull'ultimo fotogramma
        let t2 = |d: f64| video_time(d, 30_000.0, 10.0, Some(25.0), 1000.0);
        assert!((t2(17_500.0) - 500.0).abs() < 1e-9);
        assert_eq!(t2(28_000.0), 1000.0);
        // senza offset: comportamento precedente (proporzionale)
        assert!((video_time(15_000.0, 30_000.0, 0.0, None, 600.0) - 300.0).abs() < 1e-9);
        // intervallo degenere: niente panic
        assert_eq!(video_time(5.0, 100.0, 50.0, Some(50.0), 10.0), 0.0);
    }

    #[test]
    fn update_meta_conserva_gpx_e_video() {
        let dir = std::env::temp_dir().join(format!("rcx_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let gpx = dir.join("a.gpx");
        let vid = dir.join("v.mp4");
        std::fs::write(&gpx, b"<gpx/>").unwrap();
        let bytes: Vec<u8> = (0..200_000u32).map(|i| (i * 31 % 251) as u8).collect();
        std::fs::write(&vid, &bytes).unwrap();
        let dest = dir.join("t.rcx");
        let meta = Meta {
            format_version: FORMAT_VERSION,
            name: "T".into(),
            start_km: 0.0,
            reality: 100.0,
            video_file: None,
            created: None,
            video_start_km: 0.0,
            video_end_km: None,
            free: true,
            price: None,
        };
        create_rcx(&gpx, Some(&vid), &meta, &dest).unwrap();

        let mut m = read_meta(&dest).unwrap();
        assert_eq!(m.video_file.as_deref(), Some("video.mp4"));
        m.video_start_km = 10.0;
        m.video_end_km = Some(31.0);
        update_meta(&dest, &m).unwrap();

        let r = read_meta(&dest).unwrap();
        assert_eq!(r.video_start_km, 10.0);
        assert_eq!(r.video_end_km, Some(31.0));
        assert_eq!(r.video_file.as_deref(), Some("video.mp4"));
        let ex = extract_rcx(&dest).unwrap();
        assert_eq!(std::fs::read(ex.video.as_ref().unwrap()).unwrap(), bytes);
        assert_eq!(std::fs::read(&ex.gpx).unwrap(), b"<gpx/>");
        assert!(!dir.join("t.rcx.tmp").exists());
        drop(ex);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
