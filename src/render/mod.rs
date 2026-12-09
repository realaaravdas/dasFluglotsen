pub mod crew;
pub mod geomesh;
#[cfg(not(target_arch = "wasm32"))]
pub mod globe;
pub mod iconic;
pub mod landmarks;
pub mod mesh;
pub mod models;
pub mod scene;
pub mod textures;

mod gpu {
    use crate::render::mesh::{build_all_meshes, InstanceRaw, MeshData, Vertex, MESH_COUNT};
    use crate::render::scene::{build_scene, SceneBatches};
    use crate::render::textures::{generate_pbr_texture_arrays, TEX_LAYERS};
    use crate::sim::Simulation;
    use crate::state::story::WeatherType;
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
    }

    impl QualityProfile {
        pub fn web_demo() -> Self {
            Self {
                shadow_res: 2048,
                max_instances: 24576,
                msaa_samples: 1,
                anisotropy: 1,
                downlevel_limits: true,
            }
        }

        pub fn desktop_ultra() -> Self {
            Self {
                shadow_res: 4096,
                max_instances: 65536,
                msaa_samples: 4,
                anisotropy: 16,
                downlevel_limits: false,
            }
        }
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
        geo_params: [f32; 4],    // x = land-cover half extent (0 = none), y = sea level y, z = real-world airport flag
    }

    struct GpuGeo {
        vbuf: wgpu::Buffer,
        ibuf: wgpu::Buffer,
        index_count: u32,
        cast_shadow: bool,
    }

    struct GpuMesh {
        vbuf: wgpu::Buffer,
        ibuf: wgpu::Buffer,
        index_count: u32,
    }

    const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

    struct PostTargets {
        hdr_view: wgpu::TextureView,
        msaa_hdr_view: Option<wgpu::TextureView>,
        bloom_a_view: wgpu::TextureView,
        bloom_b_view: wgpu::TextureView,
        extract_bg: wgpu::BindGroup,
        blur_h_bg: wgpu::BindGroup,
        blur_v_bg: wgpu::BindGroup,
        composite_bg: wgpu::BindGroup,
    }

    pub struct Renderer {
        pub backend_name: String,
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
        bloom_extract_pipeline: wgpu::RenderPipeline,
        bloom_blur_h_pipeline: wgpu::RenderPipeline,
        bloom_blur_v_pipeline: wgpu::RenderPipeline,
        composite_pipeline: wgpu::RenderPipeline,

        shadow_view: wgpu::TextureView,
        shadow_bg: wgpu::BindGroup,
        shadow_pipeline: wgpu::RenderPipeline,

        uniform_buf: wgpu::Buffer,
        uniform_bg: wgpu::BindGroup,
        bg_layout: wgpu::BindGroupLayout,
        albedo_view: wgpu::TextureView,
        pbr_view: wgpu::TextureView,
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
        capture_frames: u32,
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

            let adapter = instance
                .request_adapter(&wgpu::RequestAdapterOptions {
                    power_preference: wgpu::PowerPreference::HighPerformance,
                    compatible_surface: Some(&surface),
                    force_fallback_adapter: false,
                    apply_limit_buckets: false,
                })
                .await
                .map_err(|e| format!("No compatible native GPU adapter found: {e}"))?;

            let adapter_info = adapter.get_info();
            let limits = if quality.downlevel_limits {
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
            } else {
                adapter.limits()
            };

            let (device, queue) = adapter
                .request_device(&wgpu::DeviceDescriptor {
                    label: Some("dasFluglotsen_native_device"),
                    required_features: wgpu::Features::empty(),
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

            let post_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("post_bgl"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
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
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Uniform,
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    },
                ],
            });
            let post_params_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("post_params"),
                size: 64,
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
            );
            let post_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("post_shader"),
                source: wgpu::ShaderSource::Wgsl(include_str!("post.wgsl").into()),
            });
            let post_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("post_pl"),
                bind_group_layouts: &[Some(&post_bgl)],
                immediate_size: 0,
            });
            let make_post_pipeline = |label: &str, fs_entry: &str, target_fmt: wgpu::TextureFormat| {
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
                            blend: None,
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
            let bloom_extract_pipeline = make_post_pipeline("bloom_extract", "fs_bloom_extract", HDR_FORMAT);
            let bloom_blur_h_pipeline = make_post_pipeline("bloom_blur_h", "fs_bloom_blur_h", HDR_FORMAT);
            let bloom_blur_v_pipeline = make_post_pipeline("bloom_blur_v", "fs_bloom_blur_v", HDR_FORMAT);
            let composite_pipeline = make_post_pipeline("hdr_composite", "fs_composite", format);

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
                tex.create_view(&wgpu::TextureViewDescriptor {
                    dimension: Some(wgpu::TextureViewDimension::D2Array),
                    ..Default::default()
                })
            };
            let albedo_view = create_tex_array("pbr_albedo_array", &albedo_bytes);
            let pbr_view = create_tex_array("pbr_normal_rough_ao_array", &pbr_bytes);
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
                source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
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

            let shadow_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("shadow_pipeline"),
                layout: Some(&shadow_pl),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs_shadow"),
                    buffers: &[Some(vertex_layout.clone()), Some(instance_layout.clone())],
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
                    depth_compare: Some(wgpu::CompareFunction::LessEqual),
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
                        depth_compare: Some(wgpu::CompareFunction::LessEqual),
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
            };

            let mut meshes: Vec<GpuMesh> = build_all_meshes().into_iter().map(|data| upload_mesh(data, "mesh")).collect();
            {
                // authored model parts, in global part order (kind = MESH_COUNT + n)
                let mut parts: Vec<(usize, &crate::render::models::Part)> = crate::render::models::lib()
                    .models
                    .values()
                    .flat_map(|m| m.parts.iter().map(|p| (p.kind, p)))
                    .collect();
                parts.sort_by_key(|(k, _)| *k);
                for (_, p) in parts {
                    meshes.push(upload_mesh(MeshData { vertices: p.mesh.vertices.clone(), indices: p.mesh.indices.clone() }, "model-part"));
                }
            }

            let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instances"),
                size: (quality.max_instances * std::mem::size_of::<InstanceRaw>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            let staged_cap = quality.max_instances;
            Ok(Self {
                backend_name,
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
                bloom_extract_pipeline,
                bloom_blur_h_pipeline,
                bloom_blur_v_pipeline,
                composite_pipeline,
                shadow_view,
                shadow_bg,
                shadow_pipeline,
                uniform_buf,
                uniform_bg,
                bg_layout,
                albedo_view,
                pbr_view,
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
                capture_frames: 0,
            })
        }

        /// (Re)load baked real-world geometry/terrain/land-cover when the active airport changes.
        fn ensure_geo(&mut self, icao: &str, elev_ft: i32) {
            if self.geo_icao == icao {
                return;
            }
            self.geo_icao = icao.to_string();
            self.geo_gpu.clear();
            self.geo_inst_buf = None;
            self.geo_insts.clear();
            self.geo_params = [0.0; 4];
            let mut lc_size = 1u32;
            let mut lc_bytes: Vec<u8> = vec![0, 0, 0, 0];
            if let Some(world) = crate::render::geomesh::build_world(icao, elev_ft) {
                let mut insts: Vec<InstanceRaw> = Vec::new();
                for b in world.batches {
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
                    self.geo_gpu.push(GpuGeo { vbuf, ibuf, index_count: b.idx.len() as u32, cast_shadow: b.cast_shadow });
                    insts.push(b.mat);
                }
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

        pub fn resize(&mut self, width: u32, height: u32) {
            let w = width.max(1);
            let h = height.max(1);
            if self.config.width == w && self.config.height == h {
                return;
            }
            self.config.width = w;
            self.config.height = h;
            self.surface.configure(&self.device, &self.config);
            self.depth_view = create_depth_view(&self.device, w, h, self.quality.msaa_samples);
            self.post_targets = create_post_targets(
                &self.device,
                &self.post_bgl,
                &self.post_sampler,
                &self.post_params_buf,
                w,
                h,
                self.quality.msaa_samples,
            );
        }

        pub fn render(&mut self, sim: &Simulation, time_s: f32) {
            self.render_with_overlay(sim, time_s, |_, _, _, _, _, _, _| {});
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
            let ap = sim.current_airport();
            self.ensure_geo(ap.icao, ap.elevation_ft);
            let (cam_pos, look_at, fov_deg, roll_deg) = if sim.state.mode == GameMode::Landing {
                let ang = time_s * 0.14;
                let r = 560.0;
                ([ang.cos() * r, 175.0, ang.sin() * r], [0.0, 12.0, 0.0], 54.0, 0.0)
            } else {
                sim.tower.camera_world_pose(ap, sim.state.current_tower_idx)
            };

            let (cam_pos, look_at) = match std::env::var("DFL_CAM").ok().map(|v| v.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).collect::<Vec<_>>()) {
                Some(v) if v.len() >= 6 => ([v[0], v[1], v[2]], [v[3], v[4], v[5]]),
                _ => (cam_pos, look_at),
            };
            let aspect = (self.config.width as f32 / self.config.height.max(1) as f32).max(0.1);
            let proj = Mat4::perspective_rh(fov_deg.to_radians(), aspect, 0.25, 18000.0);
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

            // Directional Sun Light View-Proj tightly centered around the active tower/terminals/runways
            let active_tw = &ap.towers[sim.state.current_tower_idx % ap.towers.len()];
            let tw_center = Vec3::new(active_tw.pos[0], 0.0, active_tw.pos[2]);
            let sun_dir = Vec3::from(sim.env.sun_dir).normalize_or_zero();
            let light_dir = if sun_dir.y > 0.08 { sun_dir } else { Vec3::new(0.45, 0.55, 0.45).normalize() };
            let light_pos = tw_center + light_dir * 1650.0;
            let light_view = Mat4::look_at_rh(light_pos, tw_center, Vec3::Y);
            let light_proj = Mat4::orthographic_rh(-780.0, 780.0, -780.0, 780.0, 50.0, 3800.0);
            let light_view_proj = light_proj * light_view;

            let (fog_rgb, fog_density, wet) = match sim.state.weather {
                WeatherType::Clear => ([0.66, 0.80, 0.94], 0.000018, 0.0),
                WeatherType::Cloudy => ([0.58, 0.67, 0.77], 0.00014, 0.1),
                WeatherType::Rain => ([0.36, 0.45, 0.56], 0.00038, 1.0),
                WeatherType::Fog => ([0.74, 0.79, 0.84], 0.00125, 0.35),
                WeatherType::Snow => ([0.80, 0.85, 0.92], 0.00052, 0.2),
                WeatherType::Thunderstorm => ([0.24, 0.28, 0.36], 0.00058, 1.0),
                WeatherType::WindShear => ([0.46, 0.52, 0.60], 0.00032, 0.6),
            };
            let night = sim.env.night_factor;
            let fog_col = [
                fog_rgb[0] * (1.0 - night * 0.78),
                fog_rgb[1] * (1.0 - night * 0.76),
                fog_rgb[2] * (1.0 - night * 0.68),
            ];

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
            };
            self.queue
                .write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

            {
                // Post-process parameters: sun screen position (god rays / glare), exposure, grain clock
                let sun_world = Vec3::from(cam_pos) + sun_dir * 2000.0;
                let clip = view_proj * sun_world.extend(1.0);
                let (su, sv, in_front) = if clip.w > 0.01 {
                    (clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5, 1.0f32)
                } else {
                    (0.5, 0.5, 0.0)
                };
                let overcast = match sim.state.weather {
                    WeatherType::Clear => 0.0f32,
                    WeatherType::Cloudy => 0.55,
                    WeatherType::WindShear => 0.6,
                    _ => 1.0,
                };
                let sun_vis = in_front
                    * ((sun_dir.y + 0.02) / 0.10).clamp(0.0, 1.0)
                    * (1.0 - overcast * 0.9)
                    * (1.0 - night);
                // Eye adaptation curve: brighter exposure at night, slightly lower under high sun
                let exposure = 1.18 + night * 0.85 - (sun_dir.y.clamp(0.0, 1.0) * 0.12) * (1.0 - night);
                let post_params: [f32; 8] = [su, sv, sun_vis, aspect, time_s, night, exposure, overcast];
                self.queue
                    .write_buffer(&self.post_params_buf, 0, bytemuck::cast_slice(&post_params));
            }

            build_scene(sim, &mut self.batches, time_s);

            self.staged_instances.clear();
            let max_inst = self.quality.max_instances;
            let n_kinds = self.batches.opaque.len();
            let mut opaque_ranges = vec![(0u32, 0u32); n_kinds];
            let mut trans_ranges = vec![(0u32, 0u32); n_kinds];
            for i in 0..self.meshes.len() {
                let start = self.staged_instances.len() as u32;
                let avail = max_inst.saturating_sub(self.staged_instances.len());
                let take = self.batches.opaque[i].len().min(avail);
                self.staged_instances
                    .extend_from_slice(&self.batches.opaque[i][..take]);
                opaque_ranges[i] = (start, start + take as u32);
            }
            for i in 0..self.meshes.len() {
                let start = self.staged_instances.len() as u32;
                let avail = max_inst.saturating_sub(self.staged_instances.len());
                let take = self.batches.transparent[i].len().min(avail);
                self.staged_instances
                    .extend_from_slice(&self.batches.transparent[i][..take]);
                trans_ranges[i] = (start, start + take as u32);
            }

            if !self.staged_instances.is_empty() {
                self.queue.write_buffer(
                    &self.instance_buf,
                    0,
                    bytemuck::cast_slice(&self.staged_instances),
                );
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
            let frame = match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(f)
                | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
                wgpu::CurrentSurfaceTexture::Outdated => {
                    self.surface.configure(&self.device, &self.config);
                    return;
                }
                _ => return,
            };
            let view = frame
                .texture
                .create_view(&wgpu::TextureViewDescriptor::default());
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("frame_enc"),
                });

            // Pass 1: 2048x2048 Directional Sun Shadow Map
            {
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
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                spass.set_pipeline(&self.shadow_pipeline);
                spass.set_bind_group(0, &self.shadow_bg, &[]);
                spass.set_vertex_buffer(1, self.instance_buf.slice(..));
                for i in 0..self.meshes.len() {
                    let (s, e) = opaque_ranges[i];
                    if e > s {
                        spass.set_vertex_buffer(0, self.meshes[i].vbuf.slice(..));
                        spass.set_index_buffer(
                            self.meshes[i].ibuf.slice(..),
                            wgpu::IndexFormat::Uint16,
                        );
                        spass.draw_indexed(0..self.meshes[i].index_count, 0, s..e);
                    }
                }
                if let Some(ib) = &self.geo_inst_buf {
                    let stride = std::mem::size_of::<InstanceRaw>() as u64;
                    for (gi, g) in self.geo_gpu.iter().enumerate() {
                        if !g.cast_shadow {
                            continue;
                        }
                        spass.set_vertex_buffer(0, g.vbuf.slice(..));
                        spass.set_vertex_buffer(1, ib.slice(gi as u64 * stride..(gi as u64 + 1) * stride));
                        spass.set_index_buffer(g.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        spass.draw_indexed(0..g.index_count, 0, 0..1);
                    }
                }
            }

            // Pass 2: Main Atmospheric Sky + Shadowed PBR World + Transparent Glass/Particles -> HDR Rgba16Float
            {
                let (color_view, resolve_target) = match self.post_targets.msaa_hdr_view {
                    Some(ref msaa) => (msaa, Some(&self.post_targets.hdr_view)),
                    None => (&self.post_targets.hdr_view, None),
                };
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
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Store,
                        }),
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });

                rpass.set_pipeline(&self.sky_pipeline);
                rpass.set_bind_group(0, &self.uniform_bg, &[]);
                rpass.draw(0..3, 0..1);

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
                    for (gi, g) in self.geo_gpu.iter().enumerate() {
                        rpass.set_vertex_buffer(0, g.vbuf.slice(..));
                        rpass.set_vertex_buffer(1, ib.slice(gi as u64 * stride..(gi as u64 + 1) * stride));
                        rpass.set_index_buffer(g.ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(0..g.index_count, 0, 0..1);
                    }
                }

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

            // Passes 3-6: HDR Bloom Extract -> Separable Blur H/V -> ACES Filmic Composite to swapchain
            let mut run_post_pass = |label: &str,
                                     pipeline: &wgpu::RenderPipeline,
                                     bg: &wgpu::BindGroup,
                                     target: &wgpu::TextureView| {
                let mut ppass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some(label),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                ppass.set_pipeline(pipeline);
                ppass.set_bind_group(0, bg, &[]);
                ppass.draw(0..3, 0..1);
            };
            run_post_pass(
                "bloom_extract",
                &self.bloom_extract_pipeline,
                &self.post_targets.extract_bg,
                &self.post_targets.bloom_a_view,
            );
            run_post_pass(
                "bloom_blur_h",
                &self.bloom_blur_h_pipeline,
                &self.post_targets.blur_h_bg,
                &self.post_targets.bloom_b_view,
            );
            run_post_pass(
                "bloom_blur_v",
                &self.bloom_blur_v_pipeline,
                &self.post_targets.blur_v_bg,
                &self.post_targets.bloom_a_view,
            );
            run_post_pass(
                "hdr_composite",
                &self.composite_pipeline,
                &self.post_targets.composite_bg,
                &view,
            );

            overlay_fn(
                &self.device,
                &self.queue,
                &mut encoder,
                &view,
                self.config.format,
                self.config.width,
                self.config.height,
            );

            self.submit_and_present(encoder, frame);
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

            self.queue.submit(Some(encoder.finish()));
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
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        tex.create_view(&wgpu::TextureViewDescriptor::default())
    }

    fn create_post_targets(
        device: &wgpu::Device,
        post_bgl: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        params_buf: &wgpu::Buffer,
        width: u32,
        height: u32,
        sample_count: u32,
    ) -> PostTargets {
        let make_rt = |label: &str, w: u32, h: u32, sc: u32, usage: wgpu::TextureUsages| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: w.max(1),
                    height: h.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: sc.max(1),
                dimension: wgpu::TextureDimension::D2,
                format: HDR_FORMAT,
                usage,
                view_formats: &[],
            });
            tex.create_view(&wgpu::TextureViewDescriptor::default())
        };
        let hdr_view = make_rt(
            "hdr_scene_tex",
            width,
            height,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let msaa_hdr_view = if sample_count > 1 {
            Some(make_rt(
                "msaa_hdr_scene_tex",
                width,
                height,
                sample_count,
                wgpu::TextureUsages::RENDER_ATTACHMENT,
            ))
        } else {
            None
        };
        let bw = (width / 2).max(1);
        let bh = (height / 2).max(1);
        let bloom_a_view = make_rt(
            "bloom_a_tex",
            bw,
            bh,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let bloom_b_view = make_rt(
            "bloom_b_tex",
            bw,
            bh,
            1,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );

        let make_bg = |label: &str, a: &wgpu::TextureView, b: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: post_bgl,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(a),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(b),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 3,
                        resource: params_buf.as_entire_binding(),
                    },
                ],
            })
        };

        let extract_bg = make_bg("extract_bg", &hdr_view, &hdr_view);
        let blur_h_bg = make_bg("blur_h_bg", &bloom_a_view, &bloom_a_view);
        let blur_v_bg = make_bg("blur_v_bg", &bloom_b_view, &bloom_b_view);
        let composite_bg = make_bg("composite_bg", &hdr_view, &bloom_a_view);

        PostTargets {
            hdr_view,
            msaa_hdr_view,
            bloom_a_view,
            bloom_b_view,
            extract_bg,
            blur_h_bg,
            blur_v_bg,
            composite_bg,
        }
    }
}

pub use gpu::{QualityProfile, Renderer};
