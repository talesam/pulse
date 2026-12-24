//! The card a player shares: the shape of the run, its score and the look
//! they equipped.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib, graphene};

use crate::app::App;
use crate::canvas::Canvas;
use crate::catalog::Kind;
use crate::draw;
use crate::engine::{Engine, SIDES};
use crate::shape::{Point, Shape};
use crate::text::{fill, tr};

const SIZE: f64 = 1080.0;
const SITE: &str = "https://pulse.talesam.org";

pub struct Card {
    score: u32,
    phase: u32,
    sides: u32,
    best: u32,
    name: String,
    accent: gdk::RGBA,
    pointer: String,
    trail: String,
    background: String,
}

impl Card {
    pub fn new(app: &App, engine: &Engine) -> Self {
        let progress = app.progress();
        Self {
            score: engine.score,
            phase: engine.phase,
            sides: SIDES[engine.shape_index],
            best: progress.best,
            name: progress.display_name(),
            accent: app.accent(),
            pointer: progress.equipped(Kind::Pointer).into(),
            trail: progress.equipped(Kind::Trail).into(),
            background: progress.equipped(Kind::Background).into(),
        }
    }

    fn caption(&self) -> String {
        let text = tr("I scored %d in Pulse! My best is %d. Can you beat it?");
        format!("{}\n{SITE}", fill(&text, &[&self.score, &self.best]))
    }

    fn draw(&self, snapshot: &gtk::Snapshot, context: &pango::Context) {
        let accent = self.accent;
        let shade = |strength| draw::alpha(accent, strength);
        let black = draw::alpha(draw::rgb(0), 0.6);
        draw::backdrop(snapshot, &self.background, SIZE, SIZE);

        snapshot.save();
        snapshot.translate(&graphene::Point::new(540.0, 515.0));
        let origin = Point::new(0.0, 0.0);
        for step in 1..=5 {
            draw::circle(snapshot, origin, 80.0 * f64::from(step), shade(0.016));
        }
        let shape = Shape::new(self.sides, 255.0);
        for (radius, width, strength) in [(305.0, 3.0, 0.10), (360.0, 2.0, 0.05)] {
            let echo = Shape::new(self.sides, radius);
            draw::outline(snapshot, echo.vertices(), width, shade(strength));
        }
        draw::outline(
            snapshot,
            shape.vertices(),
            10.0,
            draw::alpha(draw::INK, 0.85),
        );

        // The pointer on its way into the zone, drawn half again as big.
        let zone = shape.perimeter * 0.125;
        let half = shape.perimeter * 0.045;
        let position = zone - half * 1.6;
        let enlarged = |at: Point| Point::new(at.x / 1.5, at.y / 1.5);
        let trail: Vec<Point> = (0..=26)
            .map(|step| {
                let behind = f64::from(26 - step) * shape.perimeter * 0.0045;
                enlarged(shape.point_at(position - behind))
            })
            .collect();
        snapshot.save();
        snapshot.scale(1.5, 1.5);
        draw::trail(snapshot, &self.trail, &trail, accent, 0.0);
        snapshot.restore();
        let segment = shape.segment(zone, half);
        draw::polyline(snapshot, &segment, 40.0, shade(0.30));
        draw::polyline(snapshot, &segment, 18.0, accent);
        snapshot.save();
        snapshot.scale(1.5, 1.5);
        draw::Cache::default().pointer(
            snapshot,
            &self.pointer,
            enlarged(shape.point_at(position)),
            shape.tangent_at(position),
            draw::INK,
            0.0,
        );
        snapshot.restore();
        snapshot.restore();

        let word = |text: &str, x: f64, y: f64, size: f64, color| {
            draw::text(snapshot, context, text, Point::new(x, y), size, color);
        };
        word("P U L S E", 540.0, 100.0, 72.0, draw::INK);
        let underline = (Point::new(468.0, 152.0), Point::new(612.0, 152.0));
        draw::line(snapshot, underline.0, underline.1, 5.0, accent);
        if !self.name.is_empty() {
            word(&self.name.to_uppercase(), 540.0, 196.0, 40.0, accent);
        }
        let score = self.score.to_string();
        word(&score, 548.0, 523.0, 250.0, black);
        word(&score, 540.0, 518.0, 250.0, shade(0.4));
        word(&score, 540.0, 515.0, 250.0, draw::rgb(0xffffff));
        if self.phase > 1 {
            let phase = fill(&tr("PHASE %d"), &[&self.phase]);
            word(&phase, 544.0, 693.0, 40.0, black);
            word(&phase, 540.0, 688.0, 40.0, draw::GOLD);
        }
        trophy(snapshot, Point::new(540.0, 880.0), 30.0);
        let best = fill(&tr("BEST %d"), &[&self.best]);
        word(&best, 540.0, 962.0, 44.0, draw::INK);
        word(
            &tr("ONE TAP. PERFECT TIMING."),
            540.0,
            1024.0,
            26.0,
            draw::DIM,
        );
        for (x, y) in [
            (72.0, 72.0),
            (1008.0, 72.0),
            (72.0, 1008.0),
            (1008.0, 1008.0),
        ] {
            let diamond = [(0.0, -16.0), (16.0, 0.0), (0.0, 16.0), (-16.0, 0.0)]
                .map(|(dx, dy)| Point::new(x + dx, y + dy));
            draw::outline(snapshot, &diamond, 3.5, shade(0.35));
        }
    }

