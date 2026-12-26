//! This read-only SQLite VFS routes the main file's page requests directly to
//! the evidence reader. No host path, temp copy, sidecar or extension is opened.
//!
//! The VFS is non-default and lives for the process (as required by SQLite).
//! Only the synchronous xOpen called by open() can consume the pending reader.
//! Each database then owns its reader through xClose. No borrowed Rust state
//! crosses the FFI boundary and concurrent opens use independent readers.
use super::stream::Reader;
use rusqlite::{ffi::*, Connection, OpenFlags};
use std::{
    cell::Cell,
    ffi::{c_char, c_int, c_void, CStr},
    panic::{catch_unwind, AssertUnwindSafe},
    ptr,
    sync::OnceLock,
};

thread_local! {
    static PENDING: Cell<Option<Reader>> = const { Cell::new(None) };
}

const NAME: &CStr = c"core_evidence_readonly";
const MAIN: &CStr = c"core-main.sqlite";

pub(super) fn open(reader: Reader) -> rusqlite::Result<Connection> {
    static REGISTERED: OnceLock<c_int> = OnceLock::new();
    let result = *REGISTERED.get_or_init(register);
    if result != SQLITE_OK {
        return Err(rusqlite::Error::SqliteFailure(Error::new(result), None));
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY
        | OpenFlags::SQLITE_OPEN_PRIVATE_CACHE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    // Each call is synchronous. Clear even when SQLite fails before xOpen.
    struct Reset;
    impl Drop for Reset {
        fn drop(&mut self) {
            PENDING.set(None);
        }
    }
    let _reset = Reset;
    PENDING.set(Some(reader));
    Connection::open_with_flags_and_vfs(MAIN.to_str().unwrap(), flags, NAME.to_str().unwrap())
}

fn register() -> c_int {
    // SAFETY: SQLite's C struct uses only integers, pointers, and nullable
    // callbacks. v1 has no shared memory or system-call overrides. No extension
    // loader or OS file methods are inherited from the host VFS.
    let vfs = Box::new(sqlite3_vfs {
        iVersion: 1,
        szOsFile: std::mem::size_of::<File>() as c_int,
        mxPathname: 256,
        zName: NAME.as_ptr(),
        xOpen: Some(xopen),
        xFullPathname: Some(full_path),
        xAccess: Some(absent),
        xDelete: Some(deny_delete),
        xRandomness: Some(no_randomness),
        xSleep: Some(no_sleep),
        xCurrentTime: Some(current_time),
        ..unsafe { std::mem::zeroed() }
    });
    // SAFETY: SQLite keeps this pointer in its VFS registry. Register once,
    // without replacing the default, and keep the allocation alive.
    unsafe { sqlite3_vfs_register(Box::into_raw(vfs), 0) }
}

#[repr(C)]
struct File {
    base: sqlite3_file,
    reader: *mut Reader,
}

// SAFETY: SQLite supplies an allocation of szOsFile bytes, valid through
// xClose. Failed opens must leave pMethods NULL. No journal, re-open, or
// temporary file can obtain a reader.
unsafe extern "C" fn xopen(
    _: *mut sqlite3_vfs,
    path: *const c_char,
    file: *mut sqlite3_file,
    flags: c_int,
    actual: *mut c_int,
) -> c_int {
    (*file).pMethods = ptr::null();
    if path.is_null()
        || CStr::from_ptr(path) != MAIN
        || flags & SQLITE_OPEN_MAIN_DB == 0
        || flags & SQLITE_OPEN_READONLY == 0
        || flags & (SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE) != 0
    {
        return SQLITE_CANTOPEN;
    }
    let Ok(Some(reader)) = PENDING.try_with(Cell::take) else {
        return SQLITE_CANTOPEN;
    };
    file.cast::<File>().write(File {
        base: sqlite3_file { pMethods: &METHODS },
        reader: Box::into_raw(Box::new(reader)),
    });
    if !actual.is_null() {
        *actual = SQLITE_OPEN_READONLY;
    }
    SQLITE_OK
}

// SAFETY: callbacks below run only between successful xOpen and xClose on
// this SQLite handle. The reader was boxed exactly once by xOpen.
unsafe extern "C" fn close(file: *mut sqlite3_file) -> c_int {
    let reader = (*file.cast::<File>()).reader;
    (*file).pMethods = ptr::null();
    if catch_unwind(AssertUnwindSafe(|| drop(Box::from_raw(reader)))).is_ok() {
        SQLITE_OK
    } else {
        SQLITE_IOERR_CLOSE
    }
}

unsafe extern "C" fn length(file: *mut sqlite3_file, out: *mut i64) -> c_int {
    *out = (*(*file.cast::<File>()).reader).size as i64;
    SQLITE_OK
}

unsafe extern "C" fn read(
    file: *mut sqlite3_file,
    buf: *mut c_void,
    amount: c_int,
    offset: i64,
) -> c_int {
    if !(1..=1_048_576).contains(&amount) || offset < 0 || buf.is_null() {
        return SQLITE_IOERR_READ;
    }
    // SQLite requires a zero-filled remainder on short reads. Its buffer
    // begins uninitialized, so use raw writes until it has been filled.
    let n = amount as usize;
    ptr::write_bytes(buf, 0, n);
    catch_unwind(AssertUnwindSafe(|| {
        let reader = &*(*file.cast::<File>()).reader;
        let available = reader.size.saturating_sub(offset as u64).min(n as u64) as usize;
        if available > 0 {
            let Ok(block) = reader.range(offset as u64, available) else {
                return SQLITE_IOERR_READ;
            };
            ptr::copy_nonoverlapping(block.as_ptr(), buf.cast(), available);
        }
        if available == n {
            SQLITE_OK
        } else {
            SQLITE_IOERR_SHORT_READ
        }
    }))
    .unwrap_or(SQLITE_IOERR_READ)
}

unsafe extern "C" fn full_path(
    _: *mut sqlite3_vfs,
    name: *const c_char,
    n: c_int,
    out: *mut c_char,
) -> c_int {
    let size = MAIN.to_bytes_with_nul().len();
    if name.is_null() || CStr::from_ptr(name) != MAIN || n < size as c_int {
        return SQLITE_CANTOPEN;
    }
    ptr::copy(MAIN.as_ptr(), out, size);
    SQLITE_OK
}
unsafe extern "C" fn deny_delete(_: *mut sqlite3_vfs, _: *const c_char, _: c_int) -> c_int {
    SQLITE_READONLY
}
unsafe extern "C" fn absent(
    _: *mut sqlite3_vfs,
    _: *const c_char,
    _: c_int,
    out: *mut c_int,
) -> c_int {
    *out = 0;
    SQLITE_OK
}
unsafe extern "C" fn no_randomness(_: *mut sqlite3_vfs, _: c_int, _: *mut c_char) -> c_int {
    0
}
unsafe extern "C" fn no_sleep(_: *mut sqlite3_vfs, _: c_int) -> c_int {
    0
}
unsafe extern "C" fn current_time(_: *mut sqlite3_vfs, out: *mut f64) -> c_int {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    *out = 2440587.5 + now.as_secs_f64() / 86400.0;
    SQLITE_OK
}
unsafe extern "C" fn immutable(_: *mut sqlite3_file) -> c_int {
    SQLITE_IOCAP_IMMUTABLE
}
unsafe extern "C" fn sector(_: *mut sqlite3_file) -> c_int {
    4096
}
unsafe extern "C" fn noop(_: *mut sqlite3_file, _: c_int) -> c_int {
    SQLITE_OK
}
unsafe extern "C" fn control(_: *mut sqlite3_file, _: c_int, _: *mut c_void) -> c_int {
    SQLITE_NOTFOUND
}
unsafe extern "C" fn reserved(_: *mut sqlite3_file, out: *mut c_int) -> c_int {
    *out = 0;
    SQLITE_OK
}
unsafe extern "C" fn deny_write(_: *mut sqlite3_file, _: *const c_void, _: c_int, _: i64) -> c_int {
    SQLITE_READONLY
}
unsafe extern "C" fn deny_truncate(_: *mut sqlite3_file, _: i64) -> c_int {
    SQLITE_READONLY
}

static METHODS: sqlite3_io_methods = sqlite3_io_methods {
    iVersion: 1,
    xClose: Some(close),
    xRead: Some(read),
    xFileSize: Some(length),
    xDeviceCharacteristics: Some(immutable),
    xWrite: Some(deny_write),
    xTruncate: Some(deny_truncate),
    xSync: Some(noop),
    xLock: Some(noop),
    xUnlock: Some(noop),
    xFileControl: Some(control),
    xCheckReservedLock: Some(reserved),
    xSectorSize: Some(sector),
    xShmMap: None,
    xShmLock: None,
    xShmBarrier: None,
    xShmUnmap: None,
    xFetch: None,
    xUnfetch: None,
};
