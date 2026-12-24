//! A run on screen. While it lasts nothing but the field reacts to a tap; the
//! buttons come with the result.

use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::{gdk, glib, graphene};

use crate::app::{App, orbs_label, orbs_text, prize_text};
use crate::canvas::Canvas;
use crate::catalog::Kind;
use crate::draw;
use crate::engine::{Engine, Event, Miss, RADIUS, SIDES, Zone};
use crate::progress::Prize;
use crate::random::Random;
use crate::shape::{Point, Shape};
use crate::share::{self, Card};
use crate::text::{fill, msgid, tr};

pub const HEADER_HEIGHT: f64 = 47.0;
const OUTLINE_WIDTH: f64 = 8.0;
/// A tap meant for the run that just ended does not start another.
const RESULT_UNLOCK: Duration = Duration::from_millis(400);
/// The end of a run plays in slow motion for this long.
const SLOW_MOTION_SECONDS: f64 = 0.3;
const SLOW_MOTION_SPEED: f64 = 0.15;
/// Frames go on this long after a run ends, for its effects to finish.
const EPILOGUE_SECONDS: f64 = 1.2;
const LONGEST_FRAME_SECONDS: f64 = 0.05;

const SHAPE_NAMES: [&str; SIDES.len()] = [
    msgid("CIRCLE"),
    msgid("HEXAGON"),
    msgid("PENTAGON"),
    msgid("SQUARE"),
    msgid("TRIANGLE"),
];
const SERENE_COLORS: [gdk::RGBA; 6] = [
    draw::rgb(0x00e5ff),
    draw::rgb(0xffc857),
    draw::rgb(0x3dffb0),
    draw::rgb(0xb57bff),
    draw::rgb(0x7dd3fc),
    draw::rgb(0xff9ecb),
];

struct Particle {
    at: Point,
    velocity: Point,
    damping: f64,
    size: f64,
    age: f64,
    lifetime: f64,
    color: gdk::RGBA,
}

struct Burst {
    count: u32,
    speed: std::ops::Range<f64>,
    damping: std::ops::Range<f64>,
    size: std::ops::Range<f64>,
    lifetime: f64,
}

const HIT_BURST: Burst = Burst {
    count: 24,
    speed: 120.0..320.0,
    damping: 60.0..140.0,
    size: 2.0..5.0,
    lifetime: 0.5,
};
const PERFECT_BURST: Burst = Burst {
    count: 48,
    speed: 180.0..460.0,
    damping: 60.0..160.0,
    size: 2.5..6.0,
    lifetime: 0.7,
};

struct Feedback {
    text: String,
    color: gdk::RGBA,
    strength: f64,
}

#[derive(Default)]
struct Effects {
    time: f64,
    flash: f64,
    shake: f64,
    /// Ring of the mint theme: where it started and how far it has grown.
    echo: Option<(Point, f64)>,
    feedback: Option<Feedback>,
    particles: Vec<Particle>,
    trail: Vec<(f64, Point)>,
    slow_motion: f64,
    epilogue: f64,
}

struct ResultPanel {
    panel: gtk::Box,
    best: gtk::Label,
    score: gtk::Label,
    miss: gtk::Label,
    earned: gtk::Label,
    phase: gtk::Label,
    prize: gtk::Label,
    again: gtk::Button,
    share: gtk::Button,
}

pub struct GameView {
    app: Rc<App>,
    canvas: Canvas,
    engine: RefCell<Engine>,
    effects: RefCell<Effects>,
    best: gtk::Label,
    orbs: gtk::Label,
    shield: gtk::Label,
    result: ResultPanel,
    last_frame: Cell<Option<i64>>,
    tick: RefCell<Option<gtk::TickCallbackId>>,
    /// The player went to another window; their next tap resumes the run.
    paused: Cell<bool>,
    cache: draw::Cache,
    result_locked: Cell<bool>,
}

impl GameView {
    pub const TAG: &str = "game";

