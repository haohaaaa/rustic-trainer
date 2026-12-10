use std::ffi::c_void;
use std::fs;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, EXCEPTION_POINTERS, RemoveVectoredExceptionHandler,
    RtlCaptureStackBackTrace,
};
use windows::Win32::System::LibraryLoader::{
    GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    GetModuleFileNameW, GetModuleHandleExW,
};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::core::PCWSTR;

const CRASH_FILE: &str = "crash-latest.json";

const EXCEPTION_ACCESS_VIOLATION: u32 = 0xC000_0005;
const EXCEPTION_ILLEGAL_INSTRUCTION: u32 = 0xC000_001D;
const EXCEPTION_INT_DIVIDE_BY_ZERO: u32 = 0xC000_0094;
const EXCEPTION_STACK_OVERFLOW: u32 = 0xC000_00FD;
const MAX_NATIVE_FRAMES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AccessViolationInfo {
    pub(crate) operation: String,
    pub(crate) target_address: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RegisterSnapshot {
    pub(crate) rip: String,
    pub(crate) rsp: String,
    pub(crate) rbp: String,
    pub(crate) rax: String,
    pub(crate) rcx: String,
    pub(crate) rdx: String,
    pub(crate) r8: String,
    pub(crate) r9: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NativeFrame {
    pub(crate) address: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) module_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) rva: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct CrashReport {
    pub(crate) timestamp_ms: u64,
    pub(crate) kind: String,
    pub(crate) code: String,
    pub(crate) address: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) module_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) module_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) module_base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) rva: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) access_violation: Option<AccessViolationInfo>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) registers: Option<RegisterSnapshot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) native_frames: Vec<NativeFrame>,
    pub(crate) thread_id: u32,
    #[serde(default)]
    pub(crate) pid: u32,
    #[serde(default)]
    pub(crate) generation: u64,
    #[serde(default)]
    pub(crate) build: String,
    pub(crate) message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) backtrace: Option<String>,
    #[serde(default)]
    pub(crate) first_chance: bool,
    pub(crate) recent_logs: Vec<super::LogSnapshot>,
}

struct ModuleLocation {
    name: String,
    path: String,
    base: usize,
    rva: usize,
}

struct CrashState {
    report_path: Option<PathBuf>,
    veh_handle: usize,
}

static CRASH_STATE: Mutex<CrashState> = Mutex::new(CrashState {
    report_path: None,
    veh_handle: 0,
});
static PANIC_HOOK_INSTALLED: OnceLock<()> = OnceLock::new();
static CAPTURING: AtomicBool = AtomicBool::new(false);

pub(crate) fn install(data_dir: Option<&Path>) {
    let report_path = data_dir.map(|dir| dir.join(CRASH_FILE));
    if let Ok(mut state) = CRASH_STATE.lock() {
        state.report_path = report_path;
        if state.veh_handle == 0 && state.report_path.is_some() {
            let handle = unsafe { AddVectoredExceptionHandler(1, Some(veh_handler)) };
            state.veh_handle = handle as usize;
        }
    }

    PANIC_HOOK_INSTALLED.get_or_init(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            record_panic(info);
            previous(info);
        }));
    });
}

pub(crate) fn uninstall() {
    let handle = if let Ok(mut state) = CRASH_STATE.lock() {
        let handle = state.veh_handle;
        state.veh_handle = 0;
        state.report_path = None;
        handle
    } else {
        0
    };
    if handle != 0 {
        unsafe {
            RemoveVectoredExceptionHandler(handle as *mut c_void);
        }
    }
}

pub(crate) fn report_path() -> Option<PathBuf> {
    CRASH_STATE.try_lock().ok()?.report_path.clone()
}

pub(crate) fn latest_report() -> Result<Option<CrashReport>, String> {
    let path = CRASH_STATE
        .lock()
        .map_err(|_| "Crash state lock poisoned".to_owned())?
        .report_path
        .clone();
    let Some(path) = path else {
        return Ok(None);
    };
    read_report_from(&path)
}

