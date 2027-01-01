//! RePixel's own shaders for a Mac, as Candle custom operations. For Fine detail:
//! - [`Steps`]: the small steps between a block's matrix products (norms, residuals, rotary positions), each in one pass
//!   where Candle makes several. For every Mac with Apple silicon.
//! - [`Units`]: the matrix products and the attention on the matrix units of an M5's graphics cores, which Candle 0.11.1
//!   does not reach. Only where the chip has them and macOS compiles their shaders (26.2 on).
//! - [`Vae`]: the whole VAE on the same units, instead of Burn's. FLUX.2 \[klein\] uses it too.
//!
//! [`Klein`] is FLUX.2 \[klein\]'s transformer, with steps and units of its own.
//!
//! They round where the way without them rounds, so the picture is the same up to rounding. What a computer cannot run is
//! left out as the model is loaded, and Candle's own operations or Burn do that work. Measurements:
//! docs/design/kandinsky-imagesr.md and docs/design/dust-and-scratches.md.

use crate::MacShaders;
use crate::config::Config;
use candle_core::{CpuStorage, CustomOp1, DType, Device, Layout, MetalStorage, Result, Shape, Storage, Tensor, bail};
use candle_metal_kernels::MetalKernelError;
use candle_metal_kernels::metal::{ComputeCommandEncoder, ComputePipeline, ConstantValues, Device as Card, Library, Value};
use objc2_metal::{MTLDevice, MTLGPUFamily, MTLSize};
use std::sync::Arc;

mod klein;
mod vae;
pub(crate) use klein::Klein;
pub(crate) use vae::Vae;

/// The head width both sets of shaders are written for: the published model's.
const HEAD: usize = 128;
/// Threads in a SIMD group on Apple silicon.
const LANES: usize = 32;
/// The share of a product one SIMD group works out (`ROWS` and `COLUMNS` in units.metal).
const ROWS: usize = 32;
const COLUMNS: usize = 64;
/// The side of the token grid the light version's attention is written for (`SIDE` in units.metal).
const NEAR_SIDE: usize = 64;

/// What this computer can run of what is `wanted` for a model of `config`'s shapes.
pub(crate) fn load(device: &Device, config: &Config, wanted: MacShaders) -> (Option<Steps>, Option<Arc<Units>>) {
    let Device::Metal(metal) = device else { return (None, None) };
    let card = metal.metal_device();
    let has = |family| card.as_ref().supportsFamily(family);
    let (tokens, blocks) = ((config.baked_latent_size / 2).pow(2), 0..config.num_visual_blocks);
    let steps_fit = config.head_dim() == HEAD && config.model_dim.is_multiple_of(LANES);
    if wanted == MacShaders::Candle || !steps_fit || !has(MTLGPUFamily::Apple7) {
        return (None, None);
    }
    let Some(steps) = ready("the joined steps", Steps::new(card)) else { return (None, None) };
    let units_fit = config.model_dim.is_multiple_of(COLUMNS)
        && blocks.map(|i| config.block(i).1).all(|ff| ff.is_multiple_of(COLUMNS))
        && if config.is_light() { config.baked_latent_size == 2 * NEAR_SIDE } else { tokens.is_multiple_of(COLUMNS) };
    let units = if wanted == MacShaders::MatrixUnits && units_fit && has(MTLGPUFamily::Apple10) { ready("the matrix units", Units::new(card)) } else { None };
    log::info!("Fine detail uses RePixel's shaders {}", if units.is_some() { "and the chip's matrix units" } else { "without matrix units" });
    (Some(steps), units.map(Arc::new))
}

/// The shaders, or `None` with the reason in the log where they do not compile (a macOS before the one they need).
fn ready<T>(what: &str, made: std::result::Result<T, MetalKernelError>) -> Option<T> {
    made.inspect_err(|e| log::info!("the model works without {what}: {e}")).ok()
}

/// The kernel `name`, its function constants set to `constants` in their order.
fn kernel(card: &Card, library: &Library, name: &str, constants: &[bool]) -> std::result::Result<ComputePipeline, MetalKernelError> {
    let constants = ConstantValues::new(constants.iter().enumerate().map(|(i, on)| (i, Value::Bool(*on))).collect());
    card.new_compute_pipeline_state_with_function(&library.get_function(name, Some(&constants))?)
}

fn size(width: usize, height: usize, depth: usize) -> MTLSize {
    MTLSize { width, height, depth }
}

/// How a kernel goes over its work.
enum Over {
    /// One SIMD group for each of these.
    Groups(MTLSize),
    /// One thread for each of these.
    Threads(MTLSize),
}

/// The sizes a kernel reads (`Sizes` in the shaders).
#[derive(Clone, Copy, Default)]
#[repr(C)]
struct Sizes {
    tokens: u32,
    heads: u32,
    wide: u32,
    width: u32,
}

/// One run of a kernel over `inputs`, giving a new tensor.
struct Run<'a> {
    kernel: &'a ComputePipeline,
    inputs: &'a [&'a Tensor],
    sizes: Sizes,
    over: Over,
    shape: Shape,
    dtype: DType,
}

