//! Final rendering pass and effect uniform writing.
//!
//! This module handles the final render pass that draws objects to the
//! swapchain surface, and writes per-frame uniforms (time, cursor, etc.)
//! into effect bind group buffers using a reusable staging buffer.

use glam::Vec3;
use log;
use wgpu::*;

use super::{
    app::UserParams,
    buffer::Buffers,
    draw::{DrawObject, DrawQueue},
    projection::ProjectionBindGroups,
    surface::{AppSurface, SurfaceTarget},
};

/// The result of the final render pass.
pub enum FinalFrame {
    /// A swapchain frame that has to be presented after the encoder is
    /// submitted.
    Present(SurfaceTexture),
    /// The scene was rendered into the off-screen texture; the caller can
    /// copy it back to the CPU.
    Offscreen,
}

/// Render all draw objects to the render target using the provided encoder.
///
/// Each object is drawn with either its direct bind group (no post-processing)
/// or the intermediate ping-pong texture (after applying effects).
///
/// Returns the rendered frame: a swapchain texture the caller must present
/// after submitting the encoder, or [FinalFrame::Offscreen] when the scene
/// was rendered into an off-screen texture.  Returns `None` on surface error.
pub fn render_final_pass<'a>(
    encoder: &'a mut CommandEncoder,
    device: &Device,
    surface: &'a AppSurface,
    buffers: &'a Buffers,
    projection_bindgroup: &'a ProjectionBindGroups,
    draw_queue: &'a DrawQueue,
    clear_color: Vec3,
) -> Option<FinalFrame> {
    // Acquire the next swapchain frame (or the off-screen view).
    let (view, frame) = match &surface.target {
        SurfaceTarget::Swapchain(swapchain) => {
            let output = match swapchain.get_current_texture() {
                CurrentSurfaceTexture::Success(frame) => {
                    log::trace!("acquired swapchain texture");
                    frame
                }
                CurrentSurfaceTexture::Suboptimal(frame) => {
                    log::trace!("acquired suboptimal swapchain texture");
                    frame
                }
                CurrentSurfaceTexture::Lost | CurrentSurfaceTexture::Outdated => {
                    log::warn!("surface lost/outdated, reconfiguring...");
                    swapchain.configure(device, &surface.config);
                    return None;
                }
                CurrentSurfaceTexture::Timeout => {
                    log::warn!("surface timeout, reconfiguring...");
                    swapchain.configure(device, &surface.config);
                    return None;
                }
                CurrentSurfaceTexture::Occluded => {
                    log::trace!("surface occluded, skipping frame");
                    return None;
                }
                CurrentSurfaceTexture::Validation => {
                    log::error!("surface validation error");
                    return None;
                }
            };

            let view = output
                .texture
                .create_view(&TextureViewDescriptor::default());
            (view, Some(FinalFrame::Present(output)))
        }
        SurfaceTarget::Offscreen(offscreen) => {
            log::trace!("rendering into offscreen target");
            (offscreen.view.clone(), Some(FinalFrame::Offscreen))
        }
    };

    log::trace!("drawing {} objects...", draw_queue.queue.len());
    {
        let mut render_pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(RenderPassColorAttachment {
                view: &view,
                depth_slice: None,
                resolve_target: None,
                ops: Operations {
                    load: LoadOp::Clear(Color {
                        r: (clear_color.x / 255.0) as f64,
                        g: (clear_color.y / 255.0) as f64,
                        b: (clear_color.z / 255.0) as f64,
                        a: 1.0,
                    }),
                    store: StoreOp::Store,
                },
            })],
            ..Default::default()
        });

        render_pass.set_vertex_buffer(0, buffers.vertex.slice(..));
        render_pass.set_index_buffer(buffers.index.slice(..), IndexFormat::Uint32);
        render_pass.set_bind_group(1, projection_bindgroup.projection.as_ref(), &[]);
        render_pass.set_pipeline(&draw_queue.image_pipeline);
        let mut using_skinned = false;

        for draw_object in draw_queue.queue.iter() {
            // Use the intermediate result (post-effects) if available,
            // otherwise use the original texture bind group.
            let bg = if let Some(ref pp) = draw_object.intermediates {
                let cached = if pp.final_is_a.get() {
                    pp.cached_final_bg_a.as_ref()
                } else {
                    pp.cached_final_bg_b.as_ref()
                };
                cached.unwrap_or(&draw_object.bindgroup)
            } else {
                &draw_object.bindgroup
            };

            if let (Some(skin), Some(skinned_pipeline)) =
                (&draw_object.skinning, &draw_queue.skinned_pipeline)
            {
                if !using_skinned {
                    render_pass.set_pipeline(skinned_pipeline);
                    using_skinned = true;
                }
                render_pass.set_vertex_buffer(0, skin.vertex_buffer.slice(..));
                render_pass.set_index_buffer(skin.index_buffer.slice(..), IndexFormat::Uint32);
                render_pass.set_bind_group(0, bg, &[]);
                render_pass.set_bind_group(2, &skin.bone_bindgroup, &[]);
                render_pass.draw_indexed(0..skin.index_count, 0, 0..1);
            } else {
                if using_skinned {
                    render_pass.set_pipeline(&draw_queue.image_pipeline);
                    render_pass.set_vertex_buffer(0, buffers.vertex.slice(..));
                    render_pass.set_index_buffer(buffers.index.slice(..), IndexFormat::Uint32);
                    using_skinned = false;
                }
                render_pass.set_bind_group(0, bg, &[]);
                render_pass.draw_indexed(
                    draw_object.index_range[0]..draw_object.index_range[1],
                    0,
                    0..1,
                );
            }
        }
    }

    frame
}

