//! Outline icons drawn from the designer's SVG files as vector strokes.
//!
//! egui has no SVG renderer, but these icons are only strokes on a 24-unit grid (lines,
//! cubic curves and circles), so their paths are parsed once and stroked with egui shapes.
//! They stay sharp at any zoom, take the theme's colours, and keep the design's stroke
//! weight: 1.5 units of 24, which is 1.25 px at the 20 px size in the header.

use std::sync::OnceLock;

use eframe::egui::{self, Color32, Pos2, Rect, Shape, Stroke, Vec2};

/// The icons supplied as SVG in `src/assets/icons/`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Icon {
    Call,
    Video,
    Settings,
    ChevronDown,
    Images,
    Paperclip,
    Send,
    Bell,
    Brush,
    Lock,
    UserKey,
    LockClosed,
    CrossSmall,
}

impl Icon {
    fn source(self) -> &'static str {
        match self {
            Icon::Call => include_str!("../assets/icons/call.svg"),
            Icon::Video => include_str!("../assets/icons/video.svg"),
            Icon::Settings => include_str!("../assets/icons/settings.svg"),
            Icon::ChevronDown => include_str!("../assets/icons/chevron-down.svg"),
            Icon::Images => include_str!("../assets/icons/composer-images.svg"),
            Icon::Paperclip => include_str!("../assets/icons/composer-paperclip.svg"),
            Icon::Send => include_str!("../assets/icons/composer-send.svg"),
            Icon::Bell => include_str!("../assets/icons/bell.svg"),
            Icon::Brush => include_str!("../assets/icons/brush.svg"),
            Icon::Lock => include_str!("../assets/icons/lock.svg"),
            Icon::UserKey => include_str!("../assets/icons/user-key.svg"),
            Icon::LockClosed => include_str!("../assets/icons/lock-closed.svg"),
            Icon::CrossSmall => include_str!("../assets/icons/cross-small.svg"),
        }
    }

    fn outline(self) -> &'static Outline {
        static CALL: OnceLock<Outline> = OnceLock::new();
        static VIDEO: OnceLock<Outline> = OnceLock::new();
        static SETTINGS: OnceLock<Outline> = OnceLock::new();
        static CHEVRON_DOWN: OnceLock<Outline> = OnceLock::new();
        static IMAGES: OnceLock<Outline> = OnceLock::new();
        static PAPERCLIP: OnceLock<Outline> = OnceLock::new();
        static SEND: OnceLock<Outline> = OnceLock::new();
        static BELL: OnceLock<Outline> = OnceLock::new();
        static BRUSH: OnceLock<Outline> = OnceLock::new();
        static LOCK: OnceLock<Outline> = OnceLock::new();
        static USER_KEY: OnceLock<Outline> = OnceLock::new();
        static LOCK_CLOSED: OnceLock<Outline> = OnceLock::new();
        static CROSS_SMALL: OnceLock<Outline> = OnceLock::new();
        let cell = match self {
            Icon::Call => &CALL,
            Icon::Video => &VIDEO,
            Icon::Settings => &SETTINGS,
            Icon::ChevronDown => &CHEVRON_DOWN,
            Icon::Images => &IMAGES,
            Icon::Paperclip => &PAPERCLIP,
            Icon::Send => &SEND,
            Icon::Bell => &BELL,
            Icon::Brush => &BRUSH,
            Icon::Lock => &LOCK,
            Icon::UserKey => &USER_KEY,
            Icon::LockClosed => &LOCK_CLOSED,
            Icon::CrossSmall => &CROSS_SMALL,
        };
        cell.get_or_init(|| Outline::parse(self.source()))
    }
}

/// Strokes `icon` to fill the square `rect` in `color`.
pub(super) fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    paint_icon_oriented(painter, rect, icon, color, false);
}

/// Like [`paint_icon`], mirrored top-to-bottom when `flipped` (a down chevron points up).
pub(super) fn paint_icon_oriented(
    painter: &egui::Painter,
    rect: Rect,
    icon: Icon,
    color: Color32,
    flipped: bool,
) {
    let outline = icon.outline();
    let grid = outline.view_box;
    let scale = rect.width().min(rect.height()) / grid;
    let origin = rect.center() - Vec2::splat(grid * scale / 2.0);
    let place = |point: Pos2| {
        let point = if flipped {
            Pos2::new(point.x, grid - point.y)
        } else {
            point
        };
        origin + point.to_vec2() * scale
    };
    stroke_outline(painter, outline, place, scale, color);
}

