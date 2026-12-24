//! Claims that are false, with certificates that nearly show them. None may get a yes

use std::collections::BTreeMap;

use bloodcad_kernel::{Affine, Solid};

use crate::checker::read::Step;
use crate::checker::{Certificate, Claim, Mesh, No, check};
use crate::dice::Dice;
use crate::maker::{apart, forged, touch};
use crate::parts::mesh_of;
use crate::space::STEPS;
use crate::write::bytes;

/// What became of all attacks
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// How many false claims were made
    pub claims: usize,
    /// How often the checker looked at a certificate for a false claim
    pub tries: usize,
    /// How often it said yes. Each is a fault of the checker
    pub wrong_yes: usize,
    /// The reasons for no
    pub reasons: BTreeMap<String, usize>,
}

impl Tally {
    /// Adds what became of other attacks
    pub fn add(&mut self, other: Self) {
        self.claims += other.claims;
        self.tries += other.tries;
        self.wrong_yes += other.wrong_yes;
        for (reason, n) in other.reasons {
            *self.reasons.entry(reason).or_default() += n;
        }
    }

    fn ask(&mut self, falsehood: &False, certificate: &[u8]) {
        self.tries += 1;
        match check(&falsehood.a, &falsehood.b, falsehood.claim, certificate) {
            Ok(()) => self.wrong_yes += 1,
            Err(no) => *self.reasons.entry(format!("{no:?}")).or_default() += 1,
        }
    }
}

/// The triangles of a solid for the checker
#[must_use]
pub fn mesh(solid: &Solid) -> Mesh {
    mesh_of(solid.places().map(|t| t.map(|p| [p.x, p.y, p.z])))
}

/// Two parts, and something about them that is not so
#[derive(Clone)]
pub struct False {
    a: Mesh,
    b: Mesh,
    claim: Claim,
}

impl False {
    /// A gap that is larger than the way between two places, one of each part
    #[must_use]
    pub fn too_far(a: &Solid, b: &Solid, gap: f64) -> Self {
        Self {
            a: mesh(a),
            b: mesh(b),
            claim: Claim::Apart(gap.to_bits()),
        }
    }

    /// Parts that share a ball that is wider than this
    #[must_use]
    pub fn no_touch(a: &Solid, b: &Solid, width: f64) -> Self {
        Self {
            a: mesh(a),
            b: mesh(b),
            claim: Claim::Touch(width.to_bits()),
        }
    }

    /// The gap that a certificate would have to show
    fn gap(&self) -> f64 {
        match self.claim {
            Claim::Apart(gap) => f64::from_bits(gap),
            Claim::Touch(_) => 0.0,
        }
    }

    /// The same with something that is no number of mm, or with nothing in a part
    fn broken(&self) -> Vec<Self> {
        let mut all = Vec::new();
        for x in [
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            1048577.0,
            f64::MAX,
        ] {
            for (part, axis) in [(0, 0), (0, 2), (1, 1)] {
                let mut f = self.clone();
                let part = [&mut f.a, &mut f.b][part].corners.last_mut();
                part.expect("a solid has corners")[axis] = x.to_bits();
                all.push(f);
            }
            for claim in [Claim::Apart(x.to_bits()), Claim::Touch(x.to_bits())] {
                all.push(Self {
                    claim,
                    ..self.clone()
                });
            }
        }
        let empty: [fn(&mut Self); 4] = [
            |f| f.a.facets.clear(),
            |f| f.b.facets.clear(),
            |f| f.a.corners.clear(),
            |f| {
                f.b = Mesh {
                    corners: Vec::new(),
                    facets: Vec::new(),
                }
            },
        ];
        for change in empty {
            let mut f = self.clone();
            change(&mut f);
            all.push(f);
        }
        all
    }

    fn moves(&self) -> Vec<[i64; 3]> {
        let Claim::Touch(width) = self.claim else {
            return vec![[0; 3]];
        };
        let far = (f64::from_bits(width) * STEPS) as i64;
        // as far as allowed, and so far that the parts surely come apart, which is not allowed
        let most = 1_i64 << 60;
        vec![[0; 3], [0, 0, far], [far, 0, 0], [0, 0, most], [most, 0, 0]]
    }
}

/// Tries to get a yes for a false claim in all ways that are known
#[must_use]
pub fn attack(falsehood: &False, dice: &mut Dice) -> Tally {
    let mut tally = Tally {
        claims: 1,
        ..Tally::default()
    };
    let f = falsehood;
    for by in f.moves() {
        let Some(best) = forged(&f.a, &f.b, f.gap(), by) else {
            continue;
        };
        tally.ask(f, &bytes(&best));
        for broken in f.broken() {
            tally.ask(&broken, &bytes(&best));
        }
        for c in changed(&best, dice) {
            tally.ask(f, &bytes(&c));
        }
        broken_bytes(f, &bytes(&best), dice, &mut tally);
    }
    for certificate in borrowed(f) {
        tally.ask(f, &certificate);
        broken_bytes(f, &certificate, dice, &mut tally);
    }
    tally
}

