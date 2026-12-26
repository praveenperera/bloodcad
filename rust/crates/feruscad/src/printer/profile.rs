//! Profiles of printers, as `docs/printers.md` tells people to write them

use std::collections::HashSet;
use std::ops::RangeInclusive;

use feruscad_units::{Angle, Length};

use super::{
    BED_RANGE, BIAS, BIAS_RANGE, BRIDGE_RANGE, BedEdges, BedMargin, Fit, HOLE_RANGE, LAYER_RANGE,
    MARGIN, MARGIN_RANGE, Material, NOZZLE_RANGE, OVERHANG_RANGE, Printer, RELIEF_RANGE, Setting,
    gap_range, out_of_order,
};
use crate::fault::{Fault, FaultCode, Result};
use crate::json::Json;
use crate::text::cut;

/// What a profile says about its own form
const FORMAT: &str = "kit-printer";

/// The most bytes in a profile
const MOST_BYTES: usize = 1_000_000;

/// The longest name, in bytes
const LONGEST_NAME: usize = 100;

fn refused(reason: impl Into<String>) -> Fault {
    Fault::new(FaultCode::BadFile, "printer profile", reason)
}

fn stray(name: &str) -> Fault {
    refused(format!(
        "it has {:?}, which is no part of a printer profile",
        cut(name)
    ))
}

/// The fields of an object, each there once
fn fields(what: &str, value: Json) -> Result<Vec<(String, Json)>> {
    let Json::Object(fields) = value else {
        return Err(refused(format!("{what} is not an object in braces")));
    };
    let mut seen = HashSet::new();
    match fields.iter().find(|(name, _)| !seen.insert(name.as_str())) {
        Some((name, _)) => Err(refused(format!("{what} has {:?} twice", cut(name)))),
        None => Ok(fields),
    }
}

/// Takes a number that is within its range
fn number(name: &str, value: &Json, range: RangeInclusive<f64>, unit: &str) -> Result<f64> {
    let Some(x) = value.as_number() else {
        return Err(refused(format!("{name:?} is not a number")));
    };
    if !range.contains(&x) {
        let (least, most) = range.into_inner();
        return Err(refused(format!(
            "{name:?} is {x}, outside its range from {least} to {most} {unit}"
        )));
    }
    // no value is a zero below zero
    Ok(x + 0.0)
}

/// Takes a length and remembers that it was given
fn take(name: &str, value: &Json, range: RangeInclusive<f64>) -> Result<Setting> {
    Ok(Setting {
        mm: number(name, value, range, "mm")?,
        is_given: true,
    })
}

/// One margin for all edges, or an object with those that have one
fn margin(value: Json) -> Result<BedMargin> {
    let take = |name: &str, value: &Json| number(name, value, MARGIN_RANGE, "mm").map(Length::mm);
    let made = if let Json::Object(_) = value {
        let mut edges = BedEdges {
            left: Length::ZERO,
            right: Length::ZERO,
            front: Length::ZERO,
            back: Length::ZERO,
        };
        for (edge, value) in fields(&format!("{MARGIN:?}"), value)? {
            let name = format!("{MARGIN}.{edge}");
            let place = match edge.as_str() {
                "left" => &mut edges.left,
                "right" => &mut edges.right,
                "front" => &mut edges.front,
                "back" => &mut edges.back,
                _ => return Err(stray(&name)),
            };
            *place = take(&name, &value)?;
        }
        BedMargin::edges(edges)
    } else if value.as_number().is_some() {
        BedMargin::uniform(take(MARGIN, &value)?)
    } else {
        return Err(refused(format!(
            "{MARGIN:?} is neither a number nor an object with \"left\", \"right\", \"front\" and \"back\""
        )));
    };
    made.map_err(|e| refused(e.reason.clone()))
}

