// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Backend ANT+ via chiavetta USB (Garmin/Dynastream 0fcf:1008 e 0fcf:1009).
//!
//! Canali dei ruoli:  0 = rullo FE-C (tipo 17), 1 = fascia cardio (120), 2 = cadenza (122 o 121).
//! Canali di scansione (ricerca con device number jolly): 4 = FE-C, 5 = cardio, 6 = cadenza, 7 = velocita'/cadenza.

use crate::model::*;
use anyhow::{anyhow, Result};
use rusb::{Context, DeviceHandle, Direction, TransferType, UsbContext};
use std::{
    sync::mpsc::{channel, RecvTimeoutError, Sender},
    thread,
    time::{Duration, Instant},
};

const VID: u16 = 0x0fcf;
const PIDS: [u16; 2] = [0x1008, 0x1009];
const NET_KEY: [u8; 8] = [0xB9, 0xA5, 0x21, 0xFB, 0xBD, 0x72, 0xC3, 0x45]; // rete ANT+
const SCAN: [(u8, u8); 4] = [(4, 17), (5, 120), (6, 122), (7, 121)]; // (canale, device type)
const CONNECT_TIMEOUT: Duration = Duration::from_secs(25);

type Msg = (u8, Vec<u8>);

// ---------------------------------------------------------------- Protocollo

fn role_channel(r: Role) -> u8 {
    match r {
        Role::Trainer => 0,
        Role::HeartRate => 1,
        Role::Cadence => 2,
    }
}

fn role_of(t: u8) -> Option<Role> {
    match t {
        17 => Some(Role::Trainer),
        120 => Some(Role::HeartRate),
        122 | 121 => Some(Role::Cadence),
        _ => None,
    }
}

fn period(t: u8) -> u16 {
    match t {
        17 => 8192,
        120 => 8070,
        122 => 8102,
        121 => 8086,
        _ => 8192,
    }
}

fn type_name(t: u8) -> &'static str {
    match t {
        17 => "Rullo ANT+ FE-C",
        120 => "Fascia cardio ANT+",
        122 => "Sensore cadenza ANT+",
        121 => "Sensore velocita'/cadenza ANT+",
        _ => "Dispositivo ANT+",
    }
}

pub fn ant_id(t: u8, n: u16) -> String {
    format!("{t}:{n}")
}

pub fn parse_ant_id(s: &str) -> Option<(u8, u16)> {
    let (t, n) = s.split_once(':')?;
    Some((t.parse().ok()?, n.parse().ok()?))
}

/// Costruisce un messaggio ANT: SYNC, LEN, ID, DATA, CHECKSUM (XOR).
pub fn frame(id: u8, data: &[u8]) -> Vec<u8> {
    let mut m = vec![0xA4, data.len() as u8, id];
    m.extend_from_slice(data);
    let ck = m.iter().fold(0u8, |a, b| a ^ b);
    m.push(ck);
    m
}

/// Estrae dal buffer tutti i messaggi completi (id, dati).
pub fn extract(buf: &mut Vec<u8>) -> Vec<Msg> {
    let mut out = Vec::new();
    loop {
        match buf.iter().position(|&b| b == 0xA4) {
            None => {
                buf.clear();
                break;
            }
            Some(p) => {
                buf.drain(..p);
            }
        }
        if buf.len() < 4 {
            break;
        }
        let len = buf[1] as usize;
        let total = len + 4;
        if buf.len() < total {
            break;
        }
        let ck = buf[..total - 1].iter().fold(0u8, |a, b| a ^ b);
        if ck == buf[total - 1] {
            out.push((buf[2], buf[3..3 + len].to_vec()));
            buf.drain(..total);
        } else {
            buf.drain(..1);
        }
    }
    out
}

