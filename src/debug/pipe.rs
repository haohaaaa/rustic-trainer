use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::MetadataExt;
use std::path::Path;
use std::ptr;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL,
    INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::Security::{
    DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, GetTokenInformation,
    PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_GROUPS,
    TOKEN_QUERY, TokenLogonSid,
};
use windows::Win32::Storage::FileSystem::{
    CreateDirectoryW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_FIRST_PIPE_INSTANCE,
    FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, OpenProcessToken, WaitForSingleObject,
};
use windows::core::{BOOL, PCWSTR, PWSTR};

pub(super) const NAME: &str = r"\\.\pipe\rustic-trainer-debug";
const MAX_FRAME: usize = 512 * 1024;
const CLIENT_TIMEOUT: Duration = Duration::from_secs(3);

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain([0]).collect()
}

pub(super) struct Access {
    pipe: Descriptor,
    directory: Descriptor,
}

impl Access {
    pub(super) fn for_current_logon() -> io::Result<Self> {
        let sid = logon_sid()?;
        Ok(Self {
            pipe: Descriptor::new(&format!("D:P(A;;GRGW;;;{sid})"))?,
            // The owner can inspect and reapply the directory & child ACLs after a new logon
            // (READ_CONTROL | WRITE_DAC | FILE_READ_ATTRIBUTES = 0x00060080, inherited via OICI),
            // while file data read/write remains restricted strictly to the current logon SID.
            directory: Descriptor::new(&format!("D:P(A;OICI;GA;;;{sid})(A;OICI;0x00060080;;;OW)"))?,
        })
    }

    pub(super) fn protect_directory(&self, path: &Path) -> io::Result<()> {
        let mut path_wide = wide(path);
        let attributes = self.directory.attributes();
        match unsafe { CreateDirectoryW(PCWSTR(path_wide.as_ptr()), Some(&attributes)) } {
            Ok(()) => return Ok(()),
            Err(err) if err.code() == ERROR_ALREADY_EXISTS.to_hresult() => {}
            Err(err) => return Err(io::Error::other(err)),
        }
        let metadata = path.symlink_metadata()?;
        if !metadata.is_dir() || metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 {
            return Err(io::Error::other("IPC path is not an ordinary directory"));
        }
        let mut present = BOOL::default();
        let mut defaulted = BOOL::default();
        let mut acl = ptr::null_mut();
        unsafe {
            GetSecurityDescriptorDacl(self.directory.0, &mut present, &mut acl, &mut defaulted)
                .map_err(io::Error::other)?;
            if !present.as_bool() || acl.is_null() {
                return Err(io::Error::other("IPC directory ACL missing"));
            }
            SetNamedSecurityInfoW(
                PWSTR(path_wide.as_mut_ptr()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(acl),
                None,
            )
            .ok()
            .map_err(io::Error::other)
        }
    }
}

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Descriptor {
    fn new(sddl: &str) -> io::Result<Self> {
        let sddl: Vec<_> = sddl.encode_utf16().chain([0]).collect();
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR(sddl.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(io::Error::other)?;
        Ok(Self(descriptor))
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.0.0,
            bInheritHandle: false.into(),
        }
    }
}

impl Drop for Descriptor {
    fn drop(&mut self) {
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

fn logon_sid() -> io::Result<String> {
    let mut token = HANDLE::default();
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(io::Error::other)?;
    let token = Handle(token);
    let mut size = 0;
    let _ = unsafe { GetTokenInformation(token.0, TokenLogonSid, None, 0, &mut size) };
    if (size as usize) < size_of::<TOKEN_GROUPS>() {
        return Err(io::Error::other("Windows logon SID unavailable"));
    }
    let mut data = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
    unsafe {
        GetTokenInformation(
            token.0,
            TokenLogonSid,
            Some(data.as_mut_ptr().cast::<c_void>()),
            size,
            &mut size,
        )
    }
    .map_err(io::Error::other)?;
    // The token query returned an aligned TOKEN_GROUPS with space for its first entry.
    let groups = unsafe { &*data.as_ptr().cast::<TOKEN_GROUPS>() };
    if groups.GroupCount != 1 {
        return Err(io::Error::other("Windows logon SID unavailable"));
    }
    let mut sid = PWSTR::null();
    unsafe { ConvertSidToStringSidW(groups.Groups[0].Sid, &mut sid) }.map_err(io::Error::other)?;
    let value = unsafe { sid.to_string() }.map_err(io::Error::other);
    unsafe { LocalFree(Some(HLOCAL(sid.0.cast()))) };
    value
}

pub(super) fn new_session_id() -> io::Result<String> {
    use std::fmt::Write;

    let mut bytes = [0u8; 16];
    unsafe { BCryptGenRandom(None, &mut bytes, BCRYPT_USE_SYSTEM_PREFERRED_RNG) }
        .ok()
        .map_err(io::Error::other)?;
    Ok(bytes
        .iter()
        .fold(String::with_capacity(32), |mut id, byte| {
            let _ = write!(id, "{byte:02x}");
            id
        }))
}

pub(super) struct Pipe(Handle);

impl Pipe {
    pub(super) fn open(name: &str, access: &Access) -> io::Result<Self> {
        let name: Vec<_> = name.encode_utf16().chain([0]).collect();
        let attributes = access.pipe.attributes();
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR(name.as_ptr()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_FIRST_PIPE_INSTANCE | FILE_FLAG_OVERLAPPED,
                PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                16 * 1024,
                16 * 1024,
                0,
                Some(&attributes),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(Handle(handle)))
    }

    pub(super) fn exchange(
        &self,
        tick: &mut impl FnMut(Option<&[u8]>) -> Option<Vec<u8>>,
    ) -> io::Result<()> {
        let handle = self.0.0;
        let mut pump = || tick(None).is_some();
        let connected = self.complete(None, &mut pump, |operation, _| {
            let result = unsafe { ConnectNamedPipe(handle, Some(operation)) };
            match result {
                Err(error) if error.code() == ERROR_PIPE_CONNECTED.to_hresult() => Ok(()),
                result => result,
            }
        });
        if let Err(error) = connected {
            let _ = unsafe { DisconnectNamedPipe(handle) };
            return Err(error);
        }
        let request = self.read_frame(&mut pump);
        let result = request.and_then(|request| {
            if let Some(mut response) = tick(Some(&request))
                && !response.is_empty()
            {
                response.push(b'\n');
                let mut keep_running = || tick(None).is_some();
                self.send_frame(&response, &mut keep_running)?;
                // DisconnectNamedPipe discards unread bytes; wait for the client to close.
                let mut acknowledge = [0u8; 1];
                let _ = self.complete(
                    Some(Instant::now() + CLIENT_TIMEOUT),
                    &mut keep_running,
                    |operation, transferred| unsafe {
                        ReadFile(
                            handle,
                            Some(&mut acknowledge),
                            Some(transferred),
                            Some(operation),
                        )
                    },
                );
            }
            Ok(())
        });
        let _ = unsafe { DisconnectNamedPipe(handle) };
        result
    }

    fn read_frame(&self, tick: &mut impl FnMut() -> bool) -> io::Result<Vec<u8>> {
        let deadline = Instant::now() + CLIENT_TIMEOUT;
        let mut frame = Vec::new();
        let mut chunk = [0; 4096];
        loop {
            let count = self.complete(Some(deadline), tick, |operation, transferred| unsafe {
                ReadFile(
                    self.0.0,
                    Some(&mut chunk),
                    Some(transferred),
                    Some(operation),
                )
            })? as usize;
            if count == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let bytes = &chunk[..count];
            let end = bytes.iter().position(|&byte| byte == b'\n');
            let length = end.unwrap_or(count);
            if frame.len() + length > MAX_FRAME {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "RPC frame too large",
                ));
            }
            frame.extend_from_slice(&bytes[..length]);
            if end.is_some() {
                return Ok(frame);
            }
        }
    }

