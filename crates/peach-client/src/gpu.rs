//! Shared rendering path for windows and headless regression captures.
mod culling;
mod geometry;
mod materials;
mod parts;
mod passes;
mod readback;

use crate::hud::font::GlyphAtlas;
use crate::{Game, Hud, Result};
use bytemuck::{Pod, Zeroable};
use geometry::Geometry;
use passes::{Passes, SUN, Targets, color_attachment, depth_attachment, light_matrix};
use peach_core::Camera;
use readback::Timer;
pub use readback::{Offscreen, capture};
use std::time::Instant;
use wgpu::*;

/// Counts are cumulative for one graphics device. The initial upload of the
/// vertex, index and static box buffers counts as one complete scene upload.
/// Dynamic uploads count changed instance slots and deformed vertex streams,
/// excluding uniforms and UI.
#[derive(Default, Debug, Clone, Copy)]
pub struct RenderStats {
    pub part_uploads: u64,
    pub part_bytes: u64,
    pub part_count: u64,
    /// Cumulative vertex, index and transform buffer allocations for mesh parts.
    pub part_buffer_allocations: u64,
    /// Cumulative vertex/index rewrites that fit in an existing buffer.
    pub part_buffer_reuses: u64,
    /// Last frame's mesh-part draws: opaque, near shadow, far shadow, color.
    /// Cached or skipped shadow passes report zero. Hidden parts are excluded.
    pub part_draws: [u64; 4],
    /// Last frame's rejected bounds, with the same pass order as part_draws.
    pub part_culled: [u64; 4],
    pub static_uploads: u64,
    pub static_bytes: u64,
    pub dynamic_uploads: u64,
    pub dynamic_bytes: u64,
    /// New R8 coverage masks uploaded since this device was created.
    pub glyph_uploads: u64,
    pub material_uploads: u64,
    pub material_bytes: u64,
    pub frames: u64,
    /// Most recent GPU interval, excluding readback. None if unsupported.
    pub gpu_ms: Option<f64>,
    /// Most recent elapsed time, including waiting for pixels in Offscreen.
    pub frame_ms: f64,
}

#[repr(C)]
#[derive(Clone, Copy, PartialEq, Pod, Zeroable)]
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
    shadows: [[f32; 16]; 2],
    eye: [f32; 4],
    viewport: [f32; 4],
    sun: [f32; 4],
    lights: [[f32; 4]; 4],
    colors: [[f32; 4]; 4],
    materials: [u32; 4],
}

