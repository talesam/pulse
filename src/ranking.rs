//! The online ranking. Nobody takes part before choosing a handle.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;

use crate::app::App;
use crate::progress::{handle_is_valid, suggest_handle};
use crate::ranking_api::{Board, Entry, Error, new_token};
use crate::text::{fill, tr};

/// The same in every language.
const HANDLE_RULE: &str = "a–z · 0–9 · _  (3–15)";

struct Ranking {
    app: Rc<App>,
    dialog: adw::Dialog,
    stack: gtk::Stack,
    handle: adw::EntryRow,
    join: gtk::Button,
    join_message: gtk::Label,
    boards: adw::ToggleGroup,
    board_stack: gtk::Stack,
    list: gtk::ListBox,
    standing: gtk::Label,
    leave: gtk::Button,
    /// Counts the lists asked for, so a late reply never replaces a newer one.
    request: Cell<u32>,
}

pub fn present(app: &Rc<App>) {
    let handle = adw::EntryRow::builder().title("@id").max_length(16).build();
    let join = gtk::Button::builder()
        .label(tr("Join"))
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    let join_message = gtk::Label::builder()
        .label(HANDLE_RULE)
        .wrap(true)
        .css_classes(["dimmed"])
        .build();
    let entry = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    entry.append(&handle);
    let form = column(18);
    form.append(&entry);
    form.append(&join_message);
    form.append(&join);
    let join_page = adw::StatusPage::builder()
        .title(tr("Choose your unique @id"))
        .child(&adw::Clamp::builder().maximum_size(360).child(&form).build())
        .build();

    let boards = adw::ToggleGroup::builder()
        .homogeneous(true)
        .halign(gtk::Align::Center)
        .build();
    for (name, label) in [("weekly", tr("Week")), ("alltime", tr("All-Time"))] {
        boards.add(adw::Toggle::builder().name(name).label(label).build());
    }
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .valign(gtk::Align::Start)
        .margin_start(12)
        .margin_end(12)
        .margin_top(6)
        .margin_bottom(12)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .child(&adw::Clamp::builder().maximum_size(520).child(&list).build())
        .build();
    let retry = gtk::Button::builder()
        .label(tr("Try Again"))
        .halign(gtk::Align::Center)
        .css_classes(["pill"])
        .build();
    let failed = adw::StatusPage::builder()
        .icon_name("network-offline-symbolic")
        .title(tr("Can't reach the ranking"))
        .child(&retry)
        .css_classes(["compact"])
        .build();
    let board_stack = gtk::Stack::builder().vexpand(true).build();
    board_stack.add_named(&adw::Spinner::new(), Some("loading"));
    board_stack.add_named(&scrolled, Some("list"));
    board_stack.add_named(&failed, Some("failed"));
    let empty = adw::StatusPage::builder()
        .title(tr("No scores yet"))
        .css_classes(["compact"])
        .build();
    board_stack.add_named(&empty, Some("empty"));
    let standing = gtk::Label::builder()
        .wrap(true)
        .justify(gtk::Justification::Center)
        .css_classes(["heading", "numeric"])
        .build();
    let leave = gtk::Button::builder()
        .label(tr("Delete my @id"))
        .halign(gtk::Align::Center)
        .css_classes(["flat", "error"])
        .build();
    let board_page = column(12);
    board_page.set_margin_bottom(12);
    board_page.append(&boards);
    board_page.append(&board_stack);
    board_page.append(&standing);
    board_page.append(&leave);

    let stack = gtk::Stack::new();
    stack.add_named(&join_page, Some("join"));
    stack.add_named(&board_page, Some("board"));
    let toolbar = adw::ToolbarView::builder().content(&stack).build();
    toolbar.add_top_bar(&adw::HeaderBar::new());

    let ranking = Rc::new(Ranking {
        app: app.clone(),
        dialog: adw::Dialog::builder()
            .title(tr("Ranking"))
            .content_width(460)
            .content_height(680)
            .child(&toolbar)
            .build(),
        stack,
        handle,
        join,
        join_message,
        boards,
        board_stack,
        list,
        standing,
        leave,
        request: Cell::new(0),
    });
    let on = |run: fn(&Rc<Ranking>)| {
        let ranking = Rc::downgrade(&ranking);
        move || {
            if let Some(ranking) = ranking.upgrade() {
                run(&ranking);
            }
        }
    };
    let join = on(Ranking::join);
    ranking.join.connect_clicked(move |_| join());
    let submit = on(Ranking::join);
    ranking.handle.connect_entry_activated(move |_| submit());
    let leave = on(Ranking::confirm_leave);
    ranking.leave.connect_clicked(move |_| leave());
    let load = on(Ranking::load);
    ranking.boards.connect_active_name_notify(move |_| load());
    let load = on(Ranking::load);
    retry.connect_clicked(move |_| load());

    ranking.show_page();
    let owner = RefCell::new(Some(ranking.clone()));
    ranking.dialog.connect_closed(move |_| {
        owner.take();
    });
    ranking.dialog.present(Some(&app.window));
}

