//! `texture.projection`: converts an image between four projections, and the shared definitions
//! of these projections (also used by the panoramic modes of `texture.render3d`).
//!
//! Directions are given in the frame of the viewer: x right, y up, z forward.
//! - perspective: vertical field of view, the image center looks forward;
//! - equirectangular 360: the center looks forward, longitude to the right over the width,
//!   latitude from the top (+y) to the bottom, like the environment of `texture.render3d`;
//! - fisheye (dome): equidistant, in the circle inscribed in the image; the center looks
//!   forward and the rim is at half the fisheye angle from it;
//! - cubemap cross: square cells in a 4 x 3 grid centered in the image: top row `up`, middle row
//!   `left`, `front`, `right`, `back`, bottom row `down`. The up face has the back at its top,
//!   the down face has the front at its top.
//!
//! The output is transparent where it has no direction (outside the fisheye circle or the cross)
//! and where the source does not cover the direction.

use crate::{Context, OpResult, Operator, Uniforms, header, operator};

/// Projection of an image (value of the `projection` and `source` parameters).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Projection {
    #[default]
    Perspective = 0,
    Equirectangular = 1,
    Fisheye = 2,
    CubemapCross = 3,
}

impl Projection {
    pub(crate) fn from_int(v: i32) -> Self {
        match v {
            1 => Self::Equirectangular,
            2 => Self::Fisheye,
            3 => Self::CubemapCross,
            _ => Self::Perspective,
        }
    }
}

/// Right, up and forward of the cube faces, in the order front, right, back, left, up, down
/// (the same as `face_basis` of [`PROJECTION_WGSL`]).
pub(crate) const CUBE_FACES: [[[f32; 3]; 3]; 6] = [
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
    [[0.0, 0.0, -1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]],
    [[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]],
    [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, -1.0], [0.0, 1.0, 0.0]],
    [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]],
];

/// WGSL of the projections: from an output pixel to a direction and the cube faces.
pub(crate) const PROJECTION_WGSL: &str = r#"
const PI: f32 = 3.141592653589793;

// Right, up and forward of face `f` (front, right, back, left, up, down) as columns.
fn face_basis(f: i32) -> mat3x3<f32> {
    switch f {
        case 1: { return mat3x3<f32>(vec3<f32>(0.0, 0.0, -1.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0)); }
        case 2: { return mat3x3<f32>(vec3<f32>(-1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, -1.0)); }
        case 3: { return mat3x3<f32>(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(-1.0, 0.0, 0.0)); }
        case 4: { return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, -1.0), vec3<f32>(0.0, 1.0, 0.0)); }
        case 5: { return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, -1.0, 0.0)); }
        default: { return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(0.0, 0.0, 1.0)); }
    }
}

// Cell of face `f` in the 4 x 3 cross.
fn face_cell(f: i32) -> vec2<f32> {
    switch f {
        case 1: { return vec2<f32>(2.0, 1.0); }
        case 2: { return vec2<f32>(3.0, 1.0); }
        case 3: { return vec2<f32>(0.0, 1.0); }
        case 4: { return vec2<f32>(1.0, 0.0); }
        case 5: { return vec2<f32>(1.0, 2.0); }
        default: { return vec2<f32>(1.0, 1.0); }
    }
}

// Side of a cell of the cross and its top left corner, in pixels of an image of `size`.
fn cross_layout(size: vec2<f32>) -> vec3<f32> {
    let c = min(size.x / 4.0, size.y / 3.0);
    return vec3<f32>((size - vec2<f32>(4.0, 3.0) * c) * 0.5, c);
}

// Direction (not normalized) seen at the pixel `p` of an image of `size` pixels, w = 0 if the
// pixel has none. `angle`: fisheye angle in radians; `t`: tangent of half the vertical field of
// view of a perspective.
fn pixel_direction(projection: i32, p: vec2<f32>, size: vec2<f32>, angle: f32, t: f32) -> vec4<f32> {
    switch projection {
        case 1: {
            let lon = (p.x / size.x - 0.5) * 2.0 * PI;
            let colat = p.y / size.y * PI;
            return vec4<f32>(sin(colat) * sin(lon), cos(colat), sin(colat) * cos(lon), 1.0);
        }
        case 2: {
            var q = (p - size * 0.5) / (min(size.x, size.y) * 0.5);
            q.y = -q.y;
            let rho = length(q);
            if rho > 1.0 {
                return vec4<f32>(0.0);
            }
            let theta = rho * angle * 0.5;
            return vec4<f32>(q * (sin(theta) / max(rho, 1e-6)), cos(theta), 1.0);
        }
        case 3: {
            let cross = cross_layout(size);
            let g = (p - cross.xy) / cross.z;
            for (var f = 0; f < 6; f = f + 1) {
                let local = g - face_cell(f);
                if all(local >= vec2<f32>(0.0)) && all(local < vec2<f32>(1.0)) {
                    let n = local * 2.0 - 1.0;
                    return vec4<f32>(face_basis(f) * vec3<f32>(n.x, -n.y, 1.0), 1.0);
                }
            }
            return vec4<f32>(0.0);
        }
        default: {
            let n = vec2<f32>(p.x / size.x * 2.0 - 1.0, 1.0 - p.y / size.y * 2.0);
            return vec4<f32>(n.x * t * size.x / size.y, n.y * t, 1.0, 1.0);
        }
    }
}

