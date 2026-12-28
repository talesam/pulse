//! Main menu: the neon shape with a pointer in a slow orbit, and the way to
//! everything else.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gio, glib};

use crate::app::App;
use crate::canvas::Canvas;
use crate::catalog::Kind;
use crate::draw;
use crate::game::{HEADER_HEIGHT, is_letter_t};
use crate::shape::{Point, Shape};
use crate::text::{fill, tr};

/// The orbit rests after this long without anyone at the window.
const MOTION_SECONDS: f64 = 30.0;
const ORBIT_LAPS: f64 = 0.12;

pub struct MenuView {
    pub page: adw::NavigationPage,
    canvas: Canvas,
    totals: gtk::Box,
    bottom: gtk::Box,
    orbit: Cell<f64>,
    motion_left: Cell<f64>,
    last_frame: Cell<Option<i64>>,
    ticking: Cell<bool>,
    cache: draw::Cache,
}

struct Field {
    center: Point,
    unit: f64,
}

/// Room between the totals and the buttons, title included.
fn field(width: i32, height: i32, totals: &gtk::Box, bottom: &gtk::Box) -> Field {
    let taken = |part: &gtk::Box| f64::from(part.measure(gtk::Orientation::Vertical, width).1);
    let (top, footer) = (taken(totals), taken(bottom));
    let (width, height) = (f64::from(width), f64::from(height));
    let available = height - top - footer;
    let unit = (width / 640.0).min(available / 760.0).max(0.0);
    let content = 745.0 * unit;
    Field {
        center: Point::new(
            width / 2.0,
            top + (available - content) / 2.0 + 440.0 * unit,
        ),
        unit,
    }
}

impl MenuView {
    pub fn new(app: &Rc<App>) -> Rc<Self> {
        let canvas = Canvas::new(gtk::AccessibleRole::Img);
        canvas.update_property(&[
            gtk::accessible::Property::Label("Pulse"),
            gtk::accessible::Property::Description(&tr("ONE TAP. PERFECT TIMING.")),
        ]);

        let play = gtk::Button::builder()
            .label(tr("PLAY"))
            .action_name("win.play")
            .css_classes(["pulse-button", "pulse-play"])
            .build();
        let button = |label: String, action: &str, width: i32| {
            gtk::Button::builder()
                .label(label)
                .action_name(action)
                .can_shrink(true)
                .width_request(width)
                .halign(gtk::Align::Center)
                .css_classes(["pulse-button"])
                .build()
        };
        let ranking = button(tr("Ranking"), "win.ranking", 232);
        ranking.add_css_class("gold");
        let pair = gtk::Box::builder()
            .spacing(12)
            .homogeneous(true)
            .halign(gtk::Align::Center)
            .build();
        pair.append(&button(tr("Customize"), "win.customize", 156));
        pair.append(&button(tr("Settings"), "win.preferences", 156));
        let bottom = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(12)
            .valign(gtk::Align::End)
            .margin_start(12)
            .margin_end(12)
            .margin_bottom(12)
            .build();
        bottom.append(&ranking);
        bottom.append(&pair);
        bottom.append(
            &gtk::Label::builder()
                .label(concat!("v", env!("CARGO_PKG_VERSION")))
                .css_classes(["pulse-menu-text", "dimmed", "caption"])
                .build(),
        );

        let total = |classes: &[&str]| {
            gtk::Label::builder()
                .css_classes([&["pulse-menu-text", "numeric"], classes].concat())
                .build()
        };
        let best = total(&["dimmed"]);
        let orbs = total(&["pulse-orbs", "pulse-uppercase"]);
        let totals = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(4)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Start)
            .margin_top(HEADER_HEIGHT as i32)
            .build();
        totals.append(&best);
        totals.append(&orbs);

        let overlay = gtk::Overlay::builder().child(&canvas).build();
        overlay.add_overlay(&play);
        overlay.add_overlay(&bottom);
        overlay.add_overlay(&totals);
        overlay.connect_get_child_position({
            let play = play.clone();
            let (totals, bottom) = (totals.clone(), bottom.clone());
            move |overlay, child| {
                if child != play.upcast_ref::<gtk::Widget>() {
                    return None;
                }
                let field = field(overlay.width(), overlay.height(), &totals, &bottom);
                let (_, size) = child.preferred_size();
                let width = size.width().max((360.0 * field.unit) as i32);
                let height = size.height().max((108.0 * field.unit) as i32);
                Some(gtk::gdk::Rectangle::new(
                    field.center.x as i32 - width / 2,
                    field.center.y as i32 - height / 2,
                    width,
                    height,
                ))
            }
        });

        let header = adw::HeaderBar::builder().show_title(false).build();
        header.pack_end(&main_menu());

        let toolbar = adw::ToolbarView::builder()
            .content(&overlay)
            .extend_content_to_top_edge(true)
            .build();
        toolbar.add_top_bar(&header);

        let view = Rc::new(Self {
            page: adw::NavigationPage::builder()
                .title("Pulse")
                .child(&toolbar)
                .build(),
            canvas,
            totals,
            bottom,
            orbit: Cell::new(0.0),
            motion_left: Cell::new(MOTION_SECONDS),
            last_frame: Cell::new(None),
            ticking: Cell::new(false),
            cache: draw::Cache::default(),
        });

