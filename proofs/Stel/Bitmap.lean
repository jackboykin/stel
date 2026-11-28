/- What the core's vram block bitmap promises (`BlockAllocator` in
`core/src/mem.rs`), as mathematics. `Stel/BitmapProof.lean` proves that the Rust,
as aeneas reads it into `Stel/Core/Funs.lean`, keeps every line.

`f a = ok r` says the call returns `r`: it does not panic and it ends. A
refusal's kind is promised too, since the hosts tell kinds apart as errnos and
Vulkan results.

What it asks of callers: a bitmap made by `new` and changed only through these
calls, which keep it sound; and a block freed only by the one it was handed
to. The bitmap does not know who holds a block: `free_block` frees any block
below the total, one reserved or one handed to another, and does nothing to a
block already free. -/
import Stel.Core.Funs
open Aeneas Aeneas.Std Result
open stel_core.core_root.mem (BlockAllocator)
open stel_core.core_root.mem.BlockAllocator
open core.result.Result (Ok Err)

namespace Stel.Bitmap

/-- The bitmap has a bit for this many blocks. -/
def capacity : Nat := 16384

/-- A block is 2 MiB. -/
def blockBytes : Nat := 2097152

/-- Block `b` is free in `a`: it has a bit, and the bit is clear. -/
def free (a : BlockAllocator) (b : Nat) : Prop :=
  b < capacity ∧ (a.bitmap.val[b / 64]!).val.testBit (b % 64) = false

/-- `a` is sound: its free blocks all lie below its total, and its free count is
how many they are. -/
structure sound (a : BlockAllocator) : Prop where
  total : a.total_blocks.val ≤ capacity
  below : ∀ b, free a b → b < a.total_blocks.val
  count : a.free_blocks.val = {b | free a b}.ncard

/-- `a'` is `a` with exactly the blocks in `p` free, and is sound. -/
def becomes (a a' : BlockAllocator) (p : Nat → Prop) : Prop :=
  sound a' ∧ a'.total_blocks = a.total_blocks ∧ ∀ b, free a' b ↔ p b

/-- Every way into the bitmap keeps it sound and frees or takes exactly the
blocks it says. So a block is handed out only while free and is then not free;
nothing but `free_block` of that block, or `init`, frees it again; and no block
at or past the total, or one reserved, is ever handed out. -/
structure Contract : Prop where
  /-- A new bitmap is sound and has no blocks. -/
  new : ∃ a, new = ok a ∧ sound a ∧ a.total_blocks.val = 0
  /-- `init` with room for 1 to `capacity` whole blocks gives exactly those, all
  free. Any other size is refused as hardware not supported and changes
  nothing. -/
  init : ∀ a (bytes : U64), ∃ r a', init a bytes = ok (r, a') ∧
    let n := bytes.val / blockBytes
    match r with
    | Ok _ => 0 < n ∧ n ≤ capacity ∧ sound a' ∧ a'.total_blocks.val = n ∧ ∀ b, free a' b ↔ b < n
    | Err e => a' = a ∧ e.kind = .UnsupportedHardware ∧ (n = 0 ∨ capacity < n)
  /-- `reserve_range` takes every block that holds a byte of the range. -/
  reserve_range : ∀ a (offset len : U64), sound a → ∃ a', reserve_range a offset len = ok a' ∧
    becomes a a' fun b =>
      free a b ∧ ¬∃ x, offset.val ≤ x ∧ x < offset.val + len.val ∧ x / blockBytes = b
  /-- `alloc_block` takes one free block and returns it, and fails, out of
  vram, only when none is free. -/
  alloc_block : ∀ a, sound a → ∃ r a', alloc_block a = ok (r, a') ∧
    match r with
    | Ok b => free a b.val ∧ becomes a a' fun c => free a c ∧ c ≠ b.val
    | Err e => e.kind = .OutOfVram ∧ a' = a ∧ ∀ c, ¬free a c
  /-- `alloc_contiguous` takes `n` free blocks in a row and returns the first.
  It refuses a count of zero as an invalid argument, and fails out of vram
  only when no `n` in a row are free. -/
  alloc_contiguous : ∀ a (n : U32), sound a → ∃ r a', alloc_contiguous a n = ok (r, a') ∧
    match r with
    | Ok b => 0 < n.val ∧ (∀ c, b.val ≤ c → c < b.val + n.val → free a c) ∧
      becomes a a' fun c => free a c ∧ ¬(b.val ≤ c ∧ c < b.val + n.val)
    | Err e => a' = a ∧ if n.val = 0 then e.kind = .InvalidArgument
      else e.kind = .OutOfVram ∧ ∀ s, ∃ c, s ≤ c ∧ c < s + n.val ∧ ¬free a c
  /-- `free_block` frees that block, if it is below the total, and no other. -/
  free_block : ∀ a (b : U32), sound a → ∃ a', free_block a b = ok a' ∧
    becomes a a' fun c => free a c ∨ (c = b.val ∧ c < a.total_blocks.val)
  /-- `is_used` says whether a block is not free. -/
  is_used : ∀ a (b : U32), sound a → ∃ r, is_used a b = ok r ∧ (r = true ↔ ¬free a b.val)
  /-- `free_blocks` is how many blocks are free. -/
  free_blocks : ∀ a, sound a → ∃ r, impl.free_blocks a = ok r ∧ r.val = {b | free a b}.ncard
  /-- `free_bytes` is the bytes in the free blocks. -/
  free_bytes : ∀ a, sound a → ∃ r, free_bytes a = ok r ∧
    r.val = {b | free a b}.ncard * blockBytes

end Stel.Bitmap
