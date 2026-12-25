// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Allenamenti strutturati: modello, libreria integrata, salvataggio JSON,
//! import/export .zwo (Zwift) e stato di esecuzione durante la pedalata.
//!
//! Le potenze sono frazioni dell'FTP (1.0 = 100%); i watt reali si ottengono
//! moltiplicando per l'FTP del profilo utente.

use anyhow::{anyhow, Context, Result};
use eframe::egui::Color32;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

// ---------------------------------------------------------------- Modello

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// Durata del blocco (s).
    pub duration: f64,
    /// Potenza a inizio blocco (frazione FTP).
    pub start: f64,
    /// Potenza a fine blocco (uguale a `start` nei blocchi costanti).
    pub end: f64,
}

impl Step {
    pub fn steady(secs: f64, p: f64) -> Self {
        Self {
            duration: secs,
            start: p,
            end: p,
        }
    }

    pub fn ramp(secs: f64, a: f64, b: f64) -> Self {
        Self {
            duration: secs,
            start: a,
            end: b,
        }
    }

    pub fn is_ramp(&self) -> bool {
        (self.end - self.start).abs() > 1e-6
    }

    /// Potenza (frazione FTP) all'istante `t` dall'inizio del blocco.
    pub fn at(&self, t: f64) -> f64 {
        if self.duration <= 0.0 {
            return self.start;
        }
        let f = (t / self.duration).clamp(0.0, 1.0);
        self.start + (self.end - self.start) * f
    }

    pub fn avg(&self) -> f64 {
        (self.start + self.end) / 2.0
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Workout {
    pub name: String,
    /// Per i workout integrati contiene una chiave i18n (`wo.b.*`).
    #[serde(default)]
    pub description: String,
    pub steps: Vec<Step>,
    #[serde(skip)]
    pub builtin: bool,
    /// File JSON da cui e' stato caricato (solo workout personali).
    #[serde(skip)]
    pub path: Option<PathBuf>,
}

impl Workout {
    pub fn new(name: impl Into<String>, description: impl Into<String>, steps: Vec<Step>) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            steps,
            builtin: false,
            path: None,
        }
    }

    pub fn duration(&self) -> f64 {
        self.steps.iter().map(|s| s.duration).sum()
    }

    /// Blocco attivo al tempo `t`: (indice, tempo trascorso nel blocco). None a workout finito.
    pub fn locate(&self, t: f64) -> Option<(usize, f64)> {
        let t = t.max(0.0);
        let mut t0 = 0.0;
        for (i, s) in self.steps.iter().enumerate() {
            if t < t0 + s.duration {
                return Some((i, t - t0));
            }
            t0 += s.duration;
        }
        None
    }

    /// Istante di inizio del blocco `i`.
    pub fn step_start(&self, i: usize) -> f64 {
        self.steps.iter().take(i).map(|s| s.duration).sum()
    }

    /// Potenza obiettivo (frazione FTP) al tempo `t`.
    pub fn target_at(&self, t: f64) -> Option<f64> {
        self.locate(t).map(|(i, dt)| self.steps[i].at(dt))
    }

    pub fn max_pct(&self) -> f64 {
        self.steps
            .iter()
            .fold(0.0_f64, |m, s| m.max(s.start).max(s.end))
            .max(0.01)
    }

    pub fn avg_pct(&self) -> f64 {
        let total = self.duration();
        if total <= 0.0 {
            return 0.0;
        }
        self.steps.iter().map(|s| s.avg() * s.duration).sum::<f64>() / total
    }

    /// Lavoro totale (kJ) per un dato FTP.
    pub fn work_kj(&self, ftp: f64) -> f64 {
        self.avg_pct() * ftp * self.duration() / 1000.0
    }

    /// (IF, TSS) stimati: Normalized Power calcolata sul profilo obiettivo
    /// campionato a 1 s con media mobile di 30 s.
    pub fn stats(&self) -> (f64, f64) {
        let total = self.duration();
        if total < 1.0 {
            return (0.0, 0.0);
        }
        let mut v: Vec<f64> = Vec::with_capacity(total as usize + 1);
        for s in &self.steps {
            let k = s.duration.round().max(1.0) as usize;
            for j in 0..k {
                v.push(s.at((j as f64 + 0.5) * s.duration / k as f64));
            }
        }
        let win = 30.min(v.len()).max(1);
        let (mut sum, mut acc4, mut cnt) = (0.0, 0.0, 0usize);
        for i in 0..v.len() {
            sum += v[i];
            if i >= win {
                sum -= v[i - win];
            }
            if i + 1 >= win {
                acc4 += (sum / win as f64).powi(4);
                cnt += 1;
            }
        }
        let np = if cnt > 0 {
            (acc4 / cnt as f64).powf(0.25)
        } else {
            0.0
        };
        (np, total / 3600.0 * np * np * 100.0)
    }
}

