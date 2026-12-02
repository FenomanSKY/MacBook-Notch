use super::{check_image, document, jpeg, Apartment, Job, Level, Result, BAD_INPUT, IO};
use flate2::{read::ZlibDecoder, write::ZlibEncoder, Compression};
use image::{DynamicImage, ImageFormat};
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::ops::Range;
use std::path::Path;

const MAX_PDF_BYTES: u64 = 128 * 1024 * 1024;

fn whitespace(c: u8) -> bool {
    matches!(c, 0 | 9 | 10 | 12 | 13 | 32)
}
fn delimiter(c: u8) -> bool {
    whitespace(c) || b"()<>[]{}/%".contains(&c)
}

struct Tokens<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> Tokens<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, pos: 0 }
    }

    fn token(&mut self) -> Option<Range<usize>> {
        let b = self.bytes;
        loop {
            while b.get(self.pos).is_some_and(|c| whitespace(*c)) {
                self.pos += 1;
            }
            if b.get(self.pos) != Some(&b'%') {
                break;
            }
            while b.get(self.pos).is_some_and(|c| !matches!(c, b'\r' | b'\n')) {
                self.pos += 1;
            }
        }
        let start = self.pos;
        let c = *b.get(start)?;
        self.pos += 1;
        match c {
            b'<' | b'>' if b.get(self.pos) == Some(&c) => self.pos += 1,
            b'<' => {
                self.pos += b[self.pos..].iter().position(|&v| v == b'>')? + 1;
            }
            b'(' => {
                let mut depth = 1usize;
                while depth > 0 {
                    match *b.get(self.pos)? {
                        b'\\' => self.pos += 1,
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    self.pos += 1;
                }
            }
            b'[' | b']' | b'>' | b')' | b'{' | b'}' => {}
            _ => {
                while b.get(self.pos).is_some_and(|&v| !delimiter(v)) {
                    self.pos += 1;
                }
            }
        }
        Some(start..self.pos)
    }

    fn next(&mut self) -> Option<&'a [u8]> {
        self.token().map(|r| &self.bytes[r])
    }

    fn value(&mut self, depth: usize) -> Option<Range<usize>> {
        if depth > 32 {
            return None;
        }
        let range = self.token()?;
        match &self.bytes[range.clone()] {
            b"[" => loop {
                let saved = self.pos;
                if self.next()? == b"]" {
                    break;
                }
                self.pos = saved;
                self.value(depth + 1)?;
            },
            b"<<" => loop {
                let key = self.next()?;
                if key == b">>" {
                    break;
                }
                if !key.starts_with(b"/") {
                    return None;
                }
                self.value(depth + 1)?;
            },
            number if parse::<u32>(number).is_some() => {
                let saved = self.pos;
                if !self
                    .next()
                    .and_then(parse::<u32>)
                    .is_some_and(|_| self.next() == Some(b"R"))
                {
                    self.pos = saved;
                }
            }
            _ => {}
        }
        Some(range.start..self.pos)
    }

    fn dictionary(&mut self) -> Option<Dictionary<'a>> {
        if self.next()? != b"<<" {
            return None;
        }
        let mut fields = BTreeMap::new();
        loop {
            let key = self.token()?;
            let name = &self.bytes[key.clone()];
            if name == b">>" {
                return Some(Dictionary {
                    fields,
                    end: key.start,
                    bytes: self.bytes,
                });
            }
            if !name.starts_with(b"/") || name.contains(&b'#') || fields.contains_key(name) {
                return None;
            }
            fields.insert(name, self.value(0)?);
        }
    }
}

struct Dictionary<'a> {
    fields: BTreeMap<&'a [u8], Range<usize>>,
    end: usize,
    bytes: &'a [u8],
}

impl<'a> Dictionary<'a> {
    fn get(&self, key: &[u8]) -> Option<&'a [u8]> {
        self.fields.get(key).map(|r| &self.bytes[r.clone()])
    }
    fn number<T: std::str::FromStr>(&self, key: &[u8]) -> Option<T> {
        parse(self.get(key)?)
    }
}

