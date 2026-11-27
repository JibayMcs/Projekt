//! Décodeur vidéo ffmpeg avec accélération matérielle (feature `ffmpeg`).
//!
//! Chaîne : fichier -> paquets -> décodeur (matériel si possible) -> image GPU ->
//! `av_hwframe_transfer_data` -> image système -> swscale -> RGBA ou NV12 compact.
//! Si l'accélérateur échoue (création du contexte, `get_format`, premier décodage), le
//! décodeur retombe sur le logiciel et le signale dans [`StreamInfo::notes`].

use std::ffi::{CString, c_int, c_void};
use std::path::Path;
use std::ptr;
use std::sync::Once;

use ff::ffi;
use ff::format::Pixel;
use ff::software::scaling;
use ff::util::frame::video::Video as AvFrame;
use ffmpeg_next as ff;

use crate::{FrameFormat, HwBackend, VideoError, VideoFrame};

fn err(e: impl std::fmt::Display) -> VideoError {
    VideoError::Ffmpeg(e.to_string())
}

fn init_ffmpeg() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        let _ = ff::init();
        ff::util::log::set_level(ff::util::log::Level::Error);
    });
}

/// Étapes de traitement d'une image, pour mesurer chaque coût séparément.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeStage {
    /// Décodage seul : l'image reste en mémoire GPU avec un accélérateur.
    Decode,
    /// Décodage puis transfert GPU vers mémoire système.
    Transfer,
    /// Décodage, transfert et conversion en format de sortie.
    Convert,
}

/// Réglages d'ouverture.
#[derive(Clone, Copy, Debug)]
pub struct DecoderOptions {
    pub hw: HwBackend,
    /// Format des images rendues par [`VideoDecoder::next_frame`].
    pub output: FrameFormat,
    /// Retomber sur le logiciel si l'accélérateur échoue (sinon l'ouverture échoue).
    pub allow_software_fallback: bool,
}

impl Default for DecoderOptions {
    fn default() -> Self {
        DecoderOptions { hw: HwBackend::Auto, output: FrameFormat::Rgba, allow_software_fallback: true }
    }
}

/// Description du flux ouvert.
#[derive(Clone, Debug)]
pub struct StreamInfo {
    pub codec: String,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    /// Durée en secondes (0 si le conteneur ne la donne pas).
    pub duration: f64,
    /// Accélérateur réellement utilisé (`Aucun` pour le logiciel).
    pub backend: HwBackend,
    /// Format des images à la sortie du décodeur (ex. `CUDA`, `YUV420P`).
    pub decoder_format: String,
    /// Format des images après transfert vers la mémoire système (ex. `NV12`).
    pub system_format: String,
    /// Raisons des échecs d'accélérateurs et replis éventuels.
    pub notes: Vec<String>,
}

/// Type de périphérique et format de pixels matériel ffmpeg pour un accélérateur.
fn hw_params(b: HwBackend) -> Option<(ffi::AVHWDeviceType, ffi::AVPixelFormat)> {
    match b {
        HwBackend::Cuda => Some((ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_CUDA, ffi::AVPixelFormat::AV_PIX_FMT_CUDA)),
        HwBackend::D3d11va => Some((ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_D3D11VA, ffi::AVPixelFormat::AV_PIX_FMT_D3D11)),
        HwBackend::Vaapi => Some((ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI, ffi::AVPixelFormat::AV_PIX_FMT_VAAPI)),
        HwBackend::Auto | HwBackend::Aucun => None,
    }
}

/// Ordre d'essai de `Auto` selon la plateforme.
fn ordre_auto() -> &'static [HwBackend] {
    if cfg!(windows) {
        &[HwBackend::D3d11va, HwBackend::Cuda]
    } else {
        &[HwBackend::Cuda, HwBackend::Vaapi]
    }
}

/// Callback `get_format` : accepte uniquement le format matériel demandé (stocké dans
/// `opaque`). Renvoyer `NONE` fait échouer l'ouverture, ce qui déclenche le repli logiciel.
unsafe extern "C" fn choisir_format(
    ctx: *mut ffi::AVCodecContext,
    formats: *const ffi::AVPixelFormat,
) -> ffi::AVPixelFormat {
    unsafe {
        let voulu = (*ctx).opaque as isize as c_int;
        let mut p = formats;
        while *p != ffi::AVPixelFormat::AV_PIX_FMT_NONE {
            if *p as c_int == voulu {
                return *p;
            }
            p = p.add(1);
        }
        ffi::AVPixelFormat::AV_PIX_FMT_NONE
    }
}

