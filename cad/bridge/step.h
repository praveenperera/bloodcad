/// STEP files
#pragma once
#include "abi.h"

/// Encodes a shape as STEP AP214 in millimeters and returns the text as bytes
BC_API bc_status bc_write_step(bc_session *, bc_shape);
