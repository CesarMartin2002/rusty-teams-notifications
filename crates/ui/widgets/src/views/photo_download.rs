//! Saves a person's or a group's picture at the largest size Teams keeps.
//!
//! Work accounts ask Microsoft Graph for the original photo (a group chat: its uploaded picture;
//! a team: its photo). When that is not possible (personal accounts, no photo at full size) the
//! picture already shown in the app is saved instead.

use gpui_kit::*;

use crate::app_state::AppState;
use crate::downloads;
use crate::runtime;

/// The file extension for an image content type; JPEG when it is unknown.
pub fn extension_for(content_type: &str, bytes: &[u8]) -> &'static str {
    let content_type = content_type.to_ascii_lowercase();
    if content_type.contains("png") || bytes.starts_with(b"\x89PNG") {
        "png"
    } else if content_type.contains("gif") || bytes.starts_with(b"GIF8") {
        "gif"
    } else if content_type.contains("webp")
        || (bytes.len() > 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP")
    {
        "webp"
    } else {
        "jpg"
    }
}

/// A file name from a display name: no characters that a file system refuses.
pub fn file_stem(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || matches!(character, ' ' | '-' | '_' | '.') {
                character
            } else {
                ' '
            }
        })
        .collect();
    let cleaned = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = cleaned.trim_matches('.').trim();
    if cleaned.is_empty() {
        "foto".to_owned()
    } else {
        cleaned.chars().take(80).collect()
    }
}

/// `key` is the avatar key: a user id, `team:<id>` or `chat-picture:<url>`.
pub fn download_photo(app: Entity<AppState>, key: String, name: String, cx: &mut App) {
    let (engine, store) = {
        let state = app.read(cx);
        (state.engine.clone(), state.store.clone())
    };
    cx.spawn(async move |cx| {
        let full = match engine {
            Some(engine) => {
                let key = key.clone();
                match runtime::spawn(async move { engine.full_avatar(&key).await }).await {
                    Ok(Ok(Some(photo))) if !photo.bytes.is_empty() => {
                        Some((photo.bytes, photo.content_type))
                    }
                    Ok(Err(error)) => {
                        log::warn!("full size picture not fetched: {error}");
                        None
                    }
                    _ => None,
                }
            }
            None => None,
        };
        let picture = full.or_else(|| {
            store
                .avatar(&key)
                .ok()
                .flatten()
                .and_then(|record| Some((record.bytes?, record.content_type)))
        });
        let Some((bytes, content_type)) = picture else {
            log::warn!("no picture to save for this avatar");
            return;
        };
        let file_name = format!(
            "{}.{}",
            file_stem(&name),
            extension_for(&content_type, &bytes)
        );
        let receiver = cx.update(|cx| {
            cx.prompt_for_new_path(&downloads::downloads_directory(), Some(&file_name))
        });
        if let Ok(Ok(Some(target))) = receiver.await
            && let Err(error) = std::fs::write(&target, &bytes)
        {
            log::warn!("picture not saved to {}: {error}", target.display());
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::{extension_for, file_stem};

    #[test]
    fn the_extension_follows_the_content_type_or_the_bytes() {
        assert_eq!(extension_for("image/png", b""), "png");
        assert_eq!(extension_for("", b"\x89PNG\r\n"), "png");
        assert_eq!(extension_for("image/jpeg", b""), "jpg");
        assert_eq!(extension_for("", b"GIF89a"), "gif");
        assert_eq!(extension_for("application/octet-stream", b"???"), "jpg");
    }

    #[test]
    fn names_lose_characters_a_file_system_refuses() {
        assert_eq!(file_stem("Ana / García: «QA»"), "Ana García QA");
        assert_eq!(file_stem("..."), "foto");
        assert_eq!(file_stem("  "), "foto");
        assert_eq!(file_stem("Equipo_Ventas-2026"), "Equipo_Ventas-2026");
    }
}
