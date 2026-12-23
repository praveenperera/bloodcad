#include "session.h"

#include "internal.h"

#include <Message.hxx>
#include <Message_Messenger.hxx>
#include <Precision.hxx>
#include <Standard_Version.hxx>
#include <TopExp.hxx>
#include <TopTools_IndexedMapOfShape.hxx>
#include <TopoDS.hxx>

#include <algorithm>
#include <atomic>
#include <cmath>
#include <cstring>
#include <limits>

namespace {

thread_local std::string last_error;
std::atomic<uint32_t> next_serial{1};

size_t copy_text(const std::string& from, uint8_t* to, size_t capacity) {
    if (const size_t n = std::min(from.size(), capacity)) std::memcpy(to, from.data(), n);
    return from.size();
}

template <typename T> bc_status next_length(bc_session* s, const std::deque<std::vector<T>>& queue, uint64_t* out) {
    try {
        if (queue.empty()) refuse(BC_INTERNAL, "the call returned no such array");
        *out = queue.front().size();
        return BC_OK;
    } catch (...) {
        s->out = {};
        return record_failure();
    }
}

template <typename T> bc_status take(bc_session* s, std::deque<std::vector<T>>& queue, T* out, size_t count) {
    try {
        if (queue.empty() || queue.front().size() != count) refuse(BC_INTERNAL, "a returned array has another length");
        std::copy(queue.front().begin(), queue.front().end(), out);
        queue.pop_front();
        return BC_OK;
    } catch (...) {
        s->out = {};
        return record_failure();
    }
}

} // namespace

void refuse(bc_status kind, std::string why) { throw Refusal{kind, std::move(why)}; }

bc_status record_failure() noexcept {
    try {
        throw;
    } catch (const Refusal& e) {
        last_error = e.why;
        return e.kind;
    } catch (const Standard_Failure& e) {
        last_error = std::string("Open CASCADE: ") + e.DynamicType()->Name() + ": " + e.GetMessageString();
        return BC_FAILED;
    } catch (const std::exception& e) {
        last_error = e.what();
    } catch (...) {
        last_error = "unknown C++ exception";
    }
    return BC_INTERNAL;
}

void finite(const double* values, size_t count) {
    if (!std::all_of(values, values + count, [](double v) { return std::isfinite(v); }))
        refuse(BC_BAD_INPUT, "a number is not finite");
}

void positive(double value, const char* name) {
    if (!std::isfinite(value) || !(value > 0)) refuse(BC_BAD_INPUT, std::string(name) + " must be a number above zero");
}

void length(double value, const char* name) {
    positive(value, name);
    if (value <= Precision::Confusion()) refuse(BC_BAD_INPUT, std::string(name) + " must be longer than 1e-7 mm");
}

gp_Ax3 read_plane(const double* p, size_t doubles) {
    if (doubles != 9) refuse(BC_INTERNAL, "a plane needs nine numbers");
    finite(p, doubles);
    return gp_Ax3(gp_Pnt(p[0], p[1], p[2]), gp_Dir(p[6], p[7], p[8]), gp_Dir(p[3], p[4], p[5]));
}

gp_Ax2 read_axis(const double* a, size_t doubles) {
    if (doubles != 6) refuse(BC_INTERNAL, "an axis needs six numbers");
    finite(a, doubles);
    return gp_Ax2(gp_Pnt(a[0], a[1], a[2]), gp_Dir(a[3], a[4], a[5]));
}

size_t count_parts(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind) {
    TopTools_IndexedMapOfShape parts;
    TopExp::MapShapes(shape, kind, parts);
    return parts.Extent();
}

bc_shape bc_session::keep(const TopoDS_Shape& shape, bc_kind kind) {
    if (shape.IsNull()) refuse(BC_FAILED, "the kernel returned no shape");
    require(shape, kind);
    if (next == std::numeric_limits<uint32_t>::max()) refuse(BC_UNSUPPORTED, "the kernel ran out of handles");
    shapes.emplace(next, shape);
    return handle(next++);
}

