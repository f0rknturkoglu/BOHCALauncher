//! Writes a clip as an MP4 file, with the pictures as they are and the sound as AAC.
use crate::{
    picture::video_type,
    ring::{Picture, SECOND, SOUND_FRAME, SOUND_RATE, Sound, lay, times},
};
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use std::{fs, path::Path};
use windows::{Win32::Media::MediaFoundation::*, core::HSTRING};

/// What was in memory when the key was pressed.
pub struct Clip {
    pub size: (u32, u32),
    pub header: Vec<u8>,
    pub pictures: Vec<Picture>,
    pub sounds: Vec<Sound>,
    pub ends: i64,
    /// How long it shall be.
    pub length: i64,
}

fn sample(data: &[u8], time: i64, lasts: i64) -> Result<IMFSample> {
    // SAFETY: the buffer is as long as what is copied into it.
    unsafe {
        let length = u32::try_from(data.len())?;
        let buffer = MFCreateMemoryBuffer(length)?;
        let mut to = std::ptr::null_mut();
        buffer.Lock(&mut to, None, None)?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
        buffer.Unlock()?;
        buffer.SetCurrentLength(length)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(time)?;
        sample.SetSampleDuration(lasts)?;
        Ok(sample)
    }
}

fn sound_type(aac: bool) -> Result<IMFMediaType> {
    // SAFETY: fills an object that was just made.
    unsafe {
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        kind.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
        kind.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, SOUND_RATE)?;
        kind.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
        if aac {
            kind.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
            // 192 kbit, the most that the encoder of Windows offers.
            kind.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24_000)?;
        } else {
            kind.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
            kind.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, SOUND_FRAME as u32)?;
            kind.SetUINT32(
                &MF_MT_AUDIO_AVG_BYTES_PER_SECOND,
                SOUND_RATE * SOUND_FRAME as u32,
            )?;
        }
        Ok(kind)
    }
}

/// Writes beside the final name first, so that nobody ever sees half a clip.
pub fn write(clip: &Clip, path: &Path) -> Result<()> {
    ensure!(!clip.pictures.is_empty(), t!("clips.nothing_yet"));
    fs::create_dir_all(path.parent().context("folder")?)?;
    let part = path.with_extension("mp4.part");
    let written = write_to(clip, &part).and_then(|()| Ok(fs::rename(&part, path)?));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

fn write_to(clip: &Clip, path: &Path) -> Result<()> {
    let (start, shown) = times(&clip.pictures, clip.ends, clip.length);
    let length = clip.ends - start;
    // SAFETY: plain calls on objects made here; Media Foundation runs on this thread.
    unsafe {
        let mut wishes = None;
        MFCreateAttributes(&mut wishes, 2)?;
        let wishes = wishes.context("attributes")?;
        wishes.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        // All of it is there already, so the writer need not wait for its clock.
        wishes.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, &wishes)?;
        let kind = video_type(clip.size, &clip.header)?;
        let video = writer.AddStream(&kind)?;
        writer.SetInputMediaType(video, &kind, None)?;
        let sound = if clip.sounds.is_empty() {
            None
        } else {
            let stream = writer.AddStream(&sound_type(true)?)?;
            writer.SetInputMediaType(stream, &sound_type(false)?, None)?;
            Some((stream, lay(&clip.sounds, start, clip.ends)))
        };
        writer.BeginWriting()?;
        // A quarter of a second of sound at a time, between the pictures it belongs to.
        let piece = SOUND_RATE as usize / 4 * SOUND_FRAME;
        let mut pieces = (sound.iter())
            .flat_map(|(stream, data)| {
                (data.chunks(piece).enumerate())
                    .map(move |(n, data)| (*stream, n as i64 * SECOND / 4, data))
            })
            .peekable();
        let mut give_sound = |until: i64| -> Result<()> {
            while let Some((stream, time, data)) = pieces.next_if(|(_, time, _)| *time <= until) {
                let lasts = (data.len() / SOUND_FRAME) as i64 * SECOND / i64::from(SOUND_RATE);
                writer.WriteSample(stream, &sample(data, time, lasts)?)?;
            }
            Ok(())
        };
        for (n, picture) in clip.pictures.iter().enumerate() {
            give_sound(shown[n])?;
            let until = shown.get(n + 1).copied().unwrap_or(length);
            let lasts = (until - shown[n]).max(SECOND / 1000);
            let sample = sample(&picture.data.read()?, shown[n], lasts)?;
            sample.SetUINT32(&MFSampleExtension_CleanPoint, picture.whole.into())?;
            writer.WriteSample(video, &sample)?;
        }
        give_sound(length)?;
        writer.Finalize()?;
    }
    Ok(())
}
