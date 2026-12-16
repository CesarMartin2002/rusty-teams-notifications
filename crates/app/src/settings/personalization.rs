//! Settings > Personalization: color (with a custom one), themes, chat backgrounds and
//! patterns, shapes, the font and animations.

use gpui_kit::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::appearance::{choice_group, preview_frame, tile};
use super::rows::{Choice, ROW_INSET, caption, control_row, select, text_button, toggle_row};
use crate::active_appearance;
use crate::app_state::AppState;
use crate::i18n::{tr, tr_with};
use crate::personalization::{
    self, AvatarShape, BackgroundError, BackgroundFit, BubbleCorners, ChatBackground, EntryStyle,
    FontChoice, PatternStrength, Personalization,
};
use crate::theme::{self, LOOKS, Look, Palette, Pattern};

const DIM_STEPS: [u8; 7] = [0, 15, 30, 45, 60, 75, 90];
const BACKGROUND_PREVIEW_WIDTH: f32 = 96.;
const BACKGROUND_PREVIEW_HEIGHT: f32 = 54.;
const FEATURED: [u32; 12] = [
    0x7c5cff, 0x00aff0, 0x0ea5e9, 0x14b8a6, 0x22c55e, 0x84cc16, 0xeab308, 0xf97316, 0xef4444,
    0xec4899, 0xa855f7, 0x64748b,
];

/// Where a picked picture goes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundTarget {
    AllChats,
    Chat { chat_id: String, name: String },
}