    fn send_frame(&self, mut frame: &[u8], tick: &mut impl FnMut() -> bool) -> io::Result<()> {
        let deadline = Instant::now() + CLIENT_TIMEOUT;
        while !frame.is_empty() {
            let count = self.complete(Some(deadline), tick, |operation, transferred| unsafe {
                WriteFile(self.0.0, Some(frame), Some(transferred), Some(operation))
            })?;
            if count == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            frame = &frame[count as usize..];
        }
        Ok(())
    }

    fn complete(
        &self,
        deadline: Option<Instant>,
        tick: &mut impl FnMut() -> bool,
        start: impl FnOnce(&mut OVERLAPPED, &mut u32) -> windows::core::Result<()>,
    ) -> io::Result<u32> {
        if !tick() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let event = Handle(
            unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.map_err(io::Error::other)?,
        );
        let mut operation = OVERLAPPED {
            hEvent: event.0,
            ..OVERLAPPED::default()
        };
        let mut transferred = 0;
        match start(&mut operation, &mut transferred) {
            Ok(()) => return Ok(transferred),
            Err(error) if error.code() == ERROR_IO_PENDING.to_hresult() => {}
            Err(error) => return Err(io::Error::other(error)),
        }

        let failure = loop {
            match unsafe { WaitForSingleObject(event.0, 25) } {
                WAIT_OBJECT_0 => {
                    return unsafe {
                        GetOverlappedResult(self.0.0, &operation, &mut transferred, false)
                    }
                    .map(|()| transferred)
                    .map_err(io::Error::other);
                }
                WAIT_TIMEOUT if deadline.is_some_and(|end| Instant::now() >= end) => {
                    break io::ErrorKind::TimedOut.into();
                }
                WAIT_TIMEOUT if !tick() => break io::ErrorKind::Interrupted.into(),
                WAIT_TIMEOUT => {}
                _ => break io::Error::last_os_error(),
            }
        };
        // Drain the canceled operation before dropping its event, buffer or OVERLAPPED.
        unsafe {
            let _ = CancelIoEx(self.0.0, Some(&operation));
            let _ = GetOverlappedResult(self.0.0, &operation, &mut transferred, true);
        }
        Err(failure)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};

    #[test]
    fn loopback_pipe_replies_across_reconnections() -> io::Result<()> {
        let name = format!("{NAME}-{}", new_session_id()?);
        let access = Access::for_current_logon()?;
        let pipe = Pipe::open(&name, &access)?;
        assert!(Pipe::open(&name, &access).is_err());
        let client = std::thread::spawn(move || -> io::Result<()> {
            for _ in 0..2 {
                let start = Instant::now();
                let mut file = loop {
                    match std::fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .open(&name)
                    {
                        Ok(file) => break file,
                        Err(error) if start.elapsed() >= CLIENT_TIMEOUT => return Err(error),
                        Err(_) => std::thread::sleep(Duration::from_millis(10)),
                    }
                };
                file.write_all(b"request\n")?;
                let mut response = String::new();
                BufReader::new(file).read_line(&mut response)?;
                assert_eq!(response, "reply\n");
            }
            Ok(())
        });
        let deadline = Instant::now() + CLIENT_TIMEOUT * 2;
        for _ in 0..2 {
            pipe.exchange(&mut |input| match input {
                Some(b"request") => Some(b"reply".to_vec()),
                Some(_) => panic!("Unexpected request"),
                None => (Instant::now() < deadline).then(Vec::new),
            })?;
        }
        client.join().expect("pipe client thread")
    }
}
