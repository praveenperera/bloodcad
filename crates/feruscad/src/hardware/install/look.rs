//! Measures the parts around a screw along straight lines from its axis

use std::sync::Arc;

use feruscad_kernel::{self as kernel, Interference, V2, V3, v3};
use feruscad_units::Length;

use super::{FastenerInstall, Medium};
use crate::fault::{Fault, FaultCode, Result};
use crate::hardware::HexNut;
use crate::hardware::fastener::FastenerKind;
use crate::hardware::lines::{Lines, Stretch, way, ways};
use crate::name::Name;
use crate::part::Part;
use crate::place::Plane;
use crate::report::{Answer, AnswerKey, Basis, Detail, HardwareAsk, Limits, Subject, Verdict};
use crate::require::GAP_WITHIN;
use crate::text::tidy;

/// How far a head may stand out and still count as flush, in mm. A printer cannot do better
const FLUSH: f64 = 0.05;

/// The least material around a screw, in mm: four lines of a nozzle of 0.4 mm
const LEAST_WALL: f64 = 1.6;

/// How many ways around the axis are measured
const AROUND: usize = 48;

/// How many heights of a stretch are measured
const HEIGHTS: usize = 12;

/// How far from the end of a stretch the first height lies, in mm, as edges are often broken there
const INSET: f64 = 0.5;

/// Just below or above a face, in mm
const SKIN: f64 = 0.05;

/// How many ways around the axis are measured for a nut, which can turn until its corners have room
const AROUND_NUT: usize = 240;

/// The least radius that lets the core of a screw through, in pitches below that of its thread. The
/// core of an external ISO thread lies at 0.613, and the crests of a thread in the hole at 0.541
const CORE: f64 = 0.65;

/// How much of the side of a countersunk head may lie off its countersink and still count as lying
/// on it, as a share of the depth of the head. It tells 90 degrees from 82 and 100 at any size
const OFF_CONE: f64 = 0.03;

/// The share of the face under a head or a nut that has to be there
const LEAST_SEAT: f64 = 0.5;

/// A verdict with what came of a look, before it is known which question it is to
struct Found {
    is_right: bool,
    evidence: Finding,
    at: Option<V3>,
    text: String,
}

enum Finding {
    Qualitative,
    AtLeast { measured: f64, least: f64 },
    AtMost { measured: f64, most: f64 },
}

impl Found {
    fn says(is_right: bool, text: String) -> Self {
        Self {
            is_right,
            evidence: Finding::Qualitative,
            at: None,
            text,
        }
    }

    /// Something that is measured to about 0.02 mm, which facets of curves take up
    fn least(measured: f64, least: f64, text: String) -> Self {
        Self {
            evidence: Finding::AtLeast { measured, least },
            ..Self::says(measured >= least - GAP_WITHIN, text)
        }
    }

    fn at(self, at: V3) -> Self {
        Self {
            at: Some(at),
            ..self
        }
    }
}

/// A part of the design around the screw
struct Around<'a> {
    name: &'a Name,
    solid: Arc<kernel::Solid>,
    lines: Lines,
    /// Where it has material close to the hole, from below to above. A thin lid has a short one, and a
    /// hollow part has one for each of its walls
    layers: Vec<Stretch>,
}

impl Around<'_> {
    /// What of its layers lies between two heights, less what is thinner than a skin
    fn layers_in(&self, low: f64, high: f64) -> Vec<Stretch> {
        let own = self.layers.iter().filter_map(|own| own.within(low, high));
        own.filter(|own| own.length() > SKIN).collect()
    }
}

/// The thinnest material at some heights
#[derive(Clone, Copy)]
struct Thin {
    size: f64,
    least: f64,
    at: V3,
}

impl Thin {
    /// How far it is above its limit
    fn spare(self) -> f64 {
        self.size - self.least
    }
}

/// Everything about one screw in its own frame: the axis is z, the head is up, and it is measured
/// from zero
struct Look<'a> {
    install: &'a FastenerInstall,
    /// Every part that is there while the screw goes in
    parts: Vec<Around<'a>>,
    /// The rows of the parts that the screw holds together, from its head to its thread
    stack: Stack,
    frame: kernel::Plane,
    /// The radius of the thread
    screw: f64,
    /// The radius of the head
    head: f64,
    /// The radius of a recess without a gap, which is that of the socket around the head of a bolt
    recess: f64,
    /// The top of the head, and where its shank starts
    top: f64,
    neck: f64,
    /// Where the screw ends
    tip: f64,
    pitch: f64,
    is_cone: bool,
}

struct Stack {
    first: usize,
    middle: Vec<usize>,
    last: usize,
}

