import Stel.Bits
open Aeneas Aeneas.Std Result
open stel_core.core_root.bits (Bits)
open stel_core

namespace Stel.Bits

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

theorem bit_val (k : Nat) (hk : k < 64) : 1 <<< k % U64.size = 2 ^ k := by
  rw [Nat.one_shiftLeft, Nat.mod_eq_of_lt]
  have := Nat.pow_lt_pow_right (by decide : 1 < 2) hk
  scalar_tac

theorem max_bit (k : Nat) (hk : k < 64) : core.num.U64.MAX.val.testBit k = true := by
  have : core.num.U64.MAX.val = 2 ^ 64 - 1 := rfl
  rw [this, Nat.testBit_two_pow_sub_one]
  simpa using hk

/-! The words of a slot set. -/

theorem set_get {W : Usize} (bm : Array U64 W) (w : Usize) (x : U64) (j : Nat)
    (hw : w.val < W.val) :
    (bm.set w x).val[j]! = if j = w.val then x else bm.val[j]! := by
  have hlen : bm.val.length = W.val := by scalar_tac
  simp only [Array.set_val_eq, List.getElem!_eq_getElem?_getD]
  split
  · rename_i hj
    rw [hj, List.getElem?_set_self (by omega)]; rfl
  · rename_i hj
    rw [List.getElem?_set_ne (fun h => hj h.symm)]

theorem word_at {W : Usize} (b : Array U64 W) (wi : Usize) (k : Nat)
    (hwv : wi.val = k / 64) (h : wi.val < b.val.length) :
    b.val[wi.val] = b.val[k / 64]! := by
  simp only [hwv, List.getElem!_eq_getElem?_getD]
  rw [List.getElem?_eq_getElem (by omega)]; rfl

/-- Writing word `w` of `b` with `x` frees in that word exactly the clear bits
of `x`, and leaves every other word as it was. -/
theorem free_set {W : Usize} (b : Bits W) (w : Usize) (x : U64) (hw : w.val < W.val) (j : Nat) :
    free ((words b).set w x) j ↔
      if j / 64 = w.val then x.val.testBit (j % 64) = false else free b j := by
  unfold free words
  rw [set_get b w x (j / 64) hw]
  by_cases hj : j / 64 = w.val
  · simp [hj, hw]
  · simp [hj]

/-! One slot. -/

theorem is_set_spec {W : Usize} (b : Bits W) (i : U32) :
    Bits.is_set b i ⦃ r => r = true ↔ ¬free b i.val ⦄ := by
  unfold Bits.is_set
  step as ⟨q, hq⟩
  step as ⟨w, hw⟩
  have hwv : w.val = i.val / 64 := by rw [hw, U32.cast_Usize_val_eq, hq]
  split
  · rename_i hge
    simp only [WP.spec_ok, true_iff]
    exact fun hf => by have := hf.1; scalar_tac
  · rename_i hlt
    step as ⟨x, hx⟩
    step as ⟨r, hr⟩
    step as ⟨mask, hmask⟩
    rw [hr, bit_val _ (Nat.mod_lt _ (by decide))] at hmask
    step as ⟨y, hy⟩
    rw [word_at b w i.val hwv (by scalar_tac)] at hx
    have hfr : free b i.val ↔ y = 0#u64 := by
      rw [(UScalar.eq_equiv _ _).2 hy, and_bit_eq_zero x mask _ hmask, hx]
      exact ⟨fun h => h.2, fun h => ⟨by scalar_tac, h⟩⟩
    simp [hfr]

