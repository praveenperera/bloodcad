//! Reads the solids, faces, names and colors of a STEP file, in the text form of ISO 10303-21
//!
//! It reads what a comparison needs and leaves the geometry of the faces alone. The file is untrusted: how deep its lists
//! nest is limited, and references that go in circles end

use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};

use bloodcad_check::{Bounds, Point};
use serde::{Deserialize, Serialize};

/// Lists nest three deep in the files that programs write
const DEEPEST: usize = 32;

/// How many entries are looked at in all. A file of a million faces takes some ten million, and one that names the same
/// faces from many solids could take for ever
const MOST_STEPS: u64 = 300_000_000;

/// All that is compared of a STEP file
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepModel {
    /// The names of all products, sorted. An assembly is one too
    pub products: Vec<String>,
    /// How often parts are put into assemblies
    pub placed: usize,
    /// The unit of its lengths, in the words of the file, such as `.MILLI. .METRE.`
    pub length_unit: String,
    /// The solids, in the order of the file
    pub solids: Vec<Solid>,
}

/// A solid of a STEP file
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Solid {
    /// The name of its product, or its own one, or nothing
    pub name: String,
    /// How many hollows it has
    pub hollows: usize,
    /// How many faces have each kind of surface, by the word of the standard such as `PLANE`
    pub faces: BTreeMap<String, u64>,
    /// How many faces have each color, as `#RRGGBB`. Faces without a color are not in here
    pub colors: BTreeMap<String, u64>,
    /// The box around all corners of its faces. Nothing when it has no corners, as a ball
    pub corners: Option<Bounds>,
}

/// Why a STEP file cannot be read
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum StepError {
    /// It does not begin like one
    #[error("this is no STEP file, which begins with ISO-10303-21")]
    NoStep,
    /// The text is broken
    #[error("line {line} is broken: {why}")]
    Broken {
        /// The line, counted from 1
        line: usize,
        /// What is wrong
        why: &'static str,
    },
    /// Two entries have one number
    #[error("#{0} is there twice")]
    Twice(u64),
    /// An entry names one that is not there
    #[error("#{from} names #{to}, which is not there")]
    Lost {
        /// The entry
        from: u64,
        /// The one it names
        to: u64,
    },
    /// An entry does not have what its kind has to have
    #[error("#{0} is not what its name says")]
    Odd(u64),
    /// Its entries name each other so often that to follow them all takes too long
    #[error("its entries name each other too often to follow them all")]
    TooMuch,
    /// Nothing that takes up room
    #[error("there is no solid in it")]
    NoSolid,
}

type Result<T> = std::result::Result<T, StepError>;

#[derive(Clone, Debug, PartialEq)]
enum Term {
    Ref(u64),
    Number(f64),
    Text(String),
    /// A word between points, or one of the signs for nothing
    Word(String),
    List(Vec<Term>),
    Typed(Typed),
}

#[derive(Clone, Debug, PartialEq)]
struct Typed {
    kind: String,
    terms: Vec<Term>,
}

struct Text<'a> {
    left: &'a [u8],
    whole: &'a [u8],
}

impl<'a> Text<'a> {
    fn new(whole: &'a [u8]) -> Self {
        Self { left: whole, whole }
    }

    fn broken(&self, why: &'static str) -> StepError {
        let read = &self.whole[..self.whole.len() - self.left.len()];
        StepError::Broken {
            line: 1 + read.iter().filter(|&&b| b == b'\n').count(),
            why,
        }
    }

    /// Goes past blanks and remarks
    fn skip(&mut self) -> Result<()> {
        loop {
            let blank = self.left.iter().take_while(|b| b.is_ascii_whitespace());
            self.left = &self.left[blank.count()..];
            if !self.left.starts_with(b"/*") {
                return Ok(());
            }
            let end = self.left.windows(2).skip(2).position(|w| w == b"*/");
            let end = end.ok_or_else(|| self.broken("a remark does not end"))?;
            self.left = &self.left[end + 4..];
        }
    }

    fn next_is(&mut self, sign: u8) -> Result<bool> {
        self.skip()?;
        let is = self.left.first() == Some(&sign);
        if is {
            self.left = &self.left[1..];
        }
        Ok(is)
    }

    fn need(&mut self, sign: u8, why: &'static str) -> Result<()> {
        if self.next_is(sign)? {
            Ok(())
        } else {
            Err(self.broken(why))
        }
    }

    fn while_in(&mut self, is_in: impl Fn(u8) -> bool) -> String {
        let count = self.left.iter().take_while(|&&b| is_in(b)).count();
        let (word, left) = self.left.split_at(count);
        self.left = left;
        String::from_utf8_lossy(word).into_owned()
    }

