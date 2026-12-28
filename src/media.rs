use crate::library::Photo;
use exif::{In, Tag, Value};
use image::{DynamicImage, GrayImage, RgbImage, imageops::FilterType};
use jpeg_decoder::{Decoder, PixelFormat};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{Cursor, Read, Seek, SeekFrom},
    path::Path,
};

#[derive(Clone, Default, Serialize, Deserialize, Debug)]
pub struct Capture {
    pub time: Option<i64>,
    pub shutter: f32,
    pub iso: f32,
    pub bias: f32,
    pub aperture: f32,
    pub focal: f32,
    pub target: Option<(f32, f32)>,
    pub small: bool,
}
fn timestamp(v: &Value) -> Option<i64> {
    let Value::Ascii(v) = v else { return None };
    let date = exif::DateTime::from_ascii(v.first()?).ok()?;
    let (year, mo, day) = (date.year as i64, date.month as usize, date.day as i64);
    if !(1970..=2200).contains(&year) || !(1..=12).contains(&mo) || !(1..=31).contains(&day) {
        return None;
    }
    let leap = |y: i64| y / 4 - y / 100 + y / 400;
    let days = (year - 1970) * 365 + leap(year - 1) - leap(1969)
        + [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334][mo - 1]
        + day
        - 1
        + if mo > 2 {
            leap(year) - leap(year - 1)
        } else {
            0
        };
    Some(days * 86400 + date.hour as i64 * 3600 + date.minute as i64 * 60 + date.second as i64)
}
fn metadata(data: &[u8]) -> (Capture, u32) {
    let Ok(ex) = exif::Reader::new().read_from_container(&mut Cursor::new(data)) else {
        return (Capture::default(), 1);
    };
    let field = |tag| ex.get_field(tag, In::PRIMARY).map(|f| &f.value);
    let num = |tag| {
        match field(tag) {
            Some(Value::Rational(r)) => r
                .first()
                .filter(|v| v.denom != 0)
                .map(|v| v.to_f64() as f32),
            Some(Value::SRational(r)) => r
                .first()
                .filter(|v| v.denom != 0)
                .map(|v| v.to_f64() as f32),
            other => other.and_then(|v| v.get_uint(0)).map(|v| v as f32),
        }
        .unwrap_or_default()
    };
    let target = field(Tag::SubjectArea)
        .or_else(|| field(Tag::SubjectLocation))
        .and_then(|v| {
            let x = v.get_uint(0)? as f32 / num(Tag::PixelXDimension);
            let y = v.get_uint(1)? as f32 / num(Tag::PixelYDimension);
            ((0.0..=1.).contains(&x) && (0.0..=1.).contains(&y)).then_some((x, y))
        });
    (
        Capture {
            time: field(Tag::DateTimeOriginal)
                .or_else(|| field(Tag::DateTime))
                .and_then(timestamp),
            shutter: num(Tag::ExposureTime),
            iso: num(Tag::PhotographicSensitivity),
            bias: num(Tag::ExposureBiasValue),
            aperture: num(Tag::FNumber),
            focal: num(Tag::FocalLength),
            target,
            small: false,
        },
        num(Tag::Orientation) as u32,
    )
}
pub struct Frame {
    pub rgb: RgbImage,
    pub meta: Capture,
    pub warning: Option<String>,
}
fn decode(data: &[u8], raw: Option<&[u8]>, edge: u32) -> Result<Frame, String> {
    if raw.is_none() && !data.windows(2).rev().take(65536).any(|s| s == [255, 217]) {
        return Err("Missing JPEG end marker".into());
    }
    let mut dec = Decoder::new(data);
    dec.set_max_decoding_buffer_size(96 * 1024 * 1024);
    dec.read_info().map_err(|e| e.to_string())?;
    let info = dec.info().unwrap();
    let (w, h) = (info.width as u32, info.height as u32);
    if w.min(h) < 8 || w * h > 150_000_000 {
        return Err("Unsupported JPEG dimensions".into());
    }
    let (mut meta, mut orientation) = metadata(data);
    if let Some(tiff) = raw {
        let (outer, o) = metadata(tiff);
        if outer.time.is_some() {
            meta = outer
        }
        if o > 0 {
            orientation = o
        }
    }
    meta.small = w.max(h) < 480;
    let target = edge.min(w.max(h));
    let (sw, sh) = dec
        .scale(
            (target * w / w.max(h)).max(1) as u16,
            (target * h / w.max(h)).max(1) as u16,
        )
        .map_err(|e| e.to_string())?;
    let pixels = dec.decode().map_err(|e| format!("JPEG decode: {e}"))?;
    let img = match info.pixel_format {
        PixelFormat::RGB24 => {
            RgbImage::from_raw(sw.into(), sh.into(), pixels).map(DynamicImage::ImageRgb8)
        }
        PixelFormat::L8 => {
            GrayImage::from_raw(sw.into(), sh.into(), pixels).map(DynamicImage::ImageLuma8)
        }
        _ => None,
    }
    .ok_or("Unsupported JPEG colour format")?;
    let mut img = if u32::from(sw.max(sh)) > edge {
        img.resize(edge, edge, FilterType::Triangle)
    } else {
        img
    };
    if let Some(o) = image::metadata::Orientation::from_exif(orientation as u8) {
        img.apply_orientation(o)
    }
    meta.target = meta.target.map(|(x, y)| match orientation {
        2 => (1. - x, y),
        3 => (1. - x, 1. - y),
        4 => (x, 1. - y),
        5 => (y, x),
        6 => (1. - y, x),
        7 => (1. - y, 1. - x),
        8 => (y, 1. - x),
        _ => (x, y),
    });
    Ok(Frame {
        rgb: img.into_rgb8(),
        meta,
        warning: None,
    })
}
fn read_head(path: &Path, limit: u64) -> Result<Vec<u8>, String> {
    let mut b = vec![];
    File::open(path)
        .and_then(|f| f.take(limit).read_to_end(&mut b))
        .map_err(|e| e.to_string())?;
    Ok(b)
}