/// Aggiorna `l` da una pagina dati FE-C (8 byte).
pub fn parse_fec(p: &[u8], l: &mut Live) {
    if p.len() < 8 {
        return;
    }
    match p[0] {
        // Pagina 16: dati generali (velocita', cuore)
        0x10 => {
            let raw = u16::from_le_bytes([p[4], p[5]]);
            if raw != 0xFFFF {
                l.speed_kmh = raw as f64 * 0.001 * 3.6;
            }
            if p[6] != 0xFF && p[6] != 0 {
                l.hr_bpm = p[6];
            }
        }
        // Pagina 25: dati specifici rullo (cadenza, potenza istantanea)
        0x19 => {
            if p[2] != 0xFF {
                l.cadence_rpm = p[2] as f64;
            }
            let pw = (p[5] as u16) | (((p[6] & 0x0F) as u16) << 8);
            if pw != 0x0FFF {
                l.power_w = pw as i16;
            }
        }
        _ => {}
    }
}

/// Sensore di cadenza: ritorna (giri cumulativi, istante 1/1024 s).
pub fn parse_cadence(typ: u8, p: &[u8]) -> Option<(u16, u16)> {
    if p.len() < 8 {
        return None;
    }
    match typ {
        // Bike Cadence: byte 4-5 tempo, 6-7 giri
        122 => Some((
            u16::from_le_bytes([p[6], p[7]]),
            u16::from_le_bytes([p[4], p[5]]),
        )),
        // Speed & Cadence combinato: byte 0-1 tempo cadenza, 2-3 giri pedivella
        121 => Some((
            u16::from_le_bytes([p[2], p[3]]),
            u16::from_le_bytes([p[0], p[1]]),
        )),
        _ => None,
    }
}

/// Messaggio acknowledged (0x4F) con pagina 51 "Track Resistance" (pendenza).
/// Pendenza in unita' 0.01% con offset -200%; Crr = 0.004 (unita' 5e-5).
pub fn grade_msg(grade_percent: f64) -> [u8; 9] {
    let raw = ((grade_percent.clamp(-200.0, 200.0) + 200.0) / 0.01).round() as u16;
    [
        0,
        0x33,
        0xFF,
        0xFF,
        0xFF,
        0xFF,
        raw as u8,
        (raw >> 8) as u8,
        80,
    ]
}

/// Messaggio acknowledged (0x4F) con pagina 49 "Target Power" (modalita' ERG).
/// Potenza in unita' 0.25 W.
pub fn target_power_msg(watts: f64) -> [u8; 9] {
    let raw = (watts.clamp(0.0, 4000.0) * 4.0).round() as u16;
    [
        0,
        0x31,
        0xFF,
        0xFF,
        0xFF,
        0xFF,
        0xFF,
        raw as u8,
        (raw >> 8) as u8,
    ]
}

// ---------------------------------------------------------------- USB

struct Stick {
    h: DeviceHandle<Context>,
    ep_in: u8,
    ep_out: u8,
    rx: Vec<u8>,
    inbox: Vec<Msg>,
}

impl Stick {
    fn open() -> Result<Self> {
        let ctx = Context::new()?;
        for dev in ctx.devices()?.iter() {
            let d = dev.device_descriptor()?;
            if d.vendor_id() != VID || !PIDS.contains(&d.product_id()) {
                continue;
            }
            let cfg = dev.active_config_descriptor()?;
            let iface = cfg
                .interfaces()
                .next()
                .ok_or_else(|| anyhow!("nessuna interfaccia USB"))?;
            let num = iface.number();
            let (mut ein, mut eout) = (None, None);
            for s in iface.descriptors() {
                for e in s.endpoint_descriptors() {
                    if e.transfer_type() == TransferType::Bulk {
                        match e.direction() {
                            Direction::In if ein.is_none() => ein = Some(e.address()),
                            Direction::Out if eout.is_none() => eout = Some(e.address()),
                            _ => {}
                        }
                    }
                }
            }
            let (ep_in, ep_out) = match (ein, eout) {
                (Some(a), Some(b)) => (a, b),
                _ => return Err(anyhow!("endpoint bulk non trovati")),
            };
            let h = dev
                .open()
                .map_err(|e| anyhow!("apertura USB fallita ({e}): controlla la regola udev"))?;
            let _ = h.set_auto_detach_kernel_driver(true);
            h.claim_interface(num)?;
            return Ok(Self {
                h,
                ep_in,
                ep_out,
                rx: Vec::new(),
                inbox: Vec::new(),
            });
        }
        Err(anyhow!("chiavetta ANT+ non trovata"))
    }

