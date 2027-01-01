//! FLUX.2 \[klein\]'s transformer ([`crate::klein`] says what it is) on Candle's Metal device. It gives what Burn's gives up to
//! rounding, and needs no tuning on the first tile. The small steps of a block are RePixel's shaders on every Mac with Apple
//! silicon; its products and its attention are too on the matrix units of an M5's graphics cores ([`Units`]), and Candle's
//! elsewhere.
//!
//! - Every token is in one tensor from the first block to the last, the instruction's before the pictures'. A double block
//!   treats them as two streams with layers of their own, each a pass over its own tokens.
//! - What blocks pass on stays in f32. The layers and the attention run in f16, as on a PC.
//! - The weights stay in 4 bits in memory, and a layer's are unpacked for its one product.

use super::{COLUMNS, Card, HEAD, LANES, Over, ROWS, bind, kernel, ready, size};
use crate::gguf::{Gguf, Q4_BLOCK, Q4_BLOCK_BYTES, Stored};
use crate::klein::network::{At, Block, Job, Keep, Reader, Shape as Network, Step, Stream, TEXTS, angles, steps};
use crate::weights::WeightsError;
use crate::{Fault, LoadError, MacShaders};
use candle_core::{CpuStorage, CustomOp1, DType, Device, Layout, MetalStorage, Result, Shape, Tensor, bail};
use candle_metal_kernels::MetalKernelError;
use candle_metal_kernels::metal::{ComputeCommandEncoder, ComputePipeline};
use objc2_metal::{MTLDevice, MTLGPUFamily};
use std::ops::Range;

/// The blocks between two waits for the card, on the matrix units. Without them it is every block: one takes an M1 a second.
const BLOCKS_A_WAIT: usize = 2;
/// The keys the attention takes at a time (`KEYS` in units.metal).
const KEYS: usize = 64;

/// The sizes a kernel reads (`Shares` in the shaders).
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Shares {
    first: u32,
    tokens: u32,
    width: u32,
    features: u32,
    apart: u32,
}

/// The sizes of the attention (`Sizes` in units.metal).
#[derive(Clone, Copy)]
#[repr(C)]
struct Sizes {
    tokens: u32,
    heads: u32,
    wide: u32,
    width: u32,
}

/// One run of a kernel, writing its result from the value `at` of the new tensor on.
struct Pass<'a, S> {
    kernel: &'a ComputePipeline,
    at: usize,
    sizes: S,
    inputs: Vec<(usize, &'a Tensor)>,
    over: Over,
}

/// Passes that fill one new tensor.
struct Passes<'a, S> {
    passes: Vec<Pass<'a, S>>,
    shape: Shape,
    dtype: DType,
}

impl<S> Passes<'_, S> {
    fn go(&self) -> Result<Tensor> {
        match self.passes.first().and_then(|p| p.inputs.first()) {
            Some((_, first)) => first.apply_op1_no_bwd(self),
            None => bail!("a shader without an input"),
        }
    }
}

impl<S> CustomOp1 for Passes<'_, S> {
    fn name(&self) -> &'static str {
        "repixel-klein"
    }

    fn cpu_fwd(&self, _: &CpuStorage, _: &Layout) -> Result<(CpuStorage, Shape)> {
        bail!("this shader runs on the graphics card only")
    }

    fn metal_fwd(&self, first: &MetalStorage, _: &Layout) -> Result<(MetalStorage, Shape)> {
        let device = candle_core::backend::BackendStorage::device(first);
        let result = device.new_buffer(self.shape.elem_count(), self.dtype, "repixel")?;
        let guard = device.command_encoder()?;
        let encoder: &ComputeCommandEncoder = guard.as_ref();
        for pass in &self.passes {
            encoder.set_compute_pipeline_state(pass.kernel);
            encoder.set_output_buffer(0, Some(&result), pass.at * self.dtype.size_in_bytes());
            encoder.set_bytes(1, &pass.sizes);
            for (place, input) in &pass.inputs {
                bind(encoder, *place, input)?;
            }
            match pass.over {
                Over::Groups(groups) => encoder.dispatch_thread_groups(groups, size(LANES, 1, 1)),
                Over::Threads(threads) => encoder.dispatch_threads(threads, size(8 * LANES, 1, 1)),
            }
        }
        Ok((MetalStorage::new(result, device.clone(), self.shape.elem_count(), self.dtype), self.shape.clone()))
    }
}

