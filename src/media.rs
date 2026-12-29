//! Bounded still decoding and a single, composited GIF canvas.
use std::ffi::OsStr;
use std::fs::File;
use std::io::{self, BufRead, BufReader, Cursor, Read, Seek};
use std::num::NonZeroU64;
use std::time::Duration;

use gif::{ColorOutput, DecodeOptions, Decoder, DisposalMethod, MemoryLimit};
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits};

use crate::Result;

const MAX_INPUT: u64 = 128 << 20;
const MAX_SIDE: u32 = 32_768;
const MAX_PIXELS: u64 = 32 << 20;
const MAX_DECODE: u64 = 256 << 20;

fn check_size((w, h): (u32, u32)) -> Result<()> {
    if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE || u64::from(w) * u64::from(h) > MAX_PIXELS
    {
        return Err(format!("invalid or oversized image ({w}×{h}, limit {MAX_SIDE} per side and {MAX_PIXELS} pixels)").into());
    }
    Ok(())
}

/// Tightly packed, 8-bit gray, gray/alpha, RGB or RGBA in sRGB.
#[derive(Clone, Copy)]
pub struct View<'a> {
    pub size: (u32, u32),
    pub channels: usize,
    pub bytes: &'a [u8],
}

pub enum Media {
    Still(DynamicImage),
    Gif(Box<Animation>),
}

trait Seekable: BufRead + Seek {}
impl<R: BufRead + Seek> Seekable for R {}

pub struct Input(Box<dyn Seekable>);

impl Input {
    pub fn open(path: &OsStr) -> Result<Self> {
        if path == "-" {
            let mut input = Vec::new();
            io::stdin()
                .lock()
                .take(MAX_INPUT + 1)
                .read_to_end(&mut input)?;
            check_length(input.len() as u64)?;
            Ok(Self(Box::new(Cursor::new(input))))
        } else {
            let file = File::open(path)?;
            check_length(file.metadata()?.len())?;
            Ok(Self(Box::new(BufReader::new(file))))
        }
    }

    /// Non-interlaced PNGs can feed the text scaler one scanline at a time.
    /// Other paths rewind and use the common buffered decoder.
    pub fn png_rows(&mut self) -> Result<Option<PngRows<'_>>> {
        if !self.0.fill_buf()?.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Ok(None);
        }
        let limits = png::Limits {
            bytes: MAX_DECODE as usize,
        };
        let mut decoder = png::Decoder::new_with_limits(self.0.as_mut(), limits);
        decoder.set_ignore_text_chunk(true);
        decoder.set_ignore_iccp_chunk(true);
        decoder.set_transformations(png::Transformations::EXPAND);
        let info = decoder.read_header_info()?;
        check_size((info.width, info.height))?;
        if info.interlaced || info.bit_depth == png::BitDepth::Sixteen {
            return Ok(None);
        }
        let reader = decoder.read_info()?;
        let info = reader.info();
        if info.exif_metadata.is_some()
            || info.animation_control.is_some()
            || info.frame_control.is_some()
        {
            return Ok(None);
        }
        let (color, depth) = reader.output_color_type();
        if depth != png::BitDepth::Eight || color == png::ColorType::Indexed {
            return Ok(None);
        }
        Ok(Some(PngRows {
            size: (info.width, info.height),
            channels: color.samples(),
            reader,
            next: 0,
        }))
    }

    pub fn buffered(mut self) -> Result<Media> {
        self.0.rewind()?;
        Media::decode(self.0)
    }
}

pub trait Scanlines {
    fn layout(&self) -> ((u32, u32), usize);
    fn row(&mut self, index: usize) -> Result<&[u8]>;
    fn finish(&mut self) -> Result<()> {
        Ok(())
    }
}

impl Scanlines for View<'_> {
    fn layout(&self) -> ((u32, u32), usize) {
        (self.size, self.channels)
    }
    fn row(&mut self, index: usize) -> Result<&[u8]> {
        let stride = self.size.0 as usize * self.channels;
        Ok(&self.bytes[index * stride..(index + 1) * stride])
    }
}

pub struct PngRows<'a> {
    reader: png::Reader<&'a mut (dyn Seekable + 'static)>,
    pub size: (u32, u32),
    channels: usize,
    next: usize,
}

impl Scanlines for PngRows<'_> {
    fn layout(&self) -> ((u32, u32), usize) {
        (self.size, self.channels)
    }
    fn row(&mut self, index: usize) -> Result<&[u8]> {
        if self.next != index {
            return Err("non-sequential PNG scanline request".into());
        }
        self.next += 1;
        let row = self
            .reader
            .next_row()?
            .ok_or("incomplete PNG image")?
            .data();
        if row.len() != self.size.0 as usize * self.channels {
            return Err("invalid PNG scanline length".into());
        }
        Ok(row)
    }
    fn finish(&mut self) -> Result<()> {
        if self.reader.next_row()?.is_some() {
            return Err("unexpected PNG scanlines".into());
        }
        self.reader.finish()?;
        Ok(())
    }
}

