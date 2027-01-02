// SPDX-FileCopyrightText: 2026-2027 Axolotl Team
// SPDX-License-Identifier: GPL-3.0-only

use std::io;
use std::mem::align_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::process::{Child, Command};

use windows_sys::Win32::Foundation::{HWND, INVALID_HANDLE_VALUE, LPARAM};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, TH32CS_SNAPTHREAD, THREADENTRY32, Thread32First, Thread32Next,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_BASIC_ACCOUNTING_INFORMATION, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicAccountingInformation, JobObjectBasicProcessIdList,
    JobObjectExtendedLimitInformation, QueryInformationJobObject, SetInformationJobObject,
    TerminateJobObject,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, GetProcessIdOfThread, OpenThread, ResumeThread,
    THREAD_QUERY_LIMITED_INFORMATION, THREAD_SUSPEND_RESUME,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    PostMessageW, WM_CLOSE,
};

#[derive(Debug, Clone)]
pub struct WindowToken {
    id: usize,
    pid: u32,
}

impl WindowToken {
    pub fn pid(&self) -> u32 {
        self.pid
    }
}

#[derive(Debug, Clone)]
pub struct WindowDescription {
    pub token: WindowToken,
    pub class_name: String,
    pub title: String,
}

struct Enumeration<'a> {
    pids: &'a [u32],
    windows: Vec<WindowDescription>,
}

#[allow(
    unsafe_code,
    reason = "EnumWindows invokes the synchronous callback only while its stack context remains live."
)]
pub fn visible_windows(pids: &[u32]) -> io::Result<Vec<WindowDescription>> {
    let mut enumeration = Enumeration {
        pids,
        windows: Vec::new(),
    };
    if unsafe {
        EnumWindows(
            Some(collect),
            std::ptr::from_mut(&mut enumeration) as LPARAM,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(enumeration.windows)
}

#[allow(
    unsafe_code,
    reason = "The callback context is the exclusive live Enumeration passed synchronously by visible_windows."
)]
extern "system" fn collect(window: HWND, parameter: LPARAM) -> i32 {
    let context = parameter as *mut Enumeration<'_>;
    if context.is_null() || !(context as usize).is_multiple_of(align_of::<Enumeration<'_>>()) {
        return 0;
    }
    let enumeration = unsafe { &mut *context };
    if let Some(window) = describe(window, enumeration.pids) {
        enumeration.windows.push(window);
    }
    1
}

#[allow(
    unsafe_code,
    reason = "Win32 writes bounded UTF-16 strings and a PID into live stack buffers for this enumerated window."
)]
fn describe(window: HWND, pids: &[u32]) -> Option<WindowDescription> {
    let mut pid = 0;
    let mut class = [0u16; 128];
    let mut title = [0u16; 512];
    let (class_length, title_length) = unsafe {
        GetWindowThreadProcessId(window, &mut pid);
        if !pids.contains(&pid) || IsWindowVisible(window) == 0 {
            return None;
        }
        (
            GetClassNameW(window, class.as_mut_ptr(), class.len() as i32),
            GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32),
        )
    };
    Some(WindowDescription {
        token: WindowToken {
            id: window as usize,
            pid,
        },
        class_name: String::from_utf16_lossy(class.get(..class_length.max(0) as usize)?),
        title: String::from_utf16_lossy(title.get(..title_length.max(0) as usize)?),
    })
}

