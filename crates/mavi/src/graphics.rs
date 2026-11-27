//! How the image reaches the terminal: half blocks, or real pixels through the Kitty or
//! Sixel protocol.

use std::io::{self, Read, Write};
use std::time::Duration;

/// The image protocol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Graphics {
    /// `▀` characters with two pixels per cell; works in every truecolor terminal.
    Blocks,
    Kitty,
    Sixel,
}

impl std::str::FromStr for Graphics {
    type Err = String;

    fn from_str(name: &str) -> Result<Graphics, String> {
        match name {
            "blocks" => Ok(Graphics::Blocks),
            "kitty" => Ok(Graphics::Kitty),
            "sixel" => Ok(Graphics::Sixel),
            _ => Err(format!(
                "--graphics takes kitty, sixel or blocks, not: {name}"
            )),
        }
    }
}

/// What the terminal answered to the queries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Support {
    pub kitty: bool,
    pub sixel: bool,
    /// Pixels per cell, width and height.
    pub cell: Option<(u32, u32)>,
}

impl Support {
    /// Kitty before Sixel, as Kitty images scale and need no palette.
    pub fn best(&self) -> Graphics {
        if self.kitty {
            Graphics::Kitty
        } else if self.sixel {
            Graphics::Sixel
        } else {
            Graphics::Blocks
        }
    }
}

/// A Kitty graphics query, the cell size in pixels, and the primary device attributes.
/// Every terminal answers the last one, so its reply ends the wait.
const QUERY: &[u8] = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[16t\x1b[c";

/// The cell size when the terminal does not report one; Windows Terminal reports this.
pub const DEFAULT_CELL: (u32, u32) = (10, 20);

/// Asks the terminal, in raw mode, what it supports. Without a reply in `timeout` it
/// supports nothing; the reader thread then stays, and takes key presses, until a late
/// reply arrives.
pub fn query(out: &mut impl Write, timeout: Duration) -> io::Result<Support> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut reply = Vec::new();
        // At least the buffer size of stdin, so no byte stays behind in its buffer.
        let mut buf = [0u8; 8192];
        while da1_end(&reply).is_none() {
            match io::stdin().read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => reply.extend_from_slice(&buf[..n]),
            }
        }
        let _ = tx.send(reply);
    });
    out.write_all(QUERY)?;
    out.flush()?;
    let mut support = rx
        .recv_timeout(timeout)
        .map_or_else(|_| Support::default(), |r| parse(&r));
    let term_program = std::env::var("TERM_PROGRAM").ok();
    support.kitty |= cfg!(windows) && kitty_behind_conpty(term_program.as_deref());
    Ok(support)
}

/// On Windows, ConPTY drops the reply to the Kitty query, so a terminal known to show
/// Kitty images counts by its name.
fn kitty_behind_conpty(term_program: Option<&str>) -> bool {
    term_program == Some("WezTerm")
}

