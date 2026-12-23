/// Moving, reshaping and copying shapes
#pragma once
#include "abi.h"

/// Places a shape with a rigid 3 by 4 row-major matrix and shares its geometry
BC_API bc_status bc_place(bc_session *, bc_shape, const double *matrix, size_t matrix_doubles, bc_shape *out);
/// Applies any 3 by 4 row-major matrix that can be undone, and proves again that the result is of a kind
BC_API bc_status bc_transform(bc_session *, bc_shape, const double *matrix, size_t matrix_doubles, int32_t kind, bc_shape *out);
/// Copies a shape and its geometry
BC_API bc_status bc_copy(bc_session *, bc_shape, bc_shape *out);
