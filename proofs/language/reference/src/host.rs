//! What the product offers to a program, read from the list that `feruscad calls` prints
//!
//! The list gives names and types. What the calls do is told apart in `shapes`, for the few that a formula describes

use std::collections::{BTreeMap, BTreeSet};

use crate::calls::by_name;
use crate::code::{Choice, Fields};
use crate::parser::{Listed, listed};
use crate::tree::{TypeKind, TypeName};
use crate::types::{FIRST_ENUMS, PLAIN, Ty};
use crate::units::{self, NUMBER};

/// The output of `feruscad calls` without the explanations
pub const LIST: &str = include_str!("../calls.txt");

/// The parameters that always need their names, which neither the page nor `feruscad calls` tells, keyed as
/// `<call line> :: <index> <param>`
pub const NAMES: &str = include_str!("../names.txt");

/// The first line about the language itself. Those are written out in `check::calls`, as many of them take any type
const LANGUAGE_BEGINS: &str = "abs(x: Q)";

/// A function of the product
#[derive(Clone, Debug)]
pub struct Head {
    /// Its name
    pub name: String,
    /// What it takes
    pub params: Vec<(String, Ty)>,
    /// What it gives
    pub gives: Ty,
    /// Which of its parameters always need their names
    pub by_name: Vec<bool>,
    /// Whether it is a field, which is read behind a dot and is no function
    pub is_field: bool,
}

/// All that the product offers
#[derive(Clone, Debug, Default)]
pub struct Host {
    /// Functions, and fields of its records as functions of one value
    pub heads: Vec<Head>,
    /// Enums, the first ones in the table of a program
    pub enums: Vec<Choice>,
    /// Types that only calls look into
    pub shapes: BTreeSet<String>,
    /// For each case with values, which of them always need their names
    pub names: BTreeMap<(usize, String), Vec<bool>>,
    /// Names such as `GROUND`
    pub constants: BTreeMap<String, Ty>,
}

impl Host {
    /// Whether some call takes a value of this enum, so that a program would write one
    pub fn takes(&self, which: usize) -> bool {
        let holds = |own: &(String, Ty)| {
            let mut own = &own.1;
            while let Ty::Option(of) | Ty::List(of) = own {
                own = of;
            }
            *own == Ty::Enum(which)
        };
        self.heads.iter().any(|own| own.params.iter().any(holds))
    }

    /// Reads the list
    ///
    /// # Panics
    ///
    /// Panics when a line of the list has a form that nobody expected
    pub fn new() -> Self {
        let names: BTreeSet<&str> = NAMES.lines().collect();
        let lines = LIST
            .lines()
            .take_while(|own| !own.starts_with(LANGUAGE_BEGINS));
        let lines: Vec<(Listed, Vec<bool>)> = lines
            .map(|own| {
                let line = listed(own).unwrap_or_else(|why| panic!("{own}: {why:?}"));
                (line, by_name(own, &names))
            })
            .collect();
        let mut host = Self {
            // Ty::fits accepts lengths for these first two enums
            enums: FIRST_ENUMS
                .map(|name| Choice {
                    name: name.into(),
                    cases: Vec::new(),
                })
                .into(),
            ..Self::default()
        };
        for (line, _) in &lines {
            if let Listed::Case(of, ..) = line
                && !host.enums.iter().any(|own| own.name == *of)
            {
                host.enums.push(Choice {
                    name: of.clone(),
                    cases: Vec::new(),
                });
            }
        }
        for (line, by_name) in lines {
            match line {
                Listed::Function(name, params, gives) => {
                    let params = host.fields(params);
                    let gives = host.type_of(&gives);
                    host.heads.push(Head {
                        name,
                        params,
                        gives,
                        by_name,
                        is_field: false,
                    });
                }
                Listed::Field(of, name, ty) => {
                    host.shapes.insert(of.clone());
                    let gives = host.type_of(&ty);
                    host.heads.push(Head {
                        name,
                        params: vec![("value".into(), Ty::Shape(of))],
                        gives,
                        by_name: vec![false],
                        is_field: true,
                    });
                }
                Listed::Constant(name, ty) => {
                    let ty = host.type_of(&ty);
                    host.constants.insert(name, ty);
                }
                Listed::Case(of, name, fields) => {
                    let fields = host.fields(fields);
                    let at = host.enums.iter().position(|own| own.name == of);
                    if let Some(at) = at {
                        host.names.insert((at, name.clone()), by_name);
                        let own = &mut host.enums[at];
                        own.cases.push(Fields { name, fields });
                    }
                }
            }
        }
        host.shapes.insert("Printer".into());
        host
    }

    fn fields(
        &mut self,
        fields: Vec<((String, crate::lexer::Span), TypeName)>,
    ) -> Vec<(String, Ty)> {
        let fields = fields.into_iter();
        fields
            .map(|((name, _), ty)| (name, self.type_of(&ty)))
            .collect()
    }

    fn type_of(&mut self, ty: &TypeName) -> Ty {
        match &ty.kind {
            TypeKind::Tuple(parts) => {
                Ty::Tuple(parts.iter().map(|own| self.type_of(own)).collect())
            }
            TypeKind::Product(factors) => {
                let powers = factors.iter().try_fold(NUMBER, |powers, (one, times)| {
                    powers.with(self.type_of(one).powers()?, *times)
                });
                Ty::Size(powers.unwrap_or(NUMBER))
            }
            TypeKind::Name(name, inside) => {
                if let Some(own) = units::KINDS.iter().find(|own| own.0 == name) {
                    return Ty::Size(own.1);
                }
                if let Some(at) = self.enums.iter().position(|own| own.name == *name) {
                    return Ty::Enum(at);
                }
                match (name.as_str(), &inside[..]) {
                    ("List", [of]) => Ty::list(self.type_of(of)),
                    ("Option", [of]) => Ty::option(self.type_of(of)),
                    ("Result", [of]) => Ty::result(self.type_of(of)),
                    ("Int", _) => Ty::Int,
                    ("Number", _) => PLAIN,
                    ("Bool", _) => Ty::Bool,
                    ("Text", _) => Ty::Text,
                    ("Point2", _) => Ty::Point(2),
                    ("Point3", _) => Ty::Point(3),
                    ("Fault", _) => Ty::Fault,
                    _ => {
                        self.shapes.insert(name.clone());
                        Ty::Shape(name.clone())
                    }
                }
            }
        }
    }
}
