import asyncio
import json
import logging

from jarvis_ml.proto import audio_pb2

from jarvis_ml.audio_store import AudioClip, AudioStore
from jarvis_ml.events import (
    make_audio_play_envelope,
    make_input_text_envelope,
    parse_agent_response,
)
from jarvis_ml.grpc_server import AudioPipelineServicer


class _StubSTT:
    def transcribe(self, pcm_bytes: bytes, sample_rate: int = 16000) -> tuple[str, str, float]:
        assert len(pcm_bytes) > 0
        assert sample_rate == 16000
        return "hello jarvis", "en", 250.0


class _DummyContext:
    async def abort(self, code, details):
        raise RuntimeError(f"aborted: {code}: {details}")


def test_events_round_trip_and_no_raw_pcm_in_nats():
    raw_in = make_input_text_envelope("trace-1", "hello", "en", 120.5)
    parsed_in = json.loads(raw_in.decode("utf-8"))
    assert parsed_in["trace_id"] == "trace-1"
    assert parsed_in["source"] == "ml-python/stt"
    assert parsed_in["payload"]["text"] == "hello"

    raw_play = make_audio_play_envelope("trace-1", "audio-1", 22050, 1, 500.0, "Hello!")
    parsed_play = json.loads(raw_play.decode("utf-8"))
    assert "pcm_data" not in parsed_play["payload"]
    assert parsed_play["payload"]["audio_id"] == "audio-1"
    assert parsed_play["payload"]["sample_rate"] == 22050

    agent_msg = json.dumps(
        {
            "trace_id": "trace-1",
            "timestamp": "2026-12-06T21:00:00Z",
            "source": "core-go/agent",
            "priority": "normal",
            "payload": {"text": "Hello!", "model": "jarvis-fast"},
        }
    ).encode("utf-8")
    assert parse_agent_response(agent_msg) == ("trace-1", "Hello!")

    err_msg = json.dumps(
        {
            "trace_id": "trace-1",
            "timestamp": "2026-12-06T21:00:00Z",
            "source": "core-go/agent",
            "priority": "normal",
            "payload": {"text": "", "error": "boom"},
        }
    ).encode("utf-8")
    assert parse_agent_response(err_msg) is None


def test_audio_store_lru_eviction():
    store = AudioStore(max_items=2)
    store.put("a", AudioClip("t1", b"1", 22050, 1, 10.0))
    store.put("b", AudioClip("t2", b"2", 22050, 1, 10.0))
    assert store.get("a") is not None  # 'a' is now MRU
    store.put("c", AudioClip("t3", b"3", 22050, 1, 10.0))
    assert store.get("b") is None
    assert store.get("a") is not None
    assert store.get("c") is not None


def test_grpc_transcribe_and_stream_audio():
    async def _run():
        store = AudioStore(max_items=4)
        published: list[tuple[str, str, str, float]] = []

        async def publish_text(trace_id: str, text: str, language: str, duration_ms: float) -> None:
            published.append((trace_id, text, language, duration_ms))

        servicer = AudioPipelineServicer(
            _StubSTT(),
            store,
            publish_text,
            logging.getLogger("test"),
        )

        async def chunk_iter():
            yield audio_pb2.AudioChunk(
                trace_id="trace-grpc-1",
                pcm_data=b"\x01\x00" * 1600,
                sample_rate=16000,
                is_final=True,
            )

        resp = await servicer.TranscribeStream(chunk_iter(), _DummyContext())
        assert resp.trace_id == "trace-grpc-1"
        assert resp.text == "hello jarvis"
        assert published == [("trace-grpc-1", "hello jarvis", "en", 250.0)]

        store.put(
            "trace-grpc-1",
            AudioClip("trace-grpc-1", b"abcd" * 5000, 22050, 1, 450.0),
        )
        chunks = []
        async for chunk in servicer.StreamAudio(
            audio_pb2.AudioRequest(trace_id="trace-grpc-1", audio_id="trace-grpc-1"),
            _DummyContext(),
        ):
            chunks.append(chunk)

        assert len(chunks) == 2
        assert chunks[-1].is_final is True
        assert b"".join(c.pcm_data for c in chunks) == b"abcd" * 5000

    asyncio.run(_run())