impl Media {
    fn decode<R: BufRead + Seek + 'static>(input: R) -> Result<Self> {
        let mut reader = ImageReader::new(input).with_guessed_format()?;
        match reader.format() {
            Some(ImageFormat::Gif) => {
                return Ok(Self::Gif(Box::new(Animation::new(Box::new(
                    reader.into_inner(),
                ))?)));
            }
            Some(ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Bmp) => {}
            _ => return Err("unknown format (expected PNG, JPEG, GIF, WebP or BMP)".into()),
        }
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SIDE);
        limits.max_image_height = Some(MAX_SIDE);
        limits.max_alloc = Some(MAX_DECODE);
        reader.limits(limits);
        let mut decoder = reader.into_decoder()?;
        check_size(decoder.dimensions())?;
        if decoder.total_bytes() > MAX_DECODE {
            return Err("image exceeds the decoded byte limit".into());
        }
        let orientation = decoder.orientation()?;
        let mut image = DynamicImage::from_decoder(decoder)?;
        image.apply_orientation(orientation);
        // Keep common grayscale and RGB inputs in their native storage.
        if image.color().bytes_per_pixel() != image.color().channel_count() {
            image = if image.color().has_alpha() {
                DynamicImage::ImageRgba8(image.into_rgba8())
            } else {
                DynamicImage::ImageRgb8(image.into_rgb8())
            };
        }
        Ok(Self::Still(image))
    }

    pub fn view(&self) -> View<'_> {
        match self {
            Self::Still(image) => View {
                size: (image.width(), image.height()),
                channels: image.color().channel_count().into(),
                bytes: image.as_bytes(),
            },
            Self::Gif(gif) => View {
                size: gif.size,
                channels: 4,
                bytes: &gif.canvas,
            },
        }
    }
}

fn check_length(n: u64) -> Result<()> {
    if n > MAX_INPUT {
        return Err("input exceeds 128 MiB".into());
    }
    Ok(())
}

pub struct Animation {
    decoder: Decoder<Box<dyn Read>>,
    size: (u32, u32),
    canvas: Vec<u8>,
    previous: Vec<u8>,
    pending: Option<Region>,
    pub delay: Duration,
}

#[derive(Clone, Copy)]
struct Region {
    offset: usize,
    row_bytes: usize,
    rows: usize,
    disposal: DisposalMethod,
}

impl Region {
    fn ranges(self, stride: usize) -> impl Iterator<Item = std::ops::Range<usize>> {
        (0..self.rows).map(move |i| {
            let start = self.offset + i * stride;
            start..start + self.row_bytes
        })
    }
}

impl Animation {
    fn new(input: Box<dyn Read>) -> Result<Self> {
        let mut options = DecodeOptions::new();
        options.set_color_output(ColorOutput::RGBA);
        options.check_frame_consistency(true);
        options.set_memory_limit(MemoryLimit::Bytes(NonZeroU64::new(MAX_PIXELS * 4).unwrap()));
        let decoder = options.read_info(input)?;
        let size = (u32::from(decoder.width()), u32::from(decoder.height()));
        check_size(size)?;
        let mut gif = Self {
            decoder,
            size,
            canvas: vec![0; (size.0 * size.1 * 4) as usize],
            previous: Vec::new(),
            pending: None,
            delay: Duration::ZERO,
        };
        if !gif.advance()? {
            return Err("GIF contains no frames".into());
        }
        Ok(gif)
    }

