//! Palettes built from a few seed colors: the custom accent and the looks (themes).
//!
//! Every built palette keeps the readability rules of the hand-made ones (contrast of text on
//! every surface, of the text on accent fills and of the meta line in own bubbles): colors are
//! nudged lighter or darker until they pass, so any picked color gives a usable palette.

use super::schemes::{Palette, Shade};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hsl {
    pub h: f32,
    pub s: f32,
    pub l: f32,
}

pub fn to_hsl(hex: u32) -> Hsl {
    let r = ((hex >> 16) & 0xff) as f32 / 255.;
    let g = ((hex >> 8) & 0xff) as f32 / 255.;
    let b = (hex & 0xff) as f32 / 255.;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let l = (max + min) / 2.;
    if (max - min).abs() < f32::EPSILON {
        return Hsl { h: 0., s: 0., l };
    }
    let d = max - min;
    let s = if l > 0.5 {
        d / (2. - max - min)
    } else {
        d / (max + min)
    };
    let h = if max == r {
        (g - b) / d + if g < b { 6. } else { 0. }
    } else if max == g {
        (b - r) / d + 2.
    } else {
        (r - g) / d + 4.
    };
    Hsl { h: h * 60., s, l }
}

pub fn from_hsl(hsl: Hsl) -> u32 {
    let (h, s, l) = (
        hsl.h.rem_euclid(360.) / 360.,
        hsl.s.clamp(0., 1.),
        hsl.l.clamp(0., 1.),
    );
    let channel = |t: f32| -> f32 {
        if s == 0. {
            return l;
        }
        let q = if l < 0.5 { l * (1. + s) } else { l + s - l * s };
        let p = 2. * l - q;
        let mut t = t;
        if t < 0. {
            t += 1.;
        }
        if t > 1. {
            t -= 1.;
        }
        if t < 1. / 6. {
            p + (q - p) * 6. * t
        } else if t < 0.5 {
            q
        } else if t < 2. / 3. {
            p + (q - p) * (2. / 3. - t) * 6.
        } else {
            p
        }
    };
    let byte = |value: f32| (value * 255.).round().clamp(0., 255.) as u32;
    (byte(channel(h + 1. / 3.)) << 16) | (byte(channel(h)) << 8) | byte(channel(h - 1. / 3.))
}

fn hsl(h: f32, s: f32, l: f32) -> u32 {
    from_hsl(Hsl { h, s, l })
}

