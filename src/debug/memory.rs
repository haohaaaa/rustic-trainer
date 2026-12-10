use std::ffi::c_void;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

use serde_json::{Value, json};
use windows::Win32::Foundation::HMODULE;
use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOACCESS, PAGE_PROTECTION_FLAGS, PAGE_READONLY,
    PAGE_READWRITE, PAGE_WRITECOPY, VirtualQuery,
};
use windows::Win32::System::ProcessStatus::{GetModuleInformation, MODULEINFO};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::PCWSTR;

const MAX_READ_SIZE: usize = 4096;
const MAX_AOB_RESULTS: usize = 64;
const MAX_AOB_PATTERN: usize = 512;
const SCAN_CHUNK: usize = 256 * 1024;

pub(crate) fn rpc_read(params: &Value) -> Result<Value, (i32, &'static str)> {
    let base = parse_address(params.get("address"))?;
    let offsets = parse_offsets(params.get("offsets"))?;
    let format = params
        .get("format")
        .and_then(Value::as_str)
        .unwrap_or("hex");
    let size = match params.get("size").and_then(Value::as_u64) {
        Some(n) if (1..=MAX_READ_SIZE as u64).contains(&n) => n as usize,
        Some(_) => return Err((-32602, "size must be in 1..=4096")),
        None => default_size_for_format(format)?,
    };

    let resolved = resolve_pointer_chain(base, &offsets)?;
    let bytes = read_bytes_safe(resolved, size)?;
    let value = format_bytes(&bytes, format)?;
    Ok(json!({
        "address": format!("0x{resolved:016X}"),
        "size": bytes.len(),
        "format": format,
        "value": value,
    }))
}

pub(crate) fn rpc_aob_scan(params: &Value) -> Result<Value, (i32, &'static str)> {
    let pattern_str = params
        .get("pattern")
        .and_then(Value::as_str)
        .ok_or((-32602, "pattern is required"))?;
    let pattern = parse_aob_pattern(pattern_str)?;
    let limit = match params.get("limit").and_then(Value::as_u64) {
        Some(n) if (1..=MAX_AOB_RESULTS as u64).contains(&n) => n as usize,
        Some(_) => return Err((-32602, "limit must be in 1..=64")),
        None => 16,
    };
    let module_name = params.get("module").and_then(Value::as_str);

    let (base, size) = module_bounds(module_name)?;
    let matches = scan_range_aob(base, size, &pattern, limit);
    let hex_matches: Vec<String> = matches
        .iter()
        .map(|addr| format!("0x{addr:016X}"))
        .collect();
    Ok(json!({
        "module": module_name.unwrap_or("<main>"),
        "module_base": format!("0x{base:016X}"),
        "module_size": size,
        "count": hex_matches.len(),
        "matches": hex_matches,
    }))
}

fn parse_address(value: Option<&Value>) -> Result<usize, (i32, &'static str)> {
    let Some(value) = value else {
        return Err((-32602, "address is required"));
    };
    if let Some(n) = value.as_u64() {
        return usize::try_from(n).map_err(|_| (-32602, "address out of range"));
    }
    if let Some(s) = value.as_str() {
        let trimmed = s.trim();
        let hex = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);
        return usize::from_str_radix(hex, 16).map_err(|_| (-32602, "invalid hex address"));
    }
    Err((-32602, "address must be an integer or hex string"))
}

fn parse_offsets(value: Option<&Value>) -> Result<Vec<i64>, (i32, &'static str)> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let arr = value
        .as_array()
        .ok_or((-32602, "offsets must be an array"))?;
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Some(n) = item.as_i64() {
            out.push(n);
        } else if let Some(s) = item.as_str() {
            let trimmed = s.trim();
            let (neg, rest) = match trimmed.strip_prefix('-') {
                Some(r) => (true, r),
                None => (false, trimmed),
            };
            let hex = rest
                .strip_prefix("0x")
                .or_else(|| rest.strip_prefix("0X"))
                .unwrap_or(rest);
            let mag = i64::from_str_radix(hex, 16).map_err(|_| (-32602, "invalid hex offset"))?;
            out.push(if neg { -mag } else { mag });
        } else {
            return Err((-32602, "offset must be an integer or hex string"));
        }
    }
    Ok(out)
}

fn default_size_for_format(format: &str) -> Result<usize, (i32, &'static str)> {
    match format {
        "u8" => Ok(1),
        "u16" => Ok(2),
        "u32" | "i32" | "f32" => Ok(4),
        "u64" | "i64" | "f64" => Ok(8),
        "hex" | "utf8" => Ok(64),
        _ => Err((-32602, "unsupported memory format")),
    }
}

fn is_readable_protect(protect: PAGE_PROTECTION_FLAGS) -> bool {
    if (protect.0 & (PAGE_NOACCESS.0 | PAGE_GUARD.0)) != 0 {
        return false;
    }
    matches!(
        protect,
        PAGE_READONLY
            | PAGE_READWRITE
            | PAGE_WRITECOPY
            | PAGE_EXECUTE_READ
            | PAGE_EXECUTE_READWRITE
            | PAGE_EXECUTE_WRITECOPY
    )
}

