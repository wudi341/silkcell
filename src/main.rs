#![forbid(unsafe_code)]

mod color;
mod geometry;
mod kitty;
mod media;
mod options;
mod scale;
mod symbols;
mod terminal;

use options::{Command, Mode, Options};
use std::io::{self, Write};
use terminal::{Terminal, Window};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn render(opts: Options) -> Result<()> {
    let media = media::Media::open(&opts.path)?;
    let view = media.view();
    let terminal = Terminal::detect(&opts);
    let window = Window::read(terminal.tty);
    let grid = window.layout(&opts, terminal.tty, view.size)?;
    let mut out = io::BufWriter::new(io::stdout().lock());
    match terminal.mode {
        Mode::Symbols(mode) => {
            let (sx, sy) = mode.samples();
            let pixels = scale::resize(
                view,
                (grid.cols * sx, grid.rows * sy),
                scale::Background::new(opts.matte, false),
            );
            symbols::write(&mut out, &pixels, grid, mode, terminal.depth)?;
            writeln!(out)?;
        }
        Mode::Kitty => {
            let image = kitty::Image::new(view, grid, window, opts.matte);
            kitty::reserve(&mut out, grid.rows)?;
            image.transmit(&mut out, None)?;
            kitty::below(&mut out, grid.rows)?;
        }
    }
    out.flush()?;
    Ok(())
}

fn run() -> Result<()> {
    match options::parse(lexopt::Parser::from_env())? {
        Command::Help => writeln!(io::stdout(), "{}", options::HELP)?,
        Command::Version => writeln!(io::stdout(), "silkcell {}", env!("CARGO_PKG_VERSION"))?,
        Command::Render(opts) => return render(opts),
    }
    Ok(())
}

fn main() {
    if let Err(err) = run() {
        if err
            .downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
        {
            return;
        }
        let _ = writeln!(io::stderr(), "silkcell: {}", err.to_string().escape_debug());
        std::process::exit(1);
    }
}