// Cube face crossed by direction `d`.
fn cube_face(d: vec3<f32>) -> i32 {
    let a = abs(d);
    if a.z >= a.x && a.z >= a.y {
        return select(2, 0, d.z >= 0.0);
    }
    if a.x >= a.y {
        return select(3, 1, d.x >= 0.0);
    }
    return select(5, 4, d.y >= 0.0);
}

// Image coordinates (origin top left, 0 to 1) of direction `d` on face `f`.
fn face_uv(f: i32, d: vec3<f32>) -> vec2<f32> {
    let local = d * face_basis(f);
    let n = local.xy / local.z;
    return vec2<f32>(n.x * 0.5 + 0.5, 0.5 - n.y * 0.5);
}
"#;

/// The conversion. `u.p`: source, destination, source fisheye angle, destination fisheye angle
/// (radians); `u.q`: tangent of half the field of view of the source and of the destination;
/// `u.r`, `u.s`, `u.t`: rows of the orientation of the output view; `u.globals.yz`: output size.
const FRAGMENT: &str = r#"
// Bilinear read at `c` (in texels) with the texels kept between `lo` and `hi`; `wrap` repeats
// the image horizontally instead.
fn read_bilinear(c: vec2<f32>, lo: vec2<i32>, hi: vec2<i32>, wrap: bool) -> vec4<f32> {
    let q = c - 0.5;
    let base = vec2<i32>(floor(q));
    let f = fract(q);
    let width = i32(textureDimensions(input).x);
    var texels: array<vec4<f32>, 4>;
    for (var k = 0; k < 4; k = k + 1) {
        var t = base + vec2<i32>(k & 1, k >> 1u);
        if wrap {
            t = vec2<i32>((t.x % width + width) % width, clamp(t.y, lo.y, hi.y));
        } else {
            t = clamp(t, lo, hi);
        }
        texels[k] = textureLoad(input, t, 0);
    }
    return mix(mix(texels[0], texels[1], f.x), mix(texels[2], texels[3], f.x), f.y);
}

// Color of the source in direction `d` (unit vector).
fn read_source(d: vec3<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(input));
    let last = vec2<i32>(textureDimensions(input)) - 1;
    let first = vec2<i32>(0);
    switch i32(u.p.x) {
        case 1: {
            let lon = atan2(d.x, d.z);
            let colat = acos(clamp(d.y, -1.0, 1.0));
            let c = vec2<f32>(lon / (2.0 * PI) + 0.5, colat / PI) * size;
            return read_bilinear(c, first, last, true);
        }
        case 2: {
            let theta = acos(clamp(d.z, -1.0, 1.0));
            let rho = theta / (u.p.z * 0.5);
            if rho > 1.00001 {
                return vec4<f32>(0.0);
            }
            let radius = min(size.x, size.y) * 0.5;
            let side = length(d.xy);
            var around = vec2<f32>(1.0, 0.0);
            if side > 1e-6 {
                around = d.xy / side;
            }
            // Kept one texel inside the circle: the filter must not read outside it.
            let r = min(rho * radius, max(radius - 1.0, 0.0));
            return read_bilinear(size * 0.5 + vec2<f32>(around.x, -around.y) * r, first, last, false);
        }
        case 3: {
            let face = cube_face(d);
            let cross = cross_layout(size);
            let corner = cross.xy + face_cell(face) * cross.z;
            let lo = vec2<i32>(ceil(corner - 0.5));
            let hi = max(vec2<i32>(floor(corner + cross.z - 0.5)), lo);
            return read_bilinear(corner + face_uv(face, d) * cross.z, lo, min(hi, last), false);
        }
        default: {
            if d.z <= 0.0 {
                return vec4<f32>(0.0);
            }
            let n = d.xy / d.z / vec2<f32>(u.q.x * size.x / size.y, u.q.x);
            if any(abs(n) > vec2<f32>(1.00001)) {
                return vec4<f32>(0.0);
            }
            return read_bilinear(vec2<f32>(n.x * 0.5 + 0.5, 0.5 - n.y * 0.5) * size, first, last, false);
        }
    }
}

