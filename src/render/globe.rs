//! Interactive 3D Earth used for startup and airport selection (native desktop only).
use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

/// (ICAO, latitude, longitude) of every playable airport's reference point.
pub const AIRPORT_LATLON: &[(&str, f32, f32)] = &[
    ("KSFO", 37.6213, -122.3790), ("KLAX", 33.9416, -118.4085), ("KDEN", 39.8561, -104.6737), ("KATL", 33.6407, -84.4277),
    ("KJFK", 40.6413, -73.7781), ("KIAD", 38.9531, -77.4565), ("KDTW", 42.2162, -83.3554), ("KORD", 41.9742, -87.9073),
    ("KSEA", 47.4502, -122.3088), ("KLAS", 36.0840, -115.1537), ("KSAN", 32.7338, -117.1933), ("EGLL", 51.4700, -0.4543),
    ("EGKK", 51.1537, -0.1821), ("EGSS", 51.8860, 0.2389), ("EGLC", 51.5053, 0.0553), ("ESSA", 59.6498, 17.9238),
    ("ESUP", 67.2483, 23.0689), ("LSZH", 47.4647, 8.5492), ("LSGG", 46.2381, 6.1089), ("EDDF", 50.0379, 8.5622),
    ("EDDM", 48.3538, 11.7861), ("EDDI", 52.4730, 13.4039), ("VIDP", 28.5562, 77.1000), ("VABB", 19.0896, 72.8656),
    ("VHHH", 22.3080, 113.9185), ("VHHX", 22.3293, 114.1996), ("ZSPD", 31.1443, 121.8083), ("ZBAA", 40.0799, 116.6031),
];

pub fn latlon_of(icao: &str) -> Option<(f32, f32)> {
    AIRPORT_LATLON.iter().find(|(i, _, _)| i.eq_ignore_ascii_case(icao)).map(|(_, a, b)| (*a, *b))
}

pub fn dir_of(lat_deg: f32, lon_deg: f32) -> Vec3 {
    let (la, lo) = (lat_deg.to_radians(), lon_deg.to_radians());
    Vec3::new(la.cos() * lo.sin(), la.sin(), la.cos() * lo.cos())
}

#[derive(Debug, Clone)]
pub struct FlyTo {
    pub icao: String,
    pub t: f32,
    pub from: (f32, f32, f32),
    pub to: (f32, f32),
}

#[derive(Debug, Clone)]
pub struct GlobeView {
    pub lat: f32,
    pub lon: f32,
    pub dist: f32,
    pub vel: (f32, f32),
    pub selected: Option<usize>,
    pub hovered: Option<usize>,
    pub fly: Option<FlyTo>,
    pub fade: f32,
    pub unlocked: Vec<bool>,
}

impl Default for GlobeView {
    fn default() -> Self {
        Self { lat: 30.0, lon: -40.0, dist: 3.4, vel: (0.0, 0.0), selected: None, hovered: None, fly: None, fade: 0.0, unlocked: Vec::new() }
    }
}

pub const FOV_TAN: f32 = 0.36;

impl GlobeView {
    pub fn cam_pos(&self) -> Vec3 {
        dir_of(self.lat, self.lon) * self.dist
    }

    /// (right, up, forward) camera basis, north-up.
    pub fn basis(&self) -> (Vec3, Vec3, Vec3) {
        let c = self.cam_pos();
        let fwd = (-c).normalize();
        let mut right = fwd.cross(Vec3::Y);
        if right.length_squared() < 1e-6 {
            right = Vec3::X;
        }
        let right = right.normalize();
        let up = right.cross(fwd).normalize();
        (right, up, fwd)
    }

    /// Normalized screen position (0..1, y down) of a surface direction, if it faces the camera.
    pub fn project(&self, dir: Vec3, aspect: f32) -> Option<[f32; 2]> {
        let c = self.cam_pos();
        if dir.dot(c) < 1.0 {
            return None;
        }
        let (right, up, fwd) = self.basis();
        let rel = dir - c;
        let z = rel.dot(fwd);
        if z <= 0.01 {
            return None;
        }
        let x = rel.dot(right) / z / (FOV_TAN * aspect);
        let y = rel.dot(up) / z / FOV_TAN;
        Some([x * 0.5 + 0.5, 0.5 - y * 0.5])
    }

    pub fn start_fly(&mut self, icao: &str) {
        if let Some((la, lo)) = latlon_of(icao) {
            self.fly = Some(FlyTo { icao: icao.to_string(), t: 0.0, from: (self.lat, self.lon, self.dist), to: (la, lo) });
        }
    }

