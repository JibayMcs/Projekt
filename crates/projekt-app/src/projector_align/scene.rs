//! The model of a Render 3D as plain data a thread can read: the points and triangles of its
//! objects, the vertex nearest to a click, the edges worth drawing.
//!
//! The geometry of the engine lives on the interface thread. [`Capture`] copies it a slice per
//! frame, so that a model of millions of points never stops the interface; everything that reads
//! the whole model ([`pick`], [`analyse`]) runs in a [`Latest`].

use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use projekt_engine::geometry::{Geometry, Mesh};
use projekt_graph::camera::CameraSettings;

pub type Vec3 = [f64; 3];
/// Matrix in columns, as in the engine.
pub type Mat4 = [[f32; 4]; 4];

/// Points and indices copied per frame.
const COPIED_PER_FRAME: usize = 1_500_000;
/// Above this number of points, a geometry with deformers is left out: applying them would stop
/// the interface.
const MAX_DEFORMED: usize = 200_000;
/// Most edges and most points of a cloud drawn as the wireframe (the longest edges are kept).
const MAX_SEGMENTS: usize = 4000;
const MAX_DOTS: usize = 3000;
/// Above this number of triangles, the edges of a mesh are not looked for: its points are drawn.
const MAX_EDGE_TRIANGLES: usize = 2_000_000;
/// Angle between two faces from which their common edge is a line of the model (cosine).
const CREASE: f32 = 0.96;
/// Beyond the outline of the model, a vertex is taken from this far at most (points).
const SNAP_RADIUS: f64 = 40.0;
/// Points of a cloud this close to the pointer (points) are told apart by their depth.
const CLOUD_RADIUS: f64 = 5.0;
/// Vertices near the pointer whose visibility is checked.
const CANDIDATES: usize = 12;
/// What is nearer to the lens than this share of its distance to the model is not drawn.
const NEAR: f64 = 1e-4;

fn dot(a: Vec3, b: Vec3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    std::array::from_fn(|k| a[k] - b[k])
}

fn cross(a: Vec3, b: Vec3) -> Vec3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn distance(a: Vec3, b: Vec3) -> f64 {
    let d = sub(a, b);
    dot(d, d).sqrt()
}

// ---------------------------------------------------------------------------------------------
// Work off the interface thread

/// Runs a function on another thread, one call at a time.
pub struct Latest<Q, A> {
    work: fn(Q) -> A,
    running: Option<Receiver<A>>,
    waiting: VecDeque<Q>,
}

impl<Q: Send + 'static, A: Send + 'static> Latest<Q, A> {
    pub fn new(work: fn(Q) -> A) -> Self {
        Self { work, running: None, waiting: VecDeque::new() }
    }

    /// Asks for `q` after what is already asked.
    pub fn ask(&mut self, q: Q) {
        self.waiting.push_back(q);
        self.start();
    }

    /// Asks for `q` instead of what is not started yet.
    pub fn ask_only(&mut self, q: Q) {
        self.waiting.clear();
        self.ask(q);
    }

    fn start(&mut self) {
        if self.running.is_some() {
            return;
        }
        let Some(q) = self.waiting.pop_front() else { return };
        let (send, receive) = channel();
        let work = self.work;
        // Without a thread, the question is dropped: the next one tries again.
        let started = std::thread::Builder::new().name("projector-align".into()).spawn(move || {
            let _ = send.send(work(q));
        });
        self.running = started.ok().map(|_| receive);
    }

    /// The next answer, if it is ready.
    pub fn poll(&mut self) -> Option<A> {
        let answer = match self.running.as_ref()?.try_recv() {
            Ok(a) => Some(a),
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => None,
        };
        self.running = None;
        self.start();
        answer
    }

    pub fn is_busy(&self) -> bool {
        self.running.is_some()
    }
}

// ---------------------------------------------------------------------------------------------
// Lens

/// A camera as its image sees the scene: the projection of the Render 3D, in double precision
/// (see `projekt_graph::projector_solve::project`), and its inverse.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lens {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
    /// Focal length in image widths and heights.
    focal: [f64; 2],
    shift: [f64; 2],
    near: f64,
}

