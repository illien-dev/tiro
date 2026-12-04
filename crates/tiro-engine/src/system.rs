//! What the worker asks of the operating system to use the computer's resources well: its
//! priority while it works and while it waits, giving back memory it is not using, the state
//! of the session and of the memory, and the files it reads or writes in bulk. Every call is
//! a hint: one that fails leaves things as they were. Outside Windows most of them do nothing.

use std::fs::File;
use std::io::Read;
use std::path::Path;

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    pub type Handle = *mut c_void;

    pub const ABOVE_NORMAL_PRIORITY_CLASS: u32 = 0x8000;
    pub const NORMAL_PRIORITY_CLASS: u32 = 0x20;
    pub const PROCESS_SET_INFORMATION: u32 = 0x0200;
    pub const PROCESS_SET_QUOTA: u32 = 0x0100;
    pub const PROCESS_QUERY_LIMITED_INFORMATION: u32 = 0x1000;
    /// `PROCESS_INFORMATION_CLASS::ProcessMemoryPriority`.
    pub const PROCESS_MEMORY_PRIORITY: i32 = 0;
    pub const MEMORY_PRIORITY_LOW: u32 = 2;
    pub const MEMORY_PRIORITY_NORMAL: u32 = 5;
    /// `MEMORY_RESOURCE_NOTIFICATION_TYPE::LowMemoryResourceNotification`.
    pub const LOW_MEMORY: i32 = 0;
    /// `FILE_INFO_BY_HANDLE_CLASS::FileAllocationInfo`.
    pub const FILE_ALLOCATION_INFO: i32 = 5;
    pub const FILE_FLAG_SEQUENTIAL_SCAN: u32 = 0x0800_0000;
    /// `WTS_INFO_CLASS::WTSSessionInfoEx`.
    pub const WTS_SESSION_INFO_EX: i32 = 25;
    pub const WTS_CURRENT_SESSION: u32 = u32::MAX;
    /// `WTSINFOEX_LEVEL1_W::SessionFlags` of a locked session (Windows 8 and later).
    pub const WTS_SESSIONSTATE_LOCK: i32 = 0;
    pub const DEVICE_NOTIFY_CALLBACK: u32 = 2;
    pub const PBT_APMSUSPEND: u32 = 4;

    #[repr(C)]
    pub struct MemoryPriority {
        pub priority: u32,
    }

    /// `WTSINFOEXW` with its level-1 member, as far as `SessionFlags`. The member holds
    /// 64-bit counters further on, so it starts 8 bytes in.
    #[repr(C)]
    pub struct SessionInfoEx {
        pub level: u32,
        pub _align: u32,
        pub session_id: u32,
        pub session_state: i32,
        pub session_flags: i32,
    }

    pub type SuspendCallback = unsafe extern "system" fn(*mut c_void, u32, *mut c_void) -> u32;

    #[repr(C)]
    pub struct NotifySubscribe {
        pub callback: SuspendCallback,
        pub context: *mut c_void,
    }

    #[link(name = "kernel32")]
    extern "system" {
        pub fn GetCurrentProcess() -> Handle;
        pub fn OpenProcess(access: u32, inherit: i32, pid: u32) -> Handle;
        pub fn CloseHandle(handle: Handle) -> i32;
        pub fn SetPriorityClass(process: Handle, class: u32) -> i32;
        pub fn GetPriorityClass(process: Handle) -> u32;
        pub fn SetProcessInformation(process: Handle, class: i32, info: *const c_void, size: u32) -> i32;
        pub fn K32EmptyWorkingSet(process: Handle) -> i32;
        pub fn CreateMemoryResourceNotification(kind: i32) -> Handle;
        pub fn QueryMemoryResourceNotification(handle: Handle, state: *mut i32) -> i32;
        pub fn SetFileInformationByHandle(file: Handle, class: i32, info: *const c_void, size: u32) -> i32;
    }

    #[link(name = "wtsapi32")]
    extern "system" {
        pub fn WTSQuerySessionInformationW(
            server: Handle,
            session: u32,
            class: i32,
            buffer: *mut *mut c_void,
            bytes: *mut u32,
        ) -> i32;
        pub fn WTSFreeMemory(memory: *mut c_void);
    }

    #[link(name = "powrprof")]
    extern "system" {
        pub fn PowerRegisterSuspendResumeNotification(
            flags: u32,
            recipient: *const c_void,
            registration: *mut *mut c_void,
        ) -> u32;
    }

    /// `f` on the process `pid` opened with `access`, or on this one for `None`.
    pub fn with_process<T>(pid: Option<u32>, access: u32, f: impl FnOnce(Handle) -> T) -> Option<T> {
        // SAFETY: a pseudo-handle, or a handle this function opens and closes.
        unsafe {
            match pid {
                None => Some(f(GetCurrentProcess())),
                Some(pid) => {
                    let handle = OpenProcess(access, 0, pid);
                    if handle.is_null() {
                        return None;
                    }
                    let out = f(handle);
                    CloseHandle(handle);
                    Some(out)
                }
            }
        }
    }
}

