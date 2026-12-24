use std::fs::File;
use std::io::{self, BufReader, Cursor};
use std::path::Path;

use image::imageops::FilterType;
use image::{DynamicImage, ExtendedColorType, ImageDecoder, ImageEncoder, ImageReader, Limits};
use solanum_common::fs;
use solanum_common::words::t;

pub const VERB: &str = "picture";
pub const ON: &str = "yes|no";
pub const ICONS: &str = "/var/lib/AccountsService/icons";
pub const USERS: &str = "/var/lib/AccountsService/users";
pub const SIDE: u32 = 256;
pub const SIZE: usize = SIDE as usize * SIDE as usize * 4;
pub const PIECE: usize = 16 * 1024;
const LARGEST: u64 = 32 << 20;
const WIDEST: u32 = 20_000;
const PIXELS: u64 = 64_000_000;
const MODE: u32 = 0o644;

fn odd(path: &Path) -> String {
    let words = "%s isn't a PNG, JPEG, GIF or WebP picture that can be read";
    t(words, &[&path.display()])
}

fn upright(path: &Path, file: File) -> Result<DynamicImage, String> {
    let odd = || odd(path);
    let reader = ImageReader::new(BufReader::new(file)).with_guessed_format();
    let mut decoder = reader
        .map_err(|_| odd())?
        .into_decoder()
        .map_err(|_| odd())?;
    let (wide, high) = decoder.dimensions();
    if u64::from(wide) * u64::from(high) > PIXELS || wide.max(high) > WIDEST {
        let words =
            "%s has more than 64 million pixels. Choose a smaller one, or a screenshot of it";
        return Err(t(words, &[&path.display()]));
    }
    let mut limits = Limits::default();
    limits.max_alloc = Some(PIXELS * 8);
    decoder.set_limits(limits).map_err(|_| odd())?;
    let turned = decoder.orientation().map_err(|_| odd())?;
    let mut picture = DynamicImage::from_decoder(decoder).map_err(|_| odd())?;
    picture.apply_orientation(turned);
    Ok(picture)
}

pub fn squared(path: &Path) -> Result<Vec<u8>, String> {
    let failed = |error: io::Error| t("%s can't be read: %s", &[&path.display(), &error]);
    let info = path.metadata().map_err(failed)?;
    if !info.is_file() || info.len() > LARGEST {
        let words = "%s isn't a picture of 32 MB or less";
        return Err(t(words, &[&path.display()]));
    }
    let picture = upright(path, File::open(path).map_err(failed)?)?;
    let (wide, high) = (picture.width(), picture.height());
    let side = wide.min(high);
    if side == 0 {
        return Err(odd(path));
    }
    let middle = picture.crop_imm((wide - side) / 2, (high - side) / 2, side, side);
    let small = middle.resize_exact(SIDE, SIDE, FilterType::Triangle);
    Ok(small.into_rgba8().into_raw())
}

pub fn cut(path: &Path, wide: u32, high: u32) -> Option<Vec<u8>> {
    let whole = upright(path, File::open(path).ok()?).ok()?;
    let cut = whole.resize_to_fill(wide, high, FilterType::Triangle);
    Some(cut.into_rgba8().into_raw())
}

pub fn pieces(pixels: &[u8]) -> Vec<String> {
    let digit = |value: u8| char::from_digit(value.into(), 16);
    let digits = |byte: &u8| [digit(byte >> 4), digit(byte & 15)].into_iter().flatten();
    let piece = |piece: &[u8]| piece.iter().flat_map(digits).collect();
    pixels.chunks(PIECE).map(piece).collect()
}

fn bytes(piece: &str) -> Option<Vec<u8>> {
    let digits = piece.bytes().all(|byte| byte.is_ascii_hexdigit());
    if !digits || piece.len() != PIECE * 2 {
        return None;
    }
    let pairs = (0..PIECE).map(|at| u8::from_str_radix(&piece[at * 2..at * 2 + 2], 16).ok());
    pairs.collect()
}

pub fn joined(mut next: impl FnMut() -> Option<String>) -> Result<Vec<u8>, String> {
    let odd = || t("The picture didn't come whole, so nothing changed", &[]);
    let mut pixels = Vec::with_capacity(SIZE);
    while pixels.len() < SIZE {
        let piece = next().ok_or_else(odd)?;
        pixels.extend(bytes(&piece).ok_or_else(odd)?);
    }
    Ok(pixels)
}

pub fn keep(folder: &Path, login: &str, pixels: &[u8]) -> Result<(), String> {
    let path = folder.join(login);
    let failed = |why: String| t("%s couldn't be changed: %s", &[&path.display(), &why]);
    if pixels.len() != SIZE {
        return Err(failed(t("it isn't a square of 256 by 256", &[])));
    }
    let mut data = Cursor::new(Vec::new());
    image::codecs::png::PngEncoder::new(&mut data)
        .write_image(pixels, SIDE, SIDE, ExtendedColorType::Rgba8)
        .map_err(|error| failed(error.to_string()))?;
    std::fs::create_dir_all(folder)
        .and_then(|()| fs::install(&path, data.get_ref(), MODE))
        .map_err(|error| failed(error.to_string()))
}

pub fn forget(folder: &Path, login: &str) -> Result<(), String> {
    let path = folder.join(login);
    match std::fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => {
            Err(t("%s couldn't be changed: %s", &[&path.display(), &error]))
        }
        _ => Ok(()),
    }
}