    fn texture(&self, widget: &impl IsA<gtk::Widget>) -> Option<gdk::Texture> {
        let snapshot = gtk::Snapshot::new();
        self.draw(&snapshot, &widget.pango_context());
        let renderer = widget.native()?.renderer()?;
        let bounds = draw::rect(0.0, 0.0, SIZE, SIZE);
        Some(renderer.render_texture(snapshot.to_node()?, Some(&bounds)))
    }
}

fn trophy(snapshot: &gtk::Snapshot, center: Point, size: f64) {
    let place = |x: f64, y: f64| Point::new(center.x + x * size, center.y + y * size);
    let cup = [
        place(-0.9, -1.0),
        place(-0.9, 0.1),
        place(-0.75, 0.5),
        place(-0.4, 0.78),
        place(0.0, 0.85),
        place(0.4, 0.78),
        place(0.75, 0.5),
        place(0.9, 0.1),
        place(0.9, -1.0),
    ];
    draw::polyline(snapshot, &cup, 4.5, draw::GOLD);
    for ((x1, y1), (x2, y2)) in [
        ((-1.1, -1.0), (1.1, -1.0)),
        ((0.0, 0.85), (0.0, 1.3)),
        ((-0.65, 1.45), (0.65, 1.45)),
        ((-0.4, 1.3), (0.4, 1.3)),
    ] {
        draw::line(snapshot, place(x1, y1), place(x2, y2), 4.5, draw::GOLD);
    }
    let handle = std::f64::consts::PI * 0.9;
    let cache = draw::Cache::default();
    for (x, start) in [(-1.05, 0.55), (1.05, -0.45)] {
        let center = place(x, -0.45);
        let span = (std::f64::consts::PI * start, handle);
        snapshot.save();
        snapshot.translate(&graphene::Point::new(center.x as f32, center.y as f32));
        cache.arc(snapshot, "handle", size * 0.42, span, 4.5, draw::GOLD);
        snapshot.restore();
    }
}

pub fn present(app: &Rc<App>, card: &Card) {
    let Some(texture) = card.texture(&app.window) else {
        app.toast(&tr("The image could not be created"));
        return;
    };
    let toasts = adw::ToastOverlay::new();
    let picture = Canvas::new(gtk::AccessibleRole::Img);
    picture.set_size_request(220, 220);
    picture.set_vexpand(true);
    picture.update_property(&[gtk::accessible::Property::Label(&card.caption())]);
    picture.set_draw({
        let texture = texture.clone();
        move |picture, snapshot| {
            let (width, height) = (f64::from(picture.width()), f64::from(picture.height()));
            let side = width.min(height);
            snapshot.append_scaled_texture(
                &texture,
                gtk::gsk::ScalingFilter::Trilinear,
                &draw::rect((width - side) / 2.0, (height - side) / 2.0, side, side),
            );
        }
    });

    let copy = gtk::Button::builder()
        .label(tr("Copy Image"))
        .css_classes(["pill", "suggested-action"])
        .build();
    copy.connect_clicked({
        let (toasts, texture, caption) = (toasts.downgrade(), texture.clone(), card.caption());
        move |button| {
            let content = gdk::ContentProvider::new_union(&[
                gdk::ContentProvider::for_value(&texture.to_value()),
                gdk::ContentProvider::for_value(&caption.to_value()),
            ]);
            match button.clipboard().set_content(Some(&content)) {
                Ok(()) => {
                    if let Some(toasts) = toasts.upgrade() {
                        toasts.add_toast(adw::Toast::new(&tr("Copied!")));
                    }
                }
                Err(error) => eprintln!("clipboard: {error}"),
            }
        }
    });
    let save = gtk::Button::builder()
        .label(tr("Save Image…"))
        .css_classes(["pill"])
        .build();
    save.connect_clicked({
        let window = app.window.downgrade();
        let toasts = toasts.downgrade();
        let score = card.score;
        move |_| {
            let (Some(window), Some(toasts)) = (window.upgrade(), toasts.upgrade()) else {
                return;
            };
            glib::spawn_future_local(save_image(window, toasts, texture.clone(), score));
        }
    });

    let buttons = adw::WrapBox::builder()
        .child_spacing(12)
        .line_spacing(12)
        .align(0.5)
        .build();
    buttons.append(&copy);
    buttons.append(&save);
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(18)
        .margin_start(18)
        .margin_end(18)
        .margin_bottom(18)
        .build();
    content.append(&picture);
    content.append(&buttons);
    toasts.set_child(Some(&content));
    let toolbar = adw::ToolbarView::builder().content(&toasts).build();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    adw::Dialog::builder()
        .title(tr("Share"))
        .content_width(460)
        .content_height(580)
        .child(&toolbar)
        .default_widget(&copy)
        .focus_widget(&copy)
        .build()
        .present(Some(&app.window));
}

async fn save_image(
    window: adw::ApplicationWindow,
    toasts: adw::ToastOverlay,
    texture: gdk::Texture,
    score: u32,
) {
    let dialog = gtk::FileDialog::builder()
        .initial_name(format!("pulse-{score}.png"))
        .build();
    let file = match dialog.save_future(Some(&window)).await {
        Ok(file) => file,
        Err(error) => {
            if !error.matches(gtk::DialogError::Dismissed) {
                eprintln!("save: {error}");
            }
            return;
        }
    };
    let saved = file
        .replace_contents_future(
            texture.save_to_png_bytes(),
            None,
            false,
            gio::FileCreateFlags::REPLACE_DESTINATION,
        )
        .await;
    let text = match saved {
        Ok(_) => tr("Image saved"),
        Err((_, error)) => {
            eprintln!("{}: {error}", file.uri());
            tr("The image could not be saved")
        }
    };
    toasts.add_toast(adw::Toast::new(&text));
}