// Verify the TIFF directory and strip bounds without reading all sensor samples.
fn raw_header(path: &Path) -> Result<(), String> {
    let mut f = File::open(path).map_err(|e| e.to_string())?;
    let len = f.metadata().map_err(|e| e.to_string())?.len();
    let mut b = [0; 8];
    f.read_exact(&mut b).map_err(|_| "Short ARW header")?;
    if &b[..4] != b"II*\0" {
        return Err("Unrecognized Sony TIFF header".into());
    }
    let u32le = |v: &[u8]| u32::from_le_bytes(v[..4].try_into().unwrap()) as u64;
    let mut dirs = vec![u32le(&b[4..])];
    for _ in 0..8 {
        let Some(at) = dirs.pop() else { break };
        let mut count = [0; 2];
        f.seek(SeekFrom::Start(at))
            .and_then(|_| f.read_exact(&mut count))
            .map_err(|_| "Missing ARW directory")?;
        let n = u16::from_le_bytes(count) as usize;
        if n == 0 || n > 2048 {
            return Err("Invalid ARW directory length".into());
        }
        let mut data = vec![0; 12 * n];
        f.read_exact(&mut data)
            .map_err(|_| "Truncated ARW directory")?;
        // Strips, tiles and JPEG previews each have their own offset/count pair.
        let mut tables = [[None, None], [None, None], [None, None]];
        for entry in data.as_chunks::<12>().0 {
            let tag = u16::from_le_bytes([entry[0], entry[1]]);
            if !matches!(tag, 273 | 279 | 324 | 325 | 330 | 513 | 514) {
                continue;
            }
            let width = match u16::from_le_bytes([entry[2], entry[3]]) {
                3 => 2,
                4 => 4,
                _ => return Err("Unsupported ARW offset type".into()),
            };
            let count = u32le(&entry[4..]);
            if !(1..=65536).contains(&count) {
                return Err("Invalid ARW offsets".into());
            }
            let length = width * count as usize;
            let mut bytes;
            let source = if length <= 4 {
                &entry[8..8 + length]
            } else {
                bytes = vec![0; length];
                f.seek(SeekFrom::Start(u32le(&entry[8..])))
                    .and_then(|_| f.read_exact(&mut bytes))
                    .map_err(|_| "Missing ARW offsets")?;
                &bytes[..]
            };
            let values: Vec<_> = source
                .chunks_exact(width)
                .map(|v| {
                    if width == 2 {
                        u16::from_le_bytes([v[0], v[1]]) as u64
                    } else {
                        u32le(v)
                    }
                })
                .collect();
            let slot = match tag {
                273 => &mut tables[0][0],
                279 => &mut tables[0][1],
                324 => &mut tables[1][0],
                325 => &mut tables[1][1],
                513 => &mut tables[2][0],
                514 => &mut tables[2][1],
                330 => {
                    dirs.extend(values);
                    continue;
                }
                _ => unreachable!(),
            };
            if slot.replace(values).is_some() {
                return Err("Repeated ARW offset or size tag".into());
            }
        }
        for pair in tables {
            match pair {
                [None, None] => (),
                [Some(offsets), Some(sizes)] if offsets.len() == sizes.len() => {
                    if offsets
                        .iter()
                        .zip(sizes)
                        .any(|(start, size)| start + size > len)
                    {
                        return Err("ARW data is truncated".into());
                    }
                }
                _ => return Err("Inconsistent ARW offsets and sizes".into()),
            }
        }
    }
    Ok(())
}
fn preview(path: &Path, edge: u32) -> Result<Frame, String> {
    let data = read_head(path, 24 * 1024 * 1024)?;
    let mut choices = vec![];
    let mut pos = 0;
    while pos + 4 < data.len() && choices.len() < 64 {
        let Some(start) = data[pos..]
            .windows(3)
            .position(|s| s == [255, 216, 255])
            .map(|v| v + pos)
        else {
            break;
        };
        pos = start + 3;
        let mut d = Decoder::new(&data[start..]);
        if d.read_info().is_ok()
            && let Some(i) = d.info()
        {
            choices.push((i.width as u32 * i.height as u32, start))
        }
    }
    choices.sort_unstable();
    for (_, start) in choices.into_iter().rev().take(5) {
        if let Ok(frame) = decode(
            &data[start..],
            Some(&data[..data.len().min(512 * 1024)]),
            edge,
        ) {
            return Ok(frame);
        }
    }
    Err("No readable embedded ARW preview".into())
}
pub fn load(photo: &Photo, edge: u32) -> Result<Frame, String> {
    let raw = photo.raw().map(|m| m.path.as_path());
    let warning = raw.and_then(|p| raw_header(p).err());
    let mut error = String::new();
    if let Some(jpeg) = photo.jpeg() {
        match read_head(&jpeg.path, 128 * 1024 * 1024).and_then(|bytes| decode(&bytes, None, edge))
        {
            Ok(mut frame) => {
                frame.warning = warning;
                return Ok(frame);
            }
            Err(e) => error = format!("JPEG: {e}"),
        }
    }
    if let Some(path) = raw {
        let mut frame =
            preview(path, edge).map_err(|e| format!("{error} {e}").trim().to_owned())?;
        frame.warning = if error.is_empty() {
            warning
        } else {
            Some(error)
        };
        return Ok(frame);
    }
    Err(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_tables_require_matching_counts_and_independent_bounds() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("photo.ARW");
        let check = |tags: &[(u16, u16, u32, u32)]| {
            let mut data = b"II*\0\x08\0\0\0".to_vec();
            data.extend((tags.len() as u16).to_le_bytes());
            for &(tag, kind, count, value) in tags {
                data.extend(tag.to_le_bytes());
                data.extend(kind.to_le_bytes());
                data.extend(count.to_le_bytes());
                data.extend(value.to_le_bytes());
            }
            data.resize(128, 0);
            std::fs::write(&path, data).unwrap();
            raw_header(&path)
        };
        let strips = (273, 3, 2, 80 | (90 << 16));
        assert!(check(&[strips, (279, 3, 2, 5 | (5 << 16))]).is_ok());
        assert!(check(&[strips, (279, 4, 1, 5)]).is_err());
        assert!(check(&[(324, 4, 1, 80)]).is_err());
        let preview = [(513, 4, 1, 100), (514, 4, 1, 10)];
        assert!(check(&preview).is_ok());
        assert!(check(&[(273, 4, 1, 125), (279, 3, 1, 5), preview[0], preview[1]]).is_err());
    }
}
