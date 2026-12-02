use crate::{
    desktop::take_string,
    edge_state::{DeviceEvent, DeviceKind},
};
use std::{collections::BTreeMap, mem::size_of};
use windows::{
    core::{IInspectable, Interface, Result, GUID, HSTRING, PCWSTR},
    Devices::{
        Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice},
        Enumeration::{
            DeviceInformation, DeviceInformationKind, DeviceInformationUpdate, DeviceWatcher,
        },
    },
    Foundation::{IPropertyValue, TypedEventHandler},
    Win32::{
        Devices::{
            DeviceAndDriverInstallation::{
                CM_Get_DevNode_PropertyW, CM_Get_Device_IDW, CM_Get_Parent, CM_Locate_DevNodeW,
                CM_LOCATE_DEVNODE_NORMAL, CR_SUCCESS,
            },
            FunctionDiscovery::{
                PKEY_Device_ContainerId, PKEY_Device_FriendlyName, PKEY_Device_InstanceId,
            },
            Properties::{DEVPROPTYPE, DEVPROP_TYPE_BYTE},
        },
        Foundation::{DEVPROPKEY, PROPERTYKEY},
        Media::Audio::{eAll, IMMDeviceEnumerator, DEVICE_STATE_ACTIVE},
        System::Com::{StructuredStorage::PropVariantToStringAlloc, STGM_READ},
        UI::Shell::PropertiesSystem::IPropertyStore,
    },
};
use windows_collections::{IIterable, IMapView};

const AEP_CONTAINER: &str = "System.Devices.Aep.ContainerId";
const DEVICE_INSTANCE: &str = "System.Devices.DeviceInstanceId";
const BATTERY_LIFE: &str = "System.Devices.BatteryLife";
const BLUETOOTH_BATTERY: &str = "{104EA319-6EE2-4701-BD47-8DDBF425BBE5} 2";
const BLUETOOTH_BATTERY_KEY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

pub struct DeviceLink {
    pub key: String,
    pub event: DeviceEvent,
}

pub enum BluetoothUpdate {
    Added(String, DeviceLink),
    Removed(String),
    Battery(String, u8),
    Ready,
}

fn container_key(container: &str) -> Option<String> {
    let id = container.trim_matches(['{', '}']).to_ascii_lowercase();
    (!id.is_empty()
        && id != "00000000-0000-0000-0000-000000000000"
        && id != "00000000-0000-0000-ffff-ffffffffffff")
        .then(|| format!("container:{id}"))
}

fn property(properties: &IMapView<HSTRING, IInspectable>, key: &str) -> Option<IPropertyValue> {
    properties.Lookup(&HSTRING::from(key)).ok()?.cast().ok()
}

fn battery(properties: &IMapView<HSTRING, IInspectable>) -> Option<u8> {
    [BATTERY_LIFE, BLUETOOTH_BATTERY].iter().find_map(|key| {
        let value = property(properties, key)?;
        value
            .GetUInt8()
            .ok()
            .or_else(|| u8::try_from(value.GetUInt32().ok()?).ok())
            .filter(|&pct| pct <= 100)
    })
}

fn node_for(instance: &HSTRING) -> Option<u32> {
    let mut node = 0;
    (unsafe {
        CM_Locate_DevNodeW(
            &mut node,
            PCWSTR(instance.as_ptr()),
            CM_LOCATE_DEVNODE_NORMAL,
        )
    } == CR_SUCCESS)
        .then_some(node)
}

fn node_battery(node: u32) -> Option<u8> {
    for key in [
        DEVPROPKEY {
            fmtid: GUID::from_u128(0x49cd1f76_5626_4b17_a4e8_18b4aa1a2213),
            pid: 10,
        },
        BLUETOOTH_BATTERY_KEY,
    ] {
        let mut value = 0u8;
        let mut kind = DEVPROPTYPE::default();
        let mut size = size_of::<u8>() as u32;
        let result = unsafe {
            CM_Get_DevNode_PropertyW(node, &key, &mut kind, Some(&mut value), &mut size, 0)
        };
        if result == CR_SUCCESS && kind == DEVPROP_TYPE_BYTE && size == 1 && value <= 100 {
            return Some(value);
        }
    }
    None
}

fn transport(instance: &str) -> Option<DeviceKind> {
    let prefix = instance.split('\\').next()?;
    if prefix.starts_with("BTH") {
        Some(DeviceKind::Bluetooth)
    } else if prefix == "USB" {
        Some(DeviceKind::Usb)
    } else {
        None
    }
}

fn endpoint_transport(instance: &HSTRING) -> (DeviceKind, Option<u8>) {
    let mut current = node_for(instance);
    let mut id = [0u16; 256];
    for _ in 0..8 {
        let Some(node) = current else { break };
        if unsafe { CM_Get_Device_IDW(node, &mut id, 0) } == CR_SUCCESS {
            let end = id.iter().position(|&unit| unit == 0).unwrap_or(id.len());
            let name = String::from_utf16_lossy(&id[..end]);
            if let Some(kind) = transport(&name) {
                return (kind, node_battery(node));
            }
        }
        let mut parent = 0;
        current = (unsafe { CM_Get_Parent(&mut parent, node, 0) } == CR_SUCCESS).then_some(parent);
    }
    (DeviceKind::Audio, None)
}

