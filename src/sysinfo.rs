//! Read-only host diagnostics, privilege detection, self-overhead sampling, and Windows OS helpers.
//!
//! Never modifies any OS, power, timer, or driver setting. Excludes machine hostname and username.

use crate::model::{Lang, SelfOverhead, SystemContext};
use std::time::Instant;

/// Returns `true` if the current process holds Windows Administrator privileges.
pub fn is_elevated() -> bool {
    #[cfg(target_os = "windows")]
    {
        win::is_elevated()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Detects the default UI/report language from the OS locale (`fr-*` -> French, otherwise English).
pub fn detect_default_lang() -> Lang {
    #[cfg(target_os = "windows")]
    {
        win::detect_default_lang()
    }
    #[cfg(not(target_os = "windows"))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(val) = std::env::var(key) {
                let lower = val.to_ascii_lowercase();
                if lower.starts_with("fr") {
                    return Lang::Fr;
                }
                if !lower.is_empty() && lower != "c" && lower != "posix" {
                    return Lang::En;
                }
            }
        }
        Lang::En
    }
}

/// Collects read-only host context relevant to kernel DPC/ISR latency.
pub fn detect_system_context() -> SystemContext {
    let logical_cpus = std::thread::available_parallelism()
        .map(|n| n.get().min(u16::MAX as usize) as u16)
        .unwrap_or(1);

    #[cfg(target_os = "windows")]
    {
        win::detect_system_context(logical_cpus)
    }
    #[cfg(not(target_os = "windows"))]
    {
        SystemContext {
            cpu: "Unavailable".to_string(),
            physical_cores: None,
            logical_cpus,
            windows: std::env::consts::OS.to_string(),
            power_plan: None,
            timer_resolution_us: None,
            vbs: None,
            hvci: None,
            is_admin: false,
        }
    }
}

/// Relaunches the current executable with Administrator elevation (`ShellExecuteW("runas")`),
/// preserving all original command-line arguments and the current working directory.
pub fn relaunch_elevated() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win::relaunch_elevated()
    }
    #[cfg(not(target_os = "windows"))]
    {
        Err("UAC elevation is only supported on Windows".to_string())
    }
}

/// Returns `true` when the process owns a standalone console (e.g. launched by double-click).
pub fn launched_in_own_console() -> bool {
    #[cfg(target_os = "windows")]
    {
        win::launched_in_own_console()
    }
    #[cfg(not(target_os = "windows"))]
    {
        false
    }
}

/// Lowers the current thread priority to `BELOW_NORMAL` (used for the interactive UI thread,
/// never for ETW consumer threads).
pub fn lower_current_thread_priority() {
    #[cfg(target_os = "windows")]
    {
        win::lower_current_thread_priority();
    }
}

/// Copies UTF-8 text into the system clipboard.
pub fn copy_to_clipboard(text: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        win::copy_to_clipboard(text)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = text;
        Err("clipboard copy is only supported on Windows".to_string())
    }
}

/// Samples CPU usage (% of one logical core) and private memory usage of the current process.
pub struct OverheadSampler {
    last_wall: Instant,
    last_proc_100ns: u64,
}

impl Default for OverheadSampler {
    fn default() -> Self {
        Self::new()
    }
}

impl OverheadSampler {
    pub fn new() -> Self {
        Self {
            last_wall: Instant::now(),
            last_proc_100ns: current_process_cpu_100ns(),
        }
    }

    pub fn sample(&mut self) -> SelfOverhead {
        let now_wall = Instant::now();
        let now_proc = current_process_cpu_100ns();
        let dt_secs = now_wall.duration_since(self.last_wall).as_secs_f64();
        let dp_secs = now_proc.saturating_sub(self.last_proc_100ns) as f64 * 1e-7;
        self.last_wall = now_wall;
        self.last_proc_100ns = now_proc;

        let cpu_pct = if dt_secs > 0.05 {
            ((dp_secs / dt_secs) * 100.0).clamp(0.0, 10_000.0) as f32
        } else {
            0.0
        };
        SelfOverhead {
            cpu_pct: (cpu_pct * 100.0).round() / 100.0,
            private_bytes: current_process_private_bytes(),
        }
    }
}

