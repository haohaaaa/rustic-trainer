#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
mod windows_picker {
    use std::io::{self, Read, Write};
    use std::process::ExitCode;

    use windows::Win32::Foundation::ERROR_CANCELLED;
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
    use windows::Win32::UI::Shell::{
        FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_NOCHANGEDIR, FOS_PATHMUSTEXIST,
        FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    use windows::core::w;

    pub fn run() -> ExitCode {
        let (text, exit) = match request_path() {
            Ok(path) => (path.unwrap_or_default(), ExitCode::SUCCESS),
            Err(error) => (error.to_string(), ExitCode::FAILURE),
        };
        if io::stdout().lock().write_all(text.as_bytes()).is_err() {
            return ExitCode::FAILURE;
        }
        exit
    }

    fn request_path() -> Result<Option<String>, Box<dyn std::error::Error>> {
        let mut args = std::env::args_os().skip(1);
        let folder = match args.next().as_deref() {
            Some(value) if value == "folder" => true,
            Some(value) if value == "zip" => false,
            _ => return Err("Expected ZIP or folder picker mode.".into()),
        };
        if args.next().is_some() {
            return Err("Expected a single picker mode.".into());
        }
        // Wait for Trainer to release capture and grant foreground access.
        let mut start = [0];
        io::stdin().lock().read_exact(&mut start)?;
        if start != [1] {
            return Err("Path picker did not receive a start signal.".into());
        }

        struct ComApartment;
        impl Drop for ComApartment {
            fn drop(&mut self) {
                unsafe { CoUninitialize() };
            }
        }
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.ok()?;
        let _apartment = ComApartment;
        Ok(show_dialog(folder)?)
    }

    fn show_dialog(folder: bool) -> windows::core::Result<Option<String>> {
        // The picker owns its dialog independently of the game window.
        unsafe {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let options = FOS_FORCEFILESYSTEM | FOS_NOCHANGEDIR | FOS_PATHMUSTEXIST;
            if folder {
                dialog.SetOptions(options | FOS_PICKFOLDERS)?;
                dialog.SetTitle(w!("Choose a pack folder"))?;
            } else {
                dialog.SetOptions(options | FOS_FILEMUSTEXIST)?;
                dialog.SetTitle(w!("Choose a pack ZIP"))?;
                dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                    pszName: w!("ZIP files"),
                    pszSpec: w!("*.zip"),
                }])?;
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
}

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
fn main() -> std::process::ExitCode {
    windows_picker::run()
}

#[cfg(not(all(target_os = "windows", target_arch = "x86_64")))]
fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}
