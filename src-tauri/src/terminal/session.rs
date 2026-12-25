//! One terminal: a shell, the engine that reads its output, and their thread.
//!
//! The engine may not move between threads, so a thread owns it and everything
//! else talks to that thread through messages.

use std::{
    cell::Cell,
    io::Read,
    path::PathBuf,
    rc::Rc,
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel},
    },
    thread,
    time::{Duration, Instant},
};

use libghostty_vt::{
    Terminal, TerminalOptions,
    error::{Error, Result},
    fmt::{Format, Formatter, FormatterOptions},
    focus,
    kitty::graphics::{DecodePng, DecodedImage, set_png_decoder},
    paste,
    screen::{GridRef, Screen},
    selection::{
        FormatOptions, Selection,
        gesture::{Autoscroll, DragEvent, Geometry, Gesture, PressEvent, ReleaseEvent},
    },
    style::RgbColor,
    terminal::{
        ClipboardWriteError, ColorScheme, ConformanceLevel, DeviceAttributeFeature, DeviceAttributes,
        DeviceType, Mode, Point, PointCoordinate, PrimaryDeviceAttributes, ScrollViewport,
        SecondaryDeviceAttributes, SizeReportSize, TertiaryDeviceAttributes,
    },
};
use portable_pty::PtySize;
use tauri::ipc::{Channel, InvokeResponseBody};

use super::{
    follow,
    frame::Encoder,
    images::{self, ImageFilter},
    input::InputEncoder,
    logo,
    protocol::{
        Event, FindResult, FindStep, Input, Link, PasteResult, PointerAction, PointerButton,
        PointerInput, Size, Theme,
    },
    shell::{Shell, ShellOutput},
    text::{self, Match},
};
use crate::agents::tasks::Follower;

/// How the terminal describes itself. Programs look for Sixel images here.
const DEVICE_ATTRIBUTES: DeviceAttributes = DeviceAttributes {
    primary: PrimaryDeviceAttributes::new(
        ConformanceLevel::LEVEL_2,
        &[
            DeviceAttributeFeature::SIXEL,
            DeviceAttributeFeature::ANSI_COLOR,
            DeviceAttributeFeature::CLIPBOARD,
        ],
    ),
    secondary: SecondaryDeviceAttributes {
        device_type: DeviceType::VT220,
        firmware_version: 1,
        rom_cartridge: 0,
    },
    tertiary: TertiaryDeviceAttributes { unit_id: 0 },
};

/// The library calls this a number of lines, but counts bytes. It is room for
/// about 30,000 lines of usual width, and is used only as output fills it.
const SCROLLBACK_BYTES: usize = 48 * 1024 * 1024;
const IMAGE_MEMORY: u64 = 256 * 1024 * 1024;
/// A program that asks to hold the screen and then stalls loses the hold.
const HOLD_LIMIT: Duration = Duration::from_millis(150);
const AUTOSCROLL_INTERVAL: Duration = Duration::from_millis(16);
/// Output is read in small steps, so a key press never waits long behind it.
const READ_SIZE: usize = 64 * 1024;
const QUEUED_READS: usize = 8;
const HIDDEN_CURSOR: &[u8] = b"\x1b[?25l";
/// A shell that fails sooner than this never really started.
const FAILED_START: Duration = Duration::from_secs(1);

pub type FrameChannel = Channel<InvokeResponseBody>;
pub type EventSink = Arc<dyn Fn(Event) + Send + Sync>;

/// Of the output that an agent gets to see.
const MOST_LINES: usize = 200;

pub enum Message {
    Output(Vec<u8>),
    Attach(FrameChannel),
    /// Carries the channel to stop, because a newer view may have attached since.
    Detach(u32),
    /// The webview drew the last frame and can take the next one.
    Drawn,
    Input(Input),
    Paste { text: String, confirmed: bool, reply: Sender<PasteResult> },
    Copy { reply: Sender<std::result::Result<bool, String>> },
    Find { query: String, step: FindStep, reply: Sender<FindResult> },
    LinkAt { x: u16, y: u16, reply: Sender<Option<Link>> },
    Busy { reply: Sender<bool> },
    Text { reply: Sender<String> },
    Theme(Theme),
    Close,
}

