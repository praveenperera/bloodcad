//! What has to be known about a filament before somebody prints with it, though no limit shows it

use std::fmt;

use feruscad_units::Pressure;

use crate::evidence::{Known, Pulled};

/// Something about a filament that changes no verdict, and that every answer about it has to show
///
/// An answer is right for the plastic that was tested. These say where the spool on the printer may be another one, or
/// where the numbers themselves are in doubt
#[derive(Clone, Debug)]
pub enum Warning {
    /// The maker sells another recipe in its place, with another name and other strengths
    Replaced {
        /// The name on the spools that the values are of
        name: String,
        /// The name of the new one
        by: String,
        /// Where the maker says it
        place: String,
        /// The strengths in a pull of both, by how the bars were pulled
        strengths: Vec<OldAndNew>,
    },
    /// An edition of the data sheet gives another melt index than the present one, with the same strengths. So it may be
    /// another plastic now, with strengths that nobody measured on it
    OtherMeltIndex {
        /// In the present edition, in g/10 min
        now: f64,
        /// In the other one, in g/10 min
        other: f64,
        /// Which one that is, such as `the older edition V5.3`
        edition: String,
        /// Where it can be read
        place: String,
    },
    /// Editions of the data sheet give the same results for bars that were printed in other ways. The results are those
    /// of the same bars, and nobody but the maker knows which edition tells right how they were printed
    EditionsDiffer(Vec<EditionsDiffer>),
}

/// A thing on which editions of a data sheet contradict each other. It counts as not said
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EditionsDiffer {
    /// What it is, such as `heat of the bed`
    pub what: String,
    /// What the present edition says
    pub now: Known<String>,
    /// The version of each other edition that says something, and what it says
    pub others: Vec<(String, String)>,
}

impl fmt::Display for EditionsDiffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self { what, now, others } = self;
        let now = now.said().map(|value| format!("{value} now"));
        let others = (others.iter()).map(|(edition, value)| format!("{value} in {edition}"));
        let said: Vec<String> = now.into_iter().chain(others).collect();
        write!(f, "{what} {}", said.join(", "))
    }
}

/// What bars of a plastic took and what bars of the one take that replaces it
#[derive(Clone, Debug)]
pub struct OldAndNew {
    /// How both were pulled
    pub pulled: Pulled,
    /// The averages of the old one, of which there are several if it was printed in several ways
    pub old: Vec<Pressure>,
    /// The averages of the new one
    pub new: Vec<Pressure>,
}

fn same_number(a: f64, b: f64) -> bool {
    a == b || (a.is_nan() && b.is_nan())
}

fn same_pressures(a: &[Pressure], b: &[Pressure]) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(x, y)| same_number(x.in_mpa(), y.in_mpa()))
}

impl PartialEq for OldAndNew {
    fn eq(&self, other: &Self) -> bool {
        self.pulled == other.pulled
            && same_pressures(&self.old, &other.old)
            && same_pressures(&self.new, &other.new)
    }
}

impl Eq for OldAndNew {}

impl PartialEq for Warning {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Replaced {
                    name: a_name,
                    by: a_by,
                    place: a_place,
                    strengths: a_strengths,
                },
                Self::Replaced {
                    name: b_name,
                    by: b_by,
                    place: b_place,
                    strengths: b_strengths,
                },
            ) => {
                a_name == b_name && a_by == b_by && a_place == b_place && a_strengths == b_strengths
            }
            (
                Self::OtherMeltIndex {
                    now: a_now,
                    other: a_other,
                    edition: a_edition,
                    place: a_place,
                },
                Self::OtherMeltIndex {
                    now: b_now,
                    other: b_other,
                    edition: b_edition,
                    place: b_place,
                },
            ) => {
                same_number(*a_now, *b_now)
                    && same_number(*a_other, *b_other)
                    && a_edition == b_edition
                    && a_place == b_place
            }
            (Self::EditionsDiffer(a), Self::EditionsDiffer(b)) => a == b,
            _ => false,
        }
    }
}

impl Eq for Warning {}

impl OldAndNew {
    /// Whether the best bars of the new one took less than the weakest of the old one
    fn is_weaker(&self) -> bool {
        if self.old.is_empty() || self.new.is_empty() {
            return false;
        }
        if in_mpa(&self.old)
            .chain(in_mpa(&self.new))
            .any(|x| !x.is_finite())
        {
            return false;
        }
        let new = in_mpa(&self.new).fold(f64::NEG_INFINITY, f64::max);
        in_mpa(&self.old).all(|old| new < old)
    }

    /// The same the other way round
    fn is_stronger(&self) -> bool {
        if self.old.is_empty() || self.new.is_empty() {
            return false;
        }
        if in_mpa(&self.old)
            .chain(in_mpa(&self.new))
            .any(|x| !x.is_finite())
        {
            return false;
        }
        let new = in_mpa(&self.new).fold(f64::INFINITY, f64::min);
        in_mpa(&self.old).all(|old| new > old)
    }
}

fn in_mpa(all: &[Pressure]) -> impl Iterator<Item = f64> {
    all.iter().map(|p| p.in_mpa())
}

impl fmt::Display for OldAndNew {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let list = |all: &[Pressure]| {
            let all: Vec<String> = in_mpa(all).map(|mpa| format!("{mpa:.1}")).collect();
            all.join(" or ")
        };
        let pulled = match &self.pulled {
            Pulled::InLayers(_) => "along the layers",
            Pulled::AcrossLayers => "across the layers",
            Pulled::NotSaid => "in a direction that nobody says",
        };
        write!(
            f,
            "{pulled} {} MPa in place of {}",
            list(&self.new),
            list(&self.old)
        )
    }
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Replaced {
                name,
                by,
                place,
                strengths,
            } => {
                write!(
                    f,
                    "only for spools with the name {name}. Its maker replaces it by {by}, which is another recipe"
                )?;
                let is_weaker = strengths.iter().any(OldAndNew::is_weaker);
                if is_weaker && !strengths.iter().any(OldAndNew::is_stronger) {
                    f.write_str(" and weaker")?;
                }
                for (one, before) in strengths
                    .iter()
                    .zip([": "].into_iter().chain(std::iter::repeat(", ")))
                {
                    write!(f, "{before}{one}")?;
                }
                write!(f, " ({place})")
            }
            Self::OtherMeltIndex {
                now,
                other,
                edition,
                place,
            } => write!(
                f,
                "the melt index is {now} g/10 min now and {other} in {edition}, with the same strengths and no reason given. So it is not sure that they were measured again ({place})"
            ),
            Self::EditionsDiffer(differ) => {
                let differ: Vec<String> = differ.iter().map(ToString::to_string).collect();
                write!(
                    f,
                    "editions of the data sheet give the same results and contradict each other on how the bars were printed, so this counts as not said: {}",
                    differ.join("; ")
                )
            }
        }
    }
}
