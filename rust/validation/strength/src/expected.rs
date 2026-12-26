//! What the reference says about a case, and its file

use crate::Trouble;
use crate::bench::hash;
use crate::case::{Case, Question};
use crate::field::{AWAY, Found, Peak};
use crate::tensor::Felt;
use crate::words::{Words, digits, rows, short};

/// A number of the reference, and how much it still changed with the last finer mesh
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sure {
    /// The number itself
    pub value: f64,
    /// How much it changed
    pub off: f64,
}

impl Sure {
    fn between(now: f64, before: f64) -> Self {
        Self {
            value: now,
            off: (now - before).abs(),
        }
    }
    /// The least that it may be
    pub fn low(self) -> f64 {
        self.value - self.off
    }
    /// The most that it may be
    pub fn high(self) -> f64 {
        self.value + self.off
    }
    fn words(self) -> String {
        format!("{} {}", digits(self.value, 5), digits(self.off, 2))
    }
    fn read(row: &mut Words) -> Result<Self, Trouble> {
        Ok(Self {
            value: row.number()?,
            off: row.number()?,
        })
    }
}

/// The largest numbers outside of a distance from sharp lines. The names are those of `Felt`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    /// The distance, in mm
    pub away: f64,
    /// The pull along the layers
    pub along: Sure,
    /// The push along them
    pub along_push: Sure,
    /// The pull across them
    pub across: Sure,
    /// The push across them
    pub across_push: Sure,
    /// The slide between them
    pub slide: Sure,
}

impl Ring {
    fn between(away: f64, now: Felt, before: Felt) -> Self {
        Self {
            away,
            along: Sure::between(now.along, before.along),
            along_push: Sure::between(now.along_push, before.along_push),
            across: Sure::between(now.across, before.across),
            across_push: Sure::between(now.across_push, before.across_push),
            slide: Sure::between(now.slide, before.slide),
        }
    }
    fn words(&self) -> String {
        format!(
            "{} along {} push {} across {} push {} slide {}",
            short(self.away),
            self.along.words(),
            self.along_push.words(),
            self.across.words(),
            self.across_push.words(),
            self.slide.words()
        )
    }
    fn read(row: &mut Words) -> Result<Self, Trouble> {
        let away = row.number()?;
        let mut next = |word: &str| {
            row.want(word)?;
            Sure::read(row)
        };
        Ok(Self {
            away,
            along: next("along")?,
            along_push: next("push")?,
            across: next("across")?,
            across_push: next("push")?,
            slide: next("slide")?,
        })
    }
}

/// A `Fitted` with how much it still changed
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SureFit {
    /// Whether near places count more
    pub is_near: bool,
    /// By the largest of von Mises, pull and push
    pub whole: Sure,
    /// By what takes layers apart
    pub between: Sure,
}

/// All that the reference says about a case. It belongs to one file and one text, by their digest
#[derive(Clone, Debug, PartialEq)]
pub struct Expected {
    /// Of the part and the text
    pub digest: String,
    /// Points of each mesh, the coarsest first
    pub points: Vec<usize>,
    /// How much the first load has to be multiplied to answer an `opens`. 1 otherwise
    pub times: f64,
    /// How far the place of the first load moves along it, in mm
    pub way: Sure,
    /// How far any place moves
    pub farthest: Sure,
    /// By the strain itself, for each distance of `AWAY` at which the part has points
    pub strain: Vec<Ring>,
    /// By the stress over the stiffness
    pub stress: Vec<Ring>,
    /// By strain, for what lies below the skin. Empty for a solid part
    pub core_strain: Vec<Ring>,
    /// By stress, for what lies below the skin
    pub core_stress: Vec<Ring>,
    /// Strain and stress of a part with roundings before its sharp twin made them milder. `None` for one without a twin. A
    /// file never has it
    pub at_surface: Option<[Vec<Ring>; 2]>,
    /// The largest stress across the layers over the stiffness, 0.25 mm beside inner edges. `None` for a part without them,
    /// or when nobody looked
    pub beside_inner: Option<Sure>,
    /// By planes through the stress around each place. Empty for a part with a core
    pub fits: Vec<SureFit>,
}

/// A digest of the surface and of all that the text says, but not of its comments
pub fn digest(stl: &[u8], case: &Case) -> String {
    hash(&[stl, case.words().as_bytes()].concat(), 16)
}