pub fn hex_of(color: Hsla) -> u32 {
    let rgba: Rgba = color.into();
    let byte = |value: f32| (value * 255.).round().clamp(0., 255.) as u32;
    (byte(rgba.r) << 16) | (byte(rgba.g) << 8) | byte(rgba.b)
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

fn look_name(look: &Look) -> String {
    tr(look.name_key)
}

fn pattern_name(pattern: Pattern) -> String {
    tr(&format!("personalization.patterns.{}", pattern.key()))
}

fn look_preview(palette: &Palette, look: &Look, pattern: Pattern) -> Div {
    let fill = |hex: u32| theme::color(hex);
    let glass = look.glass;
    let surface = |hex: u32, alpha: f32| {
        if glass {
            fill(hex).opacity(alpha)
        } else {
            fill(hex)
        }
    };
    let bubble = |hex: u32, width: f32| {
        div()
            .w(px(width))
            .h(px(12.))
            .rounded(px(look.radius.unwrap_or(12.).min(6.)))
            .bg(surface(hex, 0.8))
    };
    let glow = look.glow[usize::from(!palette.shade.is_dark())];
    let ink = fill(palette.foreground).opacity(0.12);
    let accent = fill(palette.accent).opacity(0.3);
    preview_frame(fill(palette.background))
        .relative()
        .child(crate::backdrop::pattern_preview(
            pattern,
            ink,
            accent,
            (glow != 0).then(|| fill(glow).opacity(0.6)),
        ))
        .child(
            h_flex()
                .absolute()
                .inset_0()
                .p(px(6.))
                .gap(px(6.))
                .child(
                    v_flex()
                        .w(px(14.))
                        .h_full()
                        .gap(px(4.))
                        .items_center()
                        .child(
                            div()
                                .size(px(10.))
                                .rounded(px(3.))
                                .bg(fill(palette.surface_raised)),
                        )
                        .child(div().size(px(10.)).rounded(px(3.)).bg(fill(palette.accent))),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .h_full()
                        .p(px(8.))
                        .gap(px(6.))
                        .rounded(px(6.))
                        .bg(surface(palette.surface, 0.55))
                        .child(h_flex().child(bubble(palette.bubble_other, 60.)))
                        .child(
                            h_flex()
                                .justify_end()
                                .child(bubble(palette.bubble_own, 50.)),
                        )
                        .child(h_flex().child(bubble(palette.bubble_other, 36.))),
                ),
        )
}

pub struct PersonalizationView {
    app: Entity<AppState>,
    picker: Entity<ColorPickerState>,
    _subscriptions: Vec<Subscription>,
}

impl PersonalizationView {
    pub fn new(app: Entity<AppState>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let accent = personalization::current().custom_accent;
        let picker =
            cx.new(|cx| ColorPickerState::new(window, cx).default_value(theme::color(accent)));
        let subscriptions = vec![cx.subscribe_in(
            &picker,
            window,
            |this, _, event: &ColorPickerEvent, _, cx| {
                let ColorPickerEvent::Change(Some(color)) = event else {
                    return;
                };
                this.set_custom_color(hex_of(*color), cx);
            },
        )];
        PersonalizationView {
            app,
            picker,
            _subscriptions: subscriptions,
        }
    }

    fn set_custom_color(&mut self, accent: u32, cx: &mut Context<Self>) {
        let store = self.app.read(cx).store.clone();
        active_appearance::update_personalization(&store, cx, |settings| {
            settings.custom_accent = accent
        });
        active_appearance::set_color_scheme(&theme::CUSTOM, &store, cx);
        cx.notify();
    }

    fn color_section(&self, settings: &Personalization, cx: &mut Context<Self>) -> Div {
        let current = active_appearance::current(cx);
        let shade = theme::shade();
        let classic = &theme::derive::CLASSIC;
        let tiles: Vec<Stateful<Div>> = theme::SCHEMES
            .into_iter()
            .map(|scheme| {
                let app = self.app.clone();
                let custom = scheme.id == theme::CUSTOM.id;
                let palette = theme::resolve(scheme, shade, classic, settings.custom_accent);
                tile(
                    SharedString::from(format!("settings-color-scheme-{}", scheme.id)),
                    if custom {
                        tr("personalization.color.custom")
                    } else {
                        scheme.name.to_owned()
                    },
                    scheme.id == current.color_scheme.id,
                    super::appearance::scheme_preview(palette),
                )
                .on_click(move |_, _, cx| {
                    let store = app.read(cx).store.clone();
                    active_appearance::set_color_scheme(scheme, &store, cx);
                })
            })
            .collect();
        let picker = ColorPicker::new(&self.picker)
            .featured_colors(FEATURED.into_iter().map(theme::color).collect())
            .label(format!("#{:06X}", settings.custom_accent));
        v_flex()
            .w_full()
            .child(caption(tr("personalization.caption.color")))
            .child(choice_group(
                tr("settings.appearance.color_scheme"),
                tr("personalization.color.detail"),
                tiles.into_iter(),
            ))
            .child(control_row(
                tr("personalization.color.custom_title"),
                tr("personalization.color.custom_detail"),
                h_flex().flex_none().child(picker),
            ))
    }

    fn looks_section(&self, settings: &Personalization, cx: &mut Context<Self>) -> Div {
        let current = active_appearance::current(cx);
        let shade = match theme::shade() {
            theme::Shade::HighContrast => theme::Shade::Dark,
            shade => shade,
        };
        let tiles: Vec<Stateful<Div>> = LOOKS
            .iter()
            .map(|look| {
                let app = self.app.clone();
                let palette =
                    theme::resolve(current.color_scheme, shade, look, settings.custom_accent);
                let pattern = settings
                    .pattern
                    .as_deref()
                    .and_then(Pattern::from_key)
                    .unwrap_or(look.pattern);
                let id = look.id;
                tile(
                    SharedString::from(format!("personalization-look-{id}")),
                    look_name(look),
                    settings.look == id,
                    look_preview(palette, look, pattern),
                )
                .on_click(move |_, _, cx| {
                    update(&app, cx, |settings| settings.look = id.to_owned());
                })
            })
            .collect();
        v_flex()
            .w_full()
            .child(caption(tr("personalization.caption.themes")))
            .child(choice_group(
                tr("personalization.looks.title"),
                tr("personalization.looks.detail"),
                tiles.into_iter(),
            ))
            .when(theme::shade() == theme::Shade::HighContrast, |section| {
                section.child(
                    div()
                        .px(px(ROW_INSET))
                        .text_size(px(12.))
                        .text_color(theme::text_muted())
                        .child(tr("personalization.looks.high_contrast")),
                )
            })
    }

    fn background_section(&self, settings: &Personalization) -> Div {
        let app = self.app.clone();
        let look_pattern = theme::look().pattern;
        let mut pattern_choices = vec![{
            let app = app.clone();
            Choice::new(
                tr_with(
                    "personalization.patterns.from_theme",
                    &[("pattern", &pattern_name(look_pattern))],
                ),
                settings.pattern.is_none(),
                move |cx| update(&app, cx, |settings| settings.pattern = None),
            )
        }];
        pattern_choices.extend(Pattern::ALL.into_iter().map(|pattern| {
            let app = app.clone();
            Choice::new(
                pattern_name(pattern),
                settings.pattern.as_deref() == Some(pattern.key()),
                move |cx| {
                    update(&app, cx, |settings| {
                        settings.pattern = Some(pattern.key().to_owned())
                    })
                },
            )
        }));
        let pattern_label = match settings.pattern.as_deref().and_then(Pattern::from_key) {
            Some(pattern) => pattern_name(pattern),
            None => tr_with(
                "personalization.patterns.from_theme",
                &[("pattern", &pattern_name(look_pattern))],
            ),
        };
        let strength_choices = PatternStrength::ALL
            .into_iter()
            .map(|strength| {
                let app = app.clone();
                Choice::new(
                    strength_label(strength),
                    settings.pattern_strength == strength,
                    move |cx| update(&app, cx, |settings| settings.pattern_strength = strength),
                )
            })
            .collect();
        let global = settings.chat_background.clone();
        let choose_app = app.clone();
        let global_buttons = h_flex()
            .gap(px(8.))
            .items_center()
            .flex_none()
            .when_some(global.clone(), |row, background| {
                row.child(background_thumbnail(&background))
            })
            .child(
                text_button(
                    "personalization-background-choose",
                    if global.is_some() {
                        tr("personalization.background.change")
                    } else {
                        tr("personalization.background.choose")
                    },
                )
                .on_click(move |_, _, cx| {
                    pick_background(choose_app.clone(), BackgroundTarget::AllChats, cx)
                }),
            )
            .when(global.is_some(), |row| {
                let app = app.clone();
                row.child(
                    text_button(
                        "personalization-background-clear",
                        tr("personalization.background.remove"),
                    )
                    .on_click(move |_, _, cx| {
                        update(&app, cx, |settings| settings.chat_background = None)
                    }),
                )
            });
        let dim = global.as_ref().map_or(45, |background| background.dim);
        let fit = global
            .as_ref()
            .map_or(BackgroundFit::Cover, |background| background.fit);
        let dim_choices = DIM_STEPS
            .into_iter()
            .map(|step| {
                let app = app.clone();
                Choice::new(format!("{step} %"), step == dim, move |cx| {
                    update(&app, cx, |settings| {
                        if let Some(background) = settings.chat_background.as_mut() {
                            background.dim = step;
                        }
                        for entry in &mut settings.chat_backgrounds {
                            entry.background.dim = step;
                        }
                    })
                })
            })
            .collect();
        let fit_choices = BackgroundFit::ALL
            .into_iter()
            .map(|choice| {
                let app = app.clone();
                Choice::new(fit_label(choice), choice == fit, move |cx| {
                    update(&app, cx, |settings| {
                        if let Some(background) = settings.chat_background.as_mut() {
                            background.fit = choice;
                        }
                        for entry in &mut settings.chat_backgrounds {
                            entry.background.fit = choice;
                        }
                    })
                })
            })
            .collect();
        let has_any = global.is_some() || !settings.chat_backgrounds.is_empty();
        let per_chat: Vec<Div> = settings
            .chat_backgrounds
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let (app, chat_id) = (app.clone(), entry.chat_id.clone());
                control_row(
                    entry.name.clone(),
                    entry.background.label.clone(),
                    h_flex()
                        .gap(px(8.))
                        .items_center()
                        .flex_none()
                        .child(background_thumbnail(&entry.background))
                        .child(
                            text_button(
                                ("personalization-chat-background-remove", index),
                                tr("personalization.background.remove"),
                            )
                            .on_click(move |_, _, cx| clear_chat_background(&app, &chat_id, cx)),
                        ),
                )
            })
            .collect();
        v_flex()
            .w_full()
            .child(caption(tr("personalization.caption.background")))
            .child(control_row(
                tr("personalization.patterns.title"),
                tr("personalization.patterns.detail"),
                select(
                    "personalization-pattern",
                    pattern_label,
                    false,
                    pattern_choices,
                ),
            ))
            .child(control_row(
                tr("personalization.patterns.strength"),
                tr("personalization.patterns.strength_detail"),
                select(
                    "personalization-pattern-strength",
                    strength_label(settings.pattern_strength),
                    false,
                    strength_choices,
                ),
            ))
            .child(control_row(
                tr("personalization.background.all_title"),
                global.as_ref().map_or_else(
                    || tr("personalization.background.all_detail"),
                    |background| background.label.clone(),
                ),
                global_buttons,
            ))
            .when(has_any, |section| {
                section
                    .child(control_row(
                        tr("personalization.background.dim"),
                        tr("personalization.background.dim_detail"),
                        select(
                            "personalization-background-dim",
                            format!("{dim} %"),
                            false,
                            dim_choices,
                        ),
                    ))
                    .child(control_row(
                        tr("personalization.background.fit"),
                        tr("personalization.background.fit_detail"),
                        select(
                            "personalization-background-fit",
                            fit_label(fit),
                            false,
                            fit_choices,
                        ),
                    ))
            })
            .child(
                div()
                    .px(px(ROW_INSET))
                    .pt(px(8.))
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(tr("personalization.background.per_chat")),
            )
            .child(
                div()
                    .px(px(ROW_INSET))
                    .pb(px(4.))
                    .text_size(px(12.))
                    .text_color(theme::text_muted())
                    .child(tr("personalization.background.per_chat_detail")),
            )
            .children(per_chat)
    }

    fn style_section(&self, settings: &Personalization) -> Div {
        let app = self.app.clone();
        let shape_choices = AvatarShape::ALL
            .into_iter()
            .map(|shape| {
                let app = app.clone();
                Choice::new(
                    shape_label(shape),
                    settings.avatar_shape == shape,
                    move |cx| update(&app, cx, |settings| settings.avatar_shape = shape),
                )
            })
            .collect();
        let corner_choices = BubbleCorners::ALL
            .into_iter()
            .map(|corners| {
                let app = app.clone();
                Choice::new(
                    corners_label(corners),
                    settings.bubble_corners == corners,
                    move |cx| update(&app, cx, |settings| settings.bubble_corners = corners),
                )
            })
            .collect();
        let font_choices = FontChoice::ALL
            .into_iter()
            .map(|font| {
                let app = app.clone();
                Choice::new(font_label(font), settings.font == font, move |cx| {
                    update(&app, cx, |settings| settings.font = font)
                })
            })
            .collect();
        v_flex()
            .w_full()
            .child(caption(tr("personalization.caption.style")))
            .child(control_row(
                tr("personalization.style.avatar_shape"),
                tr("personalization.style.avatar_shape_detail"),
                select(
                    "personalization-avatar-shape",
                    shape_label(settings.avatar_shape),
                    false,
                    shape_choices,
                ),
            ))
            .child(control_row(
                tr("personalization.style.bubble_corners"),
                tr("personalization.style.bubble_corners_detail"),
                select(
                    "personalization-bubble-corners",
                    corners_label(settings.bubble_corners),
                    false,
                    corner_choices,
                ),
            ))
            .child(control_row(
                tr("personalization.style.font"),
                tr("personalization.style.font_detail"),
                select(
                    "personalization-font",
                    font_label(settings.font),
                    false,
                    font_choices,
                ),
            ))
    }

    fn animations_section(&self, settings: &Personalization) -> Div {
        let app = self.app.clone();
        let master = settings.animations;
        let entry_choices = EntryStyle::ALL
            .into_iter()
            .map(|style| {
                let app = app.clone();
                Choice::new(
                    entry_label(style),
                    settings.message_entry == style,
                    move |cx| update(&app, cx, |settings| settings.message_entry = style),
                )
            })
            .collect();
        let toggle = |id: &'static str,
                      title: &str,
                      detail: &str,
                      on: bool,
                      change: fn(&mut Personalization, bool)| {
            let app = app.clone();
            toggle_row(id, tr(title), tr(detail), theme::text_muted(), on && master)
                .when(!master, |row| row.opacity(0.5))
                .on_click(move |_, _, cx| {
                    if master {
                        update(&app, cx, |settings| change(settings, !on));
                    }
                })
        };
        let master_app = app.clone();
        v_flex()
            .w_full()
            .child(caption(tr("personalization.caption.animations")))
            .child(
                toggle_row(
                    "personalization-animations",
                    tr("personalization.animations.master"),
                    tr("personalization.animations.master_detail"),
                    theme::text_muted(),
                    master,
                )
                .on_click(move |_, _, cx| {
                    update(&master_app, cx, |settings| settings.animations = !master)
                }),
            )
            .child(control_row(
                tr("personalization.animations.message_entry"),
                tr("personalization.animations.message_entry_detail"),
                select(
                    "personalization-message-entry",
                    entry_label(settings.message_entry),
                    !master,
                    entry_choices,
                ),
            ))
            .child(toggle(
                "personalization-chat-switch",
                "personalization.animations.chat_switch",
                "personalization.animations.chat_switch_detail",
                settings.chat_switch,
                |settings, on| settings.chat_switch = on,
            ))
            .child(toggle(
                "personalization-dialog-open",
                "personalization.animations.dialog_open",
                "personalization.animations.dialog_open_detail",
                settings.dialog_open,
                |settings, on| settings.dialog_open = on,
            ))
            .child(toggle(
                "personalization-hover-lift",
                "personalization.animations.hover_lift",
                "personalization.animations.hover_lift_detail",
                settings.hover_lift,
                |settings, on| settings.hover_lift = on,
            ))
            .child(toggle(
                "personalization-animated-backdrop",
                "personalization.animations.backdrop",
                "personalization.animations.backdrop_detail",
                settings.animated_backdrop,
                |settings, on| settings.animated_backdrop = on,
            ))
    }
}

