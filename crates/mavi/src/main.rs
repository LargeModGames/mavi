//! mavi: MilkDrop presets for any music, drawn in the terminal.

mod args;
mod audio;
mod graphics;
mod marks;
mod presets;
mod screen;
mod settings;

use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

use crossterm::event::{self, Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers};
use crossterm::terminal::{self, ClearType};
use crossterm::{cursor, execute, queue, style};
use tidewarp::{ComfortMode, Config, Engine, PresetId, Transition};
use tidewarp_term::{kitty, sixel};

use args::{Args, Parsed};
use audio::Capture;
use graphics::{Graphics, Support};
use presets::Playlist;
use screen::Frame;
use settings::Settings;
use tidewarp::TextureFolder;

/// Seconds before the next preset blends in, unless the preset is held.
const SECONDS_PER_PRESET: f64 = 30.0;
const BLEND_SECONDS: f64 = 3.0;
/// How long a message stays on the status line.
const MESSAGE_TIME: Duration = Duration::from_secs(3);
/// How long the hint about a preset folder stays on the status line.
const HINT_TIME: Duration = Duration::from_secs(15);
/// One tidewarp step, rounded up so that a frame never runs zero steps.
const FRAME_TIME: Duration = Duration::from_nanos(16_666_667);
/// How often a failed, missing or outdated audio capture is opened again.
const AUDIO_CHECK: Duration = Duration::from_secs(2);

fn describe(capture: &Result<Capture, String>) -> String {
    match capture {
        Ok(capture) => capture.source().to_string(),
        Err(e) => format!("no audio: {e}"),
    }
}

const WARNING: &str = "\
mavi plays MilkDrop presets, which may contain flashing lights, fast motion
and patterns.

Some people can have a seizure or feel unwell when they see flashing lights
or patterns, also with no history of epilepsy. If you or anyone in your
family has epilepsy, ask a doctor before you use mavi. Stop at once if you
feel dizzy or sick, or have changes in vision or muscle twitches.

The photosensitive mode slows down brightness changes, dims bright peaks and
blends presets slowly. It lowers the risk, but it does not remove it.

  Enter   continue
  p       continue in the photosensitive mode
  q       quit";

fn main() {
    let arguments = std::env::args_os()
        .skip(1)
        .map(|a| a.to_string_lossy().into_owned());
    let mut args = match args::parse(arguments) {
        Ok(Parsed::Run(args)) => args,
        Ok(Parsed::Help) => {
            print!("{}", args::HELP);
            return;
        }
        Ok(Parsed::Version) => {
            println!("mavi {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        Err(message) => {
            eprintln!("mavi: {message}\n\n{}", args::HELP);
            std::process::exit(2);
        }
    };
    settings::prepare();
    if args.folder.is_none() {
        args.folder = settings::presets_folder();
    }
    let mut settings = Settings::load();
    if args.photosensitive {
        settings.photosensitive = true;
    }
    let result = run(&args, &mut settings);
    if let Err(e) = settings.save() {
        eprintln!("mavi: cannot save the settings: {e}");
    }
    if let Err(e) = result {
        eprintln!("mavi: {e}");
        std::process::exit(1);
    }
}

fn run(args: &Args, settings: &mut Settings) -> io::Result<()> {
    // ALSA can print to stderr while it probes devices, so this comes before the screen.
    let capture = Capture::open();
    // The colors are the picture, so NO_COLOR does not apply.
    style::force_color_output(true);
    let terminal = Terminal::enter(&mut io::stdout())?;
    let mut out = io::BufWriter::with_capacity(1 << 20, io::stdout());
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        default_hook(info);
        // An unwind would flush the queued frame over the message on the normal screen.
        std::process::exit(101);
    }));
    let support = if args.graphics == Some(Graphics::Blocks) {
        Support::default()
    } else {
        graphics::query(&mut out, QUERY_TIMEOUT)?
    };
    let mode = args.graphics.unwrap_or_else(|| support.best());
    KITTY_USED.store(mode == Graphics::Kitty, Ordering::Relaxed);
    let display = Display {
        mode,
        // kitty does not answer the cell query when it follows the Kitty query.
        cell: support
            .cell
            .or_else(|| {
                terminal::window_size()
                    .ok()
                    .and_then(|w| graphics::cell_size(&w))
            })
            .unwrap_or(graphics::DEFAULT_CELL),
        shown: args.cell.or(settings.cell),
        colors: support.colors.unwrap_or(256),
        kitty_files: support.kitty_files,
    };
    let result = play(&mut out, args, settings, capture, display);
    let _ = out.flush();
    drop(terminal);
    result
}

/// Raw mode and the alternate screen; dropping it restores the terminal, also when the
/// setup failed halfway.
struct Terminal;

impl Terminal {
    fn enter(out: &mut impl Write) -> io::Result<Terminal> {
        terminal::enable_raw_mode()?;
        let guard = Terminal;
        execute!(
            out,
            terminal::EnterAlternateScreen,
            cursor::Hide,
            terminal::DisableLineWrap
        )?;
        Ok(guard)
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        restore();
    }
}

/// Set when Kitty images are on the screen, so that [`restore`] removes them.
static KITTY_USED: AtomicBool = AtomicBool::new(false);

