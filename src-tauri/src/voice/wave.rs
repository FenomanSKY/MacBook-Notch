use std::path::Path;

pub fn read(path: &Path) -> Result<Vec<f32>, &'static str> {
    let bytes = std::fs::read(path).map_err(|_| "WAV missing")?;
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("expected RIFF/WAVE");
    }
    let mut valid_format = false;
    let mut start = 12usize;
    while let Some(header) = bytes.get(start..start + 8) {
        let length = u32::from_le_bytes(header[4..8].try_into().unwrap()) as usize;
        let data = bytes
            .get(start + 8..start + 8 + length)
            .ok_or("truncated WAV")?;
        match &header[..4] {
            b"fmt " => {
                valid_format =
                    data.get(..16) == Some(&[1, 0, 1, 0, 128, 62, 0, 0, 0, 125, 0, 0, 2, 0, 16, 0]);
            }
            b"data" if valid_format && length.is_multiple_of(2) => {
                return Ok(data
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|sample| f32::from(i16::from_le_bytes(*sample)) / 32768.0)
                    .collect());
            }
            _ => {}
        }
        start += 8 + length + length % 2;
    }
    Err("expected mono 16 kHz PCM16")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        settings::Language,
        voice::{model, sherpa::Recognizer},
    };
    use std::{env, path::PathBuf, time::Instant};

    fn wer(reference: &str, hypothesis: &str) -> f64 {
        let reference: Vec<_> = reference.split_whitespace().collect();
        let hypothesis: Vec<_> = hypothesis.split_whitespace().collect();
        let mut row: Vec<_> = (0..=hypothesis.len()).collect();
        for (i, word) in reference.iter().enumerate() {
            let mut diagonal = row[0];
            row[0] = i + 1;
            for (j, candidate) in hypothesis.iter().enumerate() {
                let above = row[j + 1];
                row[j + 1] = (diagonal + usize::from(word != candidate))
                    .min(above + 1)
                    .min(row[j] + 1);
                diagonal = above;
            }
        }
        row[hypothesis.len()] as f64 / reference.len().max(1) as f64
    }

    #[test]
    #[ignore = "requires local pinned models and public WAV fixtures"]
    fn public_streaming_wav() {
        let runtime = Path::new(env!("CARGO_MANIFEST_DIR")).join("voice-runtime");
        for (language, key) in [(Language::Id, "ID"), (Language::En, "EN")] {
            let model = env::var_os(format!("GI_VOICE_{key}_MODEL")).map(PathBuf::from);
            let wav = env::var_os(format!("GI_VOICE_{key}_WAV")).map(PathBuf::from);
            let reference = env::var(format!("GI_VOICE_{key}_REFERENCE"));
            let (Some(model), Some(wav), Ok(reference)) = (model, wav, reference) else {
                println!("{key}: model, WAV, or reference absent; skipped");
                continue;
            };
            let manifest = model::manifest(language);
            if !manifest.present(&model) {
                println!("{key}: pinned model absent; skipped");
                continue;
            }
            let recognizer = Recognizer::load(&runtime, &model, manifest).unwrap();
            let mut stream = recognizer.stream().unwrap();
            let wav = read(&wav).unwrap();
            let limit = env::var(format!("GI_VOICE_{key}_LIMIT"))
                .ok()
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(wav.len());
            let mut first = None;
            let mut result = Vec::new();
            let clock = Instant::now();
            for (index, frame) in wav[..limit.min(wav.len())].chunks(480).enumerate() {
                let (text, endpoint) = stream.decode(frame, false);
                if !text.trim().is_empty() {
                    first.get_or_insert(((index + 1) * 30, clock.elapsed().as_millis()));
                    if endpoint {
                        result.push(text);
                    }
                }
            }
            result.push(stream.decode(&[], true).0);
            let text = result.join(" ").to_lowercase();
            let rate = wer(&reference.to_lowercase(), &text);
            println!(
                "{key}: WER {:.1}% first_audio_ms/compute_ms {:?} output {text:?}",
                rate * 100.0,
                first
            );
            assert!(first.is_some(), "{key} output is empty");
            assert!(rate < 0.6, "{key} WER {rate:.2}");
        }
    }
}
