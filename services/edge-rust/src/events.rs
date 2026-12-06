use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use uuid::Uuid;

pub const SUBJECT_INPUT_TEXT: &str = "jarvis.input.text";
pub const SUBJECT_AGENT_RESPONSE: &str = "jarvis.agent.response";
pub const SUBJECT_AUDIO_PLAY: &str = "jarvis.audio.play";
pub const SUBJECT_SYS_STATE_EDGE: &str = "jarvis.sys.state.edge-rust";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Low,
    Normal,
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    pub trace_id: String,
    pub timestamp: String,
    pub source: String,
    pub priority: Priority,
    pub payload: Map<String, Value>,
}

impl Envelope {
    pub fn new_input_text(text: &str) -> Self {
        let mut payload = Map::new();
        payload.insert("text".to_string(), Value::String(text.to_string()));
        Self {
            trace_id: Uuid::now_v7().to_string(),
            timestamp: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            source: "edge-rust/cli".to_string(),
            priority: Priority::Normal,
            payload,
        }
    }

    pub fn new_state(status: &str) -> Self {
        let mut payload = Map::new();
        payload.insert("status".to_string(), Value::String(status.to_string()));
        Self {
            trace_id: Uuid::now_v7().to_string(),
            timestamp: Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true),
            source: "edge-rust/cli".to_string(),
            priority: Priority::Low,
            payload,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentReply {
    pub text: String,
    pub model: Option<String>,
    pub iterations: Option<u64>,
    pub error: Option<String>,
}

pub fn parse_agent_response(bytes: &[u8]) -> Result<(Envelope, AgentReply), String> {
    let env: Envelope =
        serde_json::from_slice(bytes).map_err(|err| format!("invalid envelope JSON: {err}"))?;

    let text = env
        .payload
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();

    let model = env
        .payload
        .get("model")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let iterations = env.payload.get("iterations").and_then(Value::as_u64);

    let error = env
        .payload
        .get("error")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);

    let reply = AgentReply {
        text,
        model,
        iterations,
        error,
    };

    Ok((env, reply))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioPlayMeta {
    pub audio_id: String,
    pub sample_rate: u32,
}

pub fn parse_audio_play(bytes: &[u8]) -> Result<(Envelope, AudioPlayMeta), String> {
    let env: Envelope =
        serde_json::from_slice(bytes).map_err(|err| format!("invalid audio.play JSON: {err}"))?;

    let audio_id = env
        .payload
        .get("audio_id")
        .and_then(Value::as_str)
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| "audio.play missing payload.audio_id".to_string())?
        .to_string();

    let sample_rate = env
        .payload
        .get("sample_rate")
        .and_then(Value::as_u64)
        .filter(|&r| r > 0)
        .unwrap_or(22_050) as u32;

    Ok((
        env,
        AudioPlayMeta {
            audio_id,
            sample_rate,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_input_text_generates_uuidv7_and_valid_envelope() {
        let env = Envelope::new_input_text("hello jarvis");
        let parsed_uuid = Uuid::parse_str(&env.trace_id).expect("trace_id must be valid UUID");
        assert_eq!(parsed_uuid.get_version_num(), 7);

        chrono::DateTime::parse_from_rfc3339(&env.timestamp)
            .expect("timestamp must be valid RFC3339");
        assert_eq!(env.source, "edge-rust/cli");
        assert_eq!(env.priority, Priority::Normal);
        assert_eq!(
            env.payload.get("text").and_then(Value::as_str),
            Some("hello jarvis")
        );

        let serialized = serde_json::to_vec(&env).expect("serialize envelope");
        let round_trip: Envelope =
            serde_json::from_slice(&serialized).expect("deserialize envelope");
        assert_eq!(round_trip.trace_id, env.trace_id);
    }

    #[test]
    fn envelope_rejects_unknown_top_level_field() {
        let raw = r#"{
            "trace_id": "019af000-0000-7000-8000-000000000001",
            "timestamp": "2026-12-06T17:30:00Z",
            "source": "edge-rust/cli",
            "priority": "normal",
            "payload": {"text": "hi"},
            "unexpected": true
        }"#;

        let res = serde_json::from_str::<Envelope>(raw);
        assert!(res.is_err(), "expected unknown top-level field to fail");
    }

    #[test]
    fn parse_agent_response_extracts_success_and_error() {
        let ok_raw = br#"{
            "trace_id": "019af000-0000-7000-8000-000000000001",
            "timestamp": "2026-12-06T17:30:05Z",
            "source": "core-go/agent",
            "priority": "normal",
            "payload": {"text": "Hello!", "model": "jarvis-fast", "iterations": 0}
        }"#;
        let (env, reply) = parse_agent_response(ok_raw).expect("parse ok reply");
        assert_eq!(env.trace_id, "019af000-0000-7000-8000-000000000001");
        assert_eq!(reply.text, "Hello!");
        assert_eq!(reply.model.as_deref(), Some("jarvis-fast"));
        assert_eq!(reply.iterations, Some(0));
        assert_eq!(reply.error, None);

        let err_raw = br#"{
            "trace_id": "019af000-0000-7000-8000-000000000002",
            "timestamp": "2026-12-06T17:30:06Z",
            "source": "core-go/agent",
            "priority": "normal",
            "payload": {"text": "", "model": "jarvis-fast", "iterations": 6, "error": "circuit breaker tripped"}
        }"#;
        let (_, err_reply) = parse_agent_response(err_raw).expect("parse err reply");
        assert_eq!(err_reply.error.as_deref(), Some("circuit breaker tripped"));
        assert_eq!(err_reply.iterations, Some(6));
    }

    #[test]
    fn parse_audio_play_extracts_metadata() {
        let raw = br#"{
            "trace_id": "019af000-0000-7000-8000-000000000003",
            "timestamp": "2026-12-06T21:00:00Z",
            "source": "ml-python/tts",
            "priority": "normal",
            "payload": {"audio_id": "019af000-0000-7000-8000-000000000003", "sample_rate": 22050, "channels": 1}
        }"#;
        let (env, meta) = parse_audio_play(raw).expect("parse audio.play");
        assert_eq!(env.trace_id, "019af000-0000-7000-8000-000000000003");
        assert_eq!(meta.audio_id, "019af000-0000-7000-8000-000000000003");
        assert_eq!(meta.sample_rate, 22050);
    }
}