fn parse<T: std::str::FromStr>(bytes: &[u8]) -> Option<T> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

fn object_dict<'a>(
    bytes: &'a [u8],
    id: usize,
    generation: u16,
) -> Option<(Tokens<'a>, Dictionary<'a>)> {
    let mut tokens = Tokens::new(bytes);
    if parse::<usize>(tokens.next()?)? != id
        || parse::<u16>(tokens.next()?)? != generation
        || tokens.next()? != b"obj"
    {
        return None;
    }
    let dict = tokens.dictionary()?;
    Some((tokens, dict))
}

#[derive(Clone, Copy)]
struct Entry {
    offset: usize,
    generation: u16,
    live: bool,
}

struct Xref<'a> {
    entries: BTreeMap<usize, Entry>,
    trailer: &'a [u8],
    offset: usize,
}

impl<'a> Xref<'a> {
    fn read(bytes: &'a [u8]) -> Option<Self> {
        let marker = bytes.windows(9).rposition(|part| part == b"startxref")?;
        let offset = parse::<usize>(Tokens::new(&bytes[marker + 9..]).next()?)?;
        let mut t = Tokens::new(bytes.get(offset..)?);
        if t.next()? != b"xref" {
            return None;
        }
        let mut entries = BTreeMap::new();
        let trailer;
        loop {
            let first = t.next()?;
            if first == b"trailer" {
                let start = t.pos;
                let dict = t.dictionary()?;
                if dict.get(b"/Prev").is_some()
                    || dict.get(b"/XRefStm").is_some()
                    || dict.get(b"/Encrypt").is_some()
                    || dict.get(b"/Root").is_none()
                {
                    return None;
                }
                trailer = &t.bytes[start..t.pos];
                break;
            }
            let begin = parse::<usize>(first)?;
            let count = parse::<usize>(t.next()?)?;
            if entries.len().checked_add(count)? > 250_000 {
                return None;
            }
            for id in begin..begin.checked_add(count)? {
                let position = parse::<usize>(t.next()?)?;
                let generation = parse::<u16>(t.next()?)?;
                let live = match t.next()? {
                    b"n" if position < offset => true,
                    b"f" => false,
                    _ => return None,
                };
                if entries
                    .insert(
                        id,
                        Entry {
                            offset: position,
                            generation,
                            live,
                        },
                    )
                    .is_some()
                {
                    return None;
                }
            }
        }
        Some(Self {
            entries,
            trailer,
            offset,
        })
    }
}

fn media_box(dict: &Dictionary<'_>) -> Option<f64> {
    let mut tokens = Tokens::new(dict.get(b"/MediaBox")?);
    if tokens.next()? != b"[" {
        return None;
    }
    let coords = [
        parse::<f64>(tokens.next()?)?,
        parse(tokens.next()?)?,
        parse(tokens.next()?)?,
        parse(tokens.next()?)?,
    ];
    let extent = (coords[2] - coords[0])
        .abs()
        .max((coords[3] - coords[1]).abs());
    if !extent.is_finite() || extent <= 0.0 || tokens.next()? != b"]" {
        return None;
    }
    Some(extent)
}

