//! Cuts the beginning and the end off a clip. The pictures and the sound are copied as they are,
//! so that this is quick and loses nothing. A cut can only begin at a whole picture.
use crate::{recorder::Media, ring::SECOND};
use anyhow::{Context, Result, ensure};
use bohca_core::t;
use std::{fs, path::Path};
use windows::{
    Win32::{
        Media::MediaFoundation::*,
        System::Com::StructuredStorage::{PROPVARIANT, PropVariantToInt64},
    },
    core::{GUID, HSTRING},
};

const VIDEO: u32 = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
const SOUND: u32 = MF_SOURCE_READER_FIRST_AUDIO_STREAM.0 as u32;
const ALL: u32 = MF_SOURCE_READER_ALL_STREAMS.0 as u32;
const WHOLE_FILE: u32 = MF_SOURCE_READER_MEDIASOURCE.0 as u32;

/// A picture of the clip, four bytes for each point: blue, green, red and nothing.
#[derive(Clone, Debug)]
pub struct Still {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

/// # Safety
/// Media Foundation has to run.
unsafe fn open(path: &Path, decodes: bool) -> Result<IMFSourceReader> {
    // SAFETY: plain calls on objects made here.
    unsafe {
        let mut wishes = None;
        MFCreateAttributes(&mut wishes, 1)?;
        let wishes = wishes.context("attributes")?;
        if decodes {
            wishes.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
        }
        let reader = MFCreateSourceReaderFromURL(&HSTRING::from(path), &wishes)
            .with_context(|| t!("gallery.could_not_open", path = path.display()))?;
        reader.SetStreamSelection(ALL, false)?;
        Ok(reader)
    }
}

/// # Safety
/// As with `open`.
unsafe fn length_of(reader: &IMFSourceReader) -> Result<i64> {
    // SAFETY: the answer is a number that is copied out.
    unsafe {
        let told = reader.GetPresentationAttribute(WHOLE_FILE, &MF_PD_DURATION)?;
        Ok(PropVariantToInt64(&told)?)
    }
}

/// # Safety
/// As with `open`.
unsafe fn go_to(reader: &IMFSourceReader, time: i64) -> Result<()> {
    // SAFETY: both pointers are to locals.
    unsafe { Ok(reader.SetCurrentPosition(&GUID::zeroed(), &PROPVARIANT::from(time.max(0)))?) }
}

enum Next {
    Sample(i64, IMFSample),
    Nothing,
    End,
}

/// # Safety
/// As with `open`.
unsafe fn next(reader: &IMFSourceReader, stream: u32) -> Result<Next> {
    let (mut flags, mut time, mut sample) = (0, 0, None);
    // SAFETY: every pointer is to a local.
    unsafe {
        reader.ReadSample(
            stream,
            0,
            None,
            Some(&mut flags),
            Some(&mut time),
            Some(&mut sample),
        )?;
    }
    ensure!(
        flags & MF_SOURCE_READERF_ERROR.0 as u32 == 0,
        t!("clips.could_not_be_read")
    );
    Ok(match sample {
        Some(sample) => Next::Sample(time, sample),
        None if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 => Next::End,
        None => Next::Nothing,
    })
}

/// How long a clip is, in milliseconds.
pub fn length(path: &Path) -> Result<u64> {
    let _media = Media::start()?;
    // SAFETY: Media Foundation runs as long as `_media` lives.
    let length = unsafe { length_of(&open(path, false)?)? };
    Ok((length / (SECOND / 1000)).max(0) as u64)
}

/// The pictures at these times, in milliseconds. Where there is none, the last one before.
pub fn stills(path: &Path, times: &[u64], most_width: u32) -> Result<Vec<Still>> {
    let _media = Media::start()?;
    // SAFETY: Media Foundation runs as long as `_media` lives, and a buffer is read within its
    // length while it is locked.
    unsafe {
        let reader = open(path, true)?;
        reader.SetStreamSelection(VIDEO, true)?;
        let kind = MFCreateMediaType()?;
        kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        kind.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32)?;
        reader.SetCurrentMediaType(VIDEO, None, &kind)?;
        let kind = reader.GetCurrentMediaType(VIDEO)?;
        let size = kind.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (width, height) = ((size >> 32) as usize, (size & 0xffff_ffff) as usize);
        ensure!(
            (1..=16_384).contains(&width) && (1..=16_384).contains(&height),
            t!("clips.could_not_be_read")
        );
        let mut all = Vec::new();
        for &time in times {
            let wanted = i64::try_from(time)? * (SECOND / 1000);
            go_to(&reader, wanted)?;
            // It stands at the whole picture before, so those up to the wanted one are skipped.
            let mut found = None;
            loop {
                match next(&reader, VIDEO)? {
                    Next::Sample(at, sample) => {
                        found = Some(sample);
                        if at + SECOND / 120 >= wanted {
                            break;
                        }
                    }
                    Next::Nothing => {}
                    Next::End => break,
                }
            }
            let sample = found.context(t!("clips.could_not_be_read"))?;
            let buffer = sample.ConvertToContiguousBuffer()?;
            let (mut data, mut length) = (std::ptr::null_mut(), 0);
            buffer.Lock(&mut data, None, Some(&mut length))?;
            let bytes = std::slice::from_raw_parts(data, length as usize);
            let stride = kind
                .GetUINT32(&MF_MT_DEFAULT_STRIDE)
                .map_or(0, |s| s as i32);
            let still = shrink(bytes, (width, height), stride < 0, most_width as usize);
            buffer.Unlock()?;
            all.push(still.context(t!("clips.could_not_be_read"))?);
        }
        Ok(all)
    }
}

