//! Files of the depth model ([`projekt_engine::depth_model`]): ONNX Runtime, its WebGPU plug-in and
//! Depth Anything V2 Small. They are neither in the repository, nor in the executable, nor in the
//! packages: they are downloaded on demand, from their official sources, **after an explicit
//! agreement** of the user, or taken from local files.
//!
//! - Nothing here starts by itself: [`Store::download`] is only called after the agreement given in
//!   the window (`crate::depth_window`) or on the command line (`crate::depth`).
//! - The SHA-256 of every archive **and of every file** is pinned in [`packages`]. A download is
//!   checked before it is opened, a file before it is written, and all of them again before each
//!   loading ([`Store::files`]): a library is never loaded unchecked.
//! - An archive decides neither where a file goes nor what it is called: only the entries listed
//!   here are read, and they are written under the names listed here.
//! - A file is written beside its place, then renamed. A cut download stays in a `.part` file and
//!   resumes where it stopped.
//!
//! Every function blocks: always from a background thread.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use projekt_engine::depth_model::DepthFiles;
use projekt_i18n::t;

use crate::update::manifest::sha256_hex;

/// Folder used instead of the data folder of the application (tests, several installations).
pub const VARIABLE_FOLDER: &str = "PROJEKT_DEPTH_DIR";

/// What a file is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Runtime,
    WebGpu,
    /// Library the plug-in looks for by name.
    Preload,
    /// Library the plug-in finds beside itself.
    Beside,
    Model,
    /// Licence text, kept with the files; not needed to compute.
    Notice,
}

/// A file taken from a package.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Exact path in the archive (unused when the package is the file itself).
    pub source: &'static str,
    /// Where it goes, in the folder of the store.
    pub target: &'static str,
    pub role: Role,
    pub size: u64,
    pub sha256: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    TarGz,
    /// Zip archive (the Python wheels are).
    Zip,
    /// Not an archive: the file itself.
    Plain,
}

/// A file to download.
#[derive(Clone, Debug)]
pub struct Package {
    pub name: &'static str,
    pub licence: &'static str,
    pub url: &'static str,
    pub format: Format,
    pub size: u64,
    pub sha256: &'static str,
    pub entries: &'static [Entry],
}

impl Package {
    /// Host it comes from, to show before the agreement.
    pub fn host(&self) -> &'static str {
        self.url.split('/').nth(2).unwrap_or(self.url)
    }
}

const fn entry(role: Role, source: &'static str, target: &'static str, size: u64, sha256: &'static str) -> Entry {
    Entry { source, target, role, size, sha256 }
}

const MODEL: Package = Package {
    name: "Depth Anything V2 Small (ONNX, fp16)",
    licence: "Apache-2.0",
    url: "https://huggingface.co/onnx-community/depth-anything-v2-small/resolve/4472b7362082ad9968fee890ca0f1e5aca36b93d/onnx/model_fp16.onnx",
    format: Format::Plain,
    size: 49_642_442,
    sha256: "2df6223f206b5164e21f664ace61dabeb9bb6a49b8b5a3e00510b4807d0f5b04",
    entries: &[entry(
        Role::Model,
        "",
        "depth-anything-v2-small/model_fp16.onnx",
        49_642_442,
        "2df6223f206b5164e21f664ace61dabeb9bb6a49b8b5a3e00510b4807d0f5b04",
    )],
};

