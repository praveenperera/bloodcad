/// Turning shapes into triangles
#pragma once
#include "abi.h"

/// Meshes every face. Returns numbers for the positions and then the outward unit normals of the
/// vertices, and indices for the three corners of each triangle and then the triangle count of each face
BC_API bc_status bc_mesh(bc_session *, bc_shape, double tolerance, double angle);
