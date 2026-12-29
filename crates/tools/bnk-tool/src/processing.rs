use std::sync::Arc;

use bnk_archive::SoundBank;

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct DecodedBank {
    pub bank: SoundBank,
    pub permissive: bool,
    pub strict_error: Option<String>,
}

pub fn decode_owned(bytes: &[u8]) -> Result<DecodedBank, String> {
    match bnk_archive::from_bytes(bytes) {
        Ok(bank) => Ok(DecodedBank {
            bank,
            permissive: false,
            strict_error: None,
        }),
        Err(strict_error) => bnk_archive::from_bytes_lossless(bytes)
            .map(|bank| DecodedBank {
                bank,
                permissive: true,
                strict_error: Some(strict_error.to_string()),
            })
            .map_err(|lossless_error| {
                format!("严格解析失败：{strict_error}；保留模式也失败：{lossless_error}")
            }),
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn decode_bank(bytes: Arc<[u8]>) -> Result<DecodedBank, String> {
    let (sender, receiver) = futures_channel::oneshot::channel();
    rayon::spawn(move || {
        let _ = sender.send(decode_owned(&bytes));
    });
    receiver
        .await
        .map_err(|_| "BNK 解析任务意外终止".to_string())?
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn encode_bank(bank: Arc<SoundBank>) -> Result<Vec<u8>, String> {
    let (sender, receiver) = futures_channel::oneshot::channel();
    rayon::spawn(move || {
        let result = bnk_archive::to_bytes(&bank).map_err(|error| error.to_string());
        let _ = sender.send(result);
    });
    receiver
        .await
        .map_err(|_| "BNK 编码任务意外终止".to_string())?
}

#[cfg(target_arch = "wasm32")]
pub async fn encode_bank(bank: Arc<SoundBank>) -> Result<Vec<u8>, String> {
    lawnforge_archive::save(lawnforge_archive::SAVE_BNK, bank.as_ref()).await
}

#[cfg(target_arch = "wasm32")]
pub async fn decode_bank(bytes: Arc<[u8]>) -> Result<DecodedBank, String> {
    lawnforge_archive::open(lawnforge_archive::OPEN_BNK, bytes).await
}