/// The id of mavi's Kitty image.
const KITTY_ID: u32 = 1;

/// How long the terminal has to answer the graphics queries.
const QUERY_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy)]
struct Display {
    mode: Graphics,
    /// Pixels per cell, width and height.
    cell: (u32, u32),
    /// The cell size on the screen that the user gave, when the terminal reports another.
    shown: Option<(u32, u32)>,
    /// Sixel color registers.
    colors: u32,
    /// Kitty frames go through temporary files instead of the terminal stream.
    kitty_files: bool,
}

fn restore() {
    let mut out = io::stdout();
    if KITTY_USED.load(Ordering::Relaxed) {
        let mut delete = Vec::new();
        kitty::delete(KITTY_ID, &mut delete);
        let _ = out.write_all(&delete);
    }
    let _ = execute!(
        out,
        style::ResetColor,
        terminal::EnableLineWrap,
        cursor::Show,
        terminal::LeaveAlternateScreen
    );
    let _ = terminal::disable_raw_mode();
}

/// A key press, or `None` for key releases and other events.
fn pressed(event: &Event) -> Option<&KeyEvent> {
    match event {
        Event::Key(key) if key.kind == KeyEventKind::Press => Some(key),
        _ => None,
    }
}

fn quits(key: &KeyEvent) -> bool {
    matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
        || (key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL))
}

/// What a key asks for while presets play.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Quit,
    Next,
    Previous,
    Hold,
    Favourite,
    FavouritesOnly,
    Hide,
    Photosensitive,
    OpenSearch,
    /// Adds a character to the search.
    Type(char),
    /// Removes the last character of the search.
    Erase,
    /// Goes to the next preset that the search finds.
    Find,
    CloseSearch,
}

/// The command for a key. While the search line is open, the keys go to it and only
/// Ctrl+C quits.
fn command(key: &KeyEvent, searching: bool) -> Option<Command> {
    if searching {
        return match key.code {
            KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => {
                Some(Command::Quit)
            }
            KeyCode::Char(typed) if types_text(key.modifiers) => Some(Command::Type(typed)),
            KeyCode::Backspace => Some(Command::Erase),
            KeyCode::Enter => Some(Command::Find),
            KeyCode::Esc => Some(Command::CloseSearch),
            _ => None,
        };
    }
    if quits(key) {
        return Some(Command::Quit);
    }
    match key.code {
        KeyCode::Char('n') | KeyCode::Right => Some(Command::Next),
        KeyCode::Char('p') | KeyCode::Left => Some(Command::Previous),
        KeyCode::Char(' ') => Some(Command::Hold),
        KeyCode::Char('*') => Some(Command::Favourite),
        KeyCode::Char('F') => Some(Command::FavouritesOnly),
        KeyCode::Char('x') => Some(Command::Hide),
        KeyCode::Char('f') => Some(Command::Photosensitive),
        KeyCode::Char('/') => Some(Command::OpenSearch),
        _ => None,
    }
}

/// Whether a character key with `modifiers` types text: not with Ctrl or Alt alone,
/// but with both, which is AltGr on Windows layouts.
fn types_text(modifiers: KeyModifiers) -> bool {
    let both = KeyModifiers::CONTROL | KeyModifiers::ALT;
    let chord = modifiers & both;
    chord.is_empty() || chord == both
}

/// Shows the photosensitivity warning until the user answers; false when they quit.
fn accept_warning(out: &mut impl Write, settings: &mut Settings) -> io::Result<bool> {
    queue!(out, terminal::Clear(ClearType::All))?;
    for (row, line) in WARNING.lines().enumerate() {
        queue!(out, cursor::MoveTo(2, row as u16 + 1), style::Print(line))?;
    }
    out.flush()?;
    loop {
        let event = event::read()?;
        let Some(key) = pressed(&event) else {
            continue;
        };
        if quits(key) {
            return Ok(false);
        }
        match key.code {
            KeyCode::Enter => {}
            KeyCode::Char('p') => settings.photosensitive = true,
            _ => continue,
        }
        settings.warning_accepted = true;
        queue!(out, terminal::Clear(ClearType::All))?;
        return Ok(true);
    }
}

fn comfort(settings: &Settings) -> ComfortMode {
    if settings.photosensitive {
        ComfortMode::Photosensitive
    } else {
        ComfortMode::Off
    }
}

const KEYS: &str =
    "n/p next/prev  space hold  / search  * fav  F favs only  x hide  f photosensitive  q quit";
const KEYS_SHORT: &str = "n p space / * F x f q";
const SEARCH_KEYS: &str = "enter next match  esc close";
const SEARCH_KEYS_SHORT: &str = "enter esc";

