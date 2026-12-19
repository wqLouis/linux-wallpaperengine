//! Asset loading: parses the .pkg scene, uploads textures and geometry,
//! creates render pipelines, and builds the draw queue.

use std::{io::Cursor, path::Path};

use crate::scene::error::EngineError;
use crate::scene::{
    loader::{
        mip_loader::MipChainGenerator,
        object_loader::{AudioObject, ObjectMap, PlaybackMode, TextureObject},
        scene_loader::Scene,
    },
    renderer::{
        app::WgpuApp,
        draw::{DrawContext, DrawQueue},
        error_scope,
        post_process::PostProcess,
        post_processor::context::EffectContext,
        projection::Projection,
        vertex::{SkinnedVertex, Vertex},
    },
};

use wgpu::*;

use rodio::{OutputStream, Source};

impl WgpuApp {
    /// Loads the wallpaper of the source into the app.
    ///
    /// The files of the source are the input of the loader: an archive and
    /// a folder of wallpaper files are the same thing once they are read.
    /// Only the scene is replaced — the device, the surface and the audio
    /// stream stay, so switching to another wallpaper is cheap.
    ///
    /// A wallpaper that cannot be loaded is reported: the reason is logged
    /// (the application stays alive) and the error is returned, so the
    /// caller decides what to do — the command line interface dies with the
    /// trace of the error, the runtime tells the host.
    ///
    /// The files the loader could not use are kept in
    /// [`WgpuApp::problems`]: they are not swallowed, the host shows them.
    pub fn load(&mut self) -> Result<(), EngineError> {
        let files = self.source.read_files()?;

        let mut scene = match Scene::try_new_from_files(files, self.show_progress, self.no_mdl) {
            Ok(scene) => scene,
            Err(error) => {
                log::error!(
                    "failed to load the wallpaper '{}': {}",
                    self.source.path().display(),
                    error
                );
                return Err(EngineError::Scene(error));
            }
        };

        // The title of the wallpaper and the files that could not be used
        // are reported to the host.
        self.title = scene
            .project
            .as_ref()
            .map(|project| project.title.clone())
            .filter(|title| !title.is_empty());
        self.problems = std::mem::take(&mut scene.problems);
        // The failures of the post-processing belong to the wallpaper
        // that is loaded now: they are reported again if they happen.
        self.reported_passes.clear();

        // Enable lazy-loading fallback to Wallpaper Engine assets directory.
        if let Some(ref assets_path) = self.assets_path {
            log::info!("Using Wallpaper Engine assets path: {}", assets_path);
            scene.set_assets_path(std::path::PathBuf::from(assets_path));
        }

        // Pre-parse shader programs and headers now that the assets path is set.
        scene.prepare();

        let size = [
            scene.root.general.orthogonalprojection.width as u32,
            scene.root.general.orthogonalprojection.height as u32,
        ];

        let post_process =
            PostProcess::new(&self.device, &self.queue, size, self.has_clear_texture);

        self.clear_color = scene.root.general.clearcolor.parse().unwrap_or_default();

        let (pipeline, copy_pipeline) = match create_pipelines(self, &post_process.layout) {
            Some(pipelines) => pipelines,
            None => {
                // The built-in image pipeline is broken - there is nothing
                // to draw.  Keep the application alive (the render loop
                // simply has nothing to render) instead of aborting.
                log::error!(
                    "the built-in image pipeline could not be created - the wallpaper will not be rendered"
                );
                return Ok(());
            }
        };
        let objects = ObjectMap::with_clear_color(
            &scene.root.objects.clone(),
            &scene,
            self.clear_color,
            self.no_mdl,
        );

        // Pre-compute total geometry so we can allocate GPU buffers once.
        let (total_verts, total_indices) = count_geometry(&objects.texture);
        log::info!(
            "allocating GPU buffers: {} verts, {} indices ({} bytes)",
            total_verts,
            total_indices,
            total_verts as usize * std::mem::size_of::<Vertex>()
                + total_indices as usize * std::mem::size_of::<u32>()
        );
        // The buffers of the frame are built here and given to the app at
        // the end: the borrow of them does not fight with the borrow of
        // the app.
        let mut buffers = crate::scene::renderer::buffer::Buffers::new(
            &self.device,
            total_indices as u64,
            total_verts as u64,
        );

        let bone_bgl = create_bone_bindgroup_layout(&self.device);
        let skinned_pipeline = create_skinned_pipeline(self, &post_process.layout, &bone_bgl);

        let mipgen = MipChainGenerator::new(&self.device);
        let draw_ctx = DrawContext {
            effects: EffectContext {
                device: &self.device,
                queue: &self.queue,
                scene: &scene,
                post_process: &post_process,
                projection_bgl: &self.projection_bindgroup.projection_layout,
                has_immediates: self.has_immediates,
                has_subgroup: self.has_subgroup,
            },
            mipgen: &mipgen,
            no_effects: self.no_effects,
            target_fps: self.target_fps,
            bone_bgl: &bone_bgl,
        };

        let draw_queue = DrawQueue::new(
            &draw_ctx,
            &mut buffers,
            objects.texture,
            pipeline,
            copy_pipeline,
            skinned_pipeline,
        );

        load_audios(&self.audio_stream, objects.audio, &scene);

        self.draw_queue = Some(draw_queue);

        let camera_uniform = Projection::new(&scene.root).create_camera_uniform();
        self.projection_bindgroup.create_projection_bindgroup(
            &buffers,
            &self.device,
            &self.queue,
            &camera_uniform,
        );
        self.projection_matrix = camera_uniform.projection;

        self.resolution = Some(size);

        self.post_process = Some(post_process);

        self.buffers = Some(buffers);

        Ok(())
    }
}