static LINUX: [Package; 3] = [
    Package {
        name: "ONNX Runtime 1.32.0",
        licence: "MIT",
        url: "https://github.com/microsoft/onnxruntime/releases/download/v1.32.0/onnxruntime-linux-x64-1.32.0.tgz",
        format: Format::TarGz,
        size: 13_425_244,
        sha256: "bb169b7e374731730d2ae406fb39de7be4b315f413a9132efe896261c31bb503",
        entries: &[
            entry(
                Role::Runtime,
                "onnxruntime-linux-x64-1.32.0/lib/libonnxruntime.so.1.32.0",
                "onnxruntime-1.32.0/libonnxruntime.so.1.32.0",
                34_824_680,
                "4213d6d8c42ac4754865849cb139d31fc39127db6a326babf90bbc81a6eb52fc",
            ),
            entry(
                Role::Notice,
                "onnxruntime-linux-x64-1.32.0/LICENSE",
                "onnxruntime-1.32.0/LICENSE",
                1_073,
                "2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c",
            ),
            entry(
                Role::Notice,
                "onnxruntime-linux-x64-1.32.0/ThirdPartyNotices.txt",
                "onnxruntime-1.32.0/ThirdPartyNotices.txt",
                334_795,
                "d8696258afcf9df7827a5e01d6b6d55ee9b461b4e82020f5f48242deb9cc2270",
            ),
        ],
    },
    Package {
        name: "ONNX Runtime WebGPU 0.6.0",
        licence: "MIT",
        url: "https://files.pythonhosted.org/packages/98/57/656e7b4071d754674fc9f749bcd9dc0229efc685b084ca71932a34d7cad4/onnxruntime_ep_webgpu-0.6.0-py3-none-manylinux_2_28_x86_64.whl",
        format: Format::Zip,
        size: 7_244_584,
        sha256: "791d991f2779ae23cdd273d4689413e798080cfa4b736012ec53da8cd14a7c79",
        entries: &[
            entry(
                Role::WebGpu,
                "onnxruntime_ep_webgpu/libonnxruntime_providers_webgpu.so",
                "webgpu-0.6.0/libonnxruntime_providers_webgpu.so",
                17_387_560,
                "5b711b9dcececc2d08ffb33d3847df4c7d24804c2d1ff93aa26d2d11891c9916",
            ),
            entry(
                Role::Notice,
                "onnxruntime_ep_webgpu-0.6.0.dist-info/licenses/LICENSE",
                "webgpu-0.6.0/LICENSE",
                1_073,
                "2f07c72751aed99790b8a4869cf2311df85a860b22ded05fa22803587a48922c",
            ),
            entry(
                Role::Notice,
                "onnxruntime_ep_webgpu-0.6.0.dist-info/licenses/ThirdPartyNotices.txt",
                "webgpu-0.6.0/ThirdPartyNotices.txt",
                334_795,
                "d8696258afcf9df7827a5e01d6b6d55ee9b461b4e82020f5f48242deb9cc2270",
            ),
        ],
    },
    MODEL,
];

static WINDOWS: [Package; 3] = [
    // The Python wheel rather than the archive of GitHub, six times bigger: same publisher.
    Package {
        name: "ONNX Runtime 1.32.0",
        licence: "MIT",
        url: "https://files.pythonhosted.org/packages/a9/3e/27039badc39a1b01628b6b40b1ff1bf4a886e6dfb2f311c483606b7c86f7/onnxruntime-1.32.0-cp312-cp312-win_amd64.whl",
        format: Format::Zip,
        size: 16_698_767,
        sha256: "efe7456952c243a05a53d5b8732953625144642c2f3989094277f6217f0c0c40",
        entries: &[
            entry(
                Role::Runtime,
                "onnxruntime/capi/onnxruntime.dll",
                "onnxruntime-1.32.0/onnxruntime.dll",
                22_668_640,
                "443c0065fcdba17618ddef05050308f4b471893c5c7da0337d6957c9073ad8a7",
            ),
            entry(
                Role::Notice,
                "onnxruntime/LICENSE",
                "onnxruntime-1.32.0/LICENSE",
                1_094,
                "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674",
            ),
            entry(
                Role::Notice,
                "onnxruntime/ThirdPartyNotices.txt",
                "onnxruntime-1.32.0/ThirdPartyNotices.txt",
                341_120,
                "bf8073fd6a112ac2a656bb60799652127e881689e51d37ad20df446cd5188b2d",
            ),
        ],
    },
    Package {
        name: "ONNX Runtime WebGPU 0.6.0",
        licence: "MIT, LLVM (dxcompiler.dll), Microsoft DirectX (D3D12Core.dll)",
        url: "https://files.pythonhosted.org/packages/0e/12/25312b2220bdf969a6cdc937e0faad9d6456cadbd602e88bced36f1011af/onnxruntime_ep_webgpu-0.6.0-py3-none-win_amd64.whl",
        format: Format::Zip,
        size: 18_122_790,
        sha256: "00853e242f74f4b9072e1620bce9222547c2f988265eb674b5749680c8d62fb9",
        entries: &[
            entry(
                Role::Preload,
                "onnxruntime_ep_webgpu/dxcompiler.dll",
                "webgpu-0.6.0/dxcompiler.dll",
                17_986_360,
                "d833eb71611ae86bcfe73092f8daf5d89c1c084f3b31719b53f9884da64842ba",
            ),
            entry(
                Role::WebGpu,
                "onnxruntime_ep_webgpu/onnxruntime_providers_webgpu.dll",
                "webgpu-0.6.0/onnxruntime_providers_webgpu.dll",
                14_026_040,
                "6bf102c322d6bad5b1b5a04b0b0c3d43191f70f428ad1d6b4c43719674fc57d9",
            ),
            entry(
                Role::Beside,
                "onnxruntime_ep_webgpu/D3D12/D3D12Core.dll",
                "webgpu-0.6.0/D3D12/D3D12Core.dll",
                5_814_072,
                "97e081df6724064c1d1a6cc9de0e9cf5817ada128eca6e0e8201e79be15a4f9a",
            ),
            entry(
                Role::Notice,
                "onnxruntime_ep_webgpu-0.6.0.dist-info/licenses/LICENSE",
                "webgpu-0.6.0/LICENSE",
                1_094,
                "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674",
            ),
            entry(
                Role::Notice,
                "onnxruntime_ep_webgpu-0.6.0.dist-info/licenses/ThirdPartyNotices.txt",
                "webgpu-0.6.0/ThirdPartyNotices.txt",
                341_120,
                "bf8073fd6a112ac2a656bb60799652127e881689e51d37ad20df446cd5188b2d",
            ),
        ],
    },
    MODEL,
];

