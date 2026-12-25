//! Opt-in frame profiler: `DFL_PROFILE=1` (or `DFL_PROFILE=<frames>` to set the report interval, default 60).
//!
//! Times every render pass on the GPU with timestamp queries (when the adapter has `TIMESTAMP_QUERY`) and the
//! renderer's CPU phases with `Instant`, plus counters (instances, draw calls, triangles per pass). Averages are
//! printed to stderr every N frames as `[prof] …` lines. It reads the timestamps back synchronously after each
//! submit, so frame pacing while profiling is not representative; the per-pass GPU times and CPU phase times are.
//! Off (the default) it is never constructed and costs nothing.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

static ON: AtomicBool = AtomicBool::new(false);
thread_local! {
    static SECTIONS: RefCell<(Option<Instant>, Vec<(&'static str, f64)>)> = const { RefCell::new((None, Vec::new())) };
}

/// Charge the CPU time since the previous `section` call (or `section_start`) to `label`; free when profiling is off.
pub fn section(label: &'static str) {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    SECTIONS.with(|s| {
        let mut s = s.borrow_mut();
        let now = Instant::now();
        if let Some(t) = s.0 {
            add(&mut s.1, label, (now - t).as_secs_f64() * 1000.0);
        }
        s.0 = Some(now);
    });
}

pub fn section_start() {
    if ON.load(Ordering::Relaxed) {
        SECTIONS.with(|s| s.borrow_mut().0 = Some(Instant::now()));
    }
}

const MAX_PASSES: u32 = 48;

pub struct Profiler {
    gpu: Option<GpuTimer>,
    labels: Vec<&'static str>,
    gpu_acc: Vec<(&'static str, f64)>,
    cpu_acc: Vec<(&'static str, f64)>,
    count_acc: Vec<(&'static str, f64)>,
    /// triangles per mesh kind and pass (main, far, near, wide), for the top-kinds report
    kind_tris: Vec<[f64; 4]>,
    mark: Instant,
    frames: u32,
    every: u32,
}

struct GpuTimer {
    qs: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    read: wgpu::Buffer,
    period_ns: f64,
}

fn add(acc: &mut Vec<(&'static str, f64)>, label: &'static str, v: f64) {
    match acc.iter_mut().find(|e| e.0 == label) {
        Some(e) => e.1 += v,
        None => acc.push((label, v)),
    }
}

impl Profiler {
    /// `Some` only when `DFL_PROFILE` is set.
    pub fn from_env(device: &wgpu::Device, queue: &wgpu::Queue) -> Option<Self> {
        let v = std::env::var("DFL_PROFILE").ok()?;
        let every = v.parse::<u32>().ok().filter(|n| *n > 1).unwrap_or(60);
        let gpu = device.features().contains(wgpu::Features::TIMESTAMP_QUERY).then(|| {
            let n = MAX_PASSES * 2;
            let size = n as u64 * 8;
            GpuTimer {
                qs: device.create_query_set(&wgpu::QuerySetDescriptor { label: Some("prof_qs"), ty: wgpu::QueryType::Timestamp, count: n }),
                resolve: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("prof_resolve"),
                    size,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                }),
                read: device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("prof_read"),
                    size,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                }),
                period_ns: queue.get_timestamp_period() as f64,
            }
        });
        ON.store(true, Ordering::Relaxed);
        eprintln!("[prof] on, report every {every} frames, GPU pass timing {}", if gpu.is_some() { "on" } else { "unavailable (no TIMESTAMP_QUERY)" });
        Some(Self { gpu, labels: Vec::new(), gpu_acc: Vec::new(), cpu_acc: Vec::new(), count_acc: Vec::new(), kind_tris: Vec::new(), mark: Instant::now(), frames: 0, every })
    }

    pub fn begin_frame(&mut self) {
        self.labels.clear();
        self.mark = Instant::now();
    }

    /// Charge the CPU time since the last mark to `label`.
    pub fn cpu(&mut self, label: &'static str) {
        let now = Instant::now();
        add(&mut self.cpu_acc, label, (now - self.mark).as_secs_f64() * 1000.0);
        self.mark = now;
    }

    pub fn count(&mut self, label: &'static str, v: f64) {
        add(&mut self.count_acc, label, v);
    }

