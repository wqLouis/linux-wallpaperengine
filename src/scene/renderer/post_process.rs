use wgpu::*;

use super::vertex::{NDC_VERTICES, Vertex};

pub struct PostProcess {
    pub sampler: Sampler,
    pub layout: BindGroupLayout,
    pub blank_texture: Texture,
    /// Shared full-screen NDC quad buffers used by all intermediate passes.
    pub ndc_vbuf: Buffer,
    pub ndc_ibuf: Buffer,
    /// Whether CLEAR_TEXTURE feature is available (GPU-side texture clear).
    pub has_clear_texture: bool,
}

impl PostProcess {
    pub fn new(
        device: &Device,
        queue: &Queue,
        res: [u32; 2],
        has_clear_texture: bool,
    ) -> Self {
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: None,
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            address_mode_w: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            mipmap_filter: MipmapFilterMode::Linear,
            ..Default::default()
        });

        let layout = device.create_bind_group_layout(&BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                BindGroupLayoutEntry {
                    binding: 0,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Texture {
                        sample_type: TextureSampleType::Float { filterable: true },
                        view_dimension: TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                BindGroupLayoutEntry {
                    binding: 1,
                    visibility: ShaderStages::FRAGMENT,
                    ty: BindingType::Sampler(SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let blank_texture = device.create_texture(&TextureDescriptor {
            label: None,
            size: Extent3d {
                width: res[0],
                height: res[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: TextureDimension::D2,
            format: TextureFormat::Rgba8UnormSrgb,
            usage: TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_DST,
            view_formats: &[],
        });

        // Initialize blank texture to white (mask=1.0 when no mask texture is bound)
        let blank_data = vec![255u8; (res[0] * res[1] * 4) as usize];
        queue.write_texture(
            TexelCopyTextureInfo {
                texture: &blank_texture,
                mip_level: 0,
                origin: Origin3d::ZERO,
                aspect: TextureAspect::All,
            },
            &blank_data,
            TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(res[0] * 4),
                rows_per_image: None,
            },
            Extent3d {
                width: res[0],
                height: res[1],
                depth_or_array_layers: 1,
            },
        );

        let ndc_vbuf = device.create_buffer(&BufferDescriptor {
            label: None,
            size: std::mem::size_of::<Vertex>() as u64 * 4,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&ndc_vbuf, 0, bytemuck::bytes_of(&NDC_VERTICES));

        let ndc_ibuf = device.create_buffer(&BufferDescriptor {
            label: None,
            size: std::mem::size_of::<u32>() as u64 * 6,
            usage: BufferUsages::INDEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&ndc_ibuf, 0, bytemuck::bytes_of(&[0u32, 2, 1, 0, 3, 2]));

        Self {
            sampler,
            layout,
            blank_texture,
            ndc_vbuf,
            ndc_ibuf,
            has_clear_texture,
        }
    }
}
