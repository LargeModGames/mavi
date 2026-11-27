//! Drawing images as half-block characters with truecolor.

use std::io::{self, Write};

use crossterm::cursor::MoveTo;
use crossterm::queue;
use crossterm::style::{Color, Colors, Print, ResetColor, SetColors};

/// One terminal cell: two image pixels, drawn as `▀` with the top pixel in the
/// foreground color and the bottom pixel in the background color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    /// The upper pixel.
    pub top: [u8; 3],
    /// The lower pixel.
    pub bottom: [u8; 3],
}

/// An image as terminal cells.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Frame {
    cols: u16,
    rows: u16,
    cells: Vec<Cell>,
}

impl Frame {
    /// Packs an RGBA image of `width` by `height` pixels into `width` columns and
    /// `height / 2` rows (an odd last pixel row is dropped).
    #[cfg(test)]
    pub fn from_rgba(rgba: &[u8], width: usize, height: usize) -> Frame {
        let mut frame = Frame::default();
        frame.fill(rgba, width, height);
        frame
    }

    /// Packs an image like [`Frame::from_rgba`], reusing this frame's cell buffer.
    pub fn fill(&mut self, rgba: &[u8], width: usize, height: usize) {
        let rows = height / 2;
        let pixel = |x: usize, y: usize| {
            let i = (y * width + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2]]
        };
        self.cells.clear();
        self.cells.extend((0..rows).flat_map(|y| {
            (0..width).map(move |x| Cell {
                top: pixel(x, 2 * y),
                bottom: pixel(x, 2 * y + 1),
            })
        }));
        self.cols = width as u16;
        self.rows = rows as u16;
    }
}

fn rgb([r, g, b]: [u8; 3]) -> Color {
    Color::Rgb { r, g, b }
}

/// Draws `frame` from the top-left corner and `status` on the row below it. With the
/// frame drawn last time, it writes only the cells that changed. The status line is
/// cut to the frame's width.
pub fn draw(
    out: &mut impl Write,
    frame: &Frame,
    previous: Option<&Frame>,
    status: &str,
) -> io::Result<()> {
    let previous = previous.filter(|p| p.cols == frame.cols && p.rows == frame.rows);
    let cols = usize::from(frame.cols);
    let mut cursor = None;
    let mut fg = None;
    let mut bg = None;
    for (i, cell) in frame.cells.iter().enumerate() {
        if previous.is_some_and(|p| p.cells[i] == *cell) {
            continue;
        }
        let (x, y) = ((i % cols) as u16, (i / cols) as u16);
        if cursor != Some((x, y)) {
            queue!(out, MoveTo(x, y))?;
        }
        let colors = Colors {
            foreground: (fg != Some(cell.top)).then_some(rgb(cell.top)),
            background: (bg != Some(cell.bottom)).then_some(rgb(cell.bottom)),
        };
        queue!(out, SetColors(colors), Print('▀'))?;
        fg = Some(cell.top);
        bg = Some(cell.bottom);
        cursor = Some((x + 1, y));
    }
    draw_status(out, frame.rows, cols, status)
}

/// Draws an encoded Kitty or Sixel image from the top-left corner, and `status` on row
/// `row`, cut to `cols` characters.
pub fn draw_image(
    out: &mut impl Write,
    image: &[u8],
    row: u16,
    cols: usize,
    status: &str,
) -> io::Result<()> {
    queue!(out, MoveTo(0, 0))?;
    out.write_all(image)?;
    draw_status(out, row, cols, status)
}

