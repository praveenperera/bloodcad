//! What a run says to the outside, in a form that both evaluators share
//!
//! This is the only thing that the two have in common. It holds no rule of the language

use std::fmt::Write as _;

/// A run to ask for
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Case {
    /// The program
    pub text: String,
    /// Sizes of the caller, such as `width=80mm`
    pub sizes: Vec<String>,
    /// Limits that differ from the usual ones
    pub limits: Limits,
    /// Whether the design is judged too, for the names of all answers
    pub judged: bool,
    /// Whether to look for the smallest limits that the run ends well with
    pub counted: bool,
}

/// How much a run may use, or how much it used. Nothing is the usual limit
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Limits {
    /// Calls and rounds of loops
    pub steps: Option<u64>,
    /// Elements of all lists together
    pub elements: Option<u64>,
    /// Letters of all texts together
    pub letters: Option<u64>,
}

/// An error or a warning
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Whether it keeps the program from having a value
    pub error: bool,
    /// Its code, such as `unit_mismatch`
    pub code: String,
    /// The first byte that it is about
    pub start: usize,
    /// The byte behind the last one
    pub end: usize,
    /// The size of the caller that it is about, if it is no place in the text
    pub size: Option<String>,
    /// What an author reads first. Only the product fills it in, for a report
    pub message: String,
}

/// A part of the finished design
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Its name
    pub name: String,
    /// The low corner of the box around it, then the high one, in mm
    pub bounds: [f64; 6],
    /// Between these two lies the volume in mm³
    pub volume: (f64, f64),
    /// How far a corner may lie inside of the box, as round shapes are made of flat facets
    pub room: f64,
}

/// All that a run says
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    /// Errors and warnings, in the order in which they were told
    pub problems: Vec<Problem>,
    /// What `dbg` printed: the place of the call and the line
    pub log: Vec<(usize, usize, String)>,
    /// Whether there is a design
    pub made: bool,
    /// Its parts
    pub parts: Vec<Part>,
    /// The names of the requirements that the model asks for
    pub asked: Vec<String>,
    /// The smallest limits that the run ends well with
    pub used: Limits,
    /// How the product writes the sizes of each input, as a caller could give them back
    pub written: Vec<Written>,
}

/// A size of an input as a text for the caller
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// The name of the input
    pub name: String,
    /// `default`, `low` or `high`, or `end` for what a check at both ends of the range takes
    pub which: String,
    /// The text
    pub text: String,
}

impl Answer {
    /// The error that a reader meets first: that of the check in the order of the text, or that of the run
    pub fn first_error(&self) -> Option<&Problem> {
        self.problems
            .iter()
            .filter(|own| own.error)
            .min_by_key(|own| (own.start, own.end))
    }
}

fn shield(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\n', "\\n")
        .replace('\t', "\\t")
        .replace('\r', "\\r")
}

fn unshield(text: &str) -> String {
    let mut plain = String::new();
    let mut letters = text.chars();
    while let Some(letter) = letters.next() {
        plain.push(match letter {
            '\\' => match letters.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                _ => '\\',
            },
            other => other,
        });
    }
    plain
}

fn limit(text: &str) -> Option<u64> {
    text.parse().ok()
}

fn limit_text(limit: Option<u64>) -> String {
    limit.map_or_else(|| "-".into(), |own| own.to_string())
}

impl Case {
    /// The lines that go to the other program
    pub fn write(&self) -> String {
        let mut out = format!(
            "{} {} {} {} {} {} {}\n",
            self.text.len(),
            self.sizes.len(),
            limit_text(self.limits.steps),
            limit_text(self.limits.elements),
            limit_text(self.limits.letters),
            u8::from(self.judged),
            u8::from(self.counted),
        );
        for size in &self.sizes {
            out += &shield(size);
            out.push('\n');
        }
        out + &self.text
    }