/// `count` with the word for one or for many.
fn counted(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

/// The preset name for the status line with its marks.
fn title(
    name: &str,
    favourite: bool,
    favourites_only: bool,
    hold: bool,
    photosensitive: bool,
    skipped: usize,
) -> String {
    let mut title = String::new();
    if favourite {
        title.push_str("* ");
    }
    title.push_str(name);
    for (on, mark) in [
        (favourites_only, "  [favourites]"),
        (hold, "  [held]"),
        (photosensitive, "  [photosensitive]"),
    ] {
        if on {
            title.push_str(mark);
        }
    }
    if skipped > 0 {
        title.push_str(&format!(
            "  [{}]",
            counted(skipped, "line skipped", "lines skipped")
        ));
    }
    title
}

/// The columns for the text on the left of `keys` in a row of `width` columns.
fn room(width: usize, keys: &str) -> usize {
    width.saturating_sub(keys.chars().count() + 3)
}

/// The status line for `width` columns: the keys stay on the right, with their words
/// only when the title, the source and the frame rate fit beside them. When space runs
/// out, the source goes next, then the frame rate, and then the title is cut.
fn status_line(width: usize, title: &str, source: &str, fps: &str) -> String {
    let candidates = [
        format!(" {title}  |  {source}  |  {fps}"),
        format!(" {title}  |  {fps}"),
        format!(" {title}"),
    ];
    let keys = if candidates[0].chars().count() <= room(width, KEYS) {
        KEYS
    } else {
        KEYS_SHORT
    };
    let room = room(width, keys);
    let left = candidates
        .iter()
        .find(|c| c.chars().count() <= room)
        .unwrap_or(&candidates[2]);
    row(width, left, keys)
}

/// A row of `width` columns with `keys` on the right; a `left` that is too long is cut.
fn row(width: usize, left: &str, keys: &str) -> String {
    let room = room(width, keys);
    let mut left = if left.chars().count() <= room {
        left.to_string()
    } else {
        let cut: String = left.chars().take(room.saturating_sub(1)).collect();
        format!("{cut}\u{2026}")
    };
    let gap = width.saturating_sub(left.chars().count() + keys.chars().count() + 1);
    left.extend(std::iter::repeat_n(' ', gap));
    format!("{left}{keys} ")
}

/// The open search line.
#[derive(Debug, Default)]
struct Search {
    query: String,
    matches: usize,
    /// The preset that Enter blends to.
    next: Option<String>,
}

impl Search {
    /// Searches again, after the query or the playlist changed.
    fn refresh(&mut self, playlist: &Playlist) {
        self.matches = playlist.count(&self.query);
        self.next = playlist.next_match(&self.query);
    }
}

/// Types into, erases from or closes the open search line.
fn edit_search(search: &mut Option<Search>, edit: Command) {
    match edit {
        Command::Type(typed) => {
            if let Some(search) = search {
                search.query.push(typed);
            }
        }
        Command::Erase => {
            if let Some(search) = search {
                search.query.pop();
            }
        }
        Command::CloseSearch => *search = None,
        _ => {}
    }
}

/// The status line while the search is open: the query, then `note` or what the
/// search finds. The key hint shortens, and then goes, when the query needs the room.
fn search_line(width: usize, search: &Search, favourites_only: bool, note: Option<&str>) -> String {
    let scope = if favourites_only {
        " in favourites"
    } else {
        ""
    };
    let count = if search.query.is_empty() {
        counted(search.matches, "preset", "presets")
    } else {
        counted(search.matches, "match", "matches")
    };
    let found = match (note, search.matches, &search.next) {
        (Some(note), _, _) => note.to_string(),
        (None, 0, _) => format!("no match{scope}"),
        (None, _, Some(next)) => format!("{count}{scope}  next: {next}"),
        (None, _, None) => format!("{count}{scope}, playing now"),
    };
    let query = format!(" /{}_", search.query);
    let hint = [SEARCH_KEYS, SEARCH_KEYS_SHORT, ""]
        .into_iter()
        .find(|keys| query.chars().count() <= room(width, keys));
    match hint {
        Some(keys) => row(width, &format!("{query}  {found}"), keys),
        None => row(width, &query_tail(&search.query, room(width, "")), ""),
    }
}

/// The end of `query` with the cursor in `room` columns.
fn query_tail(query: &str, room: usize) -> String {
    let skip = query.chars().count().saturating_sub(room.saturating_sub(4));
    let tail: String = query.chars().skip(skip).collect();
    format!(" /\u{2026}{tail}_")
}

/// The status line hint when no preset file was found, with or without a preset folder.
fn preset_hint(folder_given: bool, presets: &str) -> String {
    if folder_given {
        "no .milk/.milk2 files in that folder: built-ins play".to_string()
    } else {
        format!("built-ins only: put presets in {presets}")
    }
}

/// A new seed for each run, so rand() and the random textures roll again, as in
/// MilkDrop. The engine mixes each load into it, so a preset loaded again rolls too.
fn run_seed() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64)
}

/// The engine and the preset it plays.
struct Player {
    engine: Engine,
    gpu: bool,
    playlist: Playlist,
    marks: marks::Store,
    loaded: Option<PresetId>,
    name: String,
    /// Statements of the current preset that tidewarp left out because they do not compile.
    skipped: usize,
    switched: Instant,
    textures: TextureFolder,
    /// A message for the status line and the moment it goes.
    message: Option<(String, Instant)>,
}

