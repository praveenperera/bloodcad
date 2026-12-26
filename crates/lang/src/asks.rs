//! Fits and requirements, followed from the call that makes one to the design that holds them
//!
//! A fit or a requirement does nothing by itself: only a design that has it is checked for it. One that gets lost on the way would
//! give files that look as if it held. The checker refuses a name, a field and a parameter that nobody reads, and it cannot see a
//! list whose elements are only counted. So the machine knows each one that a run makes, and a finished design has all that are
//! about its parts, or the run ends. A name such as `_limit` gives one up, and `_` alone, which names nothing, does not

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::{self, Debug, Write as _};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use feruscad::{
    Design, Direction, FitSide, Length, Name, Part, PartFit, Point3, Requirement, ToleranceStack,
};

use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::{Given, Opaque};
use crate::kinds::{
    AnyCode, Code, Elements, Kind, KindId, Record, Shared, Variant, each, of_element,
};
use crate::machine::{Flow, Machine, Raised};
use crate::place::{Place, Places, alone};
use crate::source::Span;
use crate::types::Type;

#[cfg(test)]
mod tests;

/// The most places that one problem names
const MOST_TOLD: usize = 6;

/// What a fit or a requirement asks about, whatever its limit is. A search asks the same of each shape that it tries, and the design only
/// of the last one, which then stands for the others
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
    Clearance,
    Press,
    RestsOn,
    Seats,
    SlideClearance,
    TurnClearance,
    VolumeAtMost,
    VolumeAtLeast,
    MassAtMost,
    FitsIn,
    ToleranceStack,
    PlayClearance,
    KeepsClear,
    StaysDown,
    SkipsRest,
    Play,
    AssemblyOrder,
    /// A screw or a spring. Two of them in the same parts differ by what they are, where, and which way
    /// they point, as three numbers each
    Placed {
        hardware: Hardware,
        at: [u64; 3],
        way: [u64; 3],
    },
}

/// What sits at a place of some parts
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Hardware {
    Fastener,
    Spring,
}

impl Sort {
    /// Hardware at a point, with the way that a screw goes in or a spring stands up
    pub fn placed(hardware: Hardware, at: Point3, way: Direction) -> Self {
        // a zero below zero is the same place
        let bits = |own: [f64; 3]| own.map(|x| (x + 0.0).to_bits());
        Self::Placed {
            hardware,
            at: bits([at.x, at.y, at.z].map(Length::in_mm)),
            way: bits([way.x(), way.y(), way.z()]),
        }
    }
}

/// A fit or a requirement in a running model. Only a call that says which parts it is about can make one
#[derive(Clone)]
pub struct Asked<T> {
    /// What it asks for
    pub ask: T,
    number: usize,
}

/// A fit or a requirement that a call has made, with the parts that it is about
pub struct About<T> {
    ask: T,
    sort: Sort,
    parts: Vec<Shape>,
}

impl<T> About<T> {
    /// It asks something of these parts
    pub fn new<'p>(ask: T, sort: Sort, parts: impl IntoIterator<Item = &'p Part>) -> Self {
        Self {
            ask,
            sort,
            parts: parts.into_iter().map(Shape::of).collect(),
        }
    }

    /// The same of as many parts as a model has
    pub fn of_all(ask: T, sort: Sort, parts: &[&Part]) -> Self {
        Self {
            ask,
            sort,
            parts: parts.iter().map(|part| Shape::of(part)).collect(),
        }
    }

    /// Hardware that sits in these parts
    pub fn placed(ask: T, sort: Sort, parts: &[&Part]) -> Self {
        Self {
            ask,
            sort,
            parts: parts.iter().map(|part| Shape::of(part)).collect(),
        }
    }
}

/// Either of them
enum Ask {
    Fit(PartFit),
    Requirement(Requirement),
}

impl From<PartFit> for Ask {
    fn from(own: PartFit) -> Self {
        Self::Fit(own)
    }
}

impl From<Requirement> for Ask {
    fn from(own: Requirement) -> Self {
        Self::Requirement(own)
    }
}

