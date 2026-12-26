//! From the JSON of one source to its records

use std::collections::BTreeSet;

use feruscad_strength::{
    Date, Known, LineWay, Meaning, Outcome, Pulled, Spread, Temperature, Treated, Values, Water,
};
use feruscad_units::{Force, Length, Positive, Pressure, Time, Typed};

use super::{
    About, Age, BendBar, CatalogBars, Color, Counted, Document, Edition, EditionBars,
    EditionResult, KeptCopy, Loading, Made, Measured, MeltIndex, OtherSetting, PullBar, Reading,
    Record, Replaced, Results, Settings, Shapes, Size, SourceFile, SourceKind, Standards, Tested,
    Whose,
};
use crate::catalog::DataError;
use crate::fields::{Fields, NOT_SAID, Node};
use crate::published::{Direction, Kind, Unit};

pub(super) fn source_file(name: &str, text: &str, whose: &Whose) -> Result<SourceFile, DataError> {
    let node: Node = serde_json::from_str(text).map_err(|e| DataError::at(name, &e))?;
    let file = Fields::of(name.into(), &node)?;
    let document = document(name, &file.fields("source")?)?;
    let shared = file.fields("shared")?;
    let mut ids = BTreeSet::new();
    let mut records = Vec::new();
    for (id, own) in entries(&file, "records", &mut ids)? {
        let fields = own.with(&shared)?;
        records.push(record(id, &fields, document.kind, whose)?);
        fields.done()?;
    }
    let mut bars = Vec::new();
    for (id, fields) in entries(&file, "catalog_bars", &mut ids)? {
        if document.kind != SourceKind::DataSheet || *whose != Whose::Dataset {
            let what =
                "only a data sheet in the dataset tells how the bars of the catalog were printed";
            return Err(file.bad("catalog_bars", what));
        }
        bars.push(catalog_bars(id, &fields)?);
        fields.done()?;
    }
    if records.is_empty() {
        // with records each of them has asked for these, and here nothing would read them
        shared.done()?;
    }
    if records.is_empty() && bars.is_empty() {
        return Err(file.bad("records", "a source without records says nothing"));
    }
    let is_of_a_maker = document.kind == SourceKind::DataSheet && *whose == Whose::Dataset;
    for name in ["shapes", "editions", "replaces"] {
        if file.has(name) && !is_of_a_maker {
            return Err(file.bad(name, "only a data sheet in the dataset has this"));
        }
    }
    let mut editions = Vec::new();
    let mut drawn = None;
    if file.has("editions") {
        drawn = Some(shapes(&file)?);
        for (id, fields) in entries(&file, "editions", &mut ids)? {
            editions.push(edition(id, &fields, name)?);
            fields.done()?;
        }
    }
    let mut replaces = Vec::new();
    if file.has("replaces") {
        let Node::List(all) = file.node("replaces")? else {
            return Err(file.bad("replaces", "it has to be a list"));
        };
        for (node, number) in all.iter().zip(1..) {
            replaces.push(replaced(&Fields::of(
                format!("{name}, replaces, number {number}"),
                node,
            )?)?);
        }
    }
    file.done()?;
    Ok(SourceFile {
        document,
        records,
        catalog_bars: bars,
        shapes: drawn,
        editions,
        replaces,
    })
}

/// The things in a list with their full ids, none of which may be in `ids` yet
fn entries<'a>(
    file: &Fields<'a>,
    list: &str,
    ids: &mut BTreeSet<String>,
) -> Result<Vec<(String, Fields<'a>)>, DataError> {
    let Node::List(all) = file.node(list)? else {
        return Err(file.bad(list, "it has to be a list"));
    };
    let mut entries = Vec::with_capacity(all.len());
    for (node, number) in all.iter().zip(1..) {
        let own = Fields::of(format!("{}, {list}, number {number}", file.place()), node)?;
        let id = format!("{}/{}", file.place(), own.text("id")?);
        if !ids.insert(id.clone()) {
            return Err(own.bad("id", format!("{id} is there twice")));
        }
        entries.push((id.clone(), Fields::of(id, node)?));
    }
    Ok(entries)
}

