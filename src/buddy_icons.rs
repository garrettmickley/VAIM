use anyhow::{bail, ensure, Context, Result};
use gif::{ColorOutput, DecodeOptions, DisposalMethod, Repeat};
use image::{codecs::jpeg::JpegDecoder, DynamicImage, ImageDecoder};
use std::{
    fs::File,
    io::{Cursor, Read},
    path::Path,
    time::Duration,
};

pub const MAX_ICON_BYTES: usize = 7_167;

pub struct BundledIcon {
    pub name: &'static str,
    pub bytes: &'static [u8],
}

// The array index is also the on-disk and wire ID. New art must be appended.
pub const BUNDLED: [BundledIcon; 8] = [
    BundledIcon {
        name: "Air Mail",
        bytes: include_bytes!("assets/buddy-icons/air-mail.gif"),
    },
    BundledIcon {
        name: "Starfield",
        bytes: include_bytes!("assets/buddy-icons/starfield.gif"),
    },
    BundledIcon {
        name: "Side B",
        bytes: include_bytes!("assets/buddy-icons/side-b.gif"),
    },
    BundledIcon {
        name: "Diamond Key",
        bytes: include_bytes!("assets/buddy-icons/diamond-key.gif"),
    },
    BundledIcon {
        name: "Save Point",
        bytes: include_bytes!("assets/buddy-icons/save-point.gif"),
    },
    BundledIcon {
        name: "Dial Tone",
        bytes: include_bytes!("assets/buddy-icons/dial-tone.gif"),
    },
    BundledIcon {
        name: "Ball Mouse",
        bytes: include_bytes!("assets/buddy-icons/ball-mouse.gif"),
    },
    BundledIcon {
        name: "Burned Mix",
        bytes: include_bytes!("assets/buddy-icons/burned-mix.gif"),
    },
];

pub fn bundled(id: usize) -> &'static BundledIcon {
    BUNDLED.get(id).unwrap_or(&BUNDLED[0])
}

pub struct IconFrame {
    pub rgba: Vec<u8>,
    pub duration: Duration,
}

pub struct DecodedIcon {
    pub size: usize,
    pub frames: Vec<IconFrame>,
    cycle: Duration,
    repeat: Repeat,
}

impl DecodedIcon {
    /// Returns the visible frame and the time until it changes again.
    pub fn frame_at(&self, elapsed: Duration) -> (usize, Option<Duration>) {
        let last = self.frames.len() - 1;
        if last == 0 {
            return (0, None);
        }
        if let Repeat::Finite(repeats) = self.repeat {
            if elapsed >= self.cycle * (u32::from(repeats) + 1) {
                return (last, None);
            }
        }
        let mut offset = Duration::from_nanos((elapsed.as_nanos() % self.cycle.as_nanos()) as u64);
        for (index, frame) in self.frames.iter().enumerate() {
            if offset < frame.duration {
                return (index, Some(frame.duration - offset));
            }
            offset -= frame.duration;
        }
        (last, None)
    }
}

pub fn extension(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        Some("gif")
    } else if bytes.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else {
        None
    }
}

fn check_length(length: u64) -> Result<()> {
    ensure!(
        length <= MAX_ICON_BYTES as u64,
        "This file is {length} bytes. Buddy icons must be under 7,168 bytes."
    );
    Ok(())
}

fn icon_size(width: u32, height: u32) -> Result<usize> {
    ensure!(
        width == height && matches!(width, 48 | 50),
        "This image is {width}×{height} pixels. Choose a 48×48 or 50×50 buddy icon."
    );
    Ok(width as usize)
}

pub fn read_import(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path).context("Could not open the buddy icon")?;
    let meta = file.metadata()?;
    ensure!(meta.is_file(), "Choose a GIF or JPEG file.");
    check_length(meta.len())?;
    let mut bytes = Vec::with_capacity(meta.len() as usize);
    file.take(MAX_ICON_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    decode(&bytes)?;
    Ok(bytes)
}

