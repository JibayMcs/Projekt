//! The measured correspondence, and what is computed from it.

use super::{PatternSettings, Refusal};

/// What was read at a camera pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum PixelState {
    /// The projector does not light it, or too little.
    Unlit,
    /// Too bright to be read.
    Saturated,
    /// Its bits, or its neighbours, contradict its position.
    Incoherent,
    /// Reliable, to the nearest cell.
    Raw,
    /// Reliable, interpolated between cells.
    Interpolated,
}

impl PixelState {
    pub fn is_reliable(self) -> bool {
        matches!(self, Self::Raw | Self::Interpolated)
    }
}

/// Quality of a [`CameraMap`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapStats {
    /// Camera pixels with a position, and those interpolated between cells.
    pub reliable: usize,
    pub interpolated: usize,
    /// Reliable pixels over the image.
    pub image_coverage: f64,
    /// Reliable pixels over those the projector lights (saturated ones included).
    pub lit_coverage: f64,
    /// Projector cells seen by a reliable pixel, over all the cells.
    pub projector_coverage: f64,
    /// Estimated error of the positions (root mean square), in projector pixels.
    pub estimated_error: f64,
    /// Measured move of the camera between the start and the end, in camera pixels.
    pub motion: f64,
}

/// For each camera pixel, the projector pixel that lights it.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraMap {
    pub width: usize,
    pub height: usize,
    /// Size of the projector image.
    pub projector: [u32; 2],
    /// Side of a cell, in projector pixels.
    pub cell: u32,
    pub stats: MapStats,
    states: Vec<PixelState>,
    /// Position of the centre of each pixel. Not a number if not reliable.
    positions: Vec<[f32; 2]>,
}

/// For each projector cell, the place of the camera image where it is seen.
#[derive(Debug, Clone, PartialEq)]
pub struct ProjectorMap {
    pub columns: usize,
    pub rows: usize,
    /// Side of a cell, in projector pixels.
    pub cell: u32,
    /// Position of the centre of each cell. Not a number if not seen.
    positions: Vec<[f32; 2]>,
}

/// A homography from the camera to the projector, for a flat region.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionHomography {
    pub matrix: [[f64; 3]; 3],
    /// Part of the measured pixels of the region that follow it.
    pub inliers: f64,
    /// Part of the region that was measured.
    pub coverage: f64,
    /// Root mean square distance to the pixels that follow it, in projector pixels.
    pub error: f64,
}

impl RegionHomography {
    /// Projector position of a camera position, `None` beyond the horizon of the plane.
    pub fn apply(&self, point: [f64; 2]) -> Option<[f64; 2]> {
        apply(&self.matrix, point)
    }
}

/// Sums over a window, exact in integers. In half projector pixels for `u` and `v`.
#[derive(Clone, Copy, Default)]
struct Sums([i64; 14]);

impl Sums {
    fn of(x: i64, y: i64, u: i64, v: i64) -> Self {
        Self([1, x, y, x * x, x * y, y * y, u, x * u, y * u, u * u, v, x * v, y * v, v * v])
    }

    fn add(&mut self, other: &Self) {
        self.0.iter_mut().zip(other.0).for_each(|(a, b)| *a += b);
    }

    fn remove(&mut self, other: &Self) {
        self.0.iter_mut().zip(other.0).for_each(|(a, b)| *a -= b);
    }

