//! Desktop actions run on the host, using the signed-in user's shell when
//! hosted by the Windows service. Drop coordinates freeze a destination;
//! browser targets are restricted to typed IPv4 HTTP/HTTPS addresses.

#[cfg(not(windows))]
pub fn drop_folder(_x: i32, _y: i32) -> anyhow::Result<std::path::PathBuf> {
    Ok(crate::fsops::default_upload_dir())
}

#[cfg(not(windows))]
pub fn folder_under_cursor() -> Option<std::path::PathBuf> {
    None
}

#[cfg(windows)]
pub use native::{clipboard_files, create_user_readable_dir, drop_folder, open_web, service_user_folders};

#[cfg(windows)]
pub fn folder_under_cursor() -> Option<std::path::PathBuf> {
    let mut point = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    // Legacy uploads still work, but new viewers resolve once using the
    // actual drop point, then send the whole batch to that frozen folder.
    unsafe {
        if windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut point) == 0 {
            return None;
        }
    }
    drop_folder(point.x, point.y).ok()
}

#[cfg(not(windows))]
pub fn open_web(address: std::net::Ipv4Addr, port: u16) -> anyhow::Result<()> {
    let url = slipstream_core::network::web_url(address, port)?;
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    {
        use anyhow::Context;
        use std::{
            process::{Command, Stdio},
            time::{Duration, Instant},
        };
        let opener = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };
        let mut child = Command::new(opener)
            .arg(url)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .context("starting the host's default browser")?;
        // Some openers stay alive with the browser. Catch immediate errors,
        // then reap in the background rather than waiting for its window to close.
        let deadline = Instant::now() + Duration::from_millis(400);
        loop {
            if let Some(status) = child.try_wait()? {
                anyhow::ensure!(
                    status.success(),
                    "the host's browser launcher failed ({status}); check its default browser"
                );
                return Ok(());
            }
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    {
        let _ = url;
        anyhow::bail!("Opening a browser is unavailable on this host");
    }
}

#[cfg(windows)]
mod native {
    use crate::fsops::Folders;
    use anyhow::{Context, Result, bail};
    use std::{
        io::Read,
        os::windows::io::{FromRawHandle, OwnedHandle},
        path::PathBuf,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, HANDLE_FLAG_INHERIT, POINT, SetHandleInformation, WAIT_OBJECT_0},
        Security::SECURITY_ATTRIBUTES,
        System::{
            Com::CoTaskMemFree,
            Environment::{CreateEnvironmentBlock, DestroyEnvironmentBlock},
            Pipes::CreatePipe,
            RemoteDesktop::{ProcessIdToSessionId, WTSQueryUserToken},
            Threading::{
                CREATE_NO_WINDOW, CREATE_UNICODE_ENVIRONMENT, CreateProcessAsUserW, DeleteProcThreadAttributeList,
                EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcessId, GetExitCodeProcess,
                InitializeProcThreadAttributeList, PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION,
                STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
            },
        },
        UI::{
            Shell::{
                FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Profile,
                FOLDERID_UserProfiles, SHGetKnownFolderPath,
            },
            WindowsAndMessaging::{GA_ROOT, GetAncestor, GetClassNameW, WindowFromPoint},
        },
    };
    use windows_sys::core::GUID;

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain([0]).collect()
    }
    fn owned(handle: HANDLE) -> OwnedHandle {
        // SAFETY: caller transfers a newly created, non-null handle.
        unsafe { OwnedHandle::from_raw_handle(handle.cast()) }
    }
    fn raw(handle: &OwnedHandle) -> HANDLE {
        use std::os::windows::io::AsRawHandle;
        handle.as_raw_handle().cast()
    }

    fn interactive_user() -> Result<Option<OwnedHandle>> {
        Ok(if slipstream_platform::windesk::following() {
            unsafe {
                let mut session = 0;
                let mut token = std::ptr::null_mut();
                if ProcessIdToSessionId(GetCurrentProcessId(), &mut session) == 0
                    || WTSQueryUserToken(session, &mut token) == 0
                {
                    return Err(std::io::Error::last_os_error()).context("no signed-in user in the controlled session");
                }
                Some(owned(token))
            }
        } else {
            None
        })
    }

    pub fn open_web(address: std::net::Ipv4Addr, port: u16) -> Result<()> {
        let url = slipstream_core::network::web_url(address, port)?;
        if let Some(user) = interactive_user()? {
            // The URL consists only of a scheme, numeric IPv4 and a slash.
            // ShellExecute under the user's token selects that user's browser.
            let script = format!(
                "$ErrorActionPreference='Stop';$p=New-Object System.Diagnostics.ProcessStartInfo;\
                 $p.FileName='{url}';$p.UseShellExecute=$true;$p.Verb='open';\
                 [System.Diagnostics.Process]::Start($p) | Out-Null"
            );
            user_query(&powershell(), &script, &user, false)?;
            return Ok(());
        }
        use windows_sys::Win32::{
            System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize},
            UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        };
        unsafe {
            let status = CoInitializeEx(std::ptr::null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
            if status < 0 {
                bail!("cannot initialize the host's browser launcher (0x{:08x})", status as u32);
            }
            let result = ShellExecuteW(
                std::ptr::null_mut(),
                wide("open").as_ptr(),
                wide(&url).as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            ) as isize;
            CoUninitialize();
            if result <= 32 {
                bail!("the host's default browser could not open the URL (shell error {result})");
            }
        }
        Ok(())
    }

    pub fn drop_folder(x: i32, y: i32) -> Result<PathBuf> {
        use slipstream_platform::windesk;
        use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE};
        // Viewer coordinates describe capture pixels, even when the host's
        // headless service process otherwise has DPI virtualization enabled.
        // Looked up at run time: Windows before 10 (1607) doesn't have it,
        // and there threads have no DPI awareness of their own to set.
        type SetContext = unsafe extern "system" fn(DPI_AWARENESS_CONTEXT) -> DPI_AWARENESS_CONTEXT;
        let set_context: Option<SetContext> = unsafe {
            let user32 =
                windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(windows_sys::core::w!("user32.dll"));
            windows_sys::Win32::System::LibraryLoader::GetProcAddress(
                user32,
                windows_sys::core::s!("SetThreadDpiAwarenessContext"),
            )
            // SAFETY: the documented signature of SetThreadDpiAwarenessContext.
            .map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, SetContext>(f))
        };
        struct DpiGuard(Option<SetContext>, DPI_AWARENESS_CONTEXT);
        impl Drop for DpiGuard {
            fn drop(&mut self) {
                if let Some(set) = self.0
                    && !self.1.is_null()
                {
                    unsafe {
                        set(self.1);
                    }
                }
            }
        }
        let _dpi = DpiGuard(
            set_context,
            match set_context {
                Some(set) => unsafe { set(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE) },
                None => std::ptr::null_mut(),
            },
        );
        windesk::follow();
        if windesk::following() && !windesk::on_default_desktop() {
            bail!("unlock the remote computer before dropping files");
        }
        // The service host lives in the controlled user's session, as SYSTEM.
        // Its own Desktop is not the user's Desktop, and Shell.Application
        // must run with the user's token to see their Explorer windows.
        let user = interactive_user()?;
        let root = unsafe { GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) };
        let mut class = [0u16; 64];
        let len = unsafe { GetClassNameW(root, class.as_mut_ptr(), class.len() as i32) }.max(0) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        let path = if class == "CabinetWClass" || class == "ExploreWClass" {
            let script = format!(
                "[Console]::OutputEncoding=[System.Text.UTF8Encoding]::new($false);$ErrorActionPreference='Stop';\
                 $p=(New-Object -ComObject Shell.Application).Windows() | Where-Object {{ $_.HWND -eq {} }} | \
                 ForEach-Object {{ $_.Document.Folder.Self.Path }} | Select-Object -First 1;\
                 if($p -and $p.Length -lt 8000){{[Console]::Write($p)}}",
                root as isize
            );
            let path = shell_query(&script, user.as_ref())?;
            if path.is_empty() {
                bail!("Explorer does not expose a filesystem folder at that spot; drop onto the Desktop or use Files");
            }
            PathBuf::from(path)
        } else {
            known_folder(&FOLDERID_Desktop, user.as_ref()).context("cannot locate the signed-in user's Desktop")?
        };
        if !path.is_dir() {
            bail!("{} is not an accessible folder", path.display());
        }
        Ok(path)
    }

    /// A known folder, with redirection (e.g. OneDrive), for `user`'s token
    /// (else this process's own user).
    fn known_folder(id: &GUID, user: Option<&OwnedHandle>) -> Result<PathBuf> {
        // SAFETY: SHGetKnownFolderPath hands back a string we free, even on
        // failure.
        unsafe {
            let mut path = std::ptr::null_mut();
            let status = SHGetKnownFolderPath(id, 0, user.map(raw).unwrap_or(std::ptr::null_mut()), &mut path);
            if status < 0 || path.is_null() {
                if !path.is_null() {
                    CoTaskMemFree(path.cast());
                }
                bail!("known folder lookup failed (0x{:08x})", status as u32);
            }
            let mut len = 0;
            while *path.add(len) != 0 {
                len += 1;
            }
            let result = PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(path, len)));
            CoTaskMemFree(path.cast());
            Ok(result)
        }
    }

    /// Files copied on the clipboard, as the signed-in user's own shell
    /// sees them (the service's SYSTEM host gets none from Explorer). One
    /// path a line, UTF-8; `None` without a signed-in user or on failure.
    pub fn clipboard_files() -> Option<Vec<PathBuf>> {
        let user = match interactive_user() {
            Ok(Some(user)) => user,
            Ok(None) => {
                tracing::warn!("copied files: not hosting through the service");
                return None;
            }
            Err(e) => {
                tracing::warn!("copied files: {e:#}");
                return None;
            }
        };
        let lines = |out: Vec<u8>| -> Vec<PathBuf> {
            String::from_utf8_lossy(&out)
                .trim_start_matches('\u{feff}')
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(PathBuf::from)
                .collect()
        };
        // This program, started as the user: the same clipboard reading as
        // an app hosting without the service.
        match std::env::current_exe()
            .map_err(anyhow::Error::from)
            .and_then(|exe| user_run(&exe, crate::CLIPBOARD_FILES_ARG, &user, true))
        {
            Ok(out) => {
                let files = lines(out);
                tracing::info!(files = files.len(), "copied files, read by this app as the signed-in user");
                if !files.is_empty() {
                    return Some(files);
                }
            }
            Err(e) => tracing::warn!("copied files, read by this app as the signed-in user: {e:#}"),
        }
        // Else PowerShell's clipboard, also as the user.
        let script = "$ErrorActionPreference='Stop';\
             [Console]::OutputEncoding=New-Object System.Text.UTF8Encoding $false;\
             Add-Type -AssemblyName System.Windows.Forms;\
             foreach($f in [System.Windows.Forms.Clipboard]::GetFileDropList()){[Console]::WriteLine($f)}";
        match user_query(&powershell(), script, &user, true) {
            Ok(out) => {
                let files = lines(out);
                tracing::info!(files = files.len(), "copied files, read by PowerShell as the signed-in user");
                Some(files)
            }
            Err(e) => {
                tracing::warn!("copied files, read by PowerShell as the signed-in user: {e:#}");
                None
            }
        }
    }

    /// The signed-in user's folders, when the service hosts: it runs as
    /// SYSTEM, whose own profile (`C:\Windows\System32\config\systemprofile`)
    /// nobody at the computer can see. `None` when this process runs as the
    /// user, where the usual lookup is right. At the login screen, with
    /// nobody signed in, home is the folder of all users' profiles.
    pub fn service_user_folders() -> Option<Folders> {
        if !slipstream_platform::windesk::following() {
            return None;
        }
        let Some(user) = interactive_user().ok().flatten() else {
            let home = known_folder(&FOLDERID_UserProfiles, None).unwrap_or_else(|_| PathBuf::from("C:\\"));
            return Some(Folders { home, desktop: None, documents: None, downloads: None, pictures: None });
        };
        let get = |id| known_folder(id, Some(&user)).ok();
        Some(Folders {
            home: get(&FOLDERID_Profile)?,
            desktop: get(&FOLDERID_Desktop),
            documents: get(&FOLDERID_Documents),
            downloads: get(&FOLDERID_Downloads),
            pictures: get(&FOLDERID_Pictures),
        })
    }

    /// Creates `dir` (its parent must exist) readable by the signed-in user
    /// alone, beside SYSTEM and administrators, with nothing inherited: the
    /// service puts files pasted in from a viewer there, for the user's
    /// Explorer to copy from. Without a signed-in user it's an ordinary
    /// folder, which inherits the parent's administrators-only access.
    pub fn create_user_readable_dir(dir: &std::path::Path) -> Result<()> {
        use windows_sys::Win32::{
            Foundation::LocalFree,
            Security::{
                Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW},
                GetTokenInformation, PSECURITY_DESCRIPTOR, TOKEN_USER, TokenUser,
            },
            Storage::FileSystem::CreateDirectoryW,
        };
        let Some(user) = interactive_user().ok().flatten() else {
            return Ok(std::fs::create_dir(dir)?);
        };
        // SAFETY: the token's user is read into a buffer of the size asked
        // for; strings and the descriptor Windows allocates are freed here.
        unsafe {
            let mut size = 0;
            GetTokenInformation(raw(&user), TokenUser, std::ptr::null_mut(), 0, &mut size);
            let mut buffer = vec![0u64; (size as usize).div_ceil(8)];
            if size == 0 || GetTokenInformation(raw(&user), TokenUser, buffer.as_mut_ptr().cast(), size, &mut size) == 0
            {
                return Err(std::io::Error::last_os_error()).context("reading the signed-in user's account");
            }
            let token_user = &*buffer.as_ptr().cast::<TOKEN_USER>();
            let mut sid_text = std::ptr::null_mut();
            if ConvertSidToStringSidW(token_user.User.Sid, &mut sid_text) == 0 {
                return Err(std::io::Error::last_os_error()).context("reading the signed-in user's account");
            }
            let mut len = 0;
            while *sid_text.add(len) != 0 {
                len += 1;
            }
            let sid = String::from_utf16_lossy(std::slice::from_raw_parts(sid_text, len));
            LocalFree(sid_text.cast());
            // Protected: SYSTEM and administrators in full, the user read
            // and list (0x1200a9 is icacls' RX), for this folder and all
            // inside it.
            let sddl = wide(&format!("D:P(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)(A;OICI;0x1200a9;;;{sid})"));
            let mut descriptor: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                sddl.as_ptr(),
                1,
                &mut descriptor,
                std::ptr::null_mut(),
            ) == 0
            {
                return Err(std::io::Error::last_os_error()).context("describing the paste folder's access");
            }
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: descriptor,
                bInheritHandle: 0,
            };
            let ok = CreateDirectoryW(wide(&dir.to_string_lossy()).as_ptr(), &attributes);
            let error = std::io::Error::last_os_error();
            LocalFree(descriptor.cast());
            if ok == 0 {
                return Err(error).with_context(|| format!("creating {}", dir.display()));
            }
        }
        Ok(())
    }

    fn powershell() -> PathBuf {
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
            .join("System32/WindowsPowerShell/v1.0/powershell.exe")
    }

    fn shell_query(script: &str, user: Option<&OwnedHandle>) -> Result<String> {
        let exe = powershell();
        let output = if let Some(user) = user {
            user_query(&exe, script, user, true)?
        } else {
            use std::{
                os::windows::process::CommandExt,
                process::{Command, Stdio},
            };
            let mut child = Command::new(exe)
                .args(["-NoProfile", "-NonInteractive", "-Command", script])
                .creation_flags(CREATE_NO_WINDOW)
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()?;
            let deadline = Instant::now() + Duration::from_secs(8);
            loop {
                if let Some(status) = child.try_wait()? {
                    if !status.success() {
                        bail!("Explorer folder query failed");
                    }
                    break;
                }
                if Instant::now() >= deadline {
                    let _ = child.kill();
                    let _ = child.wait();
                    bail!("Explorer folder query timed out");
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let mut output = Vec::new();
            if let Some(stdout) = child.stdout.take() {
                stdout.take(64 * 1024).read_to_end(&mut output)?;
            }
            output
        };
        Ok(String::from_utf8(output)
            .context("Explorer returned a non-UTF-8 path")?
            .trim()
            .trim_start_matches('\u{feff}')
            .to_owned())
    }

    fn user_query(exe: &std::path::Path, script: &str, user: &OwnedHandle, capture: bool) -> Result<Vec<u8>> {
        user_run(exe, &format!("-NoProfile -NonInteractive -STA -Command \"{script}\""), user, capture)
    }

    /// Runs `exe args` as `user`, hidden, on their desktop; its output (when
    /// `capture`) must stay under the 64 KiB pipe, as it's read at the end.
    fn user_run(exe: &std::path::Path, args: &str, user: &OwnedHandle, capture: bool) -> Result<Vec<u8>> {
        // Bounded output (< 8000 chars) fits the pipe, so waiting before
        // reading cannot deadlock. No result or user path is written to disk.
        unsafe {
            let attributes = SECURITY_ATTRIBUTES {
                nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: std::ptr::null_mut(),
                bInheritHandle: 1,
            };
            let (mut read, mut write) = (std::ptr::null_mut(), std::ptr::null_mut());
            if CreatePipe(&mut read, &mut write, &attributes, 64 * 1024) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let (read, write) = (owned(read), owned(write));
            if SetHandleInformation(raw(&read), HANDLE_FLAG_INHERIT, 0) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let input: OwnedHandle = std::fs::File::open("NUL")?.into();
            if SetHandleInformation(raw(&input), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let output: OwnedHandle = std::fs::OpenOptions::new().write(true).open("NUL")?.into();
            if SetHandleInformation(raw(&output), HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let stdout = if capture { raw(&write) } else { raw(&output) };
            let mut environment = std::ptr::null_mut();
            if CreateEnvironmentBlock(&mut environment, raw(user), 0) == 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            let application = wide(&exe.to_string_lossy());
            let mut command = wide(&format!("\"{}\" {args}", exe.display()));
            let desktop = wide("winsta0\\default");
            // Limit inheritance to this output pipe, never other service
            // handles or another simultaneous drop's private pipe.
            let mut bytes = 0;
            InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut bytes);
            let mut attributes_storage = vec![0usize; bytes.div_ceil(size_of::<usize>())];
            let list = attributes_storage.as_mut_ptr().cast();
            if InitializeProcThreadAttributeList(list, 1, 0, &mut bytes) == 0 {
                DestroyEnvironmentBlock(environment);
                return Err(std::io::Error::last_os_error().into());
            }
            let handles = [stdout, raw(&input)];
            if UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                handles.as_ptr().cast(),
                size_of_val(&handles),
                std::ptr::null_mut(),
                std::ptr::null(),
            ) == 0
            {
                let error = std::io::Error::last_os_error();
                DeleteProcThreadAttributeList(list);
                DestroyEnvironmentBlock(environment);
                return Err(error.into());
            }
            let mut startup: STARTUPINFOEXW = std::mem::zeroed();
            startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            startup.StartupInfo.lpDesktop = desktop.as_ptr().cast_mut();
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.StartupInfo.hStdInput = raw(&input);
            startup.StartupInfo.hStdOutput = stdout;
            startup.StartupInfo.hStdError = stdout;
            startup.lpAttributeList = list;
            let mut process: PROCESS_INFORMATION = std::mem::zeroed();
            let ok = CreateProcessAsUserW(
                raw(user),
                application.as_ptr(),
                command.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1,
                CREATE_NO_WINDOW | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
                environment,
                std::ptr::null(),
                &startup.StartupInfo,
                &mut process,
            );
            let error = std::io::Error::last_os_error();
            DestroyEnvironmentBlock(environment);
            DeleteProcThreadAttributeList(list);
            if ok == 0 {
                return Err(error).context("starting the user's desktop shell");
            }
            let process_handle = owned(process.hProcess);
            CloseHandle(process.hThread);
            drop(write);
            if WaitForSingleObject(raw(&process_handle), 8000) != WAIT_OBJECT_0 {
                TerminateProcess(raw(&process_handle), 1);
                WaitForSingleObject(raw(&process_handle), 1000);
                bail!("The user desktop shell timed out");
            }
            let mut exit = 0;
            if GetExitCodeProcess(raw(&process_handle), &mut exit) == 0 || exit != 0 {
                bail!("The user desktop shell failed");
            }
            if !capture {
                return Ok(Vec::new());
            }
            let mut output = Vec::new();
            std::fs::File::from(read).take(64 * 1024).read_to_end(&mut output)?;
            Ok(output)
        }
    }
}
