use super::{Geometry, View, texture};
use crate::hud::font::ATLAS_SIZE;
use glam::{Mat4, Vec3, Vec4};
use wgpu::*;

pub(super) const SHADOW_RESOLUTION: u32 = 1024;
pub(super) const DEPTH: TextureFormat = TextureFormat::Depth32Float;
pub(super) const SUN: Vec3 = Vec3::new(-0.39, 0.38, -1.0);

/// Directional lights have no perspective. Align both axes to full shadow
/// texels so subpixel camera motion does not make still railings shimmer.
pub(super) fn light_matrix(eye: Vec3, span: f32) -> [f32; 16] {
    let sun = SUN.normalize();
    let x = Vec3::Y.cross(sun).normalize();
    let y = sun.cross(x);
    let row = |axis: Vec3| {
        let resolution = SHADOW_RESOLUTION as f32;
        let center = (eye.dot(axis) * resolution / span).round() * 2. / resolution;
        (axis * (2. / span)).extend(-center)
    };
    Mat4::from_rows(row(x), row(y), (-sun / 256.).extend(0.5), Vec4::W).to_cols_array()
}

pub(super) fn uniform<T>(device: &Device, label: &str) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some(label),
        size: size_of::<T>() as u64,
        usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

pub(super) fn pipeline(
    device: &Device,
    shader: &ShaderModule,
    color: Option<TextureFormat>,
) -> RenderPipeline {
    let colors = [color.map(|format| ColorTargetState {
        format,
        blend: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        write_mask: ColorWrites::ALL,
    })];
    let (label, vertex) = if color.is_some() {
        ("PeachCore forward", "vertex")
    } else {
        ("PeachCore opaque depth", "depth_vertex")
    };
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(label),
        layout: None,
        vertex: VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers: &super::geometry::layouts(),
        },
        primitive: Default::default(),
        depth_stencil: Some(DepthStencilState {
            format: DEPTH,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::LessEqual),
            stencil: Default::default(),
            bias: Default::default(),
        }),
        multisample: Default::default(),
        fragment: color.map(|_| FragmentState {
            module: shader,
            entry_point: Some("fragment"),
            compilation_options: Default::default(),
            targets: &colors,
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn depth_attachment(
    view: &TextureView,
    store: StoreOp,
) -> RenderPassDepthStencilAttachment<'_> {
    RenderPassDepthStencilAttachment {
        view,
        depth_ops: Some(Operations {
            load: LoadOp::Clear(1.),
            store,
        }),
        stencil_ops: None,
    }
}

pub(super) fn color_attachment(view: &TextureView) -> RenderPassColorAttachment<'_> {
    RenderPassColorAttachment {
        view,
        depth_slice: None,
        resolve_target: None,
        ops: Operations {
            load: LoadOp::Clear(Color::BLACK),
            store: StoreOp::Store,
        },
    }
}

pub(super) struct DepthPass {
    pub target: Texture,
    view: TextureView,
    matrix: Buffer,
    bindings: BindGroup,
    pub last: Option<[f32; 16]>,
}

impl DepthPass {
    pub fn new(device: &Device, pipeline: &RenderPipeline, size: Extent3d) -> Self {
        let target = texture(
            device,
            size,
            DEPTH,
            TextureUsages::RENDER_ATTACHMENT
                | TextureUsages::TEXTURE_BINDING
                | TextureUsages::COPY_SRC,
        );
        let view = target.create_view(&Default::default());
        let matrix = uniform::<[f32; 16]>(device, "depth transform");
        let bindings = device.create_bind_group(&BindGroupDescriptor {
            label: Some("depth transform"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 5,
                resource: matrix.as_entire_binding(),
            }],
        });
        Self {
            target,
            view,
            matrix,
            bindings,
            last: None,
        }
    }

    pub fn render(
        &mut self,
        encoder: &mut CommandEncoder,
        queue: &Queue,
        pipeline: &RenderPipeline,
        geometry: &Geometry,
        matrix: [f32; 16],
        timestamp_writes: Option<RenderPassTimestampWrites<'_>>,
    ) -> super::parts::DrawStats {
        self.last = Some(matrix);
        queue.write_buffer(&self.matrix, 0, bytemuck::bytes_of(&matrix));
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("opaque depth"),
            depth_stencil_attachment: Some(depth_attachment(&self.view, StoreOp::Store)),
            timestamp_writes,
            ..Default::default()
        });
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        geometry.draw(&mut pass, false, matrix)
    }
}

/// Viewport-sized targets. The forward pass samples the finished opaque
/// prepass for contacts and water. It writes to a separate depth attachment.
pub(super) struct Targets {
    pub opaque: DepthPass,
    pub depth: TextureView,
    pub bindings: BindGroup,
    pub output: Option<Output>,
}

