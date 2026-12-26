//! Runs a checked program by walking over its tree

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::answer::Limits;
use crate::code::{Code, Node, Program, Rounds, Shape};
use crate::lexer::Span;
use crate::shapes::{self, Ask, Made, Thing};
use crate::show;
use crate::types::Ty;
use crate::units::{ANGLE, LENGTH, NUMBER, Powers};
use crate::value::{Fault, Value};

/// The largest whole number, in either direction. All of them are exact as a number too
pub const MOST: i64 = 1 << 53;

/// What a run may use unless somebody says otherwise
const USUAL: [u64; 3] = [2_000_000, 1_000_000, 10_000_000];

/// Why nothing comes out of a step
#[derive(Clone, Debug)]
pub enum Stop {
    /// `?` met a fault
    Fault(Rc<Fault>),
    /// `return`
    Return(Value),
    /// The run ends with an error that no program can catch
    End(&'static str, Span),
    /// It goes on in a way that depends on something unknown
    CannotTell(Span),
}

type Go = Result<Value, Stop>;

/// A run
pub struct Machine<'a> {
    program: &'a Program,
    /// The value of each input
    pub inputs: Vec<Value>,
    /// The values outside of functions, one for each name
    outside: Vec<Option<Value>>,
    /// What `dbg` printed, with its exact/rough/unknown pieces
    pub log: Vec<(Span, String, Vec<show::Piece>)>,
    /// Steps, elements and letters so far
    pub used: [u64; 3],
    most: [u64; 3],
    /// Whether it took for granted that a call of the product goes well
    pub guessed: bool,
    /// Whether steps, elements or letters depend on something that it cannot know
    pub rough: bool,
    /// The fits and requirements that were made, and which of them a name with `_` in front gave up
    asks: Vec<(Ask, Span, bool)>,
    /// The steps that failed
    failures: Vec<Rc<Fault>>,
    /// The places of the function that give up what a value asks for
    given_up: &'a [usize],
    /// The calls of the product whose value it cannot know
    pub open: BTreeSet<(usize, usize)>,
    /// `ensure` calls whose condition it cannot know
    pub open_checks: BTreeSet<(usize, usize)>,
}

/// The places of the variables of a call
type Frame = Vec<Option<Value>>;

fn whole(own: i128, rough: bool, at: Span) -> Go {
    if own.unsigned_abs() > MOST.unsigned_abs().into() {
        return Err(Stop::End("whole_too_large", at));
    }
    Ok(Value::Whole(own as i64, rough))
}

fn size(own: f64, powers: Powers, rough: bool, at: Span) -> Go {
    if own.is_finite() {
        // a sum with zero takes the sign off a zero, and changes nothing else
        Ok(Value::Size(own + 0.0, powers, rough))
    } else {
        Err(Stop::End("not_finite", at))
    }
}

/// The nearest whole number that a plain one stands for
fn rounded(own: f64, rough: bool, at: Span) -> Go {
    if own.abs() > MOST as f64 {
        return Err(Stop::End("whole_too_large", at));
    }
    Ok(Value::Whole(own as i64, rough))
}

/// A checked program never gets here. It says that the checker of this evaluator is wrong
fn wrong_type(what: &str, at: Span) -> ! {
    panic!("the types were wrong: {what} at {at:?}")
}

impl<'a> Machine<'a> {
    /// A run with these limits
    pub fn new(program: &'a Program, limits: Limits) -> Self {
        let names = program.values.iter().map(|own| own.0.len()).sum();
        Self {
            program,
            inputs: Vec::new(),
            outside: vec![None; names],
            log: Vec::new(),
            used: [0; 3],
            most: [
                limits.steps.unwrap_or(USUAL[0]),
                limits.elements.unwrap_or(USUAL[1]),
                limits.letters.unwrap_or(USUAL[2]),
            ],
            guessed: false,
            rough: false,
            asks: Vec::new(),
            failures: Vec::new(),
            given_up: &[],
            open: BTreeSet::new(),
            open_checks: BTreeSet::new(),
        }
    }

    fn use_up(&mut self, which: usize, count: usize, at: Span) -> Result<(), Stop> {
        const CODES: [&str; 3] = ["too_many_steps", "list_too_long", "text_too_long"];
        self.used[which] += count as u64;
        if self.used[which] > self.most[which] {
            return Err(Stop::End(CODES[which], at));
        }
        Ok(())
    }

    /// Takes a value for each input. It pays for the letters of texts
    pub fn take(&mut self, values: Vec<Value>) -> Result<(), Stop> {
        for (own, value) in self.program.inputs.iter().zip(&values) {
            if let Value::Text(text, _) = value {
                self.pay_for(text, own.at)?;
            }
        }
        self.inputs = values;
        Ok(())
    }

    /// The design that the program makes
    pub fn run(&mut self) -> Go {
        let mut done = vec![false; self.program.values.len()];
        for at in 0..done.len() {
            self.outside(at, &mut done)?;
        }
        let build = &self.program.functions[self.program.build];
        self.use_up(0, 1, self.program.build_at)?;
        match self.function(
            self.program.build,
            Vec::new(),
            &build.body.ty,
            self.program.build_at,
        )? {
            Value::Result(Ok(own)) => {
                self.has_all(&own)?;
                Ok((*own).clone())
            }
            Value::Result(Err(fault)) => {
                // it ends the run, so everybody hears of it
                fault.answered.set(true);
                Err(Stop::Fault(fault))
            }
            Value::Unknown => Ok(Value::Unknown),
            _ => wrong_type("a design", build.body.at),
        }
    }

    /// Ends the run if the design did not get a fit or a requirement about its parts
    fn has_all(&self, design: &Value) -> Result<(), Stop> {
        let Value::Thing(design) = design else {
            return Ok(());
        };
        let Thing::Design(design) = &**design else {
            return Ok(());
        };
        for (ask, at, is_given_up) in &self.asks {
            let has = |has: &dyn Fn(&Rc<Thing>, &Rc<Thing>) -> bool| {
                let mut own = ask.parts.iter();
                own.all(|own| design.things.iter().any(|part| has(own, part)))
            };
            if *is_given_up || !has(&|own, part| has_same_name(own, part)) {
                continue;
            }
            let Some(asks) = &design.asks else {
                return Err(Stop::CannotTell(*at));
            };
            if asks.contains(ask) {
                continue;
            }
            // for an earlier shape of a part another one may stand, as a design looks its parts up by their names
            let has_other = asks.iter().any(|own| own.is_same_sort(ask));
            if !has_other || has(&|own, part| Rc::ptr_eq(own, part)) {
                return Err(Stop::End("lost_requirement", *at));
            }
            // two parts with the same name and size could be one for the reader, and two for the product
            if has(&|own, part| is_like(own, part)) {
                return Err(Stop::CannotTell(*at));
            }
        }
        Ok(())
    }

