//! Widget that draws itself with the function it was given.

use std::cell::OnceCell;

use gtk::{glib, prelude::*, subclass::prelude::*};

type DrawFunction = Box<dyn Fn(&Canvas, &gtk::Snapshot)>;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Canvas {
        pub draw: OnceCell<DrawFunction>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Canvas {
        const NAME: &'static str = "PulseCanvas";
        type Type = super::Canvas;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Canvas {}

    impl WidgetImpl for Canvas {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            if let Some(draw) = self.draw.get() {
                draw(&self.obj(), snapshot);
            }
        }
    }
}

glib::wrapper! {
    pub struct Canvas(ObjectSubclass<imp::Canvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Canvas {
    pub fn new(role: gtk::AccessibleRole) -> Self {
        glib::Object::builder()
            .property("accessible-role", role)
            .property("overflow", gtk::Overflow::Hidden)
            .build()
    }

    /// The first function given stays for the life of the widget.
    pub fn set_draw(&self, draw: impl Fn(&Self, &gtk::Snapshot) + 'static) {
        if self.imp().draw.set(Box::new(draw)).is_ok() {
            self.queue_draw();
        }
    }
}
