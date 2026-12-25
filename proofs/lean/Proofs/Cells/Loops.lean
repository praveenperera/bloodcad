import Proofs.Cells

namespace Proofs.Cells

/-- **6.** In every cell the surface goes through each of its points once, and closes into loops -/
theorem loops_whole : ∀ p < 256, goesThrough p = true ∧ loopsWhole p = true := by decide +kernel

end Proofs.Cells
