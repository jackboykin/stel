/- What `Bits` promises (`core/src/bits.rs`), as mathematics, at every width
whose slots a `u32` can number. `Stel/BitsProof.lean` proves that the Rust, as
aeneas reads it into `Stel/Core/Funs.lean`, keeps every line.

A slot is free while its bit is clear. One past the last word is never free,
and taking or freeing it changes nothing. -/
import Stel.Core.Funs
open Aeneas Aeneas.Std Result
open stel_core.core_root.bits (Bits)

namespace Stel.Bits

/-- The words of `b`. -/
abbrev words {W : Usize} (b : Bits W) : Array U64 W := b

/-- Slot `i` of `b` is free: it lies in a word, and its bit there is clear. -/
def free {W : Usize} (b : Bits W) (i : Nat) : Prop :=
  i / 64 < W.val ∧ ((words b).val[i / 64]!).val.testBit (i % 64) = false

/-- Every way into `Bits` says exactly which slots are free after it. -/
structure Contract : Prop where
  /-- `clear_below n` frees exactly the slots below `n`. -/
  clear_below : ∀ (W : Usize) (n : U32), W.val * 64 < 2 ^ 32 →
    ∃ b, Bits.clear_below W n = ok b ∧ ∀ i, free b i ↔ i < n.val ∧ i < W.val * 64
  /-- `is_set` says whether a slot is not free. -/
  is_set : ∀ {W : Usize} (b : Bits W) (i : U32),
    ∃ r, Bits.is_set b i = ok r ∧ (r = true ↔ ¬free b i.val)
  /-- `set` takes that slot and no other. -/
  set : ∀ {W : Usize} (b : Bits W) (i : U32),
    ∃ b', Bits.set b i = ok b' ∧ ∀ j, free b' j ↔ free b j ∧ j ≠ i.val
  /-- `clear` frees that slot, if it lies in a word, and no other. -/
  clear : ∀ {W : Usize} (b : Bits W) (i : U32),
    ∃ b', Bits.clear b i = ok b' ∧ ∀ j, free b' j ↔ free b j ∨ (j = i.val ∧ j / 64 < W.val)
  /-- `first_clear lo hi` is the lowest free slot from `lo` up to but not
  including `hi`, or nothing when none there is free. -/
  first_clear : ∀ {W : Usize} (b : Bits W) (lo hi : U32), W.val * 64 < 2 ^ 32 →
    ∃ r, Bits.first_clear b lo hi = ok r ∧
    match r with
    | some x => lo.val ≤ x.val ∧ x.val < hi.val ∧ free b x.val ∧
      ∀ j, lo.val ≤ j → j < x.val → ¬free b j
    | none => ∀ j, lo.val ≤ j → j < hi.val → ¬free b j
  /-- `count_clear` is how many slots are free. -/
  count_clear : ∀ {W : Usize} (b : Bits W), W.val * 64 < 2 ^ 32 →
    ∃ r, Bits.count_clear b = ok r ∧ r.val = {i | free b i}.ncard

end Stel.Bits
