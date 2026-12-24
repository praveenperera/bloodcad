//! The choice among directions that were measured

use super::{DirectionRules, PrintDirection, PrintGoal};
use crate::inspect_error::{InspectError, InspectErrorKind};
use crate::tolerance::REACH;

/// Support is clearly less when it is at most this share of what the present direction needs
pub(super) const CLEAR_SHARE: f64 = 0.5;
/// And when the difference is at least this share of the volume of the part
pub(super) const CLEAR_SAVING: f64 = 0.1;

/// Support is as good as the least one when it is no more than this share of the part's volume
/// above it
pub(super) const SUPPORT_SLACK: f64 = 0.01;
/// Loads run along the layers as well as the best ones do within this many degrees
const ANGLE_SLACK: f64 = 5.0;
/// Parts that all fall over do so equally soon within this many degrees
const LEAN_SLACK: f64 = 1.0;
/// Contact is as good as the most when it is less by no more than this share
const CONTACT_SLACK: f64 = 0.1;
/// Heights this close are the same, in mm
const HEIGHT_SLACK: f64 = 0.01;
/// The share of all this room that is left when the goals decide once more, enough for rounding
const CLOSE: f64 = 0.01;

/// What a step of the choice went by
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectionTest {
    /// It fits the printer
    Fits,
    /// It leans by at least [`DirectionRules::least_lean`] before it falls
    Stands,
    /// Its contact is at least [`DirectionRules::least_contact`]
    HoldsOn,
    /// It is about as good as the best of those left
    By(PrintGoal),
    /// All goals once more, with next to no room for what is about as good
    Closely,
}

/// One step of the choice: `left` of `among` directions passed `rule`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectionStep {
    /// What it went by
    pub rule: DirectionTest,
    /// How many there were before it
    pub among: usize,
    /// How many passed. At 0 the choice went on with those that came closest
    pub left: usize,
}

/// Why [`PrintDirections::clearly_better`] names the direction that won
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectionGain {
    /// The present direction does not fit the printer, or only after a turn around the vertical
    /// axis
    Fits,
    /// The present direction falls over too easily
    Stands,
    /// The present direction has too little contact with the bed
    Holds,
    /// It needs much less support
    LessSupport,
    /// Nothing starts in the air between steep sides any more
    NoStarts,
}

/// All directions that were compared, the best one first
#[derive(Clone, Debug, PartialEq)]
pub struct PrintDirections {
    /// Never empty, with exactly one present direction
    ways: Vec<PrintDirection>,
    /// The place of the present one among them
    present: usize,
    steps: Vec<DirectionStep>,
    rules: DirectionRules,
    /// The volume of the part
    volume: f64,
}

impl PrintDirections {
    /// The direction that won
    pub fn best(&self) -> &PrintDirection {
        &self.ways[0]
    }

    /// Every direction, the best one first. The second one is the best when the first one is left
    /// out, and so on
    pub fn all(&self) -> &[PrintDirection] {
        &self.ways
    }

    /// The steps that led to the first one
    pub fn steps(&self) -> &[DirectionStep] {
        &self.steps
    }

    /// The direction in which the solid was given
    pub fn present(&self) -> &PrintDirection {
        &self.ways[self.present]
    }

    /// The direction that won, when turning the part is clearly worth it. `None` when the present
    /// one is about as good
    ///
    /// The winner fits, stands and holds on to the bed, and the present direction does not. Or the
    /// winner needs at most half of the support, and that saves at least a tenth of the volume of
    /// the part. Or nothing starts in the air any more between steep sides, for no more support.
    /// The winner can also be the present direction, when the part only fits the bed after a turn
    /// around the vertical axis
    pub fn clearly_better(&self) -> Option<&PrintDirection> {
        self.clear_gain().map(|_| self.best())
    }