fn background_thumbnail(background: &ChatBackground) -> Div {
    div()
        .relative()
        .w(px(BACKGROUND_PREVIEW_WIDTH))
        .h(px(BACKGROUND_PREVIEW_HEIGHT))
        .flex_none()
        .rounded(px(6.))
        .overflow_hidden()
        .bg(theme::surface())
        .child(crate::backdrop::background_preview(background))
}

fn strength_label(strength: PatternStrength) -> String {
    tr(match strength {
        PatternStrength::Subtle => "personalization.patterns.subtle",
        PatternStrength::Normal => "personalization.patterns.normal",
        PatternStrength::Strong => "personalization.patterns.strong",
    })
}

fn fit_label(fit: BackgroundFit) -> String {
    tr(match fit {
        BackgroundFit::Cover => "personalization.background.fit_cover",
        BackgroundFit::Contain => "personalization.background.fit_contain",
        BackgroundFit::Tile => "personalization.background.fit_tile",
    })
}

fn shape_label(shape: AvatarShape) -> String {
    tr(match shape {
        AvatarShape::Circle => "personalization.style.shape_circle",
        AvatarShape::Rounded => "personalization.style.shape_rounded",
        AvatarShape::Square => "personalization.style.shape_square",
    })
}

fn corners_label(corners: BubbleCorners) -> String {
    tr(match corners {
        BubbleCorners::Theme => "personalization.style.corners_theme",
        BubbleCorners::Square => "personalization.style.corners_square",
        BubbleCorners::Soft => "personalization.style.corners_soft",
        BubbleCorners::Round => "personalization.style.corners_round",
        BubbleCorners::Pill => "personalization.style.corners_pill",
    })
}

