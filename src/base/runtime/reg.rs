//! Reading and writing values in the current user's part of the registry; the computer's part is only read.

use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, Result};

pub fn value(key: &HSTRING, name: PCWSTR, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    value_in(HKEY_CURRENT_USER, key, name, kind)
}

fn value_in(root: HKEY, key: &HSTRING, name: PCWSTR, kind: REG_ROUTINE_FLAGS) -> Option<Vec<u8>> {
    let mut n = 0;
    unsafe {
        RegGetValueW(root, key, name, kind, None, None, Some(&mut n)).ok().ok()?;
        let mut buf = vec![0u8; n as usize];
        RegGetValueW(root, key, name, kind, None, Some(buf.as_mut_ptr() as _), Some(&mut n)).ok().ok()?;
        buf.truncate(n as usize);
        Some(buf)
    }
}

pub fn bytes(key: &HSTRING, name: PCWSTR) -> Option<Vec<u8>> {
    value(key, name, RRF_RT_REG_BINARY)
}

pub fn number(key: &HSTRING, name: PCWSTR) -> Option<u32> {
    value(key, name, RRF_RT_REG_DWORD)?.try_into().ok().map(u32::from_le_bytes)
}

pub fn text(key: &HSTRING, name: PCWSTR) -> Option<String> {
    value(key, name, RRF_RT_REG_SZ).map(|v| wide(&v))
}

/// The same from the computer's part.
pub fn machine_text(key: &HSTRING, name: PCWSTR) -> Option<String> {
    value_in(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_SZ).map(|v| wide(&v))
}

fn wide(bytes: &[u8]) -> String {
    let all: Vec<u16> = bytes.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&all)
}

pub fn set_text(key: &HSTRING, name: &HSTRING, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key, name, REG_SZ.0, Some(wide.as_ptr() as _), wide.len() as u32 * 2) }.ok()
}

/// Removes a value; one that is not there is no trouble.
pub fn remove(key: &HSTRING, name: &HSTRING) {
    unsafe {
        let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, key, name);
    }
}

/// Removes a key and all below it.
pub fn remove_tree(key: &HSTRING) {
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, key);
    }
}
