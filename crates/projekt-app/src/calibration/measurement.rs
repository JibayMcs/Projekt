//! A finished measurement: the map from the camera to the projector and the photo it was made on,
//! how to judge it, and its file beside the project.
//!
//! The files are in the `calibration` folder next to the project, one per measurement, and are
//! found by listing it: nothing holds an absolute path, so the folder of a project can be moved
//! or copied. A file is: magic, length of the header, header (JSON), photo (JPEG), map (deflate),
//! checksum of everything before it. The map holds, for each camera pixel, its state, then for
//! the reliable ones the difference with the previous position of the row, in 64ths of a pixel.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use flate2::Crc;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use projekt_graph::structured_light::{CameraMap, MapStats, PixelState, Refusal};
use projekt_i18n::t;
use serde::{Deserialize, Serialize};

/// Folder of the measurements, beside the project.
pub const FOLDER: &str = "calibration";
pub const EXTENSION: &str = "projekt-calibration";
const MAGIC: &[u8; 8] = b"PRJKCAL1";
const VERSION: u32 = 1;
const MAX_HEADER: u32 = 64 * 1024;
/// Largest file read: far over the measurement of the largest camera image.
const MAX_FILE: u64 = 1 << 30;
/// Positions are kept in this fraction of a projector pixel.
const UNIT: f32 = 64.0;
const MAX_NAME: usize = 80;

/// A color image, 3 bytes per pixel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Photo {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<u8>,
}

#[derive(Debug, Clone)]
pub struct Measurement {
    pub name: String,
    /// Seconds since 1970.
    pub created: u64,
    /// Output it was made on, as the system names it.
    pub output: String,
    pub map: CameraMap,
    /// The scene lit in white by the projector. Same size as the map.
    pub photo: Photo,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Header {
    version: u32,
    name: String,
    created: u64,
    output: String,
    camera: [usize; 2],
    projector: [u32; 2],
    cell: u32,
    reliable: usize,
    interpolated: usize,
    image_coverage: f64,
    lit_coverage: f64,
    projector_coverage: f64,
    estimated_error: f64,
    motion: f64,
    photo_bytes: u64,
    map_bytes: u64,
}

impl Header {
    /// Size of the whole file, `None` if the lengths make no sense.
    fn file_bytes(&self, header_bytes: u32) -> Option<u64> {
        [u64::from(header_bytes), self.photo_bytes, self.map_bytes, 4].iter().try_fold(12u64, |sum, n| sum.checked_add(*n))
    }
}

/// Seconds since 1970, now.
pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

// ---- judging ---------------------------------------------------------------------------------

/// What to do to get a better measurement, most useful first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Advice {
    Darken,
    LowerExposure,
    Steady,
    Closer,
    Reframe,
    Slower,
    WiderStripes,
    WholeVideo,
    SameSettings,
}

impl Advice {
    pub fn text(self) -> String {
        match self {
            Self::Darken => t!("calibration.advice.darken"),
            Self::LowerExposure => t!("calibration.advice.lower_exposure"),
            Self::Steady => t!("calibration.advice.steady"),
            Self::Closer => t!("calibration.advice.closer"),
            Self::Reframe => t!("calibration.advice.reframe"),
            Self::Slower => t!("calibration.advice.slower"),
            Self::WiderStripes => t!("calibration.advice.wider_stripes"),
            Self::WholeVideo => t!("calibration.advice.whole_video"),
            Self::SameSettings => t!("calibration.advice.same_settings"),
        }
    }

    /// For a measurement that was refused.
    pub fn for_refusal(refusal: &Refusal) -> Vec<Self> {
        match refusal {
            Refusal::TooDark => vec![Self::Darken, Self::Closer],
            Refusal::Overexposed => vec![Self::LowerExposure],
            Refusal::CameraMoved { .. } => vec![Self::Steady],
            Refusal::StripesTooFine => vec![Self::Closer, Self::WiderStripes],
            Refusal::Incoherent => vec![Self::Steady, Self::Darken, Self::SameSettings],
            Refusal::NothingSeen => vec![Self::Reframe, Self::Darken],
            Refusal::MarkerNotFound => vec![Self::WholeVideo, Self::Reframe, Self::SameSettings],
            Refusal::StartMissing | Refusal::EndMissing => vec![Self::WholeVideo],
            Refusal::Interrupted { .. } | Refusal::MissingFrames { .. } => vec![Self::Slower, Self::SameSettings],
            _ => Vec::new(),
        }
    }

