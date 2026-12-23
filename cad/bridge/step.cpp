#include "step.h"

#include "internal.h"

#include <STEPControl_Writer.hxx>

#include <sstream>

bc_status bc_write_step(bc_session* s, bc_shape shape) {
    return guard(s, [&] {
        STEPControl_Writer writer;
        if (writer.Transfer(s->any(shape), STEPControl_AsIs) != IFSelect_RetDone) refuse(BC_FAILED, "STEP transfer failed");
        std::ostringstream text;
        if (writer.WriteStream(text) != IFSelect_RetDone) refuse(BC_FAILED, "STEP encoding failed");
        const std::string all = std::move(text).str();
        s->out.bytes.emplace_back(all.begin(), all.end());
    });
}
