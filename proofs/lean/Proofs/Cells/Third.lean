import Proofs.Cells

namespace Proofs.Cells

/-- `Close` for a quarter of the patterns, so that several quarters are checked at once -/
theorem third : ∀ p < 64, Close (128 + p) := by decide +kernel

end Proofs.Cells
