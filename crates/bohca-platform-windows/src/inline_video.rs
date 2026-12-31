//! Native inline video player backed by Windows Media Foundation (`IMFSourceReader`)
//! and `waveOut` audio, emitting BGRA frames directly into GPUI with zero airspace artifacts.
use crate::media_player::validate_video_url;
use anyhow::{Context, Result, bail, ensure};
use bohca_core::t;
use std::{
    collections::VecDeque,
    ffi::c_void,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    time::{Duration, Instant},
};
use windows::{
    Win32::{
        Media::{
            Audio::{
                HWAVEOUT, WAVE_FORMAT_PCM, WAVEFORMATEX, WAVEHDR, waveOutClose, waveOutOpen,
                waveOutPrepareHeader, waveOutReset, waveOutUnprepareHeader, waveOutWrite,
            },
            MediaFoundation::{
                IMFMediaType, IMFSourceReader, MF_MT_AUDIO_BITS_PER_SAMPLE,
                MF_MT_AUDIO_NUM_CHANNELS, MF_MT_AUDIO_SAMPLES_PER_SECOND, MF_MT_DEFAULT_STRIDE,
                MF_MT_FRAME_SIZE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_PD_DURATION,
                MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING,
                MF_SOURCE_READER_FIRST_AUDIO_STREAM, MF_SOURCE_READER_FIRST_VIDEO_STREAM,
                MF_SOURCE_READER_MEDIASOURCE, MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED,
                MF_SOURCE_READERF_ENDOFSTREAM, MF_SOURCE_READERF_ERROR, MF_VERSION,
                MFAudioFormat_PCM, MFCreateAttributes, MFCreateMediaType,
                MFCreateSourceReaderFromURL, MFMediaType_Audio, MFMediaType_Video, MFSTARTUP_LITE,
                MFShutdown, MFStartup, MFVideoFormat_RGB32,
            },
        },
        System::Com::{
            COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize, StructuredStorage::PROPVARIANT,
        },
    },
    core::{GUID, HSTRING},
};

const MAX_VIDEO_W: usize = 1280;
const MAX_VIDEO_H: usize = 720;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InlineVideoState {
    Loading,
    Playing,
    Paused,
    Ended,
    Error,
}

#[derive(Clone, Debug)]
pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
    pub seq: u64,
}

#[derive(Clone, Debug)]
pub struct InlineVideoSnapshot {
    pub url: String,
    pub state: InlineVideoState,
    pub position_secs: f64,
    pub duration_secs: f64,
    pub muted: bool,
    pub width: u32,
    pub height: u32,
    pub frame_seq: u64,
    pub error: Option<String>,
}

enum PlayerCmd {
    Play,
    Pause,
    TogglePause,
    Seek(f64),
    SetMuted(bool),
    Stop,
}

struct SharedPlayerState {
    snapshot: InlineVideoSnapshot,
    latest_frame: Option<VideoFrame>,
}

/// A trailer in files, for one that Windows cannot open by its address.
#[derive(Clone, Debug)]
pub struct VideoFiles {
    pub picture: PathBuf,
    /// Only where it is not in the file of the picture.
    pub sound: Option<PathBuf>,
    /// Else these hold only the beginning, and others follow.
    pub whole: bool,
    /// How long the whole trailer is, where the files do not say it.
    pub seconds: f64,
}

/// Fetches the files of a trailer on a thread of its own and hands them over: first the beginning,
/// so that it can start, then the whole. Should end early once the flag is set.
pub type Prepare = Box<dyn FnOnce(&AtomicBool, &dyn Fn(VideoFiles)) -> Result<()> + Send>;

/// Thread-safe handle to an inline Media Foundation video decoder session.
/// Dropping the handle stops the thread that decodes, without waiting for it: that thread may be in
/// the middle of a request, and the handle belongs to the one that draws.
pub struct InlineVideoPlayer {
    url: String,
    cmd_tx: Sender<PlayerCmd>,
    stop: Arc<AtomicBool>,
    shared: Arc<Mutex<SharedPlayerState>>,
}

