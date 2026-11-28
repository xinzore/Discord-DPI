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
}

pub fn single_instance() -> Result<Instance, String> {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::{
            Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError},
            System::Threading::CreateMutexW,
        };
        let name: Vec<u16> = "Local\\DiscordDPI-0.1\0".encode_utf16().collect();
        let handle = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        if handle.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            return Err("Discord DPI zaten açık. Diğer pencereyi kullan.".into());
        }
        Ok(Instance { handle })
    }
    #[cfg(not(windows))]
    Ok(Instance {})
}

impl Drop for Instance {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            windows_sys::Win32::Foundation::CloseHandle(self.handle);
        }
    }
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
