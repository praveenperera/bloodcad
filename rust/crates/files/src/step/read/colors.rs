//! The colors of bodies. One that cannot be read is no reason to lose the shape

use std::collections::HashMap;

use bloodcad_kernel::Color;

use super::book::{Book, Id};
use super::links::{BODIES, is_body};
use super::scan::Value;
use crate::error::ImportError;

/// Most styles between a shape and its color
const MOST_DEEP: usize = 16;

/// The color that each record leads to, as many styles can lead to the same ones
type Known = HashMap<Id, Option<Color>>;

impl Book<'_> {
    /// The color of each body that has one of its own, or that of most of its styled faces
    pub(super) fn colors(&self) -> HashMap<Id, Color> {
        let (mut of_body, mut of_face) = (HashMap::new(), HashMap::new());
        let mut known = Known::new();
        for &id in ["STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"]
            .iter()
            .flat_map(|word| self.all(word))
        {
            if let Ok(Some((item, color))) = self.styled(id, &mut known) {
                let colors = if is_body(self.word(item)) {
                    &mut of_body
                } else {
                    &mut of_face
                };
                colors.insert(item, color);
            }
        }
        if of_face.is_empty() {
            return of_body;
        }
        for &id in BODIES.iter().flat_map(|word| self.all(word)) {
            if !of_body.contains_key(&id)
                && let Ok(Some(color)) = self.color_of_faces(id, &of_face)
            {
                of_body.insert(id, color);
            }
        }
        of_body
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

    /// The color that most of the faces of a body have, and the first of several that do
    fn color_of_faces(
        &self,
        body: Id,
        of_face: &HashMap<Id, Color>,
    ) -> Result<Option<Color>, ImportError> {
        let shell = self.record(body)?.id(1)?;
        let mut counts: HashMap<Color, usize> = HashMap::new();
        let mut best = of_face.get(&shell).copied();
        for face in self.record(shell)?.ids(1)? {
            let Some(&color) = of_face.get(&face) else {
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
