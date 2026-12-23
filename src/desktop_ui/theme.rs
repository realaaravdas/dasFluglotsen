//! Shared dark-glass design system: palette, egui visuals, buttons, chips, painter icons and the difficulty widget.
//! Everything is sized in egui points so it scales with `pixels_per_point` (1080p, 4K, HiDPI).

use crate::state::Difficulty;
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Painter, Pos2, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, TextStyle, Ui, Vec2,
};

// ------------------------------------------------------------------ palette
pub const AMBER: Color32 = Color32::from_rgb(255, 176, 32);
pub const AMBER_SOFT: Color32 = Color32::from_rgb(255, 205, 110);
pub const CYAN: Color32 = Color32::from_rgb(86, 200, 250);
pub const GREEN: Color32 = Color32::from_rgb(74, 222, 128);
pub const RED: Color32 = Color32::from_rgb(250, 92, 84);
pub const PURPLE: Color32 = Color32::from_rgb(192, 150, 252);
pub const TEXT: Color32 = Color32::from_rgb(232, 237, 245);
pub const TEXT_DIM: Color32 = Color32::from_rgb(168, 178, 196);
pub const TEXT_MUTE: Color32 = Color32::from_rgb(116, 126, 146);
pub const INK: Color32 = Color32::from_rgb(14, 16, 22);
pub const GLASS: Color32 = Color32::from_rgba_premultiplied(8, 12, 19, 226);
pub const GLASS_DEEP: Color32 = Color32::from_rgba_premultiplied(4, 7, 11, 240);
pub const LINE: Color32 = Color32::from_rgba_premultiplied(38, 40, 44, 38);
pub const LINE_STRONG: Color32 = Color32::from_rgba_premultiplied(70, 74, 82, 70);

pub fn rgba(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

/// Letter-spaced caps for headings (hair spaces between glyphs).
pub fn tracked(s: &str) -> String {
    s.chars().map(|c| c.to_string()).collect::<Vec<_>>().join("\u{200A}")
}

// ------------------------------------------------------------------ visuals
pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.override_text_color = None;
    v.panel_fill = Color32::TRANSPARENT;
    v.window_fill = GLASS;
    v.window_stroke = Stroke::new(1.0, LINE_STRONG);
    v.window_corner_radius = CornerRadius::same(4);
    v.menu_corner_radius = CornerRadius::same(3);
    v.extreme_bg_color = Color32::from_rgb(5, 8, 13);
    v.faint_bg_color = Color32::from_rgba_premultiplied(3, 3, 4, 8);
    v.hyperlink_color = AMBER_SOFT;
    v.warn_fg_color = AMBER;
    v.error_fg_color = RED;
    v.selection.bg_fill = rgba(AMBER, 70);
    v.selection.stroke = Stroke::new(1.0, AMBER);
    v.slider_trailing_fill = true;
    v.window_shadow = egui::Shadow { offset: [0, 10], blur: 34, spread: 2, color: Color32::from_black_alpha(150) };
    v.popup_shadow = egui::Shadow { offset: [0, 6], blur: 18, spread: 0, color: Color32::from_black_alpha(140) };

    let cr = CornerRadius::same(2);
    v.widgets.noninteractive.bg_fill = Color32::from_rgba_premultiplied(6, 9, 14, 180);
    v.widgets.noninteractive.weak_bg_fill = Color32::TRANSPARENT;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, LINE);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_DIM);
    v.widgets.noninteractive.corner_radius = cr;

    v.widgets.inactive.weak_bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 14);
    v.widgets.inactive.bg_fill = Color32::from_rgba_unmultiplied(255, 255, 255, 20);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 30));
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.corner_radius = cr;

    v.widgets.hovered.weak_bg_fill = rgba(AMBER, 44);
    v.widgets.hovered.bg_fill = rgba(AMBER, 56);
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, AMBER);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, Color32::WHITE);
    v.widgets.hovered.corner_radius = cr;
    v.widgets.hovered.expansion = 0.0;

    v.widgets.active.weak_bg_fill = AMBER;
    v.widgets.active.bg_fill = AMBER;
    v.widgets.active.bg_stroke = Stroke::new(1.0, AMBER_SOFT);
    v.widgets.active.fg_stroke = Stroke::new(1.5, INK);
    v.widgets.active.corner_radius = cr;
    v.widgets.active.expansion = 0.0;

    v.widgets.open = v.widgets.hovered;
    v
}

