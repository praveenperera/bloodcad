//! Calls: which function is meant, and which value goes to which of its parameters

use super::{Checker, Item, powers_times};
use crate::code::{Code, Node};
use crate::lexer::Span;
use crate::tree::{Arg, Expr, Kind, Named};
use crate::types::{PLAIN, Ty};
use crate::units::{ANGLE, KINDS};

/// The functions of the language itself with the names of their parameters
pub const KNOWN: [(&str, &[&str]); 42] = [
    ("abs", &["x"]),
    ("min", &["a", "b"]),
    ("max", &["a", "b"]),
    ("clamp", &["x", "low", "high"]),
    ("sqrt", &["x"]),
    ("squared", &["x"]),
    ("cubed", &["x"]),
    ("hypot", &["a", "b"]),
    ("atan2", &["y", "x"]),
    ("floor", &["x"]),
    ("ceil", &["x"]),
    ("round", &["x"]),
    ("pow", &["x", "exponent"]),
    ("exp", &["x"]),
    ("ln", &["x"]),
    ("div", &["count", "by"]),
    ("asin", &["x"]),
    ("acos", &["x"]),
    ("atan", &["x"]),
    ("sin", &["angle"]),
    ("cos", &["angle"]),
    ("tan", &["angle"]),
    ("radians", &["angle"]),
    ("len", &["list"]),
    ("is_empty", &["list"]),
    ("first", &["list"]),
    ("last", &["list"]),
    ("reversed", &["list"]),
    ("concat", &["list", "more"]),
    ("flat", &["list"]),
    ("sum", &["list"]),
    ("or", &["value", "other"]),
    ("is_some", &["value"]),
    ("is_none", &["value"]),
    ("ok_or", &["value", "reason"]),
    ("upper", &["text"]),
    ("lower", &["text"]),
    ("chars", &["text"]),
    ("fault", &["reason"]),
    ("ensure", &["condition", "reason"]),
    ("code", &["fault"]),
    ("reason", &["fault"]),
];

/// The calls of the product whose words say the order. The page names three of them and says "a few", so these are read from
/// the list of the product
pub const IN_ORDER: [&str; 38] = [
    "distance_to",
    "join",
    "cut",
    "common",
    "angle_to",
    "side",
    "not",
    "and",
    "or",
    "within",
    "between",
    "named_edges",
    "is_same",
    "rgb",
    "clearance",
    "fit_of",
    "press",
    "seats",
    "rests_on",
    "tolerance_contributor",
    "clearance_stack",
    "coaxial_stack",
    "step_stack",
    "pair",
    "motion",
    "with_touching",
    "with_joined",
    "bar",
    "mesh",
    "blend",
    "voxel_join",
    "voxel_cut",
    "voxel_common",
    "smooth_join",
    "smooth_cut",
    "smooth_common",
    "screw",
    "bolt",
];

/// A value on its way to a parameter
struct Given<'a> {
    name: Option<&'a Named>,
    value: &'a Expr,
}