/// Packages of this system; empty when there is none for it.
pub fn packages() -> &'static [Package] {
    match crate::update::manifest::platform() {
        Some("linux-x64") => &LINUX,
        Some("windows-x64") => &WINDOWS,
        _ => &[],
    }
}

/// Size as shown to the user, in megabytes.
pub fn megabytes(bytes: u64) -> String {
    format!("{:.1}", bytes as f64 / 1e6)
}

/// Body of a download.
pub struct Body {
    /// Where `reader` starts in the file: what was asked, or 0 if the server cannot resume.
    pub from: u64,
    pub reader: Box<dyn Read>,
}

/// Opens a URL from a given byte. The network ([`fetch`]), or a stand-in in the tests.
pub type Fetch<'a> = &'a dyn Fn(&str, u64) -> Result<Body, String>;

/// Downloads over HTTPS only, redirections included. The sites are third parties: nothing says that
/// the request comes from Projekt.
pub fn fetch(url: &str, from: u64) -> Result<Body, String> {
    crate::update::network::url_allowed(url)?;
    const DELAY: Duration = Duration::from_secs(20);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .timeout_connect(Some(DELAY))
        .timeout_recv_response(Some(DELAY))
        // A frozen connection ends after an hour; the user cancels long before.
        .timeout_recv_body(Some(Duration::from_secs(3600)))
        .build()
        .into();
    let mut request = agent.get(url);
    if from > 0 {
        request = request.header("Range", format!("bytes={from}-"));
    }
    let response = request.call().map_err(|e| format!("{url} : {e}"))?;
    let resumed = response.status().as_u16() == 206
        && response.headers().get("Content-Range").and_then(|v| v.to_str().ok()).is_some_and(|v| v.starts_with(&format!("bytes {from}-")));
    if response.status().as_u16() == 206 && !resumed {
        return Err(t!("depth.files.error.range", url = url));
    }
    Ok(Body { from: if resumed { from } else { 0 }, reader: Box::new(response.into_body().into_reader()) })
}

/// Identity of a file: inode and change time on Unix (the change time moves at every write, even
/// when a date is put back by hand, and a replaced file has another inode). Zero elsewhere.
type Identity = (u64, i64, i64);

/// What a file looked like when it was read in full and matched its SHA-256.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    size: u64,
    modified: SystemTime,
    identity: Identity,
    sha256: &'static str,
}

#[cfg(unix)]
fn identity(meta: &fs::Metadata) -> Identity {
    use std::os::unix::fs::MetadataExt;
    (meta.ino(), meta.ctime(), meta.ctime_nsec())
}

#[cfg(not(unix))]
fn identity(_: &fs::Metadata) -> Identity {
    (0, 0, 0)
}

/// Checks made in this process, by path. Every store opened by [`Store::open`] shares them, so the
/// model and the libraries are read in full once per process, not at each loading.
type Verified = Arc<Mutex<HashMap<PathBuf, Stamp>>>;

static VERIFIED: LazyLock<Verified> = LazyLock::new(Verified::default);

/// The installed files.
#[derive(Clone, Debug)]
pub struct Store {
    pub folder: PathBuf,
    pub packages: &'static [Package],
    /// Shared by the clones of the store and by the stores of [`Store::open`]. A file is read
    /// again only when its size, date, inode or change time changed. A test gives its own.
    verified: Verified,
}

// Files read in full by this thread, counted by the tests only.
#[cfg(test)]
thread_local! {
    static READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
fn count_read() {
    READS.with(|r| r.set(r.get() + 1));
}

#[cfg(not(test))]
fn count_read() {}

fn cancelled(cancel: &AtomicBool) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) { Err(t!("depth.error.cancelled")) } else { Ok(()) }
}

fn write_error(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| t!("cli.error.write", path = path.display(), error = e)
}

/// Whole content of `path` if it has this size and this SHA-256.
fn read_exact(path: &Path, size: u64, sha256: &str) -> Option<Vec<u8>> {
    if fs::metadata(path).ok().filter(|m| m.is_file())?.len() != size {
        return None;
    }
    count_read();
    // `take`: whatever happens to the file meanwhile, no more than announced.
    let mut bytes = Vec::with_capacity(size as usize);
    File::open(path).ok()?.take(size + 1).read_to_end(&mut bytes).ok()?;
    (sha256_hex(&bytes) == sha256).then_some(bytes)
}

