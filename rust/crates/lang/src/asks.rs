//! Fits and requirements, followed from the call that makes one to the design that holds them
//!
//! A fit or a requirement does nothing by itself: only a design that has it is checked for it. One that gets lost on the way would
//! give files that look as if it held. The checker refuses a name, a field and a parameter that nobody reads, and it cannot see a
//! list whose elements are only counted. So the machine knows each one that a run makes, and a finished design has all that are
//! about its parts, or the run ends. A name such as `_limit` gives one up, and `_` alone, which names nothing, does not

use std::collections::{BTreeSet, HashMap};
use std::fmt::{self, Debug, Write as _};
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

use bloodcad::{Design, Name, Part, PartFit, Requirement};

use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::host::{Given, Opaque};
use crate::kinds::{
    AnyCode, Code, Elements, Kind, KindId, Record, Shared, Variant, each, of_element,
};
use crate::machine::{Flow, Machine, Raised, Wanted};
use crate::place::{Place, Places, alone};
use crate::source::Span;
use crate::types::{MustUse, Type};

#[cfg(test)]
mod tests;

/// The most places that one problem names
const MOST_TOLD: usize = 6;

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
    parts: Vec<Shape>,
}

impl<T> About<T> {
    /// It asks something of these parts
    pub fn new<const N: usize>(ask: T, parts: [&Part; N]) -> Self {
        Self {
            ask,
            parts: parts.map(Shape::of).into(),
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
    fn words(&self) -> (String, &'static str) {
        match self {
            Self::Fit(own) => {
                let [first, second] = own.parts();
                (
                    format!("the fit between `{first}` and `{second}`"),
                    "fits: [..]",
                )
            }
            Self::Requirement(own) => (
                format!("the requirement on `{}`", own.part()),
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
    parts: Vec<Shape>,
    span: Span,
    given_up: bool,
}

/// All fits and requirements that a run made
#[derive(Default)]
pub struct Asks(Vec<Made>);

/// The fits or the requirements of a design, to find an equal one without a look at all of them
struct Known<'d, T>(HashMap<u64, Vec<&'d T>>);

impl<'d, T: Debug + PartialEq> Known<'d, T> {
    fn new(all: &'d [T], pace: &mut Pace<'_>) -> Flow<Self> {
        let mut known: HashMap<u64, Vec<&T>> = HashMap::with_capacity(all.len());
        for own in all {
            pace.one()?;
            let same = known.entry(Self::key(own)).or_default();
            if !same.contains(&own) {
                same.push(own);
            }
        }
        Ok(Self(known))
    }

    fn has(&self, own: &T) -> bool {
        let same = self.0.get(&Self::key(own));
        same.is_some_and(|all| all.contains(&own))
    }

    /// The same number for two that are equal, and hardly ever for others
    ///
    /// The SDK does not say what is in them other than by their text. Its minus signs stay out, as a zero below zero equals zero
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
    /// The problem of the design that `build` returns, if it lacks some of them though it has the parts that they are about. They are
    /// compared with all that they ask for, so a loose limit in the design does not stand for a strict one that got lost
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
        for own in &self.0 {
            pace.one()?;
            if own.given_up {
                continue;
            }
            let is_there = match &own.ask {
                Ask::Fit(own) => fits.has(own),
                Ask::Requirement(own) => requirements.has(own),
            };
            if !is_there {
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
        // a call in a loop is one place, and one that makes many parts has many of them
        let mut told: BTreeSet<(Span, String)> = BTreeSet::new();
        let mut lost: Vec<(Span, String, &str)> = Vec::new();
        for own in lacking {
            pace.one()?;
            if !own.parts.iter().all(|part| parts.contains(part)) {
                continue;
            }
            let (what, place) = own.ask.words();
            if told.insert((own.span, what.clone())) {
                lost.push((own.span, what, place));
            }
        }
        let Some((span, what, place)) = lost.first() else {
            return Ok(None);
        };
        let mut problem = Diagnostic::new(
            ErrorCode::LostRequirement,
            *span,
            format!("the design that `build` returns lacks {what}, so nothing would check it"),
        )
        .mismatch("a design that has it", "a design without it")
        .hint(format!(
            "hand it on to that design with `design(.., {place})`, as one that the model tried before does not count. A name such as `_limit` says that it does not have to hold, which `_` alone does not"
        ));
        for (span, what, _) in &lost[1..lost.len().min(MOST_TOLD)] {
            problem = problem.note(*span, format!("{what} is missing too"));
        }
        if let Some((span, ..)) = lost.get(MOST_TOLD) {
            let more = lost.len() - MOST_TOLD;
            problem = problem.note(*span, format!("and {more} more from here on"));
        }
        Ok(Some(problem))
    }
}

/// What a name says that nobody has to use
#[derive(Clone, Copy)]
enum Meant {
    /// A failure to make a value. All that `_` alone says: another line may name the same fit, requirement or check and lose it there
    Failures,
    /// A fit, a requirement and a check such as `ensure` too, as somebody wrote a name such as `_limit` for them
    All,
}

impl Meant {
    /// Whether it says anything of a value of this type
    fn is_about(self, ty: &Type) -> bool {
        match self {
            Self::Failures => ty.holds(MustUse::Failure),
            Self::All => ty.must_use().is_some(),
        }
    }
}

/// The same value under this name of a variable, a parameter or a field, which may begin with `_`. Then a failure in it does not matter,
/// and with more than `_` alone, what it asks for does not have to hold any more
pub fn given_up(name: &str, ty: &Type, code: AnyCode, span: Span) -> AnyCode {
    let meant = match name.strip_prefix('_') {
        None => return code,
        Some("") => Meant::Failures,
        Some(_) => Meant::All,
    };
    if !meant.is_about(ty) {
        return code;
    }
    let ty = ty.clone();
    each!(code, code => Kind::any(Code::new(move |machine| {
        let value = code.run(machine)?;
        give_up(meant, &ty, &alone(value.clone()), machine, span)?;
        Ok(value)
    })))
}

/// Looks for asks and failures in the only value of a record, by its type
fn give_up(meant: Meant, ty: &Type, held: &Record, machine: &mut Machine, span: Span) -> Flow<()> {
    fn of<K: Kind>(held: &Record) -> Flow<K> {
        Place::only(K::ID).read(held)
    }
    if !meant.is_about(ty) {
        return Ok(());
    }
    match ty {
        Type::Tuple(parts) => give_up_fields(meant, parts.iter(), &of(held)?, machine, span),
        Type::Struct(record) => {
            let types = record.fields.iter().map(|(_, ty)| ty);
            give_up_fields(meant, types, &of(held)?, machine, span)
        }
        Type::Enum(choice) => {
            let value: Variant = of(held)?;
            let types = choice.cases[value.tag].fields.iter().map(|(_, ty)| ty);
            give_up_fields(meant, types, &value.fields, machine, span)
        }
        Type::Option(inner) => {
            let value: Variant = of(held)?;
            if value.tag == Variant::SOME {
                give_up(meant, inner, &value.fields, machine, span)?;
            }
            Ok(())
        }
        Type::Result(inner) => {
            let value: Variant = of(held)?;
            if value.tag == Variant::OK {
                return give_up(meant, inner, &value.fields, machine, span);
            }
            match (meant, Wanted::of(inner)) {
                (Meant::Failures, Wanted::Nothing) => {}
                _ => value.only::<Raised>()?.mark_answered(),
            }
            Ok(())
        }
        // each element of a list of lists lies in a record of its own
        Type::List(element) if element.kind().is_list() => {
            let list: Elements<Record> = of(held)?;
            for inner in list.read(machine, span)? {
                give_up(meant, element, inner, machine, span)?;
            }
            Ok(())
        }
        Type::List(element) => of_element!(element.kind(), E => {
            let list: Elements<E> = of(held)?;
            for value in list.read(machine, span)? {
                give_up(meant, element, &alone(value.clone()), machine, span)?;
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
    meant: Meant,
    types: impl Iterator<Item = &'t Type> + Clone,
    fields: &Record,
    machine: &mut Machine,
    span: Span,
) -> Flow<()> {
    let (_, places) = Places::of_fields(types.clone());
    for (ty, place) in types.zip(places) {
        if !meant.is_about(ty) {
            continue;
        }
        give_up(meant, ty, &place.alone(fields)?, machine, span)?;
    }
    Ok(())
}