fn catalog_bars(id: String, f: &Fields<'_>) -> Result<CatalogBars, DataError> {
    f.text("id")?;
    let Node::List(all) = f.node("products")? else {
        return Err(f.bad("products", "it has to be a list"));
    };
    let mut products = Vec::with_capacity(all.len());
    for node in all {
        let Node::Text(path) = node else {
            return Err(f.bad("products", "every product has to be a text"));
        };
        products.push(path.clone());
    }
    if products.is_empty() {
        return Err(f.bad("products", "there is none"));
    }
    let ways = [
        ("along the lines", LineWay::Along),
        ("crossed lines", LineWay::Crossed),
        ("square to the lines", LineWay::Square),
    ];
    Ok(CatalogBars {
        id,
        products,
        settings: Box::new(settings(&f.fields("print")?)?),
        lines: f.known("lines", |f, name| f.word(name, &ways))?,
        conditioning: f.known_text("conditioning")?,
        treated: treated(f)?,
        water: water(f)?,
        standards: standards(f)?,
        temperature: f.known("test_celsius", heat)?,
        found: f.text("found")?.into(),
        note: f.known_text("note")?,
    })
}

/// Another edition of the sheet. `file` is the name of the file, which the ids of its `catalog_bars` start with
fn edition(id: String, f: &Fields<'_>, file: &str) -> Result<Edition, DataError> {
    f.text("id")?;
    let ages = [("older", Age::Older), ("newer", Age::Newer)];
    // most editions are where the maker put them, and have the same melt index
    let kept_copy = match f.has("kept_copy") {
        true => Some(kept_copy(&f.fields("kept_copy")?)?),
        false => None,
    };
    let melt_index = match f.has("melt_index") {
        true => Some(melt_index(&f.fields("melt_index")?)?),
        false => None,
    };
    let Node::List(all) = f.node("bars")? else {
        return Err(f.bad("bars", "it has to be a list"));
    };
    let mut bars: Vec<EditionBars> = Vec::with_capacity(all.len());
    for (node, number) in all.iter().zip(1..) {
        let own = Fields::of(format!("{id}, bars, number {number}"), node)?;
        let one = edition_bars(&own, file)?;
        if bars.iter().any(|b| b.about == one.about) {
            return Err(own.bad("of", "these bars are there twice"));
        }
        bars.push(one);
        own.done()?;
    }
    if bars.is_empty() {
        return Err(f.bad(
            "bars",
            "an edition that tells nothing about bars is no use here",
        ));
    }
    Ok(Edition {
        id,
        age: f.word("age", &ages)?,
        address: f.text("address")?.into(),
        kept_copy,
        revision: f.text("revision")?.into(),
        read_on: day(f, "read_on")?,
        melt_index,
        standards: standards(f)?,
        shapes: shapes(f)?,
        bars,
    })
}

fn standards(f: &Fields<'_>) -> Result<Standards, DataError> {
    Ok(Standards {
        pull: f.known_text("standard_of_pulls")?,
        bend: f.known_text("standard_of_bends")?,
    })
}

/// The bars that a sheet draws
fn shapes(f: &Fields<'_>) -> Result<Shapes, DataError> {
    let f = f.fields("shapes")?;
    f.only(&["pull_mm", "bend_mm"])?;
    let pull = |f: &Fields<'_>, name: &str| {
        let bar = f.fields(name)?;
        let read = PullBar {
            length: bar.above_zero("length")?,
            between_ends: bar.above_zero("between_ends")?,
            narrow_length: bar.above_zero("narrow_length")?,
            width: bar.above_zero("width")?,
            narrow_width: bar.above_zero("narrow_width")?,
            radius: bar.above_zero("radius")?,
            thickness: bar.above_zero("thickness")?,
        };
        bar.done()?;
        Ok(read)
    };
    let bend = |f: &Fields<'_>, name: &str| {
        let bar = f.fields(name)?;
        let read = BendBar {
            length: bar.above_zero("length")?,
            between_supports: bar.above_zero("between_supports")?,
            width: bar.above_zero("width")?,
            thickness: bar.above_zero("thickness")?,
        };
        bar.done()?;
        Ok(read)
    };
    Ok(Shapes {
        pull: f.known("pull_mm", pull)?,
        bend: f.known("bend_mm", bend)?,
    })
}

