use std::path::Path;
use std::thread::{self, JoinHandle};

use windows::Win32::Foundation::{ERROR_CANCELLED, HWND};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS,
    FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
};
use windows::Win32::UI::WindowsAndMessaging::{ClipCursor, GetForegroundWindow};
use windows::core::w;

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
    thread: Option<JoinHandle<Result<Option<String>, String>>>,
}

impl PickerJob {
    fn is_finished(&self) -> bool {
        self.thread
            .as_ref()
            .is_none_or(JoinHandle::is_finished)
    }
}

impl Drop for PickerJob {
    fn drop(&mut self) {
        // `ready_to_unload` waits for `is_finished()`; joining here ensures the OS
        // thread has exited its entry point before `FreeLibrary` unloads the Core DLL.
        if let Some(thread) = self.thread.take()
            && thread.is_finished()
        {
            let _ = thread.join();
        }
    }
}

impl PackPathPicker {
    pub(super) fn is_open(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn ready_to_unload(&self) -> bool {
        self.job.as_ref().is_none_or(PickerJob::is_finished)
    }

    pub(super) fn open(&mut self, parent: HWND, kind: PackPathKind) {
        if self.is_open() {
            return;
        }
        self.error = None;
        unsafe {
            if GetForegroundWindow() == parent {
                let _ = ReleaseCapture();
                let _ = ClipCursor(None);
            }
        }
        match thread::Builder::new()
            .name("re4r-pack-picker".to_owned())
            .spawn(move || request_path(kind))
        {
            Ok(thread) => {
                self.job = Some(PickerJob {
                    thread: Some(thread),
                });
            }
            Err(error) => self.error = Some(error.to_string()),
        }
    }

    pub(super) fn poll(&mut self) {
        if !self.job.as_ref().is_some_and(PickerJob::is_finished) {
            return;
        }
        let Some(mut job) = self.job.take() else {
            return;
        };
        let result = match job.thread.take().expect("picker thread").join() {
            Ok(result) => result,
            Err(_) => Err("Path picker stopped unexpectedly.".to_owned()),
        };
        match result {
            Ok(Some(path)) => self.path = path,
            Ok(None) => (),
            Err(error) => self.error = Some(error),
        }
    }
}

fn request_path(kind: PackPathKind) -> Result<Option<String>, String> {
    struct ComApartment;
    impl Drop for ComApartment {
        fn drop(&mut self) {
            unsafe { CoUninitialize() };
        }
    }

    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }
        .ok()
        .map_err(|error| error.to_string())?;
    let _apartment = ComApartment;

    let selected = show_dialog(kind).map_err(|error| error.to_string())?;
    validate_selected_path(kind, selected)
}

fn validate_selected_path(
    kind: PackPathKind,
    selected: Option<String>,
) -> Result<Option<String>, String> {
    let Some(path) = selected else {
        return Ok(None);
    };
    if matches!(kind, PackPathKind::Zip) && !crate::pack::is_zip_path(Path::new(&path)) {
        return Err("Choose a ZIP file.".to_owned());
    }
    Ok(Some(path))
}

fn show_dialog(kind: PackPathKind) -> windows::core::Result<Option<String>> {
    // Run unowned on a dedicated STA thread so the game window's message loop
    // is never cross-thread disabled by a modal owner.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
        let options = FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_PATHMUSTEXIST;
        match kind {
            PackPathKind::Folder => {
                dialog.SetOptions(options | FOS_PICKFOLDERS)?;
                dialog.SetTitle(w!("Choose a pack folder"))?;
            }
            PackPathKind::Zip => {
                dialog.SetOptions(options | FOS_FILEMUSTEXIST)?;
                dialog.SetTitle(w!("Choose a pack ZIP"))?;
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: w!("ZIP files"),
                    pszSpec: w!("*.zip"),
                }])?;
            }
        }
        match dialog.Show(None) {
            Ok(()) => (),
            Err(error) if error.code() == ERROR_CANCELLED.to_hresult() => return Ok(None),
            Err(error) => return Err(error),
        }
        let result = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = result.to_string();
        CoTaskMemFree(Some(result.0.cast()));
        Ok(Some(path?))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn ready_to_unload_waits_for_picker_thread_exit() {
        let (tx, rx) = mpsc::channel();
        let thread = thread::spawn(move || {
            let _ = rx.recv();
            Ok(Some("C:\\packs\\demo.zip".to_owned()))
        });
        let mut picker = PackPathPicker {
            job: Some(PickerJob {
                thread: Some(thread),
            }),
            ..Default::default()
        };

        assert!(picker.is_open());
        assert!(!picker.ready_to_unload());

        tx.send(()).unwrap();
        while !picker.ready_to_unload() {
            thread::yield_now();
        }
        picker.poll();
        assert!(!picker.is_open());
        assert_eq!(picker.path, "C:\\packs\\demo.zip");
        assert_eq!(picker.error, None);
    }

    #[test]
    fn validate_selected_path_rejects_non_zip_for_zip_mode() {
        assert_eq!(
            validate_selected_path(PackPathKind::Zip, Some("C:\\packs\\demo.txt".to_owned())),
            Err("Choose a ZIP file.".to_owned())
        );
        assert_eq!(
            validate_selected_path(PackPathKind::Zip, Some("C:\\packs\\demo.ZIP".to_owned())),
            Ok(Some("C:\\packs\\demo.ZIP".to_owned()))
        );
        assert_eq!(
            validate_selected_path(PackPathKind::Folder, Some("C:\\packs\\demo".to_owned())),
            Ok(Some("C:\\packs\\demo".to_owned()))
        );
        assert_eq!(validate_selected_path(PackPathKind::Zip, None), Ok(None));
    }
}
