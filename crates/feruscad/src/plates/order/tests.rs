//! Runs the models that Verus proves something about beside the lists of the exports

use std::path::Path;

use feruscad_kernel::{V2, v2};

use super::super::deck::Patch;
use super::super::pack::{Home, Parcel, Shape, WAYS};
use super::super::tests::{blocks, fresh};
use super::super::{Spot, Turn};
use super::{Known, Order};

/// The model that Verus proves something about
#[path = "../../../../../proofs/code/verus/lists.rs"]
mod model;

/// Numbers that look random and are the same in each run
struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0 * 48271 % 2_147_483_647;
        self.0 as usize % most
    }
}

const BED: Patch = Patch {
    low: V2 {
        x: -100.0,
        y: -100.0,
    },
    high: V2 { x: 100.0, y: 100.0 },
};

/// A rectangle around zero, now and then one that is larger than the bed
fn any_parcel(dice: &mut Dice) -> Parcel {
    let most = [90, 230][usize::from(dice.below(9) == 0)];
    let mut side = || 2.0 + dice.below(most) as f64;
    let half = v2(side() / 2.0, side() / 2.0);
    let shape = |turn, half: V2| Shape {
        turn,
        patch: Patch {
            low: half * -1.0,
            high: half,
        },
    };
    let plate = 1 + dice.below(4);
    let spot = Spot {
        plate,
        turn: Turn::None,
        to: v2(dice.below(120) as f64 - 60.0, dice.below(120) as f64 - 60.0),
    };
    let home = match dice.below(5) {
        0 => Home::Anywhere,
        1 => Home::From(plate),
        2 => Home::On(plate),
        3 => Home::Stay(spot),
        _ => Home::At(spot),
    };
    Parcel {
        home,
        shapes: [
            shape(Turn::None, half),
            shape(Turn::Quarter, v2(half.y, half.x)),
        ],
    }
}

#[test]
fn every_part_has_one_place_and_the_list_is_that_of_the_model_for_verus() {
    let mut dice = Dice(7);
    let mut asked = 0;
    for round in 0..2000 {
        let parcels: Vec<Parcel> = (0..1 + round % 12).map(|_| any_parcel(&mut dice)).collect();
        for way in WAYS {
            let packed = way.pack(&parcels, BED);
            let plates: Vec<usize> = packed.spots.iter().map(|s| s.plate).collect();
            assert!(plates.iter().all(|p| (1..=packed.plates).contains(p)));
            for (parcel, spot) in parcels.iter().zip(&packed.spots) {
                if let Home::At(own) = parcel.home {
                    assert_eq!(*spot, own, "nothing moves it");
                }
            }
            // a part with a plate of its own tells where it goes, and shows when the list moves
            let stays: Vec<Option<usize>> = parcels
                .iter()
                .map(|p| match p.home {
                    Home::At(spot) | Home::Stay(spot) => Some(spot.plate),
                    _ => None,
                })
                .collect();
            let chosen: Vec<usize> = parcels
                .iter()
                .enumerate()
                .map(|(i, p)| match p.home {
                    Home::On(plate) => plate,
                    _ => plates.get(i).copied().unwrap_or(0),
                })
                .collect();
            asked += parcels.len();
            assert_eq!(plates, model::fill(&stays, &chosen));
        }
    }
    assert!(asked > 50_000);
}

#[test]
fn plates_hold_the_lists_of_the_model_for_verus() {
    let mut dice = Dice(11);
    for _ in 0..30 {
        let count = 1 + dice.below(9);
        let mut side = || 20.0 + dice.below(120) as f64;
        let sizes: Vec<(f64, f64)> = (0..count).map(|_| (side(), side())).collect();
        let pieces = blocks(&sizes);
        let plates = fresh(&pieces);
        let mut spots = vec![0; pieces.len()];
        for laid in plates.iter().flatten() {
            assert_eq!(spots[laid.piece], 0, "a part is on one plate");
            spots[laid.piece] = laid.spot.plate;
        }
        let lists: Vec<Vec<usize>> = plates
            .iter()
            .map(|p| p.iter().map(|l| l.piece).collect())
            .collect();
        assert_eq!(lists, model::spread(&spots, lists.len()));
    }
}

/// A list of parts, where few names and plates make many lists fit together
fn any_order(length: usize, dice: &mut Dice) -> Vec<model::Known> {
    (0..length)
        .map(|i| model::Known {
            id: (i + dice.below(12) / 11) as u64,
            plate: 1 + i / 3,
            spot: dice.below(1000) as u64,
        })
        .collect()
}

#[test]
fn orders_follow_each_other_as_in_the_model_for_verus() {
    let real = |all: &[model::Known]| Order {
        parts: all
            .iter()
            .map(|k| Known {
                id: format!("part-{}", k.id),
                plate: k.plate,
                spot: Some(Spot {
                    to: v2(k.spot as f64, 0.0),
                    plate: k.plate,
                    turn: Turn::None,
                }),
            })
            .collect(),
        ..Order::default()
    };
    let mut dice = Dice(13);
    let mut kept = 0;
    for round in 0..5000 {
        let before = any_order(round % 7, &mut dice);
        let now = any_order(dice.below(8), &mut dice);
        let found = real(&before).followed_by(real(&now), Path::new("parts"));
        let wanted = model::followed_by(&before, &now);
        kept += usize::from(wanted.is_some());
        assert_eq!(found.ok(), wanted.map(|all| real(&all)));
    }
    assert!((1000..4000).contains(&kept), "{kept} orders went together");
}

#[test]
fn a_place_has_no_rounding_errors_and_no_zero_below_zero() {
    let known = Known {
        id: "a".into(),
        plate: 2,
        spot: Some(Spot {
            plate: 2,
            turn: Turn::Quarter,
            to: v2(-1e-12, 0.1 + 0.2),
        }),
    };
    let place = known.place();
    let [x, y] = place.spot.unwrap().map(|x| x.in_mm().to_bits());
    assert_eq!([x, y], [0.0_f64, 0.3].map(f64::to_bits));
    assert!(place.is_turned);
}
