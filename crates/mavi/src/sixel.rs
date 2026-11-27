//! Images as Sixel graphics, with a fixed palette and ordered dithering. A fixed palette
//! does not change from frame to frame, so a still picture does not flicker.

use std::io::Write;

/// Levels of red, green and blue: 6 * 7 * 6 = 252 colors, within the 256 registers that
/// Sixel terminals have. The eye sees more shades of green.
const LEVELS: [u32; 3] = [6, 7, 6];
const COLORS: usize = 252;

/// A horizontal dither: 16 thresholds in bit-reversed order, each row shifted by the same
/// order. Every row has the same average, so rows drawn several pixels tall show no
/// stripes.
const DITHER: [u8; 16] = [0, 8, 4, 12, 2, 10, 6, 14, 1, 9, 5, 13, 3, 11, 7, 15];

/// Reuses its buffers from frame to frame.
#[derive(Debug, Default)]
pub struct Encoder {
    levels: Vec<[[u8; 256]; 3]>,
    /// For each color, the sixel bits of each column in the current band.
    bits: Vec<u8>,
}

impl Encoder {
    /// Appends an RGBA image of `width` by `height` pixels, each pixel drawn as `scale` by
    /// `scale` terminal pixels. The height is cut to whole bands of six rows, so the image
    /// never reaches past the area it was sized for.
    ///
    /// Each Sixel pixel is `scale` terminal pixels tall through the pixel aspect ratio, so
    /// the terminal decodes one row per image row. The columns are terminal pixels, so the
    /// dither stays fine across.
    pub fn encode(&mut self, rgba: &[u8], width: u32, height: u32, scale: u32, out: &mut Vec<u8>) {
        let (width, height) = (width as usize, height as usize);
        let scale = scale.max(1) as usize;
        if self.levels.is_empty() {
            self.levels = dither_levels();
        }
        let out_width = width * scale;
        let rows = if height >= 6 { height / 6 * 6 } else { height };
        let _ = write!(out, "\x1bPq\"{scale};1;{out_width};{rows}");
        for (i, [r, g, b]) in palette().enumerate() {
            let _ = write!(out, "#{i};2;{r};{g};{b}");
        }
        self.bits.resize(COLORS * out_width, 0);
        let mut used = Vec::with_capacity(COLORS);
        let mut seen = [false; COLORS];
        for band in 0..rows.div_ceil(6) {
            for (bit, y) in (band * 6..(band * 6 + 6).min(rows)).enumerate() {
                let row = y * width;
                let shift = usize::from(DITHER[y & 15]);
                for x in 0..out_width {
                    let i = (row + x / scale) * 4;
                    let [r, g, b] = &self.levels[usize::from(DITHER[(x + shift) & 15])];
                    let color = (usize::from(r[usize::from(rgba[i])]) * 7
                        + usize::from(g[usize::from(rgba[i + 1])]))
                        * 6
                        + usize::from(b[usize::from(rgba[i + 2])]);
                    let cell = &mut self.bits[color * out_width + x];
                    if !seen[color] {
                        seen[color] = true;
                        used.push(color);
                    }
                    *cell |= 1 << bit;
                }
            }
            for &color in &used {
                let _ = write!(out, "#{color}");
                let bits = &mut self.bits[color * out_width..(color + 1) * out_width];
                let mut run = (0u8, 0usize);
                for cell in bits.iter_mut() {
                    let char = 63 + std::mem::take(cell);
                    if char == run.0 {
                        run.1 += 1;
                    } else {
                        write_run(out, run);
                        run = (char, 1);
                    }
                }
                if run.0 != b'?' {
                    write_run(out, run);
                }
                out.push(b'$');
            }
            for &color in &used {
                seen[color] = false;
            }
            used.clear();
            out.push(b'-');
        }
        out.extend_from_slice(b"\x1b\\");
    }
}

/// For each of the 16 dither thresholds, the red, green and blue level of each byte value.
fn dither_levels() -> Vec<[[u8; 256]; 3]> {
    (0..16)
        .map(|t| {
            let threshold = (t as f32 + 0.5) / 16.0 - 0.5;
            LEVELS.map(|levels| {
                let steps = (levels - 1) as f32;
                std::array::from_fn(|c| {
                    (c as f32 / 255.0 * steps + threshold)
                        .round()
                        .clamp(0.0, steps) as u8
                })
            })
        })
        .collect()
}

