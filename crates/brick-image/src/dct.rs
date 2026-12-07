//! The 8 by 8 DCT and its inverse by the AAN algorithm (Arai, Agui, and
//! Nakajima), as libjpeg's float DCTs compute them: 5 multiplications for
//! each 8 points rather than 64, with the rest of each coefficient's
//! scaling left to the quantization tables. The columns of a block are
//! transformed side by side, which the compiler turns into vector
//! instructions.

use std::f32::consts::{FRAC_1_SQRT_2, SQRT_2};

/// Eight values: a row or column of a block.
pub type Lanes = [f32; 8];

/// What the AAN DCT leaves each frequency from 0 to 7 scaled by, besides
/// 8: coefficient `(v, u)` comes out `8 * AAN_SCALE[v] * AAN_SCALE[u]`
/// times what it is, and the inverse takes it scaled the same.
pub const AAN_SCALE: [f64; 8] = [
    1.0,
    1.387_039_845,
    1.306_562_965,
    1.175_875_602,
    1.0,
    0.785_694_958,
    0.541_196_100,
    0.275_899_379,
];

#[inline(always)]
fn transpose(block: &mut [Lanes; 8]) {
    for i in 0..8 {
        for j in i + 1..8 {
            let value = block[i][j];
            block[i][j] = block[j][i];
            block[j][i] = value;
        }
    }
}

/// The 8 point DCT down each column of `b`, all eight side by side: row `k`
/// holds the `k`th sample of each column, and the `k`th frequency after
/// (jfdctflt.c). Written as one loop over the columns, which the compiler
/// turns into vector instructions.
#[inline(always)]
fn forward(b: &mut [Lanes; 8]) {
    for i in 0..8 {
        let tmp0 = b[0][i] + b[7][i];
        let tmp7 = b[0][i] - b[7][i];
        let tmp1 = b[1][i] + b[6][i];
        let tmp6 = b[1][i] - b[6][i];
        let tmp2 = b[2][i] + b[5][i];
        let tmp5 = b[2][i] - b[5][i];
        let tmp3 = b[3][i] + b[4][i];
        let tmp4 = b[3][i] - b[4][i];

        let tmp10 = tmp0 + tmp3;
        let tmp13 = tmp0 - tmp3;
        let tmp11 = tmp1 + tmp2;
        let tmp12 = tmp1 - tmp2;
        b[0][i] = tmp10 + tmp11;
        b[4][i] = tmp10 - tmp11;
        let z1 = (tmp12 + tmp13) * FRAC_1_SQRT_2;
        b[2][i] = tmp13 + z1;
        b[6][i] = tmp13 - z1;

        let tmp10 = tmp4 + tmp5;
        let tmp11 = tmp5 + tmp6;
        let tmp12 = tmp6 + tmp7;
        let z5 = (tmp10 - tmp12) * 0.382_683_43;
        let z2 = 0.541_196_1 * tmp10 + z5;
        let z4 = 1.306_563 * tmp12 + z5;
        let z3 = tmp11 * FRAC_1_SQRT_2;
        let z11 = tmp7 + z3;
        let z13 = tmp7 - z3;
        b[5][i] = z13 + z2;
        b[3][i] = z13 - z2;
        b[1][i] = z11 + z4;
        b[7][i] = z11 - z4;
    }
}

/// The 8 point inverse DCT down each column of `b`, all eight side by
/// side: row `k` holds the `k`th frequency of each column, and the `k`th
/// sample after (jidctflt.c).
#[inline(always)]
fn inverse(b: &mut [Lanes; 8]) {
    for i in 0..8 {
        let tmp10 = b[0][i] + b[4][i];
        let tmp11 = b[0][i] - b[4][i];
        let tmp13 = b[2][i] + b[6][i];
        let tmp12 = (b[2][i] - b[6][i]) * SQRT_2 - tmp13;
        let tmp0 = tmp10 + tmp13;
        let tmp3 = tmp10 - tmp13;
        let tmp1 = tmp11 + tmp12;
        let tmp2 = tmp11 - tmp12;

        let z13 = b[5][i] + b[3][i];
        let z10 = b[5][i] - b[3][i];
        let z11 = b[1][i] + b[7][i];
        let z12 = b[1][i] - b[7][i];
        let tmp7 = z11 + z13;
        let tmp11 = (z11 - z13) * SQRT_2;
        let z5 = (z10 + z12) * 1.847_759;
        let tmp10 = z5 - z12 * 1.082_392_2;
        let tmp12 = z5 - z10 * 2.613_126;
        let tmp6 = tmp12 - tmp7;
        let tmp5 = tmp11 - tmp6;
        let tmp4 = tmp10 - tmp5;
        b[0][i] = tmp0 + tmp7;
        b[7][i] = tmp0 - tmp7;
        b[1][i] = tmp1 + tmp6;
        b[6][i] = tmp1 - tmp6;
        b[2][i] = tmp2 + tmp5;
        b[5][i] = tmp2 - tmp5;
        b[3][i] = tmp3 + tmp4;
        b[4][i] = tmp3 - tmp4;
    }
}

