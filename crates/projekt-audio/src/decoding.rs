//! Decoding of an audio file (mp3, wav, flac, ogg) in memory, in pure Rust (symphonia): no system
//! library, so cross-compiling to Windows has nothing more to provide.

use std::fs::File;
use std::path::Path;

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

/// A decoded file: stereo frames as floats, at the sample rate of the file.
pub struct Track {
    pub sample_rate: u32,
    /// One frame = (left, right). A mono file is duplicated on both channels, a file with more
    /// than two channels keeps its first two.
    pub frames: Vec<[f32; 2]>,
}

impl Track {
    /// Duration in seconds.
    pub fn duration(&self) -> f64 {
        self.frames.len() as f64 / f64::from(self.sample_rate.max(1))
    }

    /// Frame `i` mixed down to mono (for the analysis).
    pub fn mono(&self, i: usize) -> f32 {
        self.frames.get(i).map_or(0.0, |[l, r]| 0.5 * (l + r))
    }
}

/// Decodes the whole file. Errors are texts of the catalog, ready to be displayed.
pub fn decode_file(path: &Path) -> Result<Track, String> {
    let file = File::open(path).map_err(|e| projekt_i18n::t!("audio.decode.read_failed", path = path.display(), e = e))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let format_opts = FormatOptions { enable_gapless: true, ..Default::default() };
    let probed = symphonia::default::get_probe()
        .format(&hint, stream, &format_opts, &MetadataOptions::default())
        .map_err(|e| projekt_i18n::t!("audio.decode.unknown_format", e = e))?;
    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| projekt_i18n::t!("audio.decode.no_track"))?;
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| projekt_i18n::t!("audio.decode.unsupported_codec", e = e))?;

    let mut sample_rate = track.codec_params.sample_rate.unwrap_or(0);
    let mut frames: Vec<[f32; 2]> = Vec::new();
    let mut buffer: Option<SampleBuffer<f32>> = None;
    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(Error::ResetRequired) => break,
            Err(e) => return Err(projekt_i18n::t!("audio.decode.interrupted", e = e)),
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // Corrupted packet: skip it, the rest of the file stays readable.
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(projekt_i18n::t!("audio.decode.failed", e = e)),
        };
        let spec = *decoded.spec();
        sample_rate = spec.rate;
        let channels = spec.channels.count().max(1);
        let capacity = decoded.capacity() as u64;
        if buffer.as_ref().is_none_or(|b| (b.capacity() as u64) < capacity * channels as u64) {
            buffer = Some(SampleBuffer::<f32>::new(capacity, spec));
        }
        let b = buffer.as_mut().expect("buffer created just above");
        b.copy_interleaved_ref(decoded);
        for c in b.samples().chunks_exact(channels) {
            frames.push(if channels == 1 { [c[0], c[0]] } else { [c[0], c[1]] });
        }
    }
    if frames.is_empty() || sample_rate == 0 {
        return Err(projekt_i18n::t!("audio.decode.no_samples"));
    }
    Ok(Track { sample_rate, frames })
}