fn optimize_image(
    dict: &Dictionary<'_>,
    stream: &[u8],
    extent: f64,
    level: Level,
) -> Option<(Vec<u8>, u32, u32)> {
    if [
        b"/SMask".as_slice(),
        b"/Mask",
        b"/ImageMask",
        b"/Decode",
        b"/DecodeParms",
        b"/Alternates",
        b"/SMaskInData",
    ]
    .iter()
    .any(|key| dict.get(key).is_some())
        || dict.number::<u8>(b"/BitsPerComponent")? != 8
    {
        return None;
    }
    let w = dict.number::<u32>(b"/Width")?;
    let h = dict.number::<u32>(b"/Height")?;
    check_image(w, h).ok()?;
    let channels = match dict.get(b"/ColorSpace")? {
        b"/DeviceRGB" => 3,
        b"/DeviceGray" => 1,
        _ => return None,
    };
    let image = match dict.get(b"/Filter") {
        Some(b"/DCTDecode") if channels == 3 => {
            let reader =
                image::ImageReader::with_format(std::io::Cursor::new(stream), ImageFormat::Jpeg);
            if reader.into_dimensions().ok()? != (w, h) {
                return None;
            }
            image::load_from_memory_with_format(stream, ImageFormat::Jpeg).ok()?
        }
        filter => {
            let len = (w as usize)
                .checked_mul(h as usize)?
                .checked_mul(channels)?;
            let pixels = match filter {
                None if stream.len() == len => stream.to_vec(),
                Some(b"/FlateDecode") => {
                    let mut out = Vec::new();
                    ZlibDecoder::new(stream)
                        .take(len as u64 + 1)
                        .read_to_end(&mut out)
                        .ok()?;
                    if out.len() != len {
                        return None;
                    }
                    out
                }
                _ => return None,
            };
            if channels == 3 {
                DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, pixels)?)
            } else {
                DynamicImage::ImageLuma8(image::GrayImage::from_raw(w, h, pixels)?)
            }
        }
    };
    let max = (extent * level.dpi() / 72.0).ceil();
    let image = if f64::from(w.max(h)) > max && max >= 1.0 {
        image.resize(
            max as u32,
            max as u32,
            image::imageops::FilterType::Lanczos3,
        )
    } else {
        image
    };
    let encoded = jpeg(&image, level.quality()).ok()?;
    Some((encoded, image.width(), image.height()))
}

fn optimize(
    bytes: &[u8],
    id: usize,
    generation: u16,
    extent: f64,
    level: Level,
) -> Option<Vec<u8>> {
    let (mut t, dict) = object_dict(bytes, id, generation)?;
    if t.next()? != b"stream" || dict.get(b"/F").is_some() || dict.get(b"/DL").is_some() {
        return None;
    }
    let start = match bytes.get(t.pos..)? {
        [b'\r', b'\n', ..] => t.pos + 2,
        [b'\n' | b'\r', ..] => t.pos + 1,
        _ => return None,
    };
    let end = start.checked_add(dict.number::<usize>(b"/Length")?)?;
    let input = bytes.get(start..end)?;
    let mut tail = Tokens::new(bytes.get(end..)?);
    if tail.next()? != b"endstream" || tail.next()? != b"endobj" {
        return None;
    }
    let mut changes = Vec::new();
    let mut add = Vec::new();
    let output = if dict.get(b"/Subtype") == Some(b"/Image") {
        let (encoded, w, h) = optimize_image(&dict, input, extent, level)?;
        for (key, value) in [
            (b"/Width".as_slice(), w.to_string()),
            (b"/Height", h.to_string()),
            (b"/ColorSpace", "/DeviceRGB".to_owned()),
            (b"/Filter", "/DCTDecode".to_owned()),
        ] {
            if let Some(range) = dict.fields.get(key) {
                changes.push((range.clone(), value.into_bytes()));
            } else {
                add.extend_from_slice(b" ");
                add.extend_from_slice(key);
                add.extend_from_slice(b" ");
                add.extend_from_slice(value.as_bytes());
            }
        }
        encoded
    } else if dict.get(b"/Filter").is_none()
        && dict.get(b"/DecodeParms").is_none()
        && dict.get(b"/Type").is_none_or(|kind| kind != b"/XRef")
        && input.len() > 32
    {
        let mut encoder = ZlibEncoder::new(Vec::new(), Compression::best());
        encoder.write_all(input).ok()?;
        add.extend_from_slice(b" /Filter /FlateDecode");
        encoder.finish().ok()?
    } else {
        return None;
    };
    if output.len() + add.len() >= input.len() {
        return None;
    }
    changes.push((
        dict.fields.get(b"/Length".as_slice())?.clone(),
        output.len().to_string().into_bytes(),
    ));
    changes.push((dict.end..dict.end, add));
    changes.sort_by_key(|(range, _)| range.start);
    let mut encoded = Vec::new();
    let mut pos = 0;
    for (range, replacement) in changes {
        encoded.extend_from_slice(&bytes[pos..range.start]);
        encoded.extend_from_slice(&replacement);
        pos = range.end;
    }
    encoded.extend_from_slice(&bytes[pos..start]);
    encoded.extend_from_slice(&output);
    encoded.extend_from_slice(&bytes[end..]);
    (encoded.len() < bytes.len()).then_some(encoded)
}