        let refresh = {
            let app = Rc::downgrade(app);
            let view = Rc::downgrade(&view);
            move || {
                let (Some(app), Some(view)) = (app.upgrade(), view.upgrade()) else {
                    return;
                };
                best.set_label(&fill(&tr("BEST %d"), &[&app.progress().best]));
                orbs.set_label(&format!("◇ {} {}", app.progress().orbs, tr("Orbs")));
                view.canvas.queue_draw();
            }
        };
        refresh();
        app.on_change(refresh);

        view.canvas.set_draw({
            let app = Rc::downgrade(app);
            let view = Rc::downgrade(&view);
            move |canvas, snapshot| {
                if let (Some(app), Some(view)) = (app.upgrade(), view.upgrade()) {
                    view.draw(&app, canvas, snapshot);
                }
            }
        });
        view.page.connect_showing({
            let app = Rc::downgrade(app);
            move |_| {
                // The first showing comes before the window is ready for a toast.
                if let Some(app) = app.upgrade()
                    && app.window.is_mapped()
                {
                    app.claim_daily_bonus();
                }
            }
        });
        view.page.connect_shown(move |_| {
            play.grab_focus();
        });
        view.canvas.connect_map({
            let view = view.clone();
            move |_| view.wake()
        });
        app.window.connect_is_active_notify({
            let view = view.clone();
            move |window| {
                if window.is_active() {
                    view.wake();
                }
            }
        });
        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion({
            let view = Rc::downgrade(&view);
            move |_, _, _| {
                if let Some(view) = view.upgrade() {
                    view.wake();
                }
            }
        });
        view.page.add_controller(motion);

        // On release, so that the key held down does not repeat into the run.
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_released(|keys, key, code, _| {
            if let Some(page) = keys.widget()
                && is_letter_t(&page, key, code)
                && let Err(error) = page.activate_action("win.play", None)
            {
                eprintln!("play: {error}");
            }
        });
        view.page.add_controller(keys);
        view
    }

    fn wake(self: &Rc<Self>) {
        self.motion_left.set(MOTION_SECONDS);
        if self.ticking.get()
            || !self.canvas.is_mapped()
            || !self.canvas.settings().is_gtk_enable_animations()
        {
            return;
        }
        self.ticking.set(true);
        self.last_frame.set(None);
        let view = Rc::downgrade(self);
        self.canvas.add_tick_callback(move |_, clock| {
            view.upgrade()
                .map_or(glib::ControlFlow::Break, |view| view.advance(clock))
        });
    }

    fn advance(&self, clock: &gtk::gdk::FrameClock) -> glib::ControlFlow {
        let now = clock.frame_time();
        let seconds = self
            .last_frame
            .replace(Some(now))
            .map_or(0.0, |last| (now - last) as f64 / 1e6);
        self.motion_left.set(self.motion_left.get() - seconds);
        if self.motion_left.get() <= 0.0 || !self.canvas.is_mapped() {
            self.ticking.set(false);
            return glib::ControlFlow::Break;
        }
        self.orbit
            .set((self.orbit.get() + ORBIT_LAPS * seconds).fract());
        self.canvas.queue_draw();
        glib::ControlFlow::Continue
    }

    fn draw(&self, app: &App, canvas: &Canvas, snapshot: &gtk::Snapshot) {
        let (width, height) = (f64::from(canvas.width()), f64::from(canvas.height()));
        let progress = app.progress();
        let cache = &self.cache;
        let background = progress.equipped(Kind::Background);
        cache.backdrop(snapshot, background, (width, height));

        let accent = app.accent();
        let field = field(canvas.width(), canvas.height(), &self.totals, &self.bottom);
        snapshot.save();
        snapshot.translate(&gtk::graphene::Point::new(
            field.center.x as f32,
            field.center.y as f32,
        ));
        snapshot.scale(field.unit as f32, field.unit as f32);
        let shape = Shape::new(6, 250.0);
        let echo = Shape::new(6, 300.0);
        cache.outline(snapshot, &echo, 2.0, draw::alpha(accent, 0.06));
        cache.outline(snapshot, &shape, 6.0, draw::alpha(draw::INK, 0.14));
        let zone = (shape.perimeter * 0.125, shape.perimeter * 0.04);
        cache.segment(snapshot, &shape, zone, 12.0, draw::alpha(accent, 0.45));
        let position = self.orbit.get() * shape.perimeter;
        let at = shape.point_at(position);
        let across = shape.tangent_at(position).orthogonal();
        draw::line(
            snapshot,
            at.offset(across, -18.0),
            at.offset(across, 18.0),
            6.0,
            draw::alpha(draw::INK, 0.5),
        );
        draw::circle(snapshot, at, 5.0, draw::alpha(draw::INK, 0.6));

        let context = canvas.pango_context();
        let title = Point::new(0.0, -384.0);
        cache.text(snapshot, &context, "PULSE", title, 104.0, draw::INK);
        let tagline = tr("ONE TAP. PERFECT TIMING.");
        let below = Point::new(0.0, -310.0);
        cache.text(snapshot, &context, &tagline, below, 26.0, draw::DIM);
        snapshot.restore();
    }
}

fn main_menu() -> gtk::MenuButton {
    let menu = gio::Menu::new();
    for (label, action) in [
        (tr("Settings"), "win.preferences"),
        (tr("Keyboard Shortcuts"), "win.shortcuts"),
        (tr("Play on Android"), "win.android"),
        (tr("About Pulse"), "win.about"),
    ] {
        menu.append(Some(&label), Some(action));
    }
    gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .primary(true)
        .tooltip_text(tr("Main Menu"))
        .build()
}
