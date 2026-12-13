//! Printing, for a program whose reader may leave: `tastir check … | head` closes the pipe while
//! the command still writes. The exit code is the command's verdict, so a reader that has what it
//! wanted changes nothing: what it no longer reads is dropped, quietly.

use std::fmt::Arguments;
use std::io::{ErrorKind, Write};

/// Write to standard output. Any error but a closed pipe (a full disk behind a redirection) ends
/// the program as the I/O error it is: exit code 2.
pub fn stdout(text: Arguments<'_>) {
    let mut out = std::io::stdout().lock();
    if let Err(e) = out.write_fmt(text).and_then(|()| out.flush())
        && e.kind() != ErrorKind::BrokenPipe
    {
        stderr(format_args!("standard output: {e}\n"));
        std::process::exit(2);
    }
}

/// Write to standard error. There is nowhere to report a failure.
pub fn stderr(text: Arguments<'_>) {
    let _ = std::io::stderr().lock().write_fmt(text);
}
