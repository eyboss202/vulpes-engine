// Vulpes material preview shader.
//
// glTF 2.0 metallic-roughness BRDF (Cook-Torrance: GGX distribution,
// height-correlated Smith visibility, Schlick Fresnel) with one directional
// light and a hemispherical ambient term. Image-based lighting is not
// implemented yet (see KNOWN_LIMITATIONS.md).

const PI: f32 = 3.14159265359;

// A point or spot light (glTF KHR_lights_punctual attenuation).
struct Punctual {
    position_range: vec4<f32>,  // xyz, range
    color_kind: vec4<f32>,      // linear rgb × intensity, kind (0 point, 1 spot)
    direction_cos: vec4<f32>,   // spot direction (where it shines), cos(outer)
    extra: vec4<f32>,           // cos(inner)
};

struct Globals {
    view_proj: mat4x4<f32>,
    camera_pos: vec4<f32>,
    light_dir: vec4<f32>,     // direction towards the light (normalized)
    light_color: vec4<f32>,   // linear RGB * intensity
    sky_color: vec4<f32>,     // ambient from above (linear)
    ground_color: vec4<f32>,  // ambient from below (linear)
    background_top: vec4<f32>,
    background_bottom: vec4<f32>,
    light_view_proj: mat4x4<f32>,
    shadow: vec4<f32>,        // enabled, depth bias, normal offset (world), texel size (uv)
    grid: vec4<f32>,          // camera x, camera z, fade radius, enabled
    punctual: array<Punctual, 8>,
    punctual_info: vec4<f32>, // count, exposure (brightness multiplier, 2^EV)
    horizon_color: vec4<f32>, // ambient at the horizon (linear)
    inv_view_proj: mat4x4<f32>,
    sky_bg: vec4<f32>,        // background sky colour, w = 1 to draw the sky
    horizon_bg: vec4<f32>,
    ground_bg: vec4<f32>,
};

// A three-colour gradient: `ground` straight down, `horizon` sideways, `sky`
// straight up, by the y component of the unit direction `d`.
fn gradient3(d: vec3<f32>, sky: vec3<f32>, horizon: vec3<f32>, ground: vec3<f32>) -> vec3<f32> {
    if (d.y >= 0.0) {
        return mix(horizon, sky, d.y);
    }
    return mix(horizon, ground, -d.y);
}

struct MaterialUniform {
    base_color: vec4<f32>,
    emissive: vec4<f32>,      // rgb
    params: vec4<f32>,        // metallic, roughness, normal_scale, occlusion_strength
    alpha: vec4<f32>,         // mode (0 opaque, 1 mask, 2 blend), cutoff
};

struct Object {
    model: mat4x4<f32>,
    normal_matrix: mat4x4<f32>, // inverse-transpose of the model's 3×3 part
};

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var shadow_map: texture_depth_2d;
@group(0) @binding(2) var shadow_samp: sampler_comparison;
@group(2) @binding(0) var<uniform> obj: Object;

@group(1) @binding(0) var<uniform> m: MaterialUniform;
@group(1) @binding(1) var samp: sampler;
@group(1) @binding(2) var t_base: texture_2d<f32>;
@group(1) @binding(3) var t_mr: texture_2d<f32>;
@group(1) @binding(4) var t_normal: texture_2d<f32>;
@group(1) @binding(5) var t_occlusion: texture_2d<f32>;
@group(1) @binding(6) var t_emissive: texture_2d<f32>;

struct VsIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec4<f32>,
};

@vertex
fn vs_main(v: VsIn) -> VsOut {
    var o: VsOut;
    let world = obj.model * vec4<f32>(v.position, 1.0);
    o.world = world.xyz;
    o.normal = (obj.normal_matrix * vec4<f32>(v.normal, 0.0)).xyz;
    o.uv = v.uv;
    o.tangent = vec4<f32>((obj.model * vec4<f32>(v.tangent.xyz, 0.0)).xyz, v.tangent.w);
    o.clip = g.view_proj * world;
    return o;
}

fn d_ggx(nh: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = nh * nh * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d);
}

fn v_smith_ggx_correlated(nv: f32, nl: f32, a: f32) -> f32 {
    let a2 = a * a;
    let gv = nl * sqrt(nv * nv * (1.0 - a2) + a2);
    let gl = nv * sqrt(nl * nl * (1.0 - a2) + a2);
    return 0.5 / max(gv + gl, 1e-5);
}

fn f_schlick(f0: vec3<f32>, vh: f32) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - vh, 5.0);
}

// Analytical approximation of the split-sum environment BRDF (Karis 2014).
fn env_brdf_approx(f0: vec3<f32>, roughness: f32, nv: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * nv)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

