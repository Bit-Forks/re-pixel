// The small steps of FLUX.2 [klein]'s transformer, each in one pass over the tokens, and its 4-bit weights. For every Mac with
// Apple silicon. What goes into a product is in f16, what blocks pass on is in f32.
//
// Every kernel takes its result, then the sizes, then its inputs. One SIMD group, 32 threads on these chips, takes a row.

#include <metal_stdlib>
using namespace metal;

/// `first`: the result's first token that a stream fills, of `tokens`. `width`: of a token. `apart`: values from one token to
/// the next, where a layer gives queries, keys and values side by side.
struct Shares { uint first, tokens, width, features, apart; };
/// One Q4_0 block: 32 weights, each 8 more than it stands for, and their scale. A byte has weight `i` and weight `i + 16`.
struct PackedQ4 { half scale; uchar pairs[16]; };

constant constexpr uint HEAD = 128;
constant constexpr float EPSILON = 1e-6f;

/// A layer's 4-bit weights in f16, one thread a block.
kernel void unpack_q4(device half* w [[buffer(0)]], device const PackedQ4* q [[buffer(2)]], uint i [[thread_position_in_grid]]) {
    const float s = float(q[i].scale);
    device half* out = w + ulong(i) * 32;
    for (uint j = 0; j < 16; j++) {
        const int pair = q[i].pairs[j];
        out[j] = half(s * float((pair & 15) - 8));
        out[j + 16] = half(s * float((pair >> 4) - 8));
    }
}

/// layer_norm(x) * (scale + 1) + shift, a token for each SIMD group.
kernel void norm(device half* y [[buffer(0)]], constant Shares& s [[buffer(1)]], device const float* x [[buffer(2)]],
                 device const float* shift [[buffer(3)]], device const float* scale [[buffer(4)]],
                 uint token [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    const uint each = s.width / 32, first = lane * each;
    const ulong at = ulong(token) * s.width + first;
    float sum = 0, squares = 0;
    for (uint j = 0; j < each; j++) sum += x[at + j];
    const float mean = simd_sum(sum) / s.width;
    for (uint j = 0; j < each; j++) {
        const float d = x[at + j] - mean;
        squares += d * d;
    }
    const float by = rsqrt(simd_sum(squares) / s.width + EPSILON);
    for (uint j = 0; j < each; j++) y[at + j] = half((x[at + j] - mean) * by * (scale[first + j] + 1.0f) + shift[first + j]);
}

/// A stream's queries or keys, [tokens, heads x HEAD], RMS-normed and turned by their token's angles, as [heads, tokens, HEAD].
kernel void turn(device half* y [[buffer(0)]], constant Shares& s [[buffer(1)]], device const half* x [[buffer(2)]],
                  device const float* scale [[buffer(3)]], device const float* cosines [[buffer(4)]], device const float* sines [[buffer(5)]],
                  uint2 g [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    constexpr uint each = HEAD / 32;
    const uint first = lane * each, token = s.first + g.y;
    device const half* in = x + ulong(g.y) * s.apart + g.x * HEAD + first;
    device half* out = y + (ulong(g.x) * s.tokens + token) * HEAD + first;
    float squares = 0;
    for (uint j = 0; j < each; j++) squares += float(in[j]) * float(in[j]);
    const float by = rsqrt(simd_sum(squares) / HEAD + EPSILON);
    for (uint j = 0; j < each; j += 2) {
        const float a = float(in[j]) * by * scale[first + j], b = float(in[j + 1]) * by * scale[first + j + 1];
        const uint angle = token * (HEAD / 2) + (first + j) / 2;
        const float c = cosines[angle], n = sines[angle];
        out[j] = half(a * c - b * n);
        out[j + 1] = half(a * n + b * c);
    }
}

/// The feed-forward's gate: the first half of what its layer gives, [tokens, 2 x width], through SiLU, times the second.
kernel void gate(device half* y [[buffer(0)]], constant Shares& s [[buffer(1)]], device const half* x [[buffer(2)]],
                 uint2 i [[thread_position_in_grid]]) {
    device const half* in = x + ulong(i.y) * 2 * s.width + i.x;
    const float v = float(in[0]);
    y[ulong(i.y) * s.width + i.x] = half(v / (1.0f + exp(-v)) * float(in[s.width]));
}

/// x + gate * change.
kernel void residual(device float* y [[buffer(0)]], constant Shares& s [[buffer(1)]], device const float* x [[buffer(2)]],
                     device const half* change [[buffer(3)]], device const float* gate [[buffer(4)]], uint2 i [[thread_position_in_grid]]) {
    const ulong at = ulong(i.y) * s.width + i.x;
    y[at] = x[at] + float(change[at]) * gate[i.x];
}
