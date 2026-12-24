//! A STEP file as numbered records. Each is only taken apart when somebody asks for it

use std::cell::{Cell, OnceCell};
use std::collections::HashMap;

use super::scan::{Entity, Scan, Slip, Value};
use crate::error::{
    ImportError,
    ImportErrorKind::{self, BadSyntax, Missing, Repeated, TooMany, Truncated},
};
use crate::text::check_length;

/// Most records of a file
const MOST_RECORDS: usize = 20_000_000;

/// How often all records together may be taken apart. Good files take some ten, as many edges
/// share a corner, but a small damaged one could name a long list a million times
const MOST_READINGS: u64 = 200;
/// Bytes that may be taken apart in any file, and the most that a long one adds to them
const FREE_BYTES: u64 = 1_000_000_000;
const MOST_MORE_BYTES: u64 = 20_000_000_000;

/// The words of a face with a surface and outlines
pub(super) const FACES: [&str; 2] = ["ADVANCED_FACE", "FACE_SURFACE"];
/// How often all faces together may be drawn, and how many more. A good file names each once, but in
/// a small damaged one a thousand bodies could share one long shell
const MOST_USES: usize = 4;
const FREE_FACES: usize = 1_000;

/// Most different words. The format has some two thousand, and one that a file makes up takes much more
/// memory than its letters
const MOST_WORDS: usize = 100_000;
/// Longer words are not part of the format
const MOST_LETTERS: usize = 128;
const MOST_NAME_SIGNS: usize = 200;

/// So many bytes have one count of the lines before them
const LINES_EVERY: usize = 4096;

/// A record that the file has
///
/// Records are in the order of their numbers
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Id {
    number: u64,
    /// The byte behind its `=`
    at: usize,
}

/// The records of a file by their numbers and their words
#[derive(Debug)]
pub(super) struct Book<'a> {
    data: &'a [u8],
    at: HashMap<u64, usize>,
    /// The records with one word, by that word and in the order of the file
    by_word: HashMap<&'a str, Vec<Id>>,
    /// The records with several words, which stand in brackets
    joined: Vec<Id>,
    /// How many lines end before each stretch of the file
    line_ends: OnceCell<Vec<usize>>,
    /// How many more bytes may be taken apart
    bytes_left: Cell<u64>,
    /// How many more faces may be drawn
    faces_left: Cell<usize>,
}

impl<'a> Book<'a> {
    pub(super) fn read(data: &'a [u8]) -> Result<Self, ImportError> {
        check_length(data)?;
        let longer = (data.len() as u64 * MOST_READINGS).min(MOST_MORE_BYTES);
        let mut book = Self {
            data,
            at: HashMap::new(),
            by_word: HashMap::new(),
            joined: Vec::new(),
            line_ends: OnceCell::new(),
            bytes_left: Cell::new(FREE_BYTES + longer),
            faces_left: Cell::new(0),
        };
        match book.scan() {
            Ok(()) => {
                let faces = FACES.map(|word| book.all(word).len());
                let most = FREE_FACES + MOST_USES * faces.iter().sum::<usize>();
                book.faces_left.set(most);
                Ok(book)
            }
            Err(slip) => Err(book.told(slip)),
        }
    }

    fn scan(&mut self) -> Result<(), Slip> {
        let mut scan = Scan::new(self.data, 0);
        scan.gap();
        if !scan.follows(b"ISO-10303-21") {
            return Err(scan.slip(BadSyntax));
        }
        loop {
            scan.gap();
            if scan.follows(b"END-ISO-10303-21") {
                return Ok(());
            }
            match scan.peek() {
                None => return Err(scan.slip(Truncated)),
                Some(b'#') => self.keep(&mut scan)?,
                // the header has records without numbers, which say nothing about shapes
                Some(_) => scan.pass()?,
            }
        }
    }

    /// Notes where a record is
    fn keep(&mut self, scan: &mut Scan<'a>) -> Result<(), Slip> {
        let number = scan.link()?;
        scan.gap();
        if !scan.eat(b'=') {
            return Err(scan.slip(BadSyntax));
        }
        scan.gap();
        let id = Id {
            number,
            at: scan.at(),
        };
        if self.at.len() >= MOST_RECORDS {
            return Err(scan.slip(TooMany { most: MOST_RECORDS }));
        }
        if self.at.insert(number, id.at).is_some() {
            return Err(scan.slip(BadSyntax));
        }
        match scan.word() {
            "" => self.joined.push(id),
            word if word.len() > MOST_LETTERS => {
                return Err(Slip {
                    kind: BadSyntax,
                    at: id.at,
                });
            }
            word => {
                self.by_word.entry(word).or_default().push(id);
                if self.by_word.len() > MOST_WORDS {
                    return Err(Slip {
                        kind: TooMany { most: MOST_WORDS },
                        at: id.at,
                    });
                }
            }
        }
        scan.pass()
    }

