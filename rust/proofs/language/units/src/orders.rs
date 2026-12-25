//! Calls of a model's own functions, records and cases with values in every order, to see whether two of them can change places
//! without a word

use std::collections::BTreeMap;

use crate::model;

/// Types of parameters, of which many take the values of others
const TYPES: &[&str] = &[
    "Length",
    "Angle",
    "Int",
    "Number",
    "Text",
    "Bool",
    "Point2",
    "Point3",
    "Drawing",
    "Loop",
    "(Int, Number)",
    "(Number, Number)",
    "List<Int>",
    "List<Number>",
    "List<Length>",
    "Option<Length>",
    "Option<Angle>",
    "Option<Int>",
    "Option<Number>",
    "Option<Point2>",
    "Option<Drawing>",
    "Option<List<Number>>",
];

/// Values, where `#` is a digit that tells one from the others
const VALUES: &[&str] = &[
    "#mm",
    "#mm",
    "-#mm",
    "#mm + 1mm",
    "#deg",
    "0",
    "-0",
    "#",
    "#",
    "-#",
    "#.5",
    "\"t#\"",
    "true",
    "(#mm, 1mm)",
    "(#mm, 0, 1mm)",
    "(0, 0)",
    "(#, 2)",
    "(#, 2.5)",
    "[]",
    "[#]",
    "[0]",
    "[#.5]",
    "[#mm, 0]",
    "None",
    "Some(0)",
    "Some(#)",
    "Some(#.5)",
    "Some(#mm)",
    "Some([#])",
    "if 1 < 2 { #mm } else { 0 }",
    "if 1 < 2 { None } else { Some(#) }",
    "if 1 < 2 { let z = #mm\n z } else { 0mm }",
    "match true { true => #, false => 0 }",
    "match Some(#) { Some(z) => z, None => 0 }",
    "for i in 0..# { i }",
    "for i in 0..# { 1mm * i }",
    "[#, 2].sum()",
    "{ #deg }",
    "(#mm)",
    "max(#mm, 1mm)",
    "loop_circle(radius: #mm)?",
    "circle(radius: #mm)?",
];

/// How a value stands in a call
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Way {
    /// Written there
    Bare,
    /// A variable whose name says nothing
    Variable,
    /// A variable that is named like the parameter with this number
    Like(usize),
    /// With the name of the parameter with this number
    Named(usize),
}

/// What is called
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    Function,
    /// The first value stands before the dot
    Dot,
    Record,
    Case,
}

#[derive(Clone, Debug)]
struct Given {
    value: String,
    way: Way,
    /// Its number, for the name of its variable
    own: usize,
}

impl Given {
    fn text(&self) -> String {
        match self.way {
            Way::Bare => self.value.clone(),
            Way::Variable => format!("v{}", self.own),
            Way::Like(at) => format!("p{at}"),
            Way::Named(at) => format!("p{at}: {}", self.value),
        }
    }

    /// Whether it is a list that a `for` makes in the call
    fn is_made_there(&self) -> bool {
        self.way == Way::Bare && self.value.starts_with("for ")
    }

    fn before(&self) -> String {
        match self.way {
            Way::Bare | Way::Named(_) => String::new(),
            Way::Variable => format!("let v{} = {}\n", self.own, self.value),
            Way::Like(at) => format!("let p{at} = {}\n", self.value),
        }
    }
}

struct Call<'a> {
    form: Form,
    types: Vec<&'a str>,
}

impl Call<'_> {
    fn items(&self) -> String {
        let all = self.types.iter().enumerate();
        let all: Vec<String> = all.map(|(at, ty)| format!("p{at}: {ty}")).collect();
        let shown: String = (0..self.types.len())
            .map(|at| format!("dbg(p{at})\n"))
            .collect();
        match self.form {
            Form::Function | Form::Dot => {
                format!("fn call({}) -> Int {{\n{shown}1 }}", all.join(", "))
            }
            Form::Record => format!("struct Call {{ {} }}", all.join(", ")),
            Form::Case => format!("enum Way {{ Call({}), Other }}", all.join(", ")),
        }
    }

    /// The steps that make the call with values in this order
    fn steps(&self, given: &[&Given]) -> String {
        let mut declared: Vec<&&Given> = given.iter().collect();
        declared.sort_by_key(|one| one.own);
        let before: String = declared.iter().map(|one| one.before()).collect();
        let texts: Vec<String> = given.iter().map(|one| one.text()).collect();
        let call = match self.form {
            Form::Function => format!("let _made = call({})", texts.join(", ")),
            Form::Dot => format!("let _made = ({}).call({})", texts[0], texts[1..].join(", ")),
            Form::Record => format!("dbg(Call({}))", texts.join(", ")),
            Form::Case => format!("dbg(Way.Call({}))", texts.join(", ")),
        };
        format!("{before}{call}")
    }
}

