//! What a player can unlock: names, prices and conditions, as on Android.

use crate::text::msgid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Condition {
    None,
    /// For sale once this phase was reached.
    MinPhase(u32),
    /// Never sold: awarded on reaching this phase.
    Trophy(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pointer,
    Theme,
    Background,
    Trail,
}

impl Kind {
    pub const ALL: [Self; 4] = [Self::Pointer, Self::Theme, Self::Background, Self::Trail];

    pub fn items(self) -> impl Iterator<Item = &'static Item> {
        ITEMS.iter().filter(move |item| item.kind == self)
    }
}

pub struct Item {
    pub kind: Kind,
    pub id: &'static str,
    pub name: &'static str,
    pub price: u32,
    pub condition: Condition,
}

const fn item(kind: Kind, id: &'static str, name: &'static str, price: u32) -> Item {
    Item {
        kind,
        id,
        name,
        price,
        condition: Condition::None,
    }
}

const fn top_item(kind: Kind, id: &'static str, name: &'static str, price: u32) -> Item {
    Item {
        condition: Condition::MinPhase(3),
        ..item(kind, id, name, price)
    }
}

const fn trophy(id: &'static str, name: &'static str, phase: u32) -> Item {
    Item {
        condition: Condition::Trophy(phase),
        ..item(Kind::Pointer, id, name, 0)
    }
}

pub static ITEMS: [Item; 30] = [
    item(Kind::Pointer, "classic", msgid("Classic"), 0),
    item(Kind::Pointer, "orb", msgid("Orb"), 400),
    item(Kind::Pointer, "spark", msgid("Spark"), 600),
    item(Kind::Pointer, "blade", msgid("Blade"), 900),
    item(Kind::Pointer, "prism", msgid("Prism"), 1300),
    item(Kind::Pointer, "gem", msgid("Gem"), 1800),
    top_item(Kind::Pointer, "halo", msgid("Halo"), 2400),
    trophy("goldorb", msgid("Gold Orb"), 4),
    trophy("dyson", msgid("Dyson Sphere"), 5),
    item(Kind::Theme, "cyan", msgid("Cyan"), 0),
    item(Kind::Theme, "magenta", msgid("Magenta"), 600),
    item(Kind::Theme, "mint", msgid("Mint"), 800),
    item(Kind::Theme, "violet", msgid("Violet"), 1000),
    item(Kind::Theme, "amber", msgid("Amber"), 1200),
    item(Kind::Theme, "sunset", msgid("Sunset"), 1600),
    top_item(Kind::Theme, "ice", msgid("Ice"), 2200),
    item(Kind::Background, "void", msgid("Void"), 0),
    item(Kind::Background, "dusk", msgid("Dusk"), 600),
    item(Kind::Background, "ember", msgid("Ember"), 900),
    item(Kind::Background, "ocean", msgid("Ocean"), 1100),
    item(Kind::Background, "aurora", msgid("Aurora"), 1500),
    item(Kind::Background, "rose", msgid("Rose"), 1800),
    top_item(Kind::Background, "solar", msgid("Solar"), 2200),
    item(Kind::Trail, "trail_none", msgid("None"), 0),
    item(Kind::Trail, "comet", msgid("Comet"), 500),
    item(Kind::Trail, "ribbon", msgid("Ribbon"), 700),
    item(Kind::Trail, "neon", msgid("Neon"), 900),
    item(Kind::Trail, "stardust", msgid("Stardust"), 1400),
    item(Kind::Trail, "blaze", msgid("Blaze"), 1800),
    top_item(Kind::Trail, "rainbow", msgid("Rainbow"), 2500),
];

pub fn find(id: &str) -> Option<&'static Item> {
    ITEMS.iter().find(|item| item.id == id)
}