/// The SIMD groups that make a product of `tokens` by `features`.
fn products(tokens: usize, features: usize) -> Over {
    Over::Groups(size(features / COLUMNS, tokens / ROWS, 1))
}

/// The steps every Mac takes through RePixel's shaders.
struct Steps {
    unpack: ComputePipeline,
    norm: ComputePipeline,
    turn: ComputePipeline,
    gate: ComputePipeline,
    residual: ComputePipeline,
}

impl Steps {
    fn new(card: &Card) -> std::result::Result<Steps, MetalKernelError> {
        let library = card.new_library_with_source(include_str!("klein_steps.metal"), None)?;
        let kernel = |name: &str| kernel(card, &library, name, &[]);
        Ok(Steps { unpack: kernel("unpack_q4")?, norm: kernel("norm")?, turn: kernel("turn")?, gate: kernel("gate")?, residual: kernel("residual")? })
    }
}

/// The products, each with what follows it, and the attention, on the matrix units.
struct Units {
    attend: ComputePipeline,
    layer: ComputePipeline,
    exact: ComputePipeline,
    gated: ComputePipeline,
    onto: ComputePipeline,
    both_onto: ComputePipeline,
}

impl Units {
    fn new(card: &Card) -> std::result::Result<Units, MetalKernelError> {
        let library = card.new_library_with_source(concat!(include_str!("units.metal"), include_str!("klein_units.metal")), None)?;
        let kernel = |name: &str, [gated, onto, beside]: [bool; 3]| kernel(card, &library, name, &[false, false, gated, onto, beside]);
        let plain = [false; 3];
        Ok(Units {
            attend: kernel("attend_f16", plain)?,
            layer: kernel("layer_f16", plain)?,
            exact: kernel("layer_f32", plain)?,
            gated: kernel("layer_f16", [true, false, false])?,
            onto: kernel("layer_f32", [false, true, false])?,
            both_onto: kernel("layer_f32", [false, true, true])?,
        })
    }
}

/// A matrix's Q4_0 blocks, `[features, width / 32 × 18]` bytes.
struct Packed {
    blocks: Tensor,
    width: usize,
}

/// Puts the blocks' layers on the card as the file has them.
struct OnCard<'a>(&'a Device);

impl Keep for OnCard<'_> {
    type Matrix = Packed;
    type Row = Tensor;
    type Error = LoadError;

    fn matrix(&self, name: &str, stored: Stored, bytes: &[u8], [features, width]: [usize; 2]) -> std::result::Result<Packed, LoadError> {
        if stored != Stored::Q4_0 {
            return Err(WeightsError::Dtype(name.to_owned()).into());
        }
        let blocks = Tensor::from_raw_buffer(bytes, DType::U8, &[features, width / Q4_BLOCK * Q4_BLOCK_BYTES], self.0)?;
        Ok(Packed { blocks, width })
    }

    fn row(&self, values: Vec<f32>) -> std::result::Result<Tensor, LoadError> {
        let width = values.len();
        Ok(Tensor::from_vec(values, width, self.0)?)
    }
}

/// A step's shifts, scales and gates on the card, each a row as wide as the network.
struct CardStep {
    double: [Vec<Tensor>; 2],
    single: Vec<Tensor>,
    last: Vec<Tensor>,
}

impl CardStep {
    fn new(step: &Step, width: usize, device: &Device) -> Result<CardStep> {
        let rows = |values: &[f32]| values.chunks_exact(width).map(|row| Tensor::from_slice(row, width, device)).collect::<Result<Vec<_>>>();
        Ok(CardStep { double: [rows(&step.double[0])?, rows(&step.double[1])?], single: rows(&step.single)?, last: rows(&step.last)? })
    }
}

/// A stream's layer with the tokens it is for.
type Part<'a> = (Range<usize>, &'a Packed);

pub(crate) struct Klein {
    shape: Network,
    kernels: Steps,
    units: Option<Units>,
    blocks: Vec<Block<Packed, Tensor>>,
    /// The layers before the first block and after the last, `[features, width]` in f16.
    image_in: Tensor,
    image_out: Tensor,
    texts: [Tensor; TEXTS],
    steps: Vec<CardStep>,
    cos: Tensor,
    sin: Tensor,
    words: usize,
    squares: usize,
    device: Device,
}

