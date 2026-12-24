//! Proofs that Kani checks about the numbers in the binary part of a GLB file

use super::{Accessor, BufferView, Extensions, IndexRows, Object, PlaceRows, Run, Whole};
use crate::text::MOST_BYTES;

fn any_whole() -> Whole {
    Whole(kani::any())
}

fn any_wish() -> Option<Whole> {
    kani::any::<bool>().then(any_whole)
}

/// The rows of any view and any accessor of a file whose binary part has `length` bytes, as far as
/// they are not refused
fn any_run(length: usize) -> Option<Run> {
    let view = BufferView {
        buffer: any_whole(),
        byte_offset: any_wish(),
        byte_length: any_wish(),
        byte_stride: any_wish(),
        extensions: Object(Extensions::default()),
    };
    let view = view.checked(&[(length, true)], &[0])?;
    let accessor = Accessor {
        buffer_view: Some(Whole(0)),
        byte_offset: any_wish(),
        component_type: any_wish(),
        count: any_wish(),
        width: Some(if kani::any() { "SCALAR" } else { "VEC3" }.into()),
        normalized: kani::any(),
        sparse: None,
    };
    accessor.checked(&[view])
}

/// Every number that a scene may ask for lies in the binary part, whatever the text says about it
#[kani::proof]
#[kani::unwind(8)]
fn rows_end_before_their_buffer_does() {
    let length: usize = kani::any();
    kani::assume(length <= MOST_BYTES);
    let (rows, width) = match any_run(length) {
        Some(Run::Numbers(rows)) => (rows, 1),
        Some(Run::Places(rows)) => (rows, 3),
        _ => return,
    };
    // the last row is the farthest, as all of them are a stride apart
    let last = rows.start + (rows.count - 1) * rows.stride;
    let row = width * rows.kind.bytes();
    assert!(last + row <= length);
    assert!(rows.count <= length);
    kani::cover!(last + row == length && rows.count > 1000 && width == 3);
}

/// Bytes of a small binary part
const N: usize = 14;

/// The same with the bytes read
#[kani::proof]
#[kani::unwind(8)]
fn no_row_is_read_from_outside_of_the_file() {
    let body: [u8; N] = kani::any();
    let row: usize = kani::any();
    match any_run(N) {
        Some(Run::Places(rows)) if row < rows.count => {
            if let Some(places) = PlaceRows::new(rows) {
                let p = places.place(&body, row);
                kani::cover!(p.x.is_nan());
                kani::cover!(row == 3);
            }
        }
        Some(Run::Numbers(rows)) if row < rows.count => {
            if let Some(numbers) = IndexRows::new(rows) {
                let found = numbers.index(&body, row);
                kani::cover!(found.is_none());
                kani::cover!(found == Some(7) && row > 3);
            }
        }
        _ => {}
    }
}
