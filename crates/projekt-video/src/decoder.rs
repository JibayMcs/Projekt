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

use crate::{ChampMouvement, FrameFormat, HwBackend, Matrice, VideoError, VideoFrame};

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
    /// Format des images rendues par [`VideoDecoder::next_frame`]. `Nv12` (avec `natif`) est le
    /// chemin de rendu GPU : aucune conversion de couleur côté CPU, quel que soit le format source
    /// (8 bits 4:2:0 reconstitué en NV12, formats larges en [`FrameFormat::Yuv16`]). `Rgba`
    /// est réservé aux usages CPU explicites (sonde, tests) : c'est le seul cas où swscale convertit.
    pub output: FrameFormat,
    /// Retomber sur le logiciel si l'accélérateur échoue (sinon l'ouverture échoue).
    pub allow_software_fallback: bool,
    /// Avec `output = Nv12` : rendre les vidéos plus larges que du NV12 8 bits (10 bits et plus,
    /// chroma 4:2:2 ou 4:4:4 : HEVC Main 10, ProRes...) telles quelles en [`FrameFormat::Yuv16`],
    /// et les 8 bits 4:2:0 (YUV420P, YUVJ420P) en NV12 reconstitué par simple réarrangement des
    /// octets de chroma. Dans les deux cas, sans swscale : la conversion en RGB se fait dans un
    /// shader.
    pub natif: bool,
    /// Exporte les vecteurs de mouvement (`flags2 +export_mvs`, [`VideoFrame::mouvement`]).
    /// Décodage logiciel seulement : l'accélérateur demandé est alors ignoré.
    pub mouvement: bool,
}

