//! The VAE ([`crate::vae`] says what it is) on the matrix units of an M5's graphics cores, on Candle's Metal device. It gives
//! what Burn's gives up to rounding, in about a third of the time, and needs no tuning on the first tile.
//!
//! - Pictures lie as `[height, width, channels]`. A convolution goes in strips of output rows: one shader prepares what the
//!   strip reads (normed, doubled, padded), the next makes the convolution as matrix products.
//! - The encoder's pictures are f32, as its latent is sensitive to rounding. The units are slow in f32, so a strip holds each
//!   value as two f16 halves, which together are as exact. The decoder's pictures are f16.

use super::{Card, LANES, bind, kernel, ready, size};
use crate::config::VAE_FACTOR;
use crate::weights::{Dtype, Weights, WeightsError};
use crate::{Fault, LoadError};
use candle_core::backend::BackendStorage;
use candle_core::{CpuStorage, CustomOp1, DType, Device, Layout, MetalStorage, Result, Shape, Tensor, bail};
use candle_metal_kernels::MetalKernelError;
use candle_metal_kernels::metal::{Buffer, ComputeCommandEncoder, ComputePipeline};
use std::collections::HashMap;

/// Output pixels in a strip. More at once is no faster, and holds more memory.
const STRIP_PIXELS: usize = 32 << 10;
/// The features one SIMD group works out (`FEATURES` in vae.metal).
const FEATURES: usize = 64;
/// The group norms' groups.
const GROUPS: usize = 32;
/// The norms take four channels at a time, which must be of one group.
const NORM_CHANNELS: usize = 4 * GROUPS;
/// The attention's one head (`HEAD` in vae.metal), and the keys it takes at a time.
const HEAD: usize = 512;
const KEYS: usize = 64;

/// The sizes a kernel reads (`Sizes` in vae.metal).
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Sizes {
    width: u32,
    height: u32,
    channels: u32,
    features: u32,
    pad: u32,
    across: u32,
    first: u32,
    stride: u32,
    side: u32,
    finer: u32,
}

/// What happens to a picture on its way into a convolution.
#[derive(Clone, Copy)]
enum Before<'a> {
    Nothing,
    Norm(&'a Norm),
    NormAndSilu(&'a Norm),
    Doubling,
}

/// One of vae.metal's kernels. `full`: for pictures in f32, not f16.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Kernel {
    Gather { full: bool },
    Settle,
    Prepare { full: bool, norms: bool, silu: bool, doubles: bool },
    Convolve { full: bool, adds: bool, splits: bool },
    Attend,
}

struct Kernels(HashMap<Kernel, ComputePipeline>);

impl Kernels {
    fn new(card: &Card) -> std::result::Result<Kernels, MetalKernelError> {
        let library = card.new_library_with_source(include_str!("vae.metal"), None)?;
        let mut all = vec![Kernel::Settle, Kernel::Attend];
        for full in [false, true] {
            all.push(Kernel::Gather { full });
            for (norms, silu, doubles) in [(false, false, false), (true, false, false), (true, true, false), (false, false, true)] {
                all.push(Kernel::Prepare { full, norms, silu, doubles });
            }
            for (adds, splits) in [(false, false), (true, false), (false, true), (true, true)] {
                all.push(Kernel::Convolve { full, adds, splits });
            }
        }
        let made = all.into_iter().map(|k| {
            let of = |name: &str, full: bool| format!("{name}_{}", if full { "f32" } else { "f16" });
            let (name, constants) = match k {
                Kernel::Gather { full } => (of("gather", full), [false; 5]),
                Kernel::Settle => ("settle".to_owned(), [false; 5]),
                // A picture in f32 goes into a strip in two halves.
                Kernel::Prepare { full, norms, silu, doubles } => (of("prepare", full), [norms, silu, doubles, false, full]),
                Kernel::Convolve { full, adds, splits } => (of("convolve", full), [false, false, false, adds, splits]),
                Kernel::Attend => ("attend_to_all".to_owned(), [false; 5]),
            };
            Ok((k, kernel(card, &library, &name, &constants)?))
        });
        Ok(Kernels(made.collect::<std::result::Result<_, MetalKernelError>>()?))
    }

    fn get(&self, kernel: Kernel) -> Result<&ComputePipeline> {
        match self.0.get(&kernel) {
            Some(made) => Ok(made),
            None => bail!("no shader {kernel:?}"),
        }
    }
}

/// A convolution; a linear layer over the channels is one of side 1.
struct Conv {
    /// BF16, `[rows of the kernel, features, its columns, channels]`, the features filled up to a multiple of [`FEATURES`].
    weight: Tensor,
    bias: Tensor,
    channels: usize,
    features: usize,
    side: usize,
    stride: usize,
}

struct Norm {
    scale: Tensor,
    shift: Tensor,
}

/// One convolution of a picture `[height, width, channels]`, with what comes before it, plus `add`.
struct Layer<'a> {
    kernels: &'a Kernels,
    conv: &'a Conv,
    before: Before<'a>,
    add: Option<&'a Tensor>,
    shape: Shape,
    dtype: DType,
    strip_pixels: usize,
}