    /// A step without a value. Whoever gets it has to answer for it, also if a step before had looked at it
    fn failed(&mut self, own: Rc<Fault>, ty: &Ty, at: Span) -> Go {
        own.answered.set(false);
        own.is_check.set(is_check(ty));
        if !self.failures.iter().any(|before| Rc::ptr_eq(before, &own)) {
            // the list of them grows like one of the model
            self.use_up(1, 1, at)?;
            self.failures.push(Rc::clone(&own));
        }
        Ok(Value::Result(Err(own)))
    }

    /// The places whose step failed without an answer, and whether nothing but the failure could come of the step
    pub fn unanswered(&self) -> BTreeSet<(usize, usize, bool)> {
        let open = self.failures.iter().filter(|own| !own.answered.get());
        open.map(|own| (own.at.start, own.at.end, own.is_check.get()))
            .collect()
    }

    /// Gives up what a value asks of a design, however deep it lies
    fn give_up(&mut self, value: &Value) {
        answer_all(value);
        let mut all = Vec::new();
        asks_in(value, &mut all);
        for own in &mut self.asks {
            own.2 |= all.contains(&own.0);
        }
    }

    /// Gives a place its value
    fn keep(&mut self, place: usize, value: Value, frame: &mut Frame) {
        if self.given_up.contains(&place) {
            self.give_up(&value);
        }
        frame[place] = Some(value);
    }

    /// A value outside of functions, behind all that it reads, in the order of its text
    fn outside(&mut self, at: usize, done: &mut [bool]) -> Result<(), Stop> {
        if std::mem::replace(&mut done[at], true) {
            return Ok(());
        }
        let program = self.program;
        let (names, places, node) = &program.values[at];
        let mut needs = Vec::new();
        self.needs(node, &mut needs, &mut Vec::new());
        for need in needs {
            self.outside(need, done)?;
        }
        let mut frame = vec![None; *places];
        let value = self.value(node, &mut frame)?;
        let first: usize = program.values[..at].iter().map(|own| own.0.len()).sum();
        for ((name, _), part) in names.iter().zip(self.apart(value.clone(), names.len())) {
            if name.starts_with('_') && name != "_" {
                let whole = if names.len() == 1 { &value } else { &part };
                self.give_up(&whole.clone());
            }
        }
        if let [(_, _)] = &names[..] {
            self.outside[first] = Some(value);
            return Ok(());
        }
        for (place, part) in self.apart(value, names.len()).into_iter().enumerate() {
            self.outside[first + place] = Some(part);
        }
        Ok(())
    }

    /// The values outside of functions that a value reads, also through functions
    fn needs(&self, node: &Node, all: &mut Vec<usize>, seen: &mut Vec<usize>) {
        each_inside(node, &mut |own| match &own.code {
            Code::Global(index) => {
                let mut rest = *index;
                let mut lengths = self.program.values.iter().map(|own| own.0.len());
                let which = lengths.position(|own| {
                    let is_here = rest < own;
                    rest = rest.saturating_sub(own);
                    is_here
                });
                all.extend(which);
            }
            Code::Own(which, _) if !seen.contains(which) => {
                seen.push(*which);
                self.needs(&self.program.functions[*which].body, all, seen);
            }
            _ => {}
        });
    }

    fn function(&mut self, which: usize, values: Vec<Value>, ty: &Ty, at: Span) -> Go {
        let own = &self.program.functions[which];
        let mut frame: Frame = values.into_iter().map(Some).collect();
        frame.resize(own.places.max(frame.len()), None);
        let around = std::mem::replace(&mut self.given_up, &own.given_up);
        for place in &own.given_up {
            if let Some(Some(value)) = frame.get(*place) {
                self.give_up(&value.clone());
            }
        }
        let end = self.value(&own.body, &mut frame);
        self.given_up = around;
        match end {
            Err(Stop::Return(Value::Result(Err(own))) | Stop::Fault(own))
            | Ok(Value::Result(Err(own))) => self.failed(own, ty, at),
            Err(Stop::Return(own)) => Ok(own),
            other => other,
        }
    }

    /// A call by the model. `build` has nobody who calls it, so what goes wrong in it stays known
    fn called(&mut self, which: usize, values: Vec<Value>, ty: &Ty, at: Span) -> Go {
        let before = (self.asks.len(), self.failures.len());
        let end = self.function(which, values, ty, at)?;
        if let Value::Result(Err(own)) = &end {
            // what it asked for and what went wrong in it went away with it, but for the failure that comes out
            self.asks.truncate(before.0);
            let mut late = self.failures.split_off(before.1);
            late.retain(|late| Rc::ptr_eq(late, own));
            self.failures.extend(late);
        }
        Ok(end)
    }

    fn all(&mut self, nodes: &[Node], frame: &mut Frame) -> Result<Vec<Value>, Stop> {
        nodes.iter().map(|own| self.value(own, frame)).collect()
    }

    /// The parts of a tuple or a point
    fn apart(&self, value: Value, count: usize) -> Vec<Value> {
        match value {
            Value::Tuple(own) => own.to_vec(),
            Value::Point(own, rough) => own
                .iter()
                .map(|own| Value::Size(*own, LENGTH, rough))
                .collect(),
            _ => vec![Value::Unknown; count],
        }
    }