    pub fn open(app: &Rc<App>) -> adw::NavigationPage {
        let canvas = Canvas::new(gtk::AccessibleRole::Img);
        canvas.set_focusable(true);
        canvas.update_property(&[
            gtk::accessible::Property::Label(&tr("Game")),
            gtk::accessible::Property::Description(&hint()),
        ]);
        let result = ResultPanel::new();
        let overlay = gtk::Overlay::builder().child(&canvas).build();
        overlay.add_overlay(&result.panel);

        let best = gtk::Label::builder()
            .css_classes(["dimmed", "heading", "numeric"])
            .ellipsize(pango::EllipsizeMode::End)
            .build();
        let orbs = orbs_label();
        let shield = gtk::Label::builder()
            .label(tr("SHIELD"))
            .css_classes(["pulse-shield"])
            .visible(false)
            .build();
        let header = adw::HeaderBar::builder().title_widget(&best).build();
        header.pack_start(&shield);
        header.pack_end(&orbs);
        let toolbar = adw::ToolbarView::builder()
            .content(&overlay)
            .extend_content_to_top_edge(true)
            .build();
        toolbar.add_top_bar(&header);
        let page = adw::NavigationPage::builder()
            .title(tr("Game"))
            .tag(Self::TAG)
            .child(&toolbar)
            .build();

        let serene = app.progress().serene;
        best.set_visible(!serene);
        orbs.set_visible(!serene);
        let view = Rc::new(Self {
            app: app.clone(),
            canvas,
            engine: RefCell::new(Engine::new(serene, Random::new())),
            effects: RefCell::default(),
            best,
            orbs,
            shield,
            result,
            last_frame: Cell::new(None),
            tick: RefCell::default(),
            paused: Cell::new(false),
            cache: draw::Cache::default(),
            result_locked: Cell::new(false),
        });
        view.connect(&page);
        view.start();
        page
    }

    fn connect(self: &Rc<Self>, page: &adw::NavigationPage) {
        self.canvas.set_draw({
            let view = Rc::downgrade(self);
            move |canvas, snapshot| {
                if let Some(view) = view.upgrade() {
                    view.draw(canvas, snapshot);
                }
            }
        });

        let view = Rc::downgrade(self);
        let canvas = &self.canvas;
        self.app.window.connect_closure(
            "notify::is-active",
            false,
            glib::closure_local!(
                #[watch]
                canvas,
                move |window: adw::ApplicationWindow, _: glib::ParamSpec| {
                    if let Some(view) = view.upgrade()
                        && canvas.is_mapped()
                        && !window.is_active()
                        && view.engine.borrow().alive
                    {
                        view.pause();
                    }
                }
            ),
        );

        let click = gtk::GestureClick::builder().button(0).build();
        click.connect_pressed({
            let view = Rc::downgrade(self);
            move |_, _, _, _| {
                if let Some(view) = view.upgrade() {
                    view.tap();
                }
            }
        });
        self.canvas.add_controller(click);

        let keys = gtk::EventControllerKey::builder()
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        keys.connect_key_pressed({
            let view = Rc::downgrade(self);
            move |_, key, code, _| {
                view.upgrade().map_or(glib::Propagation::Proceed, |view| {
                    view.key_pressed(key, code)
                })
            }
        });
        page.add_controller(keys);

        self.result.share.connect_clicked({
            let view = Rc::downgrade(self);
            move |_| {
                if let Some(view) = view.upgrade() {
                    let card = Card::new(&view.app, &view.engine.borrow());
                    share::present(&view.app, &card);
                }
            }
        });
        self.result.again.connect_clicked({
            let view = Rc::downgrade(self);
            move |_| {
                if let Some(view) = view.upgrade() {
                    view.start();
                }
            }
        });

        // The page owns the view until it leaves the screen.
        page.connect_shown({
            let view = Rc::downgrade(self);
            move |_| {
                if let Some(view) = view.upgrade() {
                    view.canvas.grab_focus();
                }
            }
        });
        let owner = RefCell::new(Some(self.clone()));
        page.connect_hidden(move |_| {
            if let Some(view) = owner.take() {
                view.close();
            }
        });
    }