/// Colore per zona di potenza (Coggan, 6 zone).
pub fn zone_color(p: f64) -> Color32 {
    if p < 0.56 {
        Color32::from_rgb(130, 135, 150)
    } else if p < 0.76 {
        Color32::from_rgb(60, 140, 225)
    } else if p < 0.91 {
        Color32::from_rgb(90, 190, 80)
    } else if p < 1.06 {
        Color32::from_rgb(240, 200, 40)
    } else if p < 1.21 {
        Color32::from_rgb(240, 130, 40)
    } else {
        Color32::from_rgb(225, 50, 50)
    }
}

pub fn zone_name(p: f64) -> &'static str {
    if p < 0.56 {
        "Z1"
    } else if p < 0.76 {
        "Z2"
    } else if p < 0.91 {
        "Z3"
    } else if p < 1.06 {
        "Z4"
    } else if p < 1.21 {
        "Z5"
    } else {
        "Z6"
    }
}

// ---------------------------------------------------------------- Libreria integrata

fn reps(n: usize, on: Step, off: Step) -> Vec<Step> {
    let mut v = Vec::with_capacity(n * 2);
    for _ in 0..n {
        v.push(on);
        v.push(off);
    }
    v
}

fn lib(name: &str, desc_key: &str, steps: Vec<Step>) -> Workout {
    let mut w = Workout::new(name, desc_key, steps);
    w.builtin = true;
    w
}

pub fn builtin() -> Vec<Workout> {
    let s = |min: f64, p: f64| Step::steady(min * 60.0, p);
    let r = |min: f64, a: f64, b: f64| Step::ramp(min * 60.0, a, b);
    let mut list = Vec::new();

    list.push(lib(
        "Recovery 30'",
        "wo.b.recovery",
        vec![r(5.0, 0.40, 0.55), s(20.0, 0.50), r(5.0, 0.55, 0.40)],
    ));

    list.push(lib(
        "Endurance Z2 60'",
        "wo.b.endurance",
        vec![r(10.0, 0.45, 0.65), s(40.0, 0.68), r(10.0, 0.65, 0.45)],
    ));

    let mut v = vec![r(10.0, 0.45, 0.75)];
    v.extend(reps(3, s(10.0, 0.90), s(5.0, 0.55)));
    v.push(r(5.0, 0.55, 0.40));
    list.push(lib("Sweet Spot 3x10'", "wo.b.sweetspot", v));

    let mut v = vec![r(15.0, 0.45, 0.80)];
    v.extend(reps(2, s(20.0, 1.00), s(5.0, 0.55)));
    v.push(r(5.0, 0.55, 0.40));
    list.push(lib("Threshold 2x20'", "wo.b.threshold", v));

    let mut v = vec![r(12.0, 0.45, 0.80)];
    v.extend(reps(5, s(3.0, 1.15), s(3.0, 0.50)));
    v.push(r(8.0, 0.55, 0.40));
    list.push(lib("VO2max 5x3'", "wo.b.vo2", v));

    let mut v = vec![r(8.0, 0.45, 0.75), s(2.0, 0.55)];
    v.extend(reps(8, Step::steady(30.0, 1.50), Step::steady(90.0, 0.50)));
    v.push(r(4.0, 0.55, 0.40));
    list.push(lib("Anaerobic Sprints 8x30\"", "wo.b.sprints", v));

    let mut v = vec![r(10.0, 0.45, 0.75)];
    for _ in 0..3 {
        v.extend(reps(3, s(2.0, 0.95), s(1.0, 1.05)));
        v.push(s(5.0, 0.55));
    }
    v.push(r(5.0, 0.55, 0.40));
    list.push(lib("Over-Under 3x9'", "wo.b.overunder", v));

    let mut v = vec![r(10.0, 0.45, 0.75)];
    for p in [0.80, 0.90, 1.00, 1.10, 1.20, 1.10, 1.00, 0.90, 0.80] {
        v.push(s(2.0, p));
        v.push(s(1.0, 0.55));
    }
    v.push(r(8.0, 0.55, 0.40));
    list.push(lib("Pyramid 45'", "wo.b.pyramid", v));

    list
}

// ---------------------------------------------------------------- Salvataggio

pub fn dir() -> PathBuf {
    crate::store::data_dir().join("workouts")
}

