// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 TecnoMas Engineering

//! Colori e utilità di disegno per l'interfaccia dell'app.

use eframe::egui::{
    self, Align2, Color32, FontId, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, Ui, Vec2,
};

pub const ORANGE: Color32 = Color32::from_rgb(232, 150, 30);
pub const GREEN: Color32 = Color32::from_rgb(110, 190, 30);
pub const GREEN_DARK: Color32 = Color32::from_rgb(30, 100, 50); // <-- verde più scuro
pub const TEAL: Color32 = Color32::from_rgb(0, 150, 150);
pub const GREY_TILE: Color32 = Color32::from_rgb(160, 160, 160);
pub const DANGER: Color32 = Color32::from_rgb(170, 60, 40);
pub const WHITE: Color32 = Color32::WHITE;

pub fn lighten(c: Color32, amount: u8) -> Color32 {
    Color32::from_rgb(
        c.r().saturating_add(amount),
        c.g().saturating_add(amount),
        c.b().saturating_add(amount),
    )
}

/// Rettangolo con sfumatura verticale.
pub fn vgradient(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = egui::Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.right_bottom(), bottom);
    m.colored_vertex(r.left_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(0, 2, 3);
    p.add(Shape::mesh(m));
}

/// Sfondo scuro a tutta schermata: gradiente, montagne all'orizzonte,
/// strada diagonale (da sinistra verso il centro) che termina alla base
/// delle montagne, watermark.
pub fn background(p: &Painter, r: Rect) {
    let w = r.width();
    let h = r.height();

    // 1) Gradiente verticale di base
    vgradient(
        p,
        r,
        Color32::from_rgb(28, 58, 50),
        Color32::from_rgb(12, 14, 22),
    );

    // 2) Montagne all'orizzonte
    let horizon_y = r.top() + h * 0.38;
    draw_mountains(
        p,
        r.left(),
        w,
        horizon_y,
        h * 0.10,
        Color32::from_rgb(18, 34, 32),
        0.37,
    );
    draw_mountains(
        p,
        r.left(),
        w,
        horizon_y + h * 0.02,
        h * 0.07,
        Color32::from_rgb(12, 24, 24),
        0.71,
    );

    // 3) Strada diagonale: parte da sinistra in basso, converge verso il centro
    //    salendo, e termina ALLA BASE delle montagne (non più sopra).
    //
    //    La fine (top) è a `horizon_y + h * 0.03`, cioè il 3% SOTTO la base
    //    visibile delle montagne: la strada si "infila" nella base, senza
    //    però sparire del tutto.
    let road_top_y = horizon_y + h * 0.03;
    let road = vec![
        Pos2::new(r.left() + w * 0.05, r.bottom()),
        Pos2::new(r.left() + w * 0.45, road_top_y),
        Pos2::new(r.left() + w * 0.55, road_top_y),
        Pos2::new(r.left() + w * 0.35, r.bottom()),
    ];
    p.add(Shape::convex_polygon(
        road,
        Color32::from_white_alpha(14),
        Stroke::NONE,
    ));

    // 4) Watermark "cyclist-rs" in basso a destra
    p.text(
        Pos2::new(r.right() - 24.0, r.bottom() - 24.0),
        Align2::RIGHT_BOTTOM,
        "cyclist-rs",
        FontId::proportional(64.0),
        Color32::from_white_alpha(12),
    );
}
/// Disegna un profilo di montagne stilizzate come una sequenza di triangoli
/// alternati su/giù. `seed` cambia l'aspetto (0.0..1.0) per evitare che
/// i due strati siano identici.
fn draw_mountains(
    p: &Painter,
    left: f32,
    width: f32,
    baseline_y: f32,
    max_height: f32,
    color: Color32,
    seed: f32,
) {
    // numero di picchi proporzionale alla larghezza
    let n = ((width / 90.0) as usize).clamp(6, 14);
    let step = width / n as f32;

    let mut pts: Vec<Pos2> = Vec::with_capacity(n + 1);
    pts.push(Pos2::new(left, baseline_y));

    // PRNG deterministico semplice (LCG) per altezze "casuali" ma stabili
    let mut state: u32 = (seed * 1_000_003.0) as u32;
    let mut rand = || {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        (state >> 8) as f32 / ((1u32 << 24) as f32)
    };

    let mut up = true;
    for i in 0..n {
        let x = left + (i as f32 + 0.5) * step;
        // altezza variabile: tra 40% e 100% della max_height
        let hgt = max_height * (0.4 + 0.6 * rand());
        let y = if up {
            baseline_y - hgt
        } else {
            baseline_y + hgt * 0.15
        };
        pts.push(Pos2::new(x, y));
        up = !up;
    }
    pts.push(Pos2::new(left + width, baseline_y));

    p.add(Shape::convex_polygon(pts, color, Stroke::NONE));
}

