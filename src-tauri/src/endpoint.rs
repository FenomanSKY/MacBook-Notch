use crate::desktop::{blocking, take_string, Apartment};
use crate::device_status::{audio_endpoints, bluetooth_selectors, connected_devices, watch_bluetooth, BluetoothUpdate};
use crate::edge_state::{audio_hud, DeviceChanges, EVENT_DEVICE, EVENT_HUD};
use serde::Serialize;
use std::{
    collections::BTreeMap,
    ffi::c_void,
    ptr,
    sync::{mpsc, Mutex},
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager};
use windows::core::{
    implement, Error, IUnknown_Vtbl, Interface, Result, GUID, HRESULT, HSTRING, PCWSTR,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::{E_INVALIDARG, PROPERTYKEY};
use windows::Win32::Media::Audio::{Endpoints::*, *};
use windows::Win32::System::Com::{StructuredStorage::PropVariantToStringAlloc, *};

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MasterAudio {
    pub device_id: String,
    pub device_name: String,
    pub volume: f32,
    pub muted: bool,
}
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDevice {
    pub id: String,
    pub name: String,
    pub is_default: bool,
    pub kind: &'static str,
}

unsafe fn enumerator() -> Result<IMMDeviceEnumerator> {
    CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
}
unsafe fn id(device: &IMMDevice) -> Result<String> {
    take_string(device.GetId()?)
}
unsafe fn name(device: &IMMDevice) -> Result<String> {
    let store = device.OpenPropertyStore(STGM_READ)?;
    let prop = store.GetValue(&PKEY_Device_FriendlyName)?;
    PropVariantToStringAlloc(&prop).and_then(|p| take_string(p))
}
unsafe fn default_endpoint(en: &IMMDeviceEnumerator) -> Result<(IMMDevice, IAudioEndpointVolume)> {
    let dev = en.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
    let volume = dev.Activate(CLSCTX_ALL, None)?;
    Ok((dev, volume))
}
unsafe fn snapshot(dev: &IMMDevice, volume: &IAudioEndpointVolume) -> Result<MasterAudio> {
    Ok(MasterAudio {
        device_id: id(dev)?,
        device_name: name(dev)?,
        volume: volume.GetMasterVolumeLevelScalar()?,
        muted: volume.GetMute()?.as_bool(),
    })
}
unsafe fn devices(en: &IMMDeviceEnumerator) -> Result<Vec<AudioDevice>> {
    let default = en
        .GetDefaultAudioEndpoint(eRender, eMultimedia)
        .and_then(|d| id(&d))
        .ok();
    let collection = en.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
    let mut result = Vec::new();
    for i in 0..collection.GetCount()? {
        let dev = collection.Item(i)?;
        let id = id(&dev)?;
        result.push(AudioDevice {
            is_default: default.as_ref() == Some(&id),
            name: name(&dev)?,
            id,
            kind: "render",
        });
    }
    Ok(result)
}

unsafe fn master(
    en: &IMMDeviceEnumerator,
    value: Option<f32>,
    muted: Option<bool>,
) -> Result<MasterAudio> {
    let (dev, ep) = default_endpoint(en)?;
    if let Some(v) = value {
        if !(0.0..=1.0).contains(&v) {
            return Err(Error::new(E_INVALIDARG, "volume harus 0..1"));
        }
        ep.SetMasterVolumeLevelScalar(v, ptr::null())?;
    }
    if let Some(m) = muted {
        ep.SetMute(m, ptr::null())?;
    }
    snapshot(&dev, &ep)
}

// IPolicyConfig (Windows 7+). The ten preceding methods occupy fixed COM vtable slots.
windows_core::imp::define_interface!(
    IPolicyConfig,
    PolicyVtbl,
    0xf8679f50_850a_41cf_9c72_430f290290c8
);
#[repr(C)]
pub struct PolicyVtbl {
    base: IUnknown_Vtbl,
    preceding: [usize; 10],
    set_default: unsafe extern "system" fn(*mut c_void, PCWSTR, ERole) -> HRESULT,
}
const POLICY_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const ROLES: [ERole; 3] = [eConsole, eMultimedia, eCommunications];
static SWITCH: Mutex<()> = Mutex::new(());
unsafe fn set_role(policy: &IPolicyConfig, endpoint: &str, role: ERole) -> Result<()> {
    let wide = HSTRING::from(endpoint);
    (policy.vtable().set_default)(policy.as_raw(), PCWSTR(wide.as_ptr()), role).ok()
}
unsafe fn switch(en: &IMMDeviceEnumerator, target: &str) -> Result<Vec<AudioDevice>> {
    let _guard = SWITCH.lock().unwrap_or_else(|e| e.into_inner());
    if !devices(en)?.iter().any(|d| d.id == target) {
        return Err(Error::new(E_INVALIDARG, "output tidak terdaftar"));
    }
    let policy: IPolicyConfig = CoCreateInstance(&POLICY_CLIENT, None, CLSCTX_ALL)?;
    // Capture all roles before Windows can propagate the first default change.
    let originals = ROLES.map(|role| {
        let previous = en
            .GetDefaultAudioEndpoint(eRender, role)
            .and_then(|dev| id(&dev))
            .ok();
        (role, previous)
    });
    let mut changed: Vec<(ERole, Option<String>)> = Vec::new();
    for (role, previous) in originals {
        if previous.as_deref() == Some(target) {
            continue;
        }
        if let Err(err) = set_role(&policy, target, role) {
            for (role, prev) in changed.into_iter().rev() {
                if let Some(prev) = prev {
                    let _ = set_role(&policy, &prev, role);
                }
            }
            return Err(err);
        }
        changed.push((role, previous));
    }
    devices(en)
}

async fn query<T: Send + 'static>(
    f: impl FnOnce(&IMMDeviceEnumerator) -> Result<T> + Send + 'static,
) -> std::result::Result<T, String> {
    blocking(move || {
        let _apartment = Apartment::enter(COINIT_MULTITHREADED).map_err(|e| e.to_string())?;
        unsafe {
            enumerator()
                .and_then(|en| f(&en))
                .map_err(|e| e.to_string())
        }
    })
    .await
}
#[tauri::command]
pub async fn audio_master_get() -> std::result::Result<MasterAudio, String> {
    query(|en| unsafe { master(en, None, None) }).await
}
#[tauri::command]
pub async fn audio_master_set(
    volume: Option<f32>,
    muted: Option<bool>,
) -> std::result::Result<MasterAudio, String> {
    query(move |en| unsafe { master(en, volume, muted) }).await
}
#[tauri::command]
pub async fn audio_devices() -> std::result::Result<Vec<AudioDevice>, String> {
    query(|en| unsafe { devices(en) }).await
}
#[tauri::command]
pub async fn audio_set_default(id: String) -> std::result::Result<Vec<AudioDevice>, String> {
    query(move |en| unsafe { switch(en, &id) }).await
}

