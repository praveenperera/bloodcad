/// Walking the parts of a shape and comparing shapes
#pragma once
#include "abi.h"

/// Returns the distinct parts of one plain kind as an array of shapes, in the order of the shape
BC_API bc_status bc_parts(bc_session *, bc_shape, int32_t kind);
/// Counts the distinct parts of one plain kind
BC_API bc_status bc_count_parts(bc_session *, bc_shape, int32_t kind, uint64_t *out);
/// 0 forward, 1 reversed, 2 internal, 3 external
BC_API bc_status bc_orientation(bc_session *, bc_shape, int32_t *out);
/// Tells whether two handles name one part in one place, and one orientation when `oriented` is not 0
BC_API bc_status bc_same(bc_session *, bc_shape a, bc_shape b, int32_t oriented, int32_t *out);
/// Hashes a part and its place, so shapes that are the same have one hash. It changes between runs
BC_API bc_status bc_hash(bc_session *, bc_shape, uint64_t *out);
