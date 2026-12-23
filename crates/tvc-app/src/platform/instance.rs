//! One instance per user (per session on Windows); later launches forward their arguments.
//!
//! Windows: mutex `ThinkVisionControl.Instance.<user SID>` (the installer checks it: keep the names in step) and the
//! pipe `\\.\pipe\ThinkVisionControl.Commands.{user}.{session}`, current user only; the client checks that the
//! pipe's server runs as the same user. Linux: `flock` on `$XDG_RUNTIME_DIR/thinkvision-control.lock` with the socket
//! `$XDG_RUNTIME_DIR/tvc-cmd`. macOS: `$TMPDIR/thinkvision-control.lock` and `$TMPDIR/CoreFxPipe_tvc-cmd`. Without
//! either variable both live in `/tmp/tvc-<uid>/` (mode 0700). Arguments travel joined with `\n`, at most 64 KiB,
//! sent within 2 s.

use std::time::{Duration, Instant};

/// How long a connected client may take to send its arguments.
const READ_WAIT: Duration = Duration::from_secs(2);
const MAX_MESSAGE: usize = 64 * 1024;

/// The outcome of `start`.
pub enum Start {
    /// This process is the primary; call `Listener::listen` to receive later launches' arguments.
    Primary(Listener),
    /// The arguments went to the running instance (or it never answered within 5 s); exit now.
    Forwarded,
}

/// Receives forwarded arguments. The single-instance lock is held until the process exits.
pub struct Listener {
    imp: imp::Listener,
}

impl Listener {
    /// Serves forwarded launches on a new thread for the rest of the process. `on_args` runs on that thread with the
    /// non-empty lines; post to the UI thread from it. After an error the listener retries in 500 ms.
    pub fn listen(self, on_args: impl Fn(Vec<String>) + Send + 'static) {
        let _ = std::thread::Builder::new()
            .name("tvc-instance".into())
            .spawn(move || self.imp.serve(&on_args));
    }
}

/// Becomes the primary or forwards `args` to it. When another copy holds the lock, this alternates a send
/// (250 ms) with waiting for the lock (250 ms) for up to 5 s: a copy that is still starting its listener gets the
/// arguments, and one that is shutting down is taken over instead of this launch quitting silently.
pub fn start(args: &[String]) -> Start {
    let payload = args.join("\n");
    let lock = match imp::acquire() {
        imp::Acquire::Owned(listener) => return Start::Primary(Listener { imp: listener }),
        imp::Acquire::Busy(lock) => lock,
    };
    let slice = Duration::from_millis(250);
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if imp::send(&payload, slice) {
            return Start::Forwarded;
        }
        if let Some(listener) = imp::wait(&lock, slice) {
            return Start::Primary(Listener { imp: listener });
        }
    }
    Start::Forwarded
}

fn split_args(text: &str) -> Vec<String> {
    text.split('\n').filter(|s| !s.is_empty()).map(str::to_owned).collect()
}

/// Reads to the end of the stream within `timeout`; None past 64 KiB. `read` fills the buffer within the time left
/// and returns the byte count (0 at the end), or None on an error or timeout.
fn read_message(timeout: Duration, mut read: impl FnMut(&mut [u8], Duration) -> Option<usize>) -> Option<String> {
    let deadline = Instant::now() + timeout;
    let mut data = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        let left = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero())?;
        match read(&mut buf, left)? {
            0 => return Some(String::from_utf8_lossy(&data).into_owned()),
            n if data.len() + n > MAX_MESSAGE => return None,
            n => data.extend_from_slice(&buf[..n]),
        }
    }
}

/// `/tmp/tvc-<uid>`: the lock and socket folder when the per-user runtime folder isn't set.
#[cfg(any(unix, test))]
fn private_tmp_path(uid: u32) -> std::path::PathBuf {
    std::path::PathBuf::from(format!("/tmp/tvc-{uid}"))
}