impl Lens {
    pub fn new(settings: &CameraSettings, aspect: f64) -> Self {
        let s = settings.values().map(f64::from);
        let [azimuth, elevation, distance, fov, tx, ty, tz, roll, shift_x, shift_y] = s;
        let ((sa, ca), (se, ce)) = (azimuth.to_radians().sin_cos(), elevation.to_radians().sin_cos());
        let (sr, cr) = roll.to_radians().sin_cos();
        let back = [ce * sa, se, ce * ca];
        let (right, up) = ([ca, 0.0, -sa], [-se * sa, ce, -se * ca]);
        let f = 0.5 / (fov.to_radians() / 2.0).tan();
        Self {
            eye: std::array::from_fn(|k| [tx, ty, tz][k] + distance * back[k]),
            right: std::array::from_fn(|k| right[k] * cr - up[k] * sr),
            up: std::array::from_fn(|k| up[k] * cr + right[k] * sr),
            forward: back.map(|v| -v),
            focal: [f / aspect, f],
            shift: [shift_x, shift_y],
            near: NEAR * distance.max(1e-6),
        }
    }

    /// The same lens in a scene `scale` times bigger, whose origin is at `center`.
    pub fn placed(self, center: Vec3, scale: f64) -> Self {
        Self { eye: std::array::from_fn(|k| center[k] + scale * self.eye[k]), near: self.near * scale, ..self }
    }

    pub fn eye(&self) -> Vec3 {
        self.eye
    }

    /// Direction the lens looks in.
    pub fn forward(&self) -> Vec3 {
        self.forward
    }

    /// A point in the frame of the lens: to the right, up, and in front (its depth).
    fn camera(&self, p: Vec3) -> Vec3 {
        let v = sub(p, self.eye);
        [dot(v, self.right), dot(v, self.up), dot(v, self.forward)]
    }

    fn on_image(&self, c: Vec3) -> [f64; 2] {
        [0.5 + self.focal[0] * c[0] / c[2] - self.shift[0], 0.5 - self.focal[1] * c[1] / c[2] + self.shift[1]]
    }

    /// Where a point falls on the image, from (0, 0) at the top left; `None` behind the lens.
    pub fn image(&self, p: Vec3) -> Option<[f64; 2]> {
        let c = self.camera(p);
        (c[2] > self.near).then(|| self.on_image(c))
    }

    /// The part of a segment that is on the image.
    pub fn segment(&self, a: Vec3, b: Vec3) -> Option<[[f64; 2]; 2]> {
        let (a, b) = (self.camera(a), self.camera(b));
        if a[2] <= self.near && b[2] <= self.near {
            return None;
        }
        let cut = |front: Vec3, behind: Vec3| -> Vec3 {
            let t = (front[2] - self.near) / (front[2] - behind[2]);
            std::array::from_fn(|k| front[k] + t * (behind[k] - front[k]))
        };
        let (a, b) = (if a[2] <= self.near { cut(b, a) } else { a }, if b[2] <= self.near { cut(a, b) } else { b });
        // What is cut at the lens may be very far beside the image: only the part on it is kept.
        clip(self.on_image(a), self.on_image(b))
    }

    /// Projection matrix of the lens (columns), for the depths `near` to `far`.
    pub fn matrix(&self, near: f64, far: f64) -> Mat4 {
        let translated = |axis: Vec3| -dot(axis, self.eye);
        let depth = [self.forward[0], self.forward[1], self.forward[2], translated(self.forward)];
        let row = |axis: Vec3, focal: f64, shift: f64| -> [f64; 4] {
            let plain = [axis[0], axis[1], axis[2], translated(axis)];
            std::array::from_fn(|k| 2.0 * (focal * plain[k] - shift * depth[k]))
        };
        let k = far / (far - near);
        let mut z = depth.map(|v| v * k);
        z[3] -= near * k;
        let rows = [row(self.right, self.focal[0], self.shift[0]), row(self.up, self.focal[1], self.shift[1]), z, depth];
        std::array::from_fn(|c| std::array::from_fn(|r| rows[r][c] as f32))
    }

    /// Direction of the point `at` of the image, in the frame of the lens, at a depth of 1.
    fn direction(&self, at: [f64; 2]) -> Vec3 {
        [(at[0] - 0.5 + self.shift[0]) / self.focal[0], (0.5 + self.shift[1] - at[1]) / self.focal[1], 1.0]
    }

    /// The frame of the lens for the points of an instance: rows of a 3 x 4 matrix.
    fn local(&self, m: &Mat4) -> [[f64; 4]; 3] {
        let column = |c: usize| -> Vec3 { std::array::from_fn(|r| f64::from(m[c][r])) };
        let origin = sub(column(3), self.eye);
        [self.right, self.up, self.forward].map(|axis| [dot(axis, column(0)), dot(axis, column(1)), dot(axis, column(2)), dot(axis, origin)])
    }
}

