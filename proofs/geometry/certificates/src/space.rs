//! Places of a part in the steps of the checker, and a tree of boxes over its triangles

use feruscad_kernel::{V3, v3};

/// So many steps of the checker are a mm
pub const STEPS: f64 = 1_099_511_627_776.0;

/// A box that holds places
#[derive(Clone, Copy, Debug)]
pub struct Around {
    pub low: V3,
    pub high: V3,
}

impl Around {
    pub fn all(places: impl IntoIterator<Item = V3>) -> Self {
        let none = Self {
            low: v3(f64::INFINITY, f64::INFINITY, f64::INFINITY),
            high: v3(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        };
        places
            .into_iter()
            .fold(none, |b, p| b.and(Self { low: p, high: p }))
    }

    pub fn and(self, b: Self) -> Self {
        let (l, h) = (self.low, self.high);
        Self {
            low: v3(l.x.min(b.low.x), l.y.min(b.low.y), l.z.min(b.low.z)),
            high: v3(h.x.max(b.high.x), h.y.max(b.high.y), h.z.max(b.high.z)),
        }
    }

    /// The shortest way from this box to another one, nothing where they meet
    pub fn way_to(self, b: Self) -> V3 {
        let along = |low: f64, high: f64, l: f64, h: f64| {
            if l > high {
                l - high
            } else if h < low {
                h - low
            } else {
                0.0
            }
        };
        v3(
            along(self.low.x, self.high.x, b.low.x, b.high.x),
            along(self.low.y, self.high.y, b.low.y, b.high.y),
            along(self.low.z, self.high.z, b.low.z, b.high.z),
        )
    }

    pub fn size(self) -> f64 {
        (self.high - self.low).len()
    }
}

/// The triangles of a part and of its ways out, in a row in which each piece that the walk halves is close together
pub struct Space {
    pub steps: Vec<[i64; 3]>,
    pub places: Vec<V3>,
    pub facets: Vec<[u32; 3]>,
    pub row: Vec<u32>,
    /// The box of each piece of the row. The halves of piece `i` are `2 * i` and `2 * i + 1`, and the first one is 1
    pub boxes: Vec<Around>,
}

/// A piece of the row of a [`Space`]
#[derive(Clone, Copy, Debug)]
pub struct Piece {
    pub number: usize,
    pub first: usize,
    pub end: usize,
}

impl Piece {
    pub fn count(self) -> usize {
        self.end - self.first
    }

    /// The halves as the checker makes them
    pub fn halves(self) -> [Self; 2] {
        let middle = self.first + self.count() / 2;
        [
            Self {
                number: 2 * self.number,
                end: middle,
                ..self
            },
            Self {
                number: 2 * self.number + 1,
                first: middle,
                ..self
            },
        ]
    }
}

impl Space {
    pub fn new(steps: Vec<[i64; 3]>, facets: Vec<[u32; 3]>) -> Self {
        let places: Vec<V3> = steps
            .iter()
            .map(|&[x, y, z]| v3(x as f64, y as f64, z as f64) * (1.0 / STEPS))
            .collect();
        let mut space = Self {
            boxes: vec![Around::all([]); 2 * facets.len().next_power_of_two()],
            row: (0..facets.len() as u32).collect(),
            steps,
            places,
            facets,
        };
        let middles: Vec<V3> = space
            .facets
            .iter()
            .map(|f| {
                let [a, b, c] = f.map(|k| space.places[k as usize]);
                (a + b + c) * (1.0 / 3.0)
            })
            .collect();
        let whole = space.whole();
        space.sort(whole, &middles);
        space
    }

    pub fn whole(&self) -> Piece {
        Piece {
            number: 1,
            first: 0,
            end: self.row.len(),
        }
    }

    fn sort(&mut self, piece: Piece, middles: &[V3]) -> Around {
        let around = if piece.count() == 1 {
            Around::all(self.corners(piece))
        } else {
            let row = &mut self.row[piece.first..piece.end];
            let b = Around::all(row.iter().map(|&t| middles[t as usize]));
            let size = b.high - b.low;
            let key = |t: u32| {
                let p = middles[t as usize];
                if size.x >= size.y && size.x >= size.z {
                    p.x
                } else if size.y >= size.z {
                    p.y
                } else {
                    p.z
                }
            };
            row.select_nth_unstable_by(piece.count() / 2, |&s, &t| key(s).total_cmp(&key(t)));
            let [first, second] = piece.halves();
            self.sort(first, middles).and(self.sort(second, middles))
        };
        self.boxes[piece.number] = around;
        around
    }

    /// All corners of the triangles in a piece
    pub fn corners(&self, piece: Piece) -> impl Iterator<Item = V3> + '_ {
        self.numbers(piece).map(|k| self.places[k])
    }

    pub fn numbers(&self, piece: Piece) -> impl Iterator<Item = usize> + '_ {
        self.row[piece.first..piece.end]
            .iter()
            .flat_map(|&t| self.facets[t as usize])
            .map(|k| k as usize)
    }
}