fn linear(hex: u32, shift: u32) -> f64 {
    let value = f64::from((hex >> shift) & 0xff) / 255.;
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

pub fn luminance(hex: u32) -> f64 {
    0.2126 * linear(hex, 16) + 0.7152 * linear(hex, 8) + 0.0722 * linear(hex, 0)
}

pub fn contrast(first: u32, second: u32) -> f64 {
    let (first, second) = (luminance(first), luminance(second));
    (first.max(second) + 0.05) / (first.min(second) + 0.05)
}

/// `color` made lighter (`up`) or darker step by step until it reaches `minimum` against
/// every ground, or the end of the range.
fn readable(color: u32, grounds: &[u32], minimum: f64, up: bool) -> u32 {
    let mut value = to_hsl(color);
    for _ in 0..100 {
        let hex = from_hsl(value);
        if grounds
            .iter()
            .all(|ground| contrast(hex, *ground) >= minimum)
        {
            return hex;
        }
        value.l = if up { value.l + 0.01 } else { value.l - 0.01 };
        if !(0. ..=1.).contains(&value.l) {
            break;
        }
    }
    if up { 0xffffff } else { 0x000000 }
}

fn mix(first: u32, second: u32, amount: f32) -> u32 {
    let channel = |shift: u32| {
        let a = ((first >> shift) & 0xff) as f32;
        let b = ((second >> shift) & 0xff) as f32;
        ((a + (b - a) * amount).round() as u32) << shift
    };
    channel(16) | channel(8) | channel(0)
}

fn with_alpha(hex: u32, alpha: u32) -> u32 {
    (hex << 8) | (alpha & 0xff)
}

/// Gray ramps of the hand-made Rusty Teams palettes, as lightness, so a hue can tint them.
struct Ramp {
    background: f32,
    surface: f32,
    reply_surface: f32,
    row_hover: f32,
    surface_raised: f32,
    popup: f32,
    popup_hover: f32,
    popup_nested: f32,
    popup_nested_hover: f32,
    border: f32,
    border_strong: f32,
    foreground: f32,
    text_strong: f32,
    text_soft: f32,
    text_muted: f32,
    text_faint: f32,
    badge_muted: f32,
}

const DARK_RAMP: Ramp = Ramp {
    background: 0.06,
    surface: 0.087,
    reply_surface: 0.103,
    row_hover: 0.115,
    surface_raised: 0.143,
    popup: 0.18,
    popup_hover: 0.226,
    popup_nested: 0.235,
    popup_nested_hover: 0.285,
    border: 0.153,
    border_strong: 0.255,
    foreground: 0.957,
    text_strong: 0.9,
    text_soft: 0.84,
    text_muted: 0.64,
    text_faint: 0.57,
    badge_muted: 0.255,
};

const LIGHT_RAMP: Ramp = Ramp {
    background: 0.915,
    surface: 0.957,
    reply_surface: 0.978,
    row_hover: 0.985,
    surface_raised: 1.,
    popup: 1.,
    popup_hover: 0.947,
    popup_nested: 1.,
    popup_nested_hover: 0.925,
    border: 0.89,
    border_strong: 0.825,
    foreground: 0.1,
    text_strong: 0.16,
    text_soft: 0.26,
    text_muted: 0.38,
    text_faint: 0.43,
    badge_muted: 0.825,
};

/// A ground tinted with `hue`: `tint` is the saturation of the surfaces.
pub fn neutrals(base: &Palette, shade: Shade, hue: f32, tint: f32) -> Palette {
    let ramp = if shade.is_dark() {
        &DARK_RAMP
    } else {
        &LIGHT_RAMP
    };
    // Very light grounds take less tint, or white turns into pastel.
    let ground = |l: f32| {
        let s = if l > 0.97 { tint * 0.35 } else { tint };
        hsl(hue, s, l)
    };
    let text = |l: f32| hsl(hue, tint * 0.4, l);
    Palette {
        shade,
        background: ground(ramp.background),
        surface: ground(ramp.surface),
        reply_surface: ground(ramp.reply_surface),
        row_hover: ground(ramp.row_hover),
        surface_raised: ground(ramp.surface_raised),
        popup: ground(ramp.popup),
        popup_hover: ground(ramp.popup_hover),
        popup_nested: ground(ramp.popup_nested),
        popup_nested_hover: ground(ramp.popup_nested_hover),
        border: ground(ramp.border),
        border_strong: ground(ramp.border_strong),
        foreground: text(ramp.foreground),
        text_strong: text(ramp.text_strong),
        text_soft: text(ramp.text_soft),
        text_muted: text(ramp.text_muted),
        text_faint: text(ramp.text_faint),
        badge_muted: ground(ramp.badge_muted),
        bubble_other: ground(ramp.surface_raised),
        ..base.clone()
    }
}

/// `base` with every accent-derived color taken from `accent`, kept readable.
pub fn with_accent(base: &Palette, accent: u32) -> Palette {
    let dark = base.shade.is_dark();
    let seed = to_hsl(accent);
    let (h, s) = (seed.h, seed.s.max(0.05));
    let tint_s = (s * 0.55).min(0.55);
    let bubble_own = if dark {
        hsl(h, tint_s, 0.17)
    } else {
        hsl(h, (s * 0.7).min(0.75), 0.92)
    };
    let mut palette = Palette {
        bubble_own,
        reaction_on_own: if dark {
            hsl(h, tint_s, 0.26)
        } else {
            hsl(h, (s * 0.6).min(0.7), 0.84)
        },
        mention_background: if dark {
            mix(base.background, accent, 0.16)
        } else {
            mix(0xffffff, accent, 0.12)
        },
        mention_background_own: if dark {
            hsl(h, tint_s, 0.11)
        } else {
            hsl(h, (s * 0.6).min(0.7), 0.84)
        },
        rule_own: if dark {
            hsl(h, tint_s, 0.28)
        } else {
            hsl(h, (s * 0.6).min(0.7), 0.8)
        },
        toast_mention: if dark {
            hsl(h, tint_s * 0.8, 0.13)
        } else {
            hsl(h, (s * 0.7).min(0.75), 0.95)
        },
        ..base.clone()
    };
    // On accent fills: dark text on a light accent, white on a dark one.
    let white_wins = contrast(0xffffff, accent) >= contrast(0x101012, accent);
    let on_accent = if white_wins { 0xffffff } else { 0x101012 };
    let accent = readable(accent, &[on_accent], 4.5, !white_wins);
    palette.accent = accent;
    palette.on_accent = on_accent;
    let accent_hsl = to_hsl(accent);
    palette.accent_strong = hsl(
        accent_hsl.h,
        accent_hsl.s,
        accent_hsl.l - if dark { 0.12 } else { 0.08 },
    );
    let grounds = [
        palette.background,
        palette.surface,
        palette.reply_surface,
        palette.row_hover,
        palette.surface_raised,
        palette.popup,
        palette.bubble_other,
        palette.bubble_own,
    ];
    palette.accent_text = readable(accent, &grounds, 3.2, dark);
    palette.accent_soft = if dark {
        hsl(h, (s * 0.8).min(0.85), 0.82)
    } else {
        readable(hsl(h, s, 0.3), &grounds, 4.5, false)
    };
    palette.own_read = palette.accent_soft;
    palette.own_meta = readable(
        hsl(h, (s * 0.3).min(0.35), if dark { 0.72 } else { 0.35 }),
        &[palette.bubble_own],
        3.2,
        dark,
    );
    palette.drop_background = with_alpha(accent, 0x14);
    palette.selection = with_alpha(accent, if dark { 0x66 } else { 0x40 });
    // Text on every ground, bubbles included, stays readable.
    for (field, minimum) in [(0usize, 4.6), (1, 4.6), (2, 3.1), (3, 2.6)] {
        let value = match field {
            0 => palette.foreground,
            1 => palette.text_soft,
            2 => palette.text_muted,
            _ => palette.text_faint,
        };
        let fixed = readable(value, &grounds, minimum, dark);
        match field {
            0 => palette.foreground = fixed,
            1 => palette.text_soft = fixed,
            2 => palette.text_muted = fixed,
            _ => palette.text_faint = fixed,
        }
    }
    palette
}

/// The pattern drawn behind the chat and the window of a look.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pattern {
    None,
    Dots,
    Grid,
    Diagonal,
    Waves,
    Bubbles,
    Leaves,
    WoodGrain,
    Stars,
    Petals,
    Synthwave,
    Blobs,
    Rain,
    Lines,
    Dunes,
    Hexagons,
    Snow,
    Beans,
    Clouds,
}