impl Checker<'_> {
    pub(super) fn method_exists(&self, name: &str) -> bool {
        self.file.functions.iter().any(|own| own.name.0 == name)
            || KNOWN.iter().any(|own| own.0 == name)
            || self.host.heads.iter().any(|own| own.name == name)
    }

    /// Whether some call of this name takes such a value first
    pub(super) fn works_on(&self, name: &str, ty: &Ty) -> bool {
        let heads = self.host.heads.iter().filter(|own| own.name == name);
        let mut heads = heads.filter_map(|own| own.params.first());
        self.file.functions.iter().any(|own| own.name.0 == name)
            || KNOWN.iter().any(|own| own.0 == name)
            || heads.any(|own| ty.fits(&own.1))
    }

    pub(super) fn call(
        &mut self,
        at: Span,
        name: &Named,
        before: Option<&Expr>,
        args: &[Arg],
        want: Option<&Ty>,
    ) -> Node {
        let before_it = self.problems.len();
        let node = self.call_alone(at, name, before, args, want);
        // what is wrong with a value itself is told with what is wrong with the call
        if self.problems.len() > before_it && matches!(node.code, Code::Wrong) {
            let told = self.problems.split_off(before_it);
            let values = before.into_iter().chain(args.iter().map(|own| &own.value));
            for own in values {
                self.own_errors(own);
            }
            self.problems.extend(told);
        }
        node
    }

    /// Tells errors in a value that no type from outside could mend
    fn own_errors(&mut self, value: &Expr) {
        let before = self.problems.len();
        self.expr(value, None);
        let mut all = self.problems.split_off(before);
        all.retain(|own| own.code != "cannot_infer" && own.code != "unknown_case");
        self.problems.extend(all);
    }

    fn call_alone(
        &mut self,
        at: Span,
        name: &Named,
        before: Option<&Expr>,
        args: &[Arg],
        want: Option<&Ty>,
    ) -> Node {
        if let Some(target) = before
            && let Kind::Name(ty) = &target.kind
            && ty.starts_with(char::is_uppercase)
            && (self.is_known_type(ty)
                || self.enums.iter().any(|own| own.name == *ty)
                || self.records.iter().any(|own| own.name == *ty))
        {
            return self.told(
                "foreign_syntax",
                target.at,
                "a function has no type before it",
                at,
            );
        }
        let mut given: Vec<Given<'_>> = Vec::new();
        given.extend(before.map(|value| Given { name: None, value }));
        given.extend(args.iter().map(|own| Given {
            name: own.name.as_ref(),
            value: &own.value,
        }));
        let node = |ty, code| Node { at, ty, code };

        if let Some(which) = self
            .file
            .functions
            .iter()
            .position(|own| own.name.0 == name.0)
        {
            self.is_read(Item::Function(which), name.1);
            let (params, gives) = self.heads[which].clone();
            let Some(values) = self.values_for(at, name, &params, &given, before.is_some(), None)
            else {
                return node(gives, Code::Wrong);
            };
            return node(gives, Code::Own(which, values));
        }
        if let Some(which) = self.records.iter().position(|own| own.name == name.0) {
            let params = self.records[which].fields.clone();
            let ty = Ty::Record(which);
            let Some(values) = self.values_for(at, name, &params, &given, before.is_some(), None)
            else {
                return node(ty, Code::Wrong);
            };
            return node(ty, Code::Record(which, values));
        }
        if ["Some", "Ok", "Err", "dbg"].contains(&name.0.as_str()) {
            return self.wrapping(at, name, &given, want);
        }

        // a call of the language and one of the product can have one name, and the first value tells them apart
        let first = given.iter().find(|own| own.name.is_none());
        let first_ty = first.map(|own| self.type_alone(own.value));
        let known = KNOWN.iter().find(|own| own.0 == name.0);
        let mut hosts: Vec<usize> = (0..self.host.heads.len())
            .filter(|own| self.host.heads[*own].name == name.0)
            .filter(|own| before.is_some() || !self.host.heads[*own].is_field)
            .collect();
        // a field of other types says nothing about this one
        let has_it = |own: &usize| match (&first_ty, self.host.heads[*own].params.first()) {
            (Some(Ty::Wrong | Ty::Never | Ty::Result(_)) | None, _) => true,
            (Some(ty), Some(param)) => ty.fits(&param.1),
            (_, None) => false,
        };
        if hosts
            .iter()
            .all(|own| self.host.heads[*own].is_field && !has_it(own))
        {
            hosts.clear();
        }
        let takes_plain = |ty: &Ty| {
            matches!(
                ty,
                Ty::Zero
                    | Ty::Wrong
                    | Ty::Never
                    | Ty::Int
                    | Ty::Size(_)
                    | Ty::List(_)
                    | Ty::Option(_)
                    | Ty::Text
                    | Ty::Bool
                    | Ty::Fault
            )
        };
        // without a first value the names tell them apart
        let is_named_like = |head: usize| {
            let mut names = given.iter().filter_map(|own| own.name);
            names.all(|name| {
                let params = &self.host.heads[head].params;
                params.iter().any(|own| own.0 == name.0)
            })
        };
        let is_other = |params: &[&str]| {
            let mut names = given.iter().filter_map(|own| own.name);
            names.any(|name| !params.contains(&name.0.as_str()))
                && hosts.iter().any(|own| is_named_like(*own))
        };
        if let Some((known, params)) = known
            && (hosts.is_empty() || first_ty.as_ref().is_none_or(takes_plain))
            && !is_other(params)
        {
            return self.known(
                at,
                known,
                name,
                params,
                (&given, before.is_some(), !hosts.is_empty()),
                want,
            );
        }
        if known.is_none() && hosts.is_empty() {
            for own in &given {
                self.read_names(own.value);
            }
            if let (Some(before), Some(Ty::Result(_))) = (before, &first_ty) {
                return self.told("ignored_failure", before.at, "it has no value yet", at);
            }
            return if self.is_variable(&name.0) && before.is_none() {
                self.told("unknown_call", name.1, "a value is no function", at)
            } else {
                self.told("unknown_call", name.1, name.0.clone(), at)
            };
        }
        if let (Some(Ty::Result(_)), Some(first)) = (&first_ty, first) {
            return self.told("ignored_failure", first.value.at, "it has no value yet", at);
        }
        let names: Vec<&str> = given
            .iter()
            .filter_map(|own| own.name.map(|own| own.0.as_str()))
            .collect();
        let named_types: Vec<(String, Ty)> = given
            .iter()
            .filter_map(|own| Some((own.name?.0.clone(), self.type_alone(own.value))))
            .collect();
        let head = |own: &usize| &self.host.heads[*own];
        // when overloaded and all arguments are named, a named first parameter of one overload still chooses the receiver type
        if first.is_none() && hosts.len() > 1 {
            let matching_first = |own: &Given<'_>| {
                own.name.is_some_and(|n| {
                    hosts
                        .iter()
                        .any(|h| head(h).params.first().is_some_and(|p| p.0 == n.0))
                })
            };
            let any_first_fits = hosts.iter().any(|h| {
                head(h)
                    .params
                    .first()
                    .is_some_and(|p| named_types.iter().any(|(n, ty)| *n == p.0 && ty.fits(&p.1)))
            });
            if !any_first_fits && let Some(arg) = given.iter().find(|own| matching_first(own)) {
                return self.told(
                    "type_mismatch",
                    arg.value.at,
                    "none works on this value",
                    at,
                );
            }
        }
        // values with names tell those apart that have the same ones
        let plain_types: Vec<Ty> = given[usize::from(before.is_some())..]
            .iter()
            .filter(|own| own.name.is_none())
            .map(|own| self.type_alone(own.value))
            .collect();
        let takes_all = |own: &&usize| {
            let mut plain = plain_types.iter();
            if !plain.all(|ty| head(own).params.iter().any(|own| ty.fits(&own.1))) {
                return false;
            }
            named_types.iter().all(|(name, ty)| {
                let mut params = head(own).params.iter();
                params.any(|own| own.0 == *name && ty.fits(&own.1))
            })
        };
        // when the first argument has no written name and is not a variable named like another parameter, it goes to parameter 0
        let first_pinned = given.first().is_some_and(|own| own.name.is_none());
        let first_var = match given.first().map(|own| &own.value.kind) {
            Some(Kind::Name(own)) => Some(own.as_str()),
            _ => None,
        };
        let first_fits_head = |own: &&usize| {
            let params = &head(own).params;
            let named = names
                .iter()
                .all(|name| params.iter().any(|own| own.0 == *name));
            let first_fits = match (&first_ty, params.first()) {
                (Some(ty), Some(param)) => {
                    let is_other_var = first_pinned
                        && before.is_none()
                        && first_var.is_some_and(|var| {
                            params.iter().skip(1).any(|p| p.0 == var && ty.fits(&p.1))
                        });
                    let first_open = !names.contains(&param.0.as_str());
                    if before.is_some() || (first_pinned && first_open && !is_other_var) {
                        ty.fits(&param.1)
                    } else {
                        ty.fits(&param.1) || params.iter().any(|own| ty.fits(&own.1))
                    }
                }
                (None, _) => true,
                (Some(_), None) => false,
            };
            named && first_fits
        };
        let fits = |own: &&usize| first_fits_head(own) && given.len() <= head(own).params.len();
        // the one whose first value has the very type goes first
        let exact = |own: &&usize| {
            let first = head(own).params.first();
            first.map(|own| &own.1) == first_ty.as_ref()
        };
        // all that a call needs has to be there too
        let is_whole = |own: &&usize| {
            let params = &head(own).params;
            let needed = params.iter().filter(|own| !matches!(own.1, Ty::Option(_)));
            let named = |name: &str| names.contains(&name);
            let left = needed.filter(|own| !named(&own.0)).count();
            let plain = given.len() - names.len();
            left <= plain
        };
        let is_known = first_ty != Some(Ty::Wrong) && first_ty != Some(Ty::Never);
        let whole = hosts.iter().filter(fits).filter(takes_all).filter(is_whole);
        let whole: Vec<&usize> = whole.collect();
        let best = whole.iter().copied().filter(exact);
        if is_known && whole.len() > 1 && best.count() != 1 {
            return self.told("cannot_infer", name.1, "several calls take all of it", at);
        }
        let found = whole
            .iter()
            .copied()
            .find(exact)
            .or_else(|| whole.first().copied())
            .or_else(|| hosts.iter().filter(fits).filter(takes_all).find(exact))
            .or_else(|| hosts.iter().filter(fits).find(takes_all))
            .or_else(|| hosts.iter().filter(fits).find(exact))
            .or_else(|| hosts.iter().find(fits))
            .or_else(|| hosts.iter().find(first_fits_head))
            .or_else(|| hosts.first().filter(|_| hosts.len() == 1));
        let Some(which) = found.copied() else {
            if first_ty == Some(Ty::Wrong) {
                if let Some(first) = first {
                    self.expr(first.value, None);
                }
                return Self::wrong(at);
            }
            let has_work_value = first.is_some()
                || hosts.iter().any(|own| {
                    head(own)
                        .params
                        .first()
                        .is_some_and(|(param, _)| names.contains(&param.as_str()))
                });
            if !has_work_value {
                return self.told("missing_argument", at, "needs a value that it works on", at);
            }
            let place = first.map_or(name.1, |own| own.value.at);
            return self.told("type_mismatch", place, "none works on this value", at);
        };
        let head = self.host.heads[which].clone();
        if matches!(head.name.as_str(), "design" | "verify") {
            self.is_read(Item::Printer, name.1);
        }
        let Some(values) = self.values_for(
            at,
            name,
            &head.params,
            &given,
            before.is_some(),
            Some(&head.by_name),
        ) else {
            return node(head.gives, Code::Wrong);
        };
        node(head.gives, Code::Host(head.name, values))
    }

    /// Marks names as read, for a value that nobody looks at any more
    fn read_names(&mut self, value: &Expr) {
        let before = self.problems.len();
        self.expr(value, None);
        self.problems.truncate(before);
    }

    /// Finds a value for each parameter, in the order of the parameters
    fn values_for(
        &mut self,
        at: Span,
        name: &Named,
        params: &[(String, Ty)],
        given: &[Given<'_>],
        is_method: bool,
        by_name: Option<&[bool]>,
    ) -> Option<Vec<Node>> {
        // a function, a record or a case of the program has none that needs its name
        let is_own = by_name.is_none();
        let by_name = by_name.map_or_else(|| vec![false; params.len()], <[bool]>::to_vec);
        let mut places: Vec<Option<usize>> = vec![None; given.len()];
        let mut taken = vec![false; params.len()];
        let mut sound = true;
        if is_method {
            if params.is_empty() {
                self.tell("unknown_argument", given[0].value.at, "it takes no value");
                return None;
            }
            places[0] = Some(0);
            taken[0] = true;
        }
        let rest = usize::from(is_method);
        for (own, place) in given.iter().zip(&mut places).skip(rest) {
            let Some((name, name_at)) = own.name else {
                continue;
            };
            match params.iter().position(|param| param.0 == *name) {
                None => {
                    self.tell("unknown_argument", *name_at, name.clone());
                    sound = false;
                }
                Some(param) if taken[param] => {
                    self.tell("duplicate_argument", *name_at, name.clone());
                    sound = false;
                }
                Some(param) => {
                    *place = Some(param);
                    taken[param] = true;
                }
            }
        }
        if !sound {
            for (own, place) in given.iter().zip(&places) {
                if let Some(place) = place {
                    self.wanted(own.value, &params[*place].1, false);
                }
            }
            return None;
        }
        // a variable that is named like a parameter
        let mut elsewhere = Vec::new();
        for (at_given, (own, place)) in given.iter().zip(&mut places).enumerate().skip(rest) {
            if let (None, None, Kind::Name(name)) = (&place, own.name, &own.value.kind)
                && let Some(param) = params.iter().position(|own| own.0 == *name)
                && !taken[param]
                && self.type_alone(own.value).fits(&params[param].1)
            {
                *place = Some(param);
                taken[param] = true;
                if param != at_given {
                    elsewhere.push((at_given, param));
                }
            }
        }
        // the first value of a call without one before the dot goes to parameter 0 (even if it needs its name)
        let mut nameless = Vec::new();
        if !is_method
            && !taken.is_empty()
            && !taken[0]
            && given.first().is_some_and(|own| own.name.is_none())
            && places[0].is_none()
        {
            places[0] = Some(0);
            taken[0] = true;
            if by_name[0] {
                nameless.push(given[0].value.at);
            }
        }
        // the words of these say the order, so that values without a name go from left to right,
        // unless a value fits only a parameter that always needs its name
        let in_order = !is_own && IN_ORDER.contains(&name.0.as_str());
        if in_order && elsewhere.is_empty() {
            for at_given in rest..given.len() {
                if places[at_given].is_some() {
                    continue;
                }
                let Some(free) = (0..params.len()).find(|own| !taken[*own] && !by_name[*own])
                else {
                    break;
                };
                let own = &given[at_given];
                let ty = self.type_alone(own.value);
                let fits_named_only = !self.could_be(own.value, &ty, &params[free].1)
                    && (0..params.len()).any(|param| {
                        !taken[param]
                            && by_name[param]
                            && self.could_be(own.value, &ty, &params[param].1)
                    });
                if fits_named_only {
                    continue;
                }
                places[at_given] = Some(free);
                taken[free] = true;
            }
        }
        // a value before the dot or with a name leaves no doubt about its parameter, and a variable with its name where it
        // stands neither. One that goes to another place (or the unnamed first value) could have been meant for this one
        let mut settled = taken.clone();
        for (at_given, place) in places.iter().enumerate().skip(rest) {
            if let (Some(place), None) = (place, given[at_given].name) {
                let named_var = matches!(&given[at_given].value.kind, Kind::Name(own) if params[*place].0 == *own);
                if *place != at_given
                    || by_name[*place]
                    || (at_given == 0 && !is_method && !named_var)
                {
                    settled[*place] = false;
                }
            }
        }
        for at_given in rest..given.len() {
            if places[at_given].is_some() {
                continue;
            }
            let own = &given[at_given];
            let free: Vec<usize> = (0..params.len()).filter(|own| !taken[*own]).collect();
            if free.is_empty() {
                self.tell("unknown_argument", own.value.at, "one value too many");
                return None;
            }
            let ty = self.type_alone(own.value);
            if ty == Ty::Wrong {
                let fits_any = free.iter().any(|&param| {
                    self.trial(|this| {
                        let before = this.problems.len();
                        this.expr(own.value, Some(&params[param].1));
                        this.problems.len() == before
                    })
                });
                if !fits_any {
                    let before = self.problems.len();
                    self.own_errors(own.value);
                    if self.problems.len() > before {
                        return None;
                    }
                }
            }
            let shaped: Vec<usize> = if in_order {
                let next = (0..params.len())
                    .find(|param| !taken[*param] && !by_name[*param])
                    .unwrap_or(free[0]);
                let mut candidates: Vec<usize> = (0..params.len())
                    .filter(|param| !taken[*param] && by_name[*param])
                    .filter(|param| self.could_be(own.value, &ty, &params[*param].1))
                    .collect();
                if candidates.is_empty() {
                    candidates.push(next);
                }
                for &(_, param) in &elsewhere {
                    if !candidates.contains(&param)
                        && self.could_be(own.value, &ty, &params[param].1)
                    {
                        candidates.push(param);
                    }
                }
                candidates
            } else {
                (0..params.len())
                    .filter(|param| !settled[*param])
                    .filter(|param| self.could_be(own.value, &ty, &params[*param].1))
                    .collect()
            };
            // one that is taken could have been meant as well, as nothing but the order speaks for it
            let mut meant = shaped.clone();
            meant.retain(|own| !by_name[*own]);
            let needs_name = meant.is_empty() && !shaped.is_empty();
            if needs_name {
                meant.clone_from(&shaped);
            }
            let open: Vec<usize> = meant.iter().copied().filter(|own| !taken[*own]).collect();
            let place = match (open.len(), meant.len()) {
                (0, _) => *free
                    .iter()
                    .max_by_key(|own| {
                        (
                            !by_name[**own],
                            !matches!(params[**own].1, Ty::Option(_)),
                            std::cmp::Reverse(**own),
                        )
                    })
                    .unwrap_or(&free[0]),
                (1, 1) => open[0],
                _ => {
                    // all values without a name that could mean the same are told together
                    let mut rivals: Vec<usize> = (rest..given.len())
                        .filter(|own| {
                            let at = *own;
                            let own = &given[at];
                            let by_name = matches!(&own.value.kind, Kind::Name(name)
                                if params.iter().any(|param| param.0 == *name));
                            own.name.is_none() && !by_name
                        })
                        .filter(|own| {
                            let value = given[*own].value;
                            let ty = self.type_alone(value);
                            if needs_name {
                                return matches!(
                                    ty,
                                    Ty::Zero | Ty::Int | Ty::Size(_) | Ty::Point(_)
                                );
                            }
                            // one with a parameter of its very type is not meant for others
                            let own_type = |own: &(String, Ty)| own.1 == ty;
                            if params.iter().any(own_type) {
                                return meant.iter().any(|own| own_type(&params[*own]));
                            }
                            meant
                                .iter()
                                .any(|param| self.could_be(value, &ty, &params[*param].1))
                        })
                        .collect();
                    for &(at_else, param_else) in &elsewhere {
                        if meant.contains(&param_else) && !rivals.contains(&at_else) {
                            rivals.push(at_else);
                        }
                    }
                    rivals.sort_unstable();
                    let start = rivals
                        .first()
                        .map_or(own.value.at, |own| given[*own].value.at);
                    let end = rivals
                        .last()
                        .map_or(own.value.at, |own| given[*own].value.at);
                    // report type errors on earlier placed arguments before this ambiguity
                    for (own, place) in given.iter().zip(&places) {
                        if let Some(place) = place {
                            self.wanted(own.value, &params[*place].1, false);
                        }
                    }
                    self.tell(
                        "unnamed_argument",
                        start.to(end),
                        "more than one could take it",
                    );
                    return None;
                }
            };
            places[at_given] = Some(place);
            taken[place] = true;
            if by_name[place] {
                nameless.push(own.value.at);
            }
        }
        let before = self.problems.len();
        let mut checked: Vec<Option<Node>> = vec![None; params.len()];
        for (param, (_, ty)) in params.iter().enumerate() {
            if let Some(own) = places.iter().position(|own| *own == Some(param)) {
                checked[param] = Some(self.wanted(given[own].value, ty, false));
            }
        }
        if self.problems.len() > before {
            return None;
        }
        if let (Some(first), Some(last)) = (nameless.first(), nameless.last()) {
            self.tell(
                "unnamed_argument",
                first.to(*last),
                "it always needs its name",
            );
            return None;
        }
        let mut values = Vec::new();
        for ((param_name, ty), slot) in params.iter().zip(checked) {
            match slot {
                Some(node) => values.push(node),
                None if matches!(ty, Ty::Option(_)) => values.push(Node {
                    at,
                    ty: ty.clone(),
                    code: Code::Missing,
                }),
                None => {
                    self.tell("missing_argument", at, param_name.clone());
                    return None;
                }
            }
        }
        sound.then_some(values)
    }

    /// Whether a value could go to a parameter of this type
    fn could_be(&mut self, value: &Expr, ty: &Ty, param: &Ty) -> bool {
        if matches!(ty, Ty::Wrong) || ty.open().is_some() {
            let mut inner = param;
            while let Ty::Option(of) = inner {
                inner = of;
            }
            return match &value.kind {
                Kind::Case(..) => self.trial(|this| {
                    let before = this.problems.len();
                    let ty = this.expr(value, Some(param)).ty;
                    this.problems.len() == before && ty.fits(param)
                }),
                Kind::List(_) => matches!(inner, Ty::List(_)),
                Kind::Name(name) if name == "None" => matches!(param, Ty::Option(_)),
                _ if matches!(ty, Ty::Wrong) => self.trial(|this| {
                    let before = this.problems.len();
                    let ty = this.expr(value, Some(param)).ty;
                    this.problems.len() == before && ty.fits(param)
                }),
                _ => true,
            };
        }
        ty.fits(param)
    }

    /// `Some(x)`, `Ok(x)`, `Err(x)` and `dbg(x)`
    fn wrapping(&mut self, at: Span, name: &Named, given: &[Given<'_>], want: Option<&Ty>) -> Node {
        let node = |ty, code| Node { at, ty, code };
        for own in given {
            if let Some((own_name, own_at)) = own.name
                && own_name != "value"
            {
                return self.told("unknown_argument", *own_at, own_name.clone(), at);
            }
        }
        if name.0 == "Ok" && given.is_empty() {
            let inner = node(Ty::unit(), Code::Tuple(Vec::new()));
            return node(Ty::result(Ty::unit()), Code::Ok(Box::new(inner)));
        }
        let [own] = given else {
            let place = if name.0 == "dbg" { name.1 } else { at };
            return self.told("missing_argument", place, "it takes one value", at);
        };
        if name.0 == "dbg" {
            self.prints.push((self.inside, at));
        }
        if name.0 == "dbg" && matches!(self.inside, Item::Input(_)) {
            return self.told("bad_input", at, "nobody sees what this prints", at);
        }
        let of = match (name.0.as_str(), want) {
            ("Some", Some(Ty::Option(of))) | ("Ok", Some(Ty::Result(of))) => Some(&**of),
            ("Err", _) => Some(&Ty::Fault),
            ("dbg", own) => own,
            _ => None,
        };
        let inner = match (name.0.as_str(), of) {
            ("dbg", _) | (_, None | Some(Ty::Open(_))) => self.expr(own.value, of),
            (_, Some(of)) => self.wanted(own.value, of, false),
        };
        if inner.ty == Ty::Wrong {
            let ty = match (name.0.as_str(), want) {
                ("Err", Some(own @ Ty::Result(_))) => own.clone(),
                _ => Ty::Wrong,
            };
            return node(ty, Code::Wrong);
        }
        if name.0 != "dbg" && want.is_none() {
            self.closed(&inner.ty);
        }
        if inner.ty == Ty::unit() && name.0 == "Some" {
            return self.told("missing_value", own.value.at, "there is no value", at);
        }
        let ty = inner.ty.clone();
        match name.0.as_str() {
            "Some" => node(Ty::option(ty), Code::Some(Box::new(inner))),
            "Ok" => node(Ty::result(ty), Code::Ok(Box::new(inner))),
            "Err" => {
                let of = match want {
                    Some(Ty::Result(of)) => (**of).clone(),
                    _ => Ty::Open(at),
                };
                node(Ty::result(of), Code::Err(Box::new(inner)))
            }
            _ => {
                let mut size = want;
                while let Some(Ty::Option(of)) = size {
                    size = Some(of);
                }
                let inner = match size {
                    Some(size @ Ty::Size(_)) if ty == Ty::Zero => {
                        self.fitted(inner, size, own.value.at)
                    }
                    Some(Ty::Point(n)) if matches!(&ty, Ty::Tuple(parts) if parts.len() == *n && parts.iter().all(|p| *p == Ty::Zero)) => {
                        self.fitted(inner, &Ty::Point(*n), own.value.at)
                    }
                    Some(Ty::Shape(shape))
                        if shape == "Move"
                            && matches!(&ty, Ty::Tuple(parts) if parts.len() == 3 && parts.iter().all(|p| *p == Ty::Zero)) =>
                    {
                        self.fitted(inner, &Ty::Point(3), own.value.at)
                    }
                    _ => inner,
                };
                let ty = inner.ty.clone();
                let text = self.text[own.value.at.start..own.value.at.end].to_string();
                node(ty, Code::Print(Box::new(inner), text))
            }
        }
    }

    /// A function of the language
    fn known(
        &mut self,
        at: Span,
        known: &'static str,
        name: &Named,
        params: &[&str],
        (given, is_method, has_host_overload): (&[Given<'_>], bool, bool),
        want: Option<&Ty>,
    ) -> Node {
        // written names, then variables that are named like a parameter, and the others in their order
        let mut places: Vec<Option<usize>> = vec![None; params.len()];
        if is_method {
            places[0] = Some(0);
        }
        for (at_given, own) in given.iter().enumerate() {
            if let Some((own_name, own_at)) = own.name {
                match params.iter().position(|own| own == own_name) {
                    None => return self.told("unknown_argument", *own_at, own_name.clone(), at),
                    Some(param) if places[param].is_some() => {
                        return self.told("duplicate_argument", *own_at, own_name.clone(), at);
                    }
                    Some(param) => places[param] = Some(at_given),
                }
            }
        }
        if given.len() != params.len() {
            let first = places[0]
                .map(|own| &given[own])
                .or_else(|| given.first().filter(|own| own.name.is_none()));
            if (is_method || has_host_overload)
                && let Some(first) = first
            {
                let ty = self.type_alone(first.value);
                if !matches!(ty, Ty::Wrong | Ty::Never) && !known_takes_first(known, &ty) {
                    return if is_method {
                        self.not_on(name, first.value, &ty, at)
                    } else if matches!(
                        known,
                        "floor"
                            | "ceil"
                            | "round"
                            | "pow"
                            | "exp"
                            | "ln"
                            | "asin"
                            | "acos"
                            | "atan"
                    ) && ty.powers().is_some()
                    {
                        self.told(
                            ty.mismatch(&PLAIN),
                            first.value.at,
                            format!("not on {ty:?}"),
                            at,
                        )
                    } else {
                        self.told(
                            "type_mismatch",
                            first.value.at,
                            format!("not on {ty:?}"),
                            at,
                        )
                    };
                }
            }
            return self.told("missing_argument", at, "another number of values", at);
        }
        let names: Vec<(usize, Option<usize>)> = given
            .iter()
            .enumerate()
            .skip(usize::from(is_method))
            .filter(|(_, own)| own.name.is_none())
            .map(|(at, own)| match &own.value.kind {
                Kind::Name(name) => (at, params.iter().position(|own| own == name)),
                _ => (at, None),
            })
            .collect();
        let mut elsewhere = Vec::new();
        for (at_given, param) in &names {
            if let Some(param) = param
                && places[*param].is_none()
            {
                places[*param] = Some(*at_given);
                if param != at_given {
                    elsewhere.push(*at_given);
                }
            }
        }
        // a variable goes to the parameter of its name wherever it stands, and a value beside it could be meant for that one
        for (own, _) in names.iter().filter(|own| !places.contains(&Some(own.0))) {
            let ty = self.type_alone(given[*own].value);
            for other in &elsewhere {
                let like = self.type_alone(given[*other].value);
                if ty.fits(&like) || like.fits(&ty) {
                    let (first, last) = (names[0].0, names[names.len() - 1].0);
                    let all = given[first].value.at.to(given[last].value.at);
                    return self.told("unnamed_argument", all, "either could be meant", at);
                }
            }
        }
        for (at_given, _) in &names {
            if !places.contains(&Some(*at_given))
                && let Some(free) = places.iter().position(Option::is_none)
            {
                places[free] = Some(*at_given);
            }
        }
        let values: Vec<&Expr> = places
            .iter()
            .flatten()
            .map(|own| given[*own].value)
            .collect();
        self.known_values(at, known, name, &values, want)
    }

    /// A call of the language does not work on this value. Its name is unknown there, unless shapes have a call of that name
    fn not_on(&mut self, name: &Named, first: &Expr, ty: &Ty, whole: Span) -> Node {
        if matches!(ty, Ty::Result(_)) {
            return self.told("ignored_failure", first.at, "it has no value yet", whole);
        }
        let of_shapes = |own: &crate::host::Head| own.name == name.0 && !own.is_field;
        let why = format!("not on {ty:?}");
        if self.host.heads.iter().any(of_shapes) {
            self.told("type_mismatch", first.at, why, whole)
        } else {
            self.told("unknown_call", name.1, why, whole)
        }
    }

    fn known_values(
        &mut self,
        at: Span,
        known: &'static str,
        name: &Named,
        values: &[&Expr],
        want: Option<&Ty>,
    ) -> Node {
        let node = |ty, nodes| Node {
            at,
            ty,
            code: Code::Known(known, nodes),
        };
        let angle = Ty::Size(ANGLE);
        let on_numbers = [
            "floor", "ceil", "round", "exp", "ln", "pow", "div", "asin", "acos", "atan", "sin",
            "cos", "tan", "radians",
        ];
        if on_numbers.contains(&known) {
            let ty = self.type_alone(values[0]);
            if !matches!(ty, Ty::Zero | Ty::Int | Ty::Size(_) | Ty::Wrong | Ty::Never)
                && ty.open().is_none()
            {
                return self.not_on(name, values[0], &ty, at);
            }
        }
        // those that take the very same types always
        let fixed: Option<(Vec<Ty>, Ty)> = match known {
            "floor" | "ceil" | "round" => Some((vec![PLAIN], Ty::Int)),
            "exp" | "ln" => Some((vec![PLAIN], PLAIN)),
            "pow" => Some((vec![PLAIN, PLAIN], PLAIN)),
            "div" => Some((vec![Ty::Int, Ty::Int], Ty::Int)),
            "asin" | "acos" | "atan" => Some((vec![PLAIN], angle.clone())),
            "sin" | "cos" | "tan" | "radians" => Some((vec![angle.clone()], PLAIN)),
            "upper" | "lower" => Some((vec![Ty::Text], Ty::Text)),
            "chars" => Some((vec![Ty::Text], Ty::list(Ty::Text))),
            "fault" => Some((vec![Ty::Text], Ty::Fault)),
            "ensure" => Some((vec![Ty::Bool, Ty::Text], Ty::result(Ty::unit()))),
            "reason" => Some((vec![Ty::Fault], Ty::Text)),
            "code" => {
                let codes = self.host.enums.iter();
                let codes = codes.clone().position(|own| own.name == "FaultCode");
                Some((vec![Ty::Fault], codes.map_or(Ty::Wrong, Ty::Enum)))
            }
            _ => None,
        };
        if let Some((types, gives)) = fixed {
            let nodes = values.iter().zip(&types);
            let nodes = nodes
                .map(|(own, ty)| self.wanted(own, ty, false))
                .collect::<Vec<_>>();
            return node(gives, nodes);
        }

        let mut first = self.expr(values[0], None);
        if known != "or" || first.ty.open().is_some() || !matches!(first.ty, Ty::Option(_)) {
            let keeps_zero = matches!(known, "min" | "max" | "clamp" | "hypot" | "atan2")
                && first.ty == Ty::Zero;
            if !keeps_zero {
                first = self.settled(first);
            }
        } else {
            first = self.settled(first);
        }
        if first.ty == Ty::Wrong {
            for own in &values[1..] {
                self.expr(own, None);
            }
            return Self::wrong(at);
        }
        if matches!(first.ty, Ty::Result(_)) {
            return self.told("ignored_failure", values[0].at, "it has no value yet", at);
        }
        let no_such = |this: &mut Self, first: &Node| this.not_on(name, values[0], &first.ty, at);
        match known {
            "abs" | "sqrt" | "squared" | "cubed" => {
                let Some(powers) = first.ty.powers() else {
                    return no_such(self, &first);
                };
                let gives = match known {
                    "abs" => return node(first.ty.clone(), vec![first]),
                    "sqrt" => powers.half(),
                    "squared" => powers_times(powers, 2),
                    _ => powers_times(powers, 3),
                };
                let Some(gives) = gives else {
                    let place = if known == "sqrt" { values[0].at } else { at };
                    return self.told("unit_mismatch", place, "no such power", at);
                };
                let first = self.fitted(first, &Ty::Size(powers), values[0].at);
                node(Ty::Size(gives), vec![first])
            }
            "min" | "max" | "clamp" | "hypot" | "atan2" => {
                if first.ty.powers().is_none() {
                    return no_such(self, &first);
                }
                let mut nodes = vec![first];
                nodes.extend(values[1..].iter().map(|own| self.expr(own, None)));
                let mut ty = Ty::Zero;
                for (own, value) in nodes.iter().zip(values) {
                    if own.ty == Ty::Wrong {
                        return Self::wrong(at);
                    }
                    match ty.joined(&own.ty).filter(|own| own.powers().is_some()) {
                        Some(both) => ty = both,
                        None => {
                            let code = own.ty.mismatch(&ty);
                            self.tell(code, value.at, "the others are not like it");
                            return Node {
                                at,
                                ty: if known == "atan2" {
                                    angle
                                } else {
                                    ty.settled()
                                },
                                code: Code::Wrong,
                            };
                        }
                    }
                }
                let ty = match (known, ty.settled()) {
                    ("hypot" | "atan2", Ty::Int) => PLAIN,
                    (_, ty) => ty,
                };
                let nodes = nodes.into_iter().zip(values);
                let nodes = nodes
                    .map(|(own, value)| self.fitted(own, &ty, value.at))
                    .collect();
                node(if known == "atan2" { angle } else { ty }, nodes)
            }
            "len" if first.ty == Ty::Text => node(Ty::Int, vec![first]),
            "len" | "is_empty" | "first" | "last" | "reversed" | "concat" | "flat" | "sum" => {
                let Ty::List(of) = first.ty.clone() else {
                    return no_such(self, &first);
                };
                if matches!(known, "len" | "is_empty") && self.has_to_be_used(&of) {
                    return self.told("must_be_used", values[0].at, "it is only counted", at);
                }
                match known {
                    "len" => node(Ty::Int, vec![first]),
                    "is_empty" => node(Ty::Bool, vec![first]),
                    "first" | "last" => node(Ty::Option(of), vec![first]),
                    "reversed" => node(first.ty.clone(), vec![first]),
                    "concat" => {
                        let more = self.wanted(values[1], &first.ty.clone(), false);
                        node(first.ty.clone(), vec![first, more])
                    }
                    "flat" | "sum" if *of == Ty::Wrong => Self::wrong(at),
                    "flat" if matches!(*of, Ty::List(_)) => node(*of, vec![first]),
                    "sum" if of.powers().is_some() => node(*of, vec![first]),
                    _ => self.told("type_mismatch", values[0].at, "not of this list", at),
                }
            }
            _ => {
                let Ty::Option(of) = first.ty.clone() else {
                    return self.not_on(name, values[0], &first.ty, at);
                };
                match known {
                    "or" => {
                        let other = self.wanted(values[1], &of, true);
                        node(*of, vec![first, other])
                    }
                    "ok_or" => {
                        let reason = self.wanted(values[1], &Ty::Text, false);
                        node(Ty::Result(of), vec![first, reason])
                    }
                    _ if self.has_to_be_used(&of) => {
                        self.told("must_be_used", values[0].at, "it is only counted", at)
                    }
                    _ => {
                        let _ = want;
                        node(Ty::Bool, vec![first])
                    }
                }
            }
        }
    }

    /// `.Snug`, `Fit.Snug`, `.Pins(count: 2)`
    pub(super) fn case(
        &mut self,
        at: Span,
        of: Option<&Named>,
        name: &Named,
        args: Option<&[Arg]>,
        want: Option<&Ty>,
    ) -> Node {
        // `.Some(x)` and `Option.None` are the words without the dot
        if matches!(name.0.as_str(), "Some" | "None" | "Ok" | "Err")
            && of.is_none_or(|own| own.0 == "Option" || own.0 == "Result")
        {
            let kind = match args {
                Some(args) => {
                    let given: Vec<Given<'_>> = args
                        .iter()
                        .map(|own| Given {
                            name: own.name.as_ref(),
                            value: &own.value,
                        })
                        .collect();
                    return self.wrapping(at, name, &given, want);
                }
                None => Kind::Name(name.0.clone()),
            };
            return self.expr(&Expr { at, kind }, want);
        }
        let which = match (of, want) {
            (Some((of, of_at)), _) => {
                let found = self.enums.iter().rposition(|own| own.name == *of);
                if found.is_none() {
                    let known = matches!(
                        of.as_str(),
                        "Int" | "Number" | "Bool" | "Text" | "Point2" | "Point3" | "Fault"
                    ) || KINDS.iter().any(|own| own.0 == *of)
                        || self.records.iter().any(|own| own.name == *of)
                        || self.host.shapes.contains(of);
                    if !known {
                        return self.told("unknown_type", *of_at, of.clone(), at);
                    }
                }
                found
            }
            (None, Some(Ty::Enum(which))) => Some(*which),
            _ => {
                let fits = |own: &usize| {
                    let cases = &self.enums[*own].cases;
                    cases.iter().any(|own| own.name == name.0)
                };
                let mut all: Vec<usize> = (0..self.enums.len()).filter(fits).collect();
                if all.len() > 1 {
                    // one that no call takes only comes out of the product
                    let is_taken =
                        |own: &usize| *own >= self.host.enums.len() || self.host.takes(*own);
                    all.retain(is_taken);
                }
                if all.len() > 1 {
                    return self.told("cannot_infer", name.1, "several enums have it", at);
                }
                all.first().copied()
            }
        };
        let cases = which.map(|own| &self.enums[own].cases);
        let place = cases.and_then(|own| own.iter().position(|own| own.name == name.0));
        let (Some(which), Some(place)) = (which, place) else {
            return self.told("unknown_case", name.1, name.0.clone(), at);
        };
        let params = self.enums[which].cases[place].fields.clone();
        let given: Vec<Given<'_>> = args
            .unwrap_or_default()
            .iter()
            .map(|own| Given {
                name: own.name.as_ref(),
                value: &own.value,
            })
            .collect();
        let by_name = self.host.names.get(&(which, name.0.clone()));
        let values = self.values_for(
            at,
            name,
            &params,
            &given,
            false,
            by_name.map(|own| &own[..]),
        );
        Node {
            at,
            ty: Ty::Enum(which),
            code: values.map_or(Code::Wrong, |own| Code::Case(which, place, own)),
        }
    }
}

/// Whether a built-in language call can accept `ty` as its first value
fn known_takes_first(known: &str, ty: &Ty) -> bool {
    match known {
        "abs" | "min" | "max" | "clamp" | "sqrt" | "squared" | "cubed" | "hypot" | "atan2" => {
            ty.powers().is_some()
        }
        "floor" | "ceil" | "round" | "pow" | "exp" | "ln" | "asin" | "acos" | "atan" => {
            ty.powers() == Some(crate::units::NUMBER)
        }
        "div" => matches!(ty, Ty::Zero | Ty::Int),
        "sin" | "cos" | "tan" | "radians" => matches!(ty, Ty::Zero) || ty.powers() == Some(ANGLE),
        "len" | "is_empty" => matches!(ty, Ty::List(_) | Ty::Text),
        "first" | "last" | "reversed" | "concat" | "flat" | "sum" => matches!(ty, Ty::List(_)),
        "or" | "is_some" | "is_none" | "ok_or" => matches!(ty, Ty::Option(_)),
        "upper" | "lower" | "chars" | "fault" => matches!(ty, Ty::Text),
        "ensure" => matches!(ty, Ty::Bool),
        "code" | "reason" => matches!(ty, Ty::Fault),
        _ => true,
    }
}
