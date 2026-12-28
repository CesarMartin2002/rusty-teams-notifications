//! Picks the picture behind the messages, for one chat or for all of them.

use gpui_kit::*;

use crate::active_appearance;
use crate::app_state::AppState;
use crate::i18n::{tr, tr_with};
use crate::personalization::{self, BackgroundError, ChatBackground, Personalization};

/// Where a picked picture goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundTarget {
    AllChats,
    Chat { chat_id: String, name: String },
}

fn error_text(error: &BackgroundError) -> String {
    match error {
        BackgroundError::Format => tr_with(
            "personalization.background.error_format",
            &[(
                "formats",
                &personalization::BACKGROUND_EXTENSIONS.join(", "),
            )],
        ),
        BackgroundError::TooLarge => tr_with(
            "personalization.background.error_size",
            &[(
                "size",
                &(personalization::MAX_BACKGROUND_BYTES / (1024 * 1024)).to_string(),
            )],
        ),
        BackgroundError::NotAPicture => tr("personalization.background.error_picture"),
        BackgroundError::NoFolder => tr("personalization.background.error_folder"),
        BackgroundError::Unreadable(detail) | BackgroundError::Write(detail) => {
            tr_with("personalization.background.error_io", &[("detail", detail)])
        }
    }
}

fn update(app: &Entity<AppState>, cx: &mut App, change: impl FnOnce(&mut Personalization)) {
    let store = app.read(cx).store.clone();
    active_appearance::update_personalization(&store, cx, change);
}

/// Asks for a picture and puts it behind the chosen chat(s). Errors show as a notice.
pub fn pick_background(app: Entity<AppState>, target: BackgroundTarget, cx: &mut App) {
    let receiver = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    });
    cx.spawn(async move |cx| {
        let Ok(Ok(Some(paths))) = receiver.await else {
            return;
        };
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        let imported = cx
            .background_spawn(async move {
                let directory =
                    personalization::backgrounds_directory().ok_or(BackgroundError::NoFolder)?;
                personalization::import_background(&path, &directory)
            })
            .await;
        cx.update(|cx| match imported {
            Ok(background) => update(&app, cx, move |settings| match target {
                BackgroundTarget::AllChats => {
                    let dim = settings
                        .chat_background
                        .as_ref()
                        .map_or(background.dim, |old| old.dim);
                    let fit = settings
                        .chat_background
                        .as_ref()
                        .map_or(background.fit, |old| old.fit);
                    settings.chat_background = Some(ChatBackground {
                        dim,
                        fit,
                        ..background
                    });
                }
                BackgroundTarget::Chat { chat_id, name } => {
                    settings.set_chat_background(&chat_id, &name, Some(background))
                }
            }),
            Err(error) => {
                log::warn!("chat background not imported: {error:?}");
                app.update(cx, |state, cx| {
                    state.raise_notice(error_text(&error), None, cx)
                });
            }
        });
    })
    .detach();
}

pub fn clear_chat_background(app: &Entity<AppState>, chat_id: &str, cx: &mut App) {
    let chat_id = chat_id.to_owned();
    update(app, cx, move |settings| {
        settings.set_chat_background(&chat_id, "", None)
    });
}

pub fn has_chat_background(chat_id: &str) -> bool {
    personalization::current()
        .chat_backgrounds
        .iter()
        .any(|entry| entry.chat_id == chat_id)
}
