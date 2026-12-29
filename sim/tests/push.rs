use stel_compiler::PushLoc;

use crate::{LANES, Shader, dispatch, words};

#[test]
fn a_three_word_vector_read_from_push_constants_in_memory() {
    let sh = Shader::new("push/vec3", 1, 88);
    for sh in sh.each() {
        assert!(matches!(sh.user_data.push, PushLoc::Indirect { .. }));
    }
    let push: Vec<u32> = (0..22u32).map(|k| 0x100 * (k + 1) + k).collect();
    let (a, b) = (&push[16..19], &push[19..22]);
    let out = sh.run(&dispatch(
        [1; 3],
        vec![vec![0xee; LANES * 12]],
        push.clone(),
    ));
    for (k, got) in words(&out.buffers[0]).into_iter().enumerate() {
        let (i, c) = (k / 3, k % 3);
        assert_eq!(got, a[c] * i as u32 + b[c], "lane {i} component {c}");
    }
}
