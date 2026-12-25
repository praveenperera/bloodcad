//! Writes programs that make sense, the same ones for the same seed
//!
//! It knows the types well enough that most programs pass the check. The few that do not are as good: both evaluators have
//! to refuse them at the same place

use std::fmt::Write as _;

use crate::types::{PLAIN, Ty};
use crate::units::{ANGLE, Factor, LENGTH, NUMBER, Powers, UNITS};

/// Numbers that only look like chance (splitmix64)
#[derive(Clone, Debug)]
pub struct Chance(u64);

impl Chance {
    /// All numbers follow from the seed
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ 0x5851_f42d_4c95_7f2d)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut own = self.0;
        own = (own ^ (own >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        own = (own ^ (own >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        own ^ (own >> 31)
    }

    /// Below this count
    pub fn below(&mut self, count: usize) -> usize {
        (self.next() % count.max(1) as u64) as usize
    }

    /// True in so many of a hundred
    pub fn percent(&mut self, count: usize) -> bool {
        self.below(100) < count
    }

    /// One of them
    pub fn one<'a, T>(&mut self, all: &'a [T]) -> &'a T {
        &all[self.below(all.len())]
    }
}

/// Prints all bits of a number: a whole number below 2^53, and the power of two that it stands for
pub(crate) fn bits_function() -> String {
    let power = |own: i32| format!("{:?}", 2f64.powi(own));
    let powers = [512, 512, 256, 128, 64, 32, 16, 8, 4, 2, 1];
    let powers: Vec<String> = powers
        .iter()
        .map(|own| format!("({}, {own})", power(*own)))
        .collect();
    format!(
        "fn bits(x: Number) -> Text {{
    if x == 0.0 {{ return \"0\" }}
    let start: (Number, Int) = (x.abs(), 0)
    let grown = for (by, count) in [{all}] with own = start {{
        let (size, power) = own
        if size * by < {top} {{ (size * by, power - count) }} else {{ own }}
    }}
    let (size, power) = for (by, count) in [{all}] with own = grown {{
        let (size, power) = own
        if size / by >= {half} {{ (size / by, power + count) }} else {{ own }}
    }}
    let sign = if x < 0 {{ \"-\" }} else {{ \"\" }}
    \"{{sign}}{{round(size)}}p{{power}}\"
}}
",
        all = powers.join(", "),
        top = power(53),
        half = power(52),
    )
}

struct Head {
    name: String,
    params: Vec<(String, Ty)>,
    gives: Ty,
}

/// Names and types of what a record or a case holds
type Fields = Vec<(String, Ty)>;

/// Writes one program
pub struct Maker {
    chance: Chance,
    names: Vec<Vec<(String, Ty)>>,
    records: Vec<(String, Fields)>,
    enums: Vec<(String, Vec<(String, Fields)>)>,
    functions: Vec<Head>,
    /// Whether the type of the next value is written around it, so that `0`, `[]` and `None` can stand there
    told: bool,
    /// Whether the function around can fail
    can_fail: bool,
    count: usize,
    /// How much more may be written before only short values are left
    room: i64,
    deep: usize,
}

const AREA: Powers = Powers([2, 0, 0, 0, 0]);
const LETTERS: [&str; 7] = ["a", "wall", "pin-1", "", "Ä ß", "x y", "ok"];

impl Maker {
    /// The program of a seed. Larger sizes give longer ones
    pub fn program(seed: u64, size: usize) -> String {
        let mut own = Self {
            chance: Chance::new(seed),
            names: vec![Vec::new()],
            records: Vec::new(),
            enums: Vec::new(),
            functions: Vec::new(),
            told: true,
            can_fail: false,
            count: 0,
            room: 0,
            deep: 0,
        };
        own.whole(size)
    }

    fn whole(&mut self, size: usize) -> String {
        let mut out = String::from("//! A generated model\n\n");
        let inputs = [
            ("width", Ty::Size(LENGTH), "20mm in 1mm..=90mm"),
            ("count", Ty::Int, "3 in 0..=9"),
            ("ratio", PLAIN, "0.5 in 0..=2.5"),
            ("label", Ty::Text, "\"rail\" in 1..=9"),
            ("solid", Ty::Bool, "true"),
            ("turned", Ty::Size(ANGLE), "30deg in -90deg..=90deg"),
        ];
        let used = 1 + self.chance.below(inputs.len());
        for (name, ty, range) in &inputs[..used] {
            let own = self.type_text(ty);
            let _ = writeln!(out, "/// A size\ninput {name}: {own} = {range}");
            self.names[0].push((name.to_string(), ty.clone()));
        }
        for at in 0..self.chance.below(3) {
            let fields = self.fields("f");
            let name = format!("R{at}");
            let _ = writeln!(out, "struct {name} {{ {} }}", self.fields_text(&fields));
            self.records.push((name, fields));
        }
        for at in 0..self.chance.below(3) {
            let is_plain = self.chance.percent(40);
            let cases = (0..1 + self.chance.below(3)).map(|own| {
                let fields = if is_plain || self.chance.percent(40) {
                    Vec::new()
                } else {
                    self.fields("v")
                };
                (format!("C{own}"), fields)
            });
            let cases: Vec<_> = cases.collect();
            let texts: Vec<String> = cases
                .iter()
                .map(|(name, fields)| match fields.is_empty() {
                    true => name.clone(),
                    false => format!("{name}({})", self.fields_text(fields)),
                })
                .collect();
            let name = format!("E{at}");
            let _ = writeln!(out, "enum {name} {{ {} }}", texts.join(", "));
            self.enums.push((name, cases));
        }
        out += &bits_function();

        for _ in 0..self.chance.below(3) {
            let ty = self.any_type(1);
            self.room = 60;
            let value = self.value(&ty, 2);
            let name = self.new_name();
            let own = self.type_text(&ty);
            let _ = writeln!(out, "let {name}: {own} = {value}");
            self.names[0].push((name, ty));
        }
        for at in 0..size {
            let params: Vec<(String, Ty)> = (0..self.chance.below(4))
                .map(|own| (format!("p{own}"), self.any_type(1)))
                .collect();
            let plain = self.any_type(2);
            self.can_fail = self.chance.percent(45);
            let gives = if self.can_fail {
                Ty::result(plain.clone())
            } else {
                plain.clone()
            };
            self.names.push(params.clone());
            self.room = 100 + 60 * size as i64;
            let body = self.body(&plain, 1);
            self.names.truncate(1);
            let head = format!(
                "fn f{at}({}) -> {}",
                self.fields_text(&params),
                self.type_text(&gives)
            );
            let _ = writeln!(out, "{head} {{\n{body}}}");
            self.functions.push(Head {
                name: format!("f{at}"),
                params,
                gives,
            });
        }

        self.can_fail = true;
        self.names.push(Vec::new());
        self.room = 160 + 40 * size as i64;
        let mut body = self.steps(3 + size, 1);
        let sizes: Vec<String> = (0..3).map(|_| self.fitting_size()).collect();
        let place = self.loose(&Ty::Point(3), 1);
        let _ = writeln!(
            body,
            "    let block = box(width: {}, depth: {}, height: {}, center: (0mm, 0mm, 0mm))?",
            sizes[0], sizes[1], sizes[2]
        );
        let _ = writeln!(body, "    dbg({place})");
        if self.chance.percent(50) {
            let _ = writeln!(
                body,
                "    let block = block.join(box(width: 2mm, depth: 2mm, height: {}, center: (0mm, 0mm, 200mm))?)?",
                self.fitting_size()
            );
        }
        body += "    design(parts: [part(\"block\", block)?])\n";
        let _ = writeln!(out, "fn build() -> Result<Design> {{\n{body}}}");
        out
    }

    /// A length between 1 mm and 90 mm
    fn fitting_size(&mut self) -> String {
        self.room = 20;
        let own = self.loose(&Ty::Size(LENGTH), 2);
        format!("clamp({own}, 1mm, 90mm)")
    }

    // ---------------------------------------------------------------- types

    fn fields(&mut self, start: &str) -> Vec<(String, Ty)> {
        (0..1 + self.chance.below(3))
            .map(|own| (format!("{start}{own}"), self.any_type(1)))
            .collect()
    }

    fn fields_text(&self, fields: &[(String, Ty)]) -> String {
        let all: Vec<String> = fields
            .iter()
            .map(|(name, ty)| format!("{name}: {}", self.type_text(ty)))
            .collect();
        all.join(", ")
    }

    fn any_type(&mut self, deep: usize) -> Ty {
        let quantities = [
            LENGTH,
            LENGTH,
            LENGTH,
            AREA,
            ANGLE,
            Powers([3, 0, 0, 0, 0]),
            Powers([0, 1, 0, 0, 0]),
            Powers([0, 0, 1, 0, 0]),
            Powers([1, 1, -2, 0, 0]),
            Powers([1, 0, -1, 0, 0]),
            Powers([-3, 1, 0, 0, 0]),
            Powers([4, 0, 0, 0, 0]),
        ];
        let count = if deep == 0 { 60 } else { 100 };
        match self.chance.below(count) {
            0..15 => Ty::Int,
            15..25 => PLAIN,
            25..43 => Ty::Size(*self.chance.one(&quantities)),
            43..50 => Ty::Bool,
            50..55 => Ty::Text,
            55..60 => Ty::Point(2 + self.chance.below(2)),
            60..72 => Ty::list(self.any_type(deep - 1)),
            72..80 => Ty::option(self.any_type(deep - 1)),
            80..87 => Ty::Tuple(vec![self.any_type(deep - 1), Ty::Bool]),
            87..94 if !self.records.is_empty() => Ty::Record(self.chance.below(self.records.len())),
            _ if !self.enums.is_empty() => Ty::Enum(self.chance.below(self.enums.len())),
            _ => Ty::Int,
        }
    }

    fn type_text(&self, ty: &Ty) -> String {
        match ty {
            Ty::Int => "Int".into(),
            Ty::Bool => "Bool".into(),
            Ty::Text => "Text".into(),
            Ty::Point(count) => format!("Point{count}"),
            Ty::List(of) => format!("List<{}>", self.type_text(of)),
            Ty::Option(of) => format!("Option<{}>", self.type_text(of)),
            Ty::Result(of) => format!("Result<{}>", self.type_text(of)),
            Ty::Tuple(all) => {
                let all: Vec<String> = all.iter().map(|own| self.type_text(own)).collect();
                format!("({})", all.join(", "))
            }
            Ty::Record(at) => self.records[*at].0.clone(),
            Ty::Enum(at) => self.enums[*at].0.clone(),
            Ty::Size(powers) => match powers.0 {
                [1, 0, -1, 0, 0] => "Length / Time".into(),
                [4, 0, 0, 0, 0] => "Length^4".into(),
                _ => powers.to_string(),
            },
            _ => "Fault".into(),
        }
    }

    // ---------------------------------------------------------------- steps

    /// A value where nothing around says its type, so it has to say all of it itself
    fn loose(&mut self, ty: &Ty, deep: usize) -> String {
        let before = std::mem::replace(&mut self.told, false);
        let own = self.value(ty, deep);
        self.told = before;
        own
    }

    /// A value where the type is written
    fn fixed(&mut self, ty: &Ty, deep: usize) -> String {
        let before = std::mem::replace(&mut self.told, true);
        let own = self.value(ty, deep);
        self.told = before;
        own
    }

    fn new_name(&mut self) -> String {
        if self.names.len() > 1
            && self.chance.percent(12)
            && let Some((name, _)) = self.names.last().and_then(|own| own.first())
        {
            return name.clone();
        }
        self.count += 1;
        format!("v{}", self.count)
    }

    fn body(&mut self, gives: &Ty, inside: usize) -> String {
        let count = self.chance.below(4);
        let mut out = self.steps(count, inside);
        let value = on_a_line(self.value(gives, 3));
        let pad = "    ".repeat(inside);
        let _ = writeln!(out, "{pad}{value}");
        out
    }

    fn steps(&mut self, count: usize, inside: usize) -> String {
        let pad = "    ".repeat(inside);
        let mut out = String::new();
        for _ in 0..count {
            match self.chance.below(100) {
                0..45 => {
                    let ty = self.any_type(2);
                    let is_typed = self.chance.percent(60);
                    let value = if is_typed {
                        self.fixed(&ty, 3)
                    } else {
                        self.loose(&ty, 3)
                    };
                    let name = self.new_name();
                    let typed = if is_typed {
                        format!(": {}", self.type_text(&ty))
                    } else {
                        String::new()
                    };
                    let _ = writeln!(out, "{pad}let {name}{typed} = {value}");
                    self.keep(name, ty);
                }
                45..52 => {
                    let own = Ty::Tuple(vec![self.any_type(1), Ty::Bool]);
                    let value = self.value(&own, 2);
                    let (first, second) = (self.new_name(), self.new_name());
                    let typed = self.type_text(&own);
                    let _ = writeln!(out, "{pad}let ({first}, {second}): {typed} = {value}");
                    let Ty::Tuple(parts) = own else { continue };
                    self.keep(first, parts[0].clone());
                    self.keep(second, Ty::Bool);
                }
                52..67 => {
                    let ty = self.any_type(2);
                    let value = self.loose(&ty, 3);
                    let _ = writeln!(out, "{pad}dbg({value})");
                }
                67..80 => {
                    let value = self.value(&PLAIN, 3);
                    let _ = writeln!(out, "{pad}dbg(bits({value}))");
                }
                80..86 if self.can_fail => {
                    let condition = self.fixed(&Ty::Bool, 2);
                    let reason = self.value(&Ty::Text, 1);
                    let often = if self.chance.percent(70) {
                        " || true"
                    } else {
                        ""
                    };
                    let _ = writeln!(out, "{pad}ensure(({condition}){often}, {reason})?");
                }
                80..93 if inside < 4 => {
                    let condition = self.fixed(&Ty::Bool, 2);
                    self.names.push(Vec::new());
                    let then = self.steps(1, inside + 1);
                    self.names.pop();
                    let _ = writeln!(out, "{pad}if {condition} {{\n{then}{pad}}}");
                }
                _ if inside < 4 => {
                    let over = self.over();
                    self.names.push(vec![over.0.clone()]);
                    let then = self.steps(1, inside + 1);
                    self.names.pop();
                    let ((name, _), over) = over;
                    let _ = writeln!(out, "{pad}for {name} in {over} {{\n{then}{pad}}}");
                }
                _ => {}
            }
        }
        out
    }

    fn keep(&mut self, name: String, ty: Ty) {
        if let Some(own) = self.names.last_mut() {
            own.retain(|own| own.0 != name);
            own.push((name, ty));
        }
    }

    /// What a loop goes over, and its name
    fn over(&mut self) -> ((String, Ty), String) {
        let name = self.new_name();
        if self.chance.percent(60) {
            let low = self.chance.below(3);
            let high = self.chance.below(5);
            let whole = if self.chance.percent(30) { "=" } else { "" };
            ((name, Ty::Int), format!("{low}..{whole}{high}"))
        } else {
            let of = self.any_type(1);
            let list = self.loose(&Ty::list(of.clone()), 1);
            ((name, of), list)
        }
    }

    // ---------------------------------------------------------------- values

    /// A value of a type
    fn value(&mut self, ty: &Ty, deep: usize) -> String {
        self.room -= 1;
        self.deep += 1;
        let own = if deep == 0 || self.room < 0 || self.deep > 12 {
            self.short(ty)
        } else {
            self.long(ty, deep - 1)
        };
        self.deep -= 1;
        own
    }

    /// The names of this type that can be read here. A later one of the same name hides an earlier one
    fn named(&self, ty: &Ty) -> Vec<String> {
        let mut seen: Vec<&str> = Vec::new();
        let mut all = Vec::new();
        for (name, own) in self.names.iter().rev().flat_map(|own| own.iter().rev()) {
            if seen.contains(&name.as_str()) {
                continue;
            }
            seen.push(name);
            if own == ty {
                all.push(name.clone());
            }
            match own {
                Ty::Record(at) => {
                    let fields = self.records[*at].1.iter().filter(|own| own.1 == *ty);
                    all.extend(fields.map(|own| format!("{name}.{}", own.0)));
                }
                Ty::Point(count) if *ty == Ty::Size(LENGTH) => {
                    all.extend(
                        ["x", "y", "z"][..*count]
                            .iter()
                            .map(|own| format!("{name}.{own}")),
                    );
                }
                _ => {}
            }
        }
        all
    }

    fn short(&mut self, ty: &Ty) -> String {
        let names = self.named(ty);
        if !names.is_empty() && self.chance.percent(75) {
            return self.chance.one(&names).clone();
        }
        match ty {
            Ty::Int => {
                let common = ["0", "1", "2", "3", "7", "10", "(-1)", "(-4)", "1_000"];
                if self.chance.percent(1) {
                    "9007199254740992".into()
                } else {
                    self.chance.one(&common).to_string()
                }
            }
            Ty::Size(NUMBER) if !self.told => {
                let common = [
                    "0.5", "2.25", "1e3", "0.1", "(-1.5)", "1.2e-3", "0.0", "3.0",
                ];
                self.chance.one(&common).to_string()
            }
            Ty::Size(NUMBER) => {
                let common = [
                    "0", "1", "0.5", "2.25", "1e3", "0.1", "(-1.5)", "3", "1.2e-3",
                ];
                self.chance.one(&common).to_string()
            }
            Ty::Size(powers) => self.size(*powers),
            Ty::Bool => self.chance.one(&["true", "false"]).to_string(),
            Ty::Text => format!("\"{}\"", self.chance.one(&LETTERS)),
            Ty::Point(count) => {
                let all: Vec<String> = (0..*count).map(|_| self.size(LENGTH)).collect();
                format!("({})", all.join(", "))
            }
            Ty::List(of) => {
                let all: Vec<String> = {
                    let least = usize::from(!self.told);
                    let count = self.chance.below(4).max(least);
                    (0..count).map(|_| self.short(of))
                }
                .collect();
                format!("[{}]", all.join(", "))
            }
            Ty::Option(of) => match self.told && self.chance.percent(30) {
                true => "None".into(),
                false => format!("Some({})", self.short(of)),
            },
            Ty::Tuple(all) => {
                let all: Vec<String> = all.iter().map(|own| self.short(own)).collect();
                format!("({})", all.join(", "))
            }
            Ty::Record(at) => {
                let (name, fields) = self.records[*at].clone();
                let values: Vec<String> = fields
                    .iter()
                    .map(|(name, ty)| format!("{name}: {}", self.short_fixed(ty)))
                    .collect();
                format!("{name}({})", values.join(", "))
            }
            Ty::Enum(at) => {
                let (name, cases) = self.enums[*at].clone();
                let (case, fields) = self.chance.one(&cases).clone();
                let values: Vec<String> = fields
                    .iter()
                    .map(|(name, ty)| format!("{name}: {}", self.short_fixed(ty)))
                    .collect();
                let case = if values.is_empty() {
                    case
                } else {
                    format!("{case}({})", values.join(", "))
                };
                // several enums have a case of this name, so the name of the enum is often needed
                if !self.told || self.chance.percent(80) {
                    format!("{name}.{case}")
                } else {
                    format!(".{case}")
                }
            }
            _ => "fault(\"why\")".into(),
        }
    }

    fn short_fixed(&mut self, ty: &Ty) -> String {
        let before = std::mem::replace(&mut self.told, true);
        let own = self.short(ty);
        self.told = before;
        own
    }

    /// A quantity with a unit of it, or as a product
    fn size(&mut self, powers: Powers) -> String {
        if self.told && self.chance.percent(8) {
            return "0".into();
        }
        let units: Vec<&str> = UNITS
            .iter()
            .filter(|own| own.powers == powers)
            .filter(|own| !matches!(own.factor, Factor::Exact(_, ..=-7)))
            .map(|own| own.name)
            .collect();
        let count = *self
            .chance
            .one(&["1", "2", "0.5", "7.25", "12", "0.1", "3.3", "40"]);
        let own = if units.is_empty() {
            let mut own = count.to_string();
            for (unit, power) in ["mm", "t", "s", "K", "deg"].iter().zip(powers.0) {
                for _ in 0..power.abs() {
                    let sign = if power > 0 { "*" } else { "/" };
                    let _ = write!(own, " {sign} 1{unit}");
                }
            }
            format!("({own})")
        } else {
            format!("{count}{}", self.chance.one(&units))
        };
        if self.chance.percent(15) {
            format!("(-{own})")
        } else {
            own
        }
    }

    fn long(&mut self, ty: &Ty, deep: usize) -> String {
        match self.chance.below(100) {
            0..4 => return self.short(ty),
            4..12 => {
                let own = self.value(ty, deep);
                return format!("dbg({own})");
            }
            12..18 => {
                let condition = self.fixed(&Ty::Bool, deep);
                let (then, other) = (self.value(ty, deep), self.value(ty, deep));
                return format!("(if {condition} {{ {then} }} else {{ {other} }})");
            }
            18..22 => {
                let inner = self.any_type(1);
                let first = self.fixed(&inner, deep);
                let name = self.new_name();
                let typed = self.type_text(&inner);
                self.names.push(vec![(name.clone(), inner)]);
                let then = on_a_line(self.value(ty, deep));
                self.names.pop();
                return format!("{{\n let {name}: {typed} = {first}\n {then} }}");
            }
            22..34 => {
                if let Some(own) = self.call(ty, deep) {
                    return own;
                }
            }
            34..39 => {
                let own = self.loose(&Ty::option(ty.clone()), deep);
                let other = self.loose(ty, deep);
                return format!("{}.or({other})", bracketed(&own));
            }
            39..43 => {
                let count = 1 + self.chance.below(3);
                let all: Vec<String> = (0..count).map(|_| self.loose(ty, deep)).collect();
                let place = if self.chance.percent(90) {
                    self.chance.below(count).to_string()
                } else {
                    self.fixed(&Ty::Int, deep)
                };
                return format!("[{}][{place}]", all.join(", "));
            }
            43..50 => {
                let ((name, element), over) = self.over();
                let start = self.loose(ty, deep);
                self.count += 1;
                let both = format!("w{}", self.count);
                self.names
                    .push(vec![(name.clone(), element), (both.clone(), ty.clone())]);
                let only = if self.chance.percent(30) {
                    format!(" if {}", self.fixed(&Ty::Bool, 1))
                } else {
                    String::new()
                };
                let own = self.fixed(ty, deep);
                self.names.pop();
                return format!("(for {name} in {over}{only} with {both} = {start} {{ {own} }})");
            }
            50..56 => {
                if let Some(own) = self.matched(ty, deep) {
                    return own;
                }
            }
            _ => {}
        }
        self.own_way(ty, deep)
    }

    /// A call of a function of the program
    fn call(&mut self, ty: &Ty, deep: usize) -> Option<String> {
        let result = Ty::result(ty.clone());
        let fits = |own: &&Head| own.gives == *ty || own.gives == result;
        let fitting: Vec<usize> = (0..self.functions.len())
            .filter(|own| fits(&&self.functions[*own]))
            .collect();
        if fitting.is_empty() {
            return None;
        }
        let which = *self.chance.one(&fitting);
        let head = &self.functions[which];
        let (name, params) = (head.name.clone(), head.params.clone());
        let fails = head.gives != *ty;
        let mut values: Vec<String> = Vec::new();
        for (at, (name, ty)) in params.iter().enumerate() {
            let own = self.fixed(ty, deep.min(2));
            if at == 0 && self.chance.percent(60) {
                values.push(own);
            } else {
                values.push(format!("{name}: {own}"));
            }
        }
        // named values can stand in any order
        if values.len() > 1 && self.chance.percent(40) {
            let at = self.chance.below(values.len());
            values.swap(0, at);
        }
        let call = format!("{name}({})", values.join(", "));
        if !fails {
            return Some(call);
        }
        if self.can_fail && self.chance.percent(60) {
            return Some(format!("{call}?"));
        }
        let other = on_a_line(self.value(ty, deep.min(2)));
        Some(format!(
            "(match {call} {{ Ok(good) => good, Err(why) => {{\n dbg(why)\n {other} }} }})"
        ))
    }

    fn matched(&mut self, ty: &Ty, deep: usize) -> Option<String> {
        if self.chance.percent(40) || self.enums.is_empty() {
            let of = self.loose(&Ty::Int, deep);
            let arms: Vec<String> = (0..2)
                .map(|own| format!("{own} => {}", self.value(ty, deep)))
                .collect();
            let last = self.value(ty, deep);
            return Some(format!(
                "(match {of} {{ {}, _ => {last} }})",
                arms.join(", ")
            ));
        }
        let which = self.chance.below(self.enums.len());
        let of = self.loose(&Ty::Enum(which), deep.min(1));
        let cases = self.enums[which].1.clone();
        let mut arms = Vec::new();
        for (case, fields) in cases {
            self.names.push(Vec::new());
            let names: Vec<String> = fields
                .iter()
                .map(|(name, ty)| {
                    self.count += 1;
                    let own = format!("m{}", self.count);
                    self.keep(own.clone(), ty.clone());
                    format!("{name}: {own}")
                })
                .collect();
            let shape = if names.is_empty() {
                format!(".{case}")
            } else {
                format!(".{case}({})", names.join(", "))
            };
            let own = self.value(ty, deep);
            self.names.pop();
            arms.push(format!("{shape} => {own}"));
        }
        Some(format!("(match {of} {{ {} }})", arms.join(", ")))
    }

    /// A sum of two values, sometimes without the brackets that would say what belongs together
    fn signed(&mut self, sign: &str, left: &Ty, right: &Ty, deep: usize) -> String {
        let (left, right) = (self.loose(left, deep), self.loose(right, deep));
        // a sum of sums means the same without brackets, and a comparison of a comparison is no program
        let is_loose = ["+", "-", "&&", "||"].contains(&sign);
        let (left, right) = if is_loose {
            (left, right)
        } else {
            (bracketed(&left), bracketed(&right))
        };
        let compares = ["<", "<=", ">", ">=", "==", "!="].contains(&sign);
        if !compares && self.chance.percent(12) {
            format!("{left} {sign} {right}")
        } else {
            format!("({left} {sign} {right})")
        }
    }

    fn own_way(&mut self, ty: &Ty, deep: usize) -> String {
        match ty {
            Ty::Int => match self.chance.below(16) {
                0..3 => self.signed("+", ty, ty, deep),
                3..5 => self.signed("-", ty, ty, deep),
                5..7 => self.signed("*", ty, ty, deep),
                7 => self.signed("%", ty, ty, deep),
                8 => {
                    let own = self.loose(ty, deep);
                    let by = self.fixed(ty, 0);
                    format!("{}.div({by})", bracketed(&own))
                }
                9 | 10 => {
                    let name = *self.chance.one(&["floor", "ceil", "round"]);
                    let own = self.value(&PLAIN, deep);
                    format!("{name}({own})")
                }
                11 => {
                    let of = self.any_type(1);
                    let own = self.loose(&Ty::list(of), deep);
                    format!("{}.len()", bracketed(&own))
                }
                12 => {
                    let own = self.loose(&Ty::Text, deep);
                    format!("{}.len()", bracketed(&own))
                }
                13 => format!("(-{})", bracketed(&self.loose(ty, deep))),
                _ => self.of_order(ty, deep),
            },
            Ty::Size(powers) => self.quantity(*powers, deep),
            Ty::Bool => match self.chance.below(12) {
                0..5 => {
                    let of = match self.chance.below(3) {
                        0 => Ty::Int,
                        1 => PLAIN,
                        _ => Ty::Size(LENGTH),
                    };
                    let sign = *self.chance.one(&["<", "<=", ">", ">=", "==", "!="]);
                    self.signed(sign, &of, &of, deep)
                }
                5 => self.signed("&&", ty, ty, deep),
                6 => self.signed("||", ty, ty, deep),
                7 => format!("(!{})", bracketed(&self.loose(ty, deep))),
                8 => {
                    let of = self.any_type(1);
                    let own = self.loose(&Ty::option(of), deep);
                    let name = *self.chance.one(&["is_some", "is_none"]);
                    format!("{}.{name}()", bracketed(&own))
                }
                9 => {
                    let of = self.any_type(1);
                    let own = self.loose(&Ty::list(of), deep);
                    format!("{}.is_empty()", bracketed(&own))
                }
                10 => self.signed("==", &Ty::Text, &Ty::Text, deep),
                _ => self.signed("!=", ty, ty, deep),
            },
            Ty::Text => match self.chance.below(4) {
                0 => {
                    let name = *self.chance.one(&["upper", "lower"]);
                    format!("{name}({})", self.value(ty, deep))
                }
                _ => {
                    let all = [
                        Ty::Int,
                        PLAIN,
                        Ty::Size(LENGTH),
                        Ty::Bool,
                        Ty::Point(2),
                        Ty::Size(AREA),
                    ];
                    let of = self.chance.one(&all).clone();
                    // no quotes and no new lines can stand in the braces
                    let own = self.loose(&of, deep.min(1));
                    if own.contains(['"', '\n', '{']) {
                        return self.short(ty);
                    }
                    format!("\"{}{{{own}}}\"", self.chance.one(&LETTERS))
                }
            },
            Ty::Point(count) => match self.chance.below(8) {
                0..3 => {
                    let length = Ty::Size(LENGTH);
                    let all: Vec<String> = (0..*count).map(|_| self.value(&length, deep)).collect();
                    format!("({})", all.join(", "))
                }
                3 => self.signed("+", ty, ty, deep),
                4 => self.signed("-", ty, ty, deep),
                5 => self.signed("*", ty, &PLAIN, deep),
                6 => self.signed("/", ty, &PLAIN, deep),
                _ => format!("(-{})", bracketed(&self.loose(ty, deep))),
            },
            Ty::List(of) => match self.chance.below(8) {
                0..3 => {
                    let least = usize::from(!self.told);
                    let count = self.chance.below(4).max(least);
                    let all: Vec<String> = (0..count).map(|_| self.value(of, deep)).collect();
                    format!("[{}]", all.join(", "))
                }
                3..6 => {
                    let ((name, element), over) = self.over();
                    self.names.push(vec![(name.clone(), element)]);
                    let only = if self.chance.percent(30) {
                        format!(" if {}", self.fixed(&Ty::Bool, 1))
                    } else {
                        String::new()
                    };
                    let own = self.value(of, deep);
                    self.names.pop();
                    format!("(for {name} in {over}{only} {{ {own} }})")
                }
                6 => format!("{}.reversed()", bracketed(&self.loose(ty, deep))),
                _ if **of == Ty::Text => format!("chars({})", self.value(&Ty::Text, deep)),
                _ => {
                    let (own, more) = (self.loose(ty, deep), self.loose(ty, deep));
                    format!("{}.concat({more})", bracketed(&own))
                }
            },
            Ty::Option(of) => match self.chance.below(3) {
                0 => format!("Some({})", self.value(of, deep)),
                _ => {
                    let own = self.loose(&Ty::list((**of).clone()), deep);
                    let name = *self.chance.one(&["first", "last"]);
                    format!("{}.{name}()", bracketed(&own))
                }
            },
            Ty::Tuple(all) => {
                let all: Vec<String> = all.iter().map(|own| self.value(own, deep)).collect();
                format!("({})", all.join(", "))
            }
            Ty::Record(at) => {
                let (name, fields) = self.records[*at].clone();
                let mut values: Vec<String> = fields
                    .iter()
                    .map(|(name, ty)| format!("{name}: {}", self.fixed(ty, deep)))
                    .collect();
                if self.chance.percent(40) {
                    values.reverse();
                }
                format!("{name}({})", values.join(", "))
            }
            _ => self.short(ty),
        }
    }

    /// `min`, `max`, `clamp`, `abs` and `sum`, which keep the type
    fn of_order(&mut self, ty: &Ty, deep: usize) -> String {
        match self.chance.below(6) {
            0 | 1 => {
                let name = *self.chance.one(&["min", "max"]);
                format!("{name}({}, {})", self.loose(ty, deep), self.loose(ty, deep))
            }
            2 => {
                let own = self.loose(ty, deep);
                let (low, high) = (self.loose(ty, 0), self.loose(ty, 0));
                if self.chance.percent(1) {
                    format!("clamp({own}, {low}, {high})")
                } else {
                    format!("clamp({own}, min({low}, {high}), max({low}, {high}))")
                }
            }
            3 => format!("abs({})", self.loose(ty, deep)),
            _ => {
                let own = self.loose(&Ty::list(ty.clone()), deep);
                format!("{}.sum()", bracketed(&own))
            }
        }
    }

    fn quantity(&mut self, powers: Powers, deep: usize) -> String {
        let ty = Ty::Size(powers);
        match self.chance.below(16) {
            0..2 => self.signed("+", &ty, &ty, deep),
            2..4 => self.signed("-", &ty, &ty, deep),
            4 => self.signed("*", &ty, &PLAIN, deep),
            5 => self.signed("*", &Ty::Int, &ty, deep),
            6 => self.signed("/", &ty, &PLAIN, deep),
            7 | 8 => {
                // a product or a ratio of two other quantities
                let by = *self.chance.one(&[
                    LENGTH,
                    AREA,
                    Powers([0, 0, 1, 0, 0]),
                    Powers([0, 1, 0, 0, 0]),
                ]);
                let times = if self.chance.percent(50) { 1 } else { -1 };
                match powers.with(by, times) {
                    Some(own) => {
                        let sign = if times == 1 { "/" } else { "*" };
                        self.signed(sign, &Ty::Size(own), &Ty::Size(by), deep)
                    }
                    None => self.short(&ty),
                }
            }
            9 => format!("(-{})", bracketed(&self.loose(&ty, deep))),
            10 => match powers.with(powers, 1) {
                Some(own) => {
                    let first = bracketed(&self.loose(&ty, deep));
                    format!(
                        "sqrt({first} * {first} + {})",
                        self.loose(&Ty::Size(own), 0)
                    )
                }
                None => self.short(&ty),
            },
            11 if powers == NUMBER => {
                let name = *self.chance.one(&["sin", "cos", "tan", "radians"]);
                format!("{name}({})", self.loose(&Ty::Size(ANGLE), deep))
            }
            12 if powers == NUMBER => {
                let name = *self.chance.one(&["exp", "ln"]);
                format!("{name}({})", self.loose(&ty, deep))
            }
            13 if powers == NUMBER => {
                format!("pow({}, {})", self.loose(&ty, deep), self.loose(&ty, 0))
            }
            11 if powers == ANGLE => {
                let of = Ty::Size(LENGTH);
                format!(
                    "atan2({}, {})",
                    self.loose(&of, deep),
                    self.loose(&of, deep)
                )
            }
            12 | 13 if powers == ANGLE => {
                let name = *self.chance.one(&["asin", "acos", "atan"]);
                format!("{name}({})", self.loose(&PLAIN, deep))
            }
            11 => format!(
                "hypot({}, {})",
                self.loose(&ty, deep),
                self.loose(&ty, deep)
            ),
            12 => self.signed("%", &ty, &ty, deep),
            _ => self.of_order(&ty, deep),
        }
    }
}

/// A value on a line of its own. A dot at its start would make it go on with the line before
fn on_a_line(own: String) -> String {
    if own.starts_with('.') {
        format!("({own})")
    } else {
        own
    }
}

/// Something that a dot or a sign can stand beside
fn bracketed(own: &str) -> String {
    let mut deep = 0;
    let is_loose = own.chars().any(|letter| {
        match letter {
            '(' | '[' | '{' => deep += 1,
            ')' | ']' | '}' => deep -= 1,
            _ => {}
        }
        deep == 0 && letter == ' '
    });
    if is_loose {
        format!("({own})")
    } else {
        own.to_string()
    }
}
