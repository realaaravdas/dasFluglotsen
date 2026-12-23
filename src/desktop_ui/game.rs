//! Gamification HUD (F-GAME-01): shift score strip, streak multiplier, objectives, floating score popups,
//! achievement / promotion banners, the end-of-shift report and the career (achievements) list.

use super::theme::*;
use crate::sim::Simulation;
use crate::state::gamify::{self, BannerKind, PopupKind, ACHIEVEMENTS, BANNER_S, POPUP_S};
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, FontFamily, FontId, Layout, RichText, Stroke};

fn grade_color(g: char) -> Color32 {
    match g {
        'S' => Color32::from_rgb(255, 214, 90),
        'A' => GREEN,
        'B' => CYAN,
        'C' => AMBER,
        _ => RED,
    }
}

/// Rolling grade for the shift so far, projected to the full shift length.
pub fn live_grade(sim: &Simulation) -> char {
    let g = &sim.state.gamify;
    let frac = (g.shift_t / gamify::SHIFT_LEN_S).clamp(0.15, 1.0);
    let k = (sim.state.difficulty.traffic_mult() / 0.89).clamp(0.5, 1.7);
    gamify::grade_for((g.score as f32 / frac) as u32, g.incidents, k)
}

fn bar(ui: &mut egui::Ui, w: f32, h: f32, f: f32, col: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(w, h), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(r, CornerRadius::same(2), Color32::from_rgba_unmultiplied(255, 255, 255, 22));
    let mut fr = r;
    fr.set_width(r.width() * f.clamp(0.0, 1.0));
    p.rect_filled(fr, CornerRadius::same(2), col);
}

/// XP bar to the next rank, for the top-left status card.
pub fn rank_bar(ui: &mut egui::Ui, sim: &Simulation) {
    let xp = sim.state.profile.xp;
    let (lo, hi) = gamify::rank_progress(xp);
    ui.horizontal(|ui| {
        match hi {
            Some(h) => {
                bar(ui, 200.0, 4.0, (xp - lo) as f32 / (h - lo) as f32, rgba(PURPLE, 220));
                ui.label(RichText::new(format!("{} XP to promotion", h - xp)).size(10.5).color(TEXT_MUTE));
            }
            None => {
                bar(ui, 200.0, 4.0, 1.0, rgba(PURPLE, 220));
                ui.label(RichText::new("top rank").size(10.5).color(TEXT_MUTE));
            }
        }
    });
}

