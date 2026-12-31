use super::query;

// Now, and the local time's offset from UTC (to the minute)
pub fn clock() -> query::Clock {
    use windows::Win32::{
        Foundation::SYSTEMTIME,
        System::SystemInformation::{GetLocalTime, GetSystemTime},
    };
    let (local, utc) = unsafe { (GetLocalTime(), GetSystemTime()) };
    let ms = |t: SYSTEMTIME| query::civil_ms(t.wYear as i64, t.wMonth as i64, t.wDay as i64, t.wHour as i64, t.wMinute as i64, t.wSecond as i64);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
    // The two calls may fall on either side of a second
    query::Clock { now, offset: ((ms(local) - ms(utc)) as f64 / 60_000.0).round() as i64 * 60_000, offset_at: local_offset }
}

// The local time's offset from UTC at a local time (ms as if UTC), by the time zone's rules for that date (summer time)
fn local_offset(local: i64) -> i64 {
    use windows::Win32::{Foundation::SYSTEMTIME, System::Time::TzSpecificLocalTimeToSystemTime};
    let (y, mo, d, h, mi, s) = query::civil(local);
    let st = SYSTEMTIME { wYear: y as u16, wMonth: mo as u16, wDay: d as u16, wHour: h as u16, wMinute: mi as u16, wSecond: s as u16, ..Default::default() };
    let mut utc = SYSTEMTIME::default();
    if unsafe { TzSpecificLocalTimeToSystemTime(None, &st, &mut utc) }.is_err() {
        return clock().offset;
    }
    local - query::civil_ms(utc.wYear as i64, utc.wMonth as i64, utc.wDay as i64, utc.wHour as i64, utc.wMinute as i64, utc.wSecond as i64)
}