    fn send(&self, id: u8, data: &[u8]) -> Result<()> {
        self.h
            .write_bulk(self.ep_out, &frame(id, data), Duration::from_secs(1))?;
        Ok(())
    }

    fn read_raw(&mut self, ms: u64) -> Result<()> {
        let mut tmp = [0u8; 64];
        match self
            .h
            .read_bulk(self.ep_in, &mut tmp, Duration::from_millis(ms))
        {
            Ok(n) => self.rx.extend_from_slice(&tmp[..n]),
            Err(rusb::Error::Timeout) => {}
            Err(e) => return Err(e.into()),
        }
        Ok(())
    }

    /// Legge dalla chiavetta e ritorna tutti i messaggi in attesa.
    fn poll(&mut self, ms: u64) -> Result<Vec<Msg>> {
        self.read_raw(ms)?;
        let mut v = std::mem::take(&mut self.inbox);
        v.extend(extract(&mut self.rx));
        Ok(v)
    }

    /// Comando di configurazione: attende la risposta (0x40) e conserva gli altri messaggi.
    fn cmd(&mut self, id: u8, data: &[u8]) -> Result<()> {
        self.send(id, data)?;
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(200) {
            self.read_raw(20)?;
            let mut code = None;
            for (mid, d) in extract(&mut self.rx) {
                if mid == 0x40 && d.len() >= 3 && d[1] == id {
                    code = Some(d[2]);
                } else {
                    self.inbox.push((mid, d));
                }
            }
            if let Some(c) = code {
                return if c == 0 {
                    Ok(())
                } else {
                    Err(anyhow!("ANT: comando 0x{id:02X} rifiutato (codice {c})"))
                };
            }
        }
        Ok(())
    }

    /// Chiude i canali e attende gli eventi EVENT_CHANNEL_CLOSED (max 2 s).
    fn close_many(&mut self, chans: &[u8]) {
        let mut pending: Vec<u8> = Vec::new();
        for &c in chans {
            if self.cmd(0x4C, &[c]).is_ok() {
                pending.push(c);
            }
        }
        let start = Instant::now();
        while !pending.is_empty() && start.elapsed() < Duration::from_secs(2) {
            if self.read_raw(30).is_err() {
                return;
            }
            for (mid, d) in extract(&mut self.rx) {
                if mid == 0x40 && d.len() >= 3 && d[1] == 1 && d[2] == 7 {
                    pending.retain(|&c| c != d[0]);
                } else {
                    self.inbox.push((mid, d));
                }
            }
        }
    }

    fn init(&mut self) -> Result<()> {
        self.send(0x4A, &[0])?; // reset
        thread::sleep(Duration::from_millis(600));
        self.poll(100)?;
        let mut key = vec![0u8];
        key.extend_from_slice(&NET_KEY);
        self.cmd(0x46, &key)?;
        Ok(())
    }
}

// ---------------------------------------------------------------- Worker

#[derive(Clone, Copy, PartialEq, Debug)]
enum ScanSt {
    Off,
    Searching,
    Resolving,
    Closing(u16, u8, u8), // dispositivo trovato, in attesa che il canale si chiuda
}

struct ScanCh {
    ch: u8,
    typ: u8,
    st: ScanSt,
    excl: Vec<(u16, u8, u8)>,
    next: usize,
}

struct RoleCh {
    typ: u8,
    started: Instant,
    seen: bool,
    calc: CadenceCalc,
}

struct Ant {
    hub: SharedHub,
    stick: Option<Stick>,
    assigned: [bool; 8],
    scan: Vec<ScanCh>,
    roles: [Option<RoleCh>; 3],
}

impl Ant {
    fn status(&self, s: impl Into<String>) {
        self.hub.lock().unwrap().ant_status = s.into();
    }

