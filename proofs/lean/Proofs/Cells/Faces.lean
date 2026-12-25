import Proofs.Cells

namespace Proofs.Cells

/-- What a cell draws on a face depends on the corners of that face alone -/
theorem face_alone : ∀ d < 3, ∀ s < 2, ∀ p < 256, onOneFace p d s = onOneFace (faceOnly d s p) d s := by decide +kernel

theorem faces_meet : ∀ d < 3, ∀ p < 256, meet d (faceOnly d 1 p) (faceOnly d 1 p >>> (1 <<< d)) = true := by decide +kernel

/-- **6.** The sides on a face have their partners in the next cell, for every two cells that agree about the corners between them -/
theorem cells_meet (d one next : Nat) (hd : d < 3) (h1 : one < 256) (h2 : next < 256) (h : agree d one next) :
    meet d one next = true := by
  have e : meet d one next = meet d (faceOnly d 1 one) (faceOnly d 1 one >>> (1 <<< d)) := by
    simp only [meet]
    rw [face_alone d hd 1 (by omega) one h1, face_alone d hd 0 (by omega) next h2, h]
  rw [e]; exact faces_meet d hd one h1

end Proofs.Cells
