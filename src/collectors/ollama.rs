use crate::model::{OllamaInfo, OllamaModelRunning};
use serde::Deserialize;
use std::time::Duration;

#[derive(Deserialize, Default)]
struct PsResponse {
    #[serde(default)]
    models: Vec<PsModel>,
}

#[derive(Deserialize, Default)]
struct PsModel {
    #[serde(default)]
    name: String,
    #[serde(default)]
    model: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    size_vram: u64,
    context_length: Option<u64>,
    #[serde(default)]
    expires_at: String,
    #[serde(default)]
    details: ModelDetails,
}

#[derive(Deserialize, Default)]
struct ModelDetails {
    #[serde(default)]
    parameter_size: String,
    #[serde(default)]
    quantization_level: String,
}

#[derive(Deserialize, Default)]
struct TagsResponse {
    #[serde(default)]
    models: Vec<TagModel>,
}

#[derive(Deserialize, Default)]
struct TagModel {
    #[serde(default)]
    size: u64,
}

pub struct OllamaCollector {
    endpoint: String,
    agent: ureq::Agent,
}

impl OllamaCollector {
    pub fn new(endpoint: String) -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_millis(400))
            .timeout_read(Duration::from_millis(800))
            .build();
        Self {
            endpoint: endpoint.trim_end_matches('/').to_string(),
            agent,
        }
    }

    pub fn collect(&self) -> OllamaInfo {
        let ps_url = format!("{}/api/ps", self.endpoint);
        let tags_url = format!("{}/api/tags", self.endpoint);

        let ps_res: Option<PsResponse> = self
            .agent
            .get(&ps_url)
            .call()
            .ok()
            .and_then(|r| r.into_json().ok());

        let Some(ps) = ps_res else {
            return OllamaInfo {
                online: false,
                endpoint: self.endpoint.clone(),
                ..Default::default()
            };
        };

        let tags: TagsResponse = self
            .agent
            .get(&tags_url)
            .call()
            .ok()
            .and_then(|r| r.into_json().ok())
            .unwrap_or_default();

        let installed_count = tags.models.len();
        let installed_total_bytes: u64 = tags.models.iter().map(|m| m.size).sum();

        let mut total_vram_bytes = 0u64;
        let running: Vec<OllamaModelRunning> = ps
            .models
            .into_iter()
            .map(|m| {
                total_vram_bytes = total_vram_bytes.saturating_add(m.size_vram);
                let name = if !m.name.is_empty() { m.name } else { m.model };
                OllamaModelRunning {
                    name,
                    size_bytes: m.size,
                    size_vram_bytes: m.size_vram,
                    context_length: m.context_length,
                    quantization: m.details.quantization_level,
                    parameter_size: m.details.parameter_size,
                    expires_at: m.expires_at,
                }
            })
            .collect();

        OllamaInfo {
            online: true,
            endpoint: self.endpoint.clone(),
            running,
            installed_count,
            installed_total_bytes,
            total_vram_bytes,
        }
    }

    pub fn unload_model(&self, model: &str) -> bool {
        let url = format!("{}/api/generate", self.endpoint);
        let body = serde_json::json!({
            "model": model,
            "prompt": "",
            "keep_alive": 0
        });
        self.agent
            .post(&url)
            .send_json(body)
            .map(|r| r.status() < 400)
            .unwrap_or(false)
    }
}