impl Stack {
    fn bind(names: &[Name], parts: &[Around<'_>]) -> Result<Self> {
        let row = |name: &Name| {
            parts
                .iter()
                .position(|part| part.name == name)
                .ok_or_else(|| {
                    Fault::new(
                        FaultCode::UnknownPart,
                        name.as_str(),
                        "the screw needs this part",
                    )
                })
        };
        let Some((head, rest)) = names.split_first() else {
            return Err(Fault::new(
                FaultCode::BadOptions,
                "screw",
                "no part under its head",
            ));
        };
        let first = row(head)?;
        let (middle, last) = match rest.split_last() {
            Some((last, middle)) => (middle.iter().map(row).collect::<Result<_>>()?, row(last)?),
            None => (Vec::new(), first),
        };
        Ok(Self {
            first,
            middle,
            last,
        })
    }
}

/// The answers of a screw to all questions about it
pub(super) fn answers(install: &FastenerInstall, parts: &[Part]) -> Vec<Answer> {
    let in_time = || kernel::check_budget().map_err(|e| Fault::of_shape("check of a screw", e));
    let look = match in_time().and_then(|()| Look::new(install, parts)) {
        Ok(look) => look,
        Err(fault) => return unknown(install, &fault),
    };
    let mut out = Vec::new();
    let mut add = |ask: HardwareAsk, found: Found| {
        out.push(answer(install, &look.frame, Some(ask), found));
    };
    add(HardwareAsk::Head, look.head());
    if let Some(found) = look.hole() {
        add(HardwareAsk::Hole, found);
    }
    add(HardwareAsk::Thread, look.thread());
    add(HardwareAsk::Tip, look.end());
    add(HardwareAsk::Wall, look.wall());
    add(HardwareAsk::Floor, look.floor());
    out.push(match look.tool() {
        Ok(found) => answer(install, &look.frame, None, found),
        Err(fault) => unclear(install, None, &fault),
    });
    out
}

impl FastenerInstall {
    pub(crate) fn keys(&self) -> Vec<AnswerKey> {
        [
            HardwareAsk::Head,
            HardwareAsk::Hole,
            HardwareAsk::Thread,
            HardwareAsk::Tip,
            HardwareAsk::Wall,
            HardwareAsk::Floor,
        ]
        .into_iter()
        .map(Some)
        .chain([None])
        .map(|ask| key(self, ask))
        .collect()
    }
}

fn named(install: &FastenerInstall, ask: Option<HardwareAsk>) -> Answer {
    let key = key(install, ask);
    let answer = Answer::new(key.subject, Verdict::NotClear, String::new());
    key.apply(answer)
}

fn key(install: &FastenerInstall, ask: Option<HardwareAsk>) -> AnswerKey {
    let (subject, parts) = match ask {
        Some(_) => (Subject::Fastener, install.stack.clone()),
        None => (Subject::ToolAccess, vec![install.stack[0].clone()]),
    };
    AnswerKey {
        subject,
        parts,
        detail: Some(Detail::Placed {
            at: install.at,
            way: install.into,
            ask,
        }),
    }
}

fn answer(
    install: &FastenerInstall,
    frame: &kernel::Plane,
    ask: Option<HardwareAsk>,
    found: Found,
) -> Answer {
    let length = |x: f64| Length::mm(tidy((x * 1e4).round() / 1e4)).into();
    let own = found.at.unwrap_or(v3(0.0, 0.0, 0.0));
    let place = kernel::Affine::onto(*frame).point(own);
    let assumption = match ask {
        Some(HardwareAsk::Wall | HardwareAsk::Floor) => {
            format!("measured along {AROUND} ways around the axis, so a gap between them is not seen")
        }
        Some(_) => "the screw is as large as its standard allows, and sits where the design says".into(),
        None => "the tool goes straight to the head. Nothing is said about its handle, or about how the screw itself gets there".into(),
    };
    let (measured, limits) = match found.evidence {
        Finding::Qualitative => (None, None),
        Finding::AtLeast { measured, least } => {
            (Some(length(measured)), Some(Limits::AtLeast(length(least))))
        }
        Finding::AtMost { measured, most } => {
            (Some(length(measured)), Some(Limits::AtMost(length(most))))
        }
    };
    Answer {
        verdict: if found.is_right {
            Verdict::Holds(Basis::Sampled)
        } else {
            Verdict::Fails(Basis::Sampled)
        },
        measured,
        limits,
        place: Some(place.into()),
        text: format!("{}. The screw is {}", found.text, install.fastener),
        assumptions: vec![assumption],
        ..named(install, ask)
    }
}

fn unclear(install: &FastenerInstall, ask: Option<HardwareAsk>, fault: &Fault) -> Answer {
    Answer {
        text: fault.to_string(),
        ..named(install, ask)
    }
}

/// The answers when nothing can be measured
fn unknown(install: &FastenerInstall, fault: &Fault) -> Vec<Answer> {
    let asks = [HardwareAsk::Head, HardwareAsk::Thread, HardwareAsk::Wall];
    let asks = asks.into_iter().map(Some).chain([None]);
    asks.map(|ask| unclear(install, ask, fault)).collect()
}

/// A length for a person to read
fn mm(x: f64) -> Length {
    Length::mm(tidy((x * 100.0).round() / 100.0))
}

/// Heights from one end to the other, off both ends
fn heights(
    Stretch {
        from: low,
        to: high,
    }: Stretch,
) -> impl Iterator<Item = f64> {
    let inset = INSET.min((high - low) / 10.0);
    let (low, high) = (low + inset, high - inset);
    (0..HEIGHTS).map(move |k| low + (high - low) * k as f64 / (HEIGHTS - 1) as f64)
}

/// The material that starts a hole's wall: the first one outward
fn wall_of(lines: &Lines, way: V2, height: f64) -> Option<Stretch> {
    lines.outward(way, height).first().copied()
}

/// Where a part has material on circles around the axis, from below to above. Pieces that overlap are
/// one, such as the ridges of a thread with the material behind them
fn layers_at(lines: &Lines, radii: impl Iterator<Item = f64>) -> Vec<Stretch> {
    let mut all: Vec<Stretch> = radii
        .flat_map(|radius| ways(AROUND / 2).map(move |way| way * radius))
        .flat_map(|at| lines.upright(at))
        .collect();
    all.sort_by(|a, b| a.from.total_cmp(&b.from));
    let mut layers: Vec<Stretch> = Vec::new();
    for own in all {
        match layers.last_mut() {
            Some(last) if own.from <= last.to => last.to = last.to.max(own.to),
            _ => layers.push(own),
        }
    }
    layers
}

/// The layers of a part around its hole. A hole that is wider than usual has them farther out
fn layers_of(lines: &Lines, near: f64, far: f64) -> Vec<Stretch> {
    // limit the pitch on both sides of the usual hole so thin walls enter the sample
    let radii = |from: f64, to: f64| {
        let steps = ((to - from) / 0.25).ceil().max(1.0) as u32;
        (1..=steps).map(move |k| from + (to - from) * f64::from(k) / f64::from(steps))
    };
    let close = layers_at(lines, std::iter::once(0.0).chain(radii(0.0, near)));
    let wider = radii(near, far);
    std::iter::once(close)
        .chain(wider.map(|radius| layers_at(lines, std::iter::once(radius))))
        .find(|own| !own.is_empty())
        .unwrap_or_default()
}

/// The narrowest place around the axis at some heights of a part
fn narrowest_of(lines: &Lines, layers: &[Stretch]) -> Option<(f64, V3)> {
    let mut found: Option<(f64, V3)> = None;
    for height in layers.iter().copied().flat_map(heights) {
        for way in ways(AROUND) {
            if let Some(wall) = wall_of(lines, way, height)
                && found.is_none_or(|(least, _)| wall.from < least)
            {
                found = Some((wall.from, beside(way, wall.from, height)));
            }
        }
    }
    found
}

impl<'a> Look<'a> {
    fn new(install: &'a FastenerInstall, parts: &'a [Part]) -> Result<Self> {
        let screw = install.fastener;
        let frame = Plane::facing(install.at, -install.into)?.0;
        let head = screw.head();
        let radius = head.diameter.in_mm() / 2.0;
        let recess = screw.recess(Length::ZERO)?.in_mm() / 2.0;
        let is_cone = screw.kind() == FastenerKind::Countersunk;
        let (top, tip) = (screw.head_top().in_mm(), -screw.length().in_mm());
        let neck = -screw.head_depth().in_mm();
        let thread = screw.size().diameter().in_mm() / 2.0;
        let pitch = screw.size().pitch().in_mm();
        // everything around the rim of a recess
        let far = recess + 2.0 * radius;
        let past = match install.medium {
            Medium::Nut { nut, grip } => (grip + nut.height()).in_mm(),
            Medium::HeatSetInsert { insert, grip } => (grip + insert.length()).in_mm(),
            Medium::Plastic | Medium::Metal => 0.0,
        };
        let mut around = Vec::new();
        for part in parts {
            if install.without.contains(part.name()) {
                continue;
            }
            let solid = part.placed_whole()?;
            let mut high = top + 1.0;
            if is_cone && *part.name() == install.stack[0] {
                // the head may lie deep below its face, where the mouth of the countersink is
                let up = |p: &V3| (*p - frame.origin()).dot(frame.normal().vector());
                high = solid.points().iter().map(up).fold(high, f64::max);
            }
            let lines = Lines::new(&solid, frame, [tip.min(-past) - 1.0, high], far);
            let layers = if install.stack.contains(part.name()) {
                layers_of(&lines, near_of(thread, pitch), far)
            } else {
                Vec::new()
            };
            around.push(Around {
                name: part.name(),
                solid,
                lines,
                layers,
            });
        }
        let stack = Stack::bind(&install.stack, &around)?;
        Ok(Self {
            install,
            stack,
            frame,
            screw: thread,
            head: radius,
            recess,
            top,
            neck,
            tip,
            pitch,
            is_cone,
            parts: around,
        })
    }