    /// The first reason for [`clearly_better`](Self::clearly_better), in the order of
    /// [`DirectionGain`]. `None` when that has none either
    pub fn clear_gain(&self) -> Option<DirectionGain> {
        let (best, now) = (self.best(), self.present());
        if !self.passes(best) {
            return None;
        }
        if !now.fits() || now.bed_turn().is_some() {
            return Some(DirectionGain::Fits);
        }
        if !now.stands(self.rules.least_lean) {
            return Some(DirectionGain::Stands);
        }
        if !self.passes(now) {
            return Some(DirectionGain::Holds);
        }
        if best.is_present {
            return None;
        }
        if best.support <= CLEAR_SHARE * now.support
            && now.support - best.support >= CLEAR_SAVING * self.volume
        {
            return Some(DirectionGain::LessSupport);
        }
        let lands = best.steep_starts() == 0
            && now.steep_starts() > 0
            && best.support <= now.support + SUPPORT_SLACK * self.volume;
        lands.then_some(DirectionGain::NoStarts)
    }

    /// Whether a direction passes all steps before the goals
    fn passes(&self, way: &PrintDirection) -> bool {
        way.fits() && way.stands(self.rules.least_lean) && way.contact >= self.rules.least_contact
    }

    /// Chooses once more by another measure of contact in mm², such as that of a first layer that
    /// is made narrower
    ///
    /// `contact` gets each direction. Those for which it gives `None` are left out. Fails with
    /// `NotFound` when that is the present one, which the others are compared with, and with
    /// `BadNumber` for a contact below zero or out of reach
    pub fn with_contact(
        &self,
        mut contact: impl FnMut(&PrintDirection) -> Option<f64>,
    ) -> Result<Self, InspectError> {
        // of equal directions the first one wins, and that has to be the present one
        let others = self.ways.iter().filter(|way| !way.is_present);
        let mut found = Vec::with_capacity(self.ways.len());
        for way in std::iter::once(self.present()).chain(others) {
            match contact(way) {
                Some(area) => found.push(PrintDirection {
                    contact: good_contact(area)?,
                    ..way.clone()
                }),
                None if way.is_present => return Err(InspectErrorKind::NotFound.into()),
                None => {}
            }
        }
        Ok(Self::ranked(found, self.rules.clone(), self.volume))
    }

    /// Puts the directions in order, the best one first. `found` begins with the present one
    pub(super) fn ranked(found: Vec<PrintDirection>, rules: DirectionRules, volume: f64) -> Self {
        let choice = Choice {
            ways: &found,
            goals: rules.all_goals(),
            rules: &rules,
            volume,
        };
        let mut open: Vec<usize> = (0..found.len()).collect();
        let mut order = Vec::with_capacity(found.len());
        let mut steps = Vec::new();
        while !open.is_empty() {
            let (left, taken) = choice.best_of(&open);
            // of equal ones the first wins
            let winner = left.first().copied().unwrap_or(open[0]);
            if order.is_empty() {
                steps = taken;
            }
            order.push(winner);
            open.retain(|&i| i != winner);
        }
        Self {
            present: order.iter().position(|&i| i == 0).unwrap_or(0),
            ways: order.into_iter().map(|i| found[i].clone()).collect(),
            steps,
            rules,
            volume,
        }
    }
}

/// A contact in mm² that a caller measured
pub(super) fn good_contact(area: f64) -> Result<f64, InspectError> {
    if (0.0..=REACH * REACH).contains(&area) {
        Ok(area)
    } else {
        Err(InspectErrorKind::BadNumber.into())
    }
}

/// Directions with what they are compared by
struct Choice<'a> {
    ways: &'a [PrintDirection],
    goals: Vec<PrintGoal>,
    rules: &'a DirectionRules,
    volume: f64,
}

