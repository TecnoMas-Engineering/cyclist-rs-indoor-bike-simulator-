// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

// Su Windows (release) niente finestra della console accanto al programma.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

// Programma di simulazione bike trainer scritto in rust //
// Cyclist-rs realizzato da Masiero Riccardo - tecnomas.engineering@gmail.com //

mod ant;
mod ble;
mod devices_ui;
mod i18n;
mod intro_ui;
mod model;
mod physics;
mod rcx;
mod ride_ui;
mod route;
mod routes_ui;
mod store;
mod theme;
mod user_ui;
mod video;
mod workout;
mod workouts_ui;

use eframe::egui::{self, TextureHandle, TextureOptions};
use model::*;
use physics::VirtualTrainer;
use route::Route;
use routes_ui::RouteItem;
use std::{
    path::Path,
    sync::mpsc::Sender,
    time::{Duration, Instant},
};
use store::Config;
use tokio::sync::mpsc::UnboundedSender;
use video::Video;
use workout::{Run, Workout};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Intro,
    Devices,
    Routes,
    Workouts,
    User,
    Ride,
}

pub enum Action {
    Use(Role, DeviceRef),
    Reconnect(Role),
    Disconnect(Role),
    Forget(Role),
    GoToIntro,
}

#[derive(Clone, Copy)]
pub struct RideSample {
    pub time: f64,
    pub dist: f64,
    pub speed_kmh: f64,
    pub power_w: i16,
    pub hr_bpm: u8,
    pub cadence_rpm: f64,
}

pub struct App {
    pub hub: SharedHub,
    tx_ble: UnboundedSender<Cmd>,
    tx_ant: Sender<Cmd>,
    pub cfg: Config,
    pub screen: Screen,
    pub msg: String,
    pub intro_tex: Option<TextureHandle>,
    pub intro_start: Instant,

    pub scanning: bool,
    pub device_dialog: Option<Role>,

    pub routes: Vec<RouteItem>,
    pub selected: Option<usize>,
    pub route: Option<Route>,
    pub route_dialog: bool,
    pub start_km: f32,
    pub reality: f32,
    pub video_start_km: f32,
    pub video_end_km: f32,
    pub route_meta: Option<rcx::Meta>,
    pub import_format: String, // "gpx" o "fit"
    pub import_pending: Option<(std::path::PathBuf, std::path::PathBuf)>,
    pub import_start_km: f32,
    pub import_end_km: f32,

    bundle: Option<rcx::Extracted>,

    pub video: Option<Video>,
    pub tex: Option<TextureHandle>,
    pub ride_virtual: bool,
    pub power_w: f32,
    pub trainer: VirtualTrainer,
    pub riding: bool,
    pub dist: f64,
    pub speed: f64,
    pub grade: f64,
    last: Instant,
    last_grade_sent: f64,
    last_grade_time: Instant,

    pub elapsed: f64,
    pub start_dist: f64,
    pub max_speed: f64,
    pub max_power: i16,
    pub max_hr: u8,
    pub max_cad: f64,
    pub ascent_done: f64,
    pub ride_trace: Vec<[f32; 2]>,
    pub finished: bool,
    pub ride_samples: Vec<RideSample>,

    pub show_map: bool,
    pub show_slope: bool,
    pub show_profile: bool,
    pub show_overlays: bool,
    pub show_background_map: bool,
    pub fullscreen: bool,
    pub pause_menu: bool,

    pub tiles: walkers::HttpTiles,
    pub map_memory: walkers::MapMemory,
    pub icon_ant: Option<TextureHandle>,
    pub icon_ble: Option<TextureHandle>,

    // Allenamenti e profilo utente
    pub workouts: Vec<Workout>,
    /// Workout aperto nel dialogo di dettaglio.
    pub workout_sel: Option<usize>,
    /// Percorso su cui eseguire il workout (None = pianura senza video).
    pub workout_route: Option<usize>,
    pub workout_edit: Option<workouts_ui::Editor>,
    pub workout_confirm_del: bool,
    /// Workout in esecuzione nella pedalata corrente.
    pub run: Option<Run>,
    pub user: User,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let hub = Hub::new();
        let tx_ble = ble::spawn(hub.clone());
        let tx_ant = ant::spawn(hub.clone());

