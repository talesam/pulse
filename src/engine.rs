//! Rules of a run, the same as on Android. Knows nothing of the interface: it
//! turns time and taps into [`Event`]s.

use crate::random::Random;
use crate::shape::Shape;

pub const RADIUS: f64 = 260.0;
pub const SIDES: [u32; 5] = [96, 6, 5, 4, 3];

const SHAPE_CHANGE_EVERY: u32 = 8;
pub const HITS_PER_PHASE: u32 = 40;
const START_LAPS: f64 = 0.5;
const MAX_LAPS: f64 = 1.0 / 0.6;
const LAPS_GROWTH: f64 = 1.015;
const PHASE_SPEED_STEP: f64 = 1.15;
const PHASE_ZONE_STEP_DEG: f64 = 3.0;
const PHASE_BONUS_ORBS: u32 = 50;
const ZONE_START_DEG: f64 = 32.0;
const ZONE_MIN_DEG: f64 = 13.0;
const ZONE_SHRINK_PER_HIT_DEG: f64 = 0.18;
const TAP_GRACE_SEC: f64 = 0.035;
const PERFECT_FRACTION: f64 = 0.28;
const MAX_MULTIPLIER: u32 = 9;
const SPECIAL_AFTER: u32 = 8;
const GHOST_VISIBLE_SEC: f64 = 0.6;

const SERENE_LAPS: f64 = 0.32;
const SERENE_ZONE_DEG: f64 = 44.0;

const PENTATONIC: [i32; 5] = [0, 2, 4, 7, 9];
/// Two octaves, then the melody moves to another key.
const NOTES_PER_KEY: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Normal,
    Gold,
    Double,
    Ghost,
    Shield,
}

pub struct Target {
    pub center: f64,
    pub zone: Zone,
    age: f64,
}

