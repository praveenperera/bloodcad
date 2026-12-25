//! `match`: which arm takes which value, and whether one is missing

use super::{Checker, told_at};
use crate::code::{Code, Node, Shape};
use crate::lexer::Span;
use crate::tree::{Arm, Expr, Pattern, PatternKind};
use crate::types::Ty;

/// A case with the names and types of what it holds
type CaseOf = (String, Vec<(String, Ty)>);

impl Checker<'_> {
    pub(super) fn choose(
        &mut self,
        at: Span,
        value: &Expr,
        arms: &[Arm],
        mut each: impl FnMut(&mut Self, &Expr) -> Node,
    ) -> Node {
        if arms.is_empty() {
            return self.told("missing_arm", value.at, "no case has an arm", at);
        }
        let of = self.expr(value, None);
        let of = self.settled(of);
        let mut rows: Vec<Vec<Shape>> = Vec::new();
        let mut nodes = Vec::new();
        let mut shapes = Vec::new();
        let mut sound = of.ty != Ty::Wrong;
        for arm in arms {
            self.open();
            let before = self.problems.len();
            let several = arm.patterns.len() > 1;
            let own: Vec<Shape> = arm
                .patterns
                .iter()
                .map(|pattern| self.shape(pattern, &of.ty, several))
                .collect();
            sound &= self.problems.len() == before;
            if sound {
                let news = own
                    .iter()
                    .any(|one| is_new(&rows, std::slice::from_ref(one)));
                if !news {
                    self.tell("unreachable_arm", arm.patterns[0].at, "nothing gets here");
                }
                // no name says that nobody looks at the failure
                for one in &own {
                    let mut places = Vec::new();
                    unnamed(one, &mut places);
                    for at in places {
                        let row = [only(one, at)];
                        if self.loses(&rows, &row, std::slice::from_ref(&of.ty), false) {
                            self.tell("must_be_used", at, "something could get lost in it");
                            self.mark_failed_fields(&of.ty, one);
                        }
                    }
                }
                rows.extend(own.iter().map(|one| vec![one.clone()]));
            }
            nodes.push((each(self, &arm.value), told_at(&arm.value)));
            shapes.push(own);
            self.close();
        }
        if sound && is_new(&rows, &[Shape::Any(at)]) {
            self.tell("missing_arm", value.at, "a case has no arm");
        }
        let gives = |own: &Node| !matches!(own.ty, Ty::Never | Ty::Wrong) && own.ty != Ty::unit();
        if nodes.iter().any(|(own, _)| gives(own))
            && let Some((_, place)) = nodes.iter().find(|(own, _)| own.ty == Ty::unit())
        {
            return self.told("missing_value", *place, "an arm without a value", at);
        }
        let (ty, nodes) = self.joined(nodes);
        Node {
            at,
            ty,
            code: Code::Match(Box::new(of), shapes.into_iter().zip(nodes).collect()),
        }
    }

    /// Whether a `_` in the row takes a failure that no row above it names
    fn loses(&self, above: &[Vec<Shape>], row: &[Shape], types: &[Ty], failed: bool) -> bool {
        let (Some((first, rest)), Some((ty, types))) = (row.split_first(), types.split_first())
        else {
            return failed && above.is_empty();
        };
        let cases = self.cases_of(ty).1;
        let case = |own: &Shape| match own {
            Shape::Case(_, which, _) => Some(*which),
            _ => None,
        };
        // nobody above looks into it, so all that it can hold is taken as one
        let is_whole = !above.iter().any(|own| case(&own[0]).is_some());
        if case(first).is_none() && (cases.is_empty() || is_whole) {
            let mut same: Vec<Vec<Shape>> = Vec::new();
            for own in above {
                if is_any(&own[0]) || own[0] == *first {
                    same.push(own[1..].to_vec());
                }
            }
            let failed = failed || is_unnamed(first) && self.can_fail(ty);
            return self.loses(&same, rest, types, failed);
        }
        cases.iter().enumerate().any(|(which, (name, fields))| {
            let inner = match first {
                Shape::Case(_, own, inner) if *own == which => inner.clone(),
                Shape::Case(..) => return false,
                other => vec![other.clone(); fields.len()],
            };
            let rows = above.iter().filter_map(|own| {
                let inner = match &own[0] {
                    Shape::Case(_, own, inner) if *own == which => inner.clone(),
                    own if is_any(own) => vec![own.clone(); fields.len()],
                    _ => return None,
                };
                Some(inner.into_iter().chain(own[1..].iter().cloned()).collect())
            });
            let rows: Vec<Vec<Shape>> = rows.collect();
            let row: Vec<Shape> = inner.into_iter().chain(rest.iter().cloned()).collect();
            let inside = fields.iter().map(|own| own.1.clone());
            let types: Vec<Ty> = inside.chain(types.iter().cloned()).collect();
            // `Err(_)` names the failure, and a `_` for all of it does not
            let is_failure = matches!(ty, Ty::Result(_)) && name == "Err";
            let failed = failed || is_failure && is_unnamed(first);
            self.loses(&rows, &row, &types, failed)
        })
    }

    fn shape(&mut self, pattern: &Pattern, ty: &Ty, several: bool) -> Shape {
        let at = pattern.at;
        match (&pattern.kind, ty) {
            (PatternKind::Any, _) => Shape::Any(at),
            (PatternKind::Name(name), _) => {
                if several {
                    self.tell("unexpected_token", at, "one of several patterns has a name");
                    return Shape::Any(at);
                }
                let place = self.name(name, at, ty.clone(), false, false);
                place.map_or(Shape::Any(at), Shape::Named)
            }
            // names still count, so that nothing is said about them
            (PatternKind::Case { parts, .. }, Ty::Wrong) => {
                for (_, own) in parts.iter().flatten() {
                    self.shape(own, &Ty::Wrong, several);
                }
                Shape::Any(at)
            }
            (_, Ty::Wrong) => Shape::Any(at),
            (PatternKind::Whole(own), Ty::Int) => Shape::Whole(*own),
            (PatternKind::Text(own), Ty::Text) => Shape::Text(own.clone()),
            (PatternKind::Bool(own), Ty::Bool) => {
                Shape::Case(vec![0, 0], usize::from(*own), Vec::new())
            }
            (
                PatternKind::Case {
                    of,
                    name,
                    parts,
                    open,
                },
                Ty::Option(_) | Ty::Result(_) | Ty::Enum(_),
            ) => {
                let (type_name, cases) = self.cases_of(ty);
                if let Some(of) = of
                    && of.0 != type_name
                {
                    self.tell("type_mismatch", of.1, "a case of another enum");
                    return Shape::Any(at);
                }
                let Some(which) = cases.iter().position(|own| own.0 == name.0) else {
                    self.tell("unknown_case", name.1, name.0.clone());
                    return Shape::Any(at);
                };
                let counts = cases.iter().map(|own| own.1.len()).collect();
                let fields = cases[which].1.clone();
                let mut inner = vec![Shape::Any(name.1); fields.len()];
                for (at, _) in fields
                    .iter()
                    .enumerate()
                    .filter(|own| own.1.0.starts_with('_'))
                {
                    // its name gives it up already
                    inner[at] = Shape::Named(self.places);
                    self.places += 1;
                }
                let mut given = vec![false; fields.len()];
                // looking at a case of an enum means its other fields must also be read somewhere
                if let Ty::Enum(of) = ty {
                    self.enums_read.insert(*of);
                }
                for (field, own) in parts.iter().flatten() {
                    let (named, told) = match (field, &own.kind) {
                        (Some((name, at)), _) => (name.as_str(), *at),
                        (None, _) if fields.len() == 1 => (fields[0].0.as_str(), own.at),
                        (None, PatternKind::Name(name)) => (name.as_str(), own.at),
                        (None, _) => ("_", own.at),
                    };
                    let Some(place) = fields.iter().position(|own| own.0 == named) else {
                        self.tell("unknown_field", told, "the case holds no such value");
                        return Shape::Any(at);
                    };
                    if let Ty::Enum(of) = ty {
                        self.case_fields_read.insert((*of, which, place));
                    }
                    given[place] = true;
                    inner[place] = self.shape(own, &fields[place].1, several);
                }
                if parts.is_some() && !open && given.contains(&false) {
                    self.tell("missing_argument", name.1, "the pattern leaves a value out");
                }
                Shape::Case(counts, which, inner)
            }
            _ => {
                self.tell("type_mismatch", at, format!("the value is {ty:?}"));
                Shape::Any(at)
            }
        }
    }

    /// Marks fields on the way to a failure as read when the arm itself is already blamed
    fn mark_failed_fields(&mut self, ty: &Ty, shape: &Shape) {
        match ty {
            Ty::Option(inner) => match shape {
                Shape::Case(_, 1, fields) => {
                    if let Some(field) = fields.first() {
                        self.mark_failed_fields(inner, field);
                    }
                }
                Shape::Any(_) => self.mark_failed_fields(inner, shape),
                _ => {}
            },
            Ty::Result(inner) => match shape {
                Shape::Case(_, 0, fields) => {
                    if let Some(field) = fields.first() {
                        self.mark_failed_fields(inner, field);
                    }
                }
                Shape::Any(_) => self.mark_failed_fields(inner, shape),
                _ => {}
            },
            Ty::Enum(of) => {
                let of = *of;
                let cases = self.enums[of].cases.clone();
                match shape {
                    Shape::Case(_, which, inner) => {
                        for (at, field_shape) in inner.iter().enumerate() {
                            if let Some((_, field_ty)) = cases[*which].fields.get(at)
                                && self.can_fail(field_ty)
                            {
                                self.case_fields_read.insert((of, *which, at));
                                self.mark_failed_fields(field_ty, field_shape);
                            }
                        }
                    }
                    Shape::Any(_) => {
                        for (which, case) in cases.iter().enumerate() {
                            for (at, (_, field_ty)) in case.fields.iter().enumerate() {
                                if self.can_fail(field_ty) {
                                    self.case_fields_read.insert((of, which, at));
                                    self.mark_failed_fields(field_ty, shape);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }

    /// The cases that a value can be, with what each of them holds
    fn cases_of(&self, ty: &Ty) -> (String, Vec<CaseOf>) {
        let one = |name: &str, ty: &Ty| (name.to_string(), vec![("value".to_string(), ty.clone())]);
        match ty {
            Ty::Option(of) => (
                "Option".into(),
                vec![("None".into(), Vec::new()), one("Some", of)],
            ),
            Ty::Result(of) => ("Result".into(), vec![one("Ok", of), one("Err", &Ty::Fault)]),
            Ty::Enum(at) => {
                let own = &self.enums[*at];
                let cases = own.cases.iter();
                let cases = cases.map(|own| (own.name.clone(), own.fields.clone()));
                (own.name.clone(), cases.collect())
            }
            _ => (String::new(), Vec::new()),
        }
    }
}

fn is_any(own: &Shape) -> bool {
    is_unnamed(own) || matches!(own, Shape::Named(_))
}

fn is_unnamed(own: &Shape) -> bool {
    matches!(own, Shape::Any(_))
}

/// The places that take a value without a name
fn unnamed(shape: &Shape, all: &mut Vec<Span>) {
    match shape {
        Shape::Any(at) if !all.contains(at) => all.push(*at),
        Shape::Case(_, _, inner) => inner.iter().for_each(|own| unnamed(own, all)),
        _ => {}
    }
}

/// The shape with names at all places but this one
fn only(shape: &Shape, place: Span) -> Shape {
    match shape {
        Shape::Any(at) if *at != place => Shape::Named(usize::MAX),
        Shape::Case(counts, which, inner) => {
            let inner = inner.iter().map(|own| only(own, place)).collect();
            Shape::Case(counts.clone(), *which, inner)
        }
        own => own.clone(),
    }
}

/// Whether some value fits the row and none of those above it
fn is_new(above: &[Vec<Shape>], row: &[Shape]) -> bool {
    let Some((first, rest)) = row.split_first() else {
        return above.is_empty();
    };
    let join = |first: &[Shape], rest: &[Shape]| -> Vec<Shape> {
        first.iter().chain(rest).cloned().collect()
    };
    // the rows above that are left once the first value is of this case, with its values in front
    let inside = |which: usize, count: usize| -> Vec<Vec<Shape>> {
        let rows = above.iter().filter_map(|own| match &own[0] {
            Shape::Case(_, case, inner) if *case == which => Some(join(inner, &own[1..])),
            first if is_any(first) => Some(join(&vec![first.clone(); count], &own[1..])),
            _ => None,
        });
        rows.collect()
    };
    // the rows above that are left once the first value is this one, or none that they name
    let left = |same: Option<&Shape>| -> Vec<Vec<Shape>> {
        let rows = above
            .iter()
            .filter(|own| is_any(&own[0]) || Some(&own[0]) == same);
        rows.map(|own| own[1..].to_vec()).collect()
    };
    match first {
        Shape::Case(counts, which, inner) => {
            is_new(&inside(*which, counts[*which]), &join(inner, rest))
        }
        Shape::Whole(_) | Shape::Text(_) => is_new(&left(Some(first)), rest),
        Shape::Any(_) | Shape::Named(_) => {
            let counts = above.iter().find_map(|own| match &own[0] {
                Shape::Case(counts, ..) => Some(counts),
                _ => None,
            });
            match counts {
                Some(counts) => counts.iter().enumerate().any(|(which, count)| {
                    let row = join(&vec![first.clone(); *count], rest);
                    is_new(&inside(which, *count), &row)
                }),
                None => is_new(&left(None), rest),
            }
        }
    }
}
