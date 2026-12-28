use std::fs;
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use gpui_kit::App;

use super::second_ringer::SecondRinger;
use super::{custom_sound, platform};

pub const TEAMS_SOUND_BASE_URL: &str = chatsvc::teams_cdn::SOUND_BASE_URL;
const SOUND_DIRECTORY: &str = "sounds";
const PARTIAL_SUFFIX: &str = ".partial";
static NEXT_PARTIAL: AtomicU64 = AtomicU64::new(0);

pub fn cache_directory() -> Option<PathBuf> {
    store::account::process()
        .dirs()
        .map(|directories| directories.cache_dir().join(SOUND_DIRECTORY))
}

pub fn is_mp3(bytes: &[u8]) -> bool {
    bytes.starts_with(b"ID3") || matches!(bytes, [0xFF, second, ..] if second & 0xE0 == 0xE0)
}

pub fn read_cached(directory: &Path, file_name: &str) -> Option<Vec<u8>> {
    fs::read(directory.join(file_name))
        .ok()
        .filter(|bytes| is_mp3(bytes))
}

pub fn write_cached(directory: &Path, file_name: &str, bytes: &[u8]) -> io::Result<()> {
    fs::create_dir_all(directory)?;
    // Loads of the same sound can finish together. Unique names and create_new
    // keep concurrent writers and stale partial files from sharing a path.
    let (partial, mut file) = loop {
        let sequence = NEXT_PARTIAL.fetch_add(1, Ordering::Relaxed);
        let path = directory.join(format!(
            "{file_name}.{}.{sequence}{PARTIAL_SUFFIX}",
            std::process::id()
        ));
        match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(file) => break (path, file),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    };
    if let Err(error) = file.write_all(bytes) {
        drop(file);
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    drop(file);
    if let Err(error) = fs::rename(&partial, directory.join(file_name)) {
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    Ok(())
}

fn load(file_name: &'static str, cx: &App) -> gpui_kit::Task<Option<Vec<u8>>> {
    let client = cx.http_client();
    cx.background_executor().spawn(async move {
        let directory = cache_directory()?;
        if let Some(bytes) = read_cached(&directory, file_name) {
            return Some(bytes);
        }
        use futures_util::AsyncReadExt as _;
        let url = format!("{TEAMS_SOUND_BASE_URL}{file_name}");
        let mut response = client.get(&url, ().into(), true).await.ok()?;
        let mut body = Vec::new();
        response.body_mut().read_to_end(&mut body).await.ok()?;
        if !response.status().is_success() || !is_mp3(&body) {
            log::warn!(
                "teams sound {file_name} not loaded: status {}",
                response.status()
            );
            return None;
        }
        if let Err(error) = write_cached(&directory, file_name, &body) {
            log::warn!("teams sound {file_name} not cached: {error}");
        }
        Some(body)
    })
}

pub fn prefetch(file_names: &[&'static str], cx: &App) {
    for file_name in file_names {
        load(file_name, cx).detach();
    }
}

/// Plays a Teams sound from the cache, downloading it first. Stays silent when the
/// sound cannot be loaded.
pub fn play(file_name: &'static str, cx: &App) {
    let loading = load(file_name, cx);
    cx.background_executor()
        .spawn(async move {
            if let Some(bytes) = loading.await {
                platform::play_mp3(bytes);
            }
        })
        .detach();
}

pub struct SoundHandle {
    stop: Arc<AtomicBool>,
}

impl SoundHandle {
    /// The player keeps its share of the flag until the sound ends or fails.
    pub fn is_playing(&self) -> bool {
        Arc::strong_count(&self.stop) > 1
    }
}

impl Drop for SoundHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

pub fn start(file_name: &'static str, looped: bool, cx: &App) -> SoundHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let loading = load(file_name, cx);
    cx.background_executor()
        .spawn(async move {
            if let Some(bytes) = loading.await
                && !flag.load(Ordering::SeqCst)
            {
                platform::play_mp3_until(bytes, looped, flag);
            }
        })
        .detach();
    SoundHandle { stop }
}

/// Plays a sound file the user picked. When the copy cannot be read the Teams sound
/// `fallback` plays instead. `limit` stops a long file after that time; dropping the
/// handle stops it at once. A ringtone also plays on the second device, if there is one.
pub fn start_file(
    path: PathBuf,
    looped: bool,
    limit: Option<Duration>,
    fallback: &'static str,
    second_ringer: Option<SecondRinger>,
    cx: &App,
) -> SoundHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let executor = cx.background_executor().clone();
    if let Some(limit) = limit {
        let flag = stop.clone();
        let timer = executor.timer(limit);
        executor
            .spawn(async move {
                timer.await;
                flag.store(true, Ordering::SeqCst);
            })
            .detach();
    }
    let fallback_loading = load(fallback, cx);
    let flag = stop.clone();
    executor
        .spawn(async move {
            let bytes = match custom_sound::read(&path) {
                Some(bytes) => Some(bytes),
                None => {
                    log::warn!(
                        "custom sound {} not readable, Teams sound used",
                        path.display()
                    );
                    fallback_loading.await
                }
            };
            if let Some(bytes) = bytes
                && !flag.load(Ordering::SeqCst)
            {
                if let Some(ringer) = second_ringer {
                    platform::play_second_ring(bytes.clone(), ringer, flag.clone());
                }
                platform::play_mp3_until(bytes, looped, flag);
            }
        })
        .detach();
    SoundHandle { stop }
}

/// Rings until the handle drops, on the call output and on the second device if there is one.
pub fn start_ring(
    file_name: &'static str,
    second_ringer: Option<SecondRinger>,
    cx: &App,
) -> SoundHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let loading = load(file_name, cx);
    cx.background_executor()
        .spawn(async move {
            let Some(bytes) = loading.await else { return };
            if flag.load(Ordering::SeqCst) {
                return;
            }
            if let Some(ringer) = second_ringer {
                platform::play_second_ring(bytes.clone(), ringer, flag.clone());
            }
            platform::play_mp3_until(bytes, true, flag);
        })
        .detach();
    SoundHandle { stop }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_plays_until_the_player_lets_go() {
        let stop = Arc::new(AtomicBool::new(false));
        let player = stop.clone();
        let handle = SoundHandle { stop };
        assert!(handle.is_playing());
        drop(player);
        assert!(!handle.is_playing());
    }

    #[test]
    fn mp3_files_start_with_a_tag_or_a_frame_sync() {
        assert!(is_mp3(b"ID3\x04\x00"));
        assert!(is_mp3(&[0xFF, 0xFB, 0x90]));
        assert!(!is_mp3(b"<?xml version"));
        assert!(!is_mp3(&[]));
    }

    #[test]
    fn a_cached_sound_round_trips_and_junk_is_ignored() {
        let directory = tempfile::tempdir().unwrap();
        let sounds = directory.path().join("sounds");
        write_cached(&sounds, "end.mp3", b"ID3 tone").unwrap();
        assert_eq!(
            read_cached(&sounds, "end.mp3").as_deref(),
            Some(&b"ID3 tone"[..])
        );
        assert!(!sounds.join("end.mp3.partial").exists());
        write_cached(&sounds, "junk.mp3", b"<Error/>").unwrap();
        assert_eq!(read_cached(&sounds, "junk.mp3"), None);
        assert_eq!(read_cached(&sounds, "missing.mp3"), None);
    }

    #[test]
    fn a_cache_write_does_not_touch_another_writers_partial_file() {
        let directory = tempfile::tempdir().unwrap();
        let sounds = directory.path().join("sounds");
        let shared_partial = sounds.join("end.mp3.partial");
        std::fs::create_dir_all(&shared_partial).unwrap();

        write_cached(&sounds, "end.mp3", b"ID3 tone").unwrap();

        assert_eq!(
            read_cached(&sounds, "end.mp3").as_deref(),
            Some(&b"ID3 tone"[..])
        );
        assert!(shared_partial.is_dir());
    }

    #[test]
    fn concurrent_cache_writes_publish_one_complete_sound() {
        let directory = tempfile::tempdir().unwrap();
        let sounds = directory.path().join("sounds");
        let payloads: Vec<Vec<u8>> = (0..4)
            .map(|index| {
                let mut bytes = b"ID3\x04\x00".to_vec();
                bytes.extend(vec![index as u8; 32 * 1024 + index as usize]);
                bytes
            })
            .collect();
        let barrier = std::sync::Barrier::new(payloads.len());

        std::thread::scope(|scope| {
            for payload in &payloads {
                let barrier = &barrier;
                let sounds = &sounds;
                scope.spawn(move || {
                    barrier.wait();
                    write_cached(sounds, "end.mp3", payload).unwrap();
                });
            }
        });

        let cached = read_cached(&sounds, "end.mp3").unwrap();
        assert!(payloads.contains(&cached));
        assert_eq!(std::fs::read_dir(&sounds).unwrap().count(), 1);
    }
}
