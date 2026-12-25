// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

use anyhow::{anyhow, Result};
use std::{fs::File, io::BufReader};

pub struct Route {
    cum: Vec<f64>,              // distanza cumulata (m)
    ele: Vec<f64>,              // quota (m), lisciata
    lat: Vec<f64>,              // latitudine (gradi)
    lon: Vec<f64>,              // longitudine (gradi)
    bbox: (f64, f64, f64, f64), // (min_lat, max_lat, min_lon, max_lon)
}

fn haversine(a: (f64, f64), b: (f64, f64)) -> f64 {
    let r = 6_371_000.0;
    let (la1, lo1, la2, lo2) = (
        a.0.to_radians(),
        a.1.to_radians(),
        b.0.to_radians(),
        b.1.to_radians(),
    );
    let h = ((la2 - la1) / 2.0).sin().powi(2)
        + la1.cos() * la2.cos() * ((lo2 - lo1) / 2.0).sin().powi(2);
    2.0 * r * h.sqrt().asin()
}

impl Route {
    pub fn load(path: &str) -> Result<Self> {
        let g = gpx::read(BufReader::new(File::open(path)?))?;
        let mut cum = Vec::new();
        let mut ele = Vec::new();
        let mut lat = Vec::new();
        let mut lon = Vec::new();
        let mut prev: Option<(f64, f64)> = None;
        let mut total = 0.0;
        for t in &g.tracks {
            for s in &t.segments {
                for p in &s.points {
                    let pt = p.point();
                    let cur = (pt.y(), pt.x()); // (lat, lon)
                    if let Some(pr) = prev {
                        total += haversine(pr, cur);
                    }
                    prev = Some(cur);
                    cum.push(total);
                    ele.push(p.elevation.unwrap_or(0.0));
                    lat.push(cur.0);
                    lon.push(cur.1);
                }
            }
        }
        if cum.len() < 2 || total <= 0.0 {
            return Err(anyhow!("GPX non valido (meno di 2 punti o lunghezza zero)"));
        }
        // lisciatura della quota su finestra +-3 punti
        let sm: Vec<f64> = (0..ele.len())
            .map(|i| {
                let a = i.saturating_sub(3);
                let b = (i + 4).min(ele.len());
                ele[a..b].iter().sum::<f64>() / (b - a) as f64
            })
            .collect();
        let (mut min_lat, mut max_lat) = (f64::MAX, f64::MIN);
        let (mut min_lon, mut max_lon) = (f64::MAX, f64::MIN);
        for (&la, &lo) in lat.iter().zip(lon.iter()) {
            min_lat = min_lat.min(la);
            max_lat = max_lat.max(la);
            min_lon = min_lon.min(lo);
            max_lon = max_lon.max(lo);
        }
        Ok(Self {
            cum,
            ele: sm,
            lat,
            lon,
            bbox: (min_lat, max_lat, min_lon, max_lon),
        })
    }

    pub fn total(&self) -> f64 {
        *self.cum.last().unwrap()
    }

    pub fn ele_at(&self, d: f64) -> f64 {
        let d = d.clamp(0.0, self.total());
        let i = self
            .cum
            .partition_point(|&c| c <= d)
            .saturating_sub(1)
            .min(self.cum.len() - 2);
        let seg = self.cum[i + 1] - self.cum[i];
        let t = if seg > 0.0 {
            (d - self.cum[i]) / seg
        } else {
            0.0
        };
        self.ele[i] + (self.ele[i + 1] - self.ele[i]) * t
    }

    /// Pendenza (%) su finestra di +-25 m, limitata a +-20%.
    pub fn grade_at(&self, d: f64) -> f64 {
        let w = 25.0;
        ((self.ele_at(d + w) - self.ele_at(d - w)) / (2.0 * w) * 100.0).clamp(-20.0, 20.0)
    }

