//! A convolution as matrix products, for graphics cards that Burn reaches through WGSL. There Burn has one kernel for a
//! convolution, and it is many times slower than its matrix products (docs/design/fine-detail-on-burn.md). teepean found
//! this and showed what it gains (pull request 11).
//!
//! - A 1×1 convolution is one product: the weights by the input's channels.
//! - A convolution that skips places (stride 2) is one product too: the weights by the windows it reads, each window a
//!   column. This is pull request 11's way.
//! - Any other 3×3 convolution goes by Winograd's method (S. Winograd, 1980; for networks A. Lavin and S. Gray, 2015,
//!   arXiv:1509.09308): the input is cut into squares that overlap by two pixels, each square and the weights are changed
//!   into another form in which a square's convolution is one multiplication a number, and the result is changed back. A
//!   square of `m` × `m` results takes (m + 2)² multiplications for each pair of channels instead of 9 m². In that form
//!   each place in the square is a matrix product over the channels, so the whole is (m + 2)² products side by side.
//!
//! The result is the convolution's own, up to rounding.

use burn::prelude::*;
use burn::tensor::FloatDType;
use burn::tensor::TensorData;
use burn::tensor::ops::PadMode;

/// The kernel's side that goes by Winograd's method.
const KERNEL: usize = 3;

/// What the card is given at once: as many multiplications as keep even a slow card busy for well under a second (17
/// billion operations), and as many numbers as 128 MB hold in f32.
const MULTIPLICATIONS_AT_ONCE: f64 = (1u64 << 33) as f64;
const NUMBERS_AT_ONCE: f64 = (1u64 << 25) as f64;

/// The three changes of Winograd's method along one axis, for squares of `m` results: of the input (`[n, n]`, with
/// n = m + 2), of the weights (`[n, 3]`) and back (`[m, n]`).
struct Changes {
    m: usize,
    input: &'static [f64],
    weights: &'static [f64],
    back: &'static [f64],
}

/// Squares of 2 × 2 results: 16 multiplications instead of 36. Its numbers are 1 and ½, so it rounds little: for f16.
const TWO: Changes = Changes {
    m: 2,
    #[rustfmt::skip]
    input: &[
        1.0, 0.0, -1.0, 0.0,
        0.0, 1.0, 1.0, 0.0,
        0.0, -1.0, 1.0, 0.0,
        0.0, 1.0, 0.0, -1.0,
    ],
    #[rustfmt::skip]
    weights: &[
        1.0, 0.0, 0.0,
        0.5, 0.5, 0.5,
        0.5, -0.5, 0.5,
        0.0, 0.0, 1.0,
    ],
    #[rustfmt::skip]
    back: &[
        1.0, 1.0, 1.0, 0.0,
        0.0, 1.0, -1.0, -1.0,
    ],
};

/// Squares of 4 × 4 results: 36 multiplications instead of 144. Its numbers reach from 1/24 to 8: for f32.
const FOUR: Changes = Changes {
    m: 4,
    #[rustfmt::skip]
    input: &[
        4.0, 0.0, -5.0, 0.0, 1.0, 0.0,
        0.0, -4.0, -4.0, 1.0, 1.0, 0.0,
        0.0, 4.0, -4.0, -1.0, 1.0, 0.0,
        0.0, -2.0, -1.0, 2.0, 1.0, 0.0,
        0.0, 2.0, -1.0, -2.0, 1.0, 0.0,
        0.0, 4.0, 0.0, -5.0, 0.0, 1.0,
    ],
    #[rustfmt::skip]
    weights: &[
        1.0 / 4.0, 0.0, 0.0,
        -1.0 / 6.0, -1.0 / 6.0, -1.0 / 6.0,
        -1.0 / 6.0, 1.0 / 6.0, -1.0 / 6.0,
        1.0 / 24.0, 1.0 / 12.0, 1.0 / 6.0,
        1.0 / 24.0, -1.0 / 12.0, 1.0 / 6.0,
        0.0, 0.0, 1.0,
    ],
    #[rustfmt::skip]
    back: &[
        1.0, 1.0, 1.0, 1.0, 1.0, 0.0,
        0.0, 1.0, -1.0, 2.0, -2.0, 0.0,
        0.0, 1.0, 1.0, 4.0, 4.0, 0.0,
        0.0, 1.0, -1.0, 8.0, -8.0, 1.0,
    ],
};

