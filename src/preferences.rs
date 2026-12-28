//! Settings, keyboard shortcuts and the about window.

use std::rc::Rc;

use adw::prelude::*;

use crate::APP_ID;
use crate::app::{App, PLAY_STORE};
use crate::progress::Progress;
use crate::text::tr;

const ROW_HEIGHT: i32 = 52;

pub fn present(app: &Rc<App>) {
    let rows = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(10)
        .margin_top(24)
        .margin_bottom(24)
        .margin_start(24)
        .margin_end(24)
        .build();

    let name = gtk::Entry::builder()
        .placeholder_text(tr("Name"))
        .text(&app.progress().player_name)
        .max_length(20)
        .xalign(0.5)
        .height_request(ROW_HEIGHT)
        .css_classes(["pulse-entry"])
        .build();
    name.update_property(&[gtk::accessible::Property::Label(&tr("Name"))]);
    name.connect_changed({
        let app = app.clone();
        move |name| {
            let name = name.text().trim().to_owned();
            app.update(|progress| progress.player_name = name);
        }
    });
    rows.append(&name);
    rows.append(&description(
        &name,
        &tr("Optional — shown on your share card"),
    ));

    let sound = toggle(app, tr("Sound"), app.progress().sound, |progress| {
        &mut progress.sound
    });
    rows.append(&sound);
    let focus = toggle(app, tr("Focus Mode"), app.progress().focus, |progress| {
        &mut progress.focus
    });
    rows.append(&focus);
    rows.append(&description(
        &focus,
        &tr("Silences notifications while you play"),
    ));
    let serene = toggle(app, tr("Serene Mode"), app.progress().serene, |progress| {
        &mut progress.serene
    });
    rows.append(&serene);
    rows.append(&description(
        &serene,
        &tr("No game over — relaxed rhythm for calm practice"),
    ));

    let licenses = gtk::Button::with_label(&tr("LICENSES"));
    dress(&licenses);
    licenses.connect_clicked({
        let app = app.clone();
        move |_| present_about(&app)
    });
    rows.append(&licenses);
    let back = gtk::Button::with_label(&tr("Back"));
    dress(&back);
    rows.append(&back);

    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .child(&rows)
        .build();
    let dialog = adw::Dialog::builder()
        .title(tr("Settings"))
        .content_width(440)
        .child(&scrolled)
        .focus_widget(&sound)
        .css_classes(["pulse-settings"])
        .build();
    back.connect_clicked({
        let dialog = dialog.downgrade();
        move |_| {
            if let Some(dialog) = dialog.upgrade() {
                dialog.close();
            }
        }
    });
    dialog.present(Some(&app.window));
}

fn dress(button: &gtk::Button) {
    button.set_height_request(ROW_HEIGHT);
    button.add_css_class("pulse-button");
    // Large text in a narrow window takes a second line.
    if let Some(label) = button.child().and_downcast::<gtk::Label>() {
        label.set_wrap(true);
        label.set_justify(gtk::Justification::Center);
    }
}

fn description(control: &impl IsA<gtk::Accessible>, text: &str) -> gtk::Label {
    let description = gtk::Label::builder()
        .label(text)
        .wrap(true)
        .justify(gtk::Justification::Center)
        .css_classes(["pulse-menu-text", "dimmed", "caption"])
        .build();
    control.update_relation(&[gtk::accessible::Relation::DescribedBy(&[
        description.upcast_ref()
    ])]);
    description
}

/// A button that says whether the setting is on, and turns it over.
fn toggle(
    app: &Rc<App>,
    title: String,
    on: bool,
    setting: fn(&mut Progress) -> &mut bool,
) -> gtk::ToggleButton {
    let text = move |on: bool| {
        let state = if on { tr("ON") } else { tr("OFF") };
        format!("{title}  —  {state}")
    };
    let button = gtk::ToggleButton::builder()
        .label(text(on))
        .active(on)
        .build();
    dress(button.upcast_ref());
    let app = app.clone();
    button.connect_toggled(move |button| {
        let on = button.is_active();
        app.update(|progress| *setting(progress) = on);
        button.set_label(&text(on));
    });
    button
}

pub fn present_shortcuts(app: &App) {
    let section = adw::ShortcutsSection::new(None);
    for (title, keys) in [
        (tr("Tap"), "space t"),
        (tr("Back"), "Escape"),
        (tr("Fullscreen"), "F11"),
        (tr("Settings"), "<Control>comma"),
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
