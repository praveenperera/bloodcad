import Proofs.Cells.First
import Proofs.Cells.Second
import Proofs.Cells.Third
import Proofs.Cells.Fourth

namespace Proofs.Cells

/-- **6.** There is a way to fill every cell, and in every way each side of a triangle has its partner in the cell or lies on a face -/
theorem ways_close : ∀ p < 256, Close p := by
  intro p h
  by_cases a : p < 64
  · have := first p a; simpa using this
  by_cases b : p < 128
  · have := second (p - 64) (by omega); rwa [show 64 + (p - 64) = p by omega] at this
  by_cases c : p < 192
  · have := third (p - 128) (by omega); rwa [show 128 + (p - 128) = p by omega] at this
  · have := fourth (p - 192) (by omega); rwa [show 192 + (p - 192) = p by omega] at this

end Proofs.Cells