/// Every few points of a picture, so that it is no wider than wished.
fn shrink(
    data: &[u8],
    (width, height): (usize, usize),
    upside_down: bool,
    most_width: usize,
) -> Option<Still> {
    let row = data.len() / height;
    if row < width * 4 {
        return None;
    }
    let step = width.div_ceil(most_width.max(1)).max(1);
    let (wide, high) = (width / step, height / step);
    let mut bgra = Vec::with_capacity(wide * high * 4);
    for y in 0..high {
        let line = if upside_down {
            height - 1 - y * step
        } else {
            y * step
        };
        for x in 0..wide {
            let at = line * row + x * step * 4;
            bgra.extend_from_slice(&data[at..at + 3]);
            bgra.push(255);
        }
    }
    Some(Still {
        width: wide as u32,
        height: high as u32,
        bgra,
    })
}

/// Writes the part between two times, in milliseconds, as a new file. The clip stays as it is.
/// Returns where the new one begins, as it may be a little earlier than asked.
pub fn cut(path: &Path, (from, to): (u64, u64), target: &Path) -> Result<u64> {
    ensure!(from < to, t!("clips.nothing_left"));
    ensure!(!target.exists(), t!("clips.is_there_already"));
    let part = target.with_extension("mp4.part");
    let _media = Media::start()?;
    // SAFETY: Media Foundation runs as long as `_media` lives.
    let written = unsafe { copy(path, (from, to), &part) }
        .and_then(|begins| Ok(fs::rename(&part, target).map(|()| begins)?));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written
}

