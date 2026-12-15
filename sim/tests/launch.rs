//! Rebuild `launch/ids.spv` with `glslangValidator -V --target-env vulkan1.0`.

use stel_compiler::{MAX_WORKGROUPS, WaveSize};

mod common;

#[test]
fn every_workgroup_the_limits_allow_has_its_own_id() {
    for axis in [1, 2] {
        let n = MAX_WORKGROUPS[axis];
        let mut groups = [1; 3];
        groups[axis] = n;
        let slots = common::run("launch/ids", groups, n as usize, WaveSize::W32);
        for (id, s) in (0..n).zip(slots) {
            assert_eq!(s, id, "axis {axis}, workgroup {id}");
        }
    }
}
