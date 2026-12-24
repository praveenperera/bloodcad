//! The holes and shafts of a body in words

use std::cmp::Ordering;

use bloodcad_kernel::{Direction, RoundRow, RoundStep, RowEnd, ShaftFlat, Topology, V3};

use super::Fact;
use super::ends::{Inside, Mouth, Seen, look};
use super::words::{About, Along, At, SAME, Short, Way, pattern};

/// Narrower flat faces on a shaft are left out, in mm
const LEAST_FLAT: f64 = 0.2;

/// Kinds of flats that the line about a shaft has room for
const MOST_FLATS: usize = 4;

/// A hole or a shaft whose axis runs up, so that equal ones look alike
struct Round {
    row: RoundRow,
    seen: Seen,
    flats: Vec<ShaftFlat>,
}

/// A round thing in words, without its place
struct Told {
    kind: &'static str,
    text: String,
    /// Where it opens, or the free end of a shaft
    first: V3,
    /// Its other end
    last: V3,
}

/// Lines about the holes and shafts of a body, with those that are alike in one line
pub(super) fn round_facts(t: &Topology<'_>) -> Vec<Fact> {
    struct Alike {
        round: Round,
        told: Told,
        places: Vec<V3>,
    }
    let mut groups: Vec<Alike> = Vec::new();
    for round in rounds_of(t) {
        let told = round.told();
        let is_own = |g: &&mut Alike| g.told.kind == told.kind && g.told.text == told.text;
        match groups.iter_mut().find(is_own) {
            Some(group) => group.places.push(told.first),
            None => groups.push(Alike {
                places: vec![told.first],
                round,
                told,
            }),
        }
    }
    let fact = |g: Alike| {
        let Alike {
            round,
            told,
            mut places,
        } = g;
        let n = places.len();
        let (kind, text) = (told.kind, &told.text);
        let area = round.row.steps.iter().map(|s| s.length * (s.from + s.to));
        let worth = area.sum::<f64>() * n as f64;
        let text = if n == 1 {
            let (first, last) = (At(told.first), At(told.last));
            let flats = round.flats_told();
            format!("{kind} {text}, from {first} to {last}{flats}")
        } else {
            places.sort_by(before_in_space);
            let places = pattern(&places, round.row.axis.vector());
            format!("{n} {kind}s, each {text}, {places}")
        };
        Fact { text, worth }
    };
    groups.into_iter().map(fact).collect()
}

/// By x, then by y, then by z
fn before_in_space(a: &V3, b: &V3) -> Ordering {
    let gaps = [a.x - b.x, a.y - b.y, a.z - b.z];
    match gaps.into_iter().find(|d| d.abs() > SAME) {
        Some(d) => d.total_cmp(&0.0),
        None => Ordering::Equal,
    }
}

/// The holes and shafts of a solid
fn rounds_of(t: &Topology<'_>) -> Vec<Round> {
    let mut out = Vec::new();
    let features = t.features();
    for row in features.rows() {
        // a small cone alone is a chamfer, or the bottom that a drill leaves
        if row.steps.iter().all(is_chamfer) {
            continue;
        }
        let mut flats = t.flats_along(row);
        let mut row = row.clone();
        if !points_up(row.axis) {
            row = row.turned();
            for flat in &mut flats {
                let long = row.length();
                (flat.from, flat.to) = (long - flat.to, long - flat.from);
            }
        }
        let seen = look(t, &row);
        out.push(Round { row, seen, flats });
    }
    out.sort_by(|a, b| {
        let start = |r: &Round| r.row.at.dot(r.row.axis.vector());
        start(a).total_cmp(&start(b))
    });
    out
}

/// Whether the largest part of a direction is positive
pub(super) fn points_up(d: Direction) -> bool {
    let v = d.vector();
    let most = v.x.abs().max(v.y.abs()).max(v.z.abs());
    let lead = [v.z, v.y, v.x].into_iter().find(|x| x.abs() >= most - 1e-6);
    lead.is_none_or(|x| x > 0.0)
}