impl Run<'_> {
    fn go(&self) -> Result<Tensor> {
        match self.inputs.first() {
            Some(first) => first.apply_op1_no_bwd(self),
            None => bail!("a shader without an input"),
        }
    }
}

/// Where an input's values begin in its buffer. The kernels step from row to row themselves, so the values of a row must
/// lie side by side; only the parts of a joined layer's result have more between their rows.
fn begins(storage: &MetalStorage, layout: &Layout) -> Result<usize> {
    if !layout.is_contiguous() && !matches!(layout.stride(), [.., 1]) {
        bail!("a shader cannot read this layout: {layout:?}");
    }
    Ok(layout.start_offset() * candle_core::backend::BackendStorage::dtype(storage).size_in_bytes())
}

/// Gives a kernel `input` at `place`.
fn bind(encoder: &ComputeCommandEncoder, place: usize, input: &Tensor) -> Result<()> {
    let (storage, layout) = input.storage_and_layout();
    let Storage::Metal(storage) = &*storage else { bail!("a shader's input is not on the graphics card") };
    encoder.set_input_buffer(place, Some(storage.buffer()), begins(storage, layout)?);
    Ok(())
}

impl CustomOp1 for Run<'_> {
    fn name(&self) -> &'static str {
        "repixel-shader"
    }

    fn cpu_fwd(&self, _: &CpuStorage, _: &Layout) -> Result<(CpuStorage, Shape)> {
        bail!("this shader runs on the graphics card only")
    }

    fn metal_fwd(&self, first: &MetalStorage, layout: &Layout) -> Result<(MetalStorage, Shape)> {
        let device = candle_core::backend::BackendStorage::device(first);
        let result = device.new_buffer(self.shape.elem_count(), self.dtype, "repixel")?;
        let guard = device.command_encoder()?;
        let encoder: &ComputeCommandEncoder = guard.as_ref();
        encoder.set_compute_pipeline_state(self.kernel);
        encoder.set_output_buffer(0, Some(&result), 0);
        encoder.set_bytes(1, &self.sizes);
        encoder.set_input_buffer(2, Some(first.buffer()), begins(first, layout)?);
        for (i, input) in self.inputs.iter().enumerate().skip(1) {
            bind(encoder, 2 + i, input)?;
        }
        match self.over {
            Over::Groups(groups) => encoder.dispatch_thread_groups(groups, size(LANES, 1, 1)),
            Over::Threads(threads) => encoder.dispatch_threads(threads, size(8 * LANES, 1, 1)),
        }
        Ok((MetalStorage::new(result, device.clone(), self.shape.elem_count(), self.dtype), self.shape.clone()))
    }
}

/// A kernel for what blocks pass on in BF16 and one for f32 (the light version).
struct Carried {
    bf16: ComputePipeline,
    f32: ComputePipeline,
}

impl Carried {
    fn new(card: &Card, library: &Library, name: &str, bias: bool) -> std::result::Result<Carried, MetalKernelError> {
        let of = |dtype: &str| kernel(card, library, &format!("{name}_{dtype}"), &[bias, false]);
        Ok(Carried { bf16: of("bf16")?, f32: of("f32")? })
    }

    fn of(&self, x: &Tensor) -> &ComputePipeline {
        if x.dtype() == DType::F32 { &self.f32 } else { &self.bf16 }
    }
}

/// The small steps between a block's matrix products.
pub(crate) struct Steps {
    modulate: Carried,
    residual: Carried,
    residual_and_bias: Carried,
    turn: ComputePipeline,
}

impl Steps {
    fn new(card: &Card) -> std::result::Result<Steps, MetalKernelError> {
        let library = card.new_library_with_source(include_str!("metal/steps.metal"), None)?;
        Ok(Steps {
            modulate: Carried::new(card, &library, "modulate", false)?,
            residual: Carried::new(card, &library, "residual", false)?,
            residual_and_bias: Carried::new(card, &library, "residual", true)?,
            turn: kernel(card, &library, "turn", &[false, false])?,
        })
    }

    /// `layer_norm(x) · (scale + 1) + shift` in BF16.
    pub(crate) fn modulate(&self, x: &Tensor, shift: &Tensor, scale: &Tensor) -> Result<Tensor> {
        let (_, tokens, width) = x.dims3()?;
        let sizes = Sizes { width: width as u32, ..Sizes::default() };
        let over = Over::Groups(size(tokens, 1, 1));
        Run { kernel: self.modulate.of(x), inputs: &[x, shift, scale], sizes, over, shape: x.shape().clone(), dtype: DType::BF16 }.go()
    }