impl Layer<'_> {
    /// The statistics of the norm's groups over the whole of `x`.
    fn stats(&self, encoder: &ComputeCommandEncoder, x: &MetalStorage, sizes: Sizes) -> Result<std::sync::Arc<Buffer>> {
        let (across, height) = (sizes.width as usize / LANES, sizes.height as usize);
        let parts = x.device().new_buffer(across * height * GROUPS * 2, DType::F32, "repixel")?;
        let stats = x.device().new_buffer(GROUPS * 2, DType::F32, "repixel")?;
        encoder.set_compute_pipeline_state(self.kernels.get(Kernel::Gather { full: x.dtype() == DType::F32 })?);
        encoder.set_output_buffer(0, Some(&parts), 0);
        encoder.set_bytes(1, &sizes);
        encoder.set_input_buffer(2, Some(x.buffer()), 0);
        encoder.dispatch_thread_groups(size(across, height, 1), size(LANES, 1, 1));
        encoder.set_compute_pipeline_state(self.kernels.get(Kernel::Settle)?);
        encoder.set_output_buffer(0, Some(&stats), 0);
        encoder.set_bytes(1, &sizes);
        encoder.set_input_buffer(2, Some(&parts), 0);
        encoder.dispatch_thread_groups(size(GROUPS, 1, 1), size(LANES, 1, 1));
        Ok(stats)
    }
}

impl CustomOp1 for Layer<'_> {
    fn name(&self) -> &'static str {
        "repixel-vae-layer"
    }

    fn cpu_fwd(&self, _: &CpuStorage, _: &Layout) -> Result<(CpuStorage, Shape)> {
        bail!("this shader runs on the graphics card only")
    }

    fn metal_fwd(&self, x: &MetalStorage, layout: &Layout) -> Result<(MetalStorage, Shape)> {
        let conv = self.conv;
        let ((height, width, channels), (rows, columns, features)) = (layout.shape().dims3()?, self.shape.dims3()?);
        if layout.start_offset() != 0 || !layout.is_contiguous() || channels != conv.channels || !columns.is_multiple_of(LANES) {
            bail!("a shader cannot read this picture: {layout:?}");
        }
        let (device, full) = (x.device(), x.dtype() == DType::F32);
        let result = device.new_buffer(self.shape.elem_count(), self.dtype, "repixel")?;
        let (norm, silu, doubles) = match self.before {
            Before::Nothing => (None, false, false),
            Before::Norm(norm) => (Some(norm), false, false),
            Before::NormAndSilu(norm) => (Some(norm), true, false),
            Before::Doubling => (None, false, true),
        };
        let prepare = self.kernels.get(Kernel::Prepare { full, norms: norm.is_some(), silu, doubles })?;
        let convolve = self.kernels.get(Kernel::Convolve { full: self.dtype == DType::F32, adds: self.add.is_some(), splits: full })?;

        // A layer that halves the picture reads a column and a row of zeros after its last; the others pad all around.
        let pad = if conv.stride == 1 { conv.side / 2 } else { 0 };
        let across = if doubles { 2 * width } else { width } + if conv.stride == 1 { 2 * pad } else { 1 };
        let reads = |rows: usize| (rows - 1) * conv.stride + conv.side;
        let at_once = (self.strip_pixels / columns).clamp(1, rows);
        let half_a_strip = reads(at_once) * across * channels;
        let strip = device.new_buffer(half_a_strip * if full { 2 } else { 1 }, DType::F16, "repixel")?;

        let sizes = Sizes {
            width: width as u32,
            height: height as u32,
            channels: channels as u32,
            features: features as u32,
            pad: pad as u32,
            across: across as u32,
            stride: conv.stride as u32,
            side: conv.side as u32,
            finer: half_a_strip as u32,
            ..Sizes::default()
        };
        let guard = device.command_encoder()?;
        let encoder: &ComputeCommandEncoder = guard.as_ref();
        let norm = norm.map(|norm| Ok::<_, candle_core::Error>((norm, self.stats(encoder, x, sizes)?))).transpose()?;
        for first in (0..rows).step_by(at_once) {
            let count = at_once.min(rows - first);
            encoder.set_compute_pipeline_state(prepare);
            encoder.set_output_buffer(0, Some(&strip), 0);
            encoder.set_bytes(1, &Sizes { first: (first * conv.stride) as u32, ..sizes });
            encoder.set_input_buffer(2, Some(x.buffer()), 0);
            if let Some((norm, stats)) = &norm {
                encoder.set_input_buffer(3, Some(stats), 0);
                bind(encoder, 4, &norm.scale)?;
                bind(encoder, 5, &norm.shift)?;
            }
            encoder.dispatch_threads(size(across, reads(count), 1), size(LANES, 8, 1));

            encoder.set_compute_pipeline_state(convolve);
            encoder.set_output_buffer(0, Some(&result), 0);
            encoder.set_bytes(1, &Sizes { width: columns as u32, height: rows as u32, first: first as u32, ..sizes });
            encoder.set_input_buffer(2, Some(&strip), 0);
            bind(encoder, 3, &conv.weight)?;
            bind(encoder, 4, &conv.bias)?;
            if let Some(add) = self.add {
                bind(encoder, 5, add)?;
            }
            encoder.dispatch_thread_groups(size(features.div_ceil(FEATURES), columns / LANES, count), size(LANES, 1, 1));
        }
        Ok((MetalStorage::new(result, device.clone(), self.shape.elem_count(), self.dtype), self.shape.clone()))
    }
}

