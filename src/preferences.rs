//! Preferences, keyboard shortcuts and the about window.

use std::rc::Rc;

use adw::prelude::*;

use crate::APP_ID;
use crate::app::{App, PLAY_STORE};
use crate::progress::Progress;
use crate::text::tr;

pub fn present(app: &Rc<App>) {
    let name = adw::EntryRow::builder()
        .title(tr("Name"))
        .text(&app.progress().player_name)
        .max_length(20)
        .build();
    name.connect_changed({
        let app = app.clone();
        move |name| {
            let name = name.text().trim().to_owned();
            app.update(|progress| progress.player_name = name);
        }
    });
    let player = adw::PreferencesGroup::builder()
        .description(tr("Optional — shown on your share card"))
        .build();
    player.add(&name);

    let game = adw::PreferencesGroup::new();
    let sound = switch(
        app,
        tr("Sound"),
        None,
        app.progress().sound,
        |progress, on| {
            progress.sound = on;
        },
    );
    let focus = switch(
        app,
        tr("Focus Mode"),
        Some(tr("Silences notifications while you play")),
        app.progress().focus,
        |progress, on| progress.focus = on,
    );
    let serene = switch(
        app,
        tr("Serene Mode"),
        Some(tr("No game over — relaxed rhythm for calm practice")),
        app.progress().serene,
        |progress, on| progress.serene = on,
    );
    for row in [&sound, &focus, &serene] {
        game.add(row);
    }

    let page = adw::PreferencesPage::new();
    page.add(&game);
    page.add(&player);
    let dialog = adw::PreferencesDialog::builder()
        .title(tr("Preferences"))
        .content_width(480)
        .content_height(480)
        .build();
    dialog.add(&page);
    dialog.present(Some(&app.window));
}

fn switch(
    app: &Rc<App>,
    title: String,
    subtitle: Option<String>,
    active: bool,
    apply: fn(&mut Progress, bool),
) -> adw::SwitchRow {
    let row = adw::SwitchRow::builder()
        .title(title)
        .subtitle(subtitle.unwrap_or_default())
        .active(active)
        .build();
    row.connect_active_notify({
        let app = app.clone();
        move |row| app.update(|progress| apply(progress, row.is_active()))
    });
    row
}

pub fn present_shortcuts(app: &App) {
    let section = adw::ShortcutsSection::new(None);
    for (title, keys) in [
        (tr("Tap"), "space t"),
        (tr("Back"), "Escape"),
        (tr("Fullscreen"), "F11"),
        (tr("Preferences"), "<Control>comma"),
        (tr("Quit"), "<Control>q"),
    ] {
        section.add(adw::ShortcutsItem::new(&title, keys));
    }
    let dialog = adw::ShortcutsDialog::new();
    dialog.add(section);
    dialog.present(Some(&app.window));
}

pub fn present_about(app: &App) {
    let about = adw::AboutDialog::builder()
        .application_name("Pulse")
        .application_icon(APP_ID)
        .version(env!("CARGO_PKG_VERSION"))
        .developer_name("Tales A. Mendonça")
        .comments(tr("One tap. Perfect timing."))
        .website("https://pulse.talesam.org")
        .issue_url("https://github.com/talesam/pulse/issues")
        .build();
    about.add_link(&tr("Play on Android"), PLAY_STORE);
    about.add_legal_section(
        "Rubik",
        Some("Copyright 2015 The Rubik Project Authors"),
        gtk::License::Custom,
        Some("SIL Open Font License 1.1\nhttps://openfontlicense.org"),
    );
    about.present(Some(&app.window));
}
