//! Keeps the pictures of long clips on the disk instead of in memory. They lie in a few files
//! that Windows deletes as soon as nothing uses them any more, even after a crash.
use anyhow::{Context, Result};
use std::{
    borrow::Cow,
    fs::{File, OpenOptions},
    os::windows::fs::{FileExt, OpenOptionsExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_TEMPORARY, FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_DELETE, FILE_SHARE_READ,
};

/// Half a minute of a fast game.
const FILE_SIZE: u64 = 64 * 1024 * 1024;

/// The data of a picture, wherever it is.
#[derive(Clone)]
pub enum Bytes {
    Here(Arc<[u8]>),
    There {
        file: Arc<File>,
        at: u64,
        length: usize,
    },
}

impl Bytes {
    pub fn read(&self) -> Result<Cow<'_, [u8]>> {
        match self {
            Self::Here(data) => Ok(Cow::Borrowed(data)),
            Self::There { file, at, length } => {
                let mut data = vec![0; *length];
                let mut done = 0;
                while done < data.len() {
                    let read = file.seek_read(&mut data[done..], at + done as u64)?;
                    anyhow::ensure!(read > 0, "a clip file ended early");
                    done += read;
                }
                Ok(Cow::Owned(data))
            }
        }
    }
}

/// Writes one file after the other. Each is gone when the last picture in it is.
pub struct Store {
    folder: PathBuf,
    now: Option<(Arc<File>, u64)>,
}

impl Store {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.to_owned(),
            now: None,
        }
    }

    pub fn keep(&mut self, data: &[u8]) -> Result<Bytes> {
        let (file, at) = match self.now.take() {
            Some((file, at)) if at < FILE_SIZE => (file, at),
            _ => (Arc::new(self.begin().context("a file for clips")?), 0),
        };
        // With the place told every time: a clip may be read from this file meanwhile.
        let mut done = 0;
        while done < data.len() {
            let written = file.seek_write(&data[done..], at + done as u64)?;
            anyhow::ensure!(written > 0, "a clip file took nothing");
            done += written;
        }
        self.now = Some((file.clone(), at + data.len() as u64));
        Ok(Bytes::There {
            file,
            at,
            length: data.len(),
        })
    }

    fn begin(&self) -> Result<File> {
        static NUMBER: AtomicU32 = AtomicU32::new(0);
        std::fs::create_dir_all(&self.folder)?;
        let number = NUMBER.fetch_add(1, Ordering::Relaxed);
        let name = format!("recording-{}-{number}.part", std::process::id());
        Ok(OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
            // Windows keeps it in memory for as long as nothing else needs that.
            .attributes(FILE_ATTRIBUTE_TEMPORARY.0)
            .custom_flags(FILE_FLAG_DELETE_ON_CLOSE.0)
            .open(self.folder.join(name))?)
    }
}