fn apply(m: &[[f64; 4]; 3], p: [f32; 3]) -> Vec3 {
    let p = p.map(f64::from);
    m.map(|r| r[0] * p[0] + r[1] * p[1] + r[2] * p[2] + r[3])
}

/// The part of a segment inside the unit square.
fn clip(a: [f64; 2], b: [f64; 2]) -> Option<[[f64; 2]; 2]> {
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for k in 0..2 {
        if d[k].abs() < 1e-15 {
            if !(0.0..=1.0).contains(&a[k]) {
                return None;
            }
            continue;
        }
        let (x, y) = ((0.0 - a[k]) / d[k], (1.0 - a[k]) / d[k]);
        from = from.max(x.min(y));
        to = to.min(x.max(y));
    }
    (from <= to).then(|| [from, to].map(|t| [a[0] + t * d[0], a[1] + t * d[1]]))
}

// ---------------------------------------------------------------------------------------------
// Scene

/// An object of the scene: a mesh (or a cloud, without triangles) and its copies.
#[derive(Debug, Clone)]
pub struct Part {
    pub positions: Arc<Vec<[f32; 3]>>,
    pub indices: Arc<Vec<u32>>,
    pub instances: Arc<Vec<Mat4>>,
}

/// The objects of a Render 3D, readable from any thread.
#[derive(Debug, Default)]
pub struct Scene {
    pub parts: Vec<Part>,
}

/// Points and triangles of a mesh, shared with the threads.
type Buffers = (Arc<Vec<[f32; 3]>>, Arc<Vec<u32>>);

/// A mesh copied, or being copied.
struct Copied {
    mesh: Rc<Mesh>,
    positions: Vec<[f32; 3]>,
    indices: Vec<u32>,
    done: Option<Buffers>,
}

/// Follows the objects of a Render 3D and copies them into a [`Scene`], a slice per frame.
#[derive(Default)]
pub struct Capture {
    /// The objects of `scene`, or of the scene being copied.
    objects: Vec<Rc<Geometry>>,
    meshes: Vec<Copied>,
    scene: Option<Arc<Scene>>,
    /// Some objects have deformers and too many points (see [`MAX_DEFORMED`]).
    pub left_out: bool,
}

impl Capture {
    /// One frame: `geometries` are the objects now. Returns the scene when it has just changed.
    pub fn follow(&mut self, geometries: Vec<Rc<Geometry>>) -> Option<Arc<Scene>> {
        let count = geometries.len();
        let objects: Vec<Rc<Geometry>> =
            geometries.into_iter().filter(|g| g.deformers.is_empty() || g.vertex_count() <= MAX_DEFORMED).map(|g| g.baked()).collect();
        self.left_out = objects.len() < count;
        let same = self.objects.len() == objects.len() && self.objects.iter().zip(&objects).all(|(a, b)| Rc::ptr_eq(a, b) || a == b);
        if !same {
            self.scene = None;
        }
        // Held even when equal: the buffers drawn are those of the engine.
        self.objects = objects;
        if self.scene.is_some() {
            return None;
        }
        self.meshes.retain(|c| self.objects.iter().any(|g| Rc::ptr_eq(&g.mesh, &c.mesh)));
        for g in &self.objects {
            if !self.meshes.iter().any(|c| Rc::ptr_eq(&g.mesh, &c.mesh)) {
                self.meshes.push(Copied { mesh: g.mesh.clone(), positions: Vec::new(), indices: Vec::new(), done: None });
            }
        }
        let mut budget = COPIED_PER_FRAME;
        for c in self.meshes.iter_mut().filter(|c| c.done.is_none()) {
            c.copy(&mut budget);
            // Not finished: the rest at the next frames.
            c.done.as_ref()?;
        }
        let part = |g: &Rc<Geometry>| {
            let (positions, indices) = self.meshes.iter().find(|c| Rc::ptr_eq(&g.mesh, &c.mesh))?.done.clone()?;
            Some(Part { positions, indices, instances: Arc::new(g.instances.iter().map(|i| i.matrix).collect()) })
        };
        let scene = Arc::new(Scene { parts: self.objects.iter().filter_map(part).collect() });
        self.scene = Some(scene.clone());
        Some(scene)
    }

    /// The scene, once it is entirely copied.
    pub fn scene(&self) -> Option<&Arc<Scene>> {
        self.scene.as_ref()
    }

    pub fn objects(&self) -> &[Rc<Geometry>] {
        &self.objects
    }
}

