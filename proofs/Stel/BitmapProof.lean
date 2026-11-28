import Stel.Bitmap
open Aeneas Aeneas.Std Result
open stel_core.core_root.mem (BlockAllocator)
open stel_core.core_root.mem.BlockAllocator
open stel_core.core_root.mem
open core.result.Result (Ok Err)

namespace Stel.Bitmap

/-! The bits of a word. -/

theorem and_bit_eq_zero (w m : U64) (k : Nat) (hm : m.val = 2 ^ k) :
    w &&& m = 0#u64 ↔ w.val.testBit k = false := by
  rw [UScalar.eq_equiv, UScalar.val_and, hm, Nat.and_two_pow]
  cases (w.val).testBit k <;> simp

theorem or_bit (w m : U64) (k j : Nat) (hm : m.val = 2 ^ k) :
    (w ||| m).val.testBit j = (w.val.testBit j || decide (j = k)) := by
  rw [UScalar.val_or, Nat.testBit_or, hm, Nat.testBit_two_pow]
  simp only [eq_comm]

theorem not_bit (w : U64) (j : Nat) (hj : j < 64) :
    (~~~w).val.testBit j = !w.val.testBit j := by
  have h (x : U64) : x.val.testBit j = x.bv.getLsbD j := rfl
  rw [h, h]
  show (~~~w.bv).getLsbD j = _
  rw [BitVec.getLsbD_not]
  simp [hj]

theorem and_not_bit (w m : U64) (k j : Nat) (hj : j < 64) (hm : m.val = 2 ^ k) :
    (w &&& ~~~m).val.testBit j = (w.val.testBit j && !decide (j = k)) := by
  rw [UScalar.val_and, Nat.testBit_and, not_bit m j hj, hm, Nat.testBit_two_pow]
  simp only [eq_comm]

/-! The blocks of a bitmap. -/

theorem free_finite (a : BlockAllocator) : {b | free a b}.Finite :=
  (Set.finite_Iio capacity).subset fun _ h => h.1