pub fn apply_theme(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.options_mut(|o| o.zoom_with_keyboard = false);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    style.visuals = visuals();
    style.spacing.item_spacing = vec2(8.0, 6.0);
    style.spacing.button_padding = vec2(12.0, 5.0);
    style.spacing.interact_size = vec2(36.0, 26.0);
    style.spacing.slider_width = 190.0;
    style.spacing.window_margin = egui::Margin::same(14);
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 9.0,
        floating_width: 5.0,
        floating_allocated_width: 4.0,
        handle_min_length: 28.0,
        bar_inner_margin: 3.0,
        bar_outer_margin: 2.0,
        ..egui::style::ScrollStyle::floating()
    };
    let ts = &mut style.text_styles;
    ts.insert(TextStyle::Small, FontId::new(12.0, FontFamily::Proportional));
    ts.insert(TextStyle::Body, FontId::new(14.5, FontFamily::Proportional));
    ts.insert(TextStyle::Button, FontId::new(14.0, FontFamily::Proportional));
    ts.insert(TextStyle::Heading, FontId::new(21.0, FontFamily::Proportional));
    ts.insert(TextStyle::Monospace, FontId::new(13.5, FontFamily::Monospace));
    ctx.set_style_of(egui::Theme::Dark, style);
}

// ------------------------------------------------------------------ frames
pub fn glass_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(GLASS)
        .stroke(Stroke::new(1.0, LINE_STRONG))
        .corner_radius(CornerRadius::same(4))
        .shadow(egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(130) })
        .inner_margin(egui::Margin::same(14))
}

/// A flat panel inside a glass surface.
pub fn card_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 9))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 24)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(egui::Margin::same(10))
}

/// Card with a coloured left rail (flight strips, alerts).
pub fn rail_frame(rail: Color32, fill_alpha: u8) -> egui::Frame {
    egui::Frame::NONE
        .fill(Color32::from_rgba_unmultiplied(255, 255, 255, fill_alpha))
        .stroke(Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22)))
        .corner_radius(CornerRadius::same(3))
        .inner_margin(egui::Margin { left: 14, right: 10, top: 8, bottom: 8 })
        .outer_margin(egui::Margin::ZERO)
        .shadow(egui::Shadow::NONE)
        .fill(Color32::from_rgba_unmultiplied(rail.r() / 6 + 6, rail.g() / 6 + 8, rail.b() / 6 + 12, fill_alpha.max(40)))
}

/// Paint the rail on the left edge of a response rect.
pub fn paint_rail(ui: &Ui, rect: Rect, col: Color32) {
    ui.painter().rect_filled(
        Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
        CornerRadius { nw: 3, sw: 3, ne: 0, se: 0 },
        col,
    );
}

pub fn section_label(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(tracked(&text.to_uppercase())).color(AMBER).size(11.5).strong());
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(Color32::WHITE).strong().size(18.0));
}

pub fn muted(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(TEXT_MUTE).size(12.5));
}

pub fn dim(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).color(TEXT_DIM));
}

/// Thin separator line with a little breathing room.
pub fn rule(ui: &mut Ui) {
    ui.add_space(2.0);
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 22));
    ui.add_space(2.0);
}

pub fn kv(ui: &mut Ui, k: &str, v: impl Into<String>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(k).color(TEXT_MUTE).size(12.5));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(v.into()).color(TEXT).monospace().size(12.5));
        });
    });
}

// ------------------------------------------------------------------ buttons / chips
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Primary,
    Go,
    Danger,
    Info,
    Ghost,
}

