#include "measure.h"

#include "internal.h"

#include <BRepBndLib.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepGProp.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <TopExp_Explorer.hxx>

bc_status bc_volume(bc_session* s, bc_shape handle, double* out) {
    return guard(s, [&] {
        const TopoDS_Shape& shape = s->any(handle);
        if (shape.ShapeType() > TopAbs_SHELL || TopExp_Explorer(shape, TopAbs_FACE, TopAbs_SHELL).More())
            refuse(BC_WRONG_KIND, "only solids and shells have a volume");
        // an open shell would give a number that depends on where the origin is
        for (TopExp_Explorer shells(shape, TopAbs_SHELL); shells.More(); shells.Next())
            if (!BRep_Tool::IsClosed(shells.Current())) refuse(BC_NOT_CLOSED, "an open shell has no volume");
        GProp_GProps properties;
        // the plain routine takes too few samples on splines, and is 0.9% off on a sheared cylinder
        BRepGProp::VolumeProperties(shape, properties, 1e-9);
        *out = properties.Mass();
    });
}

bc_status bc_distance(bc_session* s, bc_shape a, bc_shape b, double* out) {
    return guard(s, [&] {
        const TopoDS_Shape &one = s->any(a), &other = s->any(b);
        if (count_parts(one, TopAbs_VERTEX) == 0 || count_parts(other, TopAbs_VERTEX) == 0) refuse(BC_EMPTY, "the shape is empty");
        const BRepExtrema_DistShapeShape distance(one, other);
        if (!distance.IsDone()) refuse(BC_FAILED, "the distance could not be measured");
        *out = distance.Value();
    });
}

bc_status bc_bounds(bc_session* s, bc_shape shape, double* out, size_t doubles) {
    return guard(s, [&] {
        if (doubles != 6) refuse(BC_INTERNAL, "bounds need six numbers");
        Bnd_Box box;
        BRepBndLib::AddOptimal(s->any(shape), box, false, false);
        if (box.IsVoid()) refuse(BC_EMPTY, "the shape is empty");
        if (box.IsOpen()) refuse(BC_UNSUPPORTED, "the shape has no end");
        box.Get(out[0], out[1], out[2], out[3], out[4], out[5]);
    });
}
