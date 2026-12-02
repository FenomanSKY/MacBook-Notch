use super::{Job, Level, Result, BAD_INPUT, IO};
use image::{
    codecs::jpeg::{JpegEncoder, PixelDensity},
    codecs::png::{CompressionType, FilterType, PngEncoder},
    DynamicImage, ImageDecoder, ImageEncoder, ImageReader,
};
use std::fs::{self, File};
use std::io::{BufWriter, Seek, Write};
use std::path::{Path, PathBuf};
use windows::core::HSTRING;
use windows::Data::Pdf::{PdfDocument, PdfPageRenderOptions};
use windows::Graphics::Imaging::BitmapEncoder;
use windows::Storage::StorageFile;
use windows::Storage::Streams::{DataReader, InMemoryRandomAccessStream};
use windows::Win32::System::WinRT::{RoInitialize, RoUninitialize, RO_INIT_MULTITHREADED};

mod compress;
mod slides;
pub use compress::compress;
pub use slides::presentation;

const PIXELS: u64 = 60_000_000;

struct Apartment;
impl Apartment {
    fn start() -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| IO)?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() };
    }
}

fn document(source: &Path) -> Result<PdfDocument> {
    let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(source.as_os_str()))
        .and_then(|operation| operation.join())
        .map_err(|_| BAD_INPUT)?;
    let doc = PdfDocument::LoadFromFileAsync(&file)
        .and_then(|operation| operation.join())
        .map_err(|_| BAD_INPUT)?;
    if doc.IsPasswordProtected().map_err(|_| BAD_INPUT)? {
        return Err(BAD_INPUT);
    }
    Ok(doc)
}

pub fn render(
    source: &Path,
    dpi: u16,
    job: &Job<'_>,
    mut page_output: impl FnMut(u32, &[u8], f64, f64) -> Result<()>,
) -> Result<()> {
    let _apartment = Apartment::start()?;
    let display_dpi = f64::from(unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() }.max(96));
    let doc = document(source)?;
    let count = doc.PageCount().map_err(|_| BAD_INPUT)?;
    if count == 0 || count > 4096 {
        return Err(BAD_INPUT);
    }
    for index in 0..count {
        job.report(index as usize, count as usize)?;
        let page = doc.GetPage(index).map_err(|_| BAD_INPUT)?;
        let dimensions = page.Size().map_err(|_| BAD_INPUT)?;
        let w = f64::from(dimensions.Width);
        let h = f64::from(dimensions.Height);
        let scale = f64::from(dpi) / 96.0;
        let pixels = [(w * scale).round(), (h * scale).round()];
        if pixels.iter().any(|p| !p.is_finite() || *p < 1.0)
            || pixels[0] * pixels[1] > PIXELS as f64
        {
            return Err(BAD_INPUT);
        }
        let target = PdfPageRenderOptions::new().map_err(|_| IO)?;
        target
            .SetDestinationWidth((pixels[0] * 96.0 / display_dpi).ceil() as u32)
            .map_err(|_| IO)?;
        target
            .SetDestinationHeight((pixels[1] * 96.0 / display_dpi).ceil() as u32)
            .map_err(|_| IO)?;
        target
            .SetBitmapEncoderId(BitmapEncoder::PngEncoderId().map_err(|_| IO)?)
            .map_err(|_| IO)?;
        let stream = InMemoryRandomAccessStream::new().map_err(|_| IO)?;
        page.RenderWithOptionsToStreamAsync(&stream, &target)
            .and_then(|operation| operation.join())
            .map_err(|_| BAD_INPUT)?;
        job.check()?;
        let len = stream.Size().map_err(|_| IO)?;
        if len > 256 * 1024 * 1024 {
            return Err(BAD_INPUT);
        }
        let len = len as u32;
        let input = stream.GetInputStreamAt(0).map_err(|_| IO)?;
        let reader = DataReader::CreateDataReader(&input).map_err(|_| IO)?;
        if reader
            .LoadAsync(len)
            .and_then(|operation| operation.join())
            .map_err(|_| IO)?
            != len
        {
            return Err(IO);
        }
        let mut bytes = vec![0; len as usize];
        reader.ReadBytes(&mut bytes).map_err(|_| IO)?;
        let decode =
            || ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png);
        let (actual_width, actual_height) = decode().into_dimensions().map_err(|_| BAD_INPUT)?;
        if u64::from(actual_width) * u64::from(actual_height) > 2 * PIXELS {
            return Err(BAD_INPUT);
        }
        let bitmap = decode().decode().map_err(|_| BAD_INPUT)?.into_rgb8();
        // WinRT renders at the display DPI. Export the requested print resolution on every display.
        let (width, height) = (pixels[0] as u32, pixels[1] as u32);
        let bitmap = if bitmap.dimensions() == (width, height) {
            bitmap
        } else {
            image::imageops::resize(
                &bitmap,
                width,
                height,
                image::imageops::FilterType::Lanczos3,
            )
        };
        let mut jpg = Vec::new();
        let mut encoder = JpegEncoder::new_with_quality(&mut jpg, 92);
        encoder.set_pixel_density(PixelDensity::dpi(dpi));
        encoder.encode_image(&bitmap).map_err(|_| IO)?;
        page_output(index + 1, &jpg, w * 72.0 / 96.0, h * 72.0 / 96.0)?;
    }
    Ok(())
}

