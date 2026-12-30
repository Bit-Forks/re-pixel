// The small steps between a block's matrix products, each in one pass over the tokens. For every Mac with Apple silicon.
//
// Every kernel takes its result, then the sizes, then its inputs. One SIMD group, 32 threads on these chips, takes a row.

#include <metal_stdlib>
using namespace metal;

/// `wide`: values from one token to the next, where a layer gives queries, keys and values side by side.
struct Sizes { uint tokens, heads, wide, width; };

constant bool HAS_BIAS [[function_constant(0)]];
constant constexpr uint HEAD = 128;

/// layer_norm(x) * (scale + 1) + shift, rounded.
template <typename T>
kernel void modulate(device bfloat* y [[buffer(0)]], constant Sizes& s [[buffer(1)]], device const T* x [[buffer(2)]],
                     device const float* shift [[buffer(3)]], device const float* scale [[buffer(4)]],
                     uint row [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    const uint each = s.width / 32, first = lane * each;
    const ulong at = ulong(row) * s.width + first;
    float sum = 0, squares = 0;
    for (uint j = 0; j < each; j++) sum += float(x[at + j]);
    const float mean = simd_sum(sum) / s.width;
    for (uint j = 0; j < each; j++) {
        const float d = float(x[at + j]) - mean;
        squares += d * d;
    }
    const float by = rsqrt(simd_sum(squares) / s.width + 1e-5f);
    for (uint j = 0; j < each; j++) y[at + j] = bfloat((float(x[at + j]) - mean) * by * (scale[first + j] + 1.0f) + shift[first + j]);
}

/// x + gate * change, then the bias, each rounded to what the blocks pass on.
template <typename T>
kernel void residual(device T* y [[buffer(0)]], constant Sizes& s [[buffer(1)]], device const T* x [[buffer(2)]],
                     device const bfloat* change [[buffer(3)]], device const float* gate [[buffer(4)]],
                     device const float* bias [[buffer(5), function_constant(HAS_BIAS)]], uint2 i [[thread_position_in_grid]]) {
    const ulong at = ulong(i.y) * s.width + i.x;
    T v = T(float(x[at]) + float(change[at]) * gate[i.x]);
    if (HAS_BIAS) v = T(float(v) + bias[i.x]);
    y[at] = v;
}

template [[host_name("modulate_bf16")]] kernel void modulate<bfloat>(
    device bfloat*, constant Sizes&, device const bfloat*, device const float*, device const float*, uint, uint);
template [[host_name("modulate_f32")]] kernel void modulate<float>(
    device bfloat*, constant Sizes&, device const float*, device const float*, device const float*, uint, uint);
template [[host_name("residual_bf16")]] kernel void residual<bfloat>(
    device bfloat*, constant Sizes&, device const bfloat*, device const bfloat*, device const float*, device const float*, uint2);
template [[host_name("residual_f32")]] kernel void residual<float>(
    device float*, constant Sizes&, device const float*, device const bfloat*, device const float*, device const float*, uint2);

/// Queries or keys, [tokens, heads x HEAD], RMS-normed and rotated by their token's angles, as [heads, tokens, HEAD].
kernel void turn(device bfloat* y [[buffer(0)]], constant Sizes& s [[buffer(1)]], device const bfloat* x [[buffer(2)]],
                 device const float* norm [[buffer(3)]], device const float* cosines [[buffer(4)]], device const float* sines [[buffer(5)]],
                 uint2 g [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    constexpr uint each = HEAD / 32;
    const uint first = lane * each;
    device const bfloat* in = x + ulong(g.y) * s.wide + g.x * HEAD + first;
    device bfloat* out = y + (ulong(g.x) * s.tokens + g.y) * HEAD + first;
    float squares = 0;
    for (uint j = 0; j < each; j++) squares += float(in[j]) * float(in[j]);
    const float by = rsqrt(simd_sum(squares) / HEAD + FLT_EPSILON);
    for (uint j = 0; j < each; j += 2) {
        const float a = float(bfloat(float(in[j]) * by * norm[first + j]));
        const float b = float(bfloat(float(in[j + 1]) * by * norm[first + j + 1]));
        const uint angle = g.y * (HEAD / 2) + (first + j) / 2;
        const float c = cosines[angle], n = sines[angle];
        out[j] = bfloat(a * c - b * n);
        out[j + 1] = bfloat(a * n + b * c);
    }
}
