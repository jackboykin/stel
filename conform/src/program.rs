use stel_interp::program;

use crate::vk::{Command, Gpu};
use crate::{Listed, Verdict};

pub(crate) fn cases(gpu: &Gpu) -> Listed {
    if gpu.widths() {
        return crate::numbered(200, case);
    }
    let mut l = Listed::default();
    l.unoffered("integers of 8, 16 and 64 bits and floats of 16 and 64".into());
    l
}

fn case(gpu: &mut Gpu, seed: u64) -> Result<Verdict, String> {
    let asked = program::case(&program::stream(seed), seed % 2 == 1);
    let given = asked.given.unwrap_or(0);
    for (on, answer) in asked.answers() {
        let mut buffers = Vec::new();
        for data in &on.buffers {
            buffers.push(gpu.storage(data)?);
        }
        let push_bytes = size_of_val(&on.push[..]) as u32;
        let kernel = gpu.kernel(&asked.spv, given, &buffers, push_bytes)?;
        gpu.run(&[Command::Dispatch {
            kernel,
            push: on.push.clone(),
            groups: asked.groups,
        }])?;
        let left: Vec<Vec<u8>> = buffers.iter().map(|&b| gpu.read(b)).collect();
        if let Some(why) = answer.wrong(&left) {
            return Ok(Verdict::Fail(why));
        }
    }
    Ok(Verdict::Pass)
}
