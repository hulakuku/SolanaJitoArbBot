use anyhow::{Context, anyhow};
use reqwest::Url;
use serde_json::Value;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone)]
pub struct JitoClient {
    http: reqwest::Client,
    bundles_url: Url,
    uuids: Vec<String>,
    rr: Arc<AtomicUsize>,
}

impl JitoClient {
    pub fn new(base_url: &str, uuids: Vec<String>) -> anyhow::Result<Self> {
        let http = reqwest::Client::builder().build()?;
        let base_url = Url::parse(base_url).with_context(|| "parse jito.base_url")?;
        let bundles_url = base_url
            .join("api/v1/bundles")
            .with_context(|| "join /api/v1/bundles")?;
        Ok(Self {
            http,
            bundles_url,
            uuids,
            rr: Arc::new(AtomicUsize::new(0)),
        })
    }

    pub async fn get_tip_accounts(&self) -> anyhow::Result<Vec<String>> {
        let uuid = self.next_uuid();
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "getTipAccounts",
            "params": []
        });

        let resp = self
            .http
            .post(self.bundles_url.clone())
            .header("content-type", "application/json")
            .header("x-jito-auth", uuid)
            .json(&payload)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("jito getTipAccounts failed: {status} {body}"));
        }

        let v: Value = resp.json().await?;
        let result = v
            .get("result")
            .and_then(|x| x.as_array())
            .ok_or_else(|| anyhow!("jito getTipAccounts missing result array"))?;
        Ok(result
            .iter()
            .filter_map(|x| x.as_str().map(|s| s.to_string()))
            .collect())
    }

    pub async fn send_bundle_base64(&self, txs_base64: Vec<String>) -> anyhow::Result<String> {
        let uuid = self.next_uuid();
        let payload = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "sendBundle",
            "params": [
                txs_base64,
                { "encoding": "base64" }
            ]
        });

        let resp = self
            .http
            .post(self.bundles_url.clone())
            .header("content-type", "application/json")
            .header("x-jito-auth", uuid)
            .json(&payload)
            .send()
            .await?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            return Err(anyhow!("jito sendBundle failed: {status} {body}"));
        }

        let v: Value = resp.json().await?;
        if let Some(err) = v.get("error") {
            return Err(anyhow!("jito sendBundle rpc error: {err}"));
        }
        let bundle_id = v
            .get("result")
            .and_then(|x| x.as_str())
            .ok_or_else(|| anyhow!("jito sendBundle missing result"))?;
        Ok(bundle_id.to_string())
    }

    fn next_uuid(&self) -> String {
        let i = self.rr.fetch_add(1, Ordering::Relaxed);
        let idx = i % self.uuids.len();
        self.uuids[idx].clone()
    }
}
