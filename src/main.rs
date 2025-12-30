mod config;
mod jito;
mod metis;
mod tx;

use anyhow::Context;
use solana_client::nonblocking::rpc_client::RpcClient;
use solana_commitment_config::CommitmentConfig;
use solana_sdk::{pubkey::Pubkey, signature::Signer};
use std::{path::PathBuf, time::Duration};
use tracing::{info, warn};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
        .init();

    let cfg_path = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("config.toml"));
    let cfg = config::load_config(&cfg_path).with_context(|| "load config")?;

    let rpc = RpcClient::new_with_commitment(cfg.rpc.url.clone(), CommitmentConfig::confirmed());
    let signer = config::parse_keypair(&cfg.wallet.private_key)?;

    let metis = metis::MetisClient::new(&cfg.metis.base_url)?;
    let jito = jito::JitoClient::new(&cfg.jito.base_url, cfg.jito.uuids.clone())?;
    let tip_accounts = jito.get_tip_accounts().await.unwrap_or_default();

    let base_mint = cfg.trading.base_token.mint().to_string();
    let quote_mints: Vec<String> = cfg
        .trading
        .quote_mints
        .iter()
        .filter(|m| *m != &base_mint)
        .cloned()
        .collect();

    let mut tip_rr: usize = 0;
    let mut interval = tokio::time::interval(Duration::from_millis(cfg.trading.poll_interval_ms));
    loop {
        interval.tick().await;

        let mut best: Option<(String, serde_json::Value, serde_json::Value, i128)> = None;
        for quote_mint in &quote_mints {
            let leg1 = metis
                .quote(&base_mint, quote_mint, cfg.trading.base_amount, 0)
                .await;
            let Ok(leg1) = leg1 else {
                continue;
            };

            let leg2 = metis
                .quote(quote_mint, &base_mint, leg1.out_amount, 0)
                .await;
            let Ok(leg2) = leg2 else {
                continue;
            };

            let profit = leg2.out_amount as i128 - cfg.trading.base_amount as i128;
            if profit < cfg.trading.min_profit as i128 {
                continue;
            }

            match &best {
                Some((_, _, _, best_profit)) if *best_profit >= profit => {}
                _ => best = Some((quote_mint.clone(), leg1.raw, leg2.raw, profit)),
            }
        }

        let Some((quote_mint, leg1_quote, leg2_quote, profit)) = best else {
            continue;
        };

        info!(
            base_mint = %base_mint,
            quote_mint = %quote_mint,
            base_amount = %cfg.trading.base_amount,
            profit,
            "arbitrage opportunity"
        );

        let user_pubkey = signer.pubkey().to_string();
        let swap1 = metis.swap(&user_pubkey, &leg1_quote).await;
        let swap2 = metis.swap(&user_pubkey, &leg2_quote).await;
        let (swap1, swap2) = match (swap1, swap2) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(e), _) | (_, Err(e)) => {
                warn!(error = %e, "metis swap failed");
                continue;
            }
        };

        let signed1 = tx::sign_metis_swap_tx_base64(&swap1, &signer)?;
        let signed2 = tx::sign_metis_swap_tx_base64(&swap2, &signer)?;

        let mut bundle = Vec::with_capacity(3);
        if cfg.jito.tip_lamports > 0 && !tip_accounts.is_empty() {
            let tip_account = tip_accounts[tip_rr % tip_accounts.len()].clone();
            tip_rr = tip_rr.wrapping_add(1);
            let tip_account: Pubkey = tip_account.parse()?;
            let bh = rpc.get_latest_blockhash().await?;
            let tip_tx = tx::build_tip_tx_base64(&signer, tip_account, cfg.jito.tip_lamports, bh)?;
            bundle.push(tip_tx);
        }

        bundle.push(signed1);
        bundle.push(signed2);

        let bundle_id = jito.send_bundle_base64(bundle).await?;
        info!(bundle_id = %bundle_id, "bundle submitted");
    }
}