fn read_report_from(path: &Path) -> Result<Option<CrashReport>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(path).map_err(|e| format!("Failed to read crash report: {e}"))?;
    let report =
        serde_json::from_str(&text).map_err(|e| format!("Failed to parse crash report: {e}"))?;
    Ok(Some(report))
}

struct CaptureGuard;

impl CaptureGuard {
    fn start() -> Option<Self> {
        CAPTURING
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .ok()?;
        Some(Self)
    }
}

impl Drop for CaptureGuard {
    fn drop(&mut self) {
        CAPTURING.store(false, Ordering::Release);
    }
}

fn write_report_to(path: &Path, report: &CrashReport) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_vec_pretty(report).map_err(std::io::Error::other)?;
    crate::fs_util::replace_file(path, &json)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

fn resolve_module_location(address: usize) -> Option<ModuleLocation> {
    if address == 0 {
        return None;
    }
    let mut module = HMODULE::default();
    let ok = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(address as *const u16),
            &mut module,
        )
    };
    if ok.is_err() || module.0.is_null() {
        return None;
    }
    let mut buf = [0u16; 512];
    let len = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    if len == 0 || len >= buf.len() {
        return None;
    }
    let path = String::from_utf16_lossy(&buf[..len]);
    let name = Path::new(&path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.clone());
    let base = module.0 as usize;
    Some(ModuleLocation {
        name,
        path,
        base,
        rva: address.saturating_sub(base),
    })
}

fn capture_native_frames(skip: u32) -> Vec<NativeFrame> {
    let mut raw = [std::ptr::null_mut::<c_void>(); MAX_NATIVE_FRAMES];
    let count = unsafe { RtlCaptureStackBackTrace(skip, &mut raw, None) } as usize;
    raw[..count.min(MAX_NATIVE_FRAMES)]
        .iter()
        .filter_map(|&ptr| {
            let addr = ptr as usize;
            if addr == 0 {
                return None;
            }
            let loc = resolve_module_location(addr);
            Some(NativeFrame {
                address: format!("0x{addr:016X}"),
                module_name: loc.as_ref().map(|l| l.name.clone()),
                rva: loc.as_ref().map(|l| format!("0x{:X}", l.rva)),
            })
        })
        .collect()
}

fn capture_registers(info: *mut EXCEPTION_POINTERS) -> Option<RegisterSnapshot> {
    let ctx = unsafe { (*info).ContextRecord.as_ref()? };
    Some(RegisterSnapshot {
        rip: format!("0x{:016X}", ctx.Rip),
        rsp: format!("0x{:016X}", ctx.Rsp),
        rbp: format!("0x{:016X}", ctx.Rbp),
        rax: format!("0x{:016X}", ctx.Rax),
        rcx: format!("0x{:016X}", ctx.Rcx),
        rdx: format!("0x{:016X}", ctx.Rdx),
        r8: format!("0x{:016X}", ctx.R8),
        r9: format!("0x{:016X}", ctx.R9),
    })
}

fn format_access_violation(
    record: &windows::Win32::System::Diagnostics::Debug::EXCEPTION_RECORD,
) -> Option<AccessViolationInfo> {
    if record.ExceptionCode.0 as u32 != EXCEPTION_ACCESS_VIOLATION || record.NumberParameters < 2 {
        return None;
    }
    let op = match record.ExceptionInformation[0] {
        0 => "read".to_owned(),
        1 => "write".to_owned(),
        8 => "execute".to_owned(),
        other => format!("unknown({other})"),
    };
    Some(AccessViolationInfo {
        operation: op,
        target_address: format!("0x{:016X}", record.ExceptionInformation[1]),
    })
}