    /// Works a value out
    pub fn value(&mut self, node: &Node, frame: &mut Frame) -> Go {
        let at = node.at;
        Ok(match &node.code {
            Code::Wrong => wrong_type("an error", at),
            Code::Whole(own) => return whole((*own).into(), false, at),
            Code::Size(own, powers, rough) => return size(*own, *powers, *rough, at),
            Code::Bool(own) => Value::Bool(*own),
            Code::Text(parts) => {
                // what stands in the source costs nothing
                match &parts[..] {
                    [] => return Ok(Value::text("")),
                    [Err(own)] => return Ok(Value::Text(Rc::clone(own), false)),
                    _ => {}
                }
                let mut text = String::new();
                let mut rough = false;
                for part in parts {
                    let own = match part {
                        Err(own) => own.to_string(),
                        Ok(own) => {
                            let own = self.value(own, frame)?;
                            rough |= own.is_rough();
                            show::show(&own, self.program)
                        }
                    };
                    self.pay_for(&own, at)?;
                    text += &own;
                }
                letters(&text, rough)
            }
            Code::Missing => Value::Option(None),
            Code::Some(own) => Value::Option(Some(Rc::new(self.value(own, frame)?))),
            Code::Ok(own) => Value::Result(Ok(Rc::new(self.value(own, frame)?))),
            Code::Err(own) => match self.value(own, frame)? {
                Value::Fault(own) => self.failed(own, &node.ty, at)?,
                _ => wrong_type("a fault", own.at),
            },
            Code::Local(place) => match &frame[*place] {
                Some(own) => own.clone(),
                None => wrong_type("a variable without a value", at),
            },
            Code::Global(place) => match &self.outside[*place] {
                Some(own) => own.clone(),
                None => wrong_type("a value that is not there yet", at),
            },
            Code::Input(place) => self.inputs[*place].clone(),
            Code::Constant(name) => {
                let axis = ["X", "Y", "Z"].iter().position(|own| own == name);
                axis.map_or(Value::Unknown, |axis| {
                    let mut way = [0.0; 3];
                    way[axis] = 1.0;
                    Value::Thing(Rc::new(Thing::Way(way)))
                })
            }
            Code::List(nodes) => {
                let mut all = Vec::new();
                for own in nodes {
                    all.push(self.value(own, frame)?);
                    self.use_up(1, 1, at)?;
                }
                Value::list(all)
            }
            Code::Tuple(nodes) => {
                let all = self.all(nodes, frame)?;
                tuple(all, &node.ty)
            }
            Code::Minus(own) => match self.value(own, frame)? {
                Value::Whole(own, rough) => return whole(-i128::from(own), rough, at),
                Value::Size(own, powers, rough) => Value::Size(0.0 - own, powers, rough),
                Value::Point(own, rough) => {
                    Value::Point(Rc::new(own.iter().map(|own| -own).collect()), rough)
                }
                Value::Thing(own) => match &*own {
                    Thing::Way(own) => Value::Thing(Rc::new(Thing::Way(own.map(|own| -own)))),
                    _ => Value::Unknown,
                },
                _ => Value::Unknown,
            },
            Code::Not(own) => match self.value(own, frame)? {
                Value::Bool(own) => Value::Bool(!own),
                _ => Value::Unknown,
            },
            Code::Sign("&&", left, right) => match self.truth(left, frame)? {
                true => return self.value(right, frame),
                false => Value::Bool(false),
            },
            Code::Sign("||", left, right) => match self.truth(left, frame)? {
                true => Value::Bool(true),
                false => return self.value(right, frame),
            },
            Code::Sign(sign, left, right) => {
                let left = self.value(left, frame)?;
                let right = self.value(right, frame)?;
                return self.sign(sign, left, right, at);
            }
            Code::As(own) => {
                let before = turns(&own.ty, &node.ty);
                if before == Turns::One {
                    self.use_up(0, 1, at)?;
                }
                let own = self.value(own, frame)?;
                if let Value::Result(Err(own)) = &own {
                    // `Err(..)` gets its type from the values beside it
                    own.is_check.set(is_check(&node.ty));
                }
                match (&own, before) {
                    // the name of a face is read letter by letter
                    (Value::Text(own, _), Turns::One) => self.walk(own.len(), at)?,
                    (Value::List(own), Turns::Each) => self.use_up(0, own.len(), at)?,
                    (_, Turns::Each) => self.rough = true,
                    _ => {}
                }
                return self.turned(own, &node.ty, at);
            }
            Code::Own(which, nodes) => {
                self.use_up(0, 1, at)?;
                let values = self.all(nodes, frame)?;
                return self.called(*which, values, &node.ty, at);
            }
            Code::Known(name, nodes) => return self.known(name, nodes, node, frame),
            Code::Host(name, nodes) => {
                self.use_up(0, 1, at)?;
                let values = self.all(nodes, frame)?;
                for (own, node) in values.iter().zip(nodes) {
                    // one that has become something else was read then
                    if !matches!(node.ty, Ty::Shape(_)) {
                        self.go_through(own, at)?;
                    }
                }
                return self.host(name, &values, node);
            }
            Code::Record(which, nodes) => {
                let values = self.all(nodes, frame)?;
                let program = self.program;
                self.kept_in(&program.records[*which].fields, &values);
                Value::Record(*which, Rc::new(values))
            }
            Code::Case(which, case, nodes) => {
                let values = self.all(nodes, frame)?;
                let program = self.program;
                self.kept_in(&program.enums[*which].cases[*case].fields, &values);
                Value::Case(*which, *case, Rc::new(values))
            }
            Code::Field(of, place) => match self.value(of, frame)? {
                Value::Record(_, own) => own[*place].clone(),
                Value::Point(own, rough) => Value::Size(own[*place], LENGTH, rough),
                _ => Value::Unknown,
            },
            Code::Place(list, place) => {
                let list = self.value(list, frame)?;
                let place = self.value(place, frame)?;
                match (list, place) {
                    (Value::List(own), Value::Whole(place, _)) => {
                        let found = usize::try_from(place)
                            .ok()
                            .and_then(|own_at| own.get(own_at));
                        match found {
                            Some(own) => own.clone(),
                            None => return Err(Stop::End("bad_index", at)),
                        }
                    }
                    _ => return Err(Stop::CannotTell(at)),
                }
            }
            Code::Ask(own) => match self.value(own, frame)? {
                Value::Result(Ok(own)) => (*own).clone(),
                Value::Result(Err(own)) => {
                    own.answered.set(true);
                    return Err(Stop::Fault(own));
                }
                _ => {
                    self.guessed = true;
                    Value::Unknown
                }
            },
            Code::Block(steps, value) => {
                for (places, step) in steps {
                    let value = self.value(step, frame)?;
                    match &places[..] {
                        [] => {}
                        [place] => {
                            if let Some(place) = place {
                                self.keep(*place, value, frame);
                            }
                        }
                        places => self.name(places, value, frame),
                    }
                }
                match value {
                    Some(own) => return self.value(own, frame),
                    None => Value::unit(),
                }
            }
            Code::If(condition, then, other) => {
                if self.truth(condition, frame)? {
                    return self.value(then, frame);
                }
                match other {
                    Some(own) => return self.value(own, frame),
                    None => Value::unit(),
                }
            }
            Code::Match(of, arms) => {
                let of = self.value(of, frame)?;
                for (shapes, arm) in arms {
                    for shape in shapes {
                        let mut read = 0;
                        let is_it = fits(shape, &of, frame, &mut read);
                        self.use_up(0, read, at)?;
                        match is_it {
                            Some(true) => {
                                self.given_up_in(shape, frame);
                                answered_in(shape, &of);
                                return self.value(arm, frame);
                            }
                            Some(false) => {}
                            None => return Err(Stop::CannotTell(at)),
                        }
                    }
                }
                wrong_type("a case without an arm", at)
            }
            Code::For(rounds) => return self.rounds(rounds, node, frame),
            Code::Return(own) => {
                let own = self.value(own, frame)?;
                return Err(Stop::Return(own));
            }
            Code::Print(own, source) => {
                let own = self.value(own, frame)?;
                let line = show::line(source, &own, self.program);
                let pieces = show::line_pieces(source, &own, self.program);
                self.pay_for(&line, at)?;
                self.log.push((at, line, pieces));
                own
            }
        })
    }

