// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Tipi condivisi tra interfaccia e backend (Bluetooth / ANT+).

use serde::{Deserialize, Serialize};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Role {
    Trainer,
    Cadence,
    HeartRate,
}

impl Role {
    pub const ALL: [Role; 3] = [Role::Trainer, Role::Cadence, Role::HeartRate];

    pub fn idx(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        match self {
            Role::Trainer => "Rullo (velocità, potenza, pendenza)",
            Role::Cadence => "Sensore di cadenza",
            Role::HeartRate => "Fascia cardio",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Transport {
    Ble,
    Ant,
}

impl Transport {
    pub fn label(self) -> &'static str {
        match self {
            Transport::Ble => "Bluetooth",
            Transport::Ant => "ANT+",
        }
    }
}

/// Riferimento a un dispositivo. `id` e' l'id BLE oppure "tipo:numero" per ANT+.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRef {
    pub transport: Transport,
    pub id: String,
    pub name: String,
}

/// Dispositivo trovato durante la scansione.
#[derive(Clone, Debug)]
pub struct Found {
    pub role: Role,
    pub dev: DeviceRef,
    pub signal: Option<i16>,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub enum LinkState {
    #[default]
    Idle,
    Connecting,
    Connected,
    Failed(String),
}

#[derive(Clone, Debug, Default)]
pub struct Slot {
    pub device: Option<DeviceRef>,
    pub state: LinkState,
}

/// Dati istantanei.
#[derive(Default, Clone, Copy, Debug)]
pub struct Live {
    pub speed_kmh: f64,
    pub power_w: i16,
    pub cadence_rpm: f64,
    pub hr_bpm: u8,
}

pub struct Hub {
    pub slots: [Slot; 3],
    pub found: Vec<Found>,
    /// Dati dal rullo (velocita', potenza, e se disponibili cadenza e cuore).
    pub trainer: Live,
    pub cad: Option<(f64, Instant)>,
    pub hr: Option<(u8, Instant)>,
    pub ble_status: String,
    pub ant_status: String,
    pub ble_ok: Option<bool>,
    pub ant_ok: Option<bool>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct User {
    pub name: String,
    pub ftp: u16,
    pub weight: f32,
    pub units: String, // "Metric" o "Imperial"
}

impl Default for User {
    fn default() -> Self {
        Self {
            name: "Guest".into(),
            ftp: 200,
            weight: 75.0,
            units: "Metric".into(),
        }
    }
}

pub type SharedHub = Arc<Mutex<Hub>>;

impl Hub {
    pub fn new() -> SharedHub {
        Arc::new(Mutex::new(Hub {
            slots: Default::default(),
            found: Vec::new(),
            trainer: Live::default(),
            cad: None,
            hr: None,
            ble_status: String::new(),
            ant_status: String::new(),
            ble_ok: None,
            ant_ok: None,
        }))
    }

    pub fn slot(&self, r: Role) -> &Slot {
        &self.slots[r.idx()]
    }

    pub fn set_state(&mut self, r: Role, s: LinkState) {
        let connected = s == LinkState::Connected;
        self.slots[r.idx()].state = s;
        if !connected {
            match r {
                Role::Trainer => self.trainer = Live::default(),
                Role::Cadence => self.cad = None,
                Role::HeartRate => self.hr = None,
            }
        }
    }

    pub fn add_found(&mut self, f: Found) {
        if let Some(x) = self.found.iter_mut().find(|x| {
            x.role == f.role && x.dev.transport == f.dev.transport && x.dev.id == f.dev.id
        }) {
            x.signal = f.signal.or(x.signal);
            if !f.dev.name.is_empty() {
                x.dev.name = f.dev.name;
            }
        } else {
            self.found.push(f);
        }
    }

