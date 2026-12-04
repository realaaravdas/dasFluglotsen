pub mod mesh;
pub mod scene;

#[cfg(target_arch = "wasm32")]
mod gpu {
    use crate::render::mesh::{
        build_cone, build_cylinder, build_dome, build_fuselage, build_swept_wing, build_tailfin,
        build_unit_box, InstanceRaw, MeshData, Vertex,
    };
    use crate::render::scene::{build_scene, SceneBatches};
    use crate::sim::Simulation;
    use crate::state::story::WeatherType;
    use crate::state::GameMode;
    use bytemuck::{Pod, Zeroable};
    use glam::{Mat4, Vec3};
    use wgpu::util::DeviceExt;

    #[repr(C)]
    #[derive(Copy, Clone, Debug, Pod, Zeroable)]
    struct Uniforms {
        view_proj: [[f32; 4]; 4],
        inv_view_proj: [[f32; 4]; 4],
        cam_pos: [f32; 4],
        sun_dir: [f32; 4],
        sun_color: [f32; 4],
        ambient_color: [f32; 4],
        fog_color_density: [f32; 4],
        env_params: [f32; 4],
    }

    struct GpuMesh {
        vbuf: wgpu::Buffer,
        ibuf: wgpu::Buffer,
        index_count: u32,
    }

    const MAX_INSTANCES: usize = 4096;

    pub struct Renderer {
        pub backend_name: String,
        surface: wgpu::Surface<'static>,
        device: wgpu::Device,
        queue: wgpu::Queue,
        config: wgpu::SurfaceConfiguration,
        depth_view: wgpu::TextureView,

        uniform_buf: wgpu::Buffer,
        uniform_bg: wgpu::BindGroup,

        sky_pipeline: wgpu::RenderPipeline,
        world_opaque_pipeline: wgpu::RenderPipeline,
        world_trans_pipeline: wgpu::RenderPipeline,

        meshes: [GpuMesh; 7],
        instance_buf: wgpu::Buffer,
        batches: SceneBatches,
        staged_instances: Vec<InstanceRaw>,
    }

    impl Renderer {
        pub async fn new(canvas: web_sys::HtmlCanvasElement) -> Result<Self, String> {
            let width = canvas.width().max(1);
            let height = canvas.height().max(1);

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
                        if let Ok((device, queue)) = adapter
                            .request_device(&wgpu::DeviceDescriptor {
                                label: Some("dasFluglotsen_device"),
                                required_features: wgpu::Features::empty(),
                                required_limits: wgpu::Limits::downlevel_webgl2_defaults()
                                    .using_resolution(adapter.limits()),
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

            let caps = surface.get_capabilities(&adapter);
            let format = caps
                .formats
                .iter()
                .copied()
                .find(|f| !f.is_srgb())
                .or_else(|| caps.formats.first().copied())
                .unwrap_or(wgpu::TextureFormat::Bgra8Unorm);

            let mut config = surface
                .get_default_config(&adapter, width, height)
                .ok_or_else(|| "Surface has no compatible configuration".to_string())?;
            config.format = format;
            config.present_mode = wgpu::PresentMode::AutoVsync;
            surface.configure(&device, &config);

            let depth_view = create_depth_view(&device, width, height);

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

            let bg_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("uniform_bgl"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                }],
            });