pub struct Session {
    messages: SyncSender<Message>,
    title: Arc<Mutex<String>>,
}

impl Session {
    pub fn open(
        id: u32,
        size: Size,
        theme: Theme,
        folder: Option<PathBuf>,
        places: Vec<(&'static str, PathBuf)>,
        events: EventSink,
    ) -> std::result::Result<Self, String> {
        let size = size.clamped();
        let (shell, output) = Shell::spawn(pty_size(size), folder, places)?;
        let session = Self::start(id, size, theme, shell, events.clone())?;
        read_output(id, output, session.messages.clone(), events);
        Ok(session)
    }

    /// Shows what a background task prints.
    pub fn follow(id: u32, size: Size, theme: Theme, task: Follower) -> std::result::Result<Self, String> {
        // Its title and its bell are not those of a shell.
        let session = Self::start(id, size.clamped(), theme, Shell::none(), Arc::new(|_| {}))?;
        follow::follow(task, session.messages.clone(), Arc::downgrade(&session.title));
        Ok(session)
    }

    fn start(id: u32, size: Size, theme: Theme, shell: Shell, events: EventSink) -> std::result::Result<Self, String> {
        let (messages, inbox) = sync_channel(QUEUED_READS);
        let title = Arc::new(Mutex::new(String::new()));
        let (started, start) = channel();
        let shared_title = title.clone();
        thread::Builder::new()
            .name(format!("terminal-{id}"))
            .spawn(move || {
                let report_title: Rc<dyn Fn(&str)> = {
                    let events = events.clone();
                    Rc::new(move |text: &str| {
                        if let Ok(mut title) = shared_title.lock() {
                            text.clone_into(&mut title);
                        }
                        events(Event::Title { id, title: text.to_owned() });
                    })
                };
                match Engine::new(id, size, &theme, shell, events, report_title) {
                    Ok(mut engine) => {
                        let _ = started.send(Ok(()));
                        engine.run(&inbox);
                    }
                    Err(error) => {
                        let _ = started.send(Err(format!("Could not start the terminal: {error}")));
                    }
                }
            })
            .map_err(|error| error.to_string())?;
        start.recv().map_err(|_| "The terminal stopped while starting.".to_owned())??;
        Ok(Self { messages, title })
    }

    pub fn title(&self) -> String {
        self.title.lock().map(|title| title.clone()).unwrap_or_default()
    }

    pub fn attach(&self, channel: FrameChannel) {
        self.send(Message::Attach(channel));
    }

    pub fn detach(&self, channel: u32) {
        self.send(Message::Detach(channel));
    }

    pub fn drawn(&self) {
        self.send(Message::Drawn);
    }

    pub fn input(&self, input: Input) {
        self.send(Message::Input(input));
    }

    pub fn paste(&self, text: String, confirmed: bool) -> std::result::Result<PasteResult, String> {
        self.ask(|reply| Message::Paste { text, confirmed, reply })
    }

    pub fn copy(&self) -> std::result::Result<bool, String> {
        self.ask(|reply| Message::Copy { reply })?
    }

    pub fn find(&self, query: String, step: FindStep) -> std::result::Result<FindResult, String> {
        self.ask(|reply| Message::Find { query, step, reply })
    }

    pub fn link_at(&self, x: u16, y: u16) -> std::result::Result<Option<Link>, String> {
        self.ask(|reply| Message::LinkAt { x, y, reply })
    }

    pub fn text(&self) -> std::result::Result<String, String> {
        self.ask(|reply| Message::Text { reply })
    }

    pub fn is_busy(&self) -> std::result::Result<bool, String> {
        self.ask(|reply| Message::Busy { reply })
    }

    fn send(&self, message: Message) {
        // Fails only after the shell ended, which is reported as an event.
        let _ = self.messages.send(message);
    }

    pub fn set_theme(&self, theme: Theme) {
        self.send(Message::Theme(theme));
    }

    fn ask<T>(&self, message: impl FnOnce(Sender<T>) -> Message) -> std::result::Result<T, String> {
        let (reply, answer) = channel();
        self.send(message(reply));
        answer.recv().map_err(|_| "This terminal has ended.".to_owned())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.send(Message::Close);
    }
}

fn read_output(id: u32, output: ShellOutput, messages: SyncSender<Message>, events: EventSink) {
    let ShellOutput { mut reader, mut child } = output;
    let started = Instant::now();
    thread::spawn(move || {
        let mut buffer = vec![0; READ_SIZE];
        // The read fails, instead of ending, when the shell exits on Linux.
        while let Ok(length @ 1..) = reader.read(&mut buffer) {
            if messages.send(Message::Output(buffer[..length].to_vec())).is_err() {
                break;
            }
        }
        let succeeded = child.wait().is_ok_and(|status| status.success());
        events(Event::Exit { id, failed: !succeeded && started.elapsed() < FAILED_START });
    });
}

struct Engine {
    terminal: Terminal<'static, 'static>,
    theme: Theme,
    shell: Rc<Shell>,
    size: Size,
    reported_size: Rc<Cell<Size>>,
    images: ImageFilter,
    encoder: Encoder,
    input: InputEncoder,
    channel: Option<FrameChannel>,
    /// Whether the webview can take a frame.
    ready: bool,
    changed: bool,
    held_since: Option<Instant>,
    gesture: Gesture<'static>,
    press: PressEvent<'static>,
    drag: DragEvent<'static>,
    release: ReleaseEvent<'static>,
    selecting: Option<PointerInput>,
    /// The shown selection came from the pointer, so Shift+click can extend it.
    extendable: bool,
    started: Instant,
    found: Option<Match>,
}

impl Engine {
    fn new(
        id: u32,
        size: Size,
        theme: &Theme,
        shell: Shell,
        events: EventSink,
        report_title: Rc<dyn Fn(&str)>,
    ) -> Result<Self> {
        let shell = Rc::new(shell);
        let reported_size = Rc::new(Cell::new(size));
        let mut terminal = Terminal::new(TerminalOptions {
            cols: size.cols,
            rows: size.rows,
            max_scrollback: SCROLLBACK_BYTES,
        })?;
        terminal.resize(size.cols, size.rows, size.cell_width.into(), size.cell_height.into())?;
        apply_theme(&mut terminal, theme)?;
        terminal.set_default_cursor_blink(Some(true))?;
        // Joined emoji and flags take one place, as in Ghostty itself.
        terminal.set_mode(Mode::GRAPHEME_CLUSTER, true)?;

        set_png_decoder(Some(Box::new(PngDecoder)))?;
        // Image data comes through the terminal itself. Programs cannot make
        // the app read files, because output can come from another machine.
        terminal.set_kitty_image_storage_limit(IMAGE_MEMORY)?;

        // Before the first prompt, so that it stays above it.
        let is_read_only = shell.is_none();
        terminal.vt_write(&if is_read_only { HIDDEN_CURSOR.to_vec() } else { logo::draw(size) });

        let output = shell.clone();
        let size_source = reported_size.clone();
        let bell = events;
        terminal
            .on_pty_write(move |_, data| output.write(data))?
            .on_xtversion(|_| Some(concat!("KrakenCode ", env!("CARGO_PKG_VERSION"))))?
            .on_size(move |_| {
                let size = size_source.get();
                Some(SizeReportSize {
                    rows: size.rows,
                    columns: size.cols,
                    cell_width: size.cell_width.into(),
                    cell_height: size.cell_height.into(),
                })
            })?
            .on_device_attributes(|_| Some(DEVICE_ATTRIBUTES))?
            .on_color_scheme(|_| Some(ColorScheme::Dark))?
            .on_bell(move |_| bell(Event::Bell { id }))?
            .on_title_changed(move |terminal| {
                if let Ok(title) = terminal.title() {
                    report_title(title);
                }
            })?
            .on_clipboard_write(move |_, write| {
                // The user did not start what printed this.
                if is_read_only {
                    return Err(ClipboardWriteError::Unsupported);
                }
                let text = write.contents().find(|content| content.mime.starts_with("text/"));
                let text = text.ok_or(ClipboardWriteError::Unsupported)?;
                set_clipboard(text.data.to_owned()).map_err(|_| ClipboardWriteError::IoError)
            })?;

        Ok(Self {
            terminal,
            theme: theme.clone(),
            shell,
            size,
            reported_size,
            images: ImageFilter::default(),
            encoder: Encoder::new()?,
            input: InputEncoder::new()?,
            channel: None,
            ready: false,
            changed: true,
            held_since: None,
            gesture: Gesture::new()?,
            press: PressEvent::new()?,
            drag: DragEvent::new()?,
            release: ReleaseEvent::new()?,
            selecting: None,
            extendable: false,
            started: Instant::now(),
            found: None,
        })
    }