    fn close(&self) {
        if let Some(tick) = self.tick.take() {
            tick.remove();
        }
        self.app.set_in_run(false);
        self.app.sound.close();
    }

    fn start(self: &Rc<Self>) {
        let serene = self.app.progress().serene;
        self.engine.replace(Engine::new(serene, Random::new()));
        self.effects.replace(Effects::default());
        self.result.panel.set_visible(false);
        self.best.set_visible(!serene);
        self.shield.set_visible(false);
        self.show_totals(false);
        self.canvas.grab_focus();
        self.play_on();
    }

    fn pause(&self) {
        self.paused.set(true);
        self.close();
        self.canvas.queue_draw();
    }

    fn play_on(self: &Rc<Self>) {
        self.paused.set(false);
        if self.app.progress().sound {
            self.app.sound.open();
        }
        self.app.set_in_run(true);
        self.last_frame.set(None);
        if self.tick.borrow().is_none() {
            let view = Rc::downgrade(self);
            let tick = self.canvas.add_tick_callback(move |_, clock| {
                view.upgrade()
                    .map_or(glib::ControlFlow::Break, |view| view.advance(clock))
            });
            self.tick.replace(Some(tick));
        }
    }

    fn show_totals(&self, new_best: bool) {
        let progress = self.app.progress();
        let best = if new_best {
            tr("BEST %d — NEW!")
        } else {
            tr("BEST %d")
        };
        self.best.set_label(&fill(&best, &[&progress.best]));
        self.orbs.set_label(&orbs_text(progress.orbs));
    }

    fn key_pressed(self: &Rc<Self>, key: gdk::Key, code: u32) -> glib::Propagation {
        let letter = is_letter_t(&self.canvas, key, code);
        if !letter && !matches!(key, gdk::Key::space | gdk::Key::KP_Space) {
            return glib::Propagation::Proceed;
        }
        let repeated = self.app.key_repeats();
        if self.engine.borrow().alive {
            if !repeated {
                self.tap();
            }
            return glib::Propagation::Stop;
        }
        if repeated || self.result_locked.get() {
            glib::Propagation::Stop
        } else if letter {
            self.start();
            glib::Propagation::Stop
        } else {
            // Space presses the focused button.
            glib::Propagation::Proceed
        }
    }

    fn tap(self: &Rc<Self>) {
        if self.paused.get() {
            self.play_on();
            return;
        }
        let events = self.engine.borrow_mut().tap();
        self.react(&events);
    }

