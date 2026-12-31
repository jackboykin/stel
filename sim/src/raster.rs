//! Clips a primitive and finds the pixels it covers, by the registers that say
//! how. One sample, at the pixel's centre.

use alloc::vec::Vec;

use stel_core::gc::v12_0_regs as r;
use stel_core::reg::RegField;

use crate::cp::Regs;
use crate::{SimError, math};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Corner {
    pub at: [f32; 4],
    pub size: Option<f32>,
}

/// `persp` and `linear` are the barycentric weights of the second and third
/// corners.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Pixel {
    pub persp: [f32; 2],
    pub linear: [f32; 2],
    pub z: f32,
    pub w: f32,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Quad {
    pub at: [u32; 2],
    pub covers: u32,
    pub pixels: [Pixel; 4],
}

impl Quad {
    pub(crate) fn place(&self, pixel: usize) -> [u32; 2] {
        [
            self.at[0] + (pixel as u32 & 1),
            self.at[1] + (pixel as u32 >> 1),
        ]
    }
}

pub(crate) struct Covered {
    pub quads: Vec<Quad>,
    pub back: bool,
}

#[derive(Clone, Copy)]
struct Placed {
    at: [f64; 3],
    over_w: f64,
    of: [f64; 3],
}

#[derive(Clone, Copy)]
struct Cut {
    at: [f64; 4],
    of: [f64; 3],
}

pub(crate) struct Raster {
    scale: [f64; 3],
    offset: [f64; 3],
    depths: Option<[f32; 2]>,
    window: [[i64; 2]; 2],
    near: bool,
    far: bool,
    band: [f64; 2],
    keeps: [f64; 2],
    kills: bool,
    cull: [bool; 2],
    clockwise_front: bool,
    biased: [bool; 3],
    bias: [[f64; 2]; 2],
    bias_clamp: f64,
    bias_bits: i32,
    bias_floats: bool,
    line: f64,
    point: f64,
    points: [f64; 2],
}

/// Half a pixel in 256ths, to which corners snap.
const HALF: i64 = 128;

fn middle(at: i64) -> f64 {
    at as f64 + 0.5
}

fn first_from(x: f64) -> i64 {
    math::ceil_f64(x - 0.5) as i64
}

