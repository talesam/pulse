//! What the screens share: progress, sound, ranking, and the window they live in.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use crate::catalog::Kind;
use crate::draw;
use crate::focus_mode::FocusMode;
use crate::game::GameView;
use crate::menu::MenuView;
use crate::progress::{Prize, Progress};
use crate::random::Random;
use crate::ranking_api::RankingApi;
use crate::sound::Sound;
use crate::text::{fill, tr};
use crate::{customize, preferences, ranking};

/// Above the user's style sheet: the backdrops are always dark, and the text of a
/// light theme cannot be read on them.
const STYLE_PRIORITY: u32 = gtk::STYLE_PROVIDER_PRIORITY_USER + 1;

/// The palette is the dark one of libadwaita. The rules on bare widgets undo the
/// colors that a theme gives them directly.
const STYLE: &str = "
window.pulse {
    --window-bg-color: #222226; --window-fg-color: white;
    --view-bg-color: #1d1d20; --view-fg-color: white;
    --headerbar-bg-color: #2e2e32; --headerbar-fg-color: white;
    --headerbar-backdrop-color: #222226;
    --card-bg-color: rgb(255 255 255 / 8%); --card-fg-color: white;
    --dialog-bg-color: #36363a; --dialog-fg-color: white;
    --popover-bg-color: #36363a; --popover-fg-color: white;
    --active-toggle-bg-color: rgb(255 255 255 / 20%); --active-toggle-fg-color: white;
    --error-bg-color: #c01c28; --error-fg-color: white;
    --error-color: oklab(from var(--error-bg-color) max(l, 0.85) a b);
    --destructive-bg-color: #c01c28; --destructive-fg-color: white;
    --destructive-color: oklab(from var(--destructive-bg-color) max(l, 0.85) a b);
    background-color: var(--window-bg-color); color: var(--window-fg-color); }