    fn run(&mut self, inbox: &Receiver<Message>) {
        loop {
            let message = match self.wait_limit() {
                Some(limit) => match inbox.recv_timeout(limit) {
                    Ok(message) => Some(message),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                },
                None => match inbox.recv() {
                    Ok(message) => Some(message),
                    Err(_) => return,
                },
            };
            let mut next = message;
            while let Some(message) = next {
                if matches!(message, Message::Close) {
                    return;
                }
                if let Err(error) = self.handle(message) {
                    eprintln!("terminal error: {error}");
                }
                // Only what is waiting now. The screen must still be drawn.
                next = if self.can_present() { None } else { inbox.try_recv().ok() };
            }
            if let Err(error) = self.autoscroll().and_then(|()| self.present()) {
                eprintln!("terminal error: {error}");
            }
        }
    }

    /// How long the engine may sleep. `None` is until the next message.
    fn wait_limit(&self) -> Option<Duration> {
        if self.selecting.is_some() {
            return Some(AUTOSCROLL_INTERVAL);
        }
        let held = self.held_since.filter(|_| self.changed && self.ready)?;
        Some(HOLD_LIMIT.saturating_sub(held.elapsed()).max(Duration::from_millis(1)))
    }

    fn can_present(&self) -> bool {
        self.changed && self.ready && self.channel.is_some() && !self.is_held()
    }

