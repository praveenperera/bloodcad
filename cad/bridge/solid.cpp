#include "solid.h"

#include "internal.h"

#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepOffsetAPI_ThruSections.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopTools_ListOfShape.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Vec.hxx>

namespace {

TopoDS_Face face_inside(const TopoDS_Wire& outline) {
    BRepBuilderAPI_MakeFace face(outline, true);
    if (!face.IsDone()) refuse(BC_NOT_FLAT, "the outline is not flat");
    return face.Face();
}

// Open CASCADE gives wrong results when the parts of one operand overlap, but separate operands may
TopTools_ListOfShape operands(const TopoDS_Shape& shape) {
    TopTools_IndexedMapOfShape solids;
    TopExp::MapShapes(shape, TopAbs_SOLID, solids);
    TopTools_ListOfShape list;
    // the operation refuses an empty list, but not an empty compound
    if (solids.Extent() < 2) list.Append(shape);
    else for (int i = 1; i <= solids.Extent(); i++) list.Append(solids(i));
    return list;
}

} // namespace

bc_status bc_face(bc_session* s, bc_shape outline, bc_shape* out) {
    return guard(s, [&] { *out = s->keep(face_inside(s->wire(outline)), BC_PLANAR_FACE); });
}

bc_status bc_loft(bc_session* s, const bc_shape* wires, size_t count, int32_t ruled, bc_shape* out) {
    return guard(s, [&] {
        if (count < 2) refuse(BC_BAD_INPUT, "a loft needs at least two sections");
        BRepOffsetAPI_ThruSections maker(true, ruled != 0);
        for (size_t i = 0; i < count; i++) maker.AddWire(s->wire(wires[i]));
        maker.Build();
        if (!maker.IsDone()) refuse(BC_FAILED, "the loft failed");
        *out = s->keep(maker.Shape(), BC_SOLID);
    });
}

bc_status bc_extrude(bc_session* s, bc_shape outline, double x, double y, double z, bc_shape* out) {
    return guard(s, [&] {
        finite({x, y, z});
        const gp_Vec by(x, y, z);
        if (by.Magnitude() <= Precision::Confusion()) refuse(BC_BAD_INPUT, "an extrusion needs a length");
        *out = s->keep(BRepPrimAPI_MakePrism(face_inside(s->wire(outline)), by).Shape(), BC_SOLID);
    });
}

bc_status bc_boolean(bc_session* s, int32_t operation, bc_shape a, bc_shape b, bc_shape* out) {
    return guard(s, [&] {
        BRepAlgoAPI_Fuse fuse;
        BRepAlgoAPI_Cut cut;
        BRepAlgoAPI_Common common;
        BRepAlgoAPI_BooleanOperation* const choices[] = {&fuse, &cut, &common};
        if (operation < BC_FUSE || operation > BC_COMMON) refuse(BC_INTERNAL, "unknown boolean operation");
        BRepAlgoAPI_BooleanOperation& op = *choices[operation];
        op.SetArguments(operands(s->any(a)));
        op.SetTools(operands(s->any(b)));
        op.SetUseOBB(true);
        op.Build();
        if (!op.IsDone() || op.HasErrors()) refuse(BC_FAILED, "the boolean operation failed");
        *out = s->keep(op.Shape(), BC_SOLIDS);
    });
}

bc_status bc_compound(bc_session* s, const bc_shape* parts, size_t count, int32_t kind, bc_shape* out) {
    return guard(s, [&] {
        TopoDS_Compound whole;
        BRep_Builder builder;
        builder.MakeCompound(whole);
        for (size_t i = 0; i < count; i++) builder.Add(whole, s->any(parts[i]));
        *out = s->keep(whole, static_cast<bc_kind>(kind));
    });
}