    /// Plane through the positions of the window: its values at (x, y), the variances around it, and the
    /// determinant of its slopes.
    fn plane_at(&self, x: i64, y: i64) -> Option<([f64; 2], [f64; 2], f64)> {
        let s = &self.0;
        let n = s[0];
        // Around the pixel, still in integers.
        let (cx, cy) = (s[1] - n * x, s[2] - n * y);
        let xx = s[3] - 2 * x * s[1] + n * x * x;
        let xy = s[4] - x * s[2] - y * s[1] + n * x * y;
        let yy = s[5] - 2 * y * s[2] + n * y * y;
        let nf = n as f64;
        let (mx, my) = (cx as f64 / nf, cy as f64 / nf);
        let (vxx, vxy, vyy) = (xx as f64 / nf - mx * mx, xy as f64 / nf - mx * my, yy as f64 / nf - my * my);
        let determinant = vxx * vyy - vxy * vxy;
        if determinant < 0.05 * (vxx + vyy).powi(2) {
            return None;
        }
        let fit = |k: usize| {
            let mean = s[k] as f64 / nf;
            let xu = (s[k + 1] - x * s[k]) as f64 / nf - mx * mean;
            let yu = (s[k + 2] - y * s[k]) as f64 / nf - my * mean;
            let variance = s[k + 3] as f64 / nf - mean * mean;
            let a = (xu * vyy - yu * vxy) / determinant;
            let b = (yu * vxx - xu * vxy) / determinant;
            (mean - a * mx - b * my, (variance - a * xu - b * yu).max(0.0), [a, b])
        };
        let (u, v) = (fit(6), fit(10));
        Some(([u.0, v.0], [u.1, v.1], u.2[0] * v.2[1] - u.2[1] * v.2[0]))
    }
}

impl CameraMap {
    /// Largest part of the pixels whose neighbourhood may contradict them.
    const MAX_CONTRADICTED: f64 = 0.25;

