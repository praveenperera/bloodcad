#include "topology.h"

#include "internal.h"

#include <TopExp.hxx>
#include <TopTools_IndexedMapOfShape.hxx>

namespace {

TopAbs_ShapeEnum plain(int32_t kind) {
    switch (kind) {
    case BC_VERTEX: return TopAbs_VERTEX;
    case BC_EDGE: return TopAbs_EDGE;
    case BC_WIRE: return TopAbs_WIRE;
    case BC_FACE: return TopAbs_FACE;
    case BC_SHELL: return TopAbs_SHELL;
    case BC_SOLID: return TopAbs_SOLID;
    }
    refuse(BC_INTERNAL, "unknown kind of part");
}

} // namespace

bc_status bc_parts(bc_session* s, bc_shape shape, int32_t kind) {
    return guard(s, [&] {
        TopTools_IndexedMapOfShape parts;
        TopExp::MapShapes(s->any(shape), plain(kind), parts);
        std::vector<bc_shape> handles;
        handles.reserve(parts.Extent());
        for (int i = 1; i <= parts.Extent(); i++) handles.push_back(s->keep(parts(i), static_cast<bc_kind>(kind)));
        s->out.shapes.push_back(std::move(handles));
    });
}

bc_status bc_count_parts(bc_session* s, bc_shape shape, int32_t kind, uint64_t* out) {
    return guard(s, [&] { *out = count_parts(s->any(shape), plain(kind)); });
}

bc_status bc_orientation(bc_session* s, bc_shape shape, int32_t* out) {
    return guard(s, [&] { *out = s->any(shape).Orientation(); });
}

bc_status bc_same(bc_session* s, bc_shape a, bc_shape b, int32_t oriented, int32_t* out) {
    return guard(s, [&] {
        const TopoDS_Shape &one = s->any(a), &other = s->any(b);
        *out = oriented != 0 ? one.IsEqual(other) : one.IsSame(other);
    });
}

bc_status bc_hash(bc_session* s, bc_shape shape, uint64_t* out) {
    return guard(s, [&] { *out = std::hash<TopoDS_Shape>{}(s->any(shape)); });
}
