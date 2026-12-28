//! Drawing shared by the game, the menu, the previews and the share card.

use std::cell::RefCell;
use std::collections::HashMap;
use std::f64::consts::{PI, TAU};

use gtk::{gdk, graphene, gsk, prelude::*};

use crate::shape::{Point, Shape};

pub const INK: gdk::RGBA = rgb(0xe6edf3);
pub const DIM: gdk::RGBA = rgb(0x909ca8);
pub const GOLD: gdk::RGBA = rgb(0xffc857);
pub const DOUBLE: gdk::RGBA = rgb(0x4ade80);
pub const GHOST: gdk::RGBA = rgb(0xb57bff);
pub const SHIELD: gdk::RGBA = rgb(0x7dd3fc);
pub const MISS: gdk::RGBA = rgb(0xff5570);

/// Seconds a point of the trail stays behind the pointer.
pub const TRAIL_SECONDS: f64 = 26.0 / 60.0;

pub const fn rgb(hex: u32) -> gdk::RGBA {
    gdk::RGBA::new(
        ((hex >> 16) & 0xff) as f32 / 255.0,
        ((hex >> 8) & 0xff) as f32 / 255.0,
        (hex & 0xff) as f32 / 255.0,
        1.0,
    )
}

pub fn alpha(color: gdk::RGBA, alpha: f64) -> gdk::RGBA {
    color.with_alpha(alpha as f32)
}

pub fn mix(from: gdk::RGBA, to: gdk::RGBA, share: f64) -> gdk::RGBA {
    let share = share as f32;
    let channel = |a: f32, b: f32| a + (b - a) * share;
    gdk::RGBA::new(
        channel(from.red(), to.red()),
        channel(from.green(), to.green()),
        channel(from.blue(), to.blue()),
        channel(from.alpha(), to.alpha()),
    )
}

fn hue(turns: f64) -> gdk::RGBA {
    let channel = |shift: f64| {
        let ramp = (((turns + shift).rem_euclid(1.0) * 6.0 - 3.0).abs() - 1.0).clamp(0.0, 1.0);
        (1.0 - 0.85 * (1.0 - ramp)) as f32
    };
    gdk::RGBA::new(channel(0.0), channel(2.0 / 3.0), channel(1.0 / 3.0), 1.0)
}

pub fn accent(theme: &str) -> gdk::RGBA {
    rgb(match theme {
        "magenta" => 0xff3df0,
        "mint" => 0x3dffb0,
        "violet" => 0x8a4dff,
        "amber" => 0xffb020,
        "sunset" => 0xff7a3d,
        "ice" => 0xd7f0ff,
        _ => 0x00e5ff,
    })
}

struct Backdrop {
    colors: [u32; 3],
    glow: Option<(u32, f64)>,
    stars: bool,
}

const fn backdrop_of(background: &str) -> Backdrop {
    let (colors, glow, stars) = match background.as_bytes() {
        b"dusk" => (
            [0x110e24, 0x191030, 0x27143c],
            Some((0x9a5cff, 0.05)),
            false,
        ),
        b"ember" => (
            [0x120a0d, 0x1c0d10, 0x341118],
            Some((0xff6a3d, 0.06)),
            false,
        ),
        b"ocean" => (
            [0x061020, 0x0a1c33, 0x0e2c4d],
            Some((0x3da5ff, 0.055)),
            false,
        ),
        b"aurora" => (
            [0x070d18, 0x0b1524, 0x0e2130],
            Some((0x46f0a0, 0.055)),
            true,
        ),
        b"rose" => (
            [0x170710, 0x250b1e, 0x3a1030],
            Some((0xff4d9a, 0.055)),
            false,
        ),
        b"solar" => ([0x14100a, 0x221a0c, 0x362a10], Some((0xffc857, 0.06)), true),
        _ => ([0x0b0e14, 0x0d1117, 0x10161f], None, false),
    };
    Backdrop {
        colors,
        glow,
        stars,
    }
}