    fn name(&mut self, places: &[Option<usize>], value: Value, frame: &mut Frame) {
        let parts = self.apart(value, places.len());
        for (place, part) in places.iter().zip(parts) {
            if let Some(place) = place {
                self.keep(*place, part, frame);
            }
        }
    }

    fn truth(&mut self, node: &Node, frame: &mut Frame) -> Result<bool, Stop> {
        match self.value(node, frame)? {
            Value::Bool(own) => Ok(own),
            _ => Err(Stop::CannotTell(node.at)),
        }
    }

    /// The same value as another type, which the checker allowed
    fn turned(&mut self, value: Value, ty: &Ty, at: Span) -> Go {
        Ok(match (value, ty) {
            (Value::Unknown, _) => Value::Unknown,
            (Value::Whole(own, rough), Ty::Size(powers)) => {
                if *powers != NUMBER && own != 0 {
                    wrong_type("a number for a quantity", at);
                }
                Value::Size(own as f64, *powers, rough)
            }
            (Value::Whole(own, rough), Ty::Shape(_)) => Value::Size(own as f64, LENGTH, rough),
            (own @ (Value::Option(None) | Value::Result(Err(_))), _) => own,
            (Value::Option(Some(own)), Ty::Option(of)) => {
                Value::Option(Some(Rc::new(self.turned((*own).clone(), of, at)?)))
            }
            (own, Ty::Option(of)) => Value::Option(Some(Rc::new(self.turned(own, of, at)?))),
            (Value::Result(Ok(own)), Ty::Result(of)) => {
                Value::Result(Ok(Rc::new(self.turned((*own).clone(), of, at)?)))
            }
            (Value::List(own), Ty::List(of)) => {
                // a list of another type is a new one, made in a loop
                let mut all = Vec::new();
                for own in own.iter() {
                    self.use_up(0, 1, at)?;
                    all.push(self.turned(own.clone(), of, at)?);
                    self.use_up(1, 1, at)?;
                }
                Value::list(all)
            }
            (Value::Tuple(own), Ty::Tuple(of)) if own.len() == of.len() => {
                let all = own.iter().zip(of);
                let all = all.map(|(own, of)| self.turned(own.clone(), of, at));
                Value::Tuple(Rc::new(all.collect::<Result<_, _>>()?))
            }
            (Value::Tuple(own), Ty::Point(_)) => Value::Point(
                Rc::new(vec![0.0; own.len()]),
                own.iter().any(Value::is_rough),
            ),
            (own, _) => own,
        })
    }

    fn sign(&mut self, sign: &str, left: Value, right: Value, at: Span) -> Go {
        let nothing = |own: &Value| matches!(own, Value::Unknown | Value::Letters(..));
        if nothing(&left) || nothing(&right) {
            return Ok(Value::Unknown);
        }
        Ok(match (left, right) {
            (Value::Whole(left, lr), Value::Whole(right, rr)) => {
                let (a, b, rough) = (i128::from(left), i128::from(right), lr || rr);
                match sign {
                    "+" => return whole(a + b, rough, at),
                    "-" => return whole(a - b, rough, at),
                    "*" => return whole(a * b, rough, at),
                    "/" => return size(left as f64 / right as f64, NUMBER, rough, at),
                    "%" if b == 0 => return Err(Stop::End("not_finite", at)),
                    "%" => return whole(a.rem_euclid(b), rough, at),
                    _ => Value::Bool(compared(sign, left.cmp(&right))),
                }
            }
            (
                left @ (Value::Whole(..) | Value::Size(..)),
                right @ (Value::Whole(..) | Value::Size(..)),
            ) => {
                let parts = |own: Value| match own {
                    Value::Whole(own, rough) => (own as f64, NUMBER, rough),
                    Value::Size(own, powers, rough) => (own, powers, rough),
                    _ => unreachable!("only numbers get here"),
                };
                let ((left, own, lr), (right, other, rr)) = (parts(left), parts(right));
                let rough = lr || rr;
                if !["*", "/"].contains(&sign) && own != other {
                    wrong_type("two kinds of quantities", at);
                }
                let powers = |times| match own.with(other, times) {
                    Some(own) => own,
                    None => wrong_type("a power", at),
                };
                match sign {
                    "+" => return size(left + right, own, rough, at),
                    "-" => return size(left - right, own, rough, at),
                    "*" => return size(left * right, powers(1), rough, at),
                    "/" => return size(left / right, powers(-1), rough, at),
                    "%" => {
                        let rest = left.rem_euclid(right);
                        // the exact rest of a tiny negative number is nearer to the divisor than any number below it
                        let is_whole = rest >= right.abs();
                        return size(if is_whole { 0.0 } else { rest }, own, rough, at);
                    }
                    _ => match left.partial_cmp(&right) {
                        Some(own) => Value::Bool(compared(sign, own)),
                        None => wrong_type("no number", at),
                    },
                }
            }
            (Value::Point(left, lr), Value::Point(right, rr)) => {
                let pairs = left.iter().zip(right.iter());
                let sum = pairs.map(|(a, b)| if sign == "+" { a + b } else { a - b });
                return point(sum.collect(), lr || rr, at);
            }
            (Value::Point(own, pr), by) | (by, Value::Point(own, pr)) => {
                let (by, br) = match by {
                    Value::Whole(by, r) => (by as f64, r),
                    Value::Size(by, NUMBER, r) => (by, r),
                    _ => wrong_type("no factor for a point", at),
                };
                let all = own.iter();
                let all = all.map(|own| if sign == "*" { own * by } else { own / by });
                return point(all.collect(), pr || br, at);
            }
            (Value::Thing(way), Value::Size(by, _, rough))
            | (Value::Size(by, _, rough), Value::Thing(way)) => {
                let Thing::Way(way) = *way else {
                    return Ok(Value::Unknown);
                };
                return point(way.iter().map(|own| own * by).collect(), rough, at);
            }
            (Value::Bool(left), Value::Bool(right)) => {
                Value::Bool((left == right) == (sign == "=="))
            }
            (Value::Text(left, _), Value::Text(right, _)) => {
                if left.len() == right.len() && !Rc::ptr_eq(&left, &right) {
                    self.walk(left.len(), at)?;
                    self.walk(right.len(), at)?;
                }
                Value::Bool((left == right) == (sign == "=="))
            }
            (Value::Case(_, left, _), Value::Case(_, right, _)) => {
                Value::Bool((left == right) == (sign == "=="))
            }
            _ => Value::Unknown,
        })
    }