    fn name(&mut self) -> Result<String> {
        self.skip()?;
        let name =
            self.while_in(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'!');
        if name.is_empty() {
            return Err(self.broken("a name is missing"));
        }
        Ok(name)
    }

    fn number(&mut self) -> Result<u64> {
        let digits = self.while_in(|b| b.is_ascii_digit());
        digits
            .parse()
            .map_err(|_| self.broken("this is no number of an entry"))
    }

    /// Text up to the next single quote. Two of them stand for one inside of it
    fn text(&mut self) -> Result<Term> {
        let mut out = Vec::new();
        loop {
            let Some(end) = self.left.iter().position(|&b| b == b'\'') else {
                return Err(self.broken("a text does not end"));
            };
            out.extend_from_slice(&self.left[..end]);
            self.left = &self.left[end + 1..];
            if self.left.first() != Some(&b'\'') {
                return Ok(Term::Text(String::from_utf8_lossy(&out).into_owned()));
            }
            out.push(b'\'');
            self.left = &self.left[1..];
        }
    }

    fn terms(&mut self, depth: usize) -> Result<Vec<Term>> {
        if depth > DEEPEST {
            return Err(self.broken("lists nest too deep"));
        }
        self.need(b'(', "a ( is missing")?;
        let mut out = Vec::new();
        if self.next_is(b')')? {
            return Ok(out);
        }
        loop {
            out.push(self.term(depth)?);
            if self.next_is(b')')? {
                return Ok(out);
            }
            self.need(b',', "a comma or a ) is missing")?;
        }
    }

    fn term(&mut self, depth: usize) -> Result<Term> {
        self.skip()?;
        let Some(&first) = self.left.first() else {
            return Err(self.broken("it ends in the middle of an entry"));
        };
        match first {
            b'#' => {
                self.left = &self.left[1..];
                Ok(Term::Ref(self.number()?))
            }
            b'\'' => {
                self.left = &self.left[1..];
                self.text()
            }
            b'(' => Ok(Term::List(self.terms(depth + 1)?)),
            b'$' | b'*' => {
                self.left = &self.left[1..];
                Ok(Term::Word(char::from(first).to_string()))
            }
            b'.' => {
                self.left = &self.left[1..];
                let word = self.while_in(|b| b.is_ascii_alphanumeric() || b == b'_');
                self.need(b'.', "a word does not end")?;
                Ok(Term::Word(format!(".{word}.")))
            }
            b'"' => {
                self.left = &self.left[1..];
                let bits = self.while_in(|b| b != b'"');
                self.need(b'"', "a number of bits does not end")?;
                Ok(Term::Word(format!("\"{bits}\"")))
            }
            b'0'..=b'9' | b'-' | b'+' => {
                let is_part = |b: u8| b.is_ascii_digit() || b"+-.eE".contains(&b);
                let number = self.while_in(is_part);
                match number.parse::<f64>() {
                    Ok(x) if x.is_finite() => Ok(Term::Number(x)),
                    _ => Err(self.broken("this is no number")),
                }
            }
            _ => Ok(Term::Typed(self.typed(depth)?)),
        }
    }

    fn typed(&mut self, depth: usize) -> Result<Typed> {
        Ok(Typed {
            kind: self.name()?.to_ascii_uppercase(),
            terms: self.terms(depth + 1)?,
        })
    }
}

/// The entries of a file by their numbers. One entry can be of several kinds at once
struct Entries {
    all: HashMap<u64, Vec<Typed>>,
    /// Their numbers in the order of the file
    order: Vec<u64>,
    /// How many more of them may be looked at
    steps: Cell<u64>,
}

impl Entries {
    fn read(data: &[u8]) -> Result<Self> {
        let mut text = Text::new(data.strip_prefix(b"\xef\xbb\xbf").unwrap_or(data));
        text.skip()?;
        if !text.left.starts_with(b"ISO-10303-21") {
            return Err(StepError::NoStep);
        }
        text.name()?;
        text.need(b';', "a ; is missing")?;
        let mut out = Self {
            all: HashMap::new(),
            order: Vec::new(),
            steps: Cell::new(MOST_STEPS),
        };
        // a section begins and ends with a word of its own, and only entries of the data have numbers
        loop {
            if !text.next_is(b'#')? {
                let word = text.name()?;
                text.skip()?;
                if text.left.first() == Some(&b'(') {
                    text.terms(0)?;
                }
                text.need(b';', "a ; is missing")?;
                if word == "END-ISO-10303-21" {
                    return Ok(out);
                }
                continue;
            }
            let id = text.number()?;
            text.need(b'=', "a = is missing")?;
            text.skip()?;
            let kinds = if text.left.first() == Some(&b'(') {
                text.next_is(b'(')?;
                let mut kinds = Vec::new();
                while !text.next_is(b')')? {
                    kinds.push(text.typed(0)?);
                }
                kinds
            } else {
                vec![text.typed(0)?]
            };
            text.need(b';', "a ; is missing")?;
            if out.all.insert(id, kinds).is_some() {
                return Err(StepError::Twice(id));
            }
            out.order.push(id);
        }
    }