/// Nome sicuro per un file (alfanumerici, `-` e `_`).
pub fn safe_name(name: &str) -> String {
    let s: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "workout".into()
    } else {
        s
    }
}

pub fn load_custom() -> Vec<Workout> {
    let mut v: Vec<Workout> = fs::read_dir(dir())
        .map(|rd| {
            rd.filter_map(|e| e.ok())
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("json"))
                })
                .filter_map(|p| {
                    let s = fs::read_to_string(&p).ok()?;
                    let mut w: Workout = serde_json::from_str(&s).ok()?;
                    w.path = Some(p);
                    Some(w)
                })
                .collect()
        })
        .unwrap_or_default();
    v.sort_by_key(|w| w.name.to_lowercase());
    v
}

/// Libreria completa: integrati + personali.
pub fn load_all() -> Vec<Workout> {
    let mut v = builtin();
    v.extend(load_custom());
    v
}

/// Salva un workout personale (sovrascrive il suo file se ne ha gia' uno).
pub fn save(w: &mut Workout) -> Result<()> {
    let d = dir();
    fs::create_dir_all(&d).with_context(|| format!("creo {}", d.display()))?;
    let path = match &w.path {
        Some(p) => p.clone(),
        None => {
            let base = safe_name(&w.name);
            let mut p = d.join(format!("{base}.json"));
            let mut n = 2;
            while p.exists() {
                p = d.join(format!("{base}-{n}.json"));
                n += 1;
            }
            p
        }
    };
    fs::write(&path, serde_json::to_string_pretty(w)?)
        .with_context(|| format!("scrivo {}", path.display()))?;
    w.path = Some(path);
    w.builtin = false;
    Ok(())
}

pub fn delete(w: &Workout) -> Result<()> {
    match &w.path {
        Some(p) => fs::remove_file(p).with_context(|| format!("elimino {}", p.display())),
        None => Err(anyhow!("workout integrato: non si puo' eliminare")),
    }
}

// ---------------------------------------------------------------- Zwift .zwo