    /// Programs can ask for several writes to appear as one.
    fn is_held(&self) -> bool {
        self.held_since.is_some_and(|since| since.elapsed() < HOLD_LIMIT)
    }

    fn present(&mut self) -> Result<()> {
        if !self.can_present() {
            return Ok(());
        }
        self.changed = false;
        let cell = (self.size.cell_width, self.size.cell_height);
        if let (Some(frame), Some(channel)) =
            (self.encoder.encode(&self.terminal, cell)?, &self.channel)
        {
            self.ready = false;
            if channel.send(InvokeResponseBody::Raw(frame)).is_err() {
                self.channel = None;
            }
        }
        Ok(())
    }

    fn handle(&mut self, message: Message) -> Result<()> {
        match message {
            Message::Output(data) => {
                self.terminal.vt_write(&self.images.translate(&data, self.size));
                let held = self.terminal.mode(Mode::SYNC_OUTPUT)?;
                self.held_since = held.then(|| self.held_since.unwrap_or_else(Instant::now));
                self.changed = true;
            }
            Message::Attach(channel) => {
                self.channel = Some(channel);
                self.encoder.restart();
                self.ready = true;
                self.changed = true;
            }
            Message::Detach(id) => {
                self.channel.take_if(|channel| channel.id() == id);
            }
            Message::Drawn => self.ready = true,
            Message::Input(input) => self.handle_input(input)?,
            Message::Paste { text, confirmed, reply } => {
                let _ = reply.send(self.paste(text, confirmed)?);
            }
            Message::Copy { reply } => {
                let _ = reply.send(self.copy()?);
            }
            Message::Find { query, step, reply } => {
                let _ = reply.send(self.find(&query, step)?);
            }
            Message::LinkAt { x, y, reply } => {
                let _ = reply.send(self.link_at(x, y)?);
            }
            Message::Busy { reply } => {
                let _ = reply.send(self.shell.is_busy());
            }
            Message::Text { reply } => {
                let _ = reply.send(text::last_lines(&self.screen()?, MOST_LINES));
            }
            // The page tells it each time that it shows the terminal.
            Message::Theme(theme) if theme == self.theme => {}
            Message::Theme(theme) => {
                apply_theme(&mut self.terminal, &theme)?;
                self.theme = theme;
                // Without this, rows that did not change could keep the old colors.
                self.encoder.restart();
                self.changed = true;
                // Programs that asked for it read the colors again, and draw with the new ones.
                if self.terminal.mode(Mode::COLOR_SCHEME_REPORT)? {
                    let mut buffer = [0; 16];
                    let length = ColorScheme::Dark.encode_report(&mut buffer)?;
                    self.shell.write(&buffer[..length]);
                }
            }
            Message::Close => {}
        }
        Ok(())
    }