#[cfg(windows)]
mod imp {
    use crate::platform::wide;
    use std::ptr::{null, null_mut};
    use std::thread;
    use std::time::Duration;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, LocalFree, ERROR_ALREADY_EXISTS, ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA,
        ERROR_PIPE_CONNECTED, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0,
    };
    use windows_sys::Win32::Security::Authorization::{
        ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    };
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUser, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, ReadFile, WriteFile, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, OPEN_EXISTING,
        PIPE_ACCESS_INBOUND,
    };
    use windows_sys::Win32::System::Pipes::{
        ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeServerProcessId, WaitNamedPipeW, PIPE_REJECT_REMOTE_CLIENTS,
        PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    };
    use windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows_sys::Win32::System::Threading::{
        CreateEventW, CreateMutexW, GetCurrentProcess, GetCurrentProcessId, OpenProcess, OpenProcessToken,
        WaitForSingleObject, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
    use windows_sys::Win32::System::WindowsProgramming::GetUserNameW;
    use windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow;

    /// The mutex handle, kept open (and owned) for the life of the process; never closed.
    pub struct Lock(HANDLE);

    pub struct Listener;

    pub enum Acquire {
        Owned(Listener),
        Busy(Lock),
    }

    struct Handle(HANDLE);
    impl Drop for Handle {
        fn drop(&mut self) {
            // SAFETY: we own this handle.
            unsafe { CloseHandle(self.0) };
        }
    }

    pub fn acquire() -> Acquire {
        let name = wide(&format!("ThinkVisionControl.Instance.{}", user_of(None).unwrap_or_default()));
        // SAFETY: NUL-terminated name, default security.
        let (handle, existed) = unsafe {
            let h = CreateMutexW(null(), 1, name.as_ptr());
            (h, GetLastError() == ERROR_ALREADY_EXISTS)
        };
        // A null handle (should not happen) is treated as "first": better two copies than none.
        if handle.is_null() || !existed {
            Acquire::Owned(Listener)
        } else {
            Acquire::Busy(Lock(handle))
        }
    }

    /// Waits for the mutex; a released or abandoned (crashed owner) mutex makes this process primary.
    pub fn wait(lock: &Lock, timeout: Duration) -> Option<Listener> {
        // SAFETY: a valid mutex handle that we keep open.
        match unsafe { WaitForSingleObject(lock.0, timeout.as_millis() as u32) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Some(Listener),
            _ => None,
        }
    }

    fn pipe_name() -> Vec<u16> {
        let mut buf = [0u16; 257];
        let mut len = buf.len() as u32;
        // SAFETY: the buffer and its length in characters are passed together.
        let user = if unsafe { GetUserNameW(buf.as_mut_ptr(), &mut len) } != 0 {
            String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize])
        } else {
            std::env::var("USERNAME").unwrap_or_default()
        };
        let mut session = 0u32;
        // SAFETY: plain out-parameter.
        unsafe { ProcessIdToSessionId(GetCurrentProcessId(), &mut session) };
        wide(&format!(r"\\.\pipe\ThinkVisionControl.Commands.{user}.{session}"))
    }

    /// The string SID of the user a process runs as: `pid`, or this process when None.
    fn user_of(pid: Option<u32>) -> Option<String> {
        // SAFETY: handles are closed by `Handle` (the current-process pseudo-handle needs no close); the token
        // buffer is sized by the API; the SID string is LocalAlloc'd by the API and freed here.
        unsafe {
            let opened = match pid {
                Some(pid) => {
                    let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                    if h.is_null() {
                        return None;
                    }
                    Some(Handle(h))
                }
                None => None,
            };
            let process = opened.as_ref().map_or_else(|| GetCurrentProcess(), |h| h.0);
            let mut token = null_mut();
            if OpenProcessToken(process, TOKEN_QUERY, &mut token) == 0 {
                return None;
            }
            let token = Handle(token);
            let mut buf = [0u64; 64];
            let mut len = 0u32;
            let size = size_of_val(&buf) as u32;
            if GetTokenInformation(token.0, TokenUser, buf.as_mut_ptr().cast(), size, &mut len) == 0 {
                return None;
            }
            let sid = (*buf.as_ptr().cast::<TOKEN_USER>()).User.Sid;
            let mut sid_str = null_mut();
            if ConvertSidToStringSidW(sid, &mut sid_str) == 0 {
                return None;
            }
            let sid_len = (0..).take_while(|&i| *sid_str.add(i) != 0).count();
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(sid_str, sid_len));
            LocalFree(sid_str.cast());
            Some(text)
        }
    }

    pub fn send(payload: &str, timeout: Duration) -> bool {
        let name = pipe_name();
        // SAFETY: NUL-terminated name; the handle is closed by `Handle`.
        let pipe = unsafe {
            if WaitNamedPipeW(name.as_ptr(), timeout.as_millis() as u32) == 0 {
                return false;
            }
            let h = CreateFileW(name.as_ptr(), GENERIC_WRITE, 0, null(), OPEN_EXISTING, 0, null_mut());
            if h == INVALID_HANDLE_VALUE {
                return false;
            }
            Handle(h)
        };
        // Only a server running as this user gets the arguments (another account could have squatted the name).
        let mut pid = 0u32;
        // SAFETY: plain out-parameter on our pipe handle.
        if unsafe { GetNamedPipeServerProcessId(pipe.0, &mut pid) } == 0 {
            return false;
        }
        if !user_of(None).is_some_and(|me| user_of(Some(pid)) == Some(me)) {
            return false;
        }
        let bytes = payload.as_bytes();
        let mut written = 0u32;
        // SAFETY: this launch came from the user, so it may take the foreground; pass that on, or Windows opens the
        // running copy's window behind the active one. The write buffer outlives the call.
        unsafe {
            AllowSetForegroundWindow(pid);
            WriteFile(pipe.0, bytes.as_ptr(), bytes.len() as u32, &mut written, null_mut()) != 0
                && written as usize == bytes.len()
        }
    }

    /// `D:P(A;;GA;;;<current user SID>)`: only this user may open the pipe.
    fn current_user_only() -> Option<SECURITY_ATTRIBUTES> {
        let sddl = wide(&format!("D:P(A;;GA;;;{})", user_of(None)?));
        // SAFETY: the descriptor is LocalAlloc'd by the API and lives for the process (reused by every instance).
        unsafe {
            let mut sd = null_mut();
            let (rev, null) = (SDDL_REVISION_1, null_mut());
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), rev, &mut sd, null) == 0 {
                return None;
            }
            Some(SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            })
        }
    }

    /// Runs one overlapped `call` on `pipe` and waits up to `ms` for it: the bytes moved (0 once the client has
    /// closed), or None on an error or timeout (the call is then cancelled).
    unsafe fn overlapped(pipe: HANDLE, ms: u32, call: impl FnOnce(*mut OVERLAPPED) -> BOOL) -> Option<u32> {
        let event = CreateEventW(null(), 1, 0, null());
        if event.is_null() {
            return None;
        }
        let event = Handle(event);
        let mut ov = OVERLAPPED { hEvent: event.0, ..Default::default() };
        let ptr: *mut OVERLAPPED = &mut ov;
        if call(ptr) == 0 {
            match GetLastError() {
                // A client connected (and maybe already closed) between CreateNamedPipeW and ConnectNamedPipe.
                ERROR_PIPE_CONNECTED | ERROR_NO_DATA | ERROR_BROKEN_PIPE => return Some(0),
                ERROR_IO_PENDING => {
                    if WaitForSingleObject(event.0, ms) != WAIT_OBJECT_0 {
                        CancelIoEx(pipe, &ov);
                    }
                }
                _ => return None,
            }
        }
        let mut moved = 0u32;
        // Waits for the cancelled call too, so `ov` outlives it.
        if GetOverlappedResult(pipe, &ov, &mut moved, 1) != 0 {
            Some(moved)
        } else {
            (GetLastError() == ERROR_BROKEN_PIPE).then_some(0)
        }
    }

    /// A new pipe instance. `first`: fail if the name already exists, so nobody else's pipe is joined.
    fn create(name: &[u16], sa: Option<&SECURITY_ATTRIBUTES>, first: bool) -> Option<Handle> {
        let mut mode = PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED;
        if first {
            mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
        }
        // SAFETY: NUL-terminated name; `sa` (if any) outlives the call.
        let h = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                mode,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                PIPE_UNLIMITED_INSTANCES,
                0,
                super::MAX_MESSAGE as u32,
                0,
                sa.map_or(null(), |s| s as *const _),
            )
        };
        (h != INVALID_HANDLE_VALUE).then_some(Handle(h))
    }

    impl Listener {
        pub fn serve(self, on_args: &dyn Fn(Vec<String>)) {
            let name = pipe_name();
            let sa = current_user_only();
            let mut next = None;
            loop {
                // With no instance of ours open, the name must be new.
                let Some(pipe) = next.take().or_else(|| create(&name, sa.as_ref(), true)) else {
                    thread::sleep(Duration::from_millis(500));
                    continue;
                };
                // SAFETY: our pipe handle; `overlapped` waits for the call.
                if unsafe { overlapped(pipe.0, INFINITE, |ov| ConnectNamedPipe(pipe.0, ov)) }.is_none() {
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }
                // Open the next instance while this one is still ours, so the name is never free.
                next = create(&name, sa.as_ref(), false);
                let text = super::read_message(super::READ_WAIT, |buf, left| {
                    let ms = left.as_millis() as u32;
                    // SAFETY: `buf` outlives the call, which `overlapped` waits for.
                    let got = unsafe {
                        overlapped(pipe.0, ms, |ov| ReadFile(pipe.0, buf.as_mut_ptr(), buf.len() as u32, null_mut(), ov))
                    };
                    got.map(|n| n as usize)
                });
                if let Some(text) = text {
                    on_args(super::split_args(&text));
                }
            }
        }
    }
}