pub(crate) struct Gpu {
    pub device: Device,
    pub queue: Queue,
    geometry: Geometry,
    materials: materials::MaterialTiles,
    glyphs: GlyphAtlas,
    passes: Passes,
    targets: Targets,
    timer: Option<Timer>,
    stats: RenderStats,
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

impl Gpu {
    pub(crate) fn stats(&self) -> RenderStats {
        self.stats
    }
    pub fn new(
        adapter: &Adapter,
        format: TextureFormat,
        width: u32,
        height: u32,
        game: &impl Game,
    ) -> Result<Self> {
        let (device, queue) = pollster::block_on(adapter.request_device(&DeviceDescriptor {
            required_features: adapter.features() & Features::TIMESTAMP_QUERY,
            ..Default::default()
        }))?;
        let mut stats = RenderStats::default();
        let geometry = Geometry::new(&device, &queue, game, &mut stats)?;
        let passes = Passes::new(&device, format);
        let materials = materials::MaterialTiles::new(&device, &passes.color);
        let size = Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        let targets = Targets::new(&device, size, format, &passes);
        Ok(Self {
            device,
            queue,
            geometry,
            materials,
            glyphs: GlyphAtlas::default(),
            passes,
            targets,
            timer: None,
            stats,
            format,
            size,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if self.size.width != width || self.size.height != height {
            self.size.width = width;
            self.size.height = height;
            self.targets = Targets::new(&self.device, self.size, self.format, &self.passes);
        }
    }

    pub fn draw(
        &mut self,
        target: &TextureView,
        camera: Camera,
        hud: &Hud,
        game: &impl Game,
        time: f32,
    ) {
        let start = Instant::now();
        let aspect = self.size.width as f32 / self.size.height as f32;
        let vp = camera.view_projection(aspect);
        let logical = Hud::extent(self.size.width, self.size.height);
        let material_mask =
            self.materials
                .update(&self.queue, game.material_pack(), &mut self.stats);
        let mut view = View {
            vp: vp.to_cols_array(),
            inverse_vp: vp.inverse().to_cols_array(),
            shadows: [16., 64.].map(|span| light_matrix(camera.eye, span)),
            eye: camera.eye.extend(time).to_array(),
            viewport: [
                logical.x,
                logical.y,
                f32::from(hud.low_quality as u8),
                f32::from(hud.reduced_motion as u8),
            ],
            sun: SUN.normalize().extend(0.).to_array(),
            materials: [material_mask, 0, 0, 0],
            ..View::zeroed()
        };
        for (i, light) in game.lights().iter().take(4).enumerate() {
            view.lights[i] = light.position.extend(light.radius).to_array();
            let [r, g, b] = light.color;
            view.colors[i] = [r, g, b, 1.];
        }
        self.queue
            .write_buffer(&self.passes.view, 0, bytemuck::bytes_of(&view));
        let density = self.size.width as f32 / logical.x;
        let ui = hud.instances(logical, density, &mut self.glyphs, game.widgets());
        self.stats.glyph_uploads += self.glyphs.uploads.len() as u64;
        for upload in self.glyphs.uploads.drain(..) {
            let [x, y] = upload.origin;
            self.queue.write_texture(
                TexelCopyTextureInfo {
                    origin: Origin3d { x, y, z: 0 },
                    ..self.passes.glyphs.as_image_copy()
                },
                &upload.coverage,
                TexelCopyBufferLayout {
                    bytes_per_row: Some(upload.width),
                    ..Default::default()
                },
                Extent3d {
                    width: upload.width,
                    height: upload.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        let moved = self
            .geometry
            .update(&self.device, &self.queue, game, &ui, &mut self.stats);
        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut part_passes = [parts::DrawStats::default(); 4];
        part_passes[0] = self.targets.opaque.render(
            &mut encoder,
            &self.queue,
            &self.passes.depth,
            &self.geometry,
            view.vp,
            self.timer.as_ref().map(Timer::start),
        );
        for (i, shadow) in self.passes.shadows.iter_mut().enumerate() {
            if moved {
                shadow.last = None;
            }
            if i == 0 && hud.low_quality {
                continue;
            }
            if shadow.last != Some(view.shadows[i]) {
                part_passes[i + 1] = shadow.render(
                    &mut encoder,
                    &self.queue,
                    &self.passes.depth,
                    &self.geometry,
                    view.shadows[i],
                    None,
                );
            }
        }
        {
            let destination = self
                .targets
                .output
                .as_ref()
                .map_or(target, |out| &out.intermediate);
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("world and HUD"),
                color_attachments: &[Some(color_attachment(destination))],
                depth_stencil_attachment: Some(depth_attachment(
                    &self.targets.depth,
                    StoreOp::Discard,
                )),
                timestamp_writes: self.timer.as_ref().map(Timer::end),
                ..Default::default()
            });
            pass.set_pipeline(&self.passes.color);
            pass.set_bind_group(0, &self.targets.bindings, &[]);
            pass.set_bind_group(1, &self.materials.bindings, &[]);
            part_passes[3] = self.geometry.draw(&mut pass, true, view.vp);
        }
        self.stats.part_draws = part_passes.map(|stats| stats.draws);
        self.stats.part_culled = part_passes.map(|stats| stats.culled);
        if let Some(out) = &self.targets.output {
            out.render(&mut encoder, target);
        }
        if let Some(timer) = &self.timer {
            timer.resolve(&mut encoder);
        }
        self.queue.submit([encoder.finish()]);
        self.stats.frames += 1;
        self.stats.frame_ms = start.elapsed().as_secs_f64() * 1000.;
    }
}
