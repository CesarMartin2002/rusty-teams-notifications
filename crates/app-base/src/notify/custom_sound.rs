//! Sound files the user picks for message and call alerts.
//!
//! A picked file is checked (format, size, that it decodes) and copied into the account's
//! local data folder under a name taken from its content, so the original can be moved or
//! deleted later. Everything stays on this computer: nothing is uploaded to Teams.

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// Bigger files are refused: every alert reads the whole file into memory.
pub const MAX_BYTES: u64 = 20 * 1024 * 1024;
/// The formats the bundled decoders read (rodio features mp3, wav, flac, vorbis and mp4).
pub const EXTENSIONS: [&str; 7] = ["mp3", "wav", "flac", "ogg", "oga", "aac", "m4a"];
const DIRECTORY: &str = "custom-sounds";
const PARTIAL_SUFFIX: &str = ".partial";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    Format,
    TooLarge,
    Unreadable(String),
    Undecodable,
    NoFolder,
    Write(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Imported {
    /// The copy the app plays.
    pub file: PathBuf,
    /// The original file name, shown in settings.
    pub label: String,
}

pub fn directory() -> Option<PathBuf> {
    store::account::process()
        .data_local_dir()
        .map(|directory| directory.join(DIRECTORY))
}

pub fn supported_extension(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    EXTENSIONS
        .contains(&extension.as_str())
        .then_some(extension)
}

/// True when the bytes open as audio and give at least one sample.
pub fn decodes(bytes: &[u8]) -> bool {
    match rodio::Decoder::try_from(Cursor::new(bytes.to_vec())) {
        Ok(mut decoder) => decoder.next().is_some(),
        Err(_) => false,
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

pub fn import(source: &Path, directory: &Path) -> Result<Imported, ImportError> {
    let extension = supported_extension(source).ok_or(ImportError::Format)?;
    let size = fs::metadata(source)
        .map_err(|error| ImportError::Unreadable(error.to_string()))?
        .len();
    if size > MAX_BYTES {
        return Err(ImportError::TooLarge);
    }
    let bytes = fs::read(source).map_err(|error| ImportError::Unreadable(error.to_string()))?;
    if bytes.is_empty() || !decodes(&bytes) {
        return Err(ImportError::Undecodable);
    }
    let name = format!("{}.{extension}", hex(&Sha256::digest(&bytes)[..12]));
    let file = directory.join(&name);
    if fs::read(&file).ok().as_deref() != Some(bytes.as_slice()) {
        fs::create_dir_all(directory).map_err(|error| ImportError::Write(error.to_string()))?;
        let partial = directory.join(format!("{name}{PARTIAL_SUFFIX}"));
        fs::write(&partial, &bytes)
            .and_then(|()| fs::rename(&partial, &file))
            .map_err(|error| ImportError::Write(error.to_string()))?;
    }
    let label = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or(name);
    Ok(Imported { file, label })
}

/// The copy's bytes, or None when it is gone, empty or too big.
pub fn read(path: &Path) -> Option<Vec<u8>> {
    let size = fs::metadata(path).ok()?.len();
    if size == 0 || size > MAX_BYTES {
        return None;
    }
    fs::read(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A valid 16-bit mono WAV file of `frames` silent samples.
    fn wav(frames: u32) -> Vec<u8> {
        let data = frames * 2;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36 + data).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&8000u32.to_le_bytes());
        bytes.extend_from_slice(&16000u32.to_le_bytes());
        bytes.extend_from_slice(&2u16.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data.to_le_bytes());
        bytes.resize(bytes.len() + data as usize, 0);
        bytes
    }

    #[test]
    fn only_known_audio_extensions_are_accepted() {
        assert_eq!(
            supported_extension(Path::new("tono.MP3")).as_deref(),
            Some("mp3")
        );
        assert_eq!(
            supported_extension(Path::new("a/b/llamada.flac")).as_deref(),
            Some("flac")
        );
        assert_eq!(supported_extension(Path::new("programa.exe")), None);
        assert_eq!(supported_extension(Path::new("sin_extension")), None);
    }

    #[test]
    fn a_wav_file_is_copied_under_a_content_name_and_keeps_its_label() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("Mi tono.wav");
        fs::write(&source, wav(800)).unwrap();
        let target = folder.path().join("store");
        let imported = import(&source, &target).unwrap();
        assert_eq!(imported.label, "Mi tono.wav");
        assert!(imported.file.starts_with(&target));
        assert_eq!(read(&imported.file), Some(wav(800)));
        let again = import(&source, &target).unwrap();
        assert_eq!(again.file, imported.file);
        assert!(
            !target
                .join(format!(
                    "{}.partial",
                    imported.file.file_name().unwrap().to_string_lossy()
                ))
                .exists()
        );
    }

    #[test]
    fn junk_and_unknown_formats_are_refused() {
        let folder = tempfile::tempdir().unwrap();
        let junk = folder.path().join("falso.mp3");
        fs::write(&junk, b"esto no es audio").unwrap();
        assert_eq!(
            import(&junk, folder.path()).unwrap_err(),
            ImportError::Undecodable
        );
        let text = folder.path().join("nota.txt");
        fs::write(&text, wav(10)).unwrap();
        assert_eq!(
            import(&text, folder.path()).unwrap_err(),
            ImportError::Format
        );
        let missing = folder.path().join("no-existe.ogg");
        assert!(matches!(
            import(&missing, folder.path()),
            Err(ImportError::Unreadable(_))
        ));
    }

    #[test]
    fn a_missing_copy_reads_as_none() {
        assert_eq!(read(Path::new("/no/existe/tono.mp3")), None);
    }
}