impl Player {
    /// Starts the playlist's current preset, or the first one that loads after `advance`
    /// moves on, until the list is around; false when none loads.
    fn try_show(&mut self, advance: impl Fn(&mut Playlist), transition: Transition) -> bool {
        let first = self.playlist.position();
        for _ in 0..self.playlist.len().max(1) {
            let entry = self.playlist.current().clone();
            if let Some(text) = entry.text()
                && let Ok(id) = self.engine.load_preset(&text)
            {
                if self.start(id, transition) {
                    if let Some(old) = self.loaded.replace(id) {
                        let _ = self.engine.unload_preset(old);
                    }
                    self.name = entry.name();
                    self.skipped = self.engine.skipped(id).len();
                    self.switched = Instant::now();
                    return true;
                }
                let _ = self.engine.unload_preset(id);
            }
            advance(&mut self.playlist);
            if self.playlist.position() == first {
                break;
            }
        }
        false
    }

    /// Starts the playlist's current preset, or the first one after it in `direction`
    /// that loads.
    fn show(&mut self, direction: isize, transition: Transition) {
        let advance = if direction < 0 {
            Playlist::previous
        } else {
            Playlist::next
        };
        if !self.try_show(advance, transition) {
            self.name = "no preset loads".to_string();
            self.skipped = 0;
            self.switched = Instant::now();
        }
    }

    /// Blends to the next other preset that a search for `query` finds and that loads;
    /// the current preset stays when there is none.
    fn find(&mut self, query: &str) {
        let before = self.playlist.position();
        let again = |playlist: &mut Playlist| {
            playlist.find_except(query, before);
        };
        if self.playlist.find(query) && !self.try_show(again, Transition::Blend(BLEND_SECONDS)) {
            self.playlist.set_position(before);
            self.say("no match loads".to_string());
        }
    }

    /// Switches to a loaded preset with the textures it samples. The engine keeps them
    /// for the running preset only, so memory stays bounded by one or two presets.
    fn start(&mut self, id: PresetId, transition: Transition) -> bool {
        let added = self.textures.add_needed(&mut self.engine, id);
        let switched = self.engine.switch_to(id, transition).is_ok();
        for name in &added {
            self.engine.remove_texture(name);
        }
        switched
    }

    fn step(&mut self, direction: isize) {
        if direction < 0 {
            self.playlist.previous();
        } else {
            self.playlist.next();
        }
        self.show(direction, Transition::Blend(BLEND_SECONDS));
    }

    /// Shows `text` on the status line for [`MESSAGE_TIME`].
    fn say(&mut self, text: String) {
        self.say_for(text, MESSAGE_TIME);
    }

    fn say_for(&mut self, text: String, time: Duration) {
        self.message = Some((text, Instant::now() + time));
    }

    fn message(&self) -> Option<&str> {
        self.message
            .as_ref()
            .filter(|(_, until)| Instant::now() < *until)
            .map(|(text, _)| text.as_str())
    }

    fn toggle_favourite(&mut self) {
        self.playlist.toggle_favourite();
        if let Err(e) = self
            .marks
            .save(marks::FAVOURITES, self.playlist.favourites())
        {
            self.say(format!("cannot save the favourites: {e}"));
        }
    }

    fn toggle_favourites_only(&mut self) {
        let before = self.playlist.position();
        if !self.playlist.toggle_favourites_only() {
            self.say("no favourites yet: * marks one".to_string());
            return;
        }
        if self.playlist.position() != before {
            self.show(1, Transition::Blend(BLEND_SECONDS));
        }
        let playing = self.playlist.playing();
        self.say(if self.playlist.favourites_only() {
            format!("playing {}", counted(playing, "favourite", "favourites"))
        } else {
            format!("playing all {}", counted(playing, "preset", "presets"))
        });
    }

    fn hide(&mut self) {
        let name = self.playlist.current().name();
        if !self.playlist.hide() {
            self.say("the last preset cannot be hidden".to_string());
            return;
        }
        self.show(1, Transition::Blend(BLEND_SECONDS));
        match self.marks.save(marks::HIDDEN, self.playlist.hidden()) {
            Ok(()) => self.say(format!("hidden: {name}")),
            Err(e) => self.say(format!("cannot save the hidden presets: {e}")),
        }
    }

    /// Continues on the CPU after the GPU failed, with the presets that need no shaders.
    fn fall_back_to_cpu(&mut self) {
        let config = self.engine.config().clone();
        self.engine = Engine::new(config);
        self.gpu = false;
        self.loaded = None;
        self.show(1, Transition::Cut);
    }
}

