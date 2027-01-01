//! What the game alone plays, without the voices of other programs.
use crate::ring::{SECOND, SOUND_FRAME, SOUND_RATE, Sound, Sounds};
use anyhow::{Context, Result};
use std::{
    mem::ManuallyDrop,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::JoinHandle,
    time::Duration,
};
use windows::{
    Win32::{
        Media::Audio::*,
        System::{
            Com::{
                BLOB,
                StructuredStorage::{
                    PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0,
                },
            },
            Variant::VT_BLOB,
        },
    },
    core::{IUnknown, Interface, Ref, implement},
};

#[implement(IActivateAudioInterfaceCompletionHandler)]
struct Answered(mpsc::SyncSender<()>);

impl IActivateAudioInterfaceCompletionHandler_Impl for Answered_Impl {
    fn ActivateCompleted(
        &self,
        _: Ref<IActivateAudioInterfaceAsyncOperation>,
    ) -> windows::core::Result<()> {
        let _ = self.0.try_send(());
        Ok(())
    }
}

/// The sound of a process and of those it started.
fn of_process(pid: u32) -> Result<IAudioClient> {
    let mut wish = AUDIOCLIENT_ACTIVATION_PARAMS {
        ActivationType: AUDIOCLIENT_ACTIVATION_TYPE_PROCESS_LOOPBACK,
        Anonymous: AUDIOCLIENT_ACTIVATION_PARAMS_0 {
            ProcessLoopbackParams: AUDIOCLIENT_PROCESS_LOOPBACK_PARAMS {
                TargetProcessId: pid,
                ProcessLoopbackMode: PROCESS_LOOPBACK_MODE_INCLUDE_TARGET_PROCESS_TREE,
            },
        },
    };
    // It points to a local, so it must never be freed as Windows' own memory would be.
    let wish = ManuallyDrop::new(PROPVARIANT {
        Anonymous: PROPVARIANT_0 {
            Anonymous: ManuallyDrop::new(PROPVARIANT_0_0 {
                vt: VT_BLOB,
                wReserved1: 0,
                wReserved2: 0,
                wReserved3: 0,
                Anonymous: PROPVARIANT_0_0_0 {
                    blob: BLOB {
                        cbSize: size_of_val(&wish) as u32,
                        pBlobData: (&raw mut wish).cast(),
                    },
                },
            }),
        },
    });
    let (sender, answer) = mpsc::sync_channel(1);
    let handler: IActivateAudioInterfaceCompletionHandler = Answered(sender).into();
    // SAFETY: the wish and the handler live until the answer has come.
    unsafe {
        let asked = ActivateAudioInterfaceAsync(
            VIRTUAL_AUDIO_DEVICE_PROCESS_LOOPBACK,
            &IAudioClient::IID,
            Some(&raw const *wish),
            &handler,
        )?;
        answer
            .recv_timeout(Duration::from_secs(5))
            .context("no answer from the sound service")?;
        let (mut result, mut client): (_, Option<IUnknown>) = (Default::default(), None);
        asked.GetActivateResult(&mut result, &mut client)?;
        result.ok()?;
        Ok(client.context("no sound client")?.cast()?)
    }
}

/// Hears a game from a thread of its own until it is dropped.
pub struct Ear {
    heard: Arc<Mutex<Sounds>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

fn lock(heard: &Mutex<Sounds>) -> MutexGuard<'_, Sounds> {
    heard.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Ear {
    pub fn new(pid: u32, length: i64) -> Result<Self> {
        let (heard, stop) = (
            Arc::new(Mutex::new(Sounds::new(length))),
            Arc::<AtomicBool>::default(),
        );
        let (to, ends) = (heard.clone(), stop.clone());
        let thread = std::thread::Builder::new()
            .name("bohca-clip-sound".into())
            .spawn(move || {
                let _com = crate::recorder::Com::start();
                // A clip without sound is better than none.
                if let Err(error) = listen(pid, &to, &ends) {
                    tracing::warn!(error = %format!("{error:#}"), "A clip will have no sound");
                }
            })?;
        Ok(Self {
            heard,
            stop,
            thread: Some(thread),
        })
    }

    pub fn clip(&self) -> Vec<Sound> {
        lock(&self.heard).clip()
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn listen(pid: u32, heard: &Mutex<Sounds>, stop: &AtomicBool) -> Result<()> {
    let client = of_process(pid)?;
    let kind = WAVEFORMATEX {
        wFormatTag: WAVE_FORMAT_PCM as u16,
        nChannels: 2,
        nSamplesPerSec: SOUND_RATE,
        nAvgBytesPerSec: SOUND_RATE * SOUND_FRAME as u32,
        nBlockAlign: SOUND_FRAME as u16,
        wBitsPerSample: 16,
        cbSize: 0,
    };
    // SAFETY: every buffer is copied before it is given back, with the length Windows told.
    unsafe {
        client.Initialize(
            AUDCLNT_SHAREMODE_SHARED,
            AUDCLNT_STREAMFLAGS_LOOPBACK | AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM,
            SECOND / 5,
            0,
            &kind,
            None,
        )?;
        let capture: IAudioCaptureClient = client.GetService()?;
        client.Start()?;
        while !stop.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(20));
            while capture.GetNextPacketSize()? > 0 {
                let (mut from, mut frames, mut flags, mut time) = (std::ptr::null_mut(), 0, 0, 0);
                capture.GetBuffer(&mut from, &mut frames, &mut flags, None, Some(&mut time))?;
                let length = frames as usize * SOUND_FRAME;
                let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0;
                if length > 0 && !silent && !from.is_null() {
                    lock(heard).push(Sound {
                        time: i64::try_from(time)?,
                        data: Arc::from(std::slice::from_raw_parts(from, length)),
                    });
                }
                capture.ReleaseBuffer(frames)?;
            }
        }
        client.Stop()?;
    }
    Ok(())
}