/// Rotates the Figma composer's 24 × 1 divider around its center.
pub(super) fn paint_composer_divider(painter: &egui::Painter, center: Pos2, color: Color32) {
    static DIVIDER: OnceLock<Outline> = OnceLock::new();
    let outline = DIVIDER
        .get_or_init(|| Outline::parse(include_str!("../assets/icons/composer-divider.svg")));
    let place = |point: Pos2| center + Vec2::new(0.5 - point.y, point.x - 12.0);
    stroke_outline(painter, outline, place, 1.0, color);
}

fn stroke_outline(
    painter: &egui::Painter,
    outline: &Outline,
    place: impl Fn(Pos2) -> Pos2 + Copy,
    scale: f32,
    color: Color32,
) {
    let stroke = Stroke::new(outline.stroke_width * scale, color);
    for path in &outline.paths {
        let points: Vec<Pos2> = path.points.iter().copied().map(place).collect();
        painter.add(if path.closed {
            Shape::closed_line(points, stroke)
        } else {
            Shape::line(points, stroke)
        });
    }
    for &(center, radius) in &outline.circles {
        painter.circle_stroke(place(center), radius * scale, stroke);
    }
    for &(center, radius) in &outline.dots {
        painter.circle_filled(place(center), radius * scale, color);
    }
}

/// The grid icons are drawn on unless their `viewBox` says otherwise.
const VIEWBOX: f32 = 24.0;
/// Straight segments per cubic curve; plenty for 24-unit curves at icon sizes.
const CURVE_STEPS: usize = 12;

/// An icon flattened to polylines in viewbox units.
#[derive(Debug, Default)]
struct Outline {
    paths: Vec<Polyline>,
    circles: Vec<(Pos2, f32)>,
    /// Filled circles (`fill` set and not `none`), such as the key's bit in UserKey.
    dots: Vec<(Pos2, f32)>,
    stroke_width: f32,
    /// Side of the square grid from `viewBox="0 0 n n"` (24 by default).
    view_box: f32,
}

#[derive(Debug, Default)]
struct Polyline {
    points: Vec<Pos2>,
    closed: bool,
}

impl Outline {
    /// Reads the path, line, circle and stroke attributes from a supplied SVG.
    fn parse(svg: &str) -> Self {
        let mut outline = Outline {
            stroke_width: attribute(svg, "stroke-width")
                .and_then(|value| value.parse().ok())
                .unwrap_or(1.0),
            view_box: attribute(svg, "viewBox")
                .and_then(|value| value.split_whitespace().nth(2)?.parse().ok())
                .unwrap_or(VIEWBOX),
            ..Default::default()
        };
        for element in svg.split('<').skip(1) {
            let number = |name| {
                attribute(element, name)
                    .and_then(|value| value.parse::<f32>().ok())
                    .unwrap_or(0.0)
            };
            if element.starts_with("path") {
                if let Some(data) = attribute(element, "d") {
                    outline.paths.extend(parse_path(data));
                }
            } else if element.starts_with("circle") {
                let circle = (Pos2::new(number("cx"), number("cy")), number("r"));
                if attribute(element, "fill").is_some_and(|fill| fill != "none") {
                    outline.dots.push(circle);
                } else {
                    outline.circles.push(circle);
                }
            } else if element.starts_with("line ") {
                outline.paths.push(Polyline {
                    points: vec![
                        Pos2::new(number("x1"), number("y1")),
                        Pos2::new(number("x2"), number("y2")),
                    ],
                    closed: false,
                });
            }
        }
        outline
    }
}

/// The value of the first ` name="…"` attribute in `text`.
fn attribute<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let key = format!(" {name}=\"");
    let start = text.find(&key)? + key.len();
    let length = text[start..].find('"')?;
    Some(&text[start..start + length])
}