fn load_audios(audio_stream: &OutputStream, audios: Vec<AudioObject>, scene: &Scene) {
    let audio_mixer = audio_stream.mixer();
    let audio_sink = rodio::Sink::connect_new(audio_mixer);

    for audio in audios {
        for sound in audio.sounds {
            let Some(raw) = scene.assets.take_sound(&sound) else {
                continue;
            };

            let cursor = Cursor::new(raw);
            let sound_pathbuf = Path::new(&sound).to_path_buf();
            let hint = sound_pathbuf.extension().and_then(|e| e.to_str());

            let mut builder = rodio::decoder::Decoder::builder().with_data(cursor);
            if let Some(ext) = hint {
                builder = builder.with_hint(ext);
            }
            // When no hint is provided, rodio auto-detects the format from
            // magic bytes — no need to hardcode a fallback.
            let Some(source) = builder.build().ok() else {
                println!("failed to build audio: {:?}", sound);
                continue;
            };

            match audio.playback_mode {
                PlaybackMode::Loop => {
                    audio_mixer.add(source.repeat_infinite());
                }
                PlaybackMode::Others => {}
            }
        }
    }

    std::thread::spawn(move || {
        audio_sink.play();
        audio_sink.set_volume(1.0);
        audio_sink.sleep_until_end();
    });
}

/// Count total vertices and indices needed for all texture objects.
fn count_geometry(objects: &[TextureObject]) -> (u32, u32) {
    let mut total_verts: u32 = 0;
    let mut total_indices: u32 = 0;
    for obj in objects {
        if let Some(ref mesh) = obj.mesh {
            total_verts += mesh.vertices.len() as u32;
            total_indices += mesh.indices.len() as u32;
        } else {
            total_verts += 4; // 4 corners
            total_indices += 6; // 2 triangles
        }
    }
    // Ensure at least a minimal capacity
    (total_verts.max(4), total_indices.max(6))
}

/// Create the image pipeline used for the final pass (straight alpha
/// blend) and a sibling `copy_pipeline` used only for the intermediate
/// source -> ping-pong copy in `intermediate_pass.rs`.
///
/// The copy must NOT use `src_alpha` blending over a cleared destination,
/// because that would convert the source's straight-alpha RGBA into
/// premultiplied alpha. A blur / glow effect that then samples it
/// computes darker edges (it averages the already-darkened premultiplied
/// colors) and the final pass straight-alpha-blends those on top of the
/// clear color — producing a soft gray/black "shade" around the object.
///
/// The copy pipeline uses additive (`One / One`) blending instead, so
/// over a `(0,0,0,0)`-cleared destination `src + 0 == src` and the
/// source's straight-alpha RGBA is preserved end-to-end.
fn create_pipelines(
    app: &WgpuApp,
    bindgroup_layout: &BindGroupLayout,
) -> Option<(RenderPipeline, RenderPipeline)> {
    let image = create_pipeline_with_blend(
        app,
        bindgroup_layout,
        BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::SrcAlpha,
                dst_factor: BlendFactor::OneMinusSrcAlpha,
                operation: BlendOperation::Add,
            },
            alpha: BlendComponent::OVER,
        },
    )?;
    let copy = create_pipeline_with_blend(
        app,
        bindgroup_layout,
        BlendState {
            color: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Add,
            },
            alpha: BlendComponent {
                src_factor: BlendFactor::One,
                dst_factor: BlendFactor::One,
                operation: BlendOperation::Add,
            },
        },
    )?;
    Some((image, copy))
}