/// The attention of every pixel to every pixel: queries, `keys` and `values`, each `[height, width, HEAD]` in f16.
struct Attend<'a> {
    kernels: &'a Kernels,
    keys: &'a Tensor,
    values: &'a Tensor,
}

impl CustomOp1 for Attend<'_> {
    fn name(&self) -> &'static str {
        "repixel-vae-attention"
    }

    fn cpu_fwd(&self, _: &CpuStorage, _: &Layout) -> Result<(CpuStorage, Shape)> {
        bail!("this shader runs on the graphics card only")
    }

    fn metal_fwd(&self, queries: &MetalStorage, layout: &Layout) -> Result<(MetalStorage, Shape)> {
        let (shape, (height, width, head)) = (layout.shape(), layout.shape().dims3()?);
        if head != HEAD || !(height * width).is_multiple_of(KEYS) || self.keys.shape() != shape || self.values.shape() != shape {
            bail!("the attention cannot read this picture: {layout:?}");
        }
        let device = queries.device();
        let result = device.new_buffer(shape.elem_count(), DType::F16, "repixel")?;
        let guard = device.command_encoder()?;
        let encoder: &ComputeCommandEncoder = guard.as_ref();
        encoder.set_compute_pipeline_state(self.kernels.get(Kernel::Attend)?);
        encoder.set_output_buffer(0, Some(&result), 0);
        encoder.set_bytes(1, &Sizes { width: width as u32, height: height as u32, ..Sizes::default() });
        encoder.set_input_buffer(2, Some(queries.buffer()), 0);
        bind(encoder, 3, self.keys)?;
        bind(encoder, 4, self.values)?;
        encoder.dispatch_thread_groups(size(height * width / LANES, 1, 1), size(LANES, 1, 1));
        Ok((MetalStorage::new(result, device.clone(), shape.elem_count(), DType::F16), shape.clone()))
    }
}

struct Resnet {
    norm1: Norm,
    conv1: Conv,
    norm2: Norm,
    conv2: Conv,
    shortcut: Option<Conv>,
}

struct Middle {
    first: Resnet,
    norm: Norm,
    query: Conv,
    key: Conv,
    value: Conv,
    out: Conv,
    second: Resnet,
}

/// Residual blocks, then the convolution that halves or doubles the picture, but for the last.
type Stage = (Vec<Resnet>, Option<Conv>);

/// A file's BF16 weights, `[features, channels, rows of the kernel, its columns]`, as [`Conv::weight`] has them.
fn laid_out(weights: &[u8], channels: usize, features: usize, side: usize) -> Vec<u8> {
    let row = features.next_multiple_of(FEATURES) * side * channels;
    let mut out = vec![0u8; 2 * side * row];
    for (i, value) in weights.as_chunks::<2>().0.iter().enumerate() {
        let (feature, channel, r, c) = (i / (channels * side * side), i / (side * side) % channels, i / side % side, i % side);
        let at = 2 * (r * row + (feature * side + c) * channels + channel);
        if let Some(place) = out.get_mut(at..at + 2) {
            place.copy_from_slice(value);
        }
    }
    out
}

/// Reads layers onto the card, checking each shape against the channels so far.
struct Builder<'a> {
    weights: &'a mut Weights,
    device: &'a Device,
}

type Loaded<T> = std::result::Result<T, LoadError>;

