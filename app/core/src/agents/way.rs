//! The way between an agent and the window: a socket that only the person here can use. On Windows it is a pipe with a name.

#[cfg(windows)]
pub use pipe::{Door, Line, at};
#[cfg(unix)]
pub use unix::{Door, Line, at};

#[cfg(unix)]
mod unix {
    use anyhow::{Context as _, ensure};
    use std::os::unix::fs::PermissionsExt as _;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};

    /// Where it is, for the folder of the app.
    pub fn at(folder: &Path) -> PathBuf {
        folder.join("table.sock")
    }

    pub struct Line(UnixStream);

    impl Line {
        pub fn to(path: &Path) -> std::io::Result<Self> {
            UnixStream::connect(path).map(Self)
        }

        pub fn another(&self) -> std::io::Result<Self> {
            self.0.try_clone().map(Self)
        }
    }

    impl std::io::Read for Line {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(b)
        }
    }

    impl std::io::Write for Line {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.write(b)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            self.0.flush()
        }
    }

    pub struct Door(UnixListener);

    impl Door {
        pub fn open(path: &Path) -> anyhow::Result<Self> {
            std::fs::create_dir_all(path.parent().context("no folder")?)?;
            if path.exists() {
                // Of another window, or of one that did not end well.
                ensure!(
                    UnixStream::connect(path).is_err(),
                    "another window has a table open"
                );
                std::fs::remove_file(path)?;
            }
            let door = UnixListener::bind(path)
                .with_context(|| format!("no socket at {}", path.display()))?;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
            Ok(Self(door))
        }

        /// Waits for the next one.
        pub fn next(&mut self) -> std::io::Result<Line> {
            self.0.accept().map(|a| Line(a.0))
        }

        /// Nothing may be left of it.
        pub fn forget(path: &Path) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[cfg(windows)]
mod pipe {
    use anyhow::{Context as _, ensure};
    use std::fs::File;
    use std::io::Error;
    use std::os::windows::ffi::OsStrExt as _;
    use std::os::windows::fs::OpenOptionsExt as _;
    use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{
        CloseHandle, ERROR_NO_DATA, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL,
        LocalFree,
    };
    use windows::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
        SDDL_REVISION_1,
    };
    use windows::Win32::Security::{
        GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
        TokenUser,
    };
    use windows::Win32::Storage::FileSystem::{
        FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION,
    };
    use windows::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    use windows::core::{HSTRING, PCWSTR, PWSTR};

    /// Pipes are not in folders, so the name tells which folder is meant.
    pub fn at(folder: &Path) -> PathBuf {
        let whole = folder.to_string_lossy().to_lowercase();
        let hash = blake3::hash(whole.as_bytes()).to_hex();
        format!("\\\\.\\pipe\\denkink-table-{}", &hash[..32]).into()
    }

    pub struct Line(File);

    impl Line {
        /// If all are busy, there is a new one in a moment.
        pub fn to(path: &Path) -> std::io::Result<Self> {
            let from = Instant::now();
            loop {
                let mut how = File::options();
                // Whoever has the pipe may know who comes, but not act in their name.
                how.read(true)
                    .write(true)
                    .security_qos_flags(SECURITY_IDENTIFICATION.0);
                match how.open(path) {
                    Ok(f) => return Ok(Self(f)),
                    Err(e) => {
                        let busy = e.raw_os_error() == Some(ERROR_PIPE_BUSY.0 as i32);
                        if !busy || from.elapsed() > Duration::from_secs(5) {
                            return Err(e);
                        }
                    }
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        pub fn another(&self) -> std::io::Result<Self> {
            self.0.try_clone().map(Self)
        }
    }

    impl std::io::Read for Line {
        fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> {
            self.0.read(b)
        }
    }

    impl std::io::Write for Line {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.0.write(b)
        }

        /// It goes at once. To flush a pipe is to wait until the other one has read everything.
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Who may use it: the person here and nobody else.
    struct Only(PSECURITY_DESCRIPTOR);

    impl Only {
        fn me() -> anyhow::Result<Self> {
            // SAFETY: as in the documentation of each function. The token is closed, the text is given back, and the
            // description belongs to this.
            unsafe {
                let mut token = HANDLE::default();
                OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
                let mut n = 0;
                let _ = GetTokenInformation(token, TokenUser, None, 0, &mut n);
                // It holds pointers, so it has to lie as they do.
                let mut b = vec![0u64; (n as usize).div_ceil(8).max(8)];
                let to = Some(b.as_mut_ptr().cast());
                let asked = GetTokenInformation(token, TokenUser, to, (b.len() * 8) as u32, &mut n);
                let _ = CloseHandle(token);
                asked?;
                let user = &*b.as_ptr().cast::<TOKEN_USER>();
                let mut text = PWSTR::null();
                ConvertSidToStringSidW(user.User.Sid, &mut text)?;
                let sid = text.to_string();
                LocalFree(Some(HLOCAL(text.0.cast())));
                let rule = HSTRING::from(format!("D:P(A;;GA;;;{})", sid?));
                let mut about = PSECURITY_DESCRIPTOR::default();
                ConvertStringSecurityDescriptorToSecurityDescriptorW(
                    &rule,
                    SDDL_REVISION_1,
                    &mut about,
                    None,
                )?;
                Ok(Self(about))
            }
        }
    }

    impl Drop for Only {
        fn drop(&mut self) {
            // SAFETY: it was made for us, and nobody uses it any more.
            unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
        }
    }

    pub struct Door {
        path: Vec<u16>,
        only: Only,
        waits: Option<File>,
    }

    // SAFETY: the description is only read, by one thread after the other.
    unsafe impl Send for Door {}

    impl Door {
        pub fn open(path: &Path) -> anyhow::Result<Self> {
            let mut door = Self {
                path: path.as_os_str().encode_wide().chain([0]).collect(),
                only: Only::me().context("nobody knows who you are")?,
                waits: None,
            };
            ensure!(!is_there(path), "another window has a table open");
            // If one has come since then, this says so.
            let first = door.make(true);
            door.waits = Some(first.with_context(|| format!("no pipe at {}", path.display()))?);
            Ok(door)
        }

        fn make(&self, first: bool) -> std::io::Result<File> {
            const ROOM: u32 = 1 << 16;
            let safe = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: self.only.0.0,
                bInheritHandle: false.into(),
            };
            let mut open = PIPE_ACCESS_DUPLEX;
            if first {
                open |= FILE_FLAG_FIRST_PIPE_INSTANCE;
            }
            let how = PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS;
            // SAFETY: the name ends with a zero, and the description lives during the call.
            let pipe = unsafe {
                CreateNamedPipeW(
                    PCWSTR(self.path.as_ptr()),
                    open,
                    how,
                    PIPE_UNLIMITED_INSTANCES,
                    ROOM,
                    ROOM,
                    0,
                    Some(&safe),
                )
            };
            if pipe.is_invalid() {
                return Err(Error::last_os_error());
            }
            // SAFETY: it is open and belongs to nobody else.
            Ok(unsafe { File::from_raw_handle(pipe.0) })
        }

        pub fn next(&mut self) -> std::io::Result<Line> {
            let pipe = match self.waits.take() {
                Some(p) => p,
                None => self.make(false)?,
            };
            // SAFETY: the pipe is open, and without the last argument it waits.
            let came = unsafe { ConnectNamedPipe(HANDLE(pipe.as_raw_handle()), None) };
            // It can have come before, and even be gone again.
            let before = [ERROR_PIPE_CONNECTED, ERROR_NO_DATA].map(|e| e.to_hresult());
            if let Err(e) = came
                && !before.contains(&e.code())
            {
                return Err(e.into());
            }
            // The next one finds a door as well, before this one has said anything.
            self.waits = self.make(false).ok();
            Ok(Line(pipe))
        }

        /// It goes with those who have it open.
        pub fn forget(_: &Path) {}
    }

    fn is_there(path: &Path) -> bool {
        Line::to(path).is_ok()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::io::{Read as _, Write as _};

        /// Two at once, a long line, and nobody else gets the door.
        #[test]
        fn a_pipe_carries_lines_both_ways() {
            let path = at(Path::new(&format!("C:\\denkink-{}", std::process::id())));
            let mut door = Door::open(&path).unwrap();
            assert!(Door::open(&path).is_err());
            // Whoever has asked whether there is a window has come in as well, and is gone.
            drop(door.next().unwrap());
            let server = std::thread::spawn(move || {
                for _ in 0..2 {
                    let mut l = door.next().unwrap();
                    std::thread::spawn(move || {
                        let mut out = l.another().unwrap();
                        let mut all = [0; 1000];
                        loop {
                            let n = l.read(&mut all).unwrap_or(0);
                            if n == 0 || out.write_all(&all[..n]).is_err() {
                                return;
                            }
                        }
                    });
                }
            });
            let (mut a, mut b) = (Line::to(&path).unwrap(), Line::to(&path).unwrap());
            for (l, what) in [(&mut a, 7u8), (&mut b, 9)] {
                let sent = vec![what; 40_000];
                let mut got = vec![0; sent.len()];
                l.write_all(&sent).unwrap();
                l.read_exact(&mut got).unwrap();
                assert_eq!(got, sent);
            }
            server.join().unwrap();
        }
    }
}
