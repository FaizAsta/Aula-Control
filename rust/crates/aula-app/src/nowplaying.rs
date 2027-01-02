//! The current song's cover, from the Windows media session.
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

/// Runs while it lives; `rx` gets a message each time `file` holds a new cover.
pub struct Watch {
    /// Dropping this ends the thread.
    _stop: Sender<()>,
    pub rx: Receiver<()>,
    pub file: PathBuf,
    pub pending: bool,
}

impl Watch {
    pub fn start() -> std::io::Result<Self> {
        if cfg!(not(windows)) {
            return Err(std::io::Error::other("the song cover needs Windows."));
        }
        let file = std::env::temp_dir().join("aula-cover.img");
        let target = file.clone();
        let (stop, stopped) = channel();
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("song-cover".to_owned())
            .spawn(move || watch(&target, &stopped, &tx))?;
        Ok(Self { _stop: stop, rx, file, pending: false })
    }
}

#[cfg(not(windows))]
fn watch(_file: &Path, _stopped: &Receiver<()>, _tx: &Sender<()>) {}

#[cfg(windows)]
fn watch(file: &Path, stopped: &Receiver<()>, tx: &Sender<()>) {
    use std::sync::mpsc::RecvTimeoutError;
    use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;

    let Ok(manager) = Manager::RequestAsync().and_then(|op| op.join()) else {
        return;
    };
    let mut last = String::new();
    loop {
        // An error here means nothing is playing or there is no cover yet: look again later.
        if let Ok(Some((song, bytes))) = new_cover(&manager, &last)
            && std::fs::write(file, bytes).is_ok()
        {
            last = song;
            if tx.send(()).is_err() {
                return;
            }
        }
        let wait = stopped.recv_timeout(std::time::Duration::from_secs(2));
        if wait != Err(RecvTimeoutError::Timeout) {
            return;
        }
    }
}

/// The current song and its cover, or `None` while there is nothing new.
#[cfg(windows)]
fn new_cover(
    manager: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager,
    last: &str,
) -> windows::core::Result<Option<(String, Vec<u8>)>> {
    use windows::Storage::Streams::{Buffer, DataReader, IInputStream, IRandomAccessStream, InputStreamOptions};
    use windows::core::Interface;

    let song = manager.GetCurrentSession()?.TryGetMediaPropertiesAsync()?.join()?;
    let key = format!("{}|{}", song.Title()?, song.Artist()?);
    if key == last {
        return Ok(None);
    }
    let stream = song.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = stream.cast::<IRandomAccessStream>()?.Size()?;
    if size > 32 << 20 {
        return Ok(None);
    }
    let input: IInputStream = stream.cast()?;
    let mut bytes = Vec::new();
    while (bytes.len() as u64) < size {
        let want = (size - bytes.len() as u64) as u32;
        let chunk = input
            .ReadAsync(&Buffer::Create(want)?, want, InputStreamOptions::None)?
            .join()?;
        let mut part = vec![0; chunk.Length()? as usize];
        if part.is_empty() {
            break;
        }
        DataReader::FromBuffer(&chunk)?.ReadBytes(&mut part)?;
        bytes.append(&mut part);
    }
    Ok((bytes.len() > 100).then_some((key, bytes)))
}
