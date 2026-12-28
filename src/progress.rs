//! The player's progress and settings, and the file that keeps them.

use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::catalog::{self, Condition, ITEMS, Item, Kind};
use crate::engine::HITS_PER_PHASE;
use crate::random::Random;

const CAPSULE_ORBS_FALLBACK: u32 = 300;
/// Best score from which a new record also awards a capsule.
const CAPSULE_RECORD_MIN: u32 = 10;
const DAILY_REWARDS: [u32; 7] = [50, 75, 100, 150, 200, 300, 500];
const DEFAULT_ITEMS: [&str; 4] = ["classic", "cyan", "void", "trail_none"];

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(default)]
pub struct Progress {
    pub best: u32,
    pub best_phase: u32,
    pub orbs: u32,
    pub sound: bool,
    pub focus: bool,
    pub serene: bool,
    pub player_name: String,
    owned: BTreeSet<String>,
    pointer: String,
    theme: String,
    background: String,
    trail: String,
    /// Days since 1970 of the last daily bonus.
    last_daily: i64,
    pub streak: u32,
    /// Empty while the player takes no part in the ranking.
    pub rank_handle: String,
    /// Secret that proves the handle belongs to this computer.
    pub rank_token: String,
    /// The desktop's banners were turned off by a run that has not restored them.
    pub banners_silenced: bool,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            best: 0,
            best_phase: 1,
            orbs: 0,
            sound: true,
            focus: false,
            serene: false,
            player_name: String::new(),
            owned: DEFAULT_ITEMS.map(String::from).into(),
            pointer: "classic".into(),
            theme: "cyan".into(),
            background: "void".into(),
            trail: "trail_none".into(),
            last_daily: 0,
            streak: 0,
            rank_handle: String::new(),
            rank_token: String::new(),
            banners_silenced: false,
        }
    }
}

#[derive(Clone, Copy)]
pub enum Prize {
    Item(&'static Item),
    Orbs(u32),
}

pub struct DailyBonus {
    pub streak: u32,
    pub orbs: u32,
    pub capsule: Option<Prize>,
}

pub struct RunResult {
    pub new_best: bool,
    pub capsule: Option<Prize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Availability {
    Equipped,
    Owned,
    NeedsPhase(u32),
    NotEnoughOrbs,
    ForSale,
}

impl Progress {
    /// A file that does not parse is kept beside the new one, never overwritten.
    /// An error means that a file is there and saving would destroy it.
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(error) => return Err(error),
        };
        match serde_json::from_slice::<Self>(&bytes) {
            Ok(progress) => Ok(progress.validated()),
            Err(error) => {
                eprintln!("{}: {error}", path.display());
                std::fs::rename(path, path.with_added_extension("unreadable"))?;
                Ok(Self::default())
            }
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let new = path.with_added_extension("new");
        // Only the owner may read the ranking token.
        OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&new)?
            .write_all(&serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(new, path)
    }

    fn validated(mut self) -> Self {
        self.best_phase = self.best_phase.max(self.best / HITS_PER_PHASE + 1);
        self.owned.retain(|id| catalog::find(id).is_some());
        self.owned.extend(DEFAULT_ITEMS.map(String::from));
        for (kind, default) in Kind::ALL.into_iter().zip(DEFAULT_ITEMS) {
            let id = self.equipped(kind);
            if !self.owns(id) || catalog::find(id).is_none_or(|item| item.kind != kind) {
                *self.equipped_mut(kind) = default.into();
            }
        }
        if !handle_is_valid(&self.rank_handle) {
            self.rank_handle.clear();
        }
        self
    }

    pub fn equipped(&self, kind: Kind) -> &str {
        match kind {
            Kind::Pointer => &self.pointer,
            Kind::Theme => &self.theme,
            Kind::Background => &self.background,
            Kind::Trail => &self.trail,
        }
    }

    const fn equipped_mut(&mut self, kind: Kind) -> &mut String {
        match kind {
            Kind::Pointer => &mut self.pointer,
            Kind::Theme => &mut self.theme,
            Kind::Background => &mut self.background,
            Kind::Trail => &mut self.trail,
        }
    }

    fn owns(&self, id: &str) -> bool {
        self.owned.contains(id)
    }

    pub fn availability(&self, item: &Item) -> Availability {
        if self.equipped(item.kind) == item.id {
            return Availability::Equipped;
        }
        if self.owns(item.id) {
            return Availability::Owned;
        }
        match item.condition {
            Condition::Trophy(phase) => Availability::NeedsPhase(phase),
            Condition::MinPhase(phase) if phase > self.best_phase => {
                Availability::NeedsPhase(phase)
            }
            _ if self.orbs < item.price => Availability::NotEnoughOrbs,
            _ => Availability::ForSale,
        }
    }

