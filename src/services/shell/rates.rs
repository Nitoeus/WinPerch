//! Exchange rates of the Turkish central bank, published once a working day. Downloaded only when a currency is
//! converted and kept on the disk, so without internet the last ones are used.

use crate::options::{self, Opt};
use crate::{log, web};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};
use windows::core::w;

/// Asked for again after this long.
const FRESH: Duration = Duration::from_secs(4 * 3600);
/// After a failure.
const AGAIN: Duration = Duration::from_secs(120);
const MOST: usize = 512 * 1024;
/// The lira among the signs.
pub const LIRA: &str = "TL";

#[derive(Clone, PartialEq, Debug)]
pub struct Rates {
    /// Day they were published, `22.12.2026`.
    pub date: String,
    /// Liras for one of each, by the code of the currency.
    of: Vec<(String, f64)>,
}

impl Rates {
    pub fn of(&self, code: &str) -> Option<f64> {
        if code == LIRA {
            return Some(1.0);
        }
        self.of.iter().find(|r| r.0 == code).map(|r| r.1)
    }

    /// Reads the file of the bank. None if it is not what we know.
    fn from_bank(xml: &str) -> Option<Self> {
        let date = between(xml, "Tarih=\"", "\"")?.to_string();
        let mut of = Vec::new();
        for one in xml.split("<Currency ").skip(1) {
            let number = |tag: &str| between(one, &format!("<{tag}>"), "</")?.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0);
            // Some are only given against the dollar.
            if let (Some(code), Some(unit), Some(price)) = (between(one, "CurrencyCode=\"", "\""), number("Unit"), number("ForexSelling")) {
                of.push((code.to_string(), price / unit));
            }
        }
        Self { date, of }.checked()
    }

    fn checked(self) -> Option<Self> {
        let date = self.date.len() == 10 && self.date.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        let codes = self.of.iter().all(|(c, v)| c.len() == 3 && c.bytes().all(|b| b.is_ascii_uppercase()) && v.is_finite() && *v > 0.0);
        (date && codes && self.of("USD").is_some() && self.of("EUR").is_some()).then_some(self)
    }

    fn written(&self) -> String {
        std::iter::once(self.date.clone()).chain(self.of.iter().map(|(c, v)| format!("{c} {v}"))).collect::<Vec<_>>().join("\n")
    }

    fn read(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let date = lines.next()?.to_string();
        let of = lines.map(|l| l.split_once(' ').and_then(|(c, v)| Some((c.to_string(), v.parse().ok()?)))).collect::<Option<_>>()?;
        Self { date, of }.checked()
    }

    #[cfg(test)]
    pub fn sample() -> Self {
        Self { date: "22.12.2026".into(), of: [("USD", 50.0), ("EUR", 55.0), ("GBP", 65.0), ("JPY", 0.32)].map(|(c, v)| (c.into(), v)).into() }
    }
}

fn between<'a>(text: &'a str, a: &str, b: &str) -> Option<&'a str> {
    let rest = &text[text.find(a)? + a.len()..];
    Some(&rest[..rest.find(b)?])
}

type Done = Box<dyn FnOnce() + Send>;

struct State {
    /// What the file held when it was last written.
    #[cfg_attr(test, allow(dead_code))]
    seen: Option<(SystemTime, Arc<Rates>)>,
    tried: Option<Instant>,
    /// Told when the download that is going on ends. Only the last one that asked still waits.
    waiting: Option<Done>,
    busy: bool,
}

static STATE: Mutex<State> = Mutex::new(State { seen: None, tried: None, waiting: None, busy: false });

fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn file() -> PathBuf {
    log::dir().join("rates.list")
}

fn written_at(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).ok()?.modified().ok()
}

/// The last ones there are.
#[cfg(not(test))]
pub fn now() -> Option<Arc<Rates>> {
    let at = written_at(&file())?;
    let mut s = state();
    if let Some((of, rates)) = &s.seen
        && *of == at
    {
        return Some(rates.clone());
    }
    let rates = Arc::new(Rates::read(&std::fs::read_to_string(file()).ok()?)?);
    s.seen = Some((at, rates.clone()));
    Some(rates)
}

#[cfg(test)]
pub fn now() -> Option<Arc<Rates>> {
    Some(Arc::new(Rates::sample()))
}

