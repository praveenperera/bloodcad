//! What another snapshot changes, so that no number of a product changes unseen

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use feruscad_filaments::{Catalog, Product, Published};

/// The differences between two snapshots
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Changes {
    /// Products that are only in the new one
    pub added: Vec<String>,
    /// Products that are only in the old one
    pub gone: Vec<String>,
    /// Products with another path or uuid
    pub moved: Vec<String>,
    /// Products with another name, density, temperature, tag or variant
    pub described: Vec<String>,
    /// Values that products did not have
    pub new_values: Vec<String>,
    /// Values that products had, and that are now others or gone. These change answers
    pub changed_values: Vec<String>,
}

impl Changes {
    /// From the old one to the new one
    pub fn between(old: &Catalog, new: &Catalog) -> Self {
        let mut changes = Self::default();
        let by_uuid: BTreeMap<&str, &Product> = (new.products().iter())
            .map(|p| (p.uuid.as_str(), p))
            .collect();
        let by_path: BTreeMap<&str, &Product> = (new.products().iter())
            .map(|p| (p.path.as_str(), p))
            .collect();
        let mut kept = BTreeSet::new();
        for was in old.products() {
            // a product that moved keeps its uuid, names its old one, or keeps its path under a new uuid
            let merged = || {
                new.products()
                    .iter()
                    .find(|p| p.moved_from.contains(&was.uuid))
            };
            let is = (by_uuid.get(was.uuid.as_str()).copied())
                .or_else(merged)
                .or_else(|| by_path.get(was.path.as_str()).copied());
            let Some(is) = is else {
                changes.gone.push(was.path.clone());
                changes.lost(was, &was.mechanical);
                continue;
            };
            kept.insert(is.path.as_str());
            changes.compare(was, is);
        }
        let added = new
            .products()
            .iter()
            .filter(|p| !kept.contains(p.path.as_str()));
        changes.added = added.map(|p| p.path.clone()).collect();
        changes
    }

    fn lost(&mut self, was: &Product, values: &[Published]) {
        let lost = values.iter().map(|v| {
            format!(
                "{}: {}, {}, was {} and is gone",
                was.path,
                v.property,
                v.direction,
                v.as_printed()
            )
        });
        self.changed_values.extend(lost);
    }

    fn compare(&mut self, was: &Product, is: &Product) {
        if (&was.path, &was.uuid) != (&is.path, &is.uuid) {
            self.moved.push(format!(
                "{} {} -> {} {}",
                was.path, was.uuid, is.path, is.uuid
            ));
        }
        // a new field of a product shows here without a word in this program
        let rest = |p: &Product| Product {
            path: String::new(),
            uuid: String::new(),
            mechanical: Vec::new(),
            ..p.clone()
        };
        let (a, b) = (rest(was), rest(is));
        if a != b {
            let mut what = Vec::new();
            for (name, is_same) in [
                ("name", a.line == b.line && a.maker == b.maker),
                ("density", a.density == b.density),
                ("temperatures", a.nozzle == b.nozzle && a.bed == b.bed),
                ("tags", a.traits == b.traits),
                ("variants", a.variants == b.variants),
            ] {
                if !is_same {
                    what.push(name);
                }
            }
            let what = if what.is_empty() {
                "other fields".into()
            } else {
                what.join(", ")
            };
            self.described.push(format!("{}: {what}", is.path));
        }
        // each old value is looked for as it was. What is left over on both sides are changes
        let (mut left, mut fresh) = (Vec::new(), is.mechanical.clone());
        for value in &was.mechanical {
            match fresh.iter().position(|v| v == value) {
                Some(at) => drop(fresh.remove(at)),
                None => left.push(value.clone()),
            }
        }
        let same_test = |a: &Published, b: &Published| {
            (a.property, a.direction, a.condition) == (b.property, b.direction, b.condition)
        };
        let mut gone = Vec::new();
        for value in left {
            let Some(at) = fresh.iter().position(|v| same_test(v, &value)) else {
                gone.push(value);
                continue;
            };
            let now = fresh.remove(at);
            let (from, to) = (value.as_printed(), now.as_printed());
            let what = if from == to {
                "same number, other source or bars".to_string()
            } else {
                format!("{from} -> {to}")
            };
            self.changed_values.push(format!(
                "{}: {}, {}, {what}",
                is.path, value.property, value.direction
            ));
        }
        self.lost(was, &gone);
        self.new_values.extend(fresh.iter().map(|v| {
            format!(
                "{}: {}, {}, {}",
                is.path,
                v.property,
                v.direction,
                v.as_printed()
            )
        }));
    }
}

impl fmt::Display for Changes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (name, list) in [
            (
                "values changed or gone, which changes answers",
                &self.changed_values,
            ),
            ("products gone", &self.gone),
            ("products with other ids", &self.moved),
            ("new values", &self.new_values),
            ("new products", &self.added),
            ("products described otherwise", &self.described),
        ] {
            writeln!(f, "{name}: {}", list.len())?;
            for line in list {
                writeln!(f, "  {line}")?;
            }
        }
        Ok(())
    }
}
