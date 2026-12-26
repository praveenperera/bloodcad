//! Whether a program makes sense, and what each of its values is
//!
//! It goes over the tree once. Where a value has to be of a type, that type goes down into it, as a bare `0`, `None`, `[]`
//! and `.Case` say nothing by themselves

mod calls;
mod patterns;
mod returns;
mod rules;

pub use calls::{IN_ORDER, KNOWN as LANGUAGE};

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash as _, Hasher as _};

use crate::code::{Choice, Code, Fields, Function, Input, Node, Program, Rounds};
use crate::host::Host;
use crate::lexer::{Refusal, Span};
use crate::tree::{self, Block, Expr, File, Kind, Let, Named, Over, Step, TextPart, TypeKind};
use crate::types::{PLAIN, Ty};
use crate::units::{self, LENGTH, NUMBER, Powers};

/// Fields as the text has them
type Written = [(Named, tree::TypeName)];

/// A name that a function can read
#[derive(Clone, Debug)]
struct Variable {
    name: String,
    at: Span,
    ty: Ty,
    place: usize,
    read: bool,
    /// Whether nobody hears of it when it is never read, as with a parameter
    quiet: bool,
    /// Whether this name comes from a `let` step
    from_let: bool,
}

/// Something outside of functions that a name can mean
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Item {
    Input(usize),
    /// A rule between inputs
    Rule(usize),
    Value(usize),
    Function(usize),
    /// The printer of the caller, or a design, which has one
    Printer,
}

/// What was found in values outside of functions
#[derive(Default)]
struct Settled {
    problems: Vec<Refusal>,
    warnings: Vec<Refusal>,
    reads: BTreeMap<(Item, Item), Span>,
    read: Vec<usize>,
}

/// How far a value outside of functions has been looked at
#[derive(Clone, Debug)]
enum State {
    Waits,
    Busy,
    Done(usize, Node),
}

struct Checker<'a> {
    text: &'a str,
    file: &'a File,
    host: &'a Host,
    records: Vec<Fields>,
    enums: Vec<Choice>,
    /// Parameters and results of the functions
    heads: Vec<(Vec<(String, Ty)>, Ty)>,
    /// The type of each input
    inputs: Vec<Ty>,
    values: Vec<State>,
    /// The names of the values outside of functions: name, place, the value that it belongs to, its part, whether it is read
    outside: Vec<(Named, usize, Option<usize>, bool)>,
    problems: Vec<Refusal>,
    /// What was found in the values outside of functions, which a trial must not forget: it may be the first that looks at them
    settled: Settled,
    warnings: Vec<Refusal>,
    scopes: Vec<Vec<Variable>>,
    /// Scope depth right before each enclosing `for` loop
    loops: Vec<usize>,
    places: usize,
    /// The places of names that begin with `_`
    given_up: Vec<usize>,
    /// What the function around gives. Nothing outside of functions
    gives: Option<Ty>,
    /// The item that is looked at, and what each one reads, with the first place
    inside: Item,
    reads: BTreeMap<(Item, Item), Span>,
    /// The fields of records that some place reads
    fields_read: BTreeSet<(usize, usize)>,
    /// The enums that some pattern looks into
    enums_read: BTreeSet<usize>,
    /// The fields of enum cases that some pattern names
    case_fields_read: BTreeSet<(usize, usize, usize)>,
    /// Where something is printed, and in which item
    prints: Vec<(Item, Span)>,
    /// Records and enums that hold too much. They are told at their name and count as unknown everywhere else
    large: Vec<Ty>,
    /// Whether all records and enums are known, and none lies in itself
    has_fields: bool,
    /// Types of values that were looked at already, by the value and all names around it. Without this, a value in a
    /// hundred brackets would take forever
    types_of: HashMap<(usize, u64), Ty>,
}

/// What a checked file is: the program, or the errors in the order of the text. Warnings in both cases
pub type Checked = (Result<Program, Vec<Refusal>>, Vec<Refusal>);

/// Checks a file
pub fn check(text: &str, file: &File, host: &Host) -> Checked {
    let mut checker = Checker {
        text,
        file,
        host,
        records: Vec::new(),
        enums: host.enums.clone(),
        heads: Vec::new(),
        inputs: Vec::new(),
        values: file.values.iter().map(|_| State::Waits).collect(),
        outside: Vec::new(),
        problems: Vec::new(),
        settled: Settled::default(),
        warnings: Vec::new(),
        scopes: Vec::new(),
        loops: Vec::new(),
        places: 0,
        given_up: Vec::new(),
        gives: None,
        inside: Item::Printer,
        reads: BTreeMap::new(),
        fields_read: BTreeSet::new(),
        enums_read: BTreeSet::new(),
        case_fields_read: BTreeSet::new(),
        prints: Vec::new(),
        large: Vec::new(),
        has_fields: false,
        types_of: HashMap::new(),
    };
    let program = checker.program();
    let mut problems = checker.problems;
    problems.sort_by_key(|own| (own.at.start, own.at.end));
    let checked = match program {
        Some(program) if problems.is_empty() => Ok(program),
        _ => Err(problems),
    };
    (checked, checker.warnings)
}

