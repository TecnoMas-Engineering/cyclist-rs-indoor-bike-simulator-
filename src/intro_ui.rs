// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Schermata introduttiva: immagine a tutto schermo con il titolo "cyclist-rs".
//! Si passa ai dispositivi solo con un clic o la pressione di un tasto.

use crate::theme::*;
use crate::{App, Screen};
use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, TextureOptions, Ui, Vec2,
};

const INTRO_JPG: &[u8] = include_bytes!("../assets/intro.jpg");

impl App {
    fn load_intro_tex(&mut self, ctx: &egui::Context) {
        if self.intro_tex.is_some() {
            return;
        }
        if let Ok(img) = image::load_from_memory(INTRO_JPG) {
            let rgba = img.to_rgba8();
            let size = [rgba.width() as usize, rgba.height() as usize];
            let ci = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
            self.intro_tex = Some(ctx.load_texture("intro", ci, TextureOptions::LINEAR));
        }
    }

    pub fn intro_screen(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.load_intro_tex(&ctx);
        let full = ui.max_rect();
        let p = ui.painter().clone();
        let t = self.intro_start.elapsed().as_secs_f32();

        // sfondo: immagine "cover"
        match &self.intro_tex {
            Some(tex) => {
                let sa = full.width() / full.height();
                let ia = tex.size()[0] as f32 / tex.size()[1] as f32;
                let uv = if ia > sa {
                    let f = sa / ia;
                    Rect::from_min_max(
                        Pos2::new((1.0 - f) / 2.0, 0.0),
                        Pos2::new((1.0 + f) / 2.0, 1.0),
                    )
                } else {
                    let f = ia / sa;
                    Rect::from_min_max(
                        Pos2::new(0.0, (1.0 - f) / 2.0),
                        Pos2::new(1.0, (1.0 + f) / 2.0),
                    )
                };
                p.image(tex.id(), full, uv, Color32::WHITE);
            }
            None => background(&p, full),
        }
        vgradient(
            &p,
            full,
            Color32::from_black_alpha(70),
            Color32::from_black_alpha(150),
        );

        // ---- Marchio aziendale in basso a sinistra ----
        p.text(
            Pos2::new(full.left() + 24.0, full.bottom() - 24.0),
            Align2::LEFT_BOTTOM,
            "TecnoMas Engineering®",
            FontId::proportional(14.0),
            Color32::from_white_alpha(160),
        );

        // ---- Versione software in basso a destra ----
        p.text(
            Pos2::new(full.right() - 24.0, full.bottom() - 24.0),
            Align2::RIGHT_BOTTOM,
            format!("v{}", env!("CARGO_PKG_VERSION")),
            FontId::proportional(14.0),
            Color32::from_white_alpha(160),
        );

        // titolo con dissolvenza e ombra
        let a = (t / 1.2).clamp(0.0, 1.0);
        let c = Pos2::new(full.center().x, full.top() + full.height() * 0.30);
        let f = FontId::proportional((full.height() * 0.13).clamp(60.0, 140.0));
        p.text(
            c + Vec2::new(4.0, 5.0),
            Align2::CENTER_CENTER,
            "Cyclist-rs",
            f.clone(),
            Color32::from_black_alpha((200.0 * a) as u8),
        );
        p.text(
            c,
            Align2::CENTER_CENTER,
            "Cyclist-rs",
            f,
            Color32::from_white_alpha((255.0 * a) as u8),
        );

        // invito lampeggiante
        if t > 1.5 {
            let pulse = 0.55 + 0.45 * (t * 2.5).sin();
            p.text(
                Pos2::new(full.center().x, full.bottom() - 48.0),
                Align2::CENTER_CENTER,
                self.cfg.lang.t("intro.start"),
                FontId::proportional(20.0),
                Color32::from_white_alpha((230.0 * pulse) as u8),
            );
        }

        // ---- Selettore lingua (pillola) in alto a destra ----
        let pill_w = 160.0;
        let pill_h = 40.0;
        let pill_x = full.right() - pill_w - 24.0;
        let pill_y = full.top() + 24.0;
        let pill_rect = Rect::from_min_size(Pos2::new(pill_x, pill_y), Vec2::new(pill_w, pill_h));

        // Sfondo della pillola (grigio scuro con bordo)
        p.rect_filled(pill_rect, pill_h / 2.0, Color32::from_rgb(50, 55, 65));
        p.rect_stroke(
            pill_rect,
            pill_h / 2.0,
            Stroke::new(1.0, Color32::from_gray(100)),
            egui::StrokeKind::Inside,
        );

        let langs = [crate::i18n::Lang::It, crate::i18n::Lang::En];
        let item_w = pill_w / 2.0;

        // Calcola i rettangoli per l'interazione
        let mut lang_rects: Vec<Rect> = Vec::new();
        for i in 0..langs.len() {
            lang_rects.push(Rect::from_min_size(
                Pos2::new(pill_rect.left() + i as f32 * item_w, pill_rect.top()),
                Vec2::new(item_w, pill_h),
            ));
        }

        // Gestione clic globale (esclude i pulsanti lingua)
        let pointer_pos = ctx.input(|i| i.pointer.interact_pos());
        let clicked = ctx.input(|i| i.pointer.primary_clicked());
        let pointer_in_lang =
            pointer_pos.is_some_and(|pos| lang_rects.iter().any(|r| r.contains(pos)));

        let resp_full = ui.interact(full, ui.scope_id().with("intro_click"), Sense::click());
        let key = ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, egui::Event::Key { pressed: true, .. }))
        });
        if !pointer_in_lang && (resp_full.clicked() || clicked || key) {
            self.intro_tex = None;
            self.screen = Screen::Devices;
            return;
        }
        // Tempo per l'animazione delle bandiere (aumenta ad ogni frame)
        let anim_time = ui.input(|i| i.time) as f32 * 3.0;

        // Disegna le opzioni e la "pillola" bianca di selezione
        for (i, lang) in langs.iter().enumerate() {
            let r = lang_rects[i];
            let active = self.cfg.lang == *lang;
            let resp = ui.interact(r, ui.scope_id().with(("lang", lang.label())), Sense::click());

            if active {
                let highlight_rect = r.shrink(4.0);
                p.rect_filled(
                    highlight_rect,
                    highlight_rect.height() / 2.0,
                    Color32::WHITE,
                );
                p.rect_stroke(
                    highlight_rect,
                    highlight_rect.height() / 2.0,
                    Stroke::new(1.0, Color32::from_gray(200)),
                    egui::StrokeKind::Inside,
                );
            }

            let txt_color = if active {
                Color32::BLACK
            } else {
                Color32::from_gray(200)
            };

            let content_x = r.left() + 16.0;
            let content_y = r.center().y;

            // Disegna bandiera (statica, ma ondulata)
            let flag_w = 24.0;
            let flag_h = 16.0;
            let flag_rect = Rect::from_min_size(
                Pos2::new(content_x, content_y - flag_h / 2.0),
                Vec2::new(flag_w, flag_h),
            );

            match lang {
                crate::i18n::Lang::It => {
                    let color_fn = |u: f32, _v: f32| -> Color32 {
                        if u < 0.33 {
                            Color32::from_rgb(0, 140, 69) // Verde
                        } else if u < 0.66 {
                            Color32::WHITE // Bianco
                        } else {
                            Color32::from_rgb(206, 43, 55) // Rosso
                        }
                    };
                    // time = 0.0 per avere l'onda statica
                    draw_waving_flag_custom(&p, flag_rect, &color_fn, 1.5, 6.0, anim_time, 60, 24);
                }
                crate::i18n::Lang::En => {
                    let color_fn = |u: f32, v: f32| -> Color32 {
                        let blue = Color32::from_rgb(1, 33, 105);
                        let white = Color32::WHITE;
                        let red = Color32::from_rgb(206, 43, 55);
                        let x = u - 0.5;
                        let y = v - 0.5;
                        let ax = x.abs();
                        let ay = y.abs();

                        // Croce centrale (San Giorgio)
                        let white_cross = 0.18;
                        let red_cross = 0.09;

                        // Diagonali (San Patrizio)
                        let diag1 = (y - x).abs();
                        let diag2 = (y + x).abs();
                        let diag_w = 0.08;
                        let diag_red = 0.04;

                        if ax < white_cross || ay < white_cross {
                            if ax < red_cross || ay < red_cross {
                                red
                            } else {
                                white
                            }
                        } else if diag1 < diag_w || diag2 < diag_w {
                            if diag1 < diag_red || diag2 < diag_red {
                                red
                            } else {
                                white
                            }
                        } else {
                            blue
                        }
                    };
                    // time = 0.0 per avere l'onda statica
                    draw_waving_flag_custom(&p, flag_rect, &color_fn, 1.5, 6.0, anim_time, 80, 32);
                }
            }

            let code = match lang {
                crate::i18n::Lang::It => "IT",
                crate::i18n::Lang::En => "EN",
            };
            p.text(
                Pos2::new(content_x + flag_w + 8.0, content_y),
                Align2::LEFT_CENTER,
                code,
                FontId::proportional(14.0),
                txt_color,
            );

            if resp.clicked() && !active {
                self.cfg.lang = *lang;
                self.cfg.save();
            }
        }
    }
}

