//! Programs that make a design of several parts, with limits close to what the parts are

use std::fmt::Write;

use crate::answer::Case;
use crate::generate::Chance;
use crate::host::Host;
use crate::run::ask;

/// What a design can be asked to hold
const LIMITS: [&str; 4] = [
    "volume_at_most",
    "volume_at_least",
    "mass_at_most",
    "fits_in",
];

/// In g/mm3
const DENSITY: f64 = 1.24e-3;

/// How far a limit lies from what the part is. The round shapes of the product are a little smaller than the formula says
const FACTORS: [f64; 6] = [0.5, 0.85, 0.999, 1.001, 1.1, 2.0];

/// A design of this many parts, each made in so many steps
///
/// The second evaluator tells how large the parts are, so that the limits come close to that
pub fn design(seed: u64, parts: usize, steps: usize, host: &Host) -> Case {
    let mut chance = Chance::new(seed);
    let mut makers = String::new();
    let mut lines = String::new();
    let mut names = Vec::new();
    for at in 0..parts {
        let name = format!("{}{at}", chance.one(&["lid", "base", "arm", "pin"]));
        let _ = writeln!(
            makers,
            "fn make{at}(wide: Length, count: Int) -> Result<Solid> {{"
        );
        let first = solid(&mut chance);
        let _ = writeln!(makers, "    let own = {first}");
        for _ in 0..chance.below(steps + 1) {
            let step = step(&mut chance);
            let _ = writeln!(makers, "    let own = {step}");
        }
        let _ = writeln!(makers, "    own.moved(({}mm, 0mm, 0mm))\n}}", 400 * at);
        let _ = writeln!(
            lines,
            "    let {name} = part(\"{name}\", make{at}(width, count)?)?"
        );
        names.push(name);
    }
    let whole = |asked: &str| Case {
        text: format!(
            "//! A generated design

/// Along x
input width: Length = 20mm in 5mm..=40mm
/// How many of them
input count: Int = 3 in 0..=5

{makers}
fn build() -> Result<Design> {{
{lines}{asked}
}}
"
        ),
        judged: true,
        ..Case::default()
    };
    let list = names.join(", ");
    let plain = whole(&format!("    design(parts: [{list}])"));
    let told = ask(&plain, host);
    if told.answer.parts.len() != parts {
        return plain;
    }

    let mut all = Vec::new();
    for (name, own) in names.iter().zip(&told.answer.parts) {
        for limit in LIMITS {
            if chance.percent(60) {
                continue;
            }
            let near = *chance.one(&FACTORS);
            let volume = own.volume.1 * near;
            all.push(match limit {
                "mass_at_most" => {
                    let mass = volume * DENSITY;
                    let mass = match chance.percent(50) {
                        true => format!("{mass:.4}g"),
                        false => format!("{:.7}kg", mass / 1e3),
                    };
                    format!("mass_at_most({name}, {mass}, density: 1.24g/cm3)?")
                }
                "fits_in" => {
                    let sizes = (0..3).map(|at| own.bounds[at + 3] - own.bounds[at]);
                    let mut sizes: Vec<f64> = sizes.collect();
                    if sizes.iter().any(|own| !own.is_finite()) {
                        continue;
                    }
                    let at = chance.below(3);
                    sizes[at] *= near;
                    let texts: Vec<String> = sizes
                        .iter()
                        .map(|own| format!("{:.3}mm", own + 0.01))
                        .collect();
                    format!("fits_in({name}, ({}))?", texts.join(", "))
                }
                _ => {
                    let volume = match chance.percent(50) {
                        true => format!("{volume:.3}mm3"),
                        false => format!("{:.6}cm3", volume / 1e3),
                    };
                    format!("{limit}({name}, {volume})?")
                }
            });
        }
    }
    // the list is made in one of the ways that a model could
    let middle = chance.below(all.len() + 1);
    let (first, second) = all.split_at(middle);
    let (first, second) = (first.join(", "), second.join(", "));
    let asked = match chance.below(4) {
        _ if all.is_empty() => format!("    design(parts: [{list}])"),
        0 if middle > 0 && middle < all.len() => format!(
            "    let asked = [{first}].concat([{second}])\n    design(parts: [{list}], requirements: asked)"
        ),
        1 => format!(
            "    let all = [{}]\n    design([{list}], requirements: for one in all if width > 0mm {{ one }})",
            all.join(", ")
        ),
        2 if middle > 0 && middle < all.len() => format!(
            "    let asked = [[{first}], [{second}]]\n    design(requirements: asked.flat(), parts: [{list}])"
        ),
        _ => format!(
            "    design(parts: [{list}], requirements: [{}])",
            all.join(", ")
        ),
    };
    whole(&asked)
}

/// A length between two ends, in one of the units
fn length(chance: &mut Chance, low: usize, high: usize) -> String {
    let own = low as f64 + chance.below(4 * (high - low)) as f64 / 4.0;
    match chance.below(6) {
        0 => format!("{}cm", own / 10.0),
        1 => format!("({}mm + 0.5mm)", own - 0.5),
        _ => format!("{own}mm"),
    }
}

fn place(chance: &mut Chance, far: usize) -> String {
    let mut one = || {
        let own = length(chance, 0, far);
        match chance.percent(50) {
            true => own,
            false => format!("-{own}"),
        }
    };
    format!("({}, {}, {})", one(), one(), one())
}

fn solid(chance: &mut Chance) -> String {
    let wide = match chance.percent(25) {
        true => "wide".to_string(),
        false => length(chance, 5, 60),
    };
    let (deep, high) = (length(chance, 5, 60), length(chance, 2, 40));
    let (radius, other) = (length(chance, 3, 30), length(chance, 2, 30));
    let at = place(chance, 20);
    match chance.below(7) {
        0 | 1 => format!("box(width: {wide}, depth: {deep}, height: {high}, center: {at})?"),
        2 => format!("cylinder(radius: {radius}, height: {high}, at: {at})?"),
        3 => format!("cone(bottom: {radius}, top: {other}, height: {high}, at: {at})?"),
        4 => format!("rectangle(width: {wide}, height: {deep})?.extrude({high})?"),
        5 => format!("circle(radius: {radius})?.extrude(-{high})?.moved({at})?"),
        _ => format!(
            "rounded_rectangle(width: {wide}, height: {deep}, radius: 2mm)?.extrude({high})?"
        ),
    }
}

fn step(chance: &mut Chance) -> String {
    let other = solid(chance);
    match chance.below(6) {
        0 => format!("own.join({other})?"),
        1 => format!("own.cut({other})?"),
        2 => format!("own.moved({})?", place(chance, 30)),
        3 => {
            // holes in a row
            let (radius, far) = (length(chance, 1, 3), length(chance, 6, 12));
            format!(
                "for i in 0..count with own = own {{ own.cut(cylinder(radius: {radius}, height: 200mm, at: (i * {far}, 0mm, -100mm))?)? }}"
            )
        }
        4 => {
            let far = length(chance, 70, 90);
            format!(
                "for x in [{far}, 180mm] with all = own {{ all.join(own.moved((0mm, x, 0mm))?)? }}"
            )
        }
        _ => format!("if count % 2 == 1 {{ own.join({other})? }} else {{ own }}"),
    }
}
