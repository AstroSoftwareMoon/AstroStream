// AstroStream compositor shaders.
//
// Every draw is a quad described by a uniform: its rectangle in NDC, the UV
// rectangle to sample (crop) and parameters (opacity, mirror, mode…).

struct Item {
    rect: vec4<f32>,   // x0, y0, x1, y1 in NDC (y up)
    uv: vec4<f32>,     // u0, v0, u1, v1
    params: vec4<f32>, // x: opacity/progress, y: mirror/kind, z: texel w, w: texel h
};

@group(0) @binding(0) var<uniform> item: Item;
@group(1) @binding(0) var t0: texture_2d<f32>;
@group(1) @binding(1) var t1: texture_2d<f32>;
@group(1) @binding(2) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

fn quad(vi: u32) -> VOut {
    let c = vec2<f32>(f32(vi & 1u), f32((vi >> 1u) & 1u));
    var out: VOut;
    out.pos = vec4<f32>(mix(item.rect.x, item.rect.z, c.x), mix(item.rect.y, item.rect.w, c.y), 0.0, 1.0);
    out.uv = vec2<f32>(mix(item.uv.x, item.uv.z, c.x), mix(item.uv.y, item.uv.w, c.y));
    return out;
}

@vertex
fn vs_quad(@builtin(vertex_index) vi: u32) -> VOut {
    return quad(vi);
}

// Vertex shader for scene items: supports horizontal mirroring.
@vertex
fn vs_item(@builtin(vertex_index) vi: u32) -> VOut {
    var out = quad(vi);
    if (item.params.y > 0.5) {
        out.uv.x = item.uv.x + item.uv.z - out.uv.x;
    }
    return out;
}

@fragment
fn fs_rgba(in: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(t0, samp, in.uv);
    return vec4<f32>(c.rgb, c.a * item.params.x);
}

// Full-range BT.709 NV12 → RGB (sources captured by ffmpeg).
@fragment
fn fs_nv12(in: VOut) -> @location(0) vec4<f32> {
    let y = textureSample(t0, samp, in.uv).r;
    let cbcr = textureSample(t1, samp, in.uv).rg - vec2<f32>(0.5, 0.5);
    let r = y + 1.5748 * cbcr.y;
    let g = y - 0.18732 * cbcr.x - 0.46812 * cbcr.y;
    let b = y + 1.8556 * cbcr.x;
    return vec4<f32>(clamp(vec3<f32>(r, g, b), vec3<f32>(0.0), vec3<f32>(1.0)), item.params.x);
}

// Scene transitions: t0 = outgoing scene, t1 = incoming scene.
@fragment
fn fs_transition(in: VOut) -> @location(0) vec4<f32> {
    let p = clamp(item.params.x, 0.0, 1.0);
    let kind = u32(item.params.y + 0.5);
    let a = textureSample(t0, samp, in.uv);
    let b = textureSample(t1, samp, in.uv);
    if (kind == 2u) {
        // Slide left: both scenes move together.
        let x = in.uv.x + p;
        let sa = textureSample(t0, samp, vec2<f32>(x, in.uv.y));
        let sb = textureSample(t1, samp, vec2<f32>(x - 1.0, in.uv.y));
        return select(sb, sa, x < 1.0);
    }
    if (kind == 3u) {
        let y = in.uv.y + p;
        let sa = textureSample(t0, samp, vec2<f32>(in.uv.x, y));
        let sb = textureSample(t1, samp, vec2<f32>(in.uv.x, y - 1.0));
        return select(sb, sa, y < 1.0);
    }
    if (kind == 4u) {
        // Soft diagonal wipe.
        let edge = p * 1.3 - 0.15;
        let d = in.uv.x * 0.85 + (1.0 - in.uv.y) * 0.15;
        let t = smoothstep(edge - 0.06, edge + 0.06, d);
        return mix(b, a, t);
    }
    if (kind == 0u) {
        return select(a, b, p >= 0.5);
    }
    return mix(a, b, p);
}

// RGB → limited-range BT.709 luma.
@fragment
fn fs_y(in: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(t0, samp, in.uv).rgb;
    let y = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    return vec4<f32>((16.0 + 219.0 * y) / 255.0, 0.0, 0.0, 1.0);
}

// RGB → limited-range BT.709 chroma, averaged over each 2×2 block (the
// sample point sits between the four source pixels; linear filtering
// averages them in hardware).
@fragment
fn fs_uv(in: VOut) -> @location(0) vec4<f32> {
    let c = textureSample(t0, samp, in.uv).rgb;
    let y = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let cb = (c.b - y) / 1.8556;
    let cr = (c.r - y) / 1.5748;
    return vec4<f32>((128.0 + 224.0 * cb) / 255.0, (128.0 + 224.0 * cr) / 255.0, 0.0, 1.0);
}