#[allow(
    unsafe_code,
    reason = "WM_CLOSE is posted only after rechecking the window still belongs to the recorded process."
)]
pub fn request_close(token: &WindowToken) -> io::Result<()> {
    let handle = token.id as HWND;
    let mut owner = 0;
    unsafe {
        GetWindowThreadProcessId(handle, &mut owner);
    }
    if owner != token.pid {
        return Err(io::Error::other("game window owner changed"));
    }
    if unsafe { PostMessageW(handle, WM_CLOSE, 0, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn hide_console(command: &mut Command) {
    command.creation_flags(CREATE_NO_WINDOW);
}

pub fn isolate_suspended(command: &mut Command) {
    command.creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW);
}

#[allow(
    unsafe_code,
    reason = "The live child is suspended until its primary thread is verified to belong to it and resumed."
)]
pub fn resume_primary_thread(process: u32) -> io::Result<()> {
    let entry_size = checked_u32(
        size_of::<THREADENTRY32>(),
        io::ErrorKind::InvalidInput,
        "Win32 structure exceeds u32",
    )?;
    let mut entry = THREADENTRY32 {
        dwSize: entry_size,
        ..Default::default()
    };
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let snapshot = OwnedHandle::from_raw_handle(snapshot);
        let mut available = Thread32First(snapshot.as_raw_handle(), &mut entry);
        while available != 0 && entry.th32OwnerProcessID != process {
            entry.dwSize = entry_size;
            available = Thread32Next(snapshot.as_raw_handle(), &mut entry);
        }
        if available == 0 {
            return Err(io::Error::last_os_error());
        }
        let thread = OpenThread(
            THREAD_SUSPEND_RESUME | THREAD_QUERY_LIMITED_INFORMATION,
            0,
            entry.th32ThreadID,
        );
        if thread.is_null() {
            return Err(io::Error::last_os_error());
        }
        let thread = OwnedHandle::from_raw_handle(thread);
        if GetProcessIdOfThread(thread.as_raw_handle()) != process {
            return Err(io::Error::other("the suspended processor thread changed"));
        }
        if ResumeThread(thread.as_raw_handle()) == u32::MAX {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

pub struct JobObject {
    handle: OwnedHandle,
}

impl JobObject {
    #[allow(
        unsafe_code,
        reason = "A fresh unnamed job with null attributes is private and non-inheritable."
    )]
    pub fn kill_on_close() -> io::Result<Self> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        let limits_size = checked_u32(
            size_of_val(&limits),
            io::ErrorKind::InvalidInput,
            "Win32 structure exceeds u32",
        )?;
        let (job, set) = unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(job);
            let set = SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                std::ptr::from_ref(&limits).cast(),
                limits_size,
            );
            (job, set)
        };
        if set == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { handle: job })
    }

    #[allow(
        unsafe_code,
        reason = "The unnamed job has a unique non-inheritable owned handle and deliberately permits assigned processes to outlive the launcher."
    )]
    pub fn detached() -> io::Result<Self> {
        let job = unsafe { CreateJobObjectW(std::ptr::null(), std::ptr::null()) };
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            handle: unsafe { OwnedHandle::from_raw_handle(job) },
        })
    }

    #[allow(
        unsafe_code,
        reason = "Both handles remain live while the child is assigned to the private job."
    )]
    pub fn assign(&self, child: &Child) -> io::Result<()> {
        if unsafe { AssignProcessToJobObject(self.handle.as_raw_handle(), child.as_raw_handle()) }
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[allow(
        unsafe_code,
        reason = "Terminates only the private job this object owns."
    )]
    pub fn terminate(&self) -> io::Result<()> {
        if unsafe { TerminateJobObject(self.handle.as_raw_handle(), 1) } == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[allow(
        unsafe_code,
        reason = "The accounting query writes into a correctly sized live buffer."
    )]
    pub fn active_processes(&self) -> io::Result<u32> {
        let mut stats = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
        let stats_size = checked_u32(
            size_of_val(&stats),
            io::ErrorKind::InvalidInput,
            "Win32 structure exceeds u32",
        )?;
        let queried = unsafe {
            QueryInformationJobObject(
                self.handle.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                std::ptr::from_mut(&mut stats).cast(),
                stats_size,
                std::ptr::null_mut(),
            )
        };
        if queried == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(stats.ActiveProcesses)
    }

    pub fn process_ids(&self) -> io::Result<Vec<u32>> {
        process_ids(&self.handle)
    }
}

#[allow(
    unsafe_code,
    reason = "The aligned bounded buffer holds the job PID header and its usize process IDs."
)]
fn process_ids(handle: &OwnedHandle) -> io::Result<Vec<u32>> {
    let mut capacity: usize = 64;
    loop {
        let mut buffer = vec![0usize; buffer_slots(capacity)?];
        let bytes = byte_len(buffer.len())?;
        let success = unsafe {
            QueryInformationJobObject(
                handle.as_raw_handle(),
                JobObjectBasicProcessIdList,
                buffer.as_mut_ptr().cast(),
                bytes,
                std::ptr::null_mut(),
            )
        };
        match process_query(success, &buffer, capacity)? {
            Some(ids) => return Ok(ids),
            None => capacity = grow_capacity(capacity)?,
        }
    }
}

fn process_query(success: i32, buffer: &[usize], capacity: usize) -> io::Result<Option<Vec<u32>>> {
    if success == 0 {
        return retry_process_query(capacity);
    }
    let count = buffer[0] >> 32;
    buffer
        .iter()
        .skip(1)
        .take(count.min(capacity))
        .map(|pid| process_id(*pid))
        .collect::<io::Result<Vec<u32>>>()
        .map(Some)
}

fn buffer_slots(capacity: usize) -> io::Result<usize> {
    capacity
        .checked_add(1)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "job buffer overflow"))
}

fn checked_u32(value: usize, kind: io::ErrorKind, message: &'static str) -> io::Result<u32> {
    u32::try_from(value).map_err(|_| io::Error::new(kind, message))
}

fn byte_len(length: usize) -> io::Result<u32> {
    let bytes = length
        .checked_mul(size_of::<usize>())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "buffer length overflow"))?;
    checked_u32(bytes, io::ErrorKind::InvalidInput, "buffer exceeds u32")
}

fn process_id(value: usize) -> io::Result<u32> {
    checked_u32(
        value,
        io::ErrorKind::InvalidData,
        "job process id exceeds u32",
    )
}

fn retry_process_query(capacity: usize) -> io::Result<Option<Vec<u32>>> {
    let error = io::Error::last_os_error();
    if error.raw_os_error() != Some(234) || capacity >= 4096 {
        return Err(error);
    }
    Ok(None)
}

fn grow_capacity(capacity: usize) -> io::Result<usize> {
    capacity
        .checked_mul(2)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "job capacity overflow"))
}

#[cfg(test)]
#[path = "../../../tests/host/shell/src/windows.rs"]
mod tests;
