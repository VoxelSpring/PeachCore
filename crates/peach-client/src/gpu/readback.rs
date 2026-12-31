use super::{Gpu, RenderStats, adapter, texture};
use crate::{Cuboid, Game, Hud, Result};
use peach_core::{Camera, Tick};
use std::{sync::mpsc, time::Instant};
use wgpu::*;

pub(super) struct Timer {
    queries: QuerySet,
    resolved: Buffer,
    staging: Buffer,
}

impl Timer {
    fn new(device: &Device) -> Option<Self> {
        if !device.features().contains(Features::TIMESTAMP_QUERY) {
            return None;
        }
        let queries = device.create_query_set(&QuerySetDescriptor {
            label: Some("GPU frame"),
            ty: QueryType::Timestamp,
            count: 2,
        });
        let resolved = device.create_buffer(&BufferDescriptor {
            label: Some("GPU timestamps"),
            size: 16,
            usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
            mapped_at_creation: false,
        });
        Some(Self {
            queries,
            resolved,
            staging: staging(device, 16),
        })
    }

    pub fn start(&self) -> RenderPassTimestampWrites<'_> {
        RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: Some(0),
            end_of_pass_write_index: None,
        }
    }

    pub fn end(&self) -> RenderPassTimestampWrites<'_> {
        RenderPassTimestampWrites {
            query_set: &self.queries,
            beginning_of_pass_write_index: None,
            end_of_pass_write_index: Some(1),
        }
    }

    pub fn resolve(&self, encoder: &mut CommandEncoder) {
        encoder.resolve_query_set(&self.queries, 0..2, &self.resolved, 0);
        encoder.copy_buffer_to_buffer(&self.resolved, 0, &self.staging, 0, 16u64);
    }

    fn elapsed(&self, gpu: &Gpu) -> Result<Option<f64>> {
        read_mapped(&gpu.device, &self.staging, |data| {
            let start = u64::from_le_bytes(data[..8].try_into().unwrap());
            let end = u64::from_le_bytes(data[8..].try_into().unwrap());
            let nanos = f64::from(gpu.queue.get_timestamp_period());
            end.checked_sub(start)
                .map(|ticks| ticks as f64 * nanos / 1e6)
        })
    }
}