/// Vérifie que le codec sait travailler avec ce périphérique (hwaccel via contexte matériel).
fn codec_supporte(codec: *const ffi::AVCodec, dev: ffi::AVHWDeviceType) -> bool {
    let mut i = 0;
    loop {
        let cfg = unsafe { ffi::avcodec_get_hw_config(codec, i) };
        if cfg.is_null() {
            return false;
        }
        let cfg = unsafe { &*cfg };
        // AV_CODEC_HW_CONFIG_METHOD_HW_DEVICE_CTX == 1
        if cfg.device_type == dev && (cfg.methods & 1) != 0 {
            return true;
        }
        i += 1;
    }
}

/// Crée le contexte matériel. Pour VAAPI, essaie aussi le nœud DRM explicite.
fn creer_peripherique(dev: ffi::AVHWDeviceType) -> Result<*mut ffi::AVBufferRef, String> {
    let mut candidats: Vec<Option<CString>> = vec![None];
    if dev == ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI {
        candidats.push(Some(CString::new("/dev/dri/renderD128").unwrap()));
    }
    let mut dernier = 0;
    for c in candidats {
        let mut buf: *mut ffi::AVBufferRef = ptr::null_mut();
        let nom = c.as_ref().map_or(ptr::null(), |s| s.as_ptr());
        let r = unsafe { ffi::av_hwdevice_ctx_create(&mut buf, dev, nom, ptr::null_mut(), 0) };
        if r >= 0 {
            return Ok(buf);
        }
        dernier = r;
    }
    Err(format!("av_hwdevice_ctx_create a échoué : {}", ff::Error::from(dernier)))
}

/// Décodeur d'un fichier vidéo.
pub struct VideoDecoder {
    input: ff::format::context::Input,
    decoder: ff::decoder::Video,
    stream_index: usize,
    time_base: f64,
    /// Début du flux dans sa base de temps (retranché des horodatages).
    start_pts: i64,
    info: StreamInfo,
    output: FrameFormat,
    frame: AvFrame,
    sw_frame: AvFrame,
    /// Vrai si `frame` est une image GPU (à transférer).
    on_gpu: bool,
    /// Vrai si `sw_frame` contient le transfert de `frame`.
    downloaded: bool,
    /// Une image déjà décodée (amorçage) attend d'être consommée.
    pending: bool,
    eof_sent: bool,
    scaler: Option<(scaling::Context, (Pixel, u32, u32, Pixel))>,
    hw_device: *mut ffi::AVBufferRef,
}

// Le décodeur est utilisé depuis un seul fil à la fois ; les pointeurs ffmpeg ne sont
// pas partagés.
unsafe impl Send for VideoDecoder {}

impl Drop for VideoDecoder {
    fn drop(&mut self) {
        if !self.hw_device.is_null() {
            unsafe { ffi::av_buffer_unref(&mut self.hw_device) };
        }
    }
}

impl VideoDecoder {
    /// Ouvre `chemin` en essayant l'accélérateur demandé, puis le logiciel si permis.
    pub fn open(chemin: impl AsRef<Path>, opts: DecoderOptions) -> Result<Self, VideoError> {
        init_ffmpeg();
        let chemin = chemin.as_ref();
        let mut candidats: Vec<HwBackend> = match opts.hw {
            HwBackend::Auto => ordre_auto().to_vec(),
            HwBackend::Aucun => vec![HwBackend::Aucun],
            b => vec![b],
        };
        if opts.hw == HwBackend::Auto || (opts.hw != HwBackend::Aucun && opts.allow_software_fallback) {
            candidats.push(HwBackend::Aucun);
        }
        let mut notes = Vec::new();
        let n = candidats.len();
        for (i, b) in candidats.into_iter().enumerate() {
            match Self::ouvrir_avec(chemin, b, opts.output) {
                Ok(mut d) => {
                    if !notes.is_empty() {
                        notes.push("repli sur le décodage logiciel".to_string());
                    }
                    notes.append(&mut d.info.notes);
                    d.info.notes = notes;
                    return Ok(d);
                }
                Err(e) => {
                    if i + 1 == n {
                        return Err(if notes.is_empty() { e } else { err(format!("{e} ({})", notes.join(" ; "))) });
                    }
                    notes.push(format!("{b} : {e}"));
                }
            }
        }
        Err(VideoError::AucunFluxVideo)
    }

