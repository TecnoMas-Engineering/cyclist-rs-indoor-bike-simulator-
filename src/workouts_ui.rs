// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Schermata "Allenamenti": libreria (workout integrati + personali), dettaglio con
//! grafico, elenco blocchi e scelta del percorso, editor, import/export .zwo.

use crate::i18n::Lang;
use crate::theme::*;
use crate::workout::{self, zone_color, zone_name, Step, Workout};
use crate::{App, Screen};
use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, Ui,
    UiBuilder, Vec2,
};
use std::path::PathBuf;

// ---------------------------------------------------------------- Disegno

fn ellipsize(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        s.to_string()
    } else {
        format!("{}...", s.chars().take(n.saturating_sub(3)).collect::<String>())
    }
}

/// Grafico a blocchi del workout colorato per zona.
/// `mult`: intensita' applicata; `at`: tempo corrente (oscura la parte fatta);
/// `trace`: potenza reale (t, W) sovrapposta come linea bianca.
pub fn draw_workout_graph(
    p: &Painter,
    rect: Rect,
    w: &Workout,
    mult: f64,
    ftp: f64,
    at: Option<f64>,
    trace: &[[f32; 2]],
) {
    let total = w.duration();
    if total <= 0.0 || rect.width() < 4.0 || rect.height() < 4.0 {
        return;
    }
    let ymax = (w.max_pct() * mult * 1.1).max(1.2);
    let x_of = |t: f64| rect.left() + rect.width() * (t / total).clamp(0.0, 1.0) as f32;
    let y_of = |pct: f64| rect.bottom() - rect.height() * (pct / ymax).clamp(0.0, 1.0) as f32;

    let mut t0 = 0.0;
    for s in &w.steps {
        let k = if s.is_ramp() {
            ((s.duration / total * rect.width() as f64 / 3.0).ceil() as usize).clamp(1, 60)
        } else {
            1
        };
        for j in 0..k {
            let a = s.duration * j as f64 / k as f64;
            let b = s.duration * (j + 1) as f64 / k as f64;
            let (pa, pb) = (s.at(a) * mult, s.at(b) * mult);
            let (xa, xb) = (x_of(t0 + a), x_of(t0 + b));
            let pts = vec![
                Pos2::new(xa, rect.bottom()),
                Pos2::new(xa, y_of(pa)),
                Pos2::new(xb, y_of(pb)),
                Pos2::new(xb, rect.bottom()),
            ];
            p.add(Shape::convex_polygon(
                pts,
                zone_color((pa + pb) / 2.0),
                Stroke::NONE,
            ));
        }
        t0 += s.duration;
    }

    // linea FTP
    let yf = y_of(1.0);
    p.extend(Shape::dashed_line(
        &[Pos2::new(rect.left(), yf), Pos2::new(rect.right(), yf)],
        Stroke::new(1.0, Color32::from_white_alpha(120)),
        6.0,
        4.0,
    ));
    if rect.height() >= 60.0 {
        p.text(
            Pos2::new(rect.left() + 3.0, yf - 2.0),
            Align2::LEFT_BOTTOM,
            "FTP",
            FontId::proportional(10.0),
            Color32::from_white_alpha(160),
        );
    }

    if let Some(at) = at {
        let x = x_of(at);
        p.rect_filled(
            Rect::from_min_max(rect.min, Pos2::new(x, rect.bottom())),
            0.0,
            Color32::from_black_alpha(110),
        );
        p.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(2.0, WHITE),
        );
    }

    if trace.len() >= 2 && ftp > 0.0 {
        let pts: Vec<Pos2> = trace
            .iter()
            .map(|q| Pos2::new(x_of(q[0] as f64), y_of(q[1] as f64 / ftp)))
            .collect();
        p.add(Shape::line(pts, Stroke::new(1.5, WHITE)));
    }
}