/// Settings beside those of `print` that the edition contradicts. Most have none, and leave the field out
fn other_settings(f: &Fields<'_>) -> Result<Vec<OtherSetting>, DataError> {
    let mut others: Vec<OtherSetting> = Vec::new();
    if !f.has("other_settings") {
        return Ok(others);
    }
    let Node::List(all) = f.node("other_settings")? else {
        return Err(f.bad("other_settings", "it has to be a list"));
    };
    for (node, number) in all.iter().zip(1..) {
        let place = format!("{}, other_settings, number {number}", f.place());
        let own = Fields::of(place, node)?;
        let one = OtherSetting {
            what: own.text("what")?.into(),
            present: own.text("present")?.into(),
            here: own.text("here")?.into(),
        };
        if one.present == one.here {
            return Err(own.bad("here", "it is the same, so leave it out"));
        }
        if others.iter().any(|o| o.what == one.what) {
            return Err(own.bad("what", "it is there twice"));
        }
        own.done()?;
        others.push(one);
    }
    Ok(others)
}

fn kept_copy(f: &Fields<'_>) -> Result<KeptCopy, DataError> {
    f.only(&["address", "taken_on", "digest"])?;
    let digest = f.text("digest")?;
    let is_digest = digest.len() == 32
        && (digest.bytes()).all(|b| b.is_ascii_uppercase() || (b'2'..=b'7').contains(&b));
    if !is_digest {
        return Err(f.bad("digest", format!("\"{digest}\" is no SHA-1 in base 32")));
    }
    Ok(KeptCopy {
        address: f.text("address")?.into(),
        taken_on: day(f, "taken_on")?,
        digest: digest.into(),
    })
}

fn melt_index(f: &Fields<'_>) -> Result<MeltIndex, DataError> {
    f.only(&["present", "here"])?;
    let (present, here) = (f.above_zero("present")?, f.above_zero("here")?);
    if present.total_cmp(&here).is_eq() {
        return Err(f.bad("here", "it is the same, so leave it out"));
    }
    Ok(MeltIndex { present, here })
}

fn edition_bars(f: &Fields<'_>, file: &str) -> Result<EditionBars, DataError> {
    let about = match f.text("of")? {
        "records" => About::Records,
        id => About::CatalogBars(format!("{file}/{id}")),
    };
    let Node::List(all) = f.node("results")? else {
        return Err(f.bad("results", "it has to be a list"));
    };
    let mut results = Vec::with_capacity(all.len());
    for (node, number) in all.iter().zip(1..) {
        let own = Fields::of(format!("{}, results, number {number}", f.place()), node)?;
        results.push(edition_result(&own)?);
        own.done()?;
    }
    if results.is_empty() {
        return Err(f.bad("results", "without any there is nothing to compare"));
    }
    let mut lacks = Vec::new();
    if f.has("lacks") {
        let Node::List(all) = f.node("lacks")? else {
            return Err(f.bad("lacks", "it has to be a list"));
        };
        if all.is_empty() {
            return Err(f.bad("lacks", "leave it out if it lacks nothing"));
        }
        for (node, number) in all.iter().zip(1..) {
            let own = Fields::of(format!("{}, lacks, number {number}", f.place()), node)?;
            lacks.push((
                own.word("property", &RESULTS)?,
                own.word("direction", &DIRECTIONS)?,
            ));
            own.done()?;
        }
    }
    Ok(EditionBars {
        about,
        settings: Box::new(settings(&f.fields("print")?)?),
        other_settings: other_settings(f)?,
        conditioning: f.known_text("conditioning")?,
        treated: treated(f)?,
        results,
        lacks,
        found: f.text("found")?.into(),
        note: f.known_text("note")?,
    })
}

