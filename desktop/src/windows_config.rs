//! Windows process and file operations for the queued stable offset change.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU64, Ordering};

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_NO_MORE_FILES, HANDLE, INVALID_HANDLE_VALUE, WAIT_ABANDONED, WAIT_OBJECT_0, WAIT_TIMEOUT};
use windows_sys::Win32::Storage::FileSystem::ReplaceFileW;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};

use crate::auto_apply::WriteResult;

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        // The constructors check validity before wrapping a handle.
        unsafe { CloseHandle(self.0) };
    }
}

pub fn osu_running() -> io::Result<bool> {
    let raw = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if raw == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    let snapshot = Handle(raw);
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    if unsafe { Process32FirstW(snapshot.0, &mut entry) } == 0 {
        return Err(io::Error::last_os_error());
    }
    loop {
        let len = entry.szExeFile.iter().position(|value| *value == 0).unwrap_or(entry.szExeFile.len());
        let name = String::from_utf16_lossy(&entry.szExeFile[..len]).to_ascii_lowercase();
        if matches!(name.as_str(), "osu!.exe" | "osu.exe" | "osu.desktop.exe" | "osulazer.exe") {
            return Ok(true);
        }
        if unsafe { Process32NextW(snapshot.0, &mut entry) } == 0 {
            let error = io::Error::last_os_error();
            return if error.raw_os_error() == Some(ERROR_NO_MORE_FILES as i32) { Ok(false) } else { Err(error) };
        }
    }
}

struct WriteLock(Handle);

impl Drop for WriteLock {
    fn drop(&mut self) {
        unsafe { ReleaseMutex(self.0.0) };
    }
}

fn write_lock() -> io::Result<Option<WriteLock>> {
    let name: Vec<u16> = "Local\\OsuTimingUniversalOffset".encode_utf16().chain([0]).collect();
    let raw = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
    if raw.is_null() {
        return Err(io::Error::last_os_error());
    }
    let handle = Handle(raw);
    match unsafe { WaitForSingleObject(handle.0, 0) } {
        WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Some(WriteLock(handle))),
        WAIT_TIMEOUT => Ok(None),
        _ => Err(io::Error::last_os_error()),
    }
}

pub fn replace(path: &Path, before: &[u8], after: &[u8]) -> Result<WriteResult, String> {
    replace_checked(path, before, after, osu_running).map_err(|error| format!("Could not write the osu!stable offset. {error}"))
}

pub(crate) fn replace_checked(path: &Path, before: &[u8], after: &[u8], running: impl Fn() -> io::Result<bool>) -> io::Result<WriteResult> {
    static SEQUENCE: AtomicU64 = AtomicU64::new(0);

    let Some(_lock) = write_lock()? else { return Ok(WriteResult::Retry) };
    if running()? {
        return Ok(WriteResult::Retry);
    }
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return Err(io::Error::other("The settings path is not a regular file."));
    }
    // Replace within the same directory so Windows can preserve the original ACL and attributes.
    let temporary = path.with_extension(format!("osu-timing-{}-{}.tmp", std::process::id(), SEQUENCE.fetch_add(1, Ordering::Relaxed)));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&temporary)?;
    let result = (|| {
        file.write_all(after)?;
        file.sync_all()?;
        drop(file);
        let current = crate::library::read_limited(path, 1024 * 1024).map_err(io::Error::other)?;
        if current != before || running()? {
            return Ok(WriteResult::Retry);
        }
        let destination: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let source: Vec<u16> = temporary.as_os_str().encode_wide().chain([0]).collect();
        if unsafe { ReplaceFileW(destination.as_ptr(), source.as_ptr(), null(), 0, null_mut(), null_mut()) } == 0 {
            return Err(io::Error::last_os_error());
        }
        if crate::library::read_limited(path, 1024 * 1024).map_err(io::Error::other)? != after {
            return Err(io::Error::other("Could not verify the saved settings."));
        }
        Ok(WriteResult::Written)
    })();
    if !matches!(result, Ok(WriteResult::Written)) {
        let _ = fs::remove_file(&temporary);
    }
    result
}