#[cfg(unix)]
mod imp {
    use std::fs::{File, OpenOptions};
    use std::io::{Read, Write};
    use std::os::unix::fs::{DirBuilderExt, MetadataExt, OpenOptionsExt, PermissionsExt};
    use std::os::unix::io::AsRawFd;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::PathBuf;
    use std::thread;
    use std::time::Duration;

    /// The lock file, open for the life of the process so the `flock` holds, and the socket path.
    pub struct Lock(File, PathBuf);

    /// `socket` None: the lock file or folder belongs to someone else, so run as primary without forwarding.
    pub struct Listener {
        socket: Option<PathBuf>,
    }

    pub enum Acquire {
        Owned(Listener),
        Busy(Lock),
    }

    /// The lock file and socket paths; None when the `/tmp` fallback folder isn't ours.
    fn paths() -> Option<(PathBuf, PathBuf)> {
        #[cfg(target_os = "macos")]
        let (var, socket) = ("TMPDIR", "CoreFxPipe_tvc-cmd");
        #[cfg(not(target_os = "macos"))]
        let (var, socket) = ("XDG_RUNTIME_DIR", "tvc-cmd");
        let dir = std::env::var_os(var).map(PathBuf::from).filter(|d| !d.as_os_str().is_empty() && d.is_dir());
        let dir = match dir {
            Some(dir) => dir,
            None => private_tmp()?,
        };
        Some((dir.join("thinkvision-control.lock"), dir.join(socket)))
    }