// ACES filmic tone mapping (Narkowicz fit).
fn tonemap_aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

// Fraction of the directional light reaching `world` (1 = fully lit),
// with 3×3 percentage-closer filtering.
fn shadow_factor(world: vec3<f32>, geometric_normal: vec3<f32>) -> f32 {
    if (g.shadow.x < 0.5) {
        return 1.0;
    }
    let p = g.light_view_proj * vec4<f32>(world + geometric_normal * g.shadow.z, 1.0);
    let ndc = p.xyz / p.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, -ndc.y * 0.5 + 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z > 1.0) {
        return 1.0;
    }
    var sum = 0.0;
    for (var x = -1; x <= 1; x++) {
        for (var y = -1; y <= 1; y++) {
            let o = vec2<f32>(f32(x), f32(y)) * g.shadow.w;
            sum += textureSampleCompareLevel(shadow_map, shadow_samp, uv + o, ndc.z - g.shadow.y);
        }
    }
    return sum / 9.0;
}

// Direct light from direction `l` (unit, towards the light): diffuse +
// specular times N·L, before the light's colour.
fn shade(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, f0: vec3<f32>, diffuse_color: vec3<f32>, a: f32) -> vec3<f32> {
    let h = normalize(v + l);
    let nv = max(dot(n, v), 1e-4);
    let nl = max(dot(n, l), 0.0);
    let nh = max(dot(n, h), 0.0);
    let vh = max(dot(v, h), 0.0);
    let f = f_schlick(f0, vh);
    let specular = f * d_ggx(nh, a) * v_smith_ggx_correlated(nv, nl, a);
    let diffuse = (vec3<f32>(1.0) - f) * diffuse_color / PI;
    return (diffuse + specular) * nl;
}

@fragment
fn fs_main(in: VsOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    // Sample everything first (uniform control flow).
    let base_tex = textureSample(t_base, samp, in.uv);
    let mr_tex = textureSample(t_mr, samp, in.uv);
    let normal_tex = textureSample(t_normal, samp, in.uv).xyz;
    let occlusion_tex = textureSample(t_occlusion, samp, in.uv).r;
    let emissive_tex = textureSample(t_emissive, samp, in.uv).rgb;

    var base = m.base_color * base_tex;
    let mode = m.alpha.x;
    if (mode < 0.5) {
        base.a = 1.0;
    } else if (mode < 1.5) {
        if (base.a < m.alpha.y) {
            discard;
        }
        base.a = 1.0;
    }

    let metallic = clamp(m.params.x * mr_tex.b, 0.0, 1.0);
    let roughness = clamp(m.params.y * mr_tex.g, 0.03, 1.0);

    var n = normalize(in.normal);
    var t = normalize(in.tangent.xyz - n * dot(n, in.tangent.xyz));
    var b = cross(n, t) * in.tangent.w;
    if (!front) {
        n = -n;
        t = -t;
        b = -b;
    }
    let tn = normal_tex * 2.0 - vec3<f32>(1.0);
    let scaled = normalize(vec3<f32>(tn.xy * m.params.z, tn.z));
    n = normalize(t * scaled.x + b * scaled.y + n * scaled.z);

    let v = normalize(g.camera_pos.xyz - in.world);
    let l = normalize(g.light_dir.xyz);
    let h = normalize(v + l);
    let nv = max(dot(n, v), 1e-4);
    let nl = max(dot(n, l), 0.0);
    let nh = max(dot(n, h), 0.0);
    let vh = max(dot(v, h), 0.0);

    let a = roughness * roughness;
    let f0 = mix(vec3<f32>(0.04), base.rgb, metallic);
    let diffuse_color = base.rgb * (1.0 - metallic);

    let lit = shadow_factor(in.world, normalize(in.normal));
    var color = shade(n, v, l, f0, diffuse_color, a) * g.light_color.rgb * lit;

    // Point and spot lights.
    let count = u32(g.punctual_info.x);
    for (var i = 0u; i < count; i++) {
        let p = g.punctual[i];
        let to_light = p.position_range.xyz - in.world;
        let d = max(length(to_light), 1e-4);
        let pl = to_light / d;
        let range = p.position_range.w;
        let window = clamp(1.0 - pow(d / range, 4.0), 0.0, 1.0);
        var atten = window * window / max(d * d, 1e-4);
        if (p.color_kind.w > 0.5) {
            let cd = dot(-pl, p.direction_cos.xyz);
            atten *= smoothstep(p.direction_cos.w, p.extra.x, cd);
        }
        color += shade(n, v, pl, f0, diffuse_color, a) * p.color_kind.rgb * atten;
    }

    // Hemispherical ambient light (no image-based lighting yet).
    let ao = mix(1.0, occlusion_tex, m.params.w);
    let ambient_diffuse = gradient3(n, g.sky_color.rgb, g.horizon_color.rgb, g.ground_color.rgb);
    let r = reflect(-v, n);
    // Rough surfaces see a blurrier environment: blend toward its average.
    let env_average = (g.sky_color.rgb + 2.0 * g.horizon_color.rgb + g.ground_color.rgb) * 0.25;
    let ambient_specular = mix(
        gradient3(r, g.sky_color.rgb, g.horizon_color.rgb, g.ground_color.rgb),
        env_average,
        roughness,
    );
    color += (diffuse_color * ambient_diffuse + env_brdf_approx(f0, roughness, nv) * ambient_specular) * ao;

    color += m.emissive.rgb * emissive_tex;

    return vec4<f32>(tonemap_aces(color * g.punctual_info.y), base.a);
}