    /// Removes the readings that their neighbours contradict, then interpolates between cells. `positions` are in half
    /// cells, for the pixels in state [`PixelState::Raw`].
    pub(super) fn build(
        settings: &PatternSettings,
        size: [usize; 2],
        mut states: Vec<PixelState>,
        positions: [Vec<i32>; 2],
        motion: f64,
    ) -> Result<Self, Refusal> {
        let [width, height] = size;
        remove_isolated(size, &mut states, &positions);

        // Size of a cell in the camera image, to choose the window.
        let [columns, rows] = settings.cells().map(|n| n as usize);
        let mut seen = vec![false; columns * rows];
        for (i, _) in states.iter().enumerate().filter(|(_, s)| s.is_reliable()) {
            let cell = |p: &[i32], n: usize| (p[i] as usize / 2).min(n - 1);
            seen[cell(&positions[1], rows) * columns + cell(&positions[0], columns)] = true;
        }
        let cells_seen = seen.iter().filter(|s| **s).count();
        drop(seen);
        let reliable = states.iter().filter(|s| s.is_reliable()).count();
        let cell_size = (reliable as f64 / cells_seen.max(1) as f64).sqrt();
        let radius = ((1.75 * cell_size).ceil() as usize).clamp(2, 24);

        let cell = f64::from(settings.cell());
        let half = settings.cell() as i64;
        let mut fitted = vec![[f32::NAN; 2]; width * height];
        // A camera shaken for a moment misplaces the edges of the images shown meanwhile, which folds
        // the map over itself: it looks rough, or mirrored. A surface is never seen mirrored.
        #[derive(Clone, Copy, PartialEq)]
        enum Side {
            Unknown,
            Front,
            Back,
            Rough,
        }
        let mut sides = vec![Side::Unknown; width * height];
        let flat_slopes = 0.1 * (2.0 * cell / cell_size).powi(2);
        let at = |x: usize, y: usize| {
            let i = y * width + x;
            Sums::of(x as i64, y as i64, i64::from(positions[0][i]) * half, i64::from(positions[1][i]) * half)
        };
        // Sums of the window over each column, updated from one row to the next.
        let mut sums = vec![Sums::default(); width];
        for y in 0..height + radius {
            if y < height {
                for x in (0..width).filter(|x| states[y * width + x].is_reliable()) {
                    sums[x].add(&at(x, y));
                }
            }
            if y > 2 * radius {
                let old = y - 2 * radius - 1;
                for x in (0..width).filter(|x| states[old * width + x].is_reliable()) {
                    sums[x].remove(&at(x, old));
                }
            }
            let Some(row) = y.checked_sub(radius) else { continue };
            let mut window = Sums::default();
            sums[..radius.min(width)].iter().for_each(|s| window.add(s));
            for x in 0..width {
                if x + radius < width {
                    window.add(&sums[x + radius]);
                }
                if x > radius {
                    window.remove(&sums[x - radius - 1]);
                }
                let i = row * width + x;
                if !states[i].is_reliable() {
                    continue;
                }
                let own = [0, 1].map(|k| f64::from(positions[k][i]) * cell / 2.0);
                let area = ((2 * radius + 1) * (2 * radius + 1)) as f64;
                let plane = if window.0[0] as f64 >= 0.4 * area { window.plane_at(x as i64, row as i64) } else { None };
                fitted[i] = own.map(|p| p as f32);
                let Some((place, variances, slopes)) = plane else { continue };
                let place = place.map(|p| p / 2.0);
                let spread = variances.map(|v| v.sqrt() / 2.0);
                // The readings of a plane are spread evenly over a cell around it: 0.29 cells. The
                // fold between two walls spreads them a little more, and keeps the raw reading.
                if spread.iter().any(|s| *s > (0.6 * cell).max(0.6)) {
                    sides[i] = Side::Rough;
                    continue;
                }
                if slopes.abs() > flat_slopes {
                    sides[i] = if slopes > 0.0 { Side::Front } else { Side::Back };
                }
                if (0..2).all(|k| spread[k] <= (0.34 * cell).max(0.3) && (place[k] - own[k]).abs() <= 0.75 * cell) {
                    fitted[i] = place.map(|p| p as f32);
                    states[i] = PixelState::Interpolated;
                }
            }
        }
        let count = |side: Side| sides.iter().filter(|s| **s == side).count();
        // The whole map is mirrored if the camera image is.
        let (front, back, rough) = (count(Side::Front), count(Side::Back), count(Side::Rough));
        let wrong = if front >= back { Side::Back } else { Side::Front };
        let contradicted = rough + front.min(back);
        if contradicted as f64 > Self::MAX_CONTRADICTED * reliable as f64 {
            return Err(Refusal::Incoherent);
        }
        for (i, _) in sides.iter().enumerate().filter(|(_, s)| **s == Side::Rough || **s == wrong) {
            states[i] = PixelState::Incoherent;
            fitted[i] = [f32::NAN; 2];
        }
        drop(sides);

        let reliable = states.iter().filter(|s| s.is_reliable()).count();
        let interpolated = states.iter().filter(|s| **s == PixelState::Interpolated).count();
        // Error of a reading: evenly spread over a cell, on both axes. A plane averages the cells of
        // its window.
        let raw = cell * cell / 6.0;
        let averaged = raw / ((2 * radius + 1) as f64 / cell_size).max(1.0).powi(2);
        let squares = interpolated as f64 * averaged + (reliable - interpolated) as f64 * raw;
        let lit = states.iter().filter(|s| **s != PixelState::Unlit).count();
        let stats = MapStats {
            reliable,
            interpolated,
            image_coverage: reliable as f64 / (width * height) as f64,
            lit_coverage: reliable as f64 / lit.max(1) as f64,
            projector_coverage: cells_seen as f64 / (columns * rows) as f64,
            estimated_error: (squares / reliable.max(1) as f64).sqrt(),
            motion,
        };
        Ok(Self {
            width,
            height,
            projector: [settings.width, settings.height],
            cell: settings.cell(),
            stats,
            states,
            positions: fitted,
        })
    }