/// A small cone at the end of something, which only takes off an edge
fn is_chamfer(s: &RoundStep) -> bool {
    let (wide, narrow) = (s.from.max(s.to), s.from.min(s.to));
    s.from != s.to && s.length <= 0.3 * wide && narrow >= 0.7 * wide
}

impl Round {
    fn told(&self) -> Told {
        let row = &self.row;
        let way = row.axis.vector();
        // a hole counts from where it opens, and a shaft from where it ends
        let back = self.seen.high.points() > self.seen.low.points();
        let ends = [row.at, row.at + way * row.length()];
        let [first, last] = if back { [ends[1], ends[0]] } else { ends };
        let steps = row.steps.iter();
        let widest = steps.fold(0.0_f64, |r, s| r.max(s.from).max(s.to));
        let is_shaft = row.length() >= 2.0 * widest
            || row.steps.iter().any(|s| s.length >= 2.0 * s.from.max(s.to));
        let kind = match (row.hollow, self.seen.inside, row.long) {
            (false, ..) if is_shaft => "shaft",
            (false, ..) => "disc",
            (true, Inside::Core, _) => "round groove",
            (true, _, Some(_)) => "slot",
            (true, _, None) => "hole",
        };
        let ends = if row.hollow {
            let Seen { low, high, .. } = self.seen;
            let (mouth, bottom) = if back { (high, low) } else { (low, high) };
            let ends = ends_told(mouth, bottom, if back { way } else { -way });
            let is_post = self.seen.inside == Inside::Post;
            ends + if is_post {
                ", with something standing in it"
            } else {
                ""
            }
        } else {
            format!("along {}", Along(way))
        };
        let part = if row.around < 0.98 * 360.0 {
            format!(", round for {} of 360 degrees", row.around.round())
        } else {
            String::new()
        };
        let sloped = if row.ends.contains(&RowEnd::Sloped) {
            ", measured on its axis as it ends on a slope"
        } else {
            ""
        };
        Told {
            kind,
            text: format!("{}{sloped}, {ends}{part}", self.widths(back)),
            first,
            last,
        }
    }

    /// The widths of a hole from its mouth, or of a shaft from its free end. `back` turns the order
    /// around
    fn widths(&self, back: bool) -> String {
        let row = if back {
            &self.row.clone().turned()
        } else {
            &self.row
        };
        let last = row.steps.len() - 1;
        let is_kept = |i: usize| i == last || !is_chamfer(&row.steps[i]);
        // the edges that a chamfer takes off
        let from = (0..last).find(|&i| is_kept(i)).unwrap_or(last);
        let to = (from + 1..=last).rfind(|&i| !is_chamfer(&row.steps[i]));
        let to = to.unwrap_or(from);
        let n = to + 1 - from;
        // the ribs of a long screw or a pipe would fill the page
        let most = if n > 8 { 5 } else { n };
        let word = if row.hollow { "deep" } else { "long" };
        let mut out: Vec<String> = Vec::new();
        for (i, s) in row.steps.iter().enumerate().skip(from).take(most) {
            // the bottom that a drill leaves
            if row.hollow && s.to < SAME && n > 1 {
                continue;
            }
            // with a chamfer the only step still has the whole length
            let length = if n == 1 { row.length() } else { s.length };
            let is_uneven = (i == 0 && row.ends[0] == RowEnd::Uneven)
                || (i == last && row.ends[1] == RowEnd::Uneven);
            let up_to = if is_uneven { "up to " } else { "" };
            let (start, end) = (Short(2.0 * s.from), Short(2.0 * s.to));
            let length = format!("{up_to}{}", Short(length));
            out.push(if let Some(long) = row.long {
                let (reach, along) = (Short(long.length), Along(long.along.vector()));
                format!("{start} wide, {reach} long along {along} and {length} deep")
            } else if s.from == s.to {
                format!("{start} wide and {length} {word}")
            } else {
                format!("a cone from {start} to {end} wide and {length} {word}")
            });
        }
        if most < n {
            let radii = || row.steps[from..=to].iter().flat_map(|s| [s.from, s.to]);
            let least = Short(2.0 * radii().fold(f64::INFINITY, f64::min));
            let wide = Short(2.0 * radii().fold(0.0, f64::max));
            let (more, long) = (n - most, Short(row.length()));
            out.push(format!(
                "{more} more steps, all between {least} and {wide} wide, {long} {word} in all"
            ));
        }
        let is_chamfered = n < row.steps.len();
        out.join(", then ") + if is_chamfered { ", chamfered" } else { "" }
    }

