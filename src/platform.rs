use anyhow::{Result, bail};
use std::{
    path::Path,
    process::{Child, Command, Stdio},
};

pub fn require_windows() -> Result<()> {
    if !cfg!(all(target_os = "windows", target_arch = "x86_64")) {
        bail!("Bu sürüm Windows 10/11 x64 içindir. Bu sistemde yalnızca arayüz incelenebilir.");
    }
    if std::env::var("PROCESSOR_ARCHITEW6432").is_ok_and(|v| v.eq_ignore_ascii_case("ARM64")) {
        bail!("Bu sürüm Windows ARM64 üzerinde desteklenmiyor.");
    }
    Ok(())
}

pub struct Instance {
    #[cfg(windows)]
    handle: windows_sys::Win32::Foundation::HANDLE,
    #[cfg(windows)]
    signal: windows_sys::Win32::Foundation::HANDLE,
    #[cfg(windows)]
    stopped: std::sync::Arc<std::sync::atomic::AtomicBool>,
    #[cfg(windows)]
    watcher: Option<std::thread::JoinHandle<()>>,
}

pub fn single_instance() -> Result<Option<Instance>, String> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError},
            System::Threading::{CreateEventW, CreateMutexW, SetEvent},
        };
        let name: Vec<u16> = "Local\\DiscordDPI-0.1\0".encode_utf16().collect();
        let signal_name: Vec<u16> = "Local\\DiscordDPI-Show\0".encode_utf16().collect();
        let signal = CreateEventW(std::ptr::null(), 0, 0, signal_name.as_ptr());
        if signal.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if handle.is_null() {
            CloseHandle(signal);
            return Err(std::io::Error::last_os_error().to_string());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            let title: Vec<u16> = "Discord DPI\0".encode_utf16().collect();
            let window = FindWindowW(std::ptr::null(), title.as_ptr());
            if !window.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(window, &mut pid);
                AllowSetForegroundWindow(pid);
                ShowWindowAsync(window, SW_RESTORE);
                SetForegroundWindow(window);
            }
            SetEvent(signal);
            CloseHandle(signal);
            CloseHandle(handle);
            return Ok(None);
        }
        Ok(Some(Instance {
            handle,
            signal,
            stopped: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            watcher: None,
        }))
    }
    #[cfg(not(windows))]
    Ok(Some(Instance {}))
}

impl Instance {
    pub fn watch(&mut self, wake: impl Fn() + Send + 'static) {
        #[cfg(windows)]
        {
            let signal = self.signal as usize;
            let stopped = self.stopped.clone();
            self.watcher = Some(std::thread::spawn(move || {
                use windows_sys::Win32::Foundation::WAIT_OBJECT_0;
                use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
                loop {
                    // The event stays alive until Drop joins this thread.
                    let result = unsafe { WaitForSingleObject(signal as _, INFINITE) };
                    if stopped.load(std::sync::atomic::Ordering::Acquire) || result != WAIT_OBJECT_0
                    {
                        break;
                    }
                    wake();
                }
            }));
        }
        #[cfg(not(windows))]
        let _ = wake;
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            self.stopped
                .store(true, std::sync::atomic::Ordering::Release);
            windows_sys::Win32::System::Threading::SetEvent(self.signal);
            if let Some(watcher) = self.watcher.take() {
                let _ = watcher.join();
            }
            windows_sys::Win32::Foundation::CloseHandle(self.signal);
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
}

pub fn replace_file(from: &Path, to: &Path) -> Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Storage::FileSystem::{
            MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
        };
        let from: Vec<u16> = from.as_os_str().encode_wide().chain(Some(0)).collect();
        let to: Vec<u16> = to.as_os_str().encode_wide().chain(Some(0)).collect();
        if unsafe {
            MoveFileExW(
                from.as_ptr(),
                to.as_ptr(),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        } == 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
    }
    #[cfg(not(windows))]
    std::fs::rename(from, to)?;
    Ok(())
}

#[cfg(any(windows, test))]
pub fn startup_command(executable: &Path) -> String {
    format!("\"{}\" --autostart", executable.display())
}

pub fn driver_installed() -> bool {
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
        let registered = RegKey::predef(HKEY_LOCAL_MACHINE)
            .open_subkey("SYSTEM\\CurrentControlSet\\Services\\ndisrd")
            .is_ok();
        registered
            && std::env::var_os("SystemRoot").is_some_and(|root| {
                std::path::PathBuf::from(root)
                    .join("System32\\drivers\\ndisrd.sys")
                    .is_file()
            })
    }
    #[cfg(not(windows))]
    false
}