impl Target {
    pub fn visible(&self) -> bool {
        self.zone != Zone::Ghost || self.age <= GHOST_VISIBLE_SEC
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Miss {
    PassedThrough,
    OffBySeconds(f64),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    FirstOfTwo,
    Hit { semitones: i32 },
    Perfect { multiplier: u32 },
    GoldenHit { orbs: u32 },
    ShieldGained,
    ShieldSpent,
    ShapeChanged,
    PhaseReached { bonus: u32 },
    SereneMiss,
    Died(Miss),
}

pub struct Engine {
    pub serene: bool,
    pub shape: Shape,
    pub shape_index: usize,
    pub pointer: f64,
    pub direction: f64,
    pub targets: Vec<Target>,
    pub target_index: usize,
    pub zone_half: f64,
    pub score: u32,
    pub phase: u32,
    pub multiplier: u32,
    pub run_orbs: u32,
    pub shield: bool,
    pub alive: bool,
    laps: f64,
    perfect_streak: u32,
    note_index: usize,
    key_offset: i32,
    random: Random,
}

impl Engine {
    pub fn new(serene: bool, random: Random) -> Self {
        let shape = Shape::new(SIDES[0], RADIUS);
        let mut engine = Self {
            serene,
            pointer: random.share() * shape.perimeter,
            shape,
            shape_index: 0,
            direction: 1.0,
            targets: Vec::new(),
            target_index: 0,
            zone_half: 0.0,
            score: 0,
            phase: 1,
            multiplier: 1,
            run_orbs: 0,
            shield: false,
            alive: true,
            laps: if serene { SERENE_LAPS } else { START_LAPS },
            perfect_streak: 0,
            note_index: 0,
            key_offset: 0,
            random,
        };
        engine.resize_zone();
        engine.spawn_targets();
        engine
    }

    /// How far from the center a tap still counts: a little past the drawn zone.
    fn tolerance(&self) -> f64 {
        self.zone_half + self.shape.perimeter * self.laps * TAP_GRACE_SEC
    }

    pub fn advance(&mut self, seconds: f64) -> Vec<Event> {
        if !self.alive {
            return Vec::new();
        }
        for target in &mut self.targets {
            target.age += seconds;
        }
        let travel = self.shape.perimeter * self.laps * seconds;
        let exit = self.targets[self.target_index].center + self.direction * self.tolerance();
        // Measured along the way, so a slow frame cannot jump over the target.
        let to_exit = ((exit - self.pointer) * self.direction).rem_euclid(self.shape.perimeter);
        self.pointer = (self.pointer + travel * self.direction).rem_euclid(self.shape.perimeter);
        if to_exit <= travel {
            vec![self.miss(Miss::PassedThrough)]
        } else {
            Vec::new()
        }
    }

    pub fn tap(&mut self) -> Vec<Event> {
        if !self.alive {
            return Vec::new();
        }
        let distance = self
            .shape
            .distance(self.pointer, self.targets[self.target_index].center);
        if distance > self.tolerance() {
            let seconds = (distance - self.zone_half) / (self.shape.perimeter * self.laps);
            return vec![self.miss(Miss::OffBySeconds(seconds))];
        }
        if self.target_index + 1 < self.targets.len() {
            self.target_index += 1;
            return vec![Event::FirstOfTwo];
        }
        if self.serene {
            self.serene_hit()
        } else {
            self.hit(distance <= self.zone_half * PERFECT_FRACTION)
        }
    }

    fn serene_hit(&mut self) -> Vec<Event> {
        self.score += 1;
        self.direction = -self.direction;
        let mut events = vec![Event::Hit {
            semitones: self.next_note(),
        }];
        if self.change_shape_if_due() {
            events.push(Event::ShapeChanged);
        }
        self.resize_zone();
        self.spawn_targets();
        events
    }

    fn hit(&mut self, perfect: bool) -> Vec<Event> {
        let zone = self.targets[self.target_index].zone;
        self.score += 1;
        self.perfect_streak = if perfect { self.perfect_streak + 1 } else { 0 };
        self.multiplier = (1 + self.perfect_streak).min(MAX_MULTIPLIER);
        let golden = zone == Zone::Gold;
        let orbs = (self.random.below(3) as u32 + 1) * self.multiplier * if golden { 3 } else { 1 };
        self.run_orbs += orbs;
        self.laps = (self.laps * LAPS_GROWTH).min(MAX_LAPS);
        self.direction = -self.direction;

        let mut events = vec![Event::Hit {
            semitones: self.next_note(),
        }];
        if perfect {
            events.push(Event::Perfect {
                multiplier: self.multiplier,
            });
        } else if golden {
            events.push(Event::GoldenHit { orbs });
        }
        if zone == Zone::Shield {
            self.shield = true;
            events.push(Event::ShieldGained);
        }
        if self.change_shape_if_due() {
            events.push(Event::ShapeChanged);
        }
        let phase = self.score / HITS_PER_PHASE + 1;
        if phase != self.phase {
            self.phase = phase;
            self.laps = (START_LAPS * PHASE_SPEED_STEP.powf(f64::from(phase - 1))).min(MAX_LAPS);
            let bonus = PHASE_BONUS_ORBS * (phase - 1);
            self.run_orbs += bonus;
            events.push(Event::PhaseReached { bonus });
        }
        self.resize_zone();
        self.spawn_targets();
        events
    }

    fn miss(&mut self, miss: Miss) -> Event {
        if self.serene {
            self.spawn_targets();
            return Event::SereneMiss;
        }
        if self.shield {
            self.shield = false;
            self.spawn_targets();
            return Event::ShieldSpent;
        }
        self.alive = false;
        Event::Died(miss)
    }

    fn change_shape_if_due(&mut self) -> bool {
        let index = (self.score / SHAPE_CHANGE_EVERY) as usize % SIDES.len();
        if index == self.shape_index {
            return false;
        }
        let share = self.pointer / self.shape.perimeter;
        self.shape_index = index;
        self.shape = Shape::new(SIDES[index], RADIUS);
        self.pointer = share * self.shape.perimeter;
        true
    }

    fn resize_zone(&mut self) {
        let degrees = if self.serene {
            SERENE_ZONE_DEG
        } else {
            let start = ZONE_START_DEG - PHASE_ZONE_STEP_DEG * f64::from(self.phase - 1);
            let shrunk = f64::from(self.score % HITS_PER_PHASE) * ZONE_SHRINK_PER_HIT_DEG;
            (start - shrunk).max(ZONE_MIN_DEG)
        };
        self.zone_half = self.shape.perimeter * degrees / 720.0;
    }

    fn pick_zone(&self) -> Zone {
        if self.serene || self.score < SPECIAL_AFTER {
            return Zone::Normal;
        }
        let roll = self.random.share();
        if roll < 0.12 {
            Zone::Gold
        } else if roll < 0.20 && self.score >= 14 {
            Zone::Double
        } else if roll < 0.28 && self.score >= 22 {
            Zone::Ghost
        } else if roll < 0.34 && !self.shield && self.score >= 10 {
            Zone::Shield
        } else {
            Zone::Normal
        }
    }

    fn spawn_targets(&mut self) {
        let zone = self.pick_zone();
        let ahead = self.direction * self.shape.perimeter;
        let target = |center| Target {
            center,
            zone,
            age: 0.0,
        };
        let first = self.pointer + ahead * self.random.between(0.35..0.65);
        self.target_index = 0;
        self.targets = vec![target(first)];
        if zone == Zone::Double {
            let second = first + ahead * self.random.between(0.20..0.35);
            self.targets.push(target(second));
        }
    }

    fn next_note(&mut self) -> i32 {
        if self.note_index >= NOTES_PER_KEY {
            self.note_index = 0;
            self.key_offset = (self.key_offset + 5 + 6) % 12 - 6;
        }
        let octave = (self.note_index / PENTATONIC.len()) as i32;
        let semitones =
            PENTATONIC[self.note_index % PENTATONIC.len()] + 12 * octave + self.key_offset;
        self.note_index += 1;
        semitones
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine(serene: bool) -> Engine {
        Engine::new(serene, Random::with_seed(7))
    }

    /// Taps in the center of every target until the score is reached.
    fn play_to(engine: &mut Engine, score: u32) -> Vec<Event> {
        let mut events = Vec::new();
        while engine.score < score {
            engine.pointer = engine.targets[engine.target_index]
                .center
                .rem_euclid(engine.shape.perimeter);
            events.extend(engine.tap());
        }
        events
    }

    #[test]
    fn perfect_streak_raises_the_multiplier_up_to_nine() {
        let mut engine = engine(false);
        play_to(&mut engine, 3);
        assert_eq!(engine.multiplier, 4);
        play_to(&mut engine, 20);
        assert_eq!(engine.multiplier, 9);
    }

    #[test]
    fn a_hit_outside_the_middle_resets_the_multiplier() {
        let mut engine = engine(false);
        play_to(&mut engine, 3);
        engine.pointer = engine.targets[0].center + engine.zone_half * 0.9;
        engine.tap();
        assert_eq!((engine.score, engine.multiplier), (4, 1));
    }

    #[test]
    fn each_hit_turns_the_pointer_around() {
        let mut engine = engine(false);
        play_to(&mut engine, 1);
        assert!(engine.direction < 0.0);
        play_to(&mut engine, 2);
        assert!(engine.direction > 0.0);
    }

    #[test]
    fn shapes_change_every_eight_hits_and_phases_every_forty() {
        let mut engine = engine(false);
        play_to(&mut engine, 8);
        assert_eq!(engine.shape_index, 1);
        let events = play_to(&mut engine, 40);
        assert_eq!((engine.phase, engine.shape_index), (2, 0));
        assert!(events.contains(&Event::PhaseReached { bonus: 50 }));
        assert!((engine.laps - 0.5 * 1.15).abs() < 1e-9);
        assert!((engine.zone_half * 720.0 / engine.shape.perimeter - 29.0).abs() < 1e-9);
        let events = play_to(&mut engine, 80);
        assert!(events.contains(&Event::PhaseReached { bonus: 100 }));
    }

    #[test]
    fn a_tap_far_from_the_zone_ends_the_run() {
        let mut engine = engine(false);
        engine.pointer = engine.targets[0].center + engine.shape.perimeter / 2.0;
        let events = engine.tap();
        // Half a lap, less half a zone of 32 degrees, at half a lap per second.
        let Event::Died(Miss::OffBySeconds(seconds)) = events[0] else {
            panic!("{events:?}");
        };
        assert!((seconds - (0.5 - 16.0 / 360.0) / 0.5).abs() < 1e-9);
        assert!(!engine.alive);
    }

    #[test]
    fn letting_the_zone_go_by_ends_the_run_even_in_one_slow_frame() {
        for step in [1.0 / 144.0, 1.0 / 30.0, 1.9] {
            let mut engine = engine(false);
            let mut events = Vec::new();
            let mut seconds = 0.0;
            while events.is_empty() && seconds < 2.0 {
                events = engine.advance(step);
                seconds += step;
            }
            assert_eq!(events, [Event::Died(Miss::PassedThrough)], "step {step}");
        }
    }

    #[test]
    fn a_shield_absorbs_one_miss() {
        let mut engine = engine(false);
        engine.shield = true;
        engine.pointer = engine.targets[0].center + engine.shape.perimeter / 2.0;
        assert_eq!(engine.tap(), [Event::ShieldSpent]);
        assert!(engine.alive && !engine.shield);
    }

    #[test]
    fn serene_never_ends_nor_speeds_up_nor_pays() {
        let mut engine = engine(true);
        play_to(&mut engine, 50);
        engine.pointer = engine.targets[0].center + engine.shape.perimeter / 2.0;
        assert_eq!(engine.tap(), [Event::SereneMiss]);
        assert!(engine.alive);
        assert_eq!((engine.run_orbs, engine.phase), (0, 1));
        assert!((engine.laps - SERENE_LAPS).abs() < 1e-9);
    }

    #[test]
    fn a_double_zone_needs_two_taps() {
        let mut engine = engine(false);
        play_to(&mut engine, 14);
        while engine.targets.len() == 1 {
            let score = engine.score + 1;
            play_to(&mut engine, score);
        }
        let score = engine.score;
        engine.pointer = engine.targets[0].center;
        assert_eq!(engine.tap(), [Event::FirstOfTwo]);
        assert_eq!(engine.score, score);
        engine.pointer = engine.targets[1].center;
        engine.tap();
        assert_eq!(engine.score, score + 1);
    }

    #[test]
    fn a_ghost_zone_fades_but_still_counts() {
        let mut engine = engine(false);
        engine.targets[0].zone = Zone::Ghost;
        assert!(engine.targets[0].visible());
        engine.advance(0.61);
        assert!(!engine.targets[0].visible());
        play_to(&mut engine, 1);
        assert!(engine.alive);
    }

    #[test]
    fn the_melody_climbs_two_octaves_then_changes_key() {
        let mut engine = engine(false);
        let notes: Vec<i32> = (0..21).map(|_| engine.next_note()).collect();
        assert_eq!(notes[..10], [0, 2, 4, 7, 9, 12, 14, 16, 19, 21]);
        assert_eq!((notes[10], notes[20]), (5, -2));
    }
}