    fn ensure(&mut self) -> Result<()> {
        if self.stick.is_none() {
            let mut s = Stick::open()?;
            s.init()?;
            self.assigned = [false; 8];
            self.stick = Some(s);
            self.status("ANT+: chiavetta pronta");
        }
        Ok(())
    }

    /// Assegna (se serve) e configura un canale slave, poi lo apre.
    fn open_channel(&mut self, ch: u8, typ: u8, num: u16) -> Result<()> {
        let s = self
            .stick
            .as_mut()
            .ok_or_else(|| anyhow!("chiavetta non aperta"))?;
        if !self.assigned[ch as usize] {
            s.cmd(0x42, &[ch, 0x00, 0x00])?; // slave, rete 0
            self.assigned[ch as usize] = true;
        }
        s.cmd(0x51, &[ch, num as u8, (num >> 8) as u8, typ, 0])?;
        s.cmd(0x44, &[ch, 0])?; // niente high priority search
        s.cmd(0x63, &[ch, 0xFF])?; // ricerca low priority infinita
        let p = period(typ);
        s.cmd(0x43, &[ch, p as u8, (p >> 8) as u8])?;
        s.cmd(0x45, &[ch, 57])?; // 2457 MHz
        s.cmd(0x4B, &[ch])?; // apri
        Ok(())
    }

    fn start_scan(&mut self) {
        if let Err(e) = self.ensure() {
            self.status(format!("ANT+: {e}"));
            return;
        }
        let mut err = None;
        for i in 0..self.scan.len() {
            if self.scan[i].st != ScanSt::Off {
                continue;
            }
            let (ch, typ) = (self.scan[i].ch, self.scan[i].typ);
            match self.open_channel(ch, typ, 0) {
                Ok(()) => self.scan[i].st = ScanSt::Searching,
                Err(e) => err = Some(e),
            }
        }
        match err {
            Some(e) => self.status(format!("ANT+: errore ricerca ({e})")),
            None => self.status("ANT+: ricerca in corso..."),
        }
    }

    fn stop_scan(&mut self) {
        let chans: Vec<u8> = self
            .scan
            .iter()
            .filter(|s| s.st != ScanSt::Off)
            .map(|s| s.ch)
            .collect();
        if chans.is_empty() {
            return;
        }
        if let Some(s) = self.stick.as_mut() {
            s.close_many(&chans);
        }
        for sc in &mut self.scan {
            sc.st = ScanSt::Off;
        }
        self.status("ANT+: ricerca ferma");
    }

    fn connect(&mut self, role: Role, dev: DeviceRef) {
        let fail = |a: &Ant, msg: String| {
            a.hub
                .lock()
                .unwrap()
                .set_state(role, LinkState::Failed(msg))
        };
        let Some((typ, num)) = parse_ant_id(&dev.id) else {
            return fail(self, "id ANT+ non valido".into());
        };
        if role_of(typ) != Some(role) {
            return fail(self, "tipo di dispositivo non adatto al ruolo".into());
        }
        if let Err(e) = self.ensure() {
            self.status(format!("ANT+: {e}"));
            return fail(self, e.to_string());
        }
        self.hub
            .lock()
            .unwrap()
            .set_state(role, LinkState::Connecting);
        let ch = role_channel(role);
        if self.roles[role.idx()].take().is_some() {
            self.stick.as_mut().unwrap().close_many(&[ch]);
        }
        match self.open_channel(ch, typ, num) {
            Ok(()) => {
                self.roles[role.idx()] = Some(RoleCh {
                    typ,
                    started: Instant::now(),
                    seen: false,
                    calc: CadenceCalc::default(),
                });
            }
            Err(e) => fail(self, e.to_string()),
        }
    }

    fn disconnect(&mut self, role: Role) {
        if self.roles[role.idx()].take().is_some() {
            if let Some(s) = self.stick.as_mut() {
                s.close_many(&[role_channel(role)]);
            }
            self.hub.lock().unwrap().set_state(role, LinkState::Idle);
        }
    }