    /// Rebuilds a map saved earlier, `None` if its parts do not go together. `positions` are only
    /// read for the reliable pixels.
    pub fn from_parts(
        size: [usize; 2],
        projector: [u32; 2],
        cell: u32,
        stats: MapStats,
        states: Vec<PixelState>,
        mut positions: Vec<[f32; 2]>,
    ) -> Option<Self> {
        let [width, height] = size;
        let valid = size.iter().all(|s| (1..=super::MAX_CAMERA_SIDE).contains(s))
            && projector.iter().all(|s| (1..=super::MAX_PROJECTOR_SIDE).contains(s))
            && (1..=super::MAX_PROJECTOR_SIDE).contains(&cell)
            && states.len() == width * height
            && positions.len() == states.len();
        if !valid {
            return None;
        }
        for (state, position) in states.iter().zip(&mut positions) {
            if !state.is_reliable() {
                *position = [f32::NAN; 2];
            } else if (0..2).any(|k| !(-(cell as f32)..=(projector[k] + cell) as f32).contains(&position[k])) {
                return None;
            }
        }
        Some(Self { width, height, projector, cell, stats, states, positions })
    }

    #[cfg(test)]
    pub(super) fn positions_mut(&mut self) -> &mut [[f32; 2]] {
        &mut self.positions
    }

    /// What was read at a pixel ([`PixelState::Unlit`] outside the image).
    pub fn state(&self, x: usize, y: usize) -> PixelState {
        if x < self.width && y < self.height { self.states[y * self.width + x] } else { PixelState::Unlit }
    }

    /// Projector position of the centre of a camera pixel, if reliable.
    pub fn get(&self, x: usize, y: usize) -> Option<[f32; 2]> {
        self.state(x, y).is_reliable().then(|| self.positions[y * self.width + x])
    }

    /// Projector position of a camera position, from the pixels measured right around it.
    pub fn locate(&self, point: [f64; 2]) -> Result<[f64; 2], Refusal> {
        const REACH: i64 = 2;
        if point.iter().any(|c| !c.is_finite()) {
            return Err(Refusal::InvalidRegion);
        }
        // The last edge of the image belongs to its last pixel.
        let size = [self.width, self.height];
        if (0..2).any(|k| point[k] < 0.0 || point[k] > size[k] as f64) {
            return Err(Refusal::NotMeasured);
        }
        let pixel = [0, 1].map(|k| (point[k] as i64).min(size[k] as i64 - 1));
        let mut near = Vec::new();
        for y in pixel[1] - REACH..=pixel[1] + REACH {
            for x in pixel[0] - REACH..=pixel[0] + REACH {
                if let (Ok(ux), Ok(uy)) = (usize::try_from(x), usize::try_from(y))
                    && let Some(p) = self.get(ux, uy)
                {
                    let offset = [x as f64 + 0.5 - point[0], y as f64 + 0.5 - point[1]];
                    near.push((offset, p.map(f64::from)));
                }
            }
        }
        let distance = |o: &[f64; 2]| o[0].hypot(o[1]);
        let nearest = near.iter().min_by(|a, b| distance(&a.0).total_cmp(&distance(&b.0))).copied().ok_or(Refusal::NotMeasured)?;
        if distance(&nearest.0) > 1.5 {
            return Err(Refusal::NotMeasured);
        }
        // Not across a jump between two surfaces.
        let same = |a: &[f64; 2]| {
            let steps = 4.0 * f64::from(self.cell);
            (a[0] - nearest.1[0]).abs() <= steps && (a[1] - nearest.1[1]).abs() <= steps
        };
        near.retain(|(_, p)| same(p));
        if near.len() < 5 {
            return Err(Refusal::NotMeasured);
        }
        let mut result = nearest.1;
        for (k, value) in result.iter_mut().enumerate() {
            let mut matrix = vec![[0.0; 4]; 3];
            for (offset, p) in &near {
                let terms = [1.0, offset[0], offset[1], p[k]];
                for r in 0..3 {
                    for c in 0..4 {
                        matrix[r][c] += terms[r] * terms[c];
                    }
                }
            }
            if let Some(plane) = solve_linear(&mut matrix) {
                *value = plane[0];
            }
        }
        self.in_projector(result)
    }

