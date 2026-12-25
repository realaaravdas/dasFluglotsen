pub mod crew;
pub mod cull;
pub mod fx;
pub mod geomesh;
#[cfg(not(target_arch = "wasm32"))]
pub mod globe;
pub mod iconic;
pub mod landmarks;
pub mod mesh;
pub mod models;
pub mod scene;
pub mod shore;
#[cfg(not(target_arch = "wasm32"))]
pub mod livescreen;
#[cfg(not(target_arch = "wasm32"))]
pub mod profiler;
pub mod worldplay;
pub mod textures;

mod gpu {
    /// Profiler hooks (`DFL_PROFILE`); compiled out on the web.
    macro_rules! prof_cpu {
        ($s:ident, $l:expr) => {
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(p) = $s.prof.as_mut() {
                p.cpu($l);
            }
        };
    }
    macro_rules! prof_slot {
        ($s:ident, $l:expr) => {{
            #[cfg(not(target_arch = "wasm32"))]
            let r = $s.prof.as_mut().and_then(|p| p.pass($l));
            #[cfg(target_arch = "wasm32")]
            let r: Option<u32> = None;
            r
        }};
    }
    macro_rules! prof_writes {
        ($s:ident, $slot:expr) => {{
            #[cfg(not(target_arch = "wasm32"))]
            let r = $s.prof.as_ref().and_then(|p| p.writes($slot));
            #[cfg(target_arch = "wasm32")]
            let r = { let _ = $slot; None };
            r
        }};
    }
    use crate::render::cull::{instance_sphere, visible_ranges, Frustum};
    use crate::render::mesh::{build_all_meshes, InstanceRaw, MeshData, Vertex};
    use crate::render::shore;
    use crate::render::scene::{build_scene, SceneBatches};
    use crate::render::textures::{generate_pbr_texture_arrays, TEX_LAYERS};
    use crate::sim::Simulation;
    use crate::state::GameMode;
    use bytemuck::{Pod, Zeroable};
    use glam::{Mat4, Vec3};
    use wgpu::util::DeviceExt;

    #[derive(Debug, Clone, Copy)]
    pub struct QualityProfile {
        pub shadow_res: u32,
        pub max_instances: usize,
        pub msaa_samples: u32,
        pub anisotropy: u16,
        pub downlevel_limits: bool,
        /// cheaper post-processing: half-rate SSAO/GI and no motion blur (the Low preset)
        pub post_lite: bool,
    }

    impl QualityProfile {
        pub fn web_demo() -> Self {
            Self {
                shadow_res: 2048,
                max_instances: 24576,
                msaa_samples: 1,
                anisotropy: 1,
                downlevel_limits: true,
                post_lite: true,
            }
        }

        pub fn desktop_ultra() -> Self {
            Self {
                shadow_res: 4096,
                max_instances: 65536,
                msaa_samples: 4,
                anisotropy: 16,
                downlevel_limits: false,
                post_lite: false,
            }
        }

        /// Player-facing presets: 0 Low, 1 Medium, 2 High (= `desktop_ultra`).
        pub fn preset(level: u8) -> Self {
            let mut q = Self::desktop_ultra();
            match level {
                0 => {
                    q.shadow_res = 1024;
                    q.msaa_samples = 1;
                    q.anisotropy = 4;
                    q.post_lite = true;
                }
                1 => {
                    q.shadow_res = 2048;
                    q.msaa_samples = 1;
                    q.anisotropy = 8;
                }
                _ => {}
            }
            q
        }

        pub const PRESET_NAMES: [&'static str; 3] = ["Low", "Medium", "High"];
    }

    #[repr(C)]
    #[derive(Copy, Clone, Debug, Pod, Zeroable)]
    struct Uniforms {
        view_proj: [[f32; 4]; 4],
        inv_view_proj: [[f32; 4]; 4],
        light_view_proj: [[f32; 4]; 4],
        cam_pos: [f32; 4],
        sun_dir: [f32; 4],
        sun_color: [f32; 4],
        ambient_color: [f32; 4],
        fog_color_density: [f32; 4],
        env_params: [f32; 4],
        cab_light_pos: [f32; 4], // xyz = active tower cab ceiling light pos, w = radius
        geo_params: [f32; 4],    // x = land-cover half extent (0 = none), y = sea level y, z = real-world airport flag, w = turf mowing direction (rad, xz)
        cab_params: [f32; 4],    // x = camera_sheltered (1 inside the cab glass line), y = glass-line radius, z = cab floor y, w = cab roof y
        flash_pos: [f32; 4],     // handheld flashlight: xyz = source, w = intensity (0 = off)
        flash_dir: [f32; 4],     // xyz = beam direction, w = cos(outer cone)
        wx_kind: [f32; 4],       // blended weather weights: rain, storm, snow, fog
        wx_cloud: [f32; 4],      // cloud cover, stratiform share, storm darkening, precipitation intensity
        wx_wind: [f32; 4],       // xy = integrated cloud drift (m), zw = cloud-level wind velocity (m/s)
        light_view_proj_near: [[f32; 4]; 4], // near sun-shadow cascade (a box of NEAR_SHADOW_HALF_M round the eye)
        shadow_near: [f32; 4],   // x = 1 / near map size, y = 1 / near depth range (m), z = near texel (m), w = 1 when on
        light_view_proj_wide: [[f32; 4]; 4], // wide sun-shadow cascade (WIDE_SHADOW_HALF_M, the whole airfield ahead)
        shadow_wide: [f32; 4],   // as shadow_near, for the wide cascade
    }

    /// Camera near / far planes (m). The main pass uses reversed Z: depth 1 at the near plane, 0 at the far one.
    const CAM_NEAR_M: f32 = 0.25;
    const CAM_FAR_M: f32 = 18000.0;

    /// Half size (m) of the near sun-shadow cascade: the cab, the balcony and the tower top in sharp detail.
    const NEAR_SHADOW_HALF_M: f32 = 36.0;
    /// Half size (m) of the wide sun-shadow cascade: aircraft, vehicles and buildings out to the far runway ends.
    const WIDE_SHADOW_HALF_M: f32 = 3000.0;

    struct GpuGeo {
        vbuf: wgpu::Buffer,
        ibuf: wgpu::Buffer,
        index_count: u32,
        cast_shadow: bool,
        /// ground tiles of the (tile-ordered) index buffer, for per-pass culling (`cull.rs`)
        tiles: Vec<crate::render::cull::Tile>,
    }

    struct GpuMesh {
        vbuf: wgpu::Buffer,
        ibuf: wgpu::Buffer,
        index_count: u32,
        /// object-space bounding sphere [cx, cy, cz, r] for per-pass instance culling
        bound: [f32; 4],
    }

    /// Model matrix only: the per-instance data the shadow passes read (`ShadowInstIn` in the shader).
    type ShadowInst = [[f32; 4]; 4];

    const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
    const DLIN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Float;
    const LDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgb10a2Unorm;
    /// Mid-grey metering key of the auto exposure (average scene luminance the exposure steers toward, relative to the
    /// manual exposure anchor). Calibrated so a typical clear-day frame lands at the manual exposure.
    const AUTO_EXPOSURE_KEY: f32 = 0.185;
    /// Per-level energy carried up the bloom pyramid (progressive tent upsample).
    const BLOOM_UP_WEIGHT: f64 = 0.52;

    /// One fullscreen post pass: bind group + the view it renders into.
    struct PostPass {
        bg: wgpu::BindGroup,
        target: wgpu::TextureView,
    }

    struct PostTargets {
        hdr_view: wgpu::TextureView,
        msaa_hdr_view: Option<wgpu::TextureView>,
        dlin: PostPass,
        ao: PostPass,
        ao_blur: PostPass,
        lum0: PostPass,
        lum1: PostPass,
        /// auto-exposure state ping-pong: adapt[i] reads exp[i^1] and writes exp[i]
        adapt: [PostPass; 2],
        exp_tex: [wgpu::Texture; 2],
        bloom_down0: [PostPass; 2],
        bloom_down: Vec<PostPass>,
        bloom_up: Vec<PostPass>,
        composite: [PostPass; 2],
        final_bg: wgpu::BindGroup,
    }

    struct PostPipelines {
        depth_lin: wgpu::RenderPipeline,
        ssao: wgpu::RenderPipeline,
        ssao_blur: wgpu::RenderPipeline,
        lum0: wgpu::RenderPipeline,
        lum1: wgpu::RenderPipeline,
        adapt: wgpu::RenderPipeline,
        bloom_down0: wgpu::RenderPipeline,
        bloom_down: wgpu::RenderPipeline,
        bloom_up: wgpu::RenderPipeline,
        composite: wgpu::RenderPipeline,
        final_pass: wgpu::RenderPipeline,
    }

    #[repr(C)]
    #[derive(Copy, Clone, Debug, Pod, Zeroable)]
    struct PostUniforms {
        prev_vp: [[f32; 4]; 4],
        cam_pos: [f32; 4],
        cam_right: [f32; 4],
        cam_up: [f32; 4],
        cam_fwd: [f32; 4],
        sun_dir: [f32; 4],
        sun_color: [f32; 4],
        sun: [f32; 4],
        misc: [f32; 4],
        misc2: [f32; 4],
        misc3: [f32; 4],
        grade: [f32; 4],
        wb: [f32; 4],
        shadow_tint: [f32; 4],
        high_tint: [f32; 4],
        screen: [f32; 4],
        cctv: [f32; 4],
        cctv2: [f32; 4],
    }

    /// Decode an IEEE half float (debug read-back of the exposure state).
    #[cfg(not(target_arch = "wasm32"))]
    fn f16_to_f32(h: u16) -> f32 {
        let s = ((h >> 15) & 1) as u32;
        let e = ((h >> 10) & 0x1f) as i32;
        let m = (h & 0x3ff) as f32;
        let v = if e == 0 {
            m * 2f32.powi(-24)
        } else if e == 31 {
            f32::INFINITY
        } else {
            (1.0 + m / 1024.0) * 2f32.powi(e - 15)
        };
        if s == 1 { -v } else { v }
    }

    /// Number of live CCTV thumbnail textures and their size.
    pub const THUMB_COUNT: usize = 16;
    pub const THUMB_W: u32 = 384;
    pub const THUMB_H: u32 = 216;

    /// Offscreen targets for the CCTV thumbnail wall: a window-sized scratch the scene is rendered into (the post chain
    /// is sized to the window), box-filtered down into one small texture per camera.
    struct Thumbs {
        scratch: wgpu::Texture,
        #[allow(dead_code)]
        textures: Vec<wgpu::Texture>,
        views: Vec<wgpu::TextureView>,
        pipe: wgpu::RenderPipeline,
        bgl: wgpu::BindGroupLayout,
        sampler: wgpu::Sampler,
    }

    const THUMB_BLIT_WGSL: &str = r#"
@group(0) @binding(0) var src: texture_2d<f32>;
@group(0) @binding(1) var smp: sampler;
struct VO { @builtin(position) p: vec4<f32>, @location(0) uv: vec2<f32> };
@vertex fn vs(@builtin(vertex_index) i: u32) -> VO {
    let x = f32((i << 1u) & 2u);
    let y = f32(i & 2u);
    var o: VO;
    o.p = vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
    o.uv = vec2<f32>(x, y);
    return o;
}
@fragment fn fs(in: VO) -> @location(0) vec4<f32> {
    let dst = vec2<f32>(384.0, 216.0);
    var acc = vec3<f32>(0.0);
    for (var j = 0; j < 4; j = j + 1) {
        for (var i = 0; i < 4; i = i + 1) {
            let o = ((vec2<f32>(f32(i), f32(j)) + 0.5) / 4.0 - 0.5) / dst;
            acc += textureSampleLevel(src, smp, in.uv + o, 0.0).rgb;
        }
    }
    return vec4<f32>(acc / 16.0, 1.0);
}
"#;

