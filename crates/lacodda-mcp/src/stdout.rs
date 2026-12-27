//! The process's standard output, kept for the protocol.
//!
//! Everything on it is read as a message, so one stray `println!` - in a
//! function a command shares with a tool, in a library, in a program a tool
//! starts - breaks the client in a way it cannot recover from. Asking every
//! function never to print is a promise nobody can check, so while a server
//! runs, what is printed goes to standard error, and the protocol alone holds
//! the stream the client reads.
//!
//! One writer is out of reach: on Windows a C library that prints through the
//! C runtime writes to the handle that runtime took when the program started.

use std::fs::File;
use std::io::{self, Write};

/// The stream the client reads. While this lives, `print!` and the programs
/// this one starts write to standard error; dropped, it puts things back.
pub(crate) struct Protocol {
    stream: File,
    diverted: system::Diverted,
}

impl Protocol {
    pub(crate) fn take() -> io::Result<Protocol> {
        // Said before the server began, it goes where it was said to.
        io::stdout().flush()?;
        let (stream, diverted) = system::divert()?;
        Ok(Protocol { stream, diverted })
    }
}

impl Write for Protocol {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.stream.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

impl Drop for Protocol {
    fn drop(&mut self) {
        // A line left unfinished is still in the buffer of `print!`, and
        // would reach the client once the stream is back.
        let _ = io::stdout().flush();
        self.diverted.undo(&self.stream);
    }
}

#[cfg(unix)]
mod system {
    use std::ffi::c_int;
    use std::fs::File;
    use std::io;
    use std::os::fd::{AsFd, AsRawFd};

    unsafe extern "C" {
        fn dup2(from: c_int, to: c_int) -> c_int;
    }

    pub(super) struct Diverted;

    pub(super) fn divert() -> io::Result<(File, Diverted)> {
        // The copy is closed in the programs this one starts, so none of them
        // keeps the client's pipe open after the server has gone.
        let stream = io::stdout().as_fd().try_clone_to_owned()?;
        // SAFETY: both are descriptors of this process, open for as long as
        // it runs; dup2 closes the old target and leaves the source alone.
        if unsafe { dup2(io::stderr().as_raw_fd(), io::stdout().as_raw_fd()) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((File::from(stream), Diverted))
    }

    impl Diverted {
        pub(super) fn undo(&self, stream: &File) {
            // SAFETY: as above; `stream` is open until its owner is dropped,
            // which is after this.
            unsafe { dup2(stream.as_raw_fd(), io::stdout().as_raw_fd()) };
        }
    }
}

#[cfg(windows)]
mod system {
    use std::fs::File;
    use std::io;
    use std::os::windows::io::{AsHandle, AsRawHandle, RawHandle};

    /// `(DWORD)-11`, as the system names standard output.
    const STD_OUTPUT_HANDLE: u32 = -11_i32 as u32;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetStdHandle(which: u32, handle: RawHandle) -> i32;
    }

    pub(super) struct Diverted {
        before: RawHandle,
    }

    pub(super) fn divert() -> io::Result<(File, Diverted)> {
        let before = io::stdout().as_raw_handle();
        let stream = io::stdout().as_handle().try_clone_to_owned()?;
        // The standard library asks the system for the handle at every write,
        // and hands the same one to the programs it starts.
        // SAFETY: the handle is this process's own standard error, which
        // nobody closes while it runs.
        if unsafe { SetStdHandle(STD_OUTPUT_HANDLE, io::stderr().as_raw_handle()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok((File::from(stream), Diverted { before }))
    }

    impl Diverted {
        pub(super) fn undo(&self, _stream: &File) {
            // SAFETY: the handle this process was started with, never closed
            // in between.
            unsafe { SetStdHandle(STD_OUTPUT_HANDLE, self.before) };
        }
    }
}