// Background: a full-screen triangle. Scenes with an environment show its
// sky in the viewing direction; otherwise a vertical theme gradient.
struct BgOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
};

@vertex
fn vs_background(@builtin(vertex_index) i: u32) -> BgOut {
    let x = f32(i32(i & 1u) * 4 - 1);
    let y = f32(i32(i >> 1u) * 4 - 1);
    var o: BgOut;
    o.clip = vec4<f32>(x, y, 1.0, 1.0);
    o.ndc = vec2<f32>(x, y);
    return o;
}

@fragment
fn fs_background(in: BgOut) -> @location(0) vec4<f32> {
    if (g.sky_bg.w > 0.5) {
        let far = g.inv_view_proj * vec4<f32>(in.ndc, 1.0, 1.0);
        let dir = normalize(far.xyz / far.w - g.camera_pos.xyz);
        let sky = gradient3(dir, g.sky_bg.rgb, g.horizon_bg.rgb, g.ground_bg.rgb);
        return vec4<f32>(sky * g.punctual_info.y, 1.0);
    }
    let t = clamp(in.ndc.y * 0.5 + 0.5, 0.0, 1.0);
    return vec4<f32>(mix(g.background_bottom.rgb, g.background_top.rgb, t), 1.0);
}

// Ground grid: one quad just below y = 0 under the camera; the lines are
// computed per pixel (anti-aliased with screen-space derivatives) and fade
// out with distance. g.grid = (camera x, camera z, radius, spacing).
struct GridOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
};

@vertex
fn vs_grid(@builtin(vertex_index) i: u32) -> GridOut {
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0),
    );
    let c = corners[i] * g.grid.z + g.grid.xy;
    // Slightly below the ground so objects resting on y = 0 hide it.
    let world = vec3<f32>(c.x, -g.grid.z * 1e-4, c.y);
    var o: GridOut;
    o.clip = g.view_proj * vec4<f32>(world, 1.0);
    o.world = world;
    return o;
}

fn grid_line(coord: vec2<f32>) -> f32 {
    let w = fwidth(coord);
    let d = abs(fract(coord - vec2<f32>(0.5)) - vec2<f32>(0.5)) / max(w, vec2<f32>(1e-6));
    return 1.0 - min(min(d.x, d.y), 1.0);
}

@fragment
fn fs_grid(in: GridOut) -> @location(0) vec4<f32> {
    let spacing = g.grid.w;
    let p = in.world.xz;
    let minor = grid_line(p / spacing);
    let major = grid_line(p / (spacing * 10.0));
    var color = vec3<f32>(0.20, 0.23, 0.28);
    var alpha = minor * 0.35;
    if (major > 0.0) {
        color = mix(color, vec3<f32>(0.32, 0.35, 0.42), major);
        alpha = max(alpha, major * 0.6);
    }
    // The X axis (z = 0) in red, the Z axis (x = 0) in blue.
    let w = fwidth(p);
    let on_x = 1.0 - min(abs(p.y) / max(w.y, 1e-6) * 0.7, 1.0);
    let on_z = 1.0 - min(abs(p.x) / max(w.x, 1e-6) * 0.7, 1.0);
    color = mix(color, vec3<f32>(0.75, 0.22, 0.22), on_x);
    color = mix(color, vec3<f32>(0.22, 0.42, 0.85), on_z);
    alpha = max(alpha, max(on_x, on_z) * 0.9);
    let d = distance(p, g.grid.xy);
    let fade = 1.0 - smoothstep(g.grid.z * 0.25, g.grid.z, d);
    return vec4<f32>(color, alpha * fade);
}