    /// Invia una pagina di controllo al rullo FE-C, se collegato.
    fn trainer_control(&mut self, msg: [u8; 9], what: &str) {
        if self.roles[Role::Trainer.idx()].is_none() {
            return;
        }
        let connected = self.hub.lock().unwrap().slot(Role::Trainer).state == LinkState::Connected;
        if !connected {
            return;
        }
        if let Some(s) = self.stick.as_ref() {
            if let Err(e) = s.send(0x4F, &msg) {
                self.status(format!("ANT+: errore invio {what} ({e})"));
            }
        }
    }

    fn grade(&mut self, g: f64) {
        self.trainer_control(grade_msg(g), "pendenza");
    }

    fn target_power(&mut self, w: f64) {
        self.trainer_control(target_power_msg(w), "potenza");
    }

    fn handle(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Scan(true) => self.start_scan(),
            Cmd::Scan(false) => self.stop_scan(),
            Cmd::Connect(role, dev) => {
                if dev.transport == Transport::Ant {
                    self.connect(role, dev);
                }
            }
            Cmd::Disconnect(role) => self.disconnect(role),
            Cmd::Grade(g) => self.grade(g),
            Cmd::TargetPower(w) => self.target_power(w),
        }
    }

    fn dispatch(&mut self, id: u8, d: &[u8]) {
        match id {
            0x4E | 0x4F if d.len() >= 9 => self.on_broadcast(d[0], &d[1..9]),
            0x51 if d.len() >= 5 => {
                self.on_channel_id(d[0], u16::from_le_bytes([d[1], d[2]]), d[3], d[4])
            }
            0x40 if d.len() >= 3 && d[1] == 1 => self.on_event(d[0], d[2]),
            _ => {}
        }
    }

    fn on_broadcast(&mut self, ch: u8, p: &[u8]) {
        // canali di scansione: primo segnale -> chiedo il channel ID
        if let Some(sc) = self.scan.iter_mut().find(|s| s.ch == ch) {
            if sc.st == ScanSt::Searching {
                sc.st = ScanSt::Resolving;
                if let Some(s) = self.stick.as_ref() {
                    let _ = s.send(0x4D, &[ch, 0x51]);
                }
            }
            return;
        }
        let Some(role) = Role::ALL.into_iter().find(|r| role_channel(*r) == ch) else {
            return;
        };
        let Some(rc) = self.roles[role.idx()].as_mut() else {
            return;
        };
        rc.seen = true;
        let now = Instant::now();
        let mut h = self.hub.lock().unwrap();
        if h.slot(role).state == LinkState::Connecting {
            h.set_state(role, LinkState::Connected);
        }
        match role {
            Role::Trainer => {
                let mut l = h.trainer;
                parse_fec(p, &mut l);
                h.trainer = l;
            }
            Role::HeartRate => {
                if p[7] > 0 {
                    h.hr = Some((p[7], now));
                }
            }
            Role::Cadence => {
                if let Some((revs, time)) = parse_cadence(rc.typ, p) {
                    let rpm = rc.calc.update(revs, time, now);
                    h.cad = Some((rpm, now));
                }
            }
        }
    }

    fn on_channel_id(&mut self, ch: u8, num: u16, typ: u8, trans: u8) {
        let Some(sc) = self.scan.iter_mut().find(|s| s.ch == ch) else {
            return;
        };
        if sc.st != ScanSt::Resolving {
            return;
        }
        if num == 0 {
            sc.st = ScanSt::Searching;
            return;
        }
        if let Some(role) = role_of(typ) {
            self.hub.lock().unwrap().add_found(Found {
                role,
                dev: DeviceRef {
                    transport: Transport::Ant,
                    id: ant_id(typ, num),
                    name: format!("{} {}", type_name(typ), num),
                },
                signal: None,
            });
        }
        // chiudo il canale per aggiungere il dispositivo alla lista di esclusione e continuare a cercare
        sc.st = ScanSt::Closing(num, typ, trans);
        if let Some(s) = self.stick.as_mut() {
            let _ = s.cmd(0x4C, &[ch]);
        }
    }

    fn on_event(&mut self, ch: u8, code: u8) {
        match code {
            // EVENT_CHANNEL_CLOSED
            7 => {
                let Some(sc) = self.scan.iter_mut().find(|s| s.ch == ch) else {
                    return;
                };
                let ScanSt::Closing(num, typ, trans) = sc.st else {
                    return;
                };
                let idx = sc.next % 4;
                if idx < sc.excl.len() {
                    sc.excl[idx] = (num, typ, trans);
                } else {
                    sc.excl.push((num, typ, trans));
                }
                sc.next += 1;
                let size = sc.excl.len() as u8;
                sc.st = ScanSt::Searching;
                if let Some(s) = self.stick.as_mut() {
                    let r = s
                        .cmd(
                            0x59,
                            &[ch, num as u8, (num >> 8) as u8, typ, trans, idx as u8],
                        )
                        .and_then(|_| s.cmd(0x5A, &[ch, size, 1]))
                        .and_then(|_| s.cmd(0x4B, &[ch]));
                    if let Err(e) = r {
                        sc.st = ScanSt::Off;
                        self.hub.lock().unwrap().ant_status = format!("ANT+: errore ricerca ({e})");
                    }
                }
            }
            // EVENT_RX_FAIL_GO_TO_SEARCH: segnale del dispositivo perso
            8 => {
                if let Some(role) = Role::ALL.into_iter().find(|r| role_channel(*r) == ch) {
                    if self.roles[role.idx()].is_some() {
                        self.hub
                            .lock()
                            .unwrap()
                            .set_state(role, LinkState::Connecting);
                    }
                }
            }
            _ => {}
        }
    }

    fn check_timeouts(&mut self) {
        for role in Role::ALL {
            if let Some(rc) = &self.roles[role.idx()] {
                if !rc.seen && rc.started.elapsed() > CONNECT_TIMEOUT {
                    let mut h = self.hub.lock().unwrap();
                    if h.slot(role).state == LinkState::Connecting {
                        h.set_state(role, LinkState::Failed("dispositivo non trovato".into()));
                    }
                }
            }
        }
    }

    fn lost(&mut self, e: anyhow::Error) {
        self.status(format!("ANT+: chiavetta persa ({e})"));
        self.stick = None;
        self.assigned = [false; 8];
        for sc in &mut self.scan {
            sc.st = ScanSt::Off;
        }
        for role in Role::ALL {
            if self.roles[role.idx()].take().is_some() {
                self.hub
                    .lock()
                    .unwrap()
                    .set_state(role, LinkState::Failed("chiavetta ANT+ persa".into()));
            }
        }
    }
}