pub fn parse(reply: &[u8]) -> Support {
    let csi = |prefix: &[u8], end: u8| -> Option<Vec<u32>> {
        let start = find(reply, prefix)? + prefix.len();
        let len = reply[start..].iter().position(|&b| b == end)?;
        let params = std::str::from_utf8(&reply[start..start + len]).ok()?;
        params.split(';').map(|p| p.parse().ok()).collect()
    };
    Support {
        kitty: find(reply, b"\x1b_Gi=31;OK").is_some(),
        sixel: csi(b"\x1b[?", b'c').is_some_and(|attributes| attributes.contains(&4)),
        cell: csi(b"\x1b[6;", b't').and_then(|hw| match hw[..] {
            [h, w] if h > 0 && w > 0 => Some((w, h)),
            _ => None,
        }),
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Where the reply to the device attributes query ends.
fn da1_end(reply: &[u8]) -> Option<usize> {
    let start = find(reply, b"\x1b[?")? + 3;
    let len = reply[start..]
        .iter()
        .position(|&b| !(b.is_ascii_digit() || b == b';'))?;
    (reply[start + len] == b'c').then_some(start + len)
}

/// The cell size from the window size in pixels, when the terminal reports one.
pub fn cell_size(window: &crossterm::terminal::WindowSize) -> Option<(u32, u32)> {
    (window.width > 0 && window.height > 0 && window.columns > 0 && window.rows > 0).then(|| {
        (
            u32::from(window.width / window.columns).max(1),
            u32::from(window.height / window.rows).max(1),
        )
    })
}

/// The engine size and the Sixel enlargement for `cols` by `rows` cells, one row left for
/// the status line.
pub fn image_size(graphics: Graphics, (cols, rows): (u16, u16), cell: (u32, u32)) -> Size {
    let (cols, rows) = (
        u32::from(cols.max(1)),
        u32::from(rows.saturating_sub(1).max(1)),
    );
    if graphics == Graphics::Blocks {
        return Size {
            width: cols,
            height: rows * 2,
            scale: 1,
        };
    }
    let (width, height) = (cols * cell.0, rows * cell.1);
    let scale = (1..)
        .find(|s| (width / s) * (height / s) <= MAX_PIXELS)
        .unwrap_or(1);
    let mut height = (height / scale).max(1);
    if graphics == Graphics::Sixel && height >= 6 {
        // Sixel draws whole bands of six rows.
        height -= height % 6;
    }
    Size {
        width: (width / scale).max(1),
        height,
        scale,
    }
}

/// The most pixels the engine renders for an image protocol; more costs GPU readback and
/// terminal bandwidth for a picture that the eye does not see as sharper.
const MAX_PIXELS: u32 = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub width: u32,
    pub height: u32,
    /// Each engine pixel is this many terminal pixels wide and high (Sixel only).
    pub scale: u32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_terminal_has_sixel_and_a_cell_size() {
        let reply = b"\x1b[6;20;10t\x1b[?61;4;6;7;14;21;22;23;24;28;32;42;52c";
        let support = parse(reply);
        assert_eq!(
            support,
            Support {
                kitty: false,
                sixel: true,
                cell: Some((10, 20)),
            }
        );
        assert_eq!(support.best(), Graphics::Sixel);
        assert_eq!(da1_end(reply), Some(reply.len() - 1));
    }

    #[test]
    fn a_kitty_reply_wins_over_sixel() {
        let reply = b"\x1b_Gi=31;OK\x1b\\\x1b[6;18;9t\x1b[?62;4;22c";
        assert_eq!(parse(reply).best(), Graphics::Kitty);
    }

    #[test]
    fn wezterm_on_windows_answers_without_kitty_but_is_known_by_name() {
        // The reply WezTerm gives through ConPTY: the Kitty answer is cut to its last byte.
        let reply = b"\\\x1b[?65;4;6;18;22;52c";
        assert_eq!(parse(reply).best(), Graphics::Sixel);
        assert!(kitty_behind_conpty(Some("WezTerm")));
        assert!(!kitty_behind_conpty(Some("vscode")));
        assert!(!kitty_behind_conpty(None));
    }

    #[test]
    fn a_partial_or_empty_reply_supports_nothing() {
        assert_eq!(parse(b""), Support::default());
        assert_eq!(parse(b"\x1b[?62;4"), Support::default());
        assert_eq!(da1_end(b"\x1b[?62;4"), None);
        assert_eq!(parse(b"\x1b[?62;22c").best(), Graphics::Blocks);
    }

    #[test]
    fn the_cell_size_comes_from_the_window_pixels_when_reported() {
        use crossterm::terminal::WindowSize;
        let foot = WindowSize {
            rows: 44,
            columns: 88,
            width: 880,
            height: 968,
        };
        assert_eq!(cell_size(&foot), Some((10, 22)));
        let unreported = WindowSize {
            width: 0,
            height: 0,
            ..foot
        };
        assert_eq!(cell_size(&unreported), None);
    }

    #[test]
    fn blocks_use_two_pixels_per_cell() {
        let size = image_size(Graphics::Blocks, (80, 24), DEFAULT_CELL);
        assert_eq!((size.width, size.height, size.scale), (80, 46, 1));
    }

    #[test]
    fn pixel_images_stay_within_the_budget() {
        let size = image_size(Graphics::Sixel, (120, 36), (10, 20));
        assert_eq!(size.scale, 3);
        assert_eq!((size.width, size.height), (400, 228));
        assert!(size.width * size.height <= MAX_PIXELS);
        let small = image_size(Graphics::Kitty, (20, 6), (10, 20));
        assert_eq!((small.width, small.height, small.scale), (200, 100, 1));
    }

    #[test]
    fn the_flag_names_parse() {
        assert_eq!("sixel".parse(), Ok(Graphics::Sixel));
        assert!("png".parse::<Graphics>().is_err());
    }
}