    /// Refuses a position outside the projector image; rounds one just past its edge.
    fn in_projector(&self, p: [f64; 2]) -> Result<[f64; 2], Refusal> {
        let margin = f64::from(self.cell).max(2.0);
        let mut result = p;
        for k in 0..2 {
            let size = f64::from(self.projector[k]);
            if !(-margin..=size + margin).contains(&p[k]) {
                return Err(Refusal::OutsideProjector);
            }
            result[k] = p[k].clamp(0.0, size);
        }
        Ok(result)
    }

    /// Projector positions of the corners of a polygon drawn on the camera image.
    ///
    /// A corner that falls on a place not measured (dark window, reflection) is deduced from the
    /// plane of the polygon, if enough of it was measured close to that corner.
    pub fn locate_polygon(&self, polygon: &[[f64; 2]]) -> Result<Vec<[f64; 2]>, Refusal> {
        let diagonal = check_region(polygon)?;
        let corners: Vec<_> = polygon.iter().map(|p| self.locate(*p)).collect();
        if corners.iter().all(Result::is_ok) {
            return corners.into_iter().collect();
        }
        let plane = self.homography(polygon)?;
        let located = polygon.iter().zip(corners).map(|(point, corner)| {
            if let Ok(corner) = corner {
                return Ok(corner);
            }
            if !self.is_measured_near(*point, 0.15 * diagonal) {
                return Err(Refusal::NotMeasured);
            }
            self.in_projector(plane.apply(*point).ok_or(Refusal::NotMeasured)?)
        });
        located.collect()
    }

    fn is_measured_near(&self, point: [f64; 2], reach: f64) -> bool {
        let range = |k: usize, size: usize| {
            let from = (point[k] - reach).floor().max(0.0) as usize;
            from..((point[k] + reach).ceil().max(0.0) as usize).min(size)
        };
        range(1, self.height).any(|y| {
            range(0, self.width).any(|x| {
                (x as f64 + 0.5 - point[0]).hypot(y as f64 + 0.5 - point[1]) <= reach && self.states[y * self.width + x].is_reliable()
            })
        })
    }

    /// Homography of a flat region of the camera image (a polygon), despite wrong pixels in it.
    pub fn homography(&self, region: &[[f64; 2]]) -> Result<RegionHomography, Refusal> {
        /// Pixels used at most.
        const SAMPLES: f64 = 4000.0;
        const DRAWS: usize = 400;
        const MIN_COVERAGE: f64 = 0.2;
        const MIN_INLIERS: f64 = 0.7;
        check_region(region)?;
        let bounds = |k: usize, size: usize| {
            let low = region.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min).max(0.0) as usize;
            let high = region.iter().map(|p| p[k]).fold(f64::NEG_INFINITY, f64::max).max(0.0).ceil() as usize;
            low.min(size)..high.min(size)
        };
        let area = polygon_area(region).abs();
        let stride = (area / SAMPLES).sqrt().ceil().max(1.0) as usize;
        let mut pairs = Vec::new();
        for y in bounds(1, self.height).step_by(stride) {
            for x in bounds(0, self.width).step_by(stride) {
                let point = [x as f64 + 0.5, y as f64 + 0.5];
                if let Some(p) = self.get(x, y)
                    && contains(region, point)
                {
                    pairs.push((point, p.map(f64::from)));
                }
            }
        }
        // Over the area of the region, part of which may be outside the image.
        let coverage = (pairs.len() as f64 * (stride * stride) as f64 / area).min(1.0);
        if pairs.len() < 20 || coverage < MIN_COVERAGE {
            return Err(Refusal::NotMeasured);
        }