    /// Advances inertia / auto-spin / fly-in. Returns the ICAO once the fly-in has finished.
    pub fn update(&mut self, dt: f32, idle_spin: bool) -> Option<String> {
        if let Some(f) = &mut self.fly {
            f.t += dt / 3.6;
            let t = f.t.min(1.0);
            let e = t * t * (3.0 - 2.0 * t);
            let mut dlon = f.to.1 - f.from.1;
            while dlon > 180.0 { dlon -= 360.0; }
            while dlon < -180.0 { dlon += 360.0; }
            self.lat = f.from.0 + (f.to.0 - f.from.0) * e;
            self.lon = f.from.1 + dlon * e;
            // swoop: pull back slightly mid-flight, then dive towards the runway
            let dive = (t * 1.15).min(1.0);
            let dive = dive * dive * dive;
            let mid = f.from.2.max(2.0) * (1.0 - e) + 1.9 * e;
            self.dist = mid * (1.0 - dive) + 1.0012 * dive;
            self.fade = ((t - 0.8) / 0.2).clamp(0.0, 1.0);
            if f.t >= 1.0 {
                let id = f.icao.clone();
                self.fly = None;
                return Some(id);
            }
            return None;
        }
        self.fade = 0.0;
        self.lon += self.vel.0 * dt;
        self.lat = (self.lat + self.vel.1 * dt).clamp(-80.0, 80.0);
        let damp = (1.0 - dt * 3.0).max(0.0);
        self.vel.0 *= damp;
        self.vel.1 *= damp;
        if idle_spin && self.vel.0.abs() < 0.2 {
            self.lon += dt * 2.2;
        }
        while self.lon > 180.0 { self.lon -= 360.0; }
        while self.lon < -180.0 { self.lon += 360.0; }
        None
    }
}

/// Current subsolar point from the system clock so the terminator is the real one.
pub fn sun_direction_now() -> Vec3 {
    if let Ok(v) = std::env::var("DFL_SUN") {
        let p: Vec<f32> = v.split(',').filter_map(|x| x.trim().parse().ok()).collect();
        if p.len() >= 2 {
            return dir_of(p[0], p[1]);
        }
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
    let day = (secs / 86400.0).fract();
    let doy = ((secs / 86400.0) % 365.25) as f32;
    let decl = 23.44_f32 * ((doy - 80.0) / 365.25 * std::f32::consts::TAU).sin();
    let sub_lon = (0.5 - day as f32) * 360.0;
    dir_of(decl, sub_lon)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlobeUniform {
    cam: [f32; 4],
    right: [f32; 4],
    up: [f32; 4],
    fwd: [f32; 4],
    sun: [f32; 4],
    p0: [f32; 4],
    p1: [f32; 4],
    pins: [[f32; 4]; 32],
}

pub struct GlobeGpu {
    pipeline: wgpu::RenderPipeline,
    bg: wgpu::BindGroup,
    ubuf: wgpu::Buffer,
    srgb_out: bool,
}

fn mip_chain(w: u32, h: u32, base: Vec<u8>) -> Vec<(u32, u32, Vec<u8>)> {
    let mut out = vec![(w, h, base)];
    loop {
        let (cw, ch, ref d) = out[out.len() - 1];
        if cw <= 1 && ch <= 1 {
            break;
        }
        let (nw, nh) = ((cw / 2).max(1), (ch / 2).max(1));
        let mut n = vec![0u8; (nw * nh * 4) as usize];
        for y in 0..nh {
            for x in 0..nw {
                for c in 0..4 {
                    let g = |xx: u32, yy: u32| d[(((yy.min(ch - 1)) * cw + xx.min(cw - 1)) * 4 + c) as usize] as u32;
                    let v = g(2 * x, 2 * y) + g(2 * x + 1, 2 * y) + g(2 * x, 2 * y + 1) + g(2 * x + 1, 2 * y + 1);
                    n[((y * nw + x) * 4 + c) as usize] = ((v + 2) / 4) as u8;
                }
            }
        }
        out.push((nw, nh, n));
    }
    out
}

fn load_rgba(path: &std::path::Path) -> Option<(u32, u32, Vec<u8>)> {
    let f = std::fs::File::open(path).ok()?;
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    if ext == "jpg" || ext == "jpeg" {
        let mut dec = jpeg_decoder::Decoder::new(std::io::BufReader::new(f));
        let px = dec.decode().ok()?;
        let info = dec.info()?;
        let (w, h) = (info.width as u32, info.height as u32);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        match info.pixel_format {
            jpeg_decoder::PixelFormat::RGB24 => {
                for c in px.chunks_exact(3) {
                    out.extend_from_slice(&[c[0], c[1], c[2], 255]);
                }
            }
            jpeg_decoder::PixelFormat::L8 => {
                for &c in &px {
                    out.extend_from_slice(&[c, c, c, 255]);
                }
            }
            _ => return None,
        }
        Some((w, h, out))
    } else {
        let mut dec = png::Decoder::new(std::io::BufReader::new(f));
        dec.set_transformations(png::Transformations::EXPAND);
        let mut r = dec.read_info().ok()?;
        let mut buf = vec![0u8; r.output_buffer_size()];
        let info = r.next_frame(&mut buf).ok()?;
        let (w, h) = (info.width, info.height);
        let mut out = Vec::with_capacity((w * h * 4) as usize);
        match info.color_type {
            png::ColorType::Grayscale => buf[..(w * h) as usize].iter().for_each(|&c| out.extend_from_slice(&[c, c, c, 255])),
            png::ColorType::Rgb => buf.chunks_exact(3).take((w * h) as usize).for_each(|c| out.extend_from_slice(&[c[0], c[1], c[2], 255])),
            png::ColorType::Rgba => out.extend_from_slice(&buf[..(w * h * 4) as usize]),
            png::ColorType::GrayscaleAlpha => buf.chunks_exact(2).take((w * h) as usize).for_each(|c| out.extend_from_slice(&[c[0], c[0], c[0], 255])),
            _ => return None,
        }
        Some((w, h, out))
    }
}

fn upload(device: &wgpu::Device, queue: &wgpu::Queue, label: &str, tex: (u32, u32, Vec<u8>), srgb: bool) -> wgpu::TextureView {
    let (w, h, data) = tex;
    let chain = mip_chain(w, h, data);
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
        mip_level_count: chain.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: if srgb { wgpu::TextureFormat::Rgba8UnormSrgb } else { wgpu::TextureFormat::Rgba8Unorm },
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (lvl, (lw, lh, bytes)) in chain.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &t, mip_level: lvl as u32, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            bytes,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(lw * 4), rows_per_image: Some(*lh) },
            wgpu::Extent3d { width: *lw, height: *lh, depth_or_array_layers: 1 },
        );
    }
    t.create_view(&wgpu::TextureViewDescriptor::default())
}

