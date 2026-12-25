//! Every place of the language that brings two values together, or takes one of a type

use crate::rules::{Powers, Type};

/// What a place gives for two types: the type of its value, or nothing where it has to refuse them
type Rule = fn(Type, Type) -> Option<Type>;

/// A place with room for two values `a` and `b`
pub struct Place {
    /// How it is written
    pub text: &'static str,
    /// What it gives
    pub gives: Rule,
}

/// A place as it is written, with its rule
pub const fn place(text: &'static str, gives: Rule) -> Place {
    Place { text, gives }
}

fn sum(a: Type, b: Type) -> Option<Type> {
    a.alike(b)
}

fn compared(a: Type, b: Type) -> Option<Type> {
    sum(a, b).map(|_| Type::Truth)
}

/// The type of a product, unless a power is past the limit
pub fn product(a: Type, b: Type) -> Option<Type> {
    let [a, b] = [a, b].map(as_factor);
    if (a, b) == (Type::Whole, Type::Whole) {
        return Some(Type::Whole);
    }
    a.powers()?.times(b.powers()?).map(Type::Of)
}

/// A bare zero is a whole number as a factor, and where nothing says yet what it stands beside
fn as_factor(own: Type) -> Type {
    if own == Type::Zero { Type::Whole } else { own }
}

fn quotient(a: Type, b: Type) -> Option<Type> {
    a.powers()?.over(b.powers()?).map(Type::Of)
}

/// `hypot` gives a fraction also for whole numbers
fn diagonal(a: Type, b: Type) -> Option<Type> {
    sum(a, b).map(|own| {
        if own.fits(Type::Whole) {
            Type::NUMBER
        } else {
            own
        }
    })
}

fn angle_of(a: Type, b: Type) -> Option<Type> {
    sum(a, b).map(|_| Type::ANGLE)
}

/// The second one has to fit the first, where a bare zero is a whole number as in a name for it
fn takes(a: Type, b: Type) -> Option<Type> {
    let a = as_factor(a);
    b.fits(a).then_some(a)
}

/// The first branch decides for both, unless it is a bare zero. What an `Option` holds widens to it, but not the other way round
fn first_decides(a: Type, b: Type) -> Option<Type> {
    if a == Type::Zero {
        Some(as_factor(b))
    } else {
        takes(a, b)
    }
}

/// The same with a list or a call around it, whose type is of no interest
fn takes_quietly(a: Type, b: Type) -> Option<Type> {
    takes(a, b).map(|_| Type::Whole)
}

fn number_and_number(a: Type, b: Type) -> Option<Type> {
    let is_number = |own: Type| own.powers() == Some(Powers::NONE);
    (is_number(a) && is_number(b)).then_some(Type::NUMBER)
}

fn whole_and_whole(a: Type, b: Type) -> Option<Type> {
    (a.fits(Type::Whole) && b.fits(Type::Whole)).then_some(Type::Whole)
}

/// All places for two values. `A` in a text stands for the type of `a`
pub const PAIRS: &[Place] = &[
    place("a + b", sum),
    place("a - b", sum),
    place("a % b", sum),
    place("a * b", product),
    place("a / b", quotient),
    place("a == b", compared),
    place("a != b", compared),
    place("a < b", compared),
    place("a <= b", compared),
    place("a > b", compared),
    place("a >= b", compared),
    place("min(a, b)", sum),
    place("max(a, b)", sum),
    place("a.min(b)", sum),
    place("b.max(a)", sum),
    place("clamp(a, a, b)", sum),
    place("clamp(a, b, a)", sum),
    place("b.clamp(a, a)", sum),
    place("hypot(a, b)", diagonal),
    place("a.hypot(b)", diagonal),
    place("atan2(a, b)", angle_of),
    place("pow(a, b)", number_and_number),
    place("a.div(b)", whole_and_whole),
    place("if yes { a } else { b }", sum),
    place("match yes { true => a, false => b }", sum),
    place("[a, b][0]", sum),
    place("[b, a][0]", sum),
    place("[a, b].sum()", sum),
    place("[[a], [b]][0][0]", sum),
    place("(if yes { Some(a) } else { Some(b) }).or(a)", first_decides),
    place("Some(a).or(b)", takes),
    place("{ let held: A = b\n held }", takes),
    place("{ let held: Option<A> = b\n held.or(a) }", takes),
    place("{ let held: List<A> = [b]\n held[0] }", takes),
    place("[a].concat([b]).len()", takes_quietly),
    place("(for _ in 0..2 with last = a { b })", takes),
    place("same(first: a, second: b)", takes),
    place("same(first: b, second: a)", takes),
    place("Held(first: a, second: b).second", takes),
    place("taken(Case.Both(first: a, second: b))", takes_quietly),
];

/// All places for one value
pub const SINGLES: &[Place] = &[
    place("-a", |a, _| Some(a)),
    place("abs(a)", |a, _| Some(a)),
    place("a.sqrt()", |a, _| a.powers()?.root().map(Type::Of)),
    place("a.squared()", |a, _| a.powers()?.power(2).map(Type::Of)),
    place("a.cubed()", |a, _| a.powers()?.power(3).map(Type::Of)),
    place("floor(a)", |a, _| whole_of_number(a)),
    place("ceil(a)", |a, _| whole_of_number(a)),
    place("a.round()", |a, _| whole_of_number(a)),
    place("exp(a)", |a, _| number_and_number(a, a)),
    place("ln(a)", |a, _| number_and_number(a, a)),
    place("asin(a)", |a, _| {
        number_and_number(a, a).map(|_| Type::ANGLE)
    }),
    place("acos(a)", |a, _| {
        number_and_number(a, a).map(|_| Type::ANGLE)
    }),
    place("a.atan()", |a, _| {
        number_and_number(a, a).map(|_| Type::ANGLE)
    }),
    place("sin(a)", |a, _| number_of_angle(a)),
    place("cos(a)", |a, _| number_of_angle(a)),
    place("a.tan()", |a, _| number_of_angle(a)),
    place("radians(a)", |a, _| number_of_angle(a)),
    place("[1, 2][a]", |a, _| {
        a.fits(Type::Whole).then_some(Type::Whole)
    }),
    place("(for i in 0..a { i }).len()", |a, _| {
        a.fits(Type::Whole).then_some(Type::Whole)
    }),
    place("(for i in a..9 { i }).len()", |a, _| {
        a.fits(Type::Whole).then_some(Type::Whole)
    }),
    place("(a, a).x", |a, _| {
        // only two lengths beside each other are a point
        (a == Type::Of(Powers([1, 0, 0, 0, 0]))).then_some(a)
    }),
    place("a && yes", |_, _| None),
    place("!a", |_, _| None),
    place("if a { 1 } else { 2 }", |_, _| None),
];

fn whole_of_number(a: Type) -> Option<Type> {
    number_and_number(a, a).map(|_| Type::Whole)
}

fn number_of_angle(a: Type) -> Option<Type> {
    a.fits(Type::ANGLE).then_some(Type::NUMBER)
}