    fn ouvrir_avec(chemin: &Path, backend: HwBackend, output: FrameFormat) -> Result<Self, VideoError> {
        let input = ff::format::input(&chemin).map_err(err)?;
        let (stream_index, time_base, fps, params, start_pts) = {
            let s = input.streams().best(ff::media::Type::Video).ok_or(VideoError::AucunFluxVideo)?;
            let debut = s.start_time();
            let debut = if debut == ffi::AV_NOPTS_VALUE { 0 } else { debut };
            (s.index(), f64::from(s.time_base()), f64::from(s.avg_frame_rate()), s.parameters(), debut)
        };
        let duration = {
            let d = input.duration();
            if d > 0 { d as f64 / ffi::AV_TIME_BASE as f64 } else { 0.0 }
        };
        let mut ctx = ff::codec::context::Context::from_parameters(params).map_err(err)?;
        let mut hw_device: *mut ffi::AVBufferRef = ptr::null_mut();
        unsafe {
            let p = ctx.as_mut_ptr();
            match hw_params(backend) {
                Some((dev, fmt)) => {
                    let codec = ff::decoder::find(ctx.id()).ok_or_else(|| err("codec introuvable"))?;
                    if !codec_supporte(codec.as_ptr(), dev) {
                        return Err(VideoError::AccelerateurIndisponible(
                            backend,
                            "codec non pris en charge par cet accélérateur".into(),
                        ));
                    }
                    hw_device = creer_peripherique(dev).map_err(|m| VideoError::AccelerateurIndisponible(backend, m))?;
                    (*p).hw_device_ctx = ffi::av_buffer_ref(hw_device);
                    (*p).opaque = fmt as c_int as isize as *mut c_void;
                    (*p).get_format = Some(choisir_format);
                }
                None => {
                    // Logiciel : tous les coeurs (threads d'images et de tranches).
                    (*p).thread_count = 0;
                    (*p).thread_type = 3;
                }
            }
        }
        let decoder = match ctx.decoder().video() {
            Ok(d) => d,
            Err(e) => {
                if !hw_device.is_null() {
                    unsafe { ffi::av_buffer_unref(&mut hw_device) };
                }
                return Err(err(e));
            }
        };
        let info = StreamInfo {
            codec: format!("{:?}", decoder.id()).to_lowercase(),
            width: decoder.width(),
            height: decoder.height(),
            fps,
            duration,
            backend,
            decoder_format: String::new(),
            system_format: String::new(),
            notes: Vec::new(),
        };
        let mut d = VideoDecoder {
            input,
            decoder,
            stream_index,
            time_base,
            start_pts,
            info,
            output,
            frame: AvFrame::empty(),
            sw_frame: AvFrame::empty(),
            on_gpu: false,
            downloaded: false,
            pending: false,
            eof_sent: false,
            scaler: None,
            hw_device,
        };
        // Amorçage : décode la première image pour valider l'accélérateur (l'échec est
        // détecté ici plutôt qu'en plein milieu de la lecture).
        if backend != HwBackend::Aucun {
            if !d.advance()? {
                return Err(err("aucune image décodée"));
            }
            if !d.on_gpu {
                return Err(VideoError::AccelerateurIndisponible(backend, "le décodeur a rendu des images système".into()));
            }
            d.pending = true;
        }
        Ok(d)
    }

    pub fn info(&self) -> &StreamInfo {
        &self.info
    }

    /// Décode l'image suivante dans le décodeur sans la rapatrier. `false` en fin de fichier.
    pub fn advance(&mut self) -> Result<bool, VideoError> {
        if self.pending {
            self.pending = false;
            return Ok(true);
        }
        self.downloaded = false;
        loop {
            match self.decoder.receive_frame(&mut self.frame) {
                Ok(()) => {
                    let fmt = unsafe { (*self.frame.as_ptr()).format };
                    self.on_gpu = Some(fmt) == hw_params(self.info.backend).map(|(_, f)| f as c_int);
                    if self.info.decoder_format.is_empty() {
                        self.info.decoder_format = format!("{:?}", self.frame.format());
                    }
                    return Ok(true);
                }
                Err(ff::Error::Other { errno }) if errno == ff::error::EAGAIN => {}
                Err(ff::Error::Eof) => return Ok(false),
                Err(e) => return Err(err(e)),
            }
            if self.eof_sent {
                return Ok(false);
            }
            let mut paquet = ff::Packet::empty();
            match paquet.read(&mut self.input) {
                Ok(()) => {
                    if paquet.stream() == self.stream_index {
                        self.decoder.send_packet(&paquet).map_err(err)?;
                    }
                }
                Err(ff::Error::Eof) => {
                    self.decoder.send_eof().map_err(err)?;
                    self.eof_sent = true;
                }
                Err(e) => return Err(err(e)),
            }
        }
    }

    /// Rapatrie l'image courante en mémoire système (sans effet si déjà en mémoire système).
    pub fn download(&mut self) -> Result<(), VideoError> {
        if !self.on_gpu || self.downloaded {
            return Ok(());
        }
        unsafe {
            ffi::av_frame_unref(self.sw_frame.as_mut_ptr());
            let r = ffi::av_hwframe_transfer_data(self.sw_frame.as_mut_ptr(), self.frame.as_ptr(), 0);
            if r < 0 {
                return Err(err(format!("av_hwframe_transfer_data : {}", ff::Error::from(r))));
            }
        }
        self.downloaded = true;
        if self.info.system_format.is_empty() {
            self.info.system_format = format!("{:?}", self.sw_frame.format());
        }
        Ok(())
    }

