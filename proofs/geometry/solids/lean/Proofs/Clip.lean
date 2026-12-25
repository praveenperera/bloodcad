/-!
The clipper of `kernel/clip.rs`, which cuts what is left of a triangle into pieces by taking corners off its outline

Which corner goes next is up to `rate`, `best_from` and `flattest`, and rounding has a say in them. Here **any** corner may go next, so
what is said holds whatever they answer. Outlines are lists of corners that go around, from any corner on
-/

namespace Proofs.Clip

variable {P : Type}

/-- How often the way along a list of corners goes past a line up from some place. `past a b` is that for the side from `a` to `b` -/
def along (past : P → P → Int) : List P → Int
  | a :: b :: rest => past a b + along past (b :: rest)
  | _ => 0

/-- The same for a closed outline: the way along all corners and back to the first one -/
def around (past : P → P → Int) : List P → Int
  | [] => 0
  | a :: rest => along past (a :: rest ++ [a])

/-- The same for a triangle -/
def triangle (past : P → P → Int) (t : P × P × P) : Int := past t.1 t.2.1 + past t.2.1 t.2.2 + past t.2.2 t.1

/-- All ways in which `Clipper::clip_loop` can cut an outline into triangles: take off any corner until three or two are left -/
inductive Cut : List P → List (P × P × P) → Prop where
  /-- An outline goes around, so it may start anywhere -/
  | turn {a rest ts} : Cut (rest ++ [a]) ts → Cut (a :: rest) ts
  /-- `emit`: the corner `n` goes, and its neighbors become neighbors -/
  | ear {p n q rest ts} : Cut (p :: q :: rest) ts → Cut (p :: n :: q :: rest) ((p, n, q) :: ts)
  /-- Two corners are left, and the sides between them lie on each other. After the last triangle of three corners it is the same -/
  | two {a b} : Cut [a, b] []

theorem along_split (past : P → P → Int) (l : List P) (a : P) (r : List P) :
    along past (l ++ a :: r) = along past (l ++ [a]) + along past (a :: r) := by
  induction l with
  | nil => simp [along]
  | cons b l ih =>
    cases l with
    | nil => simp [along]
    | cons c l => simp only [List.cons_append, along] at *; omega

/-- Where an outline starts makes no difference -/
theorem around_turn (past : P → P → Int) (a : P) (rest : List P) : around past (rest ++ [a]) = around past (a :: rest) := by
  cases rest with
  | nil => rfl
  | cons b rest =>
    simp only [around, List.cons_append]
    have one := along_split past (b :: rest) a [b]
    simp only [List.cons_append, List.append_assoc, List.nil_append] at *
    rw [one]
    simp only [along]
    omega

/-- **The pieces go around a place just as often as the outline**, whichever corners were taken off, in whatever order -/
theorem pieces_go_around {past : P → P → Int} (back : ∀ a b, past b a = -past a b) {outline : List P} {ts : List (P × P × P)}
    (cut : Cut outline ts) : (ts.map (triangle past)).sum = around past outline := by
  induction cut with
  | turn _ ih => rw [ih, around_turn]
  | @ear p n q rest ts _ ih =>
    simp only [List.map_cons, List.sum_cons, ih, around, List.cons_append, along, triangle]
    have := back q p
    omega
  | @two a b => simp only [around, List.cons_append, List.nil_append, along, List.map_nil, List.sum_nil]; have := back a b; omega

/-- `bridge`: a corner of an outline and one of a hole get two sides between them, there and back, and one outline is left. It goes around
a place as often as both did -/
theorem bridge_goes_around {past : P → P → Int} (back : ∀ a b, past b a = -past a b) (a : P) (outline : List P) (b : P) (hole : List P) :
    around past (a :: b :: hole ++ [b, a] ++ outline) = around past (a :: outline) + around past (b :: hole) := by
  have one := along_split past (a :: b :: hole ++ [b]) a (outline ++ [a])
  have two := along_split past (a :: b :: hole) b [a]
  have three : around past (a :: b :: hole ++ [b, a] ++ outline) = along past ((a :: b :: hole ++ [b]) ++ a :: (outline ++ [a])) := by
    simp [around]
  rw [three, one]
  simp only [List.cons_append, List.append_assoc, List.nil_append, around, along] at *
  rw [two]
  have := back a b
  omega

/-- How many pieces cover a place, when none of them lies the wrong way round: each covers it once or not at all -/
theorem covered_once {past : P → P → Int} (back : ∀ a b, past b a = -past a b) {outline : List P} {ts : List (P × P × P)}
    (cut : Cut outline ts) (straight : ∀ t ∈ ts, triangle past t = 0 ∨ triangle past t = 1) :
    ((ts.filter fun t => triangle past t = 1).length : Int) = around past outline := by
  rw [← pieces_go_around back cut]
  clear cut
  induction ts with
  | nil => simp
  | cons t ts ih =>
    have rest := ih fun u h => straight u (List.mem_cons_of_mem _ h)
    rcases straight t List.mem_cons_self with h | h <;>
      simp only [List.filter_cons, h, List.map_cons, List.sum_cons, List.length_cons, decide_true, ↓reduceIte] <;> simp at * <;> omega

/-- An outline of `n` corners makes `n - 2` pieces -/
theorem piece_count {outline : List P} {ts : List (P × P × P)} (cut : Cut outline ts) : ts.length + 2 = outline.length := by
  induction cut with
  | turn _ ih => simp at *; omega
  | ear _ ih => simp at *; omega
  | two => rfl

/-- Every outline of two corners or more can be cut, so the statements above are about something -/
theorem can_be_cut (a b : P) (rest : List P) : ∃ ts, Cut (a :: b :: rest) ts := by
  induction rest generalizing b with
  | nil => exact ⟨[], .two⟩
  | cons c rest ih => exact (ih c).imp' ((a, b, c) :: ·) fun _ h => .ear h

end Proofs.Clip