    fn make_thumb_tex(device: &wgpu::Device, format: wgpu::TextureFormat, label: &str, w: u32, h: u32) -> wgpu::Texture {
        device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        })
    }

    fn create_thumbs(device: &wgpu::Device, format: wgpu::TextureFormat, w: u32, h: u32) -> Thumbs {
        let scratch = make_thumb_tex(device, format, "thumb_scratch", w, h);
        let textures: Vec<wgpu::Texture> = (0..THUMB_COUNT).map(|_| make_thumb_tex(device, format, "cctv_thumb", THUMB_W, THUMB_H)).collect();
        let views = textures.iter().map(|t| t.create_view(&wgpu::TextureViewDescriptor::default())).collect();
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("thumb_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture { sample_type: wgpu::TextureSampleType::Float { filterable: true }, view_dimension: wgpu::TextureViewDimension::D2, multisampled: false },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            ..Default::default()
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor { label: Some("thumb_blit"), source: wgpu::ShaderSource::Wgsl(THUMB_BLIT_WGSL.into()) });
        let pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor { label: Some("thumb_pl"), bind_group_layouts: &[Some(&bgl)], immediate_size: 0 });
        let pipe = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("thumb_blit"),
            layout: Some(&pl),
            vertex: wgpu::VertexState { module: &shader, entry_point: Some("vs"), buffers: &[], compilation_options: Default::default() },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                targets: &[Some(wgpu::ColorTargetState { format, blend: None, write_mask: wgpu::ColorWrites::ALL })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        Thumbs { scratch, textures, views, pipe, bgl, sampler }
    }

    pub struct Renderer {
        pub backend_name: String,
        /// graphics adapters that can drive the window (unique names, discrete GPUs first) and the one in use
        pub gpu_list: Vec<String>,
        pub gpu_name: String,
        /// material albedo array (kept to refresh the live console layer) + its size, and the refresh timer
        albedo_tex: wgpu::Texture,
        tex_res: u32,
        live_last_t: f32,
        /// opt-in frame profiler (`DFL_PROFILE`), see `profiler.rs`
        #[cfg(not(target_arch = "wasm32"))]
        prof: Option<crate::render::profiler::Profiler>,
        quality: QualityProfile,
        surface: wgpu::Surface<'static>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        config: wgpu::SurfaceConfiguration,
        depth_view: wgpu::TextureView,

        post_bgl: wgpu::BindGroupLayout,
        post_sampler: wgpu::Sampler,
        post_params_buf: wgpu::Buffer,
        post_targets: PostTargets,
        /// 3-D scene resolution as a fraction of the window (0.5..1); the final pass upscales, the UI stays native
        render_scale: f32,
        post_pipes: PostPipelines,
        exp_idx: usize,
        last_time_s: f32,
        prev_view_proj: Option<Mat4>,
        exp_debug: Option<wgpu::Buffer>,
        thumbs: Thumbs,

        shadow_view: wgpu::TextureView,
        /// layer 0 (near cascade) and layer 1 (wide cascade) of `sun_shadow_xtra`, as render targets; the array view is
        /// bound at binding 11
        shadow_near_view: wgpu::TextureView,
        shadow_wide_view: wgpu::TextureView,
        shadow_near_pipeline: wgpu::RenderPipeline,
        shadow_wide_pipeline: wgpu::RenderPipeline,
        shadow_xtra_view: wgpu::TextureView,
        shadow_near_res: u32,
        /// near / wide cascades drawn and sampled (`DFL_NEAR_SHADOW`, `DFL_WIDE_SHADOW` = 0|1 force them)
        shadow_near_on: bool,
        shadow_wide_on: bool,
        shadow_bg: wgpu::BindGroup,
        shadow_pipeline: wgpu::RenderPipeline,

        uniform_buf: wgpu::Buffer,
        uniform_bg: wgpu::BindGroup,
        bg_layout: wgpu::BindGroupLayout,
        albedo_view: wgpu::TextureView,
        pbr_view: wgpu::TextureView,
        model_tex: crate::render::textures::ModelTexGpu,
        albedo_sampler: wgpu::Sampler,
        shadow_sampler: wgpu::Sampler,
        geo_icao: String,
        geo_gpu: Vec<GpuGeo>,
        geo_inst_buf: Option<wgpu::Buffer>,
        geo_insts: Vec<InstanceRaw>,
        geo_params: [f32; 4],
        globe: Option<crate::render::globe::GlobeGpu>,
        globe_tried: bool,

        sky_pipeline: wgpu::RenderPipeline,
        world_opaque_pipeline: wgpu::RenderPipeline,
        world_trans_pipeline: wgpu::RenderPipeline,

        meshes: Vec<GpuMesh>,
        instance_buf: wgpu::Buffer,
        batches: SceneBatches,
        staged_instances: Vec<InstanceRaw>,
        /// shadow-pass instances (model matrices) for the three cascades, culled per cascade
        shadow_inst_buf: wgpu::Buffer,
        staged_shadow: Vec<ShadowInst>,
        geo_shadow_buf: Option<wgpu::Buffer>,
        /// scratch: world bounding spheres of one kind's instances; visible world-mesh ranges per pass
        /// (0 main, 1 far, 2 near, 3 wide cascade) as (geo batch, first index, end index)
        inst_spheres: Vec<(Vec3, f32)>,
        geo_draws: [Vec<(u32, u32, u32)>; 4],
        capture_frames: u32,
    }

    /// Upload the shore field (r = signed shoreline distance in m, g = built-shore weight) as an Rg16Float texture.
fn shore_texture(device: &wgpu::Device, queue: &wgpu::Queue, n: u32, sdf: &[[f32; 2]]) -> wgpu::TextureView {
    let t = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shore_sdf"),
        size: wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rg16Float,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let bytes: Vec<u8> = sdf.iter().flat_map(|v| v.iter().flat_map(|&c| shore::f16_bits(c).to_le_bytes())).collect();
    queue.write_texture(
        wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
        &bytes,
        wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(n * 4), rows_per_image: Some(n) },
        wgpu::Extent3d { width: n, height: n, depth_or_array_layers: 1 },
    );
    t.create_view(&wgpu::TextureViewDescriptor::default())
}

impl Renderer {
        #[cfg(target_arch = "wasm32")]
        pub async fn new(canvas: web_sys::HtmlCanvasElement) -> Result<Self, String> {
            let width = canvas.width().max(1);
            let height = canvas.height().max(1);
            let quality = QualityProfile::web_demo();

            let mut selected = None;
            for (backends, label) in [
                (wgpu::Backends::BROWSER_WEBGPU, "WebGPU"),
                (wgpu::Backends::GL, "WebGL2"),
            ] {
                let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
                desc.backends = backends;
                let instance = wgpu::Instance::new(desc);
                let target = wgpu::SurfaceTarget::Canvas(canvas.clone());
                if let Ok(surface) = instance.create_surface(target) {
                    if let Ok(adapter) = instance
                        .request_adapter(&wgpu::RequestAdapterOptions {
                            power_preference: wgpu::PowerPreference::HighPerformance,
                            compatible_surface: Some(&surface),
                            force_fallback_adapter: false,
                            apply_limit_buckets: false,
                        })
                        .await
                    {
                        let limits = wgpu::Limits::downlevel_webgl2_defaults()
                            .using_resolution(adapter.limits());
                        if let Ok((device, queue)) = adapter
                            .request_device(&wgpu::DeviceDescriptor {
                                label: Some("dasFluglotsen_web_device"),
                                required_features: wgpu::Features::empty(),
                                required_limits: limits,
                                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                                memory_hints: wgpu::MemoryHints::Performance,
                                trace: wgpu::Trace::Off,
                            })
                            .await
                        {
                            selected = Some((surface, adapter, device, queue, label.to_string()));
                            break;
                        }
                    }
                }
            }

            let (surface, adapter, device, queue, backend_name) = selected.ok_or_else(|| {
                "Neither WebGPU nor WebGL2 could be initialized on this browser".to_string()
            })?;

            Self::init_with_surface(
                surface,
                adapter,
                device,
                queue,
                width,
                height,
                backend_name,
                quality,
            )
        }

