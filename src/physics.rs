// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

/// Rullo virtuale: calcola la velocità da potenza e pendenza, senza hardware.
pub struct VirtualTrainer {
    pub v: f64, // m/s
}

const MASS: f64 = 80.0; // ciclista + bici (kg)
const G: f64 = 9.81;
const CRR: f64 = 0.004;
const CDA: f64 = 0.35; // m^2
const RHO: f64 = 1.226; // kg/m^3

impl VirtualTrainer {
    pub fn new() -> Self {
        Self { v: 0.0 }
    }

    pub fn reset(&mut self) {
        self.v = 0.0;
    }

    /// Avanza la simulazione di `dt` secondi e ritorna la velocità (m/s).
    pub fn step(&mut self, power_w: f64, grade_percent: f64, dt: f64) -> f64 {
        let theta = (grade_percent / 100.0).atan();
        let n = ((dt / 0.02).ceil() as usize).max(1);
        let h = dt / n as f64;
        for _ in 0..n {
            let drive = power_w / self.v.max(1.0);
            let resist =
                MASS * G * (theta.sin() + CRR * theta.cos()) + 0.5 * RHO * CDA * self.v * self.v;
            self.v = (self.v + (drive - resist) / MASS * h).max(0.0);
        }
        self.v
    }
}
