use glass_sensors::audio::{self, MixerSession};

#[tauri::command]
pub async fn mixer_list() -> Result<Vec<MixerSession>, String> {
    tokio::task::spawn_blocking(audio::mixer_sessions)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn mixer_set(id: String, volume: Option<f32>, muted: Option<bool>) -> Result<(), String> {
    if volume.is_some_and(|v| !v.is_finite()) {
        return Err("Volume harus berupa angka.".into());
    }
    tokio::task::spawn_blocking(move || audio::set_mixer_session(&id, volume, muted))
        .await
        .map_err(|e| e.to_string())?
}