impl Raster {
    pub(crate) fn of(regs: &Regs) -> Result<Self, SimError> {
        let float = |reg| f64::from(f32::from_bits(regs.get(reg)));
        let mode = regs.get(r::PA_SU_SC_MODE_CNTL);
        let on = |of: u32, field: RegField| field.get(of) != 0;
        if on(mode, r::PA_SU_SC_MODE_CNTL_POLY_MODE) {
            return Err(SimError::Unsupported("polygons drawn as lines".into()));
        }
        let clip = regs.get(r::PA_CL_CLIP_CNTL);
        let halves = |v: u32| [i64::from(v & 0xffff), i64::from(v >> 16)];
        let mut window = [[0, i64::from(u16::MAX)]; 2];
        for ([first, last], past) in [
            ([r::PA_SC_SCREEN_SCISSOR_TL, r::PA_SC_SCREEN_SCISSOR_BR], 0),
            ([r::PA_SC_WINDOW_SCISSOR_TL, r::PA_SC_WINDOW_SCISSOR_BR], 1),
            (
                [r::PA_SC_VPORT_SCISSOR_0_TL, r::PA_SC_VPORT_SCISSOR_0_BR],
                1,
            ),
        ] {
            let (first, last) = (halves(regs.get(first)), halves(regs.get(last)));
            for k in 0..2 {
                window[k][0] = window[k][0].max(first[k]);
                window[k][1] = window[k][1].min(last[k] + past);
            }
        }
        let control = regs.get(r::DB_VIEWPORT_CONTROL);
        let clamps = !on(control, r::DB_VIEWPORT_CONTROL_DISABLE_VIEWPORT_CLAMP);
        let depths = [r::PA_SC_VPORT_ZMIN_0, r::PA_SC_VPORT_ZMAX_0];
        let depths = depths.map(|reg| f32::from_bits(regs.get(reg)));
        let fmt = regs.get(r::PA_SU_POLY_OFFSET_DB_FMT_CNTL);
        let bits = r::PA_SU_POLY_OFFSET_DB_FMT_CNTL_POLY_OFFSET_NEG_NUM_DB_BITS.get(fmt);
        let eighths = |v: u32| f64::from(v) / 8.0;
        let limits = regs.get(r::PA_SU_POINT_MINMAX);
        Ok(Self {
            scale: [
                float(r::PA_CL_VPORT_XSCALE),
                float(r::PA_CL_VPORT_YSCALE),
                float(r::PA_CL_VPORT_ZSCALE),
            ],
            offset: [
                float(r::PA_CL_VPORT_XOFFSET),
                float(r::PA_CL_VPORT_YOFFSET),
                float(r::PA_CL_VPORT_ZOFFSET),
            ],
            depths: clamps.then_some(depths),
            window,
            near: !on(clip, r::PA_CL_CLIP_CNTL_ZCLIP_NEAR_DISABLE),
            far: !on(clip, r::PA_CL_CLIP_CNTL_ZCLIP_FAR_DISABLE),
            band: [
                float(r::PA_CL_GB_HORZ_CLIP_ADJ),
                float(r::PA_CL_GB_VERT_CLIP_ADJ),
            ],
            keeps: [
                float(r::PA_CL_GB_HORZ_DISC_ADJ),
                float(r::PA_CL_GB_VERT_DISC_ADJ),
            ],
            kills: on(clip, r::PA_CL_CLIP_CNTL_DX_RASTERIZATION_KILL),
            cull: [
                on(mode, r::PA_SU_SC_MODE_CNTL_CULL_FRONT),
                on(mode, r::PA_SU_SC_MODE_CNTL_CULL_BACK),
            ],
            clockwise_front: on(mode, r::PA_SU_SC_MODE_CNTL_FACE),
            biased: [
                on(mode, r::PA_SU_SC_MODE_CNTL_POLY_OFFSET_FRONT_ENABLE),
                on(mode, r::PA_SU_SC_MODE_CNTL_POLY_OFFSET_BACK_ENABLE),
                on(mode, r::PA_SU_SC_MODE_CNTL_POLY_OFFSET_PARA_ENABLE),
            ],
            bias: [
                [
                    float(r::PA_SU_POLY_OFFSET_FRONT_SCALE) / 16.0,
                    float(r::PA_SU_POLY_OFFSET_FRONT_OFFSET),
                ],
                [
                    float(r::PA_SU_POLY_OFFSET_BACK_SCALE) / 16.0,
                    float(r::PA_SU_POLY_OFFSET_BACK_OFFSET),
                ],
            ],
            bias_clamp: float(r::PA_SU_POLY_OFFSET_CLAMP),
            bias_bits: i32::from(bits as u8 as i8),
            bias_floats: on(
                fmt,
                r::PA_SU_POLY_OFFSET_DB_FMT_CNTL_POLY_OFFSET_DB_IS_FLOAT_FMT,
            ),
            line: eighths(r::PA_SU_LINE_CNTL_WIDTH.get(regs.get(r::PA_SU_LINE_CNTL))),
            point: eighths(r::PA_SU_POINT_SIZE_WIDTH.get(regs.get(r::PA_SU_POINT_SIZE))),
            points: [
                eighths(r::PA_SU_POINT_MINMAX_MIN_SIZE.get(limits)),
                eighths(r::PA_SU_POINT_MINMAX_MAX_SIZE.get(limits)),
            ],
        })
    }

    pub(crate) fn rasterizes(&self) -> bool {
        !self.kills && self.window.iter().all(|w| w[0] < w[1])
    }

    fn inside(&self, at: [f64; 4]) -> [f64; 7] {
        let [x, y, z, w] = at;
        let [bx, by] = self.band;
        [
            w - 1e-30,
            if self.near { z } else { 1.0 },
            if self.far { w - z } else { 1.0 },
            bx * w - x,
            bx * w + x,
            by * w - y,
            by * w + y,
        ]
    }