pub fn button(text: impl Into<String>, kind: Kind) -> egui::Button<'static> {
    let s: String = text.into();
    let rt = |c: Color32| RichText::new(s.clone()).color(c).strong().size(13.5);
    let b = match kind {
        Kind::Primary => egui::Button::new(rt(INK)).fill(AMBER).stroke(Stroke::NONE),
        Kind::Go => egui::Button::new(rt(INK)).fill(Color32::from_rgb(56, 206, 128)).stroke(Stroke::NONE),
        Kind::Danger => egui::Button::new(rt(Color32::WHITE)).fill(Color32::from_rgb(206, 58, 52)).stroke(Stroke::NONE),
        Kind::Info => egui::Button::new(rt(Color32::from_rgb(186, 230, 253)))
            .fill(rgba(CYAN, 34))
            .stroke(Stroke::new(1.0, rgba(CYAN, 150))),
        Kind::Ghost => egui::Button::new(RichText::new(s.clone()).color(TEXT).size(13.5)),
    };
    b.corner_radius(CornerRadius::same(2)).min_size(vec2(0.0, 28.0))
}

pub fn btn(ui: &mut Ui, text: impl Into<String>, kind: Kind) -> Response {
    ui.add(button(text, kind))
}

pub fn btn_on(ui: &mut Ui, enabled: bool, text: impl Into<String>, kind: Kind) -> Response {
    ui.add_enabled(enabled, button(text, kind))
}

/// Primary call-to-action: big tracked amber slab (main menu style).
pub fn cta(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(tracked(&text.to_uppercase())).color(INK).strong().size(14.0))
        .fill(AMBER)
        .stroke(Stroke::NONE)
        .corner_radius(CornerRadius::same(2))
}

/// Small status pill.
pub fn chip(ui: &mut Ui, text: &str, col: Color32) -> Response {
    let font = FontId::new(11.5, FontFamily::Monospace);
    let galley = ui.painter().layout_no_wrap(text.to_string(), font, col);
    let size = galley.size() + vec2(12.0, 5.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(2), rgba(col, 30));
    ui.painter().rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0, rgba(col, 120)), StrokeKind::Inside);
    ui.painter().galley(rect.center() - galley.size() * 0.5, galley, col);
    resp
}

/// A tab in a tab strip: label with an amber underline when selected. Returns clicked.
pub fn tab(ui: &mut Ui, selected: bool, label: &str, badge: Option<(usize, Color32)>) -> bool {
    let font = FontId::new(14.0, FontFamily::Proportional);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, TEXT);
    let badge_w = if badge.is_some() { 26.0 } else { 0.0 };
    let size = vec2(galley.size().x + 28.0 + badge_w, 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hov = resp.hovered();
    let col = if selected { Color32::WHITE } else if hov { TEXT } else { TEXT_DIM };
    if selected || hov {
        ui.painter().rect_filled(rect, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, if selected { 14 } else { 7 }));
    }
    if selected {
        ui.painter().rect_filled(
            Rect::from_min_size(pos2(rect.left(), rect.bottom() - 2.0), vec2(rect.width(), 2.0)),
            0.0,
            AMBER,
        );
    }
    let tp = pos2(rect.left() + 14.0, rect.center().y - galley.size().y * 0.5 - 1.0);
    ui.painter().galley(tp, galley, col);
    if let Some((n, bc)) = badge {
        if n > 0 {
            let c = pos2(rect.right() - 17.0, rect.center().y - 1.0);
            ui.painter().circle_filled(c, 9.0, bc);
            ui.painter().text(c, Align2::CENTER_CENTER, n.min(99).to_string(), FontId::new(11.0, FontFamily::Monospace), INK);
        }
    }
    resp.clicked()
}

// ------------------------------------------------------------------ icons
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Plus,
    Minus,
    Fit,
    Tower,
    Locate,
    Undo,
    Close,
    Check,
    Plane,
    Pause,
    Globe,
    Hold,
    Gate,
    Runway,
    Warn,
}

