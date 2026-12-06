import json
from datetime import UTC, datetime
from typing import Any

SUBJECT_INPUT_TEXT = "jarvis.input.text"
SUBJECT_AGENT_RESPONSE = "jarvis.agent.response"
SUBJECT_AUDIO_PLAY = "jarvis.audio.play"
SUBJECT_SYS_STATE_ML = "jarvis.sys.state.ml-python"


def make_envelope(
    trace_id: str,
    source: str,
    priority: str,
    payload: dict[str, Any],
) -> bytes:
    env = {
        "trace_id": trace_id,
        "timestamp": datetime.now(UTC).isoformat().replace("+00:00", "Z"),
        "source": source,
        "priority": priority,
        "payload": payload,
    }
    return json.dumps(env, ensure_ascii=False).encode("utf-8")


def make_input_text_envelope(
    trace_id: str,
    text: str,
    language: str,
    duration_ms: float,
) -> bytes:
    return make_envelope(
        trace_id=trace_id,
        source="ml-python/stt",
        priority="normal",
        payload={
            "text": text,
            "language": language,
            "duration_ms": round(duration_ms, 2),
        },
    )


def make_audio_play_envelope(
    trace_id: str,
    audio_id: str,
    sample_rate: int,
    channels: int,
    duration_ms: float,
    text: str,
) -> bytes:
    # Metadata only: raw PCM audio never travels over NATS.
    return make_envelope(
        trace_id=trace_id,
        source="ml-python/tts",
        priority="normal",
        payload={
            "audio_id": audio_id,
            "sample_rate": sample_rate,
            "channels": channels,
            "duration_ms": round(duration_ms, 2),
            "text": text,
        },
    )


def parse_agent_response(raw: bytes) -> tuple[str, str] | None:
    try:
        env = json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError):
        return None

    if not isinstance(env, dict):
        return None

    trace_id = env.get("trace_id")
    payload = env.get("payload")
    if not isinstance(trace_id, str) or not trace_id.strip():
        return None
    if not isinstance(payload, dict):
        return None

    if payload.get("error"):
        return None

    text = payload.get("text")
    if not isinstance(text, str) or not text.strip():
        return None

    return trace_id, text.strip()