    fn advance(self: &Rc<Self>, clock: &gdk::FrameClock) -> glib::ControlFlow {
        let now = clock.frame_time();
        let elapsed = self
            .last_frame
            .replace(Some(now))
            .map_or(0.0, |last| (now - last) as f64 / 1e6)
            .min(LONGEST_FRAME_SECONDS);
        let seconds = self.effects.borrow_mut().scale_time(elapsed);
        let events = self.engine.borrow_mut().advance(seconds);
        self.effects
            .borrow_mut()
            .advance(seconds, &self.engine.borrow());
        self.react(&events);
        self.canvas.queue_draw();
        if !self.engine.borrow().alive && self.effects.borrow().epilogue <= 0.0 {
            self.tick.take();
            self.app.sound.close();
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    }

    fn react(self: &Rc<Self>, events: &[Event]) {
        for event in events {
            self.react_to(*event);
        }
        self.shield.set_visible(self.engine.borrow().shield);
    }

    fn react_to(self: &Rc<Self>, event: Event) {
        let engine = self.engine.borrow();
        let accent = self.app.accent();
        let at = engine.shape.point_at(engine.pointer);
        let sound = &self.app.sound;
        let random = &self.app.random;
        let mut effects = self.effects.borrow_mut();
        match event {
            Event::FirstOfTwo => {
                sound.play_first_of_two();
                effects.burst(random, &HIT_BURST, at, accent);
                effects.say("1/2".into(), draw::DOUBLE);
            }
            Event::Hit { semitones } => {
                sound.play_hit(semitones);
                effects.flash = 1.0;
                if self.app.progress().equipped(Kind::Theme) == "mint" {
                    effects.echo = Some((at, 0.0));
                }
                let color = if engine.serene {
                    serene_color(engine.score)
                } else {
                    accent
                };
                effects.burst(random, &HIT_BURST, at, color);
            }
            Event::Perfect { multiplier } => {
                effects.particles.clear();
                effects.burst(random, &PERFECT_BURST, at, draw::GOLD);
                effects.shake = 7.0;
                effects.say(fill(&tr("PERFECT! ×%d"), &[&multiplier]), draw::GOLD);
            }
            Event::GoldenHit { orbs } => effects.say(format!("+{orbs} ◇"), draw::GOLD),
            Event::ShieldGained | Event::ShieldSpent => effects.say(tr("SHIELD"), draw::SHIELD),
            Event::ShapeChanged => {
                // A trail does not cross from one shape to the next.
                effects.trail.clear();
                let name = tr(SHAPE_NAMES[engine.shape_index]);
                if !engine.serene {
                    effects.say(fill(&tr("NEW SHAPE: %s"), &[&name]), accent);
                }
            }
            Event::PhaseReached { bonus } => {
                effects.shake = 10.0;
                effects.burst(random, &PERFECT_BURST, at, draw::GOLD);
                let phase = engine.phase;
                effects.say(fill(&tr("PHASE %d! +%d ◇"), &[&phase, &bonus]), draw::GOLD);
                let trophies = self.app.update(|progress| progress.reach_phase(phase));
                for trophy in trophies {
                    self.app.toast(&prize_text(Prize::Item(trophy)));
                }
            }
            Event::SereneMiss => effects.say(tr("All good, keep going"), draw::SHIELD),
            Event::Died(miss) => {
                effects.slow_motion = SLOW_MOTION_SECONDS;
                effects.epilogue = EPILOGUE_SECONDS;
                drop(effects);
                drop(engine);
                self.finish(miss);
            }
        }
    }

    fn finish(self: &Rc<Self>, miss: Miss) {
        let (score, phase, orbs) = {
            let engine = self.engine.borrow();
            (engine.score, engine.phase, engine.run_orbs)
        };
        self.app.sound.play_miss();
        let run = self
            .app
            .update(|progress| progress.finish_run(score, orbs, &self.app.random));
        self.show_totals(run.new_best);
        self.app.submit_score(score, phase);
        self.app.set_in_run(false);

        let miss = match miss {
            Miss::PassedThrough => tr("PASSED RIGHT THROUGH"),
            Miss::OffBySeconds(seconds) => {
                let template = if seconds < 0.06 {
                    tr("SO CLOSE! %.2fs OFF")
                } else {
                    tr("MISSED BY %.2fs")
                };
                fill(&template, &[&format!("{seconds:.2}")])
            }
        };
        let result = &self.result;
        // The panel shows the record in place of the header.
        self.best.set_visible(false);
        result.best.set_label(&self.best.label());
        if run.new_best {
            result.best.add_css_class("new");
        } else {
            result.best.remove_css_class("new");
        }
        result.score.set_label(&score.to_string());
        result.miss.set_label(&miss);
        result
            .earned
            .set_label(&fill(&tr("+%d ◇ this run"), &[&orbs]));
        result.phase.set_label(&fill(&tr("PHASE %d"), &[&phase]));
        result.prize.set_visible(run.capsule.is_some());
        if let Some(prize) = run.capsule {
            result.prize.set_label(&prize_text(prize));
        }
        result.panel.set_visible(true);
        self.canvas.announce(
            &format!("{score}. {miss}"),
            gtk::AccessibleAnnouncementPriority::High,
        );

        self.result_locked.set(true);
        result.panel.set_sensitive(false);
        glib::timeout_add_local_once(RESULT_UNLOCK, {
            let view = Rc::downgrade(self);
            move || {
                if let Some(view) = view.upgrade() {
                    view.result_locked.set(false);
                    view.result.panel.set_sensitive(true);
                    view.result.again.grab_focus();
                }
            }
        });
    }

    fn draw(&self, canvas: &Canvas, snapshot: &gtk::Snapshot) {
        let (width, height) = (f64::from(canvas.width()), f64::from(canvas.height()));
        let progress = self.app.progress();
        let background = progress.equipped(Kind::Background);
        self.cache.backdrop(snapshot, background, (width, height));

        let available = height - HEADER_HEIGHT;
        let unit = (width / 620.0).min(available / 690.0);
        if unit <= 0.0 {
            return;
        }
        let effects = self.effects.borrow();
        let shake = if canvas.settings().is_gtk_enable_animations() {
            effects.shake
        } else {
            0.0
        };
        // Whole pixels, for the strokes already rasterized to serve again.
        let pixel = unit
            * canvas
                .native()
                .and_then(|native| native.surface())
                .map_or(1.0, |surface| surface.scale());
        let sway = |turns: f64| {
            let wave = (effects.time * turns * TAU).sin();
            ((shake * wave * pixel).round() / pixel) as f32
        };
        snapshot.save();
        snapshot.translate(&graphene::Point::new(
            (width / 2.0) as f32,
            (HEADER_HEIGHT + available / 2.0 + 26.0 * unit) as f32,
        ));
        snapshot.scale(unit as f32, unit as f32);

        snapshot.save();
        snapshot.translate(&graphene::Point::new(sway(9.0), sway(7.0)));
        self.draw_field(snapshot, &effects);
        snapshot.restore();
        self.draw_words(canvas, snapshot, &effects);
        snapshot.restore();
    }

    fn draw_field(&self, snapshot: &gtk::Snapshot, effects: &Effects) {
        let engine = self.engine.borrow();
        let progress = self.app.progress();
        let accent = self.app.accent();
        let theme = progress.equipped(Kind::Theme);
        let shape = &engine.shape;

        let mut ring = draw::mix(draw::INK, draw::rgb(0xffffff), effects.flash);
        let rest = if engine.alive { 0.35 } else { 0.12 };
        ring = draw::alpha(ring, rest + effects.flash * (1.0 - rest));
        if engine.shield {
            ring = draw::mix(ring, draw::SHIELD, 0.5);
        }
        if engine.shape_index == 0 {
            draw::ring(snapshot, Point::new(0.0, 0.0), RADIUS, OUTLINE_WIDTH, ring);
        } else {
            self.cache.outline(snapshot, shape, OUTLINE_WIDTH, ring);
        }

        let at = shape.point_at(engine.pointer);
        if engine.alive {
            for (index, target) in engine.targets.iter().enumerate() {
                if !target.visible() {
                    continue;
                }
                let strength = if index < engine.target_index {
                    0.25
                } else {
                    1.0
                };
                let color = match target.zone {
                    Zone::Normal if engine.serene => serene_color(engine.score),
                    Zone::Normal => accent,
                    Zone::Gold => draw::GOLD,
                    Zone::Double => draw::DOUBLE,
                    Zone::Ghost => draw::GHOST,
                    Zone::Shield => draw::SHIELD,
                };
                let zone = (target.center, engine.zone_half);
                let glow = 0.28 * strength;
                if theme == "magenta" {
                    self.draw_breathing_glow(snapshot, shape, zone, color, (glow, effects.time));
                } else {
                    let glow = draw::alpha(color, glow);
                    self.cache
                        .segment(snapshot, shape, zone, OUTLINE_WIDTH + 26.0, glow);
                }
                self.cache.segment(
                    snapshot,
                    shape,
                    zone,
                    OUTLINE_WIDTH + 8.0,
                    draw::alpha(color, strength),
                );
            }
            draw_theme(snapshot, &self.cache, theme, &engine, effects, accent);
            let trail: Vec<Point> = effects.trail.iter().map(|(_, at)| *at).collect();
            draw::trail(
                snapshot,
                progress.equipped(Kind::Trail),
                &trail,
                accent,
                effects.time,
            );
        }

        for particle in &effects.particles {
            let left = 1.0 - particle.age / particle.lifetime;
            let half = particle.size / 2.0;
            snapshot.append_color(
                &draw::alpha(particle.color, left),
                &draw::rect(
                    particle.at.x - half,
                    particle.at.y - half,
                    particle.size,
                    particle.size,
                ),
            );
        }

        let tangent = shape.tangent_at(engine.pointer);
        self.cache.pointer(
            snapshot,
            progress.equipped(Kind::Pointer),
            at,
            Point::new(tangent.x * engine.direction, tangent.y * engine.direction),
            if engine.alive { draw::INK } else { draw::MISS },
            effects.time,
        );
    }

    /// Two strokes of fixed width that fade into each other: a width that changed
    /// with every frame would be rasterized with every frame.
    fn draw_breathing_glow(
        &self,
        snapshot: &gtk::Snapshot,
        shape: &Shape,
        zone: (f64, f64),
        color: gdk::RGBA,
        (glow, time): (f64, f64),
    ) {
        let breath = (time * 4.5).sin();
        let glow = glow * (0.85 + 0.35 * breath);
        let outside = glow * (0.5 + 0.5 * breath);
        // Over the wide stroke, this adds up to `glow`.
        let inside = 1.0 - (1.0 - glow) / (1.0 - outside);
        for (width, strength) in [(43.0, outside), (25.0, inside)] {
            let color = draw::alpha(color, strength);
            self.cache.segment(snapshot, shape, zone, width, color);
        }
    }

    fn draw_words(&self, canvas: &Canvas, snapshot: &gtk::Snapshot, effects: &Effects) {
        let engine = self.engine.borrow();
        let context = canvas.pango_context();
        let word = |text: &str, y: f64, size: f64, color| {
            let center = Point::new(0.0, y);
            self.cache
                .text(snapshot, &context, text, center, size, color);
        };
        if effects.time == 0.0 {
            // Loading a font size takes milliseconds: before the first tap, in a
            // color too faint to show, not on the frame of a hit.
            let unseen = draw::alpha(draw::INK, 0.001);
            word("0123456789", -15.0, 120.0, unseen);
            word("×0123456789", 78.0, 46.0, unseen);
            let hit = fill(&tr("PERFECT! ×%d"), &[&1_234_567_890]);
            word(&hit, -316.0, 40.0, unseen);
        }
        if let Some(feedback) = &effects.feedback {
            let color = draw::alpha(feedback.color, feedback.strength);
            word(&feedback.text, -316.0, 40.0, color);
        }
        if !engine.alive {
            return;
        }
        word(&engine.score.to_string(), -15.0, 120.0, draw::INK);
        if engine.multiplier > 1 {
            word(&format!("×{}", engine.multiplier), 78.0, 46.0, draw::GOLD);
        }
        if engine.phase > 1 {
            word(
                &fill(&tr("PHASE %d"), &[&engine.phase]),
                126.0,
                28.0,
                draw::DIM,
            );
        }
        if engine.score == 0 || self.paused.get() {
            word(&hint(), 90.0, 24.0, draw::DIM);
        }
    }
}

pub fn hint() -> String {
    tr("Press T or Space to play")
}

/// Whether the key is T, also while a Cyrillic, Greek or Hebrew layout is active.
pub fn is_letter_t(widget: &impl IsA<gtk::Widget>, key: gdk::Key, code: u32) -> bool {
    match key.to_unicode() {
        Some(letter) if letter.is_ascii() => letter.eq_ignore_ascii_case(&'t'),
        Some(_) => widget
            .display()
            .map_keycode(code)
            .is_some_and(|keys| keys.iter().any(|(_, key)| *key == gdk::Key::t)),
        None => false,
    }
}

fn serene_color(score: u32) -> gdk::RGBA {
    SERENE_COLORS[score as usize % SERENE_COLORS.len()]
}

/// The signature of each theme; cyan stays clean on purpose.
fn draw_theme(
    snapshot: &gtk::Snapshot,
    cache: &draw::Cache,
    theme: &str,
    engine: &Engine,
    effects: &Effects,
    accent: gdk::RGBA,
) {
    let (shape, time) = (&engine.shape, effects.time);
    let white = draw::rgb(0xffffff);
    match theme {
        "mint" => {
            if let Some((at, grown)) = effects.echo {
                let color = draw::alpha(accent, (1.0 - grown) * 0.5);
                draw::ring(snapshot, at, 14.0 + grown * 90.0, 3.5, color);
            }
        }
        "violet" => {
            let turn = (time * 0.16).fract();
            let beam = (engine.shape_index != 0)
                .then(|| shape.segment(turn * shape.perimeter, shape.perimeter * 0.025));
            let light = draw::rgb(0xd9b8ff);
            for (width, strength) in [(26.0, 0.20), (10.0, 0.55)] {
                let color = draw::alpha(light, strength);
                match beam.as_deref() {
                    None => {
                        let sweep = 0.05 * TAU;
                        let span = (turn * TAU - TAU / 4.0 - sweep / 2.0, sweep);
                        cache.arc(snapshot, "beam", RADIUS, span, width, color);
                    }
                    Some(&[from, to]) => draw::line(snapshot, from, to, width, color),
                    Some(beam) => draw::polyline(snapshot, beam, width, color),
                }
            }
        }
        "amber" => {
            let at = shape.point_at(engine.pointer);
            let moment = (time * 18.0) as u32;
            for spark in 0..3 {
                let (x, y) = (draw::noise(moment, spark), draw::noise(moment, spark + 3));
                let place = Point::new(at.x + (x - 0.5) * 78.0, at.y + (y - 0.5) * 78.0);
                let color = draw::alpha(draw::GOLD, 0.55 * (1.0 - y));
                draw::circle(snapshot, place, 1.4 + x * 2.2, color);
            }
        }
        "sunset" => {
            let pink = draw::rgb(0xff3d9a);
            for part in 0..48 {
                let share = f64::from(part) / 48.0;
                let wave = 0.5 + 0.5 * (share * TAU + time * 0.9).sin();
                let color = draw::alpha(draw::mix(accent, pink, wave), 0.5);
                let half = shape.perimeter / 96.0;
                let center = share * shape.perimeter + half;
                cache.segment(snapshot, shape, (center, half), OUTLINE_WIDTH, color);
            }
        }
        "ice" => {
            let step = time / 0.35;
            let light = (step.fract() * std::f64::consts::PI).sin() * 0.85;
            for glint in 0..6 {
                let at = shape.point_at(draw::noise(step as u32, glint) * shape.perimeter);
                draw::circle(snapshot, at, 2.0, draw::alpha(white, light));
                for arm in [Point::new(5.0, 0.0), Point::new(0.0, 5.0)] {
                    draw::line(
                        snapshot,
                        at.offset(arm, -1.0),
                        at.offset(arm, 1.0),
                        1.5,
                        draw::alpha(white, light * 0.5),
                    );
                }
            }
        }
        _ => {}
    }
}

impl Effects {
    fn scale_time(&mut self, seconds: f64) -> f64 {
        self.epilogue = (self.epilogue - seconds).max(0.0);
        if self.slow_motion > 0.0 {
            self.slow_motion -= seconds;
            seconds * SLOW_MOTION_SPEED
        } else {
            seconds
        }
    }

