//! The sizes of a model, as somebody types them

use std::ops::RangeInclusive;

use feruscad::{
    Angle, Fault, FaultCode, Fit, Input, InputValue, Length, Quantity, Result, degrees, mm,
};

/// Sizes by name, such as `width=80mm`. A model takes those that it knows, and
/// [`Inputs::finish`] refuses what is left
#[derive(Clone, Debug, Default)]
pub struct Inputs {
    given: Vec<(String, String)>,
    /// Every size that a model took, with the value that it got
    taken: Vec<Input>,
}

impl Inputs {
    /// Takes `name=value` for each size that is not to be the default
    pub fn parse<S: AsRef<str>>(all: impl IntoIterator<Item = S>) -> Result<Self> {
        let mut given: Vec<(String, String)> = Vec::new();
        for one in all {
            let one = one.as_ref();
            let Some((name, value)) = one.split_once('=') else {
                return Err(bad(one, "a size is given as name=value"));
            };
            if given.iter().any(|(known, _)| known == name) {
                return Err(bad(name, "the size is given twice"));
            }
            given.push((name.into(), value.into()));
        }
        Ok(Self {
            given,
            taken: Vec::new(),
        })
    }

    /// `told` says what the report keeps of a value
    fn take<T: PartialEq>(
        &mut self,
        name: &str,
        default: T,
        told: impl FnOnce(&T) -> InputValue,
        read: impl FnOnce(&str) -> Result<T>,
    ) -> Result<T> {
        let place = self.given.iter().position(|(known, _)| known == name);
        let chosen = match place {
            Some(i) => Some(read(&self.given.swap_remove(i).1)?),
            None => None,
        };
        let is_default = chosen.as_ref().is_none_or(|own| *own == default);
        let value = chosen.unwrap_or(default);
        let input = Input::new(name, told(&value));
        self.taken.push(if is_default {
            input.as_default()
        } else {
            input
        });
        Ok(value)
    }

    /// A length in a range, such as `2.5mm`. A number alone is in millimeters
    pub fn length(
        &mut self,
        name: &str,
        default: Length,
        range: RangeInclusive<Length>,
    ) -> Result<Length> {
        self.take(name, default, measured, |text| {
            within(name, mm(number(name, text, "mm")?), range)
        })
    }

    /// An angle in a range, such as `90deg`. A number alone is in degrees
    pub fn angle(
        &mut self,
        name: &str,
        default: Angle,
        range: RangeInclusive<Angle>,
    ) -> Result<Angle> {
        self.take(name, default, measured, |text| {
            within(name, degrees(number(name, text, "deg")?), range)
        })
    }

    /// A text of 1 to `most` characters
    pub fn text(&mut self, name: &str, default: &str, most: usize) -> Result<String> {
        let told = |text: &String| InputValue::Text(text.clone());
        self.take(name, default.into(), told, |text| {
            if (1..=most).contains(&text.chars().count()) {
                Ok(text.into())
            } else {
                Err(bad(name, &format!("the text has 1 to {most} characters")))
            }
        })
    }

    /// One of several values by its name
    pub fn choice<T: Copy>(&mut self, name: &str, default: &str, among: &[(&str, T)]) -> Result<T> {
        let find = |text: &str| among.iter().find(|(known, _)| *known == text);
        let names: Vec<&str> = among.iter().map(|(known, _)| *known).collect();
        let refused = || bad(name, &format!("it is one of {}", names.join(", ")));
        let told = |name: &String| InputValue::Choice(name.clone());
        let chosen = self.take(name, default.to_string(), told, |text| {
            find(text).map(|_| text.into()).ok_or_else(refused)
        })?;
        find(&chosen).map(|&(_, value)| value).ok_or_else(refused)
    }

    /// `true`/`false`, `on`/`off`, or `yes`/`no`
    pub fn switch(&mut self, name: &str) -> Result<bool> {
        self.take(
            name,
            false,
            |&is_on| InputValue::Switch(is_on),
            |text| match text.trim() {
                "false" | "off" | "no" => Ok(false),
                "true" | "on" | "yes" => Ok(true),
                _ => Err(bad(name, "it is one of true, false, on, off, yes, no")),
            },
        )
    }

    /// A class of fit
    pub fn fit(&mut self, name: &str, default: Fit) -> Result<Fit> {
        self.choice(name, default.as_str(), &Fit::ALL.map(|f| (f.as_str(), f)))
    }

    /// Every size with its value, for the report. Fails when one was given that no model took
    pub fn finish(self) -> Result<Vec<Input>> {
        match self.given.first() {
            None => Ok(self.taken),
            Some((name, _)) => {
                let known: Vec<&str> = self.taken.iter().map(Input::name).collect();
                let reason = format!("the model has no such size, only {}", known.join(", "));
                Err(bad(name, &reason))
            }
        }
    }
}

fn measured<T: Copy + Into<Quantity>>(value: &T) -> InputValue {
    InputValue::Quantity((*value).into())
}

fn bad(name: &str, reason: &str) -> Fault {
    Fault::new(FaultCode::OutOfRange, name, reason)
}

/// The number before a unit, which may be left out
fn number(name: &str, text: &str, unit: &str) -> Result<f64> {
    let digits = text.strip_suffix(unit).unwrap_or(text);
    let refused = |_| bad(name, &format!("{text:?} is no number with {unit}"));
    digits.trim().parse().map_err(refused)
}

fn within<T>(name: &str, value: T, range: RangeInclusive<T>) -> Result<T>
where
    T: Copy + PartialOrd + std::fmt::Display + Into<Quantity>,
{
    if range.contains(&value) {
        return Ok(value);
    }
    let (least, most) = (*range.start(), *range.end());
    let near = if value > most { most } else { least };
    let reason = format!("{value} is outside of its range from {least} to {most}");
    Err(bad(name, &reason).measured(value, near))
}

#[cfg(test)]
mod tests {
    use feruscad::{FaultCode, InputValue};

    use super::Inputs;

    #[test]
    fn a_switch_records_a_boolean_input_value() {
        let mut default_inputs = Inputs::parse::<&str>([]).unwrap();
        assert!(!default_inputs.switch("tails").unwrap());
        let recorded = default_inputs.finish().unwrap();
        assert_eq!(recorded.len(), 1);
        assert_eq!(recorded[0].value(), &InputValue::Switch(false));
        assert!(recorded[0].is_default());

        for (text, wanted, is_default) in [
            ("on", true, false),
            ("true", true, false),
            ("yes", true, false),
            ("off", false, true),
            ("false", false, true),
            ("no", false, true),
        ] {
            let mut inputs = Inputs::parse([format!("tails={text}")]).unwrap();
            assert_eq!(inputs.switch("tails").unwrap(), wanted, "{text}");
            let recorded = inputs.finish().unwrap();
            assert_eq!(recorded[0].value(), &InputValue::Switch(wanted), "{text}");
            assert_eq!(recorded[0].is_default(), is_default, "{text}");
        }

        let mut bad_inputs = Inputs::parse(["tails=maybe"]).unwrap();
        assert_eq!(
            bad_inputs.switch("tails").unwrap_err().code,
            FaultCode::OutOfRange
        );
    }
}
