// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

use crate::theme::*;
use crate::{App, Screen};
use eframe::egui::{self, Align2, FontId, Pos2, Rect, Ui, Vec2};

impl App {
    pub fn user_screen(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let p = ui.painter().clone();
        background(&p, full);

        self.sidebar(ui, full, false, Screen::User);

        // Titolo
        p.text(
            Pos2::new(full.center().x, full.top() + 40.0),
            Align2::CENTER_CENTER,
            "USER PROFILE",
            FontId::proportional(38.0),
            WHITE,
        );

        // Pannello centrale
        let panel = Rect::from_center_size(full.center() + Vec2::new(40.0, 0.0), Vec2::new(500.0, 350.0));
        purple_panel(&p, panel);

        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(panel.shrink(20.0)));
        child.vertical_centered(|ui| {
            ui.add_space(20.0);
            ui.horizontal(|ui| {
                ui.label("Name:");
                ui.text_edit_singleline(&mut self.user.name);
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label("FTP:");
                ui.add(egui::DragValue::new(&mut self.user.ftp).suffix(" W"));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label("Weight:");
                ui.add(egui::DragValue::new(&mut self.user.weight).suffix(" kg"));
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label("Units:");
                egui::ComboBox::from_id_salt("units")
                    .selected_text(&self.user.units)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.user.units, "Metric".into(), "Metric");
                        ui.selectable_value(&mut self.user.units, "Imperial".into(), "Imperial");
                    });
            });
            ui.add_space(30.0);
            let btn_rect = Rect::from_min_size(ui.cursor().min, Vec2::new(120.0, 40.0));
            if button(ui, btn_rect, "Save", GREEN, true).clicked() {
                crate::store::save_user(&self.user);
            }
        });
    }
}
