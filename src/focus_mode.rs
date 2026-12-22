//! Keeps notification banners away while the player is in a run.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::{gio, glib, prelude::*};

const NOTIFICATIONS: &str = "org.freedesktop.Notifications";
const NOTIFICATIONS_PATH: &str = "/org/freedesktop/Notifications";
const GNOME_SCHEMA: &str = "org.gnome.desktop.notifications";
const GNOME_BANNERS: &str = "show-banners";

/// GNOME has a setting for banners; KDE an inhibition that ends with the
/// connection that asked for it.
pub enum FocusMode {
    Gnome(gio::Settings),
    Inhibition {
        bus: RefCell<Option<gio::DBusConnection>>,
        cookie: Cell<Option<u32>>,
    },
}

impl FocusMode {
    pub fn new() -> Self {
        let on_gnome = std::env::var("XDG_CURRENT_DESKTOP")
            .is_ok_and(|desktops| desktops.split(':').any(|name| name == "GNOME"));
        let schema = gio::SettingsSchemaSource::default()
            .and_then(|source| source.lookup(GNOME_SCHEMA, true));
        if on_gnome && schema.is_some() {
            Self::Gnome(gio::Settings::new(GNOME_SCHEMA))
        } else {
            Self::Inhibition {
                bus: RefCell::default(),
                cookie: Cell::default(),
            }
        }
    }

    /// Returns whether the desktop's own setting was changed and must be restored
    /// even if this process ends badly.
    pub async fn silence(self: Rc<Self>) -> Result<bool, glib::Error> {
        match &*self {
            Self::Gnome(settings) => {
                // Banners the person already turned off are left alone.
                let shown = settings.boolean(GNOME_BANNERS);
                if shown && settings.set_boolean(GNOME_BANNERS, false).is_err() {
                    return Err(glib::Error::new(
                        gio::IOErrorEnum::PermissionDenied,
                        GNOME_BANNERS,
                    ));
                }
                Ok(shown)
            }
            Self::Inhibition { bus, cookie } => {
                let connection = gio::bus_get_future(gio::BusType::Session).await?;
                let hints = glib::VariantDict::new(None);
                let reply = connection
                    .call_future(
                        Some(NOTIFICATIONS),
                        NOTIFICATIONS_PATH,
                        NOTIFICATIONS,
                        "Inhibit",
                        Some(&(crate::APP_ID, "Pulse", hints).to_variant()),
                        None,
                        gio::DBusCallFlags::NONE,
                        -1,
                    )
                    .await?;
                // Two quick runs ask twice; one inhibition is enough.
                self.restore(false);
                cookie.set(reply.child_value(0).get());
                bus.replace(Some(connection));
                Ok(false)
            }
        }
    }

    pub fn restore(&self, banners_silenced: bool) {
        match self {
            Self::Gnome(settings) => {
                if banners_silenced && let Err(error) = settings.set_boolean(GNOME_BANNERS, true) {
                    eprintln!("focus mode: {error}");
                }
            }
            Self::Inhibition { bus, cookie } => {
                if let (Some(connection), Some(cookie)) = (bus.take(), cookie.take()) {
                    connection.call(
                        Some(NOTIFICATIONS),
                        NOTIFICATIONS_PATH,
                        NOTIFICATIONS,
                        "UnInhibit",
                        Some(&(cookie,).to_variant()),
                        None,
                        gio::DBusCallFlags::NONE,
                        -1,
                        gio::Cancellable::NONE,
                        |result| {
                            if let Err(error) = result {
                                eprintln!("focus mode: {error}");
                            }
                        },
                    );
                }
            }
        }
    }
}