pub(super) fn read(text: &str) -> Result<Printer> {
    if text.len() > MOST_BYTES {
        return Err(refused(format!("it has more than {MOST_BYTES} bytes")));
    }
    let root = Json::parse(text).map_err(|e| refused(format!("it is not JSON: {e}")))?;
    let mut printer = Printer::unmeasured();
    let (mut is_known, mut has_version) = (false, false);
    for (key, value) in fields("the file", root)? {
        match key.as_str() {
            "format" => {
                if value.as_text() != Some(FORMAT) {
                    return Err(refused(format!("its \"format\" is not \"{FORMAT}\"")));
                }
                is_known = true;
            }
            "version" => {
                if !value.is_whole(1) {
                    return Err(refused(
                        "it has another version. This program reads version 1",
                    ));
                }
                has_version = true;
            }
            "name" => printer.name = Some(name(&value)?),
            "bed_mm" => {
                for (side, value) in fields("\"bed_mm\"", value)? {
                    let name = format!("bed_mm.{side}");
                    let place = ["width", "depth", "height"]
                        .iter()
                        .position(|known| *known == side)
                        .ok_or_else(|| stray(&name))?;
                    printer.bed[place] = take(&name, &value, BED_RANGE)?;
                }
            }
            "fits_mm" => {
                for (class, value) in fields("\"fits_mm\"", value)? {
                    let name = format!("fits_mm.{class}");
                    let fit = Fit::ALL.into_iter().find(|fit| fit.as_str() == class);
                    let fit = fit.ok_or_else(|| stray(&name))?;
                    printer.gaps[fit as usize] = take(&name, &value, gap_range(fit))?;
                }
            }
            "hole_allowance_mm" => printer.hole = take(&key, &value, HOLE_RANGE)?,
            "first_layer" => {
                for (field, value) in fields("\"first_layer\"", value)? {
                    let name = format!("first_layer.{field}");
                    match field.as_str() {
                        "relief_mm" => printer.relief = take(&name, &value, RELIEF_RANGE)?,
                        "height_mm" => printer.layer = take(&name, &value, LAYER_RANGE)?,
                        _ => return Err(stray(&name)),
                    }
                }
            }
            MARGIN => printer.margin = Some(margin(value)?),
            "nozzle_mm" => {
                printer.nozzle = Some(take(&key, &value, NOZZLE_RANGE)?.length());
            }
            "max_overhang_deg" => {
                let angle = number(&key, &value, OVERHANG_RANGE, "degrees")?;
                printer.overhang = Some(Angle::degrees(angle));
            }
            "max_bridge_mm" => {
                printer.bridge = Some(take(&key, &value, BRIDGE_RANGE)?.length());
            }
            BIAS => {
                for (material, value) in fields(&format!("{BIAS:?}"), value)? {
                    let name = format!("{BIAS}.{material}");
                    let known = Material::ALL.into_iter().find(|m| m.as_str() == material);
                    let known = known.ok_or_else(|| stray(&name))?;
                    let by = take(&name, &value, BIAS_RANGE)?.length();
                    printer.bias[known as usize] = Some(by);
                }
            }
            _ => return Err(stray(&key)),
        }
    }
    if !is_known {
        return Err(refused(format!("it has no \"format\": \"{FORMAT}\"")));
    }
    if let Some((i, before)) = out_of_order(&printer.gaps) {
        // a default beside a measured value is the likely cause, so both are named
        return Err(refused(format!(
            "the gap for {}, {} mm, is smaller than for {}, {} mm. Give all four fits",
            Fit::ALL[i],
            printer.gaps[i].mm,
            Fit::ALL[before],
            printer.gaps[before].mm,
        )));
    }
    if !has_version {
        return Err(refused("it has no \"version\": 1"));
    }
    // the bed may come after its margin in the file, so both are known only here
    let margin = printer.bed_margin();
    margin
        .check(printer.bed())
        .map_err(|e| refused(e.reason.clone()))?;
    Ok(printer)
}

fn name(value: &Json) -> Result<String> {
    let Some(name) = value.as_text() else {
        return Err(refused("its \"name\" is not a text"));
    };
    if name.trim().is_empty() || name.len() > LONGEST_NAME {
        return Err(refused(format!(
            "its \"name\" has from 1 to {LONGEST_NAME} bytes"
        )));
    }
    Ok(name.trim().into())
}
