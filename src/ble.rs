// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Backend Bluetooth LE: rullo FTMS, sensore di cadenza (CSC), fascia cardio (HR).

use crate::model::*;
use anyhow::{anyhow, Result};
use btleplug::api::{
    Central, Characteristic, Manager as _, Peripheral as _, PeripheralProperties, ScanFilter,
    WriteType,
};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures::StreamExt;
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc,
    },
    time::{Duration, Instant},
};
use tokio::sync::{
    mpsc::{unbounded_channel, UnboundedSender},
    Mutex as AsyncMutex,
};
use uuid::Uuid;

const fn u16u(x: u16) -> Uuid {
    Uuid::from_u128(0x0000_0000_0000_1000_8000_0080_5f9b_34fb | ((x as u128) << 96))
}

const FTMS_SVC: Uuid = u16u(0x1826);
const HR_SVC: Uuid = u16u(0x180D);
const CSC_SVC: Uuid = u16u(0x1816);
const INDOOR_BIKE_DATA: Uuid = u16u(0x2AD2);
const FTMS_CONTROL: Uuid = u16u(0x2AD9);
const HR_MEAS: Uuid = u16u(0x2A37);
const CSC_MEAS: Uuid = u16u(0x2A5B);

// ---------------------------------------------------------------- Parser

struct Rd<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> Rd<'a> {
    fn new(b: &'a [u8]) -> Self {
        Self { b, i: 0 }
    }
    fn u8(&mut self) -> Option<u8> {
        let v = *self.b.get(self.i)?;
        self.i += 1;
        Some(v)
    }
    fn u16(&mut self) -> Option<u16> {
        let l = self.u8()? as u16;
        let h = self.u8()? as u16;
        Some(l | (h << 8))
    }
    fn i16(&mut self) -> Option<i16> {
        self.u16().map(|v| v as i16)
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        if self.i + n > self.b.len() {
            None
        } else {
            self.i += n;
            Some(())
        }
    }
}

/// Indoor Bike Data (0x2AD2): aggiorna solo i campi presenti.
pub fn parse_ibd(d: &[u8], o: &mut Live) -> Option<()> {
    let mut r = Rd::new(d);
    let flags = r.u16()?;
    if flags & 1 == 0 {
        o.speed_kmh = r.u16()? as f64 * 0.01;
    }
    if flags & (1 << 1) != 0 {
        r.skip(2)?;
    }
    if flags & (1 << 2) != 0 {
        o.cadence_rpm = r.u16()? as f64 * 0.5;
    }
    if flags & (1 << 3) != 0 {
        r.skip(2)?;
    }
    if flags & (1 << 4) != 0 {
        r.skip(3)?;
    }
    if flags & (1 << 5) != 0 {
        r.skip(2)?;
    }
    if flags & (1 << 6) != 0 {
        o.power_w = r.i16()?;
    }
    if flags & (1 << 7) != 0 {
        r.skip(2)?;
    }
    if flags & (1 << 8) != 0 {
        r.skip(5)?;
    }
    if flags & (1 << 9) != 0 {
        let hr = r.u8()?;
        if hr > 0 {
            o.hr_bpm = hr;
        }
    }
    Some(())
}

/// Heart Rate Measurement (0x2A37).
pub fn parse_hr(d: &[u8]) -> Option<u8> {
    let mut r = Rd::new(d);
    let flags = r.u8()?;
    let v = if flags & 1 == 0 {
        r.u8()? as u16
    } else {
        r.u16()?
    };
    if v == 0 || v > 255 {
        None
    } else {
        Some(v as u8)
    }
}

/// CSC Measurement (0x2A5B): ritorna (giri pedivella cumulativi, istante 1/1024 s).
pub fn parse_csc_crank(d: &[u8]) -> Option<(u16, u16)> {
    let mut r = Rd::new(d);
    let flags = r.u8()?;
    if flags & 1 != 0 {
        r.skip(6)?; // ruota: u32 giri + u16 tempo
    }
    if flags & 2 == 0 {
        return None;
    }
    let revs = r.u16()?;
    let time = r.u16()?;
    Some((revs, time))
}

