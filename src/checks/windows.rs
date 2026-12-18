use super::*;
use std::{io, path::PathBuf};
use windows::{
    Win32::{
        Storage::FileSystem::GetDiskFreeSpaceExW,
        System::{Com::*, Power::*, UpdateAgent::*},
    },
    core::{HSTRING, Result},
};

pub const BATTERY: &str = "Battery status";
pub const BATTERY_HINT: &str = "Charge and power source";
pub const BATTERY_SCOPE: &str = "Read the current battery level, power source and charging status using the Windows power API. This does not measure battery wear.";
pub const UPDATES: &str = "Update history";
pub const UPDATE_HINT: &str = "Recent Windows updates";
pub const UPDATE_SCOPE: &str = "Read the 20 most recent entries from local Windows Update history. No online search or installation. This does not list pending updates.";
pub fn system_root() -> Option<PathBuf> {
    std::env::var_os("SystemRoot").map(PathBuf::from)
}
pub fn space(path: &Path) -> io::Result<(u64, u64, u64)> {
    let (mut free, mut total) = (0, 0);
    // SAFETY: the path lives through the call and both counters are writable.
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(path.as_os_str()),
            Some(&mut free),
            Some(&mut total),
            None,
        )
    }
    .map_err(io::Error::other)?;
    Ok((total, free, total.saturating_sub(free)))
}
pub fn swap(sys: &System) -> String {
    format!(
        "Virtual memory beyond RAM (commit limit minus RAM)    {}\nEstimated usage    {}",
        size(sys.total_swap()),
        size(sys.used_swap())
    )
}
pub fn battery() -> Reading {
    let mut info = SYSTEM_POWER_STATUS::default();
    // SAFETY: Windows receives a valid output buffer of the required type.
    if unsafe { GetSystemPowerStatus(&mut info) }.is_err() || info.BatteryFlag == 255 {
        return Reading::unavailable("Power status unavailable.");
    }
    if info.BatteryFlag & 128 != 0 {
        return Reading::unavailable("No battery detected.");
    }
    let source = match info.ACLineStatus {
        1 => "AC power",
        0 => "Battery",
        _ => "Unknown source",
    };
    let charge = match info.BatteryLifePercent {
        v @ 0..=100 => format!("{v}%"),
        _ => "Unavailable".into(),
    };
    Reading::new(
        format!("{charge} · {source}"),
        format!(
            "Power source    {source}\nCharge    {charge}\nCharging    {}\n\nCharge level is separate from battery health.",
            if info.BatteryFlag & 8 != 0 {
                "Yes"
            } else {
                "No"
            }
        ),
    )
}
pub fn updates(task: &Task) -> Reading {
    // SAFETY: COM is initialized on this worker thread and all interfaces
    // are dropped inside history before the matching uninitialize.
    if let Err(e) = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok() {
        return Reading::unavailable(e.to_string());
    }
    let result = history(task);
    unsafe { CoUninitialize() };
    result.unwrap_or_else(|e| {
        Reading::unavailable(format!("Windows Update history unavailable: {e}"))
    })
}
fn history(task: &Task) -> Result<Reading> {
    // SAFETY: calls are synchronous on the initialized COM thread. QueryHistory
    // uses only the local history store and is never passed a zero count.
    unsafe {
        let session: IUpdateSession = CoCreateInstance(&UpdateSession, None, CLSCTX_INPROC_SERVER)?;
        let search = session.CreateUpdateSearcher()?;
        let count = search.GetTotalHistoryCount()?.min(20);
        if count <= 0 {
            return Ok(Reading::new(
                "No update history",
                "No local entries. This does not indicate pending update status.",
            ));
        }
        let history = search.QueryHistory(0, count)?;
        let mut text =
            String::from("Local history, newest first. Pending updates were not checked.\n\n");
        for i in 0..history.Count()? {
            if task.stopped() {
                break;
            }
            let item = history.get_Item(i)?;
            #[allow(non_upper_case_globals)] // Names from the Windows SDK.
            let result = match item.ResultCode()? {
                orcSucceeded => "Succeeded",
                orcFailed => "Failed",
                orcAborted => "Aborted",
                orcSucceededWithErrors => "With errors",
                _ => "Other",
            };
            let op = if item.Operation()? == uoInstallation {
                "Install"
            } else {
                "Remove"
            };
            let day = chrono::NaiveDate::from_ymd_opt(1899, 12, 30)
                .unwrap()
                .checked_add_days(chrono::Days::new(item.Date()? as u64));
            text.push_str(&format!(
                "{}   {op} · {result}\n{}\n\n",
                day.map(|d| d.to_string()).unwrap_or_default(),
                item.Title()?
            ));
        }
        Ok(Reading::new(format!("{count} recent updates"), text))
    }
}
