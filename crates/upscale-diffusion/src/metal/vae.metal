// The VAE's layers on the matrix units of an M5's graphics cores (Apple's name: Neural Accelerators), through Metal 4's
// tensor operations. Compiles from macOS 26.2 on.
//
// Pictures lie as [height, width, channels]. Every kernel takes its result, then the sizes, then its inputs. Written from
// Apple's documentation of the operations.

#include <metal_stdlib>
#include <metal_tensor>
#include <MetalPerformancePrimitives/MetalPerformancePrimitives.h>
using namespace metal;
using namespace mpp::tensor_ops;

/// `width`, `height`: of the picture a kernel reads, or for `convolve` writes. `channels` go in, `features` come out.
/// `pad`: zeros on the left and at the top. `across`: pixels in a row of a strip. `first`: the strip's first row in the padded
/// picture (`prepare`) or in the result (`convolve`). `side`: the kernel's. `finer`: where a split strip's finer half begins.
struct Sizes { uint width, height, channels, features, pad, across, first, stride, side, finer; };

constant bool NORMS [[function_constant(0)]];
constant bool SILU [[function_constant(1)]];
constant bool DOUBLES [[function_constant(2)]];
constant bool ADDS [[function_constant(3)]];
/// The strip is in two halves: each value rounded to f16, and what the rounding took off. Together they are as exact as f32,
/// and the units multiply them faster than f32.
constant bool SPLITS [[function_constant(4)]];

/// The share of a convolution one SIMD group works out: PIXELS of a row by FEATURES.
constant constexpr int PIXELS = 32, FEATURES = 64;
constant constexpr uint GROUPS = 32;

