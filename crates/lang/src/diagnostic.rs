//! What is wrong, where, and what to do about it

use std::fmt::Write;

use crate::json::Json;
use crate::source::{Source, Span};
use crate::visible::with_codes;

macro_rules! codes {
    ($($(#[$doc:meta])* $name:ident $text:literal)*) => {
        /// The kind of a problem. Its text form stays the same between versions
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Code { $($(#[$doc])* $name),* }

        impl Code {
            /// Every code of the language. Faults of the geometry have codes of their own
            pub const ALL: &'static [Self] = &[$(Self::$name),*];

            /// The stable text form
            pub fn text(self) -> &'static str {
                match self { $(Self::$name => $text),* }
            }
        }
    };
}

codes! {
    // reading
    /// A sign that the language does not have
    BadCharacter "bad_character"
    /// A number that is too large to hold
    BadNumber "bad_number"
    /// A text with an escape or a value inside that cannot be read
    BadTextLiteral "bad_text_literal"
    /// Letters behind a number that are no unit
    UnknownUnit "unknown_unit"
    /// A bracket, text or comment without its end
    Unclosed "unclosed"
    /// Something else was expected here
    UnexpectedToken "unexpected_token"
    /// A habit of another language that has a form of its own here
    ForeignSyntax "foreign_syntax"
    /// Brackets or calls inside of each other beyond any use
    TooDeep "too_deep"
    /// A file beyond the longest one that is read
    TooLong "too_long"
    // items
    /// An input without its text, range or default
    BadInput "bad_input"
    /// A rule between inputs that needs more than them, or that their defaults break
    BadRule "bad_rule"
    /// A type with a condition that cannot be declared
    BadRefinement "bad_refinement"
    /// Two things with one name
    DuplicateName "duplicate_name"
    /// A file without `fn build() -> Result<Design>`
    NoBuild "no_build"
    /// A type in small letters
    CapitalLetter "capital_letter"
    /// An enum without a case, which could have no value
    NoCases "no_cases"
    // names
    /// A value that does not exist
    UnknownName "unknown_name"
    /// A type that does not exist
    UnknownType "unknown_type"
    /// A function or method that does not exist
    UnknownCall "unknown_call"
    /// A field that a value does not have
    UnknownField "unknown_field"
    /// A case that an enum does not have
    UnknownCase "unknown_case"
    // types
    /// A value of one kind where another one is needed
    TypeMismatch "type_mismatch"
    /// Quantities of unlike dimensions
    UnitMismatch "unit_mismatch"
    /// A plain number where a quantity is needed
    MissingUnit "missing_unit"
    /// A path that is not closed, where an outline is needed
    OpenPath "open_path"
    /// A verified design that something tries to change
    VerifiedDesign "verified_design"
    /// A `Result` that nobody looks at
    IgnoredFailure "ignored_failure"
    /// A name for something that a model has to use, such as a step that can have failed or a requirement, and that nothing reads
    MustBeUsed "must_be_used"
    /// A value that nobody uses
    UnusedValue "unused_value"
    /// A block that has to end in a value
    MissingValue "missing_value"
    /// A `?` where nothing can fail, or where the failure has nowhere to go
    BadQuestionMark "bad_question_mark"
    /// `None` or `[]` without anything that tells what it is made of
    CannotInfer "cannot_infer"
    /// A function that calls itself
    Recursion "recursion"
    // calls
    /// A parameter without a value
    MissingArgument "missing_argument"
    /// A name that no parameter has, or a value too many
    UnknownArgument "unknown_argument"
    /// Two values for one parameter
    DuplicateArgument "duplicate_argument"
    /// A value that could go to more than one parameter
    UnnamedArgument "unnamed_argument"
    // match
    /// A case without an arm
    MissingArm "missing_arm"
    /// An arm that is never reached
    UnreachableArm "unreachable_arm"
    /// A `let` in a loop that was meant to change a value outside of it
    LostChange "lost_change"
    // warnings
    /// A binding that nothing reads
    UnusedBinding "unused_binding"
    /// A step that failed in a run, and that nothing answered
    UnansweredFailure "unanswered_failure"
    // while running
    /// A size of the caller that no input has
    UnknownSize "unknown_size"
    /// A size of the caller that is not written as its type needs it
    UnreadableSize "unreadable_size"
    /// A size outside of its range
    SizeOutOfRange "size_out_of_range"
    /// Sizes that do not go together, by a rule of the model
    BrokenRule "broken_rule"
    /// A value that breaks the condition of its type
    RefinementFailed "refinement_failed"
    /// A file that an input names and that cannot be read
    MissingFile "missing_file"
    /// A computed value without a finite number, as after a division by zero
    NotFinite "not_finite"
    /// A whole number beyond the largest one
    WholeTooLarge "whole_too_large"
    /// A place behind the end of a list
    BadIndex "bad_index"
    /// `clamp` with its low end above its high one
    NothingBetween "nothing_between"
    /// A check such as `ensure` that failed in a run, and that nothing answered
    UnansweredCheck "unanswered_check"
    /// A fit or a requirement about parts of the design that did not reach it
    LostRequirement "lost_requirement"
    /// `ensure` that did not hold
    Refused "refused"
    /// More steps than a run may take
    TooManySteps "too_many_steps"
    /// A list with more elements than a run may make
    ListTooLong "list_too_long"
    /// A text with more characters than a run may make
    TextTooLong "text_too_long"
    /// More memory than a run may take
    TooMuchMemory "too_much_memory"
    /// A step of the geometry that failed. The report has its own code
    Geometry "geometry"
    // of the command
    /// An argument that is wrong, missing or not known
    BadCommand "bad_command"
    /// A name for an exception that no requirement has
    UnknownException "unknown_exception"
    /// A code that does not exist, looked up
    UnknownCode "unknown_code"
    /// A topic that the guide does not have
    UnknownTopic "unknown_topic"
    /// The profile of a printer that is none
    BadProfile "bad_printer_profile"
    /// A file with sizes that is none
    BadValues "bad_values_file"
    /// A file that cannot be written
    UnwritableFile "unwritable_file"
    /// A mistake in FerusCAD itself
    Internal "internal"
}

/// Whether a run goes on
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    /// The model is refused
    Error,
    /// The model runs, and this is probably a mistake
    Warning,
}

/// A place in the source that explains the main one
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    /// Where
    pub span: Span,
    /// What is there
    pub text: String,
}

/// One problem with everything that a reader needs to cure it
#[derive(Clone, Debug, PartialEq)]
pub struct Diagnostic {
    /// Its kind
    pub code: Code,
    /// Whether the model is refused
    pub severity: Severity,
    /// The exact place
    pub span: Span,
    /// The argument of the caller that it is about, if the text of the model is not to blame
    pub argument: Option<String>,
    /// What is wrong, in one sentence
    pub message: String,
    /// What stands there, if something else was expected
    pub found: Option<String>,
    /// What would be right
    pub expected: Option<String>,
    /// What to write
    pub hint: Option<String>,
    /// Other places that matter, and the chain of calls while running
    pub notes: Vec<Note>,
    /// What the geometry tells about its fault, as names and values
    pub details: Vec<(&'static str, String)>,
}

impl Diagnostic {
    /// An error at a place
    pub fn new(code: Code, span: Span, message: impl Into<String>) -> Self {
        Self {
            code,
            severity: Severity::Error,
            span,
            argument: None,
            message: message.into(),
            found: None,
            expected: None,
            hint: None,
            notes: Vec::new(),
            details: Vec::new(),
        }
    }

    /// The same as a warning
    pub fn warning(mut self) -> Self {
        self.severity = Severity::Warning;
        self
    }

    /// About an argument of the caller. The place is that of the input, if there is one
    pub fn about(mut self, argument: impl Into<String>) -> Self {
        self.argument = Some(with_codes(&argument.into()));
        self
    }

    /// With both sides of a mismatch
    pub fn mismatch(mut self, expected: impl Into<String>, found: impl Into<String>) -> Self {
        self.expected = Some(expected.into());
        self.found = Some(found.into());
        self
    }

    /// With what to write
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    /// With one more place
    pub fn note(mut self, span: Span, text: impl Into<String>) -> Self {
        self.notes.push(Note {
            span,
            text: text.into(),
        });
        self
    }

    /// Whether it keeps the model from running
    pub fn is_error(&self) -> bool {
        self.severity == Severity::Error
    }

    /// The code that a reader looks up: the one of the geometry, if it has one
    pub fn code_text(&self) -> &str {
        let geometry = self.details.iter().find(|(name, _)| *name == "code");
        geometry.map_or(self.code.text(), |(_, code)| code)
    }

    /// For people, with the line of the source
    pub fn render(&self, source: &Source) -> String {
        let mut out = String::new();
        let severity = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        let _ = writeln!(out, "{severity}[{}]: {}", self.code_text(), self.message);
        match &self.argument {
            Some(argument) => {
                let _ = writeln!(out, "  --> argument {argument}");
                if self.span != Span::default() {
                    excerpt(&mut out, source, self.span, Some("the input"));
                }
            }
            None => excerpt(&mut out, source, self.span, None),
        }
        for (name, text) in self.lines() {
            let _ = writeln!(out, "  {name}: {text}");
        }
        for note in &self.notes {
            excerpt(&mut out, source, note.span, Some(&note.text));
        }
        out
    }

    fn lines(&self) -> impl Iterator<Item = (&str, &str)> {
        let own = [("found", &self.found), ("expected", &self.expected)];
        let own = own
            .into_iter()
            .filter_map(|(name, text)| Some((name, text.as_deref()?)));
        let details = self
            .details
            .iter()
            .filter(|(name, _)| *name != "code")
            .map(|(name, text)| (*name, text.as_str()));
        own.chain(details)
            .chain(self.hint.as_deref().map(|hint| ("hint", hint)))
    }

    /// For programs, with the same content
    pub fn to_json(&self, source: &Source) -> Json {
        let details = self
            .details
            .iter()
            .map(|(name, text)| (*name, Json::from(text.as_str())))
            .collect();
        let notes = self.notes.iter().map(|note| {
            Json::Object(vec![
                ("span", span_json(source, note.span)),
                ("text", note.text.as_str().into()),
            ])
        });
        Json::Object(vec![
            ("code", self.code_text().into()),
            (
                "severity",
                if self.severity == Severity::Error {
                    "error"
                } else {
                    "warning"
                }
                .into(),
            ),
            ("message", self.message.as_str().into()),
            ("argument", Json::text_or_null(self.argument.as_deref())),
            ("span", span_json(source, self.span)),
            ("source", source.slice(self.span).into()),
            ("found", Json::text_or_null(self.found.as_deref())),
            ("expected", Json::text_or_null(self.expected.as_deref())),
            ("hint", Json::text_or_null(self.hint.as_deref())),
            ("notes", Json::List(notes.collect())),
            ("details", Json::Object(details)),
        ])
    }
}

pub(crate) fn span_json(source: &Source, span: Span) -> Json {
    let (start, end) = (source.place(span.start), source.place(span.end));
    Json::Object(vec![
        ("file", source.name().into()),
        ("line", start.line.into()),
        ("column", start.column.into()),
        ("end_line", end.line.into()),
        ("end_column", end.column.into()),
        ("start_byte", (span.start as usize).into()),
        ("end_byte", (span.end as usize).into()),
    ])
}

/// The place and its line with a mark below, or the text of a note behind the place
fn excerpt(out: &mut String, source: &Source, span: Span, note: Option<&str>) {
    let (start, end) = (source.place(span.start), source.place(span.end));
    let note = note.map(|text| format!(": {text}")).unwrap_or_default();
    let _ = writeln!(
        out,
        "  --> {}:{}:{}{note}",
        source.name(),
        start.line,
        start.column
    );
    let line = source.line(start.line);
    if line.chars().count() > 200 {
        return;
    }
    let last = if end.line == start.line {
        end.column
    } else {
        line.chars().count() + 1
    };
    let marks = last.saturating_sub(start.column).max(1);
    // tabs keep their place, so the mark stands below the right sign
    let before: String = line
        .chars()
        .take(start.column - 1)
        .map(|c| if c == '\t' { '\t' } else { ' ' })
        .collect();
    let number = start.line.to_string();
    let _ = writeln!(
        out,
        "{number:>4} | {line}\n     | {before}{}",
        "^".repeat(marks)
    );
}