theorem set_spec {W : Usize} (b : Bits W) (i : U32) :
    Bits.set b i ⦃ b' => ∀ j, free b' j ↔ free b j ∧ j ≠ i.val ⦄ := by
  unfold Bits.set
  step as ⟨q, hq⟩
  step as ⟨w, hw⟩
  have hwv : w.val = i.val / 64 := by rw [hw, U32.cast_Usize_val_eq, hq]
  split
  · rename_i hlt
    step as ⟨r, hr⟩
    step as ⟨mask, hmask⟩
    rw [hr, bit_val _ (Nat.mod_lt _ (by decide))] at hmask
    step as ⟨x, hx⟩
    rw [word_at b w i.val hwv (by scalar_tac)] at hx
    step as ⟨x', hx'⟩
    step as ⟨b', hb'⟩
    intro j
    rw [hb', free_set b w x' (by scalar_tac) j, hx', or_bit x mask _ _ hmask, hx]
    by_cases hj : j / 64 = w.val
    · have hiff : j % 64 = i.val % 64 ↔ j = i.val := ⟨fun h => by omega, fun h => h ▸ rfl⟩
      simp only [hj, ↓reduceIte, Bool.or_eq_false_iff, decide_eq_false_iff_not, hiff]
      unfold free words
      rw [show j / 64 = i.val / 64 by omega]
      exact ⟨fun ⟨h1, h2⟩ => ⟨⟨by scalar_tac, h1⟩, h2⟩, fun ⟨⟨_, h1⟩, h2⟩ => ⟨h1, h2⟩⟩
    · simp only [hj, ↓reduceIte]
      exact ⟨fun h => ⟨h, fun e => hj (by rw [e]; omega)⟩, And.left⟩
  · rename_i hge
    simp only [WP.spec_ok]
    intro j
    exact ⟨fun hf => ⟨hf, fun e => by have := hf.1; subst e; scalar_tac⟩, And.left⟩

theorem clear_spec {W : Usize} (b : Bits W) (i : U32) :
    Bits.clear b i ⦃ b' => ∀ j, free b' j ↔ free b j ∨ (j = i.val ∧ j / 64 < W.val) ⦄ := by
  unfold Bits.clear
  step as ⟨q, hq⟩
  step as ⟨w, hw⟩
  have hwv : w.val = i.val / 64 := by rw [hw, U32.cast_Usize_val_eq, hq]
  split
  · rename_i hlt
    step as ⟨r, hr⟩
    step as ⟨mask, hmask⟩
    rw [hr, bit_val _ (Nat.mod_lt _ (by decide))] at hmask
    step as ⟨nm, hnm⟩
    step as ⟨x, hx⟩
    rw [word_at b w i.val hwv (by scalar_tac)] at hx
    step as ⟨x', hx'⟩
    step as ⟨b', hb'⟩
    intro j
    rw [hb', free_set b w x' (by scalar_tac) j]
    by_cases hj : j / 64 = w.val
    · have hiff : j % 64 = i.val % 64 ↔ j = i.val := ⟨fun h => by omega, fun h => h ▸ rfl⟩
      rw [hx', hnm, and_not_bit x mask _ _ (Nat.mod_lt _ (by decide)) hmask, hx]
      simp only [hj, ↓reduceIte, Bool.and_eq_false_iff, Bool.not_eq_false', decide_eq_true_eq,
        hiff]
      unfold free words
      rw [show j / 64 = i.val / 64 by omega]
      constructor
      · rintro (h | h)
        · exact Or.inl ⟨by scalar_tac, h⟩
        · exact Or.inr ⟨h, by scalar_tac⟩
      · rintro (⟨_, h⟩ | ⟨h, _⟩)
        · exact Or.inl h
        · exact Or.inr h
    · simp only [hj, ↓reduceIte]
      exact ⟨Or.inl, fun h => h.elim id fun ⟨e, _⟩ => absurd (by rw [e]; omega) hj⟩
  · rename_i hge
    simp only [WP.spec_ok]
    intro j
    exact ⟨Or.inl, fun h => h.elim id fun ⟨e, hl⟩ => absurd hl (by subst e; scalar_tac)⟩

/-! The free count. -/

/-- How many of the first `n` slots have their bit clear. -/
def clearBelow {W : Usize} (b : Bits W) (n : Nat) : Nat :=
  ((Finset.range n).filter fun i => ((words b).val[i / 64]!).val.testBit (i % 64) = false).card

theorem clearBelow_le {W : Usize} (b : Bits W) (n : Nat) : clearBelow b n ≤ n :=
  (Finset.card_filter_le _ _).trans (by simp)

theorem clearBelow_next {W : Usize} (b : Bits W) (w : Nat) :
    clearBelow b (w * 64 + 64) = clearBelow b (w * 64) +
      ((Finset.range 64).filter fun j => ((words b).val[w]!).val.testBit j = false).card := by
  unfold clearBelow
  rw [Finset.card_filter, Finset.card_filter, Finset.card_filter, Finset.sum_range_add]
  refine congrArg (_ + ·) (Finset.sum_congr rfl fun j hj => ?_)
  have hj : j < 64 := Finset.mem_range.1 hj
  simp only [show (w * 64 + j) / 64 = w by omega, show (w * 64 + j) % 64 = j by omega]

theorem clearBelow_free {W : Usize} (b : Bits W) :
    clearBelow b (W.val * 64) = {i | free b i}.ncard := by
  rw [show {i | free b i} = ↑((Finset.range (W.val * 64)).filter fun i =>
      ((words b).val[i / 64]!).val.testBit (i % 64) = false) by
    ext i; simp only [free, Set.mem_ofPred_eq, Finset.coe_filter, Finset.mem_range]
    constructor
    · rintro ⟨h1, h2⟩; exact ⟨by omega, h2⟩
    · rintro ⟨h1, h2⟩; exact ⟨by omega, h2⟩,
    Set.ncard_coe_finset]
  rfl

theorem count_zeros_spec (x : U64) :
    core.num.U64.count_zeros x ⦃ r =>
      r.val = ((Finset.range 64).filter fun j => x.val.testBit j = false).card ⦄ := by
  have : ((Finset.range 64).filter fun j => x.val.testBit j = false).card ≤ 64 :=
    (Finset.card_filter_le _ _).trans (by simp)
  simp only [core.num.U64.count_zeros, WP.spec_ok]
  show (BitVec.ofNat 32 _).toNat = _
  simp; omega

theorem count_clear_spec {W : Usize} (b : Bits W) (hW : W.val * 64 < 2 ^ 32) :
    Bits.count_clear b ⦃ r => r.val = {i | free b i}.ncard ⦄ := by
  unfold Bits.count_clear Bits.count_clear_loop
  rw [← clearBelow_free]
  apply loop.spec_decr_nat (measure := fun (p : Bits W × U32 × Usize) => W.val - p.2.2.val)
    (inv := fun p => p.1 = b ∧ p.2.2.val ≤ W.val ∧ p.2.1.val = clearBelow b (p.2.2.val * 64))
  · rintro ⟨s, n, w⟩ ⟨hs, hw, hn⟩
    simp only at hs hw hn ⊢
    subst hs
    unfold Bits.count_clear_loop.body
    split
    · rename_i hlt
      step as ⟨x, hx⟩
      have hx' : x = (words s).val[w.val]! := by
        rw [hx, word_at s w (w.val * 64) (by omega) (by scalar_tac)]
        rw [show w.val * 64 / 64 = w.val by omega]
      step with count_zeros_spec x as ⟨z, hz⟩
      have hle := clearBelow_le s (w.val * 64)
      have hz64 : z.val ≤ 64 := by rw [hz]; exact (Finset.card_filter_le _ _).trans (by simp)
      step as ⟨n1, hn1⟩
      step as ⟨w1, hw1⟩
      refine ⟨by scalar_tac, ?_, by scalar_tac⟩
      rw [hn1, hw1, Nat.add_mul, one_mul, clearBelow_next, hn, hz, hx']
    · rename_i hge
      simp only [WP.spec_ok]
      rw [hn, show w.val = W.val by scalar_tac]
  · exact ⟨rfl, by simp, by simp [clearBelow]⟩

/-! Slots freed below a number. -/

theorem full_get {W : Usize} (j : Nat) (hj : j < W.val) :
    (Array.repeat W core.num.U64.MAX).val[j]! = core.num.U64.MAX := by
  rw [Array.repeat_val, List.getElem!_eq_getElem?_getD, List.getElem?_replicate]
  simp only [hj, ↓reduceIte]
  rfl

theorem clear_below_loop_spec (W : Usize) (n : U32) (hW : W.val * 64 < 2 ^ 32) :
    Bits.clear_below_loop n (Array.repeat W core.num.U64.MAX) 0#usize ⦃ bm =>
      ∀ j, j < W.val → ∀ k, k < 64 →
        (bm.val[j]!).val.testBit k = decide (n.val ≤ j * 64 + k) ⦄ := by
  unfold Bits.clear_below_loop
  refine WP.spec_mono (P₀ := fun bm => ∀ j, j < W.val → ∀ k, k < 64 →
    (bm.val[j]!).val.testBit k = if j < W.val then decide (n.val ≤ j * 64 + k) else true) ?_
    fun bm h j hj k hk => by rw [h j hj k hk]; simp [hj]
  apply loop.spec_decr_nat
    (measure := fun (p : Array U64 W × Usize) => W.val - p.2.val)
    (inv := fun p => p.2.val ≤ W.val ∧ ∀ j, j < W.val → ∀ k, k < 64 →
      (p.1.val[j]!).val.testBit k = if j < p.2.val then decide (n.val ≤ j * 64 + k) else true)
  · rintro ⟨bm, w⟩ ⟨hw, hbm⟩
    simp only at hw hbm ⊢
    unfold Bits.clear_below_loop.body
    split
    · rename_i hlt
      have hwl : w.val < W.val := by scalar_tac
      step as ⟨i, hi⟩
      step as ⟨base, hbase⟩
      step as ⟨n1, hn1⟩
      step as ⟨top, htop⟩
      have hbv : base.val = w.val * 64 := by rw [hbase, hi, UScalar.cast_val_eq]; scalar_tac
      have hnv : n1.val = n.val := by rw [hn1, U32.cast_U64_val_eq]
      have hnext : ∀ x : U64,
          (∀ k, k < 64 → x.val.testBit k = decide (n.val ≤ w.val * 64 + k)) →
          ∀ j, j < W.val → ∀ k, k < 64 → ((bm.set w x).val[j]!).val.testBit k =
            if j < w.val + 1 then decide (n.val ≤ j * 64 + k) else true := by
        intro x hk j hj k hk64
        rw [set_get bm w x j hwl]
        by_cases hjw : j = w.val
        · subst hjw; simp [hk k hk64]
        · simp only [hjw, ↓reduceIte]; rw [hbm j hj k hk64]
          by_cases hjl : j < w.val
          · simp [hjl, show j < w.val + 1 by omega]
          · simp [hjl, show ¬j < w.val + 1 by omega]
      split
      · rename_i hge
        step as ⟨bm1, hbm1⟩
        step as ⟨w1, hw1⟩
        refine ⟨by scalar_tac, ?_, by scalar_tac⟩
        rw [hw1, hbm1]
        refine hnext 0#u64 fun k hk => ?_
        have : (0#u64).val = 0 := rfl
        rw [this, Nat.zero_testBit]
        simp; scalar_tac
      · rename_i hlt2
        split
        · rename_i hgt
          step as ⟨d, hd⟩
          step as ⟨q, hq⟩
          have hd64 : d.val < 64 := by scalar_tac
          rw [bit_val _ hd64] at hq
          have : 1 ≤ q.val := by rw [hq]; exact Nat.one_le_two_pow
          step as ⟨pm, hpm⟩
          step as ⟨x, hx⟩
          step as ⟨bm1, hbm1⟩
          step as ⟨w1, hw1⟩
          refine ⟨by scalar_tac, ?_, by scalar_tac⟩
          rw [hw1, hbm1]
          refine hnext x fun k hk => ?_
          rw [hx, not_bit pm k hk, hpm, hq, Nat.testBit_two_pow_sub_one]
          by_cases hkd : k < d.val <;> simp [hkd] <;> scalar_tac
        · rename_i hle
          rw [bind_ok]
          step as ⟨w1, hw1⟩
          refine ⟨by scalar_tac, fun j hj k hk => ?_, by scalar_tac⟩
          rw [hbm j hj k hk, hw1]
          by_cases hjw : j = w.val
          · subst hjw; simp; scalar_tac
          · by_cases hjl : j < w.val
            · simp [hjl, show j < w.val + 1 by omega]
            · simp [hjl, show ¬j < w.val + 1 by omega]
    · rename_i hge
      simp only [WP.spec_ok]
      intro j hj k hk
      rw [hbm j hj k hk]; simp [show j < w.val by scalar_tac, hj]
  · refine ⟨by simp, fun j hj k hk => ?_⟩
    rw [full_get j hj, max_bit k hk]; simp

theorem clear_below_spec (W : Usize) (n : U32) (hW : W.val * 64 < 2 ^ 32) :
    Bits.clear_below W n ⦃ b => ∀ i, free b i ↔ i < n.val ∧ i < W.val * 64 ⦄ := by
  have hbits : ∀ (bm : Array U64 W),
      (∀ j, j < W.val → ∀ k, k < 64 → (bm.val[j]!).val.testBit k = decide (n.val ≤ j * 64 + k)) →
      ∀ i, free bm i ↔ i < n.val ∧ i < W.val * 64 := by
    intro bm hb i
    unfold free words
    constructor
    · rintro ⟨h1, h2⟩
      rw [hb _ h1 _ (Nat.mod_lt _ (by decide))] at h2
      simp at h2; omega
    · rintro ⟨h1, h2⟩
      refine ⟨by omega, ?_⟩
      rw [hb _ (by omega) _ (Nat.mod_lt _ (by decide))]
      simp; omega
  unfold Bits.clear_below
  step with clear_below_loop_spec W n hW as ⟨bm, hbm⟩
  exact hbits bm hbm

/-! The lowest free slot. -/

theorem trailing_zeros_low (x : U64) (hx : x ≠ 0#u64) :
    core.num.U64.trailing_zeros x ⦃ t => t.val < 64 ∧ x.val.testBit t.val = true ∧
      ∀ m, m < t.val → x.val.testBit m = false ⦄ := by
  have hx0 : x.val ≠ 0 := fun h => hx (by scalar_tac)
  set n := Nat.findGreatest (fun n => 2 ^ n ∣ x.val) 64 with hn
  have hdvd : 2 ^ n ∣ x.val :=
    Nat.findGreatest_spec (P := fun n => 2 ^ n ∣ x.val) (Nat.zero_le 64) (one_dvd _)
  have hn64 : n < 64 := by
    by_contra hge
    have := Nat.le_of_dvd (Nat.pos_of_ne_zero hx0) hdvd
    have := Nat.pow_le_pow_right (n := 2) (by decide) (Nat.le_of_not_lt hge)
    have : x.val < 2 ^ 64 := by scalar_tac
    omega
  have hnot : ¬2 ^ (n + 1) ∣ x.val :=
    Nat.findGreatest_is_greatest (P := fun n => 2 ^ n ∣ x.val) (Nat.lt_succ_self n) hn64
  have hval : (⟨BitVec.ofNat 32 n⟩ : U32).val = n := by
    show (BitVec.ofNat 32 n).toNat = n
    simp; omega
  simp only [core.num.U64.trailing_zeros, WP.spec_ok]
  rw [← hn, hval]
  obtain ⟨q, hq⟩ := hdvd
  refine ⟨hn64, ?_, fun m hm => ?_⟩
  · rw [Nat.testBit_eq_decide_div_mod_eq, hq, Nat.mul_div_cancel_left _ (Nat.two_pow_pos n)]
    have : ¬2 ∣ q := fun ⟨r, hr⟩ => hnot ⟨r, by rw [hq, hr, pow_succ]; ring⟩
    simp; omega
  · rw [hq, Nat.testBit_two_pow_mul]
    simp; omega

theorem max_shift_bit (s : Nat) (y : U64)
    (hy : y.val = (core.num.U64.MAX.val <<< s) % U64.size) (k : Nat) (hk : k < 64) :
    y.val.testBit k = decide (s ≤ k) := by
  have hsz : U64.size = 2 ^ 64 := by scalar_tac
  rw [hy, hsz, Nat.testBit_mod_two_pow, Nat.testBit_shiftLeft]
  by_cases hsk : s ≤ k
  · simp only [hk, hsk, decide_true, Bool.true_and]
    exact max_bit (k - s) (by omega)
  · simp [hsk]

theorem first_clear_spec {W : Usize} (b : Bits W) (lo hi : U32) (hW : W.val * 64 < 2 ^ 32) :
    Bits.first_clear b lo hi ⦃ r =>
      match r with
      | some x => lo.val ≤ x.val ∧ x.val < hi.val ∧ free b x.val ∧
        ∀ j, lo.val ≤ j → j < x.val → ¬free b j
      | none => ∀ j, lo.val ≤ j → j < hi.val → ¬free b j ⦄ := by
  unfold Bits.first_clear Bits.first_clear_loop
  apply loop.spec_decr_nat (measure := fun (p : Bits W × U32) => hi.val - p.2.val)
    (inv := fun p => p.1 = b ∧ lo.val ≤ p.2.val ∧ ∀ j, lo.val ≤ j → j < p.2.val → ¬free b j)
  · rintro ⟨s, i⟩ ⟨hs, hlo, hbelow⟩
    simp only at hs hlo hbelow ⊢
    subst hs
    unfold Bits.first_clear_loop.body
    split
    · rename_i hlt
      step as ⟨q, hq⟩
      step as ⟨w, hw⟩
      have hwv : w.val = i.val / 64 := by rw [hw, U32.cast_Usize_val_eq, hq]
      split
      · rename_i hge
        simp only [WP.spec_ok]
        intro j h1 h2 hf
        by_cases hj : j < i.val
        · exact hbelow j h1 hj hf
        · have := hf.1; have : i.val / 64 ≤ j / 64 := Nat.div_le_div_right (by omega)
          scalar_tac
      · rename_i hwl
        step as ⟨x, hx⟩
        rw [word_at s w i.val hwv (by scalar_tac)] at hx
        step as ⟨nx, hnx⟩
        step as ⟨r, hr⟩
        step as ⟨y, hy, _⟩
        have hyb := max_shift_bit r.val y hy
        step as ⟨c, hc⟩
        have hcb : ∀ k, k < 64 → c.val.testBit k =
            (!x.val.testBit k && decide (i.val % 64 ≤ k)) := by
          intro k hk
          rw [hc, UScalar.val_and, Nat.testBit_and, hnx, not_bit x k hk, hyb k hk, hr]
        have hword : ∀ k, k < 64 → (free s (i.val - i.val % 64 + k) ↔ x.val.testBit k = false) := by
          intro k hk
          unfold free words
          rw [show (i.val - i.val % 64 + k) / 64 = i.val / 64 by omega,
            show (i.val - i.val % 64 + k) % 64 = k by omega, ← hx]
          exact ⟨And.right, fun h => ⟨by scalar_tac, h⟩⟩
        split
        · rename_i hne
          step as ⟨base, hbase⟩
          step with trailing_zeros_low c (by scalar_tac) as ⟨t, ht64, htb, hlow⟩
          step as ⟨at', hat⟩
          have hbv : base.val = i.val - i.val % 64 := by rw [hbase, hr]
          have hcat := hcb t.val ht64
          rw [htb] at hcat
          have hst : i.val % 64 ≤ t.val := by
            by_contra h; simp [h] at hcat
          have hfree : free s at'.val := by
            rw [hat, hbv, hword t.val ht64]
            cases hxt : x.val.testBit t.val
            · rfl
            · rw [hxt] at hcat; simp at hcat
          have hgap : ∀ j, lo.val ≤ j → j < at'.val → ¬free s j := by
            intro j h1 h2 hf
            by_cases hj : j < i.val
            · exact hbelow j h1 hj hf
            · obtain ⟨m, rfl⟩ : ∃ m, j = i.val - i.val % 64 + m := ⟨j - (i.val - i.val % 64), by omega⟩
              rw [hat, hbv] at h2
              rw [hword m (by omega)] at hf
              have hmc := hcb m (by omega)
              rw [hlow m (by omega), hf, Bool.not_false, Bool.true_and] at hmc
              exact absurd (of_decide_eq_false hmc.symm) (by omega)
          split
          · rename_i hah
            simp only [WP.spec_ok]
            exact ⟨by rw [hat, hbv]; omega, hah, hfree, hgap⟩
          · rename_i hah
            simp only [WP.spec_ok]
            exact fun j h1 h2 => hgap j h1 (Nat.lt_of_lt_of_le h2 (Nat.le_of_not_lt hah))
        · rename_i hz
          step as ⟨base, hbase⟩
          step as ⟨nxt, hnxt⟩
          have hbv : base.val = i.val - i.val % 64 := by rw [hbase, hr]
          have hc0 : c = 0#u64 := by scalar_tac
          refine ⟨by scalar_tac, fun j h1 h2 hf => ?_, by scalar_tac⟩
          by_cases hj : j < i.val
          · exact hbelow j h1 hj hf
          · obtain ⟨m, rfl⟩ : ∃ m, j = i.val - i.val % 64 + m := ⟨j - (i.val - i.val % 64), by omega⟩
            rw [hnxt, hbv] at h2
            rw [hword m (by omega)] at hf
            have hmc := hcb m (by omega)
            have : (0#u64).val = 0 := rfl
            rw [hc0, this, Nat.zero_testBit, hf, Bool.not_false, Bool.true_and] at hmc
            exact absurd (of_decide_eq_false hmc.symm) (by omega)
    · rename_i hge
      simp only [WP.spec_ok]
      exact fun j h1 h2 => hbelow j h1 (by scalar_tac)
  · exact ⟨rfl, le_rfl, fun j h1 h2 => absurd h2 (by simp only; omega)⟩

/-! The contract. -/

theorem returns {α : Type} {x : Result α} {p : α → Prop} (h : x ⦃ p ⦄) : ∃ v, x = ok v ∧ p v := by
  cases x <;> simp_all [WP.spec_ok, WP.spec_vis, WP.spec_div]

theorem contract : Contract where
  clear_below W n hW := returns (clear_below_spec W n hW)
  is_set b i := returns (is_set_spec b i)
  set b i := returns (set_spec b i)
  clear b i := returns (clear_spec b i)
  first_clear b lo hi hW := returns (first_clear_spec b lo hi hW)
  count_clear b hW := returns (count_clear_spec b hW)

/-- info: 'Stel.Bits.contract' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms contract

end Stel.Bits
