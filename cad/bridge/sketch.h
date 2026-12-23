/// Drawing flat profiles in space
#pragma once
#include "abi.h"

/// Doubles per curve in bc_outline: kind (0 line, 1 ellipse arc), start x y, end x y, center x y,
/// major axis x y, signed minor radius (negative turns clockwise), start angle, sweep
enum { BC_CURVE_DOUBLES = 12 };

/// Joins curves into one closed wire on a plane given as origin, x direction and normal
BC_API bc_status bc_outline(bc_session *, const double *curves, size_t curve_doubles, const double *plane, size_t plane_doubles, bc_shape *out);
