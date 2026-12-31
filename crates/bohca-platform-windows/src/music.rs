//! Native looping audio player for per-game couch mode music.
//!
//! Uses Windows Media Foundation (`IMFSourceReader`) to decode to 16-bit PCM and `waveOut`
//! for output. Zero new dependencies, and tearing down `MusicPlayer` stops the thread cleanly.
use anyhow::{Result, ensure};
use bohca_core::is_supported_music_file;
use std::{
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
};

pub struct MusicPlayer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl MusicPlayer {
    pub fn start(path: PathBuf) -> Result<Self> {
        ensure!(
            is_supported_music_file(&path),
            "unsupported music file: {}",
            path.display()
        );
        ensure!(path.is_file(), "music file is missing: {}", path.display());
        let stop = Arc::new(AtomicBool::new(false));
        let stop_bg = stop.clone();
        let thread = std::thread::Builder::new()
            .name("bohca-couch-music".into())
            .spawn(move || {
                if let Err(error) = native::play_loop(path, stop_bg) {
                    tracing::warn!(error = %format!("{error:#}"), "Couch mode music stopped");
                }
            })?;
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for MusicPlayer {
    fn drop(&mut self) {
        self.stop();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

#[cfg(not(windows))]
mod native {
    use super::{Arc, AtomicBool, PathBuf, Result};

    pub(super) fn play_loop(_: PathBuf, _: Arc<AtomicBool>) -> Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
mod native {
    use super::{Arc, AtomicBool, Ordering, PathBuf, Result};
    use anyhow::ensure;
    use std::{collections::VecDeque, time::Duration};
    use windows::{
        Win32::{
            Media::{
                Audio::{
                    HWAVEOUT, WAVE_FORMAT_PCM, WAVEFORMATEX, WAVEHDR, waveOutClose, waveOutOpen,
                    waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
                },
                MediaFoundation::{
                    IMFMediaType, IMFSourceReader, MF_MT_AUDIO_BITS_PER_SAMPLE,
                    MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_MAJOR_TYPE,
                    MF_MT_SUBTYPE, MF_SOURCE_READER_FIRST_AUDIO_STREAM,
                    MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MF_VERSION,
                    MFAudioFormat_PCM, MFCreateMediaType, MFCreateSourceReaderFromURL,
                    MFMediaType_Audio, MFSTARTUP_LITE, MFShutdown, MFStartup,
                },
            },
            System::Com::{
                COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
                StructuredStorage::PROPVARIANT,
            },
        },
        core::{GUID, HSTRING},
    };

    const MAX_QUEUED_BUFFERS: usize = 8;

    struct ComGuard;
    impl ComGuard {
        fn new() -> Result<Self> {
            // SAFETY: balanced by Drop on this same thread.
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
            Ok(Self)
        }
    }
    impl Drop for ComGuard {
        fn drop(&mut self) {
            // SAFETY: matches successful CoInitializeEx on this thread.
            unsafe { CoUninitialize() };
        }
    }

    struct MfGuard;
    impl MfGuard {
        fn new() -> Result<Self> {
            // SAFETY: balanced by Drop on this same thread.
            unsafe { MFStartup(MF_VERSION, MFSTARTUP_LITE)? };
            Ok(Self)
        }
    }
    impl Drop for MfGuard {
        fn drop(&mut self) {
            // SAFETY: matches successful MFStartup on this thread.
            unsafe {
                let _ = MFShutdown();
            }
        }
    }

    struct WaveOut {
        handle: HWAVEOUT,
        pending: VecDeque<(Box<WAVEHDR>, Vec<u8>)>,
    }

    impl WaveOut {
        fn open(sample_rate: u32, channels: u16, bits_per_sample: u16) -> Result<Self> {
            let block_align = channels.saturating_mul(bits_per_sample / 8);
            ensure!(block_align > 0 && sample_rate > 0, "invalid audio format");
            let format = WAVEFORMATEX {
                wFormatTag: WAVE_FORMAT_PCM as u16,
                nChannels: channels,
                nSamplesPerSec: sample_rate,
                nAvgBytesPerSec: sample_rate.saturating_mul(u32::from(block_align)),
                nBlockAlign: block_align,
                wBitsPerSample: bits_per_sample,
                cbSize: 0,
            };
            let mut handle = HWAVEOUT::default();
            // SAFETY: `format` and `handle` are valid locals for the call.
            let mm = unsafe {
                waveOutOpen(
                    Some(&mut handle),
                    u32::MAX,
                    &format,
                    None,
                    None,
                    Default::default(),
                )
            };
            ensure!(mm == 0, "waveOutOpen failed with code {mm}");
            Ok(Self {
                handle,
                pending: VecDeque::new(),
            })
        }

        fn reclaim_finished(&mut self) {
            const WHDR_DONE: u32 = 0x0000_0001;
            while let Some((hdr, _)) = self.pending.front() {
                if (hdr.dwFlags & WHDR_DONE) == 0 {
                    break;
                }
                if let Some((mut done_hdr, _)) = self.pending.pop_front() {
                    // SAFETY: header was prepared on `self.handle` and is marked done.
                    unsafe {
                        let _ = waveOutUnprepareHeader(
                            self.handle,
                            &mut *done_hdr,
                            std::mem::size_of::<WAVEHDR>() as u32,
                        );
                    }
                }
            }
        }

        fn write(&mut self, mut pcm: Vec<u8>) {
            if pcm.is_empty() {
                return;
            }
            let mut hdr = Box::new(WAVEHDR {
                lpData: windows::core::PSTR(pcm.as_mut_ptr()),
                dwBufferLength: pcm.len() as u32,
                ..Default::default()
            });
            // SAFETY: `hdr` and `pcm` stay pinned on the heap inside `self.pending`
            // until marked done or reset/unprepared in Drop.
            unsafe {
                let size = std::mem::size_of::<WAVEHDR>() as u32;
                if waveOutPrepareHeader(self.handle, &mut *hdr, size) == 0
                    && waveOutWrite(self.handle, &mut *hdr, size) == 0
                {
                    self.pending.push_back((hdr, pcm));
                }
            }
        }

        fn is_full(&self) -> bool {
            self.pending.len() >= MAX_QUEUED_BUFFERS
        }
    }

    impl Drop for WaveOut {
        fn drop(&mut self) {
            // SAFETY: resets pending playback before unpreparing headers and closing device.
            unsafe {
                let _ = waveOutReset(self.handle);
                while let Some((mut hdr, _)) = self.pending.pop_front() {
                    let _ = waveOutUnprepareHeader(
                        self.handle,
                        &mut *hdr,
                        std::mem::size_of::<WAVEHDR>() as u32,
                    );
                }
                let _ = waveOutClose(self.handle);
            }
        }
    }

    pub(super) fn play_loop(path: PathBuf, stop: Arc<AtomicBool>) -> Result<()> {
        let _com = ComGuard::new()?;
        let _mf = MfGuard::new()?;
        let wide = HSTRING::from(path.as_os_str());
        // SAFETY: local path string outlives source reader creation.
        let reader: IMFSourceReader = unsafe { MFCreateSourceReaderFromURL(&wide, None)? };
        // SAFETY: configure first audio stream to 16-bit PCM.
        let (sample_rate, channels, bits) = unsafe {
            let pcm_type: IMFMediaType = MFCreateMediaType()?;
            pcm_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            pcm_type.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            pcm_type.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
            reader.SetCurrentMediaType(
                MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                None,
                &pcm_type,
            )?;
            let current =
                reader.GetCurrentMediaType(MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32)?;
            (
                current.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND)?,
                current.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS)? as u16,
                current.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE)? as u16,
            )
        };
        let mut out = WaveOut::open(sample_rate, channels, bits)?;
        let mut emitted_this_pass = false;

        while !stop.load(Ordering::Relaxed) {
            out.reclaim_finished();
            if out.is_full() {
                std::thread::sleep(Duration::from_millis(15));
                continue;
            }
            let mut flags = 0u32;
            let mut sample = None;
            // SAFETY: reads the next decoded PCM sample from the audio stream.
            let ok = unsafe {
                reader.ReadSample(
                    MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    None,
                    Some(&mut sample),
                )
            };
            if ok.is_err() {
                break;
            }
            if (flags & MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
                break;
            }
            if let Some(sample) = sample {
                // SAFETY: locks the contiguous media buffer only long enough to copy PCM bytes.
                let pcm = unsafe {
                    let Ok(buf) = sample.ConvertToContiguousBuffer() else {
                        continue;
                    };
                    let mut ptr = std::ptr::null_mut();
                    let mut len = 0u32;
                    if buf.Lock(&mut ptr, None, Some(&mut len)).is_err() {
                        continue;
                    }
                    let bytes = if !ptr.is_null() && len > 0 {
                        std::slice::from_raw_parts(ptr, len as usize).to_vec()
                    } else {
                        Vec::new()
                    };
                    let _ = buf.Unlock();
                    bytes
                };
                if !pcm.is_empty() {
                    emitted_this_pass = true;
                    out.write(pcm);
                }
            }
            if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
                if !emitted_this_pass {
                    break;
                }
                emitted_this_pass = false;
                let zero = PROPVARIANT::from(0i64);
                // SAFETY: seeks the reader back to 0 to loop playback.
                let _ = unsafe { reader.SetCurrentPosition(&GUID::zeroed(), &zero) };
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_relative_unsupported_and_missing_music_files() {
        assert!(MusicPlayer::start(PathBuf::from("theme.mp3")).is_err());
        assert!(MusicPlayer::start(PathBuf::from(r"C:\nonexistent\track.exe")).is_err());
        assert!(MusicPlayer::start(PathBuf::from(r"C:\nonexistent\track.mp3")).is_err());
    }
}