impl Builder<'_> {
    fn conv(&mut self, prefix: &str, channels: usize, stride: usize) -> Loaded<Conv> {
        let name = format!("{prefix}.weight");
        let shape = self.weights.entry(&name)?.shape;
        let (features, side) = match *shape.as_slice() {
            [features, input] if input == channels => (features, 1),
            [features, input, side, same] if input == channels && side == same && matches!(side, 1 | 3) => (features, side),
            _ => return Err(WeightsError::Shape { name, got: shape, want: vec![0, channels, 3, 3] }.into()),
        };
        let (dtype, bytes) = self.weights.bytes(&name, &shape)?;
        if dtype != Dtype::Bf16 {
            return Err(WeightsError::Dtype(name).into());
        }
        let weight = laid_out(&bytes, channels, features, side);
        let weight = Tensor::from_raw_buffer(&weight, DType::BF16, &[weight.len() / 2], self.device)?;
        let bias = Tensor::from_vec(self.weights.floats(&format!("{prefix}.bias"), &[features])?, features, self.device)?;
        Ok(Conv { weight, bias, channels, features, side, stride })
    }

    /// The convolution `prefix`, which must keep the `channels`.
    fn same_width(&mut self, prefix: &str, channels: usize, stride: usize) -> Loaded<Conv> {
        let conv = self.conv(prefix, channels, stride)?;
        if conv.features != channels {
            return Err(WeightsError::Config(format!("{prefix} changes the width")).into());
        }
        Ok(conv)
    }

    /// The convolution `prefix`, where the file has it.
    fn beside_the_latent(&mut self, prefix: &str, channels: usize) -> Loaded<Option<Conv>> {
        if self.weights.has(&format!("{prefix}.weight")) { self.same_width(prefix, channels, 1).map(Some) } else { Ok(None) }
    }

    fn norm(&mut self, prefix: &str, channels: usize) -> Loaded<Norm> {
        let mut read = |what: &str| -> Loaded<Tensor> {
            let values = self.weights.floats(&format!("{prefix}.{what}"), &[channels])?;
            Ok(Tensor::from_vec(values, channels, self.device)?)
        };
        Ok(Norm { scale: read("weight")?, shift: read("bias")? })
    }

    fn resnet(&mut self, prefix: &str, channels: usize) -> Loaded<Resnet> {
        let norm1 = self.norm(&format!("{prefix}.norm1"), channels)?;
        let conv1 = self.conv(&format!("{prefix}.conv1"), channels, 1)?;
        let features = conv1.features;
        let norm2 = self.norm(&format!("{prefix}.norm2"), features)?;
        let conv2 = self.same_width(&format!("{prefix}.conv2"), features, 1)?;
        let shortcut = if channels == features { None } else { Some(self.conv(&format!("{prefix}.conv_shortcut"), channels, 1)?) };
        if shortcut.as_ref().is_some_and(|c| c.features != features) {
            return Err(WeightsError::Config(format!("{prefix}.conv_shortcut does not match the block's width")).into());
        }
        Ok(Resnet { norm1, conv1, norm2, conv2, shortcut })
    }

    fn middle(&mut self, prefix: &str) -> Loaded<Middle> {
        let a = format!("{prefix}.attentions.0");
        let same = |of: &mut Self, resnet: usize| of.resnet(&format!("{prefix}.resnets.{resnet}"), HEAD);
        let (first, second) = (same(self, 0)?, same(self, 1)?);
        if first.conv1.features != HEAD || second.conv1.features != HEAD {
            return Err(WeightsError::Config(format!("{prefix} changes the width")).into());
        }
        Ok(Middle {
            first,
            norm: self.norm(&format!("{a}.group_norm"), HEAD)?,
            query: self.same_width(&format!("{a}.to_q"), HEAD, 1)?,
            key: self.same_width(&format!("{a}.to_k"), HEAD, 1)?,
            value: self.same_width(&format!("{a}.to_v"), HEAD, 1)?,
            out: self.same_width(&format!("{a}.to_out.0"), HEAD, 1)?,
            second,
        })
    }

    /// The four stages `prefix`, and the channels that leave the last.
    fn stages(&mut self, prefix: &str, sampler: &str, stride: usize, mut channels: usize) -> Loaded<(Vec<Stage>, usize)> {
        let mut stages = Vec::new();
        for i in 0..4 {
            let mut blocks = Vec::new();
            while self.weights.has(&format!("{prefix}.{i}.resnets.{}.conv1.weight", blocks.len())) {
                let block = self.resnet(&format!("{prefix}.{i}.resnets.{}", blocks.len()), channels)?;
                channels = block.conv1.features;
                blocks.push(block);
            }
            let sampler = if i < 3 { Some(self.same_width(&format!("{prefix}.{i}.{sampler}.0.conv"), channels, stride)?) } else { None };
            stages.push((blocks, sampler));
        }
        Ok((stages, channels))
    }
}

/// Whether the shaders are written for the VAE in `weights` and tiles of `side` pixels: the published ones are.
fn fits(weights: &Weights, side: usize) -> bool {
    let entry = |name: &str| weights.entry(name).ok();
    let head = |half: &str| entry(&format!("{half}.mid_block.attentions.0.to_q.weight")).is_some_and(|e| e.shape == [HEAD, HEAD]);
    // FLUX.2's file also holds its latent's scale, which is not read here.
    let layers = || weights.names_in_file_order().into_iter().filter(|n| !n.starts_with("bn."));
    (side / VAE_FACTOR).is_multiple_of(LANES)
        && head("encoder")
        && head("decoder")
        && layers().all(|n| entry(&n).is_some_and(|e| e.dtype == Dtype::Bf16))
        && layers().filter(|n| n.contains("norm")).all(|n| entry(&n).is_some_and(|e| e.shape.iter().all(|c| c.is_multiple_of(NORM_CHANNELS))))
}

/// The VAE on Candle's Metal device.
pub(crate) struct Vae {
    kernels: Kernels,
    device: Device,
    /// The latent's channels.
    latent: usize,
    encode_in: Conv,
    down: Vec<Stage>,
    encode_middle: Middle,
    encode_norm: Norm,
    encode_out: Conv,
    /// FLUX.2's two layers around the latent.
    after_encoder: Option<Conv>,
    before_decoder: Option<Conv>,
    decode_in: Conv,
    decode_middle: Middle,
    up: Vec<Stage>,
    decode_norm: Norm,
    decode_out: Conv,
}

