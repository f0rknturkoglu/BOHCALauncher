//! Takes the pictures of a game's window with `Windows.Graphics.Capture` and encodes them with
//! the graphics card that drives the screen. Nothing enters the game.
use crate::ring::{PICTURES_A_SECOND, Pace, Pictures, SECOND, bits, size};
use anyhow::{Context, Result, bail, ensure};
use bohca_core::t;
use std::{mem::ManuallyDrop, path::Path, sync::Arc, time::Duration};
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::{
        Capture::{
            Direct3D11CaptureFrame, Direct3D11CaptureFramePool, GraphicsCaptureAccess,
            GraphicsCaptureAccessKind, GraphicsCaptureItem, GraphicsCaptureSession,
        },
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
        SizeInt32,
    },
    Win32::{
        Foundation::{CloseHandle, HANDLE, HMODULE, HWND, LUID},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{
                Common::{DXGI_FORMAT_NV12, DXGI_RATIONAL, DXGI_SAMPLE_DESC},
                CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE,
                DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE, IDXGIAdapter1, IDXGIDevice, IDXGIFactory6,
            },
            Gdi::{
                HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTOPRIMARY, MonitorFromWindow,
            },
        },
        Media::MediaFoundation::*,
        System::{
            Com::CoTaskMemFree,
            Threading::{CreateEventW, SetEvent, WaitForSingleObject},
            WinRT::{
                Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
                Graphics::Capture::IGraphicsCaptureItemInterop,
            },
        },
    },
    core::{Interface, factory},
};

/// Pictures wait here until the encoder has read them.
const TEXTURES: usize = 12;

/// Two numbers in one, as Media Foundation keeps sizes and rates.
pub fn pair(high: u32, low: u32) -> u64 {
    (u64::from(high) << 32) | u64::from(low)
}

fn same(a: LUID, b: LUID) -> bool {
    (a.LowPart, a.HighPart) == (b.LowPart, b.HighPart)
}

/// The card that drives the screen with this window, or the main screen. On a PC where games run
/// on that same card, recording takes time from them, so it is refused.
pub fn screen_card(window: Option<HWND>) -> Result<IDXGIAdapter1> {
    // SAFETY: plain questions to Windows; every pointer is to a local.
    unsafe {
        let monitor: HMONITOR = match window {
            Some(window) => MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
            None => MonitorFromWindow(HWND::default(), MONITOR_DEFAULTTOPRIMARY),
        };
        let cards: IDXGIFactory6 = CreateDXGIFactory1()?;
        let fastest: IDXGIAdapter1 =
            cards.EnumAdapterByGpuPreference(0, DXGI_GPU_PREFERENCE_HIGH_PERFORMANCE)?;
        let fastest = fastest.GetDesc1()?.AdapterLuid;
        for card in (0..).map_while(|n| cards.EnumAdapters1(n).ok()) {
            let about = card.GetDesc1()?;
            if about.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let drives = (0..)
                .map_while(|n| card.EnumOutputs(n).ok())
                .any(|screen| screen.GetDesc().is_ok_and(|d| d.Monitor == monitor));
            if drives {
                // To measure it on such a PC, which nobody did yet.
                let trial = std::env::var_os("BOHCA_TRY_CLIPS_ON_ONE_CARD").is_some();
                ensure!(
                    trial || !same(about.AdapterLuid, fastest),
                    t!("clips.one_card")
                );
                return Ok(card);
            }
        }
    }
    bail!(t!("clips.one_card"))
}

/// Turns the pictures of the window into ones that the encoder takes.
struct Converter {
    device: ID3D11VideoDevice,
    context: ID3D11VideoContext,
    ways: ID3D11VideoProcessorEnumerator,
    processor: ID3D11VideoProcessor,
    ready: Vec<(ID3D11Texture2D, ID3D11VideoProcessorOutputView)>,
    next: usize,
}