    fn handle_input(&mut self, input: Input) -> Result<()> {
        match input {
            Input::Key(key) => {
                let data = self.input.key(&self.terminal, &key)?.to_vec();
                if !data.is_empty() {
                    self.send_typed(data)?;
                }
            }
            Input::Text { text } => self.send_typed(text.into_bytes())?,
            Input::Pointer(pointer) => self.pointer(pointer)?,
            Input::Wheel { lines, pointer } => self.wheel(lines.clamp(-200, 200), pointer)?,
            Input::ScrollTo { row } => {
                self.terminal.scroll_viewport(ScrollViewport::Row(row as usize));
                self.changed = true;
            }
            Input::Focus { focused } => {
                if self.terminal.mode(Mode::FOCUS_EVENT)? {
                    let event = if focused { focus::Event::Gained } else { focus::Event::Lost };
                    let mut buffer = [0; 8];
                    let length = event.encode(&mut buffer)?;
                    self.shell.write(&buffer[..length]);
                }
            }
            Input::Resize { size } => self.resize(size.clamped())?,
            Input::Deselect => {
                self.terminal.set_selection(None)?;
                self.extendable = false;
                self.changed = true;
            }
            Input::SelectAll => {
                let all = self.terminal.select_all()?;
                self.terminal.set_selection(all.as_ref())?;
                self.extendable = false;
                self.changed = true;
            }
            Input::Clear => {
                if self.terminal.active_screen()? == Screen::Primary {
                    self.terminal.vt_write(b"\x1b[3J");
                    // The shell clears the screen and draws its prompt again.
                    self.shell.write(*b"\x0c");
                    self.changed = true;
                }
            }
        }
        Ok(())
    }

    /// Typing returns to the newest output and removes the selection.
    fn send_typed(&mut self, data: Vec<u8>) -> Result<()> {
        self.shell.write(data);
        self.terminal.set_selection(None)?;
        self.extendable = false;
        self.terminal.scroll_viewport(ScrollViewport::Bottom);
        self.changed = true;
        Ok(())
    }

    fn resize(&mut self, size: Size) -> Result<()> {
        self.size = size;
        self.reported_size.set(size);
        self.terminal
            .resize(size.cols, size.rows, size.cell_width.into(), size.cell_height.into())?;
        self.shell.resize(pty_size(size));
        self.changed = true;
        Ok(())
    }

