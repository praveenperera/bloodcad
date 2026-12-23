/// Shared C types of the bridge. Every area header includes this file
///
/// A call returns BC_OK or the reason it failed as another bc_status, and bc_last_error
/// then holds the details. Use a session from one thread at a time.
#pragma once
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
#define BC_API extern "C" __attribute__((visibility("default")))
#else
#define BC_API
#endif

/// Owns shapes and the arrays that the last call returned
typedef struct bc_session bc_session;
/// Names a shape of one session. A freed handle is never used again
typedef uint64_t bc_shape;

/// Why a call failed. `error.blood` reads the same numbers
typedef enum bc_status {
    BC_OK = 0,
    BC_BAD_INPUT = 1,
    BC_WRONG_KIND = 2,
    BC_EMPTY = 3,
    BC_NOT_CLOSED = 4,
    BC_NOT_FLAT = 5,
    BC_NOT_VALID = 6,
    BC_NOT_SINGLE = 7,
    BC_NOT_FOUND = 8,
    BC_FOREIGN = 9,
    BC_RELEASED = 10,
    BC_FAILED = 11,
    BC_UNSUPPORTED = 12,
    BC_BAD_FILE = 13,
    BC_INTERNAL = 14,
} bc_status;

/// What a shape is known to be. `shape.blood` gives each one a type
typedef enum bc_kind {
    BC_ANY = 0,
    BC_VERTEX = 1,
    BC_EDGE = 2,
    BC_WIRE = 3,
    BC_FACE = 4,
    BC_SHELL = 5,
    BC_SOLID = 6,
    BC_COMPSOLID = 7,
    BC_COMPOUND = 8,
    BC_SOLIDS = 9,
    BC_CLOSED_WIRE = 10,
    BC_OUTLINE = 11,
    BC_ORIENTED_FACE = 12,
    BC_PLANAR_FACE = 13,
    BC_MANIFOLD_SHELL = 14,
    BC_VALID_SOLID = 15,
} bc_kind;