impl PrintGoal {
    /// The least worth that is about as good as `most`
    fn good_enough(self, most: f64, volume: f64, room: f64) -> f64 {
        match self {
            Self::LeastSupport => most - SUPPORT_SLACK * room * volume,
            Self::FewestStarts => most,
            Self::AlongLayers => most - ANGLE_SLACK * room,
            Self::MostContact => most * (1.0 - CONTACT_SLACK * room),
            Self::Lowest => most - HEIGHT_SLACK * room,
        }
    }
}

impl PrintDirection {
    /// A number for a goal, and more is better
    fn worth(&self, goal: PrintGoal) -> f64 {
        match goal {
            PrintGoal::LeastSupport => -self.support,
            PrintGoal::FewestStarts => -(self.steep_starts() as f64),
            PrintGoal::AlongLayers => -self.load_angle.unwrap_or(0.0),
            PrintGoal::MostContact => self.contact,
            PrintGoal::Lowest => -self.height,
        }
    }
}

impl Choice<'_> {
    /// Those of the directions numbered in `open` that no step rules out, and the steps
    fn best_of(&self, open: &[usize]) -> (Vec<usize>, Vec<DirectionStep>) {
        let tests = [
            DirectionTest::Fits,
            DirectionTest::Stands,
            DirectionTest::HoldsOn,
        ]
        .into_iter()
        .chain(self.goals.iter().map(|&goal| DirectionTest::By(goal)))
        .chain([DirectionTest::Closely]);
        let mut left = open.to_vec();
        let mut steps = Vec::new();
        for rule in tests {
            let passed = self.passing(rule, &left);
            steps.push(DirectionStep {
                rule,
                among: left.len(),
                left: passed.len(),
            });
            if !passed.is_empty() {
                left = passed;
                continue;
            }
            // where none passes, those go on that come closest
            left = match rule {
                DirectionTest::Stands => {
                    self.near_best(&left, |way| way.lean, |most| most - LEAN_SLACK)
                }
                DirectionTest::HoldsOn => self.near_best(
                    &left,
                    |way| way.contact,
                    |most| most * (1.0 - CONTACT_SLACK),
                ),
                DirectionTest::Fits | DirectionTest::By(_) | DirectionTest::Closely => left,
            };
        }
        (left, steps)
    }

    fn passing(&self, rule: DirectionTest, open: &[usize]) -> Vec<usize> {
        let keep = |passes: &dyn Fn(&PrintDirection) -> bool| -> Vec<usize> {
            let all = open.iter().copied();
            all.filter(|&i| passes(&self.ways[i])).collect()
        };
        match rule {
            DirectionTest::Fits => keep(&PrintDirection::fits),
            DirectionTest::Stands => keep(&|way| way.stands(self.rules.least_lean)),
            DirectionTest::HoldsOn => keep(&|way| way.contact >= self.rules.least_contact),
            DirectionTest::By(goal) => self.by_goal(open, goal, 1.0),
            // of about equal ways, nobody has to turn the part
            DirectionTest::Closely if open.iter().any(|&i| self.ways[i].is_present) => {
                open.to_vec()
            }
            DirectionTest::Closely => self.goals.iter().fold(open.to_vec(), |left, &goal| {
                self.by_goal(&left, goal, CLOSE)
            }),
        }
    }

    fn by_goal(&self, open: &[usize], goal: PrintGoal, room: f64) -> Vec<usize> {
        self.near_best(
            open,
            |way| way.worth(goal),
            |most| goal.good_enough(most, self.volume, room),
        )
    }

    /// The numbers in `open` whose worth is at least what `least` makes of the greatest worth
    fn near_best(
        &self,
        open: &[usize],
        worth: impl Fn(&PrintDirection) -> f64,
        least: impl Fn(f64) -> f64,
    ) -> Vec<usize> {
        let worth = |i: usize| worth(&self.ways[i]);
        let most = open
            .iter()
            .map(|&i| worth(i))
            .fold(f64::NEG_INFINITY, f64::max);
        let limit = least(most);
        open.iter()
            .copied()
            .filter(|&i| worth(i) >= limit)
            .collect()
    }
}