    fn pointer(&mut self, input: PointerInput) -> Result<()> {
        // Shift selects text even when a program handles the mouse itself.
        let for_program =
            self.selecting.is_none() && !input.modifiers.shift && self.terminal.is_mouse_tracking()?;
        if for_program {
            let data = self.input.pointer(&self.terminal, self.size, input)?.to_vec();
            self.shell.write(data);
            return Ok(());
        }
        if input.button != PointerButton::Left {
            return Ok(());
        }
        match input.action {
            PointerAction::Press if input.modifiers.shift && self.extendable => {
                self.selecting = Some(input);
                self.drag_to(input)?;
            }
            PointerAction::Press => {
                let cell = grid_ref(&self.terminal, self.size, input)?;
                self.press
                    .set_position(input.x, input.y)?
                    .set_repeat_distance(f64::from(self.size.cell_width))?
                    .set_time(self.started.elapsed())?
                    .set_repeat_interval(Duration::from_millis(500))?;
                let selection = self.press.apply(&mut self.gesture, &self.terminal, cell)?;
                self.terminal.set_selection(selection.as_ref())?;
                self.extendable = selection.is_some();
                self.selecting = Some(input);
            }
            PointerAction::Move if self.selecting.is_some() => {
                self.selecting = Some(input);
                self.drag_to(input)?;
            }
            PointerAction::Release if self.selecting.take().is_some() => {
                let cell = grid_ref(&self.terminal, self.size, input)?;
                self.release.apply(&mut self.gesture, &self.terminal, Some(cell))?;
            }
            _ => {}
        }
        self.changed = true;
        Ok(())
    }

    fn drag_to(&mut self, input: PointerInput) -> Result<()> {
        let geometry = Geometry {
            columns: self.size.cols.into(),
            cell_width: self.size.cell_width.into(),
            padding_left: 0,
            screen_height: u32::from(self.size.rows) * u32::from(self.size.cell_height),
        };
        let cell = grid_ref(&self.terminal, self.size, input)?;
        self.drag
            .set_position(input.x, input.y)?
            .set_rectangle(input.modifiers.alt)?;
        let selection = self.drag.apply(&mut self.gesture, &self.terminal, cell, geometry)?;
        self.terminal.set_selection(selection.as_ref())?;
        self.extendable = selection.is_some();
        self.changed = true;
        Ok(())
    }

    /// Scrolls while a selection is dragged past the top or bottom.
    fn autoscroll(&mut self) -> Result<()> {
        let Some(input) = self.selecting else {
            return Ok(());
        };
        let lines = match self.gesture.autoscroll(&self.terminal)? {
            Autoscroll::Up => -1,
            Autoscroll::Down => 1,
            _ => return Ok(()),
        };
        self.terminal.scroll_viewport(ScrollViewport::Delta(lines));
        self.drag_to(input)
    }

    fn wheel(&mut self, lines: i32, pointer: PointerInput) -> Result<()> {
        let count = lines.unsigned_abs() as usize;
        if self.terminal.is_mouse_tracking()? && !pointer.modifiers.shift {
            let data = self.input.wheel(&self.terminal, self.size, lines < 0, pointer)?.repeat(count);
            self.shell.write(data);
        } else if self.terminal.active_screen()? == Screen::Alternate {
            // Pagers and editors without mouse support scroll with the arrow keys.
            if self.terminal.mode(Mode::ALT_SCROLL)? {
                let key = match (lines < 0, self.terminal.mode(Mode::DECCKM)?) {
                    (true, true) => b"\x1bOA",
                    (true, false) => b"\x1b[A",
                    (false, true) => b"\x1bOB",
                    (false, false) => b"\x1b[B",
                };
                self.shell.write(key.repeat(count));
            }
        } else {
            self.terminal.scroll_viewport(ScrollViewport::Delta(lines as isize));
            self.changed = true;
        }
        Ok(())
    }

    fn paste(&mut self, text: String, confirmed: bool) -> Result<PasteResult> {
        if self.shell.is_none() {
            return Ok(PasteResult::Pasted);
        }
        let bracketed = self.terminal.mode(Mode::BRACKETED_PASTE)?;
        // A program with bracketed paste sees line breaks as text. The end
        // marker of such a paste stays unsafe, and the encoder removes it.
        if !bracketed && !confirmed && !paste::is_safe(&text) {
            return Ok(PasteResult::NeedsConfirmation);
        }
        let mut data = text.into_bytes();
        let mut encoded = vec![0; data.len() + 16];
        let length = match paste::encode(&mut data, bracketed, &mut encoded) {
            Err(Error::OutOfSpace { required }) => {
                encoded.resize(required, 0);
                paste::encode(&mut data, bracketed, &mut encoded)?
            }
            result => result?,
        };
        encoded.truncate(length);
        self.send_typed(encoded)?;
        Ok(PasteResult::Pasted)
    }

