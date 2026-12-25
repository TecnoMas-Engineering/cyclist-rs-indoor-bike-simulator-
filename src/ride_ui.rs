// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Schermata di guida: video a tutto schermo con sovrapposizioni (tabella dati in alto,
//! minimappa in alto a sinistra, anteprima pendenza in alto a destra, profilo in basso,
//! pannello del workout se ce n'e' uno in corso).

use crate::route::Route;
use crate::theme::*;
use crate::workout::{zone_color, zone_name};
use crate::workouts_ui::draw_workout_graph;
use crate::App;
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke, Ui, UiBuilder, Vec2,
};
use std::time::Instant;

/// Profilo altimetrico a colonne colorate per pendenza tra `d0` e `d1` (metri).
pub fn draw_profile_colored(
    p: &Painter,
    rect: Rect,
    r: &Route,
    d0: f64,
    d1: f64,
    rider: Option<f64>,
    labels: bool,
) {
    if d1 <= d0 || rect.width() < 4.0 {
        return;
    }
    let n = ((rect.width() / 3.0) as usize).clamp(20, 400);
    let mut samples = Vec::with_capacity(n);
    let (mut mn, mut mx) = (f64::MAX, f64::MIN);
    for i in 0..n {
        let d = d0 + (d1 - d0) * (i as f64 + 0.5) / n as f64;
        let e = r.ele_at(d);
        mn = mn.min(e);
        mx = mx.max(e);
        samples.push((e, r.grade_at(d)));
    }
    let span = (mx - mn).max(20.0);
    let top_pad = 14.0;
    let h = rect.height() - top_pad;
    let cw = rect.width() / n as f32;
    for (i, (e, g)) in samples.iter().enumerate() {
        let y = rect.bottom() - h * ((e - mn) / span) as f32 * 0.9 - 6.0;
        let x = rect.left() + i as f32 * cw;
        let col = Rect::from_min_max(Pos2::new(x, y), Pos2::new(x + cw + 0.5, rect.bottom()));
        p.rect_filled(col, 0.0, slope_color(*g));
    }
    if labels {
        p.text(
            rect.left_top() + Vec2::new(4.0, 2.0),
            Align2::LEFT_TOP,
            format!("{:.0}-{:.0} m", mn, mx),
            FontId::proportional(11.0),
            WHITE,
        );
    }
    if let Some(d) = rider {
        let f = ((d - d0) / (d1 - d0)).clamp(0.0, 1.0) as f32;
        let x = rect.left() + rect.width() * f;
        let e = r.ele_at(d);
        let y = rect.bottom() - h * ((e - mn) / span) as f32 * 0.9 - 6.0;
        p.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(1.5, Color32::from_white_alpha(200)),
        );
        p.circle_filled(Pos2::new(x, y), 5.0, Color32::YELLOW);
        p.circle_stroke(Pos2::new(x, y), 5.0, Stroke::new(1.5, Color32::BLACK));
    }
}

struct Col {
    head: String,
    main: String,
    unit: &'static str,
    sub: String,
}

