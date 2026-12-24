//! What facts find, in words

use std::fmt::Write as _;

use super::asked::Frame;
use crate::point::Point;
use crate::text::{brief, spot};

/// What was found at one place
#[derive(Clone, Debug)]
pub(super) enum Finding {
    Right(String),
    Wrong(String),
    /// Nobody knows, and why
    Untold(String),
}

impl Finding {
    pub(super) fn of(is_right: bool, said: String) -> Self {
        if is_right {
            Self::Right(said)
        } else {
            Self::Wrong(said)
        }
    }
}

/// The answer to a fact
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verdict {
    Holds,
    Fails,
    /// Nothing says that it is wrong, and it is not proven either
    Untold,
}

impl Verdict {
    pub(super) fn of(holds: bool) -> Self {
        if holds { Self::Holds } else { Self::Fails }
    }
}

/// What a fact found at all of its places
#[derive(Clone, Debug)]
pub(super) struct Found {
    pub verdict: Verdict,
    pub said: String,
    /// More about what is wrong
    pub notes: Vec<String>,
}

impl Found {
    pub(super) fn right(said: impl Into<String>) -> Self {
        Self::verdict(true, said)
    }

    pub(super) fn wrong(said: impl Into<String>) -> Self {
        Self::verdict(false, said)
    }

    pub(super) fn verdict(holds: bool, said: impl Into<String>) -> Self {
        Self {
            verdict: Verdict::of(holds),
            said: said.into(),
            notes: Vec::new(),
        }
    }

    /// Puts the places of one line together. The wrong ones come first, each with what is there, and then those that nobody
    /// knows. The line holds only when all of them are right
    pub(super) fn together(all: Vec<Finding>) -> Self {
        let (mut good, mut bad, mut unknown) = (Vec::new(), Vec::new(), Vec::new());
        for one in all {
            match one {
                Finding::Right(said) => good.push(said),
                Finding::Wrong(said) => bad.push(said),
                Finding::Untold(said) => unknown.push(said),
            }
        }
        let (verdict, are) = if bad.is_empty() && !unknown.is_empty() {
            (Verdict::Untold, "not told")
        } else {
            (Verdict::Fails, "wrong")
        };
        let of_all = good.len() + bad.len() + unknown.len();
        let mut wrong = if verdict == Verdict::Untold {
            unknown
        } else {
            bad
        }
        .into_iter();
        let Some(said) = wrong.next() else {
            return match good.as_slice() {
                // no line has this, and nothing looked at is nothing found right
                [] => Self::wrong("nothing was looked at"),
                [one] => Self::right(one.clone()),
                [first, ..] => {
                    Self::right(format!("all {} are there, the first {first}", good.len()))
                }
            };
        };
        let count = 1 + wrong.len();
        let mut notes: Vec<String> = wrong.take(3).collect();
        if count > 4 {
            notes.push(format!("{} more are {are}", count - 4));
        }
        if !good.is_empty() {
            notes.push(format!("{} of {of_all} are right", good.len()));
        }
        Self {
            verdict,
            said,
            notes,
        }
    }
}

/// An end of a range the way a line says it
pub(super) fn end_named(x: f64) -> String {
    if x.is_finite() {
        brief(x)
    } else {
        "out".to_owned()
    }
}

/// The number of an axis that this way runs along, if it is one
pub(super) fn axis_of(way: Point) -> Option<usize> {
    (0..3).find(|&k| way.part(k).abs() > 1.0 - 1e-9)
}

impl Frame {
    /// A place in the frame the way a line says it: two numbers beside an axis, and three beside a slanted line
    pub(super) fn place(&self, u: f64, v: f64) -> String {
        self.show(self.at.along(self.u, u).along(self.v, v))
    }

    pub(super) fn show(&self, p: Point) -> String {
        match axis_of(self.way) {
            Some(k) if self.at.dot(self.way).abs() < 1e-9 => {
                let (i, j) = [(1, 2), (0, 2), (0, 1)][k];
                format!("{}, {}", brief(p.part(i)), brief(p.part(j)))
            }
            _ => spot(p),
        }
    }
}

/// The first few of some things, and how many more there are
pub(super) fn listed(all: &[String], most: usize) -> String {
    let mut out = all[..all.len().min(most)].join("; ");
    if all.len() > most {
        let _ = write!(out, " and {} more", all.len() - most);
    }
    out
}