uint32_t bc_session::slot(bc_shape handle) const {
    const auto slot = static_cast<uint32_t>(handle);
    if (handle >> 32 != serial || slot >= next) refuse(BC_FOREIGN, "the shape belongs to another kernel");
    if (!shapes.contains(slot)) refuse(BC_RELEASED, "the shape was freed");
    return slot;
}

const TopoDS_Shape& bc_session::any(bc_shape handle) const { return shapes.at(slot(handle)); }

namespace {
const TopoDS_Shape& expect(const TopoDS_Shape& shape, bc_kind kind) {
    require(shape, kind);
    return shape;
}
} // namespace

TopoDS_Vertex bc_session::vertex(bc_shape h) const { return TopoDS::Vertex(expect(any(h), BC_VERTEX)); }
TopoDS_Edge bc_session::edge(bc_shape h) const { return TopoDS::Edge(expect(any(h), BC_EDGE)); }
TopoDS_Wire bc_session::wire(bc_shape h) const { return TopoDS::Wire(expect(any(h), BC_WIRE)); }
TopoDS_Face bc_session::face(bc_shape h) const { return TopoDS::Face(expect(any(h), BC_FACE)); }
TopoDS_Shell bc_session::shell(bc_shape h) const { return TopoDS::Shell(expect(any(h), BC_SHELL)); }
TopoDS_Solid bc_session::solid(bc_shape h) const { return TopoDS::Solid(expect(any(h), BC_SOLID)); }

void bc_session::release(bc_shape handle) { shapes.erase(slot(handle)); }

void bc_session::release_since(bc_shape mark, const std::vector<bc_shape>& kept) {
    if (mark >> 32 != serial) refuse(BC_FOREIGN, "the mark belongs to another kernel");
    std::vector<uint32_t> slots;
    for (const bc_shape handle : kept) slots.push_back(slot(handle));
    std::sort(slots.begin(), slots.end());
    for (uint32_t i = static_cast<uint32_t>(mark); i < next; i++)
        if (!std::binary_search(slots.begin(), slots.end(), i)) shapes.erase(i);
}

size_t bc_last_error(uint8_t* text, size_t capacity) { return copy_text(last_error, text, capacity); }
size_t bc_kernel_version(uint8_t* text, size_t capacity) { return copy_text(OCC_VERSION_COMPLETE, text, capacity); }

bc_status bc_open(bc_session** session) {
    try {
        // progress notes would mix with the caller's own output
        Message::DefaultMessenger()->ChangePrinters().Clear();
        *session = new bc_session(next_serial++);
        return BC_OK;
    } catch (...) {
        return record_failure();
    }
}

void bc_close(bc_session* session) { delete session; }

bc_status bc_release(bc_session* s, bc_shape shape) {
    return guard(s, [&] { s->release(shape); });
}
bc_status bc_mark(bc_session* s, bc_shape* mark) {
    return guard(s, [&] { *mark = s->mark(); });
}
bc_status bc_release_since(bc_session* s, bc_shape mark, const bc_shape* kept, size_t count) {
    return guard(s, [&] { s->release_since(mark, std::vector<bc_shape>(kept, kept + count)); });
}
bc_status bc_live_shapes(bc_session* s, uint64_t* out) {
    return guard(s, [&] { *out = s->live(); });
}

bc_status bc_numbers_length(bc_session* s, uint64_t* out) { return next_length(s, s->out.numbers, out); }
bc_status bc_take_numbers(bc_session* s, double* out, size_t count) { return take(s, s->out.numbers, out, count); }
bc_status bc_indices_length(bc_session* s, uint64_t* out) { return next_length(s, s->out.indices, out); }
bc_status bc_take_indices(bc_session* s, uint32_t* out, size_t count) { return take(s, s->out.indices, out, count); }
bc_status bc_bytes_length(bc_session* s, uint64_t* out) { return next_length(s, s->out.bytes, out); }
bc_status bc_take_bytes(bc_session* s, uint8_t* out, size_t count) { return take(s, s->out.bytes, out, count); }
bc_status bc_shapes_length(bc_session* s, uint64_t* out) { return next_length(s, s->out.shapes, out); }
bc_status bc_take_shapes(bc_session* s, bc_shape* out, size_t count) { return take(s, s->out.shapes, out, count); }
