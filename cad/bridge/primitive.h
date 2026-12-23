/// Ready-made solids and points. An axis is a point and a direction, and a turn is in radians
#pragma once
#include "abi.h"

BC_API bc_status bc_vertex(bc_session *, double x, double y, double z, bc_shape *out);
/// Makes a box from the origin to x, y, z
BC_API bc_status bc_box(bc_session *, double x, double y, double z, bc_shape *out);
/// Makes a cylinder when both radii are equal, a cone when one is zero, and a frustum otherwise
BC_API bc_status bc_cone(bc_session *, const double *axis, size_t axis_doubles, double bottom, double top, double height, double turn, bc_shape *out);
BC_API bc_status bc_sphere(bc_session *, const double *axis, size_t axis_doubles, double radius, double turn, bc_shape *out);
BC_API bc_status bc_torus(bc_session *, const double *axis, size_t axis_doubles, double major, double minor, double turn, bc_shape *out);
/// Makes an ellipsoid around a center with half of its length along each world axis
BC_API bc_status bc_ellipsoid(bc_session *, const double *center, size_t center_doubles, double x, double y, double z, bc_shape *out);