fn create_bone_bindgroup_layout(device: &Device) -> BindGroupLayout {
    device.create_bind_group_layout(&BindGroupLayoutDescriptor {
        label: Some("bone.bgl"),
        entries: &[BindGroupLayoutEntry {
            binding: 0,
            visibility: ShaderStages::VERTEX,
            ty: BindingType::Buffer {
                ty: BufferBindingType::Storage { read_only: true },
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        }],
    })
}

fn create_skinned_pipeline(
    app: &WgpuApp,
    bindgroup_layout: &BindGroupLayout,
    bone_bgl: &BindGroupLayout,
) -> Option<RenderPipeline> {
    let blend = BlendState {
        color: BlendComponent {
            src_factor: BlendFactor::SrcAlpha,
            dst_factor: BlendFactor::OneMinusSrcAlpha,
            operation: BlendOperation::Add,
        },
        alpha: BlendComponent::OVER,
    };

    let built = error_scope::validation_scope(&app.device, || {
        let shader = app.device.create_shader_module(ShaderModuleDescriptor {
            label: Some("skinned_image.shader"),
            source: ShaderSource::Wgsl(include_str!("./shader/skinned_image.wgsl").into()),
        });

        let pipeline_layout = app
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: Some("skinned_image.layout"),
                bind_group_layouts: &[
                    Some(bindgroup_layout),
                    Some(&app.projection_bindgroup.projection_layout),
                    Some(bone_bgl),
                ],
                immediate_size: 0,
            });

        app.device
            .create_render_pipeline(&RenderPipelineDescriptor {
                label: Some("skinned_image.pipeline"),
                layout: Some(&pipeline_layout),
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[SkinnedVertex::create_buffer_layout()],
                },
                primitive: PrimitiveState {
                    topology: PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: None,
                multisample: MultisampleState {
                    count: 1,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState {
                        format: app.surface.config.format,
                        blend: Some(blend),
                        write_mask: ColorWrites::all(),
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
    });

    match built {
        Ok(pipeline) => Some(pipeline),
        Err(err) => {
            log::error!("the built-in skinned image shader could not be compiled: {err}");
            None
        }
    }
}

/// Build the built-in image pipeline.
///
/// The shader is part of the application itself, so a failure here means a
/// broken build - but it must not take the whole process down.  The
/// validation error is captured, logged and `None` is returned so the
/// caller can skip the wallpaper instead of aborting.
fn create_pipeline_with_blend(
    app: &WgpuApp,
    bindgroup_layout: &BindGroupLayout,
    blend: BlendState,
) -> Option<RenderPipeline> {
    let built = error_scope::validation_scope(&app.device, || {
        let shader = app.device.create_shader_module(ShaderModuleDescriptor {
            label: Some("image.shader"),
            source: ShaderSource::Wgsl(include_str!("./shader/image.wgsl").into()),
        });

        let pipeline_layout = app
            .device
            .create_pipeline_layout(&PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &[
                    Some(bindgroup_layout),
                    Some(&app.projection_bindgroup.projection_layout),
                ],
                immediate_size: 0,
            });

        app.device
            .create_render_pipeline(&RenderPipelineDescriptor {
                label: None,
                layout: Some(&pipeline_layout),
                vertex: VertexState {
                    module: &shader,
                    entry_point: Some("vs_main"),
                    compilation_options: Default::default(),
                    buffers: &[Vertex::create_buffer_layout()],
                },
                primitive: PrimitiveState {
                    topology: PrimitiveTopology::TriangleList,
                    strip_index_format: None,
                    front_face: FrontFace::Ccw,
                    cull_mode: None,
                    unclipped_depth: false,
                    polygon_mode: PolygonMode::Fill,
                    conservative: false,
                },
                depth_stencil: None,
                multisample: MultisampleState {
                    count: 1,
                    mask: !0,
                    alpha_to_coverage_enabled: false,
                },
                fragment: Some(FragmentState {
                    module: &shader,
                    entry_point: Some("fs_main"),
                    compilation_options: Default::default(),
                    targets: &[Some(ColorTargetState {
                        format: app.surface.config.format,
                        blend: Some(blend),
                        write_mask: ColorWrites::all(),
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
    });

    match built {
        Ok(pipeline) => Some(pipeline),
        Err(err) => {
            log::error!("the built-in image shader could not be compiled: {err}");
            None
        }
    }
}