        let mut app = Self {
            hub,
            tx_ble,
            tx_ant,
            cfg: Config::load(),
            screen: Screen::Intro,
            msg: String::new(),
            intro_tex: None,
            intro_start: Instant::now(),
            scanning: true,
            device_dialog: None,
            routes: Vec::new(),
            selected: None,
            route: None,
            route_dialog: false,
            start_km: 0.0,
            reality: 100.0,
            video_start_km: 0.0,
            video_end_km: 0.0,
            route_meta: None,
            import_pending: None,
            import_start_km: 0.0,
            import_end_km: 0.0,
            bundle: None,
            video: None,
            tex: None,
            ride_virtual: true,
            power_w: 0.0,
            trainer: VirtualTrainer::new(),
            riding: false,
            dist: 0.0,
            speed: 0.0,
            grade: 0.0,
            last: Instant::now(),
            last_grade_sent: f64::NAN,
            last_grade_time: Instant::now(),
            elapsed: 0.0,
            start_dist: 0.0,
            max_speed: 0.0,
            max_power: 0,
            max_hr: 0,
            max_cad: 0.0,
            ascent_done: 0.0,
            ride_trace: Vec::new(),
            finished: false,
            ride_samples: Vec::new(),
            show_map: true,
            show_slope: true,
            show_profile: true,
            show_overlays: true,
            show_background_map: true,
            import_format: "gpx".into(),
            fullscreen: false,
            pause_menu: false,
            tiles: walkers::HttpTiles::new(walkers::sources::OpenStreetMap, cc.egui_ctx.clone()),
            map_memory: walkers::MapMemory::default(),
            icon_ant: None,
            icon_ble: None,
            workouts: workout::load_all(),
            workout_sel: None,
            workout_route: None,
            workout_edit: None,
            workout_confirm_del: false,
            run: None,
            user: crate::store::load_user(),
        };

        // Carica le icone ANT+ e BLE
        let load_icon = |bytes: &[u8], name: &str| -> Option<TextureHandle> {
            if let Ok(img) = image::load_from_memory(bytes) {
                let rgba = img.to_rgba8();
                let size = [rgba.width() as usize, rgba.height() as usize];
                let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                Some(cc.egui_ctx.load_texture(name, ci, TextureOptions::LINEAR))
            } else {
                None
            }
        };

        app.icon_ant = load_icon(include_bytes!("../assets/ant.png"), "icon_ant");
        app.icon_ble = load_icon(include_bytes!("../assets/ble.png"), "icon_ble");