fn draw_card(p: &Painter, r: Rect, w: &Workout, ftp: f64, lang: Lang, hovered: bool) {
    p.rect_filled(
        r,
        6.0,
        if hovered {
            Color32::from_rgb(44, 52, 68)
        } else {
            Color32::from_rgb(30, 36, 48)
        },
    );
    p.rect_stroke(
        r,
        6.0,
        if hovered {
            Stroke::new(2.0, WHITE)
        } else {
            Stroke::new(1.0, Color32::from_white_alpha(50))
        },
        egui::StrokeKind::Inside,
    );
    p.text(
        r.left_top() + Vec2::new(10.0, 10.0),
        Align2::LEFT_TOP,
        ellipsize(&w.name, if w.builtin { 26 } else { 18 }),
        FontId::proportional(16.0),
        WHITE,
    );
    let (iff, tss) = w.stats();
    p.text(
        r.left_top() + Vec2::new(10.0, 34.0),
        Align2::LEFT_TOP,
        format!(
            "{:.0} min  ·  TSS {:.0}  ·  IF {:.2}",
            w.duration() / 60.0,
            tss,
            iff
        ),
        FontId::proportional(12.0),
        Color32::from_gray(200),
    );
    if !w.builtin {
        let tag = Rect::from_min_size(
            Pos2::new(r.right() - 72.0, r.top() + 9.0),
            Vec2::new(62.0, 16.0),
        );
        p.rect_filled(tag, 8.0, ORANGE);
        p.text(
            tag.center(),
            Align2::CENTER_CENTER,
            lang.t("wo.custom"),
            FontId::proportional(10.0),
            WHITE,
        );
    }
    let g = Rect::from_min_max(
        Pos2::new(r.left() + 10.0, r.top() + 56.0),
        Pos2::new(r.right() - 10.0, r.bottom() - 28.0),
    );
    p.rect_filled(g, 3.0, Color32::from_black_alpha(90));
    draw_workout_graph(p, g, w, 1.0, ftp, None, &[]);
    p.text(
        Pos2::new(r.left() + 10.0, r.bottom() - 14.0),
        Align2::LEFT_CENTER,
        format!(
            "{} {:.0} W  ·  {:.0} kJ",
            lang.t("wo.avg"),
            w.avg_pct() * ftp,
            w.work_kj(ftp)
        ),
        FontId::proportional(12.0),
        Color32::from_gray(190),
    );
}

// ---------------------------------------------------------------- Editor

#[derive(Clone)]
pub struct DraftStep {
    pub secs: f64,
    /// Percentuale FTP (0-300).
    pub from: f64,
    pub to: f64,
    pub ramp: bool,
}

impl DraftStep {
    fn from_step(s: &Step) -> Self {
        Self {
            secs: s.duration,
            from: (s.start * 100.0).round(),
            to: (s.end * 100.0).round(),
            ramp: s.is_ramp(),
        }
    }

    fn to_step(&self) -> Step {
        let to = if self.ramp { self.to } else { self.from };
        Step::ramp(self.secs, self.from / 100.0, to / 100.0)
    }
}

pub struct Editor {
    pub name: String,
    pub description: String,
    pub steps: Vec<DraftStep>,
    /// File del workout modificato (None = nuovo).
    pub path: Option<PathBuf>,
    pub rep_n: u32,
    pub rep_on_s: f64,
    pub rep_on_p: f64,
    pub rep_off_s: f64,
    pub rep_off_p: f64,
    pub error: String,
}

impl Editor {
    pub fn new() -> Self {
        Self {
            name: String::new(),
            description: String::new(),
            steps: vec![
                DraftStep {
                    secs: 600.0,
                    from: 45.0,
                    to: 75.0,
                    ramp: true,
                },
                DraftStep {
                    secs: 1200.0,
                    from: 85.0,
                    to: 85.0,
                    ramp: false,
                },
                DraftStep {
                    secs: 300.0,
                    from: 60.0,
                    to: 40.0,
                    ramp: true,
                },
            ],
            path: None,
            rep_n: 5,
            rep_on_s: 60.0,
            rep_on_p: 120.0,
            rep_off_s: 60.0,
            rep_off_p: 50.0,
            error: String::new(),
        }
    }