    /// For a measurement that was made. Empty when it is good.
    pub fn for_map(map: &CameraMap) -> Vec<Self> {
        let stats = &map.stats;
        let mut list = Vec::new();
        if stats.projector_coverage < 0.75 {
            list.push(Self::Reframe);
        }
        if stats.lit_coverage < 0.85 {
            let pixels = (0..map.height).flat_map(|y| (0..map.width).map(move |x| map.state(x, y)));
            let (saturated, doubtful) = pixels.fold((0usize, 0usize), |(s, d), state| match state {
                PixelState::Saturated => (s + 1, d),
                PixelState::Incoherent => (s, d + 1),
                _ => (s, d),
            });
            list.push(if saturated > doubtful { Self::LowerExposure } else { Self::Darken });
        }
        if stats.motion > 0.4 {
            list.push(Self::Steady);
        }
        if stats.image_coverage < 0.15 || stats.estimated_error > 2.0 {
            list.push(Self::Closer);
        }
        list
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Good,
    Usable,
    Insufficient,
}

impl Verdict {
    pub fn of(map: &CameraMap) -> Self {
        let stats = &map.stats;
        if stats.projector_coverage < 0.3 || stats.lit_coverage < 0.6 || stats.estimated_error > 4.0 {
            Self::Insufficient
        } else if Advice::for_map(map).is_empty() {
            Self::Good
        } else {
            Self::Usable
        }
    }

    pub fn text(self) -> String {
        match self {
            Self::Good => t!("calibration.verdict.good"),
            Self::Usable => t!("calibration.verdict.usable"),
            Self::Insufficient => t!("calibration.verdict.insufficient"),
        }
    }
}

// ---- files -----------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveError {
    /// The name has nothing a file name can hold.
    Name,
    /// A measurement has this name: the user decides.
    Exists,
    Failed(String),
}

/// A line of the list of measurements of a project.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: PathBuf,
    /// Name typed by the user (name of the file if it cannot be read).
    pub name: String,
    pub created: u64,
    pub output: String,
    pub projector: [u32; 2],
    /// Why it cannot be used.
    pub damaged: Option<String>,
}

/// Folder of the measurements of a project.
pub fn folder(project: &Path) -> Option<PathBuf> {
    Some(project.parent()?.join(FOLDER))
}

/// Path of a measurement as shown to the user, relative to the project.
pub fn relative(path: &Path) -> String {
    format!("{FOLDER}/{}", path.file_name().unwrap_or_default().to_string_lossy())
}

/// File name for a name typed by the user, valid on Linux and Windows.
pub fn file_name(name: &str) -> Option<String> {
    let kept: String = name.chars().map(|c| if c.is_control() || r#"/\:*?"<>|"#.contains(c) { '-' } else { c }).take(MAX_NAME).collect();
    let kept = kept.trim().trim_matches('.').trim();
    if kept.is_empty() {
        return None;
    }
    // Windows keeps these names for devices, whatever the extension.
    let base = kept.split('.').next().unwrap_or(kept).trim().to_ascii_uppercase();
    let numbered = |prefix: &str| base.strip_prefix(prefix).is_some_and(|n| n.len() == 1 && n.as_bytes()[0].is_ascii_digit());
    let named = matches!(base.as_bytes(), [b'C', b'O', b'N'] | [b'P', b'R', b'N'] | [b'A', b'U', b'X'] | [b'N', b'U', b'L']);
    let device = named || numbered("COM") || numbered("LPT");
    Some(format!("{}{kept}.{EXTENSION}", if device { "_" } else { "" }))
}

/// Measurements of a folder, by name. Only the headers are read. A damaged file is listed with
/// its problem, and hides none of the others.
pub fn list(folder: &Path) -> Vec<Entry> {
    let Ok(files) = fs::read_dir(folder) else { return Vec::new() };
    let mut entries: Vec<Entry> = files
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == EXTENSION))
        .map(|path| match File::open(&path).map_err(|e| e.to_string()).and_then(|mut f| read_header(&mut f)) {
            Ok((h, _)) => Entry { path, name: h.name, created: h.created, output: h.output, projector: h.projector, damaged: None },
            Err(e) => {
                let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                Entry { path, name, created: 0, output: String::new(), projector: [0; 2], damaged: Some(e) }
            }
        })
        .collect();
    entries.sort_by_key(|e| (e.name.to_lowercase(), e.path.clone()));
    entries
}