            let uniform_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("uniform_bg"),
                layout: &bg_layout,
                entries: &[wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buf.as_entire_binding(),
                }],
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
                        format,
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
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });

            let vertex_layout = wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<Vertex>() as u64,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3],
            };
            let instance_layout = wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<InstanceRaw>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    2 => Float32x4,
                    3 => Float32x4,
                    4 => Float32x4,
                    5 => Float32x4,
                    6 => Float32x4,
                    7 => Float32x4,
                    8 => Float32x4,
                ],
            };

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
                            format,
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
                    multisample: Default::default(),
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

            let meshes = [
                upload_mesh(build_unit_box(), "box"),
                upload_mesh(build_cylinder(14), "cyl"),
                upload_mesh(build_cone(14), "cone"),
                upload_mesh(build_fuselage(), "fuselage"),
                upload_mesh(build_swept_wing(), "wing"),
                upload_mesh(build_tailfin(), "tail"),
                upload_mesh(build_dome(), "dome"),
            ];

            let instance_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("instances"),
                size: (MAX_INSTANCES * std::mem::size_of::<InstanceRaw>()) as u64,
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });

            Ok(Self {
                backend_name,
                surface,
                device,
                queue,
                config,
                depth_view,
                uniform_buf,
                uniform_bg,
                sky_pipeline,
                world_opaque_pipeline,
                world_trans_pipeline,
                meshes,
                instance_buf,
                batches: SceneBatches::new(),
                staged_instances: Vec::with_capacity(MAX_INSTANCES),
            })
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
            self.depth_view = create_depth_view(&self.device, w, h);
        }

        pub fn render(&mut self, sim: &Simulation, time_s: f32) {
            let ap = sim.current_airport();
            let (cam_pos, look_at, fov_deg) = if sim.state.mode == GameMode::Landing {
                let ang = time_s * 0.14;
                let r = 560.0;
                ([ang.cos() * r, 175.0, ang.sin() * r], [0.0, 12.0, 0.0], 54.0)
            } else {
                sim.tower.camera_world_pose(ap, sim.state.current_tower_idx)
            };

            let aspect = (self.config.width as f32 / self.config.height.max(1) as f32).max(0.1);
            let proj = Mat4::perspective_rh(fov_deg.to_radians(), aspect, 0.25, 18000.0);
            let view = Mat4::look_at_rh(Vec3::from(cam_pos), Vec3::from(look_at), Vec3::Y);
            let view_proj = proj * view;
            let inv_view_proj = view_proj.inverse();

            let (fog_rgb, fog_density, wet) = match sim.state.weather {
                WeatherType::Clear => ([0.62, 0.76, 0.90], 0.00014, 0.0),
                WeatherType::Cloudy => ([0.58, 0.66, 0.75], 0.00024, 0.1),
                WeatherType::Rain => ([0.36, 0.44, 0.54], 0.00048, 1.0),
                WeatherType::Fog => ([0.72, 0.77, 0.82], 0.00145, 0.35),
                WeatherType::Snow => ([0.78, 0.83, 0.90], 0.00072, 0.2),
                WeatherType::Thunderstorm => ([0.24, 0.28, 0.36], 0.00068, 1.0),
                WeatherType::WindShear => ([0.45, 0.50, 0.58], 0.00042, 0.6),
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
                cam_pos: [cam_pos[0], cam_pos[1], cam_pos[2], 1.0],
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
            };
            self.queue
                .write_buffer(&self.uniform_buf, 0, bytemuck::bytes_of(&uniforms));

            build_scene(sim, &mut self.batches, time_s);

            self.staged_instances.clear();
            let mut opaque_ranges = [(0u32, 0u32); 7];
            let mut trans_ranges = [(0u32, 0u32); 7];
            for i in 0..7 {
                let start = self.staged_instances.len() as u32;
                let avail = MAX_INSTANCES.saturating_sub(self.staged_instances.len());
                let take = self.batches.opaque[i].len().min(avail);
                self.staged_instances
                    .extend_from_slice(&self.batches.opaque[i][..take]);
                opaque_ranges[i] = (start, start + take as u32);
            }
            for i in 0..7 {
                let start = self.staged_instances.len() as u32;
                let avail = MAX_INSTANCES.saturating_sub(self.staged_instances.len());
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

            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("main_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &view,
                        resolve_target: None,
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
                for i in 0..7 {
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

                rpass.set_pipeline(&self.world_trans_pipeline);
                rpass.set_bind_group(0, &self.uniform_bg, &[]);
                rpass.set_vertex_buffer(1, self.instance_buf.slice(..));
                for i in 0..7 {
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

            self.queue.submit(Some(encoder.finish()));
            self.queue.present(frame);
        }
    }

    fn create_depth_view(device: &wgpu::Device, width: u32, height: u32) -> wgpu::TextureView {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth_tex"),
            size: wgpu::Extent3d {
                width: width.max(1),
                height: height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        tex.create_view(&wgpu::TextureViewDescriptor::default())
    }
}

#[cfg(target_arch = "wasm32")]
pub use gpu::Renderer;