    /// Valori da mostrare: i sensori dedicati (se recenti) hanno la precedenza sul rullo.
    pub fn effective(&self, now: Instant) -> Live {
        let fresh = |t: Instant| now.duration_since(t) < Duration::from_secs(5);
        let mut l = self.trainer;
        if let Some((c, t)) = self.cad {
            if fresh(t) {
                l.cadence_rpm = c;
            }
        }
        if let Some((h, t)) = self.hr {
            if fresh(t) {
                l.hr_bpm = h;
            }
        }
        l
    }
}

#[derive(Clone, Debug)]
pub enum Cmd {
    Scan(bool),
    Connect(Role, DeviceRef),
    Disconnect(Role),
    /// Pendenza (%) in modalita' simulazione.
    Grade(f64),
    /// Potenza obiettivo (W) in modalita' ERG.
    TargetPower(f64),
}

/// Cadenza da giri cumulativi e istante dell'ultimo evento (unita' 1/1024 s),
/// come nei sensori BLE CSC e ANT+.
#[derive(Default)]
pub struct CadenceCalc {
    last: Option<(u16, u16)>,
    last_event: Option<Instant>,
    rpm: f64,
}

impl CadenceCalc {
    pub fn update(&mut self, revs: u16, time: u16, now: Instant) -> f64 {
        match self.last {
            None => {
                self.last = Some((revs, time));
                self.last_event = Some(now);
            }
            Some((pr, pt)) => {
                if time == pt {
                    let stale = self
                        .last_event
                        .is_none_or(|t| now.duration_since(t) > Duration::from_secs(3));
                    if stale {
                        self.rpm = 0.0;
                    }
                } else {
                    let dt = time.wrapping_sub(pt) as f64 / 1024.0;
                    let dr = revs.wrapping_sub(pr) as f64;
                    self.rpm = (dr / dt * 60.0).clamp(0.0, 250.0);
                    self.last = Some((revs, time));
                    self.last_event = Some(now);
                }
            }
        }
        self.rpm
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cadenza_base_e_stallo() {
        let t0 = Instant::now();
        let mut c = CadenceCalc::default();
        assert_eq!(c.update(100, 1000, t0), 0.0);
        // 1 giro in 1 s -> 60 rpm
        assert!((c.update(101, 2024, t0 + Duration::from_secs(1)) - 60.0).abs() < 1e-9);
        // nessun nuovo evento: mantiene il valore
        assert!((c.update(101, 2024, t0 + Duration::from_secs(2)) - 60.0).abs() < 1e-9);
        // dopo oltre 3 s senza eventi: zero
        assert_eq!(c.update(101, 2024, t0 + Duration::from_secs(5)), 0.0);
    }

    #[test]
    fn cadenza_overflow_contatori() {
        let t0 = Instant::now();
        let mut c = CadenceCalc::default();
        c.update(65535, 65000, t0);
        // 2 giri in 1024 ticks attraverso il wrap di entrambi i contatori
        let r = c.update(1, 488, t0 + Duration::from_secs(1));
        assert!((r - 120.0).abs() < 1e-9, "{r}");
    }

    #[test]
    fn found_senza_duplicati_e_effective() {
        let hub = Hub::new();
        let mut h = hub.lock().unwrap();
        let d = DeviceRef {
            transport: Transport::Ble,
            id: "x".into(),
            name: "A".into(),
        };
        h.add_found(Found {
            role: Role::Trainer,
            dev: d.clone(),
            signal: Some(-60),
        });
        h.add_found(Found {
            role: Role::Trainer,
            dev: d,
            signal: Some(-50),
        });
        assert_eq!(h.found.len(), 1);
        assert_eq!(h.found[0].signal, Some(-50));

        let now = Instant::now();
        h.trainer.cadence_rpm = 70.0;
        h.trainer.hr_bpm = 100;
        h.cad = Some((90.0, now));
        h.hr = Some((150, now - Duration::from_secs(10))); // vecchio: ignorato
        let l = h.effective(now);
        assert_eq!(l.cadence_rpm, 90.0);
        assert_eq!(l.hr_bpm, 100);
    }
}
