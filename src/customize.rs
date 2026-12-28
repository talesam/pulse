//! Where orbs turn into pointers, themes, backgrounds and trails.

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;

use crate::app::{App, orbs_label, orbs_text};
use crate::canvas::Canvas;
use crate::catalog::{Item, Kind};
use crate::draw;
use crate::progress::Availability;
use crate::shape::Point;
use crate::text::{fill, tr};

const PREVIEW_SIZE: i32 = 48;

struct Row {
    item: &'static Item,
    row: adw::ActionRow,
    status: gtk::Label,
    preview: Canvas,
}

struct Shop {
    app: Rc<App>,
    dialog: adw::Dialog,
    toasts: adw::ToastOverlay,
    orbs: gtk::Label,
    rows: RefCell<Vec<Row>>,
}

pub fn present(app: &Rc<App>) {
    let stack = adw::ViewStack::builder().vexpand(true).build();
    let switcher = adw::InlineViewSwitcher::builder()
        .stack(&stack)
        .homogeneous(true)
        .can_shrink(true)
        .margin_start(12)
        .margin_end(12)
        .margin_bottom(6)
        .build();
    let orbs = orbs_label();
    let header = adw::HeaderBar::new();
    header.pack_start(&orbs);
    let toasts = adw::ToastOverlay::new();
    toasts.set_child(Some(&stack));
    let toolbar = adw::ToolbarView::builder().content(&toasts).build();
    toolbar.add_top_bar(&header);
    toolbar.add_top_bar(&switcher);

    let shop = Rc::new(Shop {
        app: app.clone(),
        dialog: adw::Dialog::builder()
            .title(tr("Customize"))
            .content_width(520)
            .content_height(720)
            .child(&toolbar)
            .build(),
        toasts,
        orbs,
        rows: RefCell::default(),
    });
    for kind in Kind::ALL {
        let title = match kind {
            Kind::Pointer => tr("Pointers"),
            Kind::Theme => tr("Themes"),
            Kind::Background => tr("Backgrounds"),
            Kind::Trail => tr("Trails"),
        };
        stack.add_titled(&shop.page(kind), None, &title);
    }
    shop.refresh();
    // The rows reach the shop weakly; the dialog keeps it until it closes.
    let owner = RefCell::new(Some(shop.clone()));
    shop.dialog.connect_closed(move |_| {
        owner.take();
    });
    shop.dialog.present(Some(&app.window));
}

impl Shop {
    fn page(self: &Rc<Self>, kind: Kind) -> adw::PreferencesPage {
        let group = adw::PreferencesGroup::builder()
            .description(tr("Capsules come from 7-day streaks and new records"))
            .build();
        for item in kind.items() {
            let preview = Canvas::new(gtk::AccessibleRole::Presentation);
            preview.set_size_request(PREVIEW_SIZE, PREVIEW_SIZE);
            preview.set_valign(gtk::Align::Center);
            preview.set_margin_top(6);
            preview.set_margin_bottom(6);
            preview.set_draw({
                let app = Rc::downgrade(&self.app);
                move |_, snapshot| {
                    if let Some(app) = app.upgrade() {
                        draw_preview(snapshot, item, app.accent());
                    }
                }
            });
            let status = gtk::Label::new(None);
            let row = adw::ActionRow::builder()
                .title(tr(item.name))
                .activatable(true)
                .build();
            row.add_prefix(&preview);
            row.add_suffix(&status);
            row.connect_activated({
                let shop = Rc::downgrade(self);
                move |_| {
                    if let Some(shop) = shop.upgrade() {
                        shop.choose(item);
                    }
                }
            });
            group.add(&row);
            self.rows.borrow_mut().push(Row {
                item,
                row,
                status,
                preview,
            });
        }
        let page = adw::PreferencesPage::new();
        page.add(&group);
        page
    }

    fn choose(self: &Rc<Self>, item: &'static Item) {
        let availability = self.app.progress().availability(item);
        match availability {
            Availability::Owned => {
                self.app.update(|progress| progress.equip(item));
                self.refresh();
            }
            Availability::ForSale => self.confirm(item),
            Availability::NotEnoughOrbs => {
                self.toasts.dismiss_all();
                self.toasts
                    .add_toast(adw::Toast::new(&tr("Not enough orbs")));
            }
            Availability::Equipped | Availability::NeedsPhase(_) => {}
        }
    }