impl Pattern {
    pub const ALL: [Pattern; 19] = [
        Pattern::None,
        Pattern::Dots,
        Pattern::Grid,
        Pattern::Diagonal,
        Pattern::Waves,
        Pattern::Bubbles,
        Pattern::Leaves,
        Pattern::WoodGrain,
        Pattern::Stars,
        Pattern::Petals,
        Pattern::Synthwave,
        Pattern::Blobs,
        Pattern::Rain,
        Pattern::Lines,
        Pattern::Dunes,
        Pattern::Hexagons,
        Pattern::Snow,
        Pattern::Beans,
        Pattern::Clouds,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Pattern::None => "none",
            Pattern::Dots => "dots",
            Pattern::Grid => "grid",
            Pattern::Diagonal => "diagonal",
            Pattern::Waves => "waves",
            Pattern::Bubbles => "bubbles",
            Pattern::Leaves => "leaves",
            Pattern::WoodGrain => "wood",
            Pattern::Stars => "stars",
            Pattern::Petals => "petals",
            Pattern::Synthwave => "synthwave",
            Pattern::Blobs => "blobs",
            Pattern::Rain => "rain",
            Pattern::Lines => "lines",
            Pattern::Dunes => "dunes",
            Pattern::Hexagons => "hexagons",
            Pattern::Snow => "snow",
            Pattern::Beans => "beans",
            Pattern::Clouds => "clouds",
        }
    }

    pub fn from_key(key: &str) -> Option<Pattern> {
        Pattern::ALL
            .into_iter()
            .find(|pattern| pattern.key() == key)
    }
}

/// A theme: tinted grounds, an accent, a pattern and how glassy the surfaces are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub id: &'static str,
    /// Locale key of its name.
    pub name_key: &'static str,
    /// None keeps the chosen color scheme's own grounds.
    pub hue: Option<f32>,
    pub tint_dark: f32,
    pub tint_light: f32,
    pub accent: u32,
    pub pattern: Pattern,
    /// Surfaces let the backdrop show through (glassmorphism).
    pub glass: bool,
    /// Radius of the chat bubbles and cards, in pixels; None keeps the app's own.
    pub radius: Option<f32>,
    /// Two colors of the backdrop gradient (dark, light); 0 for none.
    pub glow: [u32; 2],
}

pub const CLASSIC: Look = Look {
    id: "classic",
    name_key: "personalization.looks.classic",
    hue: None,
    tint_dark: 0.,
    tint_light: 0.,
    accent: 0,
    pattern: Pattern::None,
    glass: false,
    radius: None,
    glow: [0, 0],
};