/// "Set Indoor Bike Simulation Parameters" (opcode 0x11).
pub fn sim_params(grade_percent: f64) -> [u8; 7] {
    let wind: i16 = 0; // 0.001 m/s
    let grade = (grade_percent * 100.0).round() as i16; // 0.01 %
    let crr: u8 = 40; // 0.0001 -> 0.004
    let cw: u8 = 51; // 0.01 kg/m -> 0.51
    let w = wind.to_le_bytes();
    let g = grade.to_le_bytes();
    [0x11, w[0], w[1], g[0], g[1], crr, cw]
}

/// "Set Target Power" (opcode 0x05): potenza obiettivo in W (modalita' ERG).
pub fn target_power(watts: f64) -> [u8; 3] {
    let w = watts.round().clamp(0.0, 4000.0) as i16;
    let b = w.to_le_bytes();
    [0x05, b[0], b[1]]
}

// ---------------------------------------------------------------- Worker

struct Link {
    p: Peripheral,
    ctrl: Option<Characteristic>,
}

#[derive(Clone)]
struct Ctx {
    hub: SharedHub,
    links: Arc<AsyncMutex<HashMap<Role, Link>>>,
    scan: Arc<AtomicBool>,
    adapter: Arc<AsyncMutex<Option<Adapter>>>,
}

impl Ctx {
    async fn adapter(&self) -> Result<Adapter> {
        let mut g = self.adapter.lock().await;
        if let Some(a) = &*g {
            return Ok(a.clone());
        }
        let m = Manager::new().await?;
        let a = m
            .adapters()
            .await?
            .into_iter()
            .next()
            .ok_or_else(|| anyhow!("nessun adattatore Bluetooth"))?;
        *g = Some(a.clone());
        Ok(a)
    }

    fn status(&self, s: impl Into<String>) {
        self.hub.lock().unwrap().ble_status = s.into();
    }
}

/// Avvia il worker BLE in un thread dedicato e ritorna il canale dei comandi.
pub fn spawn(hub: SharedHub) -> UnboundedSender<Cmd> {
    let (tx, mut rx) = unbounded_channel::<Cmd>();
    std::thread::spawn(move || {
        let rt = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .expect("runtime tokio");
        rt.block_on(async move {
            let ctx = Ctx {
                hub,
                links: Arc::new(AsyncMutex::new(HashMap::new())),
                scan: Arc::new(AtomicBool::new(false)),
                adapter: Arc::new(AsyncMutex::new(None)),
            };
            while let Some(cmd) = rx.recv().await {
                handle(&ctx, cmd).await;
            }
        });
    });
    tx
}

async fn handle(ctx: &Ctx, cmd: Cmd) {
    match cmd {
        Cmd::Scan(true) => start_scan(ctx).await,
        Cmd::Scan(false) => ctx.scan.store(false, SeqCst),
        Cmd::Connect(role, dev) => {
            if dev.transport != Transport::Ble {
                return;
            }
            let c = ctx.clone();
            c.hub.lock().unwrap().set_state(role, LinkState::Connecting);
            tokio::spawn(async move {
                if let Err(e) = connect(&c, role, dev).await {
                    c.hub
                        .lock()
                        .unwrap()
                        .set_state(role, LinkState::Failed(e.to_string()));
                }
            });
        }
        Cmd::Disconnect(role) => disconnect(ctx, role).await,
        Cmd::Grade(g) => control_write(ctx, &sim_params(g), "pendenza").await,
        Cmd::TargetPower(w) => control_write(ctx, &target_power(w), "potenza").await,
    }
}

/// Scrive sul Control Point FTMS del rullo collegato.
async fn control_write(ctx: &Ctx, data: &[u8], what: &str) {
    let links = ctx.links.lock().await;
    if let Some(Link { p, ctrl: Some(c) }) = links.get(&Role::Trainer) {
        if let Err(e) = p.write(c, data, WriteType::WithResponse).await {
            ctx.status(format!("Bluetooth: errore invio {what} ({e})"));
        }
    }
}

fn collect(c: &Ctx, p: &Peripheral, props: &PeripheralProperties) {
    let id = p.id().to_string();
    let name = props
        .local_name
        .clone()
        .unwrap_or_else(|| format!("Dispositivo BLE {}", id.rsplit('/').next().unwrap_or(&id)));
    let mut h = c.hub.lock().unwrap();
    for s in &props.services {
        let role = if *s == FTMS_SVC {
            Role::Trainer
        } else if *s == HR_SVC {
            Role::HeartRate
        } else if *s == CSC_SVC {
            Role::Cadence
        } else {
            continue;
        };
        h.add_found(Found {
            role,
            dev: DeviceRef {
                transport: Transport::Ble,
                id: id.clone(),
                name: name.clone(),
            },
            signal: props.rssi,
        });
    }
}