/// What editions are compared by, in the words of the catalog, since most of it is compared with its values
const RESULTS: [(&str, Kind); 8] = [
    ("tensile_modulus", Kind::TensileModulus),
    ("tensile_strength", Kind::TensileStrength),
    ("yield_strength", Kind::YieldStrength),
    ("elongation_at_break", Kind::ElongationAtBreak),
    ("flexural_modulus", Kind::FlexuralModulus),
    ("flexural_strength", Kind::FlexuralStrength),
    ("impact_strength", Kind::ImpactStrength),
    ("impact_strength_notched", Kind::ImpactStrengthNotched),
];

/// How the bars lay, in the words of the catalog
const DIRECTIONS: [(&str, Direction); 3] = [
    ("XY", Direction::Flat),
    ("XZ", Direction::OnEdge),
    ("Z", Direction::Upright),
];

fn edition_result(f: &Fields<'_>) -> Result<EditionResult, DataError> {
    let units = [Unit::Mpa, Unit::Gpa, Unit::Percent, Unit::KilojoulesPerM2];
    let (kind, unit) = (
        f.word("property", &RESULTS)?,
        f.word("unit", &units.map(|unit| (unit.symbol(), unit)))?,
    );
    if !kind.takes(unit) {
        return Err(f.bad("unit", format!("no {kind} is in {unit}")));
    }
    Ok(EditionResult {
        kind,
        direction: f.word("direction", &DIRECTIONS)?,
        unit,
        average: f.above_zero("average")?,
        plus_minus: match f.known("plus_minus", |f, name| match f.number(name)? {
            number if number >= 0.0 => Ok(number),
            number => Err(f.bad(name, format!("{number} is below zero"))),
        })? {
            Known::Is(number) => Some(number),
            Known::NotSaid => None,
        },
    })
}

/// That the maker sells `new` in the place of `old`, both by their paths in the catalog
fn replaced(f: &Fields<'_>) -> Result<Replaced, DataError> {
    f.only(&["old", "new", "address", "read_on", "found"])?;
    Ok(Replaced {
        old: f.text("old")?.into(),
        new: f.text("new")?.into(),
        address: f.text("address")?.into(),
        read_on: day(f, "read_on")?,
        found: f.text("found")?.into(),
    })
}

fn day(f: &Fields<'_>, name: &str) -> Result<Date, DataError> {
    let day = f.text(name)?;
    date(day).ok_or_else(|| f.bad(name, format!("\"{day}\" is no day")))
}

fn document(id: &str, f: &Fields<'_>) -> Result<Document, DataError> {
    f.only(&[
        "kind",
        "title",
        "by",
        "address",
        "published",
        "revision",
        "licence",
        "read_on",
        "note",
    ])?;
    let kinds = [
        ("paper", SourceKind::Paper),
        ("data sheet", SourceKind::DataSheet),
        ("standards body", SourceKind::StandardsBody),
        ("own test", SourceKind::OwnTest),
    ];
    Ok(Document {
        id: id.into(),
        kind: f.word("kind", &kinds)?,
        title: f.text("title")?.into(),
        by: f.text("by")?.into(),
        address: f.text("address")?.into(),
        published: f.known_text("published")?,
        revision: f.known_text("revision")?,
        licence: f.known_text("licence")?,
        read_on: day(f, "read_on")?,
        note: f.known_text("note")?,
    })
}

/// A day such as `2026-12-24`
pub(crate) fn date(text: &str) -> Option<Date> {
    let mut parts = text.split('-');
    let mut part = |digits: usize| {
        parts
            .next()
            .filter(|p| p.len() == digits && p.bytes().all(|b| b.is_ascii_digit()))
    };
    let (year, month, day) = (part(4)?, part(2)?, part(2)?);
    match parts.next() {
        Some(_) => None,
        None => Date::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?),
    }
}