        #[cfg(not(target_arch = "wasm32"))]
        pub async fn new_native(
            window: std::sync::Arc<winit::window::Window>,
            quality: QualityProfile,
            gpu_pref: Option<&str>,
        ) -> Result<Self, String> {
            let size = window.inner_size();
            let width = size.width.max(1);
            let height = size.height.max(1);

            let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
            desc.backends = wgpu::Backends::PRIMARY;
            let instance = wgpu::Instance::new(desc);
            let surface = instance
                .create_surface(window)
                .map_err(|e| format!("Failed to create native surface: {e}"))?;

            // every adapter that can present to this window; the same card can show up once per backend (Vulkan + DX12)
            let mut usable: Vec<wgpu::Adapter> = instance
                .enumerate_adapters(wgpu::Backends::PRIMARY)
                .await
                .into_iter()
                .filter(|a| a.is_surface_supported(&surface))
                .collect();
            let rank = |t: wgpu::DeviceType| match t {
                wgpu::DeviceType::DiscreteGpu => 0,
                wgpu::DeviceType::IntegratedGpu => 1,
                wgpu::DeviceType::VirtualGpu => 2,
                wgpu::DeviceType::Other => 3,
                wgpu::DeviceType::Cpu => 4,
            };
            usable.sort_by_key(|a| rank(a.get_info().device_type));
            let mut gpu_list: Vec<String> = Vec::new();
            for a in &usable {
                let n = a.get_info().name;
                if !n.is_empty() && !gpu_list.contains(&n) {
                    gpu_list.push(n);
                }
            }
            let wanted = gpu_pref.map(str::trim).filter(|p| !p.is_empty() && !p.eq_ignore_ascii_case("auto"));
            let picked = wanted.and_then(|w| {
                let pos = usable.iter().position(|a| a.get_info().name == w)?;
                Some(usable.swap_remove(pos))
            });
            if let (Some(w), None) = (wanted, picked.as_ref()) {
                eprintln!("GPU '{w}' not found, using the automatic choice");
            }
            let adapter = match picked {
                Some(a) => a,
                None => instance
                    .request_adapter(&wgpu::RequestAdapterOptions {
                        power_preference: wgpu::PowerPreference::HighPerformance,
                        compatible_surface: Some(&surface),
                        force_fallback_adapter: false,
                        apply_limit_buckets: false,
                    })
                    .await
                    .map_err(|e| format!("No compatible native GPU adapter found: {e}"))?,
            };

            let adapter_info = adapter.get_info();
            let limits = if quality.downlevel_limits {
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
            } else {
                adapter.limits()
            };

            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some("dasFluglotsen_native_device"),
                    // timestamp queries only for the opt-in profiler (DFL_PROFILE)
                    required_features: if std::env::var("DFL_PROFILE").is_ok() {
                        adapter.features() & wgpu::Features::TIMESTAMP_QUERY
                    } else {
                        wgpu::Features::empty()
                    },
                    required_limits: limits,
                    experimental_features: wgpu::ExperimentalFeatures::disabled(),
                    memory_hints: wgpu::MemoryHints::Performance,
                    trace: wgpu::Trace::Off,
                })
                .await
                .map_err(|e| format!("Failed to request native GPU device: {e}"))?;

            let mut renderer = Self::init_with_surface(
                surface,
                adapter,
                device,
                queue,
                width,
                height,
                format!("{:?} • {}", adapter_info.backend, adapter_info.name),
                quality,
            )?;
            renderer.gpu_name = adapter_info.name.clone();
            if !gpu_list.contains(&renderer.gpu_name) {
                gpu_list.insert(0, renderer.gpu_name.clone());
            }
            renderer.gpu_list = gpu_list;
            let actual = renderer.quality;
            renderer.backend_name = format!(
                "{:?} • {} ({}x MSAA • {}px Shadows)",
                adapter_info.backend, adapter_info.name, actual.msaa_samples, actual.shadow_res
            );
            Ok(renderer)
        }

        #[allow(clippy::too_many_arguments)]
        fn init_with_surface(
            surface: wgpu::Surface<'static>,
            adapter: wgpu::Adapter,
            device: wgpu::Device,
            queue: wgpu::Queue,
            width: u32,
            height: u32,
            backend_name: String,
            mut quality: QualityProfile,
        ) -> Result<Self, String> {
            let caps = surface.get_capabilities(&adapter);
            let format = caps
                .formats
                .iter()
                .copied()
                .find(|f| !f.is_srgb())
                .or_else(|| caps.formats.first().copied())
                .unwrap_or(wgpu::TextureFormat::Bgra8Unorm);

            if quality.msaa_samples > 1 {
                let feat = adapter.get_texture_format_features(HDR_FORMAT);
                let ok = feat
                    .flags
                    .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4)
                    && feat
                        .flags
                        .contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE);
                if !ok {
                    quality.msaa_samples = 1;
                }
            }
            quality.shadow_res = quality
                .shadow_res
                .min(device.limits().max_texture_dimension_2d);

            let mut config = surface
                .get_default_config(&adapter, width, height)
                .ok_or_else(|| "Surface has no compatible configuration".to_string())?;
            config.format = format;
            config.present_mode = wgpu::PresentMode::AutoVsync;
            #[cfg(not(target_arch = "wasm32"))]
            if std::env::var("DFL_CAPTURE").is_ok() {
                config.usage |= wgpu::TextureUsages::COPY_SRC;
            }
            surface.configure(&device, &config);

            let depth_view = create_depth_view(&device, width, height, quality.msaa_samples);

            let post_bgl = {
                let tex = |binding: u32| wgpu::BindGroupLayoutEntry {
                    binding,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                };
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("post_bgl"),
                    entries: &[
                        tex(0),
                        tex(1),
                        wgpu::BindGroupLayoutEntry {
                            binding: 2,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 3,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Buffer {
                                ty: wgpu::BufferBindingType::Uniform,
                                has_dynamic_offset: false,
                                min_binding_size: None,
                            },
                            count: None,
                        },
                        wgpu::BindGroupLayoutEntry {
                            binding: 4,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Depth,
                                view_dimension: wgpu::TextureViewDimension::D2,
                                multisampled: quality.msaa_samples > 1,
                            },
                            count: None,
                        },
                        // linear depth is R32F and only ever read with textureLoad
                        wgpu::BindGroupLayoutEntry {
                            binding: 5,
                            visibility: wgpu::ShaderStages::FRAGMENT,
                            ty: wgpu::BindingType::Texture {
                                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                                view_dimension: wgpu::TextureViewDimension::D2,
                                multisampled: false,
                            },
                            count: None,
                        },
                        tex(6),
                        tex(7),
                    ],
                })
            };
            let post_params_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("post_params"),
                size: std::mem::size_of::<PostUniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let post_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("post_linear_sampler"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                ..Default::default()
            });
            let post_targets = create_post_targets(
                &device,
                &post_bgl,
                &post_sampler,
                &post_params_buf,
                width,
                height,
                quality.msaa_samples,
                &depth_view,
            );
            let post_src = {
                let mut src = include_str!("post.wgsl").to_string();
                if quality.msaa_samples > 1 {
                    src = src
                        .replace("texture_depth_2d;", "texture_depth_multisampled_2d;")
                        .replace(
                            "const DEPTH_SAMPLES: i32 = 1;",
                            &format!("const DEPTH_SAMPLES: i32 = {};", quality.msaa_samples),
                        );
                }
                src
            };
            let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("post_shader"),
                source: wgpu::ShaderSource::Wgsl(post_src.into()),
            });
            let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("post_pl"),
                bind_group_layouts: &[Some(&post_bgl)],
                immediate_size: 0,
            });
            let make_post_pipeline = |label: &str,
                                      fs_entry: &str,
                                      target_fmt: wgpu::TextureFormat,
                                      blend: Option<wgpu::BlendState>| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&post_pl),
                    vertex: wgpu::VertexState {
                        module: &post_shader,
                        entry_point: Some("vs_post"),
                        buffers: &[],
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &post_shader,
                        entry_point: Some(fs_entry),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: target_fmt,
                            blend,
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                })
            };
            let additive_const = wgpu::BlendState {
                color: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Constant,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
                alpha: wgpu::BlendComponent {
                    src_factor: wgpu::BlendFactor::Zero,
                    dst_factor: wgpu::BlendFactor::One,
                    operation: wgpu::BlendOperation::Add,
                },
            };
            let post_pipes = PostPipelines {
                depth_lin: make_post_pipeline("depth_lin", "fs_depth_lin", DLIN_FORMAT, None),
                ssao: make_post_pipeline("ssao", "fs_ssao", HDR_FORMAT, None),
                ssao_blur: make_post_pipeline("ssao_blur", "fs_ssao_blur", HDR_FORMAT, None),
                lum0: make_post_pipeline("lum0", "fs_lum0", HDR_FORMAT, None),
                lum1: make_post_pipeline("lum1", "fs_lum1", HDR_FORMAT, None),
                adapt: make_post_pipeline("adapt", "fs_adapt", HDR_FORMAT, None),
                bloom_down0: make_post_pipeline("bloom_down0", "fs_bloom_down0", HDR_FORMAT, None),
                bloom_down: make_post_pipeline("bloom_down", "fs_bloom_down", HDR_FORMAT, None),
                bloom_up: make_post_pipeline("bloom_up", "fs_bloom_up", HDR_FORMAT, Some(additive_const)),
                composite: make_post_pipeline("composite", "fs_composite", LDR_FORMAT, None),
                final_pass: make_post_pipeline("final", "fs_final", format, None),
            };

            // Directional Sun Shadow Map (2048px Web Demo / 4096px Desktop Ultra)
            let shadow_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("sun_shadow_map"),
                size: wgpu::Extent3d {
                    width: quality.shadow_res,
                    height: quality.shadow_res,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let shadow_view = shadow_tex.create_view(&wgpu::TextureViewDescriptor::default());
            // extra cascades in one 2-layer depth array: 0 = near (a small box round the eye: cab furniture, mullions,
            // people at a few cm per texel), 1 = wide (the whole airfield ahead at a few m per texel)
            let shadow_near_res = quality.shadow_res.min(2048);
            let xtra_tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("sun_shadow_xtra"),
                size: wgpu::Extent3d { width: shadow_near_res, height: shadow_near_res, depth_or_array_layers: 2 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Depth32Float,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            });
            let layer_view = |l: u32| {
                xtra_tex.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2),
                    base_array_layer: l,
                    array_layer_count: Some(1),
                    ..Default::default()
                })
            };
            let (shadow_near_view, shadow_wide_view) = (layer_view(0), layer_view(1));
            let shadow_xtra_view = xtra_tex.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            });
            let shadow_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("shadow_cmp_sampler"),
                address_mode_u: wgpu::AddressMode::ClampToEdge,
                address_mode_v: wgpu::AddressMode::ClampToEdge,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Nearest,
                compare: Some(wgpu::CompareFunction::LessEqual),
                ..Default::default()
            });

            // 10-Layer Dual PBR Texture Arrays (Albedo + Tangent-Normal/Roughness/AO)
            let pbr_res = if quality.downlevel_limits { 512 } else { 1024 };
            let (mut albedo_bytes, mut pbr_bytes) = generate_pbr_texture_arrays(pbr_res);
            crate::render::textures::apply_photo_layers(pbr_res, &mut albedo_bytes, &mut pbr_bytes);
            let tex_size = wgpu::Extent3d {
                width: pbr_res,
                height: pbr_res,
                depth_or_array_layers: TEX_LAYERS,
            };
            let mip_levels = pbr_res.ilog2() + 1;
            let create_tex_array = |label: &str, data: &[u8]| {
                let tex = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: tex_size,
                    mip_level_count: mip_levels,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                for (lvl, bytes) in crate::render::textures::build_mip_chain(data, pbr_res, TEX_LAYERS).iter().enumerate() {
                    let ls = (pbr_res >> lvl).max(1);
                    queue.write_texture(
                        wgpu::TexelCopyTextureInfo {
                            texture: &tex,
                            mip_level: lvl as u32,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        bytes,
                        wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(ls * 4),
                            rows_per_image: Some(ls),
                        },
                        wgpu::Extent3d { width: ls, height: ls, depth_or_array_layers: TEX_LAYERS },
                    );
                }
                let view = tex.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                });
                (tex, view)
            };
            let (albedo_tex, albedo_view) = create_tex_array("pbr_albedo_array", &albedo_bytes);
            let (_pbr_tex, pbr_view) = create_tex_array("pbr_normal_rough_ao_array", &pbr_bytes);
            // GLB-embedded PBR sets of the authored aircraft / vehicles (base sRGB + packed normal/rough/metal), see models.rs
            let model_tex = crate::render::textures::upload_model_textures(&device, &queue, if quality.downlevel_limits { 1 } else { 0 });
            if std::env::var("DFL_DBG").is_ok() {
                eprintln!("model textures: {:.1} MB on the GPU", model_tex.bytes as f32 / 1.048576e6);
            }
            let albedo_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("painterly_sampler"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                address_mode_w: wgpu::AddressMode::ClampToEdge,
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                mipmap_filter: wgpu::MipmapFilterMode::Linear,
                anisotropy_clamp: quality.anisotropy.max(1),
                ..Default::default()
            });

            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("dasFluglotsen_shader"),
                // DFL_SHADER_SRC=<path> hot-loads the world shader (dev iteration without a rebuild)
                source: wgpu::ShaderSource::Wgsl(
                    std::env::var("DFL_SHADER_SRC").ok().and_then(|p| std::fs::read_to_string(p).ok()).map(Into::into).unwrap_or_else(|| include_str!("shader.wgsl").into()),
                ),
            });

            let uniform_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("uniforms"),
                size: std::mem::size_of::<Uniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            // Shadow-only bind group (uniform only so t_shadow isn't aliased while rendered!)
            let shadow_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("shadow_bgl"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });
            let shadow_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("shadow_bg"),
                layout: &shadow_bgl,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                }],
            });
            let shadow_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("shadow_pl"),
                bind_group_layouts: &[Some(&shadow_bgl)],
                immediate_size: 0,
            });

            let vertex_layout = wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2],
            };
            let instance_layout = wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<InstanceRaw>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    3 => Float32x4,
                    4 => Float32x4,
                    5 => Float32x4,
                    6 => Float32x4,
                    7 => Float32x4,
                    8 => Float32x4,
                    9 => Float32x4,
                    10 => Float32x4,
                ],
            };

            // shadow passes read only the model matrix
            let shadow_instance_layout = wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<ShadowInst>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![3 => Float32x4, 4 => Float32x4, 5 => Float32x4, 6 => Float32x4],
            };
            let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow_pipeline"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_shadow"),
                    buffers: &[Some(vertex_layout.clone()), Some(shadow_instance_layout.clone())],
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 2,
                        slope_scale: 2.0,
                        clamp: 0.0,
                    },
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
            let shadow_near_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow_near_pipeline"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_shadow_near"),
                    buffers: &[Some(vertex_layout.clone()), Some(shadow_instance_layout.clone())],
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 2,
                        slope_scale: 2.0,
                        clamp: 0.0,
                    },
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
            let shadow_wide_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow_wide_pipeline"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_shadow_wide"),
                    buffers: &[Some(vertex_layout.clone()), Some(shadow_instance_layout.clone())],
                    compilation_options: Default::default(),
                },
                fragment: None,
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: Some(wgpu::Face::Back),
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
                    stencil: Default::default(),
                    bias: wgpu::DepthBiasState {
                        constant: 2,
                        slope_scale: 2.0,
                        clamp: 0.0,
                    },
                }),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });

            // Main bind group (uniform + texture array + sampler + shadow depth + shadow cmp sampler)
            let bg_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("uniform_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 3,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 4,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 5,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 6,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 7,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 8,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 9,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 10,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 11,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2Array,
                            multisampled: false,
                        },
                        count: None,
                    },
                    // shore field (Rg16Float): r = signed distance to the shoreline (m, + over water), g = built shore
                    wgpu::BindGroupLayoutEntry {
                        binding: 12,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            });
            let lc_view = {
                let t = device.create_texture(&wgpu::TextureDescriptor {
                    label: Some("landcover_default"),
                    size: wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: wgpu::TextureFormat::Rgba8Unorm,
                    usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                    view_formats: &[],
                });
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo { texture: &t, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                    &[0u8, 0, 0, 0],
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(4), rows_per_image: Some(1) },
                    wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                );
                t.create_view(&wgpu::TextureViewDescriptor::default())
            };
            let shore_view = shore_texture(&device, &queue, 1, &[[shore::SHORE_CLAMP_M, 0.0]]);

            let uniform_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("uniform_bg"),
                layout: &bg_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: uniform_buf.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&albedo_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&albedo_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: wgpu::BindingResource::TextureView(&shadow_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 4,
                        resource: wgpu::BindingResource::Sampler(&shadow_sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 5,
                        resource: wgpu::BindingResource::TextureView(&pbr_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 6,
                        resource: wgpu::BindingResource::TextureView(&lc_view),
                    },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&model_tex.tile_base) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&model_tex.tile_nrm) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&model_tex.fus_base) },
                    wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&model_tex.fus_nrm) },
                    wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&shadow_xtra_view) },
                    wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&shore_view) },
                ],
            });

            let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("main_pl"),
                bind_group_layouts: &[Some(&bg_layout)],
                immediate_size: 0,
            });

            let sky_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("sky_pipeline"),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_sky"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs_sky"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState {
                    topology: wgpu::PrimitiveTopology::TriangleList,
                    cull_mode: None,
                    ..Default::default()
                },
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: wgpu::TextureFormat::Depth32Float,
                    depth_write_enabled: Some(false),
                    depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: wgpu::MultisampleState {
                    count: quality.msaa_samples,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                multiview_mask: None,
                cache: None,
            });

            let make_world_pipeline = |label: &str, transparent: bool| {
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(label),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_world"),
                        buffers: &[Some(vertex_layout.clone()), Some(instance_layout.clone())],
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some("fs_world"),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: HDR_FORMAT,
                            blend: if transparent {
                                Some(wgpu::BlendState::ALPHA_BLENDING)
                            } else {
                                None
                            },
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        cull_mode: if transparent {
                            None
                        } else {
                            Some(wgpu::Face::Back)
                        },
                        ..Default::default()
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: wgpu::TextureFormat::Depth32Float,
                        depth_write_enabled: Some(!transparent),
                        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: wgpu::MultisampleState {
                        count: quality.msaa_samples,
                        mask: !0,
                        alpha_to_coverage_enabled: false,
                    },
                    multiview_mask: None,
                    cache: None,
                })
            };

            let world_opaque_pipeline = make_world_pipeline("world_opaque", false);
            let world_trans_pipeline = make_world_pipeline("world_trans", true);

            let upload_mesh = |data: MeshData, name: &str| GpuMesh {
                vbuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(name),
                    contents: bytemuck::cast_slice(&data.vertices),
                    usage: wgpu::BufferUsages::VERTEX,
                }),
                ibuf: device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some(name),
                    contents: bytemuck::cast_slice(&data.indices),
                    usage: wgpu::BufferUsages::INDEX,
                }),
                index_count: data.indices.len() as u32,
                bound: crate::render::cull::mesh_sphere(data.vertices.iter().map(|v| v.pos)),
            };

            let mut meshes: Vec<GpuMesh> = build_all_meshes().into_iter().map(|data| upload_mesh(data, "mesh")).collect();
            {
                // authored model parts (and their LOD copies), in global kind order (kind = MESH_COUNT + n)
                for m in crate::render::models::all_meshes() {
                    meshes.push(upload_mesh(MeshData { vertices: m.vertices.clone(), indices: m.indices.clone() }, "model-part"));
                }
            }

            let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instances"),
                size: (quality.max_instances * std::mem::size_of::<InstanceRaw>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            // three cascades, each with at most every opaque instance
            let shadow_inst_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("shadow_instances"),
                size: (3 * quality.max_instances * std::mem::size_of::<ShadowInst>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let staged_cap = quality.max_instances;
            let thumbs = create_thumbs(&device, config.format, config.width, config.height);
            Ok(Self {
                backend_name,
                gpu_list: Vec::new(),
                gpu_name: String::new(),
                albedo_tex,
                tex_res: pbr_res,
                live_last_t: -100.0,
                #[cfg(not(target_arch = "wasm32"))]
                prof: crate::render::profiler::Profiler::from_env(&device, &queue),
                quality,
                surface,
                device,
                queue,
                config,
                depth_view,
                post_bgl,
                post_sampler,
                post_params_buf,
                post_targets,
                render_scale: 1.0,
                post_pipes,
                exp_idx: 0,
                last_time_s: -1.0,
                prev_view_proj: None,
                exp_debug: None,
                thumbs,
                shadow_view,
                shadow_near_view,
                shadow_wide_view,
                shadow_near_pipeline,
                shadow_wide_pipeline,
                shadow_xtra_view,
                shadow_near_res,
                // off on the Low preset (1024 px shadows): more depth passes are what Low exists to avoid
                shadow_near_on: std::env::var("DFL_NEAR_SHADOW").map(|v| v != "0").unwrap_or(quality.shadow_res >= 2048),
                shadow_wide_on: std::env::var("DFL_WIDE_SHADOW").map(|v| v != "0").unwrap_or(quality.shadow_res >= 2048),
                shadow_bg,
                shadow_pipeline,
                uniform_buf,
                uniform_bg,
                bg_layout,
                albedo_view,
                pbr_view,
                model_tex,
                albedo_sampler,
                shadow_sampler,
                geo_icao: String::new(),
                geo_gpu: Vec::new(),
                geo_inst_buf: None,
                geo_insts: Vec::new(),
                geo_params: [0.0, 0.0, 0.0, 0.0],
                globe: None,
                globe_tried: false,
                sky_pipeline,
                world_opaque_pipeline,
                world_trans_pipeline,
                meshes,
                instance_buf,
                batches: SceneBatches::new(),
                staged_instances: Vec::with_capacity(staged_cap),
                shadow_inst_buf,
                staged_shadow: Vec::with_capacity(staged_cap),
                geo_shadow_buf: None,
                inst_spheres: Vec::new(),
                geo_draws: Default::default(),
                capture_frames: 0,
            })
        }

        /// (Re)load baked real-world geometry/terrain/land-cover when the active airport changes.
        /// `runways`: runway centre-line segments (x, z), for the built-shore channel of the shore field
        fn ensure_geo(&mut self, icao: &str, elev_ft: i32, runways: &[([f32; 2], [f32; 2])]) {
            if self.geo_icao == icao {
                return;
            }
            self.geo_icao = icao.to_string();
            self.geo_gpu.clear();
            self.geo_inst_buf = None;
            self.geo_shadow_buf = None;
            self.geo_insts.clear();
            self.geo_params = [0.0; 4];
            let mut lc_size = 1u32;
            let mut lc_bytes: Vec<u8> = vec![0, 0, 0, 0];
            if let Some(world) = crate::render::geomesh::build_world(icao, elev_ft) {
                let mut insts: Vec<InstanceRaw> = Vec::new();
                let t_load = std::time::Instant::now();
                let mut tile_s = 0.0f32;
                for mut b in world.batches {
                    // order the triangles by ground tile so each pass draws only the tiles it can see
                    let t0 = std::time::Instant::now();
                    let pos: Vec<[f32; 3]> = b.verts.iter().map(|v| v.pos).collect();
                    let tiles = crate::render::cull::tile_mesh(&pos, &mut b.idx, &Mat4::from_cols_array_2d(&b.mat.model));
                    tile_s += t0.elapsed().as_secs_f32();
                    let vbuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("geo_vbuf"),
                        contents: bytemuck::cast_slice(&b.verts),
                        usage: wgpu::BufferUsages::VERTEX,
                    });
                    let ibuf = self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("geo_ibuf"),
                        contents: bytemuck::cast_slice(&b.idx),
                        usage: wgpu::BufferUsages::INDEX,
                    });
                    self.geo_gpu.push(GpuGeo { vbuf, ibuf, index_count: b.idx.len() as u32, cast_shadow: b.cast_shadow, tiles });
                    insts.push(b.mat);
                }
                eprintln!(
                    "world mesh: {} batches, {} k triangles, {} tiles (tiling {:.0} ms, upload {:.0} ms)",
                    self.geo_gpu.len(),
                    self.geo_gpu.iter().map(|g| g.index_count as usize / 3).sum::<usize>() / 1000,
                    self.geo_gpu.iter().map(|g| g.tiles.len()).sum::<usize>(),
                    tile_s * 1000.0,
                    (t_load.elapsed().as_secs_f32() - tile_s) * 1000.0
                );
                let models: Vec<ShadowInst> = insts.iter().map(|i| i.model).collect();
                self.geo_shadow_buf = Some(self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("geo_shadow_instances"),
                    contents: bytemuck::cast_slice(&models),
                    usage: wgpu::BufferUsages::VERTEX,
                }));
                self.geo_inst_buf = Some(self.device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("geo_instances"),
                    contents: bytemuck::cast_slice(&insts),
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                }));
                self.geo_insts = insts;
                self.geo_params = [0.0, world.sea_y, 1.0, 0.0];
                if let Some(lc) = world.landcover {
                    lc_size = lc.size;
                    lc_bytes = lc.rgba;
                    self.geo_params[0] = crate::data::real::geo::LC_HALF_EXTENT_M;
                }
                // w: mowing direction of the airfield turf (radians in the xz plane) = the longest runway's axis
                if let Some((a, b)) = runways.iter().max_by(|p, q| {
                    let lp = (p.1[0] - p.0[0]).hypot(p.1[1] - p.0[1]);
                    let lq = (q.1[0] - q.0[0]).hypot(q.1[1] - q.0[1]);
                    lp.total_cmp(&lq)
                }) {
                    self.geo_params[3] = (b[1] - a[1]).atan2(b[0] - a[0]);
                }
            }
            let tex = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("landcover"),
                size: wgpu::Extent3d { width: lc_size, height: lc_size, depth_or_array_layers: 1 },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
            });
            self.queue.write_texture(
                wgpu::TexelCopyTextureInfo { texture: &tex, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
                &lc_bytes,
                wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(lc_size * 4), rows_per_image: Some(lc_size) },
                wgpu::Extent3d { width: lc_size, height: lc_size, depth_or_array_layers: 1 },
            );
            let lc_view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            let shore_view = if lc_size > 1 {
                let t0 = std::time::Instant::now();
                let (n, sdf) = shore::shore_sdf(&lc_bytes, lc_size, self.geo_params[0], runways);
                eprintln!("shore distance field {n}x{n} in {:.0} ms", t0.elapsed().as_secs_f32() * 1000.0);
                shore_texture(&self.device, &self.queue, n, &sdf)
            } else {
                shore_texture(&self.device, &self.queue, 1, &[[shore::SHORE_CLAMP_M, 0.0]])
            };
            self.uniform_bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("uniform_bg"),
                layout: &self.bg_layout,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: self.uniform_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&self.albedo_view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(&self.albedo_sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&self.shadow_view) },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(&self.shadow_sampler) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(&self.pbr_view) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(&lc_view) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(&self.model_tex.tile_base) },
                    wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::TextureView(&self.model_tex.tile_nrm) },
                    wgpu::BindGroupEntry { binding: 9, resource: wgpu::BindingResource::TextureView(&self.model_tex.fus_base) },
                    wgpu::BindGroupEntry { binding: 10, resource: wgpu::BindingResource::TextureView(&self.model_tex.fus_nrm) },
                    wgpu::BindGroupEntry { binding: 11, resource: wgpu::BindingResource::TextureView(&self.shadow_xtra_view) },
                    wgpu::BindGroupEntry { binding: 12, resource: wgpu::BindingResource::TextureView(&shore_view) },
                ],
            });
        }

        pub fn device(&self) -> &wgpu::Device {
            &self.device
        }

        pub fn queue(&self) -> &wgpu::Queue {
            &self.queue
        }

        pub fn surface_format(&self) -> wgpu::TextureFormat {
            self.config.format
        }

        pub fn size(&self) -> (u32, u32) {
            (self.config.width, self.config.height)
        }

        pub fn quality(&self) -> QualityProfile {
            self.quality
        }

        /// Turn vertical sync on (frames paced to the display) or off (as fast as the GPU goes; used by the benchmark).
        pub fn set_vsync(&mut self, on: bool) {
            let mode = if on { wgpu::PresentMode::AutoVsync } else { wgpu::PresentMode::AutoNoVsync };
            if self.config.present_mode != mode {
                self.config.present_mode = mode;
                self.surface.configure(&self.device, &self.config);
            }
        }

        pub fn vsync(&self) -> bool {
            self.config.present_mode != wgpu::PresentMode::AutoNoVsync
        }

        pub fn surface_size(&self) -> (u32, u32) {
            (self.config.width, self.config.height)
        }

        /// Size of the 3-D scene targets (window size times the render scale).
        pub fn scene_size(&self) -> (u32, u32) {
            let s = self.render_scale;
            (((self.config.width as f32 * s).round() as u32).max(1), ((self.config.height as f32 * s).round() as u32).max(1))
        }

        pub fn render_scale(&self) -> f32 {
            self.render_scale
        }

        /// Render the 3-D scene at `s` (0.5..1) of the window resolution; takes effect next frame.
        pub fn set_render_scale(&mut self, s: f32) {
            let s = (s * 20.0).round() / 20.0;
            let s = s.clamp(0.5, 1.0);
            if (s - self.render_scale).abs() < 1e-3 {
                return;
            }
            self.render_scale = s;
            self.rebuild_scene_targets();
        }

        fn rebuild_scene_targets(&mut self) {
            let (w, h) = self.scene_size();
            self.depth_view = create_depth_view(&self.device, w, h, self.quality.msaa_samples);
            self.post_targets = create_post_targets(
                &self.device,
                &self.post_bgl,
                &self.post_sampler,
                &self.post_params_buf,
                w,
                h,
                self.quality.msaa_samples,
                &self.depth_view,
            );
            self.prev_view_proj = None;
        }

        pub fn resize(&mut self, width: u32, height: u32) {
            let w = width.max(1);
            let h = height.max(1);
            if self.config.width == w && self.config.height == h {
                return;
            }
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.device, &self.config);
            let (w, h) = self.scene_size();
            self.depth_view = create_depth_view(&self.device, w, h, self.quality.msaa_samples);
            self.post_targets = create_post_targets(
                &self.device,
                &self.post_bgl,
                &self.post_sampler,
                &self.post_params_buf,
                w,
                h,
                self.quality.msaa_samples,
                &self.depth_view,
            );
            self.prev_view_proj = None;
            self.thumbs.scratch = make_thumb_tex(&self.device, self.config.format, "thumb_scratch", self.config.width, self.config.height);
        }

        /// Views of the live CCTV thumbnail textures (`THUMB_COUNT` of `THUMB_W`x`THUMB_H`, surface format).
        pub fn thumb_views(&self) -> &[wgpu::TextureView] {
            &self.thumbs.views
        }

        pub fn render(&mut self, sim: &Simulation, time_s: f32) {
            self.render_with_overlay(sim, time_s, |_, _, _, _, _, _, _| {});
        }

        /// Render the scene from the simulation's current camera (the caller has pointed `sim.tower.cctv_pose` at camera
        /// `idx`) into CCTV thumbnail texture `idx` instead of the window. Leaves all temporal state untouched.
        pub fn render_thumbnail(&mut self, sim: &Simulation, time_s: f32, idx: usize) {
            if idx >= THUMB_COUNT {
                return;
            }
            self.render_impl(sim, time_s, |_, _, _, _, _, _, _| {}, Some(idx));
        }

        /// Refresh the player's console picture (texture layer `TEX_LIVE_SCREEN`) from the simulation twice a second while
        /// the player is in the cab. CPU-drawn low-res frame (render/livescreen.rs), nearest-upscaled, own mip chain.
        #[cfg(not(target_arch = "wasm32"))]
        pub fn update_live_screen(&mut self, sim: &Simulation, time_s: f32) {
            if sim.state.mode == GameMode::Landing || sim.player.is_away() {
                return;
            }
            if time_s - self.live_last_t < 0.5 && time_s >= self.live_last_t {
                return;
            }
            self.live_last_t = time_s;
            let frame = crate::render::livescreen::draw(sim, time_s);
            let res = self.tex_res;
            let rgba = crate::render::livescreen::to_rgba(&frame, res as usize);
            let layer = crate::render::scene::TEX_LIVE_SCREEN;
            for (lvl, bytes) in crate::render::textures::build_mip_chain(&rgba, res, 1).iter().enumerate() {
                let ls = (res >> lvl).max(1);
                self.queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &self.albedo_tex,
                        mip_level: lvl as u32,
                        origin: wgpu::Origin3d { x: 0, y: 0, z: layer },
                        aspect: wgpu::TextureAspect::All,
                    },
                    bytes,
                    wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(ls * 4), rows_per_image: Some(ls) },
                    wgpu::Extent3d { width: ls, height: ls, depth_or_array_layers: 1 },
                );
            }
        }

        pub fn render_with_overlay<F>(&mut self, sim: &Simulation, time_s: f32, overlay_fn: F)
        where
            F: FnOnce(
                &wgpu::Device,
                &wgpu::Queue,
                &mut wgpu::CommandEncoder,
                &wgpu::TextureView,
                wgpu::TextureFormat,
                u32,
                u32,
            ),
        {
            #[cfg(not(target_arch = "wasm32"))]
            self.update_live_screen(sim, time_s);
            self.render_impl(sim, time_s, overlay_fn, None);
        }

        fn render_impl<F>(&mut self, sim: &Simulation, time_s: f32, overlay_fn: F, thumb: Option<usize>)
        where
            F: FnOnce(
                &wgpu::Device,
                &wgpu::Queue,
                &mut wgpu::CommandEncoder,
                &wgpu::TextureView,
                wgpu::TextureFormat,
                u32,
                u32,
            ),
        {
            let saved_temporal = (self.prev_view_proj, self.last_time_s, self.exp_idx);
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(p) = self.prof.as_mut() {
                p.begin_frame();
            }
            let ap = sim.current_airport();
            let rw_segs: Vec<([f32; 2], [f32; 2])> = ap
                .runways
                .iter()
                .map(|r| {
                    let h = r.heading_deg.to_radians();
                    let (dx, dz) = (h.sin() * r.length_m * 0.5, -h.cos() * r.length_m * 0.5);
                    ([r.center[0] - dx, r.center[1] - dz], [r.center[0] + dx, r.center[1] + dz])
                })
                .collect();
            self.ensure_geo(ap.icao, ap.elevation_ft, &rw_segs);
            let (cam_pos, look_at, fov_deg, roll_deg) = if sim.state.mode == GameMode::Landing {
                let ang = time_s * 0.14;
                let r = 560.0;
                ([ang.cos() * r, 175.0, ang.sin() * r], [0.0, 12.0, 0.0], 54.0, 0.0)
            } else {
                sim.tower.camera_world_pose(ap, sim.state.current_tower_idx)
            };

            let (cam_pos, look_at) = match crate::render::crew::debug_cam(sim) {
                Some((c, l)) => (c, l),
                None => (cam_pos, look_at),
            };
            #[cfg(not(target_arch = "wasm32"))]
            let fov_deg = std::env::var("DFL_FOV").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(fov_deg);
            let aspect = (self.config.width as f32 / self.config.height.max(1) as f32).max(0.1);
            // Reversed Z (near -> depth 1, far -> 0, cleared to 0, GreaterEqual): float depth then keeps ~0.1 mm
            // resolution at 1 km instead of ~0.25 m, so pavement, shoulder, marking and terrain layers stacked a
            // few centimetres apart no longer z-fight ("texture clipping") when seen from the tower.
            let proj = Mat4::perspective_rh(fov_deg.to_radians(), aspect, CAM_FAR_M, CAM_NEAR_M);
            let fwd = (Vec3::from(look_at) - Vec3::from(cam_pos)).normalize_or_zero();
            let right = fwd.cross(Vec3::Y).normalize_or_zero();
            let base_up = right.cross(fwd).normalize_or_zero();
            let rr = roll_deg.to_radians();
            let cam_up = if right.length_squared() > 0.001 && roll_deg.abs() > 0.001 {
                (base_up * rr.cos() + right * rr.sin()).normalize_or_zero()
            } else {
                Vec3::Y
            };
            let view = Mat4::look_at_rh(Vec3::from(cam_pos), Vec3::from(look_at), cam_up);
            let view_proj = proj * view;
            let inv_view_proj = view_proj.inverse();

            // Directional sun light: one ortho box fitted to where the camera is looking (tower area by default),
            // with the box origin snapped to whole shadow-map texels in light space so edges do not swim/shimmer
            // when the sun moves or the camera pans.
            let active_tw = &ap.towers[sim.state.current_tower_idx % ap.towers.len()];
            let tw_center = Vec3::new(active_tw.pos[0], 0.0, active_tw.pos[2]);
            let sun_dir = Vec3::from(sim.env.sun_dir).normalize_or_zero();
            // shadows follow the sun all the way down (held at >= 4.6 deg so they stay a usable length near sunrise /
            // sunset); after sunset the moon (opposite the sun, as the sky shader draws it) casts them
            let light_dir = if sun_dir.y > -0.02 {
                let h = Vec3::new(sun_dir.x, 0.0, sun_dir.z).normalize_or_zero();
                let y = sun_dir.y.max(0.08);
                (h * (1.0 - y * y).sqrt() + Vec3::Y * y).normalize()
            } else {
                Vec3::new(-sun_dir.x, (-sun_dir.y).max(0.28), -sun_dir.z).normalize()
            };
            let cam_v = Vec3::from(cam_pos);
            let shadow_center = if Vec3::new(cam_v.x - tw_center.x, 0.0, cam_v.z - tw_center.z).length() > 420.0 {
                let f = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
                Vec3::new(cam_v.x, 0.0, cam_v.z) + f * 260.0
            } else {
                tw_center
            };
            let shadow_half = 780.0f32;
            let eye_dist = 3200.0f32;
            let light_view = Mat4::look_at_rh(light_dir * eye_dist, Vec3::ZERO, Vec3::Y);
            let c_ls = light_view.transform_point3(shadow_center);
            let texel_ws = 2.0 * shadow_half / self.quality.shadow_res.max(512) as f32;
            let sx = (c_ls.x / texel_ws).round() * texel_ws;
            let sy = (c_ls.y / texel_ws).round() * texel_ws;
            let depth_c = -c_ls.z;
            let light_proj = Mat4::orthographic_rh(
                sx - shadow_half,
                sx + shadow_half,
                sy - shadow_half,
                sy + shadow_half,
                (depth_c - 1600.0).max(10.0),
                depth_c + 2150.0,
            );
            let light_view_proj = light_proj * light_view;
            // near cascade: a box of NEAR_SHADOW_HALF_M a little ahead of the eye, snapped to its own texels
            let near_c = cam_v + fwd * (NEAR_SHADOW_HALF_M * 0.4);
            let n_ls = light_view.transform_point3(near_c);
            let near_texel = 2.0 * NEAR_SHADOW_HALF_M / self.shadow_near_res as f32;
            let (nx, ny) = ((n_ls.x / near_texel).round() * near_texel, (n_ls.y / near_texel).round() * near_texel);
            let (near_z0, near_z1) = ((-n_ls.z - 1600.0).max(10.0), -n_ls.z + 260.0);
            let light_view_proj_near = Mat4::orthographic_rh(
                nx - NEAR_SHADOW_HALF_M,
                nx + NEAR_SHADOW_HALF_M,
                ny - NEAR_SHADOW_HALF_M,
                ny + NEAR_SHADOW_HALF_M,
                near_z0,
                near_z1,
            ) * light_view;
            // wide cascade: the airfield ahead of the view (1.2 km ahead of the eye, 3 km either way)
            let fwd_h = Vec3::new(fwd.x, 0.0, fwd.z).normalize_or_zero();
            let wide_c = Vec3::new(cam_v.x, 0.0, cam_v.z) + fwd_h * 1200.0;
            let w_ls = light_view.transform_point3(wide_c);
            let wide_texel = 2.0 * WIDE_SHADOW_HALF_M / self.shadow_near_res as f32;
            let (wx, wy) = ((w_ls.x / wide_texel).round() * wide_texel, (w_ls.y / wide_texel).round() * wide_texel);
            let (wide_z0, wide_z1) = (-w_ls.z - 4200.0, -w_ls.z + 4200.0);
            let light_view_proj_wide = Mat4::orthographic_rh(
                wx - WIDE_SHADOW_HALF_M,
                wx + WIDE_SHADOW_HALF_M,
                wy - WIDE_SHADOW_HALF_M,
                wy + WIDE_SHADOW_HALF_M,
                wide_z0,
                wide_z1,
            ) * light_view;

            // weather as the eye sees it: eased toward the sim's weather type (sim::environment::WeatherBlend)
            let wxb = &sim.env.wx;
            let (fog_rgb, fog_density, wet) = (wxb.fog_rgb, wxb.fog_density, wxb.wet);
            let night = sim.env.night_factor;
            let fog_col = [
                fog_rgb[0] * (1.0 - night * 0.78),
                fog_rgb[1] * (1.0 - night * 0.76),
                fog_rgb[2] * (1.0 - night * 0.68),
            ];

            // camera_sheltered: 1 when the eye is inside the glass line of the active tower cab (or its shaft), 0 on the
            // balcony / outside. Fades rain / snow particles, mist and wet response that must not exist under cover.
            let cab_edge_r = (active_tw.cab_radius_m * 0.84).max(4.4);
            let sheltered = if sim.player.is_away() {
                // on foot / in a buggy / in the elevator: shelter comes from the player state (terminal roof, elevator shell)
                sim.player.shelter.clamp(0.0, 1.0)
            } else {
                let dx = cam_pos[0] - active_tw.pos[0];
                let dz = cam_pos[2] - active_tw.pos[2];
                let d = (dx * dx + dz * dz).sqrt();
                let rad_k = 1.0 - ((d - (cab_edge_r - 0.55)) / 0.5).clamp(0.0, 1.0);
                let h_k = 1.0 - ((cam_pos[1] - (active_tw.cab_height_m + 3.45)) / 0.4).clamp(0.0, 1.0);
                rad_k * rad_k * (3.0 - 2.0 * rad_k) * h_k
            };
            let flash_u = match sim.player.flash_beam() {
                Some((p, d, k)) => ([p[0], p[1], p[2], k], [d[0], d[1], d[2], 0.80f32]),
                None => ([0.0; 4], [0.0, -1.0, 0.0, 1.0]),
            };
            let uniforms = Uniforms {
                view_proj: view_proj.to_cols_array_2d(),
                inv_view_proj: inv_view_proj.to_cols_array_2d(),
                light_view_proj: light_view_proj.to_cols_array_2d(),
                cam_pos: [cam_pos[0], cam_pos[1], cam_pos[2], 1.0 / (self.quality.shadow_res.max(512) as f32)],
                sun_dir: [sim.env.sun_dir[0], sim.env.sun_dir[1], sim.env.sun_dir[2], 0.0],
                sun_color: [sim.env.sun_color[0], sim.env.sun_color[1], sim.env.sun_color[2], 1.0],
                ambient_color: [
                    sim.env.ambient_color[0],
                    sim.env.ambient_color[1],
                    sim.env.ambient_color[2],
                    1.0,
                ],
                fog_color_density: [fog_col[0], fog_col[1], fog_col[2], fog_density],
                env_params: [time_s, night, sim.env.aurora_strength, wet],
                cab_light_pos: [active_tw.pos[0], active_tw.cab_height_m + 3.0, active_tw.pos[2] - 1.8, (active_tw.cab_radius_m * 1.45).max(12.0)],
                geo_params: self.geo_params,
                cab_params: [sheltered, cab_edge_r, active_tw.cab_height_m, active_tw.cab_height_m + 3.85],
                flash_pos: flash_u.0,
                flash_dir: flash_u.1,
                wx_kind: [wxb.rain, wxb.storm, wxb.snow, wxb.fog],
                wx_cloud: [wxb.cover, wxb.strat, wxb.dark, wxb.precip],
                wx_wind: [
                    wxb.cloud_off[0],
                    wxb.cloud_off[1],
                    crate::sim::environment::WIND_DIR[0] * wxb.wind_mps,
                    crate::sim::environment::WIND_DIR[1] * wxb.wind_mps,
                ],
                light_view_proj_near: light_view_proj_near.to_cols_array_2d(),
                shadow_near: [1.0 / self.shadow_near_res as f32, 1.0 / (near_z1 - near_z0), near_texel, if self.shadow_near_on { 1.0 } else { 0.0 }],
                light_view_proj_wide: light_view_proj_wide.to_cols_array_2d(),
                shadow_wide: [1.0 / self.shadow_near_res as f32, 1.0 / (wide_z1 - wide_z0), wide_texel, if self.shadow_wide_on { 1.0 } else { 0.0 }],
            };
            self.queue
                .write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

            self.exp_idx ^= 1;
            let exp_idx = self.exp_idx;
            {
                // Post-process parameters: camera basis (for depth reconstruction), sun, exposure, grade
                let sun_world = Vec3::from(cam_pos) + sun_dir * 2000.0;
                let clip = view_proj * sun_world.extend(1.0);
                let (su, sv, in_front) = if clip.w > 0.01 {
                    (clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5, 1.0f32)
                } else {
                    (0.5, 0.5, 0.0)
                };
                let overcast = sim.env.wx.overcast;
                let sun_vis = in_front
                    * ((sun_dir.y + 0.02) / 0.10).clamp(0.0, 1.0)
                    * (1.0 - overcast * 0.9)
                    * (1.0 - night);
                let sy = sun_dir.y.clamp(-1.0, 1.0);
                // Manual exposure curve: the anchor / clamp range of the auto exposure
                let exposure = 1.18 + night * 0.85 - (sy.max(0.0) * 0.12) * (1.0 - night);
                // Metering target: mid-grey key relative to the day anchor; dimmer at night so dark scenes stay dark
                let key = AUTO_EXPOSURE_KEY * exposure * (1.0 - night * 0.8);
                let dt = if self.last_time_s >= 0.0 && time_s > self.last_time_s {
                    (time_s - self.last_time_s).min(0.25)
                } else {
                    1.0 / 60.0
                };
                self.last_time_s = time_s;

                // time-of-day / weather colour grade
                let golden = (-((sy - 0.10) / 0.17).powi(2)).exp() * (1.0 - night * 0.6) * (1.0 - overcast * 0.55);
                let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
                let wb_gold = lerp3([1.0, 1.0, 1.0], [1.045, 1.0, 0.925], golden);
                let wb = lerp3(wb_gold, [wb_gold[0] * 0.90, wb_gold[1] * 0.97, wb_gold[2] * 1.12], night);
                let grey = sim.env.wx.grade_grey;
                let sat = (1.05 + 0.07 * golden - 0.10 * night) * (1.0 - grey);
                let contrast = 0.28 + 0.05 * (1.0 - overcast) - 0.06 * night;
                let sh_tint = lerp3([0.93, 1.0, 1.07], [0.88, 0.99, 1.12], night);
                let hi_tint = lerp3([1.03, 1.0, 0.97], [1.08, 0.99, 0.88], golden);
                #[cfg(not(target_arch = "wasm32"))]
                let post_off: f32 = std::env::var("DFL_POST_OFF").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(0) as f32;
                #[cfg(target_arch = "wasm32")]
                let post_off: f32 = 0.0;
                let hq = if self.quality.downlevel_limits || self.quality.post_lite { 0.5f32 } else { 1.0 };
                let dof = if sim.state.mode == GameMode::Landing { 1.0f32 } else { 0.10 };
                let mblur = if self.quality.downlevel_limits || self.quality.post_lite { 0.0f32 } else { 0.45 };
                let prev_vp = self.prev_view_proj.unwrap_or(view_proj);
                self.prev_view_proj = Some(view_proj);
                let cols = view.to_cols_array_2d();
                let (c_right, c_up, c_fwd) = (
                    [cols[0][0], cols[1][0], cols[2][0]],
                    [cols[0][1], cols[1][1], cols[2][1]],
                    [-cols[0][2], -cols[1][2], -cols[2][2]],
                );
                let (sw, sh) = { let (w, h) = self.scene_size(); (w as f32, h as f32) };
                let ap_polish = sim.current_airport().icao == "KSFO" && crate::render::scene::interior::cam_in_concourse(sim.current_airport(), glam::Vec3::from(cam_pos));
                let post = PostUniforms {
                    prev_vp: prev_vp.to_cols_array_2d(),
                    cam_pos: [cam_pos[0], cam_pos[1], cam_pos[2], CAM_NEAR_M],
                    cam_right: [c_right[0], c_right[1], c_right[2], CAM_FAR_M],
                    cam_up: [c_up[0], c_up[1], c_up[2], proj.x_axis.x],
                    cam_fwd: [c_fwd[0], c_fwd[1], c_fwd[2], proj.y_axis.y],
                    sun_dir: [sun_dir.x, sun_dir.y, sun_dir.z, hq],
                    sun_color: [sim.env.sun_color[0], sim.env.sun_color[1], sim.env.sun_color[2], post_off],
                    sun: [su, sv, sun_vis, aspect],
                    misc: [time_s, night, exposure, overcast],
                    misc2: [dt, key, exposure * 0.45, exposure * 2.8],
                    misc3: [wet, fog_density, dof, mblur],
                    grade: [sat, contrast, 0.0, 0.85 + 0.15 * hq],
                    wb: [wb[0], wb[1], wb[2], 0.24],
                    shadow_tint: [sh_tint[0], sh_tint[1], sh_tint[2], 0.30 + 0.15 * night],
                    high_tint: [hi_tint[0], hi_tint[1], hi_tint[2], 0.30],
                    screen: [sw, sh, 1.0 / sw, 1.0 / sh],
                    // security-camera viewer: filter on, signal present, per-camera seed, indoor
                    cctv: [
                        if sim.tower.cctv_open { 1.0 } else { 0.0 },
                        if sim.tower.cctv_pose.is_some() { 1.0 } else { 0.0 },
                        sim.tower.cctv_seed,
                        if sim.tower.cctv_indoor { 1.0 } else { 0.0 },
                    ],
                    // rain on the lens: outdoor cameras in rain / storms (snow sticks less, so a little)
                    cctv2: [
                        1.0,
                        if sim.tower.cctv_indoor { 0.0 } else { ((sim.env.wx.rain + sim.env.wx.storm) * sim.env.wx.precip.max(0.4) + 0.3 * sim.env.wx.snow).clamp(0.0, 1.0) },
                        if ap_polish { 1.0 } else { 0.0 },
                        self.render_scale,
                    ],
                };
                self.queue.write_buffer(&self.post_params_buf, 0, bytemuck::bytes_of(&post));
            }

            prof_cpu!(self, "prep");
            build_scene(sim, &mut self.batches, time_s);
            prof_cpu!(self, "build_scene");

            // Instances per pass. The instance budget is spent exactly as before (opaque kinds first, then
            // transparent, up to `max_instances`); then the main pass keeps what touches the view frustum and each
            // shadow cascade what touches its own clip box (casters outside the view still cast into it).
            self.staged_instances.clear();
            self.staged_shadow.clear();
            let max_inst = self.quality.max_instances;
            let n_kinds = self.batches.opaque.len();
            let nm = self.meshes.len().min(n_kinds);
            let mut opaque_ranges = vec![(0u32, 0u32); n_kinds];
            let mut trans_ranges = vec![(0u32, 0u32); n_kinds];
            let mut shadow_ranges = [vec![(0u32, 0u32); n_kinds], vec![(0u32, 0u32); n_kinds], vec![(0u32, 0u32); n_kinds]];
            let mut budget = max_inst;
            let mut take = |len: usize| {
                let t = len.min(budget);
                budget -= t;
                t
            };
            let take_o: Vec<usize> = (0..nm).map(|i| take(self.batches.opaque[i].len())).collect();
            let take_t: Vec<usize> = (0..nm).map(|i| take(self.batches.transparent[i].len())).collect();
            let no_cull = crate::render::cull::disabled();
            let all = Frustum::from_matrix(&Mat4::orthographic_rh(-1e9, 1e9, -1e9, 1e9, -1e9, 1e9));
            let cam_fr = if no_cull { all } else { Frustum::from_matrix(&view_proj) };
            let sh_on = [true, self.shadow_near_on, self.shadow_wide_on];
            let sh_fr = if no_cull {
                [all; 3]
            } else {
                [
                    Frustum::from_matrix(&light_view_proj),
                    Frustum::from_matrix(&light_view_proj_near),
                    Frustum::from_matrix(&light_view_proj_wide),
                ]
            };
            for i in 0..nm {
                let bound = self.meshes[i].bound;
                let list = &self.batches.opaque[i][..take_o[i]];
                self.inst_spheres.clear();
                self.inst_spheres.extend(list.iter().map(|inst| instance_sphere(&inst.model, bound)));
                let start = self.staged_instances.len() as u32;
                for (inst, &(c, r)) in list.iter().zip(&self.inst_spheres) {
                    if cam_fr.sphere(c, r) {
                        self.staged_instances.push(*inst);
                    }
                }
                opaque_ranges[i] = (start, self.staged_instances.len() as u32);
                for k in 0..3 {
                    if !sh_on[k] {
                        continue;
                    }
                    let start = self.staged_shadow.len() as u32;
                    for (inst, &(c, r)) in list.iter().zip(&self.inst_spheres) {
                        if sh_fr[k].sphere(c, r) {
                            self.staged_shadow.push(inst.model);
                        }
                    }
                    shadow_ranges[k][i] = (start, self.staged_shadow.len() as u32);
                }
            }
            for i in 0..nm {
                let bound = self.meshes[i].bound;
                let start = self.staged_instances.len() as u32;
                for inst in &self.batches.transparent[i][..take_t[i]] {
                    let (c, r) = instance_sphere(&inst.model, bound);
                    if cam_fr.sphere(c, r) {
                        self.staged_instances.push(*inst);
                    }
                }
                trans_ranges[i] = (start, self.staged_instances.len() as u32);
            }
            // world meshes: visible tile ranges per pass
            for d in &mut self.geo_draws {
                d.clear();
            }
            let mut ranges: Vec<(u32, u32)> = Vec::new();
            for (gi, g) in self.geo_gpu.iter().enumerate() {
                for k in 0..4 {
                    let fr = if k == 0 {
                        &cam_fr
                    } else if g.cast_shadow && sh_on[k - 1] {
                        &sh_fr[k - 1]
                    } else {
                        continue;
                    };
                    ranges.clear();
                    visible_ranges(&g.tiles, fr, &mut ranges);
                    self.geo_draws[k].extend(ranges.iter().map(|&(a, b)| (gi as u32, a, b)));
                }
            }

            if !self.staged_instances.is_empty() {
                self.queue.write_buffer(
                    &self.instance_buf,
                    0,
                    bytemuck::cast_slice(&self.staged_instances),
                );
            }
            if !self.staged_shadow.is_empty() {
                self.queue.write_buffer(&self.shadow_inst_buf, 0, bytemuck::cast_slice(&self.staged_shadow));
            }

            // airfield / street lights burn only after dusk
            if let Some(ib) = &self.geo_inst_buf {
                if self.geo_insts.iter().any(|i| i.emissive_rgb_str[3] > 0.0) {
                    let lit: Vec<InstanceRaw> = self
                        .geo_insts
                        .iter()
                        .map(|i| {
                            let mut m = *i;
                            m.emissive_rgb_str[3] *= (night * 1.25).clamp(0.0, 1.0);
                            m
                        })
                        .collect();
                    self.queue.write_buffer(ib, 0, bytemuck::cast_slice(&lit));
                }
            }
            prof_cpu!(self, "stage_cull_upload");
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(p) = self.prof.as_mut() {
                let tri = |ranges: &[(u32, u32)]| -> f64 {
                    (0..nm).map(|i| (self.meshes[i].index_count / 3) as f64 * (ranges[i].1 - ranges[i].0) as f64).sum::<f64>() / 1000.0
                };
                let geo_tri = |k: usize| self.geo_draws[k].iter().map(|d| ((d.2 - d.1) / 3) as f64).sum::<f64>() / 1000.0;
                p.count("inst_main", self.staged_instances.len() as f64);
                p.count("inst_shadow", self.staged_shadow.len() as f64);
                p.count("inst_total", (take_o.iter().sum::<usize>() + take_t.iter().sum::<usize>()) as f64);
                p.count("inst_dropped", (self.batches.opaque.iter().chain(self.batches.transparent.iter()).map(|v| v.len()).sum::<usize>() as f64 - (take_o.iter().sum::<usize>() + take_t.iter().sum::<usize>()) as f64).max(0.0));
                p.count("ktri_main", tri(&opaque_ranges) + tri(&trans_ranges) + geo_tri(0));
                p.count("ktri_shadow_far", tri(&shadow_ranges[0]) + geo_tri(1));
                p.count("ktri_shadow_near", tri(&shadow_ranges[1]) + geo_tri(2));
                p.count("ktri_shadow_wide", tri(&shadow_ranges[2]) + geo_tri(3));
                p.count("geo_draws_main", self.geo_draws[0].len() as f64);
                for i in 0..nm {
                    let t = (self.meshes[i].index_count / 3) as f64;
                    let n = |r: &[(u32, u32)]| (r[i].1 - r[i].0) as f64;
                    p.kind_tris(0, i, t * (n(&opaque_ranges) + n(&trans_ranges)));
                    for k in 0..3 {
                        p.kind_tris(k + 1, i, t * n(&shadow_ranges[k]));
                    }
                }
            }
            let frame_opt = if thumb.is_some() {
                None
            } else {
                match self.surface.get_current_texture() {
                    wgpu::CurrentSurfaceTexture::Success(f)
                    | wgpu::CurrentSurfaceTexture::Suboptimal(f) => Some(f),
                    wgpu::CurrentSurfaceTexture::Outdated => {
                        self.surface.configure(&self.device, &self.config);
                        return;
                    }
                    _ => return,
                }
            };
            let view = match &frame_opt {
                Some(f) => f.texture.create_view(&wgpu::TextureViewDescriptor::default()),
                None => self.thumbs.scratch.create_view(&wgpu::TextureViewDescriptor::default()),
            };
            prof_cpu!(self, "acquire");
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("frame_enc"),
                });

            // Pass 1: 2048x2048 Directional Sun Shadow Map
            {
                let slot = prof_slot!(self, "shadow_far");
                let mut spass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("shadow_pass"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.shadow_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: prof_writes!(self, slot),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                spass.set_pipeline(&self.shadow_pipeline);
                spass.set_bind_group(0, &self.shadow_bg, &[]);
                self.draw_shadow_casters(&mut spass, &shadow_ranges[0], 1);
            }

            // Pass 1b / 1c: near and wide sun-shadow cascades (same casters as the far pass)
            for (cascade, on, view, pipeline, label) in [
                (1, self.shadow_near_on, &self.shadow_near_view, &self.shadow_near_pipeline, "shadow_near_pass"),
                (2, self.shadow_wide_on, &self.shadow_wide_view, &self.shadow_wide_pipeline, "shadow_wide_pass"),
            ] {
                if !on {
                    continue;
                }
                let slot = prof_slot!(self, label);
                let mut spass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view,
                        depth_ops: Some(wgpu::Operations { load: wgpu::LoadOp::Clear(1.0), store: wgpu::StoreOp::Store }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: prof_writes!(self, slot),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                spass.set_pipeline(pipeline);
                spass.set_bind_group(0, &self.shadow_bg, &[]);
                self.draw_shadow_casters(&mut spass, &shadow_ranges[cascade], cascade + 1);
            }

            // Pass 2: Main Atmospheric Sky + Shadowed PBR World + Transparent Glass/Particles -> HDR Rgba16Float
            {
                let (color_view, resolve_target) = match self.post_targets.msaa_hdr_view {
                    Some(ref msaa) => (msaa, Some(&self.post_targets.hdr_view)),
                    None => (&self.post_targets.hdr_view, None),
                };
                let slot = prof_slot!(self, "main");
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("main_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: color_view,
                        resolve_target,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color {
                                r: 0.08,
                                g: 0.14,
                                b: 0.25,
                                a: 1.0,
                            }),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: prof_writes!(self, slot),
                    occlusion_query_set: None,
                    multiview_mask: None,
                });

                rpass.set_pipeline(&self.world_opaque_pipeline);
                rpass.set_bind_group(0, &self.uniform_bg, &[]);
                rpass.set_vertex_buffer(1, self.instance_buf.slice(..));
                for i in 0..self.meshes.len() {
                    let (s, e) = opaque_ranges[i];
                    if e > s {
                        rpass.set_vertex_buffer(0, self.meshes[i].vbuf.slice(..));
                        rpass.set_index_buffer(
                            self.meshes[i].ibuf.slice(..),
                            wgpu::IndexFormat::Uint16,
                        );
                        rpass.draw_indexed(0..self.meshes[i].index_count, 0, s..e);
                    }
                }

                if let Some(ib) = &self.geo_inst_buf {
                    let stride = std::mem::size_of::<InstanceRaw>() as u64;
                    let mut last = u32::MAX;
                    for &(gi, a, b) in &self.geo_draws[0] {
                        let g = &self.geo_gpu[gi as usize];
                        if gi != last {
                            last = gi;
                            rpass.set_vertex_buffer(0, g.vbuf.slice(..));
                            rpass.set_vertex_buffer(1, ib.slice(gi as u64 * stride..(gi as u64 + 1) * stride));
                            rpass.set_index_buffer(g.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        }
                        rpass.draw_indexed(a..b, 0, 0..1);
                    }
                }

                // Sky after the opaque world: it is drawn at depth 0 (the far plane in reversed Z) with no depth
                // write, so it only shades pixels nothing opaque covered and early depth testing skips its
                // ray-marched clouds behind the tower, terminals and terrain. Same picture as drawing it first.
                rpass.set_pipeline(&self.sky_pipeline);
                rpass.set_bind_group(0, &self.uniform_bg, &[]);
                rpass.draw(0..3, 0..1);

                rpass.set_pipeline(&self.world_trans_pipeline);
                rpass.set_bind_group(0, &self.uniform_bg, &[]);
                rpass.set_vertex_buffer(1, self.instance_buf.slice(..));
                for i in 0..self.meshes.len() {
                    let (s, e) = trans_ranges[i];
                    if e > s {
                        rpass.set_vertex_buffer(0, self.meshes[i].vbuf.slice(..));
                        rpass.set_index_buffer(
                            self.meshes[i].ibuf.slice(..),
                            wgpu::IndexFormat::Uint16,
                        );
                        rpass.draw_indexed(0..self.meshes[i].index_count, 0, s..e);
                    }
                }
            }

            // Post chain: linear depth -> exposure metering -> SSAO/GI -> multi-mip bloom -> composite (grade + tonemap)
            // -> final (CAS sharpen + grain) into the swapchain.
            let pt = &self.post_targets;
            let pipes = &self.post_pipes;
            #[cfg(not(target_arch = "wasm32"))]
            let prof = &mut self.prof;
            let mut run_post_pass = |label: &'static str,
                                     pipeline: &wgpu::RenderPipeline,
                                     pass: (&wgpu::BindGroup, &wgpu::TextureView),
                                     blend_const: Option<f64>| {
                #[cfg(not(target_arch = "wasm32"))]
                let slot = prof.as_mut().and_then(|p| p.pass(label));
                #[cfg(not(target_arch = "wasm32"))]
                let tw = prof.as_ref().and_then(|p| p.writes(slot));
                #[cfg(target_arch = "wasm32")]
                let tw = None;
                let mut ppass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: pass.1,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: if blend_const.is_some() {
                                wgpu::LoadOp::Load
                            } else {
                                wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                            },
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: tw,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                ppass.set_pipeline(pipeline);
                ppass.set_bind_group(0, pass.0, &[]);
                if let Some(w) = blend_const {
                    ppass.set_blend_constant(wgpu::Color { r: w, g: w, b: w, a: 1.0 });
                }
                ppass.draw(0..3, 0..1);
            };
            run_post_pass("depth_lin", &pipes.depth_lin, (&pt.dlin.bg, &pt.dlin.target), None);
            run_post_pass("lum0", &pipes.lum0, (&pt.lum0.bg, &pt.lum0.target), None);
            run_post_pass("lum1", &pipes.lum1, (&pt.lum1.bg, &pt.lum1.target), None);
            run_post_pass("adapt", &pipes.adapt, (&pt.adapt[exp_idx].bg, &pt.adapt[exp_idx].target), None);
            run_post_pass("ssao", &pipes.ssao, (&pt.ao.bg, &pt.ao.target), None);
            run_post_pass("ssao_blur", &pipes.ssao_blur, (&pt.ao_blur.bg, &pt.ao_blur.target), None);
            run_post_pass(
                "bloom_down0",
                &pipes.bloom_down0,
                (&pt.bloom_down0[exp_idx].bg, &pt.bloom_down0[exp_idx].target),
                None,
            );
            for p in &pt.bloom_down {
                run_post_pass("bloom_down", &pipes.bloom_down, (&p.bg, &p.target), None);
            }
            for p in &pt.bloom_up {
                run_post_pass("bloom_up", &pipes.bloom_up, (&p.bg, &p.target), Some(BLOOM_UP_WEIGHT));
            }
            run_post_pass(
                "composite",
                &pipes.composite,
                (&pt.composite[exp_idx].bg, &pt.composite[exp_idx].target),
                None,
            );
            run_post_pass("final", &pipes.final_pass, (&pt.final_bg, &view), None);

            #[cfg(not(target_arch = "wasm32"))]
            if std::env::var("DFL_CAPTURE").is_ok() && thumb.is_none() {
                let want: u32 = std::env::var("DFL_CAPTURE_FRAME").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
                if self.capture_frames + 1 == want {
                    let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                        label: Some("exp_debug"),
                        size: 256,
                        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                        mapped_at_creation: false,
                    });
                    encoder.copy_texture_to_buffer(
                        self.post_targets.exp_tex[exp_idx].as_image_copy(),
                        wgpu::TexelCopyBufferInfo {
                            buffer: &buf,
                            layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(256), rows_per_image: Some(1) },
                        },
                        wgpu::Extent3d { width: 1, height: 1, depth_or_array_layers: 1 },
                    );
                    self.exp_debug = Some(buf);
                }
            }

            if let Some(idx) = thumb {
                // box-filter the scratch render down into the camera's thumbnail texture
                let src = self.thumbs.scratch.create_view(&wgpu::TextureViewDescriptor::default());
                let bg = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("thumb_bg"),
                    layout: &self.thumbs.bgl,
                    entries: &[
                        wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&src) },
                        wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.thumbs.sampler) },
                    ],
                });
                {
                    let mut bp = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("thumb_blit"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &self.thumbs.views[idx],
                            resolve_target: None,
                            ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::BLACK), store: wgpu::StoreOp::Store },
                            depth_slice: None,
                        })],
                        depth_stencil_attachment: None,
                        timestamp_writes: None,
                        occlusion_query_set: None,
                        multiview_mask: None,
                    });
                    bp.set_pipeline(&self.thumbs.pipe);
                    bp.set_bind_group(0, &bg, &[]);
                    bp.draw(0..3, 0..1);
                }
                prof_cpu!(self, "encode_thumb");
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(p) = &self.prof {
                    p.resolve(&mut encoder);
                }
                self.queue.submit(Some(encoder.finish()));
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(p) = self.prof.as_mut() {
                    p.count("thumb_renders", 1.0);
                    p.end_frame(&self.device);
                }
                // the thumbnail frame must be invisible to the main view's temporal effects (motion blur, eye adaptation)
                self.prev_view_proj = saved_temporal.0;
                self.last_time_s = saved_temporal.1;
                self.exp_idx = saved_temporal.2;
                return;
            }

            prof_cpu!(self, "encode");
            overlay_fn(
                &self.device,
                &self.queue,
                &mut encoder,
                &view,
                self.config.format,
                self.config.width,
                self.config.height,
            );
            prof_cpu!(self, "ui_encode");

            if let Some(frame) = frame_opt {
                self.submit_and_present(encoder, frame);
            }
        }

        /// Shadow casters of one cascade: culled instances (`ranges` into `shadow_inst_buf`) and the visible tiles
        /// of shadow-casting world meshes (`geo_draws[geo_pass]`).
        fn draw_shadow_casters<'a>(&'a self, spass: &mut wgpu::RenderPass<'a>, ranges: &[(u32, u32)], geo_pass: usize) {
            spass.set_vertex_buffer(1, self.shadow_inst_buf.slice(..));
            for (i, m) in self.meshes.iter().enumerate().take(ranges.len()) {
                let (s, e) = ranges[i];
                if e > s {
                    spass.set_vertex_buffer(0, m.vbuf.slice(..));
                    spass.set_index_buffer(m.ibuf.slice(..), wgpu::IndexFormat::Uint16);
                    spass.draw_indexed(0..m.index_count, 0, s..e);
                }
            }
            if let Some(sb) = &self.geo_shadow_buf {
                let stride = std::mem::size_of::<ShadowInst>() as u64;
                let mut last = u32::MAX;
                for &(gi, a, b) in &self.geo_draws[geo_pass] {
                    let g = &self.geo_gpu[gi as usize];
                    if gi != last {
                        last = gi;
                        spass.set_vertex_buffer(0, g.vbuf.slice(..));
                        spass.set_vertex_buffer(1, sb.slice(gi as u64 * stride..(gi as u64 + 1) * stride));
                        spass.set_index_buffer(g.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                    }
                    spass.draw_indexed(a..b, 0, 0..1);
                }
            }
        }

        fn submit_and_present(&mut self, mut encoder: wgpu::CommandEncoder, frame: wgpu::SurfaceTexture) {
            #[cfg(not(target_arch = "wasm32"))]
            let capture_buf = if let Ok(_) = std::env::var("DFL_CAPTURE") {
                let w = self.config.width;
                let h = self.config.height;
                let bpr = (w * 4 + 255) / 256 * 256;
                let buf = self.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("capture"),
                    size: (bpr * h) as u64,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                encoder.copy_texture_to_buffer(
                    frame.texture.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &buf,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(bpr),
                            rows_per_image: Some(h),
                        },
                    },
                    wgpu::Extent3d { width: w, height: h, depth_or_array_layers: 1 },
                );
                Some((buf, bpr))
            } else {
                None
            };

            #[cfg(not(target_arch = "wasm32"))]
            if let Some(p) = &self.prof {
                p.resolve(&mut encoder);
            }
            self.queue.submit(Some(encoder.finish()));
            prof_cpu!(self, "submit");
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(p) = self.prof.as_mut() {
                p.end_frame(&self.device);
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(buf) = self.exp_debug.take() {
                let slice = buf.slice(..);
                slice.map_async(wgpu::MapMode::Read, |_| {});
                let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
                if let Ok(data) = slice.get_mapped_range() {
                    let h = |i: usize| f16_to_f32(u16::from_le_bytes([data[i * 2], data[i * 2 + 1]]));
                    eprintln!(
                        "[post] exposure={:.3} focus={:.1}m sun_vis={:.2} avg_lum={:.4}",
                        h(0),
                        h(1),
                        h(2),
                        h(3)
                    );
                }
            }
            #[cfg(not(target_arch = "wasm32"))]
            if let Some((buf, bpr)) = capture_buf {
                self.capture_frames += 1;
                let want: u32 = std::env::var("DFL_CAPTURE_FRAME").ok().and_then(|v| v.parse().ok()).unwrap_or(8);
                if self.capture_frames == want {
                    let slice = buf.slice(..);
                    slice.map_async(wgpu::MapMode::Read, |_| {});
                    let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
                    let data = slice.get_mapped_range().expect("map");
                    let (w, h) = (self.config.width as usize, self.config.height as usize);
                    let bgra = matches!(self.config.format, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb);
                    let mut out = format!("P6\n{} {}\n255\n", w, h).into_bytes();
                    for y in 0..h {
                        for x in 0..w {
                            let o = y * bpr as usize + x * 4;
                            if bgra { out.extend_from_slice(&[data[o + 2], data[o + 1], data[o]]); }
                            else { out.extend_from_slice(&[data[o], data[o + 1], data[o + 2]]); }
                        }
                    }
                    let path = std::env::var("DFL_CAPTURE").unwrap_or_default();
                    let _ = std::fs::write(path, out);
                }
            }
            self.queue.present(frame);
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(p) = self.prof.as_mut() {
                p.cpu("present");
            }
        }

        /// Full-screen interactive Earth (startup / airport picker). `overlay_fn` draws egui on top.
        pub fn render_globe<F>(&mut self, view: &crate::render::globe::GlobeView, pins: &[([f32; 3], bool)], time_s: f32, overlay_fn: F)
        where
            F: FnOnce(&wgpu::Device, &wgpu::Queue, &mut wgpu::CommandEncoder, &wgpu::TextureView, wgpu::TextureFormat, u32, u32),
        {
            if self.globe.is_none() && !self.globe_tried {
                self.globe_tried = true;
                self.globe = crate::render::globe::GlobeGpu::new(&self.device, &self.queue, self.config.format);
            }
            let frame = match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
                wgpu::CurrentSurfaceTexture::Outdated => {
                    self.surface.configure(&self.device, &self.config);
                    return;
                }
                _ => return,
            };
            let tview = frame.texture.create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("globe_enc") });
            if let Some(g) = &self.globe {
                g.draw(&self.queue, &mut encoder, &tview, view, time_s, self.config.width, self.config.height, pins);
            }
            overlay_fn(&self.device, &self.queue, &mut encoder, &tview, self.config.format, self.config.width, self.config.height);
            self.submit_and_present(encoder, frame);
        }
    }

    fn create_depth_view(
        device: &wgpu::Device,
        width: u32,
        height: u32,
        sample_count: u32,
    ) -> wgpu::TextureView {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth_tex"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: sample_count.max(1),
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        tex.create_view(&wgpu::TextureViewDescriptor::default())
    }

    #[allow(clippy::too_many_arguments)]
    fn create_post_targets(
        device: &wgpu::Device,
        post_bgl: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        params_buf: &wgpu::Buffer,
        width: u32,
        height: u32,
        sample_count: u32,
        depth_view: &wgpu::TextureView,
    ) -> PostTargets {
        let rt_usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        let make_tex = |label: &str, w: u32, h: u32, sc: u32, mips: u32, fmt: wgpu::TextureFormat, usage: wgpu::TextureUsages| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w.max(1),
                    height: h.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: mips,
                sample_count: sc.max(1),
                dimension: wgpu::TextureDimension::D2,
                format: fmt,
                usage,
                view_formats: &[],
            })
        };
        let full_view = |t: &wgpu::Texture| t.create_view(&wgpu::TextureViewDescriptor::default());
        let mip_view = |t: &wgpu::Texture, level: u32| {
            t.create_view(&wgpu::TextureViewDescriptor {
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            })
        };

        let hdr_tex = make_tex("hdr_scene_tex", width, height, 1, 1, HDR_FORMAT, rt_usage);
        let hdr_view = full_view(&hdr_tex);
        let msaa_hdr_view = if sample_count > 1 {
            Some(full_view(&make_tex(
                "msaa_hdr_scene_tex",
                width,
                height,
                sample_count,
                1,
                HDR_FORMAT,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            )))
        } else {
            None
        };
        let dummy_view = full_view(&make_tex("post_dummy", 1, 1, 1, 1, HDR_FORMAT, wgpu::TextureUsages::TEXTURE_BINDING));
        let dlin_view = full_view(&make_tex("dlin_tex", width, height, 1, 1, DLIN_FORMAT, rt_usage));
        let hw = (width / 2).max(1);
        let hh = (height / 2).max(1);
        let ao_a_view = full_view(&make_tex("ao_a_tex", hw, hh, 1, 1, HDR_FORMAT, rt_usage));
        let ao_b_view = full_view(&make_tex("ao_b_tex", hw, hh, 1, 1, HDR_FORMAT, rt_usage));
        let lum0_view = full_view(&make_tex("lum0_tex", 64, 64, 1, 1, HDR_FORMAT, rt_usage));
        let lum1_view = full_view(&make_tex("lum1_tex", 8, 8, 1, 1, HDR_FORMAT, rt_usage));
        let exp_tex = [
            make_tex("exposure_a", 1, 1, 1, 1, HDR_FORMAT, rt_usage | wgpu::TextureUsages::COPY_SRC),
            make_tex("exposure_b", 1, 1, 1, 1, HDR_FORMAT, rt_usage | wgpu::TextureUsages::COPY_SRC),
        ];
        let exp_view = [full_view(&exp_tex[0]), full_view(&exp_tex[1])];
        let ldr_view = full_view(&make_tex("ldr_tex", width, height, 1, 1, LDR_FORMAT, rt_usage));

        // bloom chain: half-res base, up to 6 mips
        let bw = (width / 2).max(1);
        let bh = (height / 2).max(1);
        let levels = ((bw.min(bh) as f32).log2().floor() as u32 + 1).clamp(1, 6);
        let bloom_tex = make_tex("bloom_chain", bw, bh, 1, levels, HDR_FORMAT, rt_usage);
        let bloom_views: Vec<wgpu::TextureView> = (0..levels).map(|l| mip_view(&bloom_tex, l)).collect();

        let bg = |label: &str,
                  t0: &wgpu::TextureView,
                  t1: &wgpu::TextureView,
                  dlin: &wgpu::TextureView,
                  t6: &wgpu::TextureView,
                  t7: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: post_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(t0) },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(t1) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(sampler) },
                    wgpu::BindGroupEntry { binding: 3, resource: params_buf.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(depth_view) },
                    wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(dlin) },
                    wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::TextureView(t6) },
                    wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::TextureView(t7) },
                ],
            })
        };
        let d = &dummy_view;

        let dlin = PostPass { bg: bg("dlin_bg", d, d, d, d, d), target: dlin_view.clone() };
        let ao = PostPass { bg: bg("ao_bg", &hdr_view, d, &dlin_view, d, d), target: ao_a_view.clone() };
        let ao_blur = PostPass { bg: bg("ao_blur_bg", &ao_a_view, d, &dlin_view, d, d), target: ao_b_view.clone() };
        let lum0 = PostPass { bg: bg("lum0_bg", &hdr_view, d, &dlin_view, d, d), target: lum0_view.clone() };
        let lum1 = PostPass { bg: bg("lum1_bg", &lum0_view, d, &dlin_view, d, d), target: lum1_view.clone() };
        let adapt = [0usize, 1].map(|i| PostPass {
            bg: bg("adapt_bg", &lum1_view, &exp_view[i ^ 1], &dlin_view, d, d),
            target: exp_view[i].clone(),
        });
        let bloom_down0 = [0usize, 1].map(|i| PostPass {
            bg: bg("bloom_down0_bg", &hdr_view, d, &dlin_view, d, &exp_view[i]),
            target: bloom_views[0].clone(),
        });
        let bloom_down: Vec<PostPass> = (1..levels as usize)
            .map(|l| PostPass {
                bg: bg("bloom_down_bg", &bloom_views[l - 1], d, &dlin_view, d, d),
                target: bloom_views[l].clone(),
            })
            .collect();
        // bloom_up[k] writes mip (levels-2-k) from mip (levels-1-k)
        let bloom_up: Vec<PostPass> = (0..levels.saturating_sub(1) as usize)
            .map(|k| {
                let dst = levels as usize - 2 - k;
                PostPass {
                    bg: bg("bloom_up_bg", &bloom_views[dst + 1], d, &dlin_view, d, d),
                    target: bloom_views[dst].clone(),
                }
            })
            .collect();
        let composite = [0usize, 1].map(|i| PostPass {
            bg: bg("composite_bg", &hdr_view, &bloom_views[0], &dlin_view, &ao_b_view, &exp_view[i]),
            target: ldr_view.clone(),
        });
        let final_bg = bg("final_bg", &ldr_view, d, &dlin_view, d, d);

        PostTargets {
            hdr_view,
            msaa_hdr_view,
            dlin,
            ao,
            ao_blur,
            lum0,
            lum1,
            adapt,
            exp_tex,
            bloom_down0,
            bloom_down,
            bloom_up,
            composite,
            final_bg,
        }
    }
}

pub use gpu::{QualityProfile, Renderer, THUMB_COUNT, THUMB_H, THUMB_W};