    fn advance(&mut self, seconds: f64, engine: &Engine) {
        self.time += seconds;
        self.flash = (self.flash - seconds * 4.0).max(0.0);
        self.shake *= 1.0 - (seconds * 10.0).min(1.0);
        if let Some((_, grown)) = &mut self.echo {
            *grown += seconds * 1.8;
        }
        self.echo = self.echo.filter(|(_, grown)| *grown < 1.0);
        if let Some(feedback) = &mut self.feedback {
            feedback.strength -= seconds * 1.6;
        }
        self.feedback.take_if(|feedback| feedback.strength <= 0.0);
        for particle in &mut self.particles {
            particle.age += seconds;
            let speed = particle.velocity.x.hypot(particle.velocity.y);
            let kept = (1.0 - particle.damping * seconds / speed.max(1.0)).max(0.0);
            particle.velocity = Point::new(particle.velocity.x * kept, particle.velocity.y * kept);
            particle.at = particle.at.offset(particle.velocity, seconds);
        }
        self.particles
            .retain(|particle| particle.age < particle.lifetime);
        if engine.alive {
            let oldest = self.time - draw::TRAIL_SECONDS;
            self.trail.retain(|(time, _)| *time >= oldest);
            self.trail
                .push((self.time, engine.shape.point_at(engine.pointer)));
        }
    }

