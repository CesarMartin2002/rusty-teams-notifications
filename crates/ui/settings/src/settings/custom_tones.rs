//! Settings > Notifications: sound files for messages and calls, for everyone and per person.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app_state::AppState;
use crate::fuzzy;
use crate::i18n::{tr, tr_with};
use crate::notify::NotificationCenter;
use crate::notify::custom_sound::{self, ImportError};
use crate::notify::custom_tones::{
    CustomTone, GroupTones, PersonTones, ToneKind, normalize_user_id,
};
use crate::runtime;
use crate::theme;
use crate::views::avatar::person_avatar;
use crate::views::settings_rows::{ROW_INSET, caption, control_row, text_button};
use crate::views::widgets::icon;

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(250);
const MIN_REMOTE_QUERY: usize = 2;
const MAX_RESULTS: usize = 6;
const AVATAR_SIZE: f32 = 28.;
const RESULT_HEIGHT: f32 = 40.;
const FIELD_HEIGHT: f32 = 34.;

#[derive(Debug, Clone, PartialEq, Eq)]
struct Candidate {
    user_id: String,
    name: String,
    detail: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Default(ToneKind),
    Person {
        user_id: String,
        name: String,
        kind: ToneKind,
    },
    Group {
        conversation_id: String,
        name: String,
        kind: ToneKind,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GroupCandidate {
    conversation_id: String,
    name: String,
    detail: String,
}

pub struct CustomTonesView {
    app: Entity<AppState>,
    center: Entity<NotificationCenter>,
    managing: bool,
    adding: bool,
    managing_groups: bool,
    adding_group: bool,
    group_search: Entity<InputState>,
    group_query: String,
    search: Entity<InputState>,
    query: String,
    remote: Vec<Candidate>,
    searching: bool,
    generation: u64,
    search_task: Option<Task<()>>,
    importing: bool,
    error: Option<String>,
    _subscriptions: Vec<Subscription>,
}

fn kind_title(kind: ToneKind) -> String {
    tr(match kind {
        ToneKind::Message => "settings.custom_tones.default_message",
        ToneKind::Call => "settings.custom_tones.default_call",
    })
}

fn group_kind_title(kind: ToneKind) -> String {
    tr(match kind {
        ToneKind::Message => "settings.custom_tones.group_message",
        ToneKind::Call => "settings.custom_tones.group_call",
    })
}

fn person_kind_title(kind: ToneKind) -> String {
    tr(match kind {
        ToneKind::Message => "settings.custom_tones.person_message",
        ToneKind::Call => "settings.custom_tones.person_call",
    })
}

fn kind_id(kind: ToneKind) -> &'static str {
    match kind {
        ToneKind::Message => "message",
        ToneKind::Call => "call",
    }
}

fn import_error_text(error: &ImportError) -> String {
    match error {
        ImportError::Format => tr_with(
            "settings.custom_tones.error_format",
            &[("formats", &custom_sound::EXTENSIONS.join(", "))],
        ),
        ImportError::TooLarge => tr_with(
            "settings.custom_tones.error_size",
            &[(
                "size",
                &(custom_sound::MAX_BYTES / (1024 * 1024)).to_string(),
            )],
        ),
        ImportError::Undecodable => tr("settings.custom_tones.error_decode"),
        ImportError::Unreadable(detail) | ImportError::Write(detail) => {
            tr_with("settings.custom_tones.error_io", &[("detail", detail)])
        }
        ImportError::NoFolder => tr("settings.custom_tones.error_folder"),
    }
}

fn candidate_from_user(user: graph::User) -> Option<Candidate> {
    let mail = user.mail.or(user.user_principal_name);
    let name = user.display_name.or_else(|| mail.clone())?;
    let detail = [user.job_title, mail]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    Some(Candidate {
        user_id: user.id,
        name,
        detail,
    })
}

impl CustomTonesView {
    pub fn new(
        app: Entity<AppState>,
        center: Entity<NotificationCenter>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder(tr("settings.custom_tones.search_placeholder"))
        });
        let group_search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(tr("settings.custom_tones.group_search_placeholder"))
        });
        let subscriptions = vec![
            cx.subscribe_in(
                &group_search,
                window,
                |this, input, event: &InputEvent, _, cx| {
                    if matches!(event, InputEvent::Change) {
                        this.group_query = input.read(cx).value().trim().to_owned();
                        cx.notify();
                    }
                },
            ),
            cx.observe(&center, |_, _, cx| cx.notify()),
            cx.observe(&app, |_, _, cx| cx.notify()),
            cx.subscribe_in(&search, window, |this, input, event: &InputEvent, _, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = input.read(cx).value().to_string();
                    this.on_query_changed(query, cx);
                }
            }),
        ];
        CustomTonesView {
            app,
            center,
            managing: false,
            adding: false,
            managing_groups: false,
            adding_group: false,
            group_search,
            group_query: String::new(),
            search,
            query: String::new(),
            remote: Vec::new(),
            searching: false,
            generation: 0,
            search_task: None,
            importing: false,
            error: None,
            _subscriptions: subscriptions,
        }
    }

    fn on_query_changed(&mut self, query: String, cx: &mut Context<Self>) {
        self.query = query.trim().to_owned();
        self.generation += 1;
        self.remote.clear();
        self.searching = false;
        self.search_task = None;
        let engine = {
            let state = self.app.read(cx);
            (!state.mode.demo).then(|| state.engine.clone()).flatten()
        };
        if let Some(engine) = engine
            && self.query.chars().count() >= MIN_REMOTE_QUERY
        {
            self.searching = true;
            let (generation, query) = (self.generation, self.query.clone());
            self.search_task = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SEARCH_DEBOUNCE).await;
                let receiver = runtime::spawn(async move { engine.search_people(&query).await });
                let result = receiver.await;
                this.update(cx, |this, cx| {
                    if generation != this.generation {
                        return;
                    }
                    this.searching = false;
                    this.remote = match result {
                        Ok(Ok(users)) => {
                            users.into_iter().filter_map(candidate_from_user).collect()
                        }
                        _ => Vec::new(),
                    };
                    cx.notify();
                })
                .ok();
            }));
        }
        cx.notify();
    }

    /// People from one-on-one chats, then directory results, without the ones already listed.
    fn results(&self, cx: &App) -> Vec<Candidate> {
        let state = self.app.read(cx);
        let tones = self.center.read(cx).custom_tones();
        let mut seen: HashSet<String> = tones
            .people
            .iter()
            .map(|person| person.user_id.clone())
            .collect();
        if let Some(me) = state.directory.me.as_ref() {
            seen.insert(normalize_user_id(&me.user_id));
        }
        let local: Vec<(String, Candidate)> = state
            .sidebar
            .chats
            .iter()
            .filter_map(|chat| state.one_on_one_partner(&chat.id))
            .map(|person| {
                (
                    person.name.clone(),
                    Candidate {
                        user_id: person.user_id,
                        name: person.name,
                        detail: String::new(),
                    },
                )
            })
            .collect();
        fuzzy::rank(&self.query, &local, local.len())
            .into_iter()
            .chain(self.remote.iter().cloned())
            .filter(|candidate| seen.insert(normalize_user_id(&candidate.user_id)))
            .take(MAX_RESULTS)
            .collect()
    }

    fn pick_file(&mut self, target: Target, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = receiver.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| this.import(path, target, cx))
                .ok();
        })
        .detach();
    }

    fn import(&mut self, path: PathBuf, target: Target, cx: &mut Context<Self>) {
        self.importing = true;
        self.error = None;
        cx.notify();
        let import = cx.background_executor().spawn(async move {
            let directory = custom_sound::directory().ok_or(ImportError::NoFolder)?;
            custom_sound::import(&path, &directory)
        });
        cx.spawn(async move |this, cx| {
            let result = import.await;
            this.update(cx, |this, cx| {
                this.importing = false;
                match result {
                    Ok(imported) => {
                        let tone = CustomTone {
                            file: imported.file.clone(),
                            label: imported.label,
                        };
                        this.set_tone(&target, Some(tone), cx);
                        this.center.update(cx, |center, cx| {
                            center.preview_custom_tone(imported.file, cx)
                        });
                    }
                    Err(error) => {
                        log::warn!("custom tone not imported: {error:?}");
                        this.error = Some(import_error_text(&error));
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn set_tone(&mut self, target: &Target, tone: Option<CustomTone>, cx: &mut Context<Self>) {
        let target = target.clone();
        self.center.update(cx, |center, cx| {
            center.update_custom_tones(cx, |tones| match target {
                Target::Default(kind) => tones.set_default(kind, tone),
                Target::Person {
                    user_id,
                    name,
                    kind,
                } => tones.set_person_tone(&user_id, &name, kind, tone),
                Target::Group {
                    conversation_id,
                    name,
                    kind,
                } => tones.set_group_tone(&conversation_id, &name, kind, tone),
            })
        });
    }

    fn preview(&mut self, tone: &CustomTone, cx: &mut Context<Self>) {
        let file = tone.file.clone();
        self.center
            .update(cx, |center, cx| center.preview_custom_tone(file, cx));
    }

    fn add_person(&mut self, candidate: Candidate, window: &mut Window, cx: &mut Context<Self>) {
        self.center.update(cx, |center, cx| {
            center.update_custom_tones(cx, |tones| {
                tones.add_person(&candidate.user_id, &candidate.name)
            })
        });
        self.adding = false;
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.on_query_changed(String::new(), cx);
    }

    fn remove_person(&mut self, user_id: &str, cx: &mut Context<Self>) {
        let user_id = user_id.to_owned();
        self.center.update(cx, |center, cx| {
            center.stop_preview(cx);
            center.update_custom_tones(cx, |tones| tones.remove_person(&user_id))
        });
    }

    /// Choose / Preview / Remove for one slot.
    fn tone_buttons(
        &self,
        id: String,
        target: Target,
        tone: Option<CustomTone>,
        cx: &mut Context<Self>,
    ) -> Div {
        let choose_target = target.clone();
        h_flex()
            .gap(px(8.))
            .items_center()
            .flex_none()
            .child(
                text_button(
                    ElementId::Name(format!("{id}-choose").into()),
                    if tone.is_some() {
                        tr("settings.custom_tones.change_file")
                    } else {
                        tr("settings.custom_tones.choose_file")
                    },
                )
                .when(self.importing, |button| button.opacity(0.5))
                .on_click(cx.listener(move |this, _, _, cx| {
                    if !this.importing {
                        this.pick_file(choose_target.clone(), cx)
                    }
                })),
            )
            .when_some(tone, |row, tone| {
                let preview_tone = tone.clone();
                row.child(
                    text_button(
                        ElementId::Name(format!("{id}-preview").into()),
                        tr("common.preview"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.preview(&preview_tone, cx))),
                )
                .child(
                    text_button(
                        ElementId::Name(format!("{id}-clear").into()),
                        tr("settings.custom_tones.clear"),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.center.update(cx, |center, cx| center.stop_preview(cx));
                        this.set_tone(&target, None, cx)
                    })),
                )
            })
    }

    fn default_row(&self, kind: ToneKind, cx: &mut Context<Self>) -> Div {
        let tone = self
            .center
            .read(cx)
            .custom_tones()
            .default_tone(kind)
            .cloned();
        let detail = match &tone {
            Some(tone) => tone.label.clone(),
            None => tr(match kind {
                ToneKind::Message => "settings.custom_tones.teams_message_sound",
                ToneKind::Call => "settings.custom_tones.teams_call_sound",
            }),
        };
        control_row(
            kind_title(kind),
            detail,
            self.tone_buttons(
                format!("custom-tone-default-{}", kind_id(kind)),
                Target::Default(kind),
                tone,
                cx,
            ),
        )
    }

    fn person_block(&self, index: usize, person: &PersonTones, cx: &mut Context<Self>) -> Div {
        let avatar = person_avatar(
            &self.app.read(cx).directory,
            Some(&person.user_id),
            &person.name,
            AVATAR_SIZE,
        );
        let remove_id = person.user_id.clone();
        let rows: Vec<Div> = ToneKind::ALL
            .into_iter()
            .map(|kind| {
                let tone = person.get(kind).cloned();
                let detail = tone.as_ref().map_or_else(
                    || tr("settings.custom_tones.same_as_default"),
                    |tone| tone.label.clone(),
                );
                control_row(
                    person_kind_title(kind),
                    detail,
                    self.tone_buttons(
                        format!("custom-tone-person-{index}-{}", kind_id(kind)),
                        Target::Person {
                            user_id: person.user_id.clone(),
                            name: person.name.clone(),
                            kind,
                        },
                        tone,
                        cx,
                    ),
                )
                .pl(px(ROW_INSET + AVATAR_SIZE + 10.))
            })
            .collect();
        v_flex()
            .w_full()
            .py(px(4.))
            .rounded(px(8.))
            .bg(theme::surface())
            .child(
                h_flex()
                    .w_full()
                    .px(px(ROW_INSET))
                    .pt(px(8.))
                    .gap(px(10.))
                    .items_center()
                    .child(avatar)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::text_body())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(person.name.clone()),
                    )
                    .child(
                        text_button(
                            ("custom-tone-remove-person", index),
                            tr("settings.custom_tones.remove_person"),
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.remove_person(&remove_id, cx)),
                        ),
                    ),
            )
            .children(rows)
    }

    /// Group chats, meeting chats and channels, without the ones already listed.
    fn group_results(&self, cx: &App) -> Vec<GroupCandidate> {
        let state = self.app.read(cx);
        let tones = self.center.read(cx).custom_tones();
        let listed: HashSet<&str> = tones
            .groups
            .iter()
            .map(|group| group.conversation_id.as_str())
            .collect();
        let mut candidates: Vec<(String, GroupCandidate)> = state
            .sidebar
            .chats
            .iter()
            .filter(|chat| !chat.kind.eq_ignore_ascii_case("oneOnOne"))
            .filter(|chat| !listed.contains(chat.id.as_str()))
            .map(|chat| {
                let name = crate::app_state::chat_title(chat);
                (
                    name.clone(),
                    GroupCandidate {
                        conversation_id: chat.id.clone(),
                        name,
                        detail: tr_with(
                            "settings.custom_tones.group_members",
                            &[("count", &chat.members.len().to_string())],
                        ),
                    },
                )
            })
            .collect();
        for team in &state.sidebar.teams {
            for channel in &team.channels {
                if listed.contains(channel.id.as_str()) {
                    continue;
                }
                let name = format!("{} › {}", team.team.name, channel.name);
                candidates.push((
                    name.clone(),
                    GroupCandidate {
                        conversation_id: channel.id.clone(),
                        name,
                        detail: tr("settings.custom_tones.group_channel"),
                    },
                ));
            }
        }
        if self.group_query.is_empty() {
            return candidates
                .into_iter()
                .map(|(_, candidate)| candidate)
                .take(MAX_RESULTS)
                .collect();
        }
        fuzzy::rank(&self.group_query, &candidates, MAX_RESULTS)
    }

    fn add_group(
        &mut self,
        candidate: GroupCandidate,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.center.update(cx, |center, cx| {
            center.update_custom_tones(cx, |tones| {
                tones.add_group(&candidate.conversation_id, &candidate.name)
            })
        });
        self.adding_group = false;
        self.group_query.clear();
        self.group_search
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    fn remove_group(&mut self, conversation_id: &str, cx: &mut Context<Self>) {
        let conversation_id = conversation_id.to_owned();
        self.center.update(cx, |center, cx| {
            center.stop_preview(cx);
            center.update_custom_tones(cx, |tones| tones.remove_group(&conversation_id))
        });
    }

    fn group_badge(name: &str) -> Div {
        div()
            .size(px(AVATAR_SIZE))
            .flex_none()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(8.))
            .bg(theme::accent().opacity(0.18))
            .text_color(theme::accent_text())
            .text_size(theme::text_small())
            .font_weight(FontWeight::SEMIBOLD)
            .child(crate::format::initials(name))
    }

    fn group_block(&self, index: usize, group: &GroupTones, cx: &mut Context<Self>) -> Div {
        let remove_id = group.conversation_id.clone();
        let rows: Vec<Div> = ToneKind::ALL
            .into_iter()
            .map(|kind| {
                let tone = group.get(kind).cloned();
                let detail = tone.as_ref().map_or_else(
                    || tr("settings.custom_tones.same_as_default"),
                    |tone| tone.label.clone(),
                );
                control_row(
                    group_kind_title(kind),
                    detail,
                    self.tone_buttons(
                        format!("custom-tone-group-{index}-{}", kind_id(kind)),
                        Target::Group {
                            conversation_id: group.conversation_id.clone(),
                            name: group.name.clone(),
                            kind,
                        },
                        tone,
                        cx,
                    ),
                )
                .pl(px(ROW_INSET + AVATAR_SIZE + 10.))
            })
            .collect();
        v_flex()
            .w_full()
            .py(px(4.))
            .rounded(px(8.))
            .bg(theme::surface())
            .child(
                h_flex()
                    .w_full()
                    .px(px(ROW_INSET))
                    .pt(px(8.))
                    .gap(px(10.))
                    .items_center()
                    .child(Self::group_badge(&group.name))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::text_body())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(group.name.clone()),
                    )
                    .child(
                        text_button(
                            ("custom-tone-remove-group", index),
                            tr("settings.custom_tones.remove_group"),
                        )
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.remove_group(&remove_id, cx)),
                        ),
                    ),
            )
            .children(rows)
    }

    fn add_group_panel(&self, cx: &mut Context<Self>) -> Div {
        let field = h_flex()
            .w_full()
            .h(px(FIELD_HEIGHT))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .rounded(px(6.))
            .bg(theme::surface())
            .border_1()
            .border_color(theme::border())
            .child(icon(IconName::Search, 14., theme::text_muted()))
            .child(
                div().flex_1().child(
                    Input::new(&self.group_search)
                        .appearance(false)
                        .bordered(false),
                ),
            );
        let results = self.group_results(cx);
        let empty = results.is_empty();
        let rows: Vec<AnyElement> = results
            .into_iter()
            .enumerate()
            .map(|(index, candidate)| {
                let (name, detail) = (candidate.name.clone(), candidate.detail.clone());
                h_flex()
                    .id(("custom-tone-group-candidate", index))
                    .w_full()
                    .h(px(RESULT_HEIGHT))
                    .px(px(8.))
                    .gap(px(10.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|row| row.bg(theme::row_hover()))
                    .child(Self::group_badge(&name))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().text_size(theme::text_body()).child(name))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(theme::text_small())
                                    .text_color(theme::text_muted())
                                    .child(detail),
                            ),
                    )
                    .child(icon(IconName::Plus, 14., theme::text_muted()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_group(candidate.clone(), window, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        v_flex()
            .w_full()
            .px(px(ROW_INSET))
            .py(px(8.))
            .gap(px(6.))
            .child(
                div()
                    .text_size(theme::text_label())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("settings.custom_tones.add_group_title")),
            )
            .child(field)
            .children(rows)
            .when(empty, |panel| {
                panel.child(
                    div()
                        .text_size(theme::text_small())
                        .text_color(theme::text_muted())
                        .child(tr("settings.custom_tones.no_group_found")),
                )
            })
            .child(h_flex().justify_end().child(
                text_button("custom-tone-add-group-cancel", tr("common.cancel")).on_click(
                    cx.listener(|this, _, window, cx| {
                        this.adding_group = false;
                        this.group_query.clear();
                        this.group_search
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        cx.notify();
                    }),
                ),
            ))
    }

    fn groups_panel(&self, cx: &mut Context<Self>) -> Div {
        let groups = self.center.read(cx).custom_tones().groups.clone();
        let blocks: Vec<Div> = groups
            .iter()
            .enumerate()
            .map(|(index, group)| self.group_block(index, group, cx))
            .collect();
        v_flex()
            .w_full()
            .pl(px(ROW_INSET))
            .gap(px(8.))
            .when(groups.is_empty(), |panel| {
                panel.child(
                    div()
                        .px(px(ROW_INSET))
                        .text_size(theme::text_label())
                        .text_color(theme::text_muted())
                        .child(tr("settings.custom_tones.no_groups")),
                )
            })
            .children(blocks)
            .child(if self.adding_group {
                self.add_group_panel(cx)
            } else {
                h_flex().px(px(ROW_INSET)).child(
                    text_button(
                        "custom-tone-add-group",
                        tr("settings.custom_tones.add_group"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.adding_group = true;
                        this.group_search
                            .update(cx, |input, cx| input.focus(window, cx));
                        cx.notify();
                    })),
                )
            })
    }

    fn add_panel(&self, cx: &mut Context<Self>) -> Div {
        let field = h_flex()
            .w_full()
            .h(px(FIELD_HEIGHT))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .rounded(px(6.))
            .bg(theme::surface())
            .border_1()
            .border_color(theme::border())
            .child(icon(IconName::Search, 14., theme::text_muted()))
            .child(
                div()
                    .flex_1()
                    .child(Input::new(&self.search).appearance(false).bordered(false)),
            );
        let results = self.results(cx);
        let empty = results.is_empty();
        let rows: Vec<AnyElement> = results
            .into_iter()
            .enumerate()
            .map(|(index, candidate)| {
                let avatar = person_avatar(
                    &self.app.read(cx).directory,
                    Some(&candidate.user_id),
                    &candidate.name,
                    AVATAR_SIZE,
                );
                let (name, detail) = (candidate.name.clone(), candidate.detail.clone());
                h_flex()
                    .id(("custom-tone-candidate", index))
                    .w_full()
                    .h(px(RESULT_HEIGHT))
                    .px(px(8.))
                    .gap(px(10.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .hover(|row| row.bg(theme::row_hover()))
                    .child(avatar)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(div().truncate().text_size(theme::text_body()).child(name))
                            .when(!detail.is_empty(), |column| {
                                column.child(
                                    div()
                                        .truncate()
                                        .text_size(theme::text_small())
                                        .text_color(theme::text_muted())
                                        .child(detail),
                                )
                            }),
                    )
                    .child(icon(IconName::Plus, 14., theme::text_muted()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.add_person(candidate.clone(), window, cx)
                    }))
                    .into_any_element()
            })
            .collect();
        let status = if self.searching {
            Some(tr("settings.custom_tones.searching"))
        } else if empty && !self.query.is_empty() {
            Some(tr("settings.custom_tones.nobody_found"))
        } else {
            None
        };
        v_flex()
            .w_full()
            .px(px(ROW_INSET))
            .py(px(8.))
            .gap(px(6.))
            .child(
                div()
                    .text_size(theme::text_label())
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("settings.custom_tones.add_title")),
            )
            .child(field)
            .children(rows)
            .when_some(status, |panel, status| {
                panel.child(
                    div()
                        .text_size(theme::text_small())
                        .text_color(theme::text_muted())
                        .child(status),
                )
            })
            .child(h_flex().justify_end().child(
                text_button("custom-tone-add-cancel", tr("common.cancel")).on_click(cx.listener(
                    |this, _, window, cx| {
                        this.adding = false;
                        this.search
                            .update(cx, |input, cx| input.set_value("", window, cx));
                        this.on_query_changed(String::new(), cx);
                    },
                )),
            ))
    }

    fn people_panel(&self, cx: &mut Context<Self>) -> Div {
        let people = self.center.read(cx).custom_tones().people.clone();
        let blocks: Vec<Div> = people
            .iter()
            .enumerate()
            .map(|(index, person)| self.person_block(index, person, cx))
            .collect();
        v_flex()
            .w_full()
            .pl(px(ROW_INSET))
            .gap(px(8.))
            .when(people.is_empty(), |panel| {
                panel.child(
                    div()
                        .px(px(ROW_INSET))
                        .text_size(theme::text_label())
                        .text_color(theme::text_muted())
                        .child(tr("settings.custom_tones.no_people")),
                )
            })
            .children(blocks)
            .child(if self.adding {
                self.add_panel(cx)
            } else {
                h_flex().px(px(ROW_INSET)).child(
                    text_button(
                        "custom-tone-add-person",
                        tr("settings.custom_tones.add_person"),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.adding = true;
                        this.search.update(cx, |input, cx| input.focus(window, cx));
                        cx.notify();
                    })),
                )
            })
    }
}