fn draw_status(out: &mut impl Write, row: u16, cols: usize, status: &str) -> io::Result<()> {
    // A preset file name can hold escape codes; they must not reach the terminal.
    let status: String = status
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    queue!(
        out,
        MoveTo(0, row),
        ResetColor,
        Print(format_args!("{status:<cols$.cols$}"))
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(width: usize, height: usize, color: impl Fn(usize, usize) -> [u8; 3]) -> Vec<u8> {
        let mut rgba = Vec::new();
        for y in 0..height {
            for x in 0..width {
                rgba.extend(color(x, y));
                rgba.push(255);
            }
        }
        rgba
    }

    fn drawn(frame: &Frame, previous: Option<&Frame>, status: &str) -> String {
        // NO_COLOR in the test environment would blank the color codes.
        crossterm::style::force_color_output(true);
        let mut out = Vec::new();
        draw(&mut out, frame, previous, status).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn status_line(rows: u16, text: &str) -> String {
        format!("\x1b[{};1H\x1b[0m{text}", rows + 1)
    }

    #[test]
    fn cells_pack_two_pixel_rows_left_to_right_then_down() {
        let rgba = image(2, 4, |x, y| [x as u8, y as u8, 7]);
        let frame = Frame::from_rgba(&rgba, 2, 4);
        assert_eq!((frame.cols, frame.rows), (2, 2));
        let pairs: Vec<_> = frame.cells.iter().map(|c| (c.top, c.bottom)).collect();
        assert_eq!(
            pairs,
            [
                ([0, 0, 7], [0, 1, 7]),
                ([1, 0, 7], [1, 1, 7]),
                ([0, 2, 7], [0, 3, 7]),
                ([1, 2, 7], [1, 3, 7]),
            ]
        );
    }

    #[test]
    fn an_odd_height_drops_the_last_pixel_row() {
        let rgba = image(3, 5, |_, y| [y as u8; 3]);
        let frame = Frame::from_rgba(&rgba, 3, 5);
        assert_eq!(frame.rows, 2);
        assert_eq!(frame.cells.len(), 6);
        assert!(frame.cells.iter().all(|c| c.bottom != [4; 3]));
    }

    #[test]
    fn an_unchanged_frame_writes_only_the_status_line() {
        let frame = Frame::from_rgba(&image(4, 4, |x, y| [x as u8, y as u8, 0]), 4, 4);
        assert_eq!(drawn(&frame, Some(&frame), "ok"), status_line(2, "ok  "));
    }

    #[test]
    fn one_changed_cell_writes_that_cell_only() {
        let before = Frame::from_rgba(&image(4, 4, |_, _| [0; 3]), 4, 4);
        let mut after = before.clone();
        after.cells[6].top = [9, 8, 7];
        assert_eq!(
            drawn(&after, Some(&before), ""),
            format!(
                "\x1b[2;3H\x1b[38;2;9;8;7;48;2;0;0;0m▀{}",
                status_line(2, "    ")
            )
        );
    }

    #[test]
    fn a_frame_of_another_size_is_drawn_in_full() {
        let small = Frame::from_rgba(&image(2, 2, |_, _| [0; 3]), 2, 2);
        let large = Frame::from_rgba(&image(3, 4, |_, _| [0; 3]), 3, 4);
        assert_eq!(drawn(&large, Some(&small), "").matches('▀').count(), 6);
    }

    #[test]
    fn the_status_line_is_cut_by_characters_and_padded_to_the_width() {
        let frame = Frame::from_rgba(&image(4, 2, |_, _| [0; 3]), 4, 2);
        assert_eq!(
            drawn(&frame, Some(&frame), "héllö wörld"),
            status_line(1, "héll")
        );
        assert_eq!(drawn(&frame, Some(&frame), "ö"), status_line(1, "ö   "));
    }

    #[test]
    fn control_characters_in_the_status_line_become_spaces() {
        let frame = Frame::from_rgba(&image(4, 2, |_, _| [0; 3]), 4, 2);
        assert_eq!(
            drawn(&frame, Some(&frame), "a\u{1b}[2J"),
            status_line(1, "a [2")
        );
    }

    #[test]
    fn an_image_goes_to_the_corner_and_the_status_below_it() {
        crossterm::style::force_color_output(true);
        let mut out = Vec::new();
        draw_image(&mut out, b"IMG", 5, 3, "status").unwrap();
        assert_eq!(
            String::from_utf8(out).unwrap(),
            format!("\x1b[1;1HIMG{}", status_line(5, "sta"))
        );
    }

    #[test]
    fn colors_are_written_only_when_they_change() {
        let frame = Frame::from_rgba(&image(3, 2, |x, _| [0, 0, (x / 2) as u8]), 3, 2);
        assert_eq!(
            drawn(&frame, None, ""),
            format!(
                "\x1b[1;1H\x1b[38;2;0;0;0;48;2;0;0;0m▀▀\x1b[38;2;0;0;1;48;2;0;0;1m▀{}",
                status_line(1, "   ")
            )
        );
    }

    #[test]
    fn a_change_of_only_the_bottom_pixel_writes_only_the_background() {
        let frame = Frame::from_rgba(&image(2, 4, |x, y| [0, 0, (x * (y % 2)) as u8]), 2, 4);
        assert!(drawn(&frame, None, "").starts_with(
            "\x1b[1;1H\x1b[38;2;0;0;0;48;2;0;0;0m▀\x1b[48;2;0;0;1m▀\x1b[2;1H\x1b[48;2;0;0;0m▀"
        ));
    }
}