impl Klein {
    /// Whether the matrix units' shaders are written for a network of `shape` with `words` and `pictures` tokens.
    fn fits(shape: Network, words: usize, pictures: usize) -> bool {
        [shape.width, shape.hidden, shape.patch].iter().all(|n| n.is_multiple_of(COLUMNS))
            && [words, pictures / 2].iter().all(|n| n.is_multiple_of(ROWS))
            && (words + pictures).is_multiple_of(KEYS)
    }

    /// The network in `file` for `job`, with what this computer runs of the shaders `wanted`; `None` where it or the network
    /// takes none.
    pub(crate) fn load(file: &mut Gguf, job: &Job<'_>, device: &Device, wanted: MacShaders) -> std::result::Result<Option<Klein>, LoadError> {
        let Device::Metal(metal) = device else { return Ok(None) };
        let card = metal.metal_device();
        let has = |family| card.as_ref().supportsFamily(family);
        let shape = Network::read(file)?;
        let words = job.words(shape)?;
        let squares = job.grid * job.grid;
        if wanted == MacShaders::Candle || shape.head != HEAD || !has(MTLGPUFamily::Apple7) {
            return Ok(None);
        }
        let Some(kernels) = ready("the joined steps", Steps::new(card)) else { return Ok(None) };
        let units = wanted == MacShaders::MatrixUnits && Self::fits(shape, words, 2 * squares) && has(MTLGPUFamily::Apple10);
        let units = if units { ready("the matrix units", Units::new(card)) } else { None };
        log::info!("FLUX.2 [klein] uses RePixel's shaders {}", if units.is_some() { "and the chip's matrix units" } else { "without matrix units" });
        let (width, patch) = (shape.width, shape.patch);
        let steps = steps(file, width, job.noise)?.iter().map(|s| CardStep::new(s, width, device)).collect::<Result<Vec<_>>>()?;
        let mut plain = |name: &str, out: usize, input: usize| -> std::result::Result<Tensor, LoadError> {
            let values = file.floats(name, &[out, input])?;
            Ok(Tensor::from_vec(values, (out, input), &Device::Cpu)?.to_dtype(DType::F16)?.to_device(device)?)
        };
        let (image_in, image_out) = (plain("img_in.weight", width, patch)?, plain("final_layer.linear.weight", patch, width)?);
        let keep = OnCard(device);
        let mut reader = Reader { file, shape, keep: &keep };
        let blocks = (0..shape.blocks()).map(|i| reader.block(i)).collect::<std::result::Result<Vec<_>, _>>()?;
        let angles = angles(HEAD, words, job.grid);
        let turned = |f: fn(f32) -> f32| Tensor::from_vec(angles.iter().copied().map(f).collect::<Vec<f32>>(), angles.len(), device);
        let text = |t: &[f32]| Tensor::from_slice(t, (words, width), device);
        let klein = Klein {
            shape,
            kernels,
            units,
            blocks,
            image_in,
            image_out,
            texts: [text(job.texts[0])?, text(job.texts[1])?],
            steps,
            cos: turned(f32::cos)?,
            sin: turned(f32::sin)?,
            words,
            squares,
            device: device.clone(),
        };
        device.synchronize()?;
        Ok(Some(klein))
    }

    pub(crate) fn shape(&self) -> Network {
        self.shape
    }

    /// The shaders in use.
    pub(crate) fn shaders(&self) -> MacShaders {
        if self.units.is_some() { MacShaders::MatrixUnits } else { MacShaders::Joined }
    }

    fn tokens(&self) -> usize {
        self.words + 2 * self.squares
    }

    /// `layer_norm(x) · (1 + scale) + shift` of each stream's tokens.
    fn modulate(&self, x: &Tensor, streams: &[(Range<usize>, &Tensor, &Tensor)]) -> Result<Tensor> {
        let width = self.shape.width;
        let parts = streams.iter().map(|(tokens, ..)| x.narrow(0, tokens.start, tokens.len())).collect::<Result<Vec<_>>>()?;
        let passes = streams.iter().zip(&parts).map(|((tokens, shift, scale), part)| Pass {
            kernel: &self.kernels.norm,
            at: tokens.start * width,
            sizes: Shares { width: width as u32, ..Shares::default() },
            inputs: vec![(2, part), (3, *shift), (4, *scale)],
            over: Over::Groups(size(tokens.len(), 1, 1)),
        });
        Passes { passes: passes.collect(), shape: x.shape().clone(), dtype: DType::F16 }.go()
    }