/// Draw a simple line icon centred at `c` inside a box of half-size `r`.
pub fn paint_icon(p: &Painter, c: Pos2, r: f32, icon: Icon, col: Color32) {
    let st = Stroke::new((r * 0.2).clamp(1.3, 2.4), col);
    let l = |a: Vec2, b: Vec2| {
        p.line_segment([c + a * r, c + b * r], st);
    };
    match icon {
        Icon::Plus => {
            l(vec2(-0.7, 0.0), vec2(0.7, 0.0));
            l(vec2(0.0, -0.7), vec2(0.0, 0.7));
        }
        Icon::Minus => l(vec2(-0.7, 0.0), vec2(0.7, 0.0)),
        Icon::Fit => {
            let k = 0.75;
            let e = 0.35;
            for (sx, sy) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                l(vec2(sx * k, sy * k), vec2(sx * (k - e), sy * k));
                l(vec2(sx * k, sy * k), vec2(sx * k, sy * (k - e)));
            }
            p.circle_filled(c, r * 0.14, col);
        }
        Icon::Tower => {
            l(vec2(-0.35, 0.8), vec2(-0.2, -0.1));
            l(vec2(0.35, 0.8), vec2(0.2, -0.1));
            l(vec2(-0.2, -0.1), vec2(0.2, -0.1));
            p.rect_stroke(Rect::from_center_size(c + vec2(0.0, -0.4) * r, vec2(1.3, 0.55) * r), 1.0, st, StrokeKind::Middle);
            l(vec2(0.0, -0.68), vec2(0.0, -0.95));
        }
        Icon::Locate => {
            p.circle_stroke(c, r * 0.5, st);
            p.circle_filled(c, r * 0.14, col);
            l(vec2(0.0, -0.95), vec2(0.0, -0.62));
            l(vec2(0.0, 0.95), vec2(0.0, 0.62));
            l(vec2(-0.95, 0.0), vec2(-0.62, 0.0));
            l(vec2(0.95, 0.0), vec2(0.62, 0.0));
        }
        Icon::Undo => {
            let mut pts = Vec::new();
            for i in 0..=12 {
                let a = -0.2 + i as f32 / 12.0 * 3.4;
                pts.push(c + vec2(a.cos(), -a.sin()) * r * 0.62 + vec2(0.0, r * 0.1));
            }
            p.add(egui::Shape::line(pts.clone(), st));
            let tip = pts[0];
            p.line_segment([tip, tip + vec2(-0.1, -0.5) * r], st);
            p.line_segment([tip, tip + vec2(-0.55, 0.05) * r], st);
        }
        Icon::Close => {
            l(vec2(-0.6, -0.6), vec2(0.6, 0.6));
            l(vec2(-0.6, 0.6), vec2(0.6, -0.6));
        }
        Icon::Check => {
            l(vec2(-0.7, 0.05), vec2(-0.25, 0.55));
            l(vec2(-0.25, 0.55), vec2(0.7, -0.5));
        }
        Icon::Plane => {
            let pts = vec![
                c + vec2(0.0, -1.0) * r,
                c + vec2(0.18, -0.3) * r,
                c + vec2(1.0, 0.25) * r,
                c + vec2(1.0, 0.5) * r,
                c + vec2(0.16, 0.2) * r,
                c + vec2(0.12, 0.7) * r,
                c + vec2(0.45, 0.92) * r,
                c + vec2(0.45, 1.0) * r,
                c + vec2(0.0, 0.88) * r,
                c + vec2(-0.45, 1.0) * r,
                c + vec2(-0.45, 0.92) * r,
                c + vec2(-0.12, 0.7) * r,
                c + vec2(-0.16, 0.2) * r,
                c + vec2(-1.0, 0.5) * r,
                c + vec2(-1.0, 0.25) * r,
                c + vec2(-0.18, -0.3) * r,
            ];
            p.add(egui::Shape::convex_polygon(pts, col, Stroke::NONE));
        }
        Icon::Pause => {
            p.rect_filled(Rect::from_center_size(c + vec2(-0.32, 0.0) * r, vec2(0.34, 1.3) * r), 1.0, col);
            p.rect_filled(Rect::from_center_size(c + vec2(0.32, 0.0) * r, vec2(0.34, 1.3) * r), 1.0, col);
        }
        Icon::Globe => {
            p.circle_stroke(c, r * 0.85, st);
            p.add(egui::Shape::line(
                (0..=16).map(|i| { let a = i as f32 / 16.0 * std::f32::consts::TAU; c + vec2(a.cos() * 0.38, a.sin() * 0.85) * r }).collect(),
                Stroke::new(st.width * 0.7, col),
            ));
            l(vec2(-0.85, 0.0), vec2(0.85, 0.0));
        }
        Icon::Hold => {
            // double bar: runway hold-short marking
            l(vec2(-0.85, -0.3), vec2(0.85, -0.3));
            l(vec2(-0.85, 0.3), vec2(0.85, 0.3));
        }
        Icon::Gate => {
            p.rect_stroke(Rect::from_center_size(c, vec2(1.3, 1.3) * r), 1.5, st, StrokeKind::Middle);
            p.circle_filled(c, r * 0.2, col);
        }
        Icon::Runway => {
            l(vec2(-0.5, 0.95), vec2(-0.25, -0.95));
            l(vec2(0.5, 0.95), vec2(0.25, -0.95));
            l(vec2(0.0, 0.8), vec2(0.0, 0.45));
            l(vec2(0.0, 0.1), vec2(0.0, -0.25));
        }
        Icon::Warn => {
            let pts = vec![c + vec2(0.0, -0.9) * r, c + vec2(0.95, 0.75) * r, c + vec2(-0.95, 0.75) * r, c + vec2(0.0, -0.9) * r];
            p.add(egui::Shape::line(pts, st));
            l(vec2(0.0, -0.35), vec2(0.0, 0.22));
            p.circle_filled(c + vec2(0.0, 0.48) * r, r * 0.1, col);
        }
    }
}