impl Ask {
    /// Which one it is, and the parameter of `design` that takes it
    fn words(&self, sort: Sort) -> (String, &'static str) {
        match self {
            Self::Fit(own) => {
                let [first, second] = own.sides().map(FitSide::item);
                (
                    format!("the fit between `{first}` and `{second}`"),
                    "fits: [..]",
                )
            }
            Self::Requirement(own) => (
                match (own.stack(), own.part()) {
                    (Some(stack), _) => format!("the tolerance stack {}", stack.name()),
                    (None, Some(part)) => format!("the requirement on `{part}`"),
                    (None, None) if sort == Sort::PlayClearance => "the clearance with play".into(),
                    (None, None) if sort == Sort::AssemblyOrder => "the assembly order".into(),
                    (None, None) if matches!(sort, Sort::Placed { .. }) => {
                        "the requirement on several parts".into()
                    }
                    (None, None) => "the requirement on a motion".into(),
                },
                "requirements: [..]",
            ),
        }
    }
}

impl KindId {
    /// Whether values of this kind ask something of a part
    pub fn is_ask(self) -> bool {
        matches!(self, Self::PartFit | Self::Requirement)
    }
}

impl<T: Clone + Into<Ask> + 'static> Given for About<T>
where
    Asked<T>: Opaque,
{
    type Held = <Asked<T> as Opaque>::Kept;

    fn ty() -> Type {
        <Asked<T> as Given>::ty()
    }

    fn to_held(self, machine: &mut Machine, span: Span) -> Flow<Self::Held> {
        // the list of all of them grows like one of the model
        machine.elements(1, span)?;
        let number = machine.asks.0.len();
        machine.asks.0.push(Made {
            ask: self.ask.clone().into(),
            sort: self.sort,
            parts: self.parts,
            span,
            given_up: false,
        });
        let asked = Asked {
            ask: self.ask,
            number,
        };
        Ok(asked.keep())
    }
}

/// A part by its name and its solids
///
/// A model that searches for a size makes many parts with one name, and asks something of each. Only the solids tell which of them
/// the design has. Their digest stands for them, so that a search does not keep all its parts
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Shape {
    name: Name,
    solids: u64,
}

impl Shape {
    fn of(part: &Part) -> Self {
        // always the same one, unlike the hasher of a map
        let mut hasher = DefaultHasher::new();
        for body in part.bodies() {
            let solid = body.solid().kernel();
            hasher.write_usize(solid.points().len());
            for point in solid.points() {
                // a zero below zero is the same place
                [point.x, point.y, point.z]
                    .iter()
                    .for_each(|x| hasher.write_u64((x + 0.0).to_bits()));
            }
            for corner in solid.corners() {
                corner.hash(&mut hasher);
            }
        }
        Self {
            name: part.name().clone(),
            solids: hasher.finish(),
        }
    }
}

/// What a run knows of a fit or a requirement that it made
struct Made {
    ask: Ask,
    sort: Sort,
    parts: Vec<Shape>,
    span: Span,
    given_up: bool,
}

impl Made {
    /// What it is about, whatever its limit is and whatever shape the parts had
    fn about(&self) -> (Sort, Option<&Name>, Vec<&Name>) {
        let mut names: Vec<&Name> = self.parts.iter().map(|part| &part.name).collect();
        // which one lies on the other, goes in first, or moves matters, and a gap is the same from both sides
        if !matches!(
            self.sort,
            Sort::RestsOn
                | Sort::ToleranceStack
                | Sort::AssemblyOrder
                | Sort::SlideClearance
                | Sort::TurnClearance
        ) {
            names.sort();
        }
        // several stacks can be about the same parts, and their names tell them apart
        let stack = match &self.ask {
            Ask::Requirement(own) => own.stack().map(ToleranceStack::name),
            Ask::Fit(_) => None,
        };
        (self.sort, stack, names)
    }
}

/// All fits and requirements that a run made
#[derive(Default)]
pub struct Asks(Vec<Made>);

/// The fits or the requirements of a design, to find an equal one without a look at all of them
struct Known<'d, T>(HashMap<u64, Vec<&'d T>>);

/// Something that asks about parts with a name
trait OfParts: Debug + PartialEq {
    /// Their names, in the order that matters to it
    fn names(&self) -> impl Iterator<Item = &Name>;
}

impl OfParts for PartFit {
    fn names(&self) -> impl Iterator<Item = &Name> {
        self.parts().into_iter()
    }
}

impl OfParts for Requirement {
    fn names(&self) -> impl Iterator<Item = &Name> {
        self.part().into_iter()
    }
}

impl<'d, T: OfParts> Known<'d, T> {
    fn new(all: &'d [T], pace: &mut Pace<'_>) -> Flow<Self> {
        let mut known: HashMap<u64, Vec<&T>> = HashMap::with_capacity(all.len());
        for own in all {
            pace.one()?;
            let same = known.entry(Self::key(own)).or_default();
            if !Self::is_in(same, own, pace)? {
                same.push(own);
            }
        }
        Ok(Self(known))
    }