fn record(
    id: String,
    f: &Fields<'_>,
    kind: SourceKind,
    whose: &Whose,
) -> Result<Record, DataError> {
    f.text("id")?;
    let measured = measured(&f.fields("measured")?, kind)?;
    let made = f.known("made", |f, name| match f.text(name)? {
        "printed" => Ok(Made::Printed(Box::new(settings(&f.fields("print")?)?))),
        "molded" => Ok(Made::Molded),
        "strand" => Ok(Made::Strand),
        other => {
            let what = format!("\"{other}\" is none of \"printed\", \"molded\", \"strand\"");
            Err(f.bad(name, what))
        }
    })?;
    let is_printed = matches!(made, Known::Is(Made::Printed(_)));
    let ways = [
        (
            "along the lines",
            Pulled::InLayers(Known::Is(LineWay::Along)),
        ),
        (
            "crossed lines",
            Pulled::InLayers(Known::Is(LineWay::Crossed)),
        ),
        (
            "square to the lines",
            Pulled::InLayers(Known::Is(LineWay::Square)),
        ),
        ("in the layers", Pulled::InLayers(Known::NotSaid)),
        ("across the layers", Pulled::AcrossLayers),
        (NOT_SAID, Pulled::NotSaid),
    ];
    let pulled = f.word("direction", &ways)?;
    if !is_printed && pulled != Pulled::NotSaid {
        return Err(f.bad("direction", "only a printed bar has lines and layers"));
    }
    let bars = f.known("bars", |f, name| match f.whole(name)? {
        0 => Err(f.bad(name, "without a bar there is no test")),
        bars => Ok(bars),
    })?;
    if let (Some(each), Known::Is(bars)) = (measured.each(), &bars)
        && each as u64 != *bars
    {
        return Err(f.bad(
            "bars",
            format!("{bars} bars, and {each} values of single bars"),
        ));
    }
    let record = Record {
        id,
        whose: whose.clone(),
        tested: tested(&f.fields("product")?)?,
        measured,
        bars,
        standard: f.known_text("standard")?,
        made,
        pulled,
        conditioning: f.known_text("conditioning")?,
        treated: treated(f)?,
        water: water(f)?,
        temperature: f.known("test_celsius", heat)?,
        humidity_percent: f.known("humidity_percent", percent)?,
        found: f.text("found")?.into(),
        reading: reading(f)?,
        note: f.known_text("note")?,
    };
    if kind == SourceKind::OwnTest && !is_printed {
        return Err(f.bad("made", "an own test has to tell how its bars were printed"));
    }
    Ok(record)
}

impl Measured {
    /// How many single bars it lists, if it lists them
    fn each(&self) -> Option<usize> {
        fn count<Q>(results: &Results<Q>) -> Option<usize> {
            match &results.values {
                Values::Each(bars) => Some(bars.len()),
                Values::Average { .. } | Values::Unnamed(_) => None,
            }
        }
        match self {
            Self::Strength(r)
            | Self::Stiffness(r)
            | Self::BendingStrength(r)
            | Self::BendingStiffness(r) => count(r),
            Self::Load(r) => count(r),
            Self::Endured { .. }
            | Self::CreepStrain { .. }
            | Self::Fatigue { .. }
            | Self::Calibration { .. } => None,
        }
    }
}

fn tested(f: &Fields<'_>) -> Result<Tested, DataError> {
    if f.has("catalog") {
        f.only(&["catalog", "variant"])?;
        let color = match f.node("variant")? {
            Node::Text(text) if text == NOT_SAID => Color::NotSaid,
            Node::Fields(_) => {
                let unclear = f.fields("variant")?;
                unclear.only(&["unclear"])?;
                Color::Unclear(unclear.text("unclear")?.into())
            }
            _ => Color::Is(f.text("variant")?.into()),
        };
        return Ok(Tested::Catalog {
            product: f.text("catalog")?.into(),
            color,
        });
    }
    if f.has("not_named") {
        f.only(&["not_named"])?;
        return Ok(Tested::NotNamed(f.text("not_named")?.into()));
    }
    f.only(&["maker", "line", "variant"])?;
    Ok(Tested::Named {
        maker: f.text("maker")?.into(),
        line: f.known_text("line")?,
        color: f.known_text("variant")?,
    })
}

