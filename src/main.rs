#![forbid(unsafe_code)]

mod geometry;
mod media;
mod scale;

use std::io::{self, Write};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn run() -> Result<()> {
    let path = std::env::args_os().nth(1).ok_or("usage: silkcell IMAGE")?;
    let media = media::Media::open(&path)?;
    let view = media.view();
    let grid = geometry::Grid {
        cols: 80,
        rows: geometry::MAX_SIDE,
    }
    .fit(view.size, 0.5)?;
    let pixels = scale::resize(
        view,
        (grid.cols, grid.rows * 2),
        scale::Background::new(None, false),
    );
    let mut out = io::BufWriter::new(io::stdout().lock());
    for pair in pixels.chunks_exact(grid.cols as usize * 2) {
        let (top, bottom) = pair.split_at(grid.cols as usize);
        for ([r, g, b, _], [x, y, z, _]) in top.iter().zip(bottom) {
            write!(out, "\x1b[38;2;{r};{g};{b};48;2;{x};{y};{z}m▀")?;
        }
        writeln!(out, "\x1b[0m")?;
    }
    out.flush()?;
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
        eprintln!("silkcell: {}", err.to_string().escape_debug());
        std::process::exit(1);
    }
}
