use std::sync::Arc;

use wwise_bnk::{DecodeOptions, SoundBank, SoundBankReader, media::BankLinks};

pub fn read_links(bytes: &[u8]) -> Result<BankLinks, String> {
    SoundBankReader::with_options(std::io::Cursor::new(bytes), DecodeOptions::permissive())
        .and_then(|mut bank| bank.scan_links())
        .map_err(|e| e.to_string())
}

pub async fn index_bank(bytes: Vec<u8>) -> Result<BankLinks, String> {
    #[cfg(target_arch = "wasm32")]
    {
        lawnforge_archive::open(lawnforge_archive::INDEX_BNK, bytes).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = futures_channel::oneshot::channel();
        rayon::spawn(move || {
            let _ = sender.send(read_links(&bytes));
        });
        receiver.await.map_err(|e| e.to_string())?
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub struct DecodedBank {
    pub bank: SoundBank,
    pub permissive: bool,
    pub strict_error: Option<String>,
}

pub fn decode_owned(bytes: &[u8]) -> Result<DecodedBank, String> {
    match wwise_bnk::from_bytes(bytes) {
        Ok(bank) => Ok(DecodedBank {
            bank,
            permissive: false,
            strict_error: None,
        }),
        Err(strict_error) => wwise_bnk::from_bytes_lossless(bytes)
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
        let result = wwise_bnk::to_bytes(&bank).map_err(|error| error.to_string());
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