/// Disegna una bandiera ondulante data una funzione che mappa (u, v) in [0,1]x[0,1] a un colore.
#[allow(clippy::too_many_arguments)]
fn draw_waving_flag_custom(
    p: &egui::Painter,
    rect: Rect,
    color_fn: &dyn Fn(f32, f32) -> Color32,
    wave_amp: f32,
    wave_freq: f32,
    time: f32,
    cols: usize,
    rows: usize,
) {
    let dx = rect.width() / cols as f32;
    let dy = rect.height() / rows as f32;

    for i in 0..cols {
        for j in 0..rows {
            let u0 = i as f32 / cols as f32;
            let u1 = (i + 1) as f32 / cols as f32;
            let v0 = j as f32 / rows as f32;
            let v1 = (j + 1) as f32 / rows as f32;

            // Offset verticale per l'onda (dipende da u, non da v)
            let y_off0 = (u0 * wave_freq + time).sin() * wave_amp;
            let y_off1 = (u1 * wave_freq + time).sin() * wave_amp;

            let p0 = Pos2::new(
                rect.left() + i as f32 * dx,
                rect.top() + j as f32 * dy + y_off0,
            );
            let p1 = Pos2::new(
                rect.left() + (i + 1) as f32 * dx,
                rect.top() + j as f32 * dy + y_off1,
            );
            let p2 = Pos2::new(
                rect.left() + (i + 1) as f32 * dx,
                rect.top() + (j + 1) as f32 * dy + y_off1,
            );
            let p3 = Pos2::new(
                rect.left() + i as f32 * dx,
                rect.top() + (j + 1) as f32 * dy + y_off0,
            );

            // Colore al centro del quadratino
            let u = (u0 + u1) / 2.0;
            let v = (v0 + v1) / 2.0;
            let color = color_fn(u, v);

            let mut mesh = egui::Mesh::default();
            mesh.colored_vertex(p0, color);
            mesh.colored_vertex(p1, color);
            mesh.colored_vertex(p2, color);
            mesh.colored_vertex(p3, color);
            mesh.add_triangle(0, 1, 2);
            mesh.add_triangle(0, 2, 3);
            p.add(egui::Shape::mesh(mesh));
        }
    }
}