        for r in Role::ALL {
            if let Some(d) = app.cfg.device(r).cloned() {
                app.connect_role(r, d);
            }
        }
        app.apply_scan();
        app.refresh_routes();
        app
    }

    // ------------------------------------------------------------ comandi ai backend

    pub fn send(&self, cmd: Cmd) {
        let _ = self.tx_ble.send(cmd.clone());
        let _ = self.tx_ant.send(cmd);
    }

    pub fn apply_scan(&self) {
        let _ = self
            .tx_ble
            .send(Cmd::Scan(self.scanning && self.cfg.ble_enabled));
        let _ = self
            .tx_ant
            .send(Cmd::Scan(self.scanning && self.cfg.ant_enabled));
    }

    pub fn connect_role(&mut self, role: Role, dev: DeviceRef) {
        {
            let mut h = self.hub.lock().unwrap();
            h.slots[role.idx()].device = Some(dev.clone());
            h.set_state(role, LinkState::Connecting);
        }
        self.send(Cmd::Disconnect(role));
        self.send(Cmd::Connect(role, dev));
    }

    pub fn apply_action(&mut self, a: Action) {
        match a {
            Action::Use(role, dev) => {
                self.cfg.set_device(role, Some(dev.clone()));
                self.cfg.save();
                self.connect_role(role, dev);
            }
            Action::Reconnect(role) => {
                let dev = self.hub.lock().unwrap().slot(role).device.clone();
                if let Some(d) = dev {
                    self.connect_role(role, d);
                }
            }
            Action::Disconnect(role) => {
                self.send(Cmd::Disconnect(role));
                self.hub.lock().unwrap().set_state(role, LinkState::Idle);
            }
            Action::Forget(role) => {
                self.send(Cmd::Disconnect(role));
                {
                    let mut h = self.hub.lock().unwrap();
                    h.slots[role.idx()].device = None;
                    h.set_state(role, LinkState::Idle);
                }
                self.cfg.set_device(role, None);
                self.cfg.save();
            }
            Action::GoToIntro => {
                self.screen = Screen::Intro;
                self.intro_start = Instant::now();
                self.intro_tex = None;
            }
        }
    }

    pub fn trainer_connected(&self) -> bool {
        self.hub.lock().unwrap().slot(Role::Trainer).state == LinkState::Connected
    }

    // ------------------------------------------------------------ percorsi

    pub fn refresh_routes(&mut self) {
        let mut items: Vec<RouteItem> = Vec::new();
        // prima i percorsi dell'utente, poi quelli inclusi nel pacchetto
        // (a parita' di nome vince la copia dell'utente)
        let mut sources: Vec<(std::path::PathBuf, bool)> = rcx::list_rcx(&store::routes_dir())
            .into_iter()
            .map(|p| (p, false))
            .collect();
        if let Some(d) = store::system_routes_dir() {
            sources.extend(rcx::list_rcx(&d).into_iter().map(|p| (p, true)));
        }
        let mut seen = std::collections::HashSet::new();
        for (p, system) in sources {
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            if !seen.insert(stem) {
                continue;
            }
            if let Ok(meta) = rcx::read_meta(&p) {
                if let Ok(ext) = rcx::extract_rcx(&p) {
                    if let Ok(r) = Route::load(&ext.gpx.to_string_lossy()) {
                        let key = p
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        items.push(RouteItem {
                            key,
                            name: if meta.name.is_empty() {
                                p.file_stem()
                                    .map(|s| s.to_string_lossy().into_owned())
                                    .unwrap_or_default()
                            } else {
                                meta.name.clone()
                            },
                            km: r.total() / 1000.0,
                            ascent: r.ascent(),
                            trace: r.trace_norm(120),
                            profile: r.profile_norm(80),
                            has_video: meta.video_file.is_some(),
                            free: meta.free,
                            price: meta.price,
                            downloaded: true,
                            system,
                            path: p,
                        });
                    }
                }
            }
        }

        let prev = self
            .selected
            .and_then(|i| self.routes.get(i))
            .map(|r| r.key.clone());
        self.routes = items;
        self.selected = prev.and_then(|k| self.routes.iter().position(|r| r.key == k));
        if self.selected.is_none() {
            self.route = None;
        }
    }

    pub fn select_route(&mut self, i: usize) {
        self.selected = Some(i);
        let path = self.routes[i].path.clone();
        match rcx::extract_rcx(&path) {
            Ok(ext) => match Route::load(&ext.gpx.to_string_lossy()) {
                Ok(r) => {
                    let total_km = r.total() / 1000.0;
                    self.route = Some(r);
                    self.msg.clear();
                    self.route_meta = rcx::read_meta(&path).ok();
                    let (vs, ve) = match &self.route_meta {
                        Some(m) => (m.video_start_km, m.video_end_km.unwrap_or(total_km)),
                        None => (0.0, total_km),
                    };
                    self.video_start_km = vs.clamp(0.0, total_km) as f32;
                    self.video_end_km = ve.clamp(0.0, total_km) as f32;
                }
                Err(e) => {
                    self.route = None;
                    self.msg = format!("GPX nello .rcx: {e}");
                }
            },
            Err(e) => {
                self.route = None;
                self.msg = format!(".rcx: {e}");
            }
        }
    }

    pub fn import_to_rcx(&mut self, gpx_or_fit: &Path, video: &Path) {
        let stem = gpx_or_fit
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "route".into());
        let safe: String = stem
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let mut dest = store::routes_dir().join(format!("{safe}.rcx"));
        let mut n = 2;
        while dest.exists() {
            dest = store::routes_dir().join(format!("{safe}-{n}.rcx"));
            n += 1;
        }

        let is_fit = gpx_or_fit
            .extension()
            .map(|e| e.eq_ignore_ascii_case("fit"))
            .unwrap_or(false);
        let tmp_gpx = if is_fit {
            let out = std::env::temp_dir().join(format!("{safe}.gpx"));
            match store::convert_fit_to_gpx(gpx_or_fit, &out) {
                Ok(()) => out,
                Err(e) => {
                    self.msg = format!("Conversione FIT: {e}");
                    return;
                }
            }
        } else {
            gpx_or_fit.to_path_buf()
        };

        if let Err(e) = Route::load(&tmp_gpx.to_string_lossy()) {
            self.msg = format!("GPX non valido: {e}");
            return;
        }

        let total_km = if let Ok(r) = Route::load(&tmp_gpx.to_string_lossy()) {
            r.total() / 1000.0
        } else {
            0.0
        };

        let end_opt = if self.import_end_km > 0.0 && (self.import_end_km as f64) < total_km - 0.001
        {
            Some(self.import_end_km as f64)
        } else {
            None
        };

        let meta = rcx::Meta {
            format_version: rcx::FORMAT_VERSION,
            name: stem,
            start_km: 0.0,
            reality: 100.0,
            video_file: None,
            created: Some(unix_now()),
            video_start_km: self.import_start_km as f64,
            video_end_km: end_opt,
            free: true,
            price: None,
        };
        match rcx::create_rcx(&tmp_gpx, Some(video), &meta, &dest) {
            Ok(()) => {
                self.msg = format!("Creato {}", dest.display());
                self.refresh_routes();
            }
            Err(e) => self.msg = format!(".rcx: {e}"),
        }
    }

    pub fn save_video_sync(&mut self) {
        let (Some(i), Some(meta), Some(r)) =
            (self.selected, self.route_meta.clone(), self.route.as_ref())
        else {
            return;
        };
        // i percorsi inclusi nel pacchetto sono in sola lettura
        if self.routes.get(i).is_none_or(|it| it.system) {
            return;
        }
        let total_km = r.total() / 1000.0;
        let start = (self.video_start_km as f64).clamp(0.0, total_km);
        let end = (self.video_end_km as f64).clamp(0.0, total_km);
        let end_opt = if end >= total_km - 0.001 {
            None
        } else {
            Some(end)
        };
        if (meta.video_start_km - start).abs() < 1e-6 && meta.video_end_km == end_opt {
            return;
        }
        let mut m = meta;
        m.video_start_km = start;
        m.video_end_km = end_opt;
        match rcx::update_meta(&self.routes[i].path, &m) {
            Ok(()) => self.route_meta = Some(m),
            Err(e) => self.msg = format!(".rcx: {e}"),
        }
    }

    pub fn delete_selected(&mut self) {
        if let Some(i) = self.selected {
            let it = &self.routes[i];
            if it.system {
                return;
            }
            let _ = std::fs::remove_file(&it.path);
            self.selected = None;
            self.route = None;
            self.refresh_routes();
        }
    }

    // ------------------------------------------------------------ pedalata

    /// Pedalata libera sul percorso selezionato (senza workout).
    pub fn enter_ride(&mut self) {
        self.run = None;
        self.begin_ride();
    }

    /// Avvia il workout `i` sul percorso scelto in `workout_route` (o in pianura).
    /// Ritorna false se il percorso non si puo' caricare (errore in `msg`).
    pub fn start_workout(&mut self, i: usize) -> bool {
        let Some(w) = self.workouts.get(i).cloned() else {
            return false;
        };
        self.msg.clear();
        match self.workout_route.filter(|&r| r < self.routes.len()) {
            Some(r) => {
                self.select_route(r);
                if self.route.is_none() {
                    return false;
                }
                self.start_km = 0.0;
                self.reality = 100.0;
            }
            None => {
                self.selected = None;
                self.route = None;
                self.route_meta = None;
            }
        }
        self.begin_ride();
        // il workout parte sempre con il pulsante START
        self.riding = false;
        self.run = Some(Run::new(w));
        true
    }

    fn begin_ride(&mut self) {
        self.ride_virtual = !self.trainer_connected();
        self.reset();
        let total = self.route.as_ref().map(|r| r.total()).unwrap_or(0.0);
        self.start_dist = (self.start_km as f64 * 1000.0).clamp(0.0, (total - 10.0).max(0.0));
        self.dist = self.start_dist;
        self.video = None;
        self.tex = None;
        self.bundle = None;

        self.show_map = true;
        self.show_slope = true;
        self.show_profile = true;
        self.show_overlays = true;
        self.show_background_map = true;

        if let Some(i) = self.selected {
            let path = self.routes[i].path.clone();
            match rcx::extract_rcx(&path) {
                Ok(ext) => {
                    if let Some(v) = &ext.video {
                        match Video::open(&v.to_string_lossy()) {
                            Ok(vid) => {
                                let total = self.route.as_ref().map(|r| r.total()).unwrap_or(0.0);
                                vid.seek(rcx::video_time(
                                    self.dist,
                                    total,
                                    self.video_start_km as f64,
                                    Some(self.video_end_km as f64),
                                    vid.duration,
                                ));
                                self.video = Some(vid);
                            }
                            Err(e) => self.msg = format!("Video: {e}"),
                        }
                    }
                    self.bundle = Some(ext);
                }
                Err(e) => self.msg = format!(".rcx: {e}"),
            }
        }

        // Avvia automaticamente solo se il rullo è interattivo (non virtuale)
        if !self.ride_virtual {
            self.riding = true;
            self.pause_menu = false;
        } else {
            // Rullo virtuale (o nessun rullo): attendi che l'utente prema "Start"
            self.riding = false;
            self.pause_menu = false;
        }

        self.screen = Screen::Ride;
    }

    pub fn leave_ride(&mut self) {
        let was_workout = self.run.take().is_some();
        if was_workout && !self.ride_virtual {
            // riporta il rullo in simulazione, in piano
            self.send(Cmd::Grade(0.0));
        }
        self.riding = false;
        self.video = None;
        self.tex = None;
        self.pause_menu = false;
        self.bundle = None;
        self.screen = if was_workout {
            Screen::Workouts
        } else {
            Screen::Routes
        };
    }

    pub fn reset(&mut self) {
        self.riding = false;
        self.dist = 0.0;
        self.speed = 0.0;
        self.trainer.reset();
        self.last_grade_sent = f64::NAN;
        self.elapsed = 0.0;
        self.start_dist = 0.0;
        self.max_speed = 0.0;
        self.max_power = 0;
        self.max_hr = 0;
        self.max_cad = 0.0;
        self.ascent_done = 0.0;
        self.ride_trace.clear();
        self.ride_samples.clear();
        self.finished = false;
        self.pause_menu = false;
        if let Some(v) = &self.video {
            v.seek(0.0);
        }
    }

    fn finish_ride(&mut self) {
        self.riding = false;
        self.finished = true;
        self.pause_menu = true;
    }

    fn tick(&mut self, ctx: &egui::Context) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f64().min(0.25);
        self.last = now;
        if self.screen != Screen::Ride {
            return;
        }

        let total = self.route.as_ref().map(|r| r.total()).unwrap_or(0.0);
        self.grade = self
            .route
            .as_ref()
            .map(|r| r.grade_at(self.dist))
            .unwrap_or(0.0);
        let live = self.hub.lock().unwrap().effective(now);
        let ftp = self.user.ftp.max(1) as f64;

        // --- WORKOUT: avanza l'orologio e calcola la potenza obiettivo
        let mut target = None;
        let mut workout_over = false;
        if let Some(run) = &mut self.run {
            if self.riding {
                run.t += dt;
            }
            target = run.target_w(ftp);
            workout_over = run.done();
        }
        if workout_over && !self.finished {
            self.finish_ride();
        }
        let has_run = self.run.is_some();

        if self.riding && (total > 0.0 || has_run) {
            // rullo virtuale: la potenza la decide il workout
            if let (Some(tw), true) = (target, self.ride_virtual) {
                self.power_w = tw as f32;
            }

            // --- CALCOLO VELOCITA'
            let power = if self.ride_virtual {
                self.power_w as f64
            } else {
                live.power_w as f64
            };

            self.speed = if self.ride_virtual {
                if power > 0.0 {
                    self.trainer.step(power, self.grade, dt)
                } else {
                    self.trainer.step(0.0, self.grade, dt);
                    0.0
                }
            } else {
                live.speed_kmh / 3.6
            };

            self.dist += self.speed * dt;
            self.elapsed += dt;

            self.max_speed = self.max_speed.max(self.speed);
            let pw = if self.ride_virtual {
                self.power_w as i16
            } else {
                live.power_w
            };
            self.max_power = self.max_power.max(pw);
            self.max_hr = self.max_hr.max(live.hr_bpm);
            self.max_cad = self.max_cad.max(live.cadence_rpm);

            if self.grade > 0.0 {
                self.ascent_done += self.speed * dt * (self.grade / 100.0);
            }

            if let Some(r) = &self.route {
                let p = r.norm_at(self.dist);
                if self
                    .ride_trace
                    .last()
                    .is_none_or(|q| (q[0] - p[0]).abs() + (q[1] - p[1]).abs() > 0.002)
                {
                    self.ride_trace.push(p);
                }
            }

            if self
                .ride_samples
                .last()
                .is_none_or(|s| self.elapsed - s.time >= 1.0)
            {
                self.ride_samples.push(RideSample {
                    time: self.elapsed,
                    dist: self.dist,
                    speed_kmh: self.speed * 3.6,
                    power_w: pw,
                    hr_bpm: live.hr_bpm,
                    cadence_rpm: live.cadence_rpm,
                });
            }
            if let Some(run) = &mut self.run {
                run.record(pw as f64);
            }

            if total > 0.0 && self.dist >= total {
                self.dist = total;
                self.finish_ride();
            }

            // Pendenza al rullo (solo senza workout: col workout il rullo e' in ERG)
            if !has_run {
                // Pendenza grezza (con fattore realta')
                let raw_grade = self.grade * (self.reality / 100.0) as f64;
                // Smorzamento: media pesata tra valore precedente e nuovo
                let alpha = 0.15;
                let g = if self.last_grade_sent.is_nan() {
                    raw_grade
                } else {
                    self.last_grade_sent * (1.0 - alpha) + raw_grade * alpha
                };

                if !self.ride_virtual
                    && (self.last_grade_sent.is_nan() || (g - self.last_grade_sent).abs() >= 0.3)
                    && self.last_grade_time.elapsed() >= Duration::from_secs(1)
                {
                    self.send(Cmd::Grade(g));
                    self.last_grade_sent = g;
                    self.last_grade_time = Instant::now();
                }
            }
        }

        if has_run && !self.ride_virtual {
            self.update_erg(target, now);
        }

        if let Some(v) = &self.video {
            if total > 0.0 && self.riding {
                v.set_target(rcx::video_time(
                    self.dist,
                    total,
                    self.video_start_km as f64,
                    Some(self.video_end_km as f64),
                    v.duration,
                ));
            }
            if let Some(buf) = v.take_frame() {
                let img = egui::ColorImage::from_rgba_unmultiplied([v.w, v.h], &buf);
                match &mut self.tex {
                    Some(t) => t.set(img, TextureOptions::LINEAR),
                    None => self.tex = Some(ctx.load_texture("video", img, TextureOptions::LINEAR)),
                }
            }
        }
    }

    /// Modalita' ERG: invia la potenza obiettivo al rullo (al massimo una volta al
    /// secondo, e comunque ogni 10 s). In pausa o a fine workout torna in piano.
    fn update_erg(&mut self, target: Option<f64>, now: Instant) {
        let riding = self.riding;
        let mut cmd = None;
        if let Some(run) = &mut self.run {
            match (riding, target) {
                (true, Some(tw)) => {
                    let w = tw.round().clamp(0.0, 2000.0) as u16;
                    let since = now.saturating_duration_since(run.sent_at);
                    let due = match run.sent {
                        None => true,
                        Some(prev) => {
                            (prev != w && since >= Duration::from_secs(1))
                                || since >= Duration::from_secs(10)
                        }
                    };
                    if due {
                        run.sent = Some(w);
                        run.sent_at = now;
                        cmd = Some(Cmd::TargetPower(w as f64));
                    }
                }
                _ => {
                    if run.sent.take().is_some() {
                        cmd = Some(Cmd::Grade(0.0));
                    }
                }
            }
        }
        if let Some(c) = cmd {
            self.send(c);
        }
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.tick(ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        match self.screen {
            Screen::Intro => {
                self.intro_screen(ui);
                ctx.request_repaint_after(Duration::from_millis(16));
            }
            Screen::Devices => {
                self.devices_screen(ui);
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            Screen::Routes => {
                self.routes_screen(ui);
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            Screen::Ride => {
                self.ride_screen(ui);
                ctx.request_repaint_after(Duration::from_millis(16));
            }
            Screen::Workouts => {
                self.workouts_screen(ui);
                ctx.request_repaint_after(Duration::from_millis(250));
            }
            Screen::User => {
                self.user_screen(ui);
                ctx.request_repaint_after(Duration::from_millis(250));
            }
        }
    }
}

fn unix_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("unix:{secs}")
}

/// Genera un nome file TCX con data e ora corrente, opzionalmente preceduto
/// dal nome del percorso. Formato compatibile con Windows/macOS/Linux.
/// Esempio: "Passo-Pordoi_2026-11-26_10-30.tcx"
pub fn tcx_filename(route_name: Option<&str>) -> String {
    let now = chrono::Local::now();
    let date = now.format("%Y-%m-%d").to_string(); // 2026-11-26
    let time = now.format("%H-%M").to_string(); // 10-30 (trattino, non due punti)
    match route_name {
        Some(name) if !name.is_empty() => {
            // Sanitizza il nome: sostituisci i caratteri proibiti con '_'
            let safe: String = name
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == '-' || c == '_' || c == '.' {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            format!("{safe}_{date}_{time}.tcx")
        }
        _ => format!("pedalata_{date}_{time}.tcx"),
    }
}

pub fn export_tcx(samples: &[RideSample], path: &Path) -> anyhow::Result<()> {
    use std::fmt::Write;

    if samples.is_empty() {
        return Err(anyhow::anyhow!("nessun campione da esportare"));
    }

    let start_time = chrono::Utc::now()
        - chrono::Duration::milliseconds(
            (samples.last().map(|s| s.time).unwrap_or(0.0) * 1000.0) as i64,
        );
    let mut xml = String::new();

    writeln!(xml, r#"<?xml version="1.0" encoding="UTF-8"?>"#)?;
    writeln!(
        xml,
        r#"<TrainingCenterDatabase xmlns="http://www.garmin.com/xmlschemas/TrainingCenterDatabase/v2" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xsi:schemaLocation="http://www.garmin.com/xmlschemas/TrainingCenterDatabase/v2 http://www.garmin.com/xmlschemas/TrainingCenterDatabasev2.xsd">"#
    )?;
    writeln!(xml, "  <Activities>")?;
    writeln!(xml, "    <Activity Sport=\"Biking\">")?;
    writeln!(xml, "      <Id>{}</Id>", start_time.to_rfc3339())?;
    writeln!(xml, "      <Lap StartTime=\"{}\">", start_time.to_rfc3339())?;

    let total_secs = samples.last().map(|s| s.time).unwrap_or(0.0);
    let total_dist = samples.last().map(|s| s.dist).unwrap_or(0.0);
    writeln!(
        xml,
        "        <TotalTimeSeconds>{:.0}</TotalTimeSeconds>",
        total_secs
    )?;
    writeln!(
        xml,
        "        <DistanceMeters>{:.1}</DistanceMeters>",
        total_dist
    )?;
    writeln!(xml, "        <Calories>0</Calories>")?;
    writeln!(xml, "        <Intensity>Active</Intensity>")?;
    writeln!(xml, "        <TriggerMethod>Manual</TriggerMethod>")?;
    writeln!(xml, "        <Track>")?;

    for s in samples {
        let t = start_time + chrono::Duration::milliseconds((s.time * 1000.0) as i64);
        writeln!(xml, "          <Trackpoint>")?;
        writeln!(xml, "            <Time>{}</Time>", t.to_rfc3339())?;
        writeln!(
            xml,
            "            <DistanceMeters>{:.1}</DistanceMeters>",
            s.dist
        )?;
        if s.hr_bpm > 0 {
            writeln!(
                xml,
                "            <HeartRateBpm><Value>{}</Value></HeartRateBpm>",
                s.hr_bpm
            )?;
        }
        if s.cadence_rpm > 0.0 {
            writeln!(xml, "            <Cadence>{:.0}</Cadence>", s.cadence_rpm)?;
        }
        writeln!(xml, "            <Extensions>")?;
        writeln!(
            xml,
            "              <TPX xmlns=\"http://www.garmin.com/xmlschemas/ActivityExtension/v2\">"
        )?;
        writeln!(
            xml,
            "                <Speed>{:.2}</Speed>",
            s.speed_kmh / 3.6
        )?;
        writeln!(xml, "                <Watts>{}</Watts>", s.power_w)?;
        writeln!(xml, "              </TPX>")?;
        writeln!(xml, "            </Extensions>")?;
        writeln!(xml, "          </Trackpoint>")?;
    }

    writeln!(xml, "        </Track>")?;
    writeln!(xml, "      </Lap>")?;
    writeln!(xml, "    </Activity>")?;
    writeln!(xml, "  </Activities>")?;
    writeln!(xml, "</TrainingCenterDatabase>")?;

    std::fs::write(path, xml)?;
    Ok(())
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1280.0, 800.0]),
        ..Default::default()
    };
    eframe::run_native(
        "cyclist-rs",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
