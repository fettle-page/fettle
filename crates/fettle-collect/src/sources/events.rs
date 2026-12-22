//! Crashes in the System event log, through the Event Log API. Only named values are rendered: the
//! message text and the rest of an event (a 1001 holds the dump file's path) are never read.

use crate::crashes::{BUGCHECK_REPORT, CrashEvent, CrashLog, KERNEL_POWER, WINDOW_DAYS};
use serde_json::Value;
use windows::Win32::Foundation::{ERROR_NO_MORE_ITEMS, FILETIME, SYSTEMTIME};
use windows::Win32::System::EventLog::*;
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTimeEx};
use windows::core::{HSTRING, PCWSTR, w};

/// The most events one scan reads, newest first.
const MAX_EVENTS: usize = 200;

/// Milliseconds a read may wait: forever, because the scan has its own limit (runner.rs).
const NO_TIMEOUT: u32 = u32::MAX;

/// Seconds between 1601, where Windows' file times start, and 1970.
const EPOCH_1601: i64 = 11_644_473_600;

/// An Event Log handle, closed when dropped.
struct Handle(EVT_HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { EvtClose(self.0) };
    }
}

fn failed(e: windows::core::Error) -> String {
    format!("System log: {e}")
}

/// Kernel-Power 41 and the blue screen report 1001, within the window: the time limit is part of the
/// query, so a big log isn't read back to its start.
fn crash_query() -> String {
    format!(
        "*[System[((Provider[@Name='Microsoft-Windows-Kernel-Power'] and EventID={KERNEL_POWER}) \
         or (Provider[@Name='Microsoft-Windows-WER-SystemErrorReporting'] and EventID={BUGCHECK_REPORT})) \
         and TimeCreated[timediff(@SystemTime) <= {}]]]",
        WINDOW_DAYS * 86_400_000
    )
}

/// The first `max` events of the System log that match, from the given end.
fn find(query: &str, from: EVT_QUERY_FLAGS, max: usize) -> Result<Vec<Handle>, String> {
    let query = HSTRING::from(query);
    let results = Handle(unsafe { EvtQuery(None, w!("System"), &query, EvtQueryChannelPath.0 | from.0) }.map_err(failed)?);
    let mut found = Vec::new();
    while found.len() < max {
        let mut batch = [0isize; 32];
        let want = batch.len().min(max - found.len());
        let mut got = 0u32;
        match unsafe { EvtNext(results.0, &mut batch[..want], NO_TIMEOUT, 0, &mut got) } {
            Ok(()) if got > 0 => found.extend(batch[..got as usize].iter().map(|&h| Handle(EVT_HANDLE(h)))),
            Ok(()) => break,
            Err(e) if e.code() == ERROR_NO_MORE_ITEMS.to_hresult() => break,
            Err(e) => return Err(failed(e)),
        }
    }
    Ok(found)
}

/// Reads an event's ID, its time and one named number from its data.
struct Reader(Handle);

impl Reader {
    fn new(data: &str) -> Result<Reader, String> {
        let data = HSTRING::from(format!("Event/EventData/Data[@Name='{data}']"));
        let paths = [w!("Event/System/EventID"), w!("Event/System/TimeCreated/@SystemTime"), PCWSTR(data.as_ptr())];
        unsafe { EvtCreateRenderContext(Some(&paths), EvtRenderContextValues.0) }.map(|h| Reader(Handle(h))).map_err(failed)
    }

    /// The three values in that order. One the event doesn't have, or that isn't a number, is None.
    fn read(&self, event: &Handle) -> Result<[Option<i64>; 3], String> {
        // Numbers sit in the array itself; the spare room is for data that turns out to be text.
        let mut values = [EVT_VARIANT::default(); 32];
        let (mut used, mut count) = (0u32, 0u32);
        unsafe { EvtRender(Some(self.0.0), event.0, EvtRenderEventValues.0, size_of_val(&values) as u32, Some(values.as_mut_ptr().cast()), &mut used, &mut count) }.map_err(failed)?;
        Ok(std::array::from_fn(|i| values.get(i).filter(|_| i < count as usize).and_then(number)))
    }
}