fn staging(device: &Device, size: u64) -> Buffer {
    device.create_buffer(&BufferDescriptor {
        label: Some("readback"),
        size,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

fn read_mapped<T>(device: &Device, buffer: &Buffer, consume: impl FnOnce(&[u8]) -> T) -> Result<T> {
    let (tx, rx) = mpsc::channel();
    buffer.slice(..).map_async(MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    device.poll(PollType::wait_indefinitely())?;
    rx.recv()??;
    let result = consume(&buffer.slice(..).get_mapped_range()?);
    buffer.unmap();
    Ok(result)
}

/// Reuse a device across captures of the same game. Recreating this value
/// uploads the current CPU snapshot without advancing simulation or audio.
pub struct Offscreen {
    adapter_name: String,
    gpu: Gpu,
    output: Texture,
    buffer: Buffer,
    stride: u32,
}

impl Offscreen {
    pub fn new(game: &impl Game, width: u32, height: u32) -> Result<Self> {
        if width == 0 || height == 0 || width > 4096 || height > 4096 {
            return Err("capture extent outside 1..=4096".into());
        }
        let adapter = adapter(&Instance::default(), None)?;
        let mut gpu = Gpu::new(&adapter, TextureFormat::Rgba8UnormSrgb, width, height, game)?;
        gpu.timer = Timer::new(&gpu.device);
        let output = texture(
            &gpu.device,
            gpu.size,
            gpu.format,
            TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC,
        );
        let stride = (width * 4).next_multiple_of(COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = staging(&gpu.device, u64::from(stride) * u64::from(height));
        Ok(Self {
            adapter_name: adapter.get_info().name,
            gpu,
            output,
            buffer,
            stride,
        })
    }

    pub fn stats(&self) -> RenderStats {
        self.gpu.stats
    }
    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    /// Render the regular game pass to unpadded RGBA8 sRGB pixels.
    pub fn frame(&mut self, game: &impl Game, camera: Camera, hud: &Hud) -> Result<Vec<u8>> {
        self.frame_at(game, camera, hud, game.time())
    }

    /// Render with an interpolated shader time, without advancing simulation or audio.
    pub fn frame_at(
        &mut self,
        game: &impl Game,
        camera: Camera,
        hud: &Hud,
        time: f32,
    ) -> Result<Vec<u8>> {
        if !time.is_finite() {
            return Err("render time must be finite".into());
        }
        let start = Instant::now();
        self.gpu.draw(
            &self.output.create_view(&Default::default()),
            camera,
            hud,
            game,
            time,
        );
        let pixels = self.read(&self.output, TextureAspect::All)?;
        if let Some(timer) = &self.gpu.timer {
            self.gpu.stats.gpu_ms = timer.elapsed(&self.gpu)?;
        }
        self.gpu.stats.frame_ms = start.elapsed().as_secs_f64() * 1000.;
        Ok(pixels)
    }

    /// Last opaque depth without HUD, petals or water. The diagnostic ramp
    /// maps camera-space 16 m to middle gray and the far plane to white.
    pub fn depth_rgba(&self) -> Result<Vec<u8>> {
        if self.gpu.stats.frames == 0 {
            return Err("render a frame before reading depth".into());
        }
        let mut bytes = self.read(&self.gpu.targets.opaque.target, TextureAspect::DepthOnly)?;
        for pixel in bytes.as_chunks_mut::<4>().0 {
            let gray = depth_gray(f32::from_le_bytes(*pixel));
            *pixel = [gray, gray, gray, 255];
        }
        Ok(bytes)
    }

    fn read(&self, target: &Texture, aspect: TextureAspect) -> Result<Vec<u8>> {
        let gpu = &self.gpu;
        let mut encoder = gpu.device.create_command_encoder(&Default::default());
        encoder.copy_texture_to_buffer(
            TexelCopyTextureInfo {
                aspect,
                ..target.as_image_copy()
            },
            TexelCopyBufferInfo {
                buffer: &self.buffer,
                layout: TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(self.stride),
                    rows_per_image: None,
                },
            },
            gpu.size,
        );
        gpu.queue.submit([encoder.finish()]);
        let row = gpu.size.width as usize * 4;
        read_mapped(&gpu.device, &self.buffer, |data| {
            let mut pixels = Vec::with_capacity(row * gpu.size.height as usize);
            for line in data.chunks_exact(self.stride as usize) {
                pixels.extend_from_slice(&line[..row]);
            }
            pixels
        })
    }
}

fn depth_gray(d: f32) -> u8 {
    let (near, far) = (0.05, 400.);
    let meters = near * far / (far + d * (near - far));
    if d >= 1. {
        255
    } else {
        (255. * meters / (meters + 16.)).round() as u8
    }
}

/// Compatibility path for a single capture containing only static boxes.
pub fn capture(
    scene: &[Cuboid],
    camera: Camera,
    hud: &Hud,
    width: u32,
    height: u32,
) -> Result<Vec<u8>> {
    struct StaticScene<'a>(&'a [Cuboid], Camera);
    impl Game for StaticScene<'_> {
        fn scenery(&self) -> &[Cuboid] {
            self.0
        }
        fn camera(&self) -> Camera {
            self.1
        }
        fn tick(&mut self, _: Tick<'_>) {}
        fn reset_view(&mut self) {}
    }
    let game = StaticScene(scene, camera);
    Offscreen::new(&game, width, height)?.frame(&game, camera, hud)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn depth_ramp_keeps_near_and_far_surfaces_distinct() {
        assert_eq!(depth_gray(0.), 1);
        assert_eq!(depth_gray(1.), 255);
        assert!(depth_gray(0.97) < depth_gray(0.995));
    }
}
