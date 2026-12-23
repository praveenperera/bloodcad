#include "bloodcad.h"

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Circle.hxx>
#include <Geom_Ellipse.hxx>
#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Poly_Triangulation.hxx>
#include <STEPControl_Writer.hxx>
#include <Standard_Failure.hxx>
#include <Standard_Version.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax3.hxx>
#include <gp_Trsf.hxx>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstring>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

struct bc_session {
    uint32_t serial;
    std::vector<TopoDS_Shape> shapes;
    std::vector<float> mesh;
    std::string step;
};

namespace {

thread_local std::string last_error;
std::atomic<uint32_t> next_serial{1};

[[noreturn]] void refuse(const std::string& why) { throw std::invalid_argument(why); }

// no exception may cross the C ABI
template <typename F> int32_t guard(F&& body) noexcept {
    try {
        body();
        return 0;
    } catch (const Standard_Failure& e) {
        last_error = std::string("Open CASCADE: ") + e.DynamicType()->Name() + ": " + e.GetMessageString();
    } catch (const std::exception& e) {
        last_error = e.what();
    } catch (...) {
        last_error = "unknown C++ exception";
    }
    return -1;
}

size_t copy_text(const std::string& from, uint8_t* to, size_t capacity) {
    if (const size_t n = std::min(from.size(), capacity)) std::memcpy(to, from.data(), n);
    return from.size();
}

void finite(const double* values, size_t count) {
    if (!std::all_of(values, values + count, [](double v) { return std::isfinite(v); }))
        refuse("a number is not finite");
}

// the handle keeps the session serial above the slot so a foreign handle cannot alias a shape
bc_shape keep(bc_session& s, const TopoDS_Shape& shape) {
    if (shape.IsNull()) refuse("the kernel returned an empty shape");
    s.shapes.push_back(shape);
    return (uint64_t{s.serial} << 32) | (s.shapes.size() - 1);
}

const TopoDS_Shape& get(const bc_session& s, bc_shape handle) {
    const uint64_t slot = handle & 0xffffffff;
    if (handle >> 32 != s.serial || slot >= s.shapes.size()) refuse("the shape belongs to another session");
    return s.shapes[slot];
}

const TopoDS_Wire& wire(const bc_session& s, bc_shape handle) {
    const TopoDS_Shape& shape = get(s, handle);
    if (shape.ShapeType() != TopAbs_WIRE) refuse("expected a wire");
    return TopoDS::Wire(shape);
}

TopoDS_Edge edge(const double* c, const gp_Ax3& plane, const TopoDS_Vertex& from, const TopoDS_Vertex& to) {
    const auto point = [&](double x, double y) {
        return plane.Location().Translated(gp_Vec(plane.XDirection()) * x + gp_Vec(plane.YDirection()) * y);
    };
    if (c[0] == 0) return BRepBuilderAPI_MakeEdge(from, to);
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
    if (!made.IsDone()) refuse("an arc does not meet its end points");
    return backward ? TopoDS::Edge(made.Edge().Reversed()) : made.Edge();
}

} // namespace

size_t bc_last_error(uint8_t* text, size_t capacity) { return copy_text(last_error, text, capacity); }
size_t bc_kernel_version(uint8_t* text, size_t capacity) { return copy_text(OCC_VERSION_COMPLETE, text, capacity); }

int32_t bc_open(bc_session** session) {
    return guard([&] {
        // progress notes would mix with the caller's own output
        Message::DefaultMessenger()->ChangePrinters().Clear();
        *session = new bc_session{next_serial++, {}, {}, {}};
    });
}

void bc_close(bc_session* session) { delete session; }

