//! The table of all kinds of lines, which docs/facts.md shows too

/// What a line asks
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum What {
    Part,
    Body,
    Within,
    One(One),
    Between(Between),
}

/// What a line asks of one part, or of several that are measured as one
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum One {
    Bounds,
    Size,
    Volume,
    Bodies,
    Tunnels,
    Solid,
    Air,
    Hole,
    Post,
    Wall,
    Face,
    Edge,
    Cut,
    Farthest,
    Nearest,
    Thread,
    Teeth,
    Overhang,
    Bed,
}

/// What a line asks of parts beside each other
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Between {
    Gap,
    Free,
    Stopped,
}

/// A kind of line, as the reader takes it and as the table shows it
pub(super) struct Kind {
    pub what: What,
    pub name: &'static str,
    form: &'static str,
    about: &'static str,
    /// All words that may follow, with blanks between them
    pub words: &'static str,
    pub example: &'static str,
}

impl Kind {
    pub(super) fn named(name: &str) -> Option<&'static Self> {
        KINDS.iter().find(|k| k.name == name)
    }

    /// The words that may follow the name
    pub(super) fn takes(&self) -> Vec<&'static str> {
        self.words.split_whitespace().collect()
    }
}

/// All that `--kinds` prints, in Markdown
pub fn kinds() -> String {
    let rows: String = KINDS
        .iter()
        .map(|k| format!("| `{}` | {} | `{}` |\n", k.form, k.about, k.example))
        .collect();
    format!(
        "| Line | It says | For example |\n| --- | --- | --- |\n{rows}\n{OUTLINES}\n{CHANGES}\n{REPEATS}"
    )
}