pub fn backdrop(snapshot: &gtk::Snapshot, background: &str, width: f64, height: f64) {
    let backdrop = backdrop_of(background);
    let bounds = rect(0.0, 0.0, width, height);
    let [top, middle, bottom] = backdrop.colors.map(rgb);
    snapshot.append_linear_gradient(
        &bounds,
        &point(Point::new(0.0, 0.0)),
        &point(Point::new(0.0, height)),
        &[
            gsk::ColorStop::new(0.0, top),
            gsk::ColorStop::new(0.5, middle),
            gsk::ColorStop::new(1.0, bottom),
        ],
    );
    if let Some((color, strength)) = backdrop.glow {
        let radius = (height * 0.45) as f32;
        snapshot.append_radial_gradient(
            &bounds,
            &point(Point::new(width * 0.5, height * 0.88)),
            radius,
            radius,
            0.0,
            1.0,
            &[
                gsk::ColorStop::new(0.0, alpha(rgb(color), strength * 1.6)),
                gsk::ColorStop::new(1.0, alpha(rgb(color), 0.0)),
            ],
        );
    }
    if backdrop.stars {
        for i in 0..70 {
            let place = Point::new(noise(i, 1) * width, noise(i, 2) * height);
            let light = alpha(rgb(0xffffff), 0.05 + noise(i, 3) * 0.11);
            circle(snapshot, place, 1.0 + noise(i, 4) * 1.2, light);
        }
    }
}

/// Evenly spread value from 0 to 1, always the same for the same pair.
pub fn noise(index: u32, channel: u32) -> f64 {
    let mut bits = index
        .wrapping_mul(0x9e37_79b1)
        .wrapping_add(channel.wrapping_mul(0x85eb_ca77));
    bits = (bits ^ (bits >> 15)).wrapping_mul(0x2c1b_3c6d);
    bits = (bits ^ (bits >> 12)).wrapping_mul(0x297a_2d39);
    f64::from(bits ^ (bits >> 15)) / f64::from(u32::MAX)
}

/// More than a run shows at once; past it, the cache starts over.
const CACHED_PATHS: usize = 128;
const CACHED_LAYOUTS: usize = 16;

/// What a screen draws again on every frame. GSK rasterizes a stroke on the
/// processor and keeps the result for as long as it gets the same path object;
/// a render node it already drew is not drawn again.
#[derive(Default)]
pub struct Cache {
    backdrop: RefCell<Option<DrawnBackdrop>>,
    paths: RefCell<HashMap<[u64; 3], gsk::Path>>,
    parts: RefCell<HashMap<(&'static str, u32), gsk::Path>>,
    layouts: RefCell<HashMap<(String, u64), pango::Layout>>,
}

struct DrawnBackdrop {
    background: String,
    size: (f64, f64),
    node: gsk::RenderNode,
}

impl Cache {
    pub fn backdrop(&self, snapshot: &gtk::Snapshot, background: &str, size: (f64, f64)) {
        let mut cached = self.backdrop.borrow_mut();
        if cached
            .as_ref()
            .is_none_or(|cached| cached.background != background || cached.size != size)
        {
            let drawing = gtk::Snapshot::new();
            backdrop(&drawing, background, size.0, size.1);
            *cached = drawing.to_node().map(|node| DrawnBackdrop {
                background: background.to_owned(),
                size,
                node,
            });
        }
        if let Some(cached) = &*cached {
            snapshot.append_node(&cached.node);
        }
    }

    pub fn outline(&self, snapshot: &gtk::Snapshot, shape: &Shape, width: f64, color: gdk::RGBA) {
        let path = self.path(shape, 0.0, 0.0, || path(shape.vertices(), true));
        stroke(snapshot, &path, width, color);
    }

    /// The part of a shape within `half` of `center`, for parts that stay in place.
    pub fn segment(
        &self,
        snapshot: &gtk::Snapshot,
        shape: &Shape,
        (center, half): (f64, f64),
        width: f64,
        color: gdk::RGBA,
    ) {
        let path = self.path(shape, center, half, || {
            path(&shape.segment(center, half), false)
        });
        stroke(snapshot, &path, width, color);
    }

    fn path(
        &self,
        shape: &Shape,
        center: f64,
        half: f64,
        build: impl FnOnce() -> gsk::Path,
    ) -> gsk::Path {
        // No two shapes of a screen have the same perimeter.
        let key = [shape.perimeter, center, half].map(f64::to_bits);
        let mut paths = self.paths.borrow_mut();
        if paths.len() >= CACHED_PATHS && !paths.contains_key(&key) {
            paths.clear();
        }
        paths.entry(key).or_insert_with(build).clone()
    }

