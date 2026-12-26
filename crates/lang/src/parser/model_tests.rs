//! Declarative examples beside the build

use feruscad_units::{Dimension, Quantity};

use super::{Kind, Parser, Read, Sign, Word};
use crate::diagnostic::{Code, Diagnostic};
use crate::model_tests::{Assertion, Case, Expect, Literal, Measure, Range, Target};
use crate::source::Span;
use crate::syntax::Piece;
use crate::visible::unseen;

impl Parser<'_> {
    pub(super) fn is_test(&self) -> bool {
        self.token().kind == Kind::Name && self.at_word("test")
    }

    pub(super) fn model_test(&mut self, description: String) -> Read<Case> {
        self.bump();
        let (name, span) = self.test_text()?;
        if name.is_empty() || unseen(&name).is_some() {
            return Err(self.test_error(span, "a test name needs one line of visible text"));
        }
        let open = self.need(Sign::OpenCurly, "after the test name")?;
        let mut case = Case {
            name,
            span,
            description,
            sizes: Vec::new(),
            expected: Expect::Holds,
            assertions: Vec::new(),
        };
        let mut expectation = None;
        loop {
            while self.eat(Sign::Semicolon) {}
            let here = self.token().span;
            if self.is(Sign::CloseCurly) || self.token().kind == Kind::End {
                break;
            }
            if self.test_word("given") {
                let input = self.readable_name("an input name after `given`")?;
                self.need(Sign::Equals, "after the input name")?;
                let (value, span) = self.test_value()?;
                case.sizes.push((input, value, span));
            } else if self.at_word("holds") || self.at_word("refuses") {
                if expectation.is_some() {
                    return Err(
                        self.test_error(here, "a test expects either holds or refuses, once")
                    );
                }
                expectation = Some(here);
                case.expected = self.test_expectation()?;
            } else {
                let assertion = self.test_assertion()?;
                case.assertions.push((assertion, here.to(self.previous())));
            }
            self.line_ends()?;
        }
        self.close(Sign::CloseCurly, open)?;
        let Some(expectation) = expectation else {
            return Err(self.test_error(span, "write `holds` or `refuses` in this test"));
        };
        if matches!(case.expected, Expect::Refuses { .. }) && !case.assertions.is_empty() {
            return Err(self.test_error(
                expectation,
                "geometry assertions need a test that expects `holds`",
            ));
        }
        Ok(case)
    }

    fn test_expectation(&mut self) -> Read<Expect> {
        if self.test_word("holds") {
            return Ok(Expect::Holds);
        }
        self.need_word("refuses")?;
        let selector = if !self.token().starts_line && self.token().kind == Kind::Text {
            Some(self.test_text()?.0)
        } else {
            None
        };
        let reason = if !self.token().starts_line && self.test_word("because") {
            Some(self.test_text()?.0)
        } else {
            None
        };
        Ok(Expect::Refuses { selector, reason })
    }

    fn test_assertion(&mut self) -> Read<Assertion> {
        if self.test_word("has") {
            self.need_word("part")?;
            return Ok(Assertion::Has(self.test_text()?.0));
        }
        if self.test_word("part") {
            self.need_word("count")?;
            self.need_word("is")?;
            let token = self.token();
            let Kind::Whole(count) = token.kind else {
                return Err(self.expected("a whole part count"));
            };
            let count = usize::try_from(count).map_err(|_| self.expected("a whole part count"))?;
            self.bump();
            return Ok(Assertion::Count(count));
        }
        if self.test_word("parts") {
            let pair = self.test_pair()?;
            let touch = self.test_word("touch");
            if !touch {
                self.need_word("are")?;
                self.need_word("separate")?;
            }
            return Ok(Assertion::Contact { pair, touch });
        }
        if self.test_word("gap") {
            self.need_word("between")?;
            let pair = self.test_pair()?;
            let range = self.test_range(Dimension::LENGTH, false)?;
            return Ok(Assertion::Gap(pair, range));
        }
        let measure = if self.test_word("volume") {
            Measure::Volume
        } else if self.test_word("size") {
            Measure::Size(self.test_axis()?)
        } else if self.test_word("low") {
            Measure::Low(self.test_axis()?)
        } else if self.test_word("high") {
            Measure::High(self.test_axis()?)
        } else {
            return Err(self.expected("a test clause such as `given`, `holds`, `volume` or `gap`"));
        };
        self.need_word("of")?;
        let target = if self.test_word("design") {
            Target::Design
        } else {
            Target::Part(self.test_text()?.0)
        };
        let range = self.test_range(measure.dimension(), measure.is_coordinate())?;
        Ok(Assertion::Measure {
            target,
            measure,
            range,
        })
    }

    fn test_pair(&mut self) -> Read<[String; 2]> {
        let (first, _) = self.test_text()?;
        self.need_word("and")?;
        let (second, span) = self.test_text()?;
        if first == second {
            return Err(self.test_error(span, "choose two different parts"));
        }
        Ok([first, second])
    }

    fn test_axis(&mut self) -> Read<usize> {
        ["x", "y", "z"]
            .iter()
            .position(|axis| self.test_word(axis))
            .ok_or_else(|| self.expected("an axis, `x`, `y` or `z`"))
    }

    fn test_range(&mut self, dimension: Dimension, signed: bool) -> Read<Range> {
        let value = |own: &mut Self| {
            let negative = own.eat(Sign::Minus);
            if negative || own.eat(Sign::Plus) {
                own.range_signs.push(own.previous());
            }
            let token = own.token();
            let quantity = match token.kind {
                Kind::Real(quantity) => quantity,
                Kind::Whole(0) => Quantity::new(0.0, dimension),
                _ => return Err(own.expected(&format!("a quantity of {dimension}"))),
            };
            let value = if negative {
                -quantity.value
            } else {
                quantity.value
            };
            if quantity.dimension != dimension || !value.is_finite() || !signed && value < 0.0 {
                return Err(own.test_error(
                    token.span,
                    format!(
                        "expected a {}quantity of {dimension}",
                        if signed { "" } else { "nonnegative " }
                    ),
                ));
            }
            own.bump();
            Ok(value)
        };
        if self.test_word("between") {
            let low = value(self)?;
            self.need_word("and")?;
            let high = value(self)?;
            if low > high {
                return Err(self.test_error(self.previous(), "write the lower bound first"));
            }
            Ok(Range { low, high })
        } else {
            self.need_word("at")?;
            if self.test_word("least") {
                Ok(Range {
                    low: value(self)?,
                    high: f64::INFINITY,
                })
            } else {
                self.need_word("most")?;
                Ok(Range {
                    low: f64::NEG_INFINITY,
                    high: value(self)?,
                })
            }
        }
    }

    fn test_value(&mut self) -> Read<(Literal, Span)> {
        let start = self.token().span;
        if self.token().kind == Kind::Text {
            let (text, span) = self.test_text()?;
            return Ok((Literal::Text(text), span));
        }
        let minus = self.eat(Sign::Minus);
        let dot = !minus && self.eat(Sign::Dot);
        let token = self.token();
        let value = match (dot, token.kind) {
            (true, Kind::BigName) => Literal::Choice(self.slice(token.span).into()),
            (false, Kind::Whole(n)) => Literal::Whole(if minus { -n } else { n }),
            (false, Kind::Real(_)) => {
                let text = self.slice(token.span);
                Literal::Real(if minus {
                    format!("-{text}")
                } else {
                    text.into()
                })
            }
            (false, Kind::Word(Word::True | Word::False)) if !minus => {
                Literal::Truth(token.kind == Kind::Word(Word::True))
            }
            _ => {
                return Err(self
                    .expected("an input literal, such as `10mm`, `true`, `.Wide` or quoted text"));
            }
        };
        self.bump();
        Ok((value, start.to(token.span)))
    }

    fn test_text(&mut self) -> Read<(String, Span)> {
        let token = self.token();
        if token.kind != Kind::Text {
            return Err(self.expected("quoted text"));
        }
        self.bump();
        let mut pieces = self.text_pieces(token.span)?;
        if pieces.len() == 1
            && let Some(Piece::Letters(text)) = pieces.pop()
        {
            return Ok((text, token.span));
        }
        Err(self.test_error(token.span, "write literal text without values in braces"))
    }

    fn at_word(&self, word: &str) -> bool {
        self.slice(self.token().span) == word
    }

    fn test_word(&mut self, word: &str) -> bool {
        if !self.at_word(word) {
            return false;
        }
        self.bump();
        true
    }

    fn need_word(&mut self, word: &str) -> Read<()> {
        if self.test_word(word) {
            Ok(())
        } else {
            Err(self.expected(&format!("`{word}`")))
        }
    }

    fn test_error(&mut self, span: Span, message: impl Into<String>) -> super::Told {
        self.tell(Diagnostic::new(Code::UnexpectedToken, span, message))
    }
}