impl InlineVideoPlayer {
    pub fn start(
        url: String,
        prepare: Option<Prepare>,
        muted: bool,
        wakeup: Arc<dyn Fn() + Send + Sync>,
    ) -> Result<Self> {
        let validated = validate_video_url(&url)?;
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let shared = Arc::new(Mutex::new(SharedPlayerState {
            snapshot: InlineVideoSnapshot {
                url: validated.clone(),
                state: InlineVideoState::Loading,
                position_secs: 0.0,
                duration_secs: 0.0,
                muted,
                width: 0,
                height: 0,
                frame_seq: 0,
                error: None,
            },
            latest_frame: None,
        }));

        let url_bg = validated.clone();
        let stop_bg = stop.clone();
        let shared_bg = shared.clone();
        let (files_tx, files_rx) = mpsc::channel();
        match prepare {
            None => {
                let _ = files_tx.send(Ok(VideoFiles {
                    picture: url_bg.into(),
                    sound: None,
                    whole: true,
                    seconds: 0.0,
                }));
            }
            Some(prepare) => {
                let stop = stop.clone();
                std::thread::Builder::new()
                    .name("bohca-trailer-files".into())
                    .spawn(move || {
                        let hand_over = |files| {
                            let _ = files_tx.send(Ok(files));
                        };
                        if let Err(error) = prepare(&stop, &hand_over) {
                            let _ = files_tx.send(Err(error));
                        }
                    })
                    .context(t!("windows.spawn_inline_video_decoder_thread"))?;
            }
        }
        std::thread::Builder::new()
            .name("bohca-inline-video".into())
            .spawn(move || {
                let played = run_decoder(&files_rx, muted, cmd_rx, stop_bg, &shared_bg, &wakeup);
                if let Err(err) = played {
                    if let Ok(mut guard) = shared_bg.lock() {
                        guard.snapshot.state = InlineVideoState::Error;
                        guard.snapshot.error = Some(format!("{err:#}"));
                    }
                    wakeup();
                }
            })
            .context(t!("windows.spawn_inline_video_decoder_thread"))?;

        Ok(Self {
            url: validated,
            cmd_tx,
            stop,
            shared,
        })
    }

    pub fn url(&self) -> &str {
        &self.url
    }

    pub fn snapshot(&self) -> InlineVideoSnapshot {
        self.shared
            .lock()
            .map(|g| g.snapshot.clone())
            .unwrap_or_else(|_| InlineVideoSnapshot {
                url: self.url.clone(),
                state: InlineVideoState::Error,
                position_secs: 0.0,
                duration_secs: 0.0,
                muted: true,
                width: 0,
                height: 0,
                frame_seq: 0,
                error: Some(t!("windows.video_state_unavailable").into()),
            })
    }

    pub fn take_frame(&self) -> Option<VideoFrame> {
        self.shared
            .lock()
            .ok()
            .and_then(|mut g| g.latest_frame.take())
    }

    pub fn play(&self) {
        let _ = self.cmd_tx.send(PlayerCmd::Play);
    }

    pub fn pause(&self) {
        let _ = self.cmd_tx.send(PlayerCmd::Pause);
    }

    pub fn toggle_pause(&self) {
        let _ = self.cmd_tx.send(PlayerCmd::TogglePause);
    }

    pub fn seek(&self, seconds: f64) {
        let _ = self.cmd_tx.send(PlayerCmd::Seek(seconds.max(0.0)));
    }

    pub fn set_muted(&self, muted: bool) {
        let _ = self.cmd_tx.send(PlayerCmd::SetMuted(muted));
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.cmd_tx.send(PlayerCmd::Stop);
    }
}

impl Drop for InlineVideoPlayer {
    fn drop(&mut self) {
        self.stop();
    }
}

struct ComGuard;
impl ComGuard {
    fn new() -> Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        Ok(Self)
    }
}
impl Drop for ComGuard {
    fn drop(&mut self) {
        unsafe {
            CoUninitialize();
        }
    }
}

struct MfGuard;
impl MfGuard {
    fn new() -> Result<Self> {
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_LITE)?;
        }
        Ok(Self)
    }
}
impl Drop for MfGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
        }
    }
}

struct AudioOutput {
    handle: HWAVEOUT,
    pending: VecDeque<(Box<WAVEHDR>, Vec<u8>)>,
}

impl AudioOutput {
    fn open(sample_rate: u32, channels: u16, bits_per_sample: u16) -> Option<Self> {
        let block_align = channels.saturating_mul(bits_per_sample / 8);
        if block_align == 0 || sample_rate == 0 {
            return None;
        }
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
        if mm != 0 {
            return None;
        }
        Some(Self {
            handle,
            pending: VecDeque::new(),
        })
    }

