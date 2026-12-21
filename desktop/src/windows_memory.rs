//! Read-only access to osu!stable's memory for the live dashboard. The pattern
//! scan and every pointer chain are in `src/live.rt`; this file only finds the
//! process and copies bytes out of it.

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, STILL_ACTIVE};
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, PAGE_EXECUTE_WRITECOPY, PAGE_GUARD,
    PAGE_NOACCESS, VirtualQueryEx,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ, QueryFullProcessImageNameW,
};

use crate::live::Memory;

/// The process ID of the running osu!stable client, if any.
pub fn find_osu() -> Option<u32> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return None;
    }
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut found = None;
    if unsafe { Process32FirstW(snapshot, &mut entry) } != 0 {
        loop {
            let length = entry.szExeFile.iter().position(|unit| *unit == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..length]).eq_ignore_ascii_case("osu!.exe") {
                found = Some(entry.th32ProcessID);
                break;
            }
            if unsafe { Process32NextW(snapshot, &mut entry) } == 0 {
                break;
            }
        }
    }
    unsafe { CloseHandle(snapshot) };
    found
}

pub struct Process {
    handle: HANDLE,
}

impl Drop for Process {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.handle) };
    }
}

impl Process {
    /// Opens a process with read and query rights only.
    pub fn open(id: u32) -> Option<Self> {
        let handle = unsafe { OpenProcess(PROCESS_VM_READ | PROCESS_QUERY_LIMITED_INFORMATION, 0, id) };
        (!handle.is_null()).then_some(Self { handle })
    }

    /// The full path of the process's executable.
    pub fn executable(&self) -> Option<std::path::PathBuf> {
        let mut buffer = [0_u16; 1024];
        let mut length = buffer.len() as u32;
        let ok = unsafe { QueryFullProcessImageNameW(self.handle, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut length) };
        (ok != 0).then(|| std::path::PathBuf::from(String::from_utf16_lossy(&buffer[..length as usize])))
    }

    pub fn running(&self) -> bool {
        let mut code = 0_u32;
        let ok = unsafe { GetExitCodeProcess(self.handle, &mut code) };
        ok != 0 && code == STILL_ACTIVE as u32
    }
}

impl Memory for Process {
    fn regions(&mut self, code_only: bool) -> Vec<(u32, u32)> {
        let mut regions = Vec::new();
        let mut address = 0x10000_usize;
        // osu!stable is a 32-bit process, so its memory is below 4 GiB.
        while address < 0xFFFF_0000 {
            let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
            let size = unsafe { VirtualQueryEx(self.handle, address as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) };
            if size == 0 || info.RegionSize == 0 {
                break;
            }
            let protect = info.Protect;
            let readable = info.State == MEM_COMMIT && protect & (PAGE_NOACCESS | PAGE_GUARD) == 0 && protect != PAGE_EXECUTE;
            let code = protect & (PAGE_EXECUTE_READ | PAGE_EXECUTE_READWRITE | PAGE_EXECUTE_WRITECOPY) != 0;
            if readable && (!code_only || code) && info.RegionSize <= u32::MAX as usize {
                regions.push((info.BaseAddress as usize as u32, info.RegionSize as u32));
            }
            address = info.BaseAddress as usize + info.RegionSize;
        }
        regions
    }

    fn read(&mut self, address: u32, buffer: &mut [u8]) -> bool {
        let mut copied = 0_usize;
        let ok = unsafe {
            ReadProcessMemory(self.handle, address as usize as *const _, buffer.as_mut_ptr() as *mut _, buffer.len(), &mut copied)
        };
        ok != 0 && copied == buffer.len()
    }
}