impl Default for DecoderOptions {
    fn default() -> Self {
        DecoderOptions {
            hw: HwBackend::Auto,
            output: FrameFormat::Nv12,
            allow_software_fallback: true,
            natif: true,
            mouvement: false,
        }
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
    /// Rotation d'affichage annoncée par le conteneur, en degrés dans le sens inverse des
    /// aiguilles d'une montre (0, 90, 180 ou 270) : à appliquer à l'image décodée.
    pub rotation: i32,
    /// Rapport d'aspect d'un pixel (largeur / hauteur ; 1 pour des pixels carrés).
    pub sar: f64,
    /// Les vecteurs de mouvement sont exportés.
    pub mouvement: bool,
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
    natif: bool,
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
        let mut notes = Vec::new();
        let mut candidats: Vec<HwBackend> = match opts.hw {
            // Les vecteurs de mouvement n'existent qu'en décodage logiciel.
            _ if opts.mouvement => {
                if opts.hw != HwBackend::Aucun && opts.hw != HwBackend::Auto {
                    notes.push(format!("{} ignoré : les vecteurs de mouvement exigent le décodage logiciel", opts.hw));
                }
                vec![HwBackend::Aucun]
            }
            HwBackend::Auto => ordre_auto().to_vec(),
            HwBackend::Aucun => vec![HwBackend::Aucun],
            b => vec![b],
        };
        if !opts.mouvement && (opts.hw == HwBackend::Auto || (opts.hw != HwBackend::Aucun && opts.allow_software_fallback)) {
            candidats.push(HwBackend::Aucun);
        }
        let n = candidats.len();
        for (i, b) in candidats.into_iter().enumerate() {
            match Self::ouvrir_avec(chemin, b, opts) {
                Ok(mut d) => {
                    if !notes.is_empty() && !opts.mouvement {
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

    fn ouvrir_avec(chemin: &Path, backend: HwBackend, opts: DecoderOptions) -> Result<Self, VideoError> {
        let output = opts.output;
        let input = ff::format::input(&chemin).map_err(err)?;
        let (stream_index, time_base, fps, params, start_pts, rotation, sar) = {
            let s = input.streams().best(ff::media::Type::Video).ok_or(VideoError::AucunFluxVideo)?;
            let debut = s.start_time();
            let debut = if debut == ffi::AV_NOPTS_VALUE { 0 } else { debut };
            let mut fps = f64::from(s.avg_frame_rate());
            if !(fps > 0.0 && fps.is_finite()) {
                fps = f64::from(s.rate());
            }
            let sar = unsafe { (*s.as_ptr()).sample_aspect_ratio };
            let sar = if sar.num > 0 && sar.den > 0 { sar.num as f64 / sar.den as f64 } else { 1.0 };
            let rotation = s
                .side_data()
                .find(|d| d.kind() == ff::codec::packet::side_data::Type::DisplayMatrix)
                .map_or(0, |d| rotation_depuis_matrice(d.data()));
            (s.index(), f64::from(s.time_base()), fps, s.parameters(), debut, rotation, sar)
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
                    if opts.mouvement {
                        (*p).flags2 |= ffi::AV_CODEC_FLAG2_EXPORT_MVS as c_int;
                    }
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
            rotation,
            sar,
            mouvement: opts.mouvement && backend == HwBackend::Aucun,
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
            natif: opts.natif,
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
        let mouvement = if self.info.mouvement { Some(Box::new(champ_mouvement(&self.frame))) } else { None };
        let src = if self.on_gpu { &self.sw_frame } else { &self.frame };
        let (w, h, src_fmt) = (src.width(), src.height(), src.format());
        if self.info.system_format.is_empty() {
            self.info.system_format = format!("{src_fmt:?}");
        }
        let dst_fmt = match self.output {
            FrameFormat::Rgba => Pixel::RGBA,
            FrameFormat::Nv12 | FrameFormat::Yuv16 => Pixel::NV12,
        };
        let pts = self.pts_courant();
        let matrice = matrice_de(src);
        // Plage : les formats « yuvj » sont en plage complète d'office ; sinon l'étiquette
        // de l'image fait foi.
        let source_complete = matches!(src_fmt, Pixel::YUVJ420P | Pixel::YUVJ422P | Pixel::YUVJ444P | Pixel::YUVJ440P)
            || src.color_range() == ff::color::Range::JPEG;
        // Rendu GPU (`natif`) : aucune conversion de couleur côté CPU. Vidéo large (10 bits,
        // 4:2:2, 4:4:4) rendue telle quelle ; 8 bits 4:2:0 réarrangé en NV12 ; le reste suit
        // swscale.
        if self.natif && matches!(self.output, FrameFormat::Nv12 | FrameFormat::Yuv16) {
            if matches!(src_fmt, Pixel::YUV420P | Pixel::YUVJ420P) {
                let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
                return Ok(VideoFrame {
                    width: w,
                    height: h,
                    format: FrameFormat::Nv12,
                    pts_secondes: pts,
                    plage_complete: source_complete,
                    data: nv12_depuis_yuv420(src),
                    chroma_largeur: cw,
                    chroma_hauteur: ch,
                    unite: 256.0,
                    mouvement,
                    matrice,
                });
            }
            if let Some(n) = empaqueter_natif(src) {
                return Ok(VideoFrame {
                    width: w,
                    height: h,
                    format: FrameFormat::Yuv16,
                    pts_secondes: pts,
                    plage_complete: source_complete,
                    data: n.data,
                    chroma_largeur: n.cw,
                    chroma_hauteur: n.ch,
                    unite: n.unite,
                    mouvement,
                    matrice,
                });
            }
        }
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        if src_fmt == dst_fmt {
            return Ok(VideoFrame {
                width: w,
                height: h,
                format: self.output,
                pts_secondes: pts,
                plage_complete: source_complete,
                data: compacter(src, self.output),
                chroma_largeur: cw,
                chroma_hauteur: ch,
                unite: 256.0,
                mouvement,
                matrice,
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
        let sortie = if self.output == FrameFormat::Yuv16 { FrameFormat::Nv12 } else { self.output };
        Ok(VideoFrame {
            width: w,
            height: h,
            format: sortie,
            pts_secondes: pts,
            plage_complete,
            data: compacter(&dst, sortie),
            chroma_largeur: cw,
            chroma_hauteur: ch,
            unite: 256.0,
            mouvement,
            matrice,
        })
    }

    /// Image suivante complète (décodage, transfert, conversion). `None` en fin de fichier.
    pub fn next_frame(&mut self) -> Result<Option<VideoFrame>, VideoError> {
        if !self.advance()? {
            return Ok(None);
        }
        self.convert().map(Some)
    }
}

/// Reconstitue du NV12 (plan Y, puis UV entrelacé) à partir d'une image YUV 4:2:0 planaire 8 bits.
/// Aucune conversion de couleur : les octets de chroma sont seulement intercalés.
fn nv12_depuis_yuv420(src: &AvFrame) -> Vec<u8> {
    let (w, h) = (src.width() as usize, src.height() as usize);
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
    let mut out = vec![0u8; w * h + cw * 2 * ch];
    let (plan_y, plan_uv) = out.split_at_mut(w * h);
    for (r, ligne) in plan_y.chunks_exact_mut(w).enumerate() {
        ligne.copy_from_slice(&src.data(0)[r * src.stride(0)..][..w]);
    }
    for (r, ligne) in plan_uv.chunks_exact_mut(cw * 2).enumerate() {
        let lu = &src.data(1)[r * src.stride(1)..][..cw];
        let lv = &src.data(2)[r * src.stride(2)..][..cw];
        for ((d, u), v) in ligne.chunks_exact_mut(2).zip(lu).zip(lv) {
            d[0] = *u;
            d[1] = *v;
        }
    }
    out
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
        FrameFormat::Yuv16 => unreachable!("le format Yuv16 passe par empaqueter_natif"),
    }
    out
}

/// Matrice YUV annoncée par l'image (BT.709 par défaut, comme avant).
fn matrice_de(f: &AvFrame) -> Matrice {
    use ff::color::Space;
    match f.color_space() {
        Space::BT470BG | Space::SMPTE170M | Space::FCC | Space::SMPTE240M => Matrice::Bt601,
        Space::BT2020NCL | Space::BT2020CL => Matrice::Bt2020,
        _ => Matrice::Bt709,
    }
}

/// Rotation d'affichage (degrés, sens inverse des aiguilles, 0/90/180/270) d'une matrice
/// d'affichage ffmpeg (9 entiers de 32 bits). 0 si la donnée est invalide.
fn rotation_depuis_matrice(octets: &[u8]) -> i32 {
    if octets.len() < 36 {
        return 0;
    }
    let mut m = [0i32; 9];
    for (i, c) in octets.chunks_exact(4).take(9).enumerate() {
        m[i] = i32::from_ne_bytes([c[0], c[1], c[2], c[3]]);
    }
    let angle = unsafe { ffi::av_display_rotation_get(m.as_ptr()) };
    if !angle.is_finite() {
        return 0;
    }
    (((angle / 90.0).round() as i32).rem_euclid(4)) * 90
}

/// Champ de mouvement de l'image décodée (nul si le décodeur n'en a pas exporté : image
/// intra, ou format sans vecteurs).
fn champ_mouvement(f: &AvFrame) -> ChampMouvement {
    let mut champ = ChampMouvement::nul(f.width(), f.height());
    unsafe {
        let sd = ffi::av_frame_get_side_data(f.as_ptr(), ffi::AVFrameSideDataType::AV_FRAME_DATA_MOTION_VECTORS);
        if sd.is_null() || (*sd).data.is_null() {
            return champ;
        }
        let n = (*sd).size / std::mem::size_of::<ffi::AVMotionVector>();
        let vecteurs = std::slice::from_raw_parts((*sd).data as *const ffi::AVMotionVector, n);
        for v in vecteurs {
            let echelle = if v.motion_scale > 0 { v.motion_scale as f32 } else { 1.0 };
            // `src = dst + motion / echelle` : le contenu a donc bougé de `-motion` depuis une
            // référence passée, de `+motion` depuis une référence future.
            let signe = if v.source > 0 { 1.0 } else { -1.0 };
            let (dx, dy) = (signe * v.motion_x as f32 / echelle, signe * v.motion_y as f32 / echelle);
            // La position `dst` désigne le centre du bloc.
            let (bw, bh) = (v.w as i32, v.h as i32);
            champ.remplir(v.dst_x as i32 - bw / 2, v.dst_y as i32 - bh / 2, bw, bh, dx, dy);
        }
    }
    champ
}

/// Image « large » empaquetée en `Yuv16` : plan Y puis plan UV entrelacé, 16 bits petit-boutiens.
struct Natif {
    data: Vec<u8>,
    cw: u32,
    ch: u32,
    unite: f32,
}

/// Empaquette les formats YUV planaires de plus de 8 bits, ou de chroma autre que 4:2:0, ainsi
/// que P010 / P016 (matériel). `None` pour tout le reste (NV12, RGB...), qui suit le chemin
/// swscale vers NV12.
fn empaqueter_natif(src: &AvFrame) -> Option<Natif> {
    let fmt = src.format();
    let (w, h) = (src.width() as usize, src.height() as usize);
    if matches!(fmt, Pixel::P010LE | Pixel::P016LE) {
        // Y (16 bits) puis UV entrelacé (16 bits) : déjà dans la disposition voulue.
        let (cw, ch) = (w.div_ceil(2), h.div_ceil(2));
        let mut data = Vec::with_capacity(w * h * 2 + cw * ch * 4);
        for y in 0..h {
            data.extend_from_slice(&src.data(0)[y * src.stride(0)..][..w * 2]);
        }
        for y in 0..ch {
            data.extend_from_slice(&src.data(1)[y * src.stride(1)..][..cw * 4]);
        }
        // Valeurs alignées à gauche : 1,0 correspond à 65536.
        return Some(Natif { data, cw: cw as u32, ch: ch as u32, unite: 65536.0 });
    }
    let desc = unsafe { ffi::av_pix_fmt_desc_get(ffi::AVPixelFormat::from(fmt)).as_ref()? };
    let interdits = (ffi::AV_PIX_FMT_FLAG_BE | ffi::AV_PIX_FMT_FLAG_PAL | ffi::AV_PIX_FMT_FLAG_RGB) as u64;
    if desc.flags & interdits != 0
        || desc.flags & ffi::AV_PIX_FMT_FLAG_PLANAR as u64 == 0
        || desc.nb_components < 3
        || desc.comp[0].plane != 0
        || desc.comp[1].plane != 1
        || desc.comp[2].plane != 2
        || !cfg!(target_endian = "little")
    {
        return None;
    }
    let profondeur = desc.comp[0].depth;
    if !(8..=16).contains(&profondeur) {
        return None;
    }
    let (sx, sy) = (desc.log2_chroma_w as usize, desc.log2_chroma_h as usize);
    if profondeur == 8 && sx == 1 && sy == 1 {
        return None; // 8 bits 4:2:0 : réarrangé en NV12 (`nv12_depuis_yuv420`)
    }
    let large = profondeur > 8;
    let (cw, ch) = (w.div_ceil(1 << sx), h.div_ceil(1 << sy));
    let mut data = Vec::with_capacity(w * h * 2 + cw * ch * 4);
    let (y, u, v) = (src.data(0), src.data(1), src.data(2));
    let (sy_, su, sv) = (src.stride(0), src.stride(1), src.stride(2));
    for r in 0..h {
        let ligne = &y[r * sy_..];
        if large {
            data.extend_from_slice(&ligne[..w * 2]);
        } else {
            data.extend(ligne[..w].iter().flat_map(|&p| [p, 0]));
        }
    }
    for r in 0..ch {
        let (lu, lv) = (&u[r * su..], &v[r * sv..]);
        if large {
            for x in 0..cw {
                data.extend_from_slice(&lu[x * 2..x * 2 + 2]);
                data.extend_from_slice(&lv[x * 2..x * 2 + 2]);
            }
        } else {
            for x in 0..cw {
                data.extend_from_slice(&[lu[x], 0, lv[x], 0]);
            }
        }
    }
    Some(Natif { data, cw: cw as u32, ch: ch as u32, unite: (1u32 << profondeur) as f32 })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Image YUV 4:2:0 8 bits en 4K (3840x2160) avec des valeurs distinctes par plan.
    fn yuv420_4k() -> AvFrame {
        let (w, h) = (3840usize, 2160usize);
        let mut src = AvFrame::new(Pixel::YUV420P, w as u32, h as u32);
        for p in 0..3 {
            let (lw, lh) = if p == 0 { (w, h) } else { (w / 2, h / 2) };
            let stride = src.stride(p);
            let plan = src.data_mut(p);
            for y in 0..lh {
                for x in 0..lw {
                    plan[y * stride + x] = ((x * 7 + y * 3 + p * 50) % 256) as u8;
                }
            }
        }
        src
    }

    #[test]
    fn yuv420_8_bits_4k_se_reconstitue_en_nv12_sans_changer_les_valeurs() {
        let src = yuv420_4k();
        let (w, h) = (src.width() as usize, src.height() as usize);
        let nv = nv12_depuis_yuv420(&src);
        assert_eq!(nv.len(), FrameFormat::Nv12.taille(w as u32, h as u32));
        for y in 0..h {
            assert_eq!(&nv[y * w..(y + 1) * w], &src.data(0)[y * src.stride(0)..][..w], "plan Y, ligne {y}");
        }
        let uv = &nv[w * h..];
        for y in 0..h / 2 {
            for x in 0..w / 2 {
                let i = y * w + 2 * x;
                assert_eq!(uv[i], src.data(1)[y * src.stride(1) + x], "U {x},{y}");
                assert_eq!(uv[i + 1], src.data(2)[y * src.stride(2) + x], "V {x},{y}");
            }
        }
    }
}
