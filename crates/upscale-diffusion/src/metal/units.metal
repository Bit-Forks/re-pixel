// Matrix products and attention on the matrix units of an M5's graphics cores (Apple's name: Neural Accelerators), through
// Metal 4's tensor operations. Compiles from macOS 26.2 on.
//
// Every kernel takes its result, then the sizes, then its inputs. Written from Apple's documentation of the operations.

#include <metal_stdlib>
#include <metal_tensor>
#include <MetalPerformancePrimitives/MetalPerformancePrimitives.h>
using namespace metal;
using namespace mpp::tensor_ops;

/// `wide`: values from one token to the next in the values, where a layer gives queries, keys and values side by side.
struct Sizes { uint tokens, heads, wide, width; };
/// One Q8_0 block: 32 weights and their scale.
struct Packed { half scale; char values[32]; };

constant bool HAS_BIAS [[function_constant(0)]];
constant bool HAS_GELU [[function_constant(1)]];

/// The share of a product one SIMD group works out: ROWS tokens by COLUMNS features.
constant constexpr int ROWS = 32, COLUMNS = 64;
constant constexpr int HEAD = 128;
/// The keys an attention takes at a time.
constant constexpr int KEYS = 64;
/// The scores' factor, 1 / sqrt(HEAD).
constant constexpr float SCALE = 0.08838834764831845f;

/// A layer's 8-bit weights in f16, one thread a block. As exact in the product as Candle's own 8-bit one; bf16 is not.
kernel void unpack(device half* w [[buffer(0)]], device const Packed* q [[buffer(2)]], uint i [[thread_position_in_grid]]) {
    const float s = float(q[i].scale);
    for (uint j = 0; j < 32; j++) w[i * 32 + j] = half(s * float(q[i].values[j]));
}

/// Abramowitz and Stegun, Handbook of Mathematical Functions, 7.1.26: within 1.5e-7.
inline float error_function(float x) {
    const float a = fabs(x), t = 1.0f / (1.0f + 0.3275911f * a);
    const float p = ((((1.061405429f * t - 1.453152027f) * t + 1.421413741f) * t - 0.284496736f) * t + 0.254829592f) * t;
    return copysign(1.0f - p * exp(-a * a), x);
}

/// y [tokens, features] = x [tokens, width] times the transpose of w [features, width], then the bias or a GELU.
/// `heads` holds the features.
kernel void product(device bfloat* y [[buffer(0)]], constant Sizes& s [[buffer(1)]], device bfloat* x [[buffer(2)]], device half* w [[buffer(3)]],
                    device const float* bias [[buffer(4), function_constant(HAS_BIAS)]], uint2 g [[threadgroup_position_in_grid]]) {
    using E = dextents<int, 2>;
    const uint features = s.heads;
    tensor<device bfloat, E, tensor_inline> a(x + ulong(g.y) * ROWS * s.width, E(s.width, ROWS));
    tensor<device half, E, tensor_inline> b(w + ulong(g.x) * COLUMNS * s.width, E(s.width, COLUMNS));
    constexpr auto sizes = matmul2d_descriptor(ROWS, COLUMNS, static_cast<int>(dynamic_extent), false, true, false);
    matmul2d<sizes, execution_simdgroup> multiply;
    auto t = multiply.get_destination_cooperative_tensor<decltype(a), decltype(b), float>();
    multiply.run(a, b, t);
    device bfloat* out = y + ulong(g.y) * ROWS * features + g.x * COLUMNS;
    #pragma clang loop unroll(full)
    for (ushort i = 0; i < t.get_capacity(); ++i) {
        if (!t.is_valid_element(i)) continue;
        const auto at = t.get_multidimensional_index(i);
        float v = t[i];
        if (HAS_BIAS) v += bias[g.x * COLUMNS + at[0]];
        if (HAS_GELU) {
            v = float(bfloat(v));
            v = 0.5f * v * (1.0f + error_function(v * 0.70710678f));
        }
        out[ulong(at[1]) * features + at[0]] = bfloat(v);
    }
}