async fn start_scan(ctx: &Ctx) {
    if ctx.scan.swap(true, SeqCst) {
        return;
    }
    let ad = match ctx.adapter().await {
        Ok(a) => a,
        Err(e) => {
            ctx.scan.store(false, SeqCst);
            ctx.status(format!("Bluetooth: {e}"));
            return;
        }
    };
    let filter = ScanFilter {
        services: vec![FTMS_SVC, HR_SVC, CSC_SVC],
    };
    if let Err(e) = ad.start_scan(filter).await {
        ctx.scan.store(false, SeqCst);
        ctx.status(format!("Bluetooth: scansione non avviata ({e})"));
        return;
    }
    ctx.status("Bluetooth: ricerca in corso...");
    let c = ctx.clone();
    tokio::spawn(async move {
        while c.scan.load(SeqCst) {
            if let Ok(list) = ad.peripherals().await {
                for p in list {
                    if let Ok(Some(props)) = p.properties().await {
                        collect(&c, &p, &props);
                    }
                }
            }
            tokio::time::sleep(Duration::from_millis(1000)).await;
        }
        let _ = ad.stop_scan().await;
        c.status("Bluetooth: ricerca ferma");
    });
}

async fn find_peripheral(ctx: &Ctx, ad: &Adapter, id: &str) -> Result<Peripheral> {
    for attempt in 0..2 {
        for p in ad.peripherals().await? {
            if p.id().to_string() == id {
                return Ok(p);
            }
        }
        if attempt == 0 {
            // dispositivo non ancora visto: breve scansione dedicata
            let already = ctx.scan.load(SeqCst);
            if !already {
                ad.start_scan(ScanFilter::default()).await?;
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
            if !already && !ctx.scan.load(SeqCst) {
                let _ = ad.stop_scan().await;
            }
        }
    }
    Err(anyhow!("dispositivo non trovato (accendilo e riprova)"))
}

async fn connect(ctx: &Ctx, role: Role, dev: DeviceRef) -> Result<()> {
    let ad = ctx.adapter().await?;
    let p = find_peripheral(ctx, &ad, &dev.id).await?;
    tokio::time::timeout(Duration::from_secs(15), p.connect())
        .await
        .map_err(|_| anyhow!("timeout di connessione"))??;
    p.discover_services().await?;
    let chars = p.characteristics();
    let find = |u: Uuid| chars.iter().find(|c| c.uuid == u).cloned();

    let mut ctrl = None;
    match role {
        Role::Trainer => {
            let d = find(INDOOR_BIKE_DATA)
                .ok_or_else(|| anyhow!("non e' un rullo FTMS (manca Indoor Bike Data)"))?;
            let c = find(FTMS_CONTROL).ok_or_else(|| anyhow!("Control Point FTMS assente"))?;
            p.subscribe(&c).await?;
            p.subscribe(&d).await?;
            ctrl = Some(c);
        }
        Role::HeartRate => {
            let c = find(HR_MEAS).ok_or_else(|| {
                anyhow!("non e' una fascia cardio (manca Heart Rate Measurement)")
            })?;
            p.subscribe(&c).await?;
        }
        Role::Cadence => {
            let c = find(CSC_MEAS)
                .ok_or_else(|| anyhow!("non e' un sensore di cadenza (manca CSC Measurement)"))?;
            p.subscribe(&c).await?;
        }
    }

    let mut stream = p.notifications().await?;
    if let Some(c) = &ctrl {
        p.write(c, &[0x00], WriteType::WithResponse).await?; // Request Control
        p.write(c, &[0x07], WriteType::WithResponse).await?; // Start/Resume
    }
    ctx.links.lock().await.insert(role, Link { p, ctrl });
    ctx.hub
        .lock()
        .unwrap()
        .set_state(role, LinkState::Connected);

    let hub = ctx.hub.clone();
    let links = ctx.links.clone();
    tokio::spawn(async move {
        let mut calc = CadenceCalc::default();
        while let Some(n) = stream.next().await {
            let mut h = hub.lock().unwrap();
            if role == Role::Trainer && n.uuid == INDOOR_BIKE_DATA {
                let mut l = h.trainer;
                if parse_ibd(&n.value, &mut l).is_some() {
                    h.trainer = l;
                }
            } else if role == Role::HeartRate && n.uuid == HR_MEAS {
                if let Some(hr) = parse_hr(&n.value) {
                    h.hr = Some((hr, Instant::now()));
                }
            } else if role == Role::Cadence && n.uuid == CSC_MEAS {
                if let Some((revs, time)) = parse_csc_crank(&n.value) {
                    let rpm = calc.update(revs, time, Instant::now());
                    h.cad = Some((rpm, Instant::now()));
                }
            }
        }
        // flusso terminato: se non e' una disconnessione voluta, la connessione e' persa
        if links.lock().await.remove(&role).is_some() {
            hub.lock()
                .unwrap()
                .set_state(role, LinkState::Failed("connessione persa".into()));
        }
    });
    Ok(())
}

async fn disconnect(ctx: &Ctx, role: Role) {
    let link = ctx.links.lock().await.remove(&role);
    if let Some(l) = link {
        if let Some(c) = &l.ctrl {
            let _ = l.p.write(c, &[0x08, 0x01], WriteType::WithResponse).await; // Stop
        }
        let _ = l.p.disconnect().await;
        ctx.hub.lock().unwrap().set_state(role, LinkState::Idle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uuid_16bit() {
        assert_eq!(FTMS_SVC.to_string(), "00001826-0000-1000-8000-00805f9b34fb");
        assert_eq!(HR_MEAS.to_string(), "00002a37-0000-1000-8000-00805f9b34fb");
    }

    #[test]
    fn ibd_potenza_velocita_cadenza() {
        // flags: bit2 cadenza, bit6 potenza (bit0 = 0 -> velocita' presente)
        let flags: u16 = (1 << 2) | (1 << 6);
        let mut d = flags.to_le_bytes().to_vec();
        d.extend_from_slice(&3000u16.to_le_bytes()); // 30.00 km/h
        d.extend_from_slice(&180u16.to_le_bytes()); // 90 rpm
        d.extend_from_slice(&250i16.to_le_bytes()); // 250 W
        let mut l = Live::default();
        assert!(parse_ibd(&d, &mut l).is_some());
        assert!((l.speed_kmh - 30.0).abs() < 1e-9);
        assert_eq!(l.cadence_rpm, 90.0);
        assert_eq!(l.power_w, 250);
        // pacchetto troncato: nessun aggiornamento parziale garantito, ma niente panic
        assert!(parse_ibd(&d[..4], &mut l).is_none());
    }

    #[test]
    fn hr_u8_e_u16() {
        assert_eq!(parse_hr(&[0x00, 142]), Some(142));
        assert_eq!(parse_hr(&[0x01, 0x90, 0x00]), Some(144));
        assert_eq!(parse_hr(&[0x00, 0]), None);
        assert_eq!(parse_hr(&[]), None);
    }

    #[test]
    fn csc_solo_pedivella_e_con_ruota() {
        // solo crank: flags=2, revs=10, time=2048
        let d = [2u8, 10, 0, 0x00, 0x08];
        assert_eq!(parse_csc_crank(&d), Some((10, 2048)));
        // ruota + crank: flags=3, 6 byte ruota, poi crank
        let d = [3u8, 1, 0, 0, 0, 5, 0, 7, 0, 0x00, 0x04];
        assert_eq!(parse_csc_crank(&d), Some((7, 1024)));
        // solo ruota: nessuna cadenza
        let d = [1u8, 1, 0, 0, 0, 5, 0];
        assert_eq!(parse_csc_crank(&d), None);
    }

    #[test]
    fn potenza_ftms() {
        assert_eq!(target_power(250.0), [0x05, 0xFA, 0x00]);
        assert_eq!(target_power(-3.0), [0x05, 0, 0]);
    }

    #[test]
    fn pendenza_ftms() {
        assert_eq!(sim_params(5.0), [0x11, 0, 0, 0xF4, 0x01, 40, 51]);
        assert_eq!(sim_params(-2.5), [0x11, 0, 0, 0x06, 0xFF, 40, 51]);
    }
}
