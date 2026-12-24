//! Where the values of a running model lie
//!
//! The checker gives a [`Place`] out once, and the run writes and reads by it. How many places there are is known before the first
//! value comes, so neither the order of the steps nor a missing one can put a value where another one is read

use std::rc::Rc;

use crate::diagnostic::{Code as ErrorCode, Diagnostic};
use crate::kinds::{AnyCode, Banks, Code, Kind, KindId, Record, each, of_kind};
use crate::machine::{Flow, Machine, halt};
use crate::source::Span;
use crate::types::Type;

/// The place of one value among others
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    kind: KindId,
    at: usize,
}

/// Gives out places, each one once
#[derive(Clone, Debug, Default)]
pub struct Places(Vec<(KindId, usize)>);

impl Places {
    /// A place that no other value has
    pub fn next(&mut self, kind: KindId) -> Place {
        let count = match self.0.iter_mut().find(|(own, _)| *own == kind) {
            Some((_, count)) => count,
            None => {
                self.0.push((kind, 0));
                &mut self.0.last_mut().expect("it was pushed just now").1
            }
        };
        *count += 1;
        Place {
            kind,
            at: *count - 1,
        }
    }

    /// The places for the fields of a record
    pub fn of_fields<'t>(types: impl IntoIterator<Item = &'t Type>) -> (Self, Vec<Place>) {
        let mut places = Self::default();
        let fields = types.into_iter().map(|ty| places.next(ty.kind())).collect();
        (places, fields)
    }

    /// Banks with all places that were given out, and no values
    pub fn empty(&self) -> Banks {
        let mut banks = Banks::default();
        for (kind, count) in &self.0 {
            of_kind!(*kind, K => K::bank_mut(&mut banks).resize_with(*count, || None));
        }
        banks
    }
}

/// Computes a value and puts it at its place
pub type Store = Rc<dyn Fn(&mut Machine, &mut Banks) -> Flow<()>>;

impl Place {
    /// The only place of a record with one field
    pub fn only(kind: KindId) -> Self {
        Self { kind, at: 0 }
    }

    /// The place of a field in a record with fields of these types
    pub fn of_field<'t>(types: impl IntoIterator<Item = &'t Type>, field: usize) -> Option<Self> {
        Places::of_fields(types).1.get(field).copied()
    }

    /// The value that lies here
    pub fn read<K: Kind>(self, banks: &Banks) -> Flow<K> {
        let value = K::bank(banks)
            .get(self.at)
            .filter(|_| K::ID == self.kind)
            .and_then(Option::as_ref);
        value.map_or_else(misplaced, |value| Ok(value.clone()))
    }

    /// The same value in a record with nothing else
    pub fn alone(self, banks: &Banks) -> Flow<Record> {
        of_kind!(self.kind, K => Ok(alone(self.read::<K>(banks)?)))
    }

    /// Puts a value here
    pub fn write<K: Kind>(self, banks: &mut Banks, value: K) -> Flow<()> {
        let place = K::bank_mut(banks)
            .get_mut(self.at)
            .filter(|_| K::ID == self.kind);
        match place {
            Some(place) => {
                *place = Some(value);
                Ok(())
            }
            None => misplaced(),
        }
    }

    /// Takes the value away that lies here, so that nothing reads it once its block has ended
    pub fn clear(self, banks: &mut Banks) {
        of_kind!(self.kind, K => {
            if let Some(place) = K::bank_mut(banks).get_mut(self.at) {
                *place = None;
            }
        });
    }

    /// What computes a value for this place. There is none for a value of another kind
    pub fn store(self, code: AnyCode) -> Option<Store> {
        each!(code, code => {
            (kind_of(&code) == self.kind).then(|| {
                Rc::new(move |machine: &mut Machine, banks: &mut Banks| {
                    let value = code.run(machine)?;
                    self.write(banks, value)
                }) as Store
            })
        })
    }

    /// Reads this field of a record
    pub fn of_record(self, record: Code<Record>) -> AnyCode {
        of_kind!(self.kind, K => K::any(Code::new(move |machine| {
            let record = record.run(machine)?;
            self.read::<K>(&record)
        })))
    }
}

/// Something that a run does without a value, such as giving a variable its value
pub type Step = Rc<dyn Fn(&mut Machine) -> Flow<()>>;

/// Where a variable lies while a model runs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Variable {
    /// Among those of the function that runs
    Local(Place),
    /// Among the inputs and values of the outermost level
    Outermost(Place),
}

impl Variable {
    /// Its value
    pub fn read<K: Kind>(self, machine: &Machine) -> Flow<K> {
        match self {
            Self::Local(place) => place.read(&machine.frame),
            Self::Outermost(place) => place.read(&machine.globals),
        }
    }