fn record_panic(info: &PanicHookInfo<'_>) {
    let Some(_guard) = CaptureGuard::start() else {
        return;
    };
    let Some(path) = report_path() else { return };
    let payload = if let Some(s) = info.payload().downcast_ref::<&str>() {
        (*s).to_owned()
    } else if let Some(s) = info.payload().downcast_ref::<String>() {
        s.clone()
    } else {
        "non-string panic payload".to_owned()
    };
    let location = info.location().map_or_else(String::new, |loc| {
        format!(" at {}:{}:{}", loc.file(), loc.line(), loc.column())
    });
    let report = CrashReport {
        timestamp_ms: now_ms(),
        kind: "panic".to_owned(),
        code: "panic".to_owned(),
        address: None,
        module_name: None,
        module_path: None,
        module_base: None,
        rva: None,
        access_violation: None,
        registers: None,
        native_frames: Vec::new(),
        thread_id: unsafe { GetCurrentThreadId() },
        pid: std::process::id(),
        generation: crate::core::reload_status().0,
        build: env!("RUSTIC_TRAINER_BUILD_DATE").to_owned(),
        message: format!("{payload}{location}"),
        backtrace: Some(std::backtrace::Backtrace::force_capture().to_string()),
        first_chance: false,
        recent_logs: super::recent_logs_snapshot(32),
    };
    let _ = write_report_to(&path, &report);
}

pub(crate) const fn is_fatal_exception_code(code: u32) -> bool {
    matches!(
        code,
        EXCEPTION_ACCESS_VIOLATION
            | EXCEPTION_ILLEGAL_INSTRUCTION
            | EXCEPTION_INT_DIVIDE_BY_ZERO
            | EXCEPTION_STACK_OVERFLOW
    )
}