    fn has(&self, own: &T, pace: &mut Pace<'_>) -> Flow<bool> {
        let same = self.0.get(&Self::key(own));
        same.map_or(Ok(false), |all| Self::is_in(all, own, pace))
    }

    fn is_in(all: &[&T], own: &T, pace: &mut Pace<'_>) -> Flow<bool> {
        for one in all {
            pace.one()?;
            if *one == own {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// The same number for two that are equal, and hardly ever for others
    ///
    /// The SDK does not say what is in them other than by their text. Its minus signs stay out, as a zero below zero equals zero.
    /// So the names go in once more, as those can differ in a `-` alone
    fn key(own: &T) -> u64 {
        struct Letters(DefaultHasher);
        impl fmt::Write for Letters {
            fn write_str(&mut self, text: &str) -> fmt::Result {
                text.bytes()
                    .filter(|letter| *letter != b'-')
                    .for_each(|letter| self.0.write_u8(letter));
                Ok(())
            }
        }
        let mut letters = Letters(DefaultHasher::new());
        own.names().for_each(|name| name.hash(&mut letters.0));
        write!(letters, "{own:?}").expect("a number takes all letters");
        letters.0.finish()
    }
}

/// Looks at the time and the memory of a run from time to time, in work behind its last step
struct Pace<'m> {
    machine: &'m mut Machine,
    /// The place that is told if there is too little of them
    span: Span,
    done: usize,
}

impl Pace<'_> {
    /// Goes on by one of many short pieces of work
    fn one(&mut self) -> Flow<()> {
        self.done += 1;
        // reading the clock costs more than a piece
        if self.done.is_multiple_of(1024) {
            self.machine.look(self.span)?;
        }
        Ok(())
    }
}

impl Asks {
    /// How many there are
    pub fn count(&self) -> usize {
        self.0.len()
    }

    /// Forgets all but the first ones. Nobody may have the others any more
    pub fn keep_first(&mut self, count: usize) {
        self.0.truncate(count);
    }