    /// A part of fixed form, named within the program; the caller moves and turns it.
    fn part(&self, name: &'static str, step: u32, build: impl FnOnce() -> gsk::Path) -> gsk::Path {
        let mut parts = self.parts.borrow_mut();
        parts.entry((name, step)).or_insert_with(build).clone()
    }

    /// Arc around the origin that starts at the angle `start`; each `name` keeps the
    /// radius and sweep it was first drawn with.
    pub fn arc(
        &self,
        snapshot: &gtk::Snapshot,
        name: &'static str,
        radius: f64,
        (start, sweep): (f64, f64),
        width: f64,
        color: gdk::RGBA,
    ) {
        let path = self.part(name, 0, || path(&arc_points(radius, sweep), false));
        snapshot.save();
        snapshot.rotate(start.to_degrees() as f32);
        stroke(snapshot, &path, width, color);
        snapshot.restore();
    }

    pub fn text(
        &self,
        snapshot: &gtk::Snapshot,
        context: &pango::Context,
        text: &str,
        center: Point,
        size: f64,
        color: gdk::RGBA,
    ) {
        let key = (text.to_owned(), size.to_bits());
        let mut layouts = self.layouts.borrow_mut();
        if layouts.len() >= CACHED_LAYOUTS && !layouts.contains_key(&key) {
            layouts.clear();
        }
        let layout = layouts
            .entry(key)
            .or_insert_with(|| layout(context, text, size));
        append_centered(snapshot, layout, center, color);
    }
}

fn point(at: Point) -> graphene::Point {
    graphene::Point::new(at.x as f32, at.y as f32)
}

pub fn rect(x: f64, y: f64, width: f64, height: f64) -> graphene::Rect {
    graphene::Rect::new(x as f32, y as f32, width as f32, height as f32)
}

fn round(center: Point, radius: f64) -> gsk::RoundedRect {
    gsk::RoundedRect::from_rect(
        rect(
            center.x - radius,
            center.y - radius,
            radius * 2.0,
            radius * 2.0,
        ),
        radius as f32,
    )
}

pub fn circle(snapshot: &gtk::Snapshot, center: Point, radius: f64, color: gdk::RGBA) {
    let round = round(center, radius);
    snapshot.push_rounded_clip(&round);
    snapshot.append_color(&color, round.bounds());
    snapshot.pop();
}

/// `radius` reaches the middle of the line.
pub fn ring(snapshot: &gtk::Snapshot, center: Point, radius: f64, width: f64, color: gdk::RGBA) {
    snapshot.append_border(
        &round(center, radius + width / 2.0),
        &[width as f32; 4],
        &[color; 4],
    );
}

fn path(points: &[Point], closed: bool) -> gsk::Path {
    let builder = gsk::PathBuilder::new();
    for (index, at) in points.iter().enumerate() {
        if index == 0 {
            builder.move_to(at.x as f32, at.y as f32);
        } else {
            builder.line_to(at.x as f32, at.y as f32);
        }
    }
    if closed {
        builder.close();
    }
    builder.to_path()
}

fn stroke(snapshot: &gtk::Snapshot, path: &gsk::Path, width: f64, color: gdk::RGBA) {
    let stroke = gsk::Stroke::builder(width as f32)
        .line_join(gsk::LineJoin::Round)
        .build();
    snapshot.append_stroke(path, &stroke, &color);
}

pub fn line(snapshot: &gtk::Snapshot, from: Point, to: Point, width: f64, color: gdk::RGBA) {
    // A turned rectangle stays on the GPU, where a stroke would be rasterized.
    let (x, y) = (to.x - from.x, to.y - from.y);
    let length = x.hypot(y);
    snapshot.save();
    snapshot.translate(&point(from));
    snapshot.rotate(y.atan2(x).to_degrees() as f32);
    snapshot.append_color(&color, &rect(0.0, -width / 2.0, length, width));
    snapshot.restore();
}

pub fn polyline(snapshot: &gtk::Snapshot, points: &[Point], width: f64, color: gdk::RGBA) {
    stroke(snapshot, &path(points, false), width, color);
}

pub fn outline(snapshot: &gtk::Snapshot, points: &[Point], width: f64, color: gdk::RGBA) {
    stroke(snapshot, &path(points, true), width, color);
}

/// Points of an arc around the origin, from the angle 0.
fn arc_points(radius: f64, sweep: f64) -> Vec<Point> {
    (0..=20)
        .map(|i| {
            let (sin, cos) = (sweep * f64::from(i) / 20.0).sin_cos();
            Point::new(cos * radius, sin * radius)
        })
        .collect()
}

/// Text centered on a point, `size` units tall.
pub fn text(
    snapshot: &gtk::Snapshot,
    context: &pango::Context,
    text: &str,
    center: Point,
    size: f64,
    color: gdk::RGBA,
) {
    append_centered(snapshot, &layout(context, text, size), center, color);
}

fn layout(context: &pango::Context, text: &str, size: f64) -> pango::Layout {
    let mut font = pango::FontDescription::from_string("Rubik Bold");
    font.set_absolute_size(size * f64::from(pango::SCALE));
    let layout = pango::Layout::new(context);
    layout.set_font_description(Some(&font));
    layout.set_text(text);
    layout
}

fn append_centered(
    snapshot: &gtk::Snapshot,
    layout: &pango::Layout,
    center: Point,
    color: gdk::RGBA,
) {
    let (width, height) = layout.size();
    let scale = f64::from(pango::SCALE);
    snapshot.save();
    snapshot.translate(&point(Point::new(
        center.x - f64::from(width) / scale / 2.0,
        center.y - f64::from(height) / scale / 2.0,
    )));
    snapshot.append_layout(layout, &color);
    snapshot.restore();
}

impl Cache {
    /// `travel` is the unit vector the pointer moves along, `time` turns its parts.
    pub fn pointer(
        &self,
        snapshot: &gtk::Snapshot,
        style: &str,
        at: Point,
        travel: Point,
        color: gdk::RGBA,
        time: f64,
    ) {
        let white = rgb(0xffffff);
        let center = Point::new(0.0, 0.0);
        snapshot.save();
        snapshot.translate(&point(at));
        match style {
            "orb" => {
                circle(snapshot, center, 22.0, alpha(color, 0.18));
                ring(snapshot, center, 17.0, 4.0, color);
                circle(snapshot, center, 9.0, color);
            }
            "goldorb" => {
                circle(snapshot, center, 24.0, alpha(GOLD, 0.20));
                ring(snapshot, center, 17.0, 4.5, GOLD);
                circle(snapshot, center, 9.0, GOLD);
                circle(snapshot, center, 4.0, white);
            }
            "dyson" => {
                circle(snapshot, center, 10.0, alpha(GOLD, 0.25));
                circle(snapshot, center, 5.5, GOLD);
                for panel in 0..4 {
                    let start = time * 1.1 + f64::from(panel) * TAU / 4.0;
                    let span = (start, TAU / 4.0 - 0.5);
                    self.arc(snapshot, "dyson panel", 21.0, span, 3.5, color);
                }
                for meridian in 0..2 {
                    let width = (time * 1.7 + 0.45 + f64::from(meridian) * PI / 2.0).sin();
                    self.meridian(snapshot, width.abs(), color);
                }
            }
            "halo" => {
                let outer = 0.6 + time * 2.6;
                for start in [outer, outer + PI] {
                    let span = (start, PI * 0.85);
                    self.arc(snapshot, "halo outside", 23.0, span, 4.5, color);
                }
                let span = (2.4 - time * 3.4, PI * 1.25);
                self.arc(snapshot, "halo inside", 14.0, span, 3.0, alpha(color, 0.65));
                circle(snapshot, center, 9.0, alpha(color, 0.18));
                circle(snapshot, center, 5.0, white);
            }
            _ => {
                // The rest points along the way: ahead is +x and across is -y.
                snapshot.rotate(travel.y.atan2(travel.x).to_degrees() as f32);
                self.turned_pointer(snapshot, style, color);
            }
        }
        snapshot.restore();
    }

