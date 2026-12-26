/-!
How `kernel/boolean/seams.rs` cuts the edges of two solids and puts the parts together again

`pair_stops` splits the stops on a line in the middle and joins the n-th start with the n-th end. It never looks whether there are as many starts as ends, and
`Rings::fill` refuses the two solids only when no side of a face starts where another one ends. What is proven: neither can go wrong, whatever the answers of `over`,
`above` and `crossed` are, as long as the same question gets the same answer, and every pair of an edge and a triangle that is not asked about has no crossing.
`passes_beside`, the search of the tree and the box in `winding` leave pairs out, and nothing here says that they are right to
-/

namespace Proofs.Cutting

/-- How many more starts than ends there are -/
def net : List Bool → Int
  | [] => 0
  | true :: l => net l + 1
  | false :: l => net l - 1

theorem net_append (a b : List Bool) : net (a ++ b) = net a + net b := by
  induction a with
  | nil => simp [net]
  | cons x l h => cases x <;> simp only [List.cons_append, net, h] <;> omega

theorem net_is (l : List Bool) : net l = 2 * (l.count true : Int) - l.length := by
  induction l with
  | nil => rfl
  | cons x l h => cases x <;> simp [net, h] <;> omega

/-- **Where starts and ends balance, `split_at` cuts between them.** The stops are sorted with all starts first -/
theorem split_is_clean (l : List Bool) (s e : Nat) (sorted : l = List.replicate s true ++ List.replicate e false) (balance : net l = 0) :
    l.take (l.length / 2) = List.replicate s true ∧ l.drop (l.length / 2) = List.replicate e false ∧ s = e := by
  have n := net_is l
  subst sorted
  simp only [List.count_append, List.count_replicate, List.length_append, List.length_replicate] at n
  simp at n
  have same : s = e := by omega
  subst same
  have half : (List.replicate s true ++ List.replicate s false).length / 2 = s := by simp; omega
  rw [half]
  simp

/-! ## Along an edge of a solid -/

/-- `copies` of a point or crossing that counts `n` times, each one a start if `is` and otherwise an end -/
def stops (n : Int) (is : Bool) : List Bool := List.replicate n.natAbs is

theorem net_stops (n : Int) (is : Bool) : net (stops n is) = if is then (n.natAbs : Int) else -(n.natAbs : Int) := by
  rw [stops, net_is]; cases is <;> simp [List.count_replicate] <;> omega

/-- The stops that `Cutting::run` collects: both ends of the edge, which count `a` and `b` times, and its crossings, each of which changes by `c` how often the other solid
surrounds the edge -/
def along (sign a b : Int) (hits : List Int) : List Bool :=
  stops a (true == decide (a > 0)) ++ stops b (false == decide (b > 0)) ++ (hits.map fun c => stops (sign * c) (decide (sign * c < 0))).flatten

/-- **On each edge there are as many starts as ends.** `u` and `v` tell how often the other solid surrounds the ends, and the crossings make up the difference -/
theorem along_balances (base sign u v : Int) (hits : List Int) (all : hits.sum = u - v) :
    net (along sign (base + sign * u) (base + sign * v) hits) = 0 := by
  have each : ∀ l : List Int, net (l.map fun c => stops (sign * c) (decide (sign * c < 0))).flatten = -(sign * l.sum) := by
    intro l
    induction l with
    | nil => simp [net]
    | cons c l h =>
      have : net (stops (sign * c) (decide (sign * c < 0))) = -(sign * c) := by
        rw [net_stops]; by_cases x : sign * c < 0 <;> simp only [x, decide_true, decide_false] <;> simp <;> omega
      rw [List.map_cons, List.flatten_cons, net_append, h, this, List.sum_cons, Int.mul_add]; omega
  have one : ∀ n : Int, net (stops n (true == decide (n > 0))) = n := by
    intro n; rw [net_stops]; by_cases x : n > 0 <;> simp only [x, decide_true, decide_false] <;> simp <;> omega
  have two : ∀ n : Int, net (stops n (false == decide (n > 0))) = -n := by
    intro n; rw [net_stops]; by_cases x : n > 0 <;> simp only [x, decide_true, decide_false] <;> simp <;> omega
  rw [along, net_append, net_append, each, one, two, all, Int.mul_sub]; omega

/-! ## Along the line where two triangles meet -/

/-- The three terms of a sum around a triangle -/
def around (f : Fin 3 → Int) : Int := f 0 + f 1 + f 2

/-- `Hit::change` of the edge at side `i` of a triangle, in the triangle `u` of the other solid. `at_ i` is `above` for the corner where the side starts, times -1 for a triangle of
the second solid. `lead i` is 1 when the side stands for its edge, and -1 when that is the side across. `way k` is the same for the sides of `u`, and `cross i k` is `crossed` -/
def change (at_ lead way : Fin 3 → Int) (cross : Fin 3 → Fin 3 → Int) (i : Fin 3) : Int :=
  lead i * (at_ i - at_ (i + 1)) - around fun k => way k * cross i k