/// A certificate with one thing changed on purpose
fn changed(best: &Certificate, dice: &mut Dice) -> Vec<Certificate> {
    let mut all = Vec::new();
    let mut with = |change: &mut dyn FnMut(&mut Certificate)| {
        let mut c = best.clone();
        change(&mut c);
        all.push(c);
    };
    with(&mut |c| c.steps.clear());
    with(&mut |c| c.first.row.clear());
    with(&mut |c| c.second.row.clear());
    with(&mut |c| (c.first.row.clear(), c.second.row.clear(), c.steps.clear()).2);
    with(&mut |c| (c.first.order.clear(), c.second.order.clear()).1);
    with(&mut |c| c.steps.truncate(c.steps.len() / 2));
    // each triangle where a direction fails takes the place of its neighbor in the row, or loses its own
    for _ in 0..8 {
        let (i, k) = (
            dice.below(best.first.row.len()),
            dice.below(best.second.row.len()),
        );
        with(&mut |c| c.first.row[i] = c.first.row[(i + 1) % c.first.row.len()]);
        with(&mut |c| c.second.row[k] = c.second.row[(k + 1) % c.second.row.len()]);
        with(&mut |c| c.first.row.push(c.first.row[i]));
        with(&mut |c| {
            c.first.row.remove(i);
        });
        with(&mut |c| c.first.row[i] = u32::MAX);
        let at = dice.below(best.steps.len());
        with(&mut |c| {
            c.steps.remove(at);
        });
        with(&mut |c| c.steps.insert(at, c.steps[at]));
        with(&mut |c| c.steps[at] = Step::HalveFirst);
        with(&mut |c| c.steps[at] = Step::HalveSecond);
    }
    // directions that show too much
    let least = i64::from(i32::MIN);
    let ways = [
        ([0, 0, 0], 0),
        ([0, 0, 0], 1),
        ([0, 0, 0], i64::from(u32::MAX)),
        ([least, least, least], 0),
        ([least, least, least], i64::from(u32::MAX)),
        ([least, 0, 0], 1),
        ([1, 1, 1], 1),
    ];
    for (way, long) in ways {
        with(&mut |c| c.steps = vec![Step::Parted { way, long }]);
        with(&mut |c| {
            for s in &mut c.steps {
                if let Step::Parted { .. } = s {
                    *s = Step::Parted { way, long };
                }
            }
        });
    }
    with(&mut |c| {
        for s in &mut c.steps {
            if let Step::Parted { long, .. } = s {
                *long = 1;
            }
        }
    });
    with(&mut |c| {
        for s in &mut c.steps {
            if let Step::Parted { way, .. } = s {
                *way = way.map(|x| -x);
            }
        }
    });
    // ways out that go nowhere, and corners at the limit
    let most = 1_i64 << 60;
    for far in [most, -most, most + 1, i64::MAX, i64::MIN] {
        with(&mut |c| {
            c.first.corners = vec![[far; 3]; c.first.corners.len()];
            c.second.corners = vec![[far; 3]; c.second.corners.len()];
        });
        with(&mut |c| c.by = [far, far, far]);
    }
    with(&mut |c| (c.first.corners.clear(), c.second.corners.clear()).1);
    with(&mut |c| (c.first.facets.clear(), c.second.facets.clear()).1);
    with(&mut |c| c.first.order.reverse());
    with(&mut |c| std::mem::swap(&mut c.first, &mut c.second));
    all
}

/// Right certificates for claims that look alike
fn borrowed(f: &False) -> Vec<Vec<u8>> {
    let mut all = Vec::new();
    // the same parts with the gap that they have, or nearly
    for part in [0.98, 0.9, 0.5, 0.1] {
        all.extend(apart(&f.a, &f.b, f.gap() * part));
    }
    // the same parts a little farther away, or far away, or with the one shrunk
    for m in [
        Affine::shift(bloodcad_kernel::v3(0.0, 0.0, 0.05)),
        Affine::shift(bloodcad_kernel::v3(0.0, 0.0, 500.0)),
        Affine::shift(bloodcad_kernel::v3(500.0, 0.0, 0.0)),
        Affine::scale(0.9, 0.9, 0.9, bloodcad_kernel::ORIGIN),
    ] {
        let mut b = f.b.clone();
        for c in &mut b.corners {
            let [x, y, z] = c.map(f64::from_bits);
            let p = m.point(bloodcad_kernel::v3(x, y, z));
            *c = [p.x, p.y, p.z].map(f64::to_bits);
        }
        all.extend(apart(&f.a, &b, f.gap()));
        all.extend(touch(&f.a, &b, 0.001));
    }
    all
}

/// The bytes with one bit changed, cut off, or longer. All bits of a short certificate, some of a long one
fn broken_bytes(f: &False, right: &[u8], dice: &mut Dice, tally: &mut Tally) {
    let size = 1 + f.a.facets.len() + f.b.facets.len();
    // the time goes with the triangles, so large parts get fewer
    let most = (40_000 / size).clamp(20, 4000);
    let bits = right.len() * 8;
    for i in 0..bits.min(most) {
        let bit = if bits <= most { i } else { dice.below(bits) };
        let mut wrong = right.to_vec();
        wrong[bit / 8] ^= 1 << (bit % 8);
        tally.ask(f, &wrong);
    }
    for _ in 0..most / 20 {
        tally.ask(f, &right[..dice.below(right.len())]);
        let mut wrong = right.to_vec();
        for _ in 0..1 + dice.below(8) {
            let at = dice.below(wrong.len());
            wrong[at] = dice.roll() as u8;
        }
        tally.ask(f, &wrong);
        wrong.push(2);
        tally.ask(f, &wrong);
    }
}

/// Reasons for no that attacks have to reach, so that none of them is there for nothing
/// The walk with too many looks has a test of its own, as it takes parts of thousands of triangles
pub const REASONS: [No; 14] = [
    No::Empty,
    No::TooLarge,
    No::CornerOutOfReach,
    No::NoSuchCorner,
    No::BadClaim,
    No::BadCertificate,
    No::Moved,
    No::NoSuchFacet,
    No::LeftOut,
    No::LooseEnd,
    No::Enclosed,
    No::NotParted,
    No::NothingToHalve,
    No::WrongLength,
];