impl Checker<'_> {
    fn tell(&mut self, code: &'static str, at: Span, why: impl Into<String>) {
        self.problems.push(Refusal::new(code, at, why));
    }

    fn wrong(at: Span) -> Node {
        Node {
            at,
            ty: Ty::Wrong,
            code: Code::Wrong,
        }
    }

    fn told(&mut self, code: &'static str, at: Span, why: impl Into<String>, whole: Span) -> Node {
        self.tell(code, at, why);
        Self::wrong(whole)
    }

    // ---------------------------------------------------------------- items

    fn program(&mut self) -> Option<Program> {
        let file = self.file;
        self.name_types();
        let mut names: Vec<&Named> = Vec::new();
        names.extend(file.inputs.iter().map(|own| &own.name));
        names.extend(file.values.iter().flat_map(|own| &own.names));
        self.once(names);
        self.once(file.functions.iter().map(|own| &own.name).collect());
        let printer = file.values.iter().flat_map(|own| &own.names);
        for own in printer.filter(|own| own.0 == "printer") {
            self.tell("duplicate_name", own.1, "a word of the language");
        }
        for own in file.values.iter().filter(|own| own.apart) {
            self.tell(
                "unexpected_token",
                own.names_at,
                "a value out here has one name",
            );
        }
        for own in &file.functions {
            let name = &own.name.0;
            if ["Some", "None", "Ok", "Err", "dbg"].contains(&name.as_str()) {
                self.tell("duplicate_name", own.name.1, "a word of the language");
            }
            self.once(own.params.iter().map(|(name, _)| name).collect());
            let params = own.params.iter();
            let params = params
                .map(|(name, ty)| (name.0.clone(), self.type_of(ty)))
                .collect();
            let gives = self.type_of(&own.gives);
            self.heads.push((params, gives));
        }
        for own in &file.inputs {
            let ty = self.type_of(&own.ty);
            self.inputs.push(ty);
        }
        for (at, own) in file.values.iter().enumerate() {
            for (part, name) in own.names.iter().enumerate() {
                let part = own.apart.then_some(part);
                self.outside.push((name.clone(), at, part, false));
            }
        }

        let inputs = self.all_inputs();
        let rules = self.all_rules();
        for at in 0..file.values.len() {
            self.value(at);
        }
        let functions: Vec<Function> = (0..file.functions.len())
            .map(|at| self.function(at))
            .collect();
        let settled = std::mem::take(&mut self.settled);
        self.problems.extend(settled.problems);
        self.warnings.extend(settled.warnings);
        for (what, at) in settled.reads {
            self.reads.entry(what).or_insert(at);
        }
        for own in settled.read {
            self.outside[own].3 = true;
        }
        returns::check(self, file);
        self.unread_fields(file);
        self.reads_nothing_else();
        self.no_circles();
        for ((name, at), value, part, read) in std::mem::take(&mut self.outside) {
            let ty = match &self.values[value] {
                State::Done(_, node) => part_of(&node.ty, part),
                _ => Ty::Wrong,
            };
            self.unread(&name, at, &ty, read, false);
        }

        for (at, own) in file.inputs.iter().enumerate() {
            // what only a rule reads changes nothing that is built
            let of_model = |own: &Item| !matches!(own, Item::Rule(_));
            let is_read = |own: &(Item, Item)| own.1 == Item::Input(at) && of_model(&own.0);
            let is_read = self.reads.keys().any(is_read);
            self.unread(&own.name.0, own.name.1, &Ty::Int, is_read, false);
        }

        let build = file.functions.iter().position(|own| own.name.0 == "build");
        let design = Ty::result(Ty::Shape("Design".into()));
        match build.map(|at| (&self.heads[at], file.functions[at].name.1)) {
            None => {
                let end = self.text.len();
                let end = Span { start: end, end };
                self.tell("no_build", end, "there is no `build`");
            }
            Some(((params, gives), at)) => {
                let has_form = params.is_empty() && (*gives == design || *gives == Ty::Wrong);
                if !has_form && self.problems.is_empty() {
                    self.tell("no_build", at, "`build` has another form");
                }
            }
        }
        if !self.problems.is_empty() {
            return None;
        }
        let values = file.values.iter().zip(&self.values);
        let values = values.map(|(own, state)| match state {
            State::Done(places, node) => {
                let names = own.names.iter().enumerate();
                let names = names.map(|(at, (name, _))| (name.clone(), at)).collect();
                (names, *places, node.clone())
            }
            _ => unreachable!("all values have been looked at"),
        });
        Some(Program {
            values: values.collect(),
            inputs,
            rules,
            functions,
            records: self.records.clone(),
            enums: self.enums.clone(),
            build: build?,
            build_at: file.functions[build?].name.1,
        })
    }

    fn once(&mut self, names: Vec<&Named>) {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        for (name, at) in names {
            if name != "_" && !seen.insert(name) {
                self.tell("duplicate_name", *at, format!("`{name}` twice"));
            }
        }
    }

    fn name_types(&mut self) {
        let file = self.file;
        let mut names: Vec<&Named> = file.records.iter().map(|own| &own.name).collect();
        names.extend(file.enums.iter().map(|own| &own.name));
        for own in &names {
            if self.is_known_type(&own.0) {
                self.tell("duplicate_name", own.1, "a type of the language");
            } else if !own.0.starts_with(char::is_uppercase) {
                self.tell("capital_letter", own.1, "a type starts with a capital");
            }
        }
        self.once(names);
        for own in &file.records {
            self.records.push(Fields {
                name: own.name.0.clone(),
                fields: Vec::new(),
            });
        }
        for own in &file.enums {
            self.enums.push(Choice {
                name: own.name.0.clone(),
                cases: Vec::new(),
            });
            if own.cases.is_empty() {
                self.tell("no_cases", own.name.1, "an enum without cases");
            }
        }
        for (at, own) in file.records.iter().enumerate() {
            self.records[at].fields = self.fields(&own.fields);
        }
        for (at, own) in file.enums.iter().enumerate() {
            self.once(own.cases.iter().map(|(name, _)| name).collect());
            let mut cases = Vec::new();
            for ((name, name_at), fields) in &own.cases {
                if !name.starts_with(char::is_uppercase) {
                    self.tell("capital_letter", *name_at, "a case starts with a capital");
                }
                cases.push(Fields {
                    name: name.clone(),
                    fields: self.fields(fields),
                });
            }
            self.enums[self.host.enums.len() + at].cases = cases;
        }
        // a type that holds itself could have no value
        for (at, own) in file.records.iter().enumerate() {
            if self.holds(&Ty::Record(at), &Ty::Record(at), &mut Vec::new()) {
                let at = self.way_back(own.fields.iter(), &Ty::Record(at));
                self.tell("recursion", at.unwrap_or(own.name.1), "a record in itself");
                return;
            }
        }
        for (at, own) in file.enums.iter().enumerate() {
            let ty = Ty::Enum(self.host.enums.len() + at);
            if self.holds(&ty, &ty, &mut Vec::new()) {
                let fields = own.cases.iter().flat_map(|own| &own.1);
                let at = self.way_back(fields, &ty);
                self.tell("recursion", at.unwrap_or(own.name.1), "an enum in itself");
                return;
            }
        }
        self.refuse_large(file);
    }

    /// Tells the records and enums that hold too much, each one at its own name
    fn refuse_large(&mut self, file: &File) {
        self.has_fields = true;
        for (at, own) in file.records.iter().enumerate() {
            for (place, (_, ty)) in own.fields.iter().enumerate() {
                if self.records[at].fields[place].1 != Ty::Wrong {
                    self.records[at].fields[place].1 = self.type_of(ty);
                }
            }
        }
        let first = self.host.enums.len();
        for (at, own) in file.enums.iter().enumerate() {
            for (case, (_, fields)) in own.cases.iter().enumerate() {
                for (place, (_, ty)) in fields.iter().enumerate() {
                    if self.enums[first + at].cases[case].fields[place].1 != Ty::Wrong {
                        let ty = self.type_of(ty);
                        self.enums[first + at].cases[case].fields[place].1 = ty;
                    }
                }
            }
        }
        let own_enums = self.host.enums.len();
        let records = (0..file.records.len()).map(Ty::Record);
        let enums = (0..file.enums.len()).map(|at| Ty::Enum(own_enums + at));
        for ty in records.chain(enums) {
            self.measure(&ty);
        }
        for ty in self.large.clone() {
            let at = match ty {
                Ty::Record(at) => file.records[at].name.1,
                Ty::Enum(at) => file.enums[at - own_enums].name.1,
                _ => continue,
            };
            self.tell("too_deep", at, "it holds too much");
        }
    }

    /// How many values lie side by side in one of this type, and how many inside of each other. The value around
    /// others counts as one, and of the cases of an enum the one that holds the most
    fn measure(&mut self, ty: &Ty) -> (usize, usize) {
        if !self.has_fields || self.large.contains(ty) {
            return (1, 1);
        }
        let groups = match ty {
            Ty::Enum(at) => {
                let cases = self.enums[*at].cases.iter();
                cases
                    .map(|own| own.fields.iter().map(|own| own.1.clone()).collect())
                    .collect()
            }
            _ => vec![self.parts(ty)],
        };
        let (mut side, mut deep) = (0, 0);
        for group in groups {
            let sizes: Vec<_> = group.iter().map(|own| self.measure(own)).collect();
            side = side.max(sizes.iter().map(|own| own.0).sum());
            deep = deep.max(sizes.iter().map(|own| own.1).max().unwrap_or(0));
        }
        let size = (side + 1, deep + 1);
        if is_large(size) && matches!(ty, Ty::Record(_) | Ty::Enum(_)) {
            self.large.push(ty.clone());
            return (1, 1);
        }
        size
    }

    /// The type, or an error where a value of it would hold too much
    fn bounded(&mut self, ty: Ty, at: Span) -> Ty {
        if is_large(self.measure(&ty)) {
            self.tell("too_deep", at, "it holds too much");
            return Ty::Wrong;
        }
        ty
    }

    fn fields(&mut self, fields: &[(Named, tree::TypeName)]) -> Vec<(String, Ty)> {
        self.once(fields.iter().map(|(name, _)| name).collect());
        let mut all = Vec::new();
        for ((name, at), ty) in fields {
            if name.starts_with(char::is_uppercase) {
                self.tell("capital_letter", *at, "a field starts small");
            }
            all.push((name.clone(), self.type_of(ty)));
        }
        all
    }

    /// The types that lie right inside of one
    fn parts(&self, ty: &Ty) -> Vec<Ty> {
        match ty {
            Ty::List(of) | Ty::Option(of) | Ty::Result(of) => vec![(**of).clone()],
            Ty::Tuple(parts) => parts.clone(),
            Ty::Record(at) => self.records[*at]
                .fields
                .iter()
                .map(|own| own.1.clone())
                .collect(),
            Ty::Enum(at) => {
                let cases = self.enums[*at].cases.iter();
                cases
                    .flat_map(|own| own.fields.iter().map(|own| own.1.clone()))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// The first field through which a type holds itself
    fn way_back<'b>(
        &mut self,
        fields: impl Iterator<Item = &'b (Named, tree::TypeName)>,
        ty: &Ty,
    ) -> Option<Span> {
        fields
            .filter_map(|(_, own)| {
                let found = self.type_named(own);
                (found == *ty || self.holds(&found, ty, &mut Vec::new())).then(|| {
                    let TypeKind::Name(_, inside) = &own.kind else {
                        return own.at;
                    };
                    self.way_inside(inside, ty).unwrap_or(own.at)
                })
            })
            .next()
    }

    /// The same for the types between the brackets of one
    fn way_inside(&mut self, all: &[tree::TypeName], ty: &Ty) -> Option<Span> {
        let named = all.iter().find(|own| {
            let found = self.type_named(own);
            found == *ty || self.holds(&found, ty, &mut Vec::new())
        })?;
        match &named.kind {
            TypeKind::Name(_, inside) if !inside.is_empty() => self.way_inside(inside, ty),
            _ => Some(named.at),
        }
    }

    fn holds(&self, ty: &Ty, wanted: &Ty, seen: &mut Vec<Ty>) -> bool {
        self.parts(ty).iter().any(|own| {
            own == wanted
                || (!seen.contains(own) && {
                    seen.push(own.clone());
                    self.holds(own, wanted, seen)
                })
        })
    }

    /// Whether a value of this type can hold the result of a step
    fn can_fail(&self, ty: &Ty) -> bool {
        self.holds_one(ty, &|own| matches!(own, Ty::Result(_)))
    }

    /// Whether a value of this type can hold a failure, or something that only a design checks
    fn has_to_be_used(&self, ty: &Ty) -> bool {
        self.holds_one(ty, &|own| match own {
            Ty::Result(_) => true,
            Ty::Shape(own) => own == "PartFit" || own == "Requirement",
            _ => false,
        })
    }

    fn holds_one(&self, ty: &Ty, wanted: &dyn Fn(&Ty) -> bool) -> bool {
        let mut waits = vec![ty.clone()];
        let mut seen = Vec::new();
        while let Some(own) = waits.pop() {
            if wanted(&own) {
                return true;
            }
            if !seen.contains(&own) {
                waits.extend(self.parts(&own));
                seen.push(own);
            }
        }
        false
    }

    fn is_known_type(&self, name: &str) -> bool {
        const WORDS: [&str; 11] = [
            "Int", "Number", "Bool", "Text", "Point2", "Point3", "List", "Option", "Result",
            "Fault", "Fit",
        ];
        WORDS.contains(&name)
            || units::KINDS.iter().any(|own| own.0 == name)
            || self.host.enums.iter().any(|own| own.name == name)
            || self.host.shapes.contains(name)
    }

    fn type_of(&mut self, ty: &tree::TypeName) -> Ty {
        let own = self.type_named(ty);
        if self.large.contains(&own) {
            return Ty::Wrong;
        }
        self.bounded(own, ty.at)
    }

    fn type_named(&mut self, ty: &tree::TypeName) -> Ty {
        match &ty.kind {
            TypeKind::Tuple(parts) => {
                Ty::Tuple(parts.iter().map(|own| self.type_of(own)).collect())
            }
            TypeKind::Product(factors) => {
                let mut powers = NUMBER;
                for (one, times) in factors {
                    let own = match self.type_of(one) {
                        Ty::Wrong => return Ty::Wrong,
                        own => match own.powers() {
                            Some(powers) => powers,
                            None => {
                                self.tell("type_mismatch", one.at, "is no quantity");
                                return Ty::Wrong;
                            }
                        },
                    };
                    let Some(next) = powers.with(own, *times) else {
                        self.tell("unknown_type", ty.at, "no product of quantities");
                        return Ty::Wrong;
                    };
                    powers = next;
                }
                Ty::Size(powers)
            }
            TypeKind::Name(name, inside) => {
                let record = self.records.iter().position(|own| own.name == *name);
                let choice = self.enums.iter().rposition(|own| own.name == *name);
                let kind = units::KINDS.iter().find(|own| own.0 == name);
                let wants = usize::from(["List", "Option", "Result"].contains(&name.as_str()));
                let plain = match name.as_str() {
                    "Int" => Some(Ty::Int),
                    "Number" => Some(PLAIN),
                    "Bool" => Some(Ty::Bool),
                    "Text" => Some(Ty::Text),
                    "Point2" => Some(Ty::Point(2)),
                    "Point3" => Some(Ty::Point(3)),
                    "Fault" => Some(Ty::Fault),
                    _ if kind.is_some() => kind.map(|own| Ty::Size(own.1)),
                    _ if record.is_some() => record.map(Ty::Record),
                    _ if choice.is_some() => choice.map(Ty::Enum),
                    _ if self.host.shapes.contains(name) => Some(Ty::Shape(name.clone())),
                    _ => None,
                };
                if (plain.is_none() && wants == 0) || inside.len() != wants {
                    let at = Span {
                        start: ty.at.start,
                        end: ty.at.start + name.len(),
                    };
                    self.tell("unknown_type", at, name.clone());
                    return Ty::Wrong;
                }
                if let Some(plain) = plain {
                    return plain;
                }
                let of = self.type_of(&inside[0]);
                match name.as_str() {
                    "List" => Ty::list(of),
                    "Option" => Ty::option(of),
                    _ => Ty::result(of),
                }
            }
        }
    }

    fn all_inputs(&mut self) -> Vec<Input> {
        let file = self.file;
        let mut all = Vec::new();
        for (at, own) in file.inputs.iter().enumerate() {
            self.inside = Item::Input(at);
            let ty = self.inputs[at].clone();
            if !own.told {
                self.tell("bad_input", own.name.1, "no text above it");
            }
            let ordered = matches!(ty, Ty::Int | Ty::Size(_) | Ty::Text);
            let known = match &ty {
                Ty::Enum(at) => self.enums[*at]
                    .cases
                    .iter()
                    .all(|own| own.fields.is_empty()),
                Ty::Shape(name) => name == "Font" || name == "File",
                Ty::Size(powers) => {
                    *powers == NUMBER || units::KINDS.iter().any(|own| own.1 == *powers)
                }
                Ty::Int | Ty::Text | Ty::Bool | Ty::Wrong => true,
                _ => false,
            };
            if !known {
                self.tell("bad_input", own.ty.at, "no type for an input");
                continue;
            }
            let before = self.problems.len();
            let edge = if ty == Ty::Text { Ty::Int } else { ty.clone() };
            let range = match &own.range {
                Some((low, high)) if ordered => Some((
                    self.wanted(low, &edge, false),
                    self.wanted(high, &edge, false),
                )),
                Some((low, high)) => {
                    if ty != Ty::Wrong {
                        self.tell("bad_input", low.at.to(high.at), "nothing has an order here");
                    }
                    None
                }
                None => {
                    if ordered {
                        {
                            let end = Span {
                                start: own.default.at.end,
                                end: own.default.at.end,
                            };
                            self.tell("bad_input", end, "no range");
                        };
                    }
                    None
                }
            };
            // a wrong range hides what is wrong with the default
            let range_is_wrong = self.problems.len() > before;
            let default = match &ty {
                // the text is the name of a file
                Ty::Shape(_) => Node {
                    at: own.default.at,
                    ty: ty.clone(),
                    code: Code::Host(
                        "file".into(),
                        vec![self.wanted(&own.default, &Ty::Text, false)],
                    ),
                },
                _ => self.wanted(&own.default, &ty, false),
            };
            if range_is_wrong {
                self.problems.truncate(before + 1);
            }
            all.push(Input {
                name: own.name.0.clone(),
                at: own.name.1,
                ty,
                default,
                range,
            });
        }
        all
    }

    /// An input reads no other input, no value and no printer, and prints nothing, also not through a function
    fn reads_nothing_else(&mut self) {
        for at in 0..self.file.inputs.len() {
            let direct: Vec<(Item, Span)> = self.read_by(Item::Input(at));
            for (first, place) in direct {
                let mut waits = vec![first];
                let mut seen = BTreeSet::from([first]);
                while let Some(item) = waits.pop() {
                    for (next, _) in self.read_by(item) {
                        if seen.insert(next) {
                            waits.push(next);
                        }
                    }
                }
                if seen.iter().any(|own| !matches!(own, Item::Function(_))) {
                    self.tell("bad_input", place, "it reads another value");
                }
                let prints = self.prints.iter().filter(|own| seen.contains(&own.0));
                let places: Vec<Span> = prints.map(|own| own.1).collect();
                for at in places {
                    self.tell("bad_input", at, "nobody sees what this prints");
                }
            }
        }
    }

    /// What an item reads, in the order of the text
    fn read_by(&self, item: Item) -> Vec<(Item, Span)> {
        let own = self.reads.iter().filter(|own| own.0.0 == item);
        let mut own: Vec<(Item, Span)> = own.map(|(own, at)| (own.1, *at)).collect();
        own.sort_by_key(|own| own.1.start);
        own
    }

    /// Follows from each item what it reads, and tells the places that lead back
    fn no_circles(&mut self) {
        let values = (0..self.file.values.len()).map(Item::Value);
        let functions = (0..self.file.functions.len()).map(Item::Function);
        let mut done = BTreeSet::new();
        for item in values.chain(functions) {
            self.follow(item, &mut Vec::new(), &mut done);
        }
    }

    fn follow(&mut self, item: Item, way: &mut Vec<Item>, done: &mut BTreeSet<Item>) {
        if !done.insert(item) {
            return;
        }
        way.push(item);
        for (next, at) in self.read_by(item) {
            if way.contains(&next) {
                self.tell("recursion", at, "it needs itself");
            } else {
                self.follow(next, way, done);
            }
        }
        way.pop();
    }

    /// Looks at a value outside of functions, if nobody has yet
    fn value(&mut self, at: usize) -> Ty {
        match &self.values[at] {
            State::Done(_, node) => return node.ty.clone(),
            State::Busy => return Ty::Wrong,
            State::Waits => {}
        }
        self.values[at] = State::Busy;
        let before = (
            std::mem::take(&mut self.problems),
            std::mem::take(&mut self.warnings),
            std::mem::take(&mut self.reads),
            self.outside.iter().map(|own| own.3).collect::<Vec<_>>(),
        );
        for own in &mut self.outside {
            own.3 = false;
        }
        let around = (
            std::mem::replace(&mut self.inside, Item::Value(at)),
            std::mem::take(&mut self.scopes),
            std::mem::take(&mut self.loops),
            std::mem::take(&mut self.places),
            self.gives.take(),
            std::mem::take(&mut self.given_up),
        );
        let own = &self.file.values[at];
        let node = self.bound(own);
        self.parts_named(own, &node.ty);
        let ty = node.ty.clone();
        self.values[at] = State::Done(self.places, node);
        (
            self.inside,
            self.scopes,
            self.loops,
            self.places,
            self.gives,
            self.given_up,
        ) = around;
        let problems = std::mem::replace(&mut self.problems, before.0);
        let warnings = std::mem::replace(&mut self.warnings, before.1);
        let reads = std::mem::replace(&mut self.reads, before.2);
        self.settled.problems.extend(problems);
        self.settled.warnings.extend(warnings);
        self.settled.reads.extend(reads);
        for (at, was) in before.3.into_iter().enumerate() {
            if std::mem::replace(&mut self.outside[at].3, was) {
                self.settled.read.push(at);
            }
        }
        ty
    }

    fn function(&mut self, at: usize) -> Function {
        let own = &self.file.functions[at];
        let (params, gives) = self.heads[at].clone();
        self.inside = Item::Function(at);
        self.places = 0;
        self.given_up.clear();
        self.scopes = vec![Vec::new()];
        self.loops.clear();
        self.gives = Some(gives.clone());
        for ((name, ty), ((_, at), _)) in params.iter().zip(&own.params) {
            self.name(name, *at, ty.clone(), true, false);
        }
        let body = self.ending_block(&own.body, &gives);
        self.close();
        self.gives = None;
        Function {
            name: own.name.0.clone(),
            places: self.places,
            given_up: std::mem::take(&mut self.given_up),
            body,
        }
    }

    // ---------------------------------------------------------------- names

    fn name(&mut self, name: &str, at: Span, ty: Ty, quiet: bool, from_let: bool) -> Option<usize> {
        let place = self.places;
        self.places += 1;
        if name == "_" {
            return None;
        }
        if name.starts_with('_') {
            self.given_up.push(place);
        }
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(Variable {
                name: name.into(),
                at,
                ty,
                place,
                read: false,
                quiet,
                from_let,
            });
        }
        Some(place)
    }

    fn open(&mut self) {
        self.scopes.push(Vec::new());
    }

    fn close(&mut self) {
        let popped = self.scopes.pop().unwrap_or_default();
        for own in &popped {
            if own.read || own.name.starts_with('_') || own.ty == Ty::Wrong {
                continue;
            }
            if !self.has_to_be_used(&own.ty)
                && own.from_let
                && let Some(&loop_depth) = self.loops.last()
                && self.scopes.len() >= loop_depth
            {
                let outside = self.scopes[..loop_depth]
                    .iter()
                    .flatten()
                    .any(|other| other.name == own.name)
                    || self.outside.iter().any(|other| other.0.0 == own.name)
                    || self
                        .file
                        .inputs
                        .iter()
                        .any(|other| other.name.0 == own.name);
                let inside = self.scopes[loop_depth..]
                    .iter()
                    .flatten()
                    .any(|other| other.name == own.name);
                if outside && !inside {
                    self.tell(
                        "lost_change",
                        own.at,
                        format!("`{}` in a loop leaves the one outside as it is", own.name),
                    );
                    continue;
                }
            }
            self.unread(&own.name, own.at, &own.ty, own.read, own.quiet);
        }
    }

    fn unread(&mut self, name: &str, at: Span, ty: &Ty, read: bool, quiet: bool) {
        if read || name.starts_with('_') || *ty == Ty::Wrong {
            return;
        }
        if self.has_to_be_used(ty) {
            self.tell("must_be_used", at, format!("nobody looks at `{name}`"));
        } else if !quiet {
            self.warnings
                .push(Refusal::new("unused_binding", at, name.to_string()));
        }
    }

    fn is_variable(&self, name: &str) -> bool {
        self.scopes.iter().flatten().any(|own| own.name == name)
            || self.outside.iter().any(|own| own.0.0 == name)
            || self.file.inputs.iter().any(|own| own.name.0 == name)
            || name == "printer"
            || self.host.constants.contains_key(name)
    }

    /// A failure in a field that nobody looks at, where somebody looks at others beside it
    fn unread_fields(&mut self, file: &File) {
        let first = self.host.enums.len();
        // as written and as known, and which of them some place reads
        let mut groups: Vec<(&Written, &Fields, Vec<bool>)> = Vec::new();
        for (record, own) in file.records.iter().enumerate() {
            let read = (0..own.fields.len()).map(|at| self.fields_read.contains(&(record, at)));
            groups.push((&own.fields, &self.records[record], read.collect()));
        }
        let mut lost = Vec::new();
        // somebody looks into the enum, and no pattern names this field
        for (at, own) in file.enums.iter().enumerate() {
            if !self.enums_read.contains(&(first + at)) {
                continue;
            }
            for (case, (_, fields)) in own.cases.iter().enumerate() {
                let known = &self.enums[first + at].cases[case];
                for (field, (own, (_, ty))) in fields.iter().zip(&known.fields).enumerate() {
                    let is_read = self.case_fields_read.contains(&(first + at, case, field));
                    if !is_read && self.has_to_be_used(ty) && !own.0.0.starts_with('_') {
                        lost.push(own.0.1);
                    }
                }
            }
        }
        for (written, known, read) in groups {
            if !read.contains(&true) {
                continue;
            }
            for ((own, (_, ty)), read) in written.iter().zip(&known.fields).zip(read) {
                if !read && self.has_to_be_used(ty) && !own.0.0.starts_with('_') {
                    lost.push(own.0.1);
                }
            }
        }
        for at in lost {
            self.tell("must_be_used", at, "nobody looks at this field");
        }
    }

    /// Notes that the item reads another one. An input may only read functions, and `false` says that it was told so
    fn is_read(&mut self, item: Item, at: Span) -> bool {
        let is_wrong = matches!(self.inside, Item::Input(_)) && !matches!(item, Item::Function(_));
        if is_wrong {
            self.tell("bad_input", at, "an input is a plain value");
        } else {
            self.reads.entry((self.inside, item)).or_insert(at);
        }
        !is_wrong
    }

    fn read_name(&mut self, name: &str, at: Span) -> Node {
        let node = |ty, code| Node { at, ty, code };
        if name == "_" {
            return self.told("unknown_name", at, "nothing has this name", at);
        }
        let variables = self.scopes.iter_mut().rev();
        let mut variables = variables.flat_map(|scope| scope.iter_mut().rev());
        if let Some(own) = variables.find(|own| own.name == name) {
            own.read = true;
            return node(own.ty.clone(), Code::Local(own.place));
        }
        if let Some(index) = self.outside.iter().position(|own| own.0.0 == name) {
            self.outside[index].3 = true;
            let (_, value, part, _) = self.outside[index].clone();
            if !self.is_read(Item::Value(value), at) {
                return Self::wrong(at);
            }
            let ty = part_of(&self.value(value), part);
            return node(ty, Code::Global(index));
        }
        let input = self.file.inputs.iter().position(|own| own.name.0 == name);
        if let Some(index) = input {
            if !self.is_read(Item::Input(index), at) {
                return Self::wrong(at);
            }
            return node(self.inputs[index].clone(), Code::Input(index));
        }
        if name == "printer" {
            if !self.is_read(Item::Printer, at) {
                return Self::wrong(at);
            }
            return node(Ty::Shape("Printer".into()), Code::Constant(name.into()));
        }
        match self.host.constants.get(name) {
            Some(ty) => node(ty.clone(), Code::Constant(name.into())),
            None => self.told("unknown_name", at, name, at),
        }
    }

    // ---------------------------------------------------------------- steps

    /// The value of a `let`, as the type that is written or for good
    fn bound(&mut self, own: &Let) -> Node {
        let node = match &own.ty {
            Some(ty) => {
                let ty = self.type_of(ty);
                self.wanted(&own.value, &ty, true)
            }
            None => {
                let node = self.expr(&own.value, None);
                self.settled(node)
            }
        };
        if node.ty == Ty::Never {
            let at = return_in(&own.value).unwrap_or(own.value.at);
            return self.told("foreign_syntax", at, "no value to name", node.at);
        }
        if node.ty == Ty::unit() {
            return self.told("missing_value", own.value.at, "no value to name", node.at);
        }
        node
    }

    /// How many names a value of this type can have
    fn parts_named(&mut self, own: &Let, ty: &Ty) -> Vec<Ty> {
        let wrong = || own.names.iter().map(|_| Ty::Wrong).collect();
        if !own.apart {
            return vec![ty.clone()];
        }
        let parts = match ty {
            Ty::Wrong | Ty::Never => return wrong(),
            Ty::Tuple(parts) => parts.clone(),
            Ty::Point(count) => vec![Ty::Size(LENGTH); *count],
            _ => {
                self.tell("type_mismatch", own.value.at, "nothing to take apart");
                return wrong();
            }
        };
        if parts.len() != own.names.len() {
            self.tell("type_mismatch", own.names_at, "another number of parts");
            return wrong();
        }
        parts
    }

    /// Steps before the last one of a block, and that one
    fn block(
        &mut self,
        block: &Block,
        last: impl FnOnce(&mut Self, &Expr) -> Node,
        empty: impl FnOnce(&mut Self) -> Ty,
    ) -> Node {
        self.open();
        let mut steps = Vec::new();
        let mut value = None;
        for (at, step) in block.steps.iter().enumerate() {
            match step {
                Step::Let(own) => {
                    let node = self.bound(own);
                    let parts = self.parts_named(own, &node.ty);
                    let names = own.names.iter().zip(parts);
                    let places = names
                        .map(|((name, at), ty)| self.name(name, *at, ty, false, true))
                        .collect();
                    steps.push((places, node));
                }
                Step::Value(own) if at + 1 < block.steps.len() => {
                    let node = self.ignored(own);
                    steps.push((Vec::new(), node));
                }
                Step::Value(own) => {
                    value = Some(own);
                }
            }
        }
        let value = value.map(|own| last(self, own));
        let ty = match &value {
            Some(node) => node.ty.clone(),
            None => empty(self),
        };
        self.close();
        Node {
            at: block.at,
            ty,
            code: Code::Block(steps, value.map(Box::new)),
        }
    }

    /// A block whose value goes on
    fn valued_block(&mut self, block: &Block, want: Option<&Ty>) -> Node {
        self.block(block, |own, value| own.expr(value, want), |_| Ty::unit())
    }

    /// A step whose value nobody takes, so that it must not have one. What `dbg` gives back does not count
    fn ignored(&mut self, step: &Expr) -> Node {
        let at = step.at;
        match &step.kind {
            Kind::Block(block) => self.ignored_block(block),
            Kind::If(condition, then, other) if other.is_none() || !self.has_value(then) => {
                let condition = self.wanted(condition, &Ty::Bool, true);
                if other.is_none() && self.has_value(then) {
                    return self.told("missing_value", at, "no `else`", at);
                }
                let then = self.ignored_block(then);
                let other = other.as_ref().map(|own| Box::new(self.ignored(own)));
                Node {
                    at,
                    ty: Ty::unit(),
                    code: Code::If(Box::new(condition), Box::new(then), other),
                }
            }
            Kind::Match(value, arms) => self.choose(at, value, arms, |own, arm| own.ignored(arm)),
            Kind::For(rounds) => {
                let last = match rounds.body.steps.last() {
                    Some(Step::Value(own)) => Some(own.at),
                    _ => None,
                };
                let prints = rounds.with.is_none()
                    && !self.trial(|own| {
                        let before = own.problems.len();
                        own.rounds(at, rounds, None, true);
                        let new = &own.problems[before..];
                        new.iter().any(|own| {
                            own.code == "unused_value"
                                || (own.code == "ignored_failure" && last == Some(own.at))
                        })
                    });
                let before = self.problems.len();
                let node = self.rounds(at, rounds, None, prints);
                if self.problems.len() > before {
                    return Self::wrong(at);
                }
                if node.ty != Ty::unit() && node.ty != Ty::Wrong {
                    return self.told("unused_value", at, "a list that nobody takes", at);
                }
                node
            }
            Kind::Call { name, args, .. } if name.0 == "dbg" && args.len() < 2 => {
                let node = self.expr(step, None);
                if self.can_fail(&node.ty) {
                    self.tell("ignored_failure", at, "a failure that is only printed");
                }
                if let Some(at) = node.ty.open() {
                    return self.told("cannot_infer", at, "nothing tells the type", node.at);
                }
                self.dropped(node)
            }
            _ => {
                let before = self.problems.len();
                let node = self.expr(step, None);
                match &node.ty {
                    _ if self.problems.len() > before => node,
                    Ty::Wrong | Ty::Never => node,
                    Ty::Tuple(parts) if parts.is_empty() => node,
                    Ty::Result(_) => self.told("ignored_failure", at, "nobody looks at it", at),
                    ty => {
                        let why = format!("nobody takes this {ty:?}");
                        self.told("unused_value", at, why, at)
                    }
                }
            }
        }
    }

    fn ignored_block(&mut self, block: &Block) -> Node {
        self.block(block, |own, value| own.ignored(value), |_| Ty::unit())
    }

    /// The same without its value
    fn dropped(&self, node: Node) -> Node {
        Node {
            at: node.at,
            ty: Ty::unit(),
            code: Code::Block(vec![(Vec::new(), node)], None),
        }
    }

    /// Whether a block ends in something that somebody has to take
    fn has_value(&mut self, block: &Block) -> bool {
        let key = self.key(std::ptr::from_ref(block) as usize);
        if let Some(own) = self.types_of.get(&key) {
            return *own != Ty::unit();
        }
        let last = match block.steps.last() {
            Some(Step::Value(own)) => Some(own.at),
            _ => None,
        };
        let has_value = self.trial(|own| {
            let before = own.problems.len();
            own.ignored_block(block);
            let new = &own.problems[before..];
            new.iter().any(|own| {
                own.code == "unused_value"
                    || (own.code == "ignored_failure" && last == Some(own.at))
            })
        });
        let ty = if has_value { Ty::Never } else { Ty::unit() };
        self.types_of.insert(key, ty);
        has_value
    }

    /// The type of a value, without a word about errors in it
    fn type_alone(&mut self, value: &Expr) -> Ty {
        let key = self.key(std::ptr::from_ref(value) as usize);
        if let Some(own) = self.types_of.get(&key) {
            return own.clone();
        }
        let ty = self.trial(|own| own.expr(value, None).ty);
        self.types_of.insert(key, ty.clone());
        ty
    }

    /// A value or a block, together with the types of all names around it
    fn key(&self, place: usize) -> (usize, u64) {
        let mut hash = DefaultHasher::new();
        for own in self.scopes.iter().flatten() {
            own.name.hash(&mut hash);
            format!("{:?}", own.ty).hash(&mut hash);
        }
        (place, hash.finish())
    }

    /// Looks at something and forgets what was seen
    fn trial<T>(&mut self, look: impl FnOnce(&mut Self) -> T) -> T {
        let before = (
            self.problems.len(),
            self.warnings.len(),
            self.scopes.clone(),
            self.places,
            self.outside.iter().map(|own| own.3).collect::<Vec<_>>(),
            self.reads.clone(),
            self.given_up.len(),
        );
        let seen = look(self);
        self.given_up.truncate(before.6);
        self.problems.truncate(before.0);
        self.warnings.truncate(before.1);
        self.scopes = before.2;
        self.places = before.3;
        self.reads = before.5;
        for (own, read) in self.outside.iter_mut().zip(before.4) {
            own.3 = read;
        }
        seen
    }

    // ---------------------------------------------------------------- the end of a function

    /// The value of a function, which may be the plain one where the function can fail. Each branch is an end of its own
    fn ending(&mut self, value: &Expr, gives: &Ty) -> Node {
        let at = value.at;
        match &value.kind {
            Kind::Block(block) => self.ending_block(block, gives),
            Kind::If(condition, then, Some(other)) => {
                let condition = self.wanted(condition, &Ty::Bool, true);
                let then = self.ending_block(then, gives);
                let other = self.ending(other, gives);
                Node {
                    at,
                    ty: gives.clone(),
                    code: Code::If(Box::new(condition), Box::new(then), Some(Box::new(other))),
                }
            }
            Kind::Match(value, arms) => {
                self.choose(at, value, arms, |own, arm| own.ending(arm, gives))
            }
            _ => {
                let plain = match gives {
                    Ty::Result(of) => &**of,
                    own => own,
                };
                if *plain == Ty::unit() {
                    return self.ending_without_value(value, gives);
                }
                let is_wrapped = self.trial(|own| {
                    let node = own.expr(value, Some(gives));
                    matches!(node.ty, Ty::Result(_))
                });
                if is_wrapped {
                    return self.passed_on(value, gives);
                }
                if !matches!(gives, Ty::Result(_)) {
                    self.wanted(value, gives, false)
                } else {
                    let node = self.wanted(value, plain, false);
                    wrapped(node, gives)
                }
            }
        }
    }

    /// A `Result` at the end of a function. What it holds has only to fit there
    fn passed_on(&mut self, value: &Expr, gives: &Ty) -> Node {
        let mut node = self.expr(value, Some(gives));
        if let (Ty::Result(own), Ty::Result(of)) = (&node.ty, gives)
            && node.ty != *gives
            && own.fits(of)
        {
            node = Node {
                at: node.at,
                ty: gives.clone(),
                code: Code::As(Box::new(node)),
            };
        }
        self.fitted(node, gives, told_at(value))
    }

    fn ending_without_value(&mut self, value: &Expr, gives: &Ty) -> Node {
        let is_result = self.trial(|own| {
            let node = own.expr(value, Some(gives));
            matches!(&node.ty, Ty::Result(of) if **of == Ty::unit() || of.open().is_some() || **of == Ty::Never)
        });
        if is_result && matches!(gives, Ty::Result(_)) {
            return self.passed_on(value, gives);
        }
        let node = self.ignored(value);
        wrapped(node, gives)
    }

    fn ending_block(&mut self, block: &Block, gives: &Ty) -> Node {
        let end = Span {
            start: block.at.end - 1,
            end: block.at.end,
        };
        let empty = |own: &mut Self| {
            if !matches!(gives, Ty::Wrong)
                && *gives != Ty::unit()
                && *gives != Ty::result(Ty::unit())
            {
                own.tell("missing_value", end, "the block ends without a value");
            }
            gives.clone()
        };
        let mut node = self.block(block, |own, value| own.ending(value, gives), empty);
        if let Code::Block(_, None) = node.code
            && matches!(gives, Ty::Result(_))
        {
            node.ty = Ty::unit();
            node = wrapped(node, gives);
        }
        node
    }

    // ---------------------------------------------------------------- values

    /// A value that has to be of a type
    fn wanted(&mut self, value: &Expr, want: &Ty, whole_place: bool) -> Node {
        let node = self.expr(value, Some(want));
        let at = if whole_place {
            value.at
        } else {
            told_at(value)
        };
        self.fitted(node, want, at)
    }

    fn fitted(&mut self, node: Node, want: &Ty, at: Span) -> Node {
        if node.ty == *want {
            return node;
        }
        if !node.ty.fits(want) {
            let why = format!("{want:?} is wanted, and this is {:?}", node.ty);
            return self.told(node.ty.mismatch(want), at, why, node.at);
        }
        if matches!(node.ty, Ty::Wrong | Ty::Never) {
            return node;
        }
        // a bare `0` or zero tuple shows with the unit that its place gives it, while `Option` wraps outside of `dbg`
        let is_zero_tuple = |ty: &Ty| matches!(ty, Ty::Tuple(parts) if (2..=3).contains(&parts.len()) && parts.iter().all(|p| *p == Ty::Zero));
        if (node.ty == Ty::Zero || is_zero_tuple(&node.ty))
            && let Code::Print(inner, text) = node.code
        {
            let mut unit = want;
            while let Ty::Option(of) = unit {
                unit = of;
            }
            let target = match (&node.ty, unit) {
                (Ty::Zero, Ty::Size(_)) => Some(unit.clone()),
                (Ty::Tuple(parts), Ty::Point(n)) if parts.len() == *n => Some(Ty::Point(*n)),
                (Ty::Tuple(parts), Ty::Shape(shape)) if shape == "Move" && parts.len() == 3 => {
                    Some(Ty::Point(3))
                }
                _ => None,
            };
            let printed = if let Some(target) = target {
                let inner = self.fitted(*inner, &target, at);
                Node {
                    at: node.at,
                    ty: target,
                    code: Code::Print(Box::new(inner), text),
                }
            } else {
                Node {
                    at: node.at,
                    ty: node.ty,
                    code: Code::Print(inner, text),
                }
            };
            return if printed.ty == *want {
                printed
            } else {
                Node {
                    at: node.at,
                    ty: want.clone(),
                    code: Code::As(Box::new(printed)),
                }
            };
        }
        Node {
            at: node.at,
            ty: want.clone(),
            code: Code::As(Box::new(node)),
        }
    }

    /// Tells a type inside of another one that nothing says any more
    pub(super) fn closed(&mut self, ty: &Ty) {
        if let Some(at) = ty.open() {
            self.tell("cannot_infer", at, "nothing tells the type");
        }
    }

    /// The type for good, once nothing more can come from outside
    fn settled(&mut self, node: Node) -> Node {
        if let Some(at) = node.ty.open() {
            return self.told("cannot_infer", at, "nothing tells the type", node.at);
        }
        let ty = node.ty.settled();
        let at = node.at;
        self.fitted(node, &ty, at)
    }

    /// Values that have to be of one type
    fn joined(&mut self, nodes: Vec<(Node, Span)>) -> (Ty, Vec<Node>) {
        let mut ty: Option<Ty> = None;
        for (node, at) in &nodes {
            if node.ty == Ty::Wrong {
                // what the others have to be is no longer known
                ty = Some(Ty::Wrong);
                break;
            }
            let Some(before) = &ty else {
                ty = Some(node.ty.clone());
                continue;
            };
            match before.joined(&node.ty) {
                Some(both) => ty = Some(both),
                None => {
                    let before = before.settled();
                    self.tell(
                        node.ty.mismatch(&before),
                        *at,
                        format!("others are {before:?}"),
                    );
                    let nodes = nodes.into_iter().map(|(node, _)| node).collect();
                    return (before, nodes);
                }
            }
        }
        let ty = ty.unwrap_or(Ty::Never);
        let fit = |(node, at)| self.fitted(node, &ty, at);
        let nodes = nodes.into_iter().map(fit).collect();
        (ty, nodes)
    }

    fn expr(&mut self, value: &Expr, want: Option<&Ty>) -> Node {
        let node = self.expr_of_any_size(value, want);
        // only these make a type that nobody has written
        let makes_one = matches!(
            value.kind,
            Kind::List(_) | Kind::Tuple(_) | Kind::Call { .. } | Kind::For(_)
        );
        if makes_one && is_large(self.measure(&node.ty)) {
            return self.told("too_deep", value.at, "it holds too much", value.at);
        }
        node
    }

    fn expr_of_any_size(&mut self, value: &Expr, want: Option<&Ty>) -> Node {
        let at = value.at;
        let node = |ty, code| Node { at, ty, code };
        // a plain value goes where an option of it is wanted
        let plain = |fits: fn(&Ty) -> bool| {
            let mut own = want;
            while let Some(Ty::Option(of)) = own
                && !own.is_some_and(fits)
            {
                own = Some(of);
            }
            own.filter(|own| fits(own))
        };
        match &value.kind {
            Kind::Whole(0) => node(Ty::Zero, Code::Whole(0)),
            Kind::Whole(own) => node(Ty::Int, Code::Whole(*own)),
            Kind::Number(own) => node(PLAIN, Code::Size(*own, NUMBER, false)),
            Kind::Size(own, powers, rough) => {
                node(Ty::Size(*powers), Code::Size(*own, *powers, *rough))
            }
            Kind::Text(parts) => {
                let mut all = Vec::new();
                for part in parts {
                    all.push(match part {
                        TextPart::Letters(own) => Err(own.as_str().into()),
                        TextPart::Value(own) => {
                            let inner = self.expr(own, None);
                            let inner = self.settled(inner);
                            if !self.has_letters(&inner.ty) {
                                self.tell("type_mismatch", own.at, "it has no letters");
                            }
                            Ok(inner)
                        }
                    });
                }
                node(Ty::Text, Code::Text(all))
            }
            Kind::Name(name) => match name.as_str() {
                "true" | "false" => node(Ty::Bool, Code::Bool(name == "true")),
                "None" => match want {
                    Some(Ty::Option(of)) => node(Ty::option((**of).clone()), Code::Missing),
                    None | Some(Ty::Open(_) | Ty::Wrong) => {
                        node(Ty::option(Ty::Open(at)), Code::Missing)
                    }
                    Some(_) => {
                        self.told("cannot_infer", at, "nothing here says what is missing", at)
                    }
                },
                _ => self.read_name(name, at),
            },
            Kind::Case(of, name, args) => {
                let want = plain(|own| matches!(own, Ty::Enum(_)));
                self.case(at, of.as_ref(), name, args.as_deref(), want)
            }
            Kind::List(all) => {
                let outer_want = want;
                let want = match plain(|own| matches!(own, Ty::List(_))) {
                    Some(Ty::List(of)) => Some(&**of),
                    _ => None,
                };
                if all.is_empty() {
                    if want.is_none()
                        && let Some(expected) = outer_want
                        && !matches!(expected, Ty::Wrong | Ty::Open(_))
                    {
                        return self.told("cannot_infer", at, "nothing tells the list", at);
                    }
                    let of = want.cloned().unwrap_or(Ty::Open(at));
                    return node(Ty::list(of), Code::List(Vec::new()));
                }
                if let Some(of) = want {
                    let nodes: Vec<(Node, Span)> = all
                        .iter()
                        .map(|own| (self.expr(own, Some(of)), told_at(own)))
                        .collect();
                    // the first one says what the list holds, so that a wrong one makes the whole list wrong
                    let first = nodes[0].0.ty.clone();
                    if matches!(first, Ty::Result(_)) && !matches!(of, Ty::Result(_)) {
                        return self.told("ignored_failure", nodes[0].1, "it has no value yet", at);
                    }
                    if !first.fits(of) {
                        let nodes = nodes.into_iter().map(|own| own.0).collect();
                        return node(Ty::list(first), Code::List(nodes));
                    }
                    let (ty, nodes) = self.joined(nodes);
                    if ty == Ty::Wrong || of.open().is_some() || !ty.fits(of) {
                        return node(Ty::list(ty), Code::List(nodes));
                    }
                    // the elements become what the place wants before the list is made
                    let nodes = nodes.into_iter().map(|own| {
                        let at = own.at;
                        self.fitted(own, of, at)
                    });
                    let nodes = nodes.collect();
                    return node(Ty::list(of.clone()), Code::List(nodes));
                }
                let mut nodes: Vec<(Node, Span)> = Vec::new();
                let mut like = None;
                for own in all {
                    let node = self.expr(own, like.as_ref());
                    like = like.or_else(|| node.ty.hint());
                    nodes.push((node, told_at(own)));
                }
                for (own, place) in &nodes {
                    if own.ty == Ty::unit() {
                        return self.told("missing_value", *place, "no value for the list", at);
                    }
                }
                let first = nodes[0].0.ty.clone();
                let (ty, nodes) = self.joined(nodes);
                let ty = if ty == Ty::Wrong && first != Ty::Wrong {
                    first
                } else {
                    ty
                };
                self.closed(&ty);
                node(Ty::list(ty), Code::List(nodes))
            }
            Kind::Tuple(all) => self.tuple(
                at,
                all,
                plain(|own| matches!(own, Ty::Tuple(_) | Ty::Point(_))),
            ),
            Kind::Minus(inner) => {
                let own = self.expr(inner, want);
                let own = self.settled(own);
                let ty = own.ty.clone();
                let fine = matches!(ty, Ty::Int | Ty::Size(_) | Ty::Point(_) | Ty::Wrong)
                    || ty == Ty::Shape("Direction".into());
                if !fine {
                    return self.told("type_mismatch", inner.at, "nothing has a `-` here", at);
                }
                node(ty, Code::Minus(Box::new(own)))
            }
            Kind::Not(inner) => {
                let own = self.wanted(inner, &Ty::Bool, true);
                node(Ty::Bool, Code::Not(Box::new(own)))
            }
            Kind::Sign(sign, left, right) => self.sign(at, sign, left, right),
            Kind::Call { name, before, args } => self.call(at, name, before.as_deref(), args, want),
            Kind::Field(of, name) => self.field(at, of, name),
            Kind::Place(list, place) => {
                let list_node = self.expr(list, None);
                let list_node = self.settled(list_node);
                let place = self.wanted(place, &Ty::Int, true);
                match list_node.ty.clone() {
                    Ty::List(of) => node(*of, Code::Place(Box::new(list_node), Box::new(place))),
                    Ty::Wrong => Self::wrong(at),
                    _ => self.told("type_mismatch", list.at, "only a list has places", at),
                }
            }
            Kind::Ask(inner, sign) => {
                let want = want.map(|own| Ty::result(own.clone()));
                let own = self.expr(inner, want.as_ref());
                let of = match own.ty.clone() {
                    Ty::Result(of) => *of,
                    Ty::Wrong => return Self::wrong(at),
                    _ => return self.told("bad_question_mark", *sign, "this cannot fail", at),
                };
                if let Some(gives) = &self.gives
                    && !matches!(gives, Ty::Result(_) | Ty::Wrong)
                {
                    self.tell("bad_question_mark", *sign, "the function cannot fail");
                    return Self::wrong(at);
                }
                node(of, Code::Ask(Box::new(own)))
            }
            Kind::Block(block) => self.valued_block(block, want),
            Kind::If(condition, then, other) => {
                let condition = Box::new(self.wanted(condition, &Ty::Bool, true));
                let then_node = self.valued_block(then, want);
                let Some(other) = other else {
                    if then_node.ty != Ty::unit() && then_node.ty != Ty::Never {
                        if then_node.ty != Ty::Wrong {
                            self.tell("missing_value", at, "no `else`");
                        }
                        return Self::wrong(at);
                    }
                    return node(Ty::unit(), Code::If(condition, Box::new(then_node), None));
                };
                let like = want.cloned().or_else(|| then_node.ty.hint());
                let other_node = self.expr(other, like.as_ref());
                let units = [&then_node, &other_node].map(|own| own.ty == Ty::unit());
                if units[0] != units[1]
                    && !matches!(then_node.ty, Ty::Never | Ty::Wrong)
                    && !matches!(other_node.ty, Ty::Never | Ty::Wrong)
                {
                    let place = if units[0] {
                        then_node.at
                    } else {
                        other_node.at
                    };
                    return self.told("missing_value", place, "a branch without a value", at);
                }
                let places = [block_told_at(then), told_at(other)];
                let nodes = [then_node, other_node].into_iter().zip(places).collect();
                let (ty, mut nodes) = self.joined(nodes);
                let other = nodes.pop().map(Box::new);
                let then = nodes.pop().map(Box::new);
                match then {
                    Some(then) => node(ty, Code::If(condition, then, other)),
                    None => Self::wrong(at),
                }
            }
            Kind::Match(of, arms) => {
                let mut like = want.cloned();
                self.choose(at, of, arms, move |own, arm| {
                    let node = own.expr(arm, like.as_ref());
                    like = like.take().or_else(|| node.ty.hint());
                    node
                })
            }
            Kind::For(rounds) => self.rounds(at, rounds, want, false),
            Kind::Return(value) => {
                let Some(gives) = self.gives.clone() else {
                    return self.told("foreign_syntax", at, "nothing to return from", at);
                };
                let inner = match value {
                    Some(own) => self.ending(own, &gives),
                    None => {
                        let nothing = Node {
                            at,
                            ty: Ty::unit(),
                            code: Code::Tuple(Vec::new()),
                        };
                        if gives == Ty::unit() || gives == Ty::result(Ty::unit()) {
                            wrapped(nothing, &gives)
                        } else {
                            return self.told("missing_value", at, "nothing is returned", at);
                        }
                    }
                };
                node(Ty::Never, Code::Return(Box::new(inner)))
            }
        }
    }

    /// Whether a value can stand in a text
    fn has_letters(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Enum(_) => self.is_plain_enum(ty),
            Ty::Int | Ty::Size(_) | Ty::Bool | Ty::Text | Ty::Point(_) | Ty::Wrong => true,
            _ => false,
        }
    }

    fn is_plain_enum(&self, ty: &Ty) -> bool {
        matches!(ty, Ty::Enum(at) if self.enums[*at].cases.iter().all(|own| own.fields.is_empty()))
    }

    /// `(a, b)`: lengths make a point, and everything else a tuple
    fn tuple(&mut self, at: Span, all: &[Expr], want: Option<&Ty>) -> Node {
        let length = Ty::Size(LENGTH);
        let point = Node {
            at,
            ty: Ty::Point(all.len()),
            code: Code::Wrong,
        };
        match want {
            Some(Ty::Tuple(parts)) if parts.len() == all.len() => {
                let nodes = all.iter().zip(parts);
                let nodes = nodes
                    .map(|(own, want)| self.wanted(own, want, false))
                    .collect();
                return Node {
                    ty: Ty::Tuple(parts.clone()),
                    code: Code::Tuple(nodes),
                    ..point
                };
            }
            Some(Ty::Point(count)) if *count == all.len() => {
                let nodes = all.iter().map(|own| self.wanted(own, &length, false));
                let nodes = nodes.collect();
                return Node {
                    code: Code::Tuple(nodes),
                    ..point
                };
            }
            _ => {}
        }
        let nodes: Vec<Node> = all.iter().map(|own| self.expr(own, None)).collect();
        for own in &nodes {
            self.closed(&own.ty);
        }
        for (node, own) in nodes.iter().zip(all) {
            if node.ty == Ty::unit() {
                return self.told("missing_value", own.at, "a part without a value", at);
            }
        }
        let is_length = |own: &Node| own.ty == length;
        let is_number = |own: &Node| matches!(own.ty, Ty::Zero | Ty::Int) || own.ty == PLAIN;
        let is_point = (2..=3).contains(&nodes.len())
            && nodes.iter().any(is_length)
            && nodes.iter().all(|own| is_length(own) || is_number(own));
        if is_point {
            let places = all.iter().map(told_at);
            let nodes: Vec<Node> = nodes
                .into_iter()
                .zip(places)
                .map(|(node, at)| self.fitted(node, &length, at))
                .collect();
            if nodes.iter().any(|own| own.ty == Ty::Wrong) {
                return Self::wrong(at);
            }
            return Node {
                code: Code::Tuple(nodes),
                ..point
            };
        }
        Node {
            at,
            ty: Ty::Tuple(nodes.iter().map(|own| own.ty.clone()).collect()),
            code: Code::Tuple(nodes),
        }
    }

    fn sign(&mut self, at: Span, sign: &'static str, left: &Expr, right: &Expr) -> Node {
        let node = |ty, code| Node { at, ty, code };
        if sign == "&&" || sign == "||" {
            let first = Box::new(self.wanted(left, &Ty::Bool, true));
            let second = Box::new(self.wanted(right, &Ty::Bool, true));
            return node(Ty::Bool, Code::Sign(sign, first, second));
        }
        let mut first = self.expr(left, None);
        // `fit == .Loose` takes the enum from the other side
        let want = matches!(first.ty, Ty::Enum(_)).then(|| first.ty.clone());
        let mut second = self.expr(right, want.as_ref());
        if want.is_none()
            && let (Kind::Case(None, ..), Ty::Enum(_)) = (&left.kind, &second.ty)
        {
            self.problems
                .retain(|own| own.at != first.at || own.code != "cannot_infer");
            first = self.expr(left, Some(&second.ty));
        }
        if has_wrong(&first.ty)
            || has_wrong(&second.ty)
            || matches!(first.ty, Ty::Never)
            || matches!(second.ty, Ty::Never)
        {
            return match sign {
                "+" | "-" | "*" | "/" | "%" => Self::wrong(at),
                _ => node(Ty::Bool, Code::Wrong),
            };
        }
        for (own, value) in [(&first, left), (&second, right)] {
            if matches!(own.ty, Ty::Result(_)) {
                return self.told("ignored_failure", value.at, "it has no value yet", at);
            }
        }
        let is_whole = |own: &Node| matches!(own.ty, Ty::Zero | Ty::Int);
        let wholes = is_whole(&first) && is_whole(&second);
        let powers = first.ty.powers().zip(second.ty.powers());
        let direction = Ty::Shape("Direction".into());
        match sign {
            "*" | "/" => {
                let times = if sign == "*" { 1 } else { -1 };
                if let Some((own, other)) = powers {
                    let Some(powers) = own.with(other, times) else {
                        return self.told("unit_mismatch", at, "a power is too large", at);
                    };
                    let (first, second) = (self.settled(first), self.settled(second));
                    let ty = if wholes && sign == "*" {
                        Ty::Int
                    } else {
                        Ty::Size(powers)
                    };
                    return node(ty, Code::Sign(sign, Box::new(first), Box::new(second)));
                }
                let by = |own: &Ty, other: &Ty| match (own, other) {
                    (Ty::Point(count), other) if other.powers() == Some(NUMBER) => {
                        Some(Ty::Point(*count))
                    }
                    (own, Ty::Size(LENGTH)) if *own == direction && sign == "*" => {
                        Some(Ty::Point(3))
                    }
                    _ => None,
                };
                let ty = by(&first.ty, &second.ty)
                    .or_else(|| by(&second.ty, &first.ty).filter(|_| sign == "*"));
                if let Some(ty) = ty {
                    let (first, second) = (self.settled(first), self.settled(second));
                    return node(ty, Code::Sign(sign, Box::new(first), Box::new(second)));
                }
            }
            _ => {
                let compares = !["+", "-", "%"].contains(&sign);
                let orders = compares && sign != "==" && sign != "!=";
                if powers.is_some() {
                    let Some(both) = self.one_size(&mut first, &mut second, left, right, at) else {
                        return Self::wrong(at);
                    };
                    let ty = if compares { Ty::Bool } else { both };
                    return node(ty, Code::Sign(sign, Box::new(first), Box::new(second)));
                }
                let same = first.ty == second.ty;
                let fine = match (&first.ty, compares) {
                    (Ty::Point(_), false) => same && sign != "%",
                    (Ty::Bool | Ty::Text, true) => same && !orders,
                    (Ty::Enum(_), true) => same && !orders && self.is_plain_enum(&first.ty),
                    _ => false,
                };
                if fine {
                    let ty = if compares { Ty::Bool } else { first.ty.clone() };
                    return node(ty, Code::Sign(sign, Box::new(first), Box::new(second)));
                }
            }
        }
        if let Some(open) = first.ty.open().or_else(|| second.ty.open()) {
            return self.told("cannot_infer", open, "nothing tells the type", at);
        }
        let why = format!("`{sign}` between {:?} and {:?}", first.ty, second.ty);
        self.told("type_mismatch", at, why, at)
    }

    /// Makes one type of two numbers or quantities. Nothing if an error has been told
    fn one_size(
        &mut self,
        first: &mut Node,
        second: &mut Node,
        left: &Expr,
        right: &Expr,
        at: Span,
    ) -> Option<Ty> {
        let ty = match (&first.ty, &second.ty) {
            (Ty::Zero, Ty::Zero) => Ty::Int,
            (own, other) => match own.joined(other) {
                Some(both) => both,
                None => {
                    let (own, other) = (own.powers(), other.powers());
                    if own == Some(NUMBER) {
                        self.tell("missing_unit", left.at, "the other one is a quantity");
                    } else if other == Some(NUMBER) {
                        self.tell("missing_unit", right.at, "the other one is a quantity");
                    } else {
                        self.tell("unit_mismatch", at, "two kinds of quantities");
                    }
                    return None;
                }
            },
        };
        let take = |own: &mut Node| std::mem::replace(own, Self::wrong(at));
        *first = self.fitted(take(first), &ty, left.at);
        *second = self.fitted(take(second), &ty, right.at);
        Some(ty)
    }

    fn field(&mut self, at: Span, of: &Expr, name: &Named) -> Node {
        let own = self.expr(of, None);
        let own = self.settled(own);
        match &own.ty {
            Ty::Wrong | Ty::Never => return Self::wrong(at),
            Ty::Point(count) => {
                let place = ["x", "y", "z"].iter().position(|own| *own == name.0);
                return match place.filter(|own| own < count) {
                    Some(place) => Node {
                        at,
                        ty: Ty::Size(LENGTH),
                        code: Code::Field(Box::new(own), place),
                    },
                    None if self.method_exists(&name.0) && self.works_on(&name.0, &own.ty) => {
                        self.call_checked(at, name, own, of)
                    }
                    None => self.told("unknown_field", name.1, "a point has no such part", at),
                };
            }
            Ty::Record(record) => {
                let fields = &self.records[*record].fields;
                if let Some(place) = fields.iter().position(|own| own.0 == name.0) {
                    let ty = fields[place].1.clone();
                    self.fields_read.insert((*record, place));
                    return Node {
                        at,
                        ty,
                        code: Code::Field(Box::new(own), place),
                    };
                }
                if !self.file.functions.iter().any(|own| own.name.0 == name.0) {
                    return self.told("unknown_field", name.1, "no such field", at);
                }
            }
            _ => {}
        }
        self.call_checked(at, name, own, of)
    }

    fn is_own_function(&self, name: &str) -> bool {
        self.file.functions.iter().any(|own| own.name.0 == name)
    }

    /// `x.f` without brackets, where `f` takes nothing else
    fn call_checked(&mut self, at: Span, name: &Named, _: Node, of: &Expr) -> Node {
        // `dbg` shows the text of its value, so it needs the brackets around that. `ok_or` needs its reason
        if ["dbg", "ok_or"].contains(&name.0.as_str()) && !self.is_own_function(&name.0) {
            return self.told("unknown_call", name.1, name.0.clone(), at);
        }
        self.call(at, name, Some(of), &[], None)
    }

    fn rounds(&mut self, at: Span, own: &tree::Loop, want: Option<&Ty>, dropped: bool) -> Node {
        let (over, element) = match &own.over {
            Over::Range(low, high, whole) => {
                let low = self.wanted(low, &Ty::Int, false);
                let high = self.wanted(high, &Ty::Int, false);
                (Err((low, high, *whole)), Ty::Int)
            }
            Over::List(list) => {
                let node = self.expr(list, None);
                let node = self.settled(node);
                let ty = match &node.ty {
                    Ty::List(of) => (**of).clone(),
                    Ty::Wrong => Ty::Wrong,
                    _ => {
                        self.tell("type_mismatch", list.at, "a range or a list is wanted");
                        Ty::Wrong
                    }
                };
                (Ok(node), ty)
            }
        };
        let hands_on = match want {
            Some(ty) if !matches!(ty, Ty::Open(_)) => Some(ty.clone()),
            _ => None,
        };
        let start = own.with.as_ref().map(|(name, start)| {
            let node = self.expr(start, hands_on.as_ref());
            let node = match &hands_on {
                Some(ty) if node.ty.fits(ty) => self.fitted(node, ty, start.at),
                _ => self.settled(node),
            };
            (name, node)
        });

        let loop_depth = self.scopes.len();
        self.open();
        let parts = if own.apart {
            match &element {
                Ty::Tuple(parts) if parts.len() == own.names.len() => parts.clone(),
                Ty::Point(count) if *count == own.names.len() => vec![Ty::Size(LENGTH); *count],
                Ty::Wrong => vec![Ty::Wrong; own.names.len()],
                _ => {
                    self.tell("type_mismatch", own.names_at, "another number of parts");
                    vec![Ty::Wrong; own.names.len()]
                }
            }
        } else {
            vec![element]
        };
        let names: Vec<Option<usize>> = own
            .names
            .iter()
            .zip(parts)
            .map(|((name, at), ty)| self.name(name, *at, ty, false, false))
            .collect();
        let with = start.map(|(name, node)| {
            let place = self.name(&name.0, name.1, node.ty.clone(), false, false);
            (place.unwrap_or_default(), node)
        });
        let only = own
            .only
            .as_ref()
            .map(|only| self.wanted(only, &Ty::Bool, false));
        self.loops.push(loop_depth);
        let (ty, body) = if let Some((_, start)) = &with {
            let ty = start.ty.clone();
            let end = Span {
                start: own.body.at.end - 1,
                end: own.body.at.end,
            };
            let (last, empty) = (ty.clone(), ty.clone());
            let body = self.block(
                &own.body,
                move |this, value| this.wanted(value, &last, false),
                move |this| {
                    this.tell("missing_value", end, "a round hands on nothing");
                    empty
                },
            );
            (ty, body)
        } else if dropped {
            (Ty::unit(), self.ignored_block(&own.body))
        } else {
            let of = match want {
                Some(Ty::List(of)) if !matches!(**of, Ty::Open(_)) => Some(&**of),
                _ => None,
            };
            let body = self.valued_block(&own.body, of);
            let body = match of {
                Some(of) if body.ty.fits(of) => self.fitted(body, of, block_told_at(&own.body)),
                _ => body,
            };
            if body.ty == Ty::Never && return_in_block(&own.body).is_some() {
                let at = return_in_block(&own.body).unwrap_or(own.body.at);
                self.tell("foreign_syntax", at, "a list of no values");
            }
            if body.ty == Ty::unit() {
                (Ty::unit(), body)
            } else {
                (Ty::list(body.ty.clone()), body)
            }
        };
        self.loops.pop();
        self.close();
        Node {
            at,
            ty,
            code: Code::For(Box::new(Rounds {
                names,
                apart: own.apart,
                over,
                only,
                with,
                body,
            })),
        }
    }
}