impl App {
    fn ride_keys(&mut self, ctx: &egui::Context) {
        use egui::Key;
        let (p, esc, m, s, e, h, f, n, up, down, shift) = ctx.input(|i| {
            (
                i.key_pressed(Key::P),
                i.key_pressed(Key::Escape),
                i.key_pressed(Key::M),
                i.key_pressed(Key::S),
                i.key_pressed(Key::E),
                i.key_pressed(Key::H),
                i.key_pressed(Key::F),
                i.key_pressed(Key::N),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
                i.modifiers.shift,
            )
        });
        if p || esc {
            self.toggle_pause();
        }
        if m {
            self.show_map = !self.show_map;
        }
        if s {
            self.show_slope = !self.show_slope;
        }
        if e {
            self.show_profile = !self.show_profile;
        }
        if h {
            self.show_overlays = !self.show_overlays;
        }
        if f {
            self.fullscreen = !self.fullscreen;
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(self.fullscreen));
        }
        if let Some(run) = &mut self.run {
            // workout: frecce = intensita' (5%, Maiusc = 1%), N = salta blocco
            let step = if shift { 0.01 } else { 0.05 };
            if up {
                run.adjust(step);
            }
            if down {
                run.adjust(-step);
            }
            if n && !self.finished {
                run.skip();
            }
        } else if self.ride_virtual {
            let step = if shift { 50.0 } else { 10.0 };
            if up {
                self.power_w = (self.power_w + step).min(600.0);
            }
            if down {
                self.power_w = (self.power_w - step).max(0.0);
            }
        }
    }

    pub fn toggle_pause(&mut self) {
        if self.finished {
            return;
        }
        if self.pause_menu {
            self.pause_menu = false;
            self.riding = true;
            self.trainer.reset();
        } else {
            self.pause_menu = true;
            self.riding = false;
            self.trainer.reset();
        }
    }

    pub fn ride_screen(&mut self, ui: &mut Ui) {
        let lang = self.cfg.lang;
        let ctx = ui.ctx().clone();
        self.ride_keys(&ctx);
        let full = ui.max_rect();
        let p = ui.painter().clone();

        // ---- SFONDO
        background(&p, full);

        // ---- VIDEO
        match (&self.tex, &self.video) {
            (Some(t), Some(v)) => {
                let sa = full.width() / full.height();
                let va = v.w as f32 / v.h as f32;
                let uv = if va > sa {
                    let f = sa / va;
                    Rect::from_min_max(
                        Pos2::new((1.0 - f) / 2.0, 0.0),
                        Pos2::new((1.0 + f) / 2.0, 1.0),
                    )
                } else {
                    let f = va / sa;
                    Rect::from_min_max(
                        Pos2::new(0.0, (1.0 - f) / 2.0),
                        Pos2::new(1.0, (1.0 + f) / 2.0),
                    )
                };
                p.image(t.id(), full, uv, Color32::WHITE);
            }
            _ => {
                if self.video.is_none() {
                    let txt = if self.route.is_some() {
                        lang.t("ride.no_video")
                    } else {
                        lang.t("wo.free_ride")
                    };
                    p.text(
                        Pos2::new(full.center().x, full.top() + 175.0),
                        Align2::CENTER_CENTER,
                        txt,
                        FontId::proportional(20.0),
                        Color32::from_white_alpha(90),
                    );
                }
            }
        }

        if self.route.is_none() && self.run.is_none() {
            return;
        }
        let has_route = self.route.is_some();
        let total = self.route.as_ref().map(|r| r.total()).unwrap_or(0.0);
        let live = self.hub.lock().unwrap().effective(Instant::now());

        // ---- Overlay: tabella PRIMA, poi mappa
        if self.show_overlays {
            self.draw_table(&p, full, &live, total);
            if self.show_map && has_route {
                self.draw_map_widget(ui, full);
            }
            if self.show_slope && has_route {
                let rect = Rect::from_min_size(
                    Pos2::new(full.right() - 236.0, full.top() + 8.0),
                    Vec2::new(228.0, 132.0),
                );
                p.rect_filled(rect, 4.0, Color32::from_rgba_unmultiplied(35, 35, 45, 225));
                if let Some(r) = self.route.as_ref() {
                    let end = (self.dist + 2000.0).min(r.total());
                    draw_profile_colored(
                        &p,
                        rect.shrink(8.0),
                        r,
                        self.dist,
                        end.max(self.dist + 50.0),
                        Some(self.dist),
                        true,
                    );
                }
            }
            if self.show_profile && has_route {
                let rect =
                    Rect::from_min_max(Pos2::new(full.left(), full.bottom() - 78.0), full.max);
                p.rect_filled(rect, 0.0, Color32::from_black_alpha(120));
                if let Some(r) = self.route.as_ref() {
                    draw_profile_colored(
                        &p,
                        rect.shrink2(Vec2::new(6.0, 4.0)),
                        r,
                        0.0,
                        r.total(),
                        Some(self.dist),
                        false,
                    );
                }
            }
            if self.run.is_some() {
                let rect = self.workout_panel_rect(full);
                self.draw_workout_panel(&p, rect, &live);
            }
        }

        // ---- Pulsante ingranaggio
        let gr = Rect::from_center_size(
            Pos2::new(full.left() + 38.0, full.center().y),
            Vec2::splat(46.0),
        );
        let resp = ui.interact(
            gr,
            ui.scope_id().with("gear"),
            if self.pause_menu {
                Sense::hover()
            } else {
                Sense::click()
            },
        );
        p.rect_filled(
            gr,
            8.0,
            Color32::from_black_alpha(if resp.hovered() { 190 } else { 140 }),
        );
        gear(&p, gr.center(), 15.0, Color32::from_gray(225));
        if resp.clicked() {
            self.toggle_pause();
        }

        if self.ride_virtual && !self.pause_menu && self.run.is_none() {
            p.text(
                Pos2::new(full.center().x, full.top() + 118.0),
                Align2::CENTER_CENTER,
                format!(
                    "{}: {:.0} W   (frecce su/giu, Maiusc = +-50)",
                    lang.t("ride.virtual"),
                    self.power_w
                ),
                FontId::proportional(15.0),
                Color32::WHITE,
            );
        }
        if !self.msg.is_empty() {
            p.text(
                Pos2::new(full.center().x, full.top() + 140.0),
                Align2::CENTER_CENTER,
                &self.msg,
                FontId::proportional(14.0),
                Color32::LIGHT_RED,
            );
        }

                // ---- Pulsante START (solo se rullo non interattivo e non in pausa) ----
        if !self.riding && !self.pause_menu && !self.finished {
            let btn_w = 200.0;
            let btn_h = 60.0;
            let btn_y = if has_route {
                full.center().y + 100.0
            } else {
                self.workout_panel_rect(full).top() - 50.0
            };
            let btn_rect = Rect::from_center_size(
                Pos2::new(full.center().x, btn_y),
                Vec2::new(btn_w, btn_h),
            );
            let resp = ui.interact(btn_rect, ui.scope_id().with("start_btn"), Sense::click());
            let fill = if resp.hovered() {
                lighten(GREEN, 20)
            } else {
                GREEN
            };
            p.rect_filled(btn_rect, 8.0, fill);
            p.rect_stroke(
                btn_rect,
                8.0,
                Stroke::new(2.0, Color32::from_white_alpha(200)),
                egui::StrokeKind::Inside,
            );
            p.text(
                btn_rect.center(),
                Align2::CENTER_CENTER,
                "START",
                FontId::proportional(24.0),
                WHITE,
            );
            if resp.clicked() {
                self.riding = true;
                 // Se la potenza è 0, imposta un valore di default per far partire il video
                if self.power_w <= 0.0 {
                    self.power_w = 100.0;
                }
            }
        }

        if self.pause_menu {
            self.pause_ui(ui, full);
        }
    }

    fn draw_map_widget(&mut self, ui: &mut Ui, full: Rect) {
        let Some(route) = &self.route else { return };
        let (lat, lon) = route.lat_lon_at(self.dist);
        let pos = walkers::lon_lat(lon, lat);

        let _ = self.map_memory.set_zoom(14.0);

        let total = route.total();
        let trace: Vec<walkers::Position> = (0..200)
            .map(|i| {
                let d = total * i as f64 / 199.0;
                let (la, lo) = route.lat_lon_at(d);
                walkers::lon_lat(lo, la)
            })
            .collect();

        let map_rect = Rect::from_min_size(full.min + Vec2::new(6.0, 6.0), Vec2::new(240.0, 186.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(map_rect));
        child.set_clip_rect(map_rect);

        child.add(
            walkers::Map::new(Some(&mut self.tiles), &mut self.map_memory, pos).with_plugin(
                RideTracePlugin {
                    pos,
                    trace,
                    clip: map_rect,
                },
            ),
        );
    }

    fn draw_table(&self, p: &Painter, full: Rect, live: &crate::model::Live, total: f64) {
        let lang = self.cfg.lang;
        let power = if self.ride_virtual {
            self.power_w as i32
        } else {
            live.power_w as i32
        };
        let avg = if self.elapsed > 5.0 {
            (self.dist - self.start_dist) / self.elapsed
        } else {
            0.0
        };
        let remaining = (total - self.dist).max(0.0);
        let eta = if let Some(run) = &self.run {
            fmt_time(run.remaining())
        } else if avg > 0.3 {
            fmt_time(remaining / avg)
        } else {
            "--:--".to_string()
        };
        let dist_sub = if total > 0.0 {
            format!("-{:.2}", remaining / 1000.0)
        } else {
            "--".to_string()
        };
        let power_sub = match self
            .run
            .as_ref()
            .and_then(|r| r.target_w(self.user.ftp.max(1) as f64))
        {
            Some(tw) => format!("{} {:.0}", lang.t("wo.target_short"), tw),
            None => format!("max {}", self.max_power),
        };

        let cols = [
            Col {
                head: lang.t("ride.time").to_string(),
                main: fmt_time(self.elapsed),
                unit: "",
                sub: format!("-{eta}"),
            },
            Col {
                head: lang.t("ride.distance").to_string(),
                main: format!("{:.2}", self.dist / 1000.0),
                unit: "km",
                sub: dist_sub,
            },
            Col {
                head: lang.t("ride.speed").to_string(),
                main: format!("{:.1}", self.speed * 3.6),
                unit: "km/h",
                sub: format!("max {:.1}", self.max_speed * 3.6),
            },
            Col {
                head: lang.t("ride.power").to_string(),
                main: format!("{power}"),
                unit: "W",
                sub: power_sub,
            },
            Col {
                head: lang.t("ride.grade").to_string(),
                main: format!("{:.1}", self.grade),
                unit: "%",
                sub: format!("+{:.0} m", self.ascent_done),
            },
            Col {
                head: lang.t("ride.hr").to_string(),
                main: format!("{}", live.hr_bpm),
                unit: "bpm",
                sub: format!("max {}", self.max_hr),
            },
            Col {
                head: lang.t("ride.cadence").to_string(),
                main: format!("{:.0}", live.cadence_rpm),
                unit: "rpm",
                sub: format!("max {:.0}", self.max_cad),
            },
        ];

        let tw = (full.width() * 0.62).clamp(560.0, 980.0);
        let cw = tw / cols.len() as f32;
        let x0 = full.center().x - tw / 2.0;
        let (hh, mh, sh) = (20.0, 42.0, 26.0);
        let top = full.top() + 6.0;
        let white = Color32::from_rgba_unmultiplied(255, 255, 255, 240);
        for (i, c) in cols.iter().enumerate() {
            let x = x0 + i as f32 * cw;
            let head = Rect::from_min_size(Pos2::new(x, top), Vec2::new(cw, hh));
            let main = Rect::from_min_size(Pos2::new(x, top + hh), Vec2::new(cw, mh));
            let sub = Rect::from_min_size(Pos2::new(x, top + hh + mh), Vec2::new(cw, sh));
            p.rect_filled(head, 0.0, TEAL);
            p.rect_filled(main, 0.0, white);
            p.rect_filled(sub, 0.0, white);
            p.text(
                head.center(),
                Align2::CENTER_CENTER,
                &c.head,
                FontId::proportional(13.0),
                WHITE,
            );
            p.text(
                main.center() - Vec2::new(0.0, 1.0),
                Align2::CENTER_CENTER,
                &c.main,
                FontId::proportional(28.0),
                Color32::BLACK,
            );
            if !c.unit.is_empty() {
                p.text(
                    Pos2::new(main.right() - 4.0, main.top() + 3.0),
                    Align2::RIGHT_TOP,
                    c.unit,
                    FontId::proportional(10.0),
                    Color32::from_gray(90),
                );
            }
            p.text(
                sub.center(),
                Align2::CENTER_CENTER,
                &c.sub,
                FontId::proportional(14.0),
                Color32::from_gray(70),
            );
            if i > 0 {
                p.line_segment(
                    [Pos2::new(x, top), Pos2::new(x, top + hh + mh + sh)],
                    Stroke::new(1.0, Color32::from_gray(200)),
                );
            }
        }
    }

    /// Posizione del pannello workout: in basso sopra il profilo se c'e' un percorso,
    /// grande al centro in pedalata libera.
    fn workout_panel_rect(&self, full: Rect) -> Rect {
        if self.route.is_none() {
            let w = (full.width() - 220.0).clamp(500.0, 1000.0);
            Rect::from_center_size(
                Pos2::new(full.center().x + 20.0, full.center().y + 70.0),
                Vec2::new(w, 240.0),
            )
        } else {
            let w = (full.width() * 0.62).clamp(560.0, 980.0);
            let bottom = if self.show_profile {
                full.bottom() - 86.0
            } else {
                full.bottom() - 8.0
            };
            Rect::from_min_size(
                Pos2::new(full.center().x - w / 2.0, bottom - 136.0),
                Vec2::new(w, 136.0),
            )
        }
    }

    fn draw_workout_panel(&self, p: &Painter, rect: Rect, live: &crate::model::Live) {
        let Some(run) = &self.run else { return };
        let lang = self.cfg.lang;
        let ftp = self.user.ftp.max(1) as f64;
        let sc = if rect.height() > 180.0 { 1.3 } else { 1.0 };

        p.rect_filled(rect, 6.0, Color32::from_rgba_unmultiplied(20, 22, 32, 220));
        let info_w = (rect.width() * 0.3).clamp(200.0, 280.0);
        let info = Rect::from_min_size(rect.min, Vec2::new(info_w, rect.height())).shrink(10.0);
        let graph = Rect::from_min_max(
            Pos2::new(rect.left() + info_w, rect.top() + 8.0),
            rect.max - Vec2::new(8.0, 8.0),
        );
        p.rect_filled(graph, 3.0, Color32::from_black_alpha(110));
        draw_workout_graph(
            p,
            graph,
            &run.w,
            run.intensity,
            ftp,
            Some(run.t),
            &run.trace,
        );
        p.text(
            Pos2::new(graph.right() - 6.0, graph.top() + 4.0),
            Align2::RIGHT_TOP,
            format!(
                "{} {:.0}%   ·   {}",
                lang.t("wo.intensity"),
                run.intensity * 100.0,
                lang.t("wo.keys")
            ),
            FontId::proportional(11.0 * sc),
            Color32::from_white_alpha(200),
        );

        let x = info.left();
        let mut y = info.top();
        let Some((i, dt)) = run.current() else {
            p.text(
                info.left_center(),
                Align2::LEFT_CENTER,
                lang.t("wo.completed"),
                FontId::proportional(20.0 * sc),
                WHITE,
            );
            return;
        };
        let n = run.w.steps.len();
        let st = run.w.steps[i];
        let pct = st.at(dt) * run.intensity;
        let tw = pct * ftp;
        let grey = Color32::from_gray(185);

        p.text(
            Pos2::new(x, y),
            Align2::LEFT_TOP,
            format!(
                "{} {}/{}   ·   {}   ·   {:.0}% FTP",
                lang.t("wo.interval"),
                i + 1,
                n,
                zone_name(pct),
                pct * 100.0
            ),
            FontId::proportional(12.0 * sc),
            grey,
        );
        y += 16.0 * sc;
        p.text(
            Pos2::new(x, y),
            Align2::LEFT_TOP,
            format!("{tw:.0} W"),
            FontId::proportional(30.0 * sc),
            zone_color(pct),
        );
        y += 34.0 * sc;

        let act = if self.ride_virtual {
            self.power_w as f64
        } else {
            live.power_w as f64
        };
        let dev = if tw > 1.0 { (act / tw - 1.0).abs() } else { 0.0 };
        let act_col = if dev <= 0.05 {
            Color32::from_rgb(110, 210, 90)
        } else if dev <= 0.10 {
            Color32::from_rgb(240, 200, 40)
        } else {
            Color32::LIGHT_RED
        };
        p.text(
            Pos2::new(x, y),
            Align2::LEFT_TOP,
            format!("{} {act:.0} W", lang.t("wo.actual")),
            FontId::proportional(14.0 * sc),
            act_col,
        );
        y += 18.0 * sc;
        p.text(
            Pos2::new(x, y),
            Align2::LEFT_TOP,
            format!(
                "{} {}",
                fmt_time((st.duration - dt).ceil()),
                lang.t("wo.remaining")
            ),
            FontId::proportional(18.0 * sc),
            WHITE,
        );
        y += 22.0 * sc;
        let next = match run.w.steps.get(i + 1) {
            Some(nx) => format!(
                "{}: {:.0} W × {}",
                lang.t("wo.next"),
                nx.start * run.intensity * ftp,
                fmt_time(nx.duration)
            ),
            None => lang.t("wo.last").to_string(),
        };
        p.text(
            Pos2::new(x, y),
            Align2::LEFT_TOP,
            next,
            FontId::proportional(12.0 * sc),
            grey,
        );
    }

    fn pause_ui(&mut self, ui: &mut Ui, full: Rect) {
        let lang = self.cfg.lang;
        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, Color32::from_black_alpha(170));
        ui.interact(full, ui.scope_id().with("pause_block"), Sense::click());
        let rect = Rect::from_center_size(full.center(), Vec2::new(460.0, 440.0)); // più alto
        purple_panel(&p, rect);
        ui.interact(rect, ui.scope_id().with("pause_panel"), Sense::click());

        let title = if self.finished {
            lang.t("ride.finish")
        } else {
            lang.t("ride.pause")
        };
        p.text(
            Pos2::new(rect.center().x, rect.top() + 36.0),
            Align2::CENTER_CENTER,
            title,
            FontId::proportional(32.0),
            WHITE,
        );
        let ridden = (self.dist - self.start_dist).max(0.0);
        let avg = if self.elapsed > 1.0 {
            ridden / self.elapsed * 3.6
        } else {
            0.0
        };

        p.text(
            Pos2::new(rect.center().x, rect.top() + 86.0),
            Align2::CENTER_CENTER,
            format!(
                "{}: {}    {}: {:.2} km",
                lang.t("ride.time"),
                fmt_time(self.elapsed),
                lang.t("ride.distance"),
                ridden / 1000.0
            ),
            FontId::proportional(16.0),
            Color32::from_gray(225),
        );
        p.text(
            Pos2::new(rect.center().x, rect.top() + 110.0),
            Align2::CENTER_CENTER,
            format!(
                "{}: {:.1} km/h    D+: {:.0} m",
                lang.t("ride.speed"),
                avg,
                self.ascent_done
            ),
            FontId::proportional(16.0),
            Color32::from_gray(225),
        );

        let bw = 280.0;
        let bx = rect.center().x - bw / 2.0;
        let mut y = rect.top() + 146.0;

        // Pulsante "Riprendi"
        if !self.finished {
            let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bw, 46.0));
            if button(ui, r, lang.t("ride.continue"), GREEN, true).clicked() {
                self.pause_menu = false;
                self.riding = true;
            }
            y += 58.0;
        }

        // Pulsante "Esporta TCX"
        let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bw, 46.0));
        if button(
            ui,
            r,
            lang.t("ride.export_tcx"),
            Color32::from_rgb(60, 120, 200),
            true,
        )
        .clicked()
        {
            let route_name = self
                .selected
                .and_then(|i| self.routes.get(i))
                .map(|r| r.name.clone());
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("TCX", &["tcx"])
                .set_file_name(crate::tcx_filename(route_name.as_deref()))
                .save_file()
            {
                match crate::export_tcx(&self.ride_samples, &path) {
                    Ok(()) => self.msg = lang.t("ride.msg_exported").into(),
                    Err(e) => self.msg = format!("{}: {e}", lang.t("ride.export_error")),
                }
            }
        }
        y += 58.0;

        // Pulsante "Termina sessione" (solo se non finished)
        if !self.finished {
            let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bw, 46.0));
            if button(ui, r, lang.t("ride.end_session"), ORANGE, true).clicked() {
                self.riding = false;
                self.pause_menu = false;
                self.finished = false;
                let route_name = self
                    .selected
                    .and_then(|i| self.routes.get(i))
                    .map(|r| r.name.clone());
                if let Some(path) = rfd::FileDialog::new()
                    .add_filter("TCX", &["tcx"])
                    .set_file_name(crate::tcx_filename(route_name.as_deref()))
                    .save_file()
                {
                    match crate::export_tcx(&self.ride_samples, &path) {
                        Ok(()) => {
                            self.msg = lang.t("ride.msg_exported").into();
                            self.leave_ride();
                        }
                        Err(e) => {
                            self.msg = format!("{}: {e}", lang.t("ride.export_error"));
                        }
                    }
                }
            }
            y += 58.0;
        }

        // Pulsante "Nuovo percorso"
        let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bw, 46.0));
        let back = if self.run.is_some() {
            lang.t("ride.back_workouts")
        } else {
            lang.t("ride.new_route")
        };
        if button(ui, r, back, ORANGE, true).clicked() {
            self.leave_ride();
        }
        y += 58.0;

        // Pulsante "Esci dall'app"
        let r = Rect::from_min_size(Pos2::new(bx, y), Vec2::new(bw, 46.0));
        if button(ui, r, lang.t("ride.exit"), Color32::from_gray(110), true).clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// Plugin per disegnare la traccia del percorso e la posizione attuale sulla mappa.
struct RideTracePlugin {
    pos: walkers::Position,
    trace: Vec<walkers::Position>,
    clip: Rect,
}

impl walkers::Plugin for RideTracePlugin {
    fn run(
        self: Box<Self>,
        ui: &mut egui::Ui,
        response: &egui::Response,
        projector: &walkers::Projector,
        _map_memory: &walkers::MapMemory,
    ) {
        let clip = self.clip.intersect(response.rect);
        let painter = ui.painter().with_clip_rect(clip);

        if self.trace.len() >= 2 {
            let pts: Vec<Pos2> = self
                .trace
                .iter()
                .map(|p| projector.project(*p).to_pos2())
                .collect();
            painter.add(egui::Shape::line(
                pts,
                Stroke::new(3.0, Color32::from_rgb(60, 120, 220)),
            ));
        }

        let screen_pos = projector.project(self.pos).to_pos2();
        painter.circle_filled(screen_pos, 7.0, Color32::from_rgb(250, 210, 30));
        painter.circle_stroke(
            screen_pos,
            7.0,
            Stroke::new(2.0, Color32::from_rgb(60, 60, 60)),
        );
    }
}