/// Flattens SVG path data (M, L, H, V, C and Z, absolute or relative) into polylines.
fn parse_path(data: &str) -> Vec<Polyline> {
    let tokens = tokenize(data);
    let mut paths = Vec::new();
    let mut current = Polyline::default();
    let mut cursor = Pos2::ZERO;
    let mut start = Pos2::ZERO;
    let mut command = 'M';
    let mut index = 0;
    let finish = |current: &mut Polyline, paths: &mut Vec<Polyline>| {
        if current.points.len() > 1 {
            paths.push(std::mem::take(current));
        } else {
            current.points.clear();
            current.closed = false;
        }
    };

    while index < tokens.len() {
        if let Token::Command(letter) = tokens[index] {
            command = letter;
            index += 1;
            if letter.eq_ignore_ascii_case(&'z') {
                current.closed = true;
                cursor = start;
                finish(&mut current, &mut paths);
                continue;
            }
        }
        let relative = command.is_ascii_lowercase();
        let base = if relative {
            cursor.to_vec2()
        } else {
            Vec2::ZERO
        };
        let mut take = |count: usize| -> Option<Vec<f32>> {
            let values: Option<Vec<f32>> = tokens
                .get(index..index + count)?
                .iter()
                .map(|token| match token {
                    Token::Number(value) => Some(*value),
                    Token::Command(_) => None,
                })
                .collect();
            index += count;
            values
        };
        match command.to_ascii_uppercase() {
            'M' => {
                let Some(v) = take(2) else { break };
                finish(&mut current, &mut paths);
                cursor = Pos2::new(v[0], v[1]) + base;
                start = cursor;
                current.points.push(cursor);
                // Further pairs after a move are line-tos.
                command = if relative { 'l' } else { 'L' };
            }
            'L' => {
                let Some(v) = take(2) else { break };
                cursor = Pos2::new(v[0], v[1]) + base;
                current.points.push(cursor);
            }
            'H' => {
                let Some(v) = take(1) else { break };
                cursor.x = v[0] + base.x;
                current.points.push(cursor);
            }
            'V' => {
                let Some(v) = take(1) else { break };
                cursor.y = v[0] + base.y;
                current.points.push(cursor);
            }
            'C' => {
                let Some(v) = take(6) else { break };
                let first = Pos2::new(v[0], v[1]) + base;
                let second = Pos2::new(v[2], v[3]) + base;
                let end = Pos2::new(v[4], v[5]) + base;
                for step in 1..=CURVE_STEPS {
                    let t = step as f32 / CURVE_STEPS as f32;
                    current.points.push(cubic(cursor, first, second, end, t));
                }
                cursor = end;
            }
            // Anything else is not used by these icons; stop rather than misdraw.
            _ => break,
        }
    }
    finish(&mut current, &mut paths);
    paths
}

