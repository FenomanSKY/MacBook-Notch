use crate::desktop::{blocking, Apartment};
use crate::edge_state::{HudEvent, HudKind, EVENT_HUD};
use crate::state::AppState;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};
use serde::Serialize;
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::core::{w, Error, Result, BSTR, PCWSTR};
use windows::Win32::{
    Foundation::{E_FAIL, E_INVALIDARG},
    System::{Com::*, Variant::VARIANT, Wmi::*},
};

#[derive(Clone, Copy, Debug, Serialize)]
pub struct Brightness {
    pub supported: bool,
    pub value: f64,
}
const ABSENT: Brightness = Brightness {
    supported: false,
    value: 0.0,
};
static CACHE: Mutex<Option<(Instant, Brightness)>> = Mutex::new(None);

unsafe fn property(obj: &IWbemClassObject, name: PCWSTR) -> Result<VARIANT> {
    let mut v = VARIANT::default();
    obj.Get(name, 0, &mut v, None, None)?;
    Ok(v)
}
unsafe fn query(service: &IWbemServices, sql: &str) -> Result<IEnumWbemClassObject> {
    service.ExecQuery(
        &BSTR::from("WQL"),
        &BSTR::from(sql),
        WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY | WBEM_FLAG_ENSURE_LOCATABLE,
        None,
    )
}
unsafe fn next(rows: &IEnumWbemClassObject) -> Result<Option<IWbemClassObject>> {
    let mut row = [None];
    let mut count = 0;
    let hr = rows.Next(5000, &mut row, &mut count);
    if hr.0 == WBEM_S_TIMEDOUT.0 {
        return Err(Error::new(E_FAIL, "WMI timeout"));
    }
    hr.ok()?;
    Ok(row[0].take())
}
unsafe fn write_panel(service: &IWbemServices, instance: &BSTR, percent: u8) -> Result<()> {
    let rows = query(
        service,
        "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE",
    )?;
    while let Some(obj) = next(&rows)? {
        if BSTR::try_from(&property(&obj, w!("InstanceName"))?)? != *instance {
            continue;
        }
        let path = BSTR::try_from(&property(&obj, w!("__RELPATH"))?)?;
        let mut class = None;
        service.GetObject(
            &BSTR::from("WmiMonitorBrightnessMethods"),
            Default::default(),
            None,
            Some(&mut class),
            None,
        )?;
        let mut signature = None;
        class.ok_or_else(|| Error::from(E_FAIL))?.GetMethod(
            w!("WmiSetBrightness"),
            0,
            &mut signature,
            std::ptr::null_mut(),
        )?;
        let args = signature
            .ok_or_else(|| Error::from(E_FAIL))?
            .SpawnInstance(0)?;
        // WMI represents CIM_UINT32 as VT_I4 and CIM_UINT8 as VT_UI1.
        args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
        args.Put(w!("Brightness"), 0, &VARIANT::from(percent), 0)?;
        let mut response = None;
        service.ExecMethod(
            &path,
            &BSTR::from("WmiSetBrightness"),
            Default::default(),
            None,
            &args,
            Some(&mut response),
            None,
        )?;
        let response = response.ok_or_else(|| Error::from(E_FAIL))?;
        let status = u32::try_from(&property(&response, w!("ReturnValue"))?)?;
        if status != 0 {
            return Err(Error::new(E_FAIL, format!("WmiSetBrightness: {status}")));
        }
        return Ok(());
    }
    Err(Error::new(E_FAIL, "Metode kecerahan panel tidak ditemukan"))
}

unsafe fn connect() -> Result<IWbemServices> {
    let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
    let empty = BSTR::default();
    let service = locator.ConnectServer(
        &BSTR::from(r"ROOT\WMI"),
        &empty,
        &empty,
        &empty,
        WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
        &empty,
        None,
    )?;
    CoSetProxyBlanket(
        &service,
        windows::Win32::System::Rpc::RPC_C_AUTHN_WINNT,
        windows::Win32::System::Rpc::RPC_C_AUTHZ_NONE,
        None,
        RPC_C_AUTHN_LEVEL_CALL,
        RPC_C_IMP_LEVEL_IMPERSONATE,
        None,
        EOAC_NONE,
    )?;
    Ok(service)
}

