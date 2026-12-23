//! Downloads files over https. Sends nothing but the request itself: no name of ours, no cookies.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows::Win32::Foundation::{E_FAIL, E_OUTOFMEMORY};
use windows::Win32::Networking::WinHttp::*;
use windows::core::{Error, PCWSTR, Result, w};

const WAIT_MS: i32 = 10_000;
const PRIVATE: u32 = WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;

struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void) -> Result<Self> {
        if h.is_null() { Err(Error::from_thread()) } else { Ok(Self(h)) }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

/// An answered request. Closed from the first field to the last.
struct Answer {
    ask: Handle,
    _there: Handle,
    _session: Handle,
    status: u32,
}

/// `off`: what WinHTTP must not do on its own.
fn ask(host: PCWSTR, path: PCWSTR, off: u32) -> Result<Answer> {
    unsafe {
        let session = Handle::new(WinHttpOpen(PCWSTR::null(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, PCWSTR::null(), PCWSTR::null(), 0))?;
        WinHttpSetTimeouts(session.0, WAIT_MS, WAIT_MS, WAIT_MS, WAIT_MS)?;
        let there = Handle::new(WinHttpConnect(session.0, host, INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let ask = Handle::new(WinHttpOpenRequest(there.0, w!("GET"), path, PCWSTR::null(), PCWSTR::null(), null(), WINHTTP_FLAG_SECURE))?;
        WinHttpSetOption(Some(ask.0), WINHTTP_OPTION_DISABLE_FEATURE, Some(&off.to_le_bytes()))?;
        WinHttpSendRequest(ask.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(ask.0, null_mut())?;
        let mut answer = Answer { ask, _there: there, _session: session, status: 0 };
        answer.status = answer.number(WINHTTP_QUERY_STATUS_CODE)?;
        Ok(answer)
    }
}

impl Answer {
    fn number(&self, what: u32) -> Result<u32> {
        let (mut v, mut size) = (0u32, 4u32);
        unsafe { WinHttpQueryHeaders(self.ask.0, what | WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut v as *mut _ as _), &mut size, null_mut())? };
        Ok(v)
    }

    fn text(&self, what: u32) -> Result<String> {
        let mut all = [0u16; 2048];
        let mut size = size_of_val(&all) as u32;
        unsafe { WinHttpQueryHeaders(self.ask.0, what, PCWSTR::null(), Some(all.as_mut_ptr() as _), &mut size, null_mut())? };
        Ok(String::from_utf16_lossy(&all[..size as usize / 2]))
    }
}

fn refused(status: u32) -> Error {
    Error::new(E_FAIL, format!("the server answered {status}"))
}

/// `most`: a longer answer is refused.
pub fn get(host: PCWSTR, path: PCWSTR, most: usize) -> Result<Vec<u8>> {
    fetch(host, path, most, |_, _| {})
}

/// Like `get`; `so_far` is told the bytes so far and all there will be (0 if not known).
pub fn fetch(host: PCWSTR, path: PCWSTR, most: usize, mut so_far: impl FnMut(u64, u64)) -> Result<Vec<u8>> {
    let answer = ask(host, path, PRIVATE)?;
    if answer.status != 200 {
        return Err(refused(answer.status));
    }
    let whole = answer.number(WINHTTP_QUERY_CONTENT_LENGTH).unwrap_or(0) as u64;
    let (mut all, mut part) = (Vec::new(), vec![0u8; 64 * 1024]);
    loop {
        let mut n = 0;
        unsafe { WinHttpReadData(answer.ask.0, part.as_mut_ptr() as _, part.len() as u32, &mut n)? };
        if n == 0 {
            return Ok(all);
        }
        all.extend_from_slice(&part[..n as usize]);
        if all.len() > most {
            return Err(Error::new(E_OUTOFMEMORY, "the answer is too long"));
        }
        so_far(all.len() as u64, whole);
    }
}

/// Where the page sends the visitor on to; None if nowhere or if there is no such page.
pub fn redirect(host: PCWSTR, path: PCWSTR) -> Result<Option<String>> {
    let answer = ask(host, path, PRIVATE | WINHTTP_DISABLE_REDIRECTS)?;
    match answer.status {
        301 | 302 | 303 | 307 | 308 => answer.text(WINHTTP_QUERY_LOCATION).map(Some),
        404 => Ok(None),
        status => Err(refused(status)),
    }
}