/// Attention over the whole tile for 32 queries of a head: queries and keys [heads, tokens, HEAD], values and result
/// [tokens, heads x HEAD]. The softmax is worked out as the keys go by, KEYS at a time: each query keeps its largest score so
/// far, and scales down what it has gathered when a larger one comes.
template <typename T>
kernel void attend(device T* y [[buffer(0)]], constant Sizes& s [[buffer(1)]], device T* q [[buffer(2)]],
                   device T* k [[buffer(3)]], device T* v [[buffer(4)]],
                   uint2 g [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    using E = dextents<int, 2>;
    threadgroup float scores[32 * KEYS];
    threadgroup half weights[32 * KEYS];
    threadgroup float factor[32];
    const int wide = s.heads * HEAD;
    tensor<device T, E, tensor_inline> a(q + (ulong(g.y) * s.tokens + g.x * 32) * HEAD, E(HEAD, 32));
    tensor<threadgroup half, E, tensor_inline> p(weights, E(KEYS, 32));
    constexpr auto scoring = matmul2d_descriptor(32, KEYS, HEAD, false, true, false);
    constexpr auto gathering = matmul2d_descriptor(32, HEAD, KEYS, false, false, false, matmul2d_descriptor::mode::multiply_accumulate);
    matmul2d<scoring, execution_simdgroup> score;
    matmul2d<gathering, execution_simdgroup> gather;
    auto o = gather.template get_destination_cooperative_tensor<decltype(p), decltype(a), float>();
    #pragma clang loop unroll(full)
    for (ushort i = 0; i < o.get_capacity(); ++i) if (o.is_valid_element(i)) o[i] = 0;
    float top = -1e30f, sum = 0;
    for (uint at = 0; at < s.tokens; at += KEYS) {
        tensor<device T, E, tensor_inline> b(k + (ulong(g.y) * s.tokens + at) * HEAD, E(HEAD, KEYS));
        tensor<device T, E, tensor_inline> c(v + ulong(at) * s.wide + g.y * HEAD, E(HEAD, KEYS), array<int, 2>{1, int(s.wide)});
        auto t = score.template get_destination_cooperative_tensor<decltype(a), decltype(b), float>();
        score.run(a, b, t);
        #pragma clang loop unroll(full)
        for (ushort i = 0; i < t.get_capacity(); ++i) {
            if (!t.is_valid_element(i)) continue;
            const auto e = t.get_multidimensional_index(i);
            scores[e[1] * KEYS + e[0]] = t[i] * SCALE;
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        threadgroup float* row = scores + lane * KEYS;
        float largest = top;
        for (uint j = 0; j < KEYS; j++) largest = max(largest, row[j]);
        const float f = exp(top - largest);
        top = largest;
        sum *= f;
        for (uint j = 0; j < KEYS; j++) { const float e = exp(row[j] - largest); sum += e; weights[lane * KEYS + j] = half(e); }
        factor[lane] = f;
        simdgroup_barrier(mem_flags::mem_threadgroup);
        #pragma clang loop unroll(full)
        for (ushort i = 0; i < o.get_capacity(); ++i) if (o.is_valid_element(i)) o[i] *= factor[o.get_multidimensional_index(i)[1]];
        gather.run(p, c, o);
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
    factor[lane] = 1.0f / sum;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    #pragma clang loop unroll(full)
    for (ushort i = 0; i < o.get_capacity(); ++i) {
        if (!o.is_valid_element(i)) continue;
        const auto e = o.get_multidimensional_index(i);
        y[(ulong(g.x) * 32 + e[1]) * wide + g.y * HEAD + e[0]] = T(o[i] * factor[e[1]]);
    }
}
template [[host_name("attend_bf16")]] kernel void attend<bfloat>(device bfloat*, constant Sizes&, device bfloat*, device bfloat*, device bfloat*, uint2, uint);
template [[host_name("attend_f16")]] kernel void attend<half>(device half*, constant Sizes&, device half*, device half*, device half*, uint2, uint);

/// The light version's attention, on a grid of SIDE x SIDE tokens, for 32 queries of a head: two rows of 16. Each sees the
/// 31 x 31 tokens around it, moved inwards at the edges (neighborhood.rs). The keys go by a row of the grid at a time, 48 of
/// them, and those outside a query's own window count nothing.
kernel void attend_near(device bfloat* y [[buffer(0)]], constant Sizes& s [[buffer(1)]], device bfloat* q [[buffer(2)]],
                        device bfloat* k [[buffer(3)]], device bfloat* v [[buffer(4)]],
                        uint3 g [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    using E = dextents<int, 2>;
    constexpr int N = 48, WINDOW = 31, SIDE = 64;
    threadgroup float scores[32 * N];
    threadgroup half weights[32 * N];
    threadgroup float factor[32];
    threadgroup bfloat asked[32 * HEAD];
    const int wide = s.heads * HEAD, rows = g.y * 2, columns = g.x * 16;
    const int my_row = rows + lane / 16, my_column = columns + lane % 16;
    const int from_row = clamp(my_row - WINDOW / 2, 0, SIDE - WINDOW), from_column = clamp(my_column - WINDOW / 2, 0, SIDE - WINDOW);
    device const bfloat* mine = q + (ulong(g.z) * s.tokens + my_row * SIDE + my_column) * HEAD;
    for (uint j = 0; j < HEAD; j++) asked[lane * HEAD + j] = mine[j];
    simdgroup_barrier(mem_flags::mem_threadgroup);
    tensor<threadgroup bfloat, E, tensor_inline> a(asked, E(HEAD, 32));
    tensor<threadgroup half, E, tensor_inline> p(weights, E(N, 32));
    constexpr auto scoring = matmul2d_descriptor(32, N, HEAD, false, true, false);
    constexpr auto gathering = matmul2d_descriptor(32, HEAD, N, false, false, false, matmul2d_descriptor::mode::multiply_accumulate);
    matmul2d<scoring, execution_simdgroup> score;
    matmul2d<gathering, execution_simdgroup> gather;
    auto o = gather.get_destination_cooperative_tensor<decltype(p), decltype(a), float>();
    #pragma clang loop unroll(full)
    for (ushort i = 0; i < o.get_capacity(); ++i) if (o.is_valid_element(i)) o[i] = 0;
    float top = -1e30f, sum = 0;
    const int first = clamp(rows - WINDOW / 2, 0, SIDE - WINDOW), last = clamp(rows + 1 - WINDOW / 2, 0, SIDE - WINDOW) + WINDOW;
    const int start = min(clamp(columns - WINDOW / 2, 0, SIDE - WINDOW), SIDE - N);
    for (int row = first; row < last; row++) {
        const ulong at = row * SIDE + start;
        tensor<device bfloat, E, tensor_inline> b(k + (ulong(g.z) * s.tokens + at) * HEAD, E(HEAD, N));
        tensor<device bfloat, E, tensor_inline> c(v + at * s.wide + g.z * HEAD, E(HEAD, N), array<int, 2>{1, int(s.wide)});
        auto t = score.get_destination_cooperative_tensor<decltype(a), decltype(b), float>();
        score.run(a, b, t);
        #pragma clang loop unroll(full)
        for (ushort i = 0; i < t.get_capacity(); ++i) {
            if (!t.is_valid_element(i)) continue;
            const auto e = t.get_multidimensional_index(i);
            scores[e[1] * N + e[0]] = t[i] * SCALE;
        }
        simdgroup_barrier(mem_flags::mem_threadgroup);
        threadgroup float* line = scores + lane * N;
        const bool seen = row >= from_row && row < from_row + WINDOW;
        const int begin = from_column - start, end = begin + WINDOW;
        float largest = top;
        if (seen) for (int j = begin; j < end; j++) largest = max(largest, line[j]);
        const float f = exp(top - largest);
        top = largest;
        sum *= f;
        for (int j = 0; j < N; j++) {
            const float e = seen && j >= begin && j < end ? exp(line[j] - largest) : 0.0f;
            sum += e;
            weights[lane * N + j] = half(e);
        }
        factor[lane] = f;
        simdgroup_barrier(mem_flags::mem_threadgroup);
        #pragma clang loop unroll(full)
        for (ushort i = 0; i < o.get_capacity(); ++i) if (o.is_valid_element(i)) o[i] *= factor[o.get_multidimensional_index(i)[1]];
        gather.run(p, c, o);
        simdgroup_barrier(mem_flags::mem_threadgroup);
    }
    factor[lane] = 1.0f / sum;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    #pragma clang loop unroll(full)
    for (ushort i = 0; i < o.get_capacity(); ++i) {
        if (!o.is_valid_element(i)) continue;
        const auto e = o.get_multidimensional_index(i);
        y[ulong((rows + e[1] / 16) * SIDE + columns + e[1] % 16) * wide + g.z * HEAD + e[0]] = bfloat(o[i] * factor[e[1]]);
    }
}
