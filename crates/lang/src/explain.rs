//! More about a code, with a mistake and its cure

use feruscad::FaultCode;

use crate::diagnostic::Code;

/// What a code means
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Explanation {
    /// The code as errors show it
    pub code: &'static str,
    /// What it is about
    pub text: &'static str,
    /// Lines that give this error
    pub wrong: Option<&'static str>,
    /// The same as it should be
    pub right: Option<&'static str>,
}

/// What a code of the language or of the SDK means
pub fn explain(code: &str) -> Option<Explanation> {
    let own = Code::ALL.iter().find(|own| own.text() == code);
    if let Some(own) = own {
        let (text, wrong, right) = about(*own);
        let example = |lines: &'static str| (!lines.is_empty()).then_some(lines);
        return Some(Explanation {
            code: own.text(),
            text,
            wrong: example(wrong),
            right: example(right),
        });
    }
    let fault = FaultCode::ALL.iter().find(|own| own.as_str() == code)?;
    Some(Explanation {
        code: fault.as_str(),
        text: fault.meaning(),
        wrong: None,
        right: None,
    })
}

/// Every code with something to tell, the ones of the language first
pub fn codes() -> impl Iterator<Item = &'static str> {
    let own = Code::ALL.iter().filter(|code| **code != Code::Geometry);
    own.map(|code| code.text())
        .chain(FaultCode::ALL.iter().map(|code| code.as_str()))
}