/// They are being downloaded.
pub fn coming() -> bool {
    state().busy
}

/// Downloads new ones if the last are old and the user has not turned it off. `done` is called after a download,
/// whether it worked or not; not at all if none was needed.
pub fn refresh(done: impl FnOnce() + Send + 'static) {
    // Tests have rates of their own. The setting may have been changed by another process.
    if cfg!(test) || options::reread(Opt::Rates) == 0 {
        return;
    }
    let mut s = state();
    if s.busy {
        s.waiting = Some(Box::new(done));
        return;
    }
    let fresh = written_at(&file()).is_some_and(|t| t.elapsed().is_ok_and(|e| e < FRESH));
    if fresh || s.tried.is_some_and(|t| t.elapsed() < AGAIN) {
        return;
    }
    (s.busy, s.tried) = (true, Some(Instant::now()));
    s.waiting = Some(Box::new(done));
    drop(s);
    let work = || {
        match download() {
            Ok(rates) => save(&rates),
            Err(e) => log::line(&format!("could not get the exchange rates: {e}")),
        }
        let mut s = state();
        s.busy = false;
        let done = s.waiting.take();
        drop(s);
        if let Some(done) = done {
            done();
        }
    };
    if let Err(e) = std::thread::Builder::new().name("rates".into()).spawn(work) {
        log::line(&format!("could not start getting the exchange rates: {e}"));
        state().busy = false;
    }
}

fn save(rates: &Rates) {
    // Each process writes a file of its own first; they may download at the same time.
    let half = file().with_extension(format!("{}.tmp", std::process::id()));
    if let Err(e) = std::fs::write(&half, rates.written()).and_then(|_| std::fs::rename(&half, file())) {
        log::line(&format!("could not save the exchange rates: {e}"));
        let _ = std::fs::remove_file(&half);
    }
}

fn download() -> Result<Rates, String> {
    let all = web::get(w!("www.tcmb.gov.tr"), w!("/kurlar/today.xml"), MOST).map_err(|e| e.to_string())?;
    Rates::from_bank(&String::from_utf8_lossy(&all)).ok_or_else(|| "the list has changed its form".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const BANK: &str = r#"<?xml version="1.0" encoding="UTF-8"?><Tarih_Date Tarih="22.12.2026" Date="12/22/2026">
<Currency CrossOrder="0" Kod="USD" CurrencyCode="USD"><Unit>1</Unit><ForexBuying>51.3744</ForexBuying><ForexSelling>51.4670</ForexSelling></Currency>
<Currency CrossOrder="9" Kod="EUR" CurrencyCode="EUR"><Unit>1</Unit><ForexSelling>55.0624</ForexSelling></Currency>
<Currency CrossOrder="5" Kod="JPY" CurrencyCode="JPY"><Unit>100</Unit><ForexSelling>31.9366</ForexSelling></Currency>
<Currency CrossOrder="0" Kod="XDR" CurrencyCode="XDR"><Unit>1</Unit><ForexSelling></ForexSelling></Currency></Tarih_Date>"#;

    #[test]
    fn reads_the_list_of_the_bank_and_its_own_file() {
        let r = Rates::from_bank(BANK).unwrap();
        assert_eq!((r.date.as_str(), r.of("USD"), r.of(LIRA), r.of("XDR")), ("22.12.2026", Some(51.467), Some(1.0), None));
        assert!((r.of("JPY").unwrap() - 0.319366).abs() < 1e-12);
        assert_eq!(Rates::read(&r.written()), Some(r));
    }

    #[test]
    fn anything_else_is_refused() {
        for text in ["", "<html>Bakım</html>", &BANK.replace("51.4670", "0"), &BANK.replace("51.4670", "NaN"), &BANK.replace("22.12.2026", "bugün"), &BANK[..300]] {
            assert_eq!(Rates::from_bank(text), None);
        }
        assert_eq!(Rates::read("22.12.2026\nUSD 5\nEUR"), None);
    }

    #[test]
    #[ignore = "connects to the bank"]
    fn the_bank_answers() {
        let r = download().unwrap();
        println!("{} {:?} {} rates", r.date, r.of("USD"), r.of.len());
        assert!(r.of.len() > 10);
        assert!(web::get(w!("www.tcmb.gov.tr"), w!("/kurlar/today.xml"), 100).is_err());
    }
}
