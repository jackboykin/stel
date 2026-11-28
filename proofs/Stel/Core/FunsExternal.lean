/- What the proofs assume of the outside, each with why it is believed. This is
the whole list: the build fails on a `sorry` or an axiom, and on a function
aeneas could not read that is not defined here.

Beneath it sit the instruments: Lean's kernel, charon and aeneas reading the
Rust as it means, and aeneas's own models of the Rust the functions call (integer
arithmetic and casts, shifts, `saturating_add`, `div_ceil`, `min`, arrays, a
range's `next`). -/
module
public import Aeneas
public import Stel.Core.Types
@[expose] public section
open Aeneas Aeneas.Std Result

/-- `u64::trailing_zeros` is the largest `n ≤ 64` with `2 ^ n` dividing the word.
Believed from the standard library's contract: "the number of trailing zeros in
the binary representation of `self`", which is 64 for zero. -/
@[rust_fun "core::num::{u64}::trailing_zeros"]
def core.num.U64.trailing_zeros (x : Std.U64) : Result Std.U32 :=
  ok ⟨BitVec.ofNat 32 (Nat.findGreatest (fun n => 2 ^ n ∣ x.val) 64)⟩

/-- `u64::count_zeros` is how many of the word's 64 bits are clear. Believed
from the standard library's contract: "the number of zeros in the binary
representation of `self`". -/
@[rust_fun "core::num::{u64}::count_zeros"]
def core.num.U64.count_zeros (x : Std.U64) : Result Std.U32 :=
  ok ⟨BitVec.ofNat 32 ((Finset.range 64).filter fun j => x.val.testBit j = false).card⟩
