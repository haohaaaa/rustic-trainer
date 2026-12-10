use std::fs::File;
use std::io::{self, Read, Seek, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ClipCursor, GetForegroundWindow,
};

#[derive(Clone, Copy)]
pub(super) enum PackPathKind {
    Zip,
    Folder,
}

#[derive(Default)]
pub(super) struct PackPathPicker {
    pub(super) path: String,
    pub(super) error: Option<String>,
    job: Option<PickerJob>,
}

struct PickerJob {
    child: Child,
    output: File,
    kind: PackPathKind,
}

impl Drop for PickerJob {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) && self.child.kill().is_ok() {
            let _ = self.child.wait();
        }
    }
}

impl PackPathPicker {
    pub(super) fn is_open(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn open(&mut self, parent: HWND, kind: PackPathKind) {
        if self.is_open() {
            return;
        }
        self.error = None;
        match Self::launch(parent, kind) {
            Ok(job) => self.job = Some(job),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.error =
                    Some("Update Trainer from the full ZIP to install the path picker.".to_owned());
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    fn launch(parent: HWND, kind: PackPathKind) -> io::Result<PickerJob> {
        let game = std::env::current_exe()?;
        let core = game
            .parent()
            .ok_or(io::ErrorKind::NotFound)?
            .join(crate::reload_api::CORE_PATH);
        let executable = core.with_file_name("re4r-pack-picker.exe");
        let output = tempfile::tempfile()?;
        let child = Command::new(executable)
            .arg(match kind {
                PackPathKind::Zip => "zip",
                PackPathKind::Folder => "folder",
            })
            .stdin(Stdio::piped())
            .stdout(output.try_clone()?)
            .stderr(Stdio::null())
            .spawn()?;
        let mut job = PickerJob {
            child,
            output,
            kind,
        };
        unsafe {
            if GetForegroundWindow() == parent {
                let _ = ReleaseCapture();
                let _ = ClipCursor(None);
                let _ = AllowSetForegroundWindow(job.child.id());
            }
        }
        job.child
            .stdin
            .take()
            .expect("piped picker stdin")
            .write_all(&[1])?;
        Ok(job)
    }

    pub(super) fn poll(&mut self) {
        let Some(job) = self.job.as_mut() else { return };
        let result = match job.child.try_wait() {
            Ok(None) => return,
            Ok(Some(status)) => job.read_result(status.success()),
            Err(error) => Err(error.to_string()),
        };
        self.job = None;
        match result {
            Ok(Some(path)) => self.path = path,
            Ok(None) => (),
            Err(error) => self.error = Some(error),
        }
    }
}

impl PickerJob {
    fn read_result(&mut self, success: bool) -> Result<Option<String>, String> {
        let mut text = String::new();
        self.output
            .rewind()
            .and_then(|()| self.output.read_to_string(&mut text))
            .map_err(|error| error.to_string())?;
        if !success {
            return Err(if text.is_empty() {
                "Path picker stopped unexpectedly.".to_owned()
            } else {
                text
            });
        }
        if text.is_empty() {
            return Ok(None);
        }
        if matches!(self.kind, PackPathKind::Zip) && !crate::pack::is_zip_path(Path::new(&text)) {
            return Err("Choose a ZIP file.".to_owned());
        }
        Ok(Some(text))
    }
}
