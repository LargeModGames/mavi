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
    /// How many Sixel color registers there are.
    pub colors: Option<u32>,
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

/// A Kitty graphics query. tmux and screen take it as a window title, so it is left out
/// there.
const KITTY_QUERY: &[u8] = b"\x1b_Gi=31,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\";

/// The cell size in pixels, the number of Sixel color registers, and the primary device
/// attributes. Every terminal answers the last one, so its reply ends the wait.
const QUERY: &[u8] = b"\x1b[16t\x1b[?1;1;0S\x1b[c";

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
        while !has_da1(&reply) {
            match io::stdin().read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => reply.extend_from_slice(&buf[..n]),
            }
        }
        let _ = tx.send(reply);
    });
    let env = |name: &str| std::env::var(name).ok();
    let multiplexer = env("TMUX").is_some()
        || env("STY").is_some()
        || env("TERM").is_some_and(|t| t.starts_with("screen") || t.starts_with("tmux"));
    if !multiplexer {
        out.write_all(KITTY_QUERY)?;
    }
    out.write_all(QUERY)?;
    out.flush()?;
    let reply = rx.recv_timeout(timeout).unwrap_or_default();
    let mut support = parse(&reply);
    support.kitty |= cfg!(windows) && kitty_behind_conpty(env("TERM_PROGRAM").as_deref(), &reply);
    Ok(support)
}

/// On Windows, ConPTY cuts the reply to the Kitty query down to its last byte, a lone
/// `\`. That byte from a terminal known to show Kitty images counts as the reply; the
/// name alone does not, as a child console inherits it.
fn kitty_behind_conpty(term_program: Option<&str>, reply: &[u8]) -> bool {
    let lone_backslash = reply
        .iter()
        .enumerate()
        .any(|(i, &b)| b == b'\\' && (i == 0 || reply[i - 1] != 0x1b));
    term_program == Some("WezTerm") && lone_backslash
}

pub fn parse(reply: &[u8]) -> Support {
    let mut support = Support {
        kitty: find(reply, b"\x1b_Gi=31;OK").is_some(),
        ..Support::default()
    };
    for (private, params, end) in csi_replies(reply) {
        match (private, end, &params[..]) {
            (true, b'c', attributes) => support.sixel = attributes.contains(&4),
            (false, b't', &[6, h, w]) if h > 0 && w > 0 => support.cell = Some((w, h)),
            (true, b'S', &[1, 0, colors]) => support.colors = Some(colors),
            _ => {}
        }
    }
    support
}

/// The CSI replies in `reply`: whether they start with `?`, their numbers, and the final
/// byte. A reply with a number that does not parse is skipped.
fn csi_replies(reply: &[u8]) -> impl Iterator<Item = (bool, Vec<u32>, u8)> + '_ {
    let mut at = 0;
    std::iter::from_fn(move || {
        while let Some(start) = find(&reply[at..], b"\x1b[") {
            let body = &reply[at + start + 2..];
            let private = body.first() == Some(&b'?');
            let params = &body[usize::from(private)..];
            let len = params
                .iter()
                .position(|&b| !(b.is_ascii_digit() || b == b';'))?;
            at += start + 2 + usize::from(private) + len + 1;
            let numbers: Option<Vec<u32>> = std::str::from_utf8(&params[..len])
                .ok()?
                .split(';')
                .map(|p| p.parse().ok())
                .collect();
            if let Some(numbers) = numbers {
                return Some((private, numbers, params[len]));
            }
        }
        None
    })
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// True when `reply` holds the reply to the device attributes query.
fn has_da1(reply: &[u8]) -> bool {
    csi_replies(reply).any(|(private, _, end)| private && end == b'c')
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
                colors: None,
            }
        );
        assert_eq!(support.best(), Graphics::Sixel);
        assert!(has_da1(reply));
    }

    #[test]
    fn the_register_count_comes_before_the_device_attributes() {
        let reply = b"\x1b[6;22;10t\x1b[?1;0;1024S\x1b[?62;4;22;28;52c";
        assert!(has_da1(reply));
        let support = parse(reply);
        assert_eq!(support.colors, Some(1024));
        assert!(support.sixel);
        assert_eq!(support.cell, Some((10, 22)));
        // A VT340 setup of xterm has 16 registers.
        assert_eq!(parse(b"\x1b[?1;0;16S\x1b[?63;4c").colors, Some(16));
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
        assert!(kitty_behind_conpty(Some("WezTerm"), reply));
        assert!(!kitty_behind_conpty(Some("vscode"), reply));
        assert!(!kitty_behind_conpty(None, reply));
    }

    #[test]
    fn an_inherited_wezterm_name_without_the_cut_reply_is_not_kitty() {
        // Windows Terminal, started from a WezTerm shell: the name is inherited.
        let reply = b"\x1b[6;20;10t\x1b[?61;4;6;7;14;21;22;23;24;28;32;42;52c";
        assert!(!kitty_behind_conpty(Some("WezTerm"), reply));
        // A full Kitty reply ends with ESC \, which is not a lone backslash.
        assert!(!kitty_behind_conpty(
            Some("WezTerm"),
            b"\x1b_Gi=31;OK\x1b\\"
        ));
    }

    #[test]
    fn a_partial_or_empty_reply_supports_nothing() {
        assert_eq!(parse(b""), Support::default());
        assert_eq!(parse(b"\x1b[?62;4"), Support::default());
        assert!(!has_da1(b"\x1b[?62;4"));
        assert!(!has_da1(b"\x1b[?1;0;256S"));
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