fn column(spacing: i32) -> gtk::Box {
    gtk::Box::new(gtk::Orientation::Vertical, spacing)
}

impl Ranking {
    fn show_page(self: &Rc<Self>) {
        let progress = self.app.progress();
        if progress.rank_handle.is_empty() {
            if self.handle.text().is_empty() {
                self.handle.set_text(&suggest_handle(&progress.player_name));
            }
            self.stack.set_visible_child_name("join");
            self.dialog.set_focus(Some(&self.handle));
        } else {
            drop(progress);
            self.stack.set_visible_child_name("board");
            self.load();
        }
    }

    fn say_on_join(&self, text: &str, class: &str) {
        self.join_message.set_label(text);
        self.join_message.set_css_classes(&[class]);
        self.join_message
            .announce(text, gtk::AccessibleAnnouncementPriority::Medium);
    }

    fn join(self: &Rc<Self>) {
        let handle = self.handle.text().trim().to_lowercase();
        let handle = handle.trim_start_matches('@').to_owned();
        if !handle_is_valid(&handle) {
            self.say_on_join(HANDLE_RULE, "error");
            return;
        }
        if !self.join.is_sensitive() {
            return;
        }
        let mut token = self.app.progress().rank_token.clone();
        if token.is_empty() {
            match new_token() {
                Ok(new) => token = new,
                Err(error) => {
                    eprintln!("ranking: {error}");
                    return;
                }
            }
            // Kept before it is sent, or a lost reply would lose the handle.
            self.app
                .update(|progress| progress.rank_token.clone_from(&token));
        }
        self.join.set_sensitive(false);
        let ranking = self.clone();
        glib::spawn_future_local(async move {
            let result = ranking.app.ranking.register(&handle, &token).await;
            ranking.join.set_sensitive(true);
            match result {
                Ok(()) => {
                    ranking.app.update(|progress| progress.rank_handle = handle);
                    ranking.say_on_join(HANDLE_RULE, "dimmed");
                    ranking.show_page();
                }
                Err(Error::Taken) => ranking.say_on_join(&tr("That @id is taken"), "error"),
                Err(error) => {
                    eprintln!("ranking: {error}");
                    ranking.say_on_join(&tr("Can't reach the ranking"), "error");
                }
            }
        });
    }

    fn load(self: &Rc<Self>) {
        let request = self.request.get() + 1;
        self.request.set(request);
        self.board_stack.set_visible_child_name("loading");
        self.standing.set_label("");
        let board = if self.boards.active_name().as_deref() == Some("alltime") {
            Board::AllTime
        } else {
            Board::Weekly
        };
        let handle = self.app.progress().rank_handle.clone();
        let ranking = self.clone();
        glib::spawn_future_local(async move {
            let top = ranking.app.ranking.top(board).await;
            if ranking.request.get() != request {
                return;
            }
            match top {
                Ok(entries) => ranking.show_entries(&entries, &handle),
                Err(error) => {
                    eprintln!("ranking: {error}");
                    ranking.board_stack.set_visible_child_name("failed");
                    return;
                }
            }
            let standing = ranking.app.ranking.standing(&handle, board).await;
            if ranking.request.get() != request {
                return;
            }
            let text = match standing {
                Ok(Some(own)) => {
                    format!("{}: #{} — {}  (@{handle})", tr("You"), own.rank, own.score)
                }
                Ok(None) => format!("@{handle}"),
                Err(error) => {
                    eprintln!("ranking: {error}");
                    format!("@{handle}")
                }
            };
            ranking.standing.set_label(&text);
        });
    }