    fn confirm(self: &Rc<Self>, item: &'static Item) {
        let orbs = self.app.progress().orbs;
        let body = fill(
            &tr("You have %d ◇ — you'll have %d ◇ left"),
            &[&orbs, &(orbs - item.price)],
        );
        let dialog = adw::AlertDialog::new(Some(&tr(item.name)), Some(&body));
        let buy = format!("{} ◇", fill(&tr("Buy %d"), &[&item.price]));
        dialog.add_responses(&[("cancel", &tr("Cancel")), ("buy", &buy)]);
        dialog.set_response_appearance("buy", adw::ResponseAppearance::Suggested);
        dialog.set_default_response(Some("buy"));
        dialog.set_close_response("cancel");
        dialog.connect_response(Some("buy"), {
            let shop = Rc::downgrade(self);
            move |_, _| {
                if let Some(shop) = shop.upgrade() {
                    shop.app.update(|progress| progress.buy(item));
                    shop.refresh();
                }
            }
        });
        dialog.present(Some(&self.dialog));
    }

    fn refresh(&self) {
        let progress = self.app.progress();
        self.orbs.set_label(&orbs_text(progress.orbs));
        for Row {
            item,
            row,
            status,
            preview,
        } in self.rows.borrow().iter()
        {
            let availability = progress.availability(item);
            let price = format!("{} ◇", item.price);
            let (text, class) = match availability {
                Availability::Equipped => (tr("In use"), "accent"),
                Availability::Owned => (tr("Use"), "body"),
                Availability::NeedsPhase(phase) => {
                    (fill(&tr("Reach phase %d"), &[&phase]), "dimmed")
                }
                Availability::NotEnoughOrbs => (price, "dimmed"),
                Availability::ForSale => (price, "pulse-orbs"),
            };
            status.set_label(&text);
            status.set_css_classes(&[class]);
            row.set_sensitive(!matches!(availability, Availability::NeedsPhase(_)));
            row.upcast_ref::<gtk::ListBoxRow>()
                .update_property(&[gtk::accessible::Property::Description(&text)]);
            preview.queue_draw();
        }
    }
}

fn draw_preview(snapshot: &gtk::Snapshot, item: &Item, accent: gtk::gdk::RGBA) {
    let size = f64::from(PREVIEW_SIZE);
    let center = Point::new(size / 2.0, size / 2.0);
    match item.kind {
        Kind::Pointer => {
            snapshot.translate(&gtk::graphene::Point::new(24.0, 24.0));
            snapshot.scale(0.72, 0.72);
            let travel = Point::new(1.0, 0.0);
            let origin = Point::new(0.0, 0.0);
            draw::Cache::default().pointer(snapshot, item.id, origin, travel, draw::INK, 0.0);
        }
        Kind::Theme => {
            let color = draw::accent(item.id);
            draw::circle(snapshot, center, 20.0, draw::alpha(color, 0.22));
            draw::circle(snapshot, center, 15.0, color);
        }
        Kind::Background => {
            let frame = gtk::gsk::RoundedRect::from_rect(draw::rect(2.0, 2.0, 44.0, 44.0), 10.0);
            snapshot.push_rounded_clip(&frame);
            snapshot.save();
            snapshot.scale(0.25, 0.25);
            draw::backdrop(snapshot, item.id, size * 4.0, size * 4.0);
            snapshot.restore();
            snapshot.pop();
            let light = draw::alpha(draw::INK, 0.25);
            snapshot.append_border(&frame, &[1.0; 4], &[light; 4]);
        }
        Kind::Trail if item.id == "trail_none" => {
            let gray = draw::alpha(draw::DIM, 0.8);
            draw::ring(snapshot, center, 14.0, 3.0, gray);
            let (from, to) = (Point::new(14.5, 33.5), Point::new(33.5, 14.5));
            draw::line(snapshot, from, to, 3.0, gray);
        }
        Kind::Trail => {
            let points: Vec<Point> = (0..=26)
                .map(|step| Point::new(5.0 + f64::from(step) * 1.4, 24.0))
                .collect();
            draw::trail(snapshot, item.id, &points, accent, 0.0);
        }
    }
}
