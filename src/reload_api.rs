use std::ffi::c_void;
use std::path::{Path, PathBuf};

pub(crate) const RELOAD_ABI: u32 = 2;
pub(crate) const CORE_PATH: &str = "reframework/data/rustic-trainer/core/rustic_trainer_core.dll";

pub(crate) fn staged_core_path(source: &Path) -> PathBuf {
    source.with_file_name("rustic_trainer_core.next.dll")
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct HostApi {
    pub request_reload: extern "C" fn() -> bool,
    pub generation: extern "C" fn() -> u64,
    pub status: extern "C" fn() -> ReloadStatus,
    pub previous_unloaded: extern "C" fn() -> bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(feature = "loader"), allow(dead_code))]
#[repr(u32)]
pub(crate) enum ReloadStatus {
    Inactive,
    Requested,
    Preparing,
    Active,
    CandidateRejected,
    CleanupTimedOut,
    RolledBack,
    StartFailed,
}

#[cfg(not(feature = "loader"))]
impl ReloadStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::Inactive => "inactive",
            Self::Requested => "requested",
            Self::Preparing => "preparing",
            Self::Active => "active",
            Self::CandidateRejected => "candidate_rejected",
            Self::CleanupTimedOut => "cleanup_timed_out",
            Self::RolledBack => "rolled_back",
            Self::StartFailed => "start_failed",
        }
    }
}

#[derive(Clone, Copy)]
#[repr(C)]
pub(crate) struct CoreApi {
    pub abi: u32,
    pub size: u32,
    pub start: unsafe extern "C" fn(*const c_void, HostApi) -> bool,
    // Called at UpdateBehavior with ordinary callbacks paused.
    pub prepare_reload: extern "C" fn() -> bool,
    pub cancel_reload: extern "C" fn(),
    // Called with no callbacks in flight; must join workers before returning.
    pub shutdown: extern "C" fn(),
    pub on_update: extern "C" fn(),
    pub on_late_update: extern "C" fn(),
    pub on_pre_begin_rendering: extern "C" fn(),
    pub on_present: extern "C" fn(),
    pub on_device_reset: extern "C" fn(),
    pub on_message: extern "C" fn(*mut c_void, u32, u64, i64) -> bool,
}