/// Avvia il worker ANT+ in un thread e ritorna il canale dei comandi.
pub fn spawn(hub: SharedHub) -> Sender<Cmd> {
    let (tx, rx) = channel::<Cmd>();
    thread::spawn(move || {
        let mut a = Ant {
            hub,
            stick: None,
            assigned: [false; 8],
            scan: SCAN
                .iter()
                .map(|&(ch, typ)| ScanCh {
                    ch,
                    typ,
                    st: ScanSt::Off,
                    excl: Vec::new(),
                    next: 0,
                })
                .collect(),
            roles: [None, None, None],
        };
        loop {
            let wait = if a.stick.is_some() { 1 } else { 200 };
            match rx.recv_timeout(Duration::from_millis(wait)) {
                Ok(cmd) => a.handle(cmd),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if let Some(s) = a.stick.as_mut() {
                match s.poll(40) {
                    Ok(msgs) => {
                        for (id, d) in msgs {
                            a.dispatch(id, &d);
                        }
                        a.check_timeouts();
                    }
                    Err(e) => a.lost(e),
                }
            }
        }
    });
    tx
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_reset_noto() {
        assert_eq!(frame(0x4A, &[0]), vec![0xA4, 0x01, 0x4A, 0x00, 0xEF]);
    }

    #[test]
    fn extract_con_rumore_e_messaggi_spezzati() {
        let a = frame(0x4E, &[0, 1, 2, 3, 4, 5, 6, 7, 8]);
        let b = frame(0x40, &[0, 1, 0]);
        let mut buf = vec![0x00, 0x11];
        buf.extend_from_slice(&a);
        buf.extend_from_slice(&b[..3]);
        let m = extract(&mut buf);
        assert_eq!(m.len(), 1);
        assert_eq!(m[0].0, 0x4E);
        buf.extend_from_slice(&b[3..]);
        let m = extract(&mut buf);
        assert_eq!(m, vec![(0x40, vec![0, 1, 0])]);
        assert!(buf.is_empty());
    }

    #[test]
    fn extract_scarta_checksum_errato() {
        let mut a = frame(0x40, &[0, 1, 0]);
        *a.last_mut().unwrap() ^= 0xFF;
        let mut buf = a;
        assert!(extract(&mut buf).is_empty());
    }

    #[test]
    fn fec_pagina_16_velocita() {
        let mut l = Live::default();
        // 10 m/s = 10000 = 0x2710 -> 36 km/h
        parse_fec(&[0x10, 25, 0, 0, 0x10, 0x27, 0xFF, 0x04], &mut l);
        assert!((l.speed_kmh - 36.0).abs() < 1e-9);
        assert_eq!(l.hr_bpm, 0);
    }

    #[test]
    fn fec_pagina_25_potenza_cadenza() {
        let mut l = Live::default();
        parse_fec(&[0x19, 1, 90, 0, 0, 0x23, 0x31, 0x00], &mut l);
        assert_eq!(l.power_w, 291);
        assert_eq!(l.cadence_rpm, 90.0);
    }

    #[test]
    fn fec_valori_non_validi_ignorati() {
        let mut l = Live {
            speed_kmh: 5.0,
            cadence_rpm: 70.0,
            power_w: 100,
            hr_bpm: 120,
        };
        parse_fec(&[0x10, 25, 0, 0, 0xFF, 0xFF, 0xFF, 0x04], &mut l);
        parse_fec(&[0x19, 1, 0xFF, 0, 0, 0xFF, 0x0F, 0x00], &mut l);
        assert_eq!(l.speed_kmh, 5.0);
        assert_eq!(l.cadence_rpm, 70.0);
        assert_eq!(l.power_w, 100);
        assert_eq!(l.hr_bpm, 120);
    }

    #[test]
    fn cadenza_ant_tipi_122_e_121() {
        // 122: tempo=0x0400 (byte4-5), giri=7 (byte6-7)
        assert_eq!(
            parse_cadence(122, &[0, 0xFF, 0xFF, 0xFF, 0x00, 0x04, 7, 0]),
            Some((7, 1024))
        );
        // 121: tempo=0x0800 (byte0-1), giri=9 (byte2-3)
        assert_eq!(
            parse_cadence(121, &[0x00, 0x08, 9, 0, 0, 0, 0, 0]),
            Some((9, 2048))
        );
        assert_eq!(parse_cadence(17, &[0; 8]), None);
    }

    #[test]
    fn pendenza_pagina_51() {
        assert_eq!(
            &grade_msg(0.0)[..],
            &[0, 0x33, 0xFF, 0xFF, 0xFF, 0xFF, 0x20, 0x4E, 80]
        );
        let m = grade_msg(5.0);
        assert_eq!((m[6], m[7]), (0x14, 0x50));
        let m = grade_msg(-3.0);
        assert_eq!((m[6], m[7]), (0xF4, 0x4C));
    }

    #[test]
    fn potenza_pagina_49() {
        // 250 W -> 1000 (0.25 W) = 0x03E8
        assert_eq!(
            target_power_msg(250.0),
            [0, 0x31, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xE8, 0x03]
        );
        assert_eq!(&target_power_msg(-5.0)[7..], &[0, 0]);
    }

    #[test]
    fn id_ant_roundtrip_e_ruoli() {
        assert_eq!(parse_ant_id(&ant_id(120, 4321)), Some((120, 4321)));
        assert_eq!(parse_ant_id("xx"), None);
        assert_eq!(role_of(17), Some(Role::Trainer));
        assert_eq!(role_of(121), Some(Role::Cadence));
        assert_eq!(role_of(11), None);
    }
}
