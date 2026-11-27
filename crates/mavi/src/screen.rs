//! Drawing images as half-block characters with truecolor.

#![allow(dead_code)]

use std::io::{self, Write};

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    cols: u16,
    rows: u16,
    cells: Vec<Cell>,
}

impl Frame {
    /// Packs an RGBA image of `width` by `height` pixels into `width` columns and
    /// `height / 2` rows (an odd last pixel row is dropped).
    pub fn from_rgba(rgba: &[u8], width: usize, height: usize) -> Frame {
        let _ = (rgba, width, height);
        todo!()
    }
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
    let _ = (out, frame, previous, status);
    todo!()
}