/// The coefficients of a block of samples, `rows[y][x]`, as `out[v][u]`,
/// each scaled as [`AAN_SCALE`] says.
#[inline(always)]
pub fn forward_2d(mut block: [Lanes; 8]) -> [Lanes; 8] {
    // Down the columns, then across as the columns of the block turned.
    forward(&mut block);
    transpose(&mut block);
    forward(&mut block);
    transpose(&mut block);
    block
}

/// The samples of a block, `out[y][x]`, from its coefficients `in[v][u]`
/// scaled as [`AAN_SCALE`] says, and divided by 8.
#[inline(always)]
pub fn inverse_2d(mut block: [Lanes; 8]) -> [Lanes; 8] {
    inverse(&mut block);
    transpose(&mut block);
    inverse(&mut block);
    transpose(&mut block);
    block
}

/// What to multiply each coefficient by for the AAN DCT: `table` times its
/// AAN scale, times `factor`.
pub fn scaled_table(table: &[f64; 64], factor: f64) -> [f32; 64] {
    std::array::from_fn(|i| (table[i] * AAN_SCALE[i / 8] * AAN_SCALE[i % 8] * factor) as f32)
}

#[cfg(test)]
mod tests {
    use std::f64::consts::PI;

    use super::*;

    /// The DCT as JPEG defines it (A.3.3).
    fn reference(samples: &[[f64; 8]; 8]) -> [[f64; 8]; 8] {
        let c = |u: usize| if u == 0 { 1.0 / 2f64.sqrt() } else { 1.0 };
        std::array::from_fn(|v| {
            std::array::from_fn(|u| {
                let mut sum = 0.0;
                for (y, row) in samples.iter().enumerate() {
                    for (x, sample) in row.iter().enumerate() {
                        sum += sample
                            * ((2 * x + 1) as f64 * u as f64 * PI / 16.0).cos()
                            * ((2 * y + 1) as f64 * v as f64 * PI / 16.0).cos();
                    }
                }
                c(u) * c(v) * sum / 4.0
            })
        })
    }

    fn samples() -> [[f64; 8]; 8] {
        std::array::from_fn(|y| std::array::from_fn(|x| ((x * 37 + y * 91) % 255) as f64 - 128.0))
    }

    #[test]
    fn forward_matches_the_standard() {
        let samples = samples();
        let expected = reference(&samples);
        let out = forward_2d(samples.map(|row| row.map(|s| s as f32)));
        for v in 0..8 {
            for u in 0..8 {
                let got = f64::from(out[v][u]) / (8.0 * AAN_SCALE[v] * AAN_SCALE[u]);
                assert!((got - expected[v][u]).abs() < 0.01, "{v} {u}");
            }
        }
    }

    #[test]
    fn inverse_undoes_forward() {
        let samples = samples();
        let coefficients = reference(&samples);
        let scaled: [Lanes; 8] = std::array::from_fn(|v| {
            std::array::from_fn(|u| (coefficients[v][u] * AAN_SCALE[v] * AAN_SCALE[u] / 8.0) as f32)
        });
        let out = inverse_2d(scaled);
        for y in 0..8 {
            for x in 0..8 {
                assert!(
                    (f64::from(out[y][x]) - samples[y][x]).abs() < 0.01,
                    "{y} {x}"
                );
            }
        }
    }
}