/// Writes `bytes` to `path` in one go: beside it, on the disk, then renamed.
fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let error = write_error(path);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(&error)?;
    }
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".new-{}", std::process::id()));
    let temporary = path.with_file_name(name);
    let written = (|| {
        let mut f = File::create(&temporary)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        fs::rename(&temporary, path)
    })();
    written.map_err(|e| {
        let _ = fs::remove_file(&temporary);
        error(e)
    })
}

/// Reads one entry: never more than the size announced, and checked.
fn checked(reader: impl Read, e: &Entry) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::with_capacity(e.size as usize);
    reader.take(e.size + 1).read_to_end(&mut bytes).map_err(|x| t!("depth.files.error.archive", file = e.source, error = x))?;
    if bytes.len() as u64 != e.size || sha256_hex(&bytes) != e.sha256 {
        return Err(t!("depth.files.error.checksum", file = e.source));
    }
    Ok(bytes)
}

/// The listed entries of a verified archive; the others are ignored, wherever they point to.
fn unpack(package: &Package, bytes: Vec<u8>) -> Result<Vec<(&'static Entry, Vec<u8>)>, String> {
    let error = |e: &dyn std::fmt::Display| t!("depth.files.error.archive", file = package.name, error = e);
    let mut found = Vec::new();
    match package.format {
        Format::Plain => {
            for e in package.entries {
                found.push((e, checked(&bytes[..], e)?));
            }
        }
        Format::TarGz => {
            let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(&bytes[..]));
            for item in tar.entries().map_err(|e| error(&e))? {
                let item = item.map_err(|e| error(&e))?;
                let wanted = item.path().ok().and_then(|p| package.entries.iter().find(|e| p.as_os_str() == e.source));
                // A link carries no content: only an ordinary file is read.
                if let Some(e) = wanted.filter(|_| item.header().entry_type().is_file()) {
                    found.push((e, checked(item, e)?));
                }
            }
        }
        Format::Zip => {
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(&bytes[..])).map_err(|e| error(&e))?;
            for e in package.entries {
                let item = zip.by_name(e.source).map_err(|x| t!("depth.files.error.archive", file = e.source, error = x))?;
                found.push((e, checked(item, e)?));
            }
        }
    }
    match package.entries.iter().find(|e| !found.iter().any(|(f, _)| f.target == e.target)) {
        Some(e) => Err(t!("depth.files.error.archive", file = package.name, error = e.source)),
        None => Ok(found),
    }
}

impl Store {
    /// The store of this user. An error if there are no files for this system.
    pub fn open() -> Result<Self, String> {
        if packages().is_empty() {
            return Err(t!("depth.files.error.platform"));
        }
        let folder = match std::env::var_os(VARIABLE_FOLDER).filter(|v| !v.is_empty()) {
            Some(f) => PathBuf::from(f),
            None => dirs::data_local_dir().ok_or_else(|| t!("depth.files.error.folder"))?.join("projekt").join("depth"),
        };
        Ok(Self::at(folder, packages(), VERIFIED.clone()))
    }

    /// A store on `folder`, with these packages, that records its checks in `verified`.
    fn at(folder: PathBuf, packages: &'static [Package], verified: Verified) -> Self {
        Self { folder, packages, verified }
    }

    fn verified(&self) -> MutexGuard<'_, HashMap<PathBuf, Stamp>> {
        self.verified.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// True if the file is the expected one. Read in full only if it was never checked, or if its
    /// size, date, inode or change time changed since it was.
    fn valid(&self, e: &Entry) -> bool {
        let path = self.folder.join(e.target);
        let stamp = fs::metadata(&path).ok().filter(|m| m.is_file()).and_then(|m| Some(Stamp { size: m.len(), modified: m.modified().ok()?, identity: identity(&m), sha256: e.sha256 }));
        let Some(stamp) = stamp else {
            self.verified().remove(&path);
            return false;
        };
        if self.verified().get(&path) == Some(&stamp) {
            return true;
        }
        // Read without the lock held. The date is taken before the content: a change in between
        // leaves an older stamp, so the next check reads the file again.
        let ok = read_exact(&path, e.size, e.sha256).is_some();
        let mut verified = self.verified();
        if ok {
            verified.insert(path, stamp);
        } else {
            verified.remove(&path);
        }
        ok
    }

