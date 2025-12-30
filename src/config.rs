use anyhow::{Context, anyhow};
use serde::Deserialize;
use solana_sdk::{pubkey::Pubkey, signature::Keypair};
use std::{fs, path::Path};

#[derive(Debug, Clone, Deserialize)]
pub struct AppConfig {
    pub rpc: RpcConfig,
    pub metis: MetisConfig,
    pub jito: JitoConfig,
    pub trading: TradingConfig,
    pub wallet: WalletConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RpcConfig {
    pub url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MetisConfig {
    pub base_url: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct JitoConfig {
    pub base_url: String,
    pub uuids: Vec<String>,
    pub tip_lamports: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TradingConfig {
    pub base_token: BaseToken,
    pub quote_mints: Vec<String>,
    pub base_amount: u64,
    pub min_profit: u64,
    pub poll_interval_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WalletConfig {
    pub private_key: String,
}

#[allow(clippy::upper_case_acronyms)]
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum BaseToken {
    USDC,
    WSOL,
}

impl BaseToken {
    pub fn mint(&self) -> Pubkey {
        match self {
            BaseToken::USDC => "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"
                .parse()
                .expect("valid USDC mint"),
            BaseToken::WSOL => "So11111111111111111111111111111111111111112"
                .parse()
                .expect("valid WSOL mint"),
        }
    }
}

pub fn load_config(path: &Path) -> anyhow::Result<AppConfig> {
    let raw =
        fs::read_to_string(path).with_context(|| format!("read config: {}", path.display()))?;
    let cfg: AppConfig = toml::from_str(&raw).with_context(|| "parse config toml")?;

    if cfg.jito.uuids.is_empty() {
        return Err(anyhow!("jito.uuids is empty"));
    }
    if cfg.trading.quote_mints.is_empty() {
        return Err(anyhow!("trading.quote_mints is empty"));
    }
    Ok(cfg)
}

pub fn parse_keypair(private_key: &str) -> anyhow::Result<Keypair> {
    let trimmed = private_key.trim();
    if trimmed.is_empty() {
        return Err(anyhow!("wallet.private_key is empty"));
    }

    if trimmed.starts_with('[') {
        let bytes: Vec<u8> = serde_json::from_str(trimmed)
            .with_context(|| "parse wallet.private_key as json bytes")?;
        return Keypair::try_from(bytes.as_slice())
            .map_err(|e| anyhow!("invalid json keypair bytes: {e}"));
    }

    let bytes = bs58::decode(trimmed)
        .into_vec()
        .with_context(|| "decode wallet.private_key as base58")?;
    Keypair::try_from(bytes.as_slice()).map_err(|e| anyhow!("invalid base58 keypair bytes: {e}"))
}
