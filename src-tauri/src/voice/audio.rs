use super::VoiceError;
use serde::Serialize;
use std::ptr;
use windows::{
    core::HSTRING,
    Win32::{
        Devices::FunctionDiscovery::PKEY_Device_FriendlyName,
        Media::Audio::*,
        System::Com::{
            CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
            COINIT_MULTITHREADED, STGM_READ,
        },
    },
};

struct Com;

impl Com {
    fn init() -> windows::core::Result<Self> {
        unsafe {
            CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        }
        Ok(Self)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        unsafe { CoUninitialize() }
    }
}

#[derive(Serialize)]
pub struct Device {
    id: String,
    name: String,
}

fn enumerator() -> windows::core::Result<IMMDeviceEnumerator> {
    unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }
}

pub fn devices() -> Result<Vec<Device>, VoiceError> {
    fn list() -> windows::core::Result<Vec<Device>> {
        let _com = Com::init()?;
        unsafe {
            let collection = enumerator()?.EnumAudioEndpoints(eCapture, DEVICE_STATE_ACTIVE)?;
            Ok((0..collection.GetCount()?)
                .filter_map(|index| {
                    let endpoint = collection.Item(index).ok()?;
                    let raw = endpoint.GetId().ok()?;
                    let id = raw.to_string();
                    CoTaskMemFree(Some(raw.0.cast()));
                    let id = id.ok()?;
                    let name = endpoint
                        .OpenPropertyStore(STGM_READ)
                        .ok()?
                        .GetValue(&PKEY_Device_FriendlyName)
                        .ok()?
                        .to_string();
                    Some(Device { id, name })
                })
                .collect())
        }
    }
    list().map_err(|_| VoiceError::Microphone)
}

pub struct Capture {
    buffer: IAudioCaptureClient,
    client: IAudioClient,
    _com: Com,
}

impl Capture {
    pub fn open(device: Option<&str>) -> Result<Self, VoiceError> {
        fn start(device: Option<&str>) -> windows::core::Result<Capture> {
            let com = Com::init()?;
            unsafe {
                let enumerator = enumerator()?;
                let endpoint = match device {
                    Some(id) => enumerator.GetDevice(&HSTRING::from(id))?,
                    None => enumerator.GetDefaultAudioEndpoint(eCapture, eConsole)?,
                };
                let client: IAudioClient = endpoint.Activate(CLSCTX_ALL, None)?;
                let format = WAVEFORMATEX {
                    wFormatTag: 1,
                    nChannels: 1,
                    nSamplesPerSec: 16000,
                    nAvgBytesPerSec: 32000,
                    nBlockAlign: 2,
                    wBitsPerSample: 16,
                    cbSize: 0,
                };
                let flags = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM
                    | AUDCLNT_STREAMFLAGS_SRC_DEFAULT_QUALITY
                    | AUDCLNT_STREAMFLAGS_NOPERSIST;
                // Shared-mode WASAPI mixes channels and resamples to 16 kHz PCM in memory.
                client.Initialize(AUDCLNT_SHAREMODE_SHARED, flags, 2_000_000, 0, &format, None)?;
                let buffer = client.GetService()?;
                client.Start()?;
                Ok(Capture {
                    buffer,
                    client,
                    _com: com,
                })
            }
        }
        start(device).map_err(|_| VoiceError::Microphone)
    }

    pub fn read(&self, samples: &mut Vec<f32>) -> Result<(), VoiceError> {
        self.read_packets(samples)
            .map_err(|_| VoiceError::Microphone)
    }

    fn read_packets(&self, samples: &mut Vec<f32>) -> windows::core::Result<()> {
        samples.clear();
        unsafe {
            while self.buffer.GetNextPacketSize()? > 0 {
                let mut data = ptr::null_mut();
                let mut frames = 0;
                let mut flags = 0;
                self.buffer
                    .GetBuffer(&mut data, &mut frames, &mut flags, None, None)?;
                if data.is_null() || flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 {
                    samples.resize(samples.len() + frames as usize, 0.0);
                } else {
                    let bytes = std::slice::from_raw_parts(data, frames as usize * 2);
                    samples.extend(bytes.as_chunks::<2>().0.iter().map(|sample| {
                        f32::from(i16::from_le_bytes([sample[0], sample[1]])) / 32768.0
                    }));
                }
                self.buffer.ReleaseBuffer(frames)?;
            }
        }
        Ok(())
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        let _ = unsafe { self.client.Stop() };
    }
}

struct BufferedAudio {
    samples: Vec<f32>,
    error: Option<VoiceError>,
}

pub struct Feed {
    buffer: std::sync::Arc<std::sync::Mutex<BufferedAudio>>,
    exit: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Feed {
    pub fn start(
        device: Option<String>,
        signal: std::sync::Arc<std::sync::atomic::AtomicU8>,
    ) -> Result<Self, VoiceError> {
        use std::sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc, Mutex,
        };
        use std::time::Duration;

        let buffer = Arc::new(Mutex::new(BufferedAudio {
            samples: Vec::new(),
            error: None,
        }));
        let captured = buffer.clone();
        let exit = Arc::new(AtomicBool::new(false));
        let stop = exit.clone();
        let (started, ready) = mpsc::sync_channel(1);
        let thread = std::thread::Builder::new()
            .name("voice-wasapi".into())
            .spawn(move || {
                let capture = match Capture::open(device.as_deref()) {
                    Ok(capture) => capture,
                    Err(error) => {
                        let _ = started.send(Err(error));
                        return;
                    }
                };
                if started.send(Ok(())).is_err() {
                    return;
                }
                let mut packet = Vec::with_capacity(640);
                while !stop.load(Ordering::Acquire) {
                    let action = signal.load(Ordering::Acquire);
                    if action == super::CANCEL {
                        break;
                    }
                    let result = capture.read(&mut packet);
                    {
                        let mut buffer = captured.lock().unwrap_or_else(|error| error.into_inner());
                        if let Err(error) = result {
                            buffer.error = Some(error);
                            break;
                        }
                        // Keep at most four seconds while a cold recognizer is loading.
                        let count = packet
                            .len()
                            .min(64_000usize.saturating_sub(buffer.samples.len()));
                        buffer.samples.extend_from_slice(&packet[..count]);
                    }
                    if action == super::STOP {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(15));
                }
            })
            .map_err(|_| VoiceError::Microphone)?;
        let feed = Self {
            buffer,
            exit,
            thread: Some(thread),
        };
        ready.recv().map_err(|_| VoiceError::Microphone)??;
        Ok(feed)
    }

    pub fn read(&mut self, samples: &mut Vec<f32>, finished: bool) -> Result<(), VoiceError> {
        if finished {
            self.join();
        }
        let mut buffer = self
            .buffer
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(error) = buffer.error {
            return Err(error);
        }
        samples.clear();
        std::mem::swap(samples, &mut buffer.samples);
        Ok(())
    }

    fn join(&mut self) {
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.exit.store(true, std::sync::atomic::Ordering::Release);
        self.join();
    }
}