fn play(
    out: &mut impl Write,
    args: &Args,
    settings: &mut Settings,
    capture: Result<Capture, String>,
    display: Display,
) -> io::Result<()> {
    if !settings.warning_accepted && !accept_warning(out, settings)? {
        return Ok(());
    }
    let (mut cols, mut rows) = terminal::size()?;
    let mut cell = display.cell;
    let mut size = graphics::image_size(display.mode, (cols, rows), cell);
    let render = graphics::render_size(display.mode, size, (cols, rows), cell, display.shown);
    let seed = run_seed();
    let config = Config {
        width: render.0,
        height: render.1,
        comfort: comfort(settings),
        seed,
        ..Config::default()
    };
    let (mut engine, gpu) = match Engine::with_gpu(config.clone()) {
        Ok(engine) => (engine, true),
        Err(_) => (Engine::new(config), false),
    };
    let textures = TextureFolder::scan(
        args.folder
            .iter()
            .chain(&args.textures)
            .map(PathBuf::as_path),
    );
    engine.set_texture_names(textures.names());
    let mut store = marks::Store::new();
    let playlist = Playlist::new(args.folder.as_deref(), gpu, seed)
        .with_marks(store.load(marks::FAVOURITES), store.load(marks::HIDDEN));
    let mut player = Player {
        engine,
        gpu,
        playlist,
        marks: store,
        loaded: None,
        name: String::new(),
        skipped: 0,
        switched: Instant::now(),
        textures,
        message: None,
    };
    player.show(1, Transition::Cut);
    if player.playlist.builtin_only() {
        let given = args.folder != settings::presets_folder();
        player.say_for(preset_hint(given, &settings::presets_label()), HINT_TIME);
    }
    if player.playlist.every_hidden() {
        player.say("every preset is hidden, so all of them play".to_string());
    }
    let mut capture = capture;
    let mut source = describe(&capture);
    let mut audio_checked = Instant::now();

    let started = Instant::now();
    let mut hold = false;
    let mut search: Option<Search> = None;
    let mut samples = Vec::new();
    let (mut rgba, mut stretched) = (Vec::new(), Vec::new());
    let (mut frame, mut previous) = (Frame::default(), Frame::default());
    let (mut image, mut sixel) = (Vec::new(), sixel::Encoder::default());
    let mut files = display.kitty_files.then(kitty::FileFrames::default);
    let mut redraw = true;
    let mut frame_seconds = FRAME_TIME.as_secs_f64();
    let mut deadline = Instant::now();
    loop {
        let frame_start = Instant::now();
        while event::poll(Duration::ZERO)? {
            let event = event::read()?;
            let Some(key) = pressed(&event) else {
                continue;
            };
            if search.is_some() {
                player.message = None;
            }
            match command(key, search.is_some()) {
                Some(Command::Quit) => return Ok(()),
                Some(Command::Next) => player.step(1),
                Some(Command::Previous) => player.step(-1),
                Some(Command::Hold) => hold = !hold,
                Some(Command::Favourite) => player.toggle_favourite(),
                Some(Command::FavouritesOnly) => player.toggle_favourites_only(),
                Some(Command::Hide) => player.hide(),
                Some(Command::Photosensitive) => {
                    settings.photosensitive = !settings.photosensitive;
                    player.engine.set_comfort(comfort(settings));
                }
                Some(Command::OpenSearch) => {
                    player.message = None;
                    search = Some(Search::default());
                }
                Some(Command::Find) => {
                    if let Some(search) = &search {
                        player.find(&search.query);
                    }
                }
                Some(edit @ (Command::Type(_) | Command::Erase | Command::CloseSearch)) => {
                    edit_search(&mut search, edit);
                }
                None => {}
            }
            if let Some(search) = &mut search {
                search.refresh(&player.playlist);
            }
        }
        // Read every frame: a resize before the event reader started sends no event, and a
        // terminal such as foot changes its size and font when its window first shows.
        let now = terminal::size()?;
        if now != (cols, rows) {
            (cols, rows) = now;
            if let Ok(window) = terminal::window_size()
                && let Some(new_cell) = graphics::cell_size(&window)
            {
                cell = new_cell;
            }
            size = graphics::image_size(display.mode, (cols, rows), cell);
            let (width, height) =
                graphics::render_size(display.mode, size, (cols, rows), cell, display.shown);
            player.engine.resize(width, height);
            redraw = true;
            queue!(out, terminal::Clear(ClearType::All))?;
        }
        if !hold && player.switched.elapsed().as_secs_f64() > SECONDS_PER_PRESET {
            player.step(1);
            if let Some(search) = &mut search {
                search.refresh(&player.playlist);
            }
        }
        if audio_checked.elapsed() >= AUDIO_CHECK {
            audio_checked = Instant::now();
            if capture.as_ref().map_or(true, Capture::is_stale) {
                capture = Capture::open();
                source = describe(&capture);
            }
        }
        if let Ok(capture) = &capture {
            capture.drain(&mut samples);
            if !samples.is_empty() {
                player
                    .engine
                    .push_pcm(&samples, capture.channels(), capture.sample_rate());
            }
        }

        let (w, h) = {
            let config = player.engine.config();
            (config.width as usize, config.height as usize)
        };
        rgba.resize(w * h * 4, 0);
        match player
            .engine
            .render_into(started.elapsed().as_secs_f64(), &mut rgba, w * 4)
        {
            Ok(_) => {}
            Err(tidewarp::Error::Gpu(_)) if player.gpu => {
                player.fall_back_to_cpu();
                continue;
            }
            Err(e) => return Err(io::Error::other(e.to_string())),
        }
        let (pixels, w) = if w == size.width as usize {
            (&rgba, w)
        } else {
            let to = size.width as usize;
            graphics::stretch_rows(&rgba, w, to, h, &mut stretched);
            (&stretched, to)
        };
        let status = if let Some(search) = &search {
            search_line(
                usize::from(cols),
                search,
                player.playlist.favourites_only(),
                player.message(),
            )
        } else {
            let title = player.message().map_or_else(
                || {
                    title(
                        &player.name,
                        player.playlist.is_favourite(),
                        player.playlist.favourites_only(),
                        hold,
                        settings.photosensitive,
                        player.skipped,
                    )
                },
                str::to_string,
            );
            let fps = format!("{:.0} fps", 1.0 / frame_seconds.max(1e-3));
            status_line(usize::from(cols), &title, &source, &fps)
        };
        let status_row = rows.saturating_sub(1);
        image.clear();
        // The terminal shows the frame when it is complete, so a Kitty image that is
        // replaced does not blank out.
        queue!(out, terminal::BeginSynchronizedUpdate)?;
        // The engine clamps each side to the GPU limit, so its height is the height of `pixels`.
        let rendered = (w as u32, h as u32);
        match display.mode {
            Graphics::Blocks => {
                frame.fill(pixels, w, h);
                screen::draw(out, &frame, (!redraw).then_some(&previous), &status)?;
                std::mem::swap(&mut frame, &mut previous);
            }
            Graphics::Kitty => {
                let area = (cols, status_row);
                let sent = files.as_mut().is_some_and(|files| {
                    files
                        .encode(pixels, rendered, area, KITTY_ID, &mut image)
                        .is_ok()
                });
                if !sent {
                    // A file that cannot be written ends the file path for this run.
                    files = None;
                    kitty::encode(pixels, rendered, area, KITTY_ID, &mut image);
                }
                screen::draw_image(out, &image, status_row, usize::from(cols), &status)?;
            }
            Graphics::Sixel => {
                sixel.encode(pixels, rendered, size.scale, display.colors, &mut image);
                screen::draw_image(out, &image, status_row, usize::from(cols), &status)?;
            }
        }
        queue!(out, terminal::EndSynchronizedUpdate)?;
        out.flush()?;
        redraw = false;

        deadline = next_deadline(deadline, Instant::now());
        if let Some(rest) = deadline.checked_duration_since(Instant::now()) {
            std::thread::sleep(rest);
        }
        frame_seconds += (frame_start.elapsed().as_secs_f64() - frame_seconds) * 0.1;
    }
}

