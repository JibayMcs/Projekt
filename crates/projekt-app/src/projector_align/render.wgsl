// The model in the alignment window: flat shaded faces, clouds of points, lines.

struct View {
    matrix: mat4x4<f32>,
    // Direction the light comes from: the lens.
    light: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
}

@vertex
fn vs_model(
    @location(0) position: vec3<f32>,
    @location(1) m0: vec4<f32>,
    @location(2) m1: vec4<f32>,
    @location(3) m2: vec4<f32>,
    @location(4) m3: vec4<f32>,
) -> Varying {
    let world = mat4x4<f32>(m0, m1, m2, m3) * vec4<f32>(position, 1.0);
    var out: Varying;
    out.world = world.xyz;
    out.clip = view.matrix * vec4<f32>(world.xyz, 1.0);
    return out;
}

@fragment
fn fs_faces(v: Varying) -> @location(0) vec4<f32> {
    // The normal of the face itself: the relief reads whatever the normals of the file.
    let n = cross(dpdx(v.world), dpdy(v.world));
    let length = length(n);
    var facing = 1.0;
    if length > 0.0 {
        facing = abs(dot(n / length, view.light.xyz));
    }
    return vec4<f32>(mix(vec3<f32>(0.13, 0.14, 0.17), vec3<f32>(0.50, 0.53, 0.60), facing), 1.0);
}

@fragment
fn fs_points(v: Varying) -> @location(0) vec4<f32> {
    return vec4<f32>(0.72, 0.75, 0.82, 1.0);
}

@vertex
fn vs_lines(@location(0) position: vec3<f32>) -> Varying {
    var out: Varying;
    out.world = position;
    out.clip = view.matrix * vec4<f32>(position, 1.0);
    // In front of the faces they border.
    out.clip.z -= 0.0008 * out.clip.w;
    return out;
}

@fragment
fn fs_lines(v: Varying) -> @location(0) vec4<f32> {
    return vec4<f32>(0.80, 0.84, 0.92, 1.0);
}

// The image drawn above, on the surface of the interface.

@group(0) @binding(0) var image: texture_2d<f32>;

@vertex
fn vs_copy(@builtin(vertex_index) i: u32) -> @builtin(position) vec4<f32> {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    return vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
}

struct Place {
    // Top left corner of the view on the surface, in pixels.
    origin: vec2<f32>,
    // 1 when the surface encodes the colors itself.
    linear: f32,
}

@group(0) @binding(1) var<uniform> place: Place;

@fragment
fn fs_copy(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let size = vec2<i32>(textureDimensions(image));
    let p = clamp(vec2<i32>(at.xy - place.origin), vec2<i32>(0), size - 1);
    var c = textureLoad(image, p, 0);
    if place.linear > 0.5 {
        c = vec4<f32>(pow(c.rgb, vec3<f32>(2.2)), c.a);
    }
    return c;
}