/-- Both triangles tell the same about how the edges of the one go through the other -/
theorem same_from_both {a b lead way : Fin 3 → Int} {cross : Fin 3 → Fin 3 → Int}
    (one : ∀ i, lead i * lead i = 1) (two : ∀ k, way k * way k = 1) :
    around (fun i => lead i * change a lead way cross i) = around fun k => way k * change b way lead (fun k i => cross i k) k := by
  have := one 0; have := one 1; have := one 2
  have := two 0; have := two 1; have := two 2
  have e2 : (2 : Fin 3) + 1 = 0 := rfl
  have e1 : (1 : Fin 3) + 1 = 2 := rfl
  have e0 : (0 : Fin 3) + 1 = 1 := rfl
  simp only [around, change, e0, e1, e2]
  grind

/-- The stops on the line between `t` and `u` that an edge of `t` gives, as `Cutting::traces` makes them: `!starts` when `t` lies on the left of the edge, and `starts` when it lies
across. For an edge of `u` it is the other way round, which `flip` stands for -/
def line (sign lead c : Int) (flip : Bool) : List Bool :=
  let starts := decide (sign * c < 0)
  stops (sign * c) (((lead == 1) != starts) == flip)

theorem net_line (sign c : Int) {lead : Int} (h : lead = 1 ∨ lead = -1) (flip : Bool) :
    net (line sign lead c flip) = if flip then sign * (lead * c) else -(sign * (lead * c)) := by
  have e : sign * (lead * c) = lead * (sign * c) := by grind
  rw [line, net_stops, e]
  generalize sign * c = n
  rcases h with rfl | rfl <;> cases flip <;> by_cases x : n < 0 <;> simp [x] <;> omega

/-- **On the line between two triangles there are as many starts as ends**, over all six edges -/
theorem line_balances {sign : Int} {a b lead way : Fin 3 → Int} {cross : Fin 3 → Fin 3 → Int}
    (one : ∀ i, lead i = 1 ∨ lead i = -1) (two : ∀ k, way k = 1 ∨ way k = -1) :
    let c := change a lead way cross
    let d := change b way lead fun k i => cross i k
    net (line sign (lead 0) (c 0) true ++ line sign (lead 1) (c 1) true ++ line sign (lead 2) (c 2) true
      ++ line sign (way 0) (d 0) false ++ line sign (way 1) (d 1) false ++ line sign (way 2) (d 2) false) = 0 := by
  intro c d
  have s := same_from_both (a := a) (b := b) (cross := cross) (lead := lead) (way := way)
    (fun i => by rcases one i with h | h <;> rw [h] <;> rfl) (fun k => by rcases two k with h | h <;> rw [h] <;> rfl)
  simp only [net_append, net_line sign _ (one 0), net_line sign _ (one 1), net_line sign _ (one 2), net_line sign _ (two 0), net_line sign _ (two 1),
    net_line sign _ (two 2)]
  simp only [around] at s
  simp
  grind

/-! ## Around a face -/

/-- One side of a face, seen from a point on it: the point starts it or ends it. An `Edge` runs with its left triangle and against its right one -/
def starts_side (starts is_left : Bool) : Bool := starts == is_left

/-- **A crossing starts one side and ends one, in each of the three faces that it belongs to**: those on both sides of the edge, and the one that the edge goes through. `starts` tells
whether the edge goes on from there, and `first` whether it is one of the first solid. Of a line between two solids the triangle of the first one is on the left -/
theorem crossing_has_two (starts first : Bool) :
    -- the face on the left of the edge has the edge and the line
    starts_side starts true = !(starts_side (if first then !starts else starts) first)
    -- so does the one across
    ∧ starts_side starts false = !(starts_side (if first then starts else !starts) first)
    -- the face that the edge goes through has both lines
    ∧ starts_side (if first then !starts else starts) (!first) = !(starts_side (if first then starts else !starts) (!first)) := by
  cases starts <;> cases first <;> decide

/-- **A corner that stays starts one side and ends one, in each face around it.** In a triangle one side comes and one goes. `leads` tells for each whether it stands for its edge, and
`keeps` whether the corner counts more than zero times. `Cutting::run` lets the edge start at its first end when `keeps`, and at its last one when not -/
theorem corner_has_two (keeps goes_leads comes_leads : Bool) :
    -- the side that goes away has the corner at its start, which is the first end of the edge if the side leads
    starts_side (goes_leads == keeps) goes_leads = !(starts_side (!comes_leads == keeps) comes_leads) := by
  cases keeps <;> cases goes_leads <;> cases comes_leads <;> decide

end Proofs.Cutting