impl Copied {
    fn copy(&mut self, budget: &mut usize) {
        let (vertices, indices) = (&self.mesh.vertices, &self.mesh.indices);
        let from = self.positions.len();
        if from == 0 {
            self.positions.reserve_exact(vertices.len());
            self.indices.reserve_exact(indices.len());
        }
        let n = (vertices.len() - from).min(*budget);
        self.positions.extend(vertices[from..from + n].iter().map(|v| v.position));
        *budget -= n;
        let from = self.indices.len();
        let n = (indices.len() - from).min(*budget);
        self.indices.extend_from_slice(&indices[from..from + n]);
        *budget -= n;
        if self.positions.len() == vertices.len() && self.indices.len() == indices.len() {
            self.done = Some((Arc::new(std::mem::take(&mut self.positions)), Arc::new(std::mem::take(&mut self.indices))));
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Choice of a vertex

/// A place pointed at on a view of the model.
pub struct Pointed {
    pub scene: Arc<Scene>,
    pub lens: Lens,
    /// Size of the view and position in it (points).
    pub size: [f64; 2],
    pub at: [f64; 2],
}

#[derive(Debug, Clone, Copy)]
struct Candidate {
    /// Distance to the pointer (points), infinite for one only reached through the face under it.
    distance: f64,
    /// Position in the frame of the lens.
    camera: Vec3,
    world: Vec3,
}

/// The vertex of the model nearest to a place pointed at: among those the face under the pointer
/// and the others leave visible, from any distance over the model, close to it beside.
pub fn pick(q: Pointed) -> Option<Vec3> {
    let uv = [q.at[0] / q.size[0], q.at[1] / q.size[1]];
    let solid = q.scene.parts.iter().any(|p| !p.indices.is_empty());
    let on_view = |c: Vec3| -> Option<f64> {
        let p = (c[2] > q.lens.near).then(|| q.lens.on_image(c))?;
        Some(((p[0] - uv[0]) * q.size[0]).hypot((p[1] - uv[1]) * q.size[1]))
    };
    // The face under the pointer: its corners are always worth trying.
    let ray = [q.lens.direction(uv)];
    let mut hit = [f64::INFINITY];
    let corners = if solid { cast(&q.scene, &q.lens, &ray, &mut hit) } else { None };

    let mut near: Vec<Candidate> = Vec::with_capacity(CANDIDATES + 4);
    // For a cloud alone, among the points under the pointer the one in front.
    let rank = |c: &Candidate| if !solid && c.distance <= CLOUD_RADIUS { (0.0, c.camera[2]) } else { (c.distance, c.camera[2]) };
    let better = |a: &Candidate, b: &Candidate| rank(a) < rank(b);
    let mut keep = |c: Candidate| {
        if near.len() == CANDIDATES && !better(&c, &near[CANDIDATES - 1]) {
            return;
        }
        // The corner of a cube is there once per face.
        let same = |o: &Candidate| (0..3).all(|k| (o.world[k] - c.world[k]).abs() <= 1e-9 * (1.0 + c.world[k].abs()));
        if near.iter().any(same) {
            return;
        }
        let at = near.partition_point(|o| better(o, &c));
        near.insert(at, c);
        near.truncate(CANDIDATES);
    };
    for part in &q.scene.parts {
        for m in part.instances.iter() {
            let local = q.lens.local(m);
            for p in part.positions.iter() {
                let camera = apply(&local, *p);
                let Some(distance) = on_view(camera) else { continue };
                if corners.is_none() && distance > SNAP_RADIUS {
                    continue;
                }
                keep(Candidate { distance, camera, world: world(m, *p) });
            }
        }
    }
    if let Some(corners) = corners {
        for (camera, world) in corners {
            if let Some(distance) = on_view(camera) {
                near.push(Candidate { distance, camera, world });
            }
        }
        near.sort_by(|a, b| a.distance.total_cmp(&b.distance));
    }
    if !solid {
        return near.first().map(|c| c.world);
    }
    let rays: Vec<Vec3> = near.iter().map(|c| [c.camera[0] / c.camera[2], c.camera[1] / c.camera[2], 1.0]).collect();
    let mut depths = vec![f64::INFINITY; rays.len()];
    cast(&q.scene, &q.lens, &rays, &mut depths);
    // The faces around a vertex are at its own depth.
    near.iter().zip(&depths).find(|(c, depth)| c.camera[2] <= **depth * (1.0 + 1e-4)).map(|(c, _)| c.world)
}

fn world(m: &Mat4, p: [f32; 3]) -> Vec3 {
    projekt_engine::geometry::transform_point(m, p).map(f64::from)
}

/// Follows rays from the lens to the first face each one meets: `depths` receives its depth.
/// Returns the corners, in the frame of the lens and in the scene, of the face met by the first ray.
fn cast(scene: &Scene, lens: &Lens, rays: &[Vec3], depths: &mut [f64]) -> Option<[(Vec3, Vec3); 3]> {
    let mut first = None;
    for part in &scene.parts {
        for m in part.instances.iter() {
            let local = lens.local(m);
            for t in part.indices.as_chunks::<3>().0 {
                let Some(corners) = corners_of(part, *t) else { continue };
                let [a, b, c] = corners.map(|p| apply(&local, p));
                if a[2] <= lens.near && b[2] <= lens.near && c[2] <= lens.near {
                    continue;
                }
                let (e1, e2) = (sub(b, a), sub(c, a));
                // The rays start at the origin of the frame: these two do not depend on them.
                let q = cross(a, e1);
                let along = -dot(e2, q);
                for (i, ray) in rays.iter().enumerate() {
                    let p = cross(*ray, e2);
                    let det = dot(e1, p);
                    if det == 0.0 {
                        continue;
                    }
                    let u = -dot(a, p) / det;
                    if !(-1e-9..=1.0 + 1e-9).contains(&u) {
                        continue;
                    }
                    let v = -dot(*ray, q) / det;
                    let depth = along / det;
                    if v >= -1e-9 && u + v <= 1.0 + 1e-9 && depth > lens.near && depth < depths[i] {
                        depths[i] = depth;
                        if i == 0 {
                            first = Some((corners, *m, [a, b, c]));
                        }
                    }
                }
            }
        }
    }
    first.map(|(corners, m, camera)| std::array::from_fn(|k| (camera[k], world(&m, corners[k]))))
}

fn corners_of(part: &Part, t: [u32; 3]) -> Option<[[f32; 3]; 3]> {
    let p = |i: u32| part.positions.get(i as usize).copied();
    Some([p(t[0])?, p(t[1])?, p(t[2])?])
}

// ---------------------------------------------------------------------------------------------
// Extent and edges

/// What is drawn of the model over the output: its lines, and points for a cloud.
#[derive(Debug, Default, PartialEq)]
pub struct Wire {
    pub segments: Vec<[[f32; 3]; 2]>,
    pub dots: Vec<[f32; 3]>,
}

/// Extent and lines of a scene.
#[derive(Debug, Clone)]
pub struct Analysis {
    /// Sphere around the model.
    pub center: Vec3,
    pub radius: f64,
    pub wire: Arc<Wire>,
}

/// Reads a whole scene; `None` when it has no point.
pub fn analyse(scene: Arc<Scene>) -> Option<Analysis> {
    let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    let mut wire = Wire::default();
    let clouds: usize = scene.parts.iter().filter(|p| !has_edges(p)).map(|p| p.positions.len() * p.instances.len()).sum();
    let step = clouds.div_ceil(MAX_DOTS).max(1);
    let mut seen = 0usize;
    for part in &scene.parts {
        let lines = has_edges(part).then(|| edges(&part.positions, &part.indices));
        for m in part.instances.iter() {
            for p in part.positions.iter() {
                let p = projekt_engine::geometry::transform_point(m, *p);
                if !p.iter().all(|v| v.is_finite()) {
                    continue;
                }
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
                if lines.is_none() {
                    if seen.is_multiple_of(step) {
                        wire.dots.push(p);
                    }
                    seen += 1;
                }
            }
            for s in lines.iter().flatten() {
                wire.segments.push(s.map(|p| projekt_engine::geometry::transform_point(m, p)));
            }
            keep_longest(&mut wire.segments, 4 * MAX_SEGMENTS);
        }
    }
    keep_longest(&mut wire.segments, 0);
    if low[0] > high[0] {
        return None;
    }
    let center = std::array::from_fn(|k| (f64::from(low[k]) + f64::from(high[k])) / 2.0);
    let half: Vec3 = std::array::from_fn(|k| (f64::from(high[k]) - f64::from(low[k])) / 2.0);
    Some(Analysis { center, radius: dot(half, half).sqrt().max(1e-6), wire: Arc::new(wire) })
}

fn has_edges(p: &Part) -> bool {
    !p.indices.is_empty() && p.indices.len() / 3 <= MAX_EDGE_TRIANGLES
}

/// Keeps the longest segments once there are more than `limit` (and more than are drawn).
fn keep_longest(segments: &mut Vec<[[f32; 3]; 2]>, limit: usize) {
    if segments.len() <= limit.max(MAX_SEGMENTS) {
        return;
    }
    let length = |s: &[[f32; 3]; 2]| (0..3).map(|k| (s[0][k] - s[1][k]).powi(2)).sum::<f32>();
    segments.select_nth_unstable_by(MAX_SEGMENTS, |a, b| length(b).total_cmp(&length(a)));
    segments.truncate(MAX_SEGMENTS);
}

/// The lines of a mesh: where two faces fold, and its borders. A mesh that is smooth nearly
/// everywhere (a sphere) gives all its edges, except those inside a flat face.
fn edges(positions: &[[f32; 3]], indices: &[u32]) -> Vec<[[f32; 3]; 2]> {
    // The faces of a mesh with sharp normals do not share their vertices: same place, same number.
    // Rounded: the same corner computed for two faces may differ by its last bits.
    let extent = positions.iter().flatten().filter(|v| v.is_finite()).fold(0.0f32, |m, v| m.max(v.abs()));
    let cell = f64::from(extent.max(f32::MIN_POSITIVE)) * 3.7e-6;
    let mut places: HashMap<[i64; 3], u32> = HashMap::with_capacity(positions.len());
    let ids: Vec<u32> = positions.iter().enumerate().map(|(i, p)| *places.entry(p.map(|v| (f64::from(v) / cell).round() as i64)).or_insert(i as u32)).collect();
    struct Edge {
        normal: [f32; 3],
        faces: u32,
        /// Smallest cosine between the first face and another.
        fold: f32,
    }
    let mut found: HashMap<(u32, u32), Edge> = HashMap::with_capacity(indices.len() / 2);
    for t in indices.as_chunks::<3>().0 {
        let Some(corners) = t.iter().map(|i| ids.get(*i as usize).copied()).collect::<Option<Vec<u32>>>() else { continue };
        let [a, b, c] = [corners[0], corners[1], corners[2]];
        if a == b || b == c || c == a {
            continue;
        }
        let p = |i: u32| positions[i as usize].map(f64::from);
        let n = cross(sub(p(b), p(a)), sub(p(c), p(a)));
        let length = dot(n, n).sqrt();
        if length.is_nan() || length <= 0.0 {
            continue;
        }
        let normal = n.map(|v| (v / length) as f32);
        for (i, j) in [(a, b), (b, c), (c, a)] {
            let e = found.entry((i.min(j), i.max(j))).or_insert(Edge { normal, faces: 0, fold: 1.0 });
            e.faces += 1;
            e.fold = e.fold.min((0..3).map(|k| e.normal[k] * normal[k]).sum());
        }
    }
    let line = |((a, b), _): (&(u32, u32), &Edge)| [positions[*a as usize], positions[*b as usize]];
    let marked = |e: &Edge| e.faces == 1 || e.fold < CREASE;
    let bent = |e: &Edge| e.faces == 1 || e.fold < 0.9999;
    let (lines, all) = (found.values().filter(|e| marked(e)).count(), found.values().filter(|e| bent(e)).count());
    if lines * 20 < all {
        found.iter().filter(|(_, e)| bent(e)).map(line).collect()
    } else {
        found.iter().filter(|(_, e)| marked(e)).map(line).collect()
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use projekt_engine::geometry::{cube, trs_matrix};
    use projekt_engine::geometry::{Instance, Vertex};
    use projekt_graph::projector_solve::project;

    fn capture(geometries: Vec<Geometry>) -> Arc<Scene> {
        Capture::default().follow(geometries.into_iter().map(Rc::new).collect()).expect("small enough for one frame")
    }

    fn camera() -> CameraSettings {
        CameraSettings { azimuth: 30.0, elevation: 20.0, distance: 5.0, fov: 40.0, roll: 7.0, shift_x: 0.1, shift_y: -0.2, target_x: 0.3, ..Default::default() }
    }

    fn pointed(scene: &Arc<Scene>, lens: Lens, at: [f64; 2]) -> Pointed {
        Pointed { scene: scene.clone(), lens, size: [800.0, 450.0], at }
    }

    #[test]
    fn the_lens_is_the_projection_of_the_render() {
        let (s, aspect) = (camera(), 16.0 / 9.0);
        let lens = Lens::new(&s, aspect);
        for p in [[0.0, 0.0, 0.0], [0.5, -0.5, 0.5], [-1.0, 0.7, 0.2]] {
            let (a, b) = (lens.image(p).unwrap(), project(&s, aspect, p).unwrap());
            assert!((a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12, "{a:?} {b:?}");
            // The matrix gives the same place, and the depth from 0 to 1.
            let m = lens.matrix(0.1, 100.0);
            let q = [p[0] as f32, p[1] as f32, p[2] as f32, 1.0];
            let v: [f32; 4] = std::array::from_fn(|r| (0..4).map(|k| m[k][r] * q[k]).sum());
            assert!((f64::from(0.5 + 0.5 * v[0] / v[3]) - a[0]).abs() < 1e-5 && (f64::from(0.5 - 0.5 * v[1] / v[3]) - a[1]).abs() < 1e-5);
            assert!((0.0..1.0).contains(&(v[2] / v[3])));
            // The way back: a point on the ray falls on the same place.
            let d = lens.direction(a);
            let c = lens.camera(p);
            assert!((d[0] * c[2] - c[0]).abs() < 1e-9 && (d[1] * c[2] - c[1]).abs() < 1e-9);
        }
        assert!(lens.image(lens.eye.map(|v| v * 2.0)).is_none(), "behind the lens");
        // A lens placed in a bigger scene sees the same image.
        let big = lens.placed([10.0, 0.0, -4.0], 50.0);
        let (a, b) = (lens.image([0.5, 0.5, 0.5]).unwrap(), big.image([35.0, 25.0, 21.0]).unwrap());
        assert!((a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    }

    #[test]
    fn a_segment_is_cut_at_the_lens_and_at_the_edges_of_the_image() {
        let lens = Lens::new(&CameraSettings { azimuth: 0.0, elevation: 0.0, distance: 2.0, ..Default::default() }, 1.0);
        let whole = lens.segment([-0.1, 0.0, 0.0], [0.1, 0.0, 0.0]).unwrap();
        assert!((whole[0][1] - 0.5).abs() < 1e-9 && whole[0][0] < 0.5 && whole[1][0] > 0.5);
        // From the middle of the image to a point behind the lens, slightly on the right.
        let cut = lens.segment([0.0; 3], [0.5, 0.0, 9.0]).unwrap();
        assert!((cut[0][0] - 0.5).abs() < 1e-9 && (cut[1][0] - 1.0).abs() < 1e-9, "{cut:?}");
        assert!(lens.segment([0.0, 0.0, 3.0], [0.0, 1.0, 5.0]).is_none(), "entirely behind");
        assert!(lens.segment([50.0, 0.0, 0.0], [50.0, 1.0, 0.0]).is_none(), "beside the image");
    }

    #[test]
    fn a_click_takes_the_nearest_visible_corner_of_the_cube() {
        let scene = capture(vec![Geometry::from_mesh(cube([1.0; 3], 1))]);
        let lens = Lens::new(&CameraSettings { azimuth: 0.0, elevation: 0.0, distance: 4.0, ..Default::default() }, 16.0 / 9.0);
        let on_view = |p: Vec3| lens.image(p).map(|[u, v]| [u * 800.0, v * 450.0]).unwrap();
        // The back corner is drawn nearer to the pointer, but the front face hides it.
        let (front, back) = (on_view([0.5, 0.5, 0.5]), on_view([0.5, 0.5, -0.5]));
        assert!(back[0] < front[0] && back[1] > front[1]);
        assert_eq!(pick(pointed(&scene, lens, back)), Some([0.5, 0.5, 0.5]));
        // From the middle of the face, however far the corner.
        let middle = [on_view([0.1, -0.1, 0.5])[0], on_view([0.1, -0.1, 0.5])[1]];
        assert_eq!(pick(pointed(&scene, lens, middle)), Some([0.5, -0.5, 0.5]));
        // Just beside the model, then far from it.
        assert_eq!(pick(pointed(&scene, lens, [front[0] + 20.0, front[1] - 20.0])), Some([0.5, 0.5, 0.5]));
        assert_eq!(pick(pointed(&scene, lens, [5.0, 5.0])), None);
    }

    #[test]
    fn a_copy_of_the_model_gives_its_own_corners() {
        let copies: Vec<Instance> =
            [[-2.0, 0.0, 0.0], [2.0, 1.0, 0.0]].iter().map(|p| Instance { matrix: trs_matrix(*p, [0.0, 90.0, 0.0], [2.0, 1.0, 1.0]), ..Instance::identity() }).collect();
        let scene = capture(vec![Geometry::with_instances(Rc::new(cube([1.0; 3], 1)), copies)]);
        let lens = Lens::new(&CameraSettings { azimuth: 0.0, elevation: 0.0, distance: 9.0, ..Default::default() }, 16.0 / 9.0);
        let wanted = [2.5, 1.5, 1.0];
        let [u, v] = lens.image(wanted).unwrap();
        let got = pick(pointed(&scene, lens, [u * 800.0 - 3.0, v * 450.0 + 3.0])).unwrap();
        assert!((0..3).all(|k| (got[k] - wanted[k]).abs() < 1e-5), "{got:?}");
    }

    #[test]
    fn in_a_cloud_the_point_in_front_is_taken() {
        let points = [[0.0, 0.0, -3.0], [0.01, 0.0, 1.0], [1.0, 0.0, 0.0]].map(|position| Vertex { position, ..Default::default() });
        let scene = capture(vec![Geometry::from_mesh(Mesh::points(points.to_vec(), None))]);
        let lens = Lens::new(&CameraSettings { azimuth: 0.0, elevation: 0.0, distance: 4.0, ..Default::default() }, 16.0 / 9.0);
        let got = pick(pointed(&scene, lens, [400.0, 225.0])).unwrap();
        assert!((got[2] - 1.0).abs() < 1e-6, "{got:?}");
        let analysis = analyse(scene).unwrap();
        assert_eq!((analysis.wire.dots.len(), analysis.wire.segments.len()), (3, 0));
    }

    #[test]
    fn the_wireframe_of_a_cube_is_its_twelve_edges() {
        for divisions in [1, 6] {
            let a = analyse(capture(vec![Geometry::from_mesh(cube([2.0, 4.0, 6.0], divisions))])).unwrap();
            assert_eq!(a.wire.segments.len() as u32, 12 * divisions, "no diagonal, no line inside a face");
            assert!((a.radius - 14.0f64.sqrt()).abs() < 1e-6 && a.center.iter().all(|v| v.abs() < 1e-6));
        }
        // Smooth everywhere: its edges, bounded.
        let sphere = analyse(capture(vec![Geometry::from_mesh(projekt_engine::geometry::sphere(1.0, 24, 12))])).unwrap();
        assert!(sphere.wire.segments.len() > 200 && sphere.wire.segments.len() <= MAX_SEGMENTS);
        assert!(analyse(Arc::new(Scene::default())).is_none());
    }

    #[test]
    fn a_heavy_model_is_copied_over_several_frames_and_searched_off_the_interface() {
        // 1.6 million points, 3 million triangles.
        let g = Rc::new(Geometry::from_mesh(cube([1.0; 3], 510)));
        let mut c = Capture::default();
        let mut frames = 1;
        while c.follow(vec![g.clone()]).is_none() {
            assert!(c.scene().is_none());
            frames += 1;
            assert!(frames < 100);
        }
        assert!(frames > 3, "{frames} frames");
        // Nothing to do while the model is the same; a move copies the matrices only.
        assert!(c.follow(vec![g.clone()]).is_none());
        let moved = Instance { matrix: trs_matrix([1.0, 0.0, 0.0], [0.0; 3], [1.0; 3]), ..Instance::identity() };
        let scene = c.follow(vec![Rc::new(g.with_other_instances(vec![moved]))]).expect("the points are already there");
        assert_eq!(scene.parts[0].positions.len(), g.vertex_count());

        let lens = Lens::new(&CameraSettings { azimuth: 0.0, elevation: 0.0, distance: 4.0, ..Default::default() }, 16.0 / 9.0);
        let mut worker = Latest::new(pick);
        let asked = std::time::Instant::now();
        let [u, v] = lens.image([1.0, 0.0, 0.5]).unwrap();
        worker.ask(pointed(&scene, lens, [u * 800.0, v * 450.0]));
        assert!(asked.elapsed().as_millis() < 50, "asking does not wait");
        assert!(worker.is_busy());
        let mut found = None;
        while worker.is_busy() {
            found = worker.poll();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(found.flatten().is_some());
    }

    #[test]
    fn only_the_last_question_waits_when_asked_so() {
        let mut w: Latest<u32, u32> = Latest::new(|q| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            q
        });
        w.ask_only(1);
        w.ask_only(2);
        w.ask_only(3);
        let mut answers = Vec::new();
        while w.is_busy() {
            answers.extend(w.poll());
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(answers, [1, 3]);
    }
}