/// Every kind of line
pub(super) const KINDS: [Kind; 25] = [
    Kind {
        what: What::Part,
        name: "part",
        form: "part NAME",
        about: "The lines below are about this part, up to the next `part`. `part a, b` asks the same of each. \
                `part a + b` measures both as one, for a hole or a room that two halves share",
        words: "",
        example: "part bottom + top",
    },
    Kind {
        what: What::Body,
        name: "body",
        form: "body NAME at X Y Z",
        about: "Names the separate body of the part that has material at this place, for parts that print in one \
                piece",
        words: "at",
        example: "body lever at 40 0 4",
    },
    Kind {
        what: What::Within,
        name: "within",
        form: "within MM",
        about: "The tolerance of all lines below. Without it, it is 0.1 mm",
        words: "",
        example: "within 0.05",
    },
    Kind {
        what: What::One(One::Bounds),
        name: "bounds",
        form: "bounds X Y Z to X Y Z",
        about: "The lowest and highest corner",
        words: "within",
        example: "bounds -32 -58 0 to 32 32 16",
    },
    Kind {
        what: What::One(One::Size),
        name: "size",
        form: "size X Y Z",
        about: "The same without the place",
        words: "within",
        example: "size 64 90 16",
    },
    Kind {
        what: What::One(One::Volume),
        name: "volume",
        form: "volume MM3",
        about: "Also `volume A to B`, `min A` and `max A`. The tolerance is 1%",
        words: "within",
        example: "volume 48588 within 0.5%",
    },
    Kind {
        what: What::One(One::Bodies),
        name: "bodies",
        form: "bodies N",
        about: "Separate bodies",
        words: "",
        example: "bodies 1",
    },
    Kind {
        what: What::One(One::Tunnels),
        name: "tunnels",
        form: "tunnels N",
        about: "Ways through the material: a plate has one for each hole, a ring has one, a blind hole is none",
        words: "",
        example: "tunnels 5",
    },
    Kind {
        what: What::One(One::Solid),
        name: "solid",
        form: "solid at X Y from Z to Z",
        about: "Material on this line starts and ends there, which gives the place and thickness of walls and \
                floors. Also `solid at X Y Z`: there is material at this place, and `solid from X Y Z to X Y Z`: \
                along a slanted line",
        words: "at along from times within",
        example: "solid along x at 5 10 from -45 to -43, 43 to 45",
    },
    Kind {
        what: What::One(One::Air),
        name: "air",
        form: "air at X Y from Z to Z",
        about: "The same for air. The end `out` is outside of the part",
        words: "at along from times within",
        example: "air at 0 20 from 3 to out",
    },
    Kind {
        what: What::One(One::Hole),
        name: "hole",
        form: "hole d D at X Y from Z to Z",
        about: "The wall of a hole: only air inside and only material around it, all the way from one height to \
                the other. Beyond an end, a part of the wall may go on. Where the end is a slope or a curve, any \
                height on it is right. `flat`: one end is closed and level, without a screw hole in it. \
                `through`: nothing is in the way in the whole part. `ring`: a groove around something, so its \
                middle is not looked at. `d D to D` widens or narrows evenly, as a countersink does. With the \
                end `out`, any end is right. Without `from`, the hole may lie at any height",
        words: "at along from times within flat through ring turned grown arc wide",
        example: "hole d 4.4 at +-26 -51.5, +-26 26 from 5.4 to 26.6 through",
    },
    Kind {
        what: What::One(One::Post),
        name: "post",
        form: "post d D at X Y from Z to Z",
        about: "The same the other way round: a pin, a disk, a rounded corner or the outside of a whole plate. \
                It may be hollow, since only its outside counts. `from` and `to` are where its material really \
                ends, also when a request names only a piece of its height",
        words: "at along from times within flat turned grown arc wide",
        example: "post rect 64 90 corner 6 at 0 -13 from 0 to 16",
    },
    Kind {
        what: What::One(One::Wall),
        name: "wall",
        form: "wall MM at X Y Z",
        about: "The material at this place is so thick, measured square to its nearest surface. `wall min MM` \
                without a place: no wall of the part is thinner",
        words: "at from times within",
        example: "wall 2 at 0 25 36.9, 20 0 37.6",
    },
    Kind {
        what: What::One(One::Face),
        name: "face",
        form: "face at X Y Z facing z",
        about: "The surface goes through this place. `facing` is the way out of the material, `z`, `-z` or a \
                direction as `1 0 1`, within 1 degree",
        words: "at facing times within",
        example: "face at 15 0 10.8 facing z",
    },
    Kind {
        what: What::One(One::Edge),
        name: "edge",
        form: "edge round R at X Y Z",
        about: "The edge that would be at this place is rounded with this radius. `edge bevel C`: it is cut off, \
                C mm on each side. `edge sharp`: neither, and two faces meet there. For edges that are not \
                square, `angle` has the angle between the faces",
        words: "at angle times within",
        example: "edge round 6 at +-32 32 8",
    },
    Kind {
        what: What::One(One::Cut),
        name: "cut",
        form: "cut z AT area MM2 outlines N holes N",
        about: "What a cut at this height shows, or square to `x` or `y`. Any of the three may be left out. \
                `from U V to U V` is how far it reaches. `within` takes % or mm2 for the area. Beside `from`, mm \
                are for the reach",
        words: "area outlines holes from within",
        example: "cut z 1 area 3591 outlines 1 holes 5",
    },
    Kind {
        what: What::One(One::Farthest),
        name: "farthest",
        form: "farthest r R at X Y from Z to Z",
        about: "The surface between these heights that is farthest from the axis, as around the teeth of a gear",
        words: "at along from times within",
        example: "farthest d 52 at 0 0 from 11 to 21",
    },
    Kind {
        what: What::One(One::Nearest),
        name: "nearest",
        form: "nearest r R at X Y from Z to Z",
        about: "The same for the nearest surface, as at the bottom of a thread",
        words: "at along from times within",
        example: "nearest d 43 at 0 0 from 11 to 21",
    },
    Kind {
        what: What::One(One::Thread),
        name: "thread",
        form: "thread r R rise P wide W at X Y from Z to Z",
        about: "A right-hand ridge that is W mm wide along the axis, R mm away from the axis, and rises P mm for \
                each turn. `left` and `starts N` for others. Each end may run out over a sixth of a turn. `turns \
                N` asks for that many instead, anywhere between the two ends",
        words: "rise wide at along from left starts turns within",
        example: "thread r 10 rise 6.283 wide 2.942 along x at -34 16 from -18 to 18",
    },
    Kind {
        what: What::One(One::Teeth),
        name: "teeth",
        form: "teeth N r R wide W at X Y from Z to Z",
        about: "Evenly spaced teeth, each W mm wide along the circle with this radius. `lean` has the degrees of \
                slanted ones, right-handed unless `left` follows",
        words: "wide at along from lean left within",
        example: "teeth 24 r 24 wide 2.942 at 0 0 from 11 to 21 lean 5.71",
    },
    Kind {
        what: What::One(One::Overhang),
        name: "overhang",
        form: "overhang max MM2",
        about: "The area that hangs more than 50 degrees from upright. `angle` sets others. A folder of `kit` \
                knows which way each part prints. For other files it is `z`, unless `up -x` says more",
        words: "angle up",
        example: "overhang max 130 up -z",
    },
    Kind {
        what: What::One(One::Bed),
        name: "bed",
        form: "bed min MM2",
        about: "The area that lies on the bed, the way the part prints or with the `up` that follows",
        words: "up",
        example: "bed min 400",
    },
    Kind {
        what: What::Between(Between::Gap),
        name: "gap",
        form: "gap A B MM",
        about: "The smallest distance between two parts. Also `min MM`, `max MM` and `A to B`. `min 0` lets them \
                touch but not overlap, and `gap all min 0` asks that of every two parts. Bodies count there once \
                `body` has named them. `when` moves parts first",
        words: "when within",
        example: "gap worm wheel 0.08 to 0.25",
    },
    Kind {
        what: What::Between(Between::Free),
        name: "free",
        form: "free A turn DEG around z X Y",
        about: "The part moves that far without running into another one. `slide X Y Z` moves it straight, and \
                `turn 540 around z 0 0 slide 0 0 7.5`, without a comma, is a screw. More parts follow after a \
                comma. `min MM` is the distance it keeps, `against B, C` leaves out the others, and `when` moves \
                parts first",
        words: "turn slide min against when",
        example: "free worm turn 360 around x -34 16, wheel turn -15 around z 0 0 min 0.05",
    },
    Kind {
        what: What::Between(Between::Stopped),
        name: "stopped",
        form: "stopped A slide X Y Z",
        about: "The part runs into another one on this way. `after A to B` is how far it gets, in mm or degrees. \
                `against` and `when` as for `free`",
        words: "turn slide after against when within",
        example: "stopped lid slide +-1 0 0",
    },
];