    /// What an entry is, with its terms, if it is one of these kinds
    fn is_a(&self, id: u64, kinds: &[&str]) -> Option<&Typed> {
        let own = self.all.get(&id)?;
        own.iter().find(|t| kinds.contains(&t.kind.as_str()))
    }

    /// All entries of a kind, in the order of the file
    fn of_kind<'a>(&'a self, kinds: &'a [&'a str]) -> impl Iterator<Item = (u64, &'a Typed)> {
        self.order
            .iter()
            .filter_map(move |&id| Some((id, self.is_a(id, kinds)?)))
    }

    /// The entries that one of them names, at any depth of its lists
    fn named(&self, id: u64) -> Result<Vec<u64>> {
        fn all(terms: &[Term], out: &mut Vec<u64>) {
            for t in terms {
                match t {
                    Term::Ref(id) => out.push(*id),
                    Term::List(own) => all(own, out),
                    Term::Typed(own) => all(&own.terms, out),
                    Term::Number(_) | Term::Text(_) | Term::Word(_) => {}
                }
            }
        }
        let mut out = Vec::new();
        let own = self.all.get(&id).ok_or(StepError::Odd(id))?;
        for t in own {
            all(&t.terms, &mut out);
        }
        match out.iter().find(|to| !self.all.contains_key(to)) {
            Some(&to) => Err(StepError::Lost { from: id, to }),
            None => Ok(out),
        }
    }

    /// All entries of a kind that one of them leads to, each once. What is behind one of them is not looked at
    fn behind(&self, id: u64, kinds: &[&str]) -> Result<Vec<u64>> {
        let (mut out, mut seen, mut left) = (Vec::new(), HashSet::new(), self.named(id)?);
        left.reverse();
        while let Some(id) = left.pop() {
            let steps = self.steps.get().checked_sub(1);
            self.steps.set(steps.ok_or(StepError::TooMuch)?);
            if !seen.insert(id) {
                continue;
            }
            if self.is_a(id, kinds).is_some() {
                out.push(id);
            } else {
                left.extend(self.named(id)?.into_iter().rev());
            }
        }
        Ok(out)
    }
}

const SOLIDS: [&str; 3] = ["MANIFOLD_SOLID_BREP", "FACETED_BREP", "BREP_WITH_VOIDS"];
const SHELLS: [&str; 3] = ["CLOSED_SHELL", "OPEN_SHELL", "ORIENTED_CLOSED_SHELL"];
const FACES: [&str; 2] = ["ADVANCED_FACE", "FACE_SURFACE"];
const CORNERS: [&str; 2] = ["VERTEX_POINT", "POLY_LOOP"];
const STYLES: [&str; 2] = ["STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"];

impl StepModel {
    /// Reads the contents of a STEP file
    pub fn read(data: &[u8]) -> Result<Self> {
        let all = Entries::read(data)?;
        let names = names(&all)?;
        let colors = colors(&all)?;
        let solids: Vec<Solid> = all
            .of_kind(&SOLIDS)
            .map(|(id, own)| solid(&all, id, own, &names, &colors))
            .collect::<Result<_>>()?;
        if solids.is_empty() {
            return Err(StepError::NoSolid);
        }
        let mut products = Vec::new();
        for (id, own) in all.of_kind(&["PRODUCT"]) {
            products.push(first_text(id, &own.terms)?);
        }
        products.sort();
        let mut units: Vec<String> = Vec::new();
        for (id, _) in all.of_kind(&["LENGTH_UNIT"]) {
            let own = all
                .is_a(id, &["SI_UNIT", "CONVERSION_BASED_UNIT"])
                .ok_or(StepError::Odd(id))?;
            let words = own.terms.iter().filter_map(|t| match t {
                Term::Word(w) | Term::Text(w) => Some(w.as_str()),
                _ => None,
            });
            units.push(words.collect::<Vec<_>>().join(" "));
        }
        units.sort();
        units.dedup();
        Ok(Self {
            products,
            placed: all.of_kind(&["NEXT_ASSEMBLY_USAGE_OCCURRENCE"]).count(),
            length_unit: units.join(", "),
            solids,
        })
    }
}

fn first_text(id: u64, terms: &[Term]) -> Result<String> {
    match terms.first() {
        Some(Term::Text(t)) => Ok(t.clone()),
        _ => Err(StepError::Odd(id)),
    }
}