impl Converter {
    /// # Safety
    /// `device` and `context` belong together.
    unsafe fn new(
        device: &ID3D11Device,
        context: &ID3D11DeviceContext,
        from: (u32, u32),
        to: (u32, u32),
    ) -> Result<Self> {
        // SAFETY: every pointer is to a local that outlives its call.
        unsafe {
            let (video, work): (ID3D11VideoDevice, ID3D11VideoContext1) =
                (device.cast()?, context.cast()?);
            let rate = DXGI_RATIONAL {
                Numerator: PICTURES_A_SECOND,
                Denominator: 1,
            };
            let ways =
                video.CreateVideoProcessorEnumerator(&D3D11_VIDEO_PROCESSOR_CONTENT_DESC {
                    InputFrameFormat: D3D11_VIDEO_FRAME_FORMAT_PROGRESSIVE,
                    InputFrameRate: rate,
                    InputWidth: from.0,
                    InputHeight: from.1,
                    OutputFrameRate: rate,
                    OutputWidth: to.0,
                    OutputHeight: to.1,
                    Usage: D3D11_VIDEO_USAGE_OPTIMAL_SPEED,
                })?;
            let processor = video.CreateVideoProcessor(&ways, 0)?;
            // BT.709 with the levels of video, as the file says. 4: that matrix, 16: those levels.
            let (full, video_levels) = (
                D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 0 },
                D3D11_VIDEO_PROCESSOR_COLOR_SPACE { _bitfield: 4 | 16 },
            );
            work.VideoProcessorSetStreamColorSpace(&processor, 0, &full);
            work.VideoProcessorSetOutputColorSpace(&processor, &video_levels);
            work.VideoProcessorSetStreamAutoProcessingMode(&processor, 0, false);
            let mut ready = Vec::with_capacity(TEXTURES);
            for _ in 0..TEXTURES {
                let (mut texture, mut view) = (None, None);
                let about = D3D11_TEXTURE2D_DESC {
                    Width: to.0,
                    Height: to.1,
                    MipLevels: 1,
                    ArraySize: 1,
                    Format: DXGI_FORMAT_NV12,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    Usage: D3D11_USAGE_DEFAULT,
                    BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                    ..Default::default()
                };
                device.CreateTexture2D(&about, None, Some(&mut texture))?;
                let texture = texture.context("texture")?;
                let about = D3D11_VIDEO_PROCESSOR_OUTPUT_VIEW_DESC {
                    ViewDimension: D3D11_VPOV_DIMENSION_TEXTURE2D,
                    ..Default::default()
                };
                video.CreateVideoProcessorOutputView(&texture, &ways, &about, Some(&mut view))?;
                ready.push((texture, view.context("view")?));
            }
            Ok(Self {
                device: video,
                context: work.cast()?,
                ways,
                processor,
                ready,
                next: 0,
            })
        }
    }

    fn convert(&mut self, picture: &ID3D11Texture2D) -> Result<ID3D11Texture2D> {
        let (to, view) = &self.ready[self.next];
        self.next = (self.next + 1) % self.ready.len();
        // SAFETY: all objects are of one device, and the view is released after its only use.
        unsafe {
            let mut from = None;
            let about = D3D11_VIDEO_PROCESSOR_INPUT_VIEW_DESC {
                ViewDimension: D3D11_VPIV_DIMENSION_TEXTURE2D,
                ..Default::default()
            };
            self.device.CreateVideoProcessorInputView(
                picture,
                &self.ways,
                &about,
                Some(&mut from),
            )?;
            let mut streams = [D3D11_VIDEO_PROCESSOR_STREAM {
                Enable: true.into(),
                pInputSurface: ManuallyDrop::new(from),
                ..Default::default()
            }];
            let done = self
                .context
                .VideoProcessorBlt(&self.processor, view, 0, &streams);
            ManuallyDrop::drop(&mut streams[0].pInputSurface);
            done?;
        }
        Ok(to.clone())
    }
}

/// The H.264 encoder in the graphics card.
struct Encoder {
    encoder: IMFTransform,
    events: IMFMediaEventGenerator,
    wants: u32,
    size: (u32, u32),
}

