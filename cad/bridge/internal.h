/// What every area of the bridge shares: the session, the guard, handles and returned arrays
///
/// This header is C++ only and is not part of the C ABI
#pragma once
#include "abi.h"

#include <Standard_Failure.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>

#include <deque>
#include <initializer_list>
#include <string>
#include <unordered_map>
#include <vector>

/// A failure with the kind that the caller can match on
struct Refusal {
    bc_status kind;
    std::string why;
};

/// Stops the current call. Pick the kind where the problem is known
[[noreturn]] void refuse(bc_status kind, std::string why);

/// Arrays that a call returns. Blood takes them in the order in which the call added them
struct Outputs {
    std::deque<std::vector<double>> numbers;
    std::deque<std::vector<uint32_t>> indices;
    std::deque<std::vector<uint8_t>> bytes;
    std::deque<std::vector<bc_shape>> shapes;
};

struct bc_session {
    explicit bc_session(uint32_t serial) : serial(serial) {}

    Outputs out;

    /// Stores a result after checking that it is what the Blood type will claim
    bc_shape keep(const TopoDS_Shape& shape, bc_kind kind);

    /// Finds a shape, and refuses a foreign or freed handle
    const TopoDS_Shape& any(bc_shape handle) const;
    // these refuse a shape of another kind
    TopoDS_Vertex vertex(bc_shape handle) const;
    TopoDS_Edge edge(bc_shape handle) const;
    TopoDS_Wire wire(bc_shape handle) const;
    TopoDS_Face face(bc_shape handle) const;
    TopoDS_Shell shell(bc_shape handle) const;
    TopoDS_Solid solid(bc_shape handle) const;

    void release(bc_shape handle);
    /// The first handle that the session has not given out yet
    bc_shape mark() const { return handle(next); }
    /// Frees every shape made since a mark, except those in `kept`
    void release_since(bc_shape mark, const std::vector<bc_shape>& kept);
    size_t live() const { return shapes.size(); }

private:
    bc_shape handle(uint32_t slot) const { return uint64_t{serial} << 32 | slot; }
    uint32_t slot(bc_shape handle) const;

    const uint32_t serial;
    // slots only grow, so a freed handle can never name a newer shape
    uint32_t next = 0;
    std::unordered_map<uint32_t, TopoDS_Shape> shapes;
};

/// Stores the details of the exception in flight and returns its kind. For `guard` only
bc_status record_failure() noexcept;

/// Runs the body of every call that uses a session, since no exception may cross the C ABI
template <typename F> bc_status guard(bc_session* session, F&& body) noexcept {
    try {
        // arrays that nobody took belong to an older call
        session->out = {};
        body();
        return BC_OK;
    } catch (...) {
        return record_failure();
    }
}

/// Refuses infinities and NaN
void finite(const double* values, size_t count);
inline void finite(std::initializer_list<double> values) { finite(values.begin(), values.size()); }
/// Refuses anything but a finite number above zero
void positive(double value, const char* name);
/// Refuses anything but a finite length above the 1e-7 mm that Open CASCADE treats as one point
void length(double value, const char* name);

/// Reads a plane from its origin, x direction and normal
gp_Ax3 read_plane(const double* plane, size_t doubles);
/// Reads the point and direction of an axis
gp_Ax2 read_axis(const double* axis, size_t doubles);

/// Refuses a shape that is not what the kind promises. Defined in checked.cpp
void require(const TopoDS_Shape& shape, bc_kind kind);
/// Counts distinct parts of one kind
size_t count_parts(const TopoDS_Shape& shape, TopAbs_ShapeEnum kind);