/// The text, a mistake, and its cure
fn about(code: Code) -> (&'static str, &'static str, &'static str) {
    match code {
        Code::BadCharacter => (
            "The language does not have this sign. Texts stand in double quotes, comments start with //, and angles end in deg.",
            "let name = 'lid'",
            "let name = \"lid\"",
        ),
        Code::BadNumber => (
            "Numbers go up to about 1e308, and whole ones up to 9007199254740992, so that each is exact.",
            "let count = 99999999999999999999",
            "let count = 1e20",
        ),
        Code::BadTextLiteral => (
            "A text has the escapes \\n, \\t, \\\", \\\\, \\{ and \\}. A value goes between { and }.",
            "let label = \"100\\% {\"",
            "let label = \"100% \\{\"",
        ),
        Code::UnknownUnit => (
            "A unit stands right behind its number. Lengths: um, mm, cm, m, in, ft. Angles: deg, rad, turn. Areas and volumes: mm2, cm2, m2, mm3, cm3, ml, l. Others: g, kg, t, ms, s, min, h, K, N, kN, kPa, MPa, GPa, psi, ksi, Nmm, Nm, g/cm3, kg/m3.",
            "let length = 5milli",
            "let length = 5mm",
        ),
        Code::Unclosed => (
            "A bracket or a text starts here and never ends. The place is that of the first bracket.",
            "let both = (width + 1mm\nlet more = width",
            "let both = (width + 1mm)\nlet more = width",
        ),
        Code::UnexpectedToken => (
            "Something else has to stand here. Each statement has a line of its own.",
            "let length = = 5mm",
            "let length = 5mm",
        ),
        Code::ForeignSyntax => (
            "Other languages write it like this. The hint says how it goes here: nothing changes after it is made, loops give lists or hand a value on, and every type is written behind a colon.",
            "let mut total = 0mm",
            "let total = for i in 0..3 with total = 0mm { total + i * width }",
        ),
        Code::TooDeep => (
            "Brackets, branches, calls, types or the cases of a match lie so deep in each other, or are so many, that nobody could follow. Give a part of them a name, a function or a match of its own.",
            "",
            "",
        ),
        Code::TooLong => (
            "The file is longer than any model needs to be. Compute points in a loop instead of listing them.",
            "",
            "",
        ),
        Code::BadRefinement => (
            "A type with a condition takes a quantity, Number or Int. Its condition is a Bool made from value, scalar literals and operators.",
            "type Wall = Text where value > 0",
            "type Wall = Length where value > 0mm",
        ),
        Code::BadInput => (
            "An input is a size that the caller may change. It has a text for the reader, a default, and a range with both ends that all work. For a Text the range counts characters. Bool, Font, File and enums have none.",
            "input depth: Length = 5mm",
            "/// Outside, from front to back\ninput depth: Length = 5mm in 1mm..=9mm",
        ),
        Code::BadRule => (
            "A rule says which inputs go together, and is known before anything is built. So it reads inputs and plain values alone, computes with signs and functions such as `min`, and the defaults keep to it. What needs a `let`, a function of the model or the geometry is a matter for `ensure`.",
            "require width > hypot(3mm, 4mm) && printer.nozzle < width",
            "require width > 2mm, \"the wall would be too thin\"",
        ),
        Code::DuplicateName => (
            "Two inputs, functions, types, fields or cases have one name. Inside a function, a later `let` may use a name again.",
            "fn half(x: Length) -> Length { x / 2 }\nfn half(x: Angle) -> Angle { x / 2 }",
            "fn half(x: Length) -> Length { x / 2 }\nfn half_turn(x: Angle) -> Angle { x / 2 }",
        ),
        Code::NoBuild => (
            "A run starts at `fn build() -> Result<Design>`. It takes nothing, since every function can read the inputs.",
            "fn build(width: Length) -> Result<Solid> { box(width, depth: width, height: width, center: (0mm, 0mm, 0mm)) }",
            "",
        ),
        Code::CapitalLetter => (
            "Types and cases start with a capital, and values, fields and functions with a small letter.",
            "struct hole { radius: Length }",
            "struct Hole { radius: Length }",
        ),
        Code::NoCases => (
            "An enum without cases could have no value, so nothing could use it.",
            "enum Side {}",
            "enum Side { Left, Right }",
        ),
        Code::BadCommand => (
            "The command line has an argument that is not known, that has a wrong value, or that is missing. Nothing was read or written. `feruscad check --help` lists what `check` takes, and so for each other command.",
            "",
            "",
        ),
        Code::UnknownException => (
            "`--except` takes the name of an answer in the report, such as bed:lid, and no answer has this one. A slip of the pen would go unseen otherwise.",
            "",
            "",
        ),
        Code::UnknownCode => (
            "`feruscad explain` without a code lists all of them. A code stands in brackets behind the word error, as in error[open_path].",
            "",
            "",
        ),
        Code::UnknownTopic => (
            "The guide has nothing about these words, and the answer names what is most like them. `feruscad guide` without words lists all sections.",
            "",
            "",
        ),
        Code::BadProfile => (
            "The file behind `--printer`, or printer.json beside the model, is not the JSON profile of a printer. It is never left out in silence, since the parts would then fit another printer.",
            "",
            "",
        ),
        Code::BadValues => (
            "The file behind `--file` is no JSON object with `sizes` or `variants`, each name in it once, or `--variant` names none of them. Values are written as on the command line, so a length is a text with its unit, and whole numbers, true and false go without quotes.",
            "",
            "",
        ),
        Code::UnwritableFile => (
            "A file could not be written, so the one from before is still there as it was. The message has the reason of the system.",
            "",
            "",
        ),
        Code::UnknownName => (
            "No input, value or variable in reach has this name. A variable ends with its block.",
            "let half = widht / 2",
            "let half = width / 2",
        ),
        Code::UnknownType => (
            "The types are Length, Angle and the other quantities, Number, Int, Bool, Text, Point2, Point3, List<T>, Option<T>, Result<T>, the shapes such as Solid and Drawing, and your own.",
            "fn half(x: f64) -> f64 { x / 2 }",
            "fn half(x: Number) -> Number { x / 2 }",
        ),
        Code::UnknownCall => (
            "No function has this name, or none that works on this value. `feruscad calls` lists all, and `feruscad calls Solid` those of a type.",
            "let ring = circle(radius: width)?.extruded(5mm)?",
            "let ring = circle(radius: width)?.extrude(5mm)?",
        ),
        Code::UnknownField => (
            "The value has no such field. Points have x, y and z.",
            "let half = (width, 2mm).width / 2",
            "let half = (width, 2mm).x / 2",
        ),
        Code::UnknownCase => (
            "The enum has no such case.",
            "let fit: Fit = .Slide",
            "let fit: Fit = .Sliding",
        ),
        Code::TypeMismatch => (
            "A value of one type stands where another one is needed.",
            "let label: Text = width",
            "let label: Text = \"{width}\"",
        ),
        Code::UnitMismatch => (
            "The quantities do not go together: an angle is no length, and a length times a length is an area. Look for a factor that is missing or one too many.",
            "let around: Length = width * 90deg",
            "let around: Length = width * 90deg.radians()",
        ),
        Code::MissingUnit => (
            "A size needs its unit, right behind the number. Only 0 goes without one.",
            "let ring = circle(radius: 5)?",
            "let ring = circle(radius: 5mm)?",
        ),
        Code::OpenPath => (
            "A path is open until `close`, and only a closed outline has an inside that can become a solid.",
            "let wedge = path(from: (0mm, 0mm))?.line(to: (9mm, 0mm))?.line(to: (9mm, 9mm))?.extrude(5mm)?",
            "let wedge = path(from: (0mm, 0mm))?.line(to: (9mm, 0mm))?.line(to: (9mm, 9mm))?.close()?.extrude(5mm)?",
        ),
        Code::VerifiedDesign => (
            "The report of a verified design is about exactly that design, so it cannot be changed. The command verifies what `build` gives. A model only needs `verify` to choose between designs.",
            "fn made(design: Design) -> Result<Design> { verify(design)? }",
            "fn made(design: Design) -> Result<Design> { design }",
        ),
        Code::IgnoredFailure => (
            "A step that can fail gives a Result. `?` takes the value out, and ends the function with the fault if there is one. To go on after a fault, `match` it with Ok(x) and Err(fault).",
            "let ring: Loop = circle(radius: width)",
            "let ring: Loop = circle(radius: width)?",
        ),
        Code::MustBeUsed => (
            "A name or a field has the Result of a step, a fit or a requirement, or a value with one in it, and nothing looks at it: no line reads it, or `list.len()` only counts it, or a `_` in a `match` takes it with all others. So nobody would hear of a fault, or of a part that does not hold what the model asks. Write `?` behind the step, and hand fits and requirements to `design`. A name such as `_other` says that it does not matter, which `_` alone does not, and in a `match` an arm `Err(_) => ..`.",
            "let ring = circle(radius: width)",
            "let ring = circle(radius: width)?",
        ),
        Code::UnusedValue => (
            "Nothing changes a value after it is made, so a step whose value nobody takes does nothing. `solid.moved(..)` gives a new solid, and leaves the old one where it is.",
            "width * 2",
            "let double = width * 2",
        ),
        Code::MissingValue => (
            "A block ends with its value in the last line, without `return`.",
            "fn half(x: Length) -> Length { let y = x / 2 }",
            "fn half(x: Length) -> Length { x / 2 }",
        ),
        Code::BadQuestionMark => (
            "`?` belongs behind a step that gives a Result, in a function that gives one too.",
            "let half = (width / 2)?",
            "let half = width / 2",
        ),
        Code::CannotInfer => (
            "Nothing here tells the type. Write it behind the name.",
            "let holes = []",
            "let holes: List<Solid> = []",
        ),
        Code::Recursion => (
            "A function, type or value needs itself. Every loop has an end that is known before it starts, so go over a range or a list.",
            "fn sum(n: Int) -> Int { if n == 0 { 0 } else { n + sum(n - 1) } }",
            "fn sum(n: Int) -> Int { for i in 1..=n with sum = 0 { sum + i } }",
        ),
        Code::MissingArgument => (
            "The call needs one more value. Only parameters of the type Option<T> may be left out.",
            "let post = cylinder(radius: 3mm, height: 9mm)?",
            "let post = cylinder(radius: 3mm, height: 9mm, at: (0mm, 0mm, 0mm))?",
        ),
        Code::UnknownArgument => (
            "The function has no parameter with this name, or fewer than the call gives. `feruscad calls NAME` shows them.",
            "let ring = circle(r: 5mm)?",
            "let ring = circle(radius: 5mm)?",
        ),
        Code::DuplicateArgument => (
            "One name gets two values.",
            "let ring = circle(radius: 5mm, radius: 6mm)?",
            "let ring = circle(radius: 6mm)?",
        ),
        Code::UnnamedArgument => (
            "More than one parameter could take this value, so it needs a name. A name can be left out for the first value of a call, for a variable that is named like its parameter, and for a value that only one parameter could take, also as an `Option`, a `Number` or a `Drawing`.",
            "let plate = rectangle(20mm, 10mm)?",
            "let plate = rectangle(width: 20mm, height: 10mm)?",
        ),
        Code::MissingArm => (
            "A `match` has an arm for every case, or `_` for all others.",
            "let half: Option<Length> = Some(width)\nlet size = match half { Some(x) => x }",
            "let half: Option<Length> = Some(width)\nlet size = match half { Some(x) => x, None => 0mm }",
        ),
        Code::UnreachableArm => (
            "The arms above take everything that this one could.",
            "let half: Option<Length> = Some(width)\nlet size = match half { _ => 0mm, Some(x) => x }",
            "let half: Option<Length> = Some(width)\nlet size = match half { Some(x) => x, _ => 0mm }",
        ),
        Code::LostChange => (
            "A `let` in a loop makes a new value in each round, and the one outside with the same name stays as it is. So the files would lack what the loop does. `with` hands a value from round to round, and the loop gives the last one.",
            "let plate = rectangle(width: 40mm, height: 10mm)?.drawing()\nfor at in [10mm, -10mm] {\n    let plate = plate.cut(circle(radius: 2mm, at: (at, 0mm))?)?\n}\ndbg(plate.area())",
            "let plate = rectangle(width: 40mm, height: 10mm)?.drawing()\nlet plate = for at in [10mm, -10mm] with plate = plate {\n    plate.cut(circle(radius: 2mm, at: (at, 0mm))?)?\n}\ndbg(plate.area())",
        ),
        Code::UnusedBinding => (
            "Nothing reads this name. Often another one was meant. The model still runs.",
            "let half = width / 2",
            "let _half = width / 2",
        ),
        Code::UnansweredFailure => (
            "A step failed while the model ran, and no line that ran answered it: the `?` behind it stands in a branch that was not taken, in a loop without rounds, or behind another element of its list. The files are written all the same. Write `?` where the step is, look at it with `match`, or give it a name such as `_other` where a failure does not matter, which `_` alone does not say. `dbg` shows a failure, and answers nothing.",
            "let ring = circle(radius: 0mm)\nlet size = if width > 1m { ring?.area() } else { 1mm2 }\ndbg(size)",
            "let ring = circle(radius: 0mm)\nlet size = match ring { Ok(ring) => ring.area(), Err(_) => 1mm2 }\ndbg(size)",
        ),
        Code::UnknownSize => (
            "The command gives a size that the model has no input for. The hint has the nearest one, or all of them.",
            "",
            "",
        ),
        Code::UnreadableSize => (
            "A size of the command is not written as its type needs it. Sizes look as in the model: width=80mm, count=3, lid=true, fit=Snug.",
            "",
            "",
        ),
        Code::RefinementFailed => (
            "The value refused by a constructor or an input does not keep to the condition of its type.",
            "type Wall = Length where value >= 0.8mm\nlet wall = Wall(0.79mm)",
            "type Wall = Length where value >= 0.8mm\nlet wall = Wall(0.8mm)",
        ),
        Code::SizeOutOfRange => (
            "The model says which sizes work, and this one lies outside.",
            "",
            "",
        ),
        Code::BrokenRule => (
            "Each of these sizes works alone, and a rule of the model says that they do not go together. Nothing was built. `feruscad list` shows the rules beside the inputs.",
            "",
            "",
        ),
        Code::MissingFile => (
            "A file that an input names cannot be read. The default of the model goes from the folder of the model, and a path of the command from where you are.",
            "",
            "",
        ),
        Code::NotFinite => (
            "A number has no finite value, as after a division by zero or the root of a number below zero. Every number of a model has one, so no size can be hidden from the checks.",
            "let zero = width - width\nlet much = width / zero",
            "let zero = width - width\nlet much = if zero == 0mm { 1 } else { width / zero }",
        ),
        Code::WholeTooLarge => (
            "Whole numbers go up to 9007199254740992, so that each is exact as a Number too.",
            "let many = 9007199254740992\nlet more = many + many",
            "let many = 9007199254740992.0\nlet more = many + many",
        ),
        Code::BadIndex => (
            "The list has no element at this place, or the shape no side with this number. Both count from 0.",
            "let sizes = [1mm, 2mm]\nlet last = sizes[2]",
            "let sizes = [1mm, 2mm]\nlet last = sizes.last().or(0mm)",
        ),
        Code::NothingBetween => (
            "`clamp` gives the value within two ends, and here the low end is above the high one. Either answer would break one of the two limits, so the run ends.",
            "let low = 5mm\nlet high = 2mm\nlet size = clamp(3mm, low, high)",
            "let low = 2mm\nlet high = 5mm\nlet size = clamp(3mm, low, high)",
        ),
        Code::UnansweredCheck => (
            "`ensure`, or another step that gives no value, failed while the model ran, and no line that ran answered it, as with one element of a list that is left out. It has nothing else to tell than that something is wrong, so no design comes out. Write `?` behind it, look at it with `match`, or give it a name such as `_fits` where it does not matter. `_` alone only says that this line does not need it.",
            "let checks = [ensure(width > 1m, \"it is too small\"), ensure(width > 0mm, \"it is nothing\")]\nchecks[1]?",
            "let checks = [ensure(width < 1m, \"it is too large\"), ensure(width > 0mm, \"it is nothing\")]\nfor check in checks { check? }",
        ),
        Code::LostRequirement => (
            "The model made a fit or a requirement about parts of the design, and the design did not get it, as with one element of a list that is left out. So the files would look as if it held. Hand it to `design`, or give it a name such as `_limit` where it does not have to hold. `_` alone in a `let`, a loop or a pattern, and what a pattern leaves out, only says that this line does not need it.",
            "struct Lid { part: Part, limits: List<Requirement> }\nfn lid() -> Result<Lid> {\n    let own = part(\"lid\", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?\n    Lid(part: own, limits: [volume_at_most(own, 9cm3)?, volume_at_least(own, 0.1cm3)?])\n}\nfn build() -> Result<Design> {\n    let lid = lid()?\n    design(parts: [lid.part], requirements: [lid.limits[0]])\n}",
            "struct Lid { part: Part, limits: List<Requirement> }\nfn lid() -> Result<Lid> {\n    let own = part(\"lid\", box(width, depth: 5mm, height: 5mm, center: (0mm, 0mm, 0mm))?)?\n    Lid(part: own, limits: [volume_at_most(own, 9cm3)?, volume_at_least(own, 0.1cm3)?])\n}\nfn build() -> Result<Design> {\n    let lid = lid()?\n    design(parts: [lid.part], requirements: lid.limits)\n}",
        ),
        Code::Refused => (
            "An `ensure` of the model did not hold, or it gave a `fault` of its own. The text says what the author of the model asks for.",
            "ensure(width < 0mm, \"the width is below zero\")?",
            "ensure(width > 0mm, \"the width is not above zero\")?",
        ),
        Code::TooManySteps => (
            "A run may take 2 million calls and rounds, and 120 s unless `--seconds` allows more time. The model asks for more, which is most often a range with a wrong end, or a function of the model that every round calls again for the same value. Work that one out once, above the loop.",
            "for i in 0..9000000 { let _x = i }",
            "for i in 0..9 { let _x = i }",
        ),
        Code::ListTooLong => (
            "All lists of a run together may have 1 million elements, and one description of faces or edges 1000 conditions.",
            "let many = for i in 0..1500000 { i }",
            "let many = for i in 0..15 { i }",
        ),
        Code::TextTooLong => (
            "All texts of a run together may have 10 million letters. A loop that puts a text into itself doubles it each time.",
            "let long = for i in 0..60 with long = \"ab\" { \"{long}{long}\" }",
            "let long = for i in 0..5 with long = \"ab\" { \"{long}{long}\" }",
        ),
        Code::TooMuchMemory => (
            "A run may take 4 GB of memory. A loop that keeps many solids, height maps or files in a list needs that much. Read a file once and use its value again.",
            "",
            "",
        ),
        Code::Geometry => (
            "A step of the geometry gave a fault, whose own code says more.",
            "",
            "",
        ),
        Code::Internal => (
            "This is a mistake in FerusCAD, and not in the model. Please report it with the file that shows it.",
            "",
            "",
        ),
    }
}