impl Render for CustomTonesView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let count = self.center.read(cx).custom_tones().people.len();
        let people_detail = if count == 0 {
            tr("settings.custom_tones.per_person_detail")
        } else {
            tr_with(
                "settings.custom_tones.per_person_count",
                &[("count", &count.to_string())],
            )
        };
        let managing = self.managing;
        let managing_groups = self.managing_groups;
        let group_count = self.center.read(cx).custom_tones().groups.len();
        let groups_detail = if group_count == 0 {
            tr("settings.custom_tones.per_group_detail")
        } else {
            tr_with(
                "settings.custom_tones.per_group_count",
                &[("count", &group_count.to_string())],
            )
        };
        v_flex()
            .w_full()
            .child(caption(tr("settings.custom_tones.caption")))
            .child(
                div()
                    .px(px(ROW_INSET))
                    .text_size(theme::text_small())
                    .text_color(theme::text_muted())
                    .child(tr_with(
                        "settings.custom_tones.intro",
                        &[("formats", &custom_sound::EXTENSIONS.join(", "))],
                    )),
            )
            .child(self.default_row(ToneKind::Message, cx))
            .child(self.default_row(ToneKind::Call, cx))
            .child(control_row(
                tr("settings.custom_tones.per_person"),
                people_detail,
                text_button(
                    "custom-tone-manage",
                    if managing {
                        tr("settings.custom_tones.hide")
                    } else {
                        tr("settings.custom_tones.manage")
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.managing = !this.managing;
                    if !this.managing {
                        this.adding = false;
                    }
                    cx.notify();
                })),
            ))
            .when(self.importing, |view| {
                view.child(
                    div()
                        .px(px(ROW_INSET))
                        .text_size(theme::text_small())
                        .text_color(theme::text_muted())
                        .child(tr("settings.custom_tones.importing")),
                )
            })
            .when_some(self.error.clone(), |view, error| {
                view.child(
                    div()
                        .px(px(ROW_INSET))
                        .text_size(theme::text_small())
                        .text_color(theme::red())
                        .child(error),
                )
            })
            .when(managing, |view| view.child(self.people_panel(cx)))
            .child(control_row(
                tr("settings.custom_tones.per_group"),
                groups_detail,
                text_button(
                    "custom-tone-manage-groups",
                    if managing_groups {
                        tr("settings.custom_tones.hide")
                    } else {
                        tr("settings.custom_tones.manage")
                    },
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.managing_groups = !this.managing_groups;
                    if !this.managing_groups {
                        this.adding_group = false;
                    }
                    cx.notify();
                })),
            ))
            .when(managing_groups, |view| view.child(self.groups_panel(cx)))
    }
}
