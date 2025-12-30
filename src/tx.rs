use anyhow::{Context, anyhow};
use base64::Engine;
use solana_sdk::{
    hash::Hash,
    pubkey::Pubkey,
    signature::{Keypair, Signer},
    transaction::{Transaction, VersionedTransaction},
};
use solana_system_interface::instruction as system_instruction;

pub fn sign_metis_swap_tx_base64(swap_tx_base64: &str, signer: &Keypair) -> anyhow::Result<String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(swap_tx_base64)
        .with_context(|| "decode metis swapTransaction base64")?;

    let unsigned: VersionedTransaction =
        bincode::deserialize(&bytes).with_context(|| "deserialize versioned transaction")?;

    let signed = VersionedTransaction::try_new(unsigned.message, &[signer])
        .map_err(|e| anyhow!("sign versioned transaction: {e}"))?;

    let out_bytes = bincode::serialize(&signed).with_context(|| "serialize signed transaction")?;
    Ok(base64::engine::general_purpose::STANDARD.encode(out_bytes))
}

pub fn build_tip_tx_base64(
    payer: &Keypair,
    tip_account: Pubkey,
    tip_lamports: u64,
    recent_blockhash: Hash,
) -> anyhow::Result<String> {
    let ix = system_instruction::transfer(&payer.pubkey(), &tip_account, tip_lamports);
    let tx = Transaction::new_signed_with_payer(
        &[ix],
        Some(&payer.pubkey()),
        &[payer],
        recent_blockhash,
    );
    let vtx = VersionedTransaction::from(tx);
    let bytes = bincode::serialize(&vtx).with_context(|| "serialize tip transaction")?;
    Ok(base64::engine::general_purpose::STANDARD.encode(bytes))
}