fn is_range_readable(start: usize, len: usize) -> bool {
    if start == 0 || len == 0 {
        return false;
    }
    let Some(end) = start.checked_add(len) else {
        return false;
    };
    let mut cursor = start;
    while cursor < end {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let queried = unsafe {
            VirtualQuery(
                Some(cursor as *const c_void),
                &mut info,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if queried == 0 {
            return false;
        }
        if info.State != MEM_COMMIT || !is_readable_protect(info.Protect) {
            return false;
        }
        let region_end = (info.BaseAddress as usize).saturating_add(info.RegionSize);
        if region_end <= cursor {
            return false;
        }
        cursor = region_end;
    }
    true
}

fn resolve_pointer_chain(base: usize, offsets: &[i64]) -> Result<usize, (i32, &'static str)> {
    let mut addr = base;
    for &offset in offsets {
        let ptr_bytes = read_bytes_safe(addr, size_of::<usize>())?;
        let next = usize::from_le_bytes(
            ptr_bytes
                .try_into()
                .map_err(|_| (-32020, "pointer read failed"))?,
        );
        let shifted = if offset >= 0 {
            next.checked_add(offset as usize)
        } else {
            next.checked_sub(offset.unsigned_abs() as usize)
        };
        addr = shifted.ok_or((-32020, "pointer arithmetic overflow"))?;
    }
    Ok(addr)
}

pub(crate) fn read_bytes_safe(addr: usize, size: usize) -> Result<Vec<u8>, (i32, &'static str)> {
    if !is_range_readable(addr, size) {
        return Err((-32020, "Unreadable memory range"));
    }
    let mut buf = vec![0u8; size];
    read_process_bytes(addr, &mut buf).ok_or((-32020, "Memory became unreadable"))?;
    Ok(buf)
}

fn read_process_bytes(address: usize, bytes: &mut [u8]) -> Option<()> {
    let mut read = 0;
    unsafe {
        ReadProcessMemory(
            GetCurrentProcess(),
            address as *const c_void,
            bytes.as_mut_ptr().cast(),
            bytes.len(),
            Some(&mut read),
        )
    }
    .ok()?;
    (read == bytes.len()).then_some(())
}

fn format_bytes(bytes: &[u8], format: &str) -> Result<Value, (i32, &'static str)> {
    match format {
        "hex" => {
            let mut s = String::with_capacity(bytes.len() * 2);
            for b in bytes {
                use std::fmt::Write as _;
                let _ = write!(s, "{b:02X}");
            }
            Ok(Value::String(s))
        }
        "u8" => Ok(json!(bytes[0])),
        "u16" => {
            let arr: [u8; 2] = bytes
                .get(..2)
                .and_then(|s| s.try_into().ok())
                .ok_or((-32602, "need at least 2 bytes for u16"))?;
            Ok(json!(u16::from_le_bytes(arr)))
        }
        "u32" => {
            let arr: [u8; 4] = bytes
                .get(..4)
                .and_then(|s| s.try_into().ok())
                .ok_or((-32602, "need at least 4 bytes for u32"))?;
            Ok(json!(u32::from_le_bytes(arr)))
        }
        "i32" => {
            let arr: [u8; 4] = bytes
                .get(..4)
                .and_then(|s| s.try_into().ok())
                .ok_or((-32602, "need at least 4 bytes for i32"))?;
            Ok(json!(i32::from_le_bytes(arr)))
        }
        "u64" => {
            let arr: [u8; 8] = bytes
                .get(..8)
                .and_then(|s| s.try_into().ok())
                .ok_or((-32602, "need at least 8 bytes for u64"))?;
            Ok(json!(u64::from_le_bytes(arr)))
        }
        "i64" => {
            let arr: [u8; 8] = bytes
                .get(..8)
                .and_then(|s| s.try_into().ok())
                .ok_or((-32602, "need at least 8 bytes for i64"))?;
            Ok(json!(i64::from_le_bytes(arr)))
        }
        "f32" => {
            let arr: [u8; 4] = bytes
                .get(..4)
                .and_then(|s| s.try_into().ok())
                .ok_or((-32602, "need at least 4 bytes for f32"))?;
            Ok(json!(f32::from_le_bytes(arr)))
        }
        "f64" => {
            let arr: [u8; 8] = bytes
                .get(..8)
                .and_then(|s| s.try_into().ok())
                .ok_or((-32602, "need at least 8 bytes for f64"))?;
            Ok(json!(f64::from_le_bytes(arr)))
        }
        "utf8" => {
            let nul = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            Ok(Value::String(
                String::from_utf8_lossy(&bytes[..nul]).into_owned(),
            ))
        }
        _ => Err((-32602, "unsupported memory format")),
    }
}

pub(crate) fn parse_aob_pattern(input: &str) -> Result<Vec<Option<u8>>, (i32, &'static str)> {
    let mut pattern = Vec::new();
    for token in input.split_whitespace() {
        if pattern.len() == MAX_AOB_PATTERN {
            return Err((-32602, "AOB pattern exceeds 512 bytes"));
        }
        if token == "?" || token == "??" {
            pattern.push(None);
        } else if token.len() == 2 {
            let byte = u8::from_str_radix(token, 16)
                .map_err(|_| (-32602, "invalid hex byte in AOB pattern"))?;
            pattern.push(Some(byte));
        } else {
            return Err((-32602, "each AOB token must be 2 hex digits or ?/??"));
        }
    }
    if pattern.is_empty() {
        return Err((-32602, "AOB pattern cannot be empty"));
    }
    Ok(pattern)
}

fn module_bounds(module_name: Option<&str>) -> Result<(usize, usize), (i32, &'static str)> {
    let handle: HMODULE = match module_name {
        None => unsafe { GetModuleHandleW(PCWSTR::null()) }
            .map_err(|_| (-32021, "Failed to resolve main module"))?,
        Some(name) => {
            let wide: Vec<u16> = Path::new(name)
                .as_os_str()
                .encode_wide()
                .chain([0])
                .collect();
            unsafe { GetModuleHandleW(PCWSTR(wide.as_ptr())) }
                .map_err(|_| (-32021, "Module not found"))?
        }
    };

    let mut info = MODULEINFO::default();
    let ok = unsafe {
        GetModuleInformation(
            GetCurrentProcess(),
            handle,
            &mut info,
            size_of::<MODULEINFO>() as u32,
        )
    };
    if ok.is_err() {
        return Err((-32021, "GetModuleInformation failed"));
    }
    Ok((info.lpBaseOfDll as usize, info.SizeOfImage as usize))
}

pub(crate) fn scan_range_aob(
    start: usize,
    len: usize,
    pattern: &[Option<u8>],
    limit: usize,
) -> Vec<usize> {
    let mut hits = Vec::new();
    if pattern.is_empty() || len < pattern.len() || limit == 0 {
        return hits;
    }
    let end = start.saturating_add(len);
    let mut cursor = start;
    let mut buffer = vec![0; (SCAN_CHUNK + pattern.len() - 1).min(len)];
    while cursor < end && hits.len() < limit {
        let mut info = MEMORY_BASIC_INFORMATION::default();
        let queried = unsafe {
            VirtualQuery(
                Some(cursor as *const c_void),
                &mut info,
                size_of::<MEMORY_BASIC_INFORMATION>(),
            )
        };
        if queried == 0 {
            break;
        }
        let region_end = (info.BaseAddress as usize)
            .saturating_add(info.RegionSize)
            .min(end);
        if info.State == MEM_COMMIT
            && is_readable_protect(info.Protect)
            && region_end > cursor
            && region_end - cursor >= pattern.len()
        {
            let mut chunk = cursor;
            while region_end - chunk >= pattern.len() {
                let available = (region_end - chunk).min(buffer.len());
                if read_process_bytes(chunk, &mut buffer[..available]).is_some() {
                    for (offset, window) in buffer[..available].windows(pattern.len()).enumerate() {
                        if window
                            .iter()
                            .zip(pattern)
                            .all(|(byte, mask)| mask.is_none_or(|expected| *byte == expected))
                        {
                            hits.push(chunk + offset);
                            if hits.len() == limit {
                                return hits;
                            }
                        }
                    }
                }
                chunk += available - pattern.len() + 1;
            }
        }
        if region_end <= cursor {
            break;
        }
        cursor = region_end;
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_aob_with_wildcards_and_rejects_bad_tokens() {
        let pat = parse_aob_pattern("48 8B ? ?? C3").expect("valid pattern");
        assert_eq!(pat, vec![Some(0x48), Some(0x8B), None, None, Some(0xC3)]);
        assert!(parse_aob_pattern("").is_err());
        assert!(parse_aob_pattern("48 ZZ").is_err());
        assert!(parse_aob_pattern("48 123").is_err());
    }

    #[test]
    fn safe_read_and_pointer_chain_work_and_reject_unmapped() {
        let target_val: u64 = 0x1122_3344_5566_7788;
        let ptr_to_val = &raw const target_val as usize;
        let res = rpc_read(&json!({
            "address": format!("0x{:X}", &raw const ptr_to_val as usize),
            "offsets": [0],
            "format": "u64",
        }))
        .expect("read pointer chain");
        assert_eq!(res["value"], json!(target_val));

        let invalid = rpc_read(&json!({
            "address": "0x1000",
            "format": "u32",
        }));
        assert!(invalid.is_err());
    }

    #[test]
    fn aob_scan_finds_buffer_in_process_memory() {
        let needle: [u8; 8] = [0xDE, 0xAD, 0xBE, 0xEF, 0xCA, 0xFE, 0xBA, 0xBE];
        let pat = parse_aob_pattern("DE AD ?? EF CA FE ?? BE").expect("valid pattern");
        let hits = scan_range_aob(needle.as_ptr() as usize, needle.len(), &pat, 4);
        assert_eq!(hits, vec![needle.as_ptr() as usize]);
    }
}