impl Targets {
    pub fn new(device: &Device, size: Extent3d, format: TextureFormat, passes: &Passes) -> Self {
        let opaque = DepthPass::new(device, &passes.depth, size);
        let depth = texture(device, size, DEPTH, TextureUsages::RENDER_ATTACHMENT)
            .create_view(&Default::default());
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("shadow comparison"),
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            compare: Some(CompareFunction::LessEqual),
            ..Default::default()
        });
        let bindings = device.create_bind_group(&BindGroupDescriptor {
            label: Some("lighting and contacts"),
            layout: &passes.color.get_bind_group_layout(0),
            entries: &[
                BindGroupEntry {
                    binding: 0,
                    resource: passes.view.as_entire_binding(),
                },
                BindGroupEntry {
                    binding: 1,
                    resource: BindingResource::TextureView(&passes.shadows[0].view),
                },
                BindGroupEntry {
                    binding: 2,
                    resource: BindingResource::TextureView(&passes.shadows[1].view),
                },
                BindGroupEntry {
                    binding: 3,
                    resource: BindingResource::Sampler(&sampler),
                },
                BindGroupEntry {
                    binding: 4,
                    resource: BindingResource::TextureView(&opaque.view),
                },
                BindGroupEntry {
                    binding: 6,
                    resource: BindingResource::TextureView(
                        &passes.glyphs.create_view(&Default::default()),
                    ),
                },
            ],
        });
        let output = (!format.has_srgb_suffix()).then(|| Output::new(device, size, format));
        Self {
            opaque,
            depth,
            bindings,
            output,
        }
    }
}

pub(super) struct Passes {
    pub glyphs: Texture,
    pub color: RenderPipeline,
    pub depth: RenderPipeline,
    pub view: Buffer,
    pub shadows: [DepthPass; 2],
}

impl Passes {
    pub fn new(device: &Device, format: TextureFormat) -> Self {
        let shader = device.create_shader_module(include_wgsl!("../scene.wgsl"));
        let color_format = if format.has_srgb_suffix() {
            format
        } else {
            TextureFormat::Rgba8UnormSrgb
        };
        let color = pipeline(device, &shader, Some(color_format));
        let depth = pipeline(device, &shader, None);
        let view = uniform::<View>(device, "camera and lighting");
        let size = Extent3d {
            width: SHADOW_RESOLUTION,
            height: SHADOW_RESOLUTION,
            depth_or_array_layers: 1,
        };
        let shadows = std::array::from_fn(|_| DepthPass::new(device, &depth, size));
        let glyphs = texture(
            device,
            Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            TextureFormat::R8Unorm,
            TextureUsages::TEXTURE_BINDING | TextureUsages::COPY_DST,
        );
        Self {
            glyphs,
            color,
            depth,
            view,
            shadows,
        }
    }
}

/// On surfaces lacking an sRGB view, first composite world and premultiplied
/// UI using an sRGB attachment. Encode only once at the final copy boundary.
pub(super) struct Output {
    pub intermediate: TextureView,
    pipeline: RenderPipeline,
    bindings: BindGroup,
}

impl Output {
    fn new(device: &Device, size: Extent3d, format: TextureFormat) -> Self {
        let intermediate = texture(
            device,
            size,
            TextureFormat::Rgba8UnormSrgb,
            TextureUsages::TEXTURE_BINDING | TextureUsages::RENDER_ATTACHMENT,
        )
        .create_view(&Default::default());
        let shader = device.create_shader_module(include_wgsl!("../output.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("SDR output"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("fullscreen"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("encode"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            multiview_mask: None,
            cache: None,
        });
        let bindings = device.create_bind_group(&BindGroupDescriptor {
            label: Some("SDR input"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: BindingResource::TextureView(&intermediate),
            }],
        });
        Self {
            intermediate,
            pipeline,
            bindings,
        }
    }

    pub fn render(&self, encoder: &mut CommandEncoder, target: &TextureView) {
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("SDR encode"),
            color_attachments: &[Some(color_attachment(target))],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.bindings, &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_faces_the_same_sun_at_both_scales_and_snaps_to_texels() {
        for span in [16., 64.] {
            let m = light_matrix(Vec3::ZERO, span);
            assert_eq!(m, light_matrix(Vec3::splat(0.001), span));
            let projected = Mat4::from_cols_array(&m) * SUN.extend(1.);
            assert!(projected.x.abs() < 1e-5 && projected.y.abs() < 1e-5);
            assert!(projected.z < 0.5);
        }
    }
}
