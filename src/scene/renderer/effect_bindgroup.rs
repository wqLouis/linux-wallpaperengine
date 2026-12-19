
use std::cell::Cell;

use serde_json::Value;
use wgpu::*;

use crate::collections::Map;
use crate::scene::renderer::{
    post_process::PostProcess,
    post_processor::{context::EffectTextures, effect_param, pipeline_handler::EffectPipelineData},
};

pub struct EffectBindGroup {
    pub uniform_buffer: Option<Buffer>,
    pub uniform_layout: effect_param::UniformLayout,
    /// Pre-baked uniform block containing all static constants, texture
    /// resolutions, and identity matrices. Only dynamic offsets are patched
    /// per frame.
    pub baked_uniforms: Vec<u8>,
    pub time_offset: Option<usize>,
    pub screen_offset: Option<usize>,
    pub parallax_offset: Option<usize>,
    /// Tracks whether a static-only uniform buffer has already been uploaded.
    pub uploaded_static: Cell<bool>,
    pub blank_view: TextureView,
    pub mask_view: Option<TextureView>,
    pub noise_view: Option<TextureView>,
    pub _mask_tex: Option<Texture>,
    pub _noise_tex: Option<Texture>,
}

impl EffectBindGroup {
    pub fn has_dynamic_uniforms(&self) -> bool {
        self.time_offset.is_some()
            || self.screen_offset.is_some()
            || self.parallax_offset.is_some()
    }

    pub fn new(
        device: &Device,
        post_process: &PostProcess,
        pipedata: &EffectPipelineData,
        textures: EffectTextures,
        material_keys: Map<String, String>,
        constants: Map<String, Value>,
        tex_resolutions: Map<String, [f32; 4]>,
    ) -> Option<Self> {
        let EffectTextures {
            source_view: _,
            mask_view,
            noise_view,
            mask_tex,
            noise_tex,
        } = textures;
        let blank_view = post_process.blank_texture.create_view(&Default::default());

        // When using immediates, no uniform buffer is needed — data is pushed per draw.
        let use_immediates = pipedata.layout.use_immediates;
        let uniform_buffer = if !pipedata.layout.uniform_decls.is_empty() && !use_immediates {
            Some(device.create_buffer(&BufferDescriptor {
                label: None,
                size: pipedata.uniform_layout.total_size(),
                usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }))
        } else {
            None
        };

        let uniform_layout = pipedata.uniform_layout.clone();
        let mut baked_uniforms = vec![0u8; uniform_layout.total_size() as usize];
        uniform_layout.populate_static_params(
            &mut baked_uniforms,
            &constants,
            &material_keys,
            &tex_resolutions,
        );

        let time_offset = uniform_layout.offset_of("g_Time", 4);
        let screen_offset = uniform_layout.offset_of("g_Screen", 12);
        let parallax_offset = uniform_layout.offset_of("g_ParallaxPosition", 8);

        Some(Self {
            uniform_buffer,
            uniform_layout,
            baked_uniforms,
            time_offset,
            screen_offset,
            parallax_offset,
            uploaded_static: Cell::new(false),
            blank_view,
            mask_view: mask_view.cloned(),
            noise_view: noise_view.cloned(),
            _mask_tex: mask_tex,
            _noise_tex: noise_tex,
        })
    }
}