unsafe fn string_property(store: &IPropertyStore, key: &PROPERTYKEY) -> Option<String> {
    let value = store.GetValue(key).ok()?;
    take_string(PropVariantToStringAlloc(&value).ok()?)
        .ok()
        .filter(|text| !text.is_empty())
}

pub unsafe fn audio_endpoints(
    enumerator: &IMMDeviceEnumerator,
) -> Result<BTreeMap<String, DeviceEvent>> {
    let endpoints = enumerator.EnumAudioEndpoints(eAll, DEVICE_STATE_ACTIVE)?;
    let mut result = BTreeMap::new();
    for index in 0..endpoints.GetCount()? {
        let endpoint = endpoints.Item(index)?;
        let id = take_string(endpoint.GetId()?)?;
        let store = endpoint.OpenPropertyStore(STGM_READ)?;
        let Some(name) = string_property(&store, &PKEY_Device_FriendlyName) else {
            continue;
        };
        let instance = string_property(&store, &PKEY_Device_InstanceId)
            .unwrap_or_else(|| format!("SWD\\MMDEVAPI\\{id}"));
        let (kind, battery_pct) = endpoint_transport(&HSTRING::from(instance));
        let container = string_property(&store, &PKEY_Device_ContainerId);
        let key = if kind == DeviceKind::Audio {
            None
        } else {
            container.as_deref().and_then(container_key)
        }
        .unwrap_or(id);
        result.entry(key).or_insert(DeviceEvent {
            name,
            kind,
            battery_pct,
            connected: true,
        });
    }
    Ok(result)
}

fn connected_bluetooth(info: &DeviceInformation, id: &str) -> Result<DeviceLink> {
    let properties = info.Properties()?;
    let container = property(&properties, AEP_CONTAINER).and_then(|value| {
        value
            .GetGuid()
            .ok()
            .map(|guid| format!("{guid:?}"))
            .or_else(|| value.GetString().ok().map(|id| id.to_string_lossy()))
    });
    let battery_pct = battery(&properties).or_else(|| {
        let instance = property(&properties, DEVICE_INSTANCE)?.GetString().ok()?;
        node_battery(node_for(&instance)?)
    });
    let name = info.Name()?.to_string_lossy();
    Ok(DeviceLink {
        key: container
            .as_deref()
            .and_then(container_key)
            .unwrap_or_else(|| id.to_owned()),
        event: DeviceEvent {
            name,
            kind: DeviceKind::Bluetooth,
            battery_pct,
            connected: true,
        },
    })
}

pub struct BluetoothWatch(DeviceWatcher);
impl Drop for BluetoothWatch {
    fn drop(&mut self) {
        let _ = self.0.Stop();
    }
}

pub fn watch_bluetooth(
    selector: HSTRING,
    update: impl Fn(BluetoothUpdate) + Clone + Send + 'static,
) -> Result<BluetoothWatch> {
    let requested = IIterable::<HSTRING>::from(
        vec![
            AEP_CONTAINER,
            DEVICE_INSTANCE,
            BATTERY_LIFE,
            BLUETOOTH_BATTERY,
        ]
        .into_iter()
        .map(HSTRING::from)
        .collect::<Vec<_>>(),
    );
    let watcher = DeviceInformation::CreateWatcherWithKindAqsFilterAndAdditionalProperties(
        &selector,
        &requested,
        DeviceInformationKind::AssociationEndpoint,
    )?;
    let on_add = update.clone();
    watcher.Added(&TypedEventHandler::<DeviceWatcher, DeviceInformation>::new(
        move |_, args| {
            if let Some(info) = args.as_ref() {
                let id = info.Id()?.to_string_lossy();
                if let Ok(link) = connected_bluetooth(info, &id) {
                    on_add(BluetoothUpdate::Added(id, link));
                }
            }
            Ok(())
        },
    ))?;
    let on_remove = update.clone();
    watcher.Removed(
        &TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, args| {
            if let Some(info) = args.as_ref() {
                on_remove(BluetoothUpdate::Removed(info.Id()?.to_string_lossy()));
            }
            Ok(())
        }),
    )?;
    let on_update = update.clone();
    watcher.Updated(
        &TypedEventHandler::<DeviceWatcher, DeviceInformationUpdate>::new(move |_, args| {
            if let Some(info) = args.as_ref() {
                if let Some(value) = battery(&info.Properties()?) {
                    on_update(BluetoothUpdate::Battery(
                        info.Id()?.to_string_lossy(),
                        value,
                    ));
                }
            }
            Ok(())
        }),
    )?;
    watcher.EnumerationCompleted(&TypedEventHandler::<DeviceWatcher, IInspectable>::new(
        move |_, _| {
            update(BluetoothUpdate::Ready);
            Ok(())
        },
    ))?;
    watcher.Start()?;
    Ok(BluetoothWatch(watcher))
}

pub fn bluetooth_selectors() -> [Result<HSTRING>; 2] {
    [
        BluetoothDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        ),
        BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
            BluetoothConnectionStatus::Connected,
        ),
    ]
}

pub fn connected_devices(
    audio: &BTreeMap<String, DeviceEvent>,
    bluetooth: &BTreeMap<String, DeviceLink>,
) -> BTreeMap<String, DeviceEvent> {
    let mut result = audio.clone();
    for link in bluetooth.values() {
        let mut event = link.event.clone();
        if event.battery_pct.is_none() {
            event.battery_pct = result.get(&link.key).and_then(|device| device.battery_pct);
        }
        result.insert(link.key.clone(), event);
    }
    result
}