unsafe fn sample(value: Option<f64>) -> Result<Brightness> {
    let service = connect()?;
    let rows = query(
        &service,
        "SELECT * FROM WmiMonitorBrightness WHERE Active=TRUE",
    )?;
    let Some(panel) = next(&rows)? else {
        return Ok(ABSENT);
    };
    let level = if let Some(value) = value {
        let percent = (value * 100.0).round() as u8;
        let instance = BSTR::try_from(&property(&panel, w!("InstanceName"))?)?;
        write_panel(&service, &instance, percent)?;
        u32::from(percent)
    } else {
        u32::try_from(&property(&panel, w!("CurrentBrightness"))?)?
    };
    Ok(Brightness {
        supported: true,
        value: f64::from(level.min(100)) / 100.0,
    })
}

fn access(value: Option<f64>) -> Result<Brightness> {
    if value.is_some_and(|v| !(0.0..=1.0).contains(&v)) {
        return Err(Error::new(E_INVALIDARG, "brightness harus 0..1"));
    }
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if value.is_none() {
        if let Some((_, v)) = cache.filter(|(t, _)| t.elapsed() < Duration::from_secs(2)) {
            return Ok(v);
        }
    }
    let _apartment = Apartment::enter(COINIT_MULTITHREADED)?;
    *cache = None;
    let v = match unsafe { sample(value) } {
        Err(e)
            if [
                WBEM_E_INVALID_NAMESPACE.0,
                WBEM_E_INVALID_CLASS.0,
                WBEM_E_NOT_SUPPORTED.0,
            ]
            .contains(&e.code().0) =>
        {
            ABSENT
        }
        other => other?,
    };
    *cache = Some((Instant::now(), v));
    Ok(v)
}
#[tauri::command]
pub async fn brightness_get() -> std::result::Result<Brightness, String> {
    blocking(|| access(None).map_err(|e| e.to_string())).await
}
#[tauri::command]
pub async fn brightness_set(value: f64) -> std::result::Result<Brightness, String> {
    blocking(move || access(Some(value)).map_err(|e| e.to_string())).await
}

pub fn start_monitor(app: AppHandle) {
    std::thread::spawn(move || {
        // A native WMI event avoids repeatedly constructing a brightness query while idle.
        let _ = monitor(&app);
    });
}

fn monitor(app: &AppHandle) -> Result<()> {
    let _apartment = Apartment::enter(COINIT_MULTITHREADED)?;
    let state = app.state::<AppState>();
    unsafe {
        let service = connect()?;
        let events = service.ExecNotificationQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent WHERE Active=TRUE"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )?;
        let mut previous = None;
        while !state.status_stopping.load(Ordering::Relaxed) {
            let mut row = [None];
            let mut count = 0;
            events.Next(1500, &mut row, &mut count).ok()?;
            if let Some(row) = row[0].take() {
                let value = u32::try_from(&property(&row, w!("Brightness"))?)?.min(100) as u8;
                if previous != Some(value) {
                    previous = Some(value);
                    let _ = app.emit(EVENT_HUD, HudEvent { kind: HudKind::Brightness, value: Some(value), active: None });
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "briefly changes the physical panel, then restores its original brightness"]
    fn live_v6_brightness() -> Result<()> {
        let original = access(None)?;
        println!("Brightness awal: {original:?}");
        if !original.supported {
            return Ok(());
        }
        let target = original.value + if original.value > 0.95 { -0.05 } else { 0.05 };
        let confirmed = |v: f64| -> Result<bool> {
            std::thread::sleep(Duration::from_millis(2100));
            let actual = access(None)?;
            println!("Brightness terukur: {actual:?}");
            Ok(actual.supported && (actual.value - v).abs() < 0.011)
        };
        let changed = access(Some(target)).and_then(|_| confirmed(target));
        access(Some(original.value))?;
        assert!(confirmed(original.value)?);
        assert!(changed?);
        Ok(())
    }
}
