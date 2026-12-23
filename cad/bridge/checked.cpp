#include "checked.h"

#include "internal.h"

#include <BRepBuilderAPI_FindPlane.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Tool.hxx>
#include <GeomLib_IsPlanarSurface.hxx>
#include <Precision.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Iterator.hxx>

#include <string>

namespace {

bc_kind kind_of(const TopoDS_Shape& shape) {
    switch (shape.ShapeType()) {
    case TopAbs_VERTEX: return BC_VERTEX;
    case TopAbs_EDGE: return BC_EDGE;
    case TopAbs_WIRE: return BC_WIRE;
    case TopAbs_FACE: return BC_FACE;
    case TopAbs_SHELL: return BC_SHELL;
    case TopAbs_SOLID: return BC_SOLID;
    case TopAbs_COMPSOLID: return BC_COMPSOLID;
    case TopAbs_COMPOUND: return BC_COMPOUND;
    case TopAbs_SHAPE: break;
    }
    refuse(BC_INTERNAL, "a shape has no kind");
}

const char* name(bc_kind kind) {
    constexpr const char* names[] = {"shape", "vertex", "edge", "wire", "face", "shell", "solid", "compsolid", "compound"};
    return names[kind];
}

void require_plain(const TopoDS_Shape& shape, bc_kind kind) {
    if (const bc_kind found = kind_of(shape); found != kind)
        refuse(BC_WRONG_KIND, std::string("expected a ") + name(kind) + ", found a " + name(found));
}

void require_valid(const TopoDS_Shape& shape, const char* what) {
    if (!BRepCheck_Analyzer(shape).IsValid()) refuse(BC_NOT_VALID, std::string("the ") + what + " is not valid");
}

void require_closed(const TopoDS_Wire& wire) {
    // two separate loops also have no free end, so walk the wire and count
    int walked = 0;
    for (BRepTools_WireExplorer edges(wire); edges.More(); edges.Next()) walked++;
    if (walked == 0 || !BRep_Tool::IsClosed(wire) || walked != wire.NbChildren())
        refuse(BC_NOT_CLOSED, "the wire is not one closed loop");
}

void require_flat(const TopoDS_Face& face) {
    const Handle(Geom_Surface) surface = BRep_Tool::Surface(face);
    if (surface.IsNull() || !GeomLib_IsPlanarSurface(surface, Precision::Confusion()).IsPlanar())
        refuse(BC_NOT_FLAT, "the face is not flat");
}

void require_watertight(const TopoDS_Shell& shell) {
    TopTools_IndexedMapOfShape edges;
    std::vector<int> forward, backward;
    for (TopExp_Explorer uses(shell, TopAbs_EDGE); uses.More(); uses.Next()) {
        const TopoDS_Edge& edge = TopoDS::Edge(uses.Current());
        const bool forwards = edge.Orientation() == TopAbs_FORWARD;
        // an edge inside a face is no border
        if (BRep_Tool::Degenerated(edge) || (!forwards && edge.Orientation() != TopAbs_REVERSED)) continue;
        const size_t i = edges.Add(edge) - 1;
        forward.resize(edges.Extent());
        backward.resize(edges.Extent());
        (forwards ? forward : backward)[i]++;
    }
    if (!TopExp_Explorer(shell, TopAbs_FACE).More()) refuse(BC_EMPTY, "the shell has no faces");
    // both faces at an edge run along it in opposite directions when their normals agree
    for (size_t i = 0; i < forward.size(); i++)
        if (forward[i] != 1 || backward[i] != 1) refuse(BC_NOT_CLOSED, "the shell is not watertight");
}

void require_only_solids(const TopoDS_Shape& shape) {
    if (shape.ShapeType() == TopAbs_SOLID) return;
    if (shape.ShapeType() > TopAbs_SOLID) refuse(BC_WRONG_KIND, std::string("expected only solids, found a ") + name(kind_of(shape)));
    for (TopoDS_Iterator parts(shape); parts.More(); parts.Next()) require_only_solids(parts.Value());
}

} // namespace

void require(const TopoDS_Shape& shape, bc_kind kind) {
    switch (kind) {
    case BC_ANY: return;
    case BC_VERTEX:
    case BC_EDGE:
    case BC_WIRE:
    case BC_FACE:
    case BC_SHELL:
    case BC_SOLID:
    case BC_COMPSOLID:
    case BC_COMPOUND: return require_plain(shape, kind);
    case BC_SOLIDS: return require_only_solids(shape);
    case BC_CLOSED_WIRE:
        require_plain(shape, BC_WIRE);
        return require_closed(TopoDS::Wire(shape));
    case BC_OUTLINE:
        require(shape, BC_CLOSED_WIRE);
        if (!BRepBuilderAPI_FindPlane(shape).Found()) refuse(BC_NOT_FLAT, "the wire is not flat");
        return;
    case BC_ORIENTED_FACE:
        require_plain(shape, BC_FACE);
        return require_valid(shape, "face");
    case BC_PLANAR_FACE:
        require(shape, BC_ORIENTED_FACE);
        return require_flat(TopoDS::Face(shape));
    case BC_MANIFOLD_SHELL:
        require_plain(shape, BC_SHELL);
        require_valid(shape, "shell");
        return require_watertight(TopoDS::Shell(shape));
    case BC_VALID_SOLID:
        require_plain(shape, BC_SOLID);
        if (!TopExp_Explorer(shape, TopAbs_FACE).More()) refuse(BC_EMPTY, "the solid has no faces");
        return require_valid(shape, "solid");
    }
    refuse(BC_INTERNAL, "unknown kind of shape");
}

bc_status bc_kind_of(bc_session* s, bc_shape shape, int32_t* out) {
    return guard(s, [&] { *out = kind_of(s->any(shape)); });
}

bc_status bc_narrow(bc_session* s, bc_shape shape, int32_t kind, bc_shape* out) {
    return guard(s, [&] { *out = s->keep(s->any(shape), static_cast<bc_kind>(kind)); });
}

bc_status bc_single(bc_session* s, bc_shape shape, bc_shape* out) {
    return guard(s, [&] {
        TopTools_IndexedMapOfShape solids;
        TopExp::MapShapes(s->any(shape), TopAbs_SOLID, solids);
        if (solids.Extent() != 1) refuse(BC_NOT_SINGLE, "expected one solid, found " + std::to_string(solids.Extent()));
        *out = s->keep(solids(1), BC_SOLID);
    });
}

bc_status bc_is_valid(bc_session* s, bc_shape shape, int32_t* out) {
    return guard(s, [&] { *out = BRepCheck_Analyzer(s->any(shape)).IsValid(); });
}
