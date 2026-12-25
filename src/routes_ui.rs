// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Schermata "Percorsi": elenca i .rcx e permette di crearne di nuovi
//! a partire da una coppia GPX/FIT + video.

use crate::ride_ui::draw_profile_colored;
use crate::theme::*;
use crate::{App, Screen};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, UiBuilder, Vec2,
};

pub struct RouteItem {
    pub path: std::path::PathBuf,
    pub key: String,
    pub name: String,
    pub km: f64,
    pub ascent: f64,
    pub trace: Vec<[f32; 2]>,
    pub profile: Vec<f32>,
    /// Il .rcx contiene un video.
    pub has_video: bool,
    /// Percorso gratuito (scritta FREE in alto a sinistra).
    pub free: bool,
    /// Prezzo in euro se a pagamento (simbolo € in alto a sinistra).
    pub price: Option<f64>,
    /// Presente su disco; false = disponibile sul server, da scaricare.
    pub downloaded: bool,
    /// Incluso nel pacchetto di installazione (sola lettura, non eliminabile).
    pub system: bool,
}

/// Etichetta arrotondata con testo centrato.
fn pill(p: &Painter, r: Rect, fill: Color32, text: &str) {
    p.rect_filled(r, 8.0, fill);
    p.text(
        r.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(11.0),
        WHITE,
    );
}

/// Etichetta "a pagamento": moneta dorata con il simbolo € e, se noto, il prezzo.
fn paid_badge(p: &Painter, pos: Pos2, price: Option<f64>) {
    let gold = Color32::from_rgb(230, 175, 40);
    let txt = price.map(|v| format!("{v:.2}").replace('.', ","));
    let w = if txt.is_some() { 64.0 } else { 22.0 };
    let r = Rect::from_min_size(pos, Vec2::new(w, 18.0));
    p.rect_filled(r, 9.0, Color32::from_rgb(60, 45, 10));
    p.rect_stroke(r, 9.0, Stroke::new(1.0, gold), egui::StrokeKind::Inside);
    let c = Pos2::new(r.left() + 9.0, r.center().y);
    p.circle_filled(c, 7.0, gold);
    p.circle_stroke(c, 7.0, Stroke::new(1.0, Color32::from_rgb(150, 105, 10)));
    p.text(
        c,
        Align2::CENTER_CENTER,
        "€",
        FontId::proportional(10.0),
        Color32::from_rgb(60, 40, 0),
    );
    if let Some(t) = txt {
        p.text(
            Pos2::new(r.left() + 20.0, r.center().y),
            Align2::LEFT_CENTER,
            t,
            FontId::proportional(11.0),
            gold,
        );
    }
}

/// Icona disco (cilindro stilizzato): percorso scaricato.
fn icon_disk(p: &Painter, c: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(1.5, color);
    let w = r * 1.6;
    let h = r * 0.55;
    let top = Rect::from_center_size(c + Vec2::new(0.0, -r * 0.45), Vec2::new(w, h));
    let bot = Rect::from_center_size(c + Vec2::new(0.0, r * 0.45), Vec2::new(w, h));
    let ellipse = |rc: Rect| -> Vec<Pos2> {
        (0..=24)
            .map(|k| {
                let a = k as f32 / 24.0 * std::f32::consts::TAU;
                Pos2::new(
                    rc.center().x + a.cos() * rc.width() / 2.0,
                    rc.center().y + a.sin() * rc.height() / 2.0,
                )
            })
            .collect()
    };
    p.add(Shape::line(ellipse(top), st));
    let half: Vec<Pos2> = ellipse(bot).into_iter().take(13).collect();
    p.add(Shape::line(half, st));
    p.line_segment([top.left_center(), bot.left_center()], st);
    p.line_segment([top.right_center(), bot.right_center()], st);
}