int32_t bc_wire(bc_session* s, const double* curves, size_t doubles, const double* p, size_t plane_doubles, bc_shape* out) {
    return guard([&] {
        if (doubles == 0 || doubles % BC_CURVE_DOUBLES != 0 || plane_doubles != 9) refuse("malformed curves or plane");
        finite(curves, doubles);
        finite(p, plane_doubles);
        const gp_Ax3 plane(gp_Pnt(p[0], p[1], p[2]), gp_Dir(p[6], p[7], p[8]), gp_Dir(p[3], p[4], p[5]));
        const size_t count = doubles / BC_CURVE_DOUBLES;
        std::vector<TopoDS_Vertex> corners;
        for (size_t i = 0; i < count; i++) {
            const double* c = curves + i * BC_CURVE_DOUBLES;
            const double* next = curves + (i + 1) % count * BC_CURVE_DOUBLES;
            if (std::hypot(c[3] - next[1], c[4] - next[2]) > 1e-7) refuse("the profile is not closed");
            corners.push_back(BRepBuilderAPI_MakeVertex(
                plane.Location().Translated(gp_Vec(plane.XDirection()) * c[1] + gp_Vec(plane.YDirection()) * c[2])));
        }
        BRepBuilderAPI_MakeWire maker;
        for (size_t i = 0; i < count; i++) {
            maker.Add(edge(curves + i * BC_CURVE_DOUBLES, plane, corners[i], corners[(i + 1) % count]));
            if (!maker.IsDone()) refuse("the curves do not join into a wire");
        }
        *out = keep(*s, maker.Wire());
    });
}

int32_t bc_loft(bc_session* s, const bc_shape* wires, size_t count, int32_t ruled, bc_shape* out) {
    return guard([&] {
        if (count < 2) refuse("a loft needs at least two sections");
        BRepOffsetAPI_ThruSections maker(true, ruled != 0);
        for (size_t i = 0; i < count; i++) maker.AddWire(wire(*s, wires[i]));
        maker.Build();
        if (!maker.IsDone()) refuse("the loft failed");
        *out = keep(*s, maker.Shape());
    });
}

int32_t bc_extrude(bc_session* s, bc_shape profile, double x, double y, double z, bc_shape* out) {
    return guard([&] {
        const double by[] = {x, y, z};
        finite(by, 3);
        BRepBuilderAPI_MakeFace face(wire(*s, profile), true);
        if (!face.IsDone()) refuse("the profile is not flat");
        *out = keep(*s, BRepPrimAPI_MakePrism(face.Face(), gp_Vec(x, y, z)).Shape());
    });
}

int32_t bc_box(bc_session* s, double x, double y, double z, bc_shape* out) {
    return guard([&] {
        const double size[] = {x, y, z};
        finite(size, 3);
        *out = keep(*s, BRepPrimAPI_MakeBox(x, y, z).Solid());
    });
}

int32_t bc_boolean(bc_session* s, int32_t operation, bc_shape a, bc_shape b, bc_shape* out) {
    return guard([&] {
        BRepAlgoAPI_Fuse fuse;
        BRepAlgoAPI_Cut cut;
        BRepAlgoAPI_Common common;
        BRepAlgoAPI_BooleanOperation* const choices[] = {&fuse, &cut, &common};
        if (operation < BC_FUSE || operation > BC_COMMON) refuse("unknown boolean operation");
        BRepAlgoAPI_BooleanOperation& op = *choices[operation];
        TopTools_ListOfShape arguments, tools;
        arguments.Append(get(*s, a));
        tools.Append(get(*s, b));
        op.SetArguments(arguments);
        op.SetTools(tools);
        op.SetUseOBB(true);
        op.Build();
        if (!op.IsDone() || op.HasErrors()) refuse("the boolean operation failed");
        *out = keep(*s, op.Shape());
    });
}

int32_t bc_place(bc_session* s, bc_shape shape, const double* m, size_t doubles, bc_shape* out) {
    return guard([&] {
        if (doubles != 12) refuse("a placement needs 12 numbers");
        finite(m, doubles);
        gp_Trsf move;
        move.SetValues(m[0], m[1], m[2], m[3], m[4], m[5], m[6], m[7], m[8], m[9], m[10], m[11]);
        // a scale would copy the geometry and break the shared parts in an assembly
        if (std::abs(move.ScaleFactor() - 1) > 1e-9) refuse("a placement must be rigid");
        *out = keep(*s, get(*s, shape).Moved(TopLoc_Location(move)));
    });
}

