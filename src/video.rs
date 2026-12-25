// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

use anyhow::{anyhow, Result};
use std::{
    io::Read,
    process::Stdio,
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

/// Riproduzione video tramite `ffmpeg` (rawvideo RGBA su pipe).
/// Il frame mostrato dipende dal tempo-video target, calcolato dalla distanza percorsa.
pub struct Video {
    pub duration: f64,
    pub w: usize,
    pub h: usize,
    fps: f64,
    path: String,
    target_ms: Arc<AtomicU64>,
    generation: Arc<AtomicU64>,
    slot: Arc<Mutex<Option<Vec<u8>>>>,
}

impl Video {
    pub fn open(path: &str) -> Result<Self> {
        let out = crate::store::tool_command("ffprobe")
            .args([
                "-v",
                "error",
                "-select_streams",
                "v:0",
                "-show_entries",
                "stream=width,height,r_frame_rate:format=duration",
                "-of",
                "default=noprint_wrappers=1",
                path,
            ])
            .output()
            .map_err(|e| anyhow!("{} ({e})", crate::store::install_hint("ffmpeg")))?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let (mut sw, mut sh, mut fps, mut dur) = (0usize, 0usize, 30.0, 0.0);
        for line in text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k {
                    "width" => sw = v.parse().unwrap_or(0),
                    "height" => sh = v.parse().unwrap_or(0),
                    "r_frame_rate" => {
                        if let Some((a, b)) = v.split_once('/') {
                            let (a, b): (f64, f64) =
                                (a.parse().unwrap_or(30.0), b.parse().unwrap_or(1.0));
                            if b > 0.0 {
                                fps = a / b;
                            }
                        }
                    }
                    "duration" => dur = v.parse().unwrap_or(0.0),
                    _ => {}
                }
            }
        }
        if sw == 0 || sh == 0 || dur <= 0.0 {
            return Err(anyhow!("impossibile leggere le informazioni del video"));
        }
        let w = sw.min(960) & !1;
        let h = ((sh * w / sw) & !1).max(2);
        let v = Self {
            duration: dur,
            w,
            h,
            fps,
            path: path.to_string(),
            target_ms: Arc::new(AtomicU64::new(0)),
            generation: Arc::new(AtomicU64::new(0)),
            slot: Arc::new(Mutex::new(None)),
        };
        v.seek(0.0);
        Ok(v)
    }

    /// Posizione video desiderata (secondi).
    pub fn set_target(&self, t: f64) {
        self.target_ms
            .store((t.max(0.0) * 1000.0) as u64, Ordering::Relaxed);
    }

    /// Riavvia la decodifica da `start` secondi.
    pub fn seek(&self, start: f64) {
        let id = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.set_target(start);
        let (path, w, h, fps) = (self.path.clone(), self.w, self.h, self.fps);
        let (gen, target, slot) = (
            self.generation.clone(),
            self.target_ms.clone(),
            self.slot.clone(),
        );
        std::thread::spawn(move || run(path, w, h, fps, start, id, gen, target, slot));
    }

    /// Ultimo frame RGBA disponibile (una sola volta).
    pub fn take_frame(&self) -> Option<Vec<u8>> {
        self.slot.lock().unwrap().take()
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
}

#[allow(clippy::too_many_arguments)]
fn run(
    path: String,
    w: usize,
    h: usize,
    fps: f64,
    start: f64,
    id: u64,
    gen: Arc<AtomicU64>,
    target: Arc<AtomicU64>,
    slot: Arc<Mutex<Option<Vec<u8>>>>,
) {
    let child = crate::store::tool_command("ffmpeg")
        .args([
            "-v".to_string(),
            "error".into(),
            "-ss".into(),
            format!("{start}"),
            "-i".into(),
            path,
            "-an".into(),
            "-vf".into(),
            format!("scale={w}:{h}"),
            "-f".into(),
            "rawvideo".into(),
            "-pix_fmt".into(),
            "rgba".into(),
            "-".into(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = child else { return };
    let Some(mut out) = child.stdout.take() else {
        return;
    };
    let mut buf = vec![0u8; w * h * 4];
    let mut n: u64 = 0;
    'outer: loop {
        if gen.load(Ordering::SeqCst) != id || out.read_exact(&mut buf).is_err() {
            break;
        }
        let ft = start + n as f64 / fps;
        n += 1;
        // se siamo avanti rispetto al target, aspetta
        loop {
            if gen.load(Ordering::SeqCst) != id {
                break 'outer;
            }
            let tgt = target.load(Ordering::Relaxed) as f64 / 1000.0;
            if ft <= tgt + 0.02 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        *slot.lock().unwrap() = Some(buf.clone());
    }
    let _ = child.kill();
    let _ = child.wait();
}
