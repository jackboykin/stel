use std::sync::Arc;

use stel_compiler::BindingKind::SingleSlot;

use crate::{LANES, Shader, dispatch, words};

#[test]
fn vectors_sit_at_any_multiple_of_four_bytes() {
    let spv = include_bytes!("../../compiler/tests/shaders/scalar_layout.spv");
    let sh = Shader::of("scalar_layout", Arc::new(words(spv)), &[SingleSlot; 2], 0);

    // The block's 18 floats: word k holds k + 1.
    let block: Vec<f32> = (1..=18u8).map(f32::from).collect();
    let f = block[0];
    let v = &block[1..4];
    let arr = [&block[4..7], &block[7..10]];
    let sa = block[10];
    let sb = &block[11..14];
    let w = &block[14..18];
    let held = block.iter().flat_map(|x| x.to_le_bytes()).collect();
    let out = sh.run(&dispatch(
        [1; 3],
        vec![held, vec![0xee; LANES * 12]],
        vec![],
    ));
    let last = [f, sa, w[0]];
    for (k, got) in words(&out.buffers[1]).into_iter().enumerate() {
        let (i, c) = (k / 3, k % 3);
        let want = v[c] * i as f32 + arr[i & 1][c] + sb[c] + w[c + 1] + last[c];
        assert_eq!(f32::from_bits(got), want, "lane {i} component {c}");
    }
}

#[test]
fn an_array_past_its_buffers_end_holds_nothing() {
    let sh = Shader::new("layout/length", 2, 0);
    for (bytes, held) in [(0, 0), (16, 0), (28, 3)] {
        let buffers = vec![vec![0xee; LANES * 4], vec![0; bytes]];
        let out = sh.run(&dispatch([1; 3], buffers, vec![]));
        assert_eq!(words(&out.buffers[0]), [held; LANES], "{bytes} bytes");
    }
}