/// # Safety
/// As with `open`.
unsafe fn copy(path: &Path, (from, to): (u64, u64), target: &Path) -> Result<u64> {
    let (from, to) = (
        i64::try_from(from)? * (SECOND / 1000),
        i64::try_from(to)? * (SECOND / 1000),
    );
    // SAFETY: plain calls on objects made here.
    unsafe {
        let reader = open(path, false)?;
        let mut wishes = None;
        MFCreateAttributes(&mut wishes, 2)?;
        let wishes = wishes.context("attributes")?;
        wishes.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
        wishes.SetUINT32(&MF_SINK_WRITER_DISABLE_THROTTLING, 1)?;
        let writer = MFCreateSinkWriterFromURL(&HSTRING::from(target), None, &wishes)?;
        // The same kind goes in and out, so nothing is encoded again.
        let mut streams = Vec::new();
        for stream in [VIDEO, SOUND] {
            let Ok(kind) = reader.GetNativeMediaType(stream, 0) else {
                ensure!(stream != VIDEO, t!("clips.could_not_be_read"));
                continue;
            };
            reader.SetStreamSelection(stream, true)?;
            reader.SetCurrentMediaType(stream, None, &kind)?;
            let out = writer.AddStream(&kind)?;
            writer.SetInputMediaType(out, &kind, None)?;
            streams.push((stream, out));
        }
        writer.BeginWriting()?;

        // The pictures first: they tell where the cut begins.
        let to_the_end = length_of(&reader)? <= to;
        let mut begins = None;
        for (stream, out) in streams {
            go_to(&reader, begins.unwrap_or(from))?;
            loop {
                let (time, sample) = match next(&reader, stream)? {
                    Next::Sample(time, sample) => (time, sample),
                    Next::Nothing => continue,
                    Next::End => break,
                };
                if time >= to {
                    break;
                }
                let start = match begins {
                    Some(start) => start,
                    None if stream == VIDEO => {
                        // Some programs put a whole picture only at the beginning.
                        let all = time < SECOND / 10 && to_the_end;
                        ensure!(!all || from < SECOND, t!("clips.cannot_begin_there"));
                        *begins.insert(time)
                    }
                    None => break,
                };
                if time < start {
                    continue;
                }
                sample.SetSampleTime(time - start)?;
                if let Ok(decoded) = sample.GetUINT64(&MFSampleExtension_DecodeTimestamp) {
                    let moved = (decoded as i64 - start).max(0);
                    sample.SetUINT64(&MFSampleExtension_DecodeTimestamp, moved as u64)?;
                }
                writer.WriteSample(out, &sample)?;
            }
        }
        let begins = begins.context(t!("clips.nothing_left"))?;
        writer.Finalize()?;
        Ok((begins / (SECOND / 1000)).max(0) as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::picture::pair;

    const RATE: i64 = 30;

    /// Three seconds that get brighter, with a whole picture at least this often. Made with the
    /// encoder that every Windows has.
    fn example(path: &Path, whole_every: i64) -> Result<()> {
        let _media = Media::start()?;
        let (width, height) = (320_u32, 240_u32);
        // SAFETY: plain calls on objects made here; the buffer is as long as what is copied.
        unsafe {
            let kind = |subtype: &GUID| -> Result<IMFMediaType> {
                let kind = MFCreateMediaType()?;
                kind.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                kind.SetGUID(&MF_MT_SUBTYPE, subtype)?;
                kind.SetUINT64(&MF_MT_FRAME_SIZE, pair(width, height))?;
                kind.SetUINT64(&MF_MT_FRAME_RATE, pair(RATE as u32, 1))?;
                kind.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                Ok(kind)
            };
            let writer = MFCreateSinkWriterFromURL(&HSTRING::from(path), None, None)?;
            let out = kind(&MFVideoFormat_H264)?;
            out.SetUINT32(&MF_MT_AVG_BITRATE, 800_000)?;
            let stream = writer.AddStream(&out)?;
            let mut wishes = None;
            MFCreateAttributes(&mut wishes, 1)?;
            let wishes = wishes.context("attributes")?;
            wishes.SetUINT32(&CODECAPI_AVEncMPVGOPSize, u32::try_from(whole_every)?)?;
            writer.SetInputMediaType(stream, &kind(&MFVideoFormat_RGB32)?, &wishes)?;
            writer.BeginWriting()?;
            for n in 0..RATE * 3 {
                let data = vec![(n * 2) as u8 + 20; (width * height * 4) as usize];
                let buffer = MFCreateMemoryBuffer(data.len() as u32)?;
                let mut to = std::ptr::null_mut();
                buffer.Lock(&mut to, None, None)?;
                std::ptr::copy_nonoverlapping(data.as_ptr(), to, data.len());
                buffer.Unlock()?;
                buffer.SetCurrentLength(data.len() as u32)?;
                let sample = MFCreateSample()?;
                sample.AddBuffer(&buffer)?;
                sample.SetSampleTime(n * SECOND / RATE)?;
                sample.SetSampleDuration(SECOND / RATE)?;
                writer.WriteSample(stream, &sample)?;
            }
            writer.Finalize()?;
        }
        Ok(())
    }

    #[test]
    fn a_cut_holds_the_part_between_and_leaves_the_clip_alone() -> Result<()> {
        let folder = std::env::temp_dir().join(format!("bohca-cut-{}", std::process::id()));
        fs::create_dir_all(&folder)?;
        let tried = (|| {
            let (clip, part) = (folder.join("clip.mp4"), folder.join("part.mp4"));
            example(&clip, RATE / 2)?;
            let size = fs::metadata(&clip)?.len();
            assert!((2_900..=3_100).contains(&length(&clip)?));

            let begins = cut(&clip, (1_200, 2_200), &part)?;
            assert!((700..=1_200).contains(&begins), "{begins}");
            let long = length(&part)?;
            let expected = 2_200 - begins;
            assert!(long.abs_diff(expected) < 80, "{long} instead of {expected}");
            assert_eq!(fs::metadata(&clip)?.len(), size);

            // It shows what the clip showed there.
            let bright = |path: &Path, at| -> Result<u8> {
                let stills = stills(path, &[at], 160)?;
                let still = stills.first().context("no picture")?;
                assert_eq!((still.width, still.height), (160, 120));
                Ok(still.bgra[0])
            };
            let (before, after) = (bright(&clip, begins + 500)?, bright(&part, 500)?);
            assert!(before.abs_diff(after) <= 6, "{before} {after}");
            assert!(bright(&clip, 2_500)? > bright(&clip, 200)?);

            assert!(cut(&clip, (1_000, 1_000), &folder.join("x.mp4")).is_err());
            assert!(cut(&clip, (0, 1_000), &part).is_err());

            // One with a whole picture only at its beginning is not copied and called cut.
            let (clip, part) = (folder.join("sparse.mp4"), folder.join("sparse part.mp4"));
            example(&clip, RATE * 10)?;
            assert!(cut(&clip, (1_500, 3_000), &part).is_err());
            assert!(!part.exists());
            assert_eq!(cut(&clip, (1_500, 2_000), &part)?, 0);
            assert!(length(&part)?.abs_diff(2_000) < 80);
            Ok(())
        })();
        fs::remove_dir_all(&folder)?;
        tried
    }
}