enum Signal {
    Volume,
    Topology,
    Bluetooth(BluetoothUpdate),
    Stop,
}
#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCallback(mpsc::Sender<Signal>);
impl IAudioEndpointVolumeCallback_Impl for VolumeCallback_Impl {
    fn OnNotify(&self, _data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        let _ = self.0.send(Signal::Volume);
        Ok(())
    }
}
#[implement(IMMNotificationClient)]
struct DeviceCallback(mpsc::Sender<Signal>);
impl DeviceCallback_Impl {
    fn changed(&self) -> Result<()> {
        let _ = self.0.send(Signal::Topology);
        Ok(())
    }
}
impl IMMNotificationClient_Impl for DeviceCallback_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        self.changed()
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        self.changed()
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        self.changed()
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, _: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender || flow == eAll {
            self.changed()?;
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, key: &PROPERTYKEY) -> Result<()> {
        if *key == PKEY_Device_FriendlyName {
            self.changed()?;
        }
        Ok(())
    }
}

struct Subscription {
    id: String,
    device: IMMDevice,
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}
impl Drop for Subscription {
    fn drop(&mut self) {
        unsafe {
            let _ = self.volume.UnregisterControlChangeNotify(&self.callback);
        }
    }
}
unsafe fn subscribe(
    en: &IMMDeviceEnumerator,
    sub: &mut Option<Subscription>,
    tx: &mpsc::Sender<Signal>,
) -> Result<()> {
    let device = en.GetDefaultAudioEndpoint(eRender, eMultimedia)?;
    let id = id(&device)?;
    if sub.as_ref().is_some_and(|s| s.id == id) {
        return Ok(());
    }
    let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
    let callback: IAudioEndpointVolumeCallback = VolumeCallback(tx.clone()).into();
    volume.RegisterControlChangeNotify(&callback)?;
    *sub = Some(Subscription {
        id,
        device,
        volume,
        callback,
    });
    Ok(())
}

struct Monitor(mpsc::Sender<Signal>);
impl Drop for Monitor {
    fn drop(&mut self) {
        let _ = self.0.send(Signal::Stop);
    }
}
pub fn start_monitor(app: AppHandle) {
    let (tx, rx) = mpsc::channel();
    app.manage(Monitor(tx.clone()));
    std::thread::spawn(move || {
        if let Err(err) = monitor(&app, tx, rx) {
            eprintln!("[audio] notifikasi endpoint: {err}");
        }
    });
}
pub fn stop_monitor(app: &AppHandle) {
    let _ = app.state::<Monitor>().0.send(Signal::Stop);
}