/// What a video stream of this size is, for the encoder and for the file.
pub fn video_type(size: (u32, u32), header: &[u8]) -> Result<IMFMediaType> {
    // SAFETY: fills an object that was just made.
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
        kind.SetUINT32(&MF_MT_AVG_BITRATE, bits(size.0, size.1))?;
        kind.SetUINT32(&MF_MT_MPEG2_PROFILE, eAVEncH264VProfile_High.0 as u32)?;
        kind.SetUINT32(&MF_MT_MAX_KEYFRAME_SPACING, PICTURES_A_SECOND)?;
        describe(&kind, size)?;
        if !header.is_empty() {
            kind.SetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, header)?;
        }
        Ok(kind)
    }
}

fn describe(kind: &IMFMediaType, size: (u32, u32)) -> Result<()> {
    // SAFETY: sets plain values.
    unsafe {
        kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(size.0, size.1))?;
        kind.SetUINT64(&MF_MT_FRAME_RATE, pair(PICTURES_A_SECOND, 1))?;
        kind.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, pair(1, 1))?;
        kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        kind.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, MFNominalRange_16_235.0 as u32)?;
        kind.SetUINT32(&MF_MT_YUV_MATRIX, MFVideoTransferMatrix_BT709.0 as u32)?;
        kind.SetUINT32(&MF_MT_VIDEO_PRIMARIES, MFVideoPrimaries_BT709.0 as u32)?;
        kind.SetUINT32(&MF_MT_TRANSFER_FUNCTION, MFVideoTransFunc_709.0 as u32)?;
    }
    Ok(())
}

