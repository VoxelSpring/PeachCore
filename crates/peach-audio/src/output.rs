use crate::Mixer;
use std::{
    io,
    sync::{Arc, Mutex, MutexGuard},
    thread::JoinHandle,
};

/// Keeps a device thread alive. Dropping the last Output releases it after the current block.
pub struct Output {
    mixer: Arc<Mutex<Mixer>>,
    worker: JoinHandle<io::Result<()>>,
}

impl Output {
    /// Open once at startup. A missing device never prevents offline mixing.
    #[cfg(windows)]
    pub fn open() -> io::Result<Self> {
        let mixer = Arc::new(Mutex::new(Mixer::default()));
        let weak = Arc::downgrade(&mixer);
        let (ready, started) = std::sync::mpsc::sync_channel(1);
        let worker = std::thread::Builder::new()
            .name("peach-audio".into())
            .spawn(move || {
                let mut device = match windows::Device::open() {
                    Ok(device) => device,
                    Err(error) => {
                        let _ = ready.send(Err(error));
                        return Ok(());
                    }
                };
                if ready.send(Ok(())).is_ok() {
                    while let Some(inner) = weak.upgrade() {
                        if !device.pump(&inner)? {
                            std::thread::sleep(std::time::Duration::from_millis(2));
                        }
                    }
                }
                Ok(())
            })?;
        started.recv().map_err(io::Error::other)??;
        Ok(Self { mixer, worker })
    }

    #[cfg(not(windows))]
    pub fn open() -> io::Result<Self> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "no native audio backend for this target",
        ))
    }

    /// Hold this guard only while submitting commands. Decode assets outside it.
    pub fn mixer(&self) -> MutexGuard<'_, Mixer> {
        self.mixer.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub fn is_running(&self) -> bool {
        !self.worker.is_finished()
    }
}

#[cfg(windows)]
#[allow(unsafe_code)]
mod windows {
    use crate::{Mixer, SAMPLE_RATE};
    use std::{collections::VecDeque, io, ptr, sync::Mutex};
    use windows_sys::Win32::Media::Audio::{
        CALLBACK_NULL, HWAVEOUT, WAVE_FORMAT_PCM, WAVE_MAPPER, WAVEFORMATEX, WAVEHDR,
        WAVERR_STILLPLAYING, waveOutClose, waveOutOpen, waveOutPrepareHeader, waveOutReset,
        waveOutUnprepareHeader, waveOutWrite,
    };

    const HEADER: u32 = size_of::<WAVEHDR>() as u32;
    const BUFFERS: usize = 3;
    type Samples = [[i16; 2]; 480];

    #[repr(C, align(8))]
    struct Block {
        header: WAVEHDR,
        samples: Samples,
    }

    // All WinMM calls run on one thread. Queued pointers own their allocations;
    // no Rust reference touches an in-flight header or its PCM data.
    pub(super) struct Device {
        handle: HWAVEOUT,
        queued: VecDeque<*mut Block>,
    }

    fn check(result: u32) -> io::Result<()> {
        if result == 0 {
            Ok(())
        } else {
            Err(io::Error::other(format!("waveOut error {result}")))
        }
    }

    impl Device {
        pub(super) fn open() -> io::Result<Self> {
            let fmt = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: 2,
                nSamplesPerSec: SAMPLE_RATE,
                nAvgBytesPerSec: SAMPLE_RATE * 4,
                nBlockAlign: 4,
                wBitsPerSample: 16,
                cbSize: 0,
            };
            let mut handle = ptr::null_mut();
            // SAFETY: the format and output handle live across the call. No callbacks.
            check(unsafe { waveOutOpen(&mut handle, WAVE_MAPPER, &fmt, 0, 0, CALLBACK_NULL) })?;
            Ok(Self {
                handle,
                queued: VecDeque::with_capacity(BUFFERS),
            })
        }

        pub(super) fn pump(&mut self, mixer: &Mutex<Mixer>) -> io::Result<bool> {
            let mut block = if self.queued.len() == BUFFERS {
                let first = self.queued[0];
                // SAFETY: header is the first field. Only unprepare success gives back ownership.
                let status = unsafe { waveOutUnprepareHeader(self.handle, first.cast(), HEADER) };
                if status == WAVERR_STILLPLAYING {
                    return Ok(false);
                }
                check(status)?;
                self.queued.pop_front();
                // SAFETY: pointer came from into_raw below and is no longer queued.
                unsafe { Box::from_raw(first) }
            } else {
                Box::new(Block {
                    header: WAVEHDR::default(),
                    samples: [[0; 2]; 480],
                })
            };
            mixer
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .render(&mut block.samples);
            let raw = Box::into_raw(block);
            // SAFETY: the header and sample memory stay at the same address until
            // unprepared. Record ownership BEFORE submitting so write errors also clean up.
            unsafe {
                (*raw).header = WAVEHDR {
                    lpData: (&raw mut (*raw).samples).cast(),
                    dwBufferLength: size_of::<Samples>() as u32,
                    ..WAVEHDR::default()
                };
                if let Err(error) = check(waveOutPrepareHeader(self.handle, raw.cast(), HEADER)) {
                    drop(Box::from_raw(raw));
                    return Err(error);
                }
                self.queued.push_back(raw);
                check(waveOutWrite(self.handle, raw.cast(), HEADER))?;
            }
            Ok(true)
        }
    }

    impl Drop for Device {
        fn drop(&mut self) {
            // SAFETY: stop playback before unpreparing each header. If a faulty driver
            // retains a block, leave that allocation live rather than freeing in-flight data.
            unsafe {
                waveOutReset(self.handle);
                for raw in self.queued.drain(..) {
                    if waveOutUnprepareHeader(self.handle, raw.cast(), HEADER) == 0 {
                        drop(Box::from_raw(raw));
                    }
                }
                waveOutClose(self.handle);
            }
        }
    }
}