theorem free_set (a : BlockAllocator) (fb : U32) (wi : Usize) (w' : U64) (k : Nat) (v : Bool)
    (hk : k < capacity) (hwi : wi.val = k / 64)
    (hw : ∀ j < 64, w'.val.testBit j =
      if j = k % 64 then v else (a.bitmap.val[k / 64]!).val.testBit j) (c : Nat) :
    free { a with free_blocks := fb, bitmap := a.bitmap.set wi w' } c ↔
      if c = k then v = false else free a c := by
  unfold free capacity at *
  have hlen : a.bitmap.val.length = 256 := by scalar_tac
  by_cases hc : c / 64 = k / 64
  · have hset : (a.bitmap.set wi w').val[c / 64]! = w' := by
      simp only [Array.set_val_eq, hwi, hc, List.getElem!_eq_getElem?_getD]
      rw [List.getElem?_set_self (by omega)]; rfl
    rw [hset, hw (c % 64) (Nat.mod_lt _ (by decide))]
    by_cases hm : c % 64 = k % 64
    · have : c = k := by omega
      simp [this, hk]
    · have : c ≠ k := fun h => hm (by rw [h])
      simp [hm, this, hc]
  · have hset : (a.bitmap.set wi w').val[c / 64]! = a.bitmap.val[c / 64]! := by
      simp only [Array.set_val_eq, hwi, List.getElem!_eq_getElem?_getD]
      rw [List.getElem?_set_ne (fun h => hc h.symm)]
    have : c ≠ k := fun h => hc (by rw [h])
    simp only [hset, this, ite_false]

theorem sound_take (a a' : BlockAllocator) (k : Nat) (h : sound a) (hk : free a k)
    (ht : a'.total_blocks = a.total_blocks) (hf : a'.free_blocks.val + 1 = a.free_blocks.val)
    (hc : ∀ c, free a' c ↔ free a c ∧ c ≠ k) :
    becomes a a' fun c => free a c ∧ c ≠ k := by
  refine ⟨⟨ht ▸ h.total, fun b hb => ht ▸ h.below b ((hc b).1 hb).1, ?_⟩, ht, hc⟩
  rw [show {c | free a' c} = {c | free a c} \ {k} by ext c; simp [hc c]]
  have := Set.ncard_sdiff_singleton_add_one (s := {c | free a c}) hk (free_finite a)
  have := h.count
  omega

theorem sound_give (a a' : BlockAllocator) (k : Nat) (h : sound a) (hk : ¬free a k)
    (hkt : k < a.total_blocks.val)
    (ht : a'.total_blocks = a.total_blocks) (hf : a'.free_blocks.val = a.free_blocks.val + 1)
    (hc : ∀ c, free a' c ↔ free a c ∨ c = k) :
    becomes a a' fun c => free a c ∨ c = k := by
  refine ⟨⟨ht ▸ h.total, fun b hb => ?_, ?_⟩, ht, hc⟩
  · rcases (hc b).1 hb with hb | hb
    · exact ht ▸ h.below b hb
    · exact ht ▸ hb ▸ hkt
  · rw [show {c | free a' c} = insert k {c | free a c} by ext c; simp [hc c, or_comm]]
    have := Set.ncard_insert_of_notMem (s := {c | free a c}) hk (free_finite a)
    have := h.count
    omega

theorem trailing_zeros_bit (x : U64) (hx : x ≠ 0#u64) :
    ∃ t, core.num.U64.trailing_zeros x = ok t ∧ t.val < 64 ∧ x.val.testBit t.val = true := by
  have hx0 : x.val ≠ 0 := fun h => hx (by scalar_tac)
  have hlt : x.val < 2 ^ 64 := by scalar_tac
  set n := Nat.findGreatest (fun n => 2 ^ n ∣ x.val) 64 with hn
  have hdvd : 2 ^ n ∣ x.val :=
    Nat.findGreatest_spec (P := fun n => 2 ^ n ∣ x.val) (Nat.zero_le 64) (one_dvd _)
  have hn64 : n < 64 := by
    by_contra hge
    have := Nat.le_of_dvd (Nat.pos_of_ne_zero hx0) hdvd
    have := Nat.pow_le_pow_right (n := 2) (by decide) (Nat.le_of_not_lt hge)
    omega
  have hnot : ¬2 ^ (n + 1) ∣ x.val :=
    Nat.findGreatest_is_greatest (P := fun n => 2 ^ n ∣ x.val) (Nat.lt_succ_self n) hn64
  have hval : (⟨BitVec.ofNat 32 n⟩ : U32).val = n := by
    show (BitVec.ofNat 32 n).toNat = n
    simp; omega
  refine ⟨⟨BitVec.ofNat 32 n⟩, rfl, by omega, ?_⟩
  rw [hval, Nat.testBit_eq_decide_div_mod_eq]
  obtain ⟨q, hq⟩ := hdvd
  rw [hq, Nat.mul_div_cancel_left _ (Nat.two_pow_pos n)]
  have : ¬2 ∣ q := fun ⟨r, hr⟩ => hnot ⟨r, by rw [hq, hr, pow_succ]; ring⟩
  simp; omega

/-! One block. -/

theorem bit_val (k : Nat) (hk : k < 64) : 1 <<< k % U64.size = 2 ^ k := by
  rw [Nat.one_shiftLeft, Nat.mod_eq_of_lt]
  have := Nat.pow_lt_pow_right (by decide : 1 < 2) hk
  scalar_tac

theorem word_at (a : BlockAllocator) (wi : Usize) (k : Nat)
    (hwv : wi.val = k / 64) (h : wi.val < a.bitmap.val.length) :
    a.bitmap.val[wi.val] = a.bitmap.val[k / 64]! := by
  simp only [hwv, List.getElem!_eq_getElem?_getD]
  rw [List.getElem?_eq_getElem (by omega)]; rfl

theorem mark_used_spec (a : BlockAllocator) (b : U32) (h : sound a) :
    mark_used a b ⦃ a' => becomes a a' fun c => free a c ∧ c ≠ b.val ⦄ := by
  unfold mark_used
  split
  · rename_i hb
    simp only [WP.spec_ok]
    exact ⟨h, rfl, fun c => ⟨fun hc => ⟨hc, fun e => by have := h.below c hc; scalar_tac⟩,
      fun hc => hc.1⟩⟩
  · rename_i hb
    have hcap := h.total
    unfold capacity at hcap
    step as ⟨i, hi⟩
    step as ⟨wi, hwi⟩
    have hwv : wi.val = b.val / 64 := by rw [hwi, U32.cast_Usize_val_eq, hi]
    have hbt : b.val < 16384 := by scalar_tac
    step as ⟨i1, hi1⟩
    step as ⟨mask, hmask⟩
    rw [hi1, bit_val _ (Nat.mod_lt _ (by decide))] at hmask
    step as ⟨w, hw⟩
    step as ⟨x, hx⟩
    rw [word_at a wi b.val hwv (by scalar_tac)] at hw
    have hfr : free a b.val ↔ x = 0#u64 := by
      rw [(UScalar.eq_equiv _ _).2 hx, and_bit_eq_zero w mask _ hmask, hw]
      exact ⟨fun h => h.2, fun h => ⟨hbt, h⟩⟩
    split
    · rename_i hx0
      have hpos : 0 < a.free_blocks.val := by
        rw [h.count]; exact (Set.ncard_pos (free_finite a)).2 ⟨_, hfr.2 hx0⟩
      step as ⟨w', hw'⟩
      step as ⟨bm, hbm⟩
      step as ⟨fb, hfb⟩
      refine sound_take a _ b.val h (hfr.2 hx0) rfl (by show fb.val + 1 = _; omega) fun c => ?_
      rw [hbm, free_set a fb wi w' b.val true hbt hwv (fun j _ => ?_) c]
      · by_cases hc : c = b.val <;> simp [hc, hfr.2 hx0]
      · rw [hw', or_bit w mask _ j hmask, hw]
        by_cases hj : j = b.val % 64 <;> simp [hj]
    · rename_i hx0
      simp only [WP.spec_ok]
      exact ⟨h, rfl, fun c => ⟨fun hc => ⟨hc, fun e => hx0 (hfr.1 (e ▸ hc))⟩, And.left⟩⟩

theorem count_le (a : BlockAllocator) (h : sound a) : a.free_blocks.val ≤ 16384 := by
  have : (Set.Iio capacity).ncard = 16384 := by
    rw [← Finset.coe_range, Set.ncard_coe_finset, Finset.card_range]; rfl
  rw [h.count, ← this]
  exact Set.ncard_le_ncard (fun _ hb => hb.1) (Set.finite_Iio _)

theorem is_used_spec (a : BlockAllocator) (b : U32) (h : sound a) :
    is_used a b ⦃ r => r = true ↔ ¬free a b.val ⦄ := by
  unfold is_used
  split
  · rename_i hb
    simp only [WP.spec_ok, true_iff]
    exact fun hf => by have := h.below _ hf; scalar_tac
  · rename_i hb
    have hcap := h.total
    unfold capacity at hcap
    step as ⟨i, hi⟩
    step as ⟨wi, hwi⟩
    have hwv : wi.val = b.val / 64 := by rw [hwi, U32.cast_Usize_val_eq, hi]
    have hbt : b.val < 16384 := by scalar_tac
    step as ⟨i1, hi1⟩
    step as ⟨mask, hmask⟩
    rw [hi1, bit_val _ (Nat.mod_lt _ (by decide))] at hmask
    step as ⟨w, hw⟩
    step as ⟨x, hx⟩
    rw [word_at a wi b.val hwv (by scalar_tac)] at hw
    have hfr : free a b.val ↔ x = 0#u64 := by
      rw [(UScalar.eq_equiv _ _).2 hx, and_bit_eq_zero w mask _ hmask, hw]
      exact ⟨fun h => h.2, fun h => ⟨hbt, h⟩⟩
    simp [hfr]

theorem free_block_spec (a : BlockAllocator) (b : U32) (h : sound a) :
    free_block a b ⦃ a' =>
      becomes a a' fun c => free a c ∨ (c = b.val ∧ c < a.total_blocks.val) ⦄ := by
  unfold free_block
  split
  · rename_i hb
    simp only [WP.spec_ok]
    exact ⟨h, rfl, fun c => ⟨Or.inl, fun hc => hc.elim id fun ⟨e, lt⟩ => by scalar_tac⟩⟩
  · rename_i hb
    have hcap := h.total
    unfold capacity at hcap
    step as ⟨i, hi⟩
    step as ⟨wi, hwi⟩
    have hwv : wi.val = b.val / 64 := by rw [hwi, U32.cast_Usize_val_eq, hi]
    have hbt : b.val < 16384 := by scalar_tac
    step as ⟨i1, hi1⟩
    step as ⟨mask, hmask⟩
    rw [hi1, bit_val _ (Nat.mod_lt _ (by decide))] at hmask
    step as ⟨w, hw⟩
    step as ⟨x, hx⟩
    rw [word_at a wi b.val hwv (by scalar_tac)] at hw
    have hfr : free a b.val ↔ x = 0#u64 := by
      rw [(UScalar.eq_equiv _ _).2 hx, and_bit_eq_zero w mask _ hmask, hw]
      exact ⟨fun h => h.2, fun h => ⟨hbt, h⟩⟩
    have hle := count_le a h
    split
    · rename_i hx0
      step as ⟨nm, hnm⟩
      step as ⟨w', hw'⟩
      step as ⟨bm, hbm⟩
      step as ⟨fb, hfb⟩
      have hnf : ¬free a b.val := fun hf => by simp [hfr.1 hf] at hx0
      obtain ⟨hs, ht, hc⟩ := sound_give a ⟨a.total_blocks, fb, bm⟩ b.val h hnf (by scalar_tac)
        rfl hfb fun c => by
          rw [hbm, free_set a fb wi w' b.val false hbt hwv (fun j hj => ?_) c]
          · by_cases hc : c = b.val <;> simp [hc]
          · rw [hw', hnm, and_not_bit w mask _ j hj hmask, hw]
            by_cases hj : j = b.val % 64 <;> simp [hj]
      refine ⟨hs, ht, fun c => (hc c).trans (or_congr_right ⟨fun e => ⟨e, ?_⟩, And.left⟩)⟩
      scalar_tac
    · rename_i hx0
      simp only [WP.spec_ok]
      have hf : free a b.val := hfr.2 (by scalar_tac)
      exact ⟨h, rfl, fun c => ⟨Or.inl, fun hc => hc.elim id fun ⟨e, _⟩ => e ▸ hf⟩⟩

/-! A run of blocks. -/

theorem becomes_take (a s s' : BlockAllocator) (p : Nat → Prop) (k : Nat)
    (hs : becomes a s p) (hs' : becomes s s' fun c => free s c ∧ c ≠ k) :
    becomes a s' fun c => p c ∧ c ≠ k :=
  ⟨hs'.1, hs'.2.1.trans hs.2.1, fun c => (hs'.2.2 c).trans (and_congr_left fun _ => hs.2.2 c)⟩

theorem reserve_range_loop_spec (a : BlockAllocator) (r : core.ops.range.Range U32)
    (h : sound a) (hr : r.start.val ≤ r.end.val) :
    reserve_range_loop r a ⦃ a' =>
      becomes a a' fun c => free a c ∧ ¬(r.start.val ≤ c ∧ c < r.end.val) ⦄ := by
  unfold reserve_range_loop
  apply loop.spec_decr_nat (measure := fun p => p.1.end.val - p.1.start.val)
    (inv := fun p => p.1.end = r.end ∧ r.start.val ≤ p.1.start.val ∧
      p.1.start.val ≤ r.end.val ∧
      becomes a p.2 fun c => free a c ∧ ¬(r.start.val ≤ c ∧ c < p.1.start.val))
  · rintro ⟨it, s⟩ ⟨he, hs1, hs2, hb⟩
    simp only at he hs1 hs2 hb ⊢
    unfold reserve_range_loop.body
    step as ⟨o, it', hn, he'⟩
    split at hn
    · obtain ⟨rfl, hst⟩ := hn
      simp only
      step with mark_used_spec s it.start hb.1 as ⟨s', hs'⟩
      have hst : it'.start.val = it.start.val + 1 := hst
      have he2 : it'.end.val = r.end.val := by rw [he', he]
      have he3 : it.end.val = r.end.val := by rw [he]
      refine ⟨by rw [he', he], by omega, by omega, ?_, by omega⟩
      obtain ⟨h1, h2, h3⟩ := becomes_take a s s' _ it.start.val hb hs'
      exact ⟨h1, h2, fun c => (h3 c).trans (by
        simp only [hst, and_assoc]; exact and_congr_right fun _ => by omega)⟩
    · obtain ⟨rfl, hst⟩ := hn
      simp only [WP.spec_ok]
      have : it.start.val = r.end.val := by rw [he] at *; omega
      rwa [this] at hb
  · exact ⟨rfl, le_rfl, hr, h, rfl, fun c => by simp⟩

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
  step with reserve_range_loop_spec a ⟨first, last⟩ h (by show first.val ≤ last.val; omega) as ⟨a', hb⟩
  obtain ⟨hs, ht, hc⟩ := hb
  refine ⟨hs, ht, fun c => (hc c).trans (and_congr_right fun hfc => not_congr ?_)⟩
  have hct := h.below c hfc
  show _ ↔ ∃ x, offset.val ≤ x ∧ x < offset.val + len.val ∧ x / 2097152 = c
  rw [← range_blocks offset.val len.val e.val i4.val c a.total_blocks.val hlen hev hz1 hz2 hct hcap]
  simp only [hf, hl, h3, h6, h2, h5, hi1]

/-! The first free block. -/

theorem trailing_zeros_spec (x : U64) (hx : x ≠ 0#u64) :
    core.num.U64.trailing_zeros x ⦃ t => t.val < 64 ∧ x.val.testBit t.val = true ⦄ := by
  obtain ⟨t, e, ht⟩ := trailing_zeros_bit x hx
  rw [e, WP.spec_ok]
  exact ht

@[step]
theorem exhausted_spec (a : BlockAllocator) (n : U32) :
    exhausted a n ⦃ e => e.kind = .OutOfVram ⦄ := by
  unfold exhausted stel_core.core_root.error.ErrorKind.at stel_core.core_root.error.Error.impl.want
  simp [stel_core.U8.Insts.Stel_coreCore_rootErrorWord.word,
    stel_core.U32.Insts.Stel_coreCore_rootErrorWord.word]

theorem alloc_block_loop_spec (a : BlockAllocator) (h : sound a) (w : Usize)
    (hw : ∀ c, c < w.val * 64 → ¬free a c) :
    alloc_block_loop a.total_blocks a.free_blocks a.bitmap w ⦃ r fb bm =>
      match r with
      | Ok b => free a b.val ∧
        becomes a ⟨a.total_blocks, fb, bm⟩ fun c => free a c ∧ c ≠ b.val
      | Err e => e.kind = .OutOfVram ∧ fb = a.free_blocks ∧ bm = a.bitmap ∧ ∀ c, ¬free a c ⦄ := by
  unfold alloc_block_loop
  apply loop.spec_decr_nat (measure := fun (w : Usize) => 256 - w.val)
    (inv := fun (w : Usize) => ∀ c, c < w.val * 64 → ¬free a c)
  · intro w hw
    unfold alloc_block_loop.body
    have hcap := h.total
    unfold capacity at hcap
    have hbw : BITMAP_WORDS.val = 256 := by unfold BITMAP_WORDS; rfl
    split
    · rename_i hlt
      step as ⟨i2, hi2⟩
      step as ⟨inv, hinv⟩
      split
      · rename_i hne
        step with trailing_zeros_spec inv (by scalar_tac) as ⟨bit, hbit, htb⟩
        step as ⟨i3, hi3⟩
        step as ⟨i4, hi4⟩
        step as ⟨block, hblock⟩
        have hwl : w.val < 256 := by scalar_tac
        have hbv : block.val = w.val * 64 + bit.val := by
          rw [hblock, hi4, hi3, UScalar.cast_val_eq]
          rw [Nat.mod_eq_of_lt (by show _ < 2 ^ 32; omega)]
        have hbm64 : block.val % 64 = bit.val := by omega
        have hi2' : i2 = a.bitmap.val[block.val / 64]! := by
          rw [hi2]; exact word_at a w block.val (by omega) (by scalar_tac)
        have hclear : i2.val.testBit bit.val = false := by
          rw [hinv, not_bit i2 _ hbit] at htb; simpa using htb
        have hfree : free a block.val :=
          ⟨by unfold capacity; omega, by rw [← hi2', hbm64]; exact hclear⟩
        have hbt := h.below _ hfree
        split
        · scalar_tac
        · step as ⟨mask, hmask⟩
          rw [bit_val _ hbit] at hmask
          step as ⟨w', hw'⟩
          step as ⟨bm, hbm⟩
          have hpos : 0 < a.free_blocks.val := by
            rw [h.count]; exact (Set.ncard_pos (free_finite a)).2 ⟨_, hfree⟩
          step as ⟨fb, hfb⟩
          refine ⟨hfree, sound_take a _ block.val h hfree rfl (by show fb.val + 1 = _; omega)
            fun c => ?_⟩
          rw [hbm, free_set a fb w w' block.val true
            (show block.val < 16384 by omega) (by omega) (fun j _ => ?_) c]
          · by_cases hc : c = block.val <;> simp [hc, hfree]
          · rw [hw', or_bit i2 mask _ j hmask, ← hi2', hbm64]
            by_cases hj : j = bit.val <;> simp [hj]
      · rename_i hz
        step as ⟨w1, hw1⟩
        refine ⟨fun c hc hf => ?_, by scalar_tac⟩
        by_cases hcw : c < w.val * 64
        · exact hw c hcw hf
        · have hcw' : w.val = c / 64 := by omega
          have hz' : inv = 0#u64 := by scalar_tac
          have hb := hf.2
          rw [← word_at a w c hcw' (by scalar_tac), ← hi2] at hb
          have := not_bit i2 (c % 64) (Nat.mod_lt _ (by decide))
          rw [← hinv, hz', hb] at this
          simp at this
    · rename_i hge
      step as ⟨e, he⟩
      refine ⟨he, fun c hc => ?_⟩
      have := hc.1
      unfold capacity at this
      exact hw c (by scalar_tac) hc
  · exact hw

theorem alloc_block_spec (a : BlockAllocator) (h : sound a) :
    alloc_block a ⦃ r a' =>
      match r with
      | Ok b => free a b.val ∧ becomes a a' fun c => free a c ∧ c ≠ b.val
      | Err e => e.kind = .OutOfVram ∧ a' = a ∧ ∀ c, ¬free a c ⦄ := by
  unfold alloc_block
  split
  · rename_i h0
    step as ⟨e, he⟩
    refine ⟨he, fun c hc => ?_⟩
    have : {b | free a b}.ncard = 0 := by rw [← h.count]; scalar_tac
    rw [Set.ncard_eq_zero (free_finite a)] at this
    exact this.subset hc
  · step with alloc_block_loop_spec a h 0#usize (fun c hc => by simp at hc) as ⟨r, fb, bm, hr⟩
    cases r with
    | Ok b => exact hr
    | Err e => obtain ⟨hk, rfl, rfl, hn⟩ := hr; exact ⟨hk, rfl, hn⟩

/-! Free blocks in a row. -/

theorem mark_loops_eq : alloc_contiguous_loop0_loop0 = reserve_range_loop := by
  funext it s
  unfold alloc_contiguous_loop0_loop0 reserve_range_loop
  rfl

theorem alloc_contiguous_loop_spec (a : BlockAllocator) (h : sound a) (n : U32) (hn : 0 < n.val) :
    alloc_contiguous_loop0 ⟨0#u32, a.total_blocks⟩ a.total_blocks a.free_blocks a.bitmap n
      0#u32 0#u32 ⦃ r a' =>
      match r with
      | Ok b => (∀ c, b.val ≤ c → c < b.val + n.val → free a c) ∧
        becomes a a' fun c => free a c ∧ ¬(b.val ≤ c ∧ c < b.val + n.val)
      | Err e => e.kind = .OutOfVram ∧ a' = a ∧ ∀ s, ∃ c, s ≤ c ∧ c < s + n.val ∧ ¬free a c ⦄ := by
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
      step with is_used_spec a it.start h as ⟨b, hb⟩
      split
      · rename_i hbt
        have hnf := hb.1 hbt
        simp only [WP.spec_ok]
        refine ⟨by rw [he', he], by omega, hn, by show 0 ≤ _; omega, fun c _ _ => ?_,
          fun h0 => absurd h0 (by simp), fun _ => ?_, fun s hs => ?_, by omega⟩
        · exfalso; simp at *; omega
        · simpa [hst'] using hnf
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
          step with reserve_range_loop_spec a ⟨rs1, i2⟩ h (by show rs1.val ≤ i2.val; omega)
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

theorem window_count (a : BlockAllocator) (h : sound a) (s n : Nat)
    (hw : ∀ c, s ≤ c → c < s + n → free a c) : n ≤ a.free_blocks.val := by
  have : (Set.Ico s (s + n)).ncard = n := by
    rw [← Finset.coe_Ico, Set.ncard_coe_finset, Nat.card_Ico]; omega
  rw [h.count, ← this]
  exact Set.ncard_le_ncard (fun c hc => hw c hc.1 hc.2) (free_finite a)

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
  split
  · rename_i h0 h1 h2
    step as ⟨e, he⟩
    show if n.val = 0 then _ else _
    simp only [show n.val ≠ 0 by scalar_tac, ↓reduceIte]
    refine ⟨he, fun s => ?_⟩
    by_contra hc
    have := window_count a h s n.val fun c h1 h2 => by
      by_contra hf; exact hc ⟨c, h1, h2, hf⟩
    scalar_tac
  · rename_i h0 h1 h2
    step with alloc_contiguous_loop_spec a h n (by scalar_tac) as ⟨r, a', hr⟩
    cases r with
    | Ok b => exact ⟨by scalar_tac, hr.1, hr.2⟩
    | Err e =>
      obtain ⟨hk, rfl, hn⟩ := hr
      refine ⟨rfl, ?_⟩
      simp only [show n.val ≠ 0 by scalar_tac, ↓reduceIte]
      exact ⟨hk, hn⟩

/-! A fresh bitmap. -/

theorem set_get (bm : Array U64 256#usize) (w : Usize) (x : U64) (j : Nat) (hw : w.val < 256) :
    (bm.set w x).val[j]! = if j = w.val then x else bm.val[j]! := by
  have hlen : bm.val.length = 256 := by scalar_tac
  simp only [Array.set_val_eq, List.getElem!_eq_getElem?_getD]
  split
  · rename_i hj
    rw [hj, List.getElem?_set_self (by omega)]; rfl
  · rename_i hj
    rw [List.getElem?_set_ne (fun h => hj h.symm)]

theorem full_get (j : Nat) (hj : j < 256) :
    (Array.repeat 256#usize core.num.U64.MAX).val[j]! = core.num.U64.MAX := by
  have : (256#usize).val = 256 := by scalar_tac
  rw [Array.repeat_val, List.getElem!_eq_getElem?_getD, List.getElem?_replicate, this]
  simp only [hj, ↓reduceIte]
  rfl

theorem max_bit (k : Nat) (hk : k < 64) : core.num.U64.MAX.val.testBit k = true := by
  have : core.num.U64.MAX.val = 2 ^ 64 - 1 := rfl
  rw [this, Nat.testBit_two_pow_sub_one]
  simpa using hk

theorem init_loop_spec (full : Usize) (hf : full.val ≤ 256) :
    init_loop (Array.repeat 256#usize core.num.U64.MAX) full 0#usize ⦃ bm =>
      ∀ j, j < 256 → bm.val[j]! = if j < full.val then 0#u64 else core.num.U64.MAX ⦄ := by
  unfold init_loop
  apply loop.spec_decr_nat
    (measure := fun (p : Array U64 256#usize × Usize) => full.val - p.2.val)
    (inv := fun p => p.2.val ≤ full.val ∧
      ∀ j, j < 256 → p.1.val[j]! = if j < p.2.val then 0#u64 else core.num.U64.MAX)
  · rintro ⟨bm, w⟩ ⟨hw, hbm⟩
    simp only at hw hbm ⊢
    unfold init_loop.body
    split
    · rename_i hlt
      step as ⟨bm1, hbm1⟩
      step as ⟨w1, hw1⟩
      refine ⟨by scalar_tac, fun j hj => ?_, by scalar_tac⟩
      rw [hbm1, set_get bm w _ j (by scalar_tac), hbm j hj, hw1]
      split_ifs <;> first | rfl | omega
    · rename_i hge
      simp only [WP.spec_ok]
      have : w.val = full.val := by scalar_tac
      rw [← this]; exact hbm
  · refine ⟨Nat.zero_le _, fun j hj => ?_⟩
    rw [full_get j hj]
    split_ifs with h0
    · scalar_tac
    · rfl

theorem fresh_sound (a' : BlockAllocator) (n : Nat) (hn : n ≤ 16384)
    (ht : a'.total_blocks.val = n) (hf : a'.free_blocks.val = n)
    (hbits : ∀ j, j < 256 → ∀ k, k < 64 →
      (a'.bitmap.val[j]!).val.testBit k = decide (n ≤ j * 64 + k)) :
    sound a' ∧ ∀ b, free a' b ↔ b < n := by
  have hfree : ∀ b, free a' b ↔ b < n := by
    intro b
    unfold free capacity
    constructor
    · rintro ⟨hb, hbit⟩
      rw [hbits _ (by omega) _ (Nat.mod_lt _ (by decide))] at hbit
      simp at hbit; omega
    · intro hb
      refine ⟨by omega, ?_⟩
      rw [hbits _ (by omega) _ (Nat.mod_lt _ (by decide))]
      simp; omega
  refine ⟨⟨by rw [ht]; exact hn, fun b hb => by rw [ht]; exact (hfree b).1 hb, ?_⟩, hfree⟩
  rw [hf, show {b | free a' b} = (Finset.range n : Set Nat) by ext b; simp [hfree b],
    Set.ncard_coe_finset, Finset.card_range]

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
      step as ⟨i3, hi3⟩
      step as ⟨full, hfull⟩
      have hfv : full.val = blocks.val / 64 := by
        have : i3.val ≤ 256 := by omega
        rw [hfull, ← hi3]
        simp only [UScalar.cast_val_eq, UScalarTy.numBits]
        cases System.Platform.numBits_eq <;> simp [*] <;> omega
      step as ⟨rem, hrem⟩
      step with init_loop_spec full (by omega) as ⟨a1, ha1⟩
      have hfin : ∀ a2 : Array U64 256#usize, (∀ j, j < 256 → ∀ k, k < 64 →
          (a2.val[j]!).val.testBit k = decide (blocks.val ≤ j * 64 + k)) →
          (do
            let i4 ← lift (UScalar.cast UScalarTy.U32 blocks)
            let i5 ← lift (UScalar.cast UScalarTy.U32 blocks)
            ok ((Ok () : core.result.Result Unit stel_core.core_root.error.Error),
              ({ total_blocks := i4, free_blocks := i5, bitmap := a2 } : BlockAllocator))) ⦃ r a' =>
            match r with
            | Ok _ => 0 < bytes.val / blockBytes ∧ bytes.val / blockBytes ≤ capacity ∧
              sound a' ∧ a'.total_blocks.val = bytes.val / blockBytes ∧
              ∀ b, free a' b ↔ b < bytes.val / blockBytes
            | Err e => a' = a ∧ e.kind = .UnsupportedHardware ∧
              (bytes.val / blockBytes = 0 ∨ capacity < bytes.val / blockBytes) ⦄ := by
        intro a2 hbits
        have htv : (UScalar.cast UScalarTy.U32 blocks).val = blocks.val := by
          rw [UScalar.cast_val_eq]
          exact Nat.mod_eq_of_lt (by show _ < 2 ^ 32; omega)
        step as ⟨t, ht⟩
        step as ⟨t', ht'⟩
        rw [← ht] at htv
        obtain ⟨hs, hfr⟩ := fresh_sound ⟨t, t', a2⟩ blocks.val hb1 htv (by rw [ht', ← ht]; exact htv)
          hbits
        rw [hn]
        exact ⟨hb0, hb1, hs, htv, hfr⟩
      have hr64 : rem.val < 64 := by omega
      split
      · rename_i hr
        step as ⟨i4, hi4⟩
        rw [bit_val _ hr64] at hi4
        have := Nat.two_pow_pos rem.val
        step as ⟨i5, hi5⟩
        step as ⟨i6, hi6⟩
        step as ⟨a2, ha2⟩
        refine hfin a2 fun j hj k hk => ?_
        have h5 : i5.val.testBit k = decide (k < rem.val) := by
          rw [hi5, hi4, Nat.testBit_two_pow_sub_one]
        rw [ha2, set_get a1 full i6 j (by scalar_tac), ha1 j hj]
        split_ifs with e1 e2
        · rw [hi6, not_bit i5 k hk, h5]
          have hiff : k < rem.val ↔ ¬blocks.val ≤ j * 64 + k := by omega
          simp [hiff]
        · simp; omega
        · rw [max_bit k hk]; simp; omega
      · rename_i hr
        rw [bind_ok]
        refine hfin a1 fun j hj k hk => ?_
        have : rem.val = 0 := by scalar_tac
        rw [ha1 j hj]
        split_ifs with e2
        · simp; omega
        · rw [max_bit k hk]; simp; omega

theorem new_spec : ∃ a, new = ok a ∧ sound a ∧ a.total_blocks.val = 0 := by
  refine ⟨_, rfl, (fresh_sound _ 0 (by decide) rfl rfl fun j hj k hk => ?_).1, rfl⟩
  rw [full_get j hj, max_bit k hk]; simp

theorem free_bytes_spec (a : BlockAllocator) (h : sound a) :
    free_bytes a ⦃ r => r.val = {b | free a b}.ncard * blockBytes ⦄ := by
  unfold free_bytes
  have hle := count_le a h
  have hs : BLOCK_SHIFT.val = 21 := by unfold BLOCK_SHIFT; rfl
  step as ⟨i, hi⟩
  step as ⟨r, hr⟩
  rw [hr, hi, U32.cast_U64_val_eq, hs, ← h.count, Nat.shiftLeft_eq]
  unfold blockBytes
  exact Nat.mod_eq_of_lt (by scalar_tac)

/-! The contract. -/

theorem returns {α : Type} {x : Result α} {p : α → Prop} (h : x ⦃ p ⦄) : ∃ v, x = ok v ∧ p v := by
  cases x <;> simp_all [WP.spec_ok, WP.spec_vis, WP.spec_div]

theorem contract : Contract where
  new := new_spec
  init a bytes := by
    obtain ⟨⟨r, a'⟩, e, h⟩ := returns (init_spec a bytes)
    exact ⟨r, a', e, h⟩
  reserve_range a offset len h := returns (reserve_range_spec a offset len h)
  alloc_block a h := by
    obtain ⟨⟨r, a'⟩, e, h⟩ := returns (alloc_block_spec a h)
    exact ⟨r, a', e, h⟩
  alloc_contiguous a n h := by
    obtain ⟨⟨r, a'⟩, e, h⟩ := returns (alloc_contiguous_spec a n h)
    exact ⟨r, a', e, h⟩
  free_block a b h := returns (free_block_spec a b h)
  is_used a b h := returns (is_used_spec a b h)
  free_blocks a h := ⟨_, rfl, h.count⟩
  free_bytes a h := returns (free_bytes_spec a h)

/-- info: 'Stel.Bitmap.contract' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms contract

end Stel.Bitmap