unsafe extern "system" fn veh_handler(info: *mut EXCEPTION_POINTERS) -> i32 {
    const EXCEPTION_CONTINUE_SEARCH: i32 = 0;
    if info.is_null() {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let record = unsafe { (*info).ExceptionRecord };
    if record.is_null() {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let record_ref = unsafe { &*record };
    let code = record_ref.ExceptionCode.0 as u32;
    if !is_fatal_exception_code(code) {
        return EXCEPTION_CONTINUE_SEARCH;
    }
    let Some(_guard) = CaptureGuard::start() else {
        return EXCEPTION_CONTINUE_SEARCH;
    };
    let Some(path) = report_path() else {
        return EXCEPTION_CONTINUE_SEARCH;
    };
    let address = record_ref.ExceptionAddress as usize;
    let loc = resolve_module_location(address);
    let access_violation = format_access_violation(record_ref);
    let registers = capture_registers(info);
    // Avoid walking the stack when already out of stack space.
    let native_frames = if code == EXCEPTION_STACK_OVERFLOW {
        Vec::new()
    } else {
        capture_native_frames(1)
    };
    let location_summary = loc
        .as_ref()
        .map(|l| format!(" at {}+0x{:X}", l.name, l.rva))
        .unwrap_or_default();
    let av_summary = access_violation
        .as_ref()
        .map(|av| format!(" ({} {})", av.operation, av.target_address))
        .unwrap_or_default();
    let report = CrashReport {
        timestamp_ms: now_ms(),
        kind: "exception".to_owned(),
        code: format!("0x{code:08X}"),
        address: Some(format!("0x{address:016X}")),
        module_name: loc.as_ref().map(|l| l.name.clone()),
        module_path: loc.as_ref().map(|l| l.path.clone()),
        module_base: loc.as_ref().map(|l| format!("0x{:016X}", l.base)),
        rva: loc.as_ref().map(|l| format!("0x{:X}", l.rva)),
        access_violation,
        registers,
        native_frames,
        thread_id: unsafe { GetCurrentThreadId() },
        pid: std::process::id(),
        generation: crate::core::reload_status().0,
        build: env!("RUSTIC_TRAINER_BUILD_DATE").to_owned(),
        message: format!(
            "First-chance Windows exception 0x{code:08X}{location_summary}{av_summary}"
        ),
        backtrace: None,
        first_chance: true,
        recent_logs: super::recent_logs_snapshot(32),
    };
    let _ = write_report_to(&path, &report);
    EXCEPTION_CONTINUE_SEARCH
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Diagnostics::Debug::RaiseException;
    use windows::Win32::System::Threading::ExitProcess;

    #[test]
    fn windows_exception_report_is_readable_in_new_process() {
        const PROBE_DIR: &str = "RE4R_TEST_VEH_PROBE_DIR";
        const CAPTURE_PID: &str = "RE4R_TEST_VEH_CAPTURE_PID";
        const EXCEPTION_EXIT: u32 = 77;
        const LOG_MESSAGE: &str = "trainer Windows exception capture probe";

        unsafe extern "system" fn exit_after_capture(info: *mut EXCEPTION_POINTERS) -> i32 {
            if let Some(info) = unsafe { info.as_ref() }
                && let Some(record) = unsafe { info.ExceptionRecord.as_ref() }
                && record.ExceptionCode.0 as u32 == EXCEPTION_ILLEGAL_INSTRUCTION
            {
                unsafe { ExitProcess(EXCEPTION_EXIT) }
            }
            0 // EXCEPTION_CONTINUE_SEARCH
        }

        if let Some(directory) = std::env::var_os(PROBE_DIR) {
            let directory = Path::new(&directory);
            if let Ok(capture_pid) = std::env::var(CAPTURE_PID) {
                install(Some(directory));
                let report = latest_report()
                    .unwrap()
                    .expect("persisted exception report");
                assert_eq!(report.pid, capture_pid.parse::<u32>().unwrap());
                assert_ne!(report.pid, std::process::id());
                assert_eq!(report.kind, "exception");
                assert_eq!(report.code, "0xC000001D");
                assert!(report.first_chance);
                assert!(
                    report
                        .address
                        .is_some_and(|addr| addr != "0x0000000000000000")
                );
                assert!(report.module_name.is_some());
                assert!(report.module_path.is_some());
                assert!(report.module_base.is_some());
                assert!(report.rva.is_some());
                assert!(report.registers.is_some());
                assert!(!report.native_frames.is_empty());
                assert_ne!(report.thread_id, 0);
                assert!(
                    report
                        .recent_logs
                        .iter()
                        .any(|log| log.message == LOG_MESSAGE)
                );
                uninstall();
                return;
            }

            super::super::initialize(None).expect("initialize isolated Trainer logger");
            install(Some(directory));
            log::info!(target: super::super::TRAINER_LOG_TARGET, "{LOG_MESSAGE}");
            // Let the Trainer's registered VEH run first, then exit without invoking WER.
            let fallback = unsafe { AddVectoredExceptionHandler(0, Some(exit_after_capture)) };
            assert!(!fallback.is_null());
            unsafe { RaiseException(EXCEPTION_ILLEGAL_INSTRUCTION, 0, None) };
            panic!("exception should exit the child");
        }

        let directory =
            std::env::temp_dir().join(format!("re4r_veh_test_{}_{}", std::process::id(), now_ms()));
        let mut probe = std::process::Command::new(std::env::current_exe().unwrap());
        probe
            .args([
                "--exact",
                "debug::crash::tests::windows_exception_report_is_readable_in_new_process",
            ])
            .env(PROBE_DIR, &directory);
        let mut capture = probe.spawn().expect("launch isolated VEH probe");
        let capture_pid = capture.id();
        assert_eq!(
            capture.wait().expect("wait for VEH probe").code(),
            Some(EXCEPTION_EXIT as i32)
        );
        let reader = probe
            .env(CAPTURE_PID, capture_pid.to_string())
            .output()
            .expect("launch exception report reader");
        assert!(
            reader.status.success(),
            "{}{}",
            String::from_utf8_lossy(&reader.stdout),
            String::from_utf8_lossy(&reader.stderr)
        );
        let _ = fs::remove_file(directory.join(CRASH_FILE));
        let _ = fs::remove_dir(&directory);
    }

    #[test]
    fn controlled_panic_persists_report_across_process_exit() {
        const CHILD_DIR: &str = "RE4R_TEST_CRASH_REPORT_DIR";
        if let Some(dir) = std::env::var_os(CHILD_DIR) {
            install(Some(Path::new(&dir)));
            let panic = std::panic::catch_unwind(|| panic!("trainer crash capture probe"));
            assert!(panic.is_err());
            uninstall();
            return;
        }
        let directory =
            std::env::temp_dir().join(format!("re4r_panic_test_{}", std::process::id()));
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "debug::crash::tests::controlled_panic_persists_report_across_process_exit",
            ])
            .env(CHILD_DIR, &directory)
            .output()
            .expect("run isolated panic probe");
        assert!(
            child.status.success(),
            "{}",
            String::from_utf8_lossy(&child.stderr)
        );
        let report = read_report_from(&directory.join(CRASH_FILE))
            .unwrap()
            .unwrap();
        assert_eq!(report.kind, "panic");
        assert_ne!(report.pid, std::process::id());
        assert!(report.message.contains("trainer crash capture probe"));
        assert!(report.backtrace.is_some_and(|stack| !stack.is_empty()));
        let _ = fs::remove_dir_all(&directory);
    }

    #[test]
    fn resolve_module_location_maps_own_function_to_module_and_rva() {
        let addr = resolve_module_location as *const () as usize;
        let loc = resolve_module_location(addr).expect("resolve current test binary module");
        assert!(!loc.name.is_empty());
        assert!(loc.path.ends_with(&loc.name));
        assert!(loc.base > 0);
        assert!(loc.rva > 0);
        assert_eq!(loc.base + loc.rva, addr);
        assert!(resolve_module_location(0).is_none());
    }

    #[test]
    fn fatal_exception_filter_ignores_cpp_and_debugger_noise() {
        assert!(is_fatal_exception_code(EXCEPTION_ACCESS_VIOLATION));
        assert!(is_fatal_exception_code(EXCEPTION_ILLEGAL_INSTRUCTION));
        assert!(is_fatal_exception_code(EXCEPTION_INT_DIVIDE_BY_ZERO));
        assert!(is_fatal_exception_code(EXCEPTION_STACK_OVERFLOW));

        // C++ EH, OutputDebugString, SetThreadName
        assert!(!is_fatal_exception_code(0xE06D_7363));
        assert!(!is_fatal_exception_code(0x4001_0006));
        assert!(!is_fatal_exception_code(0x406D_1388));
    }

    #[test]
    fn crash_report_round_trips_through_disk() {
        let dir = std::env::temp_dir().join(format!("re4r_crash_test_{}", std::process::id()));
        let path = dir.join(CRASH_FILE);
        let report = CrashReport {
            timestamp_ms: 123_456,
            kind: "panic".to_owned(),
            code: "panic".to_owned(),
            address: Some("0x00007FF000001234".to_owned()),
            module_name: Some("re4.exe".to_owned()),
            module_path: Some("D:\\Games\\RE4\\re4.exe".to_owned()),
            module_base: Some("0x00007FF000000000".to_owned()),
            rva: Some("0x1234".to_owned()),
            access_violation: Some(AccessViolationInfo {
                operation: "read".to_owned(),
                target_address: "0x0000000000000020".to_owned(),
            }),
            registers: None,
            native_frames: vec![NativeFrame {
                address: "0x00007FF000001234".to_owned(),
                module_name: Some("re4.exe".to_owned()),
                rva: Some("0x1234".to_owned()),
            }],
            thread_id: 42,
            pid: 1,
            generation: 3,
            build: "test".to_owned(),
            message: "test panic".to_owned(),
            backtrace: None,
            first_chance: false,
            recent_logs: vec![super::super::LogSnapshot {
                seq: 1,
                level: "info".to_owned(),
                message: "hello".to_owned(),
            }],
        };
        write_report_to(&path, &report).expect("write crash report");
        let loaded = read_report_from(&path)
            .expect("read crash report")
            .expect("report present");
        assert_eq!(loaded, report);
        let _ = fs::remove_dir_all(&dir);
    }
}