label, image, button, entry, text, row, headerbar { color: inherit; }
window.pulse headerbar, window.pulse headerbar > windowhandle { background: none; }
toast { background: #4a4a4f; color: white; }
.accent { color: var(--accent-color); }
.error, .destructive-action { color: var(--error-color); }
.suggested-action { background-color: var(--accent-bg-color); color: var(--accent-fg-color); }
.pulse-button, .pulse-entry { font-family: Rubik; font-weight: bold; text-transform: uppercase;
    border-radius: 14px; padding: 8px 12px; background: #161b22;
    border: 1px solid alpha(var(--accent-color), 0.55); }
.pulse-button:hover, .pulse-button:active { background: #1f2731;
    border-color: alpha(var(--accent-color), 0.9); }
.pulse-button.gold { color: #ffc857; background: #1f2731; border-color: alpha(#ffc857, 0.8); }
.pulse-button.gold:hover, .pulse-button.gold:active { background: #262f3b;
    border-color: #ffc857; }
.pulse-entry { text-transform: none; background: #1f2731; border-color: alpha(#ffc857, 0.7);
    outline-color: alpha(#ffc857, 0.6); }
.pulse-play { font-size: 2rem; }
.pulse-settings { --window-bg-color: #0d1117; --dialog-bg-color: #0d1117; }
.pulse-uppercase { text-transform: uppercase; }
.pulse-menu-text { font-family: Rubik; font-weight: bold; }
.pulse-score { font-family: Rubik; font-weight: bold; font-size: 5.5rem; line-height: 1;
    color: var(--accent-color); }
.pulse-shield { color: #7dd3fc; font-weight: bold; }
.pulse-result { background: #141924; border: 1px solid alpha(white, 0.09); border-radius: 28px;
    padding: 24px; box-shadow: 0 16px 48px alpha(black, 0.55);
    animation: pulse-result 250ms ease-out; }
@keyframes pulse-result { from { opacity: 0; transform: translateY(20px); } }
.pulse-best { border-radius: 99px; padding: 4px 14px; }
.pulse-best.new { background: alpha(#ffc857, 0.16); color: #ffc857; }
.pulse-tile { background: alpha(white, 0.06); border-radius: 14px; padding: 10px 12px; }
.pulse-prize { background: alpha(var(--accent-color), 0.14); }
.pulse-handle { font-weight: bold; }
.pulse-orbs { color: #ffc857; font-weight: bold; }
.pulse-toasts > toast { margin-bottom: 152px; }
";

pub const PLAY_STORE: &str = "https://play.google.com/store/apps/details?id=org.talesam.pulse";

pub struct App {
    pub window: adw::ApplicationWindow,
    pub navigation: adw::NavigationView,
    pub sound: Sound,
    pub ranking: RankingApi,
    pub random: Random,
    toasts: adw::ToastOverlay,
    accent_style: gtk::CssProvider,
    styled_accent: Cell<Option<gdk::RGBA>>,
    focus_mode: Rc<FocusMode>,
    in_run: Cell<bool>,
    /// Keycode of the key that is down, on whatever screen it went down.
    held_key: Cell<Option<u32>>,
    key_repeats: Cell<bool>,
    progress: RefCell<Progress>,
    /// Nothing is saved over a file that could not be read.
    path: Option<PathBuf>,
    listeners: RefCell<Vec<Box<dyn Fn()>>>,
}

impl App {
    pub fn start(application: &adw::Application) {
        let display = gdk::Display::default().expect("GTK is initialized with a display");
        let style = gtk::CssProvider::new();
        style.load_from_string(STYLE);
        let accent_style = gtk::CssProvider::new();
        for provider in [&style, &accent_style] {
            gtk::style_context_add_provider_for_display(&display, provider, STYLE_PRIORITY);
        }

        let navigation = adw::NavigationView::new();
        let toasts = adw::ToastOverlay::new();
        toasts.add_css_class("pulse-toasts");
        toasts.set_child(Some(&navigation));
        let window = adw::ApplicationWindow::builder()
            .application(application)
            .title("Pulse")
            .default_width(760)
            .default_height(860)
            .width_request(360)
            .height_request(600)
            .content(&toasts)
            .build();
        // User style sheets ask the compositor to blur behind every `.background`
        // window, a cost per frame that the opaque backdrop hides.
        window.remove_css_class("background");
        window.add_css_class("pulse");

        let path = glib::user_data_dir()
            .join("pulse-game")
            .join("progress.json");
        let (progress, path) = match Progress::load(&path) {
            Ok(progress) => (progress, Some(path)),
            Err(error) => {
                eprintln!("{}: {error}", path.display());
                (Progress::default(), None)
            }
        };
        let app = Rc::new(Self {
            window,
            navigation,
            sound: Sound::new(),
            ranking: RankingApi::new(),
            random: Random::new(),
            toasts,
            accent_style,
            styled_accent: Cell::new(None),
            focus_mode: Rc::new(FocusMode::new()),
            in_run: Cell::new(false),
            held_key: Cell::new(None),
            key_repeats: Cell::new(false),
            progress: RefCell::new(progress),
            path,
            listeners: RefCell::default(),
        });
        app.restore_banners();

        let menu = MenuView::new(&app);
        app.navigation.add(&menu.page);
        app.add_actions(application);
        app.apply_accent();
        app.on_change({
            let app = Rc::downgrade(&app);
            move || {
                if let Some(app) = app.upgrade() {
                    app.apply_accent();
                }
            }
        });
        app.window.connect_close_request({
            let app = app.clone();
            move |_| {
                app.set_in_run(false);
                glib::Propagation::Proceed
            }
        });
        app.watch_keys();
        app.claim_daily_bonus();
        app.window.present();
    }

    fn watch_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::builder()
            .propagation_phase(gtk::PropagationPhase::Capture)
            .build();
        keys.connect_key_pressed({
            let app = Rc::downgrade(self);
            move |_, _, code, _| {
                if let Some(app) = app.upgrade() {
                    app.key_repeats
                        .set(app.held_key.replace(Some(code)) == Some(code));
                }
                glib::Propagation::Proceed
            }
        });
        keys.connect_key_released({
            let app = Rc::downgrade(self);
            move |_, _, code, _| {
                if let Some(app) = app.upgrade()
                    && app.held_key.get() == Some(code)
                {
                    app.held_key.set(None);
                }
            }
        });
        self.window.add_controller(keys);
        // A key let go in another window is never reported here.
        self.window.connect_is_active_notify({
            let app = Rc::downgrade(self);
            move |_| {
                if let Some(app) = app.upgrade() {
                    app.held_key.set(None);
                }
            }
        });
    }

    /// Whether the key being handled is a repeat of one held down.
    pub const fn key_repeats(&self) -> bool {
        self.key_repeats.get()
    }

    fn add_actions(self: &Rc<Self>, application: &adw::Application) {
        let action = |name: &str, run: fn(&Rc<Self>)| {
            let app = Rc::downgrade(self);
            gio::ActionEntry::builder(name)
                .activate(move |_: &adw::ApplicationWindow, _, _| {
                    if let Some(app) = app.upgrade() {
                        run(&app);
                    }
                })
                .build()
        };
        self.window.add_action_entries([
            action("play", |app| {
                if !app.playing() {
                    app.navigation.push(&GameView::open(app));
                }
            }),
            action("customize", |app| app.unless_playing(customize::present)),
            action("ranking", |app| app.unless_playing(ranking::present)),
            action("preferences", |app| {
                app.unless_playing(preferences::present)
            }),
            action("shortcuts", |app| {
                app.unless_playing(|app| preferences::present_shortcuts(app));
            }),
            action("about", |app| {
                app.unless_playing(|app| preferences::present_about(app));
            }),
            action("android", |app| app.open_play_store()),
            action("fullscreen", |app| {
                app.window.set_fullscreened(!app.window.is_fullscreen());
            }),
        ]);
        application.set_accels_for_action("win.preferences", &["<Control>comma"]);
        application.set_accels_for_action("win.shortcuts", &["<Control>question"]);
        application.set_accels_for_action("win.fullscreen", &["F11"]);
        application.set_accels_for_action("window.close", &["<Control>q", "<Control>w"]);
    }

    fn open_play_store(&self) {
        gtk::UriLauncher::new(PLAY_STORE).launch(
            Some(&self.window),
            gio::Cancellable::NONE,
            |result| {
                if let Err(error) = result {
                    eprintln!("{PLAY_STORE}: {error}");
                }
            },
        );
    }

    fn playing(&self) -> bool {
        self.navigation
            .visible_page()
            .is_some_and(|page| page.tag().as_deref() == Some(GameView::TAG))
    }

    /// A dialog would hide a run that goes on under it.
    fn unless_playing(self: &Rc<Self>, present: fn(&Rc<Self>)) {
        if !self.in_run.get() && self.window.visible_dialog().is_none() {
            present(self);
        }
    }

    pub fn progress(&self) -> std::cell::Ref<'_, Progress> {
        self.progress.borrow()
    }

    /// Changes the progress, saves it and tells the screens that show it.
    pub fn update<R>(&self, change: impl FnOnce(&mut Progress) -> R) -> R {
        let result = change(&mut self.progress.borrow_mut());
        let saved = self.path.as_ref().is_some_and(|path| {
            let saved = self.progress.borrow().save(path);
            if let Err(error) = &saved {
                eprintln!("{}: {error}", path.display());
            }
            saved.is_ok()
        });
        if !saved {
            self.toast(&tr("Your progress could not be saved"));
        }
        for listener in self.listeners.borrow().iter() {
            listener();
        }
        result
    }

    /// For screens that live as long as the window.
    pub fn on_change(&self, listener: impl Fn() + 'static) {
        self.listeners.borrow_mut().push(Box::new(listener));
    }

    pub fn toast(&self, text: &str) {
        self.toasts
            .add_toast(adw::Toast::builder().title(text).use_markup(false).build());
    }

    pub fn accent(&self) -> gdk::RGBA {
        draw::accent(self.progress().equipped(Kind::Theme))
    }

    fn apply_accent(&self) {
        let accent = self.accent();
        // Loading a style sheet restyles the whole window.
        if self.styled_accent.replace(Some(accent)) == Some(accent) {
            return;
        }
        self.accent_style.load_from_string(&format!(
            "window.pulse {{ --accent-bg-color: {accent}; --accent-color: {accent}; \
             --accent-fg-color: {}; }}",
            if accent == draw::accent("violet") {
                "white"
            } else {
                "#0b0e14"
            }
        ));
    }

    pub fn claim_daily_bonus(&self) {
        let now = glib::DateTime::now_utc().map_or(0, |now| now.to_unix());
        let bonus = self.progress.borrow_mut().claim_daily(now, &self.random);
        if let Some(bonus) = bonus {
            self.update(|_| ());
            self.toast(&fill(
                &tr("Daily bonus day %d: +%d ◇"),
                &[&bonus.streak, &bonus.orbs],
            ));
            if let Some(prize) = bonus.capsule {
                self.toast(&prize_text(prize));
            }
        }
    }

    /// While a run is on, focus mode keeps notifications away.
    pub fn set_in_run(self: &Rc<Self>, in_run: bool) {
        if self.in_run.replace(in_run) == in_run {
            return;
        }
        if !in_run {
            self.restore_banners();
        } else if self.progress().focus {
            let app = self.clone();
            glib::spawn_future_local(async move {
                match app.focus_mode.clone().silence().await {
                    Ok(changed_setting) => {
                        if changed_setting {
                            app.update(|progress| progress.banners_silenced = true);
                        }
                        if !app.in_run.get() {
                            app.restore_banners();
                        }
                    }
                    Err(error) => {
                        eprintln!("focus mode: {error}");
                        app.toast(&tr("This desktop does not let Pulse silence notifications"));
                    }
                }
            });
        }
    }

    fn restore_banners(&self) {
        let silenced = self.progress().banners_silenced;
        self.focus_mode.restore(silenced);
        if silenced {
            self.update(|progress| progress.banners_silenced = false);
        }
    }

    /// Sent in the background: a run never waits for the network.
    pub fn submit_score(self: &Rc<Self>, score: u32, phase: u32) {
        let (handle, token, streak) = {
            let progress = self.progress();
            (
                progress.rank_handle.clone(),
                progress.rank_token.clone(),
                progress.streak,
            )
        };
        if handle.is_empty() || score == 0 {
            return;
        }
        let app = self.clone();
        // Quitting right after a run waits for its score to be sent.
        let hold = self
            .window
            .application()
            .map(|application| application.hold());
        glib::spawn_future_local(async move {
            let sent = app
                .ranking
                .submit(&handle, &token, score, phase, streak)
                .await;
            if let Err(error) = sent {
                eprintln!("ranking: {error}");
            }
            drop(hold);
        });
    }
}

pub fn prize_text(prize: Prize) -> String {
    let name = match prize {
        Prize::Item(item) => tr(item.name),
        Prize::Orbs(orbs) => format!("+{orbs} ◇"),
    };
    fill(&tr("You got: %s!"), &[&name])
}

pub fn orbs_text(orbs: u32) -> String {
    format!("◇ {orbs}")
}

/// Label for a header bar that says the balance of orbs.
pub fn orbs_label() -> gtk::Label {
    gtk::Label::builder()
        .css_classes(["pulse-orbs", "numeric"])
        .tooltip_text(tr("Orbs"))
        .margin_start(6)
        .margin_end(6)
        .build()
}