        let limit = (0.75 * f64::from(self.cell)).max(1.5);
        let error = |m: &[[f64; 3]; 3], pair: &([f64; 2], [f64; 2])| {
            apply(m, pair.0).map_or(f64::INFINITY, |p| (p[0] - pair.1[0]).hypot(p[1] - pair.1[1]))
        };
        let mut random = 0x9e37_79b9_7f4a_7c15u64;
        let mut draw = || {
            random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            pairs[(random >> 33) as usize % pairs.len()]
        };
        let mut best: Option<([[f64; 3]; 3], usize)> = None;
        for _ in 0..DRAWS {
            let four = [draw(), draw(), draw(), draw()];
            let Some(matrix) = fit_homography(&four) else { continue };
            let inliers = pairs.iter().filter(|p| error(&matrix, p) <= limit).count();
            if best.is_none_or(|b| inliers > b.1) {
                best = Some((matrix, inliers));
            }
        }
        let (mut matrix, _) = best.ok_or(Refusal::NotFlat)?;
        let mut inliers = Vec::new();
        for _ in 0..5 {
            inliers = pairs.iter().filter(|p| error(&matrix, p) <= limit).copied().collect();
            matrix = fit_homography(&inliers).ok_or(Refusal::NotFlat)?;
        }
        let part = inliers.len() as f64 / pairs.len() as f64;
        if part < MIN_INLIERS {
            return Err(Refusal::NotFlat);
        }
        let squares: f64 = inliers.iter().map(|p| error(&matrix, p).powi(2)).sum();
        Ok(RegionHomography { matrix, inliers: part, coverage, error: (squares / inliers.len() as f64).sqrt() })
    }

    /// The map from the projector to the camera.
    pub fn inverse(&self) -> ProjectorMap {
        let cell = f64::from(self.cell);
        let [columns, rows] = self.projector.map(|s| s.div_ceil(self.cell) as usize);
        // Means of the camera position and of the projector position of the pixels of each cell.
        let mut sums = vec![[0.0f32; 4]; columns * rows];
        let mut counts = vec![0u32; columns * rows];
        for y in 0..self.height {
            for x in 0..self.width {
                let Some(p) = self.get(x, y) else { continue };
                let at = |k: usize, n: usize| ((f64::from(p[k]) / cell).max(0.0) as usize).min(n - 1);
                let i = at(1, rows) * columns + at(0, columns);
                counts[i] += 1;
                let values = [x as f32 + 0.5, y as f32 + 0.5, p[0], p[1]];
                // Running mean: more accurate than a sum in single precision.
                sums[i].iter_mut().zip(values).for_each(|(m, v)| *m += (v - *m) / counts[i] as f32);
            }
        }
        let mean = |i: usize, j: usize| (counts[j * columns + i] > 0).then(|| sums[j * columns + i].map(f64::from));
        let mut positions = vec![[f32::NAN; 2]; columns * rows];
        for j in 0..rows {
            for i in 0..columns {
                let Some(m) = mean(i, j) else { continue };
                let mut place = [m[0], m[1]];
                // From the mean of the pixels to the centre of the cell, along its neighbours.
                let step = |a: Option<[f64; 4]>, b: Option<[f64; 4]>| {
                    let (a, b) = (a.unwrap_or(m), b.unwrap_or(m));
                    [0, 1, 2, 3].map(|k| b[k] - a[k])
                };
                let across = step(i.checked_sub(1).and_then(|i| mean(i, j)), if i + 1 < columns { mean(i + 1, j) } else { None });
                let down = step(j.checked_sub(1).and_then(|j| mean(i, j)), if j + 1 < rows { mean(i, j + 1) } else { None });
                let missing = [(i as f64 + 0.5) * cell - m[2], (j as f64 + 0.5) * cell - m[3]];
                let determinant = across[2] * down[3] - across[3] * down[2];
                if determinant > 0.25 * cell * cell {
                    let s = (missing[0] * down[3] - missing[1] * down[2]) / determinant;
                    let t = (missing[1] * across[2] - missing[0] * across[3]) / determinant;
                    if s.abs() <= 1.0 && t.abs() <= 1.0 {
                        place = [0, 1].map(|k| place[k] + s * across[k] + t * down[k]);
                    }
                }
                positions[j * columns + i] = place.map(|p| p as f32);
            }
        }
        ProjectorMap { columns, rows, cell: self.cell, positions }
    }
}

impl ProjectorMap {
    /// Camera position of the centre of a cell, if the camera sees it.
    pub fn get(&self, column: usize, row: usize) -> Option<[f32; 2]> {
        if column >= self.columns || row >= self.rows {
            return None;
        }
        Some(self.positions[row * self.columns + column]).filter(|p| p[0].is_finite())
    }