/// The name of the product that each solid belongs to
fn names(all: &Entries) -> Result<HashMap<u64, String>> {
    let mut out = HashMap::new();
    for (id, own) in all.of_kind(&["SHAPE_DEFINITION_REPRESENTATION"]) {
        let [Term::Ref(shape), Term::Ref(shown)] = own.terms[..] else {
            return Err(StepError::Odd(id));
        };
        // the assembly has a shape too, and it leads to no solid but only to places
        let (products, solids) = (
            all.behind(shape, &["PRODUCT"])?,
            all.behind(shown, &SOLIDS)?,
        );
        let [product] = products[..] else {
            continue;
        };
        let product = all.is_a(product, &["PRODUCT"]).ok_or(StepError::Odd(id))?;
        let name = first_text(id, &product.terms)?;
        for s in solids {
            out.insert(s, name.clone());
        }
    }
    Ok(out)
}

/// The color of everything that has one of its own
fn colors(all: &Entries) -> Result<HashMap<u64, String>> {
    let mut out = HashMap::new();
    for (id, own) in all.of_kind(&STYLES) {
        let Some(&Term::Ref(item)) = own.terms.get(2) else {
            return Err(StepError::Odd(id));
        };
        let Some(Term::List(looks)) = own.terms.get(1) else {
            return Err(StepError::Odd(id));
        };
        for look in looks {
            let Term::Ref(look) = look else {
                return Err(StepError::Odd(id));
            };
            for color in all.behind(*look, &["COLOUR_RGB"])? {
                let own = all.is_a(color, &["COLOUR_RGB"]).ok_or(StepError::Odd(id))?;
                let [_, Term::Number(r), Term::Number(g), Term::Number(b)] = own.terms[..] else {
                    return Err(StepError::Odd(color));
                };
                // the cast stays within its limits by itself
                let [r, g, b] = [r, g, b].map(|x| (x * 255.0).round() as u8);
                out.insert(item, format!("#{r:02X}{g:02X}{b:02X}"));
            }
        }
    }
    Ok(out)
}

fn solid(
    all: &Entries,
    id: u64,
    own: &Typed,
    names: &HashMap<u64, String>,
    colors: &HashMap<u64, String>,
) -> Result<Solid> {
    let shells = match (own.terms.get(1), own.terms.get(2)) {
        (Some(Term::Ref(_)), None) => 0,
        (Some(Term::Ref(_)), Some(Term::List(hollows))) => hollows.len(),
        _ => return Err(StepError::Odd(id)),
    };
    let (mut faces, mut painted, mut corners) = (BTreeMap::new(), BTreeMap::new(), None);
    for face in all.behind(id, &FACES)? {
        let own = all.is_a(face, &FACES).ok_or(StepError::Odd(face))?;
        let Some(&Term::Ref(surface)) = own.terms.get(2) else {
            return Err(StepError::Odd(face));
        };
        let kind = all.all.get(&surface).and_then(|s| s.first());
        let kind = kind.ok_or(StepError::Lost {
            from: face,
            to: surface,
        })?;
        *faces.entry(kind.kind.clone()).or_default() += 1;
        if let Some(color) = colors.get(&face).or_else(|| colors.get(&id)) {
            *painted.entry(color.clone()).or_default() += 1;
        }
    }
    for corner in all.behind(id, &CORNERS)? {
        for at in all.behind(corner, &["CARTESIAN_POINT"])? {
            let p = point(all, at)?;
            corners = Some(corners.map_or(Bounds { low: p, high: p }, |b| with(b, p)));
        }
    }
    let name = match names.get(&id) {
        Some(name) => name.clone(),
        None => first_text(id, &own.terms)?,
    };
    // a solid whose shell has no face goes around nothing
    if faces.is_empty() || all.behind(id, &SHELLS)?.is_empty() {
        return Err(StepError::Odd(id));
    }
    Ok(Solid {
        name,
        hollows: shells,
        faces,
        colors: painted,
        corners,
    })
}

fn point(all: &Entries, id: u64) -> Result<Point> {
    let own = all
        .is_a(id, &["CARTESIAN_POINT"])
        .ok_or(StepError::Odd(id))?;
    let Some(Term::List(at)) = own.terms.get(1) else {
        return Err(StepError::Odd(id));
    };
    match at[..] {
        [Term::Number(x), Term::Number(y), Term::Number(z)] => Ok(Point::new(x, y, z)),
        _ => Err(StepError::Odd(id)),
    }
}

fn with(b: Bounds, p: Point) -> Bounds {
    Bounds {
        low: Point::new(b.low.x.min(p.x), b.low.y.min(p.y), b.low.z.min(p.z)),
        high: Point::new(b.high.x.max(p.x), b.high.y.max(p.y), b.high.z.max(p.z)),
    }
}
