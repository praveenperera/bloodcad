/// Proving what a shape is, for the kinds in bc_kind
#pragma once
#include "abi.h"

/// Finds the plain kind of a shape, from BC_VERTEX to BC_COMPOUND
BC_API bc_status bc_kind_of(bc_session *, bc_shape, int32_t *out);
/// Gives the shape a new handle once it is proven to be of a kind
BC_API bc_status bc_narrow(bc_session *, bc_shape, int32_t kind, bc_shape *out);
/// Takes the solid out of a shape that has exactly one
BC_API bc_status bc_single(bc_session *, bc_shape, bc_shape *out);
/// Runs the kernel's check of topology and geometry
BC_API bc_status bc_is_valid(bc_session *, bc_shape, int32_t *out);