@fragment
fn fs(in: VertexOutput) -> @location(0) vec4<f32> {
    let d = pixel_direction(i32(u.p.y), in.pos.xy, u.globals.yz, u.p.w, u.q.y);
    if d.w < 0.5 {
        return vec4<f32>(0.0);
    }
    let v = d.xyz;
    return read_source(normalize(vec3<f32>(dot(u.r.xyz, v), dot(u.s.xyz, v), dot(u.t.xyz, v))));
}
"#;

/// Rows of the rotation applied to the directions of the output: roll (clockwise), then pitch
/// (positive looks up), then yaw (positive looks right). Angles in degrees.
fn orientation(yaw: f32, pitch: f32, roll: f32) -> [[f32; 4]; 3] {
    let (sy, cy) = yaw.to_radians().sin_cos();
    let (sp, cp) = pitch.to_radians().sin_cos();
    let (sr, cr) = roll.to_radians().sin_cos();
    let rotate = |v: [f32; 3]| {
        let v = [cr * v[0] + sr * v[1], cr * v[1] - sr * v[0], v[2]];
        let v = [v[0], cp * v[1] + sp * v[2], cp * v[2] - sp * v[1]];
        [cy * v[0] + sy * v[2], v[1], cy * v[2] - sy * v[0]]
    };
    let columns = [rotate([1.0, 0.0, 0.0]), rotate([0.0, 1.0, 0.0]), rotate([0.0, 0.0, 1.0])];
    std::array::from_fn(|row| [columns[0][row], columns[1][row], columns[2][row], 0.0])
}

#[derive(Default)]
struct Convert;

impl Operator for Convert {
    fn evaluate(&mut self, ctx: &mut Context<'_>) -> Result<OpResult, String> {
        let output = ctx.output_texture()?;
        let p = &ctx.params;
        let projection = |name: &str| Projection::from_int(p.int(name)) as i32 as f32;
        let angle = |name: &str| p.float(name).clamp(180.0, 360.0).to_radians();
        let tangent = |name: &str| (p.float(name).clamp(5.0, 170.0).to_radians() / 2.0).tan();
        let [r, s, t] = orientation(p.float("yaw"), p.float("pitch"), p.float("roll"));
        let uniforms = Uniforms {
            p: [projection("source"), projection("projection"), angle("source_angle"), angle("fisheye_angle")],
            q: [tangent("source_fov"), tangent("fov"), 0.0, 0.0],
            r,
            s,
            t,
            globals: [ctx.time, output.width as f32, output.height as f32, 0.0],
            ..Default::default()
        };
        let input = ctx.view_or_empty("input");
        let pipeline = ctx.pipeline("texture.projection", &["input"], || format!("{}{PROJECTION_WGSL}{FRAGMENT}", header(&["input"])))?;
        ctx.draw(&pipeline, &output.view, &uniforms, &[&input]);
        Ok(OpResult::Image)
    }
}

