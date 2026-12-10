use std::{mem::size_of_val, ptr};

use egui::{Context, Id, OutputCommand, Ui};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::core::{Error, Result};

const FEEDBACK_SECONDS: f64 = 3.0;

fn feedback_id() -> Id {
    Id::unique("trainer_clipboard_feedback")
}

pub(super) fn apply_commands(
    ctx: &Context,
    window: HWND,
    commands: &[OutputCommand],
) -> Result<()> {
    let Some(text) = commands.iter().rev().find_map(|command| match command {
        OutputCommand::CopyText(text) => Some(text.as_str()),
        _ => None,
    }) else {
        return Ok(());
    };
    let result = copy_text(window, text);
    let expires = ctx.input(|input| input.time) + FEEDBACK_SECONDS;
    ctx.data_mut(|data| data.insert_temp(feedback_id(), (expires, result.is_ok())));
    result
}

pub(crate) fn show_feedback(ui: &mut Ui) {
    let now = ui.ctx().input(|input| input.time);
    if let Some((expires, copied)) = ui
        .ctx()
        .data(|data| data.get_temp::<(f64, bool)>(feedback_id()))
        && now < expires
    {
        ui.label(if copied { "Copied" } else { "Copy failed" });
    }
}

struct Clipboard;

impl Drop for Clipboard {
    fn drop(&mut self) {
        // This guard exists only after OpenClipboard succeeds on this thread.
        let _ = unsafe { CloseClipboard() };
    }
}

struct ClipboardMemory(HGLOBAL);

impl Drop for ClipboardMemory {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            // A successful SetClipboardData relinquishes the handle before this guard drops.
            let _ = unsafe { GlobalFree(Some(self.0)) };
        }
    }
}

fn copy_text(window: HWND, text: &str) -> Result<()> {
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    let mut memory =
        ClipboardMemory(unsafe { GlobalAlloc(GMEM_MOVEABLE, size_of_val(&text[..])) }?);
    let buffer = unsafe { GlobalLock(memory.0) }.cast::<u16>();
    if buffer.is_null() {
        return Err(Error::from_thread());
    }
    // GlobalAlloc reserved exactly text.len() UTF-16 code units.
    unsafe {
        ptr::copy_nonoverlapping(text.as_ptr(), buffer, text.len());
        let _ = GlobalUnlock(memory.0);
        OpenClipboard(Some(window))?;
    }
    let _clipboard = Clipboard;
    unsafe {
        EmptyClipboard()?;
        SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(memory.0.0)))?;
    }
    memory.0 = HGLOBAL::default();
    Ok(())
}

pub(crate) fn read_text(window: HWND) -> Option<String> {
    unsafe { OpenClipboard(Some(window)).ok()? };
    let _clipboard = Clipboard;
    let handle = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT.0)).ok()? };
    if handle.0.is_null() {
        return None;
    }
    let hglobal = HGLOBAL(handle.0);
    let ptr = unsafe { GlobalLock(hglobal) }.cast::<u16>();
    if ptr.is_null() {
        return None;
    }
    let mut len = 0usize;
    while len < 65_536 {
        if unsafe { *ptr.add(len) } == 0 {
            break;
        }
        len += 1;
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    let text = String::from_utf16_lossy(slice);
    let _ = unsafe { GlobalUnlock(hglobal) };
    (!text.is_empty()).then_some(text)
}