    fn show_entries(&self, entries: &[Entry], own: &str) {
        self.list.remove_all();
        for entry in entries {
            self.list.append(&entry_row(entry, entry.handle == own));
        }
        self.board_stack
            .set_visible_child_name(if entries.is_empty() { "empty" } else { "list" });
    }

    fn confirm_leave(self: &Rc<Self>) {
        let dialog = adw::AlertDialog::new(
            Some(&tr("Delete my @id")),
            Some(&tr("Your scores will be erased from the ranking")),
        );
        dialog.add_responses(&[("cancel", &tr("Cancel")), ("delete", &tr("Delete"))]);
        dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
        dialog.set_default_response(Some("cancel"));
        dialog.set_close_response("cancel");
        dialog.connect_response(Some("delete"), {
            let ranking = Rc::downgrade(self);
            move |_, _| {
                if let Some(ranking) = ranking.upgrade() {
                    ranking.leave();
                }
            }
        });
        dialog.present(Some(&self.dialog));
    }

    fn leave(self: &Rc<Self>) {
        let (handle, token) = {
            let progress = self.app.progress();
            (progress.rank_handle.clone(), progress.rank_token.clone())
        };
        self.leave.set_sensitive(false);
        let ranking = self.clone();
        glib::spawn_future_local(async move {
            let result = ranking.app.ranking.unregister(&handle, &token).await;
            ranking.leave.set_sensitive(true);
            match result {
                Ok(()) => {
                    ranking.app.update(|progress| progress.rank_handle.clear());
                    ranking.show_page();
                }
                Err(error) => {
                    eprintln!("ranking: {error}");
                    ranking.standing.set_label(&tr("Can't reach the ranking"));
                }
            }
        });
    }
}

fn entry_row(entry: &Entry, own: bool) -> gtk::ListBoxRow {
    let label = |text: String, classes: &[&str]| {
        gtk::Label::builder()
            .label(text)
            .css_classes(classes.to_vec())
            .build()
    };
    let content = gtk::Box::builder()
        .spacing(12)
        .margin_start(12)
        .margin_end(12)
        .margin_top(10)
        .margin_bottom(10)
        .build();
    let rank_class = if entry.rank <= 3 {
        "pulse-orbs"
    } else {
        "dimmed"
    };
    let rank = label(format!("{}.", entry.rank), &["numeric", rank_class]);
    rank.set_width_chars(3);
    rank.set_xalign(1.0);
    let handle_class = if own { "accent" } else { "body" };
    let handle = label(
        format!("@{}", entry.handle),
        &["pulse-handle", handle_class],
    );
    handle.set_hexpand(true);
    handle.set_xalign(0.0);
    handle.set_ellipsize(pango::EllipsizeMode::End);
    content.append(&rank);
    content.append(&handle);
    content.append(&label(format!("★{}", entry.streak), &["numeric", "dimmed"]));
    let medal = label(format!("F{}", entry.phase), &["numeric", "caption-heading"]);
    let color = medal_color(entry.phase);
    let attributes = pango::AttrList::new();
    attributes.insert(pango::AttrColor::new_foreground(color.0, color.1, color.2));
    medal.set_attributes(Some(&attributes));
    content.append(&medal);
    content.append(&label(entry.score.to_string(), &["numeric", "heading"]));
    let row = gtk::ListBoxRow::builder()
        .activatable(false)
        .child(&content)
        .build();
    let spoken = format!(
        "{}. @{}: {}, {}",
        entry.rank,
        entry.handle,
        entry.score,
        fill(&tr("PHASE %d"), &[&entry.phase])
    );
    row.update_property(&[gtk::accessible::Property::Label(&spoken)]);
    row
}

/// Bronze, silver, gold and Dyson cyan, by the best phase reached.
const fn medal_color(phase: u32) -> (u16, u16, u16) {
    let (red, green, blue) = match phase {
        0 | 1 => (0x90, 0x9c, 0xa8),
        2 => (0xcd, 0x8a, 0x5c),
        3 => (0xc8, 0xd0, 0xd8),
        4 => (0xff, 0xc8, 0x57),
        _ => (0x00, 0xe5, 0xff),
    };
    (red * 257, green * 257, blue * 257)
}