fn settings(f: &Fields<'_>) -> Result<Settings, DataError> {
    f.only(&[
        "printer",
        "nozzle_mm",
        "layer_mm",
        "walls",
        "infill_percent",
        "pattern",
        "raster",
        "nozzle_celsius",
        "bed_celsius",
        "speed_mm_s",
    ])?;
    let mm = |f: &Fields<'_>, name: &str| positive(f, name, Length::mm);
    Ok(Settings {
        printer: f.known_text("printer")?,
        nozzle: f.known("nozzle_mm", mm)?,
        layer: f.known("layer_mm", mm)?,
        walls: f.known("walls", Fields::whole)?,
        infill_percent: f.known("infill_percent", percent)?,
        pattern: f.known_text("pattern")?,
        raster: f.known_text("raster")?,
        nozzle_heat: f.known("nozzle_celsius", heat)?,
        bed_heat: f.known("bed_celsius", heat)?,
        speed: f.known("speed_mm_s", Fields::above_zero)?,
    })
}

/// Whether bars were changed after the print. `no` is only for a source that tells what was done to them
fn treated(f: &Fields<'_>) -> Result<Known<Treated>, DataError> {
    f.known("treated", |f, name| {
        Ok(match f.text(name)? {
            "no" => Treated::No,
            how => Treated::Was(how.into()),
        })
    })
}

fn water(f: &Fields<'_>) -> Result<Known<Water>, DataError> {
    f.known("water", |f, name| {
        f.word(name, &[("dry", Water::Dry), ("damp", Water::Damp)])
    })
}

/// A number off a graph is read twice, by somebody who does not know the first reading. Two readings that lie further
/// apart than the number may be off are refused
fn reading(f: &Fields<'_>) -> Result<Reading, DataError> {
    let Node::Fields(_) = f.node("reading")? else {
        return f.word("reading", &[("printed", Reading::Printed)]);
    };
    let graph = f.fields("reading")?;
    graph.only(&["off_a_graph_within", "read_again"])?;
    let within = graph.above_zero("off_a_graph_within")?;
    let again = graph.above_zero("read_again")?;
    let measured = f.fields("measured")?;
    // in this order, since a strain has a time and a stress too, and they are the settings of its test
    let read = ["strain_percent", "time", "average", "unnamed"];
    let Some(name) = read.into_iter().find(|name| measured.has(name)) else {
        return Err(f.bad("reading", "only one single number can be read off a graph"));
    };
    let first = measured.above_zero(name)?;
    if (first - again).abs() > within {
        let what = format!("{again} is further from {first} than the {within} that it may be off");
        return Err(graph.bad("read_again", what));
    }
    Ok(Reading::OffAGraph { within, again })
}

fn heat(f: &Fields<'_>, name: &str) -> Result<Temperature, DataError> {
    let degrees = f.number(name)?;
    Temperature::celsius(degrees).ok_or_else(|| f.bad(name, format!("{degrees} is no temperature")))
}

fn percent(f: &Fields<'_>, name: &str) -> Result<f64, DataError> {
    let number = f.number(name)?;
    match (0.0..=100.0).contains(&number) {
        true => Ok(number),
        false => Err(f.bad(name, format!("{number} is not between 0 and 100"))),
    }
}

fn positive<Q: Typed>(
    f: &Fields<'_>,
    name: &str,
    unit: impl Fn(f64) -> Q,
) -> Result<Positive<Q>, DataError> {
    above_zero(f, name, f.number(name)?, unit)
}

fn above_zero<Q: Typed>(
    f: &Fields<'_>,
    name: &str,
    number: f64,
    unit: impl Fn(f64) -> Q,
) -> Result<Positive<Q>, DataError> {
    Positive::new(unit(number)).map_err(|_| f.bad(name, format!("{number} is not above zero")))
}