fn font_label(font: FontChoice) -> String {
    tr(match font {
        FontChoice::Default => "personalization.style.font_default",
        FontChoice::SegoeUi => "personalization.style.font_segoe",
        FontChoice::System => "personalization.style.font_system",
        FontChoice::Calibri => "personalization.style.font_calibri",
        FontChoice::Verdana => "personalization.style.font_verdana",
        FontChoice::Georgia => "personalization.style.font_georgia",
        FontChoice::Mono => "personalization.style.font_mono",
        FontChoice::Comic => "personalization.style.font_comic",
    })
}

fn entry_label(style: EntryStyle) -> String {
    tr(match style {
        EntryStyle::Subtle => "personalization.animations.entry_subtle",
        EntryStyle::Slide => "personalization.animations.entry_slide",
        EntryStyle::Pop => "personalization.animations.entry_pop",
        EntryStyle::None => "personalization.animations.entry_none",
    })
}

impl Render for PersonalizationView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = personalization::current();
        v_flex()
            .w_full()
            .child(self.color_section(&settings, cx))
            .child(self.looks_section(&settings, cx))
            .child(self.background_section(&settings))
            .child(self.style_section(&settings))
            .child(self.animations_section(&settings))
    }
}

#[cfg(test)]
mod tests {
    use super::hex_of;
    use crate::theme;

    #[test]
    fn colors_round_trip_through_hex() {
        for hex in [0x7c5cff, 0x00aff0, 0xffffff, 0x000000, 0x123456] {
            assert_eq!(hex_of(theme::color(hex)), hex);
        }
    }
}