/// A made-up number after the other
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut now = self.0;
        now = (now ^ (now >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        now = (now ^ (now >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((now ^ (now >> 31)) % end as u64) as usize
    }

    fn of<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }
}

/// What the calls showed
#[derive(Debug, Default)]
pub struct Found {
    /// Calls that were made in more than one order
    pub calls: usize,
    /// Orders that the checker took
    pub taken: usize,
    /// Orders that it refused
    pub refused: usize,
    /// Two orders of the same values that are both taken, and give the parameters other values
    pub swapped: Vec<String>,
    /// Calls that are taken though the rule refuses them, or give a parameter another value than the rule
    pub wrong: Vec<String>,
    /// Calls that the rule takes and the checker refuses
    pub strict: Vec<String>,
    /// The same with a list that a `for` makes in the call. The checker asks for its name wherever two lists are open, before it
    /// knows what the list holds
    pub lists: usize,
}

impl Found {
    pub fn add(&mut self, other: Self) {
        self.calls += other.calls;
        self.taken += other.taken;
        self.refused += other.refused;
        self.swapped.extend(other.swapped);
        self.wrong.extend(other.wrong);
        self.strict.extend(other.strict);
        self.lists += other.lists;
    }
}

/// What the checker says to a value for a parameter that is named, so nothing has to be found
#[derive(Default)]
struct Fits(BTreeMap<(String, Stands, &'static str), bool>);

/// Where a value stands, as some get their type from there
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stands {
    Inside,
    Before,
    Dot,
}

impl Fits {
    fn of(&mut self, given: &Given, ty: &'static str) -> bool {
        let stands = match given.way {
            Way::Variable | Way::Like(_) => Stands::Before,
            Way::Bare | Way::Named(_) => Stands::Inside,
        };
        self.at(given, stands, ty)
    }

    fn at(&mut self, given: &Given, stands: Stands, ty: &'static str) -> bool {
        let key = (given.value.clone(), stands, ty);
        *self.0.entry(key).or_insert_with(|| {
            let items = format!("fn one(p: {ty}) -> Int {{ dbg(p)\n1 }}");
            let value = &given.value;
            let steps = match stands {
                Stands::Before => format!("let v = {value}\nlet _made = one(p: v)"),
                Stands::Inside => format!("let _made = one(p: {value})"),
                Stands::Dot => format!("let _made = ({value}).one()"),
            };
            model::answer(&items, &steps, &[]).errors.is_empty()
        })
    }
}

/// Where the rule puts each value, or nothing where it asks for a name or finds no place
///
/// The first value of a call without a dot goes to the first parameter, a name and a variable with one go to theirs, and any other
/// value goes to the only parameter without a name that could take it
fn rule(call: &Call<'static>, given: &[&Given], fits: &mut Fits) -> Option<Vec<usize>> {
    let count = call.types.len();
    let mut places: Vec<Option<usize>> = vec![None; given.len()];
    let mut open = vec![true; count];
    let start = usize::from(call.form == Form::Dot);
    if start == 1 {
        let stands = match given[0].way {
            Way::Variable | Way::Like(_) => Stands::Before,
            Way::Bare | Way::Named(_) => Stands::Dot,
        };
        if !fits.at(given[0], stands, call.types[0]) {
            return None;
        }
        (places[0], open[0]) = (Some(0), false);
    }
    for (index, one) in given.iter().enumerate().skip(start) {
        if let Way::Named(at) = one.way {
            if !open[at] || !fits.of(one, call.types[at]) {
                return None;
            }
            (places[index], open[at]) = (Some(at), false);
        }
    }
    let mut elsewhere = Vec::new();
    for (index, one) in given.iter().enumerate().skip(start) {
        if let Way::Like(at) = one.way
            && open[at]
            && fits.of(one, call.types[at])
        {
            (places[index], open[at]) = (Some(at), false);
            if at != index {
                elsewhere.push(at);
            }
        }
    }
    let nameless: Vec<usize> = (0..count).filter(|at| open[*at]).collect();
    for (index, one) in given.iter().enumerate().skip(start) {
        if places[index].is_some() {
            continue;
        }
        let is_first = index == 0 && open[0];
        let mut could = if is_first { vec![0] } else { nameless.clone() };
        could.extend(&elsewhere);
        could.retain(|at| fits.of(one, call.types[*at]));
        let [only] = could[..] else { return None };
        if !open[only] {
            return None;
        }
        (places[index], open[only]) = (Some(only), false);
    }
    let is_missing = |at: usize| open[at] && !call.types[at].starts_with("Option<");
    if (0..count).any(is_missing) {
        return None;
    }
    places.into_iter().collect()
}

fn orders(count: usize) -> Vec<Vec<usize>> {
    if count == 0 {
        return vec![Vec::new()];
    }
    let shorter = orders(count - 1);
    let last = count - 1;
    let longer = shorter.iter().flat_map(|own| {
        (0..=own.len()).map(move |at| {
            let mut own = own.clone();
            own.insert(at, last);
            own
        })
    });
    longer.collect()
}

fn values(call: &Call<'_>, given: &[&Given]) -> Option<Vec<String>> {
    let answer = model::answer(&call.items(), &call.steps(given), &[]);
    // a value may hold a ` = ` itself, and what `dbg` shows of it stands behind the last one
    let last = |text: String| text.rsplit(" = ").next().map(String::from);
    let shown = || answer.values.into_iter().filter_map(last).collect();
    answer.errors.is_empty().then(shown)
}

/// Makes this many calls that somebody could write, from one start
pub fn look(count: usize, start: u64) -> Found {
    let mut numbers = Numbers(start << 40);
    let mut fits = Fits::default();
    let mut found = Found::default();
    while found.calls < count {
        let form = *numbers.of(&[
            Form::Function,
            Form::Function,
            Form::Dot,
            Form::Record,
            Form::Case,
        ]);
        // types that repeat meet each other more often
        let few: Vec<&'static str> = (0..3).map(|_| *numbers.of(TYPES)).collect();
        let types: Vec<&'static str> = (0..2 + numbers.below(3))
            .map(|_| *numbers.of(&few))
            .collect();
        let call = Call { form, types };
        let count_given = 2 + numbers.below(call.types.len() - 1);
        let given: Vec<Given> = (0..count_given)
            .map(|own| {
                let way = match numbers.below(10) {
                    0..5 => Way::Bare,
                    5..7 => Way::Variable,
                    7..9 => Way::Like(numbers.below(call.types.len())),
                    _ => Way::Named(numbers.below(call.types.len())),
                };
                let digit = (own + 1).to_string();
                Given {
                    value: numbers.of(VALUES).replace('#', &digit),
                    way,
                    own,
                }
            })
            .collect();
        // a value that nothing takes says little, and a name can be there once
        let at_all = given
            .iter()
            .all(|one| call.types.iter().any(|ty| fits.of(one, ty)));
        let names = given.iter().filter_map(|one| match one.way {
            Way::Like(at) => Some((0, at)),
            Way::Named(at) => Some((1, at)),
            _ => None,
        });
        let mut names: Vec<(usize, usize)> = names.collect();
        names.sort_unstable();
        let all = names.len();
        names.dedup();
        if !at_all || names.len() < all {
            continue;
        }
        found.calls += 1;
        let mut first: Option<(String, Vec<String>)> = None;
        for order in orders(given.len()) {
            // the value before the dot says itself what it is
            if form == Form::Dot && (order[0] != 0 || matches!(given[0].way, Way::Named(_))) {
                continue;
            }
            let ordered: Vec<&Given> = order.iter().map(|at| &given[*at]).collect();
            let text = || format!("{}\n{}", call.items(), call.steps(&ordered));
            let said = values(&call, &ordered);
            let wanted = rule(&call, &ordered, &mut fits).map(|places| {
                // the same with all names, where nothing is left to find
                let named: Vec<Given> = ordered
                    .iter()
                    .zip(&places)
                    .map(|(one, at)| Given {
                        value: one.value.clone(),
                        way: Way::Named(*at),
                        own: one.own,
                    })
                    .collect();
                let form = if form == Form::Dot {
                    Form::Function
                } else {
                    form
                };
                let call = Call {
                    form,
                    types: call.types.clone(),
                };
                values(&call, &named.iter().collect::<Vec<_>>())
            });
            match (&said, wanted) {
                (Some(said), Some(Some(wanted))) if *said == wanted => {}
                (Some(said), wanted) => found.wrong.push(format!(
                    "{}\n  {said:?}, and the rule says {wanted:?}",
                    text()
                )),
                (None, Some(Some(_))) if ordered.iter().any(|one| one.is_made_there()) => {
                    found.lists += 1;
                }
                (None, Some(Some(_))) => {
                    let answer = model::answer(&call.items(), &call.steps(&ordered), &[]);
                    let error = &answer.errors[0];
                    found.strict.push(format!(
                        "{}\n  {}: {} [{:?}]",
                        text(),
                        error.code_text(),
                        error.message,
                        error.hint
                    ));
                }
                (None, _) => {}
            }
            let Some(said) = said else {
                found.refused += 1;
                continue;
            };
            found.taken += 1;
            match &first {
                None => first = Some((text(), said)),
                Some((other, before)) if *before != said => {
                    found
                        .swapped
                        .push(format!("{}\n  {said:?}\nand {other}\n  {before:?}", text()));
                }
                Some(_) => {}
            }
        }
    }
    found
}
