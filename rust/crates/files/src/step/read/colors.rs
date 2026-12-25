//! The colors of bodies. One that cannot be read is no reason to lose the shape

use std::collections::HashMap;

use feruscad_kernel::Color;

use super::book::{Book, Id};
use super::drawing::MOST_STEPS;
use super::links::{BODIES, SURFACES};
use super::scan::Value;
use crate::error::ImportError;

/// Most styles between a shape and its color
const MOST_DEEP: usize = 16;

/// The color that each record leads to, as many styles can lead to the same ones
type Known = HashMap<Id, Option<Color>>;

impl Book<'_> {
    /// The color of each body that has one of its own, or that of most of its styled faces
    ///
    /// A closed surface that stands for a body has its own color, or else that of the model it is in
    pub(super) fn colors(&self) -> HashMap<Id, Color> {
        let mut styled = HashMap::new();
        let mut known = Known::new();
        for &id in ["STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"]
            .iter()
            .flat_map(|word| self.all(word))
        {
            if let Ok(Some((item, color))) = self.styled(id, &mut known) {
                styled.insert(item, color);
            }
        }
        let mut out = HashMap::new();
        if styled.is_empty() {
            return out;
        }
        let mut shells = Known::new();
        for &body in BODIES.iter().flat_map(|word| self.all(word)) {
            let of_shell = || {
                let shell = self.record(body).and_then(|r| r.id(1)).ok()?;
                self.color_of_shell(shell, &styled, &mut shells)
            };
            if let Some(color) = styled.get(&body).copied().or_else(of_shell) {
                out.insert(body, color);
            }
        }
        for &model in self.all(SURFACES) {
            let own = self
                .record(model)
                .and_then(|r| r.ids(1))
                .unwrap_or_default();
            for shell in own {
                let color = styled.get(&shell).or_else(|| styled.get(&model)).copied();
                let of_faces = || self.color_of_shell(shell, &styled, &mut shells);
                if let Some(color) = color.or_else(of_faces) {
                    out.entry(shell).or_insert(color);
                }
            }
        }
        out
    }

    /// What a style is for, and its color
    fn styled(&self, id: Id, known: &mut Known) -> Result<Option<(Id, Color)>, ImportError> {
        let r = self.record(id)?;
        let (item, styles) = (r.id(2)?, r.ids(1)?);
        // the last one that has a color counts
        let mut found = None;
        for style in styles {
            found = self.color_in(style, 0, known).or(found);
        }
        Ok(found.map(|color| (item, color)))
    }

    /// The color that most of the faces of a shell have, and the first of several that do. Without any
    /// it is that of the shell. Many bodies can stand on one shell, so it is counted once
    fn color_of_shell(
        &self,
        shell: Id,
        styled: &HashMap<Id, Color>,
        known: &mut Known,
    ) -> Option<Color> {
        if let Some(color) = known.get(&shell) {
            return *color;
        }
        let color = self.color_of_faces(shell, styled).unwrap_or_default();
        known.insert(shell, color);
        color
    }

    fn color_of_faces(
        &self,
        shell: Id,
        styled: &HashMap<Id, Color>,
    ) -> Result<Option<Color>, ImportError> {
        let mut best = styled.get(&shell).copied();
        let mut shell = self.record(shell)?;
        for _ in 0..MOST_STEPS {
            if shell.word() != "ORIENTED_CLOSED_SHELL" {
                break;
            }
            let inner = shell.id(2)?;
            best = best.or(styled.get(&inner).copied());
            shell = self.record(inner)?;
        }
        let mut counts: HashMap<Color, usize> = HashMap::new();
        for face in shell.ids(1)? {
            let Some(&color) = styled.get(&face) else {
                continue;
            };
            let n = counts.entry(color).or_default();
            *n += 1;
            let n = *n;
            if best.is_none_or(|best| n > counts.get(&best).copied().unwrap_or(0)) {
                best = Some(color);
            }
        }
        Ok(best)
    }

    /// The first color of a surface that a style leads to
    fn color_in(&self, id: Id, depth: usize, known: &mut Known) -> Option<Color> {
        if let Some(color) = known.get(&id) {
            return *color;
        }
        if depth > MOST_DEEP {
            return None;
        }
        // a style that leads to itself has no color from there
        known.insert(id, None);
        let color = self.color_at(id, depth, known);
        known.insert(id, color);
        color
    }

    fn color_at(&self, id: Id, depth: usize, known: &mut Known) -> Option<Color> {
        let r = self.record(id).ok()?;
        match r.word() {
            "CURVE_STYLE" => return None,
            "COLOUR_RGB" => {
                let [red, green, blue] = [1, 2, 3].map(|i| r.real(i).ok());
                return Color::from_shares([red?, green?, blue?]).ok();
            }
            "DRAUGHTING_PRE_DEFINED_COLOUR" => {
                let [red, green, blue] = match r.text(0) {
                    "red" => [255, 0, 0],
                    "green" => [0, 255, 0],
                    "blue" => [0, 0, 255],
                    "yellow" => [255, 255, 0],
                    "magenta" => [255, 0, 255],
                    "cyan" => [0, 255, 255],
                    "black" => [0, 0, 0],
                    "white" => [255, 255, 255],
                    _ => return None,
                };
                return Some(Color { red, green, blue });
            }
            _ => {}
        }
        let mut links = r.values().iter().flat_map(|v| match v {
            Value::List(row) => row.as_slice(),
            v => std::slice::from_ref(v),
        });
        links.find_map(|v| match v {
            Value::Link(number) => self.color_in(r.resolved(*number).ok()?, depth + 1, known),
            _ => None,
        })
    }
}