    /// `keep` = modifica dello stesso file; altrimenti copia (nuovo file).
    pub fn from_workout(w: &Workout, description: String, keep: bool) -> Self {
        let mut e = Self::new();
        e.name = if keep {
            w.name.clone()
        } else {
            format!("{} (2)", w.name)
        };
        e.description = description;
        e.steps = w.steps.iter().map(DraftStep::from_step).collect();
        e.path = if keep { w.path.clone() } else { None };
        e
    }

    fn to_workout(&self) -> Workout {
        Workout::new(
            self.name.trim(),
            self.description.trim(),
            self.steps
                .iter()
                .filter(|s| s.secs > 0.0)
                .map(DraftStep::to_step)
                .collect(),
        )
    }
}

/// "m:ss", "h:mm:ss" oppure secondi.
fn parse_mmss(s: &str) -> Option<f64> {
    let mut t = 0.0;
    for part in s.trim().split(':') {
        t = t * 60.0 + part.trim().parse::<f64>().ok()?;
    }
    Some(t)
}

fn secs_drag(v: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(v)
        .range(5.0..=14400.0)
        .speed(5.0)
        .custom_formatter(|v, _| fmt_time(v))
        .custom_parser(parse_mmss)
}

fn pct_drag(v: &mut f64) -> egui::DragValue<'_> {
    egui::DragValue::new(v)
        .range(0.0..=300.0)
        .speed(1.0)
        .suffix(" %")
}

// ---------------------------------------------------------------- Schermata

impl App {
    pub fn reload_workouts(&mut self) {
        self.workouts = workout::load_all();
    }