fn damaged() -> String {
    t!("calibration.error.damaged")
}

/// Reads and checks the header; gives its length too. The file must be as long as it says.
fn read_header(file: &mut File) -> Result<(Header, u32), String> {
    let bytes = file.metadata().map_err(|e| e.to_string())?.len();
    let mut start = [0u8; 12];
    file.read_exact(&mut start).map_err(|_| damaged())?;
    let length = u32::from_le_bytes([start[8], start[9], start[10], start[11]]);
    if start[..8] != *MAGIC || length > MAX_HEADER {
        return Err(damaged());
    }
    let mut text = vec![0; length as usize];
    file.read_exact(&mut text).map_err(|_| damaged())?;
    // The version first: a later format may have other fields.
    let value: serde_json::Value = serde_json::from_slice(&text).map_err(|_| damaged())?;
    if value["version"].as_u64().is_some_and(|v| v > u64::from(VERSION)) {
        return Err(t!("calibration.error.newer"));
    }
    let header: Header = serde_json::from_value(value).map_err(|_| damaged())?;
    if header.file_bytes(length) != Some(bytes) || bytes > MAX_FILE {
        return Err(damaged());
    }
    Ok((header, length))
}

/// Reads a measurement. Never panics, whatever the file holds.
pub fn load(path: &Path) -> Result<Measurement, String> {
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let (header, length) = read_header(&mut file)?;
    let mut bytes = Vec::new();
    io::Seek::rewind(&mut file).map_err(|e| e.to_string())?;
    file.take(MAX_FILE).read_to_end(&mut bytes).map_err(|e| e.to_string())?;
    let (content, sum) = bytes.split_last_chunk::<4>().ok_or_else(damaged)?;
    let mut crc = Crc::new();
    crc.update(content);
    if crc.sum() != u32::from_le_bytes(*sum) || header.file_bytes(length) != Some(bytes.len() as u64) {
        return Err(damaged());
    }
    let (photo, map) = content[12 + length as usize..].split_at(header.photo_bytes as usize);
    let map = decode_map(&header, map).ok_or_else(damaged)?;
    let mut reader = image::ImageReader::with_format(io::Cursor::new(photo), image::ImageFormat::Jpeg);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(header.camera[0] as u32);
    limits.max_image_height = Some(header.camera[1] as u32);
    reader.limits(limits);
    let photo = reader.decode().map_err(|_| damaged())?.into_rgb8();
    if [photo.width() as usize, photo.height() as usize] != header.camera {
        return Err(damaged());
    }
    let photo = Photo { width: header.camera[0], height: header.camera[1], rgb: photo.into_raw() };
    Ok(Measurement { name: header.name, created: header.created, output: header.output, map, photo })
}

/// Writes a measurement in `folder`, under its name. The file appears complete or not at all, and
/// takes the place of another one only with `replace`.
pub fn save(folder: &Path, measurement: &Measurement, replace: bool) -> Result<PathBuf, SaveError> {
    let destination = folder.join(file_name(&measurement.name).ok_or(SaveError::Name)?);
    if !replace && destination.symlink_metadata().is_ok() {
        return Err(SaveError::Exists);
    }
    let failed = |e: io::Error| SaveError::Failed(e.to_string());
    let bytes = encode(measurement).map_err(failed)?;
    fs::create_dir_all(folder).map_err(failed)?;
    let (draft, mut file) = new_draft(folder).map_err(failed)?;
    let written = file.write_all(&bytes).and_then(|()| file.sync_all());
    drop(file);
    let placed = written.map_err(failed).and_then(|()| place(&draft, &destination, replace));
    // Gone already after a rename.
    let _ = fs::remove_file(&draft);
    placed.map(|()| destination)
}

/// A new file of ours in the folder, under a name no other window of Projekt uses.
fn new_draft(folder: &Path) -> io::Result<(PathBuf, File)> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut last = io::ErrorKind::AlreadyExists.into();
    for n in 0..100 {
        let path = folder.join(format!(".calibration-{}-{nanos}-{n}.tmp", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => last = e,
            Err(e) => return Err(e),
        }
    }
    Err(last)
}