    fn turned_pointer(&self, snapshot: &gtk::Snapshot, style: &str, color: gdk::RGBA) {
        let white = rgb(0xffffff);
        let center = Point::new(0.0, 0.0);
        let polygon = |name, corners: &[(f64, f64)], color| {
            let path = self.part(name, 0, || {
                let corners: Vec<Point> = corners.iter().map(|(x, y)| Point::new(*x, *y)).collect();
                path(&corners, true)
            });
            snapshot.append_fill(&path, gsk::FillRule::Winding, &color);
        };
        match style {
            "blade" => {
                let corners = [(30.0, 0.0), (-16.0, -15.0), (-16.0, 15.0)];
                polygon("blade", &corners, color);
                circle(snapshot, center, 4.0, alpha(white, 0.8));
            }
            "spark" => {
                let ends = |x: f64, y: f64| (Point::new(-x, -y), Point::new(x, y));
                for (from, to) in [ends(0.0, 24.0), ends(24.0, 0.0)] {
                    line(snapshot, from, to, 5.0, color);
                }
                circle(snapshot, center, 6.0, white);
            }
            "prism" => {
                let half = |tip| [(0.0, tip), (13.0, 0.0), (-13.0, 0.0)];
                polygon("prism light", &half(-28.0), color);
                polygon("prism dark", &half(28.0), alpha(color, 0.55));
                circle(snapshot, center, 4.0, alpha(white, 0.9));
            }
            "gem" => {
                let corners = [(0.0, -24.0), (15.0, 0.0), (0.0, 24.0), (-15.0, 0.0)];
                polygon("gem", &corners, color);
                circle(snapshot, center, 5.0, alpha(white, 0.85));
            }
            _ => {
                let (from, to) = (Point::new(0.0, -26.0), Point::new(0.0, 26.0));
                line(snapshot, from, to, 8.0, color);
                circle(snapshot, center, 7.0, color);
            }
        }
    }