/// The outlines that `hole` and `post` take
const OUTLINES: &str = "| Outline | |
| --- | --- |
| `d D`, `r R` | A circle by its diameter or its radius |
| `rect U V corner R` | A rectangle, U mm along the first axis of the place and V mm along the second. `corner` rounds it |
| `slot U V` | The same with round ends |
| `hex S` | A hexagon, S mm between flat sides, two of which face along the first axis |
| `ellipse U V` | An ellipse, by its whole width and height |
";

/// The words that turn an outline into another one
const CHANGES: &str = "| Word | |
| --- | --- |
| `turned DEG` | Turns the outline, from the first axis toward the second |
| `grown MM` | Moves its whole edge outward, or inward with a minus |
| `arc DEG` | Only so much of the edge has to be there in one piece, as for the 90 degrees of a rounded corner. The wall may go on past its ends where there is more of it. A notch less than about 0.8 mm wide in its end is not seen |
| `along x` | The hole lies along another axis, and `at` has the other two numbers: y and z for `x`, x and z for `y`. A slanted one has a direction, as `along 1 0 1`. Then `at` has three numbers, and `from` and `to` count from there. If it is not round, `wide X Y Z` says where its width points |
";

/// The words that repeat a line at more places
const REPEATS: &str = "| Word | |
| --- | --- |
| `at 5 10, 5 30` | At each of these places |
| `+-26` | At 26 and at -26, and a direction with `+-` follows its place |
| `times 4 step 0 15` | Four in a row, each 0, 15 further on |
| `times 6 around 50 0` | Six evenly around this place. `step 20` after it sets another angle between them, and `around z 50 0` turns lines along other axes too |
";