/// `a` (`[rows, columns]`) along both axes of a square at once: the matrix, `[rows², columns²]`, that changes a square
/// written as one row of numbers.
fn both_axes(a: &[f64], rows: usize, columns: usize) -> Vec<f32> {
    let at = |r: usize, c: usize| a.get(r * columns + c).copied().unwrap_or(0.0);
    let (r2, c2) = (rows * rows, columns * columns);
    (0..r2 * c2)
        .map(|i| {
            let (r, c) = (i / c2, i % c2);
            (at(r / rows, c / columns) * at(r % rows, c % columns)) as f32
        })
        .collect()
}

/// `weights`, `[out, in, 3, 3]`, after `change` (`[n, 3]`) along both axes: `[n², out, in]`. Made on the processor, in
/// about a second for the whole VAE: on the card Burn times its kernels for each layer's sizes first, which takes longer.
fn changed(weights: &[f32], change: &[f64], n: usize) -> Vec<f32> {
    const SQUARE: usize = KERNEL * KERNEL;
    let mut all = Vec::with_capacity(weights.len() / SQUARE * n * n);
    for row in both_axes(change, n, KERNEL).as_chunks::<SQUARE>().0 {
        all.extend(weights.as_chunks::<SQUARE>().0.iter().map(|kernel| kernel.iter().zip(row).map(|(w, c)| w * c).sum::<f32>()));
    }
    all
}

/// A convolution's weights in the form its products take.
pub(crate) enum Products {
    /// By windows of `k` × `k`, one every `stride` places: `[out, k² × in]`. A 1×1 convolution's windows are its input.
    Windows { k: usize, stride: usize, weights: Box<Tensor<2>> },
    /// 3×3 by Winograd's method.
    Squares(Box<Squares>),
}

/// A 3×3 convolution in squares of `m` × `m` results, with n = m + 2.
pub(crate) struct Squares {
    m: usize,
    /// The input's change, `[n², n²]`.
    input: Tensor<2>,
    /// The changed weights, `[n², out, in]`.
    weights: Tensor<3>,
    /// The change back, `[m², n²]`.
    back: Tensor<2>,
}

impl Products {
    /// The convolution with `weights`, `[out, in, k, k]`, at `stride`, as products in `dtype` on `device`.
    pub(crate) fn new(weights: Vec<f32>, [out, channels, k]: [usize; 3], stride: usize, dtype: FloatDType, device: &Device) -> Products {
        if k != KERNEL || stride != 1 {
            let weights = Tensor::<4>::from_data(TensorData::new(weights, [out, channels, k, k]), device).cast(dtype);
            let weights = weights.permute([0, 2, 3, 1]).reshape([out, k * k * channels]);
            return Products::Windows { k, stride, weights: Box::new(weights) };
        }
        let Changes { m, input, weights: of_weights, back } = if dtype == FloatDType::F16 { TWO } else { FOUR };
        let n = m + KERNEL - 1;
        let matrix = |values: Vec<f32>, rows: usize| Tensor::<2>::from_data(TensorData::new(values, [rows, n * n]), device).cast(dtype);
        Products::Squares(Box::new(Squares {
            m,
            input: matrix(both_axes(input, n, n), n * n),
            weights: Tensor::<3>::from_data(TensorData::new(changed(&weights, of_weights, n), [n * n, out, channels]), device).cast(dtype),
            back: matrix(both_axes(back, m, n), m * m),
        }))
    }

    /// How many output rows of `width` to make at once: as many as stay within [`MULTIPLICATIONS_AT_ONCE`] and
    /// [`NUMBERS_AT_ONCE`], in whole squares.
    pub(crate) fn rows_at_once(&self, width: usize) -> usize {
        // For each output pixel: how often each pair of channels is multiplied, and the numbers held of the input's form.
        let (square, pairs, [out, channels]) = match self {
            Products::Windows { weights, .. } => (1, 1.0, weights.dims()),
            Products::Squares(squares) => {
                let Squares { m, weights, .. } = squares.as_ref();
                let n = m + KERNEL - 1;
                (*m, (n * n) as f64 / (m * m) as f64, [weights.dims()[1], weights.dims()[2]])
            }
        };
        let pixels = (MULTIPLICATIONS_AT_ONCE / (pairs * (out * channels) as f64)).min(NUMBERS_AT_ONCE / (pairs * (out + channels) as f64));
        ((pixels as usize / width.max(1) / square).max(1)) * square
    }