fn check_image(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > PIXELS {
        Err(BAD_INPUT)
    } else {
        Ok(())
    }
}

fn load_image(path: &Path) -> Result<DynamicImage> {
    let reader = || {
        ImageReader::open(path)
            .map_err(|_| BAD_INPUT)?
            .with_guessed_format()
            .map_err(|_| BAD_INPUT)
    };
    let mut decoder = reader()?.into_decoder().map_err(|_| BAD_INPUT)?;
    let (w, h) = decoder.dimensions();
    check_image(w, h)?;
    let orientation = decoder.orientation().map_err(|_| BAD_INPUT)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|_| BAD_INPUT)?;
    image.apply_orientation(orientation);
    Ok(image)
}

fn jpeg(image: &DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    let rgb = if image.color().has_alpha() {
        let rgba = image.to_rgba8();
        image::RgbImage::from_fn(rgba.width(), rgba.height(), |x, y| {
            let [r, g, b, alpha] = rgba[(x, y)].0;
            let tint = |value: u8| {
                ((u32::from(value) * u32::from(alpha) + 255 * u32::from(255 - alpha) + 127) / 255)
                    as u8
            };
            image::Rgb([tint(r), tint(g), tint(b)])
        })
    } else {
        image.to_rgb8()
    };
    JpegEncoder::new_with_quality(&mut data, quality)
        .encode_image(&rgb)
        .map_err(|_| IO)?;
    Ok(data)
}

pub fn encode_image(
    source: &Path,
    output: &Path,
    extension: &str,
    level: Level,
    job: &Job<'_>,
) -> Result<()> {
    let image = load_image(source)?;
    job.report(1, 2)?;
    if extension == "png" {
        let writer = BufWriter::new(File::create(output).map_err(|_| IO)?);
        let compression = match level {
            Level::Light => CompressionType::Fast,
            Level::Medium => CompressionType::Default,
            Level::Strong => CompressionType::Best,
        };
        let bytes;
        let (input, color) = if matches!(
            image.color(),
            image::ColorType::Rgb32F | image::ColorType::Rgba32F
        ) {
            bytes = image.to_rgba8().into_raw();
            (&bytes[..], image::ColorType::Rgba8)
        } else {
            (image.as_bytes(), image.color())
        };
        PngEncoder::new_with_quality(writer, compression, FilterType::Adaptive)
            .write_image(input, image.width(), image.height(), color.into())
            .map_err(|_| IO)
    } else {
        fs::write(output, jpeg(&image, level.quality())?).map_err(|_| IO)
    }
}

struct PdfWriter {
    out: BufWriter<File>,
    offsets: Vec<u64>,
}

impl PdfWriter {
    fn object(&mut self, dict: &str, stream: Option<&[u8]>) -> Result<()> {
        self.offsets
            .push(self.out.stream_position().map_err(|_| IO)?);
        write!(self.out, "{} 0 obj\n{dict}", self.offsets.len()).map_err(|_| IO)?;
        if let Some(bytes) = stream {
            write!(self.out, " /Length {} >>\nstream\n", bytes.len()).map_err(|_| IO)?;
            self.out.write_all(bytes).map_err(|_| IO)?;
            self.out.write_all(b"\nendstream").map_err(|_| IO)?;
        }
        self.out.write_all(b"\nendobj\n").map_err(|_| IO)
    }

    fn finish(mut self) -> Result<()> {
        let start = self.out.stream_position().map_err(|_| IO)?;
        writeln!(
            self.out,
            "xref\n0 {}\n0000000000 65535 f ",
            self.offsets.len() + 1
        )
        .map_err(|_| IO)?;
        for offset in &self.offsets {
            writeln!(self.out, "{offset:010} 00000 n ").map_err(|_| IO)?;
        }
        write!(
            self.out,
            "trailer\n<< /Root 1 0 R /Size {} >>\nstartxref\n{start}\n%%EOF\n",
            self.offsets.len() + 1
        )
        .map_err(|_| IO)?;
        self.out.flush().map_err(|_| IO)
    }
}