/// Score strip (top centre) and the objectives card (right, under the tower controls).
pub fn draw_hud(ctx: &egui::Context, sim: &Simulation) {
    let g = &sim.state.gamify;
    let now = ctx.input(|i| i.time) as f32;
    if sim.tower.tracking_ac.is_none() {
        egui::Area::new(egui::Id::unique("game_strip")).anchor(Align2::CENTER_TOP, vec2(0.0, 46.0)).order(egui::Order::Middle).interactable(false).show(ctx, |ui| {
            glass_frame().inner_margin(egui::Margin::symmetric(14, 6)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 14.0;
                    // score
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(tracked("SCORE")).size(9.5).color(TEXT_MUTE));
                        ui.label(RichText::new(format!("{}", g.score)).size(22.0).strong().monospace().color(Color32::WHITE));
                    });
                    // streak + multiplier
                    let m = g.multiplier();
                    let hot = m >= 2.0;
                    let pulse = if hot { 0.75 + 0.25 * (now * 5.0).sin() } else { 1.0 };
                    let mcol = if m >= 3.0 { Color32::from_rgb(255, 120, 70) } else if m >= 2.0 { AMBER } else if m > 1.0 { CYAN } else { TEXT_DIM };
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(tracked("STREAK")).size(9.5).color(TEXT_MUTE));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{}", g.streak)).size(20.0).strong().monospace().color(Color32::WHITE));
                            ui.label(RichText::new(format!("x{m:.1}")).size(18.0).strong().color(rgba(mcol, (255.0 * pulse) as u8)));
                        });
                        let (f, tip) = match gamify::next_tier(g.streak) {
                            Some(n) => {
                                let lo = gamify::STREAK_TIERS.iter().rev().find(|t| g.streak >= t.0).map(|t| t.0).unwrap_or(0);
                                ((g.streak - lo) as f32 / (n - lo) as f32, format!("{} to x{:.1}", n - g.streak, gamify::multiplier(n)))
                            }
                            None => (1.0, "max multiplier".into()),
                        };
                        bar(ui, 92.0, 3.0, f, mcol);
                        ui.label(RichText::new(tip).size(9.5).color(TEXT_MUTE));
                    });
                    // grade + time left
                    let lg = live_grade(sim);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(RichText::new(tracked("GRADE")).size(9.5).color(TEXT_MUTE));
                        if g.shift_t < 90.0 {
                            ui.label(RichText::new("-").size(22.0).strong().color(TEXT_MUTE));
                        } else {
                            ui.label(RichText::new(lg.to_string()).size(22.0).strong().color(grade_color(lg)));
                        }
                    });
                    let left = g.time_left_s();
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.0;
                        ui.label(RichText::new(tracked("SHIFT")).size(9.5).color(TEXT_MUTE));
                        ui.label(RichText::new(format!("{}:{:02}", left as u32 / 60, left as u32 % 60)).size(16.0).monospace().color(if left < 60.0 { AMBER } else { TEXT }));
                        bar(ui, 60.0, 3.0, g.shift_t / gamify::SHIFT_LEN_S, rgba(CYAN, 160));
                    });
                });
            });
        });
    }

    // objectives card, stacked under the tower-controls card on the right
    let top = ctx.memory(|m| m.area_rect(egui::Id::unique("hud_top_right"))).map(|r| r.bottom() + 8.0 - ctx.content_rect().top()).unwrap_or(150.0);
    egui::Area::new(egui::Id::unique("game_objectives")).anchor(Align2::RIGHT_TOP, vec2(-14.0, top)).order(egui::Order::Middle).interactable(false).show(ctx, |ui| {
        let fr = glass_frame().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(300.0);
            ui.horizontal(|ui| {
                section_label(ui, "Shift objectives");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{} done", g.objectives_done)).size(10.5).color(TEXT_MUTE));
                });
            });
            if let Some(b) = &g.bank {
                ui.add_space(2.0);
                let pulse = 0.7 + 0.3 * (now * 4.0).sin();
                let col = Color32::from_rgb(255, 120, 70);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(tracked(if b.arrivals { "RUSH HOUR  ARRIVALS" } else { "RUSH HOUR  DEPARTURES" })).size(11.0).strong().color(rgba(col, (255.0 * pulse) as u8)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let l = b.left_s.max(0.0) as u32;
                        ui.label(RichText::new(format!("{}:{:02}", l / 60, l % 60)).monospace().size(10.5).color(if b.left_s < 30.0 { AMBER } else { TEXT_MUTE }));
                    });
                });
                let (sc, ..) = b.reward();
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    bar(ui, 120.0, 3.0, b.moves as f32 / b.target.max(1) as f32, col);
                    ui.label(RichText::new(format!("{} / {}", b.moves.min(b.target), b.target)).size(10.0).monospace().color(TEXT_MUTE));
                    let txt = if b.incidents == 0 { format!("+{sc} if clean") } else { format!("+{sc}") };
                    ui.label(RichText::new(txt).size(9.5).color(TEXT_MUTE));
                });
                ui.add_space(4.0);
            } else if g.bank_in_s < 30.0 && g.bank_in_s > 0.0 && g.time_left_s() > gamify::BANK_S + 30.0 {
                ui.label(RichText::new(format!("Rush hour in 0:{:02}", g.bank_in_s as u32)).size(10.5).color(AMBER));
            }
            for o in &g.objectives {
                let expired = o.flash_s > 0.0 && !o.done;
                let col = if o.done { GREEN } else if expired { RED } else if o.time_left_s < 60.0 { AMBER } else { TEXT };
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(12.0, 12.0), egui::Sense::hover());
                    let (c, p) = (r.center(), ui.painter());
                    if o.done {
                        p.circle_filled(c, 5.0, col);
                        p.line_segment([c + vec2(-2.6, 0.2), c + vec2(-0.6, 2.2)], Stroke::new(1.6, INK));
                        p.line_segment([c + vec2(-0.6, 2.2), c + vec2(2.8, -2.0)], Stroke::new(1.6, INK));
                    } else if expired {
                        p.line_segment([c + vec2(-3.5, -3.5), c + vec2(3.5, 3.5)], Stroke::new(1.6, col));
                        p.line_segment([c + vec2(-3.5, 3.5), c + vec2(3.5, -3.5)], Stroke::new(1.6, col));
                    } else {
                        p.circle_stroke(c, 4.5, Stroke::new(1.4, rgba(AMBER, 220)));
                    }
                    ui.label(RichText::new(o.text()).color(col).size(12.5).strong());
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let right = if o.done {
                            format!("+{}", o.reward_score)
                        } else if expired {
                            "expired".into()
                        } else {
                            format!("{}:{:02}", o.time_left_s as u32 / 60, o.time_left_s as u32 % 60)
                        };
                        ui.label(RichText::new(right).monospace().size(10.5).color(if o.done { GREEN } else { TEXT_MUTE }));
                    });
                });
                ui.horizontal(|ui| {
                    ui.add_space(16.0);
                    bar(ui, 200.0, 3.0, if o.done { 1.0 } else { o.fraction() }, if o.done { GREEN } else { rgba(AMBER, 200) });
                    ui.label(RichText::new(o.progress_text()).size(10.0).monospace().color(TEXT_MUTE));
                });
                if !o.done && !expired {
                    ui.horizontal(|ui| {
                        ui.add_space(16.0);
                        ui.label(RichText::new(format!("reward +{} pts  +{} XP  +${}", o.reward_score, o.reward_xp, o.reward_cash)).size(9.5).color(TEXT_MUTE));
                    });
                }
            }
        });
        paint_rail(ui, fr.response.rect, AMBER);
    });
}