/// Pannello verde scuro → blu per i dialoghi.
pub fn purple_panel(p: &Painter, r: Rect) {
    p.rect_filled(r, 10.0, Color32::from_rgb(10, 40, 30));
    vgradient(
        p,
        r.shrink(1.0),
        Color32::from_rgb(20, 60, 45),
        Color32::from_rgb(15, 35, 75),
    );
    p.rect_stroke(
        r,
        10.0,
        Stroke::new(1.0, Color32::from_white_alpha(60)),
        egui::StrokeKind::Inside,
    );
}

/// Pulsante rettangolare colorato con testo centrato.
/// Cambia colore se il mouse è sopra (hover) o se viene premuto (active).
pub fn button(ui: &mut Ui, rect: Rect, label: &str, color: Color32, enabled: bool) -> Response {
    let id = ui
        .scope_id()
        .with(("btn", label, rect.min.x as i32, rect.min.y as i32));
    let resp = ui.interact(
        rect,
        id,
        if enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );

    // Sfondo: normale, hover o premuto
    let fill = if !enabled {
        Color32::from_gray(90)
    } else if resp.is_pointer_button_down_on() {
        // Effetto "premuto": scurisci di 40
        Color32::from_rgb(
            color.r().saturating_sub(40),
            color.g().saturating_sub(40),
            color.b().saturating_sub(40),
        )
    } else if resp.hovered() {
        lighten(color, 25)
    } else {
        color
    };

    let p = ui.painter();
    p.rect_filled(rect, 4.0, fill);

    // Bordo più scuro se premuto (per dare profondità)
    if enabled && resp.is_pointer_button_down_on() {
        p.rect_stroke(
            rect,
            4.0,
            Stroke::new(2.0, Color32::from_black_alpha(100)),
            egui::StrokeKind::Inside,
        );
    }

    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(18.0),
        WHITE,
    );
    resp
}

/// Colore per fasce di pendenza.
pub fn slope_color(g: f64) -> Color32 {
    if g < 1.0 {
        Color32::from_rgb(120, 130, 140)
    } else if g < 3.0 {
        Color32::from_rgb(110, 190, 60)
    } else if g < 6.0 {
        Color32::from_rgb(240, 210, 50)
    } else if g < 9.0 {
        Color32::from_rgb(240, 150, 40)
    } else if g < 12.0 {
        Color32::from_rgb(225, 70, 50)
    } else {
        Color32::from_rgb(150, 40, 110)
    }
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

/// Ingranaggio disegnato a mano (evita glifi non presenti nei font di egui).
pub fn gear(p: &Painter, c: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(r * 0.28, color);
    p.circle_stroke(c, r * 0.55, st);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let d = Vec2::new(a.cos(), a.sin());
        p.line_segment([c + d * r * 0.7, c + d * r], st);
    }
}

/// Posizione in pixel di un punto normalizzato [0,1]^2 dentro `rect` (quadrato centrato).
pub fn trace_pos(rect: Rect, t: [f32; 2]) -> Pos2 {
    let side = rect.width().min(rect.height());
    let o = rect.center() - Vec2::splat(side / 2.0);
    Pos2::new(o.x + t[0] * side, o.y + t[1] * side)
}

/// Disegna una traccia normalizzata dentro `rect`.
pub fn draw_trace(p: &Painter, rect: Rect, trace: &[[f32; 2]], color: Color32, width: f32) {
    let pts: Vec<Pos2> = trace.iter().map(|t| trace_pos(rect, *t)).collect();
    if pts.len() >= 2 {
        p.add(Shape::line(pts, Stroke::new(width, color)));
    }
}
/// Icona "Dispositivi": un piccolo schermo con onde di segnale.
pub fn icon_devices(p: &Painter, c: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(r * 0.12, color);
    // Schermo
    let w = r * 0.7;
    let h = r * 0.9;
    let rect = Rect::from_center_size(c + Vec2::new(0.0, -r * 0.1), Vec2::new(w, h));
    p.rect_stroke(rect, 3.0, st, egui::StrokeKind::Inside);
    // Onde di segnale (tre archi a destra)
    let base = c + Vec2::new(w / 2.0, -r * 0.1);
    for i in 1..=3 {
        let rad = r * 0.2 * i as f32;
        // Disegna solo la metà destra dell'arco
        p.add(Shape::line(
            (0..=8)
                .map(|k| {
                    let angle =
                        -std::f32::consts::FRAC_PI_2 + (k as f32 / 8.0) * std::f32::consts::PI;
                    base + Vec2::new(angle.cos() * rad, angle.sin() * rad)
                })
                .collect(),
            st,
        ));
    }
}