    /// The convolution of `x`, `[1, in, H, W]`, whose border the kernel reads is already there: `[1, out, (H − k) / stride
    /// + 1, (W − k) / stride + 1]`.
    pub(crate) fn of(&self, x: Tensor<4>) -> Tensor<4> {
        let [_, c, h, w] = x.dims();
        match self {
            Products::Windows { k, stride, weights } => {
                let (k, s, out) = (*k, *stride, weights.dims()[0]);
                let (rows, columns) = ((h - k) / s + 1, (w - k) / s + 1);
                let read = if k == 1 && s == 1 { x.reshape([c, h * w]) } else { windows(x, k, s).reshape([k * k * c, rows * columns]) };
                weights.as_ref().clone().matmul(read).reshape([1, out, rows, columns])
            }
            Products::Squares(squares) => {
                let Squares { m, input, weights, back } = squares.as_ref();
                let (m, n, out) = (*m, m + KERNEL - 1, weights.dims()[1]);
                let (rows, columns) = (h + 1 - KERNEL, w + 1 - KERNEL);
                let (down, across) = (rows.div_ceil(m), columns.div_ceil(m));
                // Zeros below and on the right fill the last squares; what they add is cut off again.
                let (below, right) = (down * m - rows, across * m - columns);
                let x = if below + right > 0 { x.pad((0, right, 0, below), PadMode::Constant(0.0)) } else { x };
                let squares = windows(x, n, m).reshape([n * n, c * down * across]);
                let changed = input.clone().matmul(squares).reshape([n * n, c, down * across]);
                let y = weights.clone().matmul(changed).reshape([n * n, out * down * across]);
                let y = back.clone().matmul(y).reshape([m, m, out, down, across]);
                let y = y.permute([2, 3, 0, 4, 1]).reshape([1, out, down * m, across * m]);
                if below + right > 0 { y.slice([0..1, 0..out, 0..rows, 0..columns]) } else { y }
            }
        }
    }
}

/// The windows of `side` × `side` in `x`, `[1, C, H, W]`, one every `step` places both ways: a view, `[1, side, side, C,
/// down, across]`.
fn windows(x: Tensor<4>, side: usize, step: usize) -> Tensor<6> {
    x.unfold::<5, _>(2, side, step).unfold::<6, _>(3, side, step).permute([0, 4, 5, 1, 2, 3])
}

#[cfg(test)]
mod tests {
    use super::*;
    use burn::tensor::module::conv2d;
    use burn::tensor::ops::ConvOptions;

    /// Numbers in -1..1 in no simple order.
    fn numbers<const D: usize>(shape: [usize; D], seed: usize, device: &Device) -> Tensor<D> {
        let n = shape.iter().product::<usize>();
        let values: Vec<f32> = (0..n).map(|i| ((i * 2_654_435_761 + seed * 40_503) % 2001) as f32 / 1000.0 - 1.0).collect();
        Tensor::from_data(TensorData::new(values, shape), device)
    }

    fn values<const D: usize>(x: Tensor<D>) -> Vec<f32> {
        x.into_data().try_to_vec().unwrap()
    }

    #[test]
    fn a_convolution_as_matrix_products_is_burns_convolution() {
        if !crate::graphics_card_answers() {
            return;
        }
        let device = Device::default();
        let (c, out) = (32, 24);
        // Whole squares, and a size that leaves part of a square both ways.
        for [h, w] in [[34, 26], [37, 29]] {
            for (k, stride, dtype, within) in
                [(3, 1, FloatDType::F32, 1e-5), (3, 1, FloatDType::F16, 1e-2), (3, 2, FloatDType::F32, 1e-5), (1, 1, FloatDType::F32, 1e-5)]
            {
                if !device.supports_dtype(dtype) {
                    continue;
                }
                let (x, weights) = (numbers([1, c, h, w], 1, &device), numbers([out, c, k, k], 2, &device));
                let burns = conv2d(x.clone(), weights.clone(), None, ConvOptions::new([stride, stride], [0, 0], [1, 1], 1));
                let ours = Products::new(values(weights), [out, c, k], stride, dtype, &device).of(x.cast(dtype)).cast(FloatDType::F32);
                assert_eq!(ours.dims(), burns.dims());
                let largest = |t: Tensor<4>| t.abs().max().into_scalar::<f32>();
                let (off, size) = (largest(ours - burns.clone()), largest(burns));
                assert!(off < size * within, "{k}×{k} at stride {stride} of {h} × {w} in {dtype:?}: {off} off, of {size}");
            }
        }
    }
}
