/// C ABI over the parts of Open CASCADE that a modeling library needs
///
/// Every call returns 0 on success and -1 on failure, and bc_last_error then holds the reason.
/// A session owns every shape made in it. Shape handles stay valid until bc_close, and a
/// handle from another session is refused. Use a session from one thread at a time.
#pragma once
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#pragma GCC visibility push(default)
#endif

typedef struct bc_session bc_session;
typedef uint64_t bc_shape;

enum { BC_FUSE = 0, BC_CUT = 1, BC_COMMON = 2 };

/// Doubles per curve in bc_wire: kind (0 line, 1 ellipse arc), start x y, end x y, center x y,
/// major axis x y, signed minor radius (negative turns clockwise), start angle, sweep
enum { BC_CURVE_DOUBLES = 12 };

/// Copies the last error of this thread, without a terminator, and returns its full length
size_t bc_last_error(uint8_t *text, size_t capacity);
/// Names the Open CASCADE version in use, with the same contract as bc_last_error
size_t bc_kernel_version(uint8_t *text, size_t capacity);

int32_t bc_open(bc_session **session);
void bc_close(bc_session *session);

/// Joins curves into one closed wire on a plane given as origin, x direction and normal
int32_t bc_wire(bc_session *, const double *curves, size_t curve_doubles, const double *plane, size_t plane_doubles, bc_shape *out);
int32_t bc_loft(bc_session *, const bc_shape *wires, size_t count, int32_t ruled, bc_shape *out);
int32_t bc_extrude(bc_session *, bc_shape wire, double x, double y, double z, bc_shape *out);
/// Makes a box from the origin to x, y, z
int32_t bc_box(bc_session *, double x, double y, double z, bc_shape *out);
int32_t bc_boolean(bc_session *, int32_t operation, bc_shape a, bc_shape b, bc_shape *out);
/// Places a shape with a rigid 3 by 4 row-major matrix and shares its geometry
int32_t bc_place(bc_session *, bc_shape, const double *matrix, size_t matrix_doubles, bc_shape *out);
int32_t bc_compound(bc_session *, const bc_shape *parts, size_t count, bc_shape *out);

int32_t bc_is_valid(bc_session *, bc_shape, int32_t *out);
int32_t bc_solid_count(bc_session *, bc_shape, uint64_t *out);
int32_t bc_volume(bc_session *, bc_shape, double *out);
int32_t bc_distance(bc_session *, bc_shape a, bc_shape b, double *out);
/// Writes low x y z and high x y z
int32_t bc_bounds(bc_session *, bc_shape, double *out, size_t out_doubles);

/// Meshes a shape and stores nine floats per triangle, wound outward, as the session's output
int32_t bc_mesh(bc_session *, bc_shape, double tolerance, double angle, uint64_t *float_count);
/// Copies the stored mesh, whose length must match, and frees it
int32_t bc_take_mesh(bc_session *, float *out, size_t count);
/// Encodes a shape as STEP AP214 in millimeters and stores the text as the session's output
int32_t bc_step(bc_session *, bc_shape, uint64_t *byte_count);
/// Copies the stored text, whose length must match, and frees it
int32_t bc_take_step(bc_session *, uint8_t *out, size_t count);

#ifdef __cplusplus
#pragma GCC visibility pop
}
#endif
