// FLUX.2 [klein]'s matrix products on the matrix units. Compiled after units.metal, whose names it uses.

/// `width` values of a token go into a layer, `features` come out. `apart`: a row of its weights.
struct Shares { uint first, tokens, width, features, apart; };

/// The feed-forward's gate: the layer gives twice the features, and the first half goes through SiLU onto the second.
constant bool GATED [[function_constant(2)]];
/// The layer's result is added to what the block was given, as much as its gate says.
constant bool ONTO [[function_constant(3)]];
/// A second input lies beside the first, and the weights of both lie in one row.
constant bool BESIDE [[function_constant(4)]];

/// y [tokens, features] = x [tokens, width] times the transpose of w, then what the constants say.
template <typename T>
kernel void layer(device T* y [[buffer(0)]], constant Shares& s [[buffer(1)]], device half* x [[buffer(2)]], device half* w [[buffer(3)]],
                  device const float* before [[buffer(4), function_constant(ONTO)]], device const float* gate [[buffer(5), function_constant(ONTO)]],
                  device half* beside [[buffer(6), function_constant(BESIDE)]], uint2 g [[threadgroup_position_in_grid]]) {
    using E = dextents<int, 2>;
    using Half = tensor<device half, E, tensor_inline>;
    // Of a row of weights the first input takes `width`, and the second the rest.
    const int width = s.width, row = BESIDE ? int(s.apart) : width, rest = row - width;
    const array<int, 2> rows = {1, row};
    Half a(x + ulong(g.y) * ROWS * width, E(width, ROWS));
    device half* weights = w + ulong(g.x) * COLUMNS * row;
    Half b(weights, E(width, COLUMNS), rows);
    constexpr auto sizes = matmul2d_descriptor(ROWS, COLUMNS, static_cast<int>(dynamic_extent), false, true, false, matmul2d_descriptor::mode::multiply_accumulate);
    matmul2d<sizes, execution_simdgroup> multiply;
    auto t = multiply.template get_destination_cooperative_tensor<Half, Half, float>();
    auto u = multiply.template get_destination_cooperative_tensor<Half, Half, float>();
    #pragma clang loop unroll(full)
    for (ushort i = 0; i < t.get_capacity(); ++i) if (t.is_valid_element(i)) t[i] = 0;
    multiply.run(a, b, t);
    if (BESIDE) {
        Half c(beside + ulong(g.y) * ROWS * rest, E(rest, ROWS));
        Half d(weights + width, E(rest, COLUMNS), rows);
        multiply.run(c, d, t);
    }
    if (GATED) {
        #pragma clang loop unroll(full)
        for (ushort i = 0; i < u.get_capacity(); ++i) if (u.is_valid_element(i)) u[i] = 0;
        Half d(weights + ulong(s.features) * row, E(width, COLUMNS), rows);
        multiply.run(a, d, u);
    }
    const ulong at = ulong(g.y) * ROWS * s.features + g.x * COLUMNS;
    #pragma clang loop unroll(full)
    for (ushort i = 0; i < t.get_capacity(); ++i) {
        if (!t.is_valid_element(i)) continue;
        const auto e = t.get_multidimensional_index(i);
        const ulong here = at + ulong(e[1]) * s.features + e[0];
        float v = t[i];
        if (GATED) v = v / (1.0f + exp(-v)) * u[i];
        if (ONTO) v = before[here] + v * gate[g.x * COLUMNS + e[0]];
        y[here] = T(v);
    }
}
template [[host_name("layer_f16")]] kernel void layer<half>(device half*, constant Shares&, device half*, device half*, device const float*, device const float*, device half*, uint2);
template [[host_name("layer_f32")]] kernel void layer<float>(device float*, constant Shares&, device half*, device half*, device const float*, device const float*, device half*, uint2);
