#include "mesh.h"

#include "internal.h"

#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <Poly_TriangulationParameters.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Trsf.hxx>

#include <limits>

namespace {

// the mesher keeps finer triangles of an earlier call, and coarser ones if only their angle is too large
bool meshed_like(const TopoDS_Shape& shape, double tolerance, double angle) {
    for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
        TopLoc_Location location;
        const Handle(Poly_Triangulation) mesh = BRep_Tool::Triangulation(TopoDS::Face(faces.Current()), location);
        if (mesh.IsNull()) continue;
        const Handle(Poly_TriangulationParameters) made = mesh->Parameters();
        if (made.IsNull() || made->Deflection() != tolerance || made->Angle() != angle) return false;
    }
    return true;
}

} // namespace

bc_status bc_mesh(bc_session* s, bc_shape handle, double tolerance, double angle) {
    return guard(s, [&] {
        positive(tolerance, "the mesh distance");
        positive(angle, "the mesh angle");
        const TopoDS_Shape& shape = s->any(handle);
        if (!meshed_like(shape, tolerance, angle)) BRepTools::Clean(shape);
        BRepMesh_IncrementalMesh mesher(shape, tolerance, false, angle, false);
        std::vector<double> positions, normals;
        std::vector<uint32_t> corners, counts;
        const auto push = [](std::vector<double>& to, const gp_XYZ& v) { to.insert(to.end(), {v.X(), v.Y(), v.Z()}); };
        for (TopExp_Explorer faces(shape, TopAbs_FACE); faces.More(); faces.Next()) {
            const TopoDS_Face& face = TopoDS::Face(faces.Current());
            TopLoc_Location location;
            const Handle(Poly_Triangulation) mesh = BRep_Tool::Triangulation(face, location);
            // a face without triangles would leave a hole in the print
            if (mesh.IsNull() || mesh->NbTriangles() == 0) refuse(BC_FAILED, "a face could not be meshed");
            BRepLib_ToolTriangulatedShape::ComputeNormals(face, mesh);
            const gp_Trsf& place = location.Transformation();
            const bool inward = face.Orientation() == TopAbs_REVERSED;
            const size_t base = positions.size() / 3;
            if (base + mesh->NbNodes() > std::numeric_limits<uint32_t>::max()) refuse(BC_UNSUPPORTED, "the mesh is too large");
            for (int i = 1; i <= mesh->NbNodes(); i++) {
                push(positions, mesh->Node(i).Transformed(place).XYZ());
                const gp_Dir normal = mesh->Normal(i).Transformed(place);
                push(normals, inward ? normal.Reversed().XYZ() : normal.XYZ());
            }
            for (int i = 1; i <= mesh->NbTriangles(); i++) {
                int a, b, c;
                mesh->Triangle(i).Get(a, b, c);
                if (inward) std::swap(b, c);
                for (const int corner : {a, b, c}) corners.push_back(static_cast<uint32_t>(base + corner - 1));
            }
            counts.push_back(mesh->NbTriangles());
        }
        if (corners.empty()) refuse(BC_EMPTY, "the shape has no faces to mesh");
        s->out.numbers = {std::move(positions), std::move(normals)};
        s->out.indices = {std::move(corners), std::move(counts)};
    });
}