/// Icona "Percorsi": due segnaposto (pin) collegati da una linea a zig-zag.
pub fn icon_routes(p: &Painter, c: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(r * 0.15, color);

    // Funzione helper per disegnare un segnaposto (pin) più piccolo
    let draw_pin = |center: Pos2, size: f32| {
        let circle_r = size * 0.4; // Raggio del cerchio del pin
        let circle_c = center + Vec2::new(0.0, -size * 0.3);

        // Cerchio del pin
        p.circle_stroke(circle_c, circle_r, st);

        // Punta inferiore
        let tip = center + Vec2::new(0.0, size * 0.5);
        let left = circle_c + Vec2::new(-circle_r * 0.7, circle_r * 0.7);
        let right = circle_c + Vec2::new(circle_r * 0.7, circle_r * 0.7);
        p.line_segment([left, tip], st);
        p.line_segment([right, tip], st);
    };

    // Disegna i due segnaposto (molto più piccoli)
    let pin_size = r * 0.45; // Ridotto da 0.65 a 0.45
                             // Posizionati ai bordi opposti
    let top_right = c + Vec2::new(r * 0.6, -r * 0.4);
    let bottom_left = c + Vec2::new(-r * 0.6, r * 0.4);

    draw_pin(top_right, pin_size);
    draw_pin(bottom_left, pin_size);

    // Linea a zig-zag che li collega (più ampia e visibile)
    let path = vec![
        // Punta in basso a sinistra
        bottom_left + Vec2::new(0.0, pin_size * 0.5),
        // Primo zig (in alto al centro)
        c + Vec2::new(-r * 0.1, -r * 0.3),
        // Secondo zag (in basso a destra)
        c + Vec2::new(r * 0.1, r * 0.3),
        // Punta in alto a destra
        top_right + Vec2::new(0.0, pin_size * 0.5),
    ];
    p.add(Shape::line(path, st));
}

/// Icona "Esci": una porta con una freccia verso l'esterno.
pub fn icon_exit(p: &Painter, c: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(r * 0.12, color);
    // Porta (metà sinistra)
    let w = r * 0.7;
    let h = r * 1.0;
    let tl = c + Vec2::new(-w / 2.0, -h / 2.0);
    let tr = c + Vec2::new(0.0, -h / 2.0);
    let br = c + Vec2::new(0.0, h / 2.0);
    let bl = c + Vec2::new(-w / 2.0, h / 2.0);
    p.line_segment([tl, tr], st);
    p.line_segment([tr, br], st);
    p.line_segment([br, bl], st);
    p.line_segment([bl, tl], st);
    // Freccia verso destra
    let start = c + Vec2::new(w * 0.2, 0.0);
    let end = c + Vec2::new(w * 0.8, 0.0);
    p.line_segment([start, end], st);
    p.line_segment([end, end + Vec2::new(-w * 0.25, -h * 0.15)], st);
    p.line_segment([end, end + Vec2::new(-w * 0.25, h * 0.15)], st);
}
/// Icona "Workouts": un grafico a barre stilizzato.
pub fn icon_workouts(p: &Painter, c: Pos2, r: f32, color: Color32) {
    //let st = Stroke::new(r * 0.15, color);
    // Tre barre di altezze diverse
    let bar_w = r * 0.25;
    let gap = r * 0.15;
    let heights = [r * 0.5, r * 0.8, r * 0.6];
    let start_x = c.x - (3.0 * bar_w + 2.0 * gap) / 2.0;
    for (i, h) in heights.iter().enumerate() {
        let x = start_x + i as f32 * (bar_w + gap);
        let rect = Rect::from_min_size(
            Pos2::new(x, c.y + r * 0.4 - h),
            Vec2::new(bar_w, *h),
        );
        p.rect_filled(rect, 1.0, color);
    }
}

/// Icona "User": una persona stilizzata (testa + spalle).
pub fn icon_user(p: &Painter, c: Pos2, r: f32, color: Color32) {
    let st = Stroke::new(r * 0.15, color);
    // Testa (cerchio)
    p.circle_stroke(c + Vec2::new(0.0, -r * 0.3), r * 0.25, st);
    // Spalle (arco)
    let shoulder_y = c.y + r * 0.15;
    let shoulder_r = r * 0.45;
    let arc: Vec<Pos2> = (0..=10)
        .map(|i| {
            let angle = std::f32::consts::PI + (i as f32 / 10.0) * std::f32::consts::PI;
            Pos2::new(
                c.x + shoulder_r * angle.cos(),
                shoulder_y + shoulder_r * angle.sin(),
            )
        })
        .collect();
    p.add(Shape::line(arc, st));
}