/// The `return` that a value ends in
fn return_in_block(block: &Block) -> Option<Span> {
    match block.steps.last()? {
        Step::Value(own) => return_in(own),
        Step::Let(_) => None,
    }
}

fn return_in(value: &Expr) -> Option<Span> {
    match &value.kind {
        Kind::Return(_) => Some(value.at),
        Kind::Block(own) => return_in_block(own),
        _ => None,
    }
}

/// Whether a type holds more than 100 values side by side, or more than 32 inside of each other
fn is_large((side, deep): (usize, usize)) -> bool {
    side > 100 || deep > 32
}

/// The type of a part of a value, or of all of it
fn part_of(ty: &Ty, part: Option<usize>) -> Ty {
    match (part, ty) {
        (None, ty) => ty.clone(),
        (Some(at), Ty::Tuple(parts)) => parts.get(at).cloned().unwrap_or(Ty::Wrong),
        (Some(_), Ty::Point(_)) => Ty::Size(LENGTH),
        _ => Ty::Wrong,
    }
}

/// `Ok` around a value, where a function can fail and ends in a plain one
fn wrapped(node: Node, gives: &Ty) -> Node {
    if !matches!(gives, Ty::Result(_)) || matches!(node.ty, Ty::Never | Ty::Wrong) {
        return Node {
            ty: gives.clone(),
            ..node
        };
    }
    Node {
        at: node.at,
        ty: gives.clone(),
        code: Code::Ok(Box::new(node)),
    }
}

/// Whether a type is `Wrong` or contains `Wrong` inside a tuple, list, option, or result
fn has_wrong(ty: &Ty) -> bool {
    match ty {
        Ty::Wrong => true,
        Ty::Tuple(parts) => parts.iter().any(has_wrong),
        Ty::List(of) | Ty::Option(of) | Ty::Result(of) => has_wrong(of),
        _ => false,
    }
}

/// Where a reader looks for the value: at the last line of a block
fn told_at(value: &Expr) -> Span {
    match &value.kind {
        Kind::Block(block) => block_told_at(block),
        _ => value.at,
    }
}

fn block_told_at(block: &Block) -> Span {
    match block.steps.last() {
        Some(Step::Value(own)) => told_at(own),
        _ => block.at,
    }
}

/// The powers of a square, a cube, or a root of another quantity
fn powers_times(powers: Powers, times: i32) -> Option<Powers> {
    NUMBER.with(powers, times)
}