pub fn ensure_window_visible(context: &eframe::CreationContext<'_>) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*, UI::WindowsAndMessaging::*};
        if let Ok(handle) = context.window_handle()
            && let RawWindowHandle::Win32(handle) = handle.as_raw()
        {
            // A monitor may have been disconnected since the last session.
            unsafe {
                let hwnd = handle.hwnd.get() as _;
                let mut rect: RECT = std::mem::zeroed();
                if GetWindowRect(hwnd, &mut rect) != 0
                    && MonitorFromRect(&rect, MONITOR_DEFAULTTONULL).is_null()
                {
                    let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY);
                    let mut info: MONITORINFO = std::mem::zeroed();
                    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                    if GetMonitorInfoW(monitor, &mut info) != 0 {
                        SetWindowPos(
                            hwnd,
                            std::ptr::null_mut(),
                            info.rcWork.left + 30,
                            info.rcWork.top + 30,
                            0,
                            0,
                            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = context;
}

pub fn set_autostart(enabled: bool) -> Result<()> {
    require_windows()?;
    #[cfg(not(windows))]
    let _ = enabled;
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let (key, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")?;
        if enabled {
            key.set_value("DiscordDPI", &startup_command(&std::env::current_exe()?))?;
        } else if let Err(error) = key.delete_value("DiscordDPI")
            && error.kind() != std::io::ErrorKind::NotFound
        {
            return Err(error.into());
        }
    }
    Ok(())
}

pub fn autostart_matches_current_exe() -> bool {
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        let value = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
            .and_then(|key| key.get_value::<String, _>("DiscordDPI"));
        value
            .ok()
            .zip(std::env::current_exe().ok())
            .is_some_and(|(value, path)| value == startup_command(&path))
    }
    #[cfg(not(windows))]
    false
}

pub fn autostart_registered() -> bool {
    #[cfg(windows)]
    {
        use winreg::{RegKey, enums::HKEY_CURRENT_USER};
        RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Run")
            .and_then(|key| key.get_value::<String, _>("DiscordDPI"))
            .is_ok_and(|value| !value.is_empty())
    }
    #[cfg(not(windows))]
    false
}

pub fn process_running(name: &str) -> Result<bool> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
            System::Diagnostics::ToolHelp::*,
        };
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return Err(std::io::Error::last_os_error().into());
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        let mut found = false;
        while more {
            let len = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(name) {
                found = true;
                break;
            }
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
        Ok(found)
    }
    #[cfg(not(windows))]
    {
        let _ = name;
        Ok(false)
    }
}

/// The job closes children even when the GUI is terminated from Task Manager.
pub struct ManagedChild {
    pub child: Child,
    #[cfg(windows)]
    job: windows_sys::Win32::Foundation::HANDLE,
}

impl ManagedChild {
    pub fn spawn(executable: &Path, args: &[String], cwd: &Path, log: &Path) -> Result<Self> {
        let output = std::fs::File::create(log)?;
        let mut command = Command::new(executable);
        command
            .args(args)
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(output.try_clone()?)
            .stderr(output);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        }
        let child = command.spawn()?;
        #[allow(unused_mut)]
        let mut managed = Self {
            child,
            #[cfg(windows)]
            job: std::ptr::null_mut(),
        };
        #[cfg(windows)]
        unsafe {
            use std::os::windows::io::AsRawHandle;
            use windows_sys::Win32::System::JobObjects::*;
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(std::io::Error::last_os_error().into());
            }
            managed.job = job;
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&info as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                std::mem::size_of_val(&info) as u32,
            ) == 0
                || AssignProcessToJobObject(job, managed.child.as_raw_handle()) == 0
            {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        Ok(managed)
    }
}

impl Drop for ManagedChild {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        #[cfg(windows)]
        unsafe {
            if !self.job.is_null() {
                windows_sys::Win32::Foundation::CloseHandle(self.job);
            }
        }
    }
}

pub fn install(path: &Path) -> Result<()> {
    require_windows()?;
    #[cfg(windows)]
    unsafe {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
        let verb: Vec<u16> = "runas\0".encode_utf16().collect();
        let path: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let result = ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        );
        if result as isize <= 32 {
            bail!(
                "Kurulum açılamadı veya Windows izin isteği iptal edildi ({}).",
                result as isize
            );
        }
    }
    #[cfg(not(windows))]
    let _ = path;
    Ok(())
}

pub fn open_folder(path: &Path) -> Result<()> {
    require_windows()?;
    Command::new("explorer.exe").arg(path).spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn startup_path_is_quoted_and_does_not_start_engines_by_argument() {
        assert_eq!(
            startup_command(Path::new("C:\\Program Files\\Çağrı\\discord-dpi.exe")),
            "\"C:\\Program Files\\Çağrı\\discord-dpi.exe\" --autostart"
        );
    }
}