/// The mean and the variance of each of a group norm's groups over 32 pixels of a row: [height x width / 32, GROUPS].
template <typename T>
kernel void gather(device float2* parts [[buffer(0)]], constant Sizes& s [[buffer(1)]], device const T* x [[buffer(2)]],
                   uint2 g [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    const uint each = s.channels / GROUPS;
    device const T* pixel = x + (ulong(g.y) * s.width + g.x * 32 + lane) * s.channels;
    device float2* out = parts + (ulong(g.y) * (s.width / 32) + g.x) * GROUPS;
    for (uint group = 0; group < GROUPS; group++) {
        float sum = 0, squares = 0;
        for (uint j = 0; j < each; j++) sum += float(pixel[group * each + j]);
        const float mean = simd_sum(sum) / (32 * each);
        for (uint j = 0; j < each; j++) {
            const float d = float(pixel[group * each + j]) - mean;
            squares += d * d;
        }
        const float variance = simd_sum(squares) / (32 * each);
        if (lane == 0) out[group] = float2(mean, variance);
    }
}
template [[host_name("gather_f16")]] kernel void gather<half>(device float2*, constant Sizes&, device const half*, uint2, uint);
template [[host_name("gather_f32")]] kernel void gather<float>(device float2*, constant Sizes&, device const float*, uint2, uint);

/// Each group's mean and 1 / deviation over the whole picture: the variance within the parts, and between them.
kernel void settle(device float2* stats [[buffer(0)]], constant Sizes& s [[buffer(1)]], device const float2* parts [[buffer(2)]],
                   uint group [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    const uint count = s.height * (s.width / 32);
    float2 sum = 0;
    for (uint i = lane; i < count; i += 32) sum += parts[i * GROUPS + group];
    sum = simd_sum(sum) / count;
    float between = 0;
    for (uint i = lane; i < count; i += 32) {
        const float d = parts[i * GROUPS + group].x - sum.x;
        between += d * d;
    }
    // Outside the branch: a sum over the lanes counts only those that reach it.
    between = simd_sum(between) / count;
    if (lane == 0) stats[group] = float2(sum.x, 1.0f / sqrt(sum.y + between + 1e-6f));
}

/// A strip of what a convolution reads, in f16: the picture's rows, normed, through SiLU or doubled, with zeros around them.
template <typename T>
kernel void prepare(device half* y [[buffer(0)]], constant Sizes& s [[buffer(1)]], device const T* x [[buffer(2)]],
                    device const float2* stats [[buffer(3), function_constant(NORMS)]], device const float* scale [[buffer(4), function_constant(NORMS)]],
                    device const float* shift [[buffer(5), function_constant(NORMS)]], uint2 at [[thread_position_in_grid]]) {
    device half* out = y + (ulong(at.y) * s.across + at.x) * s.channels;
    int column = int(at.x) - int(s.pad), row = int(at.y + s.first) - int(s.pad);
    if (DOUBLES) {
        column = column >> 1;
        row = row >> 1;
    }
    const bool outside = column < 0 || row < 0 || column >= int(s.width) || row >= int(s.height);
    device const T* in = x + (outside ? 0 : (ulong(row) * s.width + column) * s.channels);
    if (outside || !NORMS) {
        for (uint c = 0; c < s.channels; c++) {
            const float v = outside ? 0.0f : float(in[c]);
            out[c] = half(v);
            if (SPLITS) out[c + s.finer] = half(v - float(half(v)));
        }
        return;
    }
    const uint each = s.channels / GROUPS;
    for (uint c = 0; c < s.channels; c += 4) {
        const float2 group = stats[c / each];
        float4 v = float4(*(device const vec<T, 4>*)(in + c));
        v = (v - group.x) * group.y * *(device const float4*)(scale + c) + *(device const float4*)(shift + c);
        if (SILU) v = v / (1.0f + exp(-v));
        *(device half4*)(out + c) = half4(v);
        if (SPLITS) *(device half4*)(out + c + s.finer) = half4(v - float4(half4(v)));
    }
}
template [[host_name("prepare_f16")]] kernel void prepare<half>(device half*, constant Sizes&, device const half*, device const float2*, device const float*, device const float*, uint2);
template [[host_name("prepare_f32")]] kernel void prepare<float>(device half*, constant Sizes&, device const float*, device const float2*, device const float*, device const float*, uint2);

/// A strip's convolution, plus the bias, plus `add`. The pixels a row of the kernel reads lie side by side in the strip, so
/// each row of the kernel is one matrix product. Weights: [rows of the kernel, features, its columns, channels].
template <typename T>
kernel void convolve(device T* y [[buffer(0)]], constant Sizes& s [[buffer(1)]], device half* x [[buffer(2)]], device bfloat* w [[buffer(3)]],
                     device const float* bias [[buffer(4)]], device const T* add [[buffer(5), function_constant(ADDS)]],
                     uint3 g [[threadgroup_position_in_grid]]) {
    using E = dextents<int, 2>;
    using Strip = tensor<device half, E, tensor_inline>;
    using Weights = tensor<device bfloat, E, tensor_inline>;
    const int reads = s.side * s.channels;
    const array<int, 2> apart = {1, int(s.stride * s.channels)};
    const uint padded = (s.features + FEATURES - 1) / FEATURES * FEATURES;
    constexpr auto sizes = matmul2d_descriptor(PIXELS, FEATURES, static_cast<int>(dynamic_extent), false, true, false, matmul2d_descriptor::mode::multiply_accumulate);
    matmul2d<sizes, execution_simdgroup> multiply;
    auto t = multiply.template get_destination_cooperative_tensor<Strip, Weights, float>();
    #pragma clang loop unroll(full)
    for (ushort i = 0; i < t.get_capacity(); ++i) if (t.is_valid_element(i)) t[i] = 0;
    for (uint r = 0; r < s.side; r++) {
        device half* from = x + (ulong(g.z * s.stride + r) * s.across + g.y * PIXELS * s.stride) * s.channels;
        Weights b(w + (ulong(r) * padded + g.x * FEATURES) * reads, E(reads, FEATURES));
        Strip a(from, E(reads, PIXELS), apart);
        multiply.run(a, b, t);
        if (SPLITS) {
            Strip finer(from + s.finer, E(reads, PIXELS), apart);
            multiply.run(finer, b, t);
        }
    }
    const ulong at = (ulong(g.z + s.first) * s.width + g.y * PIXELS) * s.features + g.x * FEATURES;
    #pragma clang loop unroll(full)
    for (ushort i = 0; i < t.get_capacity(); ++i) {
        if (!t.is_valid_element(i)) continue;
        const auto e = t.get_multidimensional_index(i);
        const uint feature = g.x * FEATURES + e[0];
        if (feature >= s.features) continue;
        const ulong here = at + ulong(e[1]) * s.features + e[0];
        float v = t[i] + bias[feature];
        if (ADDS) v += float(add[here]);
        y[here] = T(v);
    }
}
template [[host_name("convolve_f16")]] kernel void convolve<half>(device half*, constant Sizes&, device half*, device bfloat*, device const float*, device const half*, uint3);
template [[host_name("convolve_f32")]] kernel void convolve<float>(device float*, constant Sizes&, device half*, device bfloat*, device const float*, device const float*, uint3);

/// The middle's attention, one head of HEAD features over every pixel, for 32 of them: the softmax is worked out as the keys go
/// by, as in `attend` of units.metal. The values are gathered in four parts of PART features.
kernel void attend_to_all(device half* y [[buffer(0)]], constant Sizes& s [[buffer(1)]], device half* q [[buffer(2)]], device half* k [[buffer(3)]],
                          device half* v [[buffer(4)]], uint g [[threadgroup_position_in_grid]], uint lane [[thread_index_in_simdgroup]]) {
    using E = dextents<int, 2>;
    constexpr int HEAD = 512, PART = HEAD / 4, KEYS = 64;
    constexpr float SCALE = 0.04419417382415922f; // 1 / sqrt(HEAD)
    threadgroup float scores[32 * KEYS];
    threadgroup half weights[32 * KEYS];
    threadgroup float factor[32];
    const uint pixels = s.width * s.height;
    tensor<device half, E, tensor_inline> a(q + ulong(g) * 32 * HEAD, E(HEAD, 32));
    tensor<threadgroup half, E, tensor_inline> p(weights, E(KEYS, 32));
    constexpr auto scoring = matmul2d_descriptor(32, KEYS, HEAD, false, true, false);
    constexpr auto gathering = matmul2d_descriptor(32, PART, KEYS, false, false, false, matmul2d_descriptor::mode::multiply_accumulate);
    matmul2d<scoring, execution_simdgroup> score;
    matmul2d<gathering, execution_simdgroup> gather;
    #define EACH_PART(DO) DO(0) DO(1) DO(2) DO(3)
    #define EMPTY(n) \
        auto o##n = gather.get_destination_cooperative_tensor<decltype(p), decltype(a), float>(); \
        for (ushort i = 0; i < o##n.get_capacity(); ++i) if (o##n.is_valid_element(i)) o##n[i] = 0;
    EACH_PART(EMPTY)
    float top = -1e30f, sum = 0;
    for (uint at = 0; at < pixels; at += KEYS) {
        tensor<device half, E, tensor_inline> b(k + ulong(at) * HEAD, E(HEAD, KEYS));
        auto t = score.get_destination_cooperative_tensor<decltype(a), decltype(b), float>();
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
        for (int j = 0; j < KEYS; j++) largest = max(largest, row[j]);
        const float f = exp(top - largest);
        top = largest;
        sum *= f;
        for (int j = 0; j < KEYS; j++) {
            const float e = exp(row[j] - largest);
            sum += e;
            weights[lane * KEYS + j] = half(e);
        }
        factor[lane] = f;
        simdgroup_barrier(mem_flags::mem_threadgroup);
        #define GATHER(n) { \
            for (ushort i = 0; i < o##n.get_capacity(); ++i) if (o##n.is_valid_element(i)) o##n[i] *= factor[o##n.get_multidimensional_index(i)[1]]; \
            tensor<device half, E, tensor_inline> c(v + ulong(at) * HEAD + n * PART, E(PART, KEYS), array<int, 2>{1, HEAD}); \
            gather.run(p, c, o##n); }
        EACH_PART(GATHER)
    }
    factor[lane] = 1.0f / sum;
    simdgroup_barrier(mem_flags::mem_threadgroup);
    #define WRITE(n) \
        for (ushort i = 0; i < o##n.get_capacity(); ++i) { \
            if (!o##n.is_valid_element(i)) continue; \
            const auto e = o##n.get_multidimensional_index(i); \
            y[(ulong(g) * 32 + e[1]) * HEAD + n * PART + e[0]] = half(o##n[i] * factor[e[1]]); \
        }
    EACH_PART(WRITE)
}