/// Square icon button with tooltip. `active` paints it as toggled on.
pub fn icon_button(ui: &mut Ui, icon: Icon, tip: &str, active: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::click());
    let hov = resp.hovered();
    let bg = if active {
        rgba(AMBER, 60)
    } else if hov {
        Color32::from_rgba_unmultiplied(255, 255, 255, 30)
    } else {
        Color32::from_rgba_unmultiplied(255, 255, 255, 12)
    };
    ui.painter().rect_filled(rect, CornerRadius::same(2), bg);
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(2),
        Stroke::new(1.0, if active || hov { AMBER } else { Color32::from_rgba_unmultiplied(255, 255, 255, 34) }),
        StrokeKind::Inside,
    );
    let col = if active || hov { Color32::WHITE } else { TEXT };
    paint_icon(ui.painter(), rect.center(), 7.5, icon, col);
    resp.on_hover_text(tip)
}

// ------------------------------------------------------------------ difficulty widget
pub fn tier_color(level: f32) -> Color32 {
    if level < 0.5 {
        mix(GREEN, AMBER, level / 0.5)
    } else {
        mix(AMBER, RED, (level - 0.5) / 0.5)
    }
}

/// Difficulty slider with the named tier and a plain-language summary of what changes.
pub fn difficulty_panel(ui: &mut Ui, d: &mut Difficulty, show_details: bool) {
    let col = tier_color(d.level);
    ui.horizontal(|ui| {
        ui.label(RichText::new(d.name()).color(col).strong().size(20.0));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new(format!("{:.0}%", d.level * 100.0)).color(TEXT_DIM).monospace().size(13.0));
        });
    });
    ui.add_space(2.0);
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 30.0), Sense::click_and_drag());
    if resp.dragged() || resp.clicked() {
        if let Some(p) = resp.interact_pointer_pos() {
            let t = ((p.x - rect.left() - 8.0) / (rect.width() - 16.0)).clamp(0.0, 1.0);
            // snap gently to 5% steps
            d.level = (t * 20.0).round() / 20.0;
        }
    }
    let p = ui.painter();
    let track = Rect::from_min_max(pos2(rect.left() + 8.0, rect.center().y - 3.0), pos2(rect.right() - 8.0, rect.center().y + 3.0));
    // gradient track in segments
    let n = 40;
    for i in 0..n {
        let t0 = i as f32 / n as f32;
        let t1 = (i + 1) as f32 / n as f32;
        let seg = Rect::from_min_max(
            pos2(track.left() + track.width() * t0, track.top()),
            pos2(track.left() + track.width() * t1 + 0.5, track.bottom()),
        );
        let lit = t1 <= d.level + 0.0001;
        p.rect_filled(seg, 0.0, if lit { tier_color(t0) } else { rgba(tier_color(t0), 50) });
    }
    // tier boundaries
    for b in [0.2_f32, 0.45, 0.7, 0.9] {
        let x = track.left() + track.width() * b;
        p.line_segment([pos2(x, track.top() - 5.0), pos2(x, track.bottom() + 5.0)], Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 255, 255, 70)));
    }
    let hx = track.left() + track.width() * d.level;
    p.circle_filled(pos2(hx, track.center().y), 9.0, Color32::from_rgb(10, 14, 22));
    p.circle_stroke(pos2(hx, track.center().y), 9.0, Stroke::new(2.0, col));
    p.circle_filled(pos2(hx, track.center().y), 3.5, col);
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("RELAXED").color(TEXT_MUTE).size(10.5));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(RichText::new("REALISTIC").color(TEXT_MUTE).size(10.5));
        });
    });
    if !show_details {
        return;
    }
    ui.add_space(4.0);
    let rowc = |ui: &mut Ui, k: &str, v: &str, c: Color32| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(k).color(TEXT_DIM).size(13.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                chip(ui, v, c);
            });
        });
    };
    rowc(ui, "Traffic volume", &format!("x{:.2}", d.traffic_mult()), if d.traffic_mult() > 1.2 { AMBER } else { GREEN });
    rowc(ui, "Taxi routing", if d.auto_taxi() { "AUTO ROUTE OK" } else { "YOU ROUTE" }, if d.auto_taxi() { GREEN } else { AMBER });
    rowc(ui, "Runway crossings", if d.crossing_clearance() { "YOU CLEAR" } else { "AUTOMATIC" }, if d.crossing_clearance() { AMBER } else { GREEN });
    rowc(ui, "Hold-short points", if d.hold_short_required() { "HONOURED" } else { "OPTIONAL" }, if d.hold_short_required() { AMBER } else { GREEN });
    rowc(ui, "Taxi gridlock", if d.ground_conflicts() { "COSTS REPUTATION" } else { "NO PENALTY" }, if d.ground_conflicts() { RED } else { GREEN });
    rowc(ui, "Pilot patience", if d.impatience() > 1.3 { "SHORT" } else if d.impatience() > 0.9 { "NORMAL" } else { "RELAXED" }, if d.impatience() > 1.3 { RED } else if d.impatience() > 0.9 { AMBER } else { GREEN });
    muted(ui, &format!("Reputation penalties x{:.1}.{}", d.penalty_mult(), if d.auto_taxi() { "" } else { " Taxi, crossing and hold-short chores are done by you on the radar (Route builder)." }));
}