/// Puts this process (`pid` `None`) or a child above the programs of normal priority, or back
/// among them. False when the system refused it.
pub fn set_above(pid: Option<u32>, above: bool) -> bool {
    #[cfg(windows)]
    {
        use win::*;
        let class = if above { ABOVE_NORMAL_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS };
        let access = PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: a live handle with PROCESS_SET_INFORMATION and a documented class.
        with_process(pid, access, |process| unsafe { SetPriorityClass(process, class) != 0 }).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, above);
        false
    }
}

/// Makes the memory of this process (`pid` `None`) or of a child among the first the system
/// takes back when another program needs room (`low`), or as any other program's. False when
/// the system refused it.
pub fn set_memory_low(pid: Option<u32>, low: bool) -> bool {
    #[cfg(windows)]
    {
        use win::*;
        let info = MemoryPriority {
            priority: if low { MEMORY_PRIORITY_LOW } else { MEMORY_PRIORITY_NORMAL },
        };
        let access = PROCESS_SET_INFORMATION | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: a live handle with PROCESS_SET_INFORMATION, a documented class and a struct
        // of the size the call expects.
        with_process(pid, access, |process| unsafe {
            SetProcessInformation(
                process,
                PROCESS_MEMORY_PRIORITY,
                &info as *const MemoryPriority as *const _,
                std::mem::size_of::<MemoryPriority>() as u32,
            ) != 0
        })
        .unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = (pid, low);
        false
    }
}

/// Whether this process runs above the programs of normal priority (for the tests).
pub fn above_now() -> bool {
    #[cfg(windows)]
    {
        // SAFETY: the pseudo-handle of this process.
        unsafe { win::GetPriorityClass(win::GetCurrentProcess()) == win::ABOVE_NORMAL_PRIORITY_CLASS }
    }
    #[cfg(not(windows))]
    false
}

/// Gives back the pages of this process (`None`) or of a child that nothing touches now: the
/// system keeps them in its cache, so the next use takes them back without reading the disk,
/// unless another program needed the room meanwhile. True when the system did it.
pub fn trim(pid: Option<u32>) -> bool {
    #[cfg(windows)]
    {
        use win::*;
        let access = PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION;
        // SAFETY: a live handle with PROCESS_SET_QUOTA.
        with_process(pid, access, |process| unsafe { K32EmptyWorkingSet(process) != 0 }).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = pid;
        false
    }
}

/// Whether the system says its memory is low: other programs would page to disk.
pub fn memory_low() -> bool {
    #[cfg(windows)]
    {
        use std::sync::OnceLock;
        static NOTE: OnceLock<usize> = OnceLock::new();
        // SAFETY: the system's own notification object, kept open for the process.
        let note = *NOTE.get_or_init(|| unsafe { win::CreateMemoryResourceNotification(win::LOW_MEMORY) as usize });
        if note == 0 {
            return false;
        }
        let mut low = 0;
        // SAFETY: a live notification handle and an out-pointer to a local.
        unsafe { win::QueryMemoryResourceNotification(note as _, &mut low) != 0 && low != 0 }
    }
    #[cfg(not(windows))]
    false
}

/// Whether the session the worker runs in is locked: nobody dictates until it is unlocked.
pub fn session_locked() -> bool {
    #[cfg(windows)]
    {
        session().is_some_and(|(_, flags)| flags == win::WTS_SESSIONSTATE_LOCK)
    }
    #[cfg(not(windows))]
    false
}

/// The id of this process's session and its lock flags, as the system tells them.
#[cfg(windows)]
fn session() -> Option<(u32, i32)> {
    use win::*;
    let mut buffer = std::ptr::null_mut();
    let mut bytes = 0u32;
    // SAFETY: the local server's current session, the documented class; the buffer the call
    // gives is read within its size and freed by the call that goes with it.
    unsafe {
        if WTSQuerySessionInformationW(std::ptr::null_mut(), WTS_CURRENT_SESSION, WTS_SESSION_INFO_EX, &mut buffer, &mut bytes) == 0
            || buffer.is_null()
        {
            return None;
        }
        let info = buffer as *const SessionInfoEx;
        let read = (bytes as usize >= std::mem::size_of::<SessionInfoEx>() && (*info).level == 1)
            .then(|| ((*info).session_id, (*info).session_flags));
        WTSFreeMemory(buffer);
        read
    }
}

