#include "transform.h"

#include "internal.h"

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_GTransform.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <gp_GTrsf.hxx>
#include <gp_Trsf.hxx>

#include <cmath>

namespace {

void read(const double* m, size_t doubles) {
    if (doubles != 12) refuse(BC_INTERNAL, "a matrix needs 12 numbers");
    finite(m, doubles);
}

gp_Trsf similarity(const double* m) {
    gp_Trsf move;
    move.SetValues(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11]);
    return move;
}

// a turn, mirror or even scale keeps planes and circles exact, and anything else turns them into splines.
// `similarity` drops any stretch or shear, so the tolerance only covers the rounding of many turns in a row
bool keeps_angles(const double* m) {
    const auto dot = [&](int a, int b) { return m[a] * m[b] + m[a + 4] * m[b + 4] + m[a + 8] * m[b + 8]; };
    const double size = (dot(0, 0) + dot(1, 1) + dot(2, 2)) / 3;
    const double tolerance = 1e-12 * size;
    return std::abs(dot(0, 1)) <= tolerance && std::abs(dot(0, 2)) <= tolerance && std::abs(dot(1, 2)) <= tolerance &&
           std::abs(dot(0, 0) - size) <= tolerance && std::abs(dot(1, 1) - size) <= tolerance;
}

} // namespace

bc_status bc_place(bc_session* s, bc_shape shape, const double* m, size_t doubles, bc_shape* out) {
    return guard(s, [&] {
        read(m, doubles);
        const gp_Trsf move = similarity(m);
        // a scale would copy the geometry and break the shared parts in an assembly
        if (std::abs(move.ScaleFactor() - 1) > 1e-9) refuse(BC_BAD_INPUT, "a placement must be rigid");
        *out = s->keep(s->any(shape).Moved(TopLoc_Location(move)), BC_ANY);
    });
}

bc_status bc_transform(bc_session* s, bc_shape shape, const double* m, size_t doubles, int32_t kind, bc_shape* out) {
    return guard(s, [&] {
        read(m, doubles);
        const TopoDS_Shape& from = s->any(shape);
        TopoDS_Shape made;
        if (keeps_angles(m)) {
            made = BRepBuilderAPI_Transform(from, similarity(m), false).Shape();
        } else {
            const gp_GTrsf stretch(gp_Mat(m[0], m[1], m[2], m[4], m[5], m[6], m[8], m[9], m[10]), gp_XYZ(m[3], m[7], m[11]));
            made = BRepBuilderAPI_GTransform(from, stretch, false).Shape();
        }
        *out = s->keep(made, static_cast<bc_kind>(kind));
    });
}

bc_status bc_copy(bc_session* s, bc_shape shape, bc_shape* out) {
    return guard(s, [&] { *out = s->keep(BRepBuilderAPI_Copy(s->any(shape)).Shape(), BC_ANY); });
}