pub fn decode(bytes: &[u8]) -> Result<DecodedIcon> {
    check_length(bytes.len() as u64)?;
    match extension(bytes) {
        Some("gif") => decode_gif(bytes),
        Some("jpg") => {
            let mut decoder = JpegDecoder::new(Cursor::new(bytes)).context("Invalid JPEG image")?;
            let (w, h) = decoder.dimensions();
            let size = icon_size(w, h)?;
            let orientation = decoder.orientation()?;
            let mut image = DynamicImage::from_decoder(decoder).context("Invalid JPEG pixels")?;
            image.apply_orientation(orientation);
            Ok(DecodedIcon {
                size,
                frames: vec![IconFrame {
                    rgba: image.into_rgba8().into_raw(),
                    duration: Duration::ZERO,
                }],
                cycle: Duration::ZERO,
                repeat: Repeat::Finite(0),
            })
        }
        _ => bail!("Choose a GIF or JPEG. This file does not contain either image format."),
    }
}

fn decode_gif(bytes: &[u8]) -> Result<DecodedIcon> {
    let mut options = DecodeOptions::new();
    options.set_color_output(ColorOutput::RGBA);
    options.check_frame_consistency(true);
    let mut reader = options.read_info(bytes).context("Invalid GIF image")?;
    let size = icon_size(reader.width().into(), reader.height().into())?;
    let mut canvas = vec![0; size * size * 4];
    let mut frames = Vec::new();
    let mut cycle = Duration::ZERO;
    while let Some(frame) = reader.read_next_frame().context("Invalid GIF frame")? {
        ensure!(
            frame.width > 0 && frame.height > 0,
            "This GIF contains an empty frame."
        );
        let mut rgba = canvas.clone();
        let width = usize::from(frame.width);
        for (row, pixels) in frame.buffer.chunks_exact(width * 4).enumerate() {
            let start = ((usize::from(frame.top) + row) * size + usize::from(frame.left)) * 4;
            let region = start..start + pixels.len();
            for (dst, src) in rgba[region.clone()]
                .chunks_exact_mut(4)
                .zip(pixels.chunks_exact(4))
            {
                if src[3] != 0 {
                    dst.copy_from_slice(src);
                }
            }
            match frame.dispose {
                DisposalMethod::Background => canvas[region].fill(0),
                DisposalMethod::Previous => (),
                DisposalMethod::Keep | DisposalMethod::Any => {
                    canvas[region.clone()].copy_from_slice(&rgba[region]);
                }
            }
        }
        let duration = Duration::from_millis(u64::from(frame.delay) * 10);
        cycle += duration;
        frames.push(IconFrame { rgba, duration });
    }
    ensure!(!frames.is_empty(), "This GIF has no image frames.");
    // Some old animations omit timing on every frame. Give them a playable
    // cadence while preserving zero-delay compositing steps in timed GIFs.
    if cycle.is_zero() && frames.len() > 1 {
        for frame in &mut frames {
            frame.duration = Duration::from_millis(100);
        }
        cycle = Duration::from_millis(100 * frames.len() as u64);
    }
    Ok(DecodedIcon {
        size,
        frames,
        cycle,
        repeat: reader.repeat(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;

    fn animation(repeat: Repeat) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let palette = [0, 0, 0, 255, 0, 0, 0, 0, 255];
            let mut encoder = gif::Encoder::new(&mut bytes, 50, 50, &palette).unwrap();
            encoder.set_repeat(repeat).unwrap();
            for (left, indices, delay, dispose) in [
                (0, vec![1], 3, DisposalMethod::Keep),
                (0, vec![0, 2], 17, DisposalMethod::Previous),
                (2, vec![2], 20, DisposalMethod::Background),
                (3, vec![1], 10, DisposalMethod::Keep),
            ] {
                encoder
                    .write_frame(&gif::Frame {
                        left,
                        width: indices.len() as u16,
                        height: 1,
                        delay,
                        dispose,
                        transparent: Some(0),
                        buffer: Cow::Owned(indices),
                        ..Default::default()
                    })
                    .unwrap();
            }
        }
        bytes
    }

    #[test]
    fn decoded_gif_preserves_disposal_delays_and_loop_counts() {
        for (repeat, plays) in [
            (Repeat::Finite(0), Some(1)),
            (Repeat::Finite(2), Some(3)),
            (Repeat::Infinite, None),
        ] {
            let icon = decode(&animation(repeat)).unwrap();
            assert_eq!(icon.size, 50);
            let red = [255, 0, 0, 255];
            let blue = [0, 0, 255, 255];
            assert_eq!(&icon.frames[1].rgba[..4], &red);
            assert_eq!(&icon.frames[1].rgba[4..8], &blue);
            assert_eq!(&icon.frames[2].rgba[4..8], &[0; 4]);
            assert_eq!(&icon.frames[3].rgba[8..12], &[0; 4]);
            assert_eq!(
                icon.frame_at(Duration::from_millis(29)),
                (0, Some(Duration::from_millis(1)))
            );
            assert_eq!(
                icon.frame_at(Duration::from_millis(30)),
                (1, Some(Duration::from_millis(170)))
            );
            assert_eq!(icon.cycle, Duration::from_millis(500));
            if let Some(plays) = plays {
                assert_eq!(icon.frame_at(icon.cycle * plays), (3, None));
                assert_eq!(icon.frame_at(icon.cycle * (plays - 1)).0, 0);
            } else {
                assert_eq!(icon.frame_at(icon.cycle * 33).0, 0);
            }
        }
    }

    #[test]
    fn zero_delay_gif_steps_take_no_time_in_a_timed_animation() {
        let mut bytes = animation(Repeat::Infinite);
        let delays: Vec<_> = bytes
            .windows(3)
            .enumerate()
            .filter_map(|(index, tag)| (tag == [0x21, 0xf9, 4]).then_some(index + 4))
            .collect();
        assert_eq!(delays.len(), 4);
        bytes[delays[0]..delays[0] + 2].fill(0);
        let icon = decode(&bytes).unwrap();
        assert_eq!(
            icon.frame_at(Duration::ZERO),
            (1, Some(Duration::from_millis(170)))
        );
        for index in delays {
            bytes[index..index + 2].fill(0);
        }
        let icon = decode(&bytes).unwrap();
        assert_eq!(
            icon.frame_at(Duration::ZERO),
            (0, Some(Duration::from_millis(100)))
        );
    }

    #[test]
    fn builtins_have_stable_names_dimensions_and_motion() {
        for (i, icon) in BUNDLED.iter().enumerate() {
            let decoded = decode(icon.bytes).unwrap();
            assert_eq!(decoded.size, 48, "{}", icon.name);
            assert_eq!(decoded.frames.len() > 1, matches!(i, 1 | 2 | 5 | 7));
            if decoded.frames.len() > 1 {
                assert_ne!(decoded.frames[0].rgba, decoded.frames[1].rgba);
                assert_eq!(decoded.repeat, Repeat::Infinite);
            }
        }
        assert_eq!(bundled(usize::MAX).name, "Air Mail");
    }

    #[test]
    fn validates_original_file_content_size_and_dimensions() -> Result<()> {
        use image::{codecs::jpeg::JpegEncoder, ExtendedColorType};
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("renamed.gif");
        for (width, height) in [(48, 48), (50, 50), (48, 50), (64, 64)] {
            let mut jpg = Vec::new();
            JpegEncoder::new(&mut jpg).encode(
                &vec![128; (width * height) as usize],
                width,
                height,
                ExtendedColorType::L8,
            )?;
            std::fs::write(&path, &jpg)?;
            if width == height && width <= 50 {
                let bytes = read_import(&path)?;
                assert_eq!(extension(&bytes), Some("jpg"));
                assert_eq!(bytes, jpg);
                assert_eq!(decode(&bytes)?.size, width as usize);
            } else {
                assert!(read_import(&path)
                    .unwrap_err()
                    .to_string()
                    .contains(&format!("{width}×{height}")));
            }
        }
        let mut gif = animation(Repeat::Infinite);
        gif.resize(MAX_ICON_BYTES, 0); // GIF data ends at its trailer.
        std::fs::write(&path, &gif)?;
        assert_eq!(read_import(&path)?, gif);
        gif.push(0);
        std::fs::write(&path, &gif)?;
        assert!(read_import(&path)
            .unwrap_err()
            .to_string()
            .contains("7168 bytes"));
        assert!(decode(b"GIF89a").is_err() && decode(b"not an image").is_err());
        Ok(())
    }
}