    fn under_head(&self) -> &Around<'a> {
        &self.parts[self.stack.first]
    }

    fn last(&self) -> &Around<'a> {
        &self.parts[self.stack.last]
    }

    /// The parts that the screw clamps, and that its thread must not hold on to
    fn clamped(&self) -> impl Iterator<Item = &Around<'a>> {
        (self.stack.first != self.stack.last)
            .then_some(self.under_head())
            .into_iter()
            .chain(self.stack.middle.iter().map(|&row| &self.parts[row]))
    }

    /// The least material around the screw
    fn least_wall(&self) -> f64 {
        self.install.rules.wall.map_or(LEAST_WALL, Length::in_mm)
    }

    /// How far off the axis the wall of a hole for the shank or the thread may start
    fn near(&self) -> f64 {
        near_of(self.screw, self.pitch)
    }

    /// How far off the axis the wall of a recess may start. Beyond it is something beside the head
    fn recess_reach(&self) -> f64 {
        self.recess + self.head
    }

    /// The narrowest place around the axis between two heights, over all parts that are there
    fn narrowest(&self, low: f64, high: f64) -> Option<(f64, V3, &'a Name)> {
        let zone = [Stretch {
            from: low,
            to: high,
        }];
        let all = self.parts.iter().filter_map(|part| {
            let (radius, at) = narrowest_of(&part.lines, &zone)?;
            Some((radius, at, part.name))
        });
        all.min_by(|a, b| a.0.total_cmp(&b.0))
    }

    /// How much of a flat ring around the axis has material right below or above a height
    fn seat(&self, lines: &Lines, ring: [f64; 2], height: f64) -> f64 {
        let shares = [0.3, 0.6, 0.9];
        let carries = |share: f64, way: V2| {
            let at = way * (ring[0] + (ring[1] - ring[0]) * share);
            lines.upright(at).iter().any(|own| own.holds(height))
        };
        let places = shares
            .into_iter()
            .flat_map(|share| ways(AROUND).map(move |way| (share, way)));
        let count = places.filter(|&(share, way)| carries(share, way)).count();
        count as f64 / (shares.len() * AROUND) as f64
    }

    fn head(&self) -> Found {
        if self.is_cone {
            self.cone()
        } else {
            self.flat_head()
        }
    }

    /// A head with a flat face below it
    fn flat_head(&self) -> Found {
        let part = self.under_head();
        let seat = self.seat(&part.lines, [self.screw, self.head], -SKIN);
        if seat < LEAST_SEAT {
            let share = (seat * 100.0).round();
            return Found::says(
                false,
                format!(
                    "only {share}% of its head has a face of {} below it to rest on",
                    part.name
                ),
            );
        }
        let wide = 2.0 * self.head;
        if let Some((narrow, at, name)) = self.narrowest(0.0, self.top)
            && narrow < self.head - GAP_WITHIN
        {
            let text = format!(
                "the head is {} wide, and {name} leaves less room for it. Make the counterbore wider",
                mm(wide)
            );
            return Found::least(2.0 * narrow, wide, text).at(at);
        }
        let Some((rim, at)) = self.rim(&part.lines) else {
            let text = format!(
                "the head rests on a face of {} and stands {} above it",
                part.name,
                mm(self.top)
            );
            return Found::says(true, text);
        };
        let out = self.top - rim;
        if out <= FLUSH {
            let text = "deep counterbore, so the head does not stand out".into();
            return Found {
                is_right: true,
                ..Found::least(rim, self.top, text).at(at)
            };
        }
        let text = format!(
            "deep counterbore, so the head stands {} out of {}",
            mm(out),
            part.name
        );
        if self.install.rules.may_stand_out {
            return Found::says(true, format!("{} {text}, as it may", mm(rim))).at(at);
        }
        Found {
            is_right: false,
            ..Found::least(rim, self.top, text).at(at)
        }
    }

    /// The lowest rim of a recess around the head, in height above its foot. None when the head lies
    /// on a face with no walls around it
    fn rim(&self, lines: &Lines) -> Option<(f64, V3)> {
        let mut found: Option<(f64, V3)> = None;
        let mut count = 0;
        for way in ways(AROUND) {
            let Some(wall) = wall_of(lines, way, SKIN).filter(|own| own.from < self.recess_reach())
            else {
                continue;
            };
            let off = wall.from + SKIN.min(wall.length() / 2.0);
            let stretches = lines.upright(way * off);
            let Some(high) = stretches.iter().find(|own| own.holds(SKIN)) else {
                continue;
            };
            count += 1;
            if found.is_none_or(|(least, _)| high.to < least) {
                found = Some((high.to, beside(way, off, high.to)));
            }
        }
        // a wall on one side only is something beside the head
        found.filter(|_| 4 * count >= 3 * AROUND)
    }

    /// A head that is a cone of 90 degrees
    fn cone(&self) -> Found {
        let part = self.under_head();
        let deep = -self.neck;
        let samples = 64;
        let step = deep / f64::from(samples);
        let levels = || (0..samples).map(|k| -step * (f64::from(k) + 0.5));
        // only the seat can let the head stand out. Other parts must clear the cone as placed
        for other in self.parts.iter().filter(|own| own.name != part.name) {
            for height in levels() {
                let radius = self.head + height;
                for way in ways(AROUND) {
                    if let Some(wall) = wall_of(&other.lines, way, height)
                        && wall.from < radius - GAP_WITHIN
                    {
                        let text = format!(
                            "{} leaves less room for the countersunk head. Make room for the cone there",
                            other.name
                        );
                        return Found::least(2.0 * wall.from, 2.0 * radius, text)
                            .at(beside(way, wall.from, height));
                    }
                }
            }
        }
        // how far the cone has to rise to have room at a place, which is negative where it has some
        let rise = |way: V2, height: f64| {
            let wall = wall_of(&part.lines, way, height)?;
            Some(self.head + height - wall.from)
        };
        let mut highest: Option<(f64, V2, f64)> = None;
        let mut near = Vec::new();
        for way in ways(AROUND) {
            for height in levels() {
                if let Some(up) = rise(way, height) {
                    near.push(up);
                    if highest.is_none_or(|(most, ..)| up > most) {
                        highest = Some((up, way, height));
                    }
                }
            }
        }
        let gone = || {
            let text = format!(
                "{} has no countersink below its head, which goes into the part",
                part.name
            );
            Found::says(false, text)
        };
        let Some((mut up, way, mut height)) = highest else {
            return gone();
        };
        // closer to the edge that the cone rests on
        for part in 1..=8 {
            let finer = step / f64::from(1 << part);
            for next in [height - finer, height + finer] {
                if next < 0.0
                    && next > -deep
                    && let Some(own) = rise(way, next).filter(|own| *own > up)
                {
                    (up, height) = (own, next);
                }
            }
        }
        let at = beside(way, self.head + height - up, height);
        if up < -0.5 {
            let text = format!(
                "the head sinks {} deeper into {} than the design has it. Make the countersink {} wide where the head has its top",
                mm(-up),
                part.name,
                mm(2.0 * self.head)
            );
            return Found::says(false, text).at(at);
        }
        let Some(face) = self.face(&part.lines) else {
            return gone();
        };
        let out = up - face;
        let mouth = ways(AROUND)
            .filter_map(|way| wall_of(&part.lines, way, face - 0.01))
            .map(|own| own.from)
            .min_by(f64::total_cmp);
        let mouth = mouth.map_or(String::new(), |own| {
            format!(
                " and {} at the mouth of the countersink in {}",
                mm(2.0 * own),
                part.name
            )
        });
        let sizes = format!("with {} across the head{mouth}", mm(2.0 * self.head));
        let is_flush = out <= FLUSH;
        if !is_flush && !self.install.rules.may_stand_out {
            let text = format!("is how far the head stands out, {sizes}. Make that deeper");
            return Found {
                evidence: Finding::AtMost {
                    measured: out,
                    most: FLUSH,
                },
                ..Found::says(false, text).at(at)
            };
        }
        // a cone with another angle touches along an edge only
        let rows = f64::from(samples) * AROUND as f64;
        let is_on = |own: &&f64| up - **own <= OFF_CONE * deep;
        let touching = near.iter().filter(is_on).count() as f64 / rows;
        if touching < 0.35 {
            let text = format!(
                "the countersink in {} does not lie on the sides of the head, {sizes}. For ISO 10642 it has 90 degrees",
                part.name
            );
            return Found::says(false, text).at(at);
        }
        let text = if is_flush {
            format!("the head lies flush or lower, {sizes}")
        } else {
            format!("the head stands {} out, as it may, {sizes}", mm(out))
        };
        Found::says(true, text).at(at)
    }

    /// The lowest place of the face around a countersunk head
    fn face(&self, lines: &Lines) -> Option<f64> {
        let mut lowest: Option<f64> = None;
        for way in ways(AROUND) {
            // the wall of a deeper seat goes straight up from the edge of the head
            let stretches = lines.upright(way * (self.head + 0.2));
            let top = stretches
                .iter()
                .filter(|own| own.from < self.neck / 2.0)
                .map(|own| own.to)
                .fold(f64::NEG_INFINITY, f64::max);
            if top > f64::NEG_INFINITY {
                lowest = Some(lowest.map_or(top, |own| own.min(top)));
            }
        }
        lowest
    }

    /// Whether the screw goes freely through all parts that it clamps
    fn hole(&self) -> Option<Found> {
        let mut worst: Option<(f64, V3, &Name)> = None;
        let through = self
            .clamped()
            .map(|part| (part, part.layers_in(self.tip, self.neck)));
        let last = self.last();
        // the last part is also clamped ahead of the nut or a recessed insert
        let behind = match self.install.medium {
            Medium::Nut { grip, .. } if -grip.in_mm() < self.neck => {
                Some((last, last.layers_in(-grip.in_mm(), self.neck)))
            }
            Medium::HeatSetInsert { grip, .. } => {
                let layers = last.layers_in(-grip.in_mm(), self.neck);
                (!layers.is_empty()).then_some((last, layers))
            }
            _ => None,
        };
        for (part, mut layers) in through.chain(behind) {
            // a lid that is no thicker than a countersunk head has only the wall around that
            if layers.is_empty() && self.is_cone && part.name == self.under_head().name {
                layers = part.layers_in(self.neck, self.top);
            }
            let Some((radius, at)) = narrowest_of(&part.lines, &layers) else {
                let text = format!("the screw does not go through {}", part.name);
                return Some(Found::says(false, text));
            };
            if worst.is_none_or(|(least, ..)| radius < least) {
                worst = Some((radius, at, part.name));
            }
        }
        let (radius, at, name) = worst?;
        let wide = 2.0 * self.screw;
        let text = if radius >= self.screw - GAP_WITHIN / 2.0 {
            format!("is the narrowest hole that it clamps through, in {name}")
        } else {
            format!(
                "is the hole in {name}, so the thread holds on to it and does not clamp. Make it a clearance hole"
            )
        };
        Some(Found::least(2.0 * radius, wide, text).at(at))
    }

    /// Where the thread of the screw is, from the tip up
    fn threaded(&self) -> [f64; 2] {
        let high = self.tip + self.install.fastener.thread_length().in_mm();
        [self.tip, high.min(self.neck)]
    }

    fn thread(&self) -> Found {
        match self.install.medium {
            Medium::Plastic => self.cut_thread(1.5, "in plastic"),
            Medium::Metal => self.cut_thread(1.0, "in metal"),
            Medium::HeatSetInsert { insert, grip } => {
                let high = -grip.in_mm();
                let low = high - insert.length().in_mm();
                self.in_insert([low, high], insert)
            }
            Medium::Nut { nut, grip } => {
                let high = -grip.in_mm();
                let low = high - nut.height().in_mm();
                self.in_nut([low, high], nut)
            }
        }
    }

    /// The thread that a hole in the last part has or gets
    fn cut_thread(&self, times: f64, what: &str) -> Found {
        let part = self.last();
        let least = self
            .install
            .rules
            .engagement
            .map_or(times * 2.0 * self.screw, Length::in_mm);
        let [low, high] = self.threaded();
        let floor = self.end_of_hole().map_or(low, |(end, ..)| end.max(low));
        // the core of the screw has to go in before its thread can hold
        let core = self.screw - CORE * self.pitch;
        if let Some((narrow, at)) = narrowest_of(&part.lines, &part.layers_in(floor, high))
            && narrow < core - GAP_WITHIN
        {
            let text = format!(
                "is the narrowest place of the hole {what} in {}, which the core of the screw does not get through. Make it a hole of {}",
                part.name,
                self.install.fastener.size().thread_hole()
            );
            return Found::least(2.0 * narrow, 2.0 * core, text).at(at);
        }
        // a little inside of the crests, where a hole for this thread has material
        let radius = self.screw - 0.2 * self.pitch;
        let mut whole = 0.0;
        for way in ways(AROUND) {
            let mut held: Vec<Stretch> = Vec::new();
            for own in part.lines.upright(way * radius) {
                let Some(own) = own.within(floor, high) else {
                    continue;
                };
                // the grooves of a thread that is there already count along
                match held.last_mut() {
                    Some(last) if own.from - last.to < 1.05 * self.pitch => last.to = own.to,
                    _ => held.push(own),
                }
            }
            whole += held.iter().map(|own| own.length()).sum::<f64>();
        }
        let engaged = whole / AROUND as f64;
        let text = if engaged >= least - GAP_WITHIN {
            format!("of thread hold {what} in {}", part.name)
        } else {
            format!(
                "of thread hold {what} in {}. Take a longer screw or a deeper hole of {}",
                part.name,
                self.install.fastener.size().thread_hole()
            )
        };
        Found::least(engaged, least, text).at(v3(0.0, 0.0, (floor + high) / 2.0))
    }

    /// How much of the thread lies between two heights
    fn overlap(&self, [low, high]: [f64; 2]) -> f64 {
        let [from, to] = self.threaded();
        let own = Stretch { from, to }.within(low, high);
        own.map_or(0.0, Stretch::length)
    }

    fn in_insert(&self, zone: [f64; 2], insert: crate::hardware::HeatSetInsert) -> Found {
        let part = self.last();
        let [low, high] = zone;
        let middle = v3(0.0, 0.0, (low + high) / 2.0);
        let (outer, hole) = (
            insert.diameter().in_mm() / 2.0,
            insert.hole_diameter().in_mm() / 2.0,
        );
        // the widest and the narrowest place of the hole
        let (mut wide, mut narrow) = (0.0_f64, f64::INFINITY);
        for height in heights(Stretch {
            from: low,
            to: high,
        }) {
            for way in ways(AROUND) {
                let from = wall_of(&part.lines, way, height).map_or(f64::INFINITY, |own| own.from);
                (wide, narrow) = (wide.max(from), narrow.min(from));
            }
        }
        let right = insert.hole_diameter();
        if wide > outer - 0.1 {
            return Found::says(
                false,
                format!(
                    "the insert finds nothing to hold on to in {}. It needs a hole of {right}, {} deep",
                    part.name,
                    insert.length()
                ),
            )
            .at(middle);
        }
        if narrow < hole - 0.2 {
            return Found::says(
                false,
                format!(
                    "the hole for the insert in {} is only {} wide or ends too early. It needs one of {right}, {} deep",
                    part.name,
                    mm(2.0 * narrow),
                    insert.length()
                ),
            )
            .at(middle);
        }
        let least = self
            .install
            .rules
            .engagement
            .map_or(high - low, Length::in_mm);
        let engaged = self.overlap(zone);
        let text = format!(
            "of thread hold in the insert in {}, which is {} long",
            part.name,
            insert.length()
        );
        Found::least(engaged, least, text).at(middle)
    }

    /// The size of the largest nut that has room between two heights when it may turn, as a share of
    /// the size of this one, with the part and the place that keep it from being larger
    fn nut_room(&self, zone: Stretch, flat: f64) -> Option<(f64, V3, &'a Name)> {
        // a nut stands with a corner on the way at 0 degrees, and is the same after 60
        let reach = |degrees: f64| {
            let (_, cos) = kernel::trig::sin_cos_degrees(degrees.rem_euclid(60.0) - 30.0);
            flat / cos
        };
        let step = 360.0 / AROUND_NUT as f64;
        let mut walls = Vec::new();
        for k in 0..AROUND_NUT {
            let degrees = step * (k as f64 + 0.37);
            let own = way(degrees);
            let all = self.parts.iter().flat_map(|part| {
                heights(zone).filter_map(move |height| {
                    let wall = wall_of(&part.lines, own, height)?;
                    Some((wall.from, beside(own, wall.from, height), part.name))
                })
            });
            if let Some(nearest) = all.min_by(|a, b| a.0.total_cmp(&b.0)) {
                walls.push((degrees, nearest));
            }
        }
        // half a degree moves a corner by less than what a facet takes
        let turns = (0..120).map(|k| f64::from(k) / 2.0);
        let rooms = turns.filter_map(|turn| {
            let shares = walls
                .iter()
                .map(|&(degrees, (radius, at, name))| (radius / reach(degrees - turn), at, name));
            shares.min_by(|a, b| a.0.total_cmp(&b.0))
        });
        rooms.max_by(|a, b| a.0.total_cmp(&b.0))
    }

    fn in_nut(&self, zone: [f64; 2], nut: HexNut) -> Found {
        let part = self.last();
        let [low, high] = zone;
        let middle = v3(0.0, 0.0, (low + high) / 2.0);
        let flat = nut.across_flats().in_mm() / 2.0;
        if let Some((radius, at, name)) = self.narrowest(low, high)
            && radius < flat - GAP_WITHIN
        {
            let text = format!(
                "is all the room that {name} leaves for the nut across its flats. Make its pocket wider"
            );
            return Found::least(2.0 * radius, 2.0 * flat, text).at(at);
        }
        let corners = nut.sharp_corners().in_mm();
        if let Some((share, at, name)) = self.nut_room(
            Stretch {
                from: low,
                to: high,
            },
            flat,
        ) && share * corners < corners - 2.0 * GAP_WITHIN
        {
            let text = format!(
                "is all the room that {name} leaves for the nut across its corners, however it turns. Make its pocket a hexagon, or wider"
            );
            return Found::least(share * corners, corners, text).at(at);
        }
        let seat = self.seat(&part.lines, [self.screw, flat], high + SKIN);
        if seat < LEAST_SEAT {
            let share = (seat * 100.0).round();
            let text = format!(
                "only {share}% of the nut has a face of {} to pull on",
                part.name
            );
            return Found::says(false, text).at(v3(0.0, 0.0, high));
        }
        let least = self
            .install
            .rules
            .engagement
            .map_or(high - low, Length::in_mm);
        let text = format!(
            "of thread hold in the nut, which is {} high",
            mm(high - low)
        );
        Found::least(self.overlap(zone), least, text).at(middle)
    }

    /// The first material on the axis below the head, with its part and how thick it is there
    fn end_of_hole(&self) -> Option<(f64, f64, &'a Name)> {
        let mut found: Option<(f64, f64, &Name)> = None;
        for part in &self.parts {
            let below = part.lines.upright(kernel::v2(0.0, 0.0));
            let first = below
                .iter()
                .rev()
                .find_map(|own| own.within(f64::NEG_INFINITY, self.neck));
            if let Some(own) = first
                && found.is_none_or(|(highest, ..)| own.to > highest)
            {
                found = Some((own.to, own.length(), part.name));
            }
        }
        found
    }

    /// The highest material beside the axis below the head, including beyond the required tip room
    fn jam(&self) -> Option<(f64, V3, &'a Name)> {
        // a tip is sloped, so it is a little thinner than the core
        let core = self.screw - CORE * self.pitch;
        let mut found: Option<(f64, V3, &Name)> = None;
        for part in &self.parts {
            for radius in [0.4 * core, 0.8 * core] {
                for way in ways(AROUND / 4) {
                    let all = part.lines.upright(way * radius);
                    let own = all
                        .iter()
                        .rev()
                        .filter_map(|own| own.within(f64::NEG_INFINITY, self.neck))
                        .find(|own| own.from < self.tip || own.length() > SKIN);
                    if let Some(own) = own
                        && found.is_none_or(|(highest, ..)| own.to > highest)
                    {
                        found = Some((own.to, beside(way, radius, own.to), part.name));
                    }
                }
            }
        }
        found
    }

    /// Whether the hole goes on behind the tip of the screw
    fn end(&self) -> Found {
        let rules = &self.install.rules;
        let least = rules.tip_room.map_or(self.pitch, Length::in_mm);
        let mut end = self
            .end_of_hole()
            .map(|(end, _, name)| (end, v3(0.0, 0.0, end), name));
        if let Some((height, at, name)) = self.jam()
            && end.is_none_or(|(end, ..)| height > end)
        {
            if height > self.tip {
                let text = format!(
                    "are left between its tip and {name}, so it stops before it clamps. The hole gets too narrow for the screw {} below where the screw is measured from. Make it wider there, or take a shorter screw",
                    mm(-height)
                );
                return Found::least(self.tip - height, least, text).at(at);
            }
            end = Some((height, at, name));
        }
        match end {
            None => Found::says(true, "nothing is in the way of its tip".into()),
            Some((end, at, name)) => {
                let left = self.tip - end;
                let text = if left >= least - GAP_WITHIN {
                    format!("are left between its tip and {name}")
                } else {
                    format!(
                        "are left between its tip and {name}, so it stops before it clamps. The hole ends {} below where the screw is measured from. Make it deeper, or take a shorter screw",
                        mm(-end)
                    )
                };
                Found::least(left, least, text).at(at)
            }
        }
    }

    /// The thinnest material around the axis at some heights of a part, outward from a radius. `most`
    /// is how far off the axis the wall of the hole may start
    fn thinnest(
        &self,
        lines: &Lines,
        layers: &[Stretch],
        [radius, most]: [f64; 2],
        least: f64,
    ) -> Option<Thin> {
        let size = |way: V2, height: f64| {
            let wall = wall_of(lines, way, height).filter(|own| own.from <= most)?;
            Some(wall.to - wall.from.max(radius))
        };
        let step = 360.0 / AROUND as f64;
        let mut found: Option<(f64, f64, f64)> = None;
        for height in layers.iter().copied().flat_map(heights) {
            for k in 0..AROUND {
                let degrees = step * (k as f64 + 0.37);
                if let Some(own) = size(way(degrees), height)
                    && found.is_none_or(|(least, ..)| own < least)
                {
                    found = Some((own, degrees, height));
                }
            }
        }
        let (mut thin, mut degrees, height) = found?;
        for part in 1..=6 {
            let finer = step / f64::from(1 << part);
            for next in [degrees - finer, degrees + finer] {
                if let Some(own) = size(way(next), height).filter(|own| *own < thin) {
                    (thin, degrees) = (own, next);
                }
            }
        }
        Some(Thin {
            size: thin,
            least,
            at: beside(way(degrees), radius.max(self.screw), height),
        })
    }

    /// A side where the hole of a thread is open along more than half of its depth, as a place without
    /// material. `most` is how far off the axis its wall may start
    fn opening(&self, lines: &Lines, layers: &[Stretch], most: f64, least: f64) -> Option<Thin> {
        // how much of the depth is open on each side, and how much there is in all
        let mut open = [0.0; AROUND];
        let mut last = None;
        let mut whole = 0.0;
        let shares = layers.iter().flat_map(|&own| {
            heights(own).map(move |height| (height, own.length() / HEIGHTS as f64))
        });
        for (height, share) in shares {
            let has_wall = |way| wall_of(lines, way, height).is_some_and(|own| own.from <= most);
            let missing: Vec<usize> = (0..AROUND)
                .zip(ways(AROUND))
                .filter_map(|(k, way)| (!has_wall(way)).then_some(k))
                .collect();
            // above the part there is no wall on any side
            if missing.len() > 3 * AROUND / 4 {
                continue;
            }
            whole += share;
            last = Some(height);
            missing.into_iter().for_each(|k| open[k] += share);
        }
        let widest = (0..AROUND).max_by(|a, b| open[*a].total_cmp(&open[*b]))?;
        let way = ways(AROUND).nth(widest)?;
        (2.0 * open[widest] > whole).then_some(Thin {
            size: 0.0,
            least,
            at: beside(way, self.screw, last?),
        })
    }

    /// The material around the recess, the shank and the thread
    fn wall(&self) -> Found {
        let least = self.least_wall();
        let near = self.near();
        let mut worst: Option<(Thin, &Name, &str)> = None;
        let mut add = |found: Option<Thin>, name: &'a Name, what: &'static str| {
            if let Some(own) = found
                && worst.is_none_or(|(thin, ..)| own.spare() < thin.spare())
            {
                worst = Some((own, name, what));
            }
        };
        let part = self.under_head();
        if self.is_cone {
            let zone = Stretch {
                from: self.neck,
                to: 0.0,
            };
            let found = self.thinnest(&part.lines, &[zone], [0.0, self.head + 0.5], least);
            add(found, part.name, "countersink");
        } else if let Some((rim, _)) = self.rim(&part.lines) {
            let zone = Stretch {
                from: 0.0,
                to: rim.min(self.top),
            };
            let found = self.thinnest(&part.lines, &[zone], [0.0, self.recess_reach()], least);
            add(found, part.name, "counterbore");
        }
        let end = self
            .end_of_hole()
            .map_or(self.tip, |(end, ..)| end.max(self.tip));
        for part in self.clamped() {
            let layers = part.layers_in(end, self.neck);
            let found = self.thinnest(&part.lines, &layers, [0.0, near], least);
            add(found, part.name, "hole");
        }
        let last = self.last();
        match self.install.medium {
            Medium::Plastic | Medium::Metal => {
                let layers = last.layers_in(end, self.neck);
                let found = self.thinnest(&last.lines, &layers, [0.0, near], least);
                add(found, last.name, "thread");
                add(
                    self.opening(&last.lines, &layers, near, least),
                    last.name,
                    "thread",
                );
            }
            Medium::HeatSetInsert { insert, grip } => {
                let own = self.install.rules.wall.unwrap_or_else(|| insert.wall());
                let high = -grip.in_mm();
                let zone = Stretch {
                    from: high - insert.length().in_mm(),
                    to: high,
                };
                let outer = insert.diameter().in_mm() / 2.0;
                let found = self.thinnest(&last.lines, &[zone], [outer, outer], own.in_mm());
                add(found, last.name, "insert");
                let layers = last.layers_in(high, self.neck);
                let found = self.thinnest(&last.lines, &layers, [0.0, near], least);
                add(found, last.name, "hole");
            }
            // the nut pulls on the face below it, and its pocket carries nothing
            Medium::Nut { grip, .. } => {
                let layers = last.layers_in(end.max(-grip.in_mm()), self.neck);
                let found = self.thinnest(&last.lines, &layers, [0.0, near], least);
                add(found, last.name, "hole");
            }
        }
        match worst {
            None => Found::says(false, "nothing is around the screw".into()),
            Some((thin, name, what)) => {
                let text = format!("of material around the {what} in {name}");
                Found::least(thin.size.max(0.0), thin.least, text).at(thin.at)
            }
        }
    }

    /// The material under the head, and below a hole that does not go through
    fn floor(&self) -> Found {
        let least = self.least_wall();
        let part = self.under_head();
        let middle = f64::midpoint(self.screw, self.head);
        // how far off the axis the head rests, with the height there. A cone goes deepest at the edge of
        // the hole, where the least is left below it
        let seats: Vec<(f64, f64)> = if self.is_cone {
            let inner = self.screw + 0.2;
            let radii = (0..HEIGHTS).map(|k| k as f64 / (HEIGHTS - 1) as f64);
            let radii = radii.map(|share| inner + (middle - inner) * share);
            radii.map(|radius| (radius, radius - self.head)).collect()
        } else {
            vec![(middle, 0.0)]
        };
        let mut worst: Option<(Thin, String)> = None;
        for way in ways(AROUND) {
            for &(radius, seat) in &seats {
                let stretches = part.lines.upright(way * radius);
                // what lies far below the head does not carry it, such as the floor of a wider hole
                let carries = |own: &&Stretch| own.from < seat - SKIN && own.to > seat - INSET;
                let Some(own) = stretches.iter().rev().find(carries) else {
                    continue;
                };
                let size = own.to.min(seat) - own.from;
                if worst.as_ref().is_none_or(|(thin, _)| size < thin.size) {
                    let at = beside(way, radius, own.from);
                    worst = Some((
                        Thin { size, least, at },
                        format!("of {} under its head", part.name),
                    ));
                }
            }
        }
        let last = self.last();
        if let Some((end, size, name)) = self.end_of_hole()
            && name == last.name
            && self.is_closed_at(end)
        {
            let at = v3(0.0, 0.0, end);
            let own = Thin { size, least, at };
            if worst.as_ref().is_none_or(|(thin, _)| size < thin.size) {
                worst = Some((own, format!("of {name} below its hole")));
            }
        }
        match worst {
            None => Found::says(false, format!("nothing of {} is under its head", part.name)),
            Some((thin, text)) => Found::least(thin.size, least, text).at(thin.at),
        }
    }

    /// Whether the hole in the last part ends in what is on the axis at this height, with its walls all
    /// around right above it. Else the hole goes through, and that is another wall somewhere below
    fn is_closed_at(&self, end: f64) -> bool {
        let widest = match self.install.medium {
            Medium::Plastic | Medium::Metal => 0.0,
            Medium::HeatSetInsert { insert, .. } => insert.diameter().in_mm() / 2.0,
            Medium::Nut { nut, .. } => nut.sharp_corners().in_mm() / 2.0,
        };
        let reach = self.near().max(widest + 1.0);
        let lines = &self.last().lines;
        let has_wall = |way: &V2| {
            let mut radii = (1..=HEIGHTS).map(|k| reach * k as f64 / HEIGHTS as f64);
            radii.any(|radius| {
                let stretches = lines.upright(*way * radius);
                stretches.iter().any(|own| own.holds(end + SKIN))
            })
        };
        2 * ways(AROUND).filter(has_wall).count() >= AROUND
    }

    /// Whether the tool gets to the head past all parts
    fn tool(&self) -> Result<Found> {
        let install = self.install;
        let tool = install.tool();
        let room = install.tool_room()?;
        let access = install.rules.access.in_mm();
        let wide = install.fastener.tool_diameter(tool)?;
        let mut blocked: Vec<(f64, V3, &Name)> = Vec::new();
        for part in &self.parts {
            let shared = match room.0.interference(&part.solid, 0.0) {
                Ok(Interference::Clear(_) | Interference::Tight(_)) => continue,
                Ok(Interference::Touching(at)) => vec![at],
                Ok(Interference::Unknown(_)) => {
                    let reason = "nobody can tell whether it is in the way of the tool";
                    let name = part.name.as_str();
                    return Err(Fault::new(FaultCode::Unclear, name, reason));
                }
                Ok(Interference::Overlapping(_)) => match room.0.intersect(&part.solid) {
                    Ok(shared) => shared.places().flatten().collect(),
                    Err(_) => vec![
                        room.0
                            .closest_points(&part.solid)
                            .map_or(self.frame.origin(), |own| own.second),
                    ],
                },
                Err(e) => {
                    let name = part.name.as_str();
                    return Err(Fault::new(FaultCode::Unclear, name, e.to_string()));
                }
            };
            let up = |p: V3| (p - self.frame.origin()).dot(self.frame.normal().vector());
            let first = shared
                .into_iter()
                .map(|p| (up(p), p))
                .min_by(|a, b| a.0.total_cmp(&b.0));
            // what begins where the room of the tool ends is not in its way
            if let Some((height, at)) = first
                && height - self.top < access - GAP_WITHIN
            {
                blocked.push((height, at, part.name));
            }
        }
        blocked.sort_by(|a, b| a.0.total_cmp(&b.0));
        let Some(&(height, at, name)) = blocked.first() else {
            let text = format!(
                "the way to its head is free for a tool of {}, up to {} above it",
                mm(wide.in_mm()),
                install.rules.access
            );
            return Ok(Found::says(true, text));
        };
        let others: Vec<&str> = blocked[1..].iter().map(|own| own.2.as_str()).collect();
        let more = if others.is_empty() {
            String::new()
        } else {
            format!(", and then {}", others.join(", "))
        };
        let text = format!(
            "of room above its head, then {name} blocks the tool of {}{more}. Open a way for it, or put {name} on later",
            mm(wide.in_mm())
        );
        let place = self.frame.origin();
        let own = v3(
            (at - place).dot(self.frame.x().vector()),
            (at - place).dot(self.frame.y().vector()),
            height,
        );
        let free = (height - self.top).max(0.0);
        Ok(Found {
            is_right: false,
            ..Found::least(free, access, text).at(own)
        })
    }
}