    fn cut(&self, corners: &[Corner]) -> Vec<Cut> {
        let closed = corners.len() > 2;
        let mut left: Vec<Cut> = corners
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let mut of = [0.0; 3];
                of[i] = 1.0;
                let at = c.at.map(f64::from);
                Cut { at, of }
            })
            .collect();
        for plane in 0..7 {
            let n = left.len();
            let mut kept = Vec::new();
            for i in 0..n {
                let (a, b) = (left[i], left[(i + 1) % n]);
                let (da, db) = (self.inside(a.at)[plane], self.inside(b.at)[plane]);
                if da >= 0.0 {
                    kept.push(a);
                }
                let last = !closed && i + 1 == n;
                if (da >= 0.0) != (db >= 0.0) && !last {
                    let t = da / (da - db);
                    let mix = |a: f64, b: f64| a + (b - a) * t;
                    kept.push(Cut {
                        at: core::array::from_fn(|k| mix(a.at[k], b.at[k])),
                        of: core::array::from_fn(|k| mix(a.of[k], b.of[k])),
                    });
                }
            }
            left = kept;
        }
        left
    }

    fn placed(&self, c: &Cut) -> Placed {
        let over_w = 1.0 / c.at[3];
        let on = |k: usize| c.at[k] * over_w * self.scale[k] + self.offset[k];
        let snapped = |v: f64| math::round_ties_even_f64(v * 256.0) / 256.0;
        Placed {
            at: [snapped(on(0)), snapped(on(1)), on(2)],
            over_w,
            of: c.of,
        }
    }

    fn bounded(&self, z: f64) -> f32 {
        let z = z as f32;
        self.depths.map_or(z, |[low, high]| z.max(low).min(high))
    }

    fn moved(&self, which: usize, steep: f64, deep: f64) -> f64 {
        if !self.biased[which] {
            return 0.0;
        }
        let [scale, units] = self.bias[usize::from(which == 1)];
        let exponent = match self.bias_floats && deep > 0.0 {
            true => math::floor_f64(math::log2_f64(deep)) as i32,
            false => 0,
        };
        let unit = math::ldexp_f64(1.0, exponent + self.bias_bits);
        let by = steep * scale + units * unit;
        match self.bias_clamp {
            c if c > 0.0 => by.min(c),
            c if c < 0.0 => by.max(c),
            _ => by,
        }
    }

    fn quads(
        &self,
        [xs, ys]: [[i64; 2]; 2],
        covers: impl Fn(i64, i64) -> bool,
        tell: impl Fn(i64, i64) -> Pixel,
        out: &mut Vec<Quad>,
    ) {
        let cut = |[a, b]: [i64; 2], k: usize| [a.max(self.window[k][0]), b.min(self.window[k][1])];
        let (xs, ys) = (cut(xs, 0), cut(ys, 1));
        if xs[0] >= xs[1] || ys[0] >= ys[1] {
            return;
        }
        for y in (ys[0] & !1..ys[1]).step_by(2) {
            for x in (xs[0] & !1..xs[1]).step_by(2) {
                let at = |l: i64| (x + (l & 1), y + (l >> 1));
                let within =
                    |(x, y)| x >= xs[0] && x < xs[1] && y >= ys[0] && y < ys[1] && covers(x, y);
                let mask = (0..4).fold(0, |m, l| m | u32::from(within(at(l))) << l);
                if mask != 0 {
                    out.push(Quad {
                        at: [x as u32, y as u32],
                        covers: mask,
                        pixels: core::array::from_fn(|l| {
                            let (x, y) = at(l as i64);
                            tell(x, y)
                        }),
                    });
                }
            }
        }
    }

    pub(crate) fn covered(&self, corners: &[Corner]) -> Covered {
        let mut quads = Vec::new();
        let back = match corners {
            [one] => {
                self.point_of(one, &mut quads);
                false
            }
            [_, _] => {
                self.line_of(corners, &mut quads);
                false
            }
            _ => self.triangle_of(corners, &mut quads),
        };
        Covered { quads, back }
    }

    fn point_of(&self, c: &Corner, out: &mut Vec<Quad>) {
        let at = c.at.map(f64::from);
        let [x, y, z, w] = at;
        let far = |v: f64, k: usize| v.abs() > self.keeps[k] * w;
        let cut = self.near && z < 0.0 || self.far && z > w;
        if w <= 0.0 || cut || far(x, 0) || far(y, 1) {
            return;
        }
        let p = self.placed(&Cut { at, of: [0.0; 3] });
        let size = c.size.map_or(self.point, f64::from);
        let size = size.max(self.points[0]).min(self.points[1]);
        let from = [p.at[0] - size / 2.0, p.at[1] - size / 2.0];
        let spans = from.map(|f| [first_from(f), first_from(f + size)]);
        let z = self.bounded(p.at[2] + self.moved(2, 0.0, p.at[2]));
        let tell = |x: i64, y: i64| {
            let on = [x, y];
            let way = core::array::from_fn(|k| ((middle(on[k]) - from[k]) / size) as f32);
            Pixel {
                persp: way,
                linear: way,
                z,
                w: w as f32,
            }
        };
        self.quads(spans, |_, _| true, tell, out);
    }

    fn line_of(&self, corners: &[Corner], out: &mut Vec<Quad>) {
        let cut = self.cut(corners);
        let [a, b] = cut[..] else { return };
        let (a, b) = (self.placed(&a), self.placed(&b));
        let way = [b.at[0] - a.at[0], b.at[1] - a.at[1]];
        let k = usize::from(way[1].abs() > way[0].abs());
        if way[k] == 0.0 {
            return;
        }
        let along = |p: i64| (middle(p) - a.at[k]) / way[k];
        let steps = match way[k] > 0.0 {
            true => [first_from(a.at[k]), first_from(b.at[k])],
            false => [first_from(b.at[k]), first_from(a.at[k])].map(|p| {
                let exact = |v: f64| math::fract_f64(v - 0.5) == 0.0;
                let end = if p == first_from(b.at[k]) { b } else { a };
                p + i64::from(exact(end.at[k]))
            }),
        };
        let wide = math::round_ties_even_f64(self.line).max(1.0);
        let row = |t: f64| {
            let mid = a.at[1 - k] + way[1 - k] * t;
            // On the edge of two pixels it is in the first.
            math::ceil_f64(mid - (wide - 1.0) / 2.0) as i64 - 1
        };
        let ends = [a.at[1 - k], b.at[1 - k]];
        let [low, high] = [ends[0].min(ends[1]), ends[0].max(ends[1])];
        let beside = [
            math::floor_f64(low - wide) as i64,
            math::ceil_f64(high + wide) as i64 + 1,
        ];
        let split = |x: i64, y: i64| if k == 0 { [x, y] } else { [y, x] };
        let covers = |x, y| {
            let [on, off] = split(x, y);
            let first = row(along(on));
            on >= steps[0] && on < steps[1] && off >= first && off < first + wide as i64
        };
        let moved = self.moved(2, 0.0, a.at[2].max(b.at[2]));
        let tell = |x, y| {
            let t = along(split(x, y)[0]);
            let over_w = a.over_w + (b.over_w - a.over_w) * t;
            let mix = |a: f64, b: f64| a + (b - a) * t;
            Pixel {
                persp: [
                    (mix(a.of[1] * a.over_w, b.of[1] * b.over_w) / over_w) as f32,
                    0.0,
                ],
                linear: [mix(a.of[1], b.of[1]) as f32, 0.0],
                z: self.bounded(mix(a.at[2], b.at[2]) + moved),
                w: (1.0 / over_w) as f32,
            }
        };
        let spans = if k == 0 {
            [steps, beside]
        } else {
            [beside, steps]
        };
        self.quads(spans, covers, tell, out);
    }

    fn triangle_of(&self, corners: &[Corner], out: &mut Vec<Quad>) -> bool {
        let cut: Vec<Placed> = self.cut(corners).iter().map(|c| self.placed(c)).collect();
        let area = |[a, b, c]: [Placed; 3]| {
            (b.at[0] - a.at[0]) * (c.at[1] - a.at[1]) - (b.at[1] - a.at[1]) * (c.at[0] - a.at[0])
        };
        let fan = || (2..cut.len()).map(|i| [cut[0], cut[i - 1], cut[i]]);
        let whole: f64 = fan().map(area).sum();
        let back = (whole > 0.0) != self.clockwise_front;
        if whole == 0.0 || self.cull[usize::from(back)] {
            return back;
        }
        let deep = cut.iter().map(|c| c.at[2]).fold(f64::MIN, f64::max);
        for [a, b, c] in fan() {
            let twice = area([a, b, c]);
            if twice != 0.0 {
                self.fill([a, b, c], twice, usize::from(back), deep, out);
            }
        }
        back
    }

    fn fill(
        &self,
        [a, b, c]: [Placed; 3],
        twice: f64,
        side: usize,
        deep: f64,
        out: &mut Vec<Quad>,
    ) {
        let grid = |p: &Placed| [0, 1].map(|k| (p.at[k] * 256.0) as i64);
        let turn = if twice < 0.0 { -1 } else { 1 };
        let edges = [[&b, &c], [&c, &a], [&a, &b]].map(|e| e.map(grid));
        // The top-left rule.
        let past = |[p, q]: [[i64; 2]; 2], x: i64, y: i64| {
            let on = [x * 256 + HALF, y * 256 + HALF];
            let way = [q[0] - p[0], q[1] - p[1]];
            let side = turn * (way[0] * (on[1] - p[1]) - way[1] * (on[0] - p[0]));
            let first = turn * way[1] < 0 || way[1] == 0 && turn * way[0] > 0;
            side > 0 || side == 0 && first
        };
        let covers = |x, y| edges.iter().all(|&e| past(e, x, y));
        let slope = |k: usize| {
            let (o, s) = (1 - k, if k == 0 { 1.0 } else { -1.0 });
            let d = |p: &Placed, i: usize| p.at[i] - a.at[i];
            s * (d(&b, 2) * d(&c, o) - d(&c, 2) * d(&b, o)) / twice
        };
        let [dx, dy] = [slope(0), slope(1)];
        let moved = self.moved(side, dx.abs().max(dy.abs()), deep);
        let tell = |x: i64, y: i64| {
            let (px, py) = (middle(x) - a.at[0], middle(y) - a.at[1]);
            let lb = (px * (c.at[1] - a.at[1]) - py * (c.at[0] - a.at[0])) / twice;
            let lc = ((b.at[0] - a.at[0]) * py - (b.at[1] - a.at[1]) * px) / twice;
            let l = [1.0 - lb - lc, lb, lc];
            let three = [&a, &b, &c];
            let sum = |f: &dyn Fn(&Placed) -> f64| (0..3).map(|k| l[k] * f(three[k])).sum::<f64>();
            let over_w = sum(&|p| p.over_w);
            Pixel {
                persp: [1, 2].map(|k| (sum(&|p| p.of[k] * p.over_w) / over_w) as f32),
                linear: [1, 2].map(|k| sum(&|p| p.of[k]) as f32),
                z: self.bounded(sum(&|p| p.at[2]) + moved),
                w: (1.0 / over_w) as f32,
            }
        };
        let bounds = [0, 1].map(|k| {
            let all = [a.at[k], b.at[k], c.at[k]];
            let low = all.iter().copied().fold(f64::MAX, f64::min);
            let high = all.iter().copied().fold(f64::MIN, f64::max);
            [math::floor_f64(low) as i64, math::ceil_f64(high) as i64 + 1]
        });
        self.quads(bounds, covers, tell, out);
    }
}
