/* What Blood needs of Manifold, with lists as a pointer and a length. A handle is the address of an object */
#include <manifold/manifoldc.h>
#include <string.h>

static uint64_t sound(ManifoldManifold *m) {
    if (manifold_status(m) == MANIFOLD_NO_ERROR) return (uintptr_t)m;
    manifold_delete_manifold(m);
    return 0;
}

/* A closed mesh. What is smaller than `speck` counts as nothing. 0 for a mesh that is no solid */
uint64_t bm_body(const double *places, size_t n, const uint64_t *corners, size_t sides, const uint64_t *faces, size_t count,
                 double speck) {
    if (sides != 3 * count) return 0;
    ManifoldMeshGL64Options o = {0};
    o.struct_size = sizeof o;
    o.face_id = faces;
    ManifoldMeshGL64 *mesh = manifold_meshgl64_w_options(places, n / 3, 3, corners, count, &o);
    ManifoldManifold *raw = manifold_of_meshgl64(mesh);
    manifold_delete_meshgl64(mesh);
    double share = speck * manifold_get_precision(raw) / manifold_epsilon(raw);
    ManifoldManifold *m = manifold_with_precision(raw, share);
    manifold_delete_manifold(raw);
    return sound(m);
}

/* The first body without the others */
uint64_t bm_cut(const uint64_t *bodies, size_t count) {
    ManifoldManifoldVec *all = manifold_manifold_vec(0);
    for (size_t i = 0; i < count; i++) manifold_manifold_vec_push_back(all, (const ManifoldManifold *)(uintptr_t)bodies[i]);
    ManifoldManifold *m = manifold_batch_boolean(all, MANIFOLD_SUBTRACT);
    manifold_delete_manifold_vec(all);
    return sound(m);
}

uint64_t bm_mesh(uint64_t body) { return (uintptr_t)manifold_get_meshgl64((const ManifoldManifold *)(uintptr_t)body); }
uint64_t bm_places(uint64_t mesh) { return manifold_meshgl64_vert_properties_length((const ManifoldMeshGL64 *)(uintptr_t)mesh); }
uint64_t bm_sides(uint64_t mesh) { return manifold_meshgl64_tri_length((const ManifoldMeshGL64 *)(uintptr_t)mesh); }

/* Fills three lists of the right length, and says whether they were that */
uint64_t bm_read(uint64_t mesh, double *places, size_t n, uint64_t *corners, size_t sides, uint64_t *faces, size_t count) {
    const ManifoldMeshGL64 *m = (const ManifoldMeshGL64 *)(uintptr_t)mesh;
    if (n != bm_places(mesh) || sides != bm_sides(mesh) || count != manifold_meshgl64_face_id_length(m)) return 0;
    memcpy(places, manifold_meshgl64_vert_properties(m), n * sizeof *places);
    memcpy(corners, manifold_meshgl64_tri_verts(m), sides * sizeof *corners);
    memcpy(faces, manifold_meshgl64_face_id(m), count * sizeof *faces);
    return 1;
}

void bm_drop_body(uint64_t body) { manifold_delete_manifold((ManifoldManifold *)(uintptr_t)body); }
void bm_drop_mesh(uint64_t mesh) { manifold_delete_meshgl64((ManifoldMeshGL64 *)(uintptr_t)mesh); }
