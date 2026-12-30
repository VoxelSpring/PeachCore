//! One-shot effects. Only the optional Windows output touches the device.
//! The simulator never waits for an audio device or observes its availability.
#![deny(unsafe_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Cue {
    Fire,
    Burst,
    Wood,
    Metal,
    Reload,
    Loaded,
    Switch,
    Finish,
    On,
    Off,
}

#[cfg(any(windows, test))]
mod pcm;

/// Mix coincident impulses into a single short effect. A subsequent step can
/// interrupt its tail. Forward progress is independent of the output device.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn play(cues: &[Cue]) {
    use std::sync::OnceLock;
    use windows_sys::Win32::Media::Audio::{PlaySoundA, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

    if cues.is_empty() {
        return;
    }
    // A bounded bank of immutable effects. Only encountered combinations allocate.
    const COUNT: usize = 1 << (Cue::Off as usize + 1);
    static BANK: [OnceLock<Vec<u8>>; COUNT] = [const { OnceLock::new() }; COUNT];
    let mask = cues.iter().fold(0, |bits, &cue| bits | (1 << cue as usize));
    let bytes = BANK[mask].get_or_init(|| pcm::effect(mask));
    // SAFETY: SND_MEMORY reads a complete, internally generated PCM WAVE. The
    // OnceLock never moves or frees its backing bytes during asynchronous playback.
    unsafe {
        PlaySoundA(
            bytes.as_ptr(),
            std::ptr::null_mut(),
            SND_ASYNC | SND_MEMORY | SND_NODEFAULT,
        );
    }
}

#[cfg(not(windows))]
pub fn play(_cues: &[Cue]) {}
