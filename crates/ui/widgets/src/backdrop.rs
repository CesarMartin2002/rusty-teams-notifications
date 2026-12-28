//! What is painted behind the window and behind a chat's messages: the look's glow and
//! pattern, or a picture the user chose for the chat.

use std::sync::OnceLock;
use std::time::Instant;

use crate::personalization::{self, BackgroundFit, ChatBackground, Personalization};
use gpui_kit::*;

use crate::theme::{self, Pattern};
use app_ui_kit::image_memory::bounded;

const TILE_SIDE: f32 = 260.;
/// Painted patterns stop being drawn past this many shapes, whatever the window size.
const MAX_SHAPES: usize = 6000;

fn clock() -> f32 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

/// A stable pseudo-random number in 0..1 for a cell.
fn noise(a: i64, b: i64, salt: u32) -> f32 {
    let mut value = (a as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (b as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f)
        ^ u64::from(salt).wrapping_mul(0x1656_67b1_9e37_79f9);
    value ^= value >> 33;
    value = value.wrapping_mul(0xff51_afd7_ed55_8ccd);
    value ^= value >> 33;
    (value % 10_000) as f32 / 10_000.
}

struct Painter<'a> {
    window: &'a mut Window,
    origin: Point<Pixels>,
    width: f32,
    height: f32,
    shapes: usize,
}

impl Painter<'_> {
    fn at(&self, x: f32, y: f32) -> Point<Pixels> {
        point(self.origin.x + px(x), self.origin.y + px(y))
    }

    fn budget(&mut self) -> bool {
        self.shapes += 1;
        self.shapes <= MAX_SHAPES
    }

    fn circle(&mut self, x: f32, y: f32, radius: f32, color: Hsla) {
        if radius <= 0. || !self.budget() {
            return;
        }
        let bounds = Bounds::new(
            self.at(x - radius, y - radius),
            size(px(radius * 2.), px(radius * 2.)),
        );
        self.window
            .paint_quad(fill(bounds, color).corner_radii(px(radius)));
    }

    fn ring(&mut self, x: f32, y: f32, radius: f32, width: f32, color: Hsla) {
        if radius <= 0. || !self.budget() {
            return;
        }
        let bounds = Bounds::new(
            self.at(x - radius, y - radius),
            size(px(radius * 2.), px(radius * 2.)),
        );
        self.window.paint_quad(quad(
            bounds,
            px(radius),
            transparent_black(),
            px(width),
            color,
            BorderStyle::Solid,
        ));
    }

    /// A soft spot: stacked circles fading out, for glows.
    fn glow(&mut self, x: f32, y: f32, radius: f32, color: Hsla, strength: f32) {
        const LAYERS: usize = 10;
        for layer in 0..LAYERS {
            let share = 1. - layer as f32 / LAYERS as f32;
            self.circle(
                x,
                y,
                radius * share,
                color.opacity(strength / LAYERS as f32 * 1.6),
            );
        }
    }

    fn rect(&mut self, x: f32, y: f32, width: f32, height: f32, color: Hsla) {
        if !self.budget() {
            return;
        }
        let bounds = Bounds::new(self.at(x, y), size(px(width), px(height)));
        self.window.paint_quad(fill(bounds, color));
    }

    fn stroke(&mut self, width: f32, color: Hsla, draw: impl FnOnce(&mut PathBuilder, &Self)) {
        let mut builder = PathBuilder::stroke(px(width));
        draw(&mut builder, self);
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, color);
        }
    }

    fn filled(&mut self, color: Hsla, draw: impl FnOnce(&mut PathBuilder, &Self)) {
        let mut builder = PathBuilder::fill();
        draw(&mut builder, self);
        if let Ok(path) = builder.build() {
            self.window.paint_path(path, color);
        }
    }
}