fn current_process_cpu_100ns() -> u64 {
    #[cfg(target_os = "windows")]
    {
        win::current_process_cpu_100ns()
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

fn current_process_private_bytes() -> u64 {
    #[cfg(target_os = "windows")]
    {
        win::current_process_private_bytes()
    }
    #[cfg(not(target_os = "windows"))]
    {
        0
    }
}

/// Formats a Windows version string from registry fields (`ProductName`, `DisplayVersion`,
/// `CurrentBuildNumber`, `UBR`), normalizing Windows 11 (`build >= 22000`).
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn format_windows_version(
    product_name: Option<&str>,
    display_version: Option<&str>,
    build_number: Option<&str>,
    ubr: Option<u32>,
) -> String {
    let build_num = build_number.and_then(|s| s.trim().parse::<u32>().ok());
    let mut product = product_name
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("Windows")
        .to_string();
    if build_num.is_some_and(|b| b >= 22000) && product.contains("Windows 10") {
        product = product.replacen("Windows 10", "Windows 11", 1);
    }

    let mut out = product;
    if let Some(ver) = display_version.map(str::trim).filter(|s| !s.is_empty()) {
        out.push(' ');
        out.push_str(ver);
    }
    if let Some(build) = build_number.map(str::trim).filter(|s| !s.is_empty()) {
        out.push_str(" (build ");
        out.push_str(build);
        if let Some(rev) = ubr {
            out.push('.');
            out.push_str(&rev.to_string());
        }
        out.push(')');
    }
    out
}

/// Quotes a Windows command-line argument safely for `ShellExecuteW`.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
pub(crate) fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.chars().any(|c| c == ' ' || c == '\t' || c == '"') {
        return arg.to_string();
    }
    let mut out = String::with_capacity(arg.len() + 2);
    out.push('"');
    let mut backslashes = 0usize;
    for ch in arg.chars() {
        if ch == '\\' {
            backslashes += 1;
        } else if ch == '"' {
            for _ in 0..(backslashes * 2 + 1) {
                out.push('\\');
            }
            out.push('"');
            backslashes = 0;
        } else {
            for _ in 0..backslashes {
                out.push('\\');
            }
            backslashes = 0;
            out.push(ch);
        }
    }
    for _ in 0..(backslashes * 2) {
        out.push('\\');
    }
    out.push('"');
    out
}

#[cfg(target_os = "windows")]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::sync::OnceLock;
    use windows::core::{GUID, PCSTR, PCWSTR};
    use windows::Win32::Foundation::{CloseHandle, LocalFree, FILETIME, HANDLE, HGLOBAL};
    use windows::Win32::Globalization::GetUserDefaultUILanguage;
    use windows::Win32::Security::{
        GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY,
    };
    use windows::Win32::System::Console::GetConsoleProcessList;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::System::Power::{PowerGetActiveScheme, PowerReadFriendlyName};
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
        REG_DWORD, REG_SZ, REG_VALUE_TYPE,
    };
    use windows::Win32::System::SystemInformation::{
        GetLogicalProcessorInformationEx, RelationProcessorCore,
        SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThread, GetProcessTimes, OpenProcessToken, SetThreadPriority,
        THREAD_PRIORITY_BELOW_NORMAL,
    };
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const CF_UNICODETEXT: u32 = 13;

    fn encode_wide_nul(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn detect_default_lang() -> Lang {
        // SAFETY: `GetUserDefaultUILanguage` takes no pointers and is always safe to call.
        let lang_id = unsafe { GetUserDefaultUILanguage() };
        let primary = lang_id & 0x03FF;
        // 0x0C = LANG_FRENCH
        if primary == 0x0C {
            Lang::Fr
        } else {
            Lang::En
        }
    }

    pub(super) fn is_elevated() -> bool {
        let mut token = HANDLE::default();
        // SAFETY: Current process handle is valid; token handle is closed before returning.
        let opened = unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) };
        if opened.is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut returned = 0u32;
        // SAFETY: `elevation` is properly sized for `TokenElevation`.
        let ok = unsafe {
            GetTokenInformation(
                token,
                TokenElevation,
                Some((&mut elevation as *mut TOKEN_ELEVATION).cast::<c_void>()),
                std::mem::size_of::<TOKEN_ELEVATION>() as u32,
                &mut returned,
            )
            .is_ok()
        };
        // SAFETY: `token` was opened by `OpenProcessToken`.
        unsafe {
            let _ = CloseHandle(token);
        }
        ok && elevation.TokenIsElevated != 0
    }

    pub(super) fn launched_in_own_console() -> bool {
        let mut pids = [0u32; 4];
        // SAFETY: `pids` is a valid writable buffer.
        let count = unsafe { GetConsoleProcessList(&mut pids) };
        count == 1
    }

    pub(super) fn lower_current_thread_priority() {
        // SAFETY: `GetCurrentThread()` returns a valid pseudo-handle for the calling thread.
        unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
        }
    }

    pub(super) fn relaunch_elevated() -> Result<(), String> {
        let exe = std::env::current_exe()
            .map_err(|e| format!("failed to resolve executable path: {e}"))?;
        let cwd = std::env::current_dir()
            .map_err(|e| format!("failed to resolve working directory: {e}"))?;
        let params: String = std::env::args()
            .skip(1)
            .map(|a| quote_windows_arg(&a))
            .collect::<Vec<_>>()
            .join(" ");

        let verb_w = encode_wide_nul("runas");
        let exe_w = encode_wide_nul(&exe.to_string_lossy());
        let params_w = encode_wide_nul(&params);
        let cwd_w = encode_wide_nul(&cwd.to_string_lossy());

        // SAFETY: All wide strings remain NUL-terminated and valid for the duration of `ShellExecuteW`.
        let res = unsafe {
            ShellExecuteW(
                None,
                PCWSTR(verb_w.as_ptr()),
                PCWSTR(exe_w.as_ptr()),
                if params.is_empty() {
                    PCWSTR::null()
                } else {
                    PCWSTR(params_w.as_ptr())
                },
                PCWSTR(cwd_w.as_ptr()),
                SW_SHOWNORMAL,
            )
        };
        if (res.0 as isize) > 32 {
            Ok(())
        } else {
            Err(format!(
                "UAC elevation declined or failed (ShellExecuteW code {})",
                res.0 as isize
            ))
        }
    }

    pub(super) fn copy_to_clipboard(text: &str) -> Result<(), String> {
        let wide: Vec<u16> = text
            .replace("\r\n", "\n")
            .replace('\n', "\r\n")
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let bytes = wide.len() * std::mem::size_of::<u16>();

        // SAFETY: Standard Win32 clipboard ownership protocol; handle transferred to OS on success.
        unsafe {
            OpenClipboard(None).map_err(|e| format!("OpenClipboard failed: {e}"))?;
            if let Err(e) = EmptyClipboard() {
                let _ = CloseClipboard();
                return Err(format!("EmptyClipboard failed: {e}"));
            }
            let hmem: HGLOBAL = match GlobalAlloc(GMEM_MOVEABLE, bytes) {
                Ok(h) => h,
                Err(e) => {
                    let _ = CloseClipboard();
                    return Err(format!("GlobalAlloc failed: {e}"));
                }
            };
            let ptr = GlobalLock(hmem);
            if ptr.is_null() {
                let _ = CloseClipboard();
                return Err("GlobalLock returned null".to_string());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr.cast::<u16>(), wide.len());
            let _ = GlobalUnlock(hmem);
            let set_res = SetClipboardData(CF_UNICODETEXT, HANDLE(hmem.0));
            let _ = CloseClipboard();
            set_res.map_err(|e| format!("SetClipboardData failed: {e}"))?;
        }
        Ok(())
    }

    pub(super) fn current_process_cpu_100ns() -> u64 {
        let mut created = FILETIME::default();
        let mut exited = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        // SAFETY: Valid stack slots for `GetProcessTimes`.
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
            .is_ok()
        };
        if !ok {
            return 0;
        }
        let k = (u64::from(kernel.dwHighDateTime) << 32) | u64::from(kernel.dwLowDateTime);
        let u = (u64::from(user.dwHighDateTime) << 32) | u64::from(user.dwLowDateTime);
        k.saturating_add(u)
    }

    pub(super) fn current_process_private_bytes() -> u64 {
        let mut counters = PROCESS_MEMORY_COUNTERS_EX {
            cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        // SAFETY: `PROCESS_MEMORY_COUNTERS_EX` is ABI-compatible with `PROCESS_MEMORY_COUNTERS`
        // when `cb` is set to `size_of::<PROCESS_MEMORY_COUNTERS_EX>()`.
        let ok = unsafe {
            K32GetProcessMemoryInfo(
                GetCurrentProcess(),
                (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX)
                    .cast::<PROCESS_MEMORY_COUNTERS>(),
                counters.cb,
            )
            .as_bool()
        };
        if ok {
            counters.PrivateUsage as u64
        } else {
            0
        }
    }

    fn read_reg_string(root: HKEY, subkey: &str, value_name: &str) -> Option<String> {
        let subkey_w = encode_wide_nul(subkey);
        let value_w = encode_wide_nul(value_name);
        let mut hkey = HKEY::default();
        // SAFETY: Valid NUL-terminated subkey string; closed before returning.
        if unsafe { RegOpenKeyExW(root, PCWSTR(subkey_w.as_ptr()), 0, KEY_READ, &mut hkey) }
            .is_err()
        {
            return None;
        }
        let mut reg_type = REG_VALUE_TYPE::default();
        let mut size_bytes = 0u32;
        let query_len = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(value_w.as_ptr()),
                None,
                Some(&mut reg_type),
                None,
                Some(&mut size_bytes),
            )
        };
        if query_len.is_err() || size_bytes == 0 || reg_type != REG_SZ {
            unsafe {
                let _ = RegCloseKey(hkey);
            }
            return None;
        }
        let mut buf = vec![0u16; (size_bytes as usize).div_ceil(2)];
        let query_val = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(value_w.as_ptr()),
                None,
                Some(&mut reg_type),
                Some(buf.as_mut_ptr().cast::<u8>()),
                Some(&mut size_bytes),
            )
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if query_val.is_err() {
            return None;
        }
        let nul = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..nul]).trim().to_string();
        (!s.is_empty()).then_some(s)
    }

    fn read_reg_dword(root: HKEY, subkey: &str, value_name: &str) -> Option<u32> {
        let subkey_w = encode_wide_nul(subkey);
        let value_w = encode_wide_nul(value_name);
        let mut hkey = HKEY::default();
        if unsafe { RegOpenKeyExW(root, PCWSTR(subkey_w.as_ptr()), 0, KEY_READ, &mut hkey) }
            .is_err()
        {
            return None;
        }
        let mut reg_type = REG_VALUE_TYPE::default();
        let mut val = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let ok = unsafe {
            RegQueryValueExW(
                hkey,
                PCWSTR(value_w.as_ptr()),
                None,
                Some(&mut reg_type),
                Some((&mut val as *mut u32).cast::<u8>()),
                Some(&mut size),
            )
            .is_ok()
        };
        unsafe {
            let _ = RegCloseKey(hkey);
        }
        if ok && reg_type == REG_DWORD {
            Some(val)
        } else {
            None
        }
    }

    fn detect_physical_cores() -> Option<u16> {
        let mut len = 0u32;
        // SAFETY: Probing required buffer length with null pointer.
        let _ = unsafe { GetLogicalProcessorInformationEx(RelationProcessorCore, None, &mut len) };
        if len == 0 {
            return None;
        }
        let mut buf = vec![0u8; len as usize];
        // SAFETY: `buf` is allocated with `len` bytes.
        let ok = unsafe {
            GetLogicalProcessorInformationEx(
                RelationProcessorCore,
                Some(
                    buf.as_mut_ptr()
                        .cast::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX>(),
                ),
                &mut len,
            )
            .is_ok()
        };
        if !ok {
            return None;
        }
        let mut offset = 0usize;
        let mut cores = 0u16;
        let total = (len as usize).min(buf.len());
        while offset + 8 <= total {
            let relationship = u32::from_ne_bytes(buf[offset..offset + 4].try_into().ok()?);
            let size = u32::from_ne_bytes(buf[offset + 4..offset + 8].try_into().ok()?) as usize;
            if size < 8 || offset + size > total {
                break;
            }
            if relationship == RelationProcessorCore.0 as u32 {
                cores = cores.saturating_add(1);
            }
            offset = offset.saturating_add(size);
        }
        (cores > 0).then_some(cores)
    }

    fn detect_power_plan() -> Option<String> {
        let mut active_ptr: *mut GUID = std::ptr::null_mut();
        // SAFETY: `PowerGetActiveScheme` allocates `active_ptr` freed via `LocalFree`.
        let status = unsafe { PowerGetActiveScheme(None, &mut active_ptr) };
        if status.is_err() || active_ptr.is_null() {
            return None;
        }
        let scheme_guid = unsafe { *active_ptr };
        unsafe {
            let _ = LocalFree(HLOCAL_from_ptr(active_ptr.cast()));
        }

        let mut buf_bytes = 0u32;
        let _ = unsafe {
            PowerReadFriendlyName(None, Some(&scheme_guid), None, None, None, &mut buf_bytes)
        };
        if buf_bytes == 0 || buf_bytes > 4096 {
            return None;
        }
        let mut raw = vec![0u8; buf_bytes as usize];
        let ok = unsafe {
            PowerReadFriendlyName(
                None,
                Some(&scheme_guid),
                None,
                None,
                Some(raw.as_mut_ptr()),
                &mut buf_bytes,
            )
            .is_ok()
        };
        if !ok {
            return None;
        }
        let units: Vec<u16> = raw[..(buf_bytes as usize).min(raw.len())]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        let nul = units.iter().position(|&c| c == 0).unwrap_or(units.len());
        let name = String::from_utf16_lossy(&units[..nul]).trim().to_string();
        (!name.is_empty()).then_some(name)
    }

    #[allow(non_snake_case)]
    fn HLOCAL_from_ptr(ptr: *mut c_void) -> windows::Win32::Foundation::HLOCAL {
        windows::Win32::Foundation::HLOCAL(ptr)
    }

    type NtQueryTimerResolutionFn =
        unsafe extern "system" fn(min_res: *mut u32, max_res: *mut u32, cur_res: *mut u32) -> i32;

    static NT_QUERY_TIMER_RES: OnceLock<Option<NtQueryTimerResolutionFn>> = OnceLock::new();

    fn detect_timer_resolution_us() -> Option<f64> {
        let f =
            *NT_QUERY_TIMER_RES.get_or_init(|| {
                let ntdll = encode_wide_nul("ntdll.dll");
                let module = unsafe { GetModuleHandleW(PCWSTR(ntdll.as_ptr())).ok()? };
                let proc = unsafe {
                    GetProcAddress(module, PCSTR(c"NtQueryTimerResolution".as_ptr().cast()))?
                };
                Some(unsafe {
                    std::mem::transmute::<
                        unsafe extern "system" fn() -> isize,
                        NtQueryTimerResolutionFn,
                    >(proc)
                })
            });
        let query = f?;
        let mut min_res = 0u32;
        let mut max_res = 0u32;
        let mut cur_res = 0u32;
        let status = unsafe { query(&mut min_res, &mut max_res, &mut cur_res) };
        if status >= 0 && cur_res > 0 {
            // Returned in 100-nanosecond units -> divide by 10 for microseconds.
            Some(((cur_res as f64 / 10.0) * 100.0).round() / 100.0)
        } else {
            None
        }
    }

    type NtQuerySystemInformationFn = unsafe extern "system" fn(
        system_information_class: u32,
        system_information: *mut c_void,
        system_information_length: u32,
        return_length: *mut u32,
    ) -> i32;

    static NT_QUERY_SYS_INFO: OnceLock<Option<NtQuerySystemInformationFn>> = OnceLock::new();

    fn query_live_hvci_enabled() -> Option<bool> {
        const SYSTEM_CODEINTEGRITY_INFORMATION: u32 = 103;
        const CODEINTEGRITY_OPTION_HVCI_KMCI_ENABLED: u32 = 0x0000_0400;

        #[repr(C)]
        struct SystemCodeIntegrityInfo {
            length: u32,
            code_integrity_options: u32,
        }

        let query = (*NT_QUERY_SYS_INFO.get_or_init(|| {
            let ntdll = encode_wide_nul("ntdll.dll");
            let module = unsafe { GetModuleHandleW(PCWSTR(ntdll.as_ptr())).ok()? };
            let proc = unsafe {
                GetProcAddress(module, PCSTR(c"NtQuerySystemInformation".as_ptr().cast()))?
            };
            Some(unsafe {
                std::mem::transmute::<
                    unsafe extern "system" fn() -> isize,
                    NtQuerySystemInformationFn,
                >(proc)
            })
        }))?;

        let mut info = SystemCodeIntegrityInfo {
            length: std::mem::size_of::<SystemCodeIntegrityInfo>() as u32,
            code_integrity_options: 0,
        };
        let mut ret_len = 0u32;
        let status = unsafe {
            query(
                SYSTEM_CODEINTEGRITY_INFORMATION,
                (&mut info as *mut SystemCodeIntegrityInfo).cast::<c_void>(),
                info.length,
                &mut ret_len,
            )
        };
        if status >= 0 {
            Some((info.code_integrity_options & CODEINTEGRITY_OPTION_HVCI_KMCI_ENABLED) != 0)
        } else {
            None
        }
    }

    fn detect_vbs_and_hvci() -> (Option<bool>, Option<bool>) {
        const DG_KEY: &str = r"SYSTEM\CurrentControlSet\Control\DeviceGuard";
        const HVCI_KEY: &str = r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity";

        let reg_vbs = read_reg_dword(
            HKEY_LOCAL_MACHINE,
            DG_KEY,
            "EnableVirtualizationBasedSecurity",
        )
        .map(|v| v != 0);
        let reg_hvci = read_reg_dword(HKEY_LOCAL_MACHINE, HVCI_KEY, "Enabled").map(|v| v != 0);
        let hvci = query_live_hvci_enabled().or(reg_hvci);
        let vbs = match (reg_vbs, hvci) {
            (Some(v), _) => Some(v),
            (None, Some(true)) => Some(true),
            (None, _) => None,
        };
        (vbs, hvci)
    }

    pub(super) fn detect_system_context(logical_cpus: u16) -> SystemContext {
        let cpu = read_reg_string(
            HKEY_LOCAL_MACHINE,
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        )
        .unwrap_or_else(|| "Unknown CPU".to_string());

        let cv_key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        let product = read_reg_string(HKEY_LOCAL_MACHINE, cv_key, "ProductName");
        let display_ver = read_reg_string(HKEY_LOCAL_MACHINE, cv_key, "DisplayVersion");
        let build = read_reg_string(HKEY_LOCAL_MACHINE, cv_key, "CurrentBuildNumber");
        let ubr = read_reg_dword(HKEY_LOCAL_MACHINE, cv_key, "UBR");
        let windows = format_windows_version(
            product.as_deref(),
            display_ver.as_deref(),
            build.as_deref(),
            ubr,
        );

        let (vbs, hvci) = detect_vbs_and_hvci();

        SystemContext {
            cpu,
            physical_cores: detect_physical_cores(),
            logical_cpus,
            windows,
            power_plan: detect_power_plan(),
            timer_resolution_us: detect_timer_resolution_us(),
            vbs,
            hvci,
            is_admin: is_elevated(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_version_normalizes_build_22000_plus_to_windows_11() {
        assert_eq!(
            format_windows_version(
                Some("Windows 10 Pro"),
                Some("24H2"),
                Some("26100"),
                Some(2894),
            ),
            "Windows 11 Pro 24H2 (build 26100.2894)"
        );
        assert_eq!(
            format_windows_version(Some("Windows 10 Home"), Some("22H2"), Some("19045"), None),
            "Windows 10 Home 22H2 (build 19045)"
        );
    }

    #[test]
    fn quotes_windows_arguments_with_spaces_and_quotes() {
        assert_eq!(quote_windows_arg("--json"), "--json");
        assert_eq!(
            quote_windows_arg(r"C:\My Reports\out.json"),
            r#""C:\My Reports\out.json""#
        );
        assert_eq!(quote_windows_arg(r#"a"b"#), r#""a\"b""#);
    }
}