fn patch_dynamic_uniforms(
    buf: &mut [u8],
    bg: &crate::scene::renderer::effect_bindgroup::EffectBindGroup,
    elapsed: f32,
    screen_res: [u32; 2],
    cursor_position: [f32; 2],
) {
    if let Some(off) = bg.time_offset {
        buf[off..off + 4].copy_from_slice(&elapsed.to_le_bytes());
    }
    if let Some(off) = bg.screen_offset {
        let w = screen_res[0] as f32;
        let h = screen_res[1] as f32;
        let screen = [w, h, w / h];
        buf[off..off + 12].copy_from_slice(bytemuck::bytes_of(&screen));
    }
    if let Some(off) = bg.parallax_offset {
        buf[off..off + 8].copy_from_slice(bytemuck::bytes_of(&cursor_position));
    }
}

/// Write per-frame uniform data into effect bind group buffers.
///
/// Copies the pre-baked static uniform bytes into the caller's reusable
/// staging buffer and patches only the dynamic fields (`g_Time`, `g_Screen`,
/// `g_ParallaxPosition`). Static-only uniform buffers are uploaded once.
///
/// Steps that use immediates (push constants) are skipped here — their
/// data is written directly via `set_immediates()` in the render pass.
pub fn write_effect_uniforms(
    queue: &Queue,
    staging: &mut Vec<u8>,
    objects: &[DrawObject],
    elapsed: f32,
    screen_res: [u32; 2],
    user_params: &UserParams,
) {
    for draw_object in objects {
        for step in &draw_object.effect_steps {
            // Skip steps that use immediates — data is pushed per render pass.
            if step.pipedata.layout.use_immediates {
                continue;
            }
            let bg = &step.bindgroup;
            let Some(ref buf) = bg.uniform_buffer else {
                continue;
            };
            if !bg.has_dynamic_uniforms() && bg.uploaded_static.get() {
                continue;
            }

            let baked = &bg.baked_uniforms;
            let buf_size = baked.len();
            if staging.len() < buf_size {
                staging.resize(buf_size, 0);
            }
            staging[..buf_size].copy_from_slice(baked);
            patch_dynamic_uniforms(
                &mut staging[..buf_size],
                bg,
                elapsed,
                screen_res,
                user_params.cursor_position,
            );
            queue.write_buffer(buf, 0, &staging[..buf_size]);
            bg.uploaded_static.set(true);
        }
    }
}

/// Build immediates (push constant) data for a single effect step.
/// Returns the byte slice ready to pass to `RenderPass::set_immediates()`.
pub fn build_immediates_data<'a>(
    staging: &'a mut Vec<u8>,
    step: &crate::scene::renderer::post_processor::effect_step::EffectStep,
    elapsed: f32,
    screen_res: [u32; 2],
    user_params: &UserParams,
) -> &'a [u8] {
    let bg = &step.bindgroup;
    let baked = &bg.baked_uniforms;
    let buf_size = baked.len();
    if staging.len() < buf_size {
        staging.resize(buf_size, 0);
    }
    staging[..buf_size].copy_from_slice(baked);
    patch_dynamic_uniforms(
        &mut staging[..buf_size],
        bg,
        elapsed,
        screen_res,
        user_params.cursor_position,
    );

    &staging[..buf_size]
}