    /// Packages with a file that is missing or damaged. Reads every file.
    pub fn missing(&self) -> Vec<&'static Package> {
        self.packages.iter().filter(|p| p.entries.iter().any(|e| e.role != Role::Notice && !self.valid(e))).collect()
    }

    /// The files, all checked just now: to be called right before each loading.
    pub fn files(&self) -> Result<DepthFiles, String> {
        let missing = self.missing();
        if !missing.is_empty() {
            let names = missing.iter().map(|p| p.name).collect::<Vec<_>>().join(", ");
            return Err(t!("depth.files.error.missing", names = names));
        }
        let of = |role: Role| self.packages.iter().flat_map(|p| p.entries).filter(move |e| e.role == role).map(|e| self.folder.join(e.target));
        let one = |role: Role| of(role).next().ok_or_else(|| t!("depth.files.error.platform"));
        Ok(DepthFiles { runtime: one(Role::Runtime)?, webgpu: one(Role::WebGpu)?, preload: of(Role::Preload).collect(), model: one(Role::Model)? })
    }

    /// Writes the files of a package whose SHA-256 has been checked.
    fn install(&self, package: &Package, bytes: Vec<u8>, cancel: &AtomicBool) -> Result<(), String> {
        for (e, content) in unpack(package, bytes)? {
            cancelled(cancel)?;
            // A valid file stays: it may be in use (Windows then refuses to replace it).
            if !self.valid(e) {
                write_atomic(&self.folder.join(e.target), &content)?;
            }
        }
        Ok(())
    }

    /// Downloads and installs what is missing. **Only after the agreement of the user.**
    /// `progress`: bytes received, out of the total to download.
    pub fn download(&self, fetch: Fetch<'_>, cancel: &AtomicBool, progress: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
        let missing = self.missing();
        let total = missing.iter().map(|p| p.size).sum();
        let mut before = 0;
        progress(0, total);
        for package in missing {
            let bytes = self.receive(package, fetch, cancel, &mut |n| progress(before + n, total))?;
            self.install(package, bytes, cancel)?;
            before += package.size;
            progress(before, total);
        }
        Ok(())
    }

    /// Content of a package, checked. What was received stays in a `.part` file until then, to
    /// resume after a cut.
    fn receive(&self, package: &Package, fetch: Fetch<'_>, cancel: &AtomicBool, progress: &mut dyn FnMut(u64)) -> Result<Vec<u8>, String> {
        let downloads = self.folder.join("downloads");
        let part = downloads.join(format!("{}.part", package.sha256));
        let error = write_error(&part);
        fs::create_dir_all(&downloads).map_err(&error)?;
        let mut have = fs::metadata(&part).map_or(0, |m| m.len());
        if have > package.size {
            have = 0;
        }
        if have < package.size {
            cancelled(cancel)?;
            let mut body = fetch(package.url, have)?;
            if body.from != have {
                have = 0;
            }
            cancelled(cancel)?;
            let mut file = OpenOptions::new().create(true).append(true).open(&part).map_err(&error)?;
            file.set_len(have).map_err(&error)?;
            let mut buffer = vec![0u8; 64 * 1024];
            while have < package.size {
                let n = match body.reader.read(&mut buffer) {
                    Ok(0) => return Err(t!("depth.files.error.interrupted", name = package.name)),
                    Ok(n) => n.min((package.size - have) as usize),
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => return Err(t!("update.error.download_interrupted", error = e)),
                };
                // Before the write: a thread left behind by a cancellation writes nothing more.
                cancelled(cancel)?;
                file.write_all(&buffer[..n]).map_err(&error)?;
                have += n as u64;
                progress(have);
            }
        }
        cancelled(cancel)?;
        let checked = read_exact(&part, package.size, package.sha256);
        // Good, it is about to be installed; bad, it must not be resumed.
        fs::remove_file(&part).map_err(&error)?;
        checked.ok_or_else(|| t!("depth.files.error.checksum", file = package.name))
    }

    /// Installs from local files, without network: `path` is a file or a folder. The packages, or
    /// the files they hold, are recognized by their SHA-256, whatever their names. An error says
    /// what is still missing.
    pub fn import(&self, path: &Path, cancel: &AtomicBool) -> Result<(), String> {
        let mut found = Vec::new();
        list(path, 0, &mut found).map_err(|e| t!("cli.error.read", path = path.display(), error = e))?;
        for (file, size) in found {
            cancelled(cancel)?;
            if let Some(p) = self.packages.iter().filter(|p| p.size == size).find(|p| read_exact(&file, size, p.sha256).is_some())
                && let Some(bytes) = read_exact(&file, size, p.sha256)
            {
                self.install(p, bytes, cancel)?;
                continue;
            }
            for e in self.packages.iter().flat_map(|p| p.entries).filter(|e| e.size == size) {
                if let Some(bytes) = read_exact(&file, size, e.sha256)
                    && !self.valid(e)
                {
                    write_atomic(&self.folder.join(e.target), &bytes)?;
                }
            }
        }
        let missing = self.missing();
        if missing.is_empty() {
            return Ok(());
        }
        let names = missing.iter().map(|p| p.url.rsplit('/').next().unwrap_or(p.name)).collect::<Vec<_>>().join(", ");
        Err(t!("depth.files.error.not_found", path = path.display(), names = names))
    }
}