int32_t bc_compound(bc_session* s, const bc_shape* parts, size_t count, bc_shape* out) {
    return guard([&] {
        TopoDS_Compound whole;
        BRep_Builder builder;
        builder.MakeCompound(whole);
        for (size_t i = 0; i < count; i++) builder.Add(whole, get(*s, parts[i]));
        *out = keep(*s, whole);
    });
}

int32_t bc_is_valid(bc_session* s, bc_shape shape, int32_t* out) {
    return guard([&] { *out = BRepCheck_Analyzer(get(*s, shape)).IsValid(); });
}

int32_t bc_solid_count(bc_session* s, bc_shape shape, uint64_t* out) {
    return guard([&] {
        TopTools_IndexedMapOfShape solids;
        TopExp::MapShapes(get(*s, shape), TopAbs_SOLID, solids);
        *out = solids.Extent();
    });
}

int32_t bc_volume(bc_session* s, bc_shape shape, double* out) {
    return guard([&] {
        GProp_GProps properties;
        BRepGProp::VolumeProperties(get(*s, shape), properties);
        *out = properties.Mass();
    });
}

int32_t bc_distance(bc_session* s, bc_shape a, bc_shape b, double* out) {
    return guard([&] {
        const BRepExtrema_DistShapeShape distance(get(*s, a), get(*s, b));
        if (!distance.IsDone()) refuse("the distance could not be measured");
        *out = distance.Value();
    });
}

int32_t bc_bounds(bc_session* s, bc_shape shape, double* out, size_t doubles) {
    return guard([&] {
        if (doubles != 6) refuse("bounds need six numbers");
        Bnd_Box box;
        BRepBndLib::AddOptimal(get(*s, shape), box, false, false);
        if (box.IsVoid()) refuse("the shape is empty");
        box.Get(out[0], out[1], out[2], out[3], out[4], out[5]);
    });
}

int32_t bc_mesh(bc_session* s, bc_shape handle, double tolerance, double angle, uint64_t* float_count) {
    return guard([&] {
        if (!(tolerance > 0) || !(angle > 0)) refuse("mesh tolerances must be positive");
        const TopoDS_Shape& shape = get(*s, handle);
        BRepMesh_IncrementalMesh mesher(shape, tolerance, false, angle, false);
        s->mesh.clear();
        for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
            const TopoDS_Face& face = TopoDS::Face(faces.Current());
            TopLoc_Location location;
            const Handle(Poly_Triangulation) mesh = BRep_Tool::Triangulation(face, location);
            // a face without triangles would leave a hole in the print
            if (mesh.IsNull()) refuse("a face could not be meshed");
            const bool inward = face.Orientation() == TopAbs_REVERSED;
            for (int i = 1; i <= mesh->NbTriangles(); i++) {
                int corner[3];
                mesh->Triangle(i).Get(corner[0], corner[1], corner[2]);
                if (inward) std::swap(corner[1], corner[2]);
                for (const int index : corner) {
                    const gp_Pnt p = mesh->Node(index).Transformed(location.Transformation());
                    for (int axis = 1; axis <= 3; axis++) s->mesh.push_back(static_cast<float>(p.Coord(axis)));
                }
            }
        }
        *float_count = s->mesh.size();
    });
}

int32_t bc_take_mesh(bc_session* s, float* out, size_t count) {
    return guard([&] {
        if (count != s->mesh.size()) refuse("the mesh buffer has the wrong length");
        std::copy(s->mesh.begin(), s->mesh.end(), out);
        s->mesh = {};
    });
}

int32_t bc_step(bc_session* s, bc_shape shape, uint64_t* byte_count) {
    return guard([&] {
        STEPControl_Writer writer;
        if (writer.Transfer(get(*s, shape), STEPControl_AsIs) != IFSelect_RetDone) refuse("STEP transfer failed");
        std::ostringstream text;
        if (writer.WriteStream(text) != IFSelect_RetDone) refuse("STEP encoding failed");
        s->step = std::move(text).str();
        *byte_count = s->step.size();
    });
}

int32_t bc_take_step(bc_session* s, uint8_t* out, size_t count) {
    return guard([&] {
        if (count != s->step.size()) refuse("the STEP buffer has the wrong length");
        std::copy(s->step.begin(), s->step.end(), out);
        s->step = {};
    });
}