fn monitor(app: &AppHandle, tx: mpsc::Sender<Signal>, rx: mpsc::Receiver<Signal>) -> Result<()> {
    let _com = Apartment::enter(COINIT_MULTITHREADED)?;
    unsafe {
        let en = enumerator()?;
        let callback: IMMNotificationClient = DeviceCallback(tx.clone()).into();
        en.RegisterEndpointNotificationCallback(&callback)?;
        let mut sub = None;
        let mut last_master = None;
        let mut last_devices = None;
        let watches: Vec<_> = bluetooth_selectors().into_iter().filter_map(|selector| {
            let sender = tx.clone();
            watch_bluetooth(selector.ok()?, move |update| { let _ = sender.send(Signal::Bluetooth(update)); }).ok()
        }).collect();
        let mut discovering = watches.len();
        let startup_deadline = Instant::now() + Duration::from_secs(4);
        let mut audio = BTreeMap::new();
        let mut bluetooth = BTreeMap::new();
        let mut connections = DeviceChanges::default();
        let mut topology = true;
        let mut changed = true;
        loop {
            if topology {
                if subscribe(&en, &mut sub, &tx).is_err() {
                    sub = None;
                    last_master = None;
                }
                if let Ok(found) = audio_endpoints(&en) { audio = found; }
                if let Ok(list) = devices(&en) {
                    if last_devices.as_ref() != Some(&list) {
                        let _ = app.emit("audio://devices", &list);
                        last_devices = Some(list);
                    }
                }
            }
            if let Some(s) = &sub {
                if let Ok(value) = snapshot(&s.device, &s.volume) {
                    if last_master.as_ref() != Some(&value) {
                        if let Some(hud) = audio_hud(last_master.as_ref(), &value) { let _ = app.emit(EVENT_HUD, hud); }
                        let _ = app.emit("audio://master", &value);
                        last_master = Some(value);
                    }
                }
            }
            if discovering == 0 && (topology || changed) {
                for device in connections.update(connected_devices(&audio, &bluetooth)) {
                    let _ = app.emit(EVENT_DEVICE, device);
                }
            }
            topology = false;
            changed = false;
            let first = if discovering == 0 {
                rx.recv().map_err(|_| mpsc::RecvTimeoutError::Disconnected)
            } else {
                rx.recv_timeout(startup_deadline.saturating_duration_since(Instant::now()))
            };
            let first = match first {
                Ok(signal) => signal,
                Err(mpsc::RecvTimeoutError::Timeout) => { discovering = 0; changed = true; continue; }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            };
            for signal in std::iter::once(first).chain(rx.try_iter()) {
                match signal {
                    Signal::Stop => return en.UnregisterEndpointNotificationCallback(&callback),
                    Signal::Volume => {}
                    Signal::Topology => topology = true,
                    Signal::Bluetooth(update) => {
                        changed = true;
                        match update {
                            BluetoothUpdate::Ready => discovering = discovering.saturating_sub(1),
                            BluetoothUpdate::Added(id, link) => { bluetooth.insert(id, link); }
                            BluetoothUpdate::Removed(id) => { bluetooth.remove(&id); }
                            BluetoothUpdate::Battery(id, value) => {
                                if let Some(link) = bluetooth.get_mut(&id) {
                                    link.event.battery_pct = Some(value);
                                }
                            }
                        }
                    }
                }
            }
        }
        en.UnregisterEndpointNotificationCallback(&callback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "changes the volume briefly and restores it on the same endpoint"]
    fn live_v6_volume() -> Result<()> {
        let _com = Apartment::enter(COINIT_MULTITHREADED)?;
        unsafe {
            let en = enumerator()?;
            let (dev, ep) = default_endpoint(&en)?;
            let original = snapshot(&dev, &ep)?;
            let changed = master(&en, Some(0.30), None);
            ep.SetMasterVolumeLevelScalar(original.volume, ptr::null())?;
            let final_value = snapshot(&dev, &ep)?;
            println!(
                "Volume awal {:.3}, uji {:.3}, akhir {:.3}",
                original.volume,
                changed.as_ref().map(|m| m.volume).unwrap_or(-1.0),
                final_value.volume
            );
            assert!((original.volume - final_value.volume).abs() < 0.001);
            assert!((changed?.volume - 0.30).abs() < 0.011);
        }
        Ok(())
    }
    #[test]
    #[ignore = "switches render output and restores the original endpoint for each role"]
    fn live_v6_devices() -> Result<()> {
        let _com = Apartment::enter(COINIT_MULTITHREADED)?;
        unsafe {
            let en = enumerator()?;
            let list = devices(&en)?;
            println!("Output: {list:?}");
            let Some(target) = list.iter().find(|d| !d.is_default) else {
                return Ok(());
            };
            let originals = ROLES
                .into_iter()
                .map(|r| Ok((r, id(&en.GetDefaultAudioEndpoint(eRender, r)?)?)))
                .collect::<Result<Vec<_>>>()?;
            let policy: IPolicyConfig = CoCreateInstance(&POLICY_CLIENT, None, CLSCTX_ALL)?;
            let changed = switch(&en, &target.id).and_then(|_| {
                for role in ROLES {
                    if id(&en.GetDefaultAudioEndpoint(eRender, role)?)? != target.id {
                        return Err(Error::new(E_INVALIDARG, "role belum berubah"));
                    }
                }
                Ok(())
            });
            let mut restored = Ok(());
            for (role, old) in &originals {
                if let Err(err) = set_role(&policy, old, *role) {
                    restored = Err(err);
                }
            }
            restored?;
            for (role, old) in originals {
                assert_eq!(id(&en.GetDefaultAudioEndpoint(eRender, role)?)?, old);
            }
            println!("Ketiga role kembali ke endpoint semula.");
            changed?;
        }
        Ok(())
    }
}