    pub fn advance(&mut self) -> Result<bool> {
        let Some(frame) = self.decoder.read_next_frame()? else {
            return Ok(false);
        };
        let stride = self.size.0 as usize * 4;
        if frame.height == 0
            || frame.width == 0
            || u32::from(frame.left) + u32::from(frame.width) > self.size.0
            || u32::from(frame.top) + u32::from(frame.height) > self.size.1
            || frame.buffer.len() != usize::from(frame.width) * 4 * usize::from(frame.height)
        {
            return Err("invalid GIF frame rectangle".into());
        }

        let rect = Region {
            offset: usize::from(frame.top) * stride + usize::from(frame.left) * 4,
            row_bytes: usize::from(frame.width) * 4,
            rows: frame.height.into(),
            disposal: frame.dispose,
        };
        // Disposal takes effect just before the following frame is drawn.
        // Background is transparent, so the terminal matte remains configurable.
        if let Some(old) = self.pending {
            match old.disposal {
                DisposalMethod::Background => {
                    for range in old.ranges(stride) {
                        self.canvas[range].fill(0);
                    }
                }
                DisposalMethod::Previous => {
                    for (range, row) in old
                        .ranges(stride)
                        .zip(self.previous.chunks_exact(old.row_bytes))
                    {
                        self.canvas[range].copy_from_slice(row);
                    }
                }
                _ => {}
            }
        }
        self.previous.clear();
        for (range, src) in rect
            .ranges(stride)
            .zip(frame.buffer.chunks_exact(rect.row_bytes))
        {
            let dst = &mut self.canvas[range];
            if rect.disposal == DisposalMethod::Previous {
                self.previous.extend_from_slice(dst);
            }
            if frame.transparent.is_none() {
                dst.copy_from_slice(src);
            } else {
                for (d, s) in dst
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(src.as_chunks::<4>().0)
                {
                    if s[3] != 0 {
                        d.copy_from_slice(s);
                    }
                }
            }
        }
        self.pending = Some(rect);
        self.delay = Duration::from_millis(u64::from(frame.delay.max(2)) * 10);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gif::{Encoder, Frame};
    use std::borrow::Cow;

    #[test]
    fn bounds_and_format_errors() {
        for shape in [(0, 1), (1, 32_769), (8192, 8192), (u32::MAX, u32::MAX)] {
            assert!(check_size(shape).is_err());
        }
        assert!(check_size((4096, 4096)).is_ok());
        assert!(check_length(MAX_INPUT + 1).is_err());
        assert!(Media::decode(Cursor::new(b"not a picture")).is_err());
        assert!(Media::decode(Cursor::new(b"GIF89a")).is_err());
    }

    fn sample_png(color: png::ColorType, depth: png::BitDepth) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut encoder = png::Encoder::new(&mut bytes, 11, 7);
            encoder.set_color(color);
            encoder.set_depth(depth);
            if color == png::ColorType::Indexed {
                encoder.set_palette(vec![3, 5, 7, 101, 113, 127, 249, 123, 58]);
                encoder.set_trns(vec![0, 111, 255]);
            }
            let bpp = color.samples()
                * if depth == png::BitDepth::Sixteen {
                    2
                } else {
                    1
                };
            let data: Vec<_> = (0..11 * 7 * bpp)
                .map(|i| {
                    if color == png::ColorType::Indexed {
                        (i % 3) as u8
                    } else {
                        (i * 73 + i / 3) as u8
                    }
                })
                .collect();
            encoder
                .write_header()
                .unwrap()
                .write_image_data(&data)
                .unwrap();
        }
        bytes
    }

    #[test]
    fn streaming_and_buffered_scale_identically() {
        use crate::scale::{Background, resize};
        use png::ColorType::*;
        for color in [Rgb, Rgba, Grayscale, GrayscaleAlpha, Indexed] {
            let data = sample_png(color, png::BitDepth::Eight);
            let buffered = Media::decode(Cursor::new(data.clone())).unwrap();
            for target in [(1, 1), (1, 31), (7, 3), (11, 7), (21, 19), (86, 2)] {
                let mut input = Input(Box::new(Cursor::new(data.clone())));
                let rows = input.png_rows().unwrap().unwrap();
                assert_eq!(
                    resize(rows, target, Background::Terminal).unwrap(),
                    resize(buffered.view(), target, Background::Terminal).unwrap()
                );
            }
        }
    }

    #[test]
    fn png_rewind_and_final_chunk() {
        let data = sample_png(png::ColorType::Rgba, png::BitDepth::Sixteen);
        let mut input = Input(Box::new(Cursor::new(data)));
        assert!(input.png_rows().unwrap().is_none());
        assert_eq!(input.buffered().unwrap().view().size, (11, 7));
        let mut data = sample_png(png::ColorType::Rgb, png::BitDepth::Eight);
        data.truncate(data.len() - 12);
        let mut input = Input(Box::new(Cursor::new(data)));
        let rows = input.png_rows().unwrap().unwrap();
        assert!(crate::scale::resize(rows, (8, 8), crate::scale::Background::Terminal).is_err());
    }

    #[test]
    fn animation_disposal_and_delay() {
        let mut data = Vec::new();
        {
            let mut encoder =
                Encoder::new(&mut data, 3, 1, &[0, 0, 0, 255, 0, 0, 0, 0, 255, 0, 255, 0]).unwrap();
            for (left, pixels, dispose, delay) in [
                (0, vec![1, 1, 1], DisposalMethod::Keep, 0),
                (1, vec![2], DisposalMethod::Previous, 7),
                (0, vec![3, 0], DisposalMethod::Background, 1),
                (2, vec![2], DisposalMethod::Keep, 10),
            ] {
                encoder
                    .write_frame(&Frame {
                        width: pixels.len() as u16,
                        height: 1,
                        left,
                        dispose,
                        delay,
                        transparent: Some(0),
                        buffer: Cow::Owned(pixels),
                        ..Frame::default()
                    })
                    .unwrap();
            }
        }
        let Media::Gif(mut gif) = Media::decode(Cursor::new(data)).unwrap() else {
            panic!()
        };
        assert_eq!(gif.delay, Duration::from_millis(20));
        assert_eq!(gif.canvas, [255, 0, 0, 255].repeat(3));
        assert!(gif.advance().unwrap());
        assert_eq!(gif.delay, Duration::from_millis(70));
        assert_eq!(&gif.canvas[4..8], &[0, 0, 255, 255]);
        assert!(gif.advance().unwrap());
        assert_eq!(&gif.canvas[..8], &[0, 255, 0, 255, 255, 0, 0, 255]);
        assert!(gif.advance().unwrap());
        assert_eq!(gif.canvas, [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255]);
        assert!(!gif.advance().unwrap());
    }
}