impl Vae {
    /// The VAE in `weights`, whose latent has `latent` channels, for tiles of `side` pixels; `None` where the shaders do not
    /// take it or do not compile. Asked only where the transformer runs on the matrix units already.
    pub(crate) fn load(weights: &mut Weights, device: &Device, latent: usize, side: usize) -> Loaded<Option<Vae>> {
        let Device::Metal(metal) = device else { return Ok(None) };
        if !fits(weights, side) {
            return Ok(None);
        }
        let Some(kernels) = ready("the VAE on the matrix units", Kernels::new(metal.metal_device())) else { return Ok(None) };
        let mut b = Builder { weights, device };
        let encode_in = b.conv("encoder.conv_in", 3, 1)?;
        let (down, channels) = b.stages("encoder.down_blocks", "downsamplers", 2, encode_in.features)?;
        let encode_middle = b.middle("encoder.mid_block")?;
        let encode_norm = b.norm("encoder.conv_norm_out", HEAD)?;
        let encode_out = b.conv("encoder.conv_out", HEAD, 1)?;
        let after_encoder = b.beside_the_latent("quant_conv", 2 * latent)?;
        let before_decoder = b.beside_the_latent("post_quant_conv", latent)?;
        let decode_in = b.conv("decoder.conv_in", latent, 1)?;
        let decode_middle = b.middle("decoder.mid_block")?;
        let (up, last) = b.stages("decoder.up_blocks", "upsamplers", 1, HEAD)?;
        let decode_norm = b.norm("decoder.conv_norm_out", last)?;
        let decode_out = b.conv("decoder.conv_out", last, 1)?;
        if channels != HEAD || decode_in.features != HEAD || encode_out.features != 2 * latent || decode_out.features != 3 {
            return Err(WeightsError::Config("the VAE's widths do not follow from each other".to_owned()).into());
        }
        device.synchronize()?;
        Ok(Some(Vae {
            kernels,
            device: device.clone(),
            latent,
            encode_in,
            down,
            encode_middle,
            encode_norm,
            encode_out,
            after_encoder,
            before_decoder,
            decode_in,
            decode_middle,
            up,
            decode_norm,
            decode_out,
        }))
    }

    /// `conv` of `x` after `before`, plus `add`, in `dtype`.
    fn layer(&self, x: &Tensor, before: Before<'_>, conv: &Conv, add: Option<&Tensor>, dtype: DType) -> Result<Tensor> {
        layer(&self.kernels, x, before, conv, add, dtype, STRIP_PIXELS)
    }

    fn resnet(&self, r: &Resnet, x: &Tensor) -> Result<Tensor> {
        let h = self.layer(x, Before::NormAndSilu(&r.norm1), &r.conv1, None, x.dtype())?;
        let shortcut = r.shortcut.as_ref().map(|c| self.layer(x, Before::Nothing, c, None, x.dtype())).transpose()?;
        self.layer(&h, Before::NormAndSilu(&r.norm2), &r.conv2, Some(shortcut.as_ref().unwrap_or(x)), x.dtype())
    }

    fn middle(&self, m: &Middle, x: &Tensor) -> Result<Tensor> {
        let x = self.resnet(&m.first, x)?;
        let of = |c: &Conv| self.layer(&x, Before::Norm(&m.norm), c, None, DType::F16);
        let (queries, keys, values) = (of(&m.query)?, of(&m.key)?, of(&m.value)?);
        let seen = queries.apply_op1_no_bwd(&Attend { kernels: &self.kernels, keys: &keys, values: &values })?;
        let x = self.layer(&seen, Before::Nothing, &m.out, Some(&x), x.dtype())?;
        self.resnet(&m.second, &x)
    }

    /// The stages one after another, a wait for the card after each: it gives back the memory, and Cancel takes effect there.
    fn stages(&self, stages: &[Stage], before: Before<'_>, mut x: Tensor, stop: &dyn Fn() -> bool) -> std::result::Result<Tensor, Fault> {
        for (blocks, sampler) in stages {
            for block in blocks {
                x = self.resnet(block, &x)?;
            }
            if let Some(conv) = sampler {
                x = self.layer(&x, before, conv, None, x.dtype())?;
            }
            self.device.synchronize()?;
            if stop() {
                return Err(Fault::Cancelled);
            }
        }
        Ok(x)
    }

    /// `tile`: `[3, S, S]` in 0..1. Returns the latent's mean, `[C, S/8, S/8]`, not scaled.
    pub(crate) fn encode(&self, tile: &[f32], side: usize, stop: &dyn Fn() -> bool) -> std::result::Result<Vec<f32>, Fault> {
        let x = Tensor::from_slice(tile, (3, side, side), &Device::Cpu)?.permute((1, 2, 0))?.affine(2.0, -1.0)?;
        let x = x.contiguous()?.to_device(&self.device)?;
        let x = self.layer(&x, Before::Nothing, &self.encode_in, None, DType::F32)?;
        let x = self.middle(&self.encode_middle, &self.stages(&self.down, Before::Nothing, x, stop)?)?;
        let moments = self.layer(&x, Before::NormAndSilu(&self.encode_norm), &self.encode_out, None, DType::F32)?;
        let moments = self.after_encoder.iter().try_fold(moments, |x, conv| self.layer(&x, Before::Nothing, conv, None, DType::F32))?;
        planes(&moments, self.latent)
    }