    /// `/tmp/tvc-<uid>`, created at mode 0700; None when it exists but isn't a folder of ours.
    fn private_tmp() -> Option<PathBuf> {
        // SAFETY: no preconditions.
        let uid = unsafe { libc::getuid() };
        let dir = super::private_tmp_path(uid);
        let _ = std::fs::DirBuilder::new().mode(0o700).create(&dir);
        let meta = std::fs::symlink_metadata(&dir).ok()?;
        if !meta.is_dir() || meta.uid() != uid {
            return None;
        }
        if meta.mode() & 0o777 != 0o700 {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).ok()?;
        }
        Some(dir)
    }

    fn try_lock(file: &File) -> bool {
        // SAFETY: a valid open fd; the kernel drops the lock when the process dies.
        unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) == 0 }
    }

    /// Holds the lock: keep the file open for the process lifetime and clear a socket left by a crashed primary.
    fn owned(file: File, socket: PathBuf) -> Listener {
        std::mem::forget(file);
        let _ = std::fs::remove_file(&socket);
        Listener { socket: Some(socket) }
    }

    pub fn acquire() -> Acquire {
        let Some((lock, socket)) = paths() else { return Acquire::Owned(Listener { socket: None }) };
        let opened = OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(lock);
        let file = match opened {
            Ok(f) => f,
            // Lock file owned by someone else: don't block startup, run without forwarding.
            Err(_) => return Acquire::Owned(Listener { socket: None }),
        };
        if try_lock(&file) {
            Acquire::Owned(owned(file, socket))
        } else {
            Acquire::Busy(Lock(file, socket))
        }
    }

    pub fn wait(lock: &Lock, timeout: Duration) -> Option<Listener> {
        if try_lock(&lock.0) {
            let file = lock.0.try_clone().ok()?;
            return Some(owned(file, lock.1.clone()));
        }
        thread::sleep(timeout);
        None
    }

    pub fn send(payload: &str, _timeout: Duration) -> bool {
        let Some((_, socket)) = paths() else { return false };
        UnixStream::connect(socket).and_then(|mut s| s.write_all(payload.as_bytes())).is_ok()
    }

    impl Listener {
        pub fn serve(self, on_args: &dyn Fn(Vec<String>)) {
            let Some(path) = self.socket else { return };
            loop {
                let listener = match UnixListener::bind(&path) {
                    Ok(l) => l,
                    Err(_) => {
                        let _ = std::fs::remove_file(&path);
                        thread::sleep(Duration::from_millis(500));
                        continue;
                    }
                };
                let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else {
                        thread::sleep(Duration::from_millis(500));
                        continue;
                    };
                    let text = super::read_message(super::READ_WAIT, |buf, left| {
                        stream.set_read_timeout(Some(left)).ok()?;
                        stream.read(buf).ok()
                    });
                    if let Some(text) = text {
                        on_args(super::split_args(&text));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    /// Feeds `chunks` to `read_message` one read at a time (None: an error or timeout), then the end of the stream.
    fn read_chunks(chunks: &[Option<&[u8]>]) -> Option<String> {
        let mut chunks = chunks.iter();
        super::read_message(Duration::from_secs(1), |buf, _| match chunks.next() {
            Some(Some(chunk)) => {
                buf[..chunk.len()].copy_from_slice(chunk);
                Some(chunk.len())
            }
            Some(None) => None,
            None => Some(0),
        })
    }

    #[test]
    fn reads_a_message_to_the_end_within_64_kib() {
        assert_eq!(read_chunks(&[Some(b"--pre"), Some(b"set\nday")]).as_deref(), Some("--preset\nday"));
        assert_eq!(read_chunks(&[]).as_deref(), Some(""));
        assert_eq!(read_chunks(&[Some(b"--preset"), None]), None);
        let full = [b'a'; 4096];
        assert_eq!(read_chunks(&[Some(&full[..]); 16]).map(|t| t.len()), Some(64 * 1024));
        assert_eq!(read_chunks(&[Some(&full[..]); 17]), None);
    }

    #[test]
    fn a_slow_client_times_out() {
        let text = super::read_message(Duration::from_millis(50), |buf, left| {
            std::thread::sleep(left);
            buf[0] = b'x';
            Some(1)
        });
        assert_eq!(text, None);
    }

    #[test]
    fn private_tmp_folder_is_per_uid() {
        assert_eq!(super::private_tmp_path(1000), std::path::PathBuf::from("/tmp/tvc-1000"));
    }

    #[test]
    fn splits_forwarded_lines() {
        assert_eq!(super::split_args("--preset\nday\n\n"), ["--preset", "day"]);
        assert!(super::split_args("").is_empty());
    }
}