    /// Reads what [`Self::write`] wrote, one piece after the other. Nothing at the end of the input
    pub fn read(from: &mut impl std::io::BufRead) -> std::io::Result<Option<Self>> {
        let mut head = String::new();
        if from.read_line(&mut head)? == 0 {
            return Ok(None);
        }
        let words: Vec<&str> = head.split_whitespace().collect();
        let [length, sizes, steps, elements, letters, judged, counted] = words[..] else {
            return Err(std::io::Error::other(format!("no case: {head}")));
        };
        let count = |text: &str| text.parse::<usize>().map_err(std::io::Error::other);
        let mut case = Self {
            limits: Limits {
                steps: limit(steps),
                elements: limit(elements),
                letters: limit(letters),
            },
            judged: judged == "1",
            counted: counted == "1",
            ..Self::default()
        };
        for _ in 0..count(sizes)? {
            let mut line = String::new();
            from.read_line(&mut line)?;
            case.sizes.push(unshield(line.trim_end_matches('\n')));
        }
        let mut text = vec![0; count(length)?];
        from.read_exact(&mut text)?;
        case.text = String::from_utf8(text).map_err(std::io::Error::other)?;
        Ok(Some(case))
    }
}

impl Answer {
    /// One line for each thing, and an empty one at the end
    pub fn write(&self) -> String {
        let mut out = String::new();
        let mut line = |words: &[String]| {
            let words: Vec<String> = words.iter().map(|own| shield(own)).collect();
            let _ = writeln!(out, "{}", words.join("\t"));
        };
        let bits = |value: f64| format!("{:016x}", value.to_bits());
        for own in &self.problems {
            line(&[
                "problem".into(),
                u8::from(own.error).to_string(),
                own.code.clone(),
                own.start.to_string(),
                own.end.to_string(),
                own.size
                    .as_ref()
                    .map_or_else(String::new, |own| format!("={own}")),
                own.message.clone(),
            ]);
        }
        for (start, end, text) in &self.log {
            line(&[
                "log".into(),
                start.to_string(),
                end.to_string(),
                text.clone(),
            ]);
        }
        if self.made {
            line(&["made".into()]);
        }
        for own in &self.parts {
            let mut words = vec!["part".into(), own.name.clone()];
            words.extend(own.bounds.iter().map(|own| bits(*own)));
            words.extend([bits(own.volume.0), bits(own.volume.1)]);
            line(&words);
        }
        for own in &self.asked {
            line(&["asked".into(), own.clone()]);
        }
        for own in &self.written {
            line(&[
                "written".into(),
                own.name.clone(),
                own.which.clone(),
                own.text.clone(),
            ]);
        }
        line(&[
            "used".into(),
            limit_text(self.used.steps),
            limit_text(self.used.elements),
            limit_text(self.used.letters),
        ]);
        out.push('\n');
        out
    }

    /// Reads what [`Self::write`] wrote, up to the empty line
    pub fn read(from: &mut impl std::io::BufRead) -> std::io::Result<Self> {
        let wrong = |line: &str| std::io::Error::other(format!("no answer: {line:?}"));
        let mut answer = Self::default();
        loop {
            let mut line = String::new();
            if from.read_line(&mut line)? == 0 {
                return Err(wrong("the end"));
            }
            let words: Vec<String> = line
                .trim_end_matches('\n')
                .split('\t')
                .map(unshield)
                .collect();
            let place = |at: usize| words[at].parse::<usize>().map_err(|_| wrong(&line));
            let number = |at: usize| {
                u64::from_str_radix(&words[at], 16)
                    .map(f64::from_bits)
                    .map_err(|_| wrong(&line))
            };
            match (words[0].as_str(), words.len()) {
                ("", 1) => return Ok(answer),
                ("problem", 7) => answer.problems.push(Problem {
                    error: words[1] == "1",
                    code: words[2].clone(),
                    start: place(3)?,
                    end: place(4)?,
                    size: words[5].strip_prefix('=').map(Into::into),
                    message: words[6].clone(),
                }),
                ("log", 4) => answer.log.push((place(1)?, place(2)?, words[3].clone())),
                ("made", 1) => answer.made = true,
                ("part", 10) => answer.parts.push(Part {
                    name: words[1].clone(),
                    bounds: [
                        number(2)?,
                        number(3)?,
                        number(4)?,
                        number(5)?,
                        number(6)?,
                        number(7)?,
                    ],
                    volume: (number(8)?, number(9)?),
                    room: 0.0,
                }),
                ("asked", 2) => answer.asked.push(words[1].clone()),
                ("written", 4) => answer.written.push(Written {
                    name: words[1].clone(),
                    which: words[2].clone(),
                    text: words[3].clone(),
                }),
                ("used", 4) => {
                    answer.used = Limits {
                        steps: limit(&words[1]),
                        elements: limit(&words[2]),
                        letters: limit(&words[3]),
                    };
                }
                _ => return Err(wrong(&line)),
            }
        }
    }
}
