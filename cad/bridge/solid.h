/// Making solids from flat outlines, and combining solids
#pragma once
#include "abi.h"

/// Makes a flat face inside a closed flat wire
BC_API bc_status bc_face(bc_session *, bc_shape outline, bc_shape *out);
/// Makes a solid through closed wires
BC_API bc_status bc_loft(bc_session *, const bc_shape *wires, size_t count, int32_t ruled, bc_shape *out);
/// Moves the face inside a flat wire along a vector to sweep a solid
BC_API bc_status bc_extrude(bc_session *, bc_shape outline, double x, double y, double z, bc_shape *out);

enum { BC_FUSE = 0, BC_CUT = 1, BC_COMMON = 2 };
/// Returns any number of solids
BC_API bc_status bc_boolean(bc_session *, int32_t operation, bc_shape a, bc_shape b, bc_shape *out);
/// Puts shapes into one compound and shares their geometry
BC_API bc_status bc_compound(bc_session *, const bc_shape *parts, size_t count, int32_t kind, bc_shape *out);
