//! Every pair of types and every sign between them, as the compiler sees it

use std::marker::PhantomData;
use std::ops::{Add, AddAssign, Div, Mul, Rem, Sub, SubAssign};

use feruscad_units::{
    Angle, Area, Density, Dimension, Force, Length, Mass, Pressure, Time, Torque, Typed, Volume,
};

/// What a sign gives between two types
trait Gives {
    /// The dimension of the result, or nothing where the result is no quantity and no number
    const DIMENSION: Option<Dimension>;
}

impl Gives for f64 {
    const DIMENSION: Option<Dimension> = Some(Dimension::NONE);
}

macro_rules! gives {
    ($($kind:ident)*) => {$(
        impl Gives for $kind {
            const DIMENSION: Option<Dimension> = Some(<$kind as Typed>::DIMENSION);
        }
    )*};
}

gives!(Length Area Volume Angle Mass Time Force Pressure Density Torque);

/// Asks the compiler whether a sign exists. An inherent constant goes before one of a trait, and exists only where its bounds hold
struct Ask<Left, Right>(PhantomData<(Left, Right)>);

trait Absent {
    const PLUS: Option<Dimension> = None;
    const MINUS: Option<Dimension> = None;
    const TIMES: Option<Dimension> = None;
    const OVER: Option<Dimension> = None;
    const REST: bool = false;
    const ADDS_TO: bool = false;
    const TAKES_FROM: bool = false;
    const EQUALS: bool = false;
    const COMPARES: bool = false;
    const BECOMES: bool = false;
}

impl<Left, Right> Absent for Ask<Left, Right> {}

impl<Left: Add<Right, Output: Gives>, Right> Ask<Left, Right> {
    const PLUS: Option<Dimension> = <Left::Output as Gives>::DIMENSION;
}

impl<Left: Sub<Right, Output: Gives>, Right> Ask<Left, Right> {
    const MINUS: Option<Dimension> = <Left::Output as Gives>::DIMENSION;
}

impl<Left: Mul<Right, Output: Gives>, Right> Ask<Left, Right> {
    const TIMES: Option<Dimension> = <Left::Output as Gives>::DIMENSION;
}

impl<Left: Div<Right, Output: Gives>, Right> Ask<Left, Right> {
    const OVER: Option<Dimension> = <Left::Output as Gives>::DIMENSION;
}

impl<Left: Rem<Right>, Right> Ask<Left, Right> {
    const REST: bool = true;
}

impl<Left: AddAssign<Right>, Right> Ask<Left, Right> {
    const ADDS_TO: bool = true;
}

impl<Left: SubAssign<Right>, Right> Ask<Left, Right> {
    const TAKES_FROM: bool = true;
}

impl<Left: PartialEq<Right>, Right> Ask<Left, Right> {
    const EQUALS: bool = true;
}

impl<Left: PartialOrd<Right>, Right> Ask<Left, Right> {
    const COMPARES: bool = true;
}

impl<Left: Into<Right>, Right> Ask<Left, Right> {
    const BECOMES: bool = true;
}

/// What the compiler says about one pair
struct Pair {
    names: [&'static str; 2],
    dimensions: [Dimension; 2],
    plus: Option<Dimension>,
    minus: Option<Dimension>,
    times: Option<Dimension>,
    over: Option<Dimension>,
    /// Everything that only like types may do
    alike: [bool; 6],
    has_rest: bool,
}

macro_rules! pairs {
    ($($left:ident)*) => { pairs!(@each [$($left)*] [$($left)*]) };
    (@each [$($left:ident)*] $all:tt) => {{
        let mut pairs = Vec::new();
        $(pairs!(@with pairs $left $all);)*
        pairs
    }};
    (@with $pairs:ident $left:ident [$($right:ident)*]) => {$(
        $pairs.push(Pair {
            names: [stringify!($left), stringify!($right)],
            dimensions: [
                <$left as Gives>::DIMENSION.unwrap(),
                <$right as Gives>::DIMENSION.unwrap(),
            ],
            plus: Ask::<$left, $right>::PLUS,
            minus: Ask::<$left, $right>::MINUS,
            times: Ask::<$left, $right>::TIMES,
            over: Ask::<$left, $right>::OVER,
            alike: [
                Ask::<$left, $right>::ADDS_TO,
                Ask::<$left, $right>::TAKES_FROM,
                Ask::<$left, $right>::EQUALS,
                Ask::<$left, $right>::COMPARES,
                Ask::<$left, $right>::BECOMES,
                Ask::<$left, $right>::PLUS.is_some() && Ask::<$left, $right>::MINUS.is_some(),
            ],
            has_rest: Ask::<$left, $right>::REST,
        });
    )*};
}

#[test]
fn the_compiler_takes_right_pairs_and_no_others() {
    let pairs = pairs!(f64 Length Area Volume Angle Mass Time Force Pressure Density Torque);
    assert_eq!(pairs.len(), 121);
    // the types that a result can have
    let known: Vec<Dimension> = pairs
        .iter()
        .take(11)
        .map(|pair| pair.dimensions[1])
        .collect();
    // a new type has to come into the list above. Nothing in the SDK takes a temperature so far
    for name in Dimension::names().filter(|name| *name != "Temperature") {
        assert!(known.contains(&Dimension::named(name).unwrap()), "{name}");
    }
    let mut without: Vec<String> = Vec::new();
    for pair in &pairs {
        let [left, right] = pair.names;
        let [a, b] = pair.dimensions;
        let is_alike = left == right;
        assert_eq!(pair.alike, [is_alike; 6], "{left} and {right}");
        let sum = is_alike.then_some(a);
        assert_eq!((pair.plus, pair.minus), (sum, sum), "{left} and {right}");
        assert_eq!(pair.has_rest, left == "f64" && is_alike, "{left} % {right}");
        // a sign that exists gives the right dimension, and one that does not is known here
        for (sign, found, right_one) in [("*", pair.times, a.times(b)), ("/", pair.over, a.over(b))]
        {
            let right_one = right_one.unwrap();
            match found {
                Some(found) => assert_eq!(found, right_one, "{left} {sign} {right}"),
                None if known.contains(&right_one) => {
                    without.push(format!("{left} {sign} {right}"));
                }
                None => {}
            }
        }
    }
    assert_eq!(without, [""; 0], "signs that have a type and do not exist");
}