/// Floating "+150 ARRIVAL x1.5" popups and the achievement / objective / promotion banners. Drawn over everything
/// except menus, also while the ATC computer is open.
/// Last frame's rect of an Area, only if that Area was actually drawn last frame (egui keeps stale rects).
pub(crate) fn shown_area_rect(ctx: &egui::Context, order: egui::Order, id: &str) -> Option<egui::Rect> {
    let id = egui::Id::unique(id);
    ctx.memory(|m| if m.areas().visible_last_frame(&egui::LayerId::new(order, id)) { m.area_rect(id) } else { None })
}

pub fn draw_feedback(ctx: &egui::Context, sim: &Simulation) {
    let g = &sim.state.gamify;
    let screen = ctx.content_rect();
    // popups and banners stack under the tutorial coach card while it is up
    let top = shown_area_rect(ctx, egui::Order::Foreground, "tutorial_card")
        .filter(|r| r.top() < screen.center().y)
        .map(|r| (r.bottom() - screen.top() + 12.0).max(176.0))
        .unwrap_or(176.0);
    let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("game_popups")));
    let n = g.popups.len();
    for (i, pu) in g.popups.iter().enumerate() {
        let t = pu.age_s / POPUP_S;
        let a = if t < 0.1 { t / 0.1 } else { 1.0 - ((t - 0.6) / 0.4).clamp(0.0, 1.0) };
        let col = match pu.kind {
            PopupKind::Score => GREEN,
            PopupKind::Bonus => Color32::from_rgb(255, 214, 90),
            PopupKind::Penalty => RED,
        };
        let y = screen.top() + top + (n - 1 - i) as f32 * 24.0 - t * 18.0;
        let size = if pu.kind == PopupKind::Score { 17.0 } else { 19.0 };
        let gal = p.layout_no_wrap(pu.text.clone(), FontId::new(size, FontFamily::Proportional), rgba(col, (255.0 * a) as u8));
        let pos = pos2(screen.center().x - gal.size().x * 0.5, y);
        let shadow = p.layout_no_wrap(pu.text.clone(), FontId::new(size, FontFamily::Proportional), Color32::from_rgba_unmultiplied(0, 0, 0, (200.0 * a) as u8));
        p.galley(pos + vec2(1.5, 1.5), shadow, Color32::BLACK);
        p.galley(pos, gal, rgba(col, (255.0 * a) as u8));
    }
    if let Some(b) = g.banners.first() {
        let below = top + n as f32 * 24.0 + 8.0;
        let t = b.age_s;
        let a = (t / 0.25).min(1.0) * (1.0 - ((t - (BANNER_S - 0.6)) / 0.6).clamp(0.0, 1.0));
        let slide = (1.0 - (t / 0.3).min(1.0)).powi(3) * -30.0;
        let col = match b.kind {
            BannerKind::Achievement => Color32::from_rgb(255, 214, 90),
            BannerKind::Objective => GREEN,
            BannerKind::RankUp => PURPLE,
            BannerKind::StreakTier => AMBER,
            BannerKind::Rush => Color32::from_rgb(255, 120, 70),
        };
        egui::Area::new(egui::Id::unique("game_banner")).anchor(Align2::CENTER_TOP, vec2(0.0, below.max(236.0) + slide)).order(egui::Order::Tooltip).interactable(false).show(ctx, |ui| {
            let fr = egui::Frame::NONE
                .fill(Color32::from_rgba_unmultiplied(6, 10, 17, (236.0 * a) as u8))
                .stroke(Stroke::new(1.2, rgba(col, (200.0 * a) as u8)))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin { left: 20, right: 20, top: 9, bottom: 9 })
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(&b.title).color(rgba(col, (255.0 * a) as u8)).strong().size(17.0));
                    ui.label(RichText::new(&b.sub).color(rgba(TEXT_DIM, (255.0 * a) as u8)).size(12.5));
                });
            paint_rail(ui, fr.response.rect, rgba(col, (255.0 * a) as u8));
        });
    }
}