operator!("texture.projection", Convert);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::*;
    use projekt_graph::{Graph, History, NodeId, ParamValue};

    #[test]
    fn the_cube_faces_are_direct_frames() {
        for [right, up, forward] in CUBE_FACES {
            // (right, up, forward) coordinates are left handed: right = up x forward.
            let cross = [
                up[1] * forward[2] - up[2] * forward[1],
                up[2] * forward[0] - up[0] * forward[2],
                up[0] * forward[1] - up[1] * forward[0],
            ];
            assert_eq!(cross, right, "{forward:?}");
        }
    }

    #[test]
    fn yaw_looks_right_and_pitch_looks_up() {
        let forward = |m: [[f32; 4]; 3]| [m[0][2], m[1][2], m[2][2]];
        let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(close(forward(orientation(90.0, 0.0, 0.0)), [1.0, 0.0, 0.0]));
        assert!(close(forward(orientation(0.0, 90.0, 0.0)), [0.0, 1.0, 0.0]));
        assert!(close(forward(orientation(0.0, 0.0, 90.0)), [0.0, 0.0, 1.0]));
    }

    /// Equirectangular image whose color is its direction: (x, y, z) * 0.5 + 0.5.
    fn directions(g: &mut History) -> NodeId {
        let s = add_node(g, "texture.shader");
        param(
            g,
            s,
            "code",
            ParamValue::Text(
                "fn image(uv: vec2<f32>, t: f32) -> vec4<f32> { \
                 let lon = (uv.x - 0.5) * 6.283185307; let colat = uv.y * 3.141592654; \
                 let d = vec3<f32>(sin(colat) * sin(lon), cos(colat), sin(colat) * cos(lon)); \
                 return vec4<f32>(d * 0.5 + 0.5, 1.0); }"
                    .into(),
            ),
        );
        s
    }

    fn convert(g: &mut History, from: NodeId, source: Projection, destination: Projection, size: [i32; 2]) -> NodeId {
        let n = add_node(g, "texture.projection");
        link(g, from, n, "input");
        param(g, n, "source", ParamValue::Int(source as i32));
        param(g, n, "projection", ParamValue::Int(destination as i32));
        param(g, n, "tex_resolution", ParamValue::Int(2));
        param(g, n, "tex_width", ParamValue::Int(size[0]));
        param(g, n, "tex_height", ParamValue::Int(size[1]));
        n
    }

    /// Angle in degrees from forward of the pixel of a 64 x 36 equirectangular image.
    fn angle_from_forward(x: u32, y: u32) -> f32 {
        let lon = ((x as f32 + 0.5) / 64.0 - 0.5) * std::f32::consts::TAU;
        let colat = (y as f32 + 0.5) / 36.0 * std::f32::consts::PI;
        (colat.sin() * lon.cos()).acos().to_degrees()
    }

    fn close(a: [u8; 4], b: [u8; 4], tolerance: i32) -> bool {
        (0..4).all(|i| (i32::from(a[i]) - i32::from(b[i])).abs() <= tolerance)
    }

    #[test]
    fn equirectangular_to_fisheye_and_back_stays_close() {
        let Some(mut e) = engine() else { return };
        for (angle, covered) in [(180.0f32, 85.0f32), (360.0, 160.0)] {
            let mut g = History::new(Graph::new());
            let source = directions(&mut g);
            let fisheye = convert(&mut g, source, Projection::Equirectangular, Projection::Fisheye, [256, 256]);
            param(&mut g, fisheye, "fisheye_angle", ParamValue::Float(angle));
            let back = convert(&mut g, fisheye, Projection::Fisheye, Projection::Equirectangular, [64, 36]);
            param(&mut g, back, "source_angle", ParamValue::Float(angle));
            e.evaluate(g.graph(), 0.0, &[source, fisheye, back]).unwrap();
            assert_eq!((e.error(fisheye), e.error(back)), (None, None));
            let (src, out) = (e.read_rgba8(source).unwrap(), e.read_rgba8(back).unwrap());
            assert_eq!(e.read_rgba8(fisheye).unwrap().get_pixel(2, 2).0[3], 0, "outside the circle");
            for y in 0..36 {
                for x in 0..64 {
                    let theta = angle_from_forward(x, y);
                    let (a, b) = (src.get_pixel(x, y).0, out.get_pixel(x, y).0);
                    if theta < covered {
                        assert!(close(a, b, 6), "{angle}: ({x},{y}) {theta} {a:?} {b:?}");
                    } else if theta > angle / 2.0 + 1.0 {
                        assert_eq!(b[3], 0, "{angle}: ({x},{y}) is outside the fisheye");
                    }
                }
            }
        }
    }

    #[test]
    fn equirectangular_to_cubemap_cross_and_back_stays_close() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = directions(&mut g);
        let cross = convert(&mut g, source, Projection::Equirectangular, Projection::CubemapCross, [256, 192]);
        let back = convert(&mut g, cross, Projection::CubemapCross, Projection::Equirectangular, [64, 36]);
        e.evaluate(g.graph(), 0.0, &[source, cross, back]).unwrap();
        assert_eq!((e.error(cross), e.error(back)), (None, None));
        let (src, out) = (e.read_rgba8(source).unwrap(), e.read_rgba8(back).unwrap());
        assert_eq!(e.read_rgba8(cross).unwrap().get_pixel(2, 2).0[3], 0, "outside the cross");
        for (x, y, a) in src.enumerate_pixels() {
            let b = out.get_pixel(x, y).0;
            assert!(close(a.0, b, 6), "({x},{y}) {:?} {b:?}", a.0);
        }
    }

    #[test]
    fn a_perspective_view_looks_where_it_is_turned() {
        let Some(mut e) = engine() else { return };
        let mut g = History::new(Graph::new());
        let source = directions(&mut g);
        let view = convert(&mut g, source, Projection::Equirectangular, Projection::Perspective, [64, 36]);
        for (yaw, pitch, color) in [
            (0.0, 0.0, [128u8, 128, 255, 255]),
            (90.0, 0.0, [255, 128, 128, 255]),
            (-90.0, 0.0, [0, 128, 128, 255]),
            (180.0, 0.0, [128, 128, 0, 255]),
            (0.0, 90.0, [128, 255, 128, 255]),
        ] {
            param(&mut g, view, "yaw", ParamValue::Float(yaw));
            param(&mut g, view, "pitch", ParamValue::Float(pitch));
            e.evaluate(g.graph(), 0.0, &[view]).unwrap();
            assert_eq!(e.error(view), None);
            // The center falls between pixels: half a pixel off, about 1.7 degrees.
            let p = e.read_rgba8(view).unwrap().get_pixel(32, 18).0;
            assert!(close(p, color, 6), "yaw {yaw} pitch {pitch}: {p:?}");
        }
    }
}