    fn rounds(&mut self, rounds: &Rounds, node: &Node, frame: &mut Frame) -> Go {
        let at = node.at;
        // whole numbers are not made as a list first, so that the limit of steps ends a long range
        let (list, low, high) = match &rounds.over {
            Ok(list) => match self.value(list, frame)? {
                Value::List(own) => {
                    let count = own.len() as i64;
                    (Some(own), 0, count)
                }
                _ => return Err(Stop::CannotTell(list.at)),
            },
            Err((low, high, whole)) => {
                let low = self.value(low, frame)?;
                let high = self.value(high, frame)?;
                match (low, high) {
                    (Value::Whole(low, _), Value::Whole(high, _)) => {
                        (None, low, high + i64::from(*whole))
                    }
                    _ => return Err(Stop::CannotTell(at)),
                }
            }
        };
        let mut hands_on = match &rounds.with {
            Some((_, start)) => Some(self.value(start, frame)?),
            None => None,
        };
        let mut all = Vec::new();
        for index in low..high {
            self.use_up(0, 1, at)?;
            let element = match &list {
                Some(own) => own[index as usize].clone(),
                None => Value::Whole(index, false),
            };
            if rounds.apart {
                self.name(&rounds.names, element, frame);
            } else if let Some(Some(place)) = rounds.names.first() {
                self.keep(*place, element, frame);
            }
            if let (Some((place, _)), Some(own)) = (&rounds.with, &hands_on) {
                self.keep(*place, own.clone(), frame);
            }
            if let Some(only) = &rounds.only
                && !self.truth(only, frame)?
            {
                continue;
            }
            let own = self.value(&rounds.body, frame)?;
            if hands_on.is_some() {
                hands_on = Some(own);
            } else if node.ty != Ty::unit() {
                self.use_up(1, 1, at)?;
                all.push(own);
            }
        }
        Ok(match hands_on {
            Some(own) => own,
            None if node.ty == Ty::unit() => Value::unit(),
            None => Value::list(all),
        })
    }

    /// A call of the product
    fn host(&mut self, name: &str, values: &[Value], node: &Node) -> Go {
        let is_result = matches!(node.ty, Ty::Result(_));
        let fault = |code: &str, reason| {
            Rc::new(Fault {
                code: code.into(),
                reason,
                at: node.at,
                answered: false.into(),
                is_check: false.into(),
            })
        };
        if let ("reason", Some(Value::Fault(own))) = (name, values.first()) {
            return Ok(own
                .reason
                .clone()
                .map_or(Value::Unknown, |own| Value::Text(own, false)));
        }
        let made = shapes::call(name, values);
        if let Made::Value(Value::Thing(own)) | Made::Hoped(Value::Thing(own)) = &made
            && let Thing::Fit(ask) | Thing::Asked(_, _, ask) = &**own
        {
            self.asks.push((ask.clone(), node.at, false));
        }
        Ok(match made {
            Made::Hoped(own) => {
                self.open.insert((node.at.start, node.at.end));
                self.guessed = true;
                Value::Result(Ok(Rc::new(own)))
            }
            Made::Value(own) if is_result => Value::Result(Ok(Rc::new(own))),
            Made::Value(own) => own,
            Made::Fault(code) => self.failed(fault(code, None), &node.ty, node.at)?,
            Made::Unknown => {
                self.open.insert((node.at.start, node.at.end));
                // what the product makes of letters and elements counts too
                self.rough |= counts(&node.ty);
                Value::Unknown
            }
        })
    }

