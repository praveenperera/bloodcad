/// Measuring shapes
#pragma once
#include "abi.h"

/// Measures solids and closed shells, and refuses open shells and loose faces
BC_API bc_status bc_volume(bc_session *, bc_shape, double *out);
/// Measures the smallest gap between two shapes
BC_API bc_status bc_distance(bc_session *, bc_shape a, bc_shape b, double *out);
/// Writes low x y z and high x y z
BC_API bc_status bc_bounds(bc_session *, bc_shape, double *out, size_t out_doubles);