fn ellipse_points(
    painter: &Painter,
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
    angle: f32,
) -> Vec<Point<Pixels>> {
    (0..14)
        .map(|index| {
            let t = index as f32 / 14. * std::f32::consts::TAU;
            let (ex, ey) = (rx * t.cos(), ry * t.sin());
            let (sin, cos) = angle.sin_cos();
            painter.at(x + ex * cos - ey * sin, y + ex * sin + ey * cos)
        })
        .collect()
}

fn paint_pattern(painter: &mut Painter, pattern: Pattern, ink: Hsla, accent: Hsla, time: f32) {
    let (width, height) = (painter.width, painter.height);
    match pattern {
        Pattern::None => {}
        Pattern::Dots => {
            let step = 22.;
            let shift = (time * 6.) % step;
            let mut y = -step + shift;
            while y < height + step {
                let mut x = -step + shift;
                while x < width + step {
                    painter.circle(x, y, 1.7, ink);
                    x += step;
                }
                y += step;
            }
        }
        Pattern::Grid => {
            let step = 28.;
            let shift = (time * 5.) % step;
            painter.stroke(1., ink, |builder, painter| {
                let mut x = shift;
                while x < width {
                    builder.move_to(painter.at(x, 0.));
                    builder.line_to(painter.at(x, height));
                    x += step;
                }
                let mut y = shift;
                while y < height {
                    builder.move_to(painter.at(0., y));
                    builder.line_to(painter.at(width, y));
                    y += step;
                }
            });
            let mut y = shift;
            while y < height {
                let mut x = shift;
                while x < width {
                    if noise((x / step) as i64, (y / step) as i64, 3) > 0.93 {
                        painter.circle(x, y, 2.5, accent);
                    }
                    x += step;
                }
                y += step;
            }
        }
        Pattern::Diagonal => {
            let step = 18.;
            let shift = (time * 8.) % step;
            painter.stroke(1.2, ink, |builder, painter| {
                let mut x = -height + shift;
                while x < width {
                    builder.move_to(painter.at(x, 0.));
                    builder.line_to(painter.at(x + height, height));
                    x += step;
                }
            });
        }
        Pattern::Waves | Pattern::Dunes => {
            let (step, amplitude, length) = if pattern == Pattern::Waves {
                (34., 7., 90.)
            } else {
                (60., 18., 260.)
            };
            let phase = time * 20.;
            let mut row = 0;
            let mut y = step / 2.;
            while y < height + step {
                let color = if pattern == Pattern::Dunes && row % 3 == 0 {
                    accent
                } else {
                    ink
                };
                let offset = if row % 2 == 0 { 0. } else { length / 2. };
                painter.stroke(1.5, color, |builder, painter| {
                    let mut x = -length - offset + phase % length;
                    builder.move_to(painter.at(x, y));
                    while x < width + length {
                        builder.curve_to(
                            painter.at(x + length / 2., y),
                            painter.at(x + length / 4., y - amplitude),
                        );
                        builder.curve_to(
                            painter.at(x + length, y),
                            painter.at(x + length * 0.75, y + amplitude),
                        );
                        x += length;
                    }
                });
                y += step;
                row += 1;
            }
        }
        Pattern::Bubbles | Pattern::Snow | Pattern::Stars | Pattern::Petals | Pattern::Clouds => {
            let step = match pattern {
                Pattern::Clouds => 150.,
                Pattern::Petals => 90.,
                Pattern::Bubbles => 70.,
                _ => 44.,
            };
            let fall = match pattern {
                Pattern::Snow => time * 18.,
                Pattern::Petals => time * 12.,
                Pattern::Bubbles => -time * 10.,
                Pattern::Clouds => 0.,
                _ => 0.,
            };
            let drift = if pattern == Pattern::Clouds {
                time * 9.
            } else {
                0.
            };
            let rows = (height / step).ceil() as i64 + 2;
            let cols = (width / step).ceil() as i64 + 2;
            let row_shift = (fall / step).floor() as i64;
            let y_shift = fall.rem_euclid(step);
            let col_shift = (drift / step).floor() as i64;
            let x_shift = drift.rem_euclid(step);
            for row in -1..rows {
                for col in -1..cols {
                    let (cell_row, cell_col) = (row - row_shift, col - col_shift);
                    let seed = noise(cell_col, cell_row, pattern as u32);
                    let x = col as f32 * step + x_shift + noise(cell_col, cell_row, 11) * step;
                    let y = row as f32 * step + y_shift + noise(cell_col, cell_row, 12) * step;
                    match pattern {
                        Pattern::Bubbles => {
                            let radius = 4. + seed * 18.;
                            painter.ring(x, y, radius, 1.2, ink);
                            if seed > 0.7 {
                                painter.circle(
                                    x - radius * 0.35,
                                    y - radius * 0.35,
                                    radius * 0.18,
                                    ink,
                                );
                            }
                        }
                        Pattern::Snow => {
                            if seed > 0.82 {
                                let arm = 5. + seed * 4.;
                                painter.stroke(1.1, ink, |builder, painter| {
                                    for spoke in 0..3 {
                                        let angle =
                                            spoke as f32 * std::f32::consts::PI / 3. + time * 0.3;
                                        let (sin, cos) = angle.sin_cos();
                                        builder.move_to(painter.at(x - cos * arm, y - sin * arm));
                                        builder.line_to(painter.at(x + cos * arm, y + sin * arm));
                                    }
                                });
                            } else {
                                painter.circle(x, y, 1. + seed * 2.2, ink);
                            }
                        }
                        Pattern::Stars => {
                            let twinkle = 0.6 + 0.4 * (time * 2. + seed * 40.).sin();
                            if seed > 0.9 {
                                let arm = 4. + seed * 3.;
                                painter.filled(accent.opacity(twinkle), |builder, painter| {
                                    let points: Vec<_> = (0..8)
                                        .map(|index| {
                                            let angle = index as f32 * std::f32::consts::FRAC_PI_4;
                                            let reach =
                                                if index % 2 == 0 { arm } else { arm * 0.28 };
                                            painter.at(
                                                x + angle.cos() * reach,
                                                y + angle.sin() * reach,
                                            )
                                        })
                                        .collect();
                                    builder.add_polygon(&points, true);
                                });
                            } else {
                                painter.circle(x, y, 0.6 + seed, ink.opacity(twinkle));
                            }
                        }
                        Pattern::Petals => {
                            if seed > 0.55 {
                                let radius = 3. + seed * 3.;
                                let turn = seed * 6. + time * 0.4;
                                for petal in 0..5 {
                                    let angle = turn + petal as f32 * std::f32::consts::TAU / 5.;
                                    painter.circle(
                                        x + angle.cos() * radius * 1.2,
                                        y + angle.sin() * radius * 1.2,
                                        radius,
                                        accent,
                                    );
                                }
                                painter.circle(x, y, radius * 0.7, ink);
                            }
                        }
                        _ => {
                            if seed > 0.45 {
                                let radius = 12. + seed * 14.;
                                for (dx, dy, share) in [
                                    (0., 0., 1.),
                                    (-radius, radius * 0.3, 0.7),
                                    (radius, radius * 0.35, 0.75),
                                    (radius * 0.4, -radius * 0.45, 0.8),
                                ] {
                                    painter.circle(
                                        x + dx,
                                        y + dy,
                                        radius * share,
                                        accent.opacity(0.45),
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
        Pattern::Leaves => {
            let step = 70.;
            let sway = (time * 0.8).sin() * 0.25;
            let cols = (width / step).ceil() as i64 + 1;
            let rows = (height / step).ceil() as i64 + 1;
            for row in 0..rows {
                for col in 0..cols {
                    let seed = noise(col, row, 21);
                    if seed < 0.35 {
                        continue;
                    }
                    let x = col as f32 * step + noise(col, row, 22) * step;
                    let y = row as f32 * step + noise(col, row, 23) * step;
                    let angle = seed * std::f32::consts::TAU + sway;
                    let length = 10. + seed * 12.;
                    let (sin, cos) = angle.sin_cos();
                    let tip = (x + cos * length, y + sin * length);
                    let side = (-sin * length * 0.45, cos * length * 0.45);
                    let color = if seed > 0.8 { accent } else { ink };
                    painter.filled(color, |builder, painter| {
                        builder.move_to(painter.at(x, y));
                        builder.curve_to(
                            painter.at(tip.0, tip.1),
                            painter.at(
                                x + cos * length * 0.5 + side.0,
                                y + sin * length * 0.5 + side.1,
                            ),
                        );
                        builder.curve_to(
                            painter.at(x, y),
                            painter.at(
                                x + cos * length * 0.5 - side.0,
                                y + sin * length * 0.5 - side.1,
                            ),
                        );
                        builder.close();
                    });
                }
            }
        }
        Pattern::WoodGrain => {
            let mut y = 6.;
            let mut row = 0i64;
            while y < height + 20. {
                let gap = 9. + noise(row, 0, 31) * 14.;
                painter.stroke(1. + noise(row, 1, 32) * 1.2, ink, |builder, painter| {
                    let mut x = -40.;
                    builder.move_to(painter.at(x, y));
                    while x < width + 40. {
                        let wobble = (noise(row, (x / 80.) as i64, 33) - 0.5) * 6.;
                        builder.curve_to(
                            painter.at(x + 80., y + wobble * 0.3),
                            painter.at(x + 40., y + wobble),
                        );
                        x += 80.;
                    }
                });
                if noise(row, 2, 34) > 0.75 {
                    let knot_x = noise(row, 3, 35) * width;
                    for ring in 1..4 {
                        painter.ring(knot_x, y, ring as f32 * 3.5, 1., accent);
                    }
                }
                y += gap;
                row += 1;
            }
        }
        Pattern::Synthwave => {
            let horizon = height * 0.62;
            let sun_radius = (width.min(height) * 0.18).max(40.);
            painter.glow(
                width * 0.5,
                horizon - sun_radius * 0.35,
                sun_radius * 1.6,
                accent,
                0.5,
            );
            painter.circle(
                width * 0.5,
                horizon - sun_radius * 0.35,
                sun_radius,
                accent.opacity(0.5),
            );
            let mut band = 0.;
            while band < sun_radius {
                let y = horizon - sun_radius * 0.35 + band;
                painter.rect(
                    width * 0.5 - sun_radius,
                    y,
                    sun_radius * 2.,
                    2. + band * 0.06,
                    theme::background().opacity(0.7),
                );
                band += 9.;
            }
            painter.rect(
                0.,
                horizon,
                width,
                height - horizon,
                theme::background().opacity(0.6),
            );
            let travel = (time * 30.) % 30.;
            painter.stroke(1.3, accent, |builder, painter| {
                let mut depth = 1.;
                let mut y = horizon;
                while y < height {
                    builder.move_to(painter.at(0., y));
                    builder.line_to(painter.at(width, y));
                    depth *= 1.25;
                    y = horizon + (depth - 1.) * 12. + travel * depth * 0.1;
                }
                let lines = 16;
                for index in 0..=lines {
                    let share = index as f32 / lines as f32;
                    builder
                        .move_to(painter.at(width * 0.5 + (share - 0.5) * width * 0.12, horizon));
                    builder.line_to(painter.at(width * 0.5 + (share - 0.5) * width * 2.4, height));
                }
            });
        }
        Pattern::Blobs => {
            let wave = |speed: f32, seed: f32| (time * speed + seed).sin();
            let spots = [
                (
                    0.18 + 0.05 * wave(0.21, 0.),
                    0.25 + 0.06 * wave(0.17, 1.),
                    0.45,
                    accent,
                ),
                (
                    0.82 + 0.05 * wave(0.15, 2.),
                    0.3 + 0.05 * wave(0.23, 3.),
                    0.38,
                    ink,
                ),
                (
                    0.55 + 0.07 * wave(0.12, 4.),
                    0.85 + 0.04 * wave(0.19, 5.),
                    0.5,
                    accent,
                ),
            ];
            for (x, y, share, color) in spots {
                painter.glow(x * width, y * height, width.max(height) * share, color, 1.);
            }
        }
        Pattern::Rain => {
            let column = 16.;
            let cols = (width / column).ceil() as i64 + 1;
            for col in 0..cols {
                let speed = 30. + noise(col, 0, 41) * 70.;
                let length = 40. + noise(col, 1, 42) * 120.;
                let start = (noise(col, 2, 43) * (height + length) + time * speed)
                    % (height + length)
                    - length;
                let x = col as f32 * column + 4.;
                let mut y = start;
                let mut index = 0;
                while y < start + length {
                    let share = (y - start) / length;
                    let color = if index == 0 {
                        accent
                    } else {
                        ink.opacity(0.4 + share * 0.6)
                    };
                    painter.rect(x, y, 3., 6., color);
                    y += 9.;
                    index += 1;
                }
            }
        }
        Pattern::Lines => {
            let step = 28.;
            painter.stroke(1., ink, |builder, painter| {
                let mut y = step;
                while y < height {
                    builder.move_to(painter.at(0., y));
                    builder.line_to(painter.at(width, y));
                    y += step;
                }
            });
            painter.rect(56., 0., 1.5, height, accent);
        }
        Pattern::Hexagons => {
            let radius = 20.;
            let w = radius * 3f32.sqrt();
            let h = radius * 1.5;
            painter.stroke(1.2, ink, |builder, painter| {
                let mut row = 0;
                let mut y = 0.;
                while y < height + radius {
                    let offset = if row % 2 == 0 { 0. } else { w / 2. };
                    let mut x = -w + offset;
                    while x < width + w {
                        let points: Vec<_> = (0..6)
                            .map(|corner| {
                                let angle = std::f32::consts::FRAC_PI_6
                                    + corner as f32 * std::f32::consts::FRAC_PI_3;
                                painter.at(x + angle.cos() * radius, y + angle.sin() * radius)
                            })
                            .collect();
                        builder.add_polygon(&points, true);
                        x += w;
                    }
                    y += h;
                    row += 1;
                }
            });
        }
        Pattern::Beans => {
            let step = 64.;
            let cols = (width / step).ceil() as i64 + 1;
            let rows = (height / step).ceil() as i64 + 1;
            for row in 0..rows {
                for col in 0..cols {
                    let seed = noise(col, row, 51);
                    if seed < 0.4 {
                        continue;
                    }
                    let x = col as f32 * step + noise(col, row, 52) * step;
                    let y = row as f32 * step + noise(col, row, 53) * step;
                    let angle = seed * std::f32::consts::TAU;
                    let color = if seed > 0.85 { accent } else { ink };
                    painter.filled(color, |builder, painter| {
                        let points = ellipse_points(painter, x, y, 8., 5.5, angle);
                        builder.add_polygon(&points, true);
                    });
                    let (sin, cos) = angle.sin_cos();
                    painter.stroke(1.2, theme::background().opacity(0.6), |builder, painter| {
                        builder.move_to(painter.at(x - cos * 6., y - sin * 6.));
                        builder.curve_to(
                            painter.at(x + cos * 6., y + sin * 6.),
                            painter.at(x - sin * 2., y + cos * 2.),
                        );
                    });
                }
            }
        }
    }
}

fn pattern_colors() -> (Hsla, Hsla, f32) {
    let settings = personalization::current();
    let alpha = settings.pattern_strength.alpha();
    let ink = theme::text().opacity(alpha);
    let accent = theme::accent().opacity((alpha * 2.).min(0.45));
    (ink, accent, alpha)
}

fn animated(settings: &Personalization, cx: &App) -> bool {
    settings.animate(settings.animated_backdrop) && !cx.reduce_motion()
}

fn pattern_canvas(
    pattern: Pattern,
    glow: Option<Hsla>,
    colors: Option<(Hsla, Hsla)>,
) -> AnyElement {
    let still = colors.is_some();
    canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            let settings = personalization::current();
            let moving = !still && animated(&settings, cx);
            let time = if moving { clock() } else { 0. };
            let (ink, accent) = colors.unwrap_or_else(|| {
                let (ink, accent, _) = pattern_colors();
                (ink, accent)
            });
            let mut painter = Painter {
                window,
                origin: bounds.origin,
                width: f32::from(bounds.size.width),
                height: f32::from(bounds.size.height),
                shapes: 0,
            };
            if let Some(glow) = glow {
                let (width, height) = (painter.width, painter.height);
                let drift = (time * 0.1).sin() * 0.04;
                painter.glow(
                    width * (0.12 + drift),
                    height * 0.1,
                    width.max(height) * 0.55,
                    glow,
                    0.9,
                );
                painter.glow(
                    width * (0.9 - drift),
                    height * 0.95,
                    width.max(height) * 0.5,
                    theme::accent(),
                    0.45,
                );
            }
            paint_pattern(&mut painter, pattern, ink, accent, time);
            if moving {
                painter.window.request_animation_frame();
            }
        },
    )
    .absolute()
    .inset_0()
    .into_any_element()
}

/// Behind the whole window: the look's glow and pattern. None for the plain look.
pub fn window_backdrop(_cx: &App) -> Option<AnyElement> {
    let look = theme::look();
    let settings = personalization::current();
    let pattern = settings.pattern();
    let glow = look.glow[usize::from(!theme::shade().is_dark())];
    if pattern == Pattern::None && glow == 0 {
        return None;
    }
    Some(pattern_canvas(
        pattern,
        (glow != 0).then(|| theme::color(glow).opacity(0.55)),
        None,
    ))
}

fn picture(background: &ChatBackground) -> AnyElement {
    let source = || bounded(background.file.clone());
    let layer = match background.fit {
        BackgroundFit::Cover => img(source())
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        BackgroundFit::Contain => img(source())
            .size_full()
            .object_fit(ObjectFit::Contain)
            .into_any_element(),
        BackgroundFit::Tile => div()
            .size_full()
            .flex()
            .flex_wrap()
            .children((0..64).map(|_| {
                img(source())
                    .w(px(TILE_SIDE))
                    .h(px(TILE_SIDE))
                    .flex_none()
                    .object_fit(ObjectFit::Cover)
            }))
            .into_any_element(),
    };
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .child(layer)
        .child(
            div()
                .absolute()
                .inset_0()
                .bg(theme::surface().opacity(f32::from(background.dim) / 100.)),
        )
        .into_any_element()
}

/// Behind a chat's messages: its picture, else the one for every chat, else the pattern.
pub fn chat_backdrop(chat_id: Option<&str>, _cx: &App) -> Option<AnyElement> {
    let settings = personalization::current();
    if let Some(background) = settings.background_for(chat_id) {
        return Some(picture(background));
    }
    let pattern = settings.pattern();
    if pattern == Pattern::None || theme::look().glass {
        return None;
    }
    Some(pattern_canvas(pattern, None, None))
}

/// A picture background preview for settings.
pub fn background_preview(background: &ChatBackground) -> AnyElement {
    picture(background)
}

/// A still pattern for settings tiles, in the tile's own colors.
pub fn pattern_preview(
    pattern: Pattern,
    ink: Hsla,
    accent: Hsla,
    glow: Option<Hsla>,
) -> AnyElement {
    pattern_canvas(pattern, glow, Some((ink, accent)))
}