    /// The problem of the design that `build` returns, if it lacks some of them though it has the parts that they are about. They are
    /// compared with all that they ask for, so a loose limit in the design does not stand for a strict one that got lost. One about an
    /// earlier shape of a part may only stay behind if the design has one of its sort, as after a search over sizes
    ///
    /// `build` is the place of the function, for a run whose time ends in here
    pub fn lost(
        &self,
        design: &Design,
        machine: &mut Machine,
        build: Span,
    ) -> Flow<Option<Diagnostic>> {
        let mut pace = Pace {
            machine,
            span: build,
            done: 0,
        };
        let fits = Known::new(design.fits(), &mut pace)?;
        let requirements = Known::new(design.requirements(), &mut pace)?;
        let mut lacking = Vec::new();
        let mut asked = HashSet::new();
        for own in &self.0 {
            pace.one()?;
            let is_there = match &own.ask {
                Ask::Fit(own) => fits.has(own, &mut pace)?,
                Ask::Requirement(own) => requirements.has(own, &mut pace)?,
            };
            if is_there {
                asked.insert(own.about());
            } else if !own.given_up {
                lacking.push(own);
            }
        }
        if lacking.is_empty() {
            return Ok(None);
        }
        let mut parts: BTreeSet<Shape> = BTreeSet::new();
        for part in design.parts() {
            // one with many points takes a while
            pace.machine.look(build)?;
            parts.insert(Shape::of(part));
        }
        let names: HashSet<&Name> = design.parts().iter().map(Part::name).collect();
        // a call in a loop is one place, and one that makes many parts has many of them
        let mut told: BTreeSet<(Span, String)> = BTreeSet::new();
        let mut lost: Vec<(Span, String, &str, bool)> = Vec::new();
        for own in lacking {
            pace.one()?;
            let is_earlier = !own.parts.iter().all(|part| parts.contains(part));
            let is_there = own.parts.iter().all(|part| names.contains(&part.name));
            if is_earlier && (!is_there || asked.contains(&own.about())) {
                continue;
            }
            let (what, place) = own.ask.words(own.sort);
            if told.insert((own.span, what.clone())) {
                lost.push((own.span, what, place, is_earlier));
            }
        }
        let Some((span, what, place, is_earlier)) = lost.first() else {
            return Ok(None);
        };
        let (whose, cure) = if *is_earlier {
            (
                ", which was made for an earlier shape",
                format!(
                    "finish the part first, ask for it then, and hand it on with `design(.., {place})`"
                ),
            )
        } else {
            (
                "",
                format!(
                    "hand it on to that design with `design(.., {place})`, as one that the model tried before does not count"
                ),
            )
        };
        let mut problem = Diagnostic::new(
            ErrorCode::LostRequirement,
            *span,
            format!("the design that `build` returns lacks {what}{whose}, so nothing would check it"),
        )
        .mismatch("a design that has it", "a design without it")
        .hint(format!(
            "{cure}. A name such as `_limit` says that it does not have to hold, which `_` alone does not"
        ));
        for (span, what, ..) in &lost[1..lost.len().min(MOST_TOLD)] {
            problem = problem.note(*span, format!("{what} is missing too"));
        }
        if let Some((span, ..)) = lost.get(MOST_TOLD) {
            let more = lost.len() - MOST_TOLD;
            problem = problem.note(*span, format!("and {more} more from here on"));
        }
        Ok(Some(problem))
    }
}

/// The same value under this name of a variable, a parameter or a field, which may be one such as `_limit`. Then a failure in it does not
/// matter, and what it asks for does not have to hold any more. `_` alone is no name and says nothing: another line may take the same value
pub fn given_up(name: &str, ty: &Type, code: AnyCode, span: Span) -> AnyCode {
    let is_meant = name.starts_with('_') && name != "_";
    if !is_meant || ty.must_use().is_none() {
        return code;
    }
    let ty = ty.clone();
    each!(code, code => Kind::any(Code::new(move |machine| {
        let value = code.run(machine)?;
        give_up(&ty, &alone(value.clone()), machine, span)?;
        Ok(value)
    })))
}

/// Looks for asks and failures in the only value of a record, by its type
fn give_up(ty: &Type, held: &Record, machine: &mut Machine, span: Span) -> Flow<()> {
    fn of<K: Kind>(held: &Record) -> Flow<K> {
        Place::only(K::ID).read(held)
    }
    if ty.must_use().is_none() {
        return Ok(());
    }
    match ty {
        Type::Tuple(parts) => give_up_fields(parts.iter(), &of(held)?, machine, span),
        Type::Struct(record) => {
            let types = record.fields.iter().map(|(_, ty)| ty);
            give_up_fields(types, &of(held)?, machine, span)
        }
        Type::Enum(choice) => {
            let value: Variant = of(held)?;
            let types = choice.cases[value.tag].fields.iter().map(|(_, ty)| ty);
            give_up_fields(types, &value.fields, machine, span)
        }
        Type::Option(inner) => {
            let value: Variant = of(held)?;
            if value.tag == Variant::SOME {
                give_up(inner, &value.fields, machine, span)?;
            }
            Ok(())
        }
        Type::Result(inner) => {
            let value: Variant = of(held)?;
            if value.tag == Variant::OK {
                return give_up(inner, &value.fields, machine, span);
            }
            value.only::<Raised>()?.mark_answered();
            Ok(())
        }
        // each element of a list of lists lies in a record of its own
        Type::List(element) if element.kind().is_list() => {
            let list: Elements<Record> = of(held)?;
            for inner in list.read(machine, span)? {
                give_up(element, inner, machine, span)?;
            }
            Ok(())
        }
        Type::List(element) => of_element!(element.kind(), E => {
            let list: Elements<E> = of(held)?;
            for value in list.read(machine, span)? {
                give_up(element, &alone(value.clone()), machine, span)?;
            }
            Ok(())
        }),
        Type::Geometry(KindId::PartFit) => {
            let own: Shared<Asked<PartFit>> = of(held)?;
            machine.asks.0[own.number].given_up = true;
            Ok(())
        }
        Type::Geometry(KindId::Requirement) => {
            let own: Shared<Asked<Requirement>> = of(held)?;
            machine.asks.0[own.number].given_up = true;
            Ok(())
        }
        _ => Ok(()),
    }
}

fn give_up_fields<'t>(
    types: impl Iterator<Item = &'t Type> + Clone,
    fields: &Record,
    machine: &mut Machine,
    span: Span,
) -> Flow<()> {
    let (_, places) = Places::of_fields(types.clone());
    for (ty, place) in types.zip(places) {
        if ty.must_use().is_none() {
            continue;
        }
        give_up(ty, &place.alone(fields)?, machine, span)?;
    }
    Ok(())
}