    /// The error with the line that it is in
    fn told(&self, slip: Slip) -> ImportError {
        slip.kind.on_line(self.line(slip.at))
    }

    /// The line of a byte, from 1
    fn line(&self, at: usize) -> usize {
        let count = |bytes: &[u8]| bytes.iter().filter(|&&b| b == b'\n').count();
        let ends = self.line_ends.get_or_init(|| {
            let mut sum = 0;
            let stretches = self.data.chunks(LINES_EVERY);
            stretches
                .map(|c| {
                    let before = sum;
                    sum += count(c);
                    before
                })
                .collect()
        });
        let at = at.min(self.data.len());
        let stretch = (at / LINES_EVERY).min(ends.len().saturating_sub(1));
        let before = ends.get(stretch).copied().unwrap_or(0);
        1 + before + count(&self.data[stretch * LINES_EVERY..at])
    }

    /// The error at the start of a record
    pub(super) fn fault(&self, id: Id, kind: ImportErrorKind) -> ImportError {
        kind.on_line(self.line(id.at))
    }

    /// Takes something apart and counts how much it was
    fn parsed<T>(
        &self,
        id: Id,
        parse: impl FnOnce(&mut Scan<'a>) -> Result<T, Slip>,
    ) -> Result<T, ImportError> {
        let mut scan = Scan::new(self.data, id.at);
        let found = parse(&mut scan).map_err(|slip| self.told(slip));
        let left = self.bytes_left.get();
        let used = (scan.at() - id.at) as u64;
        self.bytes_left.set(left.saturating_sub(used.max(1)));
        if left == 0 {
            return Err(self.fault(id, Repeated));
        }
        found
    }

    /// Counts a face that is drawn
    pub(super) fn count_face(&self, id: Id) -> Result<(), ImportError> {
        let left = self.faces_left.get().checked_sub(1);
        self.faces_left
            .set(left.ok_or_else(|| self.fault(id, Repeated))?);
        Ok(())
    }

    /// A record with a single word
    pub(super) fn record(&self, id: Id) -> Result<Record<'_>, ImportError> {
        let entity = self.parsed(id, Scan::entity)?;
        Ok(Record { book: self, entity })
    }

    /// All words of a record, which may stand in brackets
    pub(super) fn records(&self, id: Id) -> Result<Vec<Record<'_>>, ImportError> {
        let entities = self.parsed(id, |scan| {
            if !scan.eat(b'(') {
                return Ok(vec![scan.entity()?]);
            }
            let mut out = Vec::new();
            loop {
                scan.gap();
                if scan.eat(b')') {
                    return Ok(out);
                }
                out.push(scan.entity()?);
            }
        })?;
        let records = entities.into_iter();
        Ok(records
            .map(|entity| Record { book: self, entity })
            .collect())
    }

    /// The part of a record that starts with a word, or all of a record that has one word only
    pub(super) fn part(&self, id: Id, word: &str) -> Result<Record<'_>, ImportError> {
        if !self.word(id).is_empty() {
            return self.record(id);
        }
        let mut parts = self.records(id)?.into_iter();
        parts
            .find(|r| r.word() == word)
            .ok_or_else(|| self.fault(id, BadSyntax))
    }

    /// The word of a record, or nothing if it has several
    pub(super) fn word(&self, id: Id) -> &'a str {
        Scan::new(self.data, id.at).word()
    }

    /// The records with this word alone, in the order of the file
    pub(super) fn all(&self, word: &str) -> &[Id] {
        self.by_word.get(word).map_or(&[], Vec::as_slice)
    }

    /// The words of the records that have only one
    pub(super) fn words(&self) -> impl Iterator<Item = &'a str> {
        self.by_word.keys().copied()
    }

    /// The records with several words
    pub(super) fn joined(&self) -> &[Id] {
        &self.joined
    }
}

/// A word of a record with its values
#[derive(Clone, Debug)]
pub(super) struct Record<'b> {
    book: &'b Book<'b>,
    entity: Entity<'b>,
}

