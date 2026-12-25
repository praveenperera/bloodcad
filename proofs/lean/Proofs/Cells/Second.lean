import Proofs.Cells

namespace Proofs.Cells

/-- `Close` for a quarter of the patterns, so that several quarters are checked at once -/
theorem second : ∀ p < 64, Close (64 + p) := by decide +kernel

end Proofs.Cells
