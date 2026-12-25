// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Schermata "Dispositivi collegati": cinque riquadri (controllo, potenza, cardio, cadenza, velocità),
//! interruttori ANT+/Bluetooth in basso a sinistra, dialogo di ricerca per ogni riquadro.

use crate::model::*;
use crate::theme::*;
use crate::{Action, App, Screen};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use std::time::Instant;

#[derive(Clone, Copy)]
enum Tile {
    Control,
    Power,
    Heart,
    Cadence,
    Speed,
}

impl Tile {
    fn title(self, lang: crate::i18n::Lang) -> &'static str {
        match self {
            Tile::Control => lang.t("dev.tile.control"),
            Tile::Power => lang.t("dev.tile.power"),
            Tile::Heart => lang.t("dev.tile.heart"),
            Tile::Cadence => lang.t("dev.tile.cadence"),
            Tile::Speed => lang.t("dev.tile.speed"),
        }
    }
}

struct TileView {
    role: Role,
    device: Option<(String, &'static str)>,
    state: LinkState,
    value: Option<(String, &'static str)>,
    removable: bool,
}

fn dev_label(d: &DeviceRef) -> (String, &'static str) {
    (d.name.clone(), d.transport.label())
}

fn tile_view(t: Tile, slots: &[Slot; 3], live: &Live) -> TileView {
    let tr = &slots[Role::Trainer.idx()];
    let trainer_ok = tr.state == LinkState::Connected;
    let from =
        |role: Role, s: &Slot, value: Option<(String, &'static str)>, removable: bool| TileView {
            role,
            device: s.device.as_ref().map(dev_label),
            state: s.state.clone(),
            value,
            removable,
        };
    match t {
        Tile::Control => from(Role::Trainer, tr, None, true),
        Tile::Power => from(
            Role::Trainer,
            tr,
            trainer_ok.then(|| (format!("{}", live.power_w), "W")),
            false,
        ),
        Tile::Speed => from(
            Role::Trainer,
            tr,
            trainer_ok.then(|| (format!("{:.1}", live.speed_kmh), "km/h")),
            false,
        ),
        Tile::Heart => {
            let s = &slots[Role::HeartRate.idx()];
            from(
                Role::HeartRate,
                s,
                (s.state == LinkState::Connected).then(|| (format!("{}", live.hr_bpm), "bpm")),
                true,
            )
        }
        Tile::Cadence => {
            let own = &slots[Role::Cadence.idx()];
            let (s, removable) = if own.device.is_some() || tr.device.is_none() {
                (own, true)
            } else {
                (tr, false)
            };
            let role = if removable {
                Role::Cadence
            } else {
                Role::Trainer
            };
            from(
                role,
                s,
                (s.state == LinkState::Connected)
                    .then(|| (format!("{:.0}", live.cadence_rpm), "rpm")),
                removable,
            )
        }
    }
}

/// Traduce i messaggi di stato dei backend in base alla lingua.
fn translate_status(lang: crate::i18n::Lang, msg: &str) -> String {
    if msg.is_empty() {
        return String::new();
    }
    match msg {
        m if m.starts_with("ANT+: chiavetta pronta") => lang.t("ant.stick_ready").into(),
        m if m.starts_with("ANT+: chiavetta ANT+ non trovata") => {
            lang.t("ant.stick_not_found").into()
        }
        m if m.starts_with("ANT+: ricerca in corso") => lang.t("ant.scanning").into(),
        m if m.starts_with("ANT+: ricerca ferma") => lang.t("ant.scan_stopped").into(),
        m if m.starts_with("ANT+: chiavetta persa") => lang.t("ant.dongle_lost").into(),
        m if m.starts_with("Bluetooth: ricerca in corso") => lang.t("ble.scanning").into(),
        m if m.starts_with("Bluetooth: ricerca ferma") => lang.t("ble.scan_stopped").into(),
        m if m.starts_with("Bluetooth: nessun adattatore") => lang.t("ble.no_adapter").into(),
        m if m.starts_with("Bluetooth: scansione non avviata") => lang.t("ble.scan_failed").into(),
        _ => msg.to_string(),
    }
}

impl App {
    pub fn devices_screen(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let p = ui.painter().clone();
        background(&p, full);
        let modal = self.device_dialog.is_some();
        let lang = self.cfg.lang;
        self.sidebar(ui, full, modal, Screen::Devices);
        let (slots, found, live, ble_status, ant_status, ble_ok, ant_ok) = {
            let h = self.hub.lock().unwrap();
            (
                h.slots.clone(),
                h.found.clone(),
                h.effective(Instant::now()),
                h.ble_status.clone(),
                h.ant_status.clone(),
                h.ble_ok,
                h.ant_ok,
            )
        };




        p.text(
            Pos2::new(full.center().x, full.top() + 40.0),
            Align2::CENTER_CENTER,
            lang.t("dev.title"),
            FontId::proportional(38.0),
            WHITE,
        );

        let tw = (full.width() * 0.22).clamp(200.0, 300.0);
        let th = tw * 0.68;
        let gap = tw * 0.12;
        let y0 = full.top() + 95.0;
        let y1 = y0 + th + gap;
        let row1 = [Tile::Control, Tile::Power, Tile::Heart];
        let row2 = [Tile::Cadence, Tile::Speed];
        let mut actions: Vec<Action> = Vec::new();
        let mut open_dialog: Option<Role> = None;
        for (row, y) in [(&row1[..], y0), (&row2[..], y1)] {
            let total = row.len() as f32 * tw + (row.len() as f32 - 1.0) * gap;
            let mut x = full.center().x - total / 2.0;
            for &t in row {
                let rect = Rect::from_min_size(Pos2::new(x, y), Vec2::new(tw, th));
                let tv = tile_view(t, &slots, &live);
                draw_tile(
                    ui,
                    rect,
                    t,
                    &tv,
                    !modal,
                    &mut actions,
                    &mut open_dialog,
                    lang,
                );
                x += tw + gap;
            }
        }
        if open_dialog.is_some() {
            self.device_dialog = open_dialog;
        }

        // ---- Interruttori interfacce (in basso a sinistra) ----
        let (bw, bh) = (60.0, 56.0);
        let by = full.bottom() - bh - 12.0;
        let mut changed = false;
        for (i, (label, enabled, ok, status)) in [
            ("ANT+", self.cfg.ant_enabled, ant_ok, &ant_status),
            ("BLE", self.cfg.ble_enabled, ble_ok, &ble_status),
        ]
        .into_iter()
        .enumerate()
        {
            let rect = Rect::from_min_size(
                Pos2::new(full.left() + 100.0 + i as f32 * (bw + 4.0), by),
                Vec2::new(bw, bh),
            );
            let id = ui.scope_id().with(("iface", label));
            let resp = ui.interact(
                rect,
                id,
                if modal {
                    Sense::hover()
                } else {
                    Sense::click()
                },
            );

            // Sfondo del pulsante
            let mut bg_col = if !enabled {
                Color32::from_gray(40)
            } else {
                match ok {
                    Some(true) => Color32::from_rgb(20, 60, 40),
                    Some(false) => Color32::from_rgb(80, 20, 20),
                    None => Color32::from_gray(60),
                }
            };
            if resp.hovered() {
                bg_col = lighten(bg_col, 20);
            }
            p.rect_filled(rect, 6.0, bg_col);
            p.rect_stroke(
                rect,
                6.0,
                Stroke::new(
                    1.0,
                    Color32::from_white_alpha(if enabled { 80 } else { 30 }),
                ),
                egui::StrokeKind::Inside,
            );

            let icon_h = bh * 0.65;
            let text_h = bh - icon_h;
            let icon_rect = Rect::from_min_size(rect.min, Vec2::new(bw, icon_h));
            let text_rect = Rect::from_min_size(
                Pos2::new(rect.left(), rect.top() + icon_h),
                Vec2::new(bw, text_h),
            );

            let icon = if i == 0 {
                &self.icon_ant
            } else {
                &self.icon_ble
            };
            if let Some(tex) = icon {
                let alpha = if enabled { 255 } else { 100 };
                let tint = Color32::from_white_alpha(alpha);

                let avail = icon_rect.shrink(4.0);
                let tex_size = tex.size_vec2();
                let scale = (avail.width() / tex_size.x).min(avail.height() / tex_size.y);
                let draw_size = tex_size * scale;
                let draw_rect = Rect::from_center_size(icon_rect.center(), draw_size);

                p.image(
                    tex.id(),
                    draw_rect,
                    Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                    tint,
                );
            }

            p.text(
                text_rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(11.0),
                if enabled {
                    WHITE
                } else {
                    Color32::from_gray(150)
                },
            );

            // Tooltip tradotto
            let tooltip = if status.is_empty() {
                lang.t("dev.click_toggle").to_string()
            } else {
                translate_status(lang, status)
            };
            let resp = resp.on_hover_text(&tooltip);

            if resp.clicked() {
                if i == 0 {
                    self.cfg.ant_enabled = !self.cfg.ant_enabled;
                } else {
                    self.cfg.ble_enabled = !self.cfg.ble_enabled;
                }
                changed = true;
            }
        }
        if changed {
            self.cfg.save();
            self.apply_scan();
        }

        // Messaggi di stato tradotti
        let mut st = Vec::new();
        if self.cfg.ant_enabled && !ant_status.is_empty() {
            st.push(translate_status(lang, &ant_status));
        }
        if self.cfg.ble_enabled && !ble_status.is_empty() {
            st.push(translate_status(lang, &ble_status));
        }
        if !st.is_empty() {
            p.text(
                Pos2::new(full.left() + 100.0 + 2.0 * (bw + 4.0), by + bh / 2.0),
                Align2::LEFT_CENTER,
                st.join("   |   "),
                FontId::proportional(13.0),
                Color32::from_gray(200),
            );
        }



        if let Some(role) = self.device_dialog {
            if let Some(a) = self.device_dialog_ui(ui, full, role, &slots, &found, ant_ok, ble_ok) {
                actions.push(a);
            }
        }

        for a in actions {
            self.apply_action(a);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn device_dialog_ui(
        &mut self,
        ui: &mut Ui,
        full: Rect,
        role: Role,
        slots: &[Slot; 3],
        found: &[Found],
        ant_ok: Option<bool>,
        ble_ok: Option<bool>,
    ) -> Option<Action> {
        let lang = self.cfg.lang;
        let p = ui.painter().clone();
        p.rect_filled(full, 0.0, Color32::from_black_alpha(160));
        ui.interact(full, ui.scope_id().with("dlg_block"), Sense::click());

        let rect = Rect::from_center_size(full.center(), Vec2::new(580.0, 440.0));
        purple_panel(&p, rect);
        ui.interact(rect, ui.scope_id().with("dlg_panel"), Sense::click());
        p.text(
            Pos2::new(rect.center().x, rect.top() + 30.0),
            Align2::CENTER_CENTER,
            format!(
                "{}: {}",
                lang.t("dev.search_title"),
                role.label().to_uppercase()
            ),
            FontId::proportional(22.0),
            WHITE,
        );

        let current = slots[role.idx()].device.as_ref();
        let candidates: Vec<&Found> = found
            .iter()
            .filter(|f| f.role == role && Some(&f.dev) != current)
            .collect();

        let mut result = None;
        if candidates.is_empty() {
            let mut msg = vec![lang.t("dev.searching").to_string()];
            if self.cfg.ant_enabled && ant_ok == Some(false) {
                msg.push(lang.t("dev.ant_unavailable").into());
            }
            if self.cfg.ble_enabled && ble_ok == Some(false) {
                msg.push(lang.t("dev.ble_unavailable").into());
            }
            if !self.cfg.ant_enabled && !self.cfg.ble_enabled {
                msg = vec![lang.t("dev.activate_radio").into()];
            }
            for (i, m) in msg.iter().enumerate() {
                p.text(
                    Pos2::new(rect.center().x, rect.center().y - 30.0 + i as f32 * 26.0),
                    Align2::CENTER_CENTER,
                    m,
                    FontId::proportional(if i == 0 { 18.0 } else { 14.0 }),
                    Color32::from_gray(220),
                );
            }
        }
        let row_h = 46.0;
        for (i, f) in candidates.iter().take(7).enumerate() {
            let r = Rect::from_min_size(
                Pos2::new(
                    rect.left() + 24.0,
                    rect.top() + 64.0 + i as f32 * (row_h + 4.0),
                ),
                Vec2::new(rect.width() - 48.0, row_h),
            );
            let resp = ui.interact(r, ui.scope_id().with(("cand", i)), Sense::click());
            let fill = if resp.hovered() {
                ORANGE
            } else {
                Color32::from_white_alpha(28)
            };
            p.rect_filled(r, 4.0, fill);
            p.text(
                Pos2::new(r.left() + 14.0, r.center().y),
                Align2::LEFT_CENTER,
                &f.dev.name,
                FontId::proportional(18.0),
                WHITE,
            );
            let sig = f.signal.map(|s| format!("  {s} dBm")).unwrap_or_default();
            p.text(
                Pos2::new(r.right() - 14.0, r.center().y),
                Align2::RIGHT_CENTER,
                format!("{}{}", f.dev.transport.label(), sig),
                FontId::proportional(14.0),
                Color32::from_gray(230),
            );
            if resp.clicked() {
                result = Some(Action::Use(role, f.dev.clone()));
            }
        }

        let cancel = Rect::from_center_size(
            Pos2::new(rect.center().x, rect.bottom() - 34.0),
            Vec2::new(120.0, 38.0),
        );
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if button(ui, cancel, lang.t("dev.cancel"), ORANGE, true).clicked()
            || esc
            || result.is_some()
        {
            self.device_dialog = None;
        }
        result
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_tile(
    ui: &mut Ui,
    rect: Rect,
    t: Tile,
    tv: &TileView,
    interactive: bool,
    actions: &mut Vec<Action>,
    open_dialog: &mut Option<Role>,
    lang: crate::i18n::Lang,
) {
    let p = ui.painter().clone();
    let has = tv.device.is_some();
    let failed = matches!(tv.state, LinkState::Failed(_));
    let mut base = if !has {
        GREY_TILE
    } else if failed {
        DANGER
    } else if tv.state == LinkState::Connected {
        GREEN_DARK // <-- VERDE SCURO quando è connesso
    } else {
        ORANGE // arancione quando è presente ma non ancora connesso
    };

    let id = ui.scope_id().with(("tile", t.title(lang)));
    let resp = ui.interact(
        rect,
        id,
        if interactive {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    if resp.hovered() && interactive {
        base = lighten(base, 14);
    }
    p.rect_filled(
        rect.translate(Vec2::new(3.0, 4.0)),
        0.0,
        Color32::from_black_alpha(90),
    );
    p.rect_filled(rect, 0.0, base);
    p.text(
        Pos2::new(rect.center().x, rect.top() + 16.0),
        Align2::CENTER_CENTER,
        t.title(lang),
        FontId::proportional(18.0),
        WHITE,
    );

    let bar_h = 38.0;
    let bar = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - bar_h), rect.max);
    let body_h = rect.height() - bar_h;

    let mut x_clicked = false;
    if let Some((name, transport)) = &tv.device {
        p.rect_filled(bar, 0.0, Color32::BLACK);
        p.text(
            Pos2::new(rect.center().x, rect.top() + 18.0 + body_h * 0.28),
            Align2::CENTER_CENTER,
            name,
            FontId::proportional(20.0),
            WHITE,
        );
        p.text(
            Pos2::new(rect.center().x, rect.top() + 18.0 + body_h * 0.28 + 20.0),
            Align2::CENTER_CENTER,
            *transport,
            FontId::proportional(13.0),
            Color32::from_white_alpha(200),
        );
        if let Some((v, unit)) = &tv.value {
            p.text(
                Pos2::new(rect.center().x, rect.top() + body_h * 0.72),
                Align2::CENTER_CENTER,
                v,
                FontId::proportional(32.0),
                WHITE,
            );
            p.text(
                Pos2::new(rect.center().x, rect.top() + body_h * 0.72 + 24.0),
                Align2::CENTER_CENTER,
                *unit,
                FontId::proportional(14.0),
                WHITE,
            );
        }
        let (txt, col) = match &tv.state {
            LinkState::Connected => (lang.t("dev.connected"), WHITE),
            LinkState::Connecting => (lang.t("dev.connecting"), Color32::YELLOW),
            LinkState::Failed(_) => (lang.t("dev.not_connected"), Color32::LIGHT_RED),
            LinkState::Idle => (lang.t("dev.not_connected"), Color32::from_gray(190)),
        };
        p.text(
            Pos2::new(bar.left() + 14.0, bar.center().y),
            Align2::LEFT_CENTER,
            txt,
            FontId::proportional(15.0),
            col,
        );
        if let LinkState::Failed(e) = &tv.state {
            let short: String = e.chars().take(34).collect();
            p.text(
                Pos2::new(rect.center().x, rect.bottom() - bar_h - 12.0),
                Align2::CENTER_CENTER,
                short,
                FontId::proportional(12.0),
                Color32::from_white_alpha(230),
            );
        }
        if tv.removable {
            let xr = Rect::from_center_size(
                Pos2::new(bar.right() - 26.0, bar.center().y),
                Vec2::splat(26.0),
            );
            let xr_resp = ui.interact(
                xr,
                ui.scope_id().with(("tilex", t.title(lang))),
                if interactive {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            p.rect_filled(
                xr,
                2.0,
                if xr_resp.hovered() {
                    Color32::from_gray(60)
                } else {
                    Color32::BLACK
                },
            );
            p.rect_stroke(
                xr,
                2.0,
                Stroke::new(1.0, Color32::from_gray(150)),
                egui::StrokeKind::Inside,
            );
            p.text(
                xr.center(),
                Align2::CENTER_CENTER,
                "X",
                FontId::proportional(14.0),
                WHITE,
            );
            x_clicked = xr_resp.clicked();
        }
    } else {
        p.text(
            Pos2::new(rect.center().x, rect.bottom() - 22.0),
            Align2::CENTER_CENTER,
            lang.t("dev.click_search"),
            FontId::proportional(16.0),
            WHITE,
        );
    }

    if x_clicked {
        actions.push(Action::Forget(tv.role));
    } else if resp.clicked() {
        if !has {
            *open_dialog = Some(tv.role);
        } else if failed || tv.state == LinkState::Idle {
            actions.push(Action::Reconnect(tv.role));
        }
    }
}

impl App {
    pub fn goto_routes(&mut self) {
        self.scanning = false;
        self.apply_scan();
        self.device_dialog = None;
        self.refresh_routes();
        self.screen = Screen::Routes;
    }

    pub fn goto_devices(&mut self) {
        self.scanning = true;
        self.apply_scan();
        self.screen = Screen::Devices;
    }
}
