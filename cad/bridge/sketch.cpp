#include "sketch.h"

#include "internal.h"

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Ellipse.hxx>
#include <TopoDS.hxx>

#include <algorithm>
#include <cmath>

namespace {

TopoDS_Edge edge(const double* c, const gp_Ax3& plane, const TopoDS_Vertex& from, const TopoDS_Vertex& to) {
    const auto point = [&](double x, double y) {
        return plane.Location().Translated(gp_Vec(plane.XDirection()) * x + gp_Vec(plane.YDirection()) * y);
    };
    if (c[0] == 0) {
        BRepBuilderAPI_MakeEdge line(from, to);
        if (!line.IsDone()) refuse(BC_BAD_INPUT, "a line needs two different points");
        return line.Edge();
    }
    const gp_Vec major = gp_Vec(plane.XDirection()) * c[7] + gp_Vec(plane.YDirection()) * c[8];
    // a clockwise parameter is a counterclockwise one seen from behind the plane
    const gp_Dir normal = c[9] < 0 ? plane.Direction().Reversed() : plane.Direction();
    const gp_Ax2 axes(point(c[5], c[6]), normal, gp_Dir(major));
    const double long_radius = major.Magnitude();
    const double short_radius = std::min(std::abs(c[9]), long_radius);
    const double start = c[10], sweep = c[11];
    const bool backward = sweep < 0;
    const double low = backward ? start + sweep : start;
    const double high = backward ? start : start + sweep;
    const TopoDS_Vertex& first = backward ? to : from;
    const TopoDS_Vertex& last = backward ? from : to;
    Handle(Geom_Curve) curve;
    if (long_radius - short_radius < 1e-9) curve = new Geom_Circle(axes, long_radius);
    else curve = new Geom_Ellipse(axes, long_radius, short_radius);
    BRepBuilderAPI_MakeEdge made(curve, first, last, low, high);
    if (!made.IsDone()) refuse(BC_BAD_INPUT, "an arc does not meet its end points");
    return backward ? TopoDS::Edge(made.Edge().Reversed()) : made.Edge();
}

} // namespace

bc_status bc_outline(bc_session* s, const double* curves, size_t doubles, const double* p, size_t plane_doubles, bc_shape* out) {
    return guard(s, [&] {
        if (doubles == 0 || doubles % BC_CURVE_DOUBLES != 0) refuse(BC_INTERNAL, "malformed curves");
        finite(curves, doubles);
        const gp_Ax3 plane = read_plane(p, plane_doubles);
        const size_t count = doubles / BC_CURVE_DOUBLES;
        std::vector<TopoDS_Vertex> corners;
        for (size_t i = 0; i < count; i++) {
            const double* c = curves + i * BC_CURVE_DOUBLES;
            const double* next = curves + (i + 1) % count * BC_CURVE_DOUBLES;
            if (std::hypot(c[3] - next[1], c[4] - next[2]) > 1e-7) refuse(BC_NOT_CLOSED, "the profile is not closed");
            corners.push_back(BRepBuilderAPI_MakeVertex(
                plane.Location().Translated(gp_Vec(plane.XDirection()) * c[1] + gp_Vec(plane.YDirection()) * c[2])));
        }
        BRepBuilderAPI_MakeWire maker;
        for (size_t i = 0; i < count; i++) {
            maker.Add(edge(curves + i * BC_CURVE_DOUBLES, plane, corners[i], corners[(i + 1) % count]));
            if (!maker.IsDone()) refuse(BC_BAD_INPUT, "the curves do not join into a wire");
        }
        *out = s->keep(maker.Wire(), BC_OUTLINE);
    });
}