    /// `latent`: `[C, L, L]`, not scaled. Returns `[3, 8L, 8L]` in 0..1.
    pub(crate) fn decode(&self, latent: &[f32], l: usize, stop: &dyn Fn() -> bool) -> std::result::Result<Vec<f32>, Fault> {
        let z = Tensor::from_slice(latent, (self.latent, l, l), &Device::Cpu)?.permute((1, 2, 0))?.to_dtype(DType::F16)?;
        let z = z.contiguous()?.to_device(&self.device)?;
        let z = self.before_decoder.iter().try_fold(z, |z, conv| self.layer(&z, Before::Nothing, conv, None, DType::F16))?;
        let x = self.layer(&z, Before::Nothing, &self.decode_in, None, DType::F16)?;
        let x = self.stages(&self.up, Before::Doubling, self.middle(&self.decode_middle, &x)?, stop)?;
        let picture = self.layer(&x, Before::NormAndSilu(&self.decode_norm), &self.decode_out, None, DType::F32)?;
        Ok(planes(&picture, 3)?.into_iter().map(|v| (v.clamp(-1.0, 1.0) + 1.0) * 0.5).collect())
    }
}

/// See [`Vae::layer`]; in strips of `strip_pixels` output pixels.
fn layer(kernels: &Kernels, x: &Tensor, before: Before<'_>, conv: &Conv, add: Option<&Tensor>, dtype: DType, strip_pixels: usize) -> Result<Tensor> {
    let (h, w, _) = x.dims3()?;
    let (h, w) = if matches!(before, Before::Doubling) { (2 * h, 2 * w) } else { (h / conv.stride, w / conv.stride) };
    let shape = Shape::from((h, w, conv.features));
    if add.is_some_and(|a| *a.shape() != shape || a.dtype() != dtype) {
        bail!("a shader cannot add a picture of another shape");
    }
    x.apply_op1_no_bwd(&Layer { kernels, conv, before, add, shape, dtype, strip_pixels })
}