/// End-of-shift report card. Returns true while it is up (it wants the mouse cursor).
pub fn draw_report(ctx: &egui::Context, sim: &mut Simulation) -> bool {
    let Some(r) = sim.state.gamify.report.clone() else { return false };
    let mut close = false;
    egui::Area::new(egui::Id::unique("game_report")).anchor(Align2::CENTER_CENTER, vec2(0.0, -20.0)).order(egui::Order::Foreground).show(ctx, |ui| {
        glass_frame().inner_margin(egui::Margin::same(22)).show(ui, |ui| {
            ui.set_width(460.0);
            ui.label(RichText::new(tracked("SHIFT REPORT")).color(AMBER).strong().size(12.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(r.grade.to_string()).size(64.0).strong().color(grade_color(r.grade)));
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!("{} points", r.score)).size(24.0).strong().color(Color32::WHITE));
                    if r.new_best {
                        ui.label(RichText::new("NEW PERSONAL BEST").size(12.0).strong().color(Color32::from_rgb(255, 214, 90)));
                    }
                    let verdict = match r.grade {
                        'S' => "Textbook. The watch commander wants you training the new hires.",
                        'A' => "Smooth shift. Nobody had to raise their voice.",
                        'B' => "Solid work, a few rough edges.",
                        'C' => "You got them all down. Some of the pilots will be writing in.",
                        _ => "Rough shift. Debrief with the watch commander before the next one.",
                    };
                    ui.label(RichText::new(verdict).size(12.0).color(TEXT_DIM));
                });
            });
            rule(ui);
            ui.horizontal_wrapped(|ui| {
                chip(ui, &format!("ARRIVALS {}", r.landings), CYAN);
                chip(ui, &format!("DEPARTURES {}", r.departures), CYAN);
                chip(ui, &format!("BEST STREAK {}", r.best_streak), AMBER);
                chip(ui, &format!("OBJECTIVES {}", r.objectives), GREEN);
                if r.emergencies > 0 {
                    chip(ui, &format!("EMERGENCIES {}", r.emergencies), AMBER);
                }
                if r.fuel_saves > 0 {
                    chip(ui, &format!("PRIORITY LANDINGS {}", r.fuel_saves), GREEN);
                }
                if r.sequenced > 0 {
                    chip(ui, &format!("SEQUENCED {}", r.sequenced), GREEN);
                }
                if r.slots_met > 0 {
                    chip(ui, &format!("ON SLOT {}", r.slots_met), GREEN);
                }
                if r.banks_cleared > 0 {
                    chip(ui, &format!("RUSH HOURS {}", r.banks_cleared), GREEN);
                }
                chip(ui, &format!("INCIDENTS {}", r.incidents), if r.incidents == 0 { GREEN } else { RED });
                chip(ui, &format!("GO-AROUNDS {}", r.go_arounds), if r.go_arounds == 0 { GREEN } else { AMBER });
            });
            ui.add_space(6.0);
            ui.label(RichText::new(format!("Shift bonus  +${}   +{} XP", r.reward_cash, r.reward_xp)).size(14.0).strong().color(GREEN));
            ui.label(RichText::new("Grades: S A B C D by points (scaled to the traffic level); each incident drops a letter.").size(10.5).color(TEXT_MUTE));
            ui.add_space(10.0);
            if btn(ui, "Start the next shift", Kind::Primary).clicked() {
                close = true;
            }
        });
    });
    if close {
        sim.state.dismiss_shift_report();
    }
    true
}

