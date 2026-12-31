use super::{RenderStats, texture};
use crate::{
    MaterialPack,
    material_pack::{LAYERS, TILE_SIZE},
};
use wgpu::*;

pub(super) struct MaterialTiles {
    texture: Texture,
    pub bindings: BindGroup,
    last: Option<u64>,
}

impl MaterialTiles {
    pub fn new(device: &Device, pipeline: &RenderPipeline) -> Self {
        let texture = texture(
            device,
            Extent3d {
                width: TILE_SIZE,
                height: TILE_SIZE,
                depth_or_array_layers: LAYERS,
            },
            TextureFormat::Rgba8UnormSrgb,
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        );
        let view = texture.create_view(&TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..Default::default()
        });
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("pixel surface tiles"),
            address_mode_u: AddressMode::Repeat,
            address_mode_v: AddressMode::Repeat,
            mag_filter: FilterMode::Nearest,
            min_filter: FilterMode::Nearest,
            ..Default::default()
        });
        let bindings = device.create_bind_group(&BindGroupDescriptor {
            label: Some("material pack"),
            layout: &pipeline.get_bind_group_layout(1),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: BindingResource::TextureView(&view),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::Sampler(&sampler),
                },
            ],
        });
        Self {
            texture,
            bindings,
            last: None,
        }
    }

    pub fn update(
        &mut self,
        queue: &Queue,
        pack: Option<&MaterialPack>,
        stats: &mut RenderStats,
    ) -> u32 {
        let fingerprint = pack.map(MaterialPack::fingerprint);
        if fingerprint != self.last {
            if let Some(pack) = pack {
                queue.write_texture(
                    self.texture.as_image_copy(),
                    pack.pixels(),
                    TexelCopyBufferLayout {
                        bytes_per_row: Some(TILE_SIZE * 4),
                        rows_per_image: Some(TILE_SIZE),
                        offset: 0,
                    },
                    Extent3d {
                        width: TILE_SIZE,
                        height: TILE_SIZE,
                        depth_or_array_layers: LAYERS,
                    },
                );
                stats.material_uploads += 1;
                stats.material_bytes += pack.pixels().len() as u64;
            }
            self.last = fingerprint;
        }
        pack.map_or(0, MaterialPack::mask)
    }
}