    /// Returns whether there was anything to copy.
    fn copy(&self) -> Result<std::result::Result<bool, String>> {
        let options = FormatOptions::new()
            .with_emit_format(Format::Plain)
            .with_unwrap(true)
            .with_trim(true);
        let Some(text) = self.terminal.format_selection_alloc(None, options)? else {
            return Ok(Ok(false));
        };
        Ok(set_clipboard(String::from_utf8_lossy(&text).into_owned()).map(|()| true))
    }

    /// Everything in the terminal, also what is scrolled away.
    fn screen(&self) -> Result<String> {
        let options = FormatterOptions::new()
            .with_format(Format::Plain)
            .with_unwrap(false)
            .with_trim(true);
        let screen = Formatter::new(&self.terminal, options)?.format_alloc(None)?;
        Ok(String::from_utf8_lossy(&screen).into_owned())
    }

    fn find(&mut self, query: &str, step: FindStep) -> Result<FindResult> {
        let matches = text::find_all(&self.screen()?, query);
        self.changed = true;
        if matches.is_empty() {
            self.found = None;
            self.terminal.set_selection(None)?;
            self.extendable = false;
            return Ok(FindResult { current: 0, total: 0 });
        }

        let last = matches.len() - 1;
        let position = |found: Match| (found.row, found.start);
        let index = match (self.found, step) {
            // A new search starts at the newest output and goes up.
            (None, _) => last,
            (Some(found), FindStep::Nearest) => {
                matches.iter().rposition(|m| position(*m) <= position(found)).unwrap_or(last)
            }
            (Some(found), FindStep::Next) => {
                matches.iter().position(|m| position(*m) > position(found)).unwrap_or(0)
            }
            (Some(found), FindStep::Previous) => {
                matches.iter().rposition(|m| position(*m) < position(found)).unwrap_or(last)
            }
        };
        let found = matches[index];
        self.found = Some(found);

        // The match is shown as the selection, so it can also be copied.
        let half = u32::from(self.size.rows) / 2;
        self.terminal
            .scroll_viewport(ScrollViewport::Row(found.row.saturating_sub(half) as usize));
        let at = |x| self.terminal.grid_ref(Point::Screen(PointCoordinate { x, y: found.row }));
        let selection = Selection::new(at(found.start)?, at(found.end)?, false);
        self.terminal.set_selection(Some(&selection))?;
        self.extendable = false;
        Ok(FindResult { current: index + 1, total: matches.len() })
    }

    fn link_at(&self, x: u16, y: u16) -> Result<Option<Link>> {
        if x >= self.size.cols || y >= self.size.rows {
            return Ok(None);
        }
        let row = u32::from(y);
        let at = |x| self.terminal.grid_ref(Point::Viewport(PointCoordinate { x, y: row }));

        let here = uri(&at(x)?)?;
        if let Some(url) = here {
            let same = |x: &u16| at(*x).and_then(|cell| uri(&cell)).is_ok_and(|other| other.as_ref() == Some(&url));
            let start = (0..x).rev().take_while(same).last().unwrap_or(x);
            let end = (x + 1..self.size.cols).take_while(same).last().unwrap_or(x);
            return Ok(is_openable(&url)
                .then(|| Link { url, row, start: start.into(), end: end.into() }));
        }

        let mut line = Vec::with_capacity(self.size.cols.into());
        for x in 0..self.size.cols {
            line.push(char::from_u32(at(x)?.cell()?.codepoint()?).unwrap_or('\0'));
        }
        Ok(text::link_at(&line, x.into()).map(|(url, start, end)| Link {
            url,
            row,
            start: start as u32,
            end: end as u32,
        }))
    }
}

/// Addresses come from program output, so only harmless kinds may open.
fn is_openable(url: &str) -> bool {
    ["https://", "http://", "mailto:"].iter().any(|scheme| url.starts_with(scheme))
}

fn uri(cell: &GridRef<'_>) -> Result<Option<String>> {
    if !cell.cell()?.has_hyperlink()? {
        return Ok(None);
    }
    let mut buffer = vec![0; 2048];
    let length = cell.hyperlink_uri(&mut buffer)?;
    Ok(String::from_utf8(buffer[..length].to_vec()).ok().filter(|url| !url.is_empty()))
}

fn grid_ref<'t>(terminal: &'t Terminal<'_, '_>, size: Size, input: PointerInput) -> Result<GridRef<'t>> {
    let cell = |position: f64, cell: u16, count: u16| {
        (position / f64::from(cell)).clamp(0.0, f64::from(count - 1)) as u16
    };
    terminal.grid_ref(Point::Viewport(PointCoordinate {
        x: cell(input.x, size.cell_width, size.cols),
        y: cell(input.y, size.cell_height, size.rows).into(),
    }))
}

