use super::*;

fn fixture() -> Vec<u8> {
    // Odd-sized metadata and a padded three-frame unsigned mono clip.
    let mut bytes = b"RIFF\x32\0\0\0WAVEJUNK\x01\0\0\0X\0fmt \x10\0\0\0\x01\0\x01\0".to_vec();
    bytes.extend(24_000_u32.to_le_bytes());
    bytes.extend(24_000_u32.to_le_bytes());
    bytes.extend(b"\x01\0\x08\0data\x03\0\0\0\x80\x84\x7c\0");
    bytes
}

#[test]
fn decode_interpolate_and_retire() {
    let clip = Clip::from_wav(&fixture()).unwrap();
    assert_eq!((clip.sample_rate(), clip.frame_count()), (24_000, 3));
    let mut mixer = Mixer::default();
    let voice = mixer.play(&clip, Playback::default()).unwrap();
    drop(clip);
    let mut out = [[-1; 2]; 7];
    mixer.render(&mut out);
    assert_eq!(out, [0, 512, 1024, 0, -1024, -1024, 0].map(|n| [n; 2]));
    assert!(!mixer.is_playing(voice));
    assert!(!mixer.stop(voice));
}

#[test]
fn refuse_truncated_or_inconsistent_chunks() {
    let bytes = fixture();
    for n in 0..bytes.len() {
        let mut short = bytes[..n].to_vec();
        if n >= 8 {
            short[4..8].copy_from_slice(&((n - 8) as u32).to_le_bytes());
        }
        assert!(Clip::from_wav(&short).is_err());
    }
    for offset in [0, 4, 16, 26, 30, 32, 38, 42, 44, 50] {
        let mut corrupt = bytes.clone();
        corrupt[offset] = 255;
        assert!(Clip::from_wav(&corrupt).is_err(), "offset {offset}");
    }
}

#[test]
fn stereo_loop_bus_mix_and_saturation() {
    let mut bytes = fixture();
    bytes[32] = 2;
    bytes[38..42].copy_from_slice(&96_000_u32.to_le_bytes());
    bytes[42] = 4;
    bytes[44] = 16;
    bytes[50] = 4;
    bytes[54..56].copy_from_slice(&24_000_i16.to_le_bytes());
    bytes[56..58].copy_from_slice(&(-24_000_i16).to_le_bytes());
    let clip = Clip::from_wav(&bytes).unwrap();
    let mut mixer = Mixer::default();
    let repeated = Playback {
        looping: true,
        ..Playback::default()
    };
    let first = mixer.play(&clip, repeated).unwrap();
    let second = mixer
        .play(
            &clip,
            Playback {
                bus: Bus::Ui,
                ..repeated
            },
        )
        .unwrap();
    let mut out = [[0; 2]; 482];
    mixer.render(&mut out);
    assert_eq!(out, [[i16::MAX, i16::MIN]; 482]);
    mixer.set_bus_gain(Bus::Ui, 0.25);
    mixer.set_master_gain(0.5);
    mixer.render(&mut out);
    assert_eq!(out[0], [15_000, -15_000]);
    mixer.stop_bus(Bus::Effects);
    assert!(!mixer.is_playing(first));
    mixer.render(&mut out);
    assert_eq!(out[0], [3_000, -3_000]);
    assert!(mixer.stop(second));
    mixer.render(&mut out);
    assert_eq!(out, [[0; 2]; 482]);
}

#[test]
fn update_spatial_voices_across_blocks() {
    let clip = Clip::from_wav(&fixture()).unwrap();
    let mut mixer = Mixer::default();
    let id = mixer
        .play(
            &clip,
            Playback {
                looping: true,
                position: Some([5., 0., 0.]),
                radius: 10.,
                ..Playback::default()
            },
        )
        .unwrap();
    let mut out = [[0; 2]; 6];
    mixer.render(&mut out[..1]);
    mixer.render(&mut out[1..]);
    assert_eq!(out[2], [0, 512]);
    assert_eq!(out[5], [0, -256]);
    mixer.set_listener([0.; 3], std::f32::consts::PI);
    mixer.render(&mut out);
    assert_eq!(out[2], [512, 0]);
    assert!(mixer.set_position(id, Some([12., 0., 0.])));
    mixer.render(&mut out);
    assert_eq!(out, [[0; 2]; 6]);
}

#[test]
fn legacy_effects_decode_and_voice_budget_is_bounded() {
    let clip = Clip::from_cues(&[Cue::Fire, Cue::Wood]).unwrap();
    let mut mixer = Mixer::default();
    let mut ids = Vec::new();
    for _ in 0..64 {
        ids.push(mixer.play(&clip, Playback::default()).unwrap());
    }
    assert!(mixer.play(&clip, Playback::default()).is_none());
    assert!(mixer.stop(ids[0]));
    assert_ne!(mixer.play(&clip, Playback::default()).unwrap(), ids[0]);
    assert!(!mixer.stop(ids[0]));
}