    /// `x`, in f16, through the layer `w` in f16; the result in f32.
    fn exact(&self, x: &Tensor, w: &Tensor) -> Result<Tensor> {
        let Some(units) = &self.units else { return x.to_dtype(DType::F32)?.matmul(&w.to_dtype(DType::F32)?.t()?) };
        let ((tokens, width), (features, _)) = (x.dims2()?, w.dims2()?);
        let pass = Pass {
            kernel: &units.exact,
            at: 0,
            sizes: Shares { width: width as u32, features: features as u32, ..Shares::default() },
            inputs: vec![(2, x), (3, w)],
            over: products(tokens, features),
        };
        Passes { passes: vec![pass], shape: Shape::from((tokens, features)), dtype: DType::F32 }.go()
    }

    /// The weights of `layer` in f16, for one product.
    fn unpacked(&self, layer: &Packed) -> Result<Tensor> {
        let features = layer.blocks.dim(0)?;
        let blocks = features * layer.width / Q4_BLOCK;
        let pass =
            Pass { kernel: &self.kernels.unpack, at: 0, sizes: Shares::default(), inputs: vec![(2, &layer.blocks)], over: Over::Threads(size(blocks, 1, 1)) };
        Passes { passes: vec![pass], shape: Shape::from((features, layer.width)), dtype: DType::F16 }.go()
    }