/// Files of `path`, with their size. Links to folders are not followed.
fn list(path: &Path, depth: u32, found: &mut Vec<(PathBuf, u64)>) -> std::io::Result<()> {
    const MOST: usize = 20_000;
    let meta = fs::metadata(path)?;
    if meta.is_file() {
        found.push((path.to_path_buf(), meta.len()));
        return Ok(());
    }
    for item in fs::read_dir(path)? {
        let Ok(item) = item else { continue };
        let Ok(kind) = item.file_type() else { continue };
        if found.len() < MOST && (!kind.is_dir() || depth < 4) && !(kind.is_symlink() && item.path().is_dir()) {
            // An unreadable subfolder does not hide the others.
            let _ = list(&item.path(), depth + 1, found);
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    fn leak(s: String) -> &'static str {
        Box::leak(s.into_boxed_str())
    }

    fn package(name: &'static str, format: Format, bytes: &[u8], entries: Vec<Entry>) -> Package {
        Package {
            name,
            licence: "MIT",
            url: leak(format!("https://example.org/{name}")),
            format,
            size: bytes.len() as u64,
            sha256: leak(sha256_hex(bytes)),
            entries: Box::leak(entries.into_boxed_slice()),
        }
    }

    fn file(role: Role, source: &'static str, target: &'static str, content: &[u8]) -> Entry {
        entry(role, source, target, content.len() as u64, leak(sha256_hex(content)))
    }

    /// A tar.gz with an ordinary file and two entries that aim outside.
    fn tgz() -> Vec<u8> {
        let mut b = tar::Builder::new(flate2::write::GzEncoder::new(vec![], flate2::Compression::fast()));
        for (path, content) in [("../../evil.so", &b"evil"[..]), ("/tmp/projekt-evil", b"evil"), ("lib/run.so", b"runtime")] {
            let mut h = tar::Header::new_gnu();
            // Written by hand: `set_path` refuses such names.
            h.as_mut_bytes()[..path.len()].copy_from_slice(path.as_bytes());
            h.set_size(content.len() as u64);
            h.set_mode(0o777);
            h.set_cksum();
            b.append(&h, content).unwrap();
        }
        b.into_inner().unwrap().finish().unwrap()
    }

    fn zip(name: &str, content: &[u8]) -> Vec<u8> {
        let mut z = ::zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (n, c) in [("../evil.dll", &b"evil"[..]), (name, content)] {
            z.start_file(n, ::zip::write::SimpleFileOptions::default()).unwrap();
            z.write_all(c).unwrap();
        }
        z.finish().unwrap().into_inner()
    }

    struct Setup {
        root: PathBuf,
        store: Store,
        bodies: Vec<(&'static str, Vec<u8>)>,
    }

    impl Drop for Setup {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    fn setup(name: &str) -> Setup {
        let root = std::env::temp_dir().join(format!("projekt-depth-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        let (a, b, c) = (tgz(), zip("gpu/plug.so", b"plugin"), vec![7u8; 200_000]);
        let packages = vec![
            package("run.tgz", Format::TarGz, &a, vec![file(Role::Runtime, "lib/run.so", "run/run.so", b"runtime")]),
            package("plug.whl", Format::Zip, &b, vec![file(Role::WebGpu, "gpu/plug.so", "gpu/plug.so", b"plugin")]),
            package("model.onnx", Format::Plain, &c, vec![file(Role::Model, "", "model/m.onnx", &c)]),
        ];
        let bodies = packages.iter().map(|p| p.url).zip([a, b, c]).collect();
        let store = Store { folder: root.join("store"), packages: Box::leak(packages.into_boxed_slice()), verified: Arc::default() };
        Setup { store, root, bodies }
    }

    impl Setup {
        fn body(&self, url: &str) -> &[u8] {
            &self.bodies.iter().find(|(u, _)| *u == url).unwrap().1
        }

        fn serve(&self, url: &str, from: u64) -> Result<Body, String> {
            Ok(Body { from, reader: Box::new(std::io::Cursor::new(self.body(url)[from as usize..].to_vec())) })
        }

        /// Every file of the folder of the store.
        fn installed(&self) -> Vec<String> {
            let mut v = Vec::new();
            let _ = list(&self.store.folder, 0, &mut v);
            let mut v: Vec<_> = v.iter().map(|(p, _)| p.strip_prefix(&self.store.folder).unwrap().to_string_lossy().replace('\\', "/")).collect();
            v.sort();
            v
        }
    }

    const GO: AtomicBool = AtomicBool::new(false);

    #[test]
    fn a_download_is_checked_unpacked_and_then_works_offline() {
        let s = setup("ok");
        assert!(s.store.files().is_err());
        assert_eq!(s.store.missing().len(), 3);
        let mut last = (0, 0);
        s.store.download(&|u, f| s.serve(u, f), &GO, &mut |n, t| last = (n, t)).unwrap();
        let total: u64 = s.store.packages.iter().map(|p| p.size).sum();
        assert_eq!(last, (total, total));
        // Only the listed entries, under the listed names: nothing outside, nothing left over.
        assert_eq!(s.installed(), ["gpu/plug.so", "model/m.onnx", "run/run.so"]);
        assert!(!s.root.join("evil.so").exists() && !s.root.join("evil.dll").exists() && !Path::new("/tmp/projekt-evil").exists());
        assert_eq!(s.store.files().unwrap().model, s.store.folder.join("model/m.onnx"));
        // Nothing is asked to the network any more.
        s.store.download(&|_, _| panic!("no network"), &GO, &mut |_, _| ()).unwrap();
        // A file altered afterwards is refused, and only its package comes again.
        fs::write(s.store.folder.join("run/run.so"), b"RUNTIME").unwrap();
        assert!(s.store.files().is_err());
        assert_eq!(s.store.missing().iter().map(|p| p.name).collect::<Vec<_>>(), ["run.tgz"]);
    }

    /// Files read in full by this thread so far.
    fn reads() -> usize {
        READS.with(std::cell::Cell::get)
    }

    #[test]
    fn a_changed_file_is_read_again_and_an_unchanged_one_is_not() {
        let s = setup("stamps");
        s.store.download(&|u, f| s.serve(u, f), &GO, &mut |_, _| ()).unwrap();
        assert!(s.store.missing().is_empty());
        let model = s.store.folder.join("model/m.onnx");
        let date = fs::metadata(&model).unwrap().modified().unwrap();
        let mut altered = s.body(s.store.packages[2].url).to_vec();
        altered[0] ^= 1;
        // Same size, and the date put back by hand (a restored backup): the change time still
        // shows that the file was written, so it is read again and refused.
        #[cfg(unix)]
        {
            fs::write(&model, &altered).unwrap();
            File::options().write(true).open(&model).unwrap().set_modified(date).unwrap();
            assert_eq!(s.store.missing().iter().map(|p| p.name).collect::<Vec<_>>(), ["model.onnx"]);
        }
        // Back to the right bytes, with a new date: checked again, and accepted again.
        fs::write(&model, s.body(s.store.packages[2].url)).unwrap();
        File::options().write(true).open(&model).unwrap().set_modified(date + Duration::from_secs(120)).unwrap();
        assert!(s.store.missing().is_empty());
        // Nothing changed: nothing is read again, by this store or by a clone of it.
        let other = s.store.clone();
        let before = reads();
        assert!(s.store.missing().is_empty() && other.missing().is_empty());
        assert_eq!(reads(), before, "an unchanged file must not be read again");
        // A file that is gone is missing, and not kept as verified.
        fs::remove_file(&model).unwrap();
        assert_eq!(s.store.missing().len(), 1);
    }

    #[test]
    fn two_stores_opened_on_the_same_folder_do_not_read_an_unchanged_file_again() {
        let s = setup("shared");
        s.store.download(&|u, f| s.serve(u, f), &GO, &mut |_, _| ()).unwrap();
        // What `Store::open` gives, for a folder: the process-wide checks.
        let (folder, packages) = (s.store.folder.clone(), s.store.packages);
        let first = Store::at(folder.clone(), packages, VERIFIED.clone());
        let second = Store::at(folder.clone(), packages, VERIFIED.clone());
        let before = reads();
        assert!(first.missing().is_empty());
        assert_eq!(reads() - before, 3, "the first store reads every file once");
        let before = reads();
        assert!(second.missing().is_empty());
        assert_eq!(reads(), before, "the second store must not read what the first one checked");
        // One file rewritten with the same size: only that file is read again, and refused.
        fs::write(folder.join("run/run.so"), b"RUNTIME").unwrap();
        let before = reads();
        assert_eq!(second.missing().iter().map(|p| p.name).collect::<Vec<_>>(), ["run.tgz"]);
        assert_eq!(reads() - before, 1);
        // A file replaced by another one, then removed: both seen by the next store.
        fs::write(folder.join("model/replacement.tmp"), s.body(packages[2].url)).unwrap();
        fs::rename(folder.join("model/replacement.tmp"), folder.join("model/m.onnx")).unwrap();
        fs::remove_file(folder.join("gpu/plug.so")).unwrap();
        let third = Store::at(folder.clone(), packages, VERIFIED.clone());
        assert_eq!(third.missing().iter().map(|p| p.name).collect::<Vec<_>>(), ["run.tgz", "plug.whl"]);
    }

    #[test]
    fn a_wrong_sha256_is_refused_and_not_resumed() {
        let s = setup("sha");
        let bad = |u: &str, f: u64| {
            let mut b = s.body(u).to_vec();
            b[3] ^= 1;
            Ok(Body { from: f, reader: Box::new(std::io::Cursor::new(b[f as usize..].to_vec())) as Box<dyn Read> })
        };
        assert!(s.store.download(&bad, &GO, &mut |_, _| ()).is_err());
        assert_eq!(s.installed(), Vec::<String>::new());
        // A good archive that holds another file than the one announced.
        let wrong = zip("gpu/plug.so", b"PLUGIN");
        let p = package("w", Format::Zip, &wrong, vec![file(Role::WebGpu, "gpu/plug.so", "gpu/plug.so", b"plugin")]);
        assert!(unpack(&p, wrong).is_err());
    }

    #[test]
    fn a_cut_download_resumes_where_it_stopped() {
        let s = setup("resume");
        let asked = RefCell::new(Vec::new());
        // Every connection breaks after 70 000 bytes.
        let cut = |u: &str, f: u64| {
            asked.borrow_mut().push(f);
            Ok(Body { from: f, reader: Box::new(std::io::Cursor::new(s.body(u)[f as usize..].to_vec()).take(70_000)) as Box<dyn Read> })
        };
        assert!(s.store.download(&cut, &GO, &mut |_, _| ()).is_err());
        assert!(s.store.download(&cut, &GO, &mut |_, _| ()).is_err());
        s.store.download(&cut, &GO, &mut |_, _| ()).unwrap();
        assert_eq!(*asked.borrow(), [0, 0, 0, 70_000, 140_000]);
        assert!(s.store.files().is_ok());
        // A server that cannot resume starts again from the beginning.
        let s = setup("restart");
        let model = &s.store.packages[2];
        let part = s.store.folder.join("downloads").join(format!("{}.part", model.sha256));
        fs::create_dir_all(part.parent().unwrap()).unwrap();
        fs::write(&part, vec![9u8; 1000]).unwrap();
        s.store.download(&|u, _| s.serve(u, 0), &GO, &mut |_, _| ()).unwrap();
        assert!(s.store.files().is_ok());
    }

    #[test]
    fn a_cancelled_download_installs_nothing_more() {
        let s = setup("cancel");
        let cancel = AtomicBool::new(false);
        let r = s.store.download(&|u, f| s.serve(u, f), &cancel, &mut |n, _| {
            if n > 0 {
                cancel.store(true, Ordering::Relaxed);
            }
        });
        assert_eq!(r, Err(t!("depth.error.cancelled")));
        assert!(s.installed().iter().all(|f| f.ends_with(".part")), "{:?}", s.installed());
    }

    #[test]
    fn local_files_are_recognized_by_their_content() {
        let s = setup("local");
        let local = s.root.join("usb/sub");
        fs::create_dir_all(&local).unwrap();
        fs::write(local.join("renamed.bin"), s.body(s.store.packages[0].url)).unwrap();
        fs::write(local.join("plug.so"), b"plugin").unwrap();
        fs::write(local.join("fake.so"), b"PLUGIN").unwrap();
        let error = s.store.import(&s.root.join("usb"), &GO).unwrap_err();
        assert!(error.contains("model.onnx") && !error.contains("run.tgz") && !error.contains("plug.whl"), "{error}");
        fs::write(local.join("m"), s.body(s.store.packages[2].url)).unwrap();
        s.store.import(&s.root.join("usb"), &GO).unwrap();
        assert!(s.store.files().is_ok());
        assert!(s.store.import(&s.root.join("nowhere"), &GO).is_err());
    }

    #[test]
    fn the_catalog_is_pinned_and_official() {
        for list in [&LINUX, &WINDOWS] {
            for p in list {
                assert!(["github.com", "files.pythonhosted.org", "huggingface.co"].contains(&p.host()), "{}", p.host());
                assert!(crate::update::network::url_allowed(p.url).is_ok());
                for (sha, size) in p.entries.iter().map(|e| (e.sha256, e.size)).chain([(p.sha256, p.size)]) {
                    assert!(sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()) && size > 0);
                }
                for e in p.entries {
                    assert!(Path::new(e.target).components().all(|c| matches!(c, std::path::Component::Normal(_))));
                }
            }
            for role in [Role::Runtime, Role::WebGpu, Role::Model] {
                assert_eq!(list.iter().flat_map(|p| p.entries).filter(|e| e.role == role).count(), 1);
            }
        }
    }
}