    /// Dislivello positivo totale (D+), in metri.
    pub fn ascent(&self) -> f64 {
        self.ele.windows(2).map(|w| (w[1] - w[0]).max(0.0)).sum()
    }
    pub fn lat_lon_at(&self, d: f64) -> (f64, f64) {
        let d = d.clamp(0.0, self.total());
        let i = self
            .cum
            .partition_point(|&c| c <= d)
            .saturating_sub(1)
            .min(self.cum.len() - 2);
        let seg = self.cum[i + 1] - self.cum[i];
        let t = if seg > 0.0 {
            (d - self.cum[i]) / seg
        } else {
            0.0
        };
        let la = self.lat[i] + (self.lat[i + 1] - self.lat[i]) * t;
        let lo = self.lon[i] + (self.lon[i + 1] - self.lon[i]) * t;
        (la, lo)
    }
    /// Posizione normalizzata [0,1]^2 (nord in alto) alla distanza `d`.
    /// Se la bbox e' degenere (punti coincidenti) ritorna il centro.
    pub fn norm_at(&self, d: f64) -> [f32; 2] {
        let d = d.clamp(0.0, self.total());
        let i = self
            .cum
            .partition_point(|&c| c <= d)
            .saturating_sub(1)
            .min(self.cum.len() - 2);
        let seg = self.cum[i + 1] - self.cum[i];
        let t = if seg > 0.0 {
            (d - self.cum[i]) / seg
        } else {
            0.0
        };
        let la = self.lat[i] + (self.lat[i + 1] - self.lat[i]) * t;
        let lo = self.lon[i] + (self.lon[i + 1] - self.lon[i]) * t;
        let (min_lat, max_lat, min_lon, max_lon) = self.bbox;
        let dlat = (max_lat - min_lat).max(1e-9);
        let dlon = (max_lon - min_lon).max(1e-9);
        // nord in alto -> y = 1 - frazione_lat
        let x = ((lo - min_lon) / dlon) as f32;
        let y = 1.0 - ((la - min_lat) / dlat) as f32;
        [x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)]
    }

    /// Traccia normalizzata campionata in `n` punti (per le miniature).
    pub fn trace_norm(&self, n: usize) -> Vec<[f32; 2]> {
        let n = n.max(2);
        let total = self.total();
        (0..n)
            .map(|i| self.norm_at(total * i as f64 / (n - 1) as f64))
            .collect()
    }

    /// Profilo altimetrico normalizzato in [0,1] campionato in `n` punti.
    pub fn profile_norm(&self, n: usize) -> Vec<f32> {
        let n = n.max(2);
        let total = self.total();
        let samples: Vec<f64> = (0..n)
            .map(|i| self.ele_at(total * i as f64 / (n - 1) as f64))
            .collect();
        let (mn, mx) = samples
            .iter()
            .fold((f64::MAX, f64::MIN), |(a, b), &e| (a.min(e), b.max(e)));
        let span = (mx - mn).max(1e-9);
        samples.iter().map(|&e| ((e - mn) / span) as f32).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(total: f64, n: usize) -> Route {
        // percorso rettilineo: lat aumenta linearmente, quota a dente di sega
        let cum: Vec<f64> = (0..n).map(|i| total * i as f64 / (n - 1) as f64).collect();
        let ele: Vec<f64> = (0..n).map(|i| ((i as f64) * 0.5).sin() * 100.0).collect();
        let lat: Vec<f64> = (0..n).map(|i| 45.0 + 0.001 * i as f64).collect();
        let lon: Vec<f64> = (0..n).map(|i| 9.0 + 0.001 * i as f64).collect();
        let bbox = (
            lat.iter().cloned().fold(f64::MAX, f64::min),
            lat.iter().cloned().fold(f64::MIN, f64::max),
            lon.iter().cloned().fold(f64::MAX, f64::min),
            lon.iter().cloned().fold(f64::MIN, f64::max),
        );
        Route {
            cum,
            ele,
            lat,
            lon,
            bbox,
        }
    }

    #[test]
    fn total_e_ele() {
        let r = fake(1000.0, 101);
        assert!((r.total() - 1000.0).abs() < 1e-9);
        assert!(r.ele_at(0.0).is_finite());
        assert!(r.ele_at(1000.0).is_finite());
        assert!(r.ele_at(-5.0).is_finite());
        assert!(r.ele_at(5000.0).is_finite());
    }

    #[test]
    fn grade_limitato() {
        let r = fake(1000.0, 101);
        let g = r.grade_at(500.0);
        assert!(g >= -20.0 && g <= 20.0, "{g}");
    }

    #[test]
    fn ascent_non_negativo() {
        let r = fake(1000.0, 101);
        assert!(r.ascent() >= 0.0);
    }

    #[test]
    fn norm_at_estremi_e_centro() {
        let r = fake(1000.0, 101);
        let a = r.norm_at(0.0);
        let b = r.norm_at(1000.0);
        let c = r.norm_at(500.0);
        // lat cresce -> y decresce
        assert!(a[1] > c[1] && c[1] > b[1], "{a:?} {c:?} {b:?}");
        // x cresce con la longitudine
        assert!(a[0] < c[0] && c[0] < b[0]);
        for v in [a, b, c] {
            assert!(v[0] >= 0.0 && v[0] <= 1.0);
            assert!(v[1] >= 0.0 && v[1] <= 1.0);
        }
    }

    #[test]
    fn trace_e_profile_normalizzati() {
        let r = fake(1000.0, 101);
        let t = r.trace_norm(10);
        assert_eq!(t.len(), 10);
        for p in &t {
            assert!(p[0] >= 0.0 && p[0] <= 1.0);
            assert!(p[1] >= 0.0 && p[1] <= 1.0);
        }
        let pr = r.profile_norm(20);
        assert_eq!(pr.len(), 20);
        assert!(pr.iter().all(|&v| (0.0..=1.0).contains(&v)));
        // almeno un 0 e un 1 (min/max)
        let mn = pr.iter().cloned().fold(f32::MAX, f32::min);
        let mx = pr.iter().cloned().fold(f32::MIN, f32::max);
        assert!((mn - 0.0).abs() < 1e-6);
        assert!((mx - 1.0).abs() < 1e-6);
    }

    #[test]
    fn bbox_degenere_non_panica() {
        // tutti i punti coincidenti -> bbox degenere
        let cum = vec![0.0, 100.0];
        let ele = vec![10.0, 10.0];
        let lat = vec![45.0, 45.0];
        let lon = vec![9.0, 9.0];
        let r = Route {
            cum,
            ele,
            lat,
            lon,
            bbox: (45.0, 45.0, 9.0, 9.0),
        };
        let p = r.norm_at(50.0);
        assert!(p[0].is_finite() && p[1].is_finite());
        let t = r.trace_norm(5);
        assert!(t.iter().all(|p| p[0].is_finite() && p[1].is_finite()));
    }
}