#[allow(non_upper_case_globals)] // The API's own constant names.
fn number(v: &EVT_VARIANT) -> Option<i64> {
    // The type says which member of the union was written.
    unsafe {
        match EVT_VARIANT_TYPE(v.Type as i32) {
            EvtVarTypeUInt16 => Some(v.Anonymous.UInt16Val.into()),
            EvtVarTypeUInt32 | EvtVarTypeHexInt32 => Some(v.Anonymous.UInt32Val.into()),
            EvtVarTypeUInt64 | EvtVarTypeHexInt64 => i64::try_from(v.Anonymous.UInt64Val).ok(),
            EvtVarTypeFileTime => i64::try_from(v.Anonymous.FileTimeVal).ok(),
            _ => None,
        }
    }
}

fn unix(filetime: i64) -> i64 {
    filetime / 10_000_000 - EPOCH_1601
}

/// The date on this PC's clock at that moment, with the summer time in force then.
fn local_day(filetime: i64) -> Result<String, String> {
    let time = FILETIME { dwLowDateTime: filetime as u32, dwHighDateTime: (filetime >> 32) as u32 };
    let (mut utc, mut local) = (SYSTEMTIME::default(), SYSTEMTIME::default());
    unsafe {
        FileTimeToSystemTime(&time, &mut utc).map_err(failed)?;
        SystemTimeToTzSpecificLocalTimeEx(None, &utc, &mut local).map_err(failed)?;
    }
    Ok(format!("{:04}-{:02}-{:02}", local.wYear, local.wMonth, local.wDay))
}

pub fn crash_events() -> Result<Value, String> {
    let reader = Reader::new("BugcheckCode")?;
    let mut log = CrashLog::default();
    if let Some(oldest) = find("*", EvtQueryForwardDirection, 1)?.first() {
        log.oldest = reader.read(oldest)?[1].map(unix);
    }
    for event in find(&crash_query(), EvtQueryReverseDirection, MAX_EVENTS)? {
        let [Some(id), Some(time), bugcheck] = reader.read(&event)? else { continue };
        let Ok(id) = u32::try_from(id) else { continue };
        let bugcheck = bugcheck.and_then(|b| u32::try_from(b).ok()).unwrap_or(0);
        log.events.push(CrashEvent { id, time: unix(time), day: local_day(time)?, bugcheck });
    }
    serde_json::to_value(log).map_err(|e| format!("System log: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_time_is_the_unix_time_and_the_local_day() {
        // 2026-12-20T12:00:00Z
        let noon = (1_797_768_000 + EPOCH_1601) * 10_000_000;
        assert_eq!(unix(noon), 1_797_768_000);
        // Noon UTC is the same date from UTC-12 to UTC+11.
        assert_eq!(local_day(noon).unwrap(), "2026-12-20");
    }

    /// This PC may have had no crash, so the reader is checked on an event every PC logs when it
    /// starts: Kernel-General 12, whose data names the Windows version as a number.
    #[test]
    fn it_reads_this_pcs_system_log() {
        let log: CrashLog = serde_json::from_value(crash_events().unwrap()).unwrap();
        assert!(log.oldest.is_some_and(|t| t > 0) && log.events.len() <= MAX_EVENTS);

        let starts = find("*[System[Provider[@Name='Microsoft-Windows-Kernel-General'] and EventID=12]]", EvtQueryReverseDirection, 3).unwrap();
        assert!(starts.len() <= 3);
        let reader = Reader::new("MajorVersion").unwrap();
        for event in &starts {
            let [id, time, major] = reader.read(event).unwrap();
            assert_eq!((id, major), (Some(12), Some(10)));
            assert!(unix(time.unwrap()) > 1_600_000_000);
        }
        // Data the event doesn't have is None, not an error.
        if let Some(event) = starts.first() {
            assert_eq!(Reader::new("BugcheckCode").unwrap().read(event).unwrap()[2], None);
        }
    }
}