/// How far off the axis the wall of a hole may start for a thread of this radius and pitch, which is a
/// little more than the coarsest clearance hole of its size has
fn near_of(screw: f64, pitch: f64) -> f64 {
    screw + pitch.max(1.0)
}

/// The place that far from the axis, at a height
fn beside(way: V2, radius: f64, height: f64) -> V3 {
    v3(way.x * radius, way.y * radius, height)
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Direction, Fastener, MetricSize, Point3, Solid};

    #[test]
    fn a_missing_middle_part_leaves_the_whole_stack_unresolved() {
        let solid = Solid::block(mm(10.0), mm(10.0), mm(10.0), Point3::ORIGIN).unwrap();
        let part = |name| Part::new(name, &solid).unwrap();
        let parts = [part("lid"), part("base")];
        let screw = Fastener::new(FastenerKind::SocketHeadCap, MetricSize::M3, mm(16.0)).unwrap();
        let install = FastenerInstall::new(
            screw,
            Point3::ORIGIN,
            -Direction::Z,
            &parts[0],
            &parts[1],
            Medium::Plastic,
        )
        .unwrap()
        .through(&[&part("spacer")])
        .unwrap();
        let found = answers(&install, &parts);
        assert_eq!(found.len(), 4);
        for answer in found {
            assert_eq!(answer.verdict, Verdict::NotClear);
            assert!(answer.text.contains("spacer"));
            assert_eq!((answer.measured, answer.limits), (None, None));
        }
    }
}