/// When the next frame starts: one [`FRAME_TIME`] after the `previous` start, so the
/// loop keeps the engine's 60 Hz on average, or `now` when the loop is more than a
/// frame late and must not hurry to catch up.
fn next_deadline(previous: Instant, now: Instant) -> Instant {
    let next = previous + FRAME_TIME;
    if next + FRAME_TIME < now { now } else { next }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_title_that_needs_the_room_takes_the_words_from_the_keys() {
        let width = KEYS.chars().count() + 60;
        let short = status_line(width, &"x".repeat(20), "loopback: Speakers", "60 fps");
        assert!(short.ends_with(&format!("{KEYS} ")), "{short}");
        let long = "x".repeat(40);
        let line = status_line(width, &long, "loopback: Speakers", "60 fps");
        assert!(line.ends_with(&format!("{KEYS_SHORT} ")), "{line}");
        assert!(line.contains(&long) && !line.contains('\u{2026}'), "{line}");
        assert_eq!(line.chars().count(), width);
    }

    #[test]
    fn a_title_that_is_still_too_long_is_cut_and_the_keys_stay_visible() {
        let width = KEYS.chars().count() + 30;
        let line = status_line(width, &"x".repeat(200), "loopback: Speakers", "60 fps");
        assert_eq!(line.chars().count(), width);
        assert!(line.ends_with(&format!("{KEYS_SHORT} ")), "{line}");
        assert!(line.contains('\u{2026}'), "{line}");
    }

    #[test]
    fn the_source_goes_first_and_then_the_frame_rate() {
        let keys = KEYS.chars().count();
        let all = status_line(keys + 60, "Dancer", "loopback: Speakers", "60 fps");
        assert!(all.contains("Speakers") && all.contains("60 fps"), "{all}");
        let no_source = status_line(
            70,
            "A longer preset name here",
            "loopback: Speakers",
            "60 fps",
        );
        assert!(
            !no_source.contains("Speakers") && no_source.contains("60 fps"),
            "{no_source}"
        );
    }

    /// Which parts a status line shows: the key words, the whole title, the frame rate
    /// and the source.
    fn parts(line: &str, title: &str, source: &str) -> [bool; 4] {
        [
            line.contains(KEYS),
            line.contains(title),
            line.contains("60 fps"),
            line.contains(source),
        ]
    }

    #[test]
    fn a_wider_window_never_shows_fewer_parts() {
        let source = "loopback: Speakers (Realtek(R) Audio)";
        for title in ["Dancer", &"x".repeat(20), &"y".repeat(45)] {
            let mut shown = [false; 4];
            for width in 60..=200 {
                let line = status_line(width, title, source, "60 fps");
                let now = parts(&line, title, source);
                for (before, after) in shown.iter().zip(now) {
                    assert!(after || !before, "width {width}: {line}");
                }
                shown = now;
            }
            assert_eq!(shown, [true; 4], "{title}");
        }
    }

    #[test]
    fn a_narrow_terminal_gets_the_short_keys() {
        let line = status_line(40, "Dancer", "loopback: Speakers", "60 fps");
        assert!(line.ends_with(&format!("{KEYS_SHORT} ")), "{line}");
        assert!(line.chars().count() <= 40, "{line}");
    }

    #[test]
    fn the_title_marks_a_favourite_and_the_modes() {
        assert_eq!(title("Dancer", false, false, false, false, 0), "Dancer");
        assert_eq!(
            title("Dancer", true, true, true, true, 3),
            "* Dancer  [favourites]  [held]  [photosensitive]  [3 lines skipped]"
        );
        assert_eq!(
            title("Dancer", false, false, false, false, 1),
            "Dancer  [1 line skipped]"
        );
    }

    #[test]
    fn a_count_takes_the_word_for_one_or_for_many() {
        assert_eq!(counted(1, "favourite", "favourites"), "1 favourite");
        assert_eq!(counted(14, "favourite", "favourites"), "14 favourites");
    }

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn keys_typed_into_the_search_do_not_reach_the_player() {
        for typed in "npqfFx*/ ".chars() {
            let key = press(KeyCode::Char(typed));
            assert_eq!(command(&key, true), Some(Command::Type(typed)));
        }
        assert_eq!(command(&press(KeyCode::Right), true), None);
    }

    #[test]
    fn ctrl_or_alt_chords_are_not_typed_but_altgr_and_shift_are() {
        let chord = |c, modifiers| command(&KeyEvent::new(KeyCode::Char(c), modifiers), true);
        assert_eq!(chord('a', KeyModifiers::CONTROL), None);
        assert_eq!(chord('a', KeyModifiers::ALT), None);
        assert_eq!(chord('a', KeyModifiers::ALT | KeyModifiers::SHIFT), None);
        assert_eq!(
            chord('@', KeyModifiers::CONTROL | KeyModifiers::ALT),
            Some(Command::Type('@'))
        );
        assert_eq!(chord('A', KeyModifiers::SHIFT), Some(Command::Type('A')));
        assert_eq!(chord('c', KeyModifiers::CONTROL), Some(Command::Quit));
    }

    #[test]
    fn backspace_on_an_empty_search_keeps_it_open_and_only_esc_closes_it() {
        let mut open = Some(Search::default());
        edit_search(&mut open, Command::Type('a'));
        edit_search(&mut open, Command::Erase);
        edit_search(&mut open, Command::Erase);
        assert_eq!(open.as_ref().map(|s| s.query.as_str()), Some(""));
        edit_search(&mut open, Command::CloseSearch);
        assert!(open.is_none());
    }

    #[test]
    fn the_search_takes_enter_backspace_and_esc_and_ctrl_c_still_quits() {
        assert_eq!(command(&press(KeyCode::Enter), true), Some(Command::Find));
        assert_eq!(
            command(&press(KeyCode::Backspace), true),
            Some(Command::Erase)
        );
        assert_eq!(
            command(&press(KeyCode::Esc), true),
            Some(Command::CloseSearch)
        );
        let ctrl_c = KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL);
        assert_eq!(command(&ctrl_c, true), Some(Command::Quit));
    }

    #[test]
    fn without_the_search_the_keys_drive_the_player() {
        for (code, wanted) in [
            (KeyCode::Char('n'), Command::Next),
            (KeyCode::Right, Command::Next),
            (KeyCode::Char('p'), Command::Previous),
            (KeyCode::Left, Command::Previous),
            (KeyCode::Char(' '), Command::Hold),
            (KeyCode::Char('*'), Command::Favourite),
            (KeyCode::Char('F'), Command::FavouritesOnly),
            (KeyCode::Char('x'), Command::Hide),
            (KeyCode::Char('f'), Command::Photosensitive),
            (KeyCode::Char('/'), Command::OpenSearch),
            (KeyCode::Char('q'), Command::Quit),
            (KeyCode::Esc, Command::Quit),
        ] {
            assert_eq!(command(&press(code), false), Some(wanted));
        }
        assert_eq!(command(&press(KeyCode::Enter), false), None);
    }

    fn search(query: &str, matches: usize, next: Option<&str>) -> Search {
        Search {
            query: query.to_string(),
            matches,
            next: next.map(str::to_string),
        }
    }

    #[test]
    fn the_search_line_shows_the_query_the_count_and_the_next_match() {
        let found = search("gei", 3, Some("Geiss - Swirl"));
        let line = search_line(100, &found, false, None);
        assert!(
            line.starts_with(" /gei_  3 matches  next: Geiss - Swirl"),
            "{line}"
        );
        assert!(line.ends_with(&format!("{SEARCH_KEYS} ")), "{line}");
        assert_eq!(line.chars().count(), 100);
    }

    #[test]
    fn the_search_line_says_when_nothing_or_only_the_current_preset_matches() {
        let none = search_line(100, &search("zz", 0, None), true, None);
        assert!(none.starts_with(" /zz_  no match in favourites "), "{none}");
        let only = search_line(100, &search("swirl", 1, None), false, None);
        assert!(
            only.starts_with(" /swirl_  1 match, playing now "),
            "{only}"
        );
    }

    #[test]
    fn an_empty_search_counts_the_presets() {
        let line = search_line(100, &search("", 9, Some("Sand Rose")), false, None);
        assert!(
            line.starts_with(" /_  9 presets  next: Sand Rose "),
            "{line}"
        );
    }

    #[test]
    fn a_narrow_search_line_shortens_the_hint_before_the_query() {
        let typed = search("a long query typed here", 2, Some("Swirl"));
        let line = search_line(40, &typed, false, None);
        assert!(line.starts_with(" /a long query typed here_"), "{line}");
        assert!(line.ends_with(&format!("{SEARCH_KEYS_SHORT} ")), "{line}");
        assert_eq!(line.chars().count(), 40);
        let line = search_line(30, &typed, false, None);
        assert!(line.starts_with(" /a long query typed here_"), "{line}");
        assert_eq!(line.chars().count(), 30);
    }

    #[test]
    fn a_query_longer_than_the_row_shows_its_tail() {
        let query = format!("{}the end", "x".repeat(60));
        let line = search_line(40, &search(&query, 0, None), false, None);
        assert!(line.starts_with(" /\u{2026}"), "{line}");
        assert!(line.contains("the end_"), "{line}");
        assert_eq!(line.chars().count(), 40);
    }

    #[test]
    fn a_note_takes_the_place_of_the_search_result() {
        let found = search("gei", 3, Some("Geiss - Swirl"));
        let line = search_line(100, &found, false, Some("no match loads"));
        assert!(line.starts_with(" /gei_  no match loads "), "{line}");
    }

    #[test]
    fn a_search_whose_other_matches_fail_to_load_keeps_the_current_preset() {
        let nanos = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("mavi-find-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| dir.join(format!("{name}.milk"));
        for name in ["swirl 1", "swirl 2", "swirl 3"] {
            std::fs::write(file(name), tidewarp::presets::ALL[0].text).unwrap();
        }
        let mut playlist = Playlist::new(Some(&dir), false, 1);
        while playlist.current().name() != "swirl 1" {
            playlist.next();
        }
        let mut player = Player {
            engine: Engine::new(Config::default()),
            gpu: false,
            playlist,
            marks: marks::Store::default(),
            loaded: None,
            name: String::new(),
            skipped: 0,
            switched: Instant::now(),
            textures: TextureFolder::scan(std::iter::empty::<PathBuf>()),
            message: None,
        };
        player.show(1, Transition::Cut);
        assert_eq!(player.name, "swirl 1");
        std::fs::remove_file(file("swirl 2")).unwrap();
        std::fs::remove_file(file("swirl 3")).unwrap();
        let switched = player.switched;
        player.find("swirl");
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(player.message(), Some("no match loads"));
        assert_eq!(player.playlist.current().name(), "swirl 1");
        assert_eq!(player.switched, switched);
    }

    #[test]
    fn the_preset_hints_fit_uncut_in_80_columns() {
        for folder_given in [false, true] {
            let hint = preset_hint(folder_given, "~/.config/mavi/presets");
            let line = status_line(80, &hint, "loopback: Speakers", "60 fps");
            assert!(line.contains(&hint), "{line}");
        }
    }

    #[test]
    fn frames_start_on_a_fixed_beat_whatever_their_work_takes() {
        let start = Instant::now();
        let (mut deadline, mut now) = (start, start);
        for frame in 0..600u32 {
            now += Duration::from_micros([4_000, 15_500, 9_000][frame as usize % 3]);
            deadline = next_deadline(deadline, now);
            now = now.max(deadline);
        }
        assert_eq!(deadline - start, FRAME_TIME * 600);
    }

    #[test]
    fn a_frame_that_runs_late_is_made_up_by_the_next_one() {
        let start = Instant::now();
        let late = start + Duration::from_millis(20);
        assert_eq!(next_deadline(start, late), start + FRAME_TIME);
    }

    #[test]
    fn a_loop_more_than_a_frame_behind_starts_a_new_beat() {
        let start = Instant::now();
        let stalled = start + Duration::from_millis(100);
        assert_eq!(next_deadline(start, stalled), stalled);
    }

    /// The first frame of a preset that takes its border color from rand().
    fn first_frame(seed: u64) -> Vec<u8> {
        let preset = "[preset00]\nfDecay=0\nob_size=0.5\nob_a=1\n\
            per_frame_1=ob_r=rand(1000)/1000; ob_g=rand(1000)/1000; ob_b=rand(1000)/1000;\n";
        let mut engine = Engine::new(Config {
            width: 16,
            height: 16,
            seed,
            ..Config::default()
        });
        let id = engine.load_preset(preset).unwrap();
        engine.switch_to(id, Transition::Cut).unwrap();
        let mut rgba = vec![0; 16 * 16 * 4];
        engine.render_into(1.0, &mut rgba, 16 * 4).unwrap();
        rgba
    }

    #[test]
    fn each_run_rolls_other_random_numbers() {
        let first = run_seed();
        std::thread::sleep(Duration::from_millis(2));
        let second = run_seed();
        assert_ne!(first, second);
        assert_eq!(first_frame(first), first_frame(first));
        assert_ne!(first_frame(first), first_frame(second));
    }

    #[test]
    fn the_warning_says_may_and_never_safe() {
        assert!(WARNING.contains("may contain flashing lights"));
        assert!(!WARNING.to_lowercase().contains("safe"));
    }
}
