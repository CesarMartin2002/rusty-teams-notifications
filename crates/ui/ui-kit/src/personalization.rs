//! Look and feel choices beyond the color scheme: the theme (look), a custom accent, the
//! pattern behind the chats, shapes, the font, animations and chat background pictures.
//!
//! Kept in the local store as JSON and read on every render through `current()`.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use store::Store;

use crate::theme::{self, Pattern};

const META_KEY: &str = "personalization.settings";
const BACKGROUNDS_DIRECTORY: &str = "chat-backgrounds";
pub const MAX_BACKGROUND_BYTES: u64 = 25 * 1024 * 1024;
pub const BACKGROUND_EXTENSIONS: [&str; 6] = ["png", "jpg", "jpeg", "webp", "gif", "bmp"];
const MAX_BACKGROUND_SIDE: u32 = 16384;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AvatarShape {
    #[default]
    Circle,
    Rounded,
    Square,
}

impl AvatarShape {
    pub const ALL: [AvatarShape; 3] = [
        AvatarShape::Circle,
        AvatarShape::Rounded,
        AvatarShape::Square,
    ];

    /// Corner radius for an avatar of `size` pixels.
    pub fn radius(self, size: f32) -> f32 {
        match self {
            AvatarShape::Circle => size / 2.,
            AvatarShape::Rounded => (size * 0.24).max(3.),
            AvatarShape::Square => (size * 0.06).min(2.),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BubbleCorners {
    /// The theme's own (the app's when the theme has none).
    #[default]
    Theme,
    Square,
    Soft,
    Round,
    Pill,
}

impl BubbleCorners {
    pub const ALL: [BubbleCorners; 5] = [
        BubbleCorners::Theme,
        BubbleCorners::Square,
        BubbleCorners::Soft,
        BubbleCorners::Round,
        BubbleCorners::Pill,
    ];

    pub fn radius(self) -> Option<f32> {
        match self {
            BubbleCorners::Theme => theme::look().radius,
            BubbleCorners::Square => Some(3.),
            BubbleCorners::Soft => Some(8.),
            BubbleCorners::Round => Some(18.),
            BubbleCorners::Pill => Some(26.),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FontChoice {
    #[default]
    Default,
    SegoeUi,
    System,
    Calibri,
    Verdana,
    Georgia,
    Mono,
    Comic,
}

impl FontChoice {
    pub const ALL: [FontChoice; 8] = [
        FontChoice::Default,
        FontChoice::SegoeUi,
        FontChoice::System,
        FontChoice::Calibri,
        FontChoice::Verdana,
        FontChoice::Georgia,
        FontChoice::Mono,
        FontChoice::Comic,
    ];

    /// Font families to try, in order; empty for the app's bundled font.
    pub fn families(self) -> &'static [&'static str] {
        match self {
            FontChoice::Default => &[],
            FontChoice::SegoeUi => &["Segoe UI Variable Text", "Segoe UI"],
            FontChoice::System => &[
                "Segoe UI Variable Display",
                "Segoe UI",
                "Cantarell",
                "Ubuntu",
                "Noto Sans",
            ],
            FontChoice::Calibri => &["Calibri", "Carlito"],
            FontChoice::Verdana => &["Verdana", "DejaVu Sans"],
            FontChoice::Georgia => &["Georgia", "Gelasio", "DejaVu Serif"],
            FontChoice::Mono => &[
                "Cascadia Code",
                "Consolas",
                "JetBrains Mono",
                "DejaVu Sans Mono",
            ],
            FontChoice::Comic => &["Comic Sans MS", "Comic Neue"],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PatternStrength {
    Subtle,
    #[default]
    Normal,
    Strong,
}

impl PatternStrength {
    pub const ALL: [PatternStrength; 3] = [
        PatternStrength::Subtle,
        PatternStrength::Normal,
        PatternStrength::Strong,
    ];

    pub fn alpha(self) -> f32 {
        match self {
            PatternStrength::Subtle => 0.05,
            PatternStrength::Normal => 0.09,
            PatternStrength::Strong => 0.16,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EntryStyle {
    #[default]
    Subtle,
    Slide,
    Pop,
    None,
}

impl EntryStyle {
    pub const ALL: [EntryStyle; 4] = [
        EntryStyle::Subtle,
        EntryStyle::Slide,
        EntryStyle::Pop,
        EntryStyle::None,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackgroundFit {
    #[default]
    Cover,
    Contain,
    Tile,
}

impl BackgroundFit {
    pub const ALL: [BackgroundFit; 3] = [
        BackgroundFit::Cover,
        BackgroundFit::Contain,
        BackgroundFit::Tile,
    ];
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatBackground {
    /// The copy in the app's data folder.
    pub file: PathBuf,
    /// Name of the picked file, for settings.
    pub label: String,
    /// How much the theme ground covers the picture, in percent, so messages stay readable.
    #[serde(default = "default_dim")]
    pub dim: u8,
    #[serde(default)]
    pub fit: BackgroundFit,
}

fn default_dim() -> u8 {
    45
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatBackgroundEntry {
    pub chat_id: String,
    pub name: String,
    pub background: ChatBackground,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Personalization {
    pub look: String,
    pub custom_accent: u32,
    /// None follows the look's pattern.
    pub pattern: Option<String>,
    pub pattern_strength: PatternStrength,
    pub avatar_shape: AvatarShape,
    pub bubble_corners: BubbleCorners,
    pub font: FontChoice,
    /// Master switch for the animations below.
    pub animations: bool,
    pub message_entry: EntryStyle,
    pub chat_switch: bool,
    pub dialog_open: bool,
    pub animated_backdrop: bool,
    pub hover_lift: bool,
    /// For every chat without its own.
    pub chat_background: Option<ChatBackground>,
    pub chat_backgrounds: Vec<ChatBackgroundEntry>,
}

impl Default for Personalization {
    fn default() -> Self {
        Personalization {
            look: theme::derive::CLASSIC.id.to_owned(),
            custom_accent: theme::DEFAULT_CUSTOM_ACCENT,
            pattern: None,
            pattern_strength: PatternStrength::default(),
            avatar_shape: AvatarShape::default(),
            bubble_corners: BubbleCorners::default(),
            font: FontChoice::default(),
            animations: true,
            message_entry: EntryStyle::default(),
            chat_switch: true,
            dialog_open: true,
            animated_backdrop: false,
            hover_lift: true,
            chat_background: None,
            chat_backgrounds: Vec::new(),
        }
    }
}

impl Personalization {
    /// The pattern to draw: the chosen one, else the look's.
    pub fn pattern(&self) -> Pattern {
        if theme::shade() == theme::Shade::HighContrast {
            return Pattern::None;
        }
        self.pattern
            .as_deref()
            .and_then(Pattern::from_key)
            .unwrap_or(theme::look().pattern)
    }

    pub fn background_for(&self, chat_id: Option<&str>) -> Option<&ChatBackground> {
        chat_id
            .and_then(|id| {
                self.chat_backgrounds
                    .iter()
                    .find(|entry| entry.chat_id == id)
                    .map(|entry| &entry.background)
            })
            .or(self.chat_background.as_ref())
    }

    pub fn set_chat_background(
        &mut self,
        chat_id: &str,
        name: &str,
        background: Option<ChatBackground>,
    ) {
        self.chat_backgrounds
            .retain(|entry| entry.chat_id != chat_id);
        if let Some(background) = background {
            self.chat_backgrounds.push(ChatBackgroundEntry {
                chat_id: chat_id.to_owned(),
                name: name.to_owned(),
                background,
            });
            self.chat_backgrounds
                .sort_by_key(|entry| entry.name.to_lowercase());
        }
    }

    pub fn animate(&self, enabled: bool) -> bool {
        self.animations && enabled
    }

    fn normalized(mut self) -> Self {
        if theme::look_by_id(&self.look).is_none() {
            self.look = theme::derive::CLASSIC.id.to_owned();
        }
        self.custom_accent &= 0xffffff;
        if self
            .pattern
            .as_deref()
            .is_some_and(|key| Pattern::from_key(key).is_none())
        {
            self.pattern = None;
        }
        for entry in &mut self.chat_backgrounds {
            entry.background.dim = entry.background.dim.min(90);
        }
        if let Some(background) = &mut self.chat_background {
            background.dim = background.dim.min(90);
        }
        self
    }
}

static CURRENT: RwLock<Option<Arc<Personalization>>> = RwLock::new(None);

pub fn current() -> Arc<Personalization> {
    CURRENT
        .read()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone()
        .unwrap_or_else(|| Arc::new(Personalization::default()))
}

/// Makes `settings` the active ones, the theme's look and accent included.
pub fn activate(settings: Personalization) {
    theme::set_active_look(&settings.look);
    theme::set_custom_accent(settings.custom_accent);
    *CURRENT
        .write()
        .unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(Arc::new(settings));
}

pub fn load(store: &Store) -> Personalization {
    store
        .meta(META_KEY)
        .ok()
        .flatten()
        .and_then(|json| serde_json::from_str::<Personalization>(&json).ok())
        .unwrap_or_default()
        .normalized()
}

pub fn save(store: &Store, settings: &Personalization) {
    match serde_json::to_string(settings) {
        Ok(json) => {
            if let Err(error) = store.set_meta(META_KEY, &json) {
                log::warn!("personalization not saved: {error}");
            }
        }
        Err(error) => log::warn!("personalization not saved: {error}"),
    }
}

/// `#rrggbb` (or `rrggbb`) to a color.
pub fn parse_hex(text: &str) -> Option<u32> {
    let text = text.trim().trim_start_matches('#');
    (text.len() == 6 && text.chars().all(|c| c.is_ascii_hexdigit()))
        .then(|| u32::from_str_radix(text, 16).ok())
        .flatten()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundError {
    Format,
    TooLarge,
    Unreadable(String),
    NotAPicture,
    NoFolder,
    Write(String),
}

pub fn backgrounds_directory() -> Option<PathBuf> {
    store::account::process()
        .data_local_dir()
        .map(|directory| directory.join(BACKGROUNDS_DIRECTORY))
}

/// Checks a picked picture and copies it into `directory` under a name from its content.
pub fn import_background(
    source: &Path,
    directory: &Path,
) -> Result<ChatBackground, BackgroundError> {
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .filter(|extension| BACKGROUND_EXTENSIONS.contains(&extension.as_str()))
        .ok_or(BackgroundError::Format)?;
    let size = fs::metadata(source)
        .map_err(|error| BackgroundError::Unreadable(error.to_string()))?
        .len();
    if size > MAX_BACKGROUND_BYTES {
        return Err(BackgroundError::TooLarge);
    }
    let bytes = fs::read(source).map_err(|error| BackgroundError::Unreadable(error.to_string()))?;
    let mut reader = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .map_err(|_| BackgroundError::NotAPicture)?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_BACKGROUND_SIDE);
    limits.max_image_height = Some(MAX_BACKGROUND_SIDE);
    reader.limits(limits);
    let (width, height) = reader
        .into_dimensions()
        .map_err(|_| BackgroundError::NotAPicture)?;
    if width == 0 || height == 0 {
        return Err(BackgroundError::NotAPicture);
    }
    let digest = Sha256::digest(&bytes);
    let name: String = digest[..12]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    let file = directory.join(format!("{name}.{extension}"));
    if fs::read(&file).ok().as_deref() != Some(bytes.as_slice()) {
        fs::create_dir_all(directory).map_err(|error| BackgroundError::Write(error.to_string()))?;
        let partial = directory.join(format!("{name}.{extension}.partial"));
        fs::write(&partial, &bytes)
            .and_then(|()| fs::rename(&partial, &file))
            .map_err(|error| BackgroundError::Write(error.to_string()))?;
    }
    Ok(ChatBackground {
        file,
        label: source
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        dim: default_dim(),
        fit: BackgroundFit::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_bad_values_fall_back() {
        let mut settings = Personalization {
            look: "forest".into(),
            custom_accent: 0x123456,
            pattern: Some("stars".into()),
            font: FontChoice::Georgia,
            ..Personalization::default()
        };
        settings.set_chat_background(
            "19:abc@thread.v2",
            "Equipo",
            Some(ChatBackground {
                file: PathBuf::from("/x/fondo.png"),
                label: "fondo.png".into(),
                dim: 30,
                fit: BackgroundFit::Tile,
            }),
        );
        let json = serde_json::to_string(&settings).unwrap();
        assert_eq!(
            serde_json::from_str::<Personalization>(&json).unwrap(),
            settings
        );
        let odd: Personalization = serde_json::from_str(
            r#"{"look":"nope","pattern":"zigzag","custom_accent":4294967295}"#,
        )
        .unwrap();
        let odd = odd.normalized();
        assert_eq!(odd.look, "classic");
        assert_eq!(odd.pattern, None);
        assert_eq!(odd.custom_accent, 0xffffff);
        assert!(odd.animations);
    }

    #[test]
    fn a_chat_background_wins_over_the_one_for_every_chat() {
        let background = |name: &str| ChatBackground {
            file: PathBuf::from(name),
            label: name.into(),
            dim: 40,
            fit: BackgroundFit::Cover,
        };
        let mut settings = Personalization {
            chat_background: Some(background("todos.png")),
            ..Personalization::default()
        };
        settings.set_chat_background("a", "A", Some(background("a.png")));
        assert_eq!(settings.background_for(Some("a")).unwrap().label, "a.png");
        assert_eq!(
            settings.background_for(Some("b")).unwrap().label,
            "todos.png"
        );
        assert_eq!(settings.background_for(None).unwrap().label, "todos.png");
        settings.set_chat_background("a", "A", None);
        assert_eq!(
            settings.background_for(Some("a")).unwrap().label,
            "todos.png"
        );
    }

    #[test]
    fn hex_colors_parse_with_or_without_hash() {
        assert_eq!(parse_hex("#7C5CFF"), Some(0x7c5cff));
        assert_eq!(parse_hex("00aff0"), Some(0x00aff0));
        assert_eq!(parse_hex("#12345"), None);
        assert_eq!(parse_hex("zzzzzz"), None);
    }

    #[test]
    fn avatar_shapes_and_corners_give_sane_radii() {
        assert_eq!(AvatarShape::Circle.radius(32.), 16.);
        assert!(AvatarShape::Rounded.radius(32.) < 16.);
        assert!(AvatarShape::Square.radius(32.) <= 2.);
        assert_eq!(BubbleCorners::Pill.radius(), Some(26.));
    }

    #[test]
    fn a_picture_is_copied_and_junk_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let source = folder.path().join("playa.png");
        let mut png = Vec::new();
        image::RgbImage::from_pixel(4, 3, image::Rgb([10, 120, 200]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        fs::write(&source, &png).unwrap();
        let target = folder.path().join("store");
        let background = import_background(&source, &target).unwrap();
        assert_eq!(background.label, "playa.png");
        assert_eq!(fs::read(&background.file).unwrap(), png);
        let junk = folder.path().join("falsa.jpg");
        fs::write(&junk, b"no soy una imagen").unwrap();
        assert_eq!(
            import_background(&junk, &target),
            Err(BackgroundError::NotAPicture)
        );
        assert_eq!(
            import_background(&folder.path().join("doc.pdf"), &target),
            Err(BackgroundError::Format)
        );
    }
}