    pub fn equip(&mut self, item: &Item) {
        if self.owns(item.id) {
            *self.equipped_mut(item.kind) = item.id.into();
        }
    }

    /// Buys and equips. Refuses what is not for sale right now.
    pub fn buy(&mut self, item: &Item) -> bool {
        if self.availability(item) != Availability::ForSale {
            return false;
        }
        self.orbs -= item.price;
        self.owned.insert(item.id.into());
        self.equip(item);
        true
    }

    /// Returns the trophies the phase awards for the first time.
    pub fn reach_phase(&mut self, phase: u32) -> Vec<&'static Item> {
        self.best_phase = self.best_phase.max(phase);
        ITEMS
            .iter()
            .filter(|item| {
                matches!(item.condition, Condition::Trophy(needed) if needed <= self.best_phase)
                    && self.owned.insert(item.id.into())
            })
            .collect()
    }

    fn grant_capsule(&mut self, random: &Random) -> Prize {
        let pool: Vec<&'static Item> = ITEMS
            .iter()
            .filter(|item| {
                matches!(
                    self.availability(item),
                    Availability::ForSale | Availability::NotEnoughOrbs
                )
            })
            .collect();
        if pool.is_empty() {
            self.orbs += CAPSULE_ORBS_FALLBACK;
            return Prize::Orbs(CAPSULE_ORBS_FALLBACK);
        }
        let won = pool[random.below(pool.len())];
        self.owned.insert(won.id.into());
        Prize::Item(won)
    }

    /// The first call of each day pays; the others return nothing.
    pub fn claim_daily(&mut self, unix_seconds: i64, random: &Random) -> Option<DailyBonus> {
        let day = unix_seconds.div_euclid(86_400);
        // A clock a few hours behind must not cost the streak.
        if day == self.last_daily || day + 1 == self.last_daily {
            return None;
        }
        self.streak = if day == self.last_daily + 1 {
            self.streak + 1
        } else {
            1
        };
        self.last_daily = day;
        let orbs = DAILY_REWARDS[(self.streak as usize).clamp(1, DAILY_REWARDS.len()) - 1];
        self.orbs += orbs;
        let capsule = self
            .streak
            .is_multiple_of(7)
            .then(|| self.grant_capsule(random));
        Some(DailyBonus {
            streak: self.streak,
            orbs,
            capsule,
        })
    }

    pub fn finish_run(&mut self, score: u32, orbs: u32, random: &Random) -> RunResult {
        self.orbs += orbs;
        let new_best = score > self.best;
        if new_best {
            self.best = score;
        }
        let capsule = (new_best && score >= CAPSULE_RECORD_MIN).then(|| self.grant_capsule(random));
        RunResult { new_best, capsule }
    }

    /// The name on the share card: the one the player wrote, else the ranking handle.
    pub fn card_name(&self) -> String {
        if self.player_name.is_empty() && !self.rank_handle.is_empty() {
            format!("@{}", self.rank_handle)
        } else {
            self.player_name.clone()
        }
    }
}

pub fn handle_is_valid(handle: &str) -> bool {
    (3..=15).contains(&handle.len()) && handle.chars().all(is_handle_character)
}

const fn is_handle_character(character: char) -> bool {
    matches!(character, 'a'..='z' | '0'..='9' | '_')
}