    /// A call of the language
    fn known(&mut self, name: &str, nodes: &[Node], node: &Node, frame: &mut Frame) -> Go {
        let at = node.at;
        // these look at the second value only when they need it
        match name {
            "or" | "ok_or" => {
                let first = self.value(&nodes[0], frame)?;
                return Ok(match (first, name) {
                    (Value::Option(Some(own)), "or") => (*own).clone(),
                    (Value::Option(Some(own)), _) => Value::Result(Ok(own)),
                    (Value::Option(None), "or") => return self.value(&nodes[1], frame),
                    (Value::Option(None), _) => {
                        let reason = self.value(&nodes[1], frame)?;
                        self.failed(refused(&reason, at), &node.ty, at)?
                    }
                    _ => return Err(Stop::CannotTell(at)),
                });
            }
            "ensure" => {
                let holds = self.value(&nodes[0], frame)?;
                return Ok(match holds {
                    Value::Bool(false) => {
                        let reason = self.value(&nodes[1], frame)?;
                        self.failed(refused(&reason, at), &node.ty, at)?
                    }
                    own => {
                        if !matches!(own, Value::Bool(_)) {
                            self.open_checks.insert((at.start, at.end));
                            self.guessed = true;
                        }
                        Value::Result(Ok(Rc::new(Value::unit())))
                    }
                });
            }
            _ => {}
        }
        let values = self.all(nodes, frame)?;
        if values.iter().any(|own| matches!(own, Value::Unknown)) {
            return Ok(Value::Unknown);
        }
        let number = |at: usize| match &values[at] {
            Value::Size(own, _, _) => *own,
            Value::Whole(own, _) => *own as f64,
            _ => wrong_type(name, node.at),
        };
        let rough = values.iter().any(Value::is_rough);
        let powers = |ty: &Ty| ty.powers().unwrap_or(NUMBER);
        if name == "clamp" && number(1) > number(2) {
            return Err(Stop::End("nothing_between", at));
        }
        let is_whole = node.ty == Ty::Int;
        Ok(match name {
            "abs" if is_whole => match values[0] {
                Value::Whole(own, r) => Value::Whole(own.abs(), r),
                _ => wrong_type(name, at),
            },
            "min" | "max" | "clamp" if is_whole => {
                let all: Vec<i64> = values
                    .iter()
                    .map(|own| match own {
                        Value::Whole(own, _) => *own,
                        _ => wrong_type(name, at),
                    })
                    .collect();
                Value::Whole(
                    match name {
                        "min" => all[0].min(all[1]),
                        "max" => all[0].max(all[1]),
                        _ => all[0].max(all[1]).min(all[2]),
                    },
                    rough,
                )
            }
            "abs" => return size(number(0).abs(), powers(&node.ty), rough, at),
            "min" => return size(number(0).min(number(1)), powers(&node.ty), rough, at),
            "max" => return size(number(0).max(number(1)), powers(&node.ty), rough, at),
            "clamp" => {
                return size(
                    number(0).max(number(1)).min(number(2)),
                    powers(&node.ty),
                    rough,
                    at,
                );
            }
            "sqrt" => return size(number(0).sqrt(), powers(&node.ty), rough, at),
            "squared" => return size(number(0) * number(0), powers(&node.ty), rough, at),
            "cubed" => {
                return size(
                    number(0) * number(0) * number(0),
                    powers(&node.ty),
                    rough,
                    at,
                );
            }
            "hypot" => return size(number(0).hypot(number(1)), powers(&node.ty), true, at),
            "atan2" => return size(number(0).atan2(number(1)).to_degrees(), ANGLE, true, at),
            "floor" => return rounded(number(0).floor(), rough, at),
            "ceil" => return rounded(number(0).ceil(), rough, at),
            "round" => return rounded(number(0).round(), rough, at),
            "pow" => return size(number(0).powf(number(1)), NUMBER, true, at),
            "exp" => return size(number(0).exp(), NUMBER, true, at),
            "ln" => return size(number(0).ln(), NUMBER, true, at),
            "asin" => return size(number(0).asin().to_degrees(), ANGLE, true, at),
            "acos" => return size(number(0).acos().to_degrees(), ANGLE, true, at),
            "atan" => return size(number(0).atan().to_degrees(), ANGLE, true, at),
            "sin" => return size(sine(number(0)), NUMBER, true, at),
            "cos" => return size(cosine(number(0)), NUMBER, true, at),
            "tan" => return size(sine(number(0)) / cosine(number(0)), NUMBER, true, at),
            "radians" => return size(in_radians(number(0)), NUMBER, rough, at),
            "div" => match (&values[0], &values[1]) {
                (_, Value::Whole(0, _)) => return Err(Stop::End("not_finite", at)),
                (Value::Whole(own, lr), Value::Whole(by, rr)) => {
                    Value::Whole(own.div_euclid(*by), *lr || *rr)
                }
                _ => wrong_type(name, at),
            },
            "fault" => Value::Fault(refused(&values[0], at)),
            "reason" => match &values[0] {
                Value::Fault(own) => own
                    .reason
                    .clone()
                    .map_or(Value::Unknown, |own| Value::Text(own, false)),
                _ => wrong_type(name, at),
            },
            "code" => {
                let (Value::Fault(own), Ty::Enum(which)) = (&values[0], &node.ty) else {
                    wrong_type(name, at)
                };
                let cases = &self.program.enums[*which].cases;
                let case = cases.iter().position(|case| case.name == own.code);
                match case {
                    Some(case) => Value::Case(*which, case, Rc::new(Vec::new())),
                    None => wrong_type("a fault without a case", at),
                }
            }
            _ => return self.of_many(name, &values, node),
        })
    }

    /// The calls that take lists, options and texts
    fn of_many(&mut self, name: &str, values: &[Value], node: &Node) -> Go {
        let at = node.at;
        let made = match (name, &values[0]) {
            (_, Value::Letters(..)) => {
                self.rough = true;
                return Ok(Value::Unknown);
            }
            ("len", Value::Text(own, _)) => {
                return Ok(Value::Whole(own.chars().count() as i64, false));
            }
            ("len", Value::List(own)) => return Ok(Value::Whole(own.len() as i64, false)),
            ("is_empty", Value::List(own)) => return Ok(Value::Bool(own.is_empty())),
            ("is_some", Value::Option(own)) => return Ok(Value::Bool(own.is_some())),
            ("is_none", Value::Option(own)) => return Ok(Value::Bool(own.is_none())),
            ("first", Value::List(own)) => {
                return Ok(Value::Option(own.first().cloned().map(Rc::new)));
            }
            ("last", Value::List(own)) => {
                return Ok(Value::Option(own.last().cloned().map(Rc::new)));
            }
            ("upper" | "lower", Value::Text(own, rough)) => {
                let text = if name == "upper" {
                    own.to_uppercase()
                } else {
                    own.to_lowercase()
                };
                self.walk(own.len(), at)?;
                self.pay_for(&text, at)?;
                return Ok(Value::Text(text.into(), *rough));
            }
            ("sum", Value::List(own)) => {
                self.walk(own.len(), at)?;
                if node.ty == Ty::Int {
                    // only the sum itself has to be a whole number that there is
                    let rough = own.iter().any(Value::is_rough);
                    let all = own.iter().map(|own| match own {
                        Value::Whole(own, _) => i128::from(*own),
                        _ => wrong_type(name, at),
                    });
                    return whole(all.sum(), rough, at);
                }
                let start = match node.ty.powers() {
                    Some(powers) => Value::Size(0.0, powers, false),
                    None => wrong_type(name, at),
                };
                let mut sum = start;
                for own in own.iter() {
                    sum = self.sign("+", sum, own.clone(), at)?;
                }
                return Ok(sum);
            }
            ("reversed", Value::List(own)) => {
                self.walk(own.len(), at)?;
                own.iter().rev().cloned().collect()
            }
            ("concat", Value::List(own)) => match &values[1] {
                Value::List(more) => {
                    self.walk(own.len(), at)?;
                    self.walk(more.len(), at)?;
                    own.iter().chain(more.iter()).cloned().collect()
                }
                _ => return Ok(Value::Unknown),
            },
            ("flat", Value::List(own)) => {
                let mut all = Vec::new();
                self.walk(own.len(), at)?;
                for own in own.iter() {
                    match own {
                        Value::List(own) => {
                            self.walk(own.len(), at)?;
                            all.extend(own.iter().cloned());
                        }
                        _ => return Ok(Value::Unknown),
                    }
                }
                all
            }
            ("chars", Value::Text(own, rough)) => {
                self.walk(own.len(), at)?;
                self.pay_for(own, at)?;
                let letters = own
                    .chars()
                    .map(|own| Value::Text(own.to_string().into(), *rough));
                letters.collect()
            }
            _ => wrong_type(name, at),
        };
        self.use_up(1, made.len(), at)?;
        Ok(Value::list(made))
    }
}

