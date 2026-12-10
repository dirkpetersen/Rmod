//! (new) omnilua host hooks: file, process and env access for the Lua VMs.
//! Without them loadfile/require/io.open/io.popen/os.execute/os.getenv fail.
//! Modeled on omnilua-cli 0.7.6 src/main.rs.

use omnilua::{HostHooks, Lua, LuaError, LuaFileHandle, OsExecuteReason, OsExecuteResult};
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::process::{Child, ChildStdin, Command, Stdio};

/// A Lua VM with host hooks (`Lua::new()` has none).
pub fn new_lua() -> Lua {
    let hooks = HostHooks::new()
        .file_loader(file_loader)
        .file_open(file_open)
        .stdout(|b| io::stdout().lock().write_all(b))
        .stderr(|b| io::stderr().lock().write_all(b))
        .stdin(|buf| io::stdin().lock().read(buf))
        .env(|n| std::env::var_os(OsStr::from_bytes(n)).map(|v| v.into_vec()))
        .unix_time(|| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0))
        .temp_name(temp_name)
        .popen(popen)
        .file_remove(|f| {
            let p = path(f);
            if std::fs::symlink_metadata(p)?.is_dir() { std::fs::remove_dir(p) } else { std::fs::remove_file(p) }
        })
        .file_rename(|a, b| std::fs::rename(path(a), path(b)))
        .os_execute(os_execute);
    // LuaRuntime, not Lua::with_hooks: os.date/os.time use local time only with
    // local_offset_hook, and HostHooks has no setter for it.
    let mut rt = omnilua::LuaRuntime::with_hooks(hooks).expect("Lua runtime should initialize");
    rt.state_mut().global_mut().local_offset_hook = Some(crate::tools::ctime::local_offset);
    rt.into_lua()
}

fn path(b: &[u8]) -> &std::path::Path {
    std::path::Path::new(OsStr::from_bytes(b))
}

fn rt_err(e: impl std::fmt::Display) -> LuaError {
    LuaError::runtime(format_args!("{e}"))
}

/// loadfile/dofile/require: read the file, blank a first `#` line (C loadfile does that; omnilua's require does not).
fn file_loader(f: &[u8]) -> Result<Vec<u8>, LuaError> {
    crate::utils::read_lua_file(&crate::tools::bytes::decode(f)).map_err(rt_err)
}

/// Lua 5.4 os.tmpname uses mkstemp: the file exists afterwards.
pub fn temp_name() -> Result<Vec<u8>, LuaError> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    loop {
        let p = std::env::temp_dir().join(format!("lua_{}_{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        match OpenOptions::new().write(true).create_new(true).open(&p) {
            Ok(_) => return Ok(p.into_os_string().into_vec()),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(rt_err(e)),
        }
    }
}

fn sh(cmd: &[u8]) -> Command {
    let mut c = Command::new("/bin/sh");
    c.arg("-c").arg(OsStr::from_bytes(cmd));
    c
}

fn os_execute(cmd: &[u8]) -> Result<OsExecuteResult, LuaError> {
    use std::os::unix::process::ExitStatusExt;
    let s = sh(cmd).status().map_err(rt_err)?;
    Ok(match (s.code(), s.signal()) {
        (Some(code), _) => OsExecuteResult { success: s.success(), reason: OsExecuteReason::Exit, code },
        (None, Some(sig)) => OsExecuteResult { success: false, reason: OsExecuteReason::Signal, code: sig },
        _ => OsExecuteResult { success: false, reason: OsExecuteReason::Exit, code: -1 },
    })
}

/// A Lua file handle: read-only files and `io.popen(cmd, "r")` are read whole
/// into memory; write modes use the file unbuffered; `io.popen(cmd, "w")` writes the child's stdin.
enum Handle {
    Mem(Cursor<Vec<u8>>),
    File(File, Option<u8>),
    Pipe(Option<ChildStdin>, Child),
}