impl Encoder {
    /// # Safety
    /// Media Foundation runs, and `device` belongs to `card`.
    unsafe fn new(card: &IDXGIAdapter1, device: &ID3D11Device, size: (u32, u32)) -> Result<Self> {
        // SAFETY: every pointer is to a local; the list of encoders is given back once.
        unsafe {
            let mut wishes = None;
            MFCreateAttributes(&mut wishes, 1)?;
            let wishes = wishes.context("attributes")?;
            let id = card.GetDesc1()?.AdapterLuid;
            let id = [id.LowPart.to_ne_bytes(), id.HighPart.to_ne_bytes()].concat();
            wishes.SetBlob(&MFT_ENUM_ADAPTER_LUID, &id)?;
            let gives = MFT_REGISTER_TYPE_INFO {
                guidMajorType: MFMediaType_Video,
                guidSubtype: MFVideoFormat_H264,
            };
            let (mut list, mut count) = (std::ptr::null_mut(), 0);
            MFTEnum2(
                MFT_CATEGORY_VIDEO_ENCODER,
                MFT_ENUM_FLAG_HARDWARE | MFT_ENUM_FLAG_SORTANDFILTER,
                None,
                Some(&gives),
                &wishes,
                &mut list,
                &mut count,
            )?;
            let mut found = Vec::new();
            for n in 0..count as usize {
                found.extend(list.add(n).read());
            }
            CoTaskMemFree(Some(list.cast()));
            let encoder: IMFTransform = (found.first())
                .with_context(|| t!("clips.no_encoder"))?
                .ActivateObject()?;
            encoder
                .GetAttributes()?
                .SetUINT32(&MF_TRANSFORM_ASYNC_UNLOCK, 1)?;
            let (mut token, mut manager) = (0, None);
            MFCreateDXGIDeviceManager(&mut token, &mut manager)?;
            let manager = manager.context("device manager")?;
            manager.ResetDevice(device, token)?;
            encoder.ProcessMessage(MFT_MESSAGE_SET_D3D_MANAGER, manager.as_raw() as usize)?;
            // Without pictures that need a later one, they come out in their order.
            // And a clip can only be cut at a whole picture, so there is one every second.
            if let Ok(codec) = encoder.cast::<ICodecAPI>() {
                for (wish, value) in [
                    (CODECAPI_AVEncMPVDefaultBPictureCount, 0),
                    (CODECAPI_AVEncMPVGOPSize, PICTURES_A_SECOND),
                ] {
                    if let Err(error) = codec.SetValue(&wish, &value.into()) {
                        tracing::debug!(%error, ?wish, "The encoder decides on its own");
                    }
                }
            }
            encoder.SetOutputType(0, &video_type(size, &[])?, 0)?;
            let takes = MFCreateMediaType()?;
            takes.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            takes.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
            describe(&takes, size)?;
            encoder.SetInputType(0, &takes, 0)?;
            encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_BEGIN_STREAMING, 0)?;
            encoder.ProcessMessage(MFT_MESSAGE_NOTIFY_START_OF_STREAM, 0)?;
            Ok(Self {
                events: encoder.cast()?,
                encoder,
                wants: 0,
                size,
            })
        }
    }

    fn give(&mut self, picture: &ID3D11Texture2D, time: i64) -> Result<()> {
        // SAFETY: the sample keeps the texture alive until the encoder lets go of it.
        unsafe {
            let buffer = MFCreateDXGISurfaceBuffer(&ID3D11Texture2D::IID, picture, 0, false)?;
            buffer.SetCurrentLength(self.size.0 * self.size.1 * 3 / 2)?;
            let sample = MFCreateSample()?;
            sample.AddBuffer(&buffer)?;
            sample.SetSampleTime(time)?;
            sample.SetSampleDuration(SECOND / i64::from(PICTURES_A_SECOND))?;
            self.encoder.ProcessInput(0, &sample, 0)?;
        }
        self.wants -= 1;
        Ok(())
    }

    /// Everything that is done by now.
    fn take(&mut self, pictures: &mut Pictures) -> Result<()> {
        // SAFETY: what the encoder hands over is taken out once and released here.
        unsafe {
            loop {
                let event = match self.events.GetEvent(MF_EVENT_FLAG_NO_WAIT) {
                    Ok(event) => event,
                    Err(error) if error.code() == MF_E_NO_EVENTS_AVAILABLE => return Ok(()),
                    Err(error) => return Err(error.into()),
                };
                let kind = event.GetType()?;
                if kind == METransformNeedInput.0 as u32 {
                    self.wants += 1;
                } else if kind == METransformHaveOutput.0 as u32 {
                    let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
                    let mut status = 0;
                    let done = self.encoder.ProcessOutput(0, &mut out, &mut status);
                    let sample = ManuallyDrop::take(&mut out[0].pSample);
                    ManuallyDrop::drop(&mut out[0].pEvents);
                    match done {
                        Ok(()) => {}
                        Err(error) if error.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                            let kind = self.encoder.GetOutputAvailableType(0, 0)?;
                            self.encoder.SetOutputType(0, &kind, 0)?;
                            continue;
                        }
                        Err(error) => return Err(error.into()),
                    }
                    if let Some(sample) = sample {
                        let whole =
                            sample.GetUINT32(&MFSampleExtension_CleanPoint).unwrap_or(0) != 0;
                        pictures.push(sample.GetSampleTime()?, whole, bytes(&sample)?)?;
                    }
                }
            }
        }
    }

    /// What a player has to know before the first picture.
    fn header(&self) -> Vec<u8> {
        // SAFETY: the buffer is as large as the encoder said.
        unsafe {
            let Ok(kind) = self.encoder.GetOutputCurrentType(0) else {
                return Vec::new();
            };
            let Ok(size) = kind.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) else {
                return Vec::new();
            };
            let mut header = vec![0; size as usize];
            match kind.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut header, None) {
                Ok(()) => header,
                Err(_) => Vec::new(),
            }
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        // SAFETY: hardware encoders keep threads and the device until they are shut down.
        unsafe {
            if let Ok(end) = self.encoder.cast::<IMFShutdown>() {
                let _ = end.Shutdown();
            }
        }
    }
}

