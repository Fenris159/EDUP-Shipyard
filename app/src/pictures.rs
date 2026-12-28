//! The pictures of the ships, made to the exact size they are shown at, and the program's own mark in the loaded theme's colour.

use slint::{Image, Rgba8Pixel, SharedPixelBuffer};
use std::collections::HashMap;

/// Size in the list, in logical pixels.
const WIDTH: f32 = 112.0;
const HEIGHT: f32 = 63.0;

include!(concat!(env!("OUT_DIR"), "/pictures.rs"));

fn decode(png: &[u8]) -> (usize, usize, Vec<u8>) {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(png));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("built-in picture");
    let mut data = vec![0; reader.output_buffer_size().expect("built-in picture")];
    let info = reader.next_frame(&mut data).expect("built-in picture");
    data.truncate(info.buffer_size());
    (info.width as usize, info.height as usize, data)
}

/// Each target pixel is the mean of the source pixels it covers.
fn resize(source: &[u8], (sw, sh): (usize, usize), (tw, th): (usize, usize), channels: usize) -> Vec<u8> {
    let spans = |from: usize, to: usize| -> Vec<Vec<(usize, f32)>> {
        let step = from as f32 / to as f32;
        (0..to)
            .map(|i| {
                let (a, b) = if step >= 1.0 {
                    (i as f32 * step, (i + 1) as f32 * step)
                } else {
                    let middle = (i as f32 + 0.5) * step;
                    ((middle - 0.5).max(0.0), (middle + 0.5).min(from as f32))
                };
                let mut span: Vec<_> = (a as usize..(b.ceil() as usize).min(from)).map(|k| (k, (b.min(k as f32 + 1.0) - a.max(k as f32)).max(0.0))).collect();
                let sum: f32 = span.iter().map(|s| s.1).sum();
                span.iter_mut().for_each(|s| s.1 /= sum);
                span
            })
            .collect()
    };
    let (xs, ys) = (spans(sw, tw), spans(sh, th));
    let mut out = Vec::with_capacity(tw * th * channels);
    for row in &ys {
        for column in &xs {
            for c in 0..channels {
                let mut sum = 0.5;
                for &(y, wy) in row {
                    for &(x, wx) in column {
                        sum += source[(y * sw + x) * channels + c] as f32 * wy * wx;
                    }
                }
                out.push(sum as u8);
            }
        }
    }
    out
}

/// Keeps what was drawn while the window is open; it goes with the window.
pub struct Pictures {
    scale: f32,
    made: HashMap<&'static str, Image>,
}

impl Pictures {
    pub fn new(scale: f32) -> Self {
        Self { scale: scale.max(1.0), made: HashMap::new() }
    }

    pub fn get(&mut self, model: &str) -> Image {
        let (name, png) = find(model);
        let scale = self.scale;
        self.made
            .entry(name)
            .or_insert_with(|| {
                let (w, h, data) = decode(png);
                let (tw, th) = ((WIDTH * scale).round() as usize, (HEIGHT * scale).round() as usize);
                let small = resize(&data, (w, h), (tw, th), data.len() / (w * h));
                let pixels: Vec<u8> =
                    if small.len() == tw * th * 3 { small } else { small.as_chunks::<4>().0.iter().flat_map(|p| [p[0], p[1], p[2]]).collect() };
                Image::from_rgb8(SharedPixelBuffer::clone_from_slice(&pixels, tw as u32, th as u32))
            })
            .clone()
    }
}

fn find(model: &str) -> (&'static str, &'static [u8]) {
    let known = |name: &str| PICTURES.binary_search_by(|p| p.0.cmp(name)).ok().map(|i| PICTURES[i]);
    known(model).or_else(|| known("unknown")).expect("built-in picture")
}

/// The mark on a tile of the given colour, with a light dot in its corner where there is news.
pub fn mark(tile: [u8; 3], ink: [u8; 3], size: usize, news: bool) -> Image {
    let (w, h, data) = decode(include_bytes!("../assets/icon/tray.png"));
    let small = resize(&data, (w, h), (size, size), 4);
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(size as u32, size as u32);
    for (to, from) in buffer.make_mut_slice().iter_mut().zip(small.as_chunks::<4>().0) {
        let mix = |i: usize| ((tile[i] as u32 * (255 - from[0] as u32) + ink[i] as u32 * from[0] as u32) / 255) as u8;
        *to = Rgba8Pixel { r: mix(0), g: mix(1), b: mix(2), a: from[3] };
    }
    if news {
        let (radius, ring) = (size as f32 * 0.19, size as f32 * 0.27);
        for (i, to) in buffer.make_mut_slice().iter_mut().enumerate() {
            let (x, y) = ((i % size) as f32 + 0.5, (i / size) as f32 + 0.5);
            let away = (x - (size as f32 - ring)).hypot(y - ring);
            // The ring keeps the dot apart from a tile of any colour.
            for (reach, colour) in [(ring, ink), (radius, [0xe9, 0xed, 0xea])] {
                let cover = (reach + 0.5 - away).clamp(0.0, 1.0);
                let mix = |old: u8, new: u8| (old as f32 + (new as f32 - old as f32) * cover) as u8;
                *to = Rgba8Pixel { r: mix(to.r, colour[0]), g: mix(to.g, colour[1]), b: mix(to.b, colour[2]), a: mix(to.a, 255) };
            }
        }
    }
    Image::from_rgba8(buffer)
}