    fn reclaim_finished(&mut self) {
        while let Some((hdr, _)) = self.pending.front() {
            const WHDR_DONE: u32 = 0x0000_0001;
            if (hdr.dwFlags & WHDR_DONE) == 0 {
                break;
            }
            if let Some((mut done_hdr, _)) = self.pending.pop_front() {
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

    fn write(&mut self, mut pcm: Vec<u8>, muted: bool) {
        self.reclaim_finished();
        // Keep queue bounded so pause/seek remains snappy.
        if self.pending.len() >= 18 || pcm.is_empty() {
            return;
        }
        if muted {
            pcm.fill(0);
        }
        let mut hdr = Box::new(WAVEHDR {
            lpData: windows::core::PSTR(pcm.as_mut_ptr()),
            dwBufferLength: pcm.len() as u32,
            ..Default::default()
        });
        unsafe {
            let size = std::mem::size_of::<WAVEHDR>() as u32;
            if waveOutPrepareHeader(self.handle, &mut *hdr, size) == 0
                && waveOutWrite(self.handle, &mut *hdr, size) == 0
            {
                self.pending.push_back((hdr, pcm));
            }
        }
    }

    fn reset(&mut self) {
        unsafe {
            let _ = waveOutReset(self.handle);
        }
        while let Some((mut hdr, _)) = self.pending.pop_front() {
            unsafe {
                let _ = waveOutUnprepareHeader(
                    self.handle,
                    &mut *hdr,
                    std::mem::size_of::<WAVEHDR>() as u32,
                );
            }
        }
    }
}

impl Drop for AudioOutput {
    fn drop(&mut self) {
        self.reset();
        unsafe {
            let _ = waveOutClose(self.handle);
        }
    }
}

fn parse_video_geometry(media_type: &IMFMediaType) -> Result<(usize, usize, i32)> {
    let packed = unsafe { media_type.GetUINT64(&MF_MT_FRAME_SIZE)? };
    let w = (packed >> 32) as usize;
    let h = (packed & 0xFFFF_FFFF) as usize;
    ensure!(
        w > 0 && h > 0 && w <= 8192 && h <= 8192,
        t!("windows.invalid_video_frame_size")
    );
    let stride = unsafe {
        match media_type.GetUINT32(&MF_MT_DEFAULT_STRIDE) {
            Ok(raw) => raw as i32,
            Err(_) => (w * 4) as i32,
        }
    };
    Ok((w, h, stride))
}

fn convert_rgb32_to_bounded_bgra(
    src: &[u8],
    src_w: usize,
    src_h: usize,
    stride: i32,
) -> (u32, u32, Vec<u8>) {
    let scale = (src_w as f32 / MAX_VIDEO_W as f32)
        .max(src_h as f32 / MAX_VIDEO_H as f32)
        .max(1.0);
    let dst_w = ((src_w as f32 / scale).round() as usize).clamp(1, MAX_VIDEO_W);
    let dst_h = ((src_h as f32 / scale).round() as usize).clamp(1, MAX_VIDEO_H);
    let abs_stride = stride.unsigned_abs() as usize;
    let bottom_up = stride < 0;

    let mut out = vec![0u8; dst_w * dst_h * 4];
    for dy in 0..dst_h {
        let sy = ((dy * src_h) / dst_h).min(src_h - 1);
        let mapped_sy = if bottom_up { src_h - 1 - sy } else { sy };
        let row_start = mapped_sy.saturating_mul(abs_stride);
        if row_start >= src.len() {
            continue;
        }
        let dst_row = dy * dst_w * 4;
        if dst_w == src_w && row_start + src_w * 4 <= src.len() {
            let slice = &src[row_start..row_start + src_w * 4];
            let target = &mut out[dst_row..dst_row + src_w * 4];
            target.copy_from_slice(slice);
            for px in target.as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        } else {
            for dx in 0..dst_w {
                let sx = ((dx * src_w) / dst_w).min(src_w - 1);
                let s_idx = row_start + sx * 4;
                let d_idx = dst_row + dx * 4;
                if s_idx + 3 < src.len() {
                    out[d_idx] = src[s_idx];
                    out[d_idx + 1] = src[s_idx + 1];
                    out[d_idx + 2] = src[s_idx + 2];
                    out[d_idx + 3] = 255;
                }
            }
        }
    }
    (dst_w as u32, dst_h as u32, out)
}

fn read_duration_secs(reader: &IMFSourceReader) -> f64 {
    let Ok(prop) = (unsafe {
        reader.GetPresentationAttribute(MF_SOURCE_READER_MEDIASOURCE.0 as u32, &MF_PD_DURATION)
    }) else {
        return 0.0;
    };
    let val_100ns = i64::try_from(&prop).unwrap_or(0);
    if val_100ns > 0 {
        val_100ns as f64 / 10_000_000.0
    } else {
        0.0
    }
}

fn open(url: &str) -> Result<IMFSourceReader> {
    let mut attrs = None;
    unsafe { MFCreateAttributes(&mut attrs, 2)? };
    let attrs = attrs.context(t!("windows.create_mf_attributes"))?;
    unsafe {
        attrs.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        attrs.SetUINT32(&MF_READWRITE_ENABLE_HARDWARE_TRANSFORMS, 1)?;
        Ok(MFCreateSourceReaderFromURL(&HSTRING::from(url), &attrs)?)
    }
}

/// The next files, or nothing once the player is stopped.
fn next_files(
    files: &Receiver<Result<VideoFiles>>,
    stop: &AtomicBool,
) -> Result<Option<VideoFiles>> {
    while !stop.load(Ordering::Relaxed) {
        match files.recv_timeout(Duration::from_millis(50)) {
            Ok(next) => return next.map(Some),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => bail!(t!("windows.video_state_unavailable")),
        }
    }
    Ok(None)
}

/// Opened files, ready to be read.
struct Media {
    reader: IMFSourceReader,
    /// The same one where the sound is in the file of the picture.
    sound: Option<IMFSourceReader>,
    audio_out: Option<AudioOutput>,
    size: (usize, usize),
    stride: i32,
}

impl Media {
    fn open(files: &VideoFiles) -> Result<Self> {
        let reader = open(&files.picture.to_string_lossy())?;
        // A trailer whose sound does not open is still worth seeing.
        let sound = match &files.sound {
            Some(sound) => open(&sound.to_string_lossy()).ok(),
            None => Some(reader.clone()),
        };
        // Configure video stream to RGB32 (BGRA layout).
        let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
        let shown = unsafe {
            let video_type = MFCreateMediaType()?;
            video_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            video_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
            reader.SetCurrentMediaType(stream, None, &video_type)?;
            reader.GetCurrentMediaType(stream)?
        };
        let (width, height, stride) = parse_video_geometry(&shown)?;
        let audio_out = sound.as_ref().and_then(open_sound);
        Ok(Self {
            reader,
            sound,
            audio_out,
            size: (width, height),
            stride,
        })
    }

    fn go_to(&self, pos_100ns: i64) {
        let prop = PROPVARIANT::from(pos_100ns);
        let apart = self.sound.as_ref().filter(|sound| **sound != self.reader);
        for reader in std::iter::once(&self.reader).chain(apart) {
            unsafe {
                let _ = reader.SetCurrentPosition(&GUID::zeroed(), &prop);
            }
        }
    }

    /// Decoders fill up a picture until its sides divide by 16. The filling is not shown.
    fn change_size(&mut self, width: usize, height: usize, stride: i32) {
        let filled = |new: usize, old: usize| new > old && new == old.next_multiple_of(16);
        if !filled(width, self.size.0) {
            self.size.0 = width;
        }
        // From the bottom up the filling would come first.
        if stride < 0 || !filled(height, self.size.1) {
            self.size.1 = height;
        }
        self.stride = stride;
    }
}

/// Configures the sound as PCM with 16 bits and opens the speakers for it.
fn open_sound(sound: &IMFSourceReader) -> Option<AudioOutput> {
    let stream = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
    unsafe {
        let wanted = MFCreateMediaType().ok()?;
        wanted.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
        wanted.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM).ok()?;
        wanted.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16).ok()?;
        sound.SetCurrentMediaType(stream, None, &wanted).ok()?;
        let actual = sound.GetCurrentMediaType(stream).ok()?;
        let number = |key: &GUID, else_: u32| actual.GetUINT32(key).unwrap_or(else_);
        AudioOutput::open(
            number(&MF_MT_AUDIO_SAMPLES_PER_SECOND, 44_100),
            number(&MF_MT_AUDIO_NUM_CHANNELS, 2) as u16,
            number(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16) as u16,
        )
    }
}

fn run_decoder(
    files_rx: &Receiver<Result<VideoFiles>>,
    initial_muted: bool,
    cmd_rx: Receiver<PlayerCmd>,
    stop: Arc<AtomicBool>,
    shared: &Arc<Mutex<SharedPlayerState>>,
    wakeup: &Arc<dyn Fn() + Send + Sync>,
) -> Result<()> {
    let _com = ComGuard::new()?;
    let _mf = MfGuard::new()?;

    let Some(mut files) = next_files(files_rx, &stop)? else {
        return Ok(());
    };
    let mut media = Media::open(&files)?;

    let duration_secs = match read_duration_secs(&media.reader) {
        known if files.whole && known > 0.0 => known,
        _ => files.seconds,
    };
    let mut muted = initial_muted;
    let mut paused = false;
    let mut ended = false;
    let mut frame_seq: u64 = 0;
    let mut playback_anchor: Option<(Instant, f64)> = None;
    // What lies before the place that was asked for is decoded, but neither shown nor heard.
    let mut begin_100ns = 0i64;
    // Where to go on once the files with the beginning are through.
    let mut next_100ns = 0i64;

    if let Ok(mut guard) = shared.lock() {
        guard.snapshot.state = InlineVideoState::Playing;
        guard.snapshot.duration_secs = duration_secs;
        guard.snapshot.width = media.size.0.min(MAX_VIDEO_W) as u32;
        guard.snapshot.height = media.size.1.min(MAX_VIDEO_H) as u32;
    }
    wakeup();

    while !stop.load(Ordering::Relaxed) {
        // Drain player control commands first.
        let mut seek_target: Option<f64> = None;
        while let Ok(cmd) = cmd_rx.try_recv() {
            match cmd {
                PlayerCmd::Stop => return Ok(()),
                PlayerCmd::Play => {
                    if ended {
                        seek_target = Some(0.0);
                        ended = false;
                    }
                    paused = false;
                    playback_anchor = None;
                }
                PlayerCmd::Pause => {
                    paused = true;
                    playback_anchor = None;
                    if let Some(out) = media.audio_out.as_mut() {
                        out.reset();
                    }
                }
                PlayerCmd::TogglePause => {
                    if paused || ended {
                        if ended {
                            seek_target = Some(0.0);
                            ended = false;
                        }
                        paused = false;
                        playback_anchor = None;
                    } else {
                        paused = true;
                        playback_anchor = None;
                        if let Some(out) = media.audio_out.as_mut() {
                            out.reset();
                        }
                    }
                }
                PlayerCmd::Seek(secs) => {
                    let clamped = if duration_secs > 0.0 {
                        secs.clamp(0.0, duration_secs)
                    } else {
                        secs.max(0.0)
                    };
                    seek_target = Some(clamped);
                    ended = false;
                }
                PlayerCmd::SetMuted(next_muted) => {
                    muted = next_muted;
                    if let Ok(mut guard) = shared.lock() {
                        guard.snapshot.muted = muted;
                    }
                    wakeup();
                }
            }
        }

        if let Some(secs) = seek_target {
            if let Some(out) = media.audio_out.as_mut() {
                out.reset();
            }
            let pos_100ns = (secs * 10_000_000.0) as i64;
            media.go_to(pos_100ns);
            next_100ns = pos_100ns;
            begin_100ns = pos_100ns;
            playback_anchor = None;
            if let Ok(mut guard) = shared.lock() {
                guard.snapshot.position_secs = secs;
                guard.snapshot.state = if paused {
                    InlineVideoState::Paused
                } else {
                    InlineVideoState::Playing
                };
            }
            wakeup();
        }

        if paused || ended {
            if let Ok(mut guard) = shared.lock() {
                guard.snapshot.state = if ended {
                    InlineVideoState::Ended
                } else {
                    InlineVideoState::Paused
                };
            }
            std::thread::sleep(Duration::from_millis(25));
            continue;
        }

        // Pump audio slightly ahead if available.
        if let Some(sound) = &media.sound
            && let Some(out) = media.audio_out.as_mut()
            && out.pending.len() < 6
        {
            let mut flags = 0u32;
            let mut at_100ns = 0i64;
            let mut sample = None;
            let read_ok = unsafe {
                sound.ReadSample(
                    MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32,
                    0,
                    None,
                    Some(&mut flags),
                    Some(&mut at_100ns),
                    Some(&mut sample),
                )
            };
            if read_ok.is_ok()
                && (flags & MF_SOURCE_READERF_ERROR.0 as u32) == 0
                && at_100ns >= begin_100ns
                && let Some(s) = sample
                && let Ok(buf) = unsafe { s.ConvertToContiguousBuffer() }
            {
                let mut ptr = std::ptr::null_mut();
                let mut cur_len = 0u32;
                if unsafe { buf.Lock(&mut ptr, None, Some(&mut cur_len)) }.is_ok() {
                    let pcm = if !ptr.is_null() && cur_len > 0 {
                        unsafe { std::slice::from_raw_parts(ptr, cur_len as usize).to_vec() }
                    } else {
                        Vec::new()
                    };
                    unsafe {
                        let _ = buf.Unlock();
                    }
                    if !pcm.is_empty() {
                        out.write(pcm, muted);
                    }
                }
            }
        }

        // Read next video frame.
        let mut flags = 0u32;
        let mut timestamp_100ns = 0i64;
        let mut sample = None;
        unsafe {
            media.reader.ReadSample(
                MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32,
                0,
                None,
                Some(&mut flags),
                Some(&mut timestamp_100ns),
                Some(&mut sample),
            )?;
        }

        if (flags & MF_SOURCE_READERF_ERROR.0 as u32) != 0 {
            bail!(t!("windows.media_foundation_encountered_a_stream"));
        }
        if (flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32) != 0
            && let Ok(updated) = unsafe {
                (media.reader).GetCurrentMediaType(MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32)
            }
            && let Ok((width, height, stride)) = parse_video_geometry(&updated)
        {
            media.change_size(width, height, stride);
        }
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 && !files.whole {
            if let Ok(mut guard) = shared.lock() {
                guard.snapshot.state = InlineVideoState::Loading;
            }
            wakeup();
            let Some(next) = next_files(files_rx, &stop)? else {
                return Ok(());
            };
            files = next;
            media = Media::open(&files)?;
            media.go_to(next_100ns);
            begin_100ns = next_100ns;
            playback_anchor = None;
            continue;
        }
        if (flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32) != 0 {
            ended = true;
            playback_anchor = None;
            if let Ok(mut guard) = shared.lock() {
                guard.snapshot.state = InlineVideoState::Ended;
                if duration_secs > 0.0 {
                    guard.snapshot.position_secs = duration_secs;
                }
            }
            wakeup();
            continue;
        }

        let Some(sample) = sample.filter(|_| timestamp_100ns >= begin_100ns) else {
            continue;
        };

        next_100ns = timestamp_100ns + 1;
        let pts_secs = (timestamp_100ns.max(0) as f64) / 10_000_000.0;
        let (anchor_time, anchor_pts) = *playback_anchor.get_or_insert((Instant::now(), pts_secs));
        let elapsed = anchor_time.elapsed().as_secs_f64();
        let wait_secs = (pts_secs - anchor_pts) - elapsed;
        if wait_secs > 0.002 && wait_secs < 1.5 {
            std::thread::sleep(Duration::from_secs_f64(wait_secs.min(0.05)));
        }

        let buf = unsafe { sample.ConvertToContiguousBuffer()? };
        let mut ptr: *mut u8 = std::ptr::null_mut();
        let mut cur_len = 0u32;
        unsafe { buf.Lock(&mut ptr, None, Some(&mut cur_len))? };
        let frame_result = if !ptr.is_null() && cur_len > 0 {
            let slice = unsafe { std::slice::from_raw_parts(ptr, cur_len as usize) };
            Some(convert_rgb32_to_bounded_bgra(
                slice,
                media.size.0,
                media.size.1,
                media.stride,
            ))
        } else {
            None
        };
        unsafe {
            let _ = buf.Unlock();
        }

        if let Some((w, h, bgra)) = frame_result {
            frame_seq = frame_seq.wrapping_add(1);
            if let Ok(mut guard) = shared.lock() {
                guard.snapshot.state = InlineVideoState::Playing;
                guard.snapshot.position_secs = pts_secs;
                guard.snapshot.width = w;
                guard.snapshot.height = h;
                guard.snapshot.frame_seq = frame_seq;
                guard.latest_frame = Some(VideoFrame {
                    width: w,
                    height: h,
                    bgra,
                    seq: frame_seq,
                });
            }
            wakeup();
        }
    }

    Ok(())
}

#[allow(dead_code)]
fn _unused_c_void(_: *mut c_void) {}