/// Icona nuvola con freccia: percorso da scaricare.
fn icon_cloud(p: &Painter, c: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(1.5, color);
    p.circle_stroke(c + Vec2::new(-r * 0.45, r * 0.05), r * 0.4, st);
    p.circle_stroke(c + Vec2::new(r * 0.1, -r * 0.2), r * 0.55, st);
    p.circle_stroke(c + Vec2::new(r * 0.6, r * 0.1), r * 0.35, st);
    let a = c + Vec2::new(0.0, r * 0.1);
    let b = c + Vec2::new(0.0, r * 0.95);
    p.line_segment([a, b], st);
    p.line_segment([b, b + Vec2::new(-r * 0.3, -r * 0.3)], st);
    p.line_segment([b, b + Vec2::new(r * 0.3, -r * 0.3)], st);
}

fn ellipsize(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!(
            "{}...",
            s.chars().take(n.saturating_sub(3)).collect::<String>()
        )
    }
}

/// Tipo di una voce della sidebar: (funzione icona, etichetta, y, schermata di destinazione).
type SidebarItem = (fn(&Painter, Pos2, f32, Color32), &'static str, f32, Screen);
impl App {
            pub fn sidebar(&mut self, ui: &mut Ui, full: Rect, modal: bool, current: Screen) {
        let lang = self.cfg.lang;
        let p = ui.painter().clone();
        let col = Rect::from_min_max(full.min, Pos2::new(full.left() + 92.0, full.bottom()));
        p.rect_filled(col, 0.0, Color32::from_black_alpha(110));

        let items: [SidebarItem; 4] = [
            (icon_user, "User", full.top() + 20.0, Screen::User),
            (icon_devices, lang.t("routes.sidebar.devices"), full.top() + 110.0, Screen::Devices),
            (icon_routes, lang.t("routes.sidebar.routes"), full.top() + 200.0, Screen::Routes),
            (icon_workouts, "Workouts", full.top() + 290.0, Screen::Workouts),
        ];

        for (icon_fn, label, y, target) in items {
            // Pulsante più alto (70 px) per fare spazio a icona + testo
            let r = Rect::from_min_size(Pos2::new(full.left() + 8.0, y), Vec2::new(76.0, 70.0));
            let active = target == current;
            let resp = ui.interact(r, ui.scope_id().with(("side", label)), if modal { Sense::hover() } else { Sense::click() });
            if active {
                p.rect_filled(r, 6.0, WHITE);
            } else if resp.hovered() {
                p.rect_filled(r, 6.0, Color32::from_white_alpha(40));
            }

            // Icona centrata nella parte superiore del pulsante
            let icon_center = Pos2::new(r.center().x, r.top() + 26.0);
            let icon_color = if active { Color32::BLACK } else { WHITE };
            icon_fn(&p, icon_center, 20.0, icon_color);

            // Testo in basso, sotto l'icona (con margine)
            p.text(
                Pos2::new(r.center().x, r.bottom() - 8.0),
                Align2::CENTER_BOTTOM,
                label,
                FontId::proportional(11.0),
                if active { Color32::BLACK } else { Color32::from_gray(180) },
            );

            if resp.clicked() && !active {
                match target {
                    Screen::Devices => self.goto_devices(),
                    Screen::Workouts => self.screen = Screen::Workouts,
                    Screen::User => self.screen = Screen::User,
                    Screen::Routes => self.screen = Screen::Routes,
                    _ => {}
                }
            }
        }

        // Pulsante Esci (in basso, invariato)
        let r = Rect::from_min_size(Pos2::new(full.left() + 8.0, full.bottom() - 80.0), Vec2::new(76.0, 70.0));
        let resp = ui.interact(r, ui.scope_id().with("side_exit"), if modal { Sense::hover() } else { Sense::click() });
        if resp.hovered() {
            p.rect_filled(r, 6.0, Color32::from_white_alpha(40));
        }
        let icon_center = Pos2::new(r.center().x, r.top() + 26.0);
        icon_exit(&p, icon_center, 20.0, Color32::from_gray(200));
        p.text(
            Pos2::new(r.center().x, r.bottom() - 8.0),
            Align2::CENTER_BOTTOM,
            lang.t("routes.exit"),
            FontId::proportional(11.0),
            Color32::from_gray(180),
        );
        if resp.clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    pub fn routes_screen(&mut self, ui: &mut Ui) {
        let lang = self.cfg.lang;
        let full = ui.max_rect();
        let p = ui.painter().clone();
        background(&p, full);
        let modal = self.route_dialog || self.import_pending.is_some();
        self.sidebar(ui, full, modal, Screen::Routes);

        let x0 = full.left() + 116.0;
        p.text(
            Pos2::new(full.center().x + 40.0, full.top() + 34.0),
            Align2::CENTER_CENTER,
            lang.t("routes.title"),
            FontId::proportional(34.0),
            WHITE,
        );
        p.text(
            Pos2::new(x0, full.top() + 90.0),
            Align2::LEFT_CENTER,
            lang.t("routes.my"),
            FontId::proportional(24.0),
            WHITE,
        );

        let card_w = 142.0;
        let card_h = 260.0;
        let area = Rect::from_min_max(
            Pos2::new(x0, full.top() + 112.0),
            Pos2::new(full.right() - 16.0, full.top() + 112.0 + card_h + 22.0),
        );
        let mut clicked: Option<usize> = None;
        let mut import_gpx = false;
        let mut import_fit = false;

        let mut child = ui.new_child(UiBuilder::new().max_rect(area));
        egui::ScrollArea::horizontal()
            .id_salt("routes_scroll")
            .show(&mut child, |ui| {
                ui.horizontal(|ui| {
                               // Scheda "Crea .rcx" unificata
                let (r, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_h), if modal { Sense::hover() } else { Sense::click() });
                let p = ui.painter();
                p.rect_filled(r, 4.0, Color32::from_rgb(40, 90, 120));
                let inner = Rect::from_min_size(r.min + Vec2::new(10.0, 10.0), Vec2::new(card_w - 20.0, 110.0));
                let corners = [inner.left_top(), inner.right_top(), inner.right_bottom(), inner.left_bottom(), inner.left_top()];
                p.extend(Shape::dashed_line(&corners, Stroke::new(1.5, Color32::from_white_alpha(200)), 6.0, 4.0));

                // Titolo della scheda (dentro il riquadro tratteggiato)
                p.text(
                    Pos2::new(inner.center().x, inner.center().y - 20.0),
                    Align2::CENTER_CENTER,
                    lang.t("routes.create.title"),
                    FontId::proportional(14.0),
                    WHITE,
                );
                p.text(
                    Pos2::new(inner.center().x, inner.center().y),
                    Align2::CENTER_CENTER,
                    lang.t("routes.create.sub"),
                    FontId::proportional(14.0),
                    WHITE,
                );

                // Switch GPX/FIT posizionato sotto il riquadro tratteggiato (y = r.top() + 130)
                let switch_y = r.top() + 145.0;
                let switch_w = 60.0;
                let switch_h = 24.0;
                let gpx_rect = Rect::from_min_size(
                    Pos2::new(r.center().x - switch_w - 4.0, switch_y - switch_h / 2.0),
                    Vec2::new(switch_w, switch_h),
                );
                let fit_rect = Rect::from_min_size(
                    Pos2::new(r.center().x + 4.0, switch_y - switch_h / 2.0),
                    Vec2::new(switch_w, switch_h),
                );

                // Pulsante GPX
                let gpx_active = self.import_format == "gpx";
                p.rect_filled(gpx_rect, 4.0, if gpx_active { ORANGE } else { Color32::from_gray(80) });
                p.text(
                    gpx_rect.center(),
                    Align2::CENTER_CENTER,
                    "GPX",
                    FontId::proportional(12.0),
                    WHITE,
                );
                // Pulsante FIT
                let fit_active = self.import_format == "fit";
                p.rect_filled(fit_rect, 4.0, if fit_active { ORANGE } else { Color32::from_gray(80) });
                p.text(
                    fit_rect.center(),
                    Align2::CENTER_CENTER,
                    "FIT",
                    FontId::proportional(12.0),
                    WHITE,
                );

                // Gestione clic sui pulsanti dello switch
                let gpx_resp = ui.interact(gpx_rect, ui.scope_id().with("switch_gpx"), Sense::click());
                let fit_resp = ui.interact(fit_rect, ui.scope_id().with("switch_fit"), Sense::click());
                if gpx_resp.clicked() {
                    self.import_format = "gpx".into();
                }
                if fit_resp.clicked() {
                    self.import_format = "fit".into();
                }

                // Testo sotto (mostra il formato selezionato), posizionato più in basso
                let format_label = if self.import_format == "gpx" { "GPX + video" } else { "FIT + video" };
                p.text(
                    Pos2::new(r.center().x, r.top() + 180.0),
                    Align2::CENTER_CENTER,
                    format_label,
                    FontId::proportional(15.0),
                    WHITE,
                );

                // Bordo hover
                if resp.hovered() {
                    p.rect_stroke(r, 4.0, Stroke::new(2.0, WHITE), egui::StrokeKind::Outside);
                }
                if resp.clicked() {
                    if self.import_format == "gpx" {
                        import_gpx = true;
                    } else {
                        import_fit = true;
                    }
                }

                    // Schede .rcx esistenti
                    for (i, it) in self.routes.iter().enumerate() {
                        ui.add_space(6.0);
                        let (r, resp) = ui.allocate_exact_size(
                            Vec2::new(card_w, card_h),
                            if modal {
                                Sense::hover()
                            } else {
                                Sense::click()
                            },
                        );
                        let p = ui.painter();
                        let thumb = Rect::from_min_size(r.min, Vec2::new(card_w, 120.0));
                        vgradient(
                            p,
                            thumb,
                            Color32::from_rgb(35, 90, 70),
                            Color32::from_rgb(15, 35, 45),
                        );
                        draw_trace(
                            p,
                            thumb.shrink(14.0),
                            &it.trace,
                            Color32::from_rgb(120, 190, 255),
                            2.5,
                        );
                        // in alto a destra: video (se presente) e rcx
                        let mut ty = r.top() + 6.0;
                        if it.has_video {
                            pill(
                                p,
                                Rect::from_min_size(
                                    Pos2::new(r.right() - 46.0, ty),
                                    Vec2::new(40.0, 16.0),
                                ),
                                ORANGE,
                                "video",
                            );
                            ty += 20.0;
                        }
                        pill(
                            p,
                            Rect::from_min_size(
                                Pos2::new(r.right() - 46.0, ty),
                                Vec2::new(40.0, 16.0),
                            ),
                            Color32::from_rgb(60, 120, 200),
                            "rcx",
                        );
                        // in alto a sinistra: FREE oppure € (a pagamento)
                        if !it.free {
                            paid_badge(p, Pos2::new(r.left() + 6.0, r.top() + 5.0), it.price);
                        } else {
                            pill(
                                p,
                                Rect::from_min_size(
                                    Pos2::new(r.left() + 6.0, r.top() + 6.0),
                                    Vec2::new(40.0, 16.0),
                                ),
                                Color32::from_rgb(40, 160, 80),
                                lang.t("routes.free"),
                            );
                        }
                        // in basso nella miniatura: stato di download
                        let st_rect = Rect::from_min_size(
                            Pos2::new(r.left() + 6.0, thumb.bottom() - 24.0),
                            Vec2::new(card_w - 12.0, 20.0),
                        );
                        p.rect_filled(st_rect, 4.0, Color32::from_black_alpha(120));
                        let (txt, col) = if it.downloaded {
                            icon_disk(
                                p,
                                Pos2::new(st_rect.left() + 12.0, st_rect.center().y),
                                6.0,
                                Color32::from_rgb(140, 230, 140),
                            );
                            (lang.t("routes.on_disk"), Color32::from_rgb(170, 240, 170))
                        } else {
                            icon_cloud(
                                p,
                                Pos2::new(st_rect.left() + 12.0, st_rect.center().y - 2.0),
                                6.0,
                                Color32::from_rgb(150, 200, 255),
                            );
                            (lang.t("routes.to_download"), Color32::from_rgb(180, 215, 255))
                        };
                        p.text(
                            Pos2::new(st_rect.left() + 24.0, st_rect.center().y),
                            Align2::LEFT_CENTER,
                            txt,
                            FontId::proportional(11.0),
                            col,
                        );
                        let low = Rect::from_min_max(Pos2::new(r.left(), r.top() + 120.0), r.max);
                        vgradient(
                            p,
                            low,
                            Color32::from_rgb(20, 80, 55),
                            Color32::from_rgb(15, 40, 95),
                        );
                        p.text(
                            Pos2::new(low.left() + 8.0, low.top() + 22.0),
                            Align2::LEFT_CENTER,
                            ellipsize(&it.name, 16),
                            FontId::proportional(16.0),
                            WHITE,
                        );
                        p.text(
                            Pos2::new(low.left() + 8.0, low.top() + 50.0),
                            Align2::LEFT_CENTER,
                            format!("{:.1} km", it.km),
                            FontId::proportional(14.0),
                            Color32::from_gray(225),
                        );
                        p.text(
                            Pos2::new(low.left() + 8.0, low.top() + 70.0),
                            Align2::LEFT_CENTER,
                            format!("D+ {:.0} m", it.ascent),
                            FontId::proportional(14.0),
                            Color32::from_gray(225),
                        );
                        let pr = Rect::from_min_max(
                            Pos2::new(low.left() + 6.0, low.bottom() - 40.0),
                            Pos2::new(low.right() - 6.0, low.bottom() - 6.0),
                        );
                        let n = it.profile.len().max(2);
                        let pts: Vec<Pos2> = it
                            .profile
                            .iter()
                            .enumerate()
                            .map(|(k, v)| {
                                Pos2::new(
                                    pr.left() + pr.width() * k as f32 / (n - 1) as f32,
                                    pr.bottom() - pr.height() * v,
                                )
                            })
                            .collect();
                        if pts.len() >= 2 {
                            p.add(Shape::line(
                                pts,
                                Stroke::new(1.5, Color32::from_rgb(160, 150, 230)),
                            ));
                        }
                        if resp.hovered() {
                            p.rect_stroke(
                                r,
                                4.0,
                                Stroke::new(2.0, WHITE),
                                egui::StrokeKind::Outside,
                            );
                        }
                        if resp.clicked() {
                            clicked = Some(i);
                        }
                    }
                });
            });

        if self.routes.is_empty() {
            p.text(
                Pos2::new(x0, area.bottom() + 26.0),
                Align2::LEFT_CENTER,
                lang.t("routes.empty"),
                FontId::proportional(16.0),
                Color32::from_gray(210),
            );
        }
        if !self.msg.is_empty() {
            p.text(
                Pos2::new(x0, area.bottom() + 56.0),
                Align2::LEFT_CENTER,
                &self.msg,
                FontId::proportional(15.0),
                Color32::LIGHT_RED,
            );
        }

        // Apri i dialoghi di selezione file
        if import_gpx {
            if let Some(gpx) = rfd::FileDialog::new()
                .add_filter("GPX", &["gpx"])
                .set_title(lang.t("routes.select_gpx"))
                .pick_file()
            {
                if let Some(video) = rfd::FileDialog::new()
                    .add_filter("Video", &["mp4", "mkv", "webm", "mov", "avi"])
                    .set_title(lang.t("routes.select_video"))
                    .pick_file()
                {
                    self.import_pending = Some((gpx, video));
                    self.import_start_km = 0.0;
                    self.import_end_km = 0.0;
                }
            }
        }
        if import_fit {
            if let Some(fit) = rfd::FileDialog::new()
                .add_filter("FIT", &["fit"])
                .set_title(lang.t("routes.select_fit"))
                .pick_file()
            {
                if let Some(video) = rfd::FileDialog::new()
                    .add_filter("Video", &["mp4", "mkv", "webm", "mov", "avi"])
                    .set_title(lang.t("routes.select_video"))
                    .pick_file()
                {
                    self.import_pending = Some((fit, video));
                    self.import_start_km = 0.0;
                    self.import_end_km = 0.0;
                }
            }
        }

        if let Some(i) = clicked {
            self.select_route(i);
            self.route_dialog = self.route.is_some();
            self.start_km = 0.0;
            self.reality = 100.0;
        }

        if self.route_dialog {
            self.route_dialog_ui(ui, full);
        }
        if self.import_pending.is_some() {
            self.import_dialog_ui(ui, full);
        }
    }

    fn route_dialog_ui(&mut self, ui: &mut Ui, full: Rect) {
        let lang = self.cfg.lang;
        let Some(sel) = self.selected else {
            self.route_dialog = false;
            return;
        };
        if self.route.is_none() {
            self.route_dialog = false;
            return;
        }
        let name = self.routes[sel].name.clone();
        let km = self.routes[sel].km;
        let ascent = self.routes[sel].ascent;

        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, Color32::from_black_alpha(160));
        ui.interact(full, ui.scope_id().with("rd_block"), Sense::click());

        let rect = Rect::from_center_size(
            full.center() + Vec2::new(40.0, 0.0),
            Vec2::new(880.0, 560.0),
        );
        purple_panel(&p, rect);
        ui.interact(rect, ui.scope_id().with("rd_panel"), Sense::click());

        p.text(
            Pos2::new(rect.left() + 24.0, rect.top() + 32.0),
            Align2::LEFT_CENTER,
            ellipsize(&name, 40),
            FontId::proportional(26.0),
            WHITE,
        );
        p.text(
            Pos2::new(rect.left() + 24.0, rect.top() + 64.0),
            Align2::LEFT_CENTER,
            format!("{km:.1} km    D+ {ascent:.0} m"),
            FontId::proportional(16.0),
            Color32::from_gray(225),
        );

        let map = Rect::from_min_size(
            Pos2::new(rect.left() + 24.0, rect.top() + 84.0),
            Vec2::new(340.0, 250.0),
        );
        p.rect_filled(map, 4.0, Color32::from_rgb(222, 230, 235));
        let trace = self.routes[sel].trace.clone();
        draw_trace(
            &p,
            map.shrink(14.0),
            &trace,
            Color32::from_rgb(90, 80, 220),
            3.0,
        );
        if let (Some(a), Some(b)) = (trace.first(), trace.last()) {
            p.circle_filled(trace_pos(map.shrink(14.0), *a), 5.0, GREEN);
            p.circle_filled(
                trace_pos(map.shrink(14.0), *b),
                5.0,
                Color32::from_rgb(210, 40, 40),
            );
        }

        let prof = Rect::from_min_size(
            Pos2::new(rect.left() + 24.0, rect.top() + 350.0),
            Vec2::new(340.0, 120.0),
        );
        p.rect_filled(prof, 4.0, Color32::from_black_alpha(130));
        if let Some(r) = &self.route {
            let total = r.total();
            draw_profile_colored(
                &p,
                prof.shrink(4.0),
                r,
                0.0,
                total,
                Some(self.start_km as f64 * 1000.0),
                true,
            );
        }

        let rx = rect.left() + 392.0;
        let mut opts = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
            Pos2::new(rx, rect.top() + 90.0),
            Vec2::new(rect.right() - rx - 24.0, 240.0),
        )));

        let total_km = (km as f32).max(0.1);
        opts.add(
            egui::Slider::new(&mut self.start_km, 0.0..=(total_km - 0.05).max(0.0))
                .text(lang.t("routes.start_km")),
        );
        opts.add_space(10.0);
        opts.add(egui::Slider::new(&mut self.reality, 0.0..=100.0).text(lang.t("routes.reality")));
        opts.add_space(12.0);

        opts.label(
            egui::RichText::new(lang.t("routes.reality_info"))
                .size(14.0)
                .color(Color32::from_gray(200)),
        );

        let by = rect.bottom() - 56.0;
        let start = Rect::from_min_size(
            Pos2::new(rect.right() - 24.0 - 140.0, by),
            Vec2::new(140.0, 42.0),
        );
        let close = Rect::from_min_size(
            Pos2::new(start.left() - 120.0 - 10.0, by),
            Vec2::new(120.0, 42.0),
        );

        if button(ui, start, lang.t("routes.start"), ORANGE, true).clicked() {
            self.route_dialog = false;
            self.enter_ride();
        }
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if button(
            ui,
            close,
            lang.t("routes.close"),
            Color32::from_gray(110),
            true,
        )
        .clicked()
            || esc
        {
            self.route_dialog = false;
        }
    }

    fn import_dialog_ui(&mut self, ui: &mut Ui, full: Rect) {
        let Some((gpx, video)) = self.import_pending.clone() else {
            return;
        };

        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, Color32::from_black_alpha(160));
        ui.interact(full, ui.scope_id().with("import_block"), Sense::click());

        let rect = Rect::from_center_size(full.center(), Vec2::new(500.0, 400.0));
        purple_panel(&p, rect);
        ui.interact(rect, ui.scope_id().with("import_panel"), Sense::click());

        p.text(
            Pos2::new(rect.center().x, rect.top() + 30.0),
            Align2::CENTER_CENTER,
            "Crea .rcx",
            FontId::proportional(22.0),
            WHITE,
        );

        p.text(
            Pos2::new(rect.left() + 24.0, rect.top() + 70.0),
            Align2::LEFT_CENTER,
            format!(
                "GPX: {}",
                gpx.file_name().unwrap_or_default().to_string_lossy()
            ),
            FontId::proportional(14.0),
            Color32::from_gray(220),
        );
        p.text(
            Pos2::new(rect.left() + 24.0, rect.top() + 90.0),
            Align2::LEFT_CENTER,
            format!(
                "Video: {}",
                video.file_name().unwrap_or_default().to_string_lossy()
            ),
            FontId::proportional(14.0),
            Color32::from_gray(220),
        );

        // Calcola la lunghezza del GPX (o FIT convertito)
        let total_km = if let Ok(r) = crate::route::Route::load(&gpx.to_string_lossy()) {
            (r.total() / 1000.0) as f32
        } else {
            0.0
        };

        let mut opts = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
            Pos2::new(rect.left() + 24.0, rect.top() + 120.0),
            Vec2::new(rect.width() - 48.0, 150.0),
        )));

        opts.label(
            egui::RichText::new(
                "Se il video non copre tutto il GPX, indica dove inizia e finisce:",
            )
            .size(13.0)
            .color(Color32::from_gray(220)),
        );
        opts.add_space(8.0);
        opts.add(
            egui::Slider::new(&mut self.import_start_km, 0.0..=total_km)
                .text("Il video inizia al km"),
        );
        opts.add_space(8.0);
        opts.add(
            egui::Slider::new(&mut self.import_end_km, self.import_start_km..=total_km)
                .text("Il video finisce al km"),
        );

        let by = rect.bottom() - 56.0;
        let create = Rect::from_min_size(
            Pos2::new(rect.right() - 24.0 - 140.0, by),
            Vec2::new(140.0, 42.0),
        );
        let cancel = Rect::from_min_size(
            Pos2::new(create.left() - 120.0 - 10.0, by),
            Vec2::new(120.0, 42.0),
        );

        if button(ui, create, "Crea", GREEN, true).clicked() {
            self.import_to_rcx(&gpx, &video);
            self.import_pending = None;
        }
        if button(ui, cancel, "Annulla", Color32::from_gray(110), true).clicked() {
            self.import_pending = None;
        }
    }
}