pub fn images_to_pdf(paths: &[PathBuf], output: &Path, a4: bool, job: &Job<'_>) -> Result<()> {
    let mut pdf = PdfWriter {
        out: BufWriter::new(File::create(output).map_err(|_| IO)?),
        offsets: Vec::new(),
    };
    pdf.out
        .write_all(b"%PDF-1.4\n%\xe2\xe3\xcf\xd3\n")
        .map_err(|_| IO)?;
    pdf.object("<< /Type /Catalog /Pages 2 0 R >>", None)?;
    let kids = (0..paths.len())
        .map(|i| format!("{} 0 R", 3 + i * 3))
        .collect::<Vec<_>>()
        .join(" ");
    pdf.object(
        &format!("<< /Type /Pages /Count {} /Kids [{kids}] >>", paths.len()),
        None,
    )?;
    for (i, path) in paths.iter().enumerate() {
        job.report(i, paths.len())?;
        let image = load_image(path)?;
        let (w, h) = (f64::from(image.width()), f64::from(image.height()));
        let (pw, ph) = if a4 {
            (595.28, 841.89)
        } else {
            let scale = (14_400.0 / w.max(h)).min(1.0);
            (w * scale, h * scale)
        };
        let scale = (pw / w).min(ph / h);
        let (sw, sh) = (w * scale, h * scale);
        let content = format!(
            "q {sw:.4} 0 0 {sh:.4} {:.4} {:.4} cm /Im0 Do Q\n",
            (pw - sw) / 2.0,
            (ph - sh) / 2.0
        );
        let page = 3 + i * 3;
        pdf.object(&format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw:.4} {ph:.4}] /Resources << /XObject << /Im0 {} 0 R >> >> /Contents {} 0 R >>", page + 2, page + 1), None)?;
        pdf.object("<<", Some(content.as_bytes()))?;
        pdf.object(&format!("<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode", image.width(), image.height()),
            Some(&jpeg(&image, 93)?))?;
    }
    pdf.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn image_pdf_render_and_compression_round_trip() {
        let dir = super::super::fixture();
        let input = dir.path().join("fixture.png");
        let bitmap = image::RgbImage::from_fn(420, 560, |x, y| {
            image::Rgb([
                (x * 23 + y * 17) as u8,
                (x * 7 + y * 29) as u8,
                (x * 5 + y * 43) as u8,
            ])
        });
        bitmap.save(&input).unwrap();
        let jpg = dir.path().join("fixture.jpg");
        fs::write(&jpg, jpeg(&DynamicImage::ImageRgb8(bitmap), 98).unwrap()).unwrap();
        let pdf = dir.path().join("pages.pdf");
        let mut count = 0;
        let job = Job {
            cancelled: &AtomicBool::new(false),
            progress: &|_| {},
        };
        images_to_pdf(&[jpg, input], &pdf, false, &job).unwrap();
        let reduced = dir.path().join("compressed.pdf");
        assert!(compress(&pdf, &reduced, Level::Medium, &job).unwrap());
        assert!(fs::metadata(&reduced).unwrap().len() < fs::metadata(pdf).unwrap().len());
        render(&reduced, 150, &job, |page, bytes, width, height| {
            count += 1;
            assert_eq!(page, count);
            assert!((width - 420.0).abs() < 0.1);
            assert!((height - 560.0).abs() < 0.1);
            let rendered = image::load_from_memory(bytes).unwrap();
            assert_eq!((rendered.width(), rendered.height()), (875, 1167));
            assert_eq!(&bytes[13..18], &[1, 0, 150, 0, 150]);
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 2);

        let pptx = dir.path().join("slides.pptx");
        presentation(&reduced, dir.path(), &pptx, 150, &job).unwrap();
        let tar = crate::file_tools::office::system_exe("tar.exe").unwrap();
        let listed = std::process::Command::new(tar)
            .arg("-tf")
            .arg(&pptx)
            .output()
            .unwrap();
        assert!(listed.status.success());
        let files = String::from_utf8(listed.stdout).unwrap();
        assert!(files.lines().any(|name| name == "[Content_Types].xml"));
        assert_eq!(
            files
                .lines()
                .filter(|name| name.starts_with("ppt/slides/slide") && name.ends_with(".xml"))
                .count(),
            2
        );
        eprintln!(
            "Fixture PDF: {} → {} bytes; PPTX: {} bytes",
            fs::metadata(dir.path().join("pages.pdf")).unwrap().len(),
            fs::metadata(reduced).unwrap().len(),
            fs::metadata(pptx).unwrap().len()
        );
    }
}
