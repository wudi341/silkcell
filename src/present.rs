//! One pass over a GIF. Prepare the next frame during the current delay
//! and schedule against monotonic deadlines so decode time does not accumulate.
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Write};
use std::num::NonZeroU32;
use std::process::ExitCode;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::{Duration, Instant};

use crate::geometry::Grid;
use crate::media::{Input, Media, Scanlines, View};
use crate::options::{Mode, Options};
use crate::terminal::{Terminal, Window};
use crate::{Result, kitty, scale, symbols};

#[derive(Default)]
struct Cancel(Arc<AtomicUsize>);

impl Cancel {
    /// Register only after the initial input is decoded. A blocked stdin read
    /// can still be interrupted by the OS without a custom handler.
    fn listen(&self) -> Result<()> {
        #[cfg(unix)]
        {
            use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
            for sig in [SIGINT, SIGTERM, SIGHUP] {
                signal_hook::flag::register_usize(sig, Arc::clone(&self.0), 128 + sig as usize)?;
            }
        }
        #[cfg(windows)]
        {
            let flag = Arc::clone(&self.0);
            ctrlc::set_handler(move || flag.store(130, Ordering::Relaxed))?;
        }
        Ok(())
    }

    fn status(&self) -> Option<ExitCode> {
        let code = self.0.load(Ordering::Relaxed);
        (code != 0).then(|| ExitCode::from(code as u8))
    }

    fn wait(&self, until: Instant) {
        while self.status().is_none() {
            let remaining = until.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                break;
            }
            std::thread::sleep(remaining.min(Duration::from_millis(12)));
        }
    }
}

/// Avoid an unbounded blocking write after cancellation. A short poll
/// precedes each bounded animation chunk. Never set O_NONBLOCK on a file
/// description the invoking shell might share. Still images retain stdio.
#[cfg(unix)]
struct AnimatedOutput<'a> {
    out: io::StdoutLock<'static>,
    cancel: Option<&'a Cancel>,
    chunk: usize,
}

#[cfg(unix)]
impl Write for AnimatedOutput<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let Some(cancel) = self.cancel else {
            return self.out.write(buf);
        };
        if buf.is_empty() {
            return Ok(0);
        }
        let mut fds = [PollFd::new(&self.out, PollFlags::OUT)];
        let timeout = Timespec {
            tv_sec: 0,
            tv_nsec: 25_000_000,
        };
        loop {
            match poll(&mut fds, Some(&timeout)) {
                Ok(0) if cancel.status().is_some() => return Err(io::ErrorKind::WouldBlock.into()),
                Ok(0) | Err(rustix::io::Errno::INTR) => continue,
                Ok(_) => break,
                Err(e) => return Err(e.into()),
            }
        }
        rustix::io::write(&self.out, &buf[..buf.len().min(self.chunk)]).map_err(Into::into)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.out.flush()
    }
}

enum Frame<'a> {
    Text(symbols::Symbols, Vec<scale::Pixel>),
    Graphics(kitty::Image<'a>),
}

impl<'a> Frame<'a> {
    fn text(
        source: impl Scanlines,
        grid: Grid,
        mode: symbols::Symbols,
        options: &Options,
    ) -> Result<Self> {
        let (sx, sy) = mode.samples();
        let mut pixels = scale::resize(
            source,
            (grid.cols * sx, grid.rows * sy),
            scale::Background::new(options.matte, false),
        )?;
        if options.dither {
            crate::color::diffuse(&mut pixels, (grid.cols * sx) as usize);
        }
        Ok(Self::Text(mode, pixels))
    }

    fn prepare(
        view: View<'a>,
        grid: Grid,
        window: Window,
        mode: Mode,
        options: &Options,
    ) -> Result<Self> {
        match mode {
            Mode::Symbols(symbols) => Self::text(view, grid, symbols, options),
            Mode::Kitty => Ok(Self::Graphics(kitty::Image::new(
                view,
                grid,
                window,
                options.matte,
            )?)),
        }
    }
}

struct Screen<W: Write> {
    out: W,
    terminal: Terminal,
    animated: bool,
    last: Option<Grid>,
    hidden: bool,
    image_id: Option<NonZeroU32>,
}

impl<W: Write> Screen<W> {
    fn new(out: W, terminal: Terminal, animated: bool) -> Self {
        let image_id = (animated && terminal.mode == Mode::Kitty).then(|| {
            // Avoid predictable collisions with a previous invocation.
            let id = RandomState::new().hash_one(std::process::id()) as u32;
            NonZeroU32::new(id).unwrap_or(NonZeroU32::MIN)
        });
        Self {
            out,
            terminal,
            animated,
            last: None,
            hidden: false,
            image_id,
        }
    }