impl GlobeGpu {
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, format: wgpu::TextureFormat) -> Option<Self> {
        let root = crate::data::real::geo::assets_root()?.join("globe");
        let day = load_rgba(&root.join("day.jpg"))?;
        let night = load_rgba(&root.join("night.jpg"))?;
        let topo = load_rgba(&root.join("topo.png"))?;
        let water = load_rgba(&root.join("water.png"))?;
        let day_v = upload(device, queue, "globe_day", day, true);
        let night_v = upload(device, queue, "globe_night", night, true);
        let topo_v = upload(device, queue, "globe_topo", topo, false);
        let water_v = upload(device, queue, "globe_water", water, false);
        let smp = device.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 1,
            ..Default::default()
        });
        let ubuf = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("globe_u"),
            contents: bytemuck::bytes_of(&GlobeUniform::zeroed()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let tex_entry = |b: u32| wgpu::BindGroupLayoutEntry {
            binding: b,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
            count: None,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("globe_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
                    count: None,
                },
                tex_entry(1),
                tex_entry(2),
                tex_entry(3),
                tex_entry(4),
                wgpu::BindGroupLayoutEntry { binding: 5, visibility: wgpu::ShaderStages::FRAGMENT, ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering), count: None },
            ],
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("globe_bg"),
            layout: &layout,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: ubuf.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&day_v) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&night_v) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&topo_v) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&water_v) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(&smp) },
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("globe_shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("globe.wgsl").into()),
        });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("globe_pl"), bind_group_layouts: &[Some(&layout)], immediate_size: 0 });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("globe_pipeline"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs_main"), compilation_options: Default::default(), buffers: &[] },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });
        Some(Self { pipeline, bg, ubuf, srgb_out: format.is_srgb() })
    }

    pub fn draw(&self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, target: &wgpu::TextureView, view: &GlobeView, time_s: f32, width: u32, height: u32, pins: &[([f32; 3], bool)]) {
        let aspect = width as f32 / height.max(1) as f32;
        let (right, up, fwd) = view.basis();
        let cam = view.cam_pos();
        let sun = sun_direction_now();
        let mut u = GlobeUniform::zeroed();
        u.cam = [cam.x, cam.y, cam.z, view.dist];
        u.right = [right.x, right.y, right.z, 2.0 * FOV_TAN / height.max(1) as f32];
        u.up = [up.x, up.y, up.z, 0.0];
        u.fwd = [fwd.x, fwd.y, fwd.z, 0.0];
        u.sun = [sun.x, sun.y, sun.z, 0.0];
        u.p0 = [aspect, FOV_TAN, time_s, 1.0 - view.fade];
        u.p1 = [
            if self.srgb_out { 1.0 } else { 0.0 },
            view.selected.map(|v| v as f32).unwrap_or(-1.0),
            view.hovered.map(|v| v as f32).unwrap_or(-1.0),
            pins.len().min(32) as f32,
        ];
        for (i, (d, owned)) in pins.iter().take(32).enumerate() {
            u.pins[i] = [d[0], d[1], d[2], if *owned { 1.0 } else { 0.0 }];
        }
        queue.write_buffer(&self.ubuf, 0, bytemuck::bytes_of(&u));
        let mut rp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("globe_pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                resolve_target: None,
                ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        rp.set_pipeline(&self.pipeline);
        rp.set_bind_group(0, &self.bg, &[]);
        rp.draw(0..3, 0..1);
    }
}