/// Five small pips (airport difficulty) drawn with shapes: no font glyph needed.
pub fn pips(ui: &mut Ui, n: u8, col: Color32) {
    let (rect, _) = ui.allocate_exact_size(vec2(5.0 * 11.0, 12.0), Sense::hover());
    for i in 0..5 {
        let c = pos2(rect.left() + 5.0 + i as f32 * 11.0, rect.center().y);
        if (i as u8) < n {
            ui.painter().circle_filled(c, 3.6, col);
        } else {
            ui.painter().circle_stroke(c, 3.4, Stroke::new(1.0, rgba(col, 110)));
        }
    }
}

/// Keyboard key cap shown next to prompts.
pub fn keycap(p: &Painter, centre: Pos2, key: &str) -> f32 {
    let font = FontId::new(14.0, FontFamily::Monospace);
    let g = p.layout_no_wrap(key.to_string(), font, INK);
    let size = vec2(g.size().x.max(14.0) + 12.0, 24.0);
    let r = Rect::from_center_size(centre, size);
    p.rect_filled(r, CornerRadius::same(3), AMBER);
    p.rect_stroke(r, CornerRadius::same(3), Stroke::new(1.0, AMBER_SOFT), StrokeKind::Inside);
    p.galley(r.center() - g.size() * 0.5, g, INK);
    size.x
}