    /// Horodatage de l'image courante en secondes, depuis le début du flux.
    pub fn pts_courant(&self) -> Option<f64> {
        let p = unsafe { (*self.frame.as_ptr()).best_effort_timestamp };
        (p != ffi::AV_NOPTS_VALUE).then(|| (p - self.start_pts) as f64 * self.time_base)
    }

    /// Se place sur l'image clé qui précède `secondes` : les images suivantes sont celles du
    /// décodeur depuis ce point (l'appelant écarte celles qui précèdent la cible).
    pub fn seek(&mut self, secondes: f64) -> Result<(), VideoError> {
        let debut_conteneur = unsafe { (*self.input.as_ptr()).start_time };
        let debut_conteneur = if debut_conteneur == ffi::AV_NOPTS_VALUE { 0 } else { debut_conteneur };
        let ts = (secondes.max(0.0) * ffi::AV_TIME_BASE as f64) as i64 + debut_conteneur;
        self.input.seek(ts, ..ts).map_err(err)?;
        self.decoder.flush();
        self.eof_sent = false;
        self.pending = false;
        self.downloaded = false;
        Ok(())
    }

    /// Convertit l'image courante dans le format de sortie (la rapatrie au besoin).
    pub fn convert(&mut self) -> Result<VideoFrame, VideoError> {
        self.download()?;
        let src = if self.on_gpu { &self.sw_frame } else { &self.frame };
        let (w, h, src_fmt) = (src.width(), src.height(), src.format());
        if self.info.system_format.is_empty() {
            self.info.system_format = format!("{src_fmt:?}");
        }
        let dst_fmt = match self.output {
            FrameFormat::Rgba => Pixel::RGBA,
            FrameFormat::Nv12 => Pixel::NV12,
        };
        let pts = self.pts_courant();
        // Plage : les formats « yuvj » sont en plage complète d'office ; sinon l'étiquette
        // de l'image fait foi.
        let source_complete = matches!(src_fmt, Pixel::YUVJ420P | Pixel::YUVJ422P | Pixel::YUVJ444P | Pixel::YUVJ440P)
            || src.color_range() == ff::color::Range::JPEG;
        if src_fmt == dst_fmt {
            return Ok(VideoFrame {
                width: w,
                height: h,
                format: self.output,
                pts_secondes: pts,
                plage_complete: source_complete,
                data: compacter(src, self.output),
            });
        }
        // swscale ramène les formats « yuvj » en plage limitée ; une image étiquetée
        // plage complète sous un format ordinaire garde ses valeurs telles quelles.
        let plage_complete = source_complete && !matches!(src_fmt, Pixel::YUVJ420P | Pixel::YUVJ422P | Pixel::YUVJ444P | Pixel::YUVJ440P);
        let cle = (src_fmt, w, h, dst_fmt);
        if self.scaler.as_ref().is_none_or(|(_, k)| *k != cle) {
            let s = scaling::Context::get(src_fmt, w, h, dst_fmt, w, h, scaling::Flags::BILINEAR).map_err(err)?;
            self.scaler = Some((s, cle));
        }
        let mut dst = AvFrame::new(dst_fmt, w, h);
        self.scaler.as_mut().unwrap().0.run(src, &mut dst).map_err(err)?;
        Ok(VideoFrame { width: w, height: h, format: self.output, pts_secondes: pts, plage_complete, data: compacter(&dst, self.output) })
    }

    /// Image suivante complète (décodage, transfert, conversion). `None` en fin de fichier.
    pub fn next_frame(&mut self) -> Result<Option<VideoFrame>, VideoError> {
        if !self.advance()? {
            return Ok(None);
        }
        self.convert().map(Some)
    }
}

/// Copie les plans d'une image ffmpeg en un tampon sans remplissage de lignes.
fn compacter(f: &AvFrame, format: FrameFormat) -> Vec<u8> {
    let (w, h) = (f.width() as usize, f.height() as usize);
    let mut out = Vec::with_capacity(format.taille(w as u32, h as u32));
    let mut plan = |idx: usize, largeur_octets: usize, lignes: usize| {
        let (data, stride) = (f.data(idx), f.stride(idx));
        for y in 0..lignes {
            out.extend_from_slice(&data[y * stride..y * stride + largeur_octets]);
        }
    };
    match format {
        FrameFormat::Rgba => plan(0, w * 4, h),
        FrameFormat::Nv12 => {
            plan(0, w, h);
            plan(1, w.div_ceil(2) * 2, h.div_ceil(2));
        }
    }
    out
}