const fn look(
    id: &'static str,
    name_key: &'static str,
    hue: f32,
    tints: (f32, f32),
    accent: u32,
    pattern: Pattern,
) -> Look {
    Look {
        id,
        name_key,
        hue: Some(hue),
        tint_dark: tints.0,
        tint_light: tints.1,
        accent,
        pattern,
        glass: false,
        radius: None,
        glow: [0, 0],
    }
}

pub const LOOKS: [Look; 17] = [
    CLASSIC,
    Look {
        radius: Some(18.),
        glow: [0x0a4f7a, 0xbfe9ff],
        ..look(
            "skype",
            "personalization.looks.skype",
            200.,
            (0.22, 0.55),
            0x00aff0,
            Pattern::Clouds,
        )
    },
    Look {
        glass: true,
        radius: Some(16.),
        glow: [0x7c3aed, 0xc4b5fd],
        ..look(
            "glass",
            "personalization.looks.glass",
            255.,
            (0.25, 0.35),
            0x8b5cf6,
            Pattern::Blobs,
        )
    },
    look(
        "rustic",
        "personalization.looks.rustic",
        28.,
        (0.22, 0.3),
        0xb5651d,
        Pattern::WoodGrain,
    ),
    look(
        "forest",
        "personalization.looks.forest",
        135.,
        (0.2, 0.22),
        0x2e8b57,
        Pattern::Leaves,
    ),
    Look {
        glow: [0x075985, 0xbae6fd],
        ..look(
            "ocean",
            "personalization.looks.ocean",
            205.,
            (0.3, 0.35),
            0x0ea5e9,
            Pattern::Waves,
        )
    },
    Look {
        glow: [0x9a3412, 0xfed7aa],
        ..look(
            "sunset",
            "personalization.looks.sunset",
            18.,
            (0.25, 0.4),
            0xf97316,
            Pattern::Dunes,
        )
    },
    Look {
        radius: Some(16.),
        ..look(
            "sakura",
            "personalization.looks.sakura",
            335.,
            (0.18, 0.4),
            0xec4899,
            Pattern::Petals,
        )
    },
    look(
        "nordic",
        "personalization.looks.nordic",
        215.,
        (0.18, 0.2),
        0x5e81ac,
        Pattern::Snow,
    ),
    Look {
        glow: [0x6b21a8, 0xf5d0fe],
        ..look(
            "synthwave",
            "personalization.looks.synthwave",
            275.,
            (0.38, 0.3),
            0xff2fb4,
            Pattern::Synthwave,
        )
    },
    look(
        "lavender",
        "personalization.looks.lavender",
        265.,
        (0.18, 0.3),
        0x9d7cd8,
        Pattern::Dots,
    ),
    look(
        "coffee",
        "personalization.looks.coffee",
        25.,
        (0.18, 0.25),
        0x8b5a2b,
        Pattern::Beans,
    ),
    Look {
        radius: Some(4.),
        ..look(
            "terminal",
            "personalization.looks.terminal",
            130.,
            (0.15, 0.1),
            0x22c55e,
            Pattern::Rain,
        )
    },
    look(
        "paper",
        "personalization.looks.paper",
        42.,
        (0.12, 0.35),
        0x2563eb,
        Pattern::Lines,
    ),
    Look {
        glow: [0x312e81, 0xc7d2fe],
        ..look(
            "midnight",
            "personalization.looks.midnight",
            232.,
            (0.32, 0.25),
            0x6366f1,
            Pattern::Stars,
        )
    },
    look(
        "honey",
        "personalization.looks.honey",
        40.,
        (0.3, 0.45),
        0xd97706,
        Pattern::Hexagons,
    ),
    look(
        "blueprint",
        "personalization.looks.blueprint",
        212.,
        (0.45, 0.3),
        0x3b82f6,
        Pattern::Grid,
    ),
];

pub fn look_by_id(id: &str) -> Option<&'static Look> {
    LOOKS.iter().find(|look| look.id == id)
}

/// The palette of `look` in `shade` over the scheme palette `base`, with `accent`
/// (None: the look's own accent, or the scheme's for the classic look).
pub fn build(base: &Palette, look: &Look, shade: Shade, accent: Option<u32>) -> Palette {
    let grounds = match look.hue {
        Some(hue) => neutrals(
            base,
            shade,
            hue,
            if shade.is_dark() {
                look.tint_dark
            } else {
                look.tint_light
            },
        ),
        None => base.clone(),
    };
    match accent.or((look.hue.is_some()).then_some(look.accent)) {
        Some(accent) => with_accent(&grounds, accent),
        None => grounds,
    }
}
