import Stel.Bitmap
import Stel.BitsProof
open Aeneas Aeneas.Std Result
open stel_core.core_root.mem (BlockAllocator)
open stel_core.core_root.mem.BlockAllocator
open stel_core.core_root.mem
open stel_core.core_root.bits (Bits)
open core.result.Result (Ok Err)

namespace Stel.Bitmap

/-! The blocks of a bitmap. -/

theorem width : (256#usize).val * 64 < 2 ^ 32 := by scalar_tac

theorem free_finite (a : BlockAllocator) : {b | free a b}.Finite :=
  (Set.finite_Iio capacity).subset fun b h => by
    have := h.1; show b < 16384; scalar_tac

/-- Slots whose free ones all lie below the total make a sound bitmap of the
blocks they free. -/
theorem becomes_bits (a : BlockAllocator) (s : Bits 256#usize) (p : Nat → Prop) (h : sound a)
    (hc : ∀ c, Stel.Bits.free s c ↔ p c) (hp : ∀ c, p c → c < a.total_blocks.val) :
    becomes a { a with bits := s } p :=
  ⟨⟨h.total, fun b hb => hp b ((hc b).1 hb)⟩, rfl, hc⟩

/-! A run of blocks. -/

theorem reserve_range_loop_spec (a : BlockAllocator) (r : core.ops.range.Range U32)
    (hr : r.start.val ≤ r.end.val) :
    reserve_range_loop r a.bits ⦃ s =>
      ∀ c, Stel.Bits.free s c ↔ free a c ∧ ¬(r.start.val ≤ c ∧ c < r.end.val) ⦄ := by
  unfold reserve_range_loop
  apply loop.spec_decr_nat (measure := fun p => p.1.end.val - p.1.start.val)
    (inv := fun p => p.1.end = r.end ∧ r.start.val ≤ p.1.start.val ∧
      p.1.start.val ≤ r.end.val ∧
      ∀ c, Stel.Bits.free p.2 c ↔ free a c ∧ ¬(r.start.val ≤ c ∧ c < p.1.start.val))
  · rintro ⟨it, s⟩ ⟨he, hs1, hs2, hb⟩
    simp only at he hs1 hs2 hb ⊢
    unfold reserve_range_loop.body
    step as ⟨o, it', hn, he'⟩
    split at hn
    · obtain ⟨rfl, hst⟩ := hn
      simp only
      step with Stel.Bits.set_spec s it.start as ⟨s', hs'⟩
      have hst : it'.start.val = it.start.val + 1 := hst
      have he3 : it.end.val = r.end.val := by rw [he]
      have he2 : it'.end.val = r.end.val := by rw [he', he]
      refine ⟨by rw [he', he], by omega, by omega, fun c => ?_, by omega⟩
      rw [hs' c, hb c, hst]
      constructor
      · rintro ⟨⟨hf, hn⟩, hne⟩
        exact ⟨hf, fun ⟨h1, h2⟩ => if hc : c < it.start.val then hn ⟨h1, hc⟩ else hne (by omega)⟩
      · rintro ⟨hf, hn⟩
        exact ⟨⟨hf, fun ⟨h1, h2⟩ => hn ⟨h1, by omega⟩⟩, fun e => hn ⟨by omega, by omega⟩⟩
    · obtain ⟨rfl, hst⟩ := hn
      simp only [WP.spec_ok]
      have : it.start.val = r.end.val := by rw [he] at *; omega
      rwa [this] at hb
  · exact ⟨rfl, le_rfl, hr, fun c => ⟨fun hf => ⟨hf, fun ⟨h1, h2⟩ => by simp only at h2; omega⟩,
      And.left⟩⟩

theorem range_blocks (off len e z c total : Nat) (hlen : 0 < len)
    (he : e = min (2 ^ 64 - 1) (off + len)) (hz1 : e ≤ z * 2097152)
    (hz2 : z * 2097152 < e + 2097152) (hc : c < total) (ht : total ≤ 16384) :
    (min (off / 2097152) total ≤ c ∧ c < min z total) ↔
      ∃ x, off ≤ x ∧ x < off + len ∧ x / 2097152 = c := by
  constructor
  · intro _
    exact ⟨max off (c * 2097152), by omega, by omega, by omega⟩
  · rintro ⟨x, _, _, _⟩
    omega

theorem lift_spec {α : Type} (x : α) : lift x ⦃ y => y = x ⦄ := by
  simp only [lift, WP.spec_ok]

@[step]
theorem block_size : BLOCK_SIZE ⦃ x => x.val = 2097152 ⦄ := by
  unfold BLOCK_SIZE
  step as ⟨i, hi⟩
  step as ⟨j, hj⟩
  scalar_tac

@[step]
theorem max_blocks : MAX_BLOCKS ⦃ x => x.val = 16384 ⦄ := by
  unfold MAX_BLOCKS BITMAP_WORDS
  step as ⟨i, hi⟩
  scalar_tac

theorem reserve_range_spec(a : BlockAllocator) (offset len : U64) (h : sound a) :
    reserve_range a offset len ⦃ a' => becomes a a' fun b =>
      free a b ∧ ¬∃ x, offset.val ≤ x ∧ x < offset.val + len.val ∧ x / blockBytes = b ⦄ := by
  unfold reserve_range
  have hcap := h.total
  unfold capacity at hcap
  split
  · rename_i h0
    simp only [WP.spec_ok]
    refine ⟨h, rfl, fun c => ⟨fun hc => ⟨hc, fun ⟨x, _, _, _⟩ => by scalar_tac⟩, And.left⟩⟩
  split
  · rename_i h0 h1
    simp only [WP.spec_ok]
    refine ⟨h, rfl, fun c => ⟨fun hc => ?_, And.left⟩⟩
    have := h.below c hc
    scalar_tac
  rename_i h0 h1
  step with lift_spec as ⟨e, he⟩
  step as ⟨bs, hbs⟩
  step as ⟨i1, hi1⟩
  step as ⟨i2, hi2⟩
  step as ⟨i3, hi3⟩
  step as ⟨first, hfirst⟩
  step with core.num.U64.div_ceil.spec_bounds as ⟨i4, hz1, hz2⟩
  step as ⟨i5, hi5⟩
  step as ⟨i6, hi6⟩
  step as ⟨last, hlast⟩
  rw [hbs] at hz1 hz2 hi1
  have hev : e.val = min (2 ^ 64 - 1) (offset.val + len.val) := by
    rw [he]
    show (BitVec.ofNat 64 (min (UScalar.max .U64) (offset.val + len.val))).toNat = _
    have : UScalar.max .U64 = 2 ^ 64 - 1 := by scalar_tac
    rw [BitVec.toNat_ofNat, this]
    omega
  have h2 : i2.val = a.total_blocks.val := by rw [hi2, U32.cast_U64_val_eq]
  have h5 : i5.val = a.total_blocks.val := by rw [hi5, U32.cast_U64_val_eq]
  have h3 : i3.val = min i1.val i2.val := by rw [hi3]; simp
  have h6 : i6.val = min i4.val i5.val := by rw [hi6]; simp
  have hf : first.val = i3.val := by
    rw [hfirst, UScalar.cast_val_eq]
    exact Nat.mod_eq_of_lt (by show _ < 2 ^ 32; omega)
  have hl : last.val = i6.val := by
    rw [hlast, UScalar.cast_val_eq]
    exact Nat.mod_eq_of_lt (by show _ < 2 ^ 32; omega)
  have hlen : 0 < len.val := by scalar_tac
  step with reserve_range_loop_spec a ⟨first, last⟩ (by show first.val ≤ last.val; omega)
    as ⟨s, hc⟩
  refine becomes_bits a s _ h (fun c => (hc c).trans (and_congr_right fun hfc => not_congr ?_))
    fun c hc => h.below c hc.1
  have hct := h.below c hfc
  show _ ↔ ∃ x, offset.val ≤ x ∧ x < offset.val + len.val ∧ x / 2097152 = c
  rw [← range_blocks offset.val len.val e.val i4.val c a.total_blocks.val hlen hev hz1 hz2 hct hcap]
  simp only [hf, hl, h3, h6, h2, h5, hi1]

/-! The free count. -/

theorem free_blocks_spec (a : BlockAllocator) :
    free_blocks a ⦃ r => r.val = {b | free a b}.ncard ⦄ := by
  unfold free_blocks
  exact Stel.Bits.count_clear_spec a.bits width

@[step]
theorem exhausted_spec (a : BlockAllocator) (n : U32) :
    exhausted a n ⦃ e => e.kind = .OutOfVram ⦄ := by
  unfold exhausted
  step with free_blocks_spec a as ⟨i, hi⟩
  unfold stel_core.core_root.error.ErrorKind.at stel_core.core_root.error.Error.impl.want
  simp [stel_core.U8.Insts.Stel_coreCore_rootErrorWord.word,
    stel_core.U32.Insts.Stel_coreCore_rootErrorWord.word]

theorem free_bytes_spec (a : BlockAllocator) :
    free_bytes a ⦃ r => r.val = {b | free a b}.ncard * blockBytes ⦄ := by
  unfold free_bytes
  have hs : BLOCK_SHIFT.val = 21 := by unfold BLOCK_SHIFT; rfl
  step with free_blocks_spec a as ⟨n, hn⟩
  step as ⟨i, hi⟩
  step as ⟨r, hr⟩
  rw [hr, hi, U32.cast_U64_val_eq, hs, ← hn, Nat.shiftLeft_eq]
  unfold blockBytes
  exact Nat.mod_eq_of_lt (by scalar_tac)

/-! One block. -/

theorem alloc_block_spec (a : BlockAllocator) (h : sound a) :
    alloc_block a ⦃ r a' =>
      match r with
      | Ok b => free a b.val ∧ becomes a a' fun c => free a c ∧ c ≠ b.val
      | Err e => e.kind = .OutOfVram ∧ a' = a ∧ ∀ c, ¬free a c ⦄ := by
  unfold alloc_block
  step with Stel.Bits.first_clear_spec a.bits 0#u32 a.total_blocks width as ⟨o, ho⟩
  cases o with
  | none =>
    simp only at ho ⊢
    step as ⟨e, he⟩
    exact ⟨he, fun c hc => ho c (by simp) (h.below c hc) hc⟩
  | some x =>
    simp only at ho ⊢
    obtain ⟨_, _, hxf, _⟩ := ho
    step with Stel.Bits.set_spec a.bits x as ⟨s, hs⟩
    exact ⟨hxf, becomes_bits a s _ h hs fun c hc => h.below c hc.1⟩

theorem free_block_spec (a : BlockAllocator) (b : U32) (h : sound a) :
    free_block a b ⦃ a' =>
      becomes a a' fun c => free a c ∨ (c = b.val ∧ c < a.total_blocks.val) ⦄ := by
  unfold free_block
  have hcap := h.total
  unfold capacity at hcap
  split
  · rename_i hb
    step with Stel.Bits.clear_spec a.bits b as ⟨s, hs⟩
    refine becomes_bits a s _ h (fun c => (hs c).trans (or_congr_right
      ⟨fun ⟨e, _⟩ => ⟨e, by subst e; scalar_tac⟩, fun ⟨e, _⟩ => ⟨e, by subst e; scalar_tac⟩⟩))
      fun c hc => hc.elim (h.below c) And.right
  · rename_i hb
    simp only [WP.spec_ok]
    exact ⟨h, rfl, fun c => ⟨Or.inl, fun hc => hc.elim id fun ⟨e, lt⟩ => by scalar_tac⟩⟩

theorem is_used_spec (a : BlockAllocator) (b : U32) :
    is_used a b ⦃ r => r = true ↔ ¬free a b.val ⦄ := by
  unfold is_used
  exact Stel.Bits.is_set_spec a.bits b

/-! Free blocks in a row. -/

theorem mark_loops_eq : alloc_contiguous_loop0_loop0 = reserve_range_loop := by
  funext it s
  unfold alloc_contiguous_loop0_loop0 reserve_range_loop
  rfl

theorem alloc_contiguous_loop_spec (a : BlockAllocator) (h : sound a) (n : U32) (hn : 0 < n.val) :
    alloc_contiguous_loop0 ⟨0#u32, a.total_blocks⟩ a.total_blocks a.bits n
      0#u32 0#u32 ⦃ r s =>
      match r with
      | Ok b => (∀ c, b.val ≤ c → c < b.val + n.val → free a c) ∧
        ∀ c, Stel.Bits.free s c ↔ free a c ∧ ¬(b.val ≤ c ∧ c < b.val + n.val)
      | Err e => e.kind = .OutOfVram ∧ s = a.bits ∧ ∀ s, ∃ c, s ≤ c ∧ c < s + n.val ∧ ¬free a c ⦄ := by
  unfold alloc_contiguous_loop0
  have hcap := h.total
  unfold capacity at hcap
  apply loop.spec_decr_nat
    (measure := fun (p : core.ops.range.Range U32 × U32 × U32) => p.1.end.val - p.1.start.val)
    (inv := fun p => p.1.end = a.total_blocks ∧ p.1.start.val ≤ a.total_blocks.val ∧
      p.2.2.val < n.val ∧ p.2.2.val ≤ p.1.start.val ∧
      (∀ c, p.1.start.val - p.2.2.val ≤ c → c < p.1.start.val → free a c) ∧
      (0 < p.2.2.val → p.2.1.val = p.1.start.val - p.2.2.val) ∧
      (p.2.2.val < p.1.start.val → ¬free a (p.1.start.val - p.2.2.val - 1)) ∧
      ∀ s, s + n.val ≤ p.1.start.val → ∃ c, s ≤ c ∧ c < s + n.val ∧ ¬free a c)
  · rintro ⟨it, rs, rl⟩ ⟨he, hst, hrl, hrs, hrun, hrs', hmax, hwin⟩
    simp only at he hst hrl hrs hrun hrs' hmax hwin ⊢
    unfold alloc_contiguous_loop0.body
    have he3 : it.end.val = a.total_blocks.val := by rw [he]
    step as ⟨o, it', hnx, he'⟩
    have he2 : it'.end.val = a.total_blocks.val := by rw [he', he]
    split at hnx
    · obtain ⟨rfl, hst'⟩ := hnx
      have hst' : it'.start.val = it.start.val + 1 := hst'
      simp only
      step with Stel.Bits.is_set_spec a.bits it.start as ⟨b, hb⟩
      split
      · rename_i hbt
        have hnf := hb.1 hbt
        simp only [WP.spec_ok]
        refine ⟨by rw [he', he], by omega, hn, by show 0 ≤ _; omega, fun c _ _ => ?_,
          fun h0 => absurd h0 (by simp), fun _ => ?_, fun s hs => ?_, by omega⟩
        · exfalso; simp at *; omega
        · simpa [hst', free] using hnf
        · by_cases hs' : s + n.val ≤ it.start.val
          · exact hwin s hs'
          · exact ⟨it.start.val, by omega, by omega, hnf⟩
      · rename_i hbf
        have hfr : free a it.start.val := by
          by_contra hc; exact hbf (hb.2 hc)
        have hrun' : ∀ c, it.start.val - rl.val ≤ c → c < it.start.val + 1 → free a c := by
          intro c h1 h2
          by_cases hc : c < it.start.val
          · exact hrun c h1 hc
          · rw [show c = it.start.val by omega]; exact hfr
        obtain ⟨rs1, hrs1e, hrs1⟩ : ∃ rs1 : U32,
            (if rl = 0#u32 then ok it.start else ok rs : Result U32) = ok rs1 ∧
            rs1.val = it.start.val - rl.val := by
          split
          · rename_i h0; exact ⟨_, rfl, by scalar_tac⟩
          · rename_i h0; exact ⟨_, rfl, hrs' (by scalar_tac)⟩
        rw [hrs1e]
        step as ⟨rl1, hrl1⟩
        split
        · rename_i heq
          have heqv : rl1.val = n.val := by rw [heq]
          step as ⟨i2, hi2⟩
          rw [mark_loops_eq]
          step with reserve_range_loop_spec a ⟨rs1, i2⟩ (by show rs1.val ≤ i2.val; omega)
            as ⟨a', hb'⟩
          refine ⟨fun c h1 h2 => hrun' c (by omega) (by omega), ?_⟩
          simpa [hi2] using hb'
        · rename_i hne
          have : rl1.val ≠ n.val := fun e => hne (by scalar_tac)
          simp only [WP.spec_ok]
          refine ⟨by rw [he', he], by omega, by omega, by omega,
            fun c h1 h2 => hrun' c (by omega) (by omega), fun _ => by omega, fun hlt => ?_,
            fun s hs => ?_, by omega⟩
          · rw [show it'.start.val - rl1.val - 1 = it.start.val - rl.val - 1 by omega]
            exact hmax (by omega)
          · by_cases hs' : s + n.val ≤ it.start.val
            · exact hwin s hs'
            · exact ⟨it.start.val - rl.val - 1, by omega, by omega, hmax (by omega)⟩
    · obtain ⟨rfl, hst'⟩ := hnx
      simp only
      step as ⟨e, he⟩
      refine ⟨he, fun s => ?_⟩
      by_cases hs : s + n.val ≤ it.start.val
      · exact hwin s hs
      · exact ⟨max s a.total_blocks.val, by omega, by omega,
          fun hf => by have := h.below _ hf; omega⟩
  · exact ⟨rfl, Nat.zero_le _, hn, le_rfl, fun c _ hc => absurd hc (by simp),
      fun h0 => absurd h0 (by simp), fun h0 => absurd h0 (by simp), fun s hs => by
        simp at hs; omega⟩


theorem alloc_contiguous_spec (a : BlockAllocator) (n : U32) (h : sound a) :
    alloc_contiguous a n ⦃ r a' =>
      match r with
      | Ok b => 0 < n.val ∧ (∀ c, b.val ≤ c → c < b.val + n.val → free a c) ∧
        becomes a a' fun c => free a c ∧ ¬(b.val ≤ c ∧ c < b.val + n.val)
      | Err e => a' = a ∧ if n.val = 0 then e.kind = .InvalidArgument
        else e.kind = .OutOfVram ∧ ∀ s, ∃ c, s ≤ c ∧ c < s + n.val ∧ ¬free a c ⦄ := by
  unfold alloc_contiguous
  split
  · rename_i h0
    simp [stel_core.core_root.error.ErrorKind.at,
      stel_core.U8.Insts.Stel_coreCore_rootErrorWord.word,
      stel_core.U32.Insts.Stel_coreCore_rootErrorWord.word, h0]
  split
  · rename_i h0 h1
    apply WP.spec_mono (alloc_block_spec a h)
    rintro ⟨r, a'⟩ hr
    cases r with
    | Ok b =>
      obtain ⟨hf, hs, ht, hc⟩ := hr
      refine ⟨by scalar_tac, fun c h1 h2 => ?_, hs, ht, fun c => (hc c).trans ?_⟩
      · rw [show c = b.val by scalar_tac]; exact hf
      · exact and_congr_right fun _ => by scalar_tac
    | Err e =>
      obtain ⟨hk, rfl, hn⟩ := hr
      refine ⟨rfl, ?_⟩
      simp only [show n.val ≠ 0 by scalar_tac, ↓reduceIte]
      exact ⟨hk, fun s => ⟨s, le_rfl, by scalar_tac, hn s⟩⟩
  · rename_i h0 h1
    step with alloc_contiguous_loop_spec a h n (by scalar_tac) as ⟨r, s, hr⟩
    cases r with
    | Ok b => exact ⟨by scalar_tac, hr.1, becomes_bits a s _ h hr.2 fun c hc => h.below c hc.1⟩
    | Err e =>
      obtain ⟨hk, rfl, hn⟩ := hr
      refine ⟨rfl, ?_⟩
      simp only [show n.val ≠ 0 by scalar_tac, ↓reduceIte]
      exact ⟨hk, hn⟩

/-! A fresh bitmap. -/

theorem init_spec (a : BlockAllocator) (bytes : U64) :
    init a bytes ⦃ r a' =>
      let n := bytes.val / blockBytes
      match r with
      | Ok _ => 0 < n ∧ n ≤ capacity ∧ sound a' ∧ a'.total_blocks.val = n ∧
        ∀ b, free a' b ↔ b < n
      | Err e => a' = a ∧ e.kind = .UnsupportedHardware ∧ (n = 0 ∨ capacity < n) ⦄ := by
  unfold init
  simp only [stel_core.core_root.error.ErrorKind.at,
    stel_core.core_root.error.Error.impl.want,
    stel_core.U8.Insts.Stel_coreCore_rootErrorWord.word,
    stel_core.U64.Insts.Stel_coreCore_rootErrorWord.word,
    stel_core.Usize.Insts.Stel_coreCore_rootErrorWord.word]
  step as ⟨bs, hbs⟩
  step as ⟨blocks, hblocks⟩
  rw [hbs] at hblocks
  split
  · rename_i h0
    step as ⟨i1, hi1⟩
    left
    show bytes.val / 2097152 = 0
    rw [← hblocks]; scalar_tac
  · rename_i h0
    step as ⟨i1, hi1⟩
    step as ⟨i2, hi2⟩
    have h2 : i2.val = 16384 := by
      rw [hi2, UScalar.cast_val_eq, hi1]; rfl
    have hn : bytes.val / blockBytes = blocks.val := hblocks.symm
    split
    · rename_i h1
      simp only [WP.spec_ok]
      refine ⟨rfl, rfl, Or.inr ?_⟩
      rw [hn]; unfold capacity; scalar_tac
    · rename_i h1
      have hb1 : blocks.val ≤ 16384 := by scalar_tac
      have hb0 : 0 < blocks.val := by scalar_tac
      step as ⟨t, ht⟩
      have htv : t.val = blocks.val := by
        rw [ht, UScalar.cast_val_eq]
        exact Nat.mod_eq_of_lt (by show _ < 2 ^ 32; omega)
      step with Stel.Bits.clear_below_spec 256#usize t width as ⟨s, hs⟩
      have hfr : ∀ b, Stel.Bits.free s b ↔ b < blocks.val := fun b => by
        rw [hs b, htv]
        exact ⟨And.left, fun hb => ⟨hb, by scalar_tac⟩⟩
      rw [hn]
      exact ⟨hb0, hb1, ⟨by show t.val ≤ 16384; omega,
        fun b hb => by show b < t.val; rw [htv]; exact (hfr b).1 hb⟩, htv, hfr⟩


theorem new_spec : ∃ a, new = ok a ∧ sound a ∧ a.total_blocks.val = 0 := by
  obtain ⟨s, e, hs⟩ := Stel.Bits.returns (Stel.Bits.clear_below_spec 256#usize 0#u32 width)
  refine ⟨⟨0#u32, s⟩, by unfold new; rw [e, bind_ok], ⟨by simp [capacity], fun b hb => ?_⟩, rfl⟩
  have := ((hs b).1 hb).1
  simp at this

/-! The contract. -/

theorem contract : Contract where
  new := new_spec
  init a bytes := by
    obtain ⟨⟨r, a'⟩, e, h⟩ := Stel.Bits.returns (init_spec a bytes)
    exact ⟨r, a', e, h⟩
  reserve_range a offset len h := Stel.Bits.returns (reserve_range_spec a offset len h)
  alloc_block a h := by
    obtain ⟨⟨r, a'⟩, e, h⟩ := Stel.Bits.returns (alloc_block_spec a h)
    exact ⟨r, a', e, h⟩
  alloc_contiguous a n h := by
    obtain ⟨⟨r, a'⟩, e, h⟩ := Stel.Bits.returns (alloc_contiguous_spec a n h)
    exact ⟨r, a', e, h⟩
  free_block a b h := Stel.Bits.returns (free_block_spec a b h)
  is_used a b _ := Stel.Bits.returns (is_used_spec a b)
  free_blocks a _ := Stel.Bits.returns (free_blocks_spec a)
  free_bytes a _ := Stel.Bits.returns (free_bytes_spec a)

/-- info: 'Stel.Bitmap.contract' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms contract

end Stel.Bitmap