pub fn compress(source: &Path, output: &Path, level: Level, job: &Job<'_>) -> Result<bool> {
    let _apartment = Apartment::start()?;
    document(source)?;
    if fs::metadata(source).map_err(|_| IO)?.len() > MAX_PDF_BYTES {
        return Ok(false);
    }
    let bytes = fs::read(source).map_err(|_| BAD_INPUT)?;
    // Rewriting a digital signature invalidates it.
    if bytes.windows(10).any(|w| w == b"/ByteRange") {
        return Ok(false);
    }
    let Some(mut xref) = Xref::read(&bytes) else {
        return Ok(false);
    };
    let mut positions = xref
        .entries
        .iter()
        .filter(|(_, e)| e.live)
        .map(|(&id, &e)| (e.offset, id, e.generation))
        .collect::<Vec<_>>();
    positions.sort_unstable();
    let Some(&(first, _, _)) = positions.first() else {
        return Ok(false);
    };
    let count = positions.len();
    positions.push((xref.offset, 0, 0));
    if positions.windows(2).any(|pair| pair[0].0 >= pair[1].0) {
        return Ok(false);
    }
    let mut out = Vec::with_capacity(bytes.len());
    out.extend_from_slice(&bytes[..first]);
    let mut extent = 0.0_f64;
    let mut can_resize = true;
    for pair in positions.windows(2) {
        let (offset, id, generation) = pair[0];
        if let Some((_, dict)) = object_dict(&bytes[offset..pair[1].0], id, generation) {
            if dict.get(b"/UserUnit").is_some() {
                can_resize = false;
            }
            if let Some(box_size) = media_box(&dict) {
                extent = extent.max(box_size);
            }
        }
    }
    if !can_resize || extent <= 0.0 {
        extent = f64::INFINITY;
    }
    for (i, pair) in positions.windows(2).enumerate() {
        job.report(i, count)?;
        let (offset, id, generation) = pair[0];
        xref.entries.get_mut(&id).ok_or(BAD_INPUT)?.offset = out.len();
        let payload = &bytes[offset..pair[1].0];
        if let Some(changed) = optimize(payload, id, generation, extent, level) {
            out.extend_from_slice(&changed);
        } else {
            out.extend_from_slice(payload);
        }
    }
    let offset = out.len();
    out.extend_from_slice(b"xref\n");
    let mut remaining = xref.entries.iter().peekable();
    while let Some((&first, entry)) = remaining.next() {
        let mut entries = vec![entry];
        while remaining
            .peek()
            .is_some_and(|(&id, _)| id == first + entries.len())
        {
            entries.push(remaining.next().ok_or(BAD_INPUT)?.1);
        }
        writeln!(out, "{first} {}", entries.len()).map_err(|_| IO)?;
        for entry in entries {
            writeln!(
                out,
                "{:010} {:05} {} ",
                entry.offset,
                entry.generation,
                if entry.live { 'n' } else { 'f' }
            )
            .map_err(|_| IO)?;
        }
    }
    out.extend_from_slice(b"trailer\n");
    out.extend_from_slice(xref.trailer);
    write!(out, "\nstartxref\n{offset}\n%%EOF\n").map_err(|_| IO)?;
    if out.len() >= bytes.len() {
        return Ok(false);
    }
    fs::write(output, out).map_err(|_| IO)?;
    document(output)?;
    Ok(true)
}