fn bytes(sample: &IMFSample) -> Result<Arc<[u8]>> {
    // SAFETY: the bytes are copied while the buffer is locked.
    unsafe {
        let buffer = sample.ConvertToContiguousBuffer()?;
        let (mut from, mut length) = (std::ptr::null_mut(), 0);
        buffer.Lock(&mut from, None, Some(&mut length))?;
        let data = Arc::from(std::slice::from_raw_parts(from, length as usize));
        buffer.Unlock()?;
        Ok(data)
    }
}

/// Set by Windows when there is a new picture.
struct Signal(HANDLE);
// SAFETY: an event may be set and waited for from any thread, and is closed with its last owner.
unsafe impl Send for Signal {}
// SAFETY: as above.
unsafe impl Sync for Signal {}

impl Signal {
    fn set(&self) {
        // SAFETY: open as long as this lives.
        let _ = unsafe { SetEvent(self.0) };
    }
}

impl Drop for Signal {
    fn drop(&mut self) {
        // SAFETY: made by `Camera::new`, and the capture that used it was closed before.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Records one window. It is used by the thread that made it.
pub struct Camera {
    window: SizeInt32,
    session: GraphicsCaptureSession,
    pool: Direct3D11CaptureFramePool,
    arrived: i64,
    converter: Converter,
    encoder: Encoder,
    pace: Pace,
    pub pictures: Pictures,
    signal: Arc<Signal>,
}

/// What came of looking at the window.
pub enum Look {
    Fine,
    /// It has another size now.
    Changed,
}

impl Camera {
    /// Keeps the last `length` of it; `folder` is for what does not fit into memory.
    pub fn new(window: HWND, length: i64, folder: &Path) -> Result<Self> {
        ensure!(
            GraphicsCaptureSession::IsSupported().unwrap_or(false),
            t!("clips.old_windows")
        );
        let card = screen_card(Some(window))?;
        // SAFETY: every pointer is to a local, and all objects are of the device made here.
        unsafe {
            let (mut device, mut context) = (None, None);
            D3D11CreateDevice(
                &card,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let (device, context) = (device.context("device")?, context.context("context")?);
            // The encoder uses the device from threads of its own.
            let _ = device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let item: GraphicsCaptureItem =
                factory::<GraphicsCaptureItem, IGraphicsCaptureItemInterop>()?
                    .CreateForWindow(window)?;
            let size_now = item.Size()?;
            let from = (
                u32::try_from(size_now.Width)?.max(2),
                u32::try_from(size_now.Height)?.max(2),
            );
            let to = size(from.0, from.1);
            let shared: IDirect3DDevice =
                CreateDirect3D11DeviceFromDXGIDevice(&device.cast::<IDXGIDevice>()?)?.cast()?;
            let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(
                &shared,
                DirectXPixelFormat::B8G8R8A8UIntNormalized,
                3,
                size_now,
            )?;
            let session = pool.CreateCaptureSession(&item)?;
            // Older versions of Windows lack some of these and record all the same.
            if let Ok(asked) =
                GraphicsCaptureAccess::RequestAccessAsync(GraphicsCaptureAccessKind::Borderless)
            {
                let _ = asked.join();
            }
            let _ = session.SetIsBorderRequired(false);
            let _ = session.SetIsCursorCaptureEnabled(false);
            // Not all pictures of a fast screen; `Pace` picks from what is left.
            let _ = session.SetMinUpdateInterval(TimeSpan::from(Duration::from_millis(10)));
            let signal = Arc::new(Signal(CreateEventW(None, false, false, None)?));
            let (converter, encoder) = (
                Converter::new(&device, &context, from, to)?,
                Encoder::new(&card, &device, to)?,
            );
            // Kept by the handler too, so that a late picture never sets a closed signal.
            let set = signal.clone();
            let arrived = pool.FrameArrived(&TypedEventHandler::new(move |_, _| {
                set.set();
                Ok(())
            }))?;
            let camera = Self {
                window: size_now,
                session,
                pool,
                arrived,
                converter,
                encoder,
                pace: Pace::default(),
                pictures: Pictures::new(length, folder),
                signal,
            };
            camera.session.StartCapture()?;
            Ok(camera)
        }
    }

    /// Waits a moment for the next picture and hands it on.
    pub fn look(&mut self) -> Result<Look> {
        // SAFETY: the signal lives as long as this.
        unsafe { WaitForSingleObject(self.signal.0, 4) };
        self.encoder.take(&mut self.pictures)?;
        let mut newest: Option<Direct3D11CaptureFrame> = None;
        while let Ok(frame) = self.pool.TryGetNextFrame() {
            newest = Some(frame);
        }
        let Some(frame) = newest else {
            return Ok(Look::Fine);
        };
        if frame.ContentSize()? != self.window {
            return Ok(Look::Changed);
        }
        let time = frame.SystemRelativeTime()?.Duration;
        if self.encoder.wants == 0 || !self.pace.lets(time) {
            return Ok(Look::Fine);
        }
        let surface: IDirect3DDxgiInterfaceAccess = frame.Surface()?.cast()?;
        // SAFETY: the frame, which owns the texture, lives until it is converted.
        let picture: ID3D11Texture2D = unsafe { surface.GetInterface()? };
        let ready = self.converter.convert(&picture)?;
        self.encoder.give(&ready, time)?;
        Ok(Look::Fine)
    }

    pub fn size(&self) -> (u32, u32) {
        self.encoder.size
    }

    pub fn header(&self) -> Vec<u8> {
        self.encoder.header()
    }
}

impl Drop for Camera {
    fn drop(&mut self) {
        let _ = self.pool.RemoveFrameArrived(self.arrived);
        let _ = self.session.Close();
        let _ = self.pool.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recorder::Media;

    /// A clip can only begin and be cut at a whole picture. Shows nothing on the screen.
    #[test]
    #[ignore = "needs a PC with two graphics cards"]
    fn the_encoder_gives_a_whole_picture_every_second() -> Result<()> {
        const SECONDS: i64 = 6;
        let _media = Media::start()?;
        let card = screen_card(None)?;
        let size = (1280, 720);
        let mut pictures = Pictures::new(SECONDS * 2 * SECOND, Path::new("."));
        // SAFETY: every pointer is to a local, and all objects are of the device made here.
        unsafe {
            let (mut device, mut context, mut picture) = (None, None, None);
            D3D11CreateDevice(
                &card,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_VIDEO_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let (device, context) = (device.context("device")?, context.context("context")?);
            let _ = device
                .cast::<ID3D11Multithread>()?
                .SetMultithreadProtected(true);
            let about = D3D11_TEXTURE2D_DESC {
                Width: size.0,
                Height: size.1,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_NV12,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                ..Default::default()
            };
            device.CreateTexture2D(&about, None, Some(&mut picture))?;
            let picture = picture.context("texture")?;
            let mut encoder = Encoder::new(&card, &device, size)?;
            drop(context);
            let (began, mut given) = (std::time::Instant::now(), 0);
            while given < SECONDS * i64::from(PICTURES_A_SECOND) {
                ensure!(began.elapsed().as_secs() < 30, "the encoder stopped");
                encoder.take(&mut pictures)?;
                if encoder.wants > 0 {
                    encoder.give(&picture, given * SECOND / i64::from(PICTURES_A_SECOND))?;
                    given += 1;
                } else {
                    std::thread::sleep(Duration::from_millis(1));
                }
            }
            std::thread::sleep(Duration::from_millis(300));
            encoder.take(&mut pictures)?;
        }
        let whole: Vec<f64> = (pictures.clip().iter())
            .filter(|p| p.whole)
            .map(|p| p.time as f64 / SECOND as f64)
            .collect();
        println!("{whole:?} of {}", pictures.clip().len());
        assert!(whole.windows(2).all(|two| two[1] - two[0] <= 1.05));
        assert!(whole.len() as i64 >= SECONDS - 1);
        Ok(())
    }
}