    fn draw(&mut self, frame: &Frame<'_>, grid: Grid) -> io::Result<()> {
        if self.animated && !self.hidden {
            self.hidden = true;
            self.out.write_all(b"\x1b[?25l")?;
        }
        match frame {
            Frame::Text(mode, pixels) => {
                if let Some(old) = self.last {
                    self.out.write_all(b"\r")?;
                    if old == grid {
                        if old.rows > 1 {
                            write!(self.out, "\x1b[{}A", old.rows - 1)?;
                        }
                    } else {
                        // Erase only the previous rectangle, never the whole screen.
                        for i in 0..old.rows {
                            if i > 0 {
                                self.out.write_all(b"\x1b[A")?;
                            }
                            write!(self.out, "\x1b[{}X", old.cols)?;
                        }
                    }
                }
                self.last = Some(grid);
                symbols::write(
                    &mut self.out,
                    pixels,
                    grid,
                    *mode,
                    self.terminal.depth,
                    self.terminal.newline,
                )?;
            }
            Frame::Graphics(image) => {
                if self.last.is_none_or(|old| old.rows < grid.rows) {
                    kitty::reserve(&mut self.out, grid.rows)?;
                }
                self.last = Some(grid);
                image.transmit(&mut self.out, self.image_id)?;
            }
        }
        self.out.flush()
    }

    fn finish(&mut self, abort: bool) -> io::Result<()> {
        if let Some(grid) = self.last.take() {
            match self.terminal.mode {
                Mode::Symbols(_) => {
                    if abort {
                        self.out.write_all(b"\x1b[0m")?;
                    }
                    self.out.write_all(self.terminal.newline)?;
                }
                Mode::Kitty => {
                    if abort && let Some(id) = self.image_id {
                        write!(self.out, "\x1b_Ga=d,d=I,i={id},q=2\x1b\\")?;
                    }
                    kitty::below(&mut self.out, grid.rows)?;
                }
            }
        }
        if self.hidden {
            self.out.write_all(b"\x1b[?25h")?;
            self.hidden = false;
        }
        self.out.flush()
    }
}

impl<W: Write> Drop for Screen<W> {
    fn drop(&mut self) {
        if self.hidden || self.last.is_some() {
            let _ = self.finish(true);
        }
    }
}

pub fn run(options: Options) -> Result<ExitCode> {
    let mut input = Input::open(&options.path)?;
    let terminal = Terminal::detect(&options);
    let tty = terminal.tty;
    let out = io::stdout().lock();
    if let Mode::Symbols(mode) = terminal.mode
        && let Some(rows) = input.png_rows()?
    {
        let grid = Window::read(tty).layout(&options, tty, rows.size)?;
        let frame = Frame::text(rows, grid, mode, &options)?;
        let mut screen = Screen::new(
            io::BufWriter::with_capacity(32 * 1024, out),
            terminal,
            false,
        );
        screen.draw(&frame, grid)?;
        screen.finish(false)?;
        return Ok(ExitCode::SUCCESS);
    }
    let mut media = input.buffered()?;
    let animated = matches!(media, Media::Gif(_))
        && options
            .animate
            .unwrap_or_else(|| tty && std::env::var_os("TERM").as_deref() != Some("dumb".as_ref()));
    let cancel = Cancel::default();
    if animated {
        cancel.listen()?;
    }
    #[cfg(unix)]
    let out = AnimatedOutput {
        out,
        cancel: animated.then_some(&cancel),
        chunk: if tty {
            256
        } else if cfg!(target_os = "linux") {
            4096
        } else {
            512
        },
    };
    let mut screen = Screen::new(
        io::BufWriter::with_capacity(32 * 1024, out),
        terminal,
        animated,
    );
    let mut deadline = None;
    loop {
        if let Some(code) = cancel.status() {
            return Ok(code);
        }
        let window = Window::read(tty);
        let view = media.view();
        let grid = window.layout(&options, tty, view.size)?;
        let frame = Frame::prepare(view, grid, window, screen.terminal.mode, &options)?;
        if let Some(target) = deadline {
            cancel.wait(target);
            if let Some(code) = cancel.status() {
                return Ok(code);
            }
            if tty && Window::read(true) != window {
                continue; // Refit this frame. Do not advance or restart its timer.
            }
        }
        if let Some(code) = cancel.status() {
            return Ok(code);
        }
        let result = screen.draw(&frame, grid);
        if let Some(code) = cancel.status() {
            return Ok(code);
        }
        result?;
        let Media::Gif(gif) = &mut media else {
            break;
        };
        if !animated {
            break;
        }
        let now = Instant::now();
        let next = deadline.unwrap_or(now) + gif.delay;
        // Rebase if the output device fell behind by more than one frame.
        deadline = Some(if next < now { now } else { next });
        if !gif.advance()? {
            break;
        }
    }
    screen.finish(false)?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::color::Depth;
    use crate::symbols::Symbols;

    #[test]
    fn early_return_restores_cursor_and_attributes() {
        let mut data = Vec::new();
        let terminal = Terminal {
            tty: true,
            mode: Mode::Symbols(Symbols::Half),
            depth: Depth::Indexed,
            newline: b"\r\n",
        };
        {
            let mut screen = Screen::new(&mut data, terminal, true);
            let frame = Frame::Text(Symbols::Half, vec![[255; 4]; 2]);
            screen.draw(&frame, Grid { cols: 1, rows: 1 }).unwrap();
        }
        assert!(data.starts_with(b"\x1b[?25l"));
        assert!(data.ends_with(b"\x1b[0m\r\n\x1b[?25h"));
    }

    #[test]
    fn already_cancelled_never_waits_for_deadline() {
        let cancel = Cancel::default();
        cancel.0.store(130, Ordering::Relaxed);
        let start = Instant::now();
        cancel.wait(start + Duration::from_secs(2));
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