/// Career section for the pause menu: records and the achievement list.
pub fn career_panel(ui: &mut egui::Ui, sim: &Simulation) {
    let c = &sim.state.profile.career;
    section_label(ui, "Career");
    ui.horizontal_wrapped(|ui| {
        chip(ui, &format!("SHIFTS {}", c.shifts), TEXT_DIM);
        chip(ui, &format!("BEST SHIFT {}", c.best_shift_score), AMBER);
        chip(ui, &format!("BEST STREAK {}", c.best_streak), AMBER);
        chip(ui, &format!("S GRADES {}", c.s_grades), Color32::from_rgb(255, 214, 90));
        chip(ui, &format!("ACHIEVEMENTS {}/{}", c.achievements.len(), ACHIEVEMENTS.len()), GREEN);
    });
    egui::ScrollArea::vertical().id_salt("career_achievements").max_height(170.0).show(ui, |ui| {
        egui::Grid::new("ach_grid").num_columns(2).spacing(vec2(12.0, 3.0)).show(ui, |ui| {
            for (id, title, desc) in ACHIEVEMENTS {
                let got = c.achievements.iter().any(|a| a == id);
                let col = if got { Color32::from_rgb(255, 214, 90) } else { TEXT_MUTE };
                // painted marker: the default fonts have no star glyph
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 12.0), egui::Sense::hover());
                    if got {
                        ui.painter().circle_filled(r.center(), 3.8, col);
                    } else {
                        ui.painter().circle_stroke(r.center(), 3.4, egui::Stroke::new(1.0, col));
                    }
                    ui.label(RichText::new(*title).color(col).strong().size(12.0));
                });
                ui.label(RichText::new(*desc).color(if got { TEXT_DIM } else { TEXT_MUTE }).size(11.0));
                ui.end_row();
            }
        });
    });
}