fn file_open(f: &[u8], mode: &[u8]) -> io::Result<Box<dyn LuaFileHandle>> {
    let m: Vec<u8> = mode.iter().copied().filter(|c| *c != b'b').collect();
    let h = match m.as_slice() {
        b"r" => Handle::Mem(Cursor::new(std::fs::read(path(f))?)),
        b"w" => Handle::File(File::create(path(f))?, None),
        b"a" => Handle::File(OpenOptions::new().append(true).create(true).open(path(f))?, None),
        b"r+" => Handle::File(OpenOptions::new().read(true).write(true).open(path(f))?, None),
        b"w+" => Handle::File(OpenOptions::new().read(true).write(true).create(true).truncate(true).open(path(f))?, None),
        b"a+" => Handle::File(OpenOptions::new().read(true).append(true).create(true).open(path(f))?, None),
        _ => return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid mode")),
    };
    Ok(Box::new(h))
}

fn popen(cmd: &[u8], mode: &[u8]) -> Result<Box<dyn LuaFileHandle>, LuaError> {
    let h = if mode.starts_with(b"w") {
        let mut child = sh(cmd).stdin(Stdio::piped()).spawn().map_err(rt_err)?;
        Handle::Pipe(child.stdin.take(), child)
    } else {
        let out = sh(cmd).stdin(Stdio::inherit()).stderr(Stdio::inherit()).output().map_err(rt_err)?;
        Handle::Mem(Cursor::new(out.stdout))
    };
    Ok(Box::new(h))
}

fn unsupported() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "not supported on this handle")
}

impl LuaFileHandle for Handle {
    fn read_byte(&mut self) -> i32 {
        let mut b = [0u8; 1];
        match self {
            Handle::Mem(c) => if c.read(&mut b).unwrap_or(0) == 1 { b[0] as i32 } else { -1 },
            Handle::File(f, unread) => match unread.take() {
                Some(u) => u as i32,
                None => if f.read(&mut b).unwrap_or(0) == 1 { b[0] as i32 } else { -1 },
            },
            Handle::Pipe(..) => -1,
        }
    }

    fn unread_byte(&mut self, byte: i32) {
        match self {
            Handle::Mem(c) => { if byte >= 0 { c.set_position(c.position().saturating_sub(1)) } }
            Handle::File(_, u) => *u = u8::try_from(byte).ok(),
            Handle::Pipe(..) => {}
        }
    }

    fn write_bytes(&mut self, data: &[u8]) -> io::Result<usize> {
        match self {
            Handle::File(f, _) => f.write(data),
            Handle::Pipe(Some(w), _) => w.write(data),
            _ => Err(io::Error::from_raw_os_error(9)), // EBADF, as C stdio on a read-only stream
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }

    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        match self {
            Handle::Mem(c) => c.seek(pos),
            Handle::File(f, u) => {
                let back = u.take().is_some() as i64;
                if let SeekFrom::Current(n) = pos { f.seek(SeekFrom::Current(n - back)) } else { f.seek(pos) }
            }
            Handle::Pipe(..) => Err(unsupported()),
        }
    }

    fn tell(&mut self) -> io::Result<u64> {
        self.seek(SeekFrom::Current(0))
    }

    fn clear_error(&mut self) {}

    fn has_error(&self) -> bool {
        false
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if let Handle::Pipe(w, child) = self {
            drop(w.take()); // child sees EOF
            let _ = child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_and_os_hooks() {
        let lua = new_lua();
        let d = std::env::temp_dir().join(format!("rmod_host_{}", std::process::id()));
        let d = d.display();
        let r: i64 = lua
            .load(format!(
                r#"local f = assert(io.open("{d}", "w")); f:write("a\nb\n"); f:close()
                local n = 0; for l in io.lines("{d}") do n = n + 1 end
                local t = os.tmpname(); assert(os.rename("{d}", t)); assert(os.remove(t))
                assert(os.execute("exit 0")); assert(os.getenv("PATH"))
                return n"#
            ))
            .eval()
            .unwrap();
        assert_eq!(r, 2);
    }
}
