import Proofs.Facets

/-!
# What rounding to 32 bits does to the thickness of a wall

`rounding` beside this folder proves with Kani, on the code itself, how far each number of a point moves when it is written to a file. Here is what follows
for two triangles with a wall or a gap between them, at any size of the part. This is over exact fractions
-/

namespace Files

open Proofs Proofs.Movement Proofs.Gap Proofs.Triangles Proofs.Facets

/-- Two points whose numbers are at most `half` apart, as a corner and the same one in a file -/
def Rounded (half : Rat) (p q : V3 Rat) : Prop := (q.x - p.x).abs ≤ half ∧ (q.y - p.y).abs ≤ half ∧ (q.z - p.z).abs ≤ half

/-- Three corners, and the same in a file -/
structure Written (half : Rat) (a b c a' b' c' : V3 Rat) : Prop where
  first : Rounded half a a'
  second : Rounded half b b'
  third : Rounded half c c'

theorem corner_moves {half off : Rat} {p q : V3 Rat} (ho : 0 ≤ off) (big : 3 * (half * half) ≤ off * off) (h : Rounded half p q) :
    Near q p off := by
  have one {d : Rat} (h : d.abs ≤ half) : d * d ≤ half * half := by
    have := square_le Rat.abs_nonneg h
    have same : d.abs * d.abs = d * d := by simp only [Rat.abs]; grind
    rwa [same] at this
  have a := one h.1; have b := one h.2.1; have c := one h.2.2
  exact ⟨ho, by simp only [V3.dot, V3.minus]; grind⟩

/-- A place of a triangle and the same place in the file -/
theorem place_in_file {half off : Rat} {a b c a' b' c' w : V3 Rat} (ho : 0 ≤ off) (big : 3 * (half * half) ≤ off * off)
    (h : Written half a b c a' b' c') (hw : In w) : Near (at3 a' b' c' w) (at3 a b c w) off :=
  moved_with_corners hw (corner_moves ho big h.first) (corner_moves ho big h.second) (corner_moves ho big h.third)

/-- **Rounding hides no thin place and makes none.** Two places of two triangles that are within `size` of each other are within `size + 2 * off` in
the file, and the other way around. So the least distance between two faces changes by `2 * off` at most -/
theorem thickness_in_file {half off size : Rat} {a b c d e f a' b' c' d' e' f' v w : V3 Rat} (ho : 0 ≤ off)
    (big : 3 * (half * half) ≤ off * off) (one : Written half a b c a' b' c') (two : Written half d e f d' e' f') (hv : In v)
    (hw : In w) :
    (Near (at3 a b c v) (at3 d e f w) size → Near (at3 a' b' c' v) (at3 d' e' f' w) (size + 2 * off))
    ∧ (Near (at3 a' b' c' v) (at3 d' e' f' w) size → Near (at3 a b c v) (at3 d e f w) (size + 2 * off)) := by
  have p := place_in_file ho big one hv
  have q := place_in_file ho big two hw
  exact ⟨fun h => ((p.next h).next q.back).wide (by grind), fun h => ((p.back.next h).next q).wide (by grind)⟩

/-- Half of a step between numbers of 32 bits is `2 ^ -17` up to 256, `2 ^ -14` up to 2,048 and `2 ^ -8` up to 100,000, the most that a file holds -/
theorem offs : (3 : Rat) * (1/131072 * (1/131072)) ≤ 133/10000000 * (133/10000000)
    ∧ (3 : Rat) * (1/16384 * (1/16384)) ≤ 106/1000000 * (106/1000000)
    ∧ (3 : Rat) * (1/256 * (1/256)) ≤ 677/100000 * (677/100000) := by decide +kernel

/-- **A wall in a part of any size** is at most 0.01354 mm thinner in the file than in the model -/
theorem wall_anywhere {size : Rat} {a b c d e f a' b' c' d' e' f' v w : V3 Rat} (one : Written (1/256) a b c a' b' c')
    (two : Written (1/256) d e f d' e' f') (hv : In v) (hw : In w) (thick : ¬ Near (at3 a b c v) (at3 d e f w) size) :
    ¬ Near (at3 a' b' c' v) (at3 d' e' f' w) (size - 1354/100000) := fun h =>
  thick (((thickness_in_file (by decide +kernel) offs.2.2 one two hv hw).2 h).wide (by grind))

/-- `off` alone would not do. With numbers one apart, rounding can bring two places nearer to each other by 0.98, and each moves by less than 0.87 -/
example : (3 : Rat) * (1/2 * (1/2)) ≤ 87/100 * (87/100) ∧ Rounded (1/2) ⟨51/100, 0, 0⟩ ⟨1, 0, 0⟩ ∧ Rounded (1/2) ⟨349/100, 0, 0⟩ ⟨3, 0, 0⟩
    ∧ (3 : Rat) - 1 < 349/100 - 51/100 - 87/100 := by
  simp only [Rounded]; decide +kernel

#print axioms thickness_in_file
#print axioms wall_anywhere

end Files