/// Gives a complete file its final name. Without `replace`, a file that appeared there meanwhile
/// is kept: a hard link never replaces anything.
fn place(draft: &Path, destination: &Path, replace: bool) -> Result<(), SaveError> {
    let failed = |e: io::Error| SaveError::Failed(e.to_string());
    if replace {
        return fs::rename(draft, destination).map_err(failed);
    }
    match fs::hard_link(draft, destination) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(SaveError::Exists),
        // No hard links here (FAT, some network drives): the name is taken first, by an empty
        // file of ours.
        Err(_) => match OpenOptions::new().write(true).create_new(true).open(destination) {
            Ok(_) => fs::rename(draft, destination).map_err(|e| {
                let _ = fs::remove_file(destination);
                failed(e)
            }),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => Err(SaveError::Exists),
            Err(e) => Err(failed(e)),
        },
    }
}

fn encode(measurement: &Measurement) -> io::Result<Vec<u8>> {
    let Measurement { map, photo, .. } = measurement;
    let mut jpeg = Vec::new();
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 92)
        .encode(&photo.rgb, photo.width as u32, photo.height as u32, image::ExtendedColorType::Rgb8)
        .map_err(io::Error::other)?;
    let packed = encode_map(map)?;
    let stats = &map.stats;
    let header = Header {
        version: VERSION,
        name: measurement.name.clone(),
        created: measurement.created,
        output: measurement.output.clone(),
        camera: [map.width, map.height],
        projector: map.projector,
        cell: map.cell,
        reliable: stats.reliable,
        interpolated: stats.interpolated,
        image_coverage: stats.image_coverage,
        lit_coverage: stats.lit_coverage,
        projector_coverage: stats.projector_coverage,
        estimated_error: stats.estimated_error,
        motion: stats.motion,
        photo_bytes: jpeg.len() as u64,
        map_bytes: packed.len() as u64,
    };
    let text = serde_json::to_vec(&header)?;
    let mut bytes = Vec::with_capacity(text.len() + jpeg.len() + packed.len() + 16);
    bytes.extend_from_slice(MAGIC);
    bytes.extend_from_slice(&(text.len() as u32).to_le_bytes());
    for part in [&text, &jpeg, &packed] {
        bytes.extend_from_slice(part);
    }
    let mut crc = Crc::new();
    crc.update(&bytes);
    bytes.extend_from_slice(&crc.sum().to_le_bytes());
    Ok(bytes)
}

const STATES: [PixelState; 5] =
    [PixelState::Unlit, PixelState::Saturated, PixelState::Incoherent, PixelState::Raw, PixelState::Interpolated];

fn encode_map(map: &CameraMap) -> io::Result<Vec<u8>> {
    let mut out = DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
    let mut row = Vec::new();
    for y in 0..map.height {
        row.clear();
        let mut last = [0i32; 2];
        for x in 0..map.width {
            let state = map.state(x, y);
            row.push(STATES.iter().position(|s| *s == state).unwrap_or(0) as u8);
            if let Some(position) = map.get(x, y) {
                let position = position.map(|p| (p * UNIT).round() as i32);
                for k in 0..2 {
                    let step = position[k] - last[k];
                    // The small steps, of either sign, on one byte.
                    let mut rest = ((step << 1) ^ (step >> 31)) as u32;
                    while rest >= 0x80 {
                        row.push(rest as u8 | 0x80);
                        rest >>= 7;
                    }
                    row.push(rest as u8);
                }
                last = position;
            }
        }
        out.write_all(&row)?;
    }
    out.finish()
}