/// Calls `f` (on a thread of the system) when the computer is about to sleep. False when the
/// system did not take the request. Once per process.
pub fn on_suspend(f: fn()) -> bool {
    #[cfg(windows)]
    {
        use std::sync::OnceLock;
        use win::*;
        static CALL: OnceLock<fn()> = OnceLock::new();
        if CALL.set(f).is_err() {
            return false;
        }
        unsafe extern "system" fn callback(_: *mut std::ffi::c_void, kind: u32, _: *mut std::ffi::c_void) -> u32 {
            if kind == PBT_APMSUSPEND {
                if let Some(f) = CALL.get() {
                    f();
                }
            }
            0
        }
        // The subscription lives as long as the process, as the system expects of it.
        let params: &'static NotifySubscribe = Box::leak(Box::new(NotifySubscribe {
            callback,
            context: std::ptr::null_mut(),
        }));
        let mut registration = std::ptr::null_mut();
        // SAFETY: a callback subscription whose parameters live for the process.
        unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                params as *const NotifySubscribe as *const _,
                &mut registration,
            ) == 0
        }
    }
    #[cfg(not(windows))]
    {
        let _ = f;
        false
    }
}

/// Reads `path` from start to end and throws the bytes away, so that the system holds the
/// file in its cache: a process that maps it next finds its pages in memory instead of
/// waiting for the disk a few kilobytes at a time. Large sequential reads are what a disk
/// does fastest. Returns the bytes read.
pub fn prefetch(path: &Path) -> u64 {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(win::FILE_FLAG_SEQUENTIAL_SCAN);
    }
    let Ok(mut file) = options.open(path) else {
        return 0;
    };
    let mut buffer = vec![0u8; 4 << 20];
    let mut read = 0u64;
    loop {
        match file.read(&mut buffer) {
            Ok(0) | Err(_) => return read,
            Ok(n) => read += n as u64,
        }
    }
}

/// Reserves `size` bytes on the disk for `file` without changing its length: the file system
/// can then lay it out in one piece as it grows, instead of finding room for it a megabyte at
/// a time. True when it did.
pub fn reserve(file: &File, size: u64) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        let size = i64::try_from(size).unwrap_or(i64::MAX);
        // SAFETY: a live file handle and FILE_ALLOCATION_INFO, one 64-bit size.
        unsafe {
            win::SetFileInformationByHandle(
                file.as_raw_handle() as _,
                win::FILE_ALLOCATION_INFO,
                &size as *const i64 as *const _,
                8,
            ) != 0
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (file, size);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_prefetch_reads_the_whole_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("model.bin");
        std::fs::write(&path, vec![7u8; 9 << 20]).unwrap();
        assert_eq!(prefetch(&path), 9 << 20);
        assert_eq!(prefetch(&dir.path().join("missing")), 0);
    }

    #[cfg(windows)]
    #[test]
    fn the_priority_and_the_memory_follow_the_work() {
        assert!(set_above(None, true));
        assert!(above_now());
        assert!(set_memory_low(None, true));
        assert!(set_above(None, false));
        assert!(!above_now());
        assert!(set_memory_low(None, false));
        assert!(trim(None));
        // A process that is not there is refused, not a crash.
        assert!(!set_above(Some(u32::MAX - 3), true));
    }

    #[cfg(windows)]
    #[test]
    fn room_is_reserved_without_changing_the_length() {
        use std::os::windows::io::AsRawHandle;
        #[repr(C)]
        #[derive(Default)]
        struct Standard {
            allocation: i64,
            end: i64,
            links: u32,
            delete_pending: u8,
            directory: u8,
        }
        extern "system" {
            fn GetFileInformationByHandleEx(file: *mut std::ffi::c_void, class: i32, info: *mut Standard, size: u32) -> i32;
        }
        let dir = tempfile::tempdir().unwrap();
        let file = std::fs::OpenOptions::new().write(true).create(true).truncate(true).open(dir.path().join("part")).unwrap();
        assert!(reserve(&file, 64 << 20));
        let mut info = Standard::default();
        // SAFETY: a live handle and FILE_STANDARD_INFO (class 1) of its size.
        let ok = unsafe { GetFileInformationByHandleEx(file.as_raw_handle() as _, 1, &mut info, std::mem::size_of::<Standard>() as u32) };
        assert_ne!(ok, 0);
        assert_eq!(info.end, 0);
        assert!(info.allocation >= 64 << 20, "{}", info.allocation);
    }

    #[cfg(windows)]
    #[test]
    fn the_system_tells_the_session_the_memory_and_the_sleep() {
        extern "system" {
            fn ProcessIdToSessionId(pid: u32, session: *mut u32) -> i32;
        }
        let mut mine = 0;
        // SAFETY: this process's id and an out-pointer to a local.
        assert_ne!(unsafe { ProcessIdToSessionId(std::process::id(), &mut mine) }, 0);
        // The fields are read where they are: the id is this session's, and it is unlocked
        // (`WTS_SESSIONSTATE_UNLOCK`), as the desktop the tests run on.
        assert_eq!(session(), Some((mine, 1)));
        assert!(!session_locked());
        assert!(!memory_low());
        fn nothing() {}
        assert!(on_suspend(nothing));
        // Once per process.
        assert!(!on_suspend(nothing));
    }
}