/// The palette as Sixel percentages, in index order.
fn palette() -> impl Iterator<Item = [u32; 3]> {
    let percent = |level: u32, levels: u32| (level * 100 + (levels - 1) / 2) / (levels - 1);
    (0..LEVELS[0]).flat_map(move |r| {
        (0..LEVELS[1]).flat_map(move |g| {
            (0..LEVELS[2]).map(move |b| {
                [
                    percent(r, LEVELS[0]),
                    percent(g, LEVELS[1]),
                    percent(b, LEVELS[2]),
                ]
            })
        })
    })
}

fn write_run(out: &mut Vec<u8>, (char, len): (u8, usize)) {
    if len > 3 {
        let _ = write!(out, "!{len}");
        out.push(char);
    } else {
        out.extend(std::iter::repeat_n(char, len));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sixel(rgba: &[u8], width: u32, height: u32, scale: u32) -> String {
        let mut out = Vec::new();
        Encoder::default().encode(rgba, width, height, scale, &mut out);
        String::from_utf8(out).unwrap()
    }

    /// The part after the palette.
    fn body(text: &str) -> &str {
        let palette_end = text.find("#251;2;100;100;100").unwrap() + "#251;2;100;100;100".len();
        &text[palette_end..]
    }

    #[test]
    fn the_palette_has_252_colors_from_black_to_white() {
        let colors: Vec<[u32; 3]> = palette().collect();
        assert_eq!(colors.len(), COLORS);
        assert_eq!(colors[0], [0, 0, 0]);
        assert_eq!(colors[COLORS - 1], [100, 100, 100]);
        assert_eq!(colors[5 * 7 * 6], [100, 0, 0]);
    }

    #[test]
    fn a_white_image_is_one_color_in_one_band() {
        let rgba = [255u8; 2 * 6 * 4];
        let text = sixel(&rgba, 2, 6, 1);
        assert!(text.starts_with("\x1bPq\"1;1;2;6#0;2;0;0;0"), "{text}");
        assert_eq!(body(&text), "#251~~$-\x1b\\");
    }

    #[test]
    fn scaled_pixels_repeat_across_and_grow_down_through_the_aspect_ratio() {
        let rgba = [255u8; 2 * 3 * 4];
        let text = sixel(&rgba, 2, 3, 2);
        // Three rows of two pixels each: the bits of rows 0 to 2 (63 + 7 = 'F').
        assert!(text.starts_with("\x1bPq\"2;1;4;3"), "{text}");
        assert_eq!(body(&text), "#251!4F$-\x1b\\");
    }

    #[test]
    fn neighbouring_rows_have_the_same_dither_average() {
        let average = |y: usize| -> usize {
            (0..16)
                .map(|x| usize::from(DITHER[(x + usize::from(DITHER[y & 15])) & 15]))
                .sum()
        };
        assert!((0..8).all(|y| average(y) == average(0)));
    }

    #[test]
    fn the_height_is_cut_to_whole_bands() {
        let rgba = [0u8; 8 * 4];
        let text = sixel(&rgba, 1, 8, 1);
        assert!(text.starts_with("\x1bPq\"1;1;1;6"), "{text}");
        assert_eq!(body(&text).matches('-').count(), 1);
    }

    #[test]
    fn two_colors_share_a_column_with_their_own_bits() {
        // Rows 0 to 2 white, rows 3 to 5 black: white has bits 0-2 (63 + 7 = 'F'), black
        // bits 3-5 (63 + 56 = 'w').
        let mut rgba = vec![255u8; 6 * 4];
        rgba[12..].fill(0);
        let text = sixel(&rgba, 1, 6, 1);
        assert_eq!(body(&text), "#251F$#0w$-\x1b\\");
    }

    #[test]
    fn mid_grey_dithers_between_two_levels() {
        let mut red: Vec<u8> = dither_levels().iter().map(|l| l[0][128]).collect();
        red.sort();
        red.dedup();
        assert_eq!(red, [2, 3]);
    }

    #[test]
    fn a_scaled_pixel_is_dithered_per_terminal_pixel() {
        let text = sixel(&[128, 128, 128, 255], 1, 1, 6);
        assert!(body(&text).matches('#').count() >= 2, "{text}");
    }
}