    /// A circle of the Dyson sphere seen `width` (0..1) from the side.
    fn meridian(&self, snapshot: &gtk::Snapshot, width: f64, color: gdk::RGBA) {
        // Less than a unit apart, so the turn looks continuous.
        const STEPS: f64 = 32.0;
        let step = (width * STEPS).round();
        let path = self.part("dyson meridian", step as u32, || {
            let points: Vec<Point> = (0..25)
                .map(|i| {
                    let (sin, cos) = (TAU * f64::from(i) / 24.0).sin_cos();
                    Point::new(sin * 21.0 * step / STEPS, -cos * 21.0)
                })
                .collect();
            path(&points, true)
        });
        stroke(snapshot, &path, 2.0, alpha(color, 0.30 + 0.40 * width));
    }
}

/// `points` go from the oldest to the one under the pointer.
pub fn trail(
    snapshot: &gtk::Snapshot,
    style: &str,
    points: &[Point],
    accent: gdk::RGBA,
    time: f64,
) {
    let white = rgb(0xffffff);
    let count = points.len() as f64;
    let mut grains = 0.0;
    for (index, pair) in points.windows(2).enumerate() {
        let (from, to) = (pair[0], pair[1]);
        let age = (index + 1) as f64 / count;
        match style {
            "comet" => line(
                snapshot,
                from,
                to,
                2.0 + age * 6.0,
                alpha(white, age * 0.45),
            ),
            "neon" => {
                line(snapshot, from, to, 16.0, alpha(accent, age * 0.22));
                line(snapshot, from, to, 4.0, alpha(accent, age * 0.85));
            }
            "blaze" => {
                let color = alpha(mix(MISS, GOLD, age), age * 0.6);
                line(snapshot, from, to, 3.0 + age * 10.0, color);
            }
            "rainbow" => {
                let color = alpha(hue(time / 1.2 + age * 0.8), age * 0.65);
                line(snapshot, from, to, 3.0 + age * 5.0, color);
            }
            "ribbon" => {
                let length = (to.x - from.x).hypot(to.y - from.y);
                if length > 0.1 {
                    let across =
                        Point::new((to.x - from.x) / length, (to.y - from.y) / length).orthogonal();
                    let edge = |side: f64, color| {
                        let ends = (from.offset(across, side), to.offset(across, side));
                        line(snapshot, ends.0, ends.1, 3.0, color);
                    };
                    edge(5.0, alpha(accent, age * 0.7));
                    edge(-5.0, alpha(white, age * 0.55));
                }
            }
            // Thirteen grains, however many frames the trail spans.
            "stardust" if age * 13.0 >= grains => {
                let seed = grains * 2.0;
                grains += 1.0;
                let grain = Point::new(
                    from.x + (seed * 12.9898).sin() * 7.0,
                    from.y + (seed * 78.233).cos() * 7.0,
                );
                circle(snapshot, grain, 1.6 + age * 2.4, alpha(GOLD, age * 0.7));
            }
            _ => {}
        }
    }
}
