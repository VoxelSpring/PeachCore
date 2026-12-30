use crate::Clip;

pub const SAMPLE_RATE: u32 = 48_000;
const MAX_VOICES: usize = 64;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Bus {
    #[default]
    Effects,
    Ambience,
    Ui,
}

#[derive(Clone, Copy, Debug)]
pub struct Playback {
    pub bus: Bus,
    pub looping: bool,
    pub gain: f32,
    /// World coordinates in metres. None preserves the clip's stereo balance.
    pub position: Option<[f32; 3]>,
    /// Spatial sources fade linearly to silence at this distance.
    pub radius: f32,
}

impl Default for Playback {
    fn default() -> Self {
        Self {
            bus: Bus::Effects,
            looping: false,
            gain: 1.,
            position: None,
            radius: 30.,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VoiceId(u64);

struct Voice {
    id: VoiceId,
    clip: Clip,
    settings: Playback,
    // Fractional source frame in units of 1/SAMPLE_RATE. PCM length is bounded by RIFF u32.
    phase: u64,
}

/// Interleaved stereo output, independent of device timing and block boundaries.
pub struct Mixer {
    voices: Vec<Voice>,
    next: u64,
    master: f32,
    buses: [f32; 3],
    listener: [f32; 3],
    yaw: f32,
}

impl Default for Mixer {
    fn default() -> Self {
        Self {
            voices: Vec::with_capacity(MAX_VOICES),
            next: 0,
            master: 1.,
            buses: [1.; 3],
            listener: [0.; 3],
            yaw: 0.,
        }
    }
}

fn volume(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0., 1.)
    } else {
        0.
    }
}

fn spatial(position: Option<[f32; 3]>, radius: f32, listener: [f32; 3], yaw: f32) -> [f32; 2] {
    let Some([x, y, z]) = position else {
        return [1., 1.];
    };
    let (dx, dy, dz) = (x - listener[0], y - listener[1], z - listener[2]);
    let distance = dx.hypot(dy).hypot(dz);
    if !distance.is_finite() || !radius.is_finite() || distance >= radius {
        return [0., 0.];
    }
    let gain = 1. - distance / radius;
    let (sin, cos) = yaw.sin_cos();
    let pan = (dx * cos + dz * sin) / distance.max(0.01);
    [gain * volume(1. - pan), gain * volume(1. + pan)]
}

impl Mixer {
    /// None means all 64 voices are occupied. A playing clip outlives its source handle.
    pub fn play(&mut self, clip: &Clip, settings: Playback) -> Option<VoiceId> {
        if self.voices.len() == MAX_VOICES {
            return None;
        }
        let id = VoiceId(self.next);
        self.next = self.next.checked_add(1)?;
        self.voices.push(Voice {
            id,
            clip: clip.clone(),
            settings,
            phase: 0,
        });
        Some(id)
    }

    pub fn stop(&mut self, id: VoiceId) -> bool {
        let n = self.voices.len();
        self.voices.retain(|v| v.id != id);
        n != self.voices.len()
    }

    pub fn stop_bus(&mut self, bus: Bus) {
        self.voices.retain(|v| v.settings.bus != bus);
    }

    pub fn is_playing(&self, id: VoiceId) -> bool {
        self.voices.iter().any(|v| v.id == id)
    }

    pub fn set_master_gain(&mut self, gain: f32) {
        self.master = volume(gain);
    }

    pub fn set_bus_gain(&mut self, bus: Bus, gain: f32) {
        self.buses[bus as usize] = volume(gain);
    }

    /// Same yaw convention as peach_core::Camera (radians, zero faces -Z).
    pub fn set_listener(&mut self, position: [f32; 3], yaw: f32) {
        self.listener = position;
        self.yaw = yaw;
    }

    pub fn set_position(&mut self, id: VoiceId, position: Option<[f32; 3]>) -> bool {
        let Some(voice) = self.voices.iter_mut().find(|v| v.id == id) else {
            return false;
        };
        voice.settings.position = position;
        true
    }

    /// Replaces the entire destination. Interpolate first, saturate only after summing voices.
    pub fn render(&mut self, output: &mut [[i16; 2]]) {
        let mut accum = [[0_f32; 2]; 480];
        for block in output.chunks_mut(accum.len()) {
            let mix = &mut accum[..block.len()];
            mix.fill([0.; 2]);
            self.voices.retain_mut(|voice| {
                let s = voice.settings;
                let gain = self.master * self.buses[s.bus as usize] * volume(s.gain);
                let sides = spatial(s.position, s.radius, self.listener, self.yaw);
                let frames = &voice.clip.frames;
                let unit = u64::from(SAMPLE_RATE);
                let end = frames.len() as u64 * unit;
                for frame in mix.iter_mut() {
                    let index = (voice.phase / unit) as usize;
                    let next = if index + 1 < frames.len() {
                        index + 1
                    } else if s.looping {
                        0
                    } else {
                        index
                    };
                    let t = (voice.phase % unit) as f32 / SAMPLE_RATE as f32;
                    for channel in 0..2 {
                        let a = f32::from(frames[index][channel]);
                        let b = f32::from(frames[next][channel]);
                        frame[channel] += (a + (b - a) * t) * gain * sides[channel];
                    }
                    voice.phase += u64::from(voice.clip.rate);
                    if voice.phase >= end {
                        if !s.looping {
                            return false;
                        }
                        voice.phase %= end;
                    }
                }
                true
            });
            for (dest, src) in block.iter_mut().zip(mix.iter()) {
                *dest = src.map(|value| value.round() as i16);
            }
        }
    }
}
