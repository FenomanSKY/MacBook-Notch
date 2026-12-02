use super::VoiceError;
use crate::settings::Language;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    path::Path,
};

pub struct Asset {
    pub name: &'static str,
    bytes: u64,
    sha256: &'static str,
}

pub struct Model {
    pub repo: &'static str,
    pub revision: &'static str,
    pub assets: [Asset; 4],
}

macro_rules! asset {
    ($prefix:literal, $suffix:literal, $bytes:literal, $sha:literal) => {
        Asset {
            name: concat!($prefix, $suffix),
            bytes: $bytes,
            sha256: $sha,
        }
    };
}

const ID: Model = Model {
    repo: "spacewave/sherpa-onnx-streaming-zipformer2-id",
    revision: "4e5a13cbe3e9cd4e3775447d86178ef51759096f",
    assets: [
        asset!(
            "encoder",
            "-iter-100000-avg-15-chunk-32-left-256.int8.onnx",
            70103186,
            "3a6f85f5d199ad0d495562988af017a75d4ae81b51126db240d959b065d6eaad"
        ),
        asset!(
            "decoder",
            "-iter-100000-avg-15-chunk-32-left-256.int8.onnx",
            540688,
            "6544848ca80b557ec3c8569169522dc6243b5bc9b296ea73791728510caacb4a"
        ),
        asset!(
            "joiner",
            "-iter-100000-avg-15-chunk-32-left-256.int8.onnx",
            259417,
            "4b89d96292460a92dedcb39e0b17904f10dbad335a8ab11015e567b4864102e0"
        ),
        asset!(
            "tokens.txt",
            "",
            5403,
            "f0b6f5bf602d96f60d79bb17192c51eeffb6189250f132b1dfdf72b130d66968"
        ),
    ],
};
const EN: Model = Model {
    repo: "csukuangfj/sherpa-onnx-streaming-zipformer-en-2023-06-26",
    revision: "672fbf1b30579d6585301139bb363f42a0ad4a24",
    assets: [
        asset!(
            "encoder",
            "-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
            71083163,
            "563fde436d16cf7607cf408cd6b30909819d03162652ef389c2450ced3f45ac1"
        ),
        asset!(
            "decoder",
            "-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
            1307236,
            "98da299f471e38bb4e1a8df579b8cc9122d6039576a77e357b3c60f17dd83b02"
        ),
        asset!(
            "joiner",
            "-epoch-99-avg-1-chunk-16-left-128.int8.onnx",
            259335,
            "d944208d660d67c8d72cd2acaeac971fa5ceb8c80e76c1968148846fedd6e297"
        ),
        asset!(
            "tokens.txt",
            "",
            5048,
            "49e3c2646595fd907228b3c6787069658f67b17377c60aeb8619c4551b2316fb"
        ),
    ],
};

pub fn manifest(language: Language) -> &'static Model {
    match language {
        Language::Id => &ID,
        Language::En => &EN,
    }
}

pub fn code(language: Language) -> &'static str {
    match language {
        Language::Id => "id",
        Language::En => "en",
    }
}

impl Model {
    pub fn size(&self) -> u64 {
        self.assets.iter().map(|asset| asset.bytes).sum()
    }

    pub fn present(&self, dir: &Path) -> bool {
        self.assets.iter().all(|asset| {
            dir.join(asset.name)
                .metadata()
                .is_ok_and(|file| file.is_file() && file.len() == asset.bytes)
        })
    }

    pub fn verify(&self, dir: &Path) -> Result<(), VoiceError> {
        for asset in &self.assets {
            let mut file =
                File::open(dir.join(asset.name)).map_err(|_| VoiceError::ModelMissing)?;
            let mut hash = Sha256::new();
            let mut body = Read::by_ref(&mut file).take(asset.bytes + 1);
            let mut buffer = [0u8; 32 * 1024];
            let mut bytes = 0;
            loop {
                let count = body.read(&mut buffer).map_err(|_| VoiceError::Storage)?;
                if count == 0 {
                    break;
                }
                hash.update(&buffer[..count]);
                bytes += count as u64;
            }
            check(asset, bytes, hash)?;
        }
        Ok(())
    }

    pub async fn download(&self, dir: &Path, progress: impl Fn(u64)) -> Result<(), VoiceError> {
        let parent = dir.parent().ok_or(VoiceError::Storage)?;
        fs::create_dir_all(parent).map_err(|_| VoiceError::Storage)?;
        let staging = tempfile::tempdir_in(parent).map_err(|_| VoiceError::Storage)?;
        let client = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(300))
            .redirect(reqwest::redirect::Policy::custom(|attempt| {
                let url = attempt.url();
                let trusted = url.host_str().is_some_and(|host| {
                    host == "huggingface.co"
                        || host.ends_with(".huggingface.co")
                        || host.ends_with(".hf.co")
                });
                if url.scheme() == "https" && trusted && attempt.previous().len() < 5 {
                    attempt.follow()
                } else {
                    attempt.error("invalid model redirect")
                }
            }))
            .build()
            .map_err(|_| VoiceError::Download)?;
        let mut received = 0;
        for asset in &self.assets {
            let url = format!(
                "https://huggingface.co/{}/resolve/{}/{}",
                self.repo, self.revision, asset.name
            );
            let mut response = client
                .get(url)
                .send()
                .await
                .and_then(reqwest::Response::error_for_status)
                .map_err(|_| VoiceError::Download)?;
            let mut file =
                File::create(staging.path().join(asset.name)).map_err(|_| VoiceError::Storage)?;

            let mut hash = Sha256::new();
            let mut current = 0;
            let mut reported = 0;
            while let Some(chunk) = response.chunk().await.map_err(|_| VoiceError::Download)? {
                current += chunk.len() as u64;
                if current > asset.bytes {
                    return Err(VoiceError::Integrity);
                }
                file.write_all(&chunk).map_err(|_| VoiceError::Storage)?;
                hash.update(&chunk);
                if current - reported >= 256 * 1024 {
                    progress(received + current.min(asset.bytes));
                    reported = current;
                }
            }
            check(asset, current, hash)?;
            file.sync_all().map_err(|_| VoiceError::Storage)?;
            received += current;
            progress(received);
        }
        if dir.exists() {
            fs::remove_dir_all(dir).map_err(|_| VoiceError::Storage)?;
        }
        fs::rename(staging.path(), dir).map_err(|_| VoiceError::Storage)?;
        Ok(())
    }
}

fn check(asset: &Asset, bytes: u64, hash: Sha256) -> Result<(), VoiceError> {
    let digest = hash.finalize();
    let hex: String = digest.iter().map(|byte| format!("{byte:02x}")).collect();
    if bytes == asset.bytes && hex == asset.sha256 {
        Ok(())
    } else {
        Err(VoiceError::Integrity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_content_and_length() {
        let asset = Asset {
            name: "abc",
            bytes: 3,
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
        };
        let hash = |text: &[u8]| {
            let mut hash = Sha256::new();
            hash.update(text);
            hash
        };
        assert!(check(&asset, 3, hash(b"abc")).is_ok());
        assert!(matches!(
            check(&asset, 3, hash(b"abd")),
            Err(VoiceError::Integrity)
        ));
        assert!(matches!(
            check(&asset, 4, hash(b"abc")),
            Err(VoiceError::Integrity)
        ));
    }
}
