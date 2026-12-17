// Draws a frame of palette indices as a picture: bilinear filtering of the palette colours (as the original's
// scaled bitmaps are), and the scene outline blended in as white.

struct U {
    dims: vec2<f32>,
    gain: f32,
    srgb_target: f32,
    uv_min: vec2<f32>,
    uv_size: vec2<f32>,
}

@group(0) @binding(0) var<uniform> u: U;
@group(0) @binding(1) var indices: texture_2d<u32>;
@group(0) @binding(2) var palette: texture_2d<f32>;
@group(0) @binding(3) var outline: texture_2d<u32>;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> VOut {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var o: VOut;
    o.pos = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    o.uv = u.uv_min + vec2<f32>(p.x, 1.0 - p.y) * u.uv_size;
    return o;
}

fn colour_at(x: i32, y: i32) -> vec3<f32> {
    let d = vec2<i32>(u.dims);
    let c = vec2<i32>(clamp(x, 0, d.x - 1), clamp(y, 0, d.y - 1));
    let index = min(textureLoad(indices, c, 0).r, 254u);
    return textureLoad(palette, vec2<i32>(i32(index), 0), 0).rgb;
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    let lo = c / 12.92;
    let hi = pow((c + 0.055) / 1.055, vec3<f32>(2.4));
    return select(hi, lo, c <= vec3<f32>(0.04045));
}

@fragment
fn fs(in: VOut) -> @location(0) vec4<f32> {
    let p = in.uv * u.dims - 0.5;
    let base = floor(p);
    let f = p - base;
    let x = i32(base.x);
    let y = i32(base.y);
    let top = mix(colour_at(x, y), colour_at(x + 1, y), f.x);
    let bottom = mix(colour_at(x, y + 1), colour_at(x + 1, y + 1), f.x);
    var rgb = mix(top, bottom, f.y);
    let d = vec2<i32>(u.dims);
    let o = textureLoad(outline, clamp(vec2<i32>(in.uv * u.dims), vec2<i32>(0), d - 1), 0).r;
    let a = clamp(f32(o) * u.gain / 255.0, 0.0, 1.0);
    rgb = mix(rgb, vec3<f32>(1.0), a);
    if (u.srgb_target > 0.5) {
        rgb = to_linear(rgb);
    }
    return vec4<f32>(rgb, 1.0);
}