fn unescape(s: &str) -> String {
    s.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Attributi di un tag (nomi in minuscolo).
fn attrs(tag: &str) -> Vec<(String, String)> {
    let b = tag.as_bytes();
    let n = b.len();
    let mut i = 0;
    while i < n && !b[i].is_ascii_whitespace() && b[i] != b'/' {
        i += 1;
    }
    let mut out = Vec::new();
    loop {
        while i < n && (b[i].is_ascii_whitespace() || b[i] == b'/') {
            i += 1;
        }
        if i >= n {
            break;
        }
        let ks = i;
        while i < n && b[i] != b'=' && !b[i].is_ascii_whitespace() && b[i] != b'/' {
            i += 1;
        }
        let key = tag[ks..i].to_ascii_lowercase();
        while i < n && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= n || b[i] != b'=' {
            continue;
        }
        i += 1;
        while i < n && b[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= n {
            break;
        }
        let val = if b[i] == b'"' || b[i] == b'\'' {
            let q = b[i];
            i += 1;
            let vs = i;
            while i < n && b[i] != q {
                i += 1;
            }
            let v = &tag[vs..i];
            i += 1;
            v
        } else {
            let vs = i;
            while i < n && !b[i].is_ascii_whitespace() && b[i] != b'/' {
                i += 1;
            }
            &tag[vs..i]
        };
        out.push((key, unescape(val)));
    }
    out
}

fn text_until_lt(s: &str) -> String {
    unescape(s[..s.find('<').unwrap_or(s.len())].trim())
}

/// Interpreta un workout Zwift (.zwo).
pub fn parse_zwo(xml: &str) -> Result<Workout> {
    let mut name = String::new();
    let mut desc = String::new();
    let mut steps = Vec::new();
    let mut in_wo = false;
    let mut rest = xml;

    while let Some(p) = rest.find('<') {
        rest = &rest[p + 1..];
        if rest.starts_with("!--") {
            match rest.find("-->") {
                Some(e) => {
                    rest = &rest[e + 3..];
                    continue;
                }
                None => break,
            }
        }
        let Some(e) = rest.find('>') else { break };
        let tag = &rest[..e];
        rest = &rest[e + 1..];
        let tname = tag
            .trim_start_matches('/')
            .split(|c: char| c.is_whitespace() || c == '/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        if tag.starts_with('/') {
            if tname == "workout" {
                in_wo = false;
            }
            continue;
        }
        if tag.starts_with('?') || tag.starts_with('!') {
            continue;
        }
        let a = attrs(tag);
        let get = |k: &str| {
            a.iter()
                .find(|(n, _)| n == k)
                .and_then(|(_, v)| v.trim().parse::<f64>().ok())
        };
        match tname.as_str() {
            "name" if !in_wo => name = text_until_lt(rest),
            "description" if !in_wo => desc = text_until_lt(rest),
            "workout" => in_wo = true,
            _ if !in_wo => {}
            "steadystate" => {
                let p = get("power").or_else(|| get("powerlow")).unwrap_or(0.5);
                steps.push(Step::steady(get("duration").unwrap_or(0.0), p));
            }
            "warmup" | "cooldown" | "ramp" => {
                let lo = get("powerlow").unwrap_or(0.5);
                let hi = get("powerhigh").unwrap_or(lo);
                steps.push(Step::ramp(get("duration").unwrap_or(0.0), lo, hi));
            }
            "intervalst" => {
                let n = get("repeat").unwrap_or(1.0).max(1.0) as usize;
                let on = Step::steady(
                    get("onduration").unwrap_or(0.0),
                    get("onpower").or_else(|| get("poweronhigh")).unwrap_or(1.0),
                );
                let off = Step::steady(
                    get("offduration").unwrap_or(0.0),
                    get("offpower").or_else(|| get("powerofflow")).unwrap_or(0.5),
                );
                steps.extend(reps(n, on, off));
            }
            "freeride" => {
                steps.push(Step::steady(
                    get("duration").unwrap_or(0.0),
                    get("power").unwrap_or(0.6),
                ));
            }
            "maxeffort" => steps.push(Step::steady(get("duration").unwrap_or(0.0), 1.5)),
            _ => {}
        }
    }

    steps.retain(|s| s.duration > 0.0);
    if steps.is_empty() {
        return Err(anyhow!("nessun blocco valido nel file .zwo"));
    }
    Ok(Workout::new(name.trim(), desc.trim(), steps))
}

pub fn import_zwo(path: &Path) -> Result<Workout> {
    let xml = fs::read_to_string(path).with_context(|| format!("apro {}", path.display()))?;
    let mut w = parse_zwo(&xml)?;
    if w.name.is_empty() {
        w.name = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Workout".into());
    }
    Ok(w)
}

/// Esporta in formato Zwift .zwo (blocchi costanti e rampe).
pub fn to_zwo(w: &Workout, description: &str) -> String {
    let mut s = String::new();
    s.push_str("<workout_file>\n");
    s.push_str("    <author>cyclist-rs</author>\n");
    s.push_str(&format!("    <name>{}</name>\n", escape(&w.name)));
    s.push_str(&format!(
        "    <description>{}</description>\n",
        escape(description)
    ));
    s.push_str("    <sportType>bike</sportType>\n    <workout>\n");
    for st in &w.steps {
        if st.is_ramp() {
            s.push_str(&format!(
                "        <Ramp Duration=\"{:.0}\" PowerLow=\"{:.3}\" PowerHigh=\"{:.3}\"/>\n",
                st.duration, st.start, st.end
            ));
        } else {
            s.push_str(&format!(
                "        <SteadyState Duration=\"{:.0}\" Power=\"{:.3}\"/>\n",
                st.duration, st.start
            ));
        }
    }
    s.push_str("    </workout>\n</workout_file>\n");
    s
}

// ---------------------------------------------------------------- Esecuzione

/// Workout in corso durante la pedalata.
pub struct Run {
    pub w: Workout,
    /// Tempo trascorso nel workout (s), avanza solo pedalando.
    pub t: f64,
    /// Moltiplicatore di intensita' (1.0 = 100%).
    pub intensity: f64,
    /// Potenza reale registrata: (t, watt), un punto al secondo.
    pub trace: Vec<[f32; 2]>,
    /// Ultimo obiettivo ERG inviato al rullo.
    pub sent: Option<u16>,
    pub sent_at: Instant,
}

impl Run {
    pub fn new(w: Workout) -> Self {
        Self {
            w,
            t: 0.0,
            intensity: 1.0,
            trace: Vec::new(),
            sent: None,
            sent_at: Instant::now(),
        }
    }

    pub fn total(&self) -> f64 {
        self.w.duration()
    }

    pub fn done(&self) -> bool {
        self.t >= self.total()
    }

    pub fn remaining(&self) -> f64 {
        (self.total() - self.t).max(0.0)
    }

    pub fn current(&self) -> Option<(usize, f64)> {
        self.w.locate(self.t)
    }

    /// Potenza obiettivo in watt (con intensita').
    pub fn target_w(&self, ftp: f64) -> Option<f64> {
        self.w
            .target_at(self.t)
            .map(|p| p * self.intensity * ftp)
    }

    /// Salta al blocco successivo.
    pub fn skip(&mut self) {
        if let Some((i, _)) = self.current() {
            self.t = self.w.step_start(i + 1);
        }
    }

    pub fn adjust(&mut self, d: f64) {
        self.intensity = ((self.intensity + d) * 100.0).round() / 100.0;
        self.intensity = self.intensity.clamp(0.5, 1.5);
    }

    pub fn record(&mut self, watts: f64) {
        let t = self.t as f32;
        if self.trace.last().is_none_or(|p| t - p[0] >= 1.0) {
            self.trace.push([t, watts as f32]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durata_locate_target() {
        let w = Workout::new(
            "t",
            "",
            vec![Step::ramp(100.0, 0.5, 1.0), Step::steady(50.0, 1.2)],
        );
        assert_eq!(w.duration(), 150.0);
        assert_eq!(w.locate(0.0), Some((0, 0.0)));
        assert_eq!(w.locate(120.0), Some((1, 20.0)));
        assert_eq!(w.locate(150.0), None);
        assert!((w.target_at(50.0).unwrap() - 0.75).abs() < 1e-9);
        assert_eq!(w.target_at(149.0), Some(1.2));
        assert_eq!(w.step_start(1), 100.0);
        assert_eq!(w.max_pct(), 1.2);
    }

    #[test]
    fn if_tss_un_ora_a_soglia() {
        let w = Workout::new("t", "", vec![Step::steady(3600.0, 1.0)]);
        let (iff, tss) = w.stats();
        assert!((iff - 1.0).abs() < 1e-9);
        assert!((tss - 100.0).abs() < 1e-6);
        assert!((w.work_kj(250.0) - 900.0).abs() < 1e-6);
    }

    #[test]
    fn libreria_valida() {
        for w in builtin() {
            assert!(w.builtin);
            assert!(w.duration() > 0.0, "{}", w.name);
            let (iff, tss) = w.stats();
            assert!(iff > 0.3 && iff < 1.3, "{} IF {iff}", w.name);
            assert!(tss > 0.0);
        }
    }

    #[test]
    fn run_skip_e_intensita() {
        let w = Workout::new(
            "t",
            "",
            vec![Step::steady(60.0, 0.5), Step::steady(60.0, 1.0)],
        );
        let mut r = Run::new(w);
        assert_eq!(r.target_w(200.0), Some(100.0));
        r.adjust(0.05);
        assert!((r.target_w(200.0).unwrap() - 105.0).abs() < 1e-9);
        r.skip();
        assert_eq!(r.t, 60.0);
        r.skip();
        assert!(r.done());
        assert_eq!(r.target_w(200.0), None);
    }

    #[test]
    fn zwo_import_export() {
        let xml = r#"<?xml version="1.0"?>
<workout_file>
  <name>Prova &amp; test</name>
  <description>desc</description>
  <workout>
    <!-- commento -->
    <Warmup Duration="600" PowerLow="0.25" PowerHigh="0.75"/>
    <SteadyState Duration="300" Power="0.88">
      <textevent timeoffset="10" message="vai!"/>
    </SteadyState>
    <IntervalsT Repeat="3" OnDuration="60" OffDuration="30" OnPower="1.2" OffPower="0.5"/>
    <Cooldown Duration='120' PowerLow='0.6' PowerHigh='0.3' />
  </workout>
</workout_file>"#;
        let w = parse_zwo(xml).unwrap();
        assert_eq!(w.name, "Prova & test");
        assert_eq!(w.description, "desc");
        assert_eq!(w.steps.len(), 1 + 1 + 6 + 1);
        assert_eq!(w.steps[0], Step::ramp(600.0, 0.25, 0.75));
        assert_eq!(w.steps[1], Step::steady(300.0, 0.88));
        assert_eq!(w.steps[2], Step::steady(60.0, 1.2));
        assert_eq!(w.steps[3], Step::steady(30.0, 0.5));
        assert_eq!(w.steps[8], Step::ramp(120.0, 0.6, 0.3));

        let back = parse_zwo(&to_zwo(&w, &w.description)).unwrap();
        assert_eq!(back.name, w.name);
        assert_eq!(back.steps, w.steps);

        assert!(parse_zwo("<workout_file><workout></workout></workout_file>").is_err());
    }

    #[test]
    fn json_roundtrip() {
        let w = Workout::new("a", "b", vec![Step::steady(10.0, 0.7)]);
        let s = serde_json::to_string(&w).unwrap();
        let d: Workout = serde_json::from_str(&s).unwrap();
        assert_eq!(d.steps, w.steps);
        assert!(!d.builtin && d.path.is_none());
    }
}