fn pty_size(size: Size) -> PtySize {
    PtySize {
        rows: size.rows,
        cols: size.cols,
        pixel_width: size.cols.saturating_mul(size.cell_width),
        pixel_height: size.rows.saturating_mul(size.cell_height),
    }
}

fn apply_theme(terminal: &mut Terminal<'_, '_>, theme: &Theme) -> Result<()> {
    let color = |value: u32| {
        let [_, r, g, b] = value.to_be_bytes();
        RgbColor { r, g, b }
    };
    let mut palette = terminal.default_color_palette()?;
    for (entry, value) in palette.0.iter_mut().zip(theme.ansi) {
        *entry = color(value);
    }
    terminal
        .set_default_fg_color(Some(color(theme.foreground)))?
        .set_default_bg_color(Some(color(theme.background)))?
        .set_default_cursor_color(Some(color(theme.cursor)))?
        .set_default_color_palette(Some(palette))?;
    Ok(())
}

fn set_clipboard(text: String) -> std::result::Result<(), String> {
    arboard::Clipboard::new()
        .and_then(|mut clipboard| clipboard.set_text(text))
        .map_err(|error| format!("Could not copy: {error}"))
}

struct PngDecoder;

impl DecodePng for PngDecoder {
    fn decode_png<'alloc>(
        &mut self,
        alloc: &'alloc libghostty_vt::alloc::Allocator<'_>,
        data: &[u8],
    ) -> Option<DecodedImage<'alloc>> {
        let image = images::decode(data)?;
        let mut bytes =
            libghostty_vt::alloc::Bytes::new_with_alloc(alloc, image.as_raw().len()).ok()?;
        bytes.copy_from_slice(image.as_raw());
        Some(DecodedImage { width: image.width(), height: image.height(), data: bytes })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_theme_reaches_the_background_and_the_kraken() {
        let theme = |background, cursor| Theme { foreground: 0xffffff, background, cursor, ansi: [0; 16] };
        let size = Size { cols: 80, rows: 24, cell_width: 10, cell_height: 20 };
        let mut terminal = Terminal::new(TerminalOptions { cols: 80, rows: 24, max_scrollback: 0 }).unwrap();
        terminal.resize(80, 24, 10, 20).unwrap();
        terminal.set_kitty_image_storage_limit(IMAGE_MEMORY).unwrap();
        terminal.vt_write(&logo::draw(size));
        let mut encoder = Encoder::new().unwrap();
        for (background, cursor) in [(0x292931, 0xa2b47e), (0x1c1c2a, 0xf07ba6)] {
            apply_theme(&mut terminal, &theme(background, cursor)).unwrap();
            encoder.restart();
            let frame = encoder.encode(&terminal, (10, 20)).unwrap().unwrap();
            let bgr = |color: u32| color.swap_bytes() >> 8;
            assert_eq!(frame[36..40], (bgr(background) | 0xff << 24).to_le_bytes());
            // The pixels of the picture are the end of the frame.
            assert_eq!(frame[frame.len() - 4..][..3], cursor.to_be_bytes()[1..]);
        }
    }
}