fn cubic(p0: Pos2, p1: Pos2, p2: Pos2, p3: Pos2, t: f32) -> Pos2 {
    let u = 1.0 - t;
    let point = p0.to_vec2() * (u * u * u)
        + p1.to_vec2() * (3.0 * u * u * t)
        + p2.to_vec2() * (3.0 * u * t * t)
        + p3.to_vec2() * (t * t * t);
    point.to_pos2()
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Token {
    Command(char),
    Number(f32),
}

/// Splits path data into commands and numbers, including the compact forms SVG allows
/// ("3.75H7", "1.5-2", "0.5.5").
fn tokenize(data: &str) -> Vec<Token> {
    let mut tokens = Vec::new();
    let mut number = String::new();
    let flush = |number: &mut String, tokens: &mut Vec<Token>| {
        if let Ok(value) = number.parse() {
            tokens.push(Token::Number(value));
        }
        number.clear();
    };
    for character in data.chars() {
        match character {
            '0'..='9' => number.push(character),
            '.' => {
                if number.contains('.') {
                    flush(&mut number, &mut tokens);
                }
                number.push('.');
            }
            '-' => {
                if !number.ends_with(['e', 'E']) {
                    flush(&mut number, &mut tokens);
                }
                number.push('-');
            }
            'e' | 'E' => number.push(character),
            letter if letter.is_ascii_alphabetic() => {
                flush(&mut number, &mut tokens);
                tokens.push(Token::Command(letter));
            }
            _ => flush(&mut number, &mut tokens),
        }
    }
    flush(&mut number, &mut tokens);
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bounds(outline: &Outline) -> Rect {
        let mut bounds = Rect::NOTHING;
        for path in &outline.paths {
            for &point in &path.points {
                bounds.extend_with(point);
            }
        }
        for &(center, radius) in &outline.circles {
            bounds = bounds.union(Rect::from_center_size(center, Vec2::splat(radius * 2.0)));
        }
        bounds
    }

    #[test]
    fn compact_path_numbers_are_split() {
        assert_eq!(
            tokenize("M9.9 6.86L9.4-5.1H7.00236.5"),
            vec![
                Token::Command('M'),
                Token::Number(9.9),
                Token::Number(6.86),
                Token::Command('L'),
                Token::Number(9.4),
                Token::Number(-5.1),
                Token::Command('H'),
                Token::Number(7.00236),
                Token::Number(0.5),
            ]
        );
    }

    #[test]
    fn every_icon_parses_into_closed_outlines_inside_the_grid() {
        for icon in [Icon::Call, Icon::Video, Icon::Settings] {
            let outline = Outline::parse(icon.source());
            assert_eq!(outline.stroke_width, 1.5, "{icon:?}");
            assert!(!outline.paths.is_empty(), "{icon:?}");
            assert!(outline.paths.iter().all(|path| path.closed), "{icon:?}");
            let bounds = bounds(&outline);
            let grid = Rect::from_min_size(Pos2::ZERO, Vec2::splat(VIEWBOX));
            assert!(grid.contains_rect(bounds), "{icon:?} {bounds:?}");
            // Each icon spans most of its grid, so nothing was dropped mid-path.
            assert!(
                bounds.width() > 15.0 && bounds.height() > 14.0,
                "{icon:?} {bounds:?}"
            );
        }
    }

    #[test]
    fn icons_have_the_expected_shapes() {
        let video = Outline::parse(Icon::Video.source());
        assert_eq!(video.paths.len(), 2, "camera body and lens");
        let settings = Outline::parse(Icon::Settings.source());
        assert_eq!(settings.paths.len(), 1);
        assert_eq!(settings.circles, vec![(Pos2::new(12.0, 12.0), 3.0)]);
    }

    #[test]
    fn composer_assets_preserve_their_viewboxes_and_paths() {
        for (icon, path_count) in [(Icon::Images, 4), (Icon::Paperclip, 1), (Icon::Send, 2)] {
            let outline = icon.outline();
            assert_eq!(outline.paths.len(), path_count, "{icon:?}");
            assert_eq!(outline.stroke_width, 1.5, "{icon:?}");
            let grid = Rect::from_min_size(Pos2::ZERO, Vec2::splat(VIEWBOX));
            assert!(grid.contains_rect(bounds(outline)), "{icon:?}");
        }
        let divider = Outline::parse(include_str!("../assets/icons/composer-divider.svg"));
        assert_eq!(divider.stroke_width, 1.0);
        assert_eq!(
            divider.paths[0].points,
            [Pos2::new(0.0, 0.5), Pos2::new(24.0, 0.5)]
        );
    }

    #[test]
    fn chevron_is_one_open_stroke_below_the_centre() {
        let chevron = Outline::parse(Icon::ChevronDown.source());
        assert_eq!(chevron.paths.len(), 1);
        assert!(!chevron.paths[0].closed);
        let points = &chevron.paths[0].points;
        assert_eq!(points.first(), Some(&Pos2::new(8.0, 10.0)));
        assert_eq!(points.last(), Some(&Pos2::new(16.0, 10.0)));
        // The rounded tip dips to about y = 13.6.
        let lowest = points.iter().map(|point| point.y).fold(0.0, f32::max);
        assert!((lowest - 13.58).abs() < 0.05, "{lowest}");
    }

    #[test]
    fn settings_menu_icons_parse() {
        let bell = Outline::parse(Icon::Bell.source());
        // Body, clapper, and the two ring marks as separate open strokes.
        assert_eq!(bell.paths.len(), 4);
        let brush = Outline::parse(Icon::Brush.source());
        assert_eq!(brush.paths.len(), 2);
        let lock = Outline::parse(Icon::Lock.source());
        assert_eq!(lock.paths.len(), 3);
        let user_key = Outline::parse(Icon::UserKey.source());
        assert_eq!(user_key.circles, vec![(Pos2::new(12.0, 7.75), 4.5)]);
        assert_eq!(user_key.dots, vec![(Pos2::new(19.0992, 15.4), 0.9)]);
        assert_eq!(user_key.paths.len(), 2);
        for icon in [Icon::Bell, Icon::Brush, Icon::Lock, Icon::UserKey] {
            assert_eq!(Outline::parse(icon.source()).stroke_width, 1.5, "{icon:?}");
        }
    }

    #[test]
    fn icons_on_a_20_unit_grid_keep_their_own_view_box() {
        let lock = Outline::parse(Icon::LockClosed.source());
        assert_eq!(lock.view_box, 20.0);
        assert_eq!(lock.stroke_width, 1.25);
        assert_eq!(lock.paths.len(), 3);
        let cross = Outline::parse(Icon::CrossSmall.source());
        assert_eq!(cross.view_box, 24.0);
        assert_eq!(cross.paths.len(), 2);
    }

    #[test]
    fn relative_commands_follow_the_cursor() {
        let paths = parse_path("m2 2 l3 0 v4 h-3 z");
        assert_eq!(
            paths[0].points,
            vec![
                Pos2::new(2.0, 2.0),
                Pos2::new(5.0, 2.0),
                Pos2::new(5.0, 6.0),
                Pos2::new(2.0, 6.0),
            ]
        );
        assert!(paths[0].closed);
    }
}
