use anyhow::{Context, anyhow};
use reqwest::Url;
use serde_json::Value;

#[derive(Clone)]
pub struct MetisClient {
    http: reqwest::Client,
    base_url: Url,
}

impl MetisClient {
    pub fn new(base_url: &str) -> anyhow::Result<Self> {
        let base_url = Url::parse(base_url).with_context(|| "parse metis.base_url")?;
        let http = reqwest::Client::builder().build()?;
        Ok(Self { http, base_url })
    }

    pub async fn quote(
        &self,
        input_mint: &str,
        output_mint: &str,
        amount: u64,
        slippage_bps: u16,
    ) -> anyhow::Result<MetisQuote> {
        let candidates = ["v6/quote"];

        for path in candidates {
            let mut url = self
                .base_url
                .join(path)
                .with_context(|| format!("join metis quote url with {path}"))?;

            {
                let mut qp = url.query_pairs_mut();
                qp.append_pair("inputMint", input_mint);
                qp.append_pair("outputMint", output_mint);
                qp.append_pair("amount", &amount.to_string());
                qp.append_pair("slippageBps", &slippage_bps.to_string());
            }

            let resp = self.http.get(url).send().await?;
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                continue;
            }
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(anyhow!("metis quote failed: {status} {body}"));
            }

            let v: Value = resp.json().await?;
            let quote_obj = unwrap_quote_object(v)?;
            let out_amount = get_u64_str_field(&quote_obj, "outAmount")?;
            return Ok(MetisQuote {
                raw: quote_obj,
                out_amount,
            });
        }

        Err(anyhow!(
            "metis quote endpoint not found on {}",
            self.base_url
        ))
    }

    pub async fn swap(&self, user_pubkey: &str, quote: &Value) -> anyhow::Result<String> {
        let candidates = ["v6/swap"];
        let payload = serde_json::json!({
            "userPublicKey": user_pubkey,
            "quoteResponse": quote,
            "wrapAndUnwrapSol": true,
            "dynamicComputeUnitLimit": true
        });

        for path in candidates {
            let url = self
                .base_url
                .join(path)
                .with_context(|| format!("join metis swap url with {path}"))?;
            let resp = self.http.post(url).json(&payload).send().await?;
            if resp.status() == reqwest::StatusCode::NOT_FOUND {
                continue;
            }
            if !resp.status().is_success() {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                return Err(anyhow!("metis swap failed: {status} {body}"));
            }

            let v: Value = resp.json().await?;
            let swap_tx = v
                .get("swapTransaction")
                .and_then(|x| x.as_str())
                .ok_or_else(|| anyhow!("metis swap response missing swapTransaction"))?;
            return Ok(swap_tx.to_string());
        }

        Err(anyhow!(
            "metis swap endpoint not found on {}",
            self.base_url
        ))
    }
}

#[derive(Debug, Clone)]
pub struct MetisQuote {
    pub raw: Value,
    pub out_amount: u64,
}

fn get_u64_str_field(v: &Value, key: &str) -> anyhow::Result<u64> {
    let s = v
        .get(key)
        .and_then(|x| x.as_str())
        .ok_or_else(|| anyhow!("missing field {key}"))?;
    s.parse::<u64>()
        .with_context(|| format!("parse {key} as u64"))
}

fn unwrap_quote_object(v: Value) -> anyhow::Result<Value> {
    if let Some(data) = v.get("data").and_then(|x| x.as_array()) {
        let first = data
            .first()
            .cloned()
            .ok_or_else(|| anyhow!("metis quote response has empty data array"))?;
        return Ok(first);
    }
    Ok(v)
}
