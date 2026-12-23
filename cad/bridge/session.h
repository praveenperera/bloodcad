/// Opening a session, freeing its shapes and reading returned arrays
#pragma once
#include "abi.h"

/// Copies the last error of this thread, without a terminator, and returns its full length
BC_API size_t bc_last_error(uint8_t *text, size_t capacity);
/// Names the Open CASCADE version in use, with the same contract as bc_last_error
BC_API size_t bc_kernel_version(uint8_t *text, size_t capacity);

BC_API bc_status bc_open(bc_session **session);
BC_API void bc_close(bc_session *session);

BC_API bc_status bc_release(bc_session *, bc_shape);
/// Marks the start of a group of shapes for bc_release_since
BC_API bc_status bc_mark(bc_session *, bc_shape *mark);
/// Frees every shape made since a mark, except the kept ones
BC_API bc_status bc_release_since(bc_session *, bc_shape mark, const bc_shape *kept, size_t count);
/// Counts the shapes that the session holds
BC_API bc_status bc_live_shapes(bc_session *, uint64_t *out);

/// Each pair reads the next returned array: its length, then a copy that also frees it
BC_API bc_status bc_numbers_length(bc_session *, uint64_t *out);
BC_API bc_status bc_take_numbers(bc_session *, double *out, size_t count);
BC_API bc_status bc_indices_length(bc_session *, uint64_t *out);
BC_API bc_status bc_take_indices(bc_session *, uint32_t *out, size_t count);
BC_API bc_status bc_bytes_length(bc_session *, uint64_t *out);
BC_API bc_status bc_take_bytes(bc_session *, uint8_t *out, size_t count);
BC_API bc_status bc_shapes_length(bc_session *, uint64_t *out);
BC_API bc_status bc_take_shapes(bc_session *, bc_shape *out, size_t count);
