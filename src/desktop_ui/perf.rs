//! Performance overlay (F3): frame-time graph and the CPU cost of the sim, UI and render submission, so frame times
//! can be measured on real hardware. The desktop app fills `PerfInfo` every frame; `--benchmark` uses the same data.

use super::theme::*;
use egui::{pos2, vec2, Align2, Color32, FontFamily, FontId, Rect, RichText, Stroke};
use std::collections::VecDeque;

/// Frames kept for the graph and the percentiles (about 5 s at 60 fps).
pub const HISTORY: usize = 300;

#[derive(Debug, Clone)]
pub struct PerfInfo {
    /// F3 / settings: draw the overlay
    pub overlay: bool,
    /// settings: wait for the display's refresh (off = as fast as the GPU goes)
    pub vsync: bool,
    /// most recent frame times in milliseconds, oldest first
    pub frame_ms: VecDeque<f32>,
    /// smoothed CPU milliseconds spent in the simulation tick, the UI pass and the render submission
    pub sim_ms: f32,
    pub ui_ms: f32,
    pub render_ms: f32,
    /// swapchain size in pixels
    pub size: (u32, u32),
    /// `--benchmark`: (seconds measured, seconds total)
    pub benchmark: Option<(f32, f32)>,
}

impl Default for PerfInfo {
    fn default() -> Self {
        Self { overlay: false, vsync: true, frame_ms: VecDeque::with_capacity(HISTORY), sim_ms: 0.0, ui_ms: 0.0, render_ms: 0.0, size: (0, 0), benchmark: None }
    }
}

/// Summary of a set of frame times (milliseconds).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FrameStats {
    pub frames: usize,
    pub avg_ms: f32,
    pub p50_ms: f32,
    pub p95_ms: f32,
    pub p99_ms: f32,
    pub max_ms: f32,
}

impl FrameStats {
    pub fn of(samples: impl IntoIterator<Item = f32>) -> Self {
        let mut v: Vec<f32> = samples.into_iter().filter(|x| x.is_finite() && *x > 0.0).collect();
        if v.is_empty() {
            return Self::default();
        }
        v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let pct = |p: f32| v[(((v.len() - 1) as f32) * p).round() as usize];
        Self {
            frames: v.len(),
            avg_ms: v.iter().sum::<f32>() / v.len() as f32,
            p50_ms: pct(0.50),
            p95_ms: pct(0.95),
            p99_ms: pct(0.99),
            max_ms: *v.last().unwrap(),
        }
    }
    pub fn avg_fps(&self) -> f32 {
        if self.avg_ms > 0.0 { 1000.0 / self.avg_ms } else { 0.0 }
    }
    /// "1 % low": the frame rate the slowest 1 % of frames run at.
    pub fn low1_fps(&self) -> f32 {
        if self.p99_ms > 0.0 { 1000.0 / self.p99_ms } else { 0.0 }
    }
}

impl PerfInfo {
    pub fn push_frame(&mut self, ms: f32) {
        if self.frame_ms.len() >= HISTORY {
            self.frame_ms.pop_front();
        }
        self.frame_ms.push_back(ms);
    }
    pub fn stats(&self) -> FrameStats {
        FrameStats::of(self.frame_ms.iter().copied())
    }
}

pub fn draw(ctx: &egui::Context, perf: &PerfInfo, gpu: &str, aircraft: usize) {
    if !perf.overlay && perf.benchmark.is_none() {
        return;
    }
    let st = perf.stats();
    egui::Area::new(egui::Id::unique("perf_overlay")).anchor(Align2::LEFT_BOTTOM, vec2(12.0, -12.0)).order(egui::Order::Foreground).interactable(false).show(ctx, |ui| {
        glass_frame().inner_margin(egui::Margin::same(10)).show(ui, |ui| {
            ui.set_width(330.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            if let Some((t, total)) = perf.benchmark {
                ui.label(RichText::new(tracked(&format!("BENCHMARK  {:.0} / {:.0} s", t, total))).size(10.5).strong().color(AMBER));
            } else {
                ui.label(RichText::new(tracked("PERFORMANCE  [F3]")).size(10.5).strong().color(AMBER));
            }
            let fps_col = if st.avg_fps() >= 55.0 { GREEN } else if st.avg_fps() >= 30.0 { AMBER } else { RED };
            let fps = |f: f32| if f < 10.0 { format!("{f:.1}") } else { format!("{f:.0}") };
            let ms = |m: f32| if m < 100.0 { format!("{m:.2}") } else { format!("{m:.0}") };
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{} fps", fps(st.avg_fps()))).size(20.0).strong().monospace().color(fps_col));
                ui.label(RichText::new(format!("{} ms avg", ms(st.avg_ms))).size(11.5).monospace().color(TEXT));
            });
            ui.label(RichText::new(format!("1% low {} fps  p99 {} ms  max {} ms", fps(st.low1_fps()), ms(st.p99_ms), ms(st.max_ms))).size(11.0).monospace().color(TEXT_DIM));
            ui.label(RichText::new(format!("CPU sim {}  ui {}  render {} ms", ms(perf.sim_ms), ms(perf.ui_ms), ms(perf.render_ms))).size(11.0).monospace().color(TEXT_DIM));
            // frame-time graph: bars against 16.7 / 33.3 ms guides
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 46.0), egui::Sense::hover());
            let p = ui.painter();
            p.rect_filled(r, 2.0, Color32::from_rgba_unmultiplied(0, 0, 0, 90));
            let scale = 40.0_f32.max(st.max_ms.min(100.0));
            let y_of = |ms: f32| r.bottom() - (ms / scale).clamp(0.0, 1.0) * r.height();
            for (ms, c) in [(16.7, GREEN), (33.3, AMBER)] {
                if ms < scale {
                    let y = y_of(ms);
                    p.line_segment([pos2(r.left(), y), pos2(r.right(), y)], Stroke::new(1.0, rgba(c, 70)));
                }
            }
            let n = perf.frame_ms.len().max(1);
            let w = r.width() / HISTORY as f32;
            for (i, ms) in perf.frame_ms.iter().enumerate() {
                let x = r.right() - (n - i) as f32 * w;
                let c = if *ms <= 17.5 { GREEN } else if *ms <= 34.0 { AMBER } else { RED };
                p.rect_filled(Rect::from_min_max(pos2(x, y_of(*ms)), pos2(x + w.max(1.0), r.bottom())), 0.0, rgba(c, 200));
            }
            p.text(pos2(r.left() + 3.0, r.top() + 2.0), Align2::LEFT_TOP, format!("{:.0} ms", scale), FontId::new(9.0, FontFamily::Monospace), TEXT_MUTE);
            ui.label(RichText::new(format!("{}  {}x{}  vsync {}  {} aircraft", gpu, perf.size.0, perf.size.1, if perf.vsync { "on" } else { "off" }, aircraft)).size(10.5).color(TEXT_MUTE));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_stats_percentiles() {
        let s = FrameStats::of((1..=100).map(|i| i as f32));
        assert_eq!(s.frames, 100);
        assert!((s.avg_ms - 50.5).abs() < 1e-3);
        assert_eq!(s.p50_ms, 51.0);
        assert_eq!(s.p99_ms, 99.0);
        assert_eq!(s.max_ms, 100.0);
        assert!((s.low1_fps() - 1000.0 / 99.0).abs() < 1e-3);
        assert_eq!(FrameStats::of(Vec::new()), FrameStats::default());
    }
}