    /// `x` through each stream's layer; `gated`: as the feed-forward's first layer with its gate.
    fn product(&self, x: &Tensor, streams: &[Part<'_>], gated: bool) -> Result<Tensor> {
        let mut made = Vec::with_capacity(streams.len());
        for (tokens, layer) in streams {
            made.push((x.narrow(0, tokens.start, tokens.len())?, self.unpacked(layer)?));
        }
        let given = made.first().map_or(Ok(0), |(_, w)| w.dim(0))?;
        let features = if gated { given / 2 } else { given };
        let shape = Shape::from((x.dim(0)?, features));
        if let Some(units) = &self.units {
            let passes = streams.iter().zip(&made).map(|((tokens, layer), (x, w))| Pass {
                kernel: if gated { &units.gated } else { &units.layer },
                at: tokens.start * features,
                sizes: Shares { width: layer.width as u32, features: features as u32, ..Shares::default() },
                inputs: vec![(2, x), (3, w)],
                over: products(tokens.len(), features),
            });
            return Passes { passes: passes.collect(), shape, dtype: DType::F16 }.go();
        }
        let given = made.iter().map(|(x, w)| x.matmul(&w.t()?)).collect::<Result<Vec<_>>>()?;
        if !gated {
            return Tensor::cat(&given, 0);
        }
        let passes = streams.iter().zip(&given).map(|((tokens, _), given)| Pass {
            kernel: &self.kernels.gate,
            at: tokens.start * features,
            sizes: Shares { width: features as u32, ..Shares::default() },
            inputs: vec![(2, given)],
            over: Over::Threads(size(features, tokens.len(), 1)),
        });
        Passes { passes: passes.collect(), shape, dtype: DType::F16 }.go()
    }

    /// `x` plus what each stream's layer makes of `change`, times its gate. `beside`: what the layer reads after `change`.
    fn add(&self, x: &Tensor, change: &Tensor, beside: Option<&Tensor>, streams: &[(Range<usize>, &Packed, &Tensor)]) -> Result<Tensor> {
        let features = self.shape.width;
        // Candle's product takes one input.
        let both = match beside {
            Some(beside) if self.units.is_none() => Some(Tensor::cat(&[change, beside], 1)?),
            _ => None,
        };
        let change = both.as_ref().unwrap_or(change);
        let mut made = Vec::with_capacity(streams.len());
        for (tokens, layer, _) in streams {
            let part = |t: &Tensor| t.narrow(0, tokens.start, tokens.len());
            made.push((part(x)?, part(change)?, self.unpacked(layer)?));
        }
        let (shape, dtype) = (x.shape().clone(), DType::F32);
        if let Some(units) = &self.units {
            let width = change.dim(1)?;
            let passes = streams.iter().zip(&made).map(|((tokens, layer, gate), (x, change, w))| Pass {
                kernel: if beside.is_some() { &units.both_onto } else { &units.onto },
                at: tokens.start * features,
                sizes: Shares { width: width as u32, features: features as u32, apart: layer.width as u32, ..Shares::default() },
                inputs: [(2, change), (3, w), (4, x), (5, *gate)].into_iter().chain(beside.map(|b| (6, b))).collect(),
                over: products(tokens.len(), features),
            });
            return Passes { passes: passes.collect(), shape, dtype }.go();
        }
        let changes = made.iter().map(|(_, change, w)| change.matmul(&w.t()?)).collect::<Result<Vec<_>>>()?;
        let passes = streams.iter().zip(&made).zip(&changes).map(|(((tokens, _, gate), (x, ..)), change)| Pass {
            kernel: &self.kernels.residual,
            at: tokens.start * features,
            sizes: Shares { width: features as u32, ..Shares::default() },
            inputs: vec![(2, x), (3, change), (4, *gate)],
            over: Over::Threads(size(features, tokens.len(), 1)),
        });
        Passes { passes: passes.collect(), shape, dtype }.go()
    }

    /// The attention over every token, from the joint layer's result and each stream's norms of the queries and the keys.
    fn attend(&self, joint: &Tensor, streams: &[(Range<usize>, [&Tensor; 2])]) -> Result<Tensor> {
        let (width, heads, tokens) = (self.shape.width, self.shape.heads(), self.tokens());
        let turned = |which: usize| -> Result<Tensor> {
            let part = joint.narrow(1, which * width, width)?;
            let parts = streams.iter().map(|(tokens, _)| part.narrow(0, tokens.start, tokens.len())).collect::<Result<Vec<_>>>()?;
            let passes = streams.iter().zip(&parts).map(|((range, norms), part)| Pass {
                kernel: &self.kernels.turn,
                at: 0,
                sizes: Shares { first: range.start as u32, tokens: tokens as u32, apart: 3 * width as u32, ..Shares::default() },
                inputs: vec![(2, part), (3, norms[which]), (4, &self.cos), (5, &self.sin)],
                over: Over::Groups(size(heads, range.len(), 1)),
            });
            Passes { passes: passes.collect(), shape: Shape::from((heads, tokens, HEAD)), dtype: DType::F16 }.go()
        };
        let (q, k, v) = (turned(0)?, turned(1)?, joint.narrow(1, 2 * width, width)?);
        let Some(units) = &self.units else {
            let heads_first = |x: &Tensor| x.reshape((1, heads, tokens, HEAD));
            let v = v.reshape((1, tokens, heads, HEAD))?.transpose(1, 2)?.contiguous()?;
            let seen = candle_nn::ops::sdpa(&heads_first(&q)?, &heads_first(&k)?, &v, None, false, 1.0 / (HEAD as f32).sqrt(), 1.0)?;
            return seen.transpose(1, 2)?.contiguous()?.reshape((tokens, width));
        };
        let pass = Pass {
            kernel: &units.attend,
            at: 0,
            sizes: Sizes { tokens: tokens as u32, heads: heads as u32, wide: 3 * width as u32, width: 0 },
            inputs: vec![(2, &q), (3, &k), (4, &v)],
            over: Over::Groups(size(tokens / ROWS, heads, 1)),
        };
        Passes { passes: vec![pass], shape: Shape::from((tokens, width)), dtype: DType::F16 }.go()
    }

    fn double(&self, [image, text]: &[Stream<Packed, Tensor>; 2], x: &Tensor, step: &CardStep) -> Result<Tensor> {
        let [for_image, for_text] = &step.double;
        let (words, pictures) = (0..self.words, self.words..self.tokens());
        let streams = [(words, text, for_text), (pictures, image, for_image)];
        let norms = |shift: usize| streams.each_ref().map(|(tokens, _, rows)| (tokens.clone(), &rows[shift], &rows[shift + 1]));
        let layers = |of: fn(&Stream<Packed, Tensor>) -> &Packed| streams.each_ref().map(|(tokens, s, _)| (tokens.clone(), of(s)));
        let onto = |of: fn(&Stream<Packed, Tensor>) -> &Packed, gate: usize| streams.each_ref().map(|(tokens, s, rows)| (tokens.clone(), of(s), &rows[gate]));
        let joint = self.product(&self.modulate(x, &norms(0))?, &layers(|s| &s.query_key_value), false)?;
        let seen = self.attend(&joint, &streams.each_ref().map(|(tokens, s, _)| (tokens.clone(), [&s.query_norm, &s.key_norm])))?;
        let x = self.add(x, &seen, None, &onto(|s| &s.out, 2))?;
        let hidden = self.product(&self.modulate(&x, &norms(3))?, &layers(|s| &s.widen), true)?;
        self.add(&x, &hidden, None, &onto(|s| &s.narrow, 5))
    }

    fn run(&self, block: &Block<Packed, Tensor>, x: &Tensor, step: &CardStep) -> Result<Tensor> {
        match block {
            Block::Double(streams) => self.double(streams, x, step),
            Block::Single { query_key_value, widen, query_norm, key_norm, narrow } => {
                let all = 0..self.tokens();
                let normed = self.modulate(x, &[(all.clone(), &step.single[0], &step.single[1])])?;
                let joint = self.product(&normed, &[(all.clone(), query_key_value)], false)?;
                let seen = self.attend(&joint, &[(all.clone(), [query_norm, key_norm])])?;
                drop(joint);
                let hidden = self.product(&normed, &[(all.clone(), widen)], true)?;
                self.add(x, &seen, Some(&hidden), &[(all, narrow, &step.single[2])])
            }
        }
    }

    /// As `Network::velocity` of [`crate::klein::network`].
    pub(crate) fn velocity(
        &self,
        noisy: &[f32],
        source: &[f32],
        at: At,
        stop: &dyn Fn() -> bool,
        progress: &dyn Fn(usize),
    ) -> std::result::Result<Vec<f32>, Fault> {
        let patch = self.shape.patch;
        let (Some(step), Some(text)) = (self.steps.get(at.step), self.texts.get(at.text)) else {
            return Err(Fault::Failed("the step does not fit the model".to_owned()));
        };
        let tokens = Tensor::from_vec([noisy, source].concat(), (2 * self.squares, patch), &Device::Cpu)?.to_dtype(DType::F16)?.to_device(&self.device)?;
        let a_wait = if self.units.is_some() { BLOCKS_A_WAIT } else { 1 };
        let mut x = Tensor::cat(&[text, &self.exact(&tokens, &self.image_in)?], 0)?;
        for (i, block) in self.blocks.iter().enumerate() {
            if stop() {
                return Err(Fault::Cancelled);
            }
            x = self.run(block, &x, step)?;
            if (i + 1).is_multiple_of(a_wait) || i + 1 == self.blocks.len() {
                self.device.synchronize()?;
                progress(i + 1);
            }
        }
        let drawn = x.narrow(0, self.words, self.squares)?;
        let normed = self.modulate(&drawn, &[(0..self.squares, &step.last[0], &step.last[1])])?;
        let velocity = self.exact(&normed, &self.image_out)?.flatten_all()?.to_vec1::<f32>()?;
        self.device.synchronize()?;
        Ok(velocity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A shader that does not compile is left out without a word to the user, and only the time would show it.
    #[test]
    fn the_shaders_compile_wherever_fine_details_do_and_the_published_model_fits_them() {
        let published = Network { width: 3072, hidden: 9216, head: HEAD, patch: 128, double_blocks: 5, single_blocks: 20 };
        assert!(Klein::fits(published, 512, 2 * 48 * 48));
        let Ok(Device::Metal(metal)) = Device::new_metal(0) else { return };
        let card = metal.metal_device();
        if card.as_ref().supportsFamily(MTLGPUFamily::Apple7) && super::super::Steps::new(card).is_ok() {
            Steps::new(card).unwrap();
        }
        if card.as_ref().supportsFamily(MTLGPUFamily::Apple10) && super::super::Units::new(card).is_ok() {
            Units::new(card).unwrap();
        }
    }
}