    pub fn workouts_screen(&mut self, ui: &mut Ui) {
        let lang = self.cfg.lang;
        let ftp = self.user.ftp.max(1) as f64;
        let full = ui.max_rect();
        let p = ui.painter().clone();
        background(&p, full);
        let modal = self.workout_sel.is_some() || self.workout_edit.is_some();
        self.sidebar(ui, full, modal, Screen::Workouts);

        p.text(
            Pos2::new(full.center().x + 40.0, full.top() + 34.0),
            Align2::CENTER_CENTER,
            lang.t("wo.title"),
            FontId::proportional(34.0),
            WHITE,
        );

        let x0 = full.left() + 116.0;
        p.text(
            Pos2::new(x0, full.top() + 84.0),
            Align2::LEFT_CENTER,
            format!("FTP {} W   ·   {:.0} kg", self.user.ftp, self.user.weight),
            FontId::proportional(20.0),
            WHITE,
        );
        p.text(
            Pos2::new(x0, full.top() + 108.0),
            Align2::LEFT_CENTER,
            lang.t("wo.ftp_hint"),
            FontId::proportional(13.0),
            Color32::from_gray(190),
        );

        let bw = 170.0;
        let imp_r = Rect::from_min_size(
            Pos2::new(full.right() - 16.0 - bw, full.top() + 76.0),
            Vec2::new(bw, 38.0),
        );
        let new_r = imp_r.translate(Vec2::new(-(bw + 10.0), 0.0));
        let new_clicked = button(ui, new_r, lang.t("wo.new"), GREEN, !modal).clicked();
        let imp_clicked = button(
            ui,
            imp_r,
            lang.t("wo.import"),
            Color32::from_rgb(60, 120, 200),
            !modal,
        )
        .clicked();

        // ---- Griglia schede
        let area = Rect::from_min_max(
            Pos2::new(x0, full.top() + 132.0),
            Pos2::new(full.right() - 16.0, full.bottom() - 40.0),
        );
        let card = Vec2::new(240.0, 180.0);
        let gap = 14.0;
        let cols = (((area.width() + gap) / (card.x + gap)).floor() as usize).max(1);
        let rows = self.workouts.len().div_ceil(cols);
        let mut clicked: Option<usize> = None;
        let sense = if modal { Sense::hover() } else { Sense::click() };
        let workouts = &self.workouts;
        let mut child = ui.new_child(UiBuilder::new().max_rect(area));
        egui::ScrollArea::vertical()
            .id_salt("wo_scroll")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let (grid, _) = ui.allocate_exact_size(
                    Vec2::new(area.width() - 12.0, rows as f32 * (card.y + gap)),
                    Sense::hover(),
                );
                for (i, w) in workouts.iter().enumerate() {
                    let r = Rect::from_min_size(
                        grid.min
                            + Vec2::new(
                                (i % cols) as f32 * (card.x + gap),
                                (i / cols) as f32 * (card.y + gap),
                            ),
                        card,
                    );
                    let resp = ui.interact(r, ui.scope_id().with(("wo_card", i)), sense);
                    draw_card(ui.painter(), r, w, ftp, lang, resp.hovered() && !modal);
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                }
            });

        if !self.msg.is_empty() {
            p.text(
                Pos2::new(x0, full.bottom() - 20.0),
                Align2::LEFT_CENTER,
                &self.msg,
                FontId::proportional(15.0),
                Color32::LIGHT_RED,
            );
        }

        if new_clicked {
            self.workout_edit = Some(Editor::new());
        }
        if imp_clicked {
            self.import_zwo_dialog();
        }
        if let Some(i) = clicked {
            self.workout_sel = Some(i);
            self.workout_confirm_del = false;
            self.msg.clear();
        }

        if self.workout_sel.is_some() {
            self.workout_dialog_ui(ui, full);
        }
        if self.workout_edit.is_some() {
            self.workout_editor_ui(ui, full);
        }
    }

    fn import_zwo_dialog(&mut self) {
        let lang = self.cfg.lang;
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Zwift workout", &["zwo"])
            .set_title(lang.t("wo.import"))
            .pick_file()
        else {
            return;
        };
        match workout::import_zwo(&path).and_then(|mut w| {
            workout::save(&mut w)?;
            Ok(w)
        }) {
            Ok(w) => {
                self.reload_workouts();
                self.workout_sel = self.workouts.iter().position(|x| x.path == w.path);
                self.workout_confirm_del = false;
                self.msg = format!("{}: {}", lang.t("wo.imported"), w.name);
            }
            Err(e) => self.msg = format!(".zwo: {e}"),
        }
    }

    fn workout_dialog_ui(&mut self, ui: &mut Ui, full: Rect) {
        let lang = self.cfg.lang;
        let ftp = self.user.ftp.max(1) as f64;
        let Some(i) = self.workout_sel else { return };
        let Some(w) = self.workouts.get(i).cloned() else {
            self.workout_sel = None;
            return;
        };
        let desc = if w.builtin {
            lang.t(&w.description).to_string()
        } else {
            w.description.clone()
        };

        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, Color32::from_black_alpha(160));
        ui.interact(full, ui.scope_id().with("wo_block"), Sense::click());

        let size = Vec2::new(
            (full.width() - 140.0).min(920.0),
            (full.height() - 40.0).min(600.0),
        );
        let rect = Rect::from_center_size(full.center() + Vec2::new(40.0, 0.0), size);
        purple_panel(&p, rect);
        ui.interact(rect, ui.scope_id().with("wo_panel"), Sense::click());

        p.text(
            Pos2::new(rect.left() + 24.0, rect.top() + 30.0),
            Align2::LEFT_CENTER,
            ellipsize(&w.name, 50),
            FontId::proportional(26.0),
            WHITE,
        );
        if !desc.is_empty() {
            let g = p.layout(
                desc.clone(),
                FontId::proportional(14.0),
                Color32::from_gray(215),
                rect.width() - 48.0,
            );
            p.galley(Pos2::new(rect.left() + 24.0, rect.top() + 50.0), g, WHITE);
        }
        let (iff, tss) = w.stats();
        p.text(
            Pos2::new(rect.left() + 24.0, rect.top() + 90.0),
            Align2::LEFT_CENTER,
            format!(
                "{} {}   ·   TSS {:.0}   ·   IF {:.2}   ·   {} {:.0} W   ·   {:.0} kJ",
                lang.t("wo.duration"),
                fmt_time(w.duration()),
                tss,
                iff,
                lang.t("wo.avg"),
                w.avg_pct() * ftp,
                w.work_kj(ftp)
            ),
            FontId::proportional(15.0),
            WHITE,
        );

        let graph = Rect::from_min_max(
            Pos2::new(rect.left() + 24.0, rect.top() + 108.0),
            Pos2::new(rect.right() - 24.0, rect.top() + 290.0),
        );
        p.rect_filled(graph, 4.0, Color32::from_black_alpha(120));
        draw_workout_graph(&p, graph.shrink(4.0), &w, 1.0, ftp, None, &[]);

        // ---- Elenco blocchi (sinistra)
        let list_rect = Rect::from_min_max(
            Pos2::new(rect.left() + 24.0, graph.bottom() + 12.0),
            Pos2::new(rect.center().x, rect.bottom() - 70.0),
        );
        let mut lc = ui.new_child(UiBuilder::new().max_rect(list_rect));
        lc.label(
            RichText::new(format!("{} ({})", lang.t("wo.steps"), w.steps.len()))
                .size(14.0)
                .color(WHITE),
        );
        egui::ScrollArea::vertical()
            .id_salt("wo_steps_list")
            .max_height((list_rect.height() - 24.0).max(40.0))
            .auto_shrink([false, false])
            .show(&mut lc, |ui| {
                for (k, s) in w.steps.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::new(10.0, 14.0), Sense::hover());
                        ui.painter().rect_filled(r, 2.0, zone_color(s.avg()));
                        let txt = if s.is_ramp() {
                            format!(
                                "{:>2}. {:>7}  {:>3.0}% → {:>3.0}%  ({:.0} → {:.0} W)",
                                k + 1,
                                fmt_time(s.duration),
                                s.start * 100.0,
                                s.end * 100.0,
                                s.start * ftp,
                                s.end * ftp
                            )
                        } else {
                            format!(
                                "{:>2}. {:>7}  {:>3.0}%  {}  ({:.0} W)",
                                k + 1,
                                fmt_time(s.duration),
                                s.start * 100.0,
                                zone_name(s.start),
                                s.start * ftp
                            )
                        };
                        ui.label(
                            RichText::new(txt)
                                .monospace()
                                .size(12.0)
                                .color(Color32::from_gray(230)),
                        );
                    });
                }
            });

        // ---- Percorso e modalita' (destra)
        let rc_rect = Rect::from_min_max(
            Pos2::new(rect.center().x + 20.0, graph.bottom() + 12.0),
            Pos2::new(rect.right() - 24.0, rect.bottom() - 70.0),
        );
        let mut rc = ui.new_child(UiBuilder::new().max_rect(rc_rect));
        rc.label(RichText::new(lang.t("wo.route")).size(14.0).color(WHITE));
        if self.workout_route.is_some_and(|k| k >= self.routes.len()) {
            self.workout_route = None;
        }
        let sel_text = self
            .workout_route
            .and_then(|k| self.routes.get(k))
            .map(|r| r.name.clone())
            .unwrap_or_else(|| lang.t("wo.no_route").to_string());
        let routes = &self.routes;
        let route_sel = &mut self.workout_route;
        egui::ComboBox::from_id_salt("wo_route")
            .width(rc_rect.width() - 10.0)
            .selected_text(sel_text)
            .show_ui(&mut rc, |ui| {
                ui.selectable_value(route_sel, None, lang.t("wo.no_route"));
                for (k, r) in routes.iter().enumerate() {
                    ui.selectable_value(route_sel, Some(k), r.name.as_str());
                }
            });
        if let Some(r) = self.workout_route.and_then(|k| self.routes.get(k)) {
            rc.label(
                RichText::new(format!("{:.1} km  ·  D+ {:.0} m", r.km, r.ascent))
                    .size(13.0)
                    .color(Color32::from_gray(220)),
            );
        }
        rc.add_space(10.0);
        let mode = if self.trainer_connected() {
            lang.t("wo.mode_erg")
        } else {
            lang.t("wo.mode_virtual")
        };
        rc.label(RichText::new(mode).size(13.0).color(Color32::from_gray(220)));
        rc.add_space(6.0);
        rc.label(
            RichText::new(lang.t("wo.keys"))
                .size(12.0)
                .color(Color32::from_gray(170)),
        );

        // ---- Pulsanti (da destra verso sinistra)
        let by = rect.bottom() - 56.0;
        let mut x = rect.right() - 24.0;
        let mut place = |w: f32| {
            x -= w;
            let r = Rect::from_min_size(Pos2::new(x, by), Vec2::new(w, 42.0));
            x -= 10.0;
            r
        };
        let r_start = place(130.0);
        let r_close = place(110.0);
        let r_export = place(140.0);
        let r_dup = place(110.0);
        let custom = if w.builtin {
            None
        } else {
            Some((place(110.0), place(120.0)))
        };

        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if button(ui, r_start, lang.t("wo.start"), ORANGE, true).clicked() {
            self.workout_sel = None;
            self.start_workout(i);
            return;
        }
        if button(
            ui,
            r_close,
            lang.t("wo.close"),
            Color32::from_gray(110),
            true,
        )
        .clicked()
            || esc
        {
            self.workout_sel = None;
        }
        if button(
            ui,
            r_export,
            lang.t("wo.export"),
            Color32::from_rgb(60, 120, 200),
            true,
        )
        .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Zwift workout", &["zwo"])
                .set_file_name(format!("{}.zwo", workout::safe_name(&w.name)))
                .save_file()
            {
                match std::fs::write(&path, workout::to_zwo(&w, &desc)) {
                    Ok(()) => self.msg = lang.t("wo.exported").into(),
                    Err(e) => self.msg = format!(".zwo: {e}"),
                }
            }
        }
        if button(
            ui,
            r_dup,
            lang.t("wo.duplicate"),
            Color32::from_rgb(90, 90, 140),
            true,
        )
        .clicked()
        {
            self.workout_edit = Some(Editor::from_workout(&w, desc.clone(), false));
            self.workout_sel = None;
        }
        if let Some((r_edit, r_del)) = custom {
            if button(ui, r_edit, lang.t("wo.edit"), GREEN, true).clicked() {
                self.workout_edit = Some(Editor::from_workout(&w, desc.clone(), true));
                self.workout_sel = None;
            }
            let label = if self.workout_confirm_del {
                lang.t("wo.confirm_delete")
            } else {
                lang.t("wo.delete")
            };
            if button(ui, r_del, label, DANGER, true).clicked() {
                if self.workout_confirm_del {
                    match workout::delete(&w) {
                        Ok(()) => {
                            self.workout_sel = None;
                            self.reload_workouts();
                            self.msg = lang.t("wo.deleted").into();
                        }
                        Err(e) => self.msg = e.to_string(),
                    }
                    self.workout_confirm_del = false;
                } else {
                    self.workout_confirm_del = true;
                }
            }
        }
    }

    fn workout_editor_ui(&mut self, ui: &mut Ui, full: Rect) {
        let lang = self.cfg.lang;
        let ftp = self.user.ftp.max(1) as f64;
        let Some(mut ed) = self.workout_edit.take() else {
            return;
        };

        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, Color32::from_black_alpha(160));
        ui.interact(full, ui.scope_id().with("wo_ed_block"), Sense::click());
        let size = Vec2::new(
            (full.width() - 140.0).min(920.0),
            (full.height() - 40.0).min(640.0),
        );
        let rect = Rect::from_center_size(full.center() + Vec2::new(40.0, 0.0), size);
        purple_panel(&p, rect);
        ui.interact(rect, ui.scope_id().with("wo_ed_panel"), Sense::click());

        p.text(
            Pos2::new(rect.center().x, rect.top() + 28.0),
            Align2::CENTER_CENTER,
            lang.t("wo.editor_title"),
            FontId::proportional(22.0),
            WHITE,
        );

        // anteprima
        let preview = ed.to_workout();
        let g = Rect::from_min_max(
            Pos2::new(rect.left() + 24.0, rect.top() + 54.0),
            Pos2::new(rect.right() - 24.0, rect.top() + 150.0),
        );
        p.rect_filled(g, 3.0, Color32::from_black_alpha(110));
        draw_workout_graph(&p, g.shrink(3.0), &preview, 1.0, ftp, None, &[]);
        let (iff, tss) = preview.stats();
        p.text(
            Pos2::new(g.right() - 6.0, g.top() + 4.0),
            Align2::RIGHT_TOP,
            format!(
                "{}  ·  TSS {:.0}  ·  IF {:.2}",
                fmt_time(preview.duration()),
                tss,
                iff
            ),
            FontId::proportional(12.0),
            WHITE,
        );

        let form = Rect::from_min_max(
            Pos2::new(rect.left() + 24.0, g.bottom() + 12.0),
            Pos2::new(rect.right() - 24.0, rect.bottom() - 66.0),
        );
        let mut f = ui.new_child(UiBuilder::new().max_rect(form));
        f.horizontal(|ui| {
            ui.label(lang.t("wo.name"));
            ui.add(egui::TextEdit::singleline(&mut ed.name).desired_width(240.0));
            ui.add_space(12.0);
            ui.label(lang.t("wo.description"));
            ui.add(egui::TextEdit::singleline(&mut ed.description).desired_width(f32::INFINITY));
        });
        f.add_space(6.0);

        // azione sulla riga: (indice, -1 su, +1 giu', 0 elimina)
        let mut action: Option<(usize, i32)> = None;
        let list_h = (form.height() - 110.0).max(80.0);
        let steps = &mut ed.steps;
        egui::ScrollArea::vertical()
            .id_salt("wo_editor_steps")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(&mut f, |ui| {
                egui::Grid::new("wo_editor_grid")
                    .striped(true)
                    .spacing([14.0, 6.0])
                    .show(ui, |ui| {
                        for h in [
                            "#",
                            lang.t("wo.duration"),
                            lang.t("wo.from"),
                            lang.t("wo.ramp"),
                            lang.t("wo.to"),
                            "W",
                            "",
                        ] {
                            ui.label(RichText::new(h).strong());
                        }
                        ui.end_row();
                        let n = steps.len();
                        for (k, s) in steps.iter_mut().enumerate() {
                            ui.label(format!("{}", k + 1));
                            ui.add(secs_drag(&mut s.secs));
                            ui.add(pct_drag(&mut s.from));
                            ui.checkbox(&mut s.ramp, "");
                            if s.ramp {
                                ui.add(pct_drag(&mut s.to));
                            } else {
                                s.to = s.from;
                                ui.label("-");
                            }
                            let txt = if s.ramp {
                                format!(
                                    "{:.0} → {:.0}",
                                    s.from / 100.0 * ftp,
                                    s.to / 100.0 * ftp
                                )
                            } else {
                                format!("{:.0}", s.from / 100.0 * ftp)
                            };
                            ui.label(
                                RichText::new(txt).color(zone_color((s.from + s.to) / 200.0)),
                            );
                            ui.horizontal(|ui| {
                                if ui.add_enabled(k > 0, egui::Button::new("↑").small()).clicked()
                                {
                                    action = Some((k, -1));
                                }
                                if ui
                                    .add_enabled(k + 1 < n, egui::Button::new("↓").small())
                                    .clicked()
                                {
                                    action = Some((k, 1));
                                }
                                if ui.small_button("X").clicked() {
                                    action = Some((k, 0));
                                }
                            });
                            ui.end_row();
                        }
                    });
            });
        if let Some((k, d)) = action {
            match d {
                0 => {
                    ed.steps.remove(k);
                }
                -1 => ed.steps.swap(k, k - 1),
                _ => ed.steps.swap(k, k + 1),
            }
        }

        f.add_space(8.0);
        f.horizontal(|ui| {
            if ui.button(lang.t("wo.add_block")).clicked() {
                ed.steps.push(DraftStep {
                    secs: 300.0,
                    from: 60.0,
                    to: 60.0,
                    ramp: false,
                });
            }
            if ui.button(lang.t("wo.add_ramp")).clicked() {
                ed.steps.push(DraftStep {
                    secs: 300.0,
                    from: 50.0,
                    to: 80.0,
                    ramp: true,
                });
            }
        });
        f.add_space(4.0);
        f.horizontal(|ui| {
            ui.label(lang.t("wo.reps"));
            ui.add(egui::DragValue::new(&mut ed.rep_n).range(1..=50));
            ui.add_space(8.0);
            ui.label(lang.t("wo.on"));
            ui.add(secs_drag(&mut ed.rep_on_s));
            ui.add(pct_drag(&mut ed.rep_on_p));
            ui.add_space(8.0);
            ui.label(lang.t("wo.off"));
            ui.add(secs_drag(&mut ed.rep_off_s));
            ui.add(pct_drag(&mut ed.rep_off_p));
            ui.add_space(8.0);
            if ui.button(lang.t("wo.add_reps")).clicked() {
                for _ in 0..ed.rep_n {
                    ed.steps.push(DraftStep {
                        secs: ed.rep_on_s,
                        from: ed.rep_on_p,
                        to: ed.rep_on_p,
                        ramp: false,
                    });
                    ed.steps.push(DraftStep {
                        secs: ed.rep_off_s,
                        from: ed.rep_off_p,
                        to: ed.rep_off_p,
                        ramp: false,
                    });
                }
            }
        });

        if !ed.error.is_empty() {
            p.text(
                Pos2::new(rect.left() + 24.0, rect.bottom() - 35.0),
                Align2::LEFT_CENTER,
                &ed.error,
                FontId::proportional(14.0),
                Color32::LIGHT_RED,
            );
        }

        let by = rect.bottom() - 56.0;
        let save_r = Rect::from_min_size(
            Pos2::new(rect.right() - 24.0 - 140.0, by),
            Vec2::new(140.0, 42.0),
        );
        let cancel_r = Rect::from_min_size(
            Pos2::new(save_r.left() - 120.0 - 10.0, by),
            Vec2::new(120.0, 42.0),
        );
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let mut close = false;
        if button(ui, save_r, lang.t("wo.save"), GREEN, true).clicked() {
            if ed.name.trim().is_empty() {
                ed.error = lang.t("wo.err_name").into();
            } else if ed.steps.is_empty() {
                ed.error = lang.t("wo.err_steps").into();
            } else {
                let mut w = ed.to_workout();
                w.path = ed.path.clone();
                match workout::save(&mut w) {
                    Ok(()) => {
                        self.reload_workouts();
                        self.workout_sel = self.workouts.iter().position(|x| x.path == w.path);
                        self.workout_confirm_del = false;
                        self.msg = lang.t("wo.saved").into();
                        close = true;
                    }
                    Err(e) => ed.error = e.to_string(),
                }
            }
        }
        if button(
            ui,
            cancel_r,
            lang.t("wo.cancel"),
            Color32::from_gray(110),
            true,
        )
        .clicked()
            || esc
        {
            close = true;
        }
        if !close {
            self.workout_edit = Some(ed);
        }
    }
}