fn measured(f: &Fields<'_>, kind: SourceKind) -> Result<Measured, DataError> {
    let stresses = || results(f, kind, stress_unit(f)?);
    let what = f.text("kind")?;
    Ok(match what {
        "strength" => Measured::Strength(stresses()?),
        "stiffness" => Measured::Stiffness(stresses()?),
        "bending strength" => Measured::BendingStrength(stresses()?),
        "bending stiffness" => Measured::BendingStiffness(stresses()?),
        "load" => {
            let unit: UnitOf<Force> =
                f.word("unit", &[("N", ("N", Force::newtons as fn(f64) -> Force))])?;
            Measured::Load(results(f, kind, unit)?)
        }
        "endured" => {
            f.only(&["kind", "stress", "unit", "time", "time_unit", "outcome"])?;
            let (unit, stress) = stress_unit(f)?;
            let (time, times) = time(f)?;
            let outcome = outcome(f)?;
            let ended = match outcome {
                Outcome::Held => "held",
                Outcome::Broke => "broke",
            };
            Measured::Endured {
                stress: positive(f, "stress", stress)?,
                time,
                outcome,
                printed: format!("{} {unit} for {times}, {ended}", f.number("stress")?),
            }
        }
        "creep strain" => {
            f.only(&[
                "kind",
                "stress",
                "unit",
                "time",
                "time_unit",
                "strain_percent",
                "counts",
            ])?;
            let (unit, stress) = stress_unit(f)?;
            let (time, times) = time(f)?;
            let percent = f.above_zero("strain_percent")?;
            let counts = [
                ("all strain", Counted::AllStrain),
                ("after the first moment", Counted::AfterTheFirstMoment),
            ];
            Measured::CreepStrain {
                stress: positive(f, "stress", stress)?,
                time,
                percent,
                counted: f.word("counts", &counts)?,
                printed: format!(
                    "{percent} % at {} {unit} after {times}",
                    f.number("stress")?
                ),
            }
        }
        "fatigue" => {
            f.only(&[
                "kind", "loading", "highest", "unit", "ratio", "hertz", "cycles", "outcome",
            ])?;
            let (unit, stress) = stress_unit(f)?;
            let ratio = f.number("ratio")?;
            if !(-10.0..1.0).contains(&ratio) {
                return Err(f.bad("ratio", format!("{ratio} is not from -10 to below 1")));
            }
            let cycles = f.whole("cycles")?;
            if cycles == 0 {
                return Err(f.bad("cycles", "a load that never came is no test"));
            }
            let outcome = outcome(f)?;
            let ended = match outcome {
                Outcome::Held => "held",
                Outcome::Broke => "broke",
            };
            let highest = f.number("highest")?;
            let loadings = [("pull", Loading::Pull), ("bend", Loading::Bend)];
            Measured::Fatigue {
                loading: f.word("loading", &loadings)?,
                highest: positive(f, "highest", stress)?,
                ratio,
                hertz: f.known("hertz", Fields::above_zero)?,
                cycles,
                outcome,
                printed: format!("{highest} {unit}, ratio {ratio}, {cycles} cycles, {ended}"),
            }
        }
        "calibration" => {
            f.only(&["kind", "asked_mm", "got_mm", "size"])?;
            let sizes = [
                ("flat", Size::Flat),
                ("height", Size::Height),
                ("hole", Size::Hole),
            ];
            let (asked, got) = (f.number("asked_mm")?, f.number("got_mm")?);
            Measured::Calibration {
                asked: positive(f, "asked_mm", Length::mm)?,
                got: positive(f, "got_mm", Length::mm)?,
                size: f.word("size", &sizes)?,
                printed: format!("{} asked {asked} mm, got {got} mm", f.text("size")?),
            }
        }
        other => return Err(f.bad("kind", format!("\"{other}\" is nothing that is known here"))),
    })
}