impl Machine<'_> {
    /// Going through all of something is a step for each 64 of it that are begun
    fn walk(&mut self, count: usize, at: Span) -> Result<(), Stop> {
        self.use_up(0, count.div_ceil(64), at)
    }

    /// New letters. A letter counts as many as it takes in UTF-8
    fn pay_for(&mut self, text: &str, at: Span) -> Result<(), Stop> {
        self.rough |= text.contains(show::HOLE);
        self.use_up(2, text.len(), at)
    }

    /// A call of the product reads each text and list that it takes
    fn go_through(&mut self, value: &Value, at: Span) -> Result<(), Stop> {
        match value {
            Value::Text(own, _) => self.walk(own.len(), at),
            Value::List(own) => {
                self.walk(own.len(), at)?;
                own.iter().try_for_each(|own| self.go_through(own, at))
            }
            Value::Option(Some(own)) => self.go_through(own, at),
            Value::Letters(..) => {
                self.rough = true;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// A field with `_` in front gives up what its value asks for
    fn kept_in(&mut self, fields: &[(String, Ty)], values: &[Value]) {
        for ((name, _), value) in fields.iter().zip(values) {
            if name.starts_with('_') {
                self.give_up(value);
            }
        }
    }

    fn given_up_in(&mut self, shape: &Shape, frame: &Frame) {
        match shape {
            Shape::Named(place) if self.given_up.contains(place) => {
                if let Some(value) = &frame[*place] {
                    self.give_up(&value.clone());
                }
            }
            Shape::Case(_, _, inner) => {
                for own in inner {
                    self.given_up_in(own, frame);
                }
            }
            _ => {}
        }
    }
}

/// Whether a value becomes one of another type of the product, which is a call too
#[derive(Clone, Copy, PartialEq, Eq)]
enum Turns {
    No,
    One,
    /// Each element of a list does
    Each,
}

fn turns(own: &Ty, wanted: &Ty) -> Turns {
    match (own, wanted) {
        (Ty::Option(own), Ty::Option(of)) => turns(own, of),
        (own, Ty::Option(of)) => turns(own, of),
        (Ty::List(own), Ty::List(of)) if turns(own, of) != Turns::No => Turns::Each,
        (own, Ty::Shape(_)) if own != wanted => Turns::One,
        _ => Turns::No,
    }
}

/// Whether making a value of this type uses up letters or elements
fn counts(ty: &Ty) -> bool {
    match ty {
        Ty::Text | Ty::List(_) => true,
        Ty::Option(of) | Ty::Result(of) => counts(of),
        Ty::Shape(own) => own.ends_with("Finder"),
        _ => false,
    }
}

/// Whether two parts have the same name
fn has_same_name(own: &Thing, other: &Thing) -> bool {
    matches!((own, other), (Thing::Part { name: own, .. }, Thing::Part { name: other, .. }) if own == other)
}

/// Whether two parts have the same name and size
fn is_like(own: &Thing, other: &Thing) -> bool {
    match (own, other) {
        (
            Thing::Part {
                name: own, size, ..
            },
            Thing::Part {
                name: other,
                size: of,
                ..
            },
        ) => own == other && size == of,
        _ => false,
    }
}

/// A name with `_` in front answers for all failures in its value
fn answer_all(value: &Value) {
    match value {
        Value::Result(Err(own)) => own.answered.set(true),
        Value::Result(Ok(own)) | Value::Option(Some(own)) => answer_all(own),
        Value::List(own) | Value::Tuple(own) | Value::Record(_, own) | Value::Case(_, _, own) => {
            own.iter().for_each(answer_all);
        }
        _ => {}
    }
}

/// An arm that comes to an `Err` has looked at the failure
fn answered_in(shape: &Shape, value: &Value) {
    let Shape::Case(_, _, inner) = shape else {
        return;
    };
    match value {
        Value::Result(Err(own)) => own.answered.set(true),
        Value::Result(Ok(own)) | Value::Option(Some(own)) => {
            inner.iter().for_each(|shape| answered_in(shape, own));
        }
        Value::Case(_, _, own) => {
            let pairs = inner.iter().zip(own.iter());
            pairs.for_each(|(shape, own)| answered_in(shape, own));
        }
        _ => {}
    }
}

/// All that a value asks of a design
fn asks_in(value: &Value, all: &mut Vec<Ask>) {
    match value {
        Value::Thing(own) => {
            if let Thing::Fit(own) | Thing::Asked(_, _, own) = &**own {
                all.push(own.clone());
            }
        }
        Value::List(own) | Value::Tuple(own) | Value::Record(_, own) | Value::Case(_, _, own) => {
            own.iter().for_each(|own| asks_in(own, all))
        }
        Value::Option(Some(own)) | Value::Result(Ok(own)) => asks_in(own, all),
        _ => {}
    }
}

/// Whether a step of this type has nothing to tell but that it failed
fn is_check(ty: &Ty) -> bool {
    matches!(ty, Ty::Result(of) if **of == Ty::unit())
}

fn refused(reason: &Value, at: Span) -> Rc<Fault> {
    Rc::new(Fault {
        code: "Refused".into(),
        reason: match reason {
            Value::Text(own, _) => Some(own.clone()),
            _ => None,
        },
        at,
        answered: false.into(),
        is_check: false.into(),
    })
}

fn letters(text: &str, rough: bool) -> Value {
    if text.contains(show::HOLE) {
        let pieces = text.split(show::HOLE).map(Into::into);
        Value::Letters(Rc::new(pieces.collect()), rough)
    } else {
        Value::Text(text.into(), rough)
    }
}

fn point(all: Vec<f64>, rough: bool, at: Span) -> Go {
    if all.iter().any(|own| !own.is_finite()) {
        return Err(Stop::End("not_finite", at));
    }
    let all = all.iter().map(|own| own + 0.0).collect();
    Ok(Value::Point(Rc::new(all), rough))
}

fn tuple(all: Vec<Value>, ty: &Ty) -> Value {
    if !matches!(ty, Ty::Point(_)) {
        return Value::Tuple(Rc::new(all));
    }
    let rough = all.iter().any(Value::is_rough);
    let parts: Option<Vec<f64>> = all
        .iter()
        .map(|own| match own {
            Value::Size(own, LENGTH, _) => Some(*own),
            _ => None,
        })
        .collect();
    parts.map_or(Value::Unknown, |own| Value::Point(Rc::new(own), rough))
}

fn compared(sign: &str, order: std::cmp::Ordering) -> bool {
    match sign {
        "==" => order.is_eq(),
        "!=" => order.is_ne(),
        "<" => order.is_lt(),
        "<=" => order.is_le(),
        ">" => order.is_gt(),
        _ => order.is_ge(),
    }
}

/// Exact at every quarter of a turn
/// Nothing says in which order an angle is reduced and converted, and the last bits depend on it. This is the order of
/// the product, so an error in those bits shows nowhere here
fn in_radians(degrees: f64) -> f64 {
    degrees * std::f64::consts::PI / 180.0
}

fn sine(degrees: f64) -> f64 {
    match degrees.rem_euclid(360.0) {
        0.0 | 180.0 => 0.0,
        90.0 => 1.0,
        270.0 => -1.0,
        turn => in_radians(turn).sin(),
    }
}

fn cosine(degrees: f64) -> f64 {
    match degrees.rem_euclid(360.0) {
        90.0 | 270.0 => 0.0,
        0.0 => 1.0,
        180.0 => -1.0,
        turn => in_radians(turn).cos(),
    }
}

/// Whether a value has a shape, and gives the names in it their values. Nothing if nobody can tell
///
/// Reading two texts of the same length takes steps, which are added up
fn fits(shape: &Shape, value: &Value, frame: &mut Frame, read: &mut usize) -> Option<bool> {
    match (shape, value) {
        (Shape::Any(_), _) => Some(true),
        (Shape::Named(place), own) => {
            frame[*place] = Some(own.clone());
            Some(true)
        }
        (Shape::Whole(own), Value::Whole(value, _)) => Some(own == value),
        (Shape::Text(own), Value::Text(value, _)) => {
            if own.len() == value.len() {
                *read += 2 * own.len().div_ceil(64);
            }
            Some(**own == **value)
        }
        (Shape::Case(_, 1, inner), Value::Option(Some(own)))
        | (Shape::Case(_, 0, inner), Value::Result(Ok(own))) => fits(&inner[0], own, frame, read),
        (Shape::Case(_, 1, inner), Value::Result(Err(own))) => {
            fits(&inner[0], &Value::Fault(own.clone()), frame, read)
        }
        (Shape::Case(_, which, _), Value::Option(None)) => Some(*which == 0),
        (Shape::Case(_, which, _), Value::Bool(own)) => Some(*which == usize::from(*own)),
        (Shape::Case(..), Value::Option(_) | Value::Result(_)) => Some(false),
        (Shape::Case(_, which, inner), Value::Case(_, case, own)) => {
            if which != case {
                return Some(false);
            }
            for (inner, own) in inner.iter().zip(own.iter()) {
                match fits(inner, own, frame, read) {
                    Some(true) => {}
                    other => return other,
                }
            }
            Some(true)
        }
        _ => None,
    }
}

/// Goes over a value and all values in it, in the order of the text as far as the tree keeps it
fn each_inside(node: &Node, look: &mut dyn FnMut(&Node)) {
    look(node);
    let mut all: Vec<&Node> = Vec::new();
    match &node.code {
        Code::Text(parts) => all.extend(parts.iter().flatten()),
        Code::Some(own) | Code::Ok(own) | Code::Err(own) | Code::Minus(own) | Code::Not(own) => {
            all.push(own);
        }
        Code::As(own)
        | Code::Field(own, _)
        | Code::Ask(own)
        | Code::Return(own)
        | Code::Print(own, _) => all.push(own),
        Code::List(own) | Code::Tuple(own) | Code::Own(_, own) | Code::Known(_, own) => {
            all.extend(own);
        }
        Code::Host(_, own) | Code::Record(_, own) | Code::Case(_, _, own) => all.extend(own),
        Code::Sign(_, left, right) | Code::Place(left, right) => all.extend([&**left, &**right]),
        Code::Block(steps, value) => {
            all.extend(steps.iter().map(|own| &own.1));
            all.extend(value.as_deref());
        }
        Code::If(condition, then, other) => {
            all.extend([&**condition, &**then]);
            all.extend(other.as_deref());
        }
        Code::Match(of, arms) => {
            all.push(of);
            all.extend(arms.iter().map(|own| &own.1));
        }
        Code::For(own) => {
            match &own.over {
                Ok(list) => all.push(list),
                Err((low, high, _)) => all.extend([low, high]),
            }
            all.extend(own.with.as_ref().map(|own| &own.1));
            all.extend(&own.only);
            all.push(&own.body);
        }
        _ => {}
    }
    for own in all {
        each_inside(own, look);
    }
}