    /// The flats of a shaft such as that of a motor, which a hub has to follow
    fn flats_told(&self) -> String {
        // the sides of a square or a hexagon are told at once, and so are the grooves between teeth
        let mut groups: Vec<Vec<&ShaftFlat>> = Vec::new();
        for flat in self.flats.iter().filter(|f| f.width >= LEAST_FLAT) {
            let is_own = |g: &&mut Vec<&ShaftFlat>| {
                let one = g[0];
                let is_as_wide = flat.whole || (one.width - flat.width).abs() < 2.0 * SAME;
                one.is_like(flat) && one.whole == flat.whole && is_as_wide
            };
            match groups.iter_mut().find(is_own) {
                Some(group) => group.push(flat),
                None => groups.push(vec![flat]),
            }
        }
        // a flat across the whole shaft matters most
        groups.sort_by_key(|g| !g[0].whole);
        let shown = groups.iter().take(MOST_FLATS);
        let mut out: String = shown.map(|g| self.flats_alike(g)).collect();
        if groups.len() > MOST_FLATS {
            let more = groups.len() - MOST_FLATS;
            out += &format!(", and with {more} more kinds of flats or grooves");
        }
        out
    }

    fn flats_alike(&self, flats: &[&ShaftFlat]) -> String {
        let place = |along: f64| At(self.row.at + self.row.axis.vector() * along);
        let (one, n) = (flats[0], flats.len());
        let (from, to, off) = (place(one.from), place(one.to), Short(one.off));
        let way = Way(one.toward.vector());
        let toward = match flats {
            [_] => format!("toward {way}"),
            [_, other] => format!("toward {way} and {},", Way(other.toward.vector())),
            _ => format!("one toward {way},"),
        };
        let what = match (one.whole, n) {
            (true, 1) => format!("a flat {off} from its middle"),
            (true, _) => format!("{n} flats {off} from its middle,"),
            // the bottom of a groove for a key ends at a wall before it gets to the round side
            (false, 1) => format!(
                "a groove or step {} wide, whose bottom is {off} from its middle,",
                Short(one.width)
            ),
            (false, _) => format!(
                "{n} grooves or steps {} wide, each with its bottom {off} from its middle,",
                Short(one.width)
            ),
        };
        format!(", with {what} {toward} from {from} to {to}")
    }
}

/// How a hole opens toward `v` and what is at its other end. It is only through when nothing of the
/// body follows
fn ends_told(mouth: Mouth, bottom: Mouth, v: V3) -> String {
    let toward = match mouth {
        Mouth::Shut => return format!("closed at both ends, along {}", Along(v)),
        Mouth::Open { free: Some(d), .. } => format!(
            "open toward {}, where material follows after about {}",
            Way(v),
            About(d)
        ),
        Mouth::Open { free: None, .. } => format!("open toward {}", Way(v)),
    };
    let is_free = matches!(
        mouth,
        Mouth::Open {
            narrow: false,
            free: None
        }
    );
    let behind = match bottom {
        Mouth::Shut => String::new(),
        Mouth::Open { narrow, free } => match (narrow, free) {
            (false, None) if is_free => return format!("through, along {}", Along(v)),
            (false, None) => ", and through".into(),
            (true, None) => ", and a narrower opening goes through its bottom".into(),
            (true, Some(d)) => format!(
                ", and a narrower opening goes on in its bottom for about {}",
                About(d)
            ),
            (false, Some(d)) => format!(", and free for about {} more behind it", About(d)),
        },
    };
    toward + &behind
}