    /// Gives it a value
    pub fn write<K: Kind>(self, machine: &mut Machine, value: K) -> Flow<()> {
        match self {
            Self::Local(place) => place.write(&mut machine.frame, value),
            Self::Outermost(place) => place.write(&mut machine.globals, value),
        }
    }

    /// Takes its value away, at the end of its block
    pub fn clear(self, machine: &mut Machine) {
        match self {
            Self::Local(place) => place.clear(&mut machine.frame),
            Self::Outermost(place) => place.clear(&mut machine.globals),
        }
    }

    /// Code that reads it
    pub fn code(self) -> AnyCode {
        let (Self::Local(place) | Self::Outermost(place)) = self;
        of_kind!(place.kind, K => K::any(Code::new(move |machine| self.read::<K>(machine))))
    }

    /// The step that computes its value. There is none for a value of another kind
    pub fn takes(self, code: AnyCode) -> Option<Step> {
        let (Self::Local(place) | Self::Outermost(place)) = self;
        each!(code, code => {
            (kind_of(&code) == place.kind).then(|| {
                Rc::new(move |machine: &mut Machine| {
                    let value = code.run(machine)?;
                    self.write(machine, value)
                }) as Step
            })
        })
    }
}

/// Runs code whose variables have these places in a frame of its own
pub fn framed(code: AnyCode, places: Places) -> AnyCode {
    if places.0.is_empty() {
        return code;
    }
    each!(code, code => Kind::any(Code::new(move |machine| {
        let frame = places.empty();
        machine.within(frame, |machine| code.run(machine))
    })))
}

fn kind_of<K: Kind>(_: &Code<K>) -> KindId {
    K::ID
}

/// Makes a record from the codes of its fields with their types. There is none if a code has another kind than its type
pub fn record(fields: Vec<(Type, AnyCode)>) -> Option<Code<Record>> {
    let (places, all) = Places::of_fields(fields.iter().map(|(ty, _)| ty));
    let stores = all
        .into_iter()
        .zip(fields)
        .map(|(place, (_, code))| place.store(code))
        .collect::<Option<Vec<Store>>>()?;
    Some(Code::new(move |machine| {
        let mut banks = places.empty();
        for store in &stores {
            store(machine, &mut banks)?;
        }
        Ok(Rc::new(banks))
    }))
}

/// A record with one field
pub fn alone<K: Kind>(value: K) -> Record {
    let mut banks = Banks::default();
    K::bank_mut(&mut banks).push(Some(value));
    Rc::new(banks)
}

/// Ends the run, as a wrong size would make a wrong part
pub fn misplaced<T>() -> Flow<T> {
    halt(
        Diagnostic::new(
            ErrorCode::Internal,
            Span::default(),
            "a step looked for a value where none is",
        )
        .hint("this is a mistake in BloodCAD. Please report it with the file"),
    )
}

#[cfg(test)]
mod tests {
    use super::{Place, Places};
    use crate::diagnostic::Code;
    use crate::kinds::KindId;
    use crate::machine::{Flow, Real, Stop};

    fn is_internal<T>(value: Flow<T>) -> bool {
        matches!(value.map_err(|stop| *stop), Err(Stop::Halt(problem)) if problem.code == Code::Internal)
    }

    #[test]
    fn a_place_gives_its_own_value_or_ends_the_run() {
        let mut places = Places::default();
        let kinds = [KindId::Real, KindId::Whole, KindId::Real];
        let [width, count, height] = kinds.map(|kind| places.next(kind));
        let mut banks = places.empty();
        assert!(is_internal(width.read::<Real>(&banks)));

        // the later place first, so that the order of the steps would show
        assert!(height.write(&mut banks, Real::from(7)).is_ok());
        assert!(is_internal(width.read::<Real>(&banks)));
        assert!(width.write(&mut banks, Real::from(3)).is_ok());
        assert!(count.write(&mut banks, 4_i64).is_ok());
        assert_eq!(width.read::<Real>(&banks).ok(), Some(Real::from(3)));
        assert_eq!(height.read::<Real>(&banks).ok(), Some(Real::from(7)));
        assert_eq!(count.read::<i64>(&banks).ok(), Some(4));

        width.clear(&mut banks);
        assert!(is_internal(width.read::<Real>(&banks)));
        // neither a value of another kind nor a place that nobody gave out
        assert!(is_internal(count.read::<Real>(&banks)));
        assert!(is_internal(count.write(&mut banks, Real::ZERO)));
        let outside = Place {
            kind: KindId::Whole,
            at: 1,
        };
        assert!(is_internal(outside.read::<i64>(&banks)));
        assert!(is_internal(outside.write(&mut banks, 1_i64)));
    }
}