/// A plausible handle made from the local name, empty when too little is left.
pub fn suggest_handle(name: &str) -> String {
    let handle: String = name
        .trim()
        .to_lowercase()
        .replace(' ', "_")
        .chars()
        .filter(|character| is_handle_character(*character))
        .take(15)
        .collect();
    if handle_is_valid(&handle) {
        handle
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const DAY: i64 = 86_400;

    fn random() -> Random {
        Random::with_seed(7)
    }

    fn item(id: &str) -> &'static Item {
        catalog::find(id).unwrap()
    }

    #[test]
    fn buying_charges_the_catalog_price_once_and_equips() {
        let mut progress = Progress {
            orbs: 1000,
            ..Progress::default()
        };
        assert!(progress.buy(item("orb")));
        assert_eq!(
            (progress.orbs, progress.equipped(Kind::Pointer)),
            (600, "orb")
        );
        assert!(!progress.buy(item("orb")));
        assert_eq!(progress.orbs, 600);
    }

    #[test]
    fn phase_and_price_keep_items_out_of_reach() {
        let mut progress = Progress {
            orbs: 100_000,
            ..Progress::default()
        };
        assert!(!progress.buy(item("halo")));
        assert!(!progress.buy(item("dyson")));
        progress.reach_phase(3);
        assert!(progress.buy(item("halo")));
        progress.orbs = 100;
        assert!(!progress.buy(item("orb")));
    }

    #[test]
    fn trophies_come_once_with_their_phase() {
        let mut progress = Progress::default();
        assert!(progress.reach_phase(3).is_empty());
        let won: Vec<_> = progress.reach_phase(5).iter().map(|item| item.id).collect();
        assert_eq!(won, ["goldorb", "dyson"]);
        assert!(progress.reach_phase(5).is_empty());
    }

    #[test]
    fn daily_bonus_grows_with_the_streak_and_restarts_after_a_gap() {
        let mut progress = Progress::default();
        let mut paid = Vec::new();
        for day in 100..108 {
            let bonus = progress.claim_daily(day * DAY + 5, &random()).unwrap();
            paid.push(bonus.orbs);
            assert_eq!(bonus.capsule.is_some(), bonus.streak == 7);
            assert!(progress.claim_daily(day * DAY + 600, &random()).is_none());
        }
        assert_eq!(paid, [50, 75, 100, 150, 200, 300, 500, 500]);
        assert!(progress.claim_daily(106 * DAY, &random()).is_none());
        let bonus = progress.claim_daily(120 * DAY, &random()).unwrap();
        assert_eq!((bonus.streak, bonus.orbs), (1, 50));
    }

    #[test]
    fn a_record_of_ten_or_more_awards_a_capsule() {
        let mut progress = Progress::default();
        let result = progress.finish_run(9, 20, &random());
        assert!(result.new_best && result.capsule.is_none());
        let result = progress.finish_run(10, 5, &random());
        assert!(matches!(result.capsule, Some(Prize::Item(_))));
        assert_eq!((progress.best, progress.orbs), (10, 25));
        assert!(!progress.finish_run(10, 0, &random()).new_best);
    }

    #[test]
    fn a_complete_collection_turns_capsules_into_orbs() {
        let mut progress = Progress {
            owned: ITEMS.iter().map(|item| item.id.into()).collect(),
            ..Progress::default()
        };
        assert!(matches!(
            progress.grant_capsule(&random()),
            Prize::Orbs(300)
        ));
        assert_eq!(progress.orbs, 300);
    }

    #[test]
    fn capsules_never_award_locked_items() {
        for seed in 0..200 {
            let mut progress = Progress::default();
            let Prize::Item(won) = progress.grant_capsule(&Random::with_seed(seed)) else {
                panic!("the collection is not complete");
            };
            assert_eq!(won.condition, Condition::None, "{}", won.id);
        }
    }

    #[test]
    fn loads_what_it_saved_and_sets_an_unreadable_file_aside() {
        let directory = std::env::temp_dir().join(format!("pulse-test-{}", std::process::id()));
        let path = directory.join("progress.json");
        let mut progress = Progress {
            orbs: 900,
            best: 12,
            ..Progress::default()
        };
        progress.buy(item("magenta"));
        progress.save(&path).unwrap();
        assert_eq!(Progress::load(&path).unwrap(), progress);
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);

        std::fs::write(&path, "{ \"orbs\": ").unwrap();
        assert_eq!(Progress::load(&path).unwrap(), Progress::default());
        assert!(directory.join("progress.json.unreadable").exists());

        // A directory stands for a file that is there and cannot be read.
        assert!(Progress::load(&directory).is_err());
        std::fs::remove_dir_all(directory).unwrap();
    }

    #[test]
    fn loading_drops_what_the_player_cannot_have() {
        let progress: Progress = serde_json::from_str(
            r#"{"best": 85, "owned": ["ghost"], "pointer": "dyson", "theme": "orb",
                "rank_handle": "No Way"}"#,
        )
        .unwrap();
        let progress = progress.validated();
        assert_eq!(progress.best_phase, 3);
        assert_eq!(progress.equipped(Kind::Pointer), "classic");
        assert_eq!(progress.equipped(Kind::Theme), "cyan");
        assert!(progress.rank_handle.is_empty() && !progress.owns("ghost"));
    }

    #[test]
    fn handles_follow_the_rules_of_the_server() {
        assert!(handle_is_valid("ana_01"));
        for handle in ["ab", "Ana", "ana maria", "a_name_of_16_chr", "joão"] {
            assert!(!handle_is_valid(handle), "{handle}");
        }
        assert_eq!(suggest_handle(" Ana Maria "), "ana_maria");
        assert_eq!(suggest_handle("Zé"), "");
    }

    #[test]
    fn the_written_name_goes_on_the_card_before_the_handle() {
        let mut progress = Progress::default();
        assert_eq!(progress.card_name(), "");
        progress.rank_handle = "ana_1".into();
        assert_eq!(progress.card_name(), "@ana_1");
        progress.player_name = "Ana".into();
        assert_eq!(progress.card_name(), "Ana");
    }
}