    /// `x + gate · change`, then `+ bias`, each rounded to `x`'s type.
    pub(crate) fn residual(&self, x: &Tensor, change: &Tensor, gate: &Tensor, bias: Option<&Tensor>) -> Result<Tensor> {
        let (_, tokens, width) = x.dims3()?;
        let sizes = Sizes { width: width as u32, ..Sizes::default() };
        let run = |kernel, inputs| Run { kernel, inputs, sizes, over: Over::Threads(size(width, tokens, 1)), shape: x.shape().clone(), dtype: x.dtype() }.go();
        match bias {
            Some(bias) => run(self.residual_and_bias.of(x), &[x, change, gate, bias]),
            None => run(self.residual.of(x), &[x, change, gate]),
        }
    }

    /// Queries or keys, `[1, tokens, heads × head]` in BF16, RMS-normed and rotated, as `[1, heads, tokens, head]`.
    pub(crate) fn turn(&self, x: &Tensor, norm: &Tensor, cos: &Tensor, sin: &Tensor) -> Result<Tensor> {
        let (_, tokens, width) = x.dims3()?;
        let heads = width / HEAD;
        let sizes = Sizes { tokens: tokens as u32, heads: heads as u32, wide: apart(x), width: width as u32 };
        let shape = Shape::from((1, heads, tokens, HEAD));
        Run { kernel: &self.turn, inputs: &[x, norm, cos, sin], sizes, over: Over::Groups(size(heads, tokens, 1)), shape, dtype: DType::BF16 }.go()
    }
}

/// The values from one token of `x`, `[1, tokens, width]`, to the next.
fn apart(x: &Tensor) -> u32 {
    x.stride().get(1).map_or(0, |s| *s as u32)
}

/// The matrix products and the attention on the matrix units.
pub(crate) struct Units {
    unpack: ComputePipeline,
    product: ComputePipeline,
    product_and_bias: ComputePipeline,
    product_and_gelu: ComputePipeline,
    attend: ComputePipeline,
    attend_near: ComputePipeline,
}

impl Units {
    fn new(card: &Card) -> std::result::Result<Units, MetalKernelError> {
        let library = card.new_library_with_source(include_str!("metal/units.metal"), None)?;
        let kernel = |name: &str, bias: bool, gelu: bool| kernel(card, &library, name, &[bias, gelu]);
        Ok(Units {
            unpack: kernel("unpack", false, false)?,
            product: kernel("product", false, false)?,
            product_and_bias: kernel("product", true, false)?,
            product_and_gelu: kernel("product", false, true)?,
            attend: kernel("attend_bf16", false, false)?,
            attend_near: kernel("attend_near", false, false)?,
        })
    }

    /// `x`, `[1, tokens, input]` in BF16, through the Q8_0 weights `packed` (`[output, input / 32 × 34]` bytes), then plus
    /// `bias` or through a GELU; in BF16. The weights stay 8-bit in memory and are unpacked for this product only.
    pub(crate) fn product(&self, x: &Tensor, packed: &Tensor, bias: Option<&Tensor>, gelu: bool) -> Result<Tensor> {
        let ((_, tokens, input), output) = (x.dims3()?, packed.dim(0)?);
        if !tokens.is_multiple_of(ROWS) || !output.is_multiple_of(COLUMNS) {
            bail!("the matrix units take {ROWS} tokens and {COLUMNS} features at a time, not {tokens} and {output}");
        }
        let blocks = Over::Threads(size(output * input / 32, 1, 1));
        let unpacked = Shape::from((output, input));
        let weights = Run { kernel: &self.unpack, inputs: &[packed], sizes: Sizes::default(), over: blocks, shape: unpacked, dtype: DType::F16 }.go()?;
        // The features go where the attention has its heads.
        let sizes = Sizes { heads: output as u32, width: input as u32, ..Sizes::default() };
        let over = || Over::Groups(size(output / COLUMNS, tokens / ROWS, 1));
        let run = |kernel, inputs| Run { kernel, inputs, sizes, over: over(), shape: Shape::from((1, tokens, output)), dtype: DType::BF16 }.go();
        match bias {
            Some(bias) => run(&self.product_and_bias, &[x, &weights, bias]),
            None => run(if gelu { &self.product_and_gelu } else { &self.product }, &[x, &weights]),
        }
    }

    /// Attention over the whole tile, or with `near` over each token's neighbourhood: `q` and `k` as [`Steps::turn`] gives
    /// them, `v` as its layer gives it, `[1, tokens, heads × head]`; the result as `v`, side by side.
    pub(crate) fn attend(&self, q: &Tensor, k: &Tensor, v: &Tensor, near: bool) -> Result<Tensor> {
        let (_, heads, tokens, _) = q.dims4()?;
        let (kernel, over) = if near { (&self.attend_near, size(NEAR_SIDE / 16, NEAR_SIDE / 2, heads)) } else { (&self.attend, size(tokens / ROWS, heads, 1)) };
        let sizes = Sizes { tokens: tokens as u32, heads: heads as u32, wide: apart(v), width: 0 };
        Run { kernel, inputs: &[q, k, v], sizes, over: Over::Groups(over), shape: v.shape().clone(), dtype: DType::BF16 }.go()
    }
}
