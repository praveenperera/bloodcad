//! Profiles of printers, as `docs/printers.md` tells people to write them

use std::collections::HashSet;
use std::ops::RangeInclusive;

use super::{
    BED_RANGE, Fit, HOLE_RANGE, LAYER_RANGE, Printer, RELIEF_RANGE, Setting, gap_range,
    out_of_order,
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

/// Takes a number and remembers that it was given
fn take(name: &str, value: &Json, range: RangeInclusive<f64>) -> Result<Setting> {
    let Some(mm) = value.as_number() else {
        return Err(refused(format!("{name:?} is not a number")));
    };
    if !range.contains(&mm) {
        let (least, most) = range.into_inner();
        return Err(refused(format!(
            "{name:?} is {mm}, outside its range from {least} to {most} mm"
        )));
    }
    Ok(Setting {
        // no value is a zero below zero
        mm: mm + 0.0,
        is_given: true,
    })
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