    pub fn kind_tris(&mut self, pass: usize, kind: usize, tris: f64) {
        if self.kind_tris.len() <= kind {
            self.kind_tris.resize(kind + 1, [0.0; 4]);
        }
        self.kind_tris[kind][pass] += tris;
    }

    /// Reserve a timestamp pair for a pass; `None` when GPU timing is off or the frame ran out of slots.
    pub fn pass(&mut self, label: &'static str) -> Option<u32> {
        self.gpu.as_ref()?;
        let i = self.labels.len() as u32;
        if i >= MAX_PASSES {
            return None;
        }
        self.labels.push(label);
        Some(i * 2)
    }

    pub fn writes(&self, slot: Option<u32>) -> Option<wgpu::RenderPassTimestampWrites<'_>> {
        let (g, i) = (self.gpu.as_ref()?, slot?);
        Some(wgpu::RenderPassTimestampWrites { query_set: &g.qs, beginning_of_pass_write_index: Some(i), end_of_pass_write_index: Some(i + 1) })
    }

    /// Before `encoder.finish()`.
    pub fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        if let Some(g) = &self.gpu {
            let n = self.labels.len() as u32 * 2;
            if n > 0 {
                encoder.resolve_query_set(&g.qs, 0..n, &g.resolve, 0);
                encoder.copy_buffer_to_buffer(&g.resolve, 0, &g.read, 0, n as u64 * 8);
            }
        }
    }

    /// After `queue.submit`: wait for the timestamps, accumulate, report every N frames.
    pub fn end_frame(&mut self, device: &wgpu::Device) {
        if let Some(g) = &self.gpu {
            let n = self.labels.len() * 2;
            if n > 0 {
                let slice = g.read.slice(..n as u64 * 8);
                slice.map_async(wgpu::MapMode::Read, |_| {});
                let _ = device.poll(wgpu::PollType::wait_indefinitely());
                if let Ok(data) = slice.get_mapped_range() {
                    let ts: Vec<u64> = data.chunks_exact(8).map(|c| u64::from_le_bytes(c.try_into().unwrap())).collect();
                    let mut total = 0.0;
                    for (k, label) in self.labels.iter().enumerate() {
                        let ms = ts[2 * k + 1].saturating_sub(ts[2 * k]) as f64 * g.period_ns * 1e-6;
                        total += ms;
                        add(&mut self.gpu_acc, label, ms);
                    }
                    add(&mut self.gpu_acc, "TOTAL", total);
                }
                g.read.unmap();
            }
        }
        self.cpu("gpu_wait");
        self.frames += 1;
        if self.frames >= self.every {
            let f = self.frames as f64;
            let line = |acc: &[(&'static str, f64)], unit: &str| {
                acc.iter().map(|(l, v)| format!("{l} {:.2}{unit}", v / f)).collect::<Vec<_>>().join("  ")
            };
            if !self.gpu_acc.is_empty() {
                eprintln!("[prof] gpu ms/frame ({} frames): {}", self.frames, line(&self.gpu_acc, ""));
            }
            eprintln!("[prof] cpu ms/frame: {}", line(&self.cpu_acc, ""));
            SECTIONS.with(|sec| {
                let mut sec = sec.borrow_mut();
                let mut v = std::mem::take(&mut sec.1);
                v.sort_by(|a, b| b.1.total_cmp(&a.1));
                eprintln!("[prof] build_scene sections ms/frame: {}", line(&v, ""));
            });
            eprintln!("[prof] per frame: {}", line(&self.count_acc, "").replace(".00", ""));
            for (pass, name) in ["main", "shadow_far", "shadow_near", "shadow_wide"].iter().enumerate() {
                let mut v: Vec<(usize, f64)> = self.kind_tris.iter().enumerate().map(|(k, t)| (k, t[pass])).filter(|e| e.1 > 0.0).collect();
                v.sort_by(|a, b| b.1.total_cmp(&a.1));
                let top: Vec<String> = v.iter().take(8).map(|(k, t)| format!("{} {:.0}k", crate::render::models::kind_label(*k), t / f / 1000.0)).collect();
                if !top.is_empty() {
                    eprintln!("[prof] top kinds {name}: {}", top.join("  "));
                }
            }
            self.kind_tris.clear();
            self.gpu_acc.clear();
            self.cpu_acc.clear();
            self.count_acc.clear();
            self.frames = 0;
        }
    }
}