    /// Camera position of a projector position, if the camera sees its cell. Interpolated when the
    /// cells around are seen too.
    pub fn locate(&self, point: [f64; 2]) -> Option<[f64; 2]> {
        let size = [self.columns, self.rows];
        let cell = point.map(|c| c / f64::from(self.cell));
        if (0..2).any(|k| !(0.0..=size[k] as f64).contains(&cell[k])) {
            return None;
        }
        let own = [0, 1].map(|k| (cell[k] as usize).min(size[k] - 1));
        let nearest = self.get(own[0], own[1])?.map(f64::from);
        let from = [0, 1].map(|k| (cell[k] - 0.5).clamp(0.0, size[k] as f64 - 1.0));
        let low = from.map(|c| c as usize);
        let part = [from[0].fract(), from[1].fract()];
        let mut result = [0.0; 2];
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let weight = if dx == 1 { part[0] } else { 1.0 - part[0] } * if dy == 1 { part[1] } else { 1.0 - part[1] };
            if weight == 0.0 {
                continue;
            }
            let Some(p) = self.get(low[0] + dx, low[1] + dy) else { return Some(nearest) };
            result = [0, 1].map(|k| result[k] + weight * f64::from(p[k]));
        }
        Some(result)
    }
}

/// Refuses the readings that fewer than three neighbours confirm.
fn remove_isolated(size: [usize; 2], states: &mut [PixelState], positions: &[Vec<i32>; 2]) {
    /// Largest difference between neighbours, in half cells.
    const NEAR: i32 = 6;
    let [width, height] = size;
    let mut isolated = Vec::new();
    for y in 0..height {
        for x in 0..width {
            let i = y * width + x;
            if states[i] != PixelState::Raw {
                continue;
            }
            let mut confirmed = 0;
            for ny in y.saturating_sub(1)..(y + 2).min(height) {
                for nx in x.saturating_sub(1)..(x + 2).min(width) {
                    let n = ny * width + nx;
                    let close = positions.iter().all(|p| (p[n] - p[i]).abs() <= NEAR);
                    confirmed += usize::from(n != i && states[n] == PixelState::Raw && close);
                }
            }
            if confirmed < 3 {
                isolated.push(i as u32);
            }
        }
    }
    for i in isolated {
        states[i as usize] = PixelState::Incoherent;
    }
}

fn apply(m: &[[f64; 3]; 3], [x, y]: [f64; 2]) -> Option<[f64; 2]> {
    let [u, v, w] = [0, 1, 2].map(|r| m[r][0] * x + m[r][1] * y + m[r][2]);
    (w > 1e-9).then(|| [u / w, v / w])
}

/// Diagonal of the bounding box of a region, if it is usable.
fn check_region(region: &[[f64; 2]]) -> Result<f64, Refusal> {
    let finite = region.iter().flatten().all(|c| c.is_finite() && c.abs() < 1e6);
    if region.len() < 3 || !finite || polygon_area(region).abs() < 1.0 {
        return Err(Refusal::InvalidRegion);
    }
    let extent = |k: usize| {
        let values = region.iter().map(|p| p[k]);
        values.clone().fold(f64::NEG_INFINITY, f64::max) - values.fold(f64::INFINITY, f64::min)
    };
    Ok(extent(0).hypot(extent(1)))
}

fn edges(region: &[[f64; 2]]) -> impl Iterator<Item = ([f64; 2], [f64; 2])> + '_ {
    region.iter().copied().zip(region.iter().copied().cycle().skip(1))
}

fn polygon_area(region: &[[f64; 2]]) -> f64 {
    edges(region).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum::<f64>() / 2.0
}

/// Even-odd rule.
fn contains(region: &[[f64; 2]], [x, y]: [f64; 2]) -> bool {
    edges(region).filter(|(a, b)| (a[1] > y) != (b[1] > y) && x < a[0] + (y - a[1]) / (b[1] - a[1]) * (b[0] - a[0])).count() % 2 == 1
}