fn decode_map(header: &Header, packed: &[u8]) -> Option<CameraMap> {
    use projekt_graph::structured_light::MAX_CAMERA_SIDE;
    if header.camera.iter().any(|s| !(1..=MAX_CAMERA_SIDE).contains(s)) {
        return None;
    }
    let pixels = header.camera[0] * header.camera[1];
    // One byte per pixel at least, and deflate never packs more than about 1032 to 1: the
    // allocation below stays in proportion with the file.
    if pixels / 1100 > packed.len() {
        return None;
    }
    let mut input = io::BufReader::new(DeflateDecoder::new(packed));
    let mut byte = || {
        let mut b = [0u8];
        input.read_exact(&mut b).ok().map(|()| b[0])
    };
    let mut states = Vec::with_capacity(pixels);
    let mut positions = Vec::with_capacity(pixels);
    for _ in 0..header.camera[1] {
        let mut last = [0i32; 2];
        for _ in 0..header.camera[0] {
            let state = *STATES.get(usize::from(byte()?))?;
            if state.is_reliable() {
                for value in &mut last {
                    let mut rest = 0u32;
                    for shift in [0, 7, 14, 21, 28] {
                        let b = byte()?;
                        rest |= u32::from(b & 0x7f) << shift;
                        if b < 0x80 {
                            break;
                        }
                    }
                    *value = value.wrapping_add((rest >> 1) as i32 ^ -((rest & 1) as i32));
                }
            }
            states.push(state);
            positions.push(last.map(|p| p as f32 / UNIT));
        }
    }
    if byte().is_some() {
        return None;
    }
    let numbers = [header.image_coverage, header.lit_coverage, header.projector_coverage, header.estimated_error, header.motion];
    if numbers.iter().any(|n| !n.is_finite() || *n < 0.0) {
        return None;
    }
    let stats = MapStats {
        reliable: header.reliable,
        interpolated: header.interpolated,
        image_coverage: header.image_coverage,
        lit_coverage: header.lit_coverage,
        projector_coverage: header.projector_coverage,
        estimated_error: header.estimated_error,
        motion: header.motion,
    };
    CameraMap::from_parts(header.camera, header.projector, header.cell, stats, states, positions)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    pub fn temporary(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("projekt-calibration-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    /// A made up measurement, with every state.
    pub fn sample(name: &str) -> Measurement {
        let (width, height) = (64, 48);
        let states: Vec<PixelState> = (0..width * height).map(|i| STATES[if i % 7 < 5 { 4 } else { i % 5 }]).collect();
        let positions = (0..width * height).map(|i| [(i % width) as f32 * 9.37 + 0.2, (i / width) as f32 * 7.91]).collect();
        let stats = MapStats {
            reliable: 1,
            interpolated: 1,
            image_coverage: 0.5,
            lit_coverage: 0.9,
            projector_coverage: 0.8,
            estimated_error: 0.4,
            motion: 0.1,
        };
        let map = CameraMap::from_parts([width, height], [640, 400], 4, stats, states, positions).unwrap();
        let photo = Photo { width, height, rgb: vec![120; width * height * 3] };
        Measurement { name: name.into(), created: 1_798_600_000, output: "HDMI-1".into(), map, photo }
    }

    pub fn assert_same(a: &CameraMap, b: &CameraMap, tolerance: f32) {
        assert_eq!((a.width, a.height, a.projector, a.cell, a.stats), (b.width, b.height, b.projector, b.cell, b.stats));
        for y in 0..a.height {
            for x in 0..a.width {
                assert_eq!(a.state(x, y), b.state(x, y));
                if let (Some(p), Some(q)) = (a.get(x, y), b.get(x, y)) {
                    assert!((p[0] - q[0]).abs() <= tolerance && (p[1] - q[1]).abs() <= tolerance, "{p:?} {q:?}");
                }
            }
        }
    }

    #[test]
    fn a_measurement_reads_back_and_moves_with_its_project() {
        let root = temporary("round-trip");
        let project = root.join("show").join("show.projekt");
        let saved = save(&folder(&project).unwrap(), &sample("Wall: north / 1"), false).unwrap();
        assert_eq!(relative(&saved), "calibration/Wall- north - 1.projekt-calibration");
        save(&folder(&project).unwrap(), &sample("Ceiling"), false).unwrap();
        fs::rename(root.join("show"), root.join("moved")).unwrap();
        let entries = list(&folder(&root.join("moved/show.projekt")).unwrap());
        assert_eq!(entries.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(), ["Ceiling", "Wall: north / 1"]);
        let read = load(&entries[1].path).unwrap();
        assert_eq!((read.name.as_str(), read.output.as_str(), read.created), ("Wall: north / 1", "HDMI-1", 1_798_600_000));
        assert_same(&read.map, &sample("").map, 0.5 / UNIT);
        assert!(read.photo.rgb.iter().all(|v| v.abs_diff(120) <= 2));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn nothing_is_replaced_without_consent_and_no_draft_stays() {
        let root = temporary("replace");
        let first = save(&root, &sample("Wall"), false).unwrap();
        let before = fs::read(&first).unwrap();
        let mut other = sample("Wall");
        other.output = "DP-2".into();
        assert_eq!(save(&root, &other, false), Err(SaveError::Exists));
        assert_eq!(fs::read(&first).unwrap(), before);
        // A file that appears after the first look is kept too.
        let (draft, _) = new_draft(&root).unwrap();
        assert_eq!(place(&draft, &first, false), Err(SaveError::Exists));
        fs::remove_file(draft).unwrap();
        assert_eq!(fs::read(&first).unwrap(), before);
        save(&root, &other, true).unwrap();
        assert_eq!(load(&first).unwrap().output, "DP-2");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_damaged_file_is_told_and_hides_nothing() {
        let root = temporary("damaged");
        let good = save(&root, &sample("Good"), false).unwrap();
        let bytes = fs::read(&good).unwrap();
        let bad = root.join(format!("Bad.{EXTENSION}"));
        // Cut anywhere, or with any byte changed: refused, never a panic nor a wrong map.
        for cut in (0..bytes.len()).step_by(bytes.len() / 60) {
            fs::write(&bad, &bytes[..cut]).unwrap();
            assert!(load(&bad).is_err());
            assert!(list(&root).iter().any(|e| e.damaged.is_some()));
        }
        for at in (0..bytes.len()).step_by(bytes.len() / 200) {
            let mut changed = bytes.clone();
            changed[at] ^= 0x15;
            fs::write(&bad, &changed).unwrap();
            assert!(load(&bad).is_err(), "byte {at}");
        }
        fs::write(&bad, b"not a measurement").unwrap();
        let entries = list(&root);
        assert_eq!(entries.len(), 2);
        assert!(entries[0].name == "Bad" && entries[0].damaged.is_some());
        assert!(entries[1].damaged.is_none() && load(&entries[1].path).is_ok());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_map_that_lies_about_its_size_is_refused() {
        let measurement = sample("x");
        let packed = encode_map(&measurement.map).unwrap();
        let bytes = encode(&measurement).unwrap();
        let length = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let header: Header = serde_json::from_slice(&bytes[12..12 + length]).unwrap();
        assert!(decode_map(&header, &packed).is_some());
        for camera in [[0, 48], [65, 48], [64, 47], [16_384, 16_384], [usize::MAX, 2]] {
            assert!(decode_map(&Header { camera, ..header.clone() }, &packed).is_none(), "{camera:?}");
        }
        assert!(decode_map(&Header { projector: [100, 100], ..header.clone() }, &packed).is_none());
    }

    #[test]
    fn file_names_are_valid_everywhere() {
        assert_eq!(file_name("  Fa\u{e7}ade 1 ").unwrap(), "Fa\u{e7}ade 1.projekt-calibration");
        assert_eq!(file_name("../../etc").unwrap(), "-..-etc.projekt-calibration");
        assert_eq!(file_name("con").unwrap(), "_con.projekt-calibration");
        assert_eq!(file_name(" .. "), None);
        assert_eq!(file_name(""), None);
        assert!(file_name(&"\u{e9}".repeat(300)).unwrap().len() < 255);
    }

    #[test]
    fn the_advice_follows_the_problem() {
        let mut map = sample("x").map;
        assert_eq!((Verdict::of(&map), Advice::for_map(&map)), (Verdict::Good, vec![]));
        map.stats.motion = 0.6;
        assert_eq!((Verdict::of(&map), Advice::for_map(&map)), (Verdict::Usable, vec![Advice::Steady]));
        map.stats.projector_coverage = 0.2;
        assert_eq!(Verdict::of(&map), Verdict::Insufficient);
        assert_eq!(Advice::for_map(&map)[0], Advice::Reframe);
        assert_eq!(Advice::for_refusal(&Refusal::TooDark)[0], Advice::Darken);
        assert_eq!(Advice::for_refusal(&Refusal::MissingFrames { step: 3 })[0], Advice::Slower);
        assert_eq!(Advice::for_refusal(&Refusal::CameraMoved { pixels: 2.0 }), [Advice::Steady]);
    }
}