/// The first `count` channels of the picture `x`, read back one after another.
fn planes(x: &Tensor, count: usize) -> std::result::Result<Vec<f32>, Fault> {
    let x = x.to_device(&Device::Cpu)?;
    Ok(x.permute((2, 0, 1))?.narrow(0, 0, count)?.flatten_all()?.to_vec1::<f32>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use objc2_metal::{MTLDevice, MTLGPUFamily};

    /// The shaders on this computer's card, where it has matrix units.
    fn units() -> Option<(Device, Kernels)> {
        let device = Device::new_metal(0).ok()?;
        let Device::Metal(metal) = &device else { return None };
        if !metal.metal_device().as_ref().supportsFamily(MTLGPUFamily::Apple10) {
            eprintln!("skipped: this computer has no matrix units");
            return None;
        }
        let kernels = ready("the VAE on the matrix units", Kernels::new(metal.metal_device()))?;
        Some((device, kernels))
    }

    /// `count` values in -1..1, as exact in BF16 and f16 as in f32.
    fn values(count: usize, seed: u32) -> Vec<f32> {
        let mut state = seed;
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            ((state >> 24) as f32 - 127.5) / 128.0
        };
        (0..count).map(|_| (next() * 64.0).round() / 64.0).collect()
    }

    fn picture(values: &[f32], shape: (usize, usize, usize), dtype: DType, device: &Device) -> Tensor {
        Tensor::from_slice(values, shape, device).unwrap().to_dtype(dtype).unwrap()
    }

    /// The root mean square of the difference, as a share of the values'.
    fn error(got: &Tensor, want: &[f64]) -> f64 {
        let got = got.to_dtype(DType::F32).unwrap().flatten_all().unwrap().to_vec1::<f32>().unwrap();
        assert_eq!(got.len(), want.len());
        let off: f64 = got.iter().zip(want).map(|(g, w)| (f64::from(*g) - w).powi(2)).sum();
        (off / want.iter().map(|w| w * w).sum::<f64>()).sqrt()
    }

    /// What rounding may leave of [`error`]. A pixel, a group or a channel in the wrong place is wrong by far more.
    fn rounding(dtype: DType) -> f64 {
        if dtype == DType::F32 { 1e-5 } else { 1e-3 }
    }

    const CHANNELS: usize = 128;
    const HEIGHT: usize = 40;
    const WIDTH: usize = 64;

    /// `x` normed in groups with `scale` and `shift`, in f64.
    fn normed(x: &[f64], scale: &[f32], shift: &[f32]) -> Vec<f64> {
        let each = CHANNELS / GROUPS;
        let mut out = x.to_vec();
        for group in 0..GROUPS {
            let of_group = |i: &usize| i % CHANNELS / each == group;
            let mine: Vec<f64> = (0..x.len()).filter(of_group).map(|i| x[i]).collect();
            let mean = mine.iter().sum::<f64>() / mine.len() as f64;
            let variance = mine.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / mine.len() as f64;
            for i in (0..x.len()).filter(of_group) {
                out[i] = (x[i] - mean) / (variance + 1e-6).sqrt() * f64::from(scale[i % CHANNELS]) + f64::from(shift[i % CHANNELS]);
            }
        }
        out
    }

    /// Every way a layer is made in the VAE, against the same sums done one by one on the processor.
    #[test]
    fn each_layer_is_what_plain_arithmetic_gives() {
        let Some((device, kernels)) = units() else { return };
        // More features than one SIMD group works out, and not a multiple of them.
        let features = 96;
        // The channels of a group, and its rows, are apart from each other, so that a group's mean is not its pixels'.
        let x: Vec<f32> =
            values(HEIGHT * WIDTH * CHANNELS, 1).iter().enumerate().map(|(i, v)| v + (i % 5) as f32 + (i / (CHANNELS * WIDTH) / 8) as f32).collect();
        let (scale, shift, bias) = (values(CHANNELS, 2), values(CHANNELS, 3), values(features, 4));
        let column = |v: &[f32]| Tensor::from_slice(v, v.len(), &device).unwrap();
        let norm = Norm { scale: column(&scale), shift: column(&shift) };
        for (name, side, stride, before, adds, dtype) in [
            ("a block's convolution", 3, 1, Before::NormAndSilu(&norm), true, DType::F32),
            ("a block's convolution", 3, 1, Before::NormAndSilu(&norm), true, DType::F16),
            ("a halving", 3, 2, Before::Nothing, false, DType::F32),
            ("a doubling", 3, 1, Before::Doubling, false, DType::F16),
            ("a linear layer", 1, 1, Before::Norm(&norm), false, DType::F32),
        ] {
            let weight = values(features * CHANNELS * side * side, 5);
            let bytes: Vec<u8> = weight.iter().flat_map(|v| ((v.to_bits() >> 16) as u16).to_le_bytes()).collect();
            let bytes = laid_out(&bytes, CHANNELS, features, side);
            let weight_on_card = Tensor::from_raw_buffer(&bytes, DType::BF16, &[bytes.len() / 2], &device).unwrap();
            let conv = Conv { weight: weight_on_card, bias: column(&bias), channels: CHANNELS, features, side, stride };

            let plain: Vec<f64> = x.iter().map(|v| f64::from(*v)).collect();
            let (mut read, mut h, mut w) = (plain, HEIGHT, WIDTH);
            match before {
                Before::Nothing => {}
                Before::Norm(_) => read = normed(&read, &scale, &shift),
                Before::NormAndSilu(_) => read = normed(&read, &scale, &shift).iter().map(|v| v / (1.0 + (-v).exp())).collect(),
                Before::Doubling => {
                    read = (0..4 * read.len())
                        .map(|i| (i / (2 * w * CHANNELS), i / CHANNELS % (2 * w), i % CHANNELS))
                        .map(|(r, c, k)| read[(r / 2 * w + c / 2) * CHANNELS + k])
                        .collect();
                    (h, w) = (2 * h, 2 * w);
                }
            }
            let (rows, columns, pad) = (h / stride, w / stride, if stride == 1 { side / 2 } else { 0 });
            let add = values(rows * columns * features, 6);
            let mut want = Vec::with_capacity(add.len());
            for (r, c, f) in (0..add.len()).map(|i| (i / (columns * features), i / features % columns, i % features)) {
                let mut sum = f64::from(bias[f]) + if adds { f64::from(add[want.len()]) } else { 0.0 };
                for (y, z) in (0..side * side).map(|k| (k / side, k % side)) {
                    let (from_row, from_column) = ((r * stride + y).wrapping_sub(pad), (c * stride + z).wrapping_sub(pad));
                    if from_row < h && from_column < w {
                        let pixel = &read[(from_row * w + from_column) * CHANNELS..][..CHANNELS];
                        sum += pixel.iter().enumerate().map(|(k, v)| v * f64::from(weight[((f * CHANNELS + k) * side + y) * side + z])).sum::<f64>();
                    }
                }
                want.push(sum);
            }

            let (x, add) = (picture(&x, (HEIGHT, WIDTH, CHANNELS), dtype, &device), picture(&add, (rows, columns, features), dtype, &device));
            // Strips of nine rows, so that they begin on odd and even rows and the last is shorter.
            for strip_pixels in [9 * columns, STRIP_PIXELS] {
                let got = layer(&kernels, &x, before, &conv, adds.then_some(&add), dtype, strip_pixels).unwrap();
                let error = error(&got, &want);
                assert!(error < rounding(dtype), "{name} in {dtype:?}, {strip_pixels} pixels at once: off by {error:.1e}");
            }
        }
    }

    #[test]
    fn the_attention_is_what_plain_arithmetic_gives() {
        let Some((device, kernels)) = units() else { return };
        let (h, w) = (8, 32);
        let [q, k, v] = [7, 8, 9].map(|seed| values(h * w * HEAD, seed));
        let mut want = Vec::with_capacity(q.len());
        for query in q.as_chunks::<HEAD>().0 {
            let score = |key: &[f32; HEAD]| query.iter().zip(key).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum::<f64>() / (HEAD as f64).sqrt();
            let weights: Vec<f64> = k.as_chunks::<HEAD>().0.iter().map(|key| score(key).exp()).collect();
            let sum: f64 = weights.iter().sum();
            want.extend((0..HEAD).map(|f| weights.iter().zip(v.as_chunks::<HEAD>().0).map(|(weight, value)| weight * f64::from(value[f])).sum::<f64>() / sum));
        }
        let [q, k, v] = [q, k, v].map(|t| picture(&t, (h, w, HEAD), DType::F16, &device));
        let got = q.apply_op1_no_bwd(&Attend { kernels: &kernels, keys: &k, values: &v }).unwrap();
        let error = error(&got, &want);
        assert!(error < rounding(DType::F16), "the attention is off by {error:.1e}");
    }

    /// Weights with the VAE's names and made-up values: three narrow stages, and the middle as wide as the published one.
    struct Toy(HashMap<String, Tensor>);

    impl Toy {
        fn new() -> Toy {
            let mut toy = Toy(HashMap::new());
            let widths = [NORM_CHANNELS, NORM_CHANNELS, NORM_CHANNELS, HEAD];
            toy.layer("encoder.conv_in", &[widths[0], 3, 3, 3]);
            toy.stages("encoder.down_blocks", "downsamplers", 2, widths[0], widths);
            toy.layer("decoder.conv_in", &[HEAD, 16, 3, 3]);
            toy.stages("decoder.up_blocks", "upsamplers", 3, HEAD, [HEAD, widths[2], widths[1], widths[0]]);
            for (half, last, out) in [("encoder", HEAD, 32), ("decoder", widths[0], 3)] {
                let middle = format!("{half}.mid_block");
                toy.resnet(&format!("{middle}.resnets.0"), HEAD, HEAD);
                toy.norm(&format!("{middle}.attentions.0.group_norm"), HEAD);
                for name in ["to_q", "to_k", "to_v", "to_out.0"] {
                    toy.layer(&format!("{middle}.attentions.0.{name}"), &[HEAD, HEAD]);
                }
                toy.resnet(&format!("{middle}.resnets.1"), HEAD, HEAD);
                toy.norm(&format!("{half}.conv_norm_out"), last);
                toy.layer(&format!("{half}.conv_out"), &[out, last, 3, 3]);
            }
            toy
        }

        fn put(&mut self, name: String, shape: &[usize], around: f32, reach: f32) {
            let values: Vec<f32> = values(shape.iter().product(), self.0.len() as u32).iter().map(|v| around + v * reach).collect();
            let values = Tensor::from_vec(values, shape, &Device::Cpu).unwrap().to_dtype(DType::BF16).unwrap();
            self.0.insert(name, values);
        }

        fn layer(&mut self, name: &str, shape: &[usize]) {
            let reads: usize = shape[1..].iter().product();
            self.put(format!("{name}.weight"), shape, 0.0, (3.0 / reads as f32).sqrt());
            self.put(format!("{name}.bias"), &shape[..1], 0.0, 0.2);
        }

        fn norm(&mut self, name: &str, channels: usize) {
            self.put(format!("{name}.weight"), &[channels], 1.0, 0.2);
            self.put(format!("{name}.bias"), &[channels], 0.0, 0.2);
        }

        fn resnet(&mut self, name: &str, from: usize, to: usize) {
            self.norm(&format!("{name}.norm1"), from);
            self.layer(&format!("{name}.conv1"), &[to, from, 3, 3]);
            self.norm(&format!("{name}.norm2"), to);
            self.layer(&format!("{name}.conv2"), &[to, to, 3, 3]);
            if from != to {
                self.layer(&format!("{name}.conv_shortcut"), &[to, from, 1, 1]);
            }
        }

        fn stages(&mut self, prefix: &str, sampler: &str, blocks: usize, mut from: usize, widths: [usize; 4]) {
            for (i, to) in widths.into_iter().enumerate() {
                for block in 0..blocks {
                    self.resnet(&format!("{prefix}.{i}.resnets.{block}"), from, to);
                    from = to;
                }
                if i < 3 {
                    self.layer(&format!("{prefix}.{i}.{sampler}.0.conv"), &[to, to, 3, 3]);
                }
            }
        }
    }

    /// The whole VAE against Burn's, which every other computer uses. In this small program and not in `tests/it`: Burn measures
    /// its kernels for these widths first, and there tests with a time limit run beside it.
    #[test]
    fn the_whole_vae_gives_what_burns_gives_and_stops_when_asked() {
        let Some((device, _)) = units() else { return };
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("vae.safetensors");
        candle_core::safetensors::save(&Toy::new().0, &path).unwrap();
        let (side, small) = (256, 32);
        let mut weights = Weights::open(&path).unwrap();
        let burn = crate::vae::Vae::load(&mut weights, &crate::device::device(), 16, true, crate::vae::Layers::Whole, crate::runner::PcKernels::Burn).unwrap();
        let ours = Vae::load(&mut weights, &device, 16, side).unwrap().unwrap();

        let tile: Vec<f32> = values(3 * side * side, 10).iter().map(|v| (v + 1.0) / 2.0).collect();
        let latent = burn.encode(tile.clone(), side, &|| false).unwrap();
        // Both decode Burn's latent, so a mistake in the encoder shows in the encoder only.
        for (half, ours, burns) in [
            ("encoder", ours.encode(&tile, side, &|| false).unwrap(), &latent),
            ("decoder", ours.decode(&latent, small, &|| false).unwrap(), &burn.decode(latent.clone(), small, &|| false).unwrap()),
        ] {
            let mean = burns.iter().sum::<f32>() / burns.len() as f32;
            let off: f32 = ours.iter().zip(burns).map(|(a, b)| (a - b).powi(2)).sum();
            let error = (off / burns.iter().map(|v| (v - mean).powi(2)).sum::<f32>()).sqrt();
            eprintln!("{half}: {error:.1e} from Burn's");
            assert!(ours.len() == burns.len() && error < 0.01, "the {half} is off by {error:.1e}");
        }
        assert!(matches!(ours.encode(&tile, side, &|| true), Err(Fault::Cancelled)));
        assert!(matches!(ours.decode(&latent, small, &|| true), Err(Fault::Cancelled)));
    }
}
