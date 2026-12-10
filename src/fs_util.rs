//! Atomic file replacement helpers for Windows.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION};
use windows::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};
use windows::core::PCWSTR;

static SEQUENCE: AtomicU64 = AtomicU64::new(0);

fn create_temp(path: &Path) -> io::Result<(PathBuf, fs::File)> {
    let dir = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("file");
    let pid = std::process::id();
    loop {
        let seq = SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!(".{file_name}.{pid}.{seq}.tmp"));
        match OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(file) => return Ok((temp, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
}

/// Atomically replaces `path` with `content`, retrying transient Windows
/// sharing/access locks (e.g. from Defender, indexers, or short-lived readers).
pub(crate) fn replace_file(path: &Path, content: &[u8]) -> io::Result<()> {
    let (temp, mut file) = create_temp(path)?;
    let write_result = file.write_all(content).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = write_result {
        let _ = fs::remove_file(&temp);
        return Err(error);
    }

    let from: Vec<u16> = temp.as_os_str().encode_wide().chain([0]).collect();
    let to: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    for attempt in 0..5 {
        let result = unsafe {
            MoveFileExW(
                PCWSTR(from.as_ptr()),
                PCWSTR(to.as_ptr()),
                MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
            )
        };
        match result {
            Ok(()) => return Ok(()),
            Err(error)
                if attempt < 4
                    && (error.code() == ERROR_SHARING_VIOLATION.to_hresult()
                        || error.code() == ERROR_ACCESS_DENIED.to_hresult()) =>
            {
                std::thread::sleep(Duration::from_millis(10));
            }
            Err(error) => {
                let _ = fs::remove_file(&temp);
                return Err(io::Error::other(error));
            }
        }
    }
    unreachable!("loop returns on final attempt")
}
