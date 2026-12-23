#include "primitive.h"

#include "internal.h"

#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCone.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <Precision.hxx>
#include <gp_GTrsf.hxx>

#include <algorithm>
#include <cmath>

bc_status bc_vertex(bc_session* s, double x, double y, double z, bc_shape* out) {
    return guard(s, [&] {
        finite({x, y, z});
        *out = s->keep(BRepBuilderAPI_MakeVertex(gp_Pnt(x, y, z)).Vertex(), BC_VERTEX);
    });
}

bc_status bc_box(bc_session* s, double x, double y, double z, bc_shape* out) {
    return guard(s, [&] {
        length(x, "the x size");
        length(y, "the y size");
        length(z, "the z size");
        *out = s->keep(BRepPrimAPI_MakeBox(x, y, z).Solid(), BC_VALID_SOLID);
    });
}

bc_status bc_cone(bc_session* s, const double* axis, size_t axis_doubles, double bottom, double top, double height, double turn, bc_shape* out) {
    return guard(s, [&] {
        const gp_Ax2 at = read_axis(axis, axis_doubles);
        finite({bottom, top, turn});
        length(height, "the height");
        if (bottom < 0 || top < 0 || bottom + top <= 0) refuse(BC_BAD_INPUT, "a cone needs one radius above zero and none below");
        if (std::max(bottom, top) <= Precision::Confusion()) refuse(BC_BAD_INPUT, "the radii of a cone must be longer than 1e-7 mm");
        // Open CASCADE refuses a cone whose radii are this close, and a cylinder is the same within its precision
        const TopoDS_Shape made = std::abs(bottom - top) <= Precision::Confusion()
                                      ? BRepPrimAPI_MakeCylinder(at, bottom, height, turn).Shape()
                                      : BRepPrimAPI_MakeCone(at, bottom, top, height, turn).Shape();
        *out = s->keep(made, BC_VALID_SOLID);
    });
}

bc_status bc_sphere(bc_session* s, const double* axis, size_t axis_doubles, double radius, double turn, bc_shape* out) {
    return guard(s, [&] {
        const gp_Ax2 at = read_axis(axis, axis_doubles);
        length(radius, "the radius");
        *out = s->keep(BRepPrimAPI_MakeSphere(at, radius, turn).Shape(), BC_VALID_SOLID);
    });
}

bc_status bc_torus(bc_session* s, const double* axis, size_t axis_doubles, double major, double minor, double turn, bc_shape* out) {
    return guard(s, [&] {
        const gp_Ax2 at = read_axis(axis, axis_doubles);
        length(major, "the ring radius");
        length(minor, "the tube radius");
        if (minor >= major) refuse(BC_BAD_INPUT, "the tube of a torus must be thinner than its ring");
        *out = s->keep(BRepPrimAPI_MakeTorus(at, major, minor, turn).Shape(), BC_VALID_SOLID);
    });
}

bc_status bc_ellipsoid(bc_session* s, const double* center, size_t center_doubles, double x, double y, double z, bc_shape* out) {
    return guard(s, [&] {
        if (center_doubles != 3) refuse(BC_INTERNAL, "a center needs three numbers");
        finite(center, center_doubles);
        length(x, "the x radius");
        length(y, "the y radius");
        length(z, "the z radius");
        const gp_GTrsf stretch(gp_Mat(x, 0, 0, 0, y, 0, 0, 0, z), gp_XYZ(center[0], center[1], center[2]));
        const TopoDS_Shape unit = BRepPrimAPI_MakeSphere(1.0).Shape();
        *out = s->keep(BRepBuilderAPI_GTransform(unit, stretch, true).Shape(), BC_VALID_SOLID);
    });
}
