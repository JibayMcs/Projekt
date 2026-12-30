//! Images of the fades, beside the measurements of the project.

use std::fs::{self, OpenOptions};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};

use projekt_graph::camera_warp::Mask;
use projekt_i18n::t;

use super::super::measurement;

/// Writes the images in `folder` under new names, and gives them as the nodes read them, relative
/// to the project. Nothing is ever replaced: a set takes the first number none of its names has.
/// All of them are written, or none.
pub fn write(folder: &Path, masks: &[Option<Mask>]) -> Result<Vec<Option<String>>, String> {
    let images: Result<Vec<Option<Vec<u8>>>, String> = masks.iter().map(|m| m.as_ref().map(png).transpose()).collect();
    let images = images?;
    let failed = |e: io::Error| t!("calibration_warp.error.write", e = e);
    fs::create_dir_all(folder).map_err(failed)?;
    'numbers: for set in 1..10_000 {
        let mut written: Vec<PathBuf> = Vec::new();
        let mut names = Vec::new();
        for (i, image) in images.iter().enumerate() {
            let Some(bytes) = image else {
                names.push(None);
                continue;
            };
            let path = folder.join(format!("{}.png", t!("calibration_warp.file.fade", set = set, n = i + 1)));
            // `create_new` refuses a name already taken, even since a moment ago.
            let result = OpenOptions::new().write(true).create_new(true).open(&path).and_then(|mut file| {
                written.push(path.clone());
                file.write_all(bytes)?;
                file.sync_all()
            });
            if let Err(e) = result {
                // Only the files made here.
                written.iter().for_each(|p| drop(fs::remove_file(p)));
                if e.kind() == ErrorKind::AlreadyExists {
                    continue 'numbers;
                }
                return Err(failed(e));
            }
            names.push(Some(measurement::relative(&path)));
        }
        return Ok(names);
    }
    Err(failed(ErrorKind::AlreadyExists.into()))
}

fn png(mask: &Mask) -> Result<Vec<u8>, String> {
    let mut bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut bytes);
    image::ImageEncoder::write_image(encoder, &mask.levels, mask.width, mask.height, image::ExtendedColorType::L8)
        .map_err(|e| t!("calibration_warp.error.write", e = e))?;
    Ok(bytes)
}
