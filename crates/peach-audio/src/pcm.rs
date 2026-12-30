use super::Cue;
use std::f32::consts::TAU;

const RATE: u32 = 24_000;
const FRAMES: u32 = RATE * 9 / 100;

/// Original impacts and switches made from damped resonances and filtered noise.
pub(super) fn effect(mask: usize) -> Vec<u8> {
    let mut samples = vec![0_f32; FRAMES as usize];
    // Each tuple describes the delay, resonance, decay time and noise amount.
    for (cue, delay, hz, decay, noise) in [
        (Cue::Fire, 0., 145., 0.021, 0.72),
        (Cue::Burst, 0., 202., 0.016, 0.62),
        (Cue::Wood, 0.009, 361., 0.018, 0.42),
        (Cue::Metal, 0.009, 1870., 0.032, 0.14),
        (Cue::Reload, 0., 596., 0.014, 0.77),
        (Cue::Loaded, 0., 1090., 0.012, 0.44),
        (Cue::Switch, 0., 790., 0.014, 0.52),
        (Cue::Finish, 0.018, 1265., 0.039, 0.08),
        (Cue::On, 0., 1430., 0.027, 0.18),
        (Cue::Off, 0., 502., 0.018, 0.31),
    ] {
        if mask & (1 << cue as usize) == 0 {
            continue;
        }
        let mut seed = 743_u32;
        let mut filtered = 0.;
        for (i, sample) in samples.iter_mut().enumerate() {
            let t = i as f32 / RATE as f32 - delay;
            if t < 0. {
                continue;
            }
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            filtered = 0.38 * filtered + 0.62 * (seed as f32 / u32::MAX as f32 * 2. - 1.);
            let ring = (TAU * hz * t).sin() * 0.43;
            let envelope = (-t / decay).exp() * ((FRAMES as usize - i) as f32 / 120.).min(1.);
            *sample += ((1. - noise) * ring + filtered * noise) * envelope;
        }
    }
    let mut wave = Vec::with_capacity(44 + samples.len() * 2);
    wave.extend(b"RIFF");
    wave.extend((36 + FRAMES * 2).to_le_bytes());
    wave.extend(b"WAVEfmt ");
    wave.extend(16_u32.to_le_bytes());
    wave.extend(1_u16.to_le_bytes()); // PCM
    wave.extend(1_u16.to_le_bytes()); // mono
    wave.extend(RATE.to_le_bytes());
    wave.extend((RATE * 2).to_le_bytes());
    wave.extend(2_u16.to_le_bytes());
    wave.extend(16_u16.to_le_bytes());
    wave.extend(b"data");
    wave.extend((FRAMES * 2).to_le_bytes());
    for sample in samples {
        wave.extend(((sample.clamp(-1., 1.) * 22000.) as i16).to_le_bytes());
    }
    wave
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn impacts_mix_with_the_shot_without_replacing_it() {
        let shot = 1 << Cue::Fire as u8;
        let fire = effect(shot);
        let wood = effect(shot | (1 << Cue::Wood as u8));
        let metal = effect(shot | (1 << Cue::Metal as u8));
        assert_eq!(&wood[..4], b"RIFF");
        assert_eq!(wood.len(), 44 + (FRAMES * 2) as usize);
        assert_eq!(&wood[40..44], &(FRAMES * 2).to_le_bytes());
        assert_eq!(wood[..400], fire[..400]);
        assert_ne!(wood[400..], fire[400..]);
        assert_ne!(wood, metal);
        assert_ne!(effect(1 << Cue::On as u8), effect(1 << Cue::Off as u8));
    }
}