/// Homography through four pairs or closest to more, positive on all of them.
fn fit_homography(pairs: &[([f64; 2], [f64; 2])]) -> Option<[[f64; 3]; 3]> {
    if pairs.len() < 4 {
        return None;
    }
    // Centred and scaled, for the accuracy.
    let normalize = |side: fn(&([f64; 2], [f64; 2])) -> [f64; 2]| {
        let n = pairs.len() as f64;
        let sum = pairs.iter().map(side).fold([0.0; 2], |s, p| [s[0] + p[0], s[1] + p[1]]);
        let center = [sum[0] / n, sum[1] / n];
        let size = pairs.iter().map(side).map(|p| (p[0] - center[0]).hypot(p[1] - center[1])).sum::<f64>() / n;
        (size > 1e-9).then_some((center, 1.0 / size))
    };
    let (ca, sa) = normalize(|p| p.0)?;
    let (cb, sb) = normalize(|p| p.1)?;
    let mut h = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    // The second and third solutions weigh the equations into distances in the projector image.
    for _ in 0..if pairs.len() > 4 { 3 } else { 1 } {
        let mut matrix = vec![[0.0; 9]; 8];
        for (a, b) in pairs {
            let [x, y] = [(a[0] - ca[0]) * sa, (a[1] - ca[1]) * sa];
            let [u, v] = [(b[0] - cb[0]) * sb, (b[1] - cb[1]) * sb];
            let w = h[6] * x + h[7] * y + 1.0;
            let weight = 1.0 / (w * w).max(1e-6);
            for row in [[x, y, 1.0, 0.0, 0.0, 0.0, -u * x, -u * y, u], [0.0, 0.0, 0.0, x, y, 1.0, -v * x, -v * y, v]] {
                for r in 0..8 {
                    for c in 0..9 {
                        matrix[r][c] += weight * row[r] * row[c];
                    }
                }
            }
        }
        h[..8].copy_from_slice(&solve_linear(&mut matrix)?);
    }
    // Back to pixels: scale and centre of the projector * h * scale and centre of the camera.
    let mut m = [[0.0; 3]; 3];
    for r in 0..3 {
        let row = [h[3 * r], h[3 * r + 1], h[3 * r + 2]];
        m[r] = [row[0] * sa, row[1] * sa, row[2] - sa * (row[0] * ca[0] + row[1] * ca[1])];
    }
    for k in 0..2 {
        m[k] = [0, 1, 2].map(|c| m[k][c] / sb + cb[k] * m[2][c]);
    }
    pairs.iter().all(|(a, _)| apply(&m, *a).is_some()).then_some(m)
}

/// Solves the system whose rows are followed by their right side.
pub(super) fn solve_linear<const N: usize>(rows: &mut [[f64; N]]) -> Option<Vec<f64>> {
    let n = rows.len();
    debug_assert_eq!(n + 1, N);
    let largest = rows.iter().flat_map(|r| &r[..n]).fold(0.0f64, |m, v| m.max(v.abs()));
    for k in 0..n {
        let pivot = (k..n).max_by(|a, b| rows[*a][k].abs().total_cmp(&rows[*b][k].abs()))?;
        rows.swap(k, pivot);
        if rows[k][k].abs() <= 1e-13 * largest || !rows[k][k].is_finite() {
            return None;
        }
        let source = rows[k];
        for row in rows.iter_mut().skip(k + 1) {
            let factor = row[k] / source[k];
            row.iter_mut().zip(source).skip(k).for_each(|(v, s)| *v -= factor * s);
        }
    }
    let mut x = vec![0.0; n];
    for k in (0..n).rev() {
        let known: f64 = (k + 1..n).map(|c| rows[k][c] * x[c]).sum();
        x[k] = (rows[k][n] - known) / rows[k][k];
    }
    Some(x)
}