    fn burst(&mut self, random: &Random, burst: &Burst, at: Point, color: gdk::RGBA) {
        for _ in 0..burst.count {
            let (sin, cos) = random.between(0.0..TAU).sin_cos();
            let speed = random.between(burst.speed.clone());
            self.particles.push(Particle {
                at,
                velocity: Point::new(cos * speed, sin * speed),
                damping: random.between(burst.damping.clone()),
                size: random.between(burst.size.clone()),
                age: 0.0,
                lifetime: burst.lifetime,
                color,
            });
        }
    }

    fn say(&mut self, text: String, color: gdk::RGBA) {
        self.feedback = Some(Feedback {
            text,
            color,
            strength: 1.0,
        });
    }
}

impl ResultPanel {
    fn new() -> Self {
        let label = |classes: &[&str]| {
            gtk::Label::builder()
                .css_classes(classes.to_vec())
                .wrap(true)
                .justify(gtk::Justification::Center)
                .build()
        };
        let best = label(&["pulse-best", "heading", "numeric"]);
        best.set_halign(gtk::Align::Center);
        let score = label(&["pulse-score", "numeric"]);
        let miss = label(&["heading", "error"]);
        let earned = label(&["pulse-tile", "pulse-orbs"]);
        let phase = label(&["pulse-tile", "heading"]);
        let prize = label(&["pulse-tile", "pulse-prize", "heading"]);
        let button = |text: String, classes: &[&str]| {
            gtk::Button::builder()
                .label(text)
                .css_classes(classes.to_vec())
                .build()
        };
        let again = button(tr("Restart"), &["pill", "suggested-action"]);
        let share = button(tr("Share"), &["pill"]);
        let menu = button(tr("Menu"), &["pill"]);
        menu.set_action_name(Some("navigation.pop"));

        let android = gtk::Button::builder()
            .child(
                &adw::ButtonContent::builder()
                    .icon_name("pulse-android")
                    .label(tr("Play on Android"))
                    .build(),
            )
            .action_name("win.android")
            .css_classes(["pill", "flat"])
            .build();

        let panel = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .spacing(10)
            .width_request(320)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .margin_top(HEADER_HEIGHT as i32)
            .margin_start(12)
            .margin_end(12)
            .css_classes(["pulse-result"])
            .visible(false)
            .build();
        let row = |children: [&gtk::Widget; 2]| {
            let row = gtk::Box::builder().spacing(10).homogeneous(true).build();
            for child in children {
                row.append(child);
            }
            row
        };
        for child in [&best, &score, &miss] {
            panel.append(child);
        }
        panel.append(&row([earned.upcast_ref(), phase.upcast_ref()]));
        panel.append(&prize);
        panel.append(&again);
        panel.append(&row([share.upcast_ref(), menu.upcast_ref()]));
        panel.append(&android);
        Self {
            panel,
            best,
            score,
            miss,
            earned,
            phase,
            prize,
            again,
            share,
        }
    }
}