impl Expected {
    /// From the last two of some meshes, the coarsest first
    pub fn from_runs(runs: &[Found], case: &Case, digest: String) -> Result<Self, Trouble> {
        let [.., before, last] = runs else {
            let why = "one mesh alone does not say how good it is";
            return Err(Trouble::Contradiction(why.into()));
        };
        // with a given way it is the strain for each mm that has to stand still
        let (times, earlier) = match case.question {
            Question::Carries => (1.0, 1.0),
            Question::Opens(_) if last.way.is_nan() || last.way <= 0.0 => {
                let why = "the first load moves its place against itself";
                return Err(Trouble::Contradiction(why.into()));
            }
            Question::Opens(by) => (by / last.way, by / before.way),
        };
        let way = |now: f64, then: f64| Sure::between(now * times, then * times);
        let rings = |now: &[Peak], then: &[Peak], pick: fn(&Peak) -> Felt| {
            let both = AWAY
                .iter()
                .zip(now)
                .zip(then)
                .filter(|((_, a), b)| a.points.min(b.points) > 0);
            both.map(|((away, a), b)| {
                Ring::between(*away, pick(a).times(times), pick(b).times(earlier))
            })
            .collect()
        };
        let fits = last.fits.iter().zip(&before.fits).map(|(a, b)| SureFit {
            is_near: a.is_near,
            whole: Sure::between(a.whole * times, b.whole * earlier),
            between: Sure::between(a.between * times, b.between * earlier),
        });
        Ok(Self {
            digest,
            points: runs.iter().map(|run| run.points).collect(),
            times,
            way: way(last.way, before.way),
            farthest: way(last.farthest, before.farthest),
            strain: rings(&last.peaks, &before.peaks, |peak| peak.strain),
            stress: rings(&last.peaks, &before.peaks, |peak| peak.stress),
            core_strain: rings(&last.core, &before.core, |peak| peak.strain),
            core_stress: rings(&last.core, &before.core, |peak| peak.stress),
            at_surface: None,
            beside_inner: Self::beside_inner(last, before, (times, earlier)),
            fits: fits.collect(),
        })
    }

    /// The pull beside inner edges, from two meshes and how many times the loads of each count
    pub fn beside_inner(now: &Found, before: &Found, times: (f64, f64)) -> Option<Sure> {
        let (now, before) = (now.beside_inner?, before.beside_inner?);
        Some(Sure::between(now * times.0, before * times.1))
    }

    /// The text of a file with expected answers. Behind each number stands how much it still changed
    pub fn text(&self) -> String {
        let points: Vec<String> = self.points.iter().map(ToString::to_string).collect();
        let mut out = format!(
            "# from gmsh and CalculiX by `strength-judge reference`\ndigest {}\npoints {}\ntimes {}\nway {}\nfarthest {}\n",
            self.digest,
            points.join(" "),
            short(self.times),
            self.way.words(),
            self.farthest.words()
        );
        for (name, rings) in [
            ("strain", &self.strain),
            ("stress", &self.stress),
            ("core-strain", &self.core_strain),
            ("core-stress", &self.core_stress),
        ] {
            rings
                .iter()
                .for_each(|ring| out += &format!("{name} {}\n", ring.words()));
        }
        if let Some(one) = self.beside_inner {
            out += &format!("beside-inner across {}\n", one.words());
        }
        for one in &self.fits {
            let how = if one.is_near { "near" } else { "even" };
            let (whole, between) = (one.whole.words(), one.between.words());
            out += &format!("fitted {how} whole {whole} between {between}\n");
        }
        out
    }

    /// Reads such a file
    pub fn parse(text: &str) -> Result<Self, Trouble> {
        let (mut digest, mut points, mut times, mut way, mut farthest) =
            (None, vec![], None, None, None);
        let (mut strain, mut stress, mut fits) = (vec![], vec![], vec![]);
        let (mut core_strain, mut core_stress) = (vec![], vec![]);
        let mut beside_inner = None;
        for mut row in rows(text) {
            match row.word()? {
                "digest" => digest = Some(row.word()?.to_owned()),
                "points" => {
                    while row.next().is_some() {
                        points.push(row.count()?);
                    }
                }
                "times" => times = Some(row.above("a number")?),
                "way" => way = Some(Sure::read(&mut row)?),
                "farthest" => farthest = Some(Sure::read(&mut row)?),
                "strain" => strain.push(Ring::read(&mut row)?),
                "stress" => stress.push(Ring::read(&mut row)?),
                "core-strain" => core_strain.push(Ring::read(&mut row)?),
                "core-stress" => core_stress.push(Ring::read(&mut row)?),
                "beside-inner" => {
                    row.want("across")?;
                    beside_inner = Some(Sure::read(&mut row)?);
                }
                "fitted" => {
                    let is_near = match row.word()? {
                        "near" => true,
                        "even" => false,
                        _ => return Err(row.wrong("near or even")),
                    };
                    row.want("whole")?;
                    let whole = Sure::read(&mut row)?;
                    row.want("between")?;
                    fits.push(SureFit {
                        is_near,
                        whole,
                        between: Sure::read(&mut row)?,
                    });
                }
                _ => return Err(row.wrong("a line of an expected answer")),
            }
            row.end()?;
        }
        let is_whole = points.len() >= 2
            && !strain.is_empty()
            && strain.len() == stress.len()
            && core_strain.len() == core_stress.len();
        match (digest, times, way, farthest) {
            (Some(digest), Some(times), Some(way), Some(farthest)) if is_whole => Ok(Self {
                digest,
                points,
                times,
                way,
                farthest,
                strain,
                stress,
                core_strain,
                core_stress,
                at_surface: None,
                beside_inner,
                fits,
            }),
            _ => Err(Trouble::Unreadable(
                "an expected answer lacks a line".into(),
            )),
        }
    }
}
