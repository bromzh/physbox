// Points and faces share transparency order in one instanced draw.
struct Transform { scale: vec2<f32>, translation: vec2<f32> }
@group(0) @binding(0) var<uniform> transform: Transform;
@group(0) @binding(1) var sprite: texture_2d<f32>;
@group(0) @binding(2) var sprite_sampler: sampler;

struct Instance {
    @location(0) p0: vec2<f32>,
    @location(1) p1: vec2<f32>,
    @location(2) p2: vec2<f32>,
    @location(3) c0: vec4<f32>,
    @location(4) c1: vec4<f32>,
    @location(5) c2: vec4<f32>,
    @location(6) radius: f32,
}
struct Vertex {
    @builtin(position) position: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) uv: vec2<f32>,
}

@vertex
fn vertex(in: Instance, @builtin(vertex_index) index: u32) -> Vertex {
    var position = in.p0;
    var color = in.c0;
    var uv = vec2<f32>(0.5);
    if in.radius >= 0.0 {
        let corners = array<vec2<f32>, 6>(
            vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(0.0, 1.0),
            vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0));
        uv = corners[index];
        position = in.p0 + (2.0 * uv - vec2<f32>(1.0)) * in.radius;
    } else {
        // The second vertex triple is degenerate: a shell face remains one triangle.
        if index == 1u { position = in.p1; color = in.c1; }
        if index >= 2u { position = in.p2; color = in.c2; }
    }
    return Vertex(vec4<f32>(position * transform.scale + transform.translation, 0.0, 1.0), color, uv);
}

// Match egui: interpolate and multiply in gamma space, then use an sRGB target.
fn linear_from_gamma(v: vec3<f32>) -> vec3<f32> {
    return select(pow((v + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), v / 12.92,
        v < vec3<f32>(0.04045));
}
fn gamma_from_linear(v: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(v, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055), v * 12.92,
        v < vec3<f32>(0.0031308));
}
@fragment
fn fragment(in: Vertex) -> @location(0) vec4<f32> {
    let texel = textureSample(sprite, sprite_sampler, in.uv);
    let gamma = vec4<f32>(gamma_from_linear(texel.rgb), texel.a) * in.color;
    return vec4<f32>(linear_from_gamma(gamma.rgb), gamma.a);
}
