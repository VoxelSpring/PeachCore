use crate::{Cuboid, Hud, Result};
use bytemuck::{Pod, Zeroable};
use peach_core::Camera;
use wgpu::{util::DeviceExt, *};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct InstanceData {
    pub center: [f32; 4],
    pub size: [f32; 4],
    pub color: [f32; 4],
}

pub(crate) fn linear(srgb: [u8; 3], alpha: f32) -> [f32; 4] {
    let [r, g, b] = srgb.map(|v| {
        let f = f32::from(v) / 255.;
        if f <= 0.04045 {
            f / 12.92
        } else {
            ((f + 0.055) / 1.055).powf(2.4)
        }
    });
    [r, g, b, alpha]
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct View {
    vp: [f32; 16],
    inverse_vp: [f32; 16],
    eye: [f32; 4],
    viewport: [f32; 4],
}

pub(crate) struct Gpu {
    pub device: Device,
    pub queue: Queue,
    pipeline: RenderPipeline,
    view: Buffer,
    bindings: BindGroup,
    scenery: Buffer,
    count: u32,
    overlay: Buffer,
    depth: TextureView,
    format: TextureFormat,
    size: Extent3d,
}

fn texture(
    device: &Device,
    size: Extent3d,
    format: TextureFormat,
    usage: TextureUsages,
) -> Texture {
    device.create_texture(&TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: TextureDimension::D2,
        format,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    })
}

pub(crate) fn adapter(instance: &Instance, surface: Option<&Surface<'_>>) -> Result<Adapter> {
    let adapter = pollster::block_on(instance.request_adapter(&RequestAdapterOptions {
        compatible_surface: surface,
        ..Default::default()
    }))?;
    eprintln!("PeachCore graphics: {:?}", adapter.get_info());
    Ok(adapter)
}

fn depth(device: &Device, size: Extent3d) -> TextureView {
    texture(
        device,
        size,
        TextureFormat::Depth24Plus,
        TextureUsages::RENDER_ATTACHMENT,
    )
    .create_view(&Default::default())
}

impl Gpu {
    pub fn new(
        adapter: &Adapter,
        format: TextureFormat,
        width: u32,
        height: u32,
        objects: &[Cuboid],
    ) -> Result<Self> {
        let (device, queue) =
            pollster::block_on(adapter.request_device(&DeviceDescriptor::default()))?;
        let shader = device.create_shader_module(include_wgsl!("scene.wgsl"));
        let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
            label: Some("PeachCore forward"),
            layout: None,
            vertex: VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(VertexBufferLayout {
                    array_stride: size_of::<InstanceData>() as u64,
                    step_mode: VertexStepMode::Instance,
                    attributes: &vertex_attr_array![0=>Float32x4,1=>Float32x4,2=>Float32x4],
                })],
            },
            primitive: Default::default(),
            depth_stencil: Some(DepthStencilState {
                format: TextureFormat::Depth24Plus,
                depth_write_enabled: Some(true),
                depth_compare: Some(CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
                compilation_options: Default::default(),
                targets: &[Some(ColorTargetState {
                    format,
                    blend: Some(BlendState::ALPHA_BLENDING),
                    write_mask: ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let view = device.create_buffer(&BufferDescriptor {
            label: Some("view"),
            size: size_of::<View>() as u64,
            usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bindings = device.create_bind_group(&BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[BindGroupEntry {
                binding: 0,
                resource: view.as_entire_binding(),
            }],
        });
        let mut data = Vec::with_capacity(objects.len() + 1);
        data.push(InstanceData {
            center: [0., 0., 0., 4.],
            ..InstanceData::zeroed()
        });
        data.extend(objects.iter().map(|o| InstanceData {
            center: o.center.extend(o.material as u8 as f32).to_array(),
            size: o.size.extend(0.).to_array(),
            color: linear(o.color, 1.),
        }));
        let scenery = device.create_buffer_init(&util::BufferInitDescriptor {
            label: Some("sky and scenery"),
            contents: bytemuck::cast_slice(&data),
            usage: BufferUsages::VERTEX,
        });
        let overlay = device.create_buffer(&BufferDescriptor {
            label: Some("HUD"),
            size: 2048 * size_of::<InstanceData>() as u64,
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let depth = depth(&device, size);
        Ok(Self {
            device,
            queue,
            pipeline,
            view,
            bindings,
            scenery,
            count: data.len() as u32,
            overlay,
            depth,
            format,
            size,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        self.size.width = width;
        self.size.height = height;
        self.depth = depth(&self.device, self.size);
    }

    pub fn draw(&self, target: &TextureView, camera: Camera, hud: &Hud) {
        let aspect = self.size.width as f32 / self.size.height as f32;
        let vp = camera.view_projection(aspect);
        let logical = Hud::extent(self.size.width, self.size.height);
        let view = View {
            vp: vp.to_cols_array(),
            inverse_vp: vp.inverse().to_cols_array(),
            eye: camera.eye.extend(1.).to_array(),
            viewport: [
                logical.x,
                logical.y,
                if self.format.has_srgb_suffix() {
                    0.
                } else {
                    1.
                },
                0.,
            ],
        };
        self.queue
            .write_buffer(&self.view, 0, bytemuck::bytes_of(&view));
        let ui = hud.instances(logical);
        self.queue
            .write_buffer(&self.overlay, 0, bytemuck::cast_slice(&ui));
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: Operations {
                        load: LoadOp::Clear(Color::BLACK),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: &self.depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.0),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bindings, &[]);
            pass.set_vertex_buffer(0, self.scenery.slice(..));
            pass.draw(0..6, 0..1);
            pass.draw(0..36, 1..self.count);
            pass.set_vertex_buffer(0, self.overlay.slice(..));
            pass.draw(0..6, 0..ui.len() as u32);
        }
        self.queue.submit([encoder.finish()]);
    }
}

/// Render the normal game pass to unpadded RGBA8 sRGB pixels without a window.
pub fn capture(
    scene: &[Cuboid],
    camera: Camera,
    hud: &Hud,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    if width == 0 || height == 0 || width > 4096 || height > 4096 {
        return Err("capture extent outside 1..=4096".into());
    }
    let adapter = adapter(&Instance::default(), None)?;
    let gpu = Gpu::new(
        &adapter,
        TextureFormat::Rgba8UnormSrgb,
        width,
        height,
        scene,
    )?;
    let output = texture(
        &gpu.device,
        gpu.size,
        gpu.format,
        TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
    );
    gpu.draw(&output.create_view(&Default::default()), camera, hud);
    let row = width * 4;
    let stride = row.next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
    let buffer = gpu.device.create_buffer(&BufferDescriptor {
        label: Some("readback"),
        size: u64::from(stride) * u64::from(height),
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = gpu.device.create_command_encoder(&Default::default());
    encoder.copy_texture_to_buffer(
        output.as_image_copy(),
        TexelCopyBufferInfo {
            buffer: &buffer,
            layout: TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(stride),
                rows_per_image: None,
            },
        },
        gpu.size,
    );
    gpu.queue.submit([encoder.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    buffer.slice(..).map_async(MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    gpu.device.poll(PollType::wait_indefinitely())?;
    rx.recv()??;
    let mapped = buffer.slice(..).get_mapped_range()?;
    let pixels = mapped
        .chunks_exact(stride as usize)
        .flat_map(|chunk| chunk[..row as usize].iter().copied())
        .collect();
    Ok(pixels)
}