/// A unit as it stands behind a number, and what makes a quantity of that number
type UnitOf<Q> = (&'static str, fn(f64) -> Q);

fn stress_unit(f: &Fields<'_>) -> Result<UnitOf<Pressure>, DataError> {
    let units: [UnitOf<Pressure>; 4] = [
        ("MPa", Pressure::mpa),
        ("GPa", Pressure::gpa),
        ("psi", Pressure::psi),
        ("ksi", Pressure::ksi),
    ];
    f.word("unit", &units.map(|unit| (unit.0, unit)))
}

fn time(f: &Fields<'_>) -> Result<(Positive<Time>, String), DataError> {
    let units = [("s", 1.0), ("min", 60.0), ("h", 3600.0), ("d", 86400.0)];
    let seconds = f.word("time_unit", &units)?;
    let time = positive(f, "time", |count| Time::seconds(count * seconds))?;
    let printed = format!("{} {}", f.number("time")?, f.text("time_unit")?);
    Ok((time, printed))
}

fn outcome(f: &Fields<'_>) -> Result<Outcome, DataError> {
    f.word(
        "outcome",
        &[("held", Outcome::Held), ("broke", Outcome::Broke)],
    )
}

/// The values of the bars in one of three forms: each bar, an average with what is said about it, or one number that
/// nobody calls an average
fn results<Q: Typed + PartialOrd>(
    f: &Fields<'_>,
    kind: SourceKind,
    (unit, make): UnitOf<Q>,
) -> Result<Results<Q>, DataError> {
    if f.has("each") {
        f.only(&["kind", "unit", "each"])?;
        let Node::List(all) = f.node("each")? else {
            return Err(f.bad("each", "it has to be a list"));
        };
        if all.is_empty() {
            return Err(f.bad("each", "without a bar there is no test"));
        }
        let mut bars = Vec::with_capacity(all.len());
        let mut printed = Vec::with_capacity(all.len());
        for node in all {
            let Node::Number(number) = node else {
                return Err(f.bad("each", "every bar has to be a number"));
            };
            bars.push(above_zero(f, "each", *number, make)?);
            printed.push(number.to_string());
        }
        return Ok(Results {
            values: Values::Each(bars),
            printed: format!("{} {unit}", printed.join(", ")),
        });
    }
    if kind == SourceKind::OwnTest {
        return Err(f.bad("each", "an own test has to give the value of each bar"));
    }
    if f.has("unnamed") {
        f.only(&["kind", "unit", "unnamed"])?;
        return Ok(Results {
            values: Values::Unnamed(positive(f, "unnamed", make)?),
            printed: format!("{} {unit}", f.number("unnamed")?),
        });
    }
    f.only(&["kind", "unit", "average", "plus_minus", "means", "weakest"])?;
    let of = positive(f, "average", make)?;
    let average = f.number("average")?;
    let plus_minus = f.known("plus_minus", |f, name| match f.number(name)? {
        number if number >= 0.0 => Ok(number),
        number => Err(f.bad(name, format!("{number} is below zero"))),
    })?;
    let weakest = f.known("weakest", |f, name| {
        let weakest = positive(f, name, make)?;
        match weakest.get() <= of.get() {
            true => Ok(weakest),
            false => Err(f.bad(name, "the weakest bar cannot be above the average")),
        }
    })?;
    let mut printed = average.to_string();
    let mut spread = Known::NotSaid;
    if let Known::Is(number) = plus_minus {
        let meanings = [
            ("standard deviation", Known::Is(Meaning::StandardDeviation)),
            ("standard error", Known::Is(Meaning::StandardError)),
            ("half of the range", Known::Is(Meaning::HalfRange)),
            ("95 % confidence", Known::Is(Meaning::Confidence95)),
            (NOT_SAID, Known::NotSaid),
        ];
        let means = f.word("means", &meanings)?;
        printed += &format!(" ± {number}");
        let bad = || f.bad("plus_minus", "it cannot be below zero");
        spread = Known::Is(Spread::new(make(number), means).ok_or_else(bad)?);
    } else if f.has("means") {
        return Err(f.bad("means", "there is no ± that it could be about"));
    }
    if weakest != Known::NotSaid {
        printed += &format!(", weakest {}", f.number("weakest")?);
    }
    Ok(Results {
        values: Values::Average {
            of,
            spread,
            weakest,
        },
        printed: format!("{printed} {unit}"),
    })
}