impl<'b> Record<'b> {
    pub(super) fn word(&self) -> &'b str {
        self.entity.word
    }

    pub(super) fn values(&self) -> &[Value<'b>] {
        &self.entity.values
    }

    /// The error in the line of this word
    pub(super) fn fault(&self, kind: ImportErrorKind) -> ImportError {
        kind.on_line(self.book.line(self.entity.at))
    }

    /// A name, which is cut if it is so long that no person wrote it. One name can stand at any
    /// number of bodies, so a long one would take memory without end
    pub(super) fn name(&self, i: usize) -> String {
        let full = self.text(i);
        match full.char_indices().nth(MOST_NAME_SIGNS) {
            Some((end, _)) => format!("{}\u{2026}", &full[..end]),
            None => full.to_owned(),
        }
    }

    fn wrong(&self) -> ImportError {
        self.fault(BadSyntax)
    }

    /// The record behind a link, which has to be in the file
    pub(super) fn resolved(&self, number: u64) -> Result<Id, ImportError> {
        match self.book.at.get(&number) {
            Some(&at) => Ok(Id { number, at }),
            None => Err(self.fault(Missing)),
        }
    }

    pub(super) fn id(&self, i: usize) -> Result<Id, ImportError> {
        match self.values().get(i) {
            Some(&Value::Link(number)) => self.resolved(number),
            _ => Err(self.wrong()),
        }
    }

    pub(super) fn list(&self, i: usize) -> Result<&[Value<'b>], ImportError> {
        match self.values().get(i) {
            Some(Value::List(row)) => Ok(row),
            _ => Err(self.wrong()),
        }
    }

    pub(super) fn ids(&self, i: usize) -> Result<Vec<Id>, ImportError> {
        self.ids_of(self.list(i)?)
    }

    /// The records that a list in a list names
    pub(super) fn ids_in(&self, value: &Value<'_>) -> Result<Vec<Id>, ImportError> {
        self.ids_of(self.row(value)?)
    }

    fn ids_of(&self, row: &[Value<'_>]) -> Result<Vec<Id>, ImportError> {
        let ids = row.iter().map(|v| match v {
            Value::Link(number) => self.resolved(*number),
            _ => Err(self.wrong()),
        });
        ids.collect()
    }

    fn row<'v>(&self, value: &'v Value<'b>) -> Result<&'v [Value<'b>], ImportError> {
        match value {
            Value::List(row) => Ok(row),
            _ => Err(self.wrong()),
        }
    }

    pub(super) fn real(&self, i: usize) -> Result<f64, ImportError> {
        let value = self.values().get(i).and_then(Value::real);
        value.ok_or_else(|| self.wrong())
    }

    pub(super) fn reals(&self, i: usize) -> Result<Vec<f64>, ImportError> {
        self.reals_of(self.list(i)?)
    }

    /// The numbers of a list in a list
    pub(super) fn reals_in(&self, value: &Value<'_>) -> Result<Vec<f64>, ImportError> {
        self.reals_of(self.row(value)?)
    }

    fn reals_of(&self, row: &[Value<'_>]) -> Result<Vec<f64>, ImportError> {
        let reals = row.iter().map(|v| v.real().ok_or_else(|| self.wrong()));
        reals.collect()
    }

    /// Whether a flag is true. One that the file calls unknown is not
    pub(super) fn is_true(&self, i: usize) -> Result<bool, ImportError> {
        match self.values().get(i) {
            Some(Value::Flag("T")) => Ok(true),
            Some(Value::Flag("F" | "U")) => Ok(false),
            _ => Err(self.wrong()),
        }
    }

    /// A text, or nothing where the file has none
    pub(super) fn text(&self, i: usize) -> &str {
        match self.values().get(i) {
            Some(Value::Text(t)) => t,
            _ => "",
        }
    }

    /// Whether the file leaves this value out
    pub(super) fn is_left_out(&self, i: usize) -> bool {
        matches!(self.values().get(i), None | Some(Value::Nothing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::ImportErrorKind::{BadNumber, TooDeep};

    fn file(records: &str) -> String {
        format!("ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n{records}\nENDSEC;\nEND-ISO-10303-21;\n")
    }

    /// The first record of a file with one word
    fn first(records: &str, check: impl FnOnce(Result<Record<'_>, ImportError>)) {
        let text = file(records);
        let book = Book::read(text.as_bytes()).unwrap();
        let id = book.all("A")[0];
        check(book.record(id));
    }

    #[test]
    fn values_of_every_kind_are_read() {
        first(
            "/* one; */ #1 = A ( 'it''s', $, *, .T., 1.E-1, +2, #7, (#1, #7), M(3.), .U. ) ;\n\
             #7=(B(1)C('x;'));",
            |r| {
                let r = r.unwrap();
                assert_eq!(r.text(0), "it's");
                assert!(r.is_left_out(1) && r.is_left_out(2) && r.is_left_out(10));
                assert_eq!(r.is_true(3), Ok(true));
                assert_eq!(r.is_true(9), Ok(false));
                assert_eq!(
                    (r.real(4), r.real(5), r.real(8)),
                    (Ok(0.1), Ok(2.0), Ok(3.0))
                );
                let there = r.id(6).unwrap();
                assert_eq!(r.ids(7).unwrap()[1], there);
                let parts = r.book.records(there).unwrap();
                let words: Vec<_> = parts.iter().map(|p| (p.word(), p.text(0))).collect();
                assert_eq!(words, [("B", ""), ("C", "x;")]);
                assert_eq!(r.book.part(there, "D").unwrap_err(), BadSyntax.on_line(6));
            },
        );
    }

    #[test]
    fn letters_beyond_plain_ones_are_read() {
        for (raw, wanted) in [
            (r"M\X\FCller", "Müller"),
            (r"\X2\00D800E9\X0\ x", "Øé x"),
            (r"\X4\0001F600\X0\", "😀"),
            (r"a\\b", r"a\b"),
            ("cut\n in two", "cut in two"),
            (r"\X4\00110000\X0\", "\u{fffd}"),
        ] {
            first(&format!("#1=A('{raw}');"), |r| {
                assert_eq!(r.unwrap().text(0), wanted, "{raw}");
            });
        }
    }

    #[test]
    fn a_damaged_record_is_a_fault_in_its_line() {
        let deep = format!("{}1{}", "(".repeat(70), ")".repeat(70));
        for (values, kind) in [
            ("1..2", BadNumber),
            ("1e999", BadNumber),
            ("#", BadNumber),
            ("#1234567890123456789", BadNumber),
            (".T", BadSyntax),
            ("1 2", BadSyntax),
            ("?", BadSyntax),
            ("B", BadSyntax),
            (r"'\X2\00G0\X0\'", BadSyntax),
            (&deep, TooDeep { most: 64 }),
        ] {
            first(&format!("\n#1=A({values});"), |r| {
                assert_eq!(r.unwrap_err(), kind.on_line(6), "{values}");
            });
        }
        first("#1=A(#9,(#9),1);", |r| {
            let r = r.unwrap();
            assert_eq!(r.id(0), Err(Missing.on_line(5)));
            assert_eq!(r.ids(1), Err(Missing.on_line(5)));
            for wrong in [
                r.id(2).err(),
                r.ids(2).err(),
                r.reals(1).err(),
                r.is_true(2).err(),
            ] {
                assert_eq!(wrong, Some(BadSyntax.on_line(5)));
            }
        });
    }

    #[test]
    fn a_damaged_file_is_a_fault() {
        let whole = file("#1=A();\n#1=B();");
        assert_eq!(
            Book::read(whole.as_bytes()).unwrap_err(),
            BadSyntax.on_line(6)
        );
        for (text, error) in [
            ("solid x", BadSyntax.on_line(1)),
            ("", BadSyntax.on_line(1)),
            ("ISO-10303-21;\n#1=A();\n", Truncated.on_line(3)),
            ("ISO-10303-21;\n#1=A('", Truncated.on_line(2)),
            ("ISO-10303-21;\n/* no end", Truncated.on_line(2)),
            ("ISO-10303-21;\n#1 A();", BadSyntax.on_line(2)),
            ("ISO-10303-21;\n#x=A();", BadNumber.on_line(2)),
        ] {
            assert_eq!(Book::read(text.as_bytes()).unwrap_err(), error, "{text}");
        }
    }

    #[test]
    fn a_line_far_down_is_counted() {
        let rows: String = (2..5_000).map(|i| format!("#{i}=B();\n")).collect();
        first(&format!("{rows}#1=A(?);"), |r| {
            assert_eq!(r.unwrap_err(), BadSyntax.on_line(4 + 4_998 + 1));
        });
    }

    #[test]
    fn a_long_list_that_is_named_again_and_again_comes_to_an_end() {
        let text = file(&format!("#1=A({}1);", "1,".repeat(500_000)));
        let book = Book::read(text.as_bytes()).unwrap();
        let id = book.all("A")[0];
        book.bytes_left.set(2_000_000);
        assert!(book.record(id).is_ok() && book.record(id).is_ok());
        assert_eq!(book.record(id).unwrap_err(), Repeated.on_line(5));
    }
}
