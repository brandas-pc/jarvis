import asyncio
import json
import logging
import signal
import sys

import grpc
import nats

from jarvis_ml.audio_store import AudioClip, AudioStore
from jarvis_ml.config import Config
from jarvis_ml.events import (
    SUBJECT_AGENT_RESPONSE,
    SUBJECT_AUDIO_PLAY,
    SUBJECT_INPUT_TEXT,
    SUBJECT_SYS_STATE_ML,
    make_audio_play_envelope,
    make_envelope,
    make_input_text_envelope,
    parse_agent_response,
)
from jarvis_ml.grpc_server import AudioPipelineServicer
from jarvis_ml.proto import audio_pb2_grpc
from jarvis_ml.stt import WhisperSTT
from jarvis_ml.tts import PiperTTS


class JsonFormatter(logging.Formatter):
    def format(self, record: logging.LogRecord) -> str:
        payload = {
            "level": record.levelname,
            "msg": record.getMessage(),
            "logger": record.name,
        }
        for key in ("trace_id", "language", "duration_ms", "chars", "audio_id", "sample_rate"):
            val = getattr(record, key, None)
            if val is not None:
                payload[key] = val
        if record.exc_info:
            payload["error"] = self.formatException(record.exc_info)
        return json.dumps(payload, ensure_ascii=False)


def setup_logger() -> logging.Logger:
    logger = logging.getLogger("jarvis-ml")
    logger.setLevel(logging.INFO)
    handler = logging.StreamHandler(sys.stdout)
    handler.setFormatter(JsonFormatter())
    logger.handlers = [handler]
    return logger


async def run() -> None:
    logger = setup_logger()
    cfg = Config.from_env()

    nc = await nats.connect(cfg.nats_url, name="jarvis-ml-python")
    audio_store = AudioStore(max_items=cfg.audio_cache_max_items)
    stt = WhisperSTT(cfg.stt_model, cfg.stt_compute_type, cfg.model_cache_dir, cfg.stt_language)
    tts = PiperTTS(cfg.piper_voice, cfg.model_cache_dir)

    async def publish_text(trace_id: str, text: str, language: str, duration_ms: float) -> None:
        env = make_input_text_envelope(trace_id, text, language, duration_ms)
        await nc.publish(SUBJECT_INPUT_TEXT, env)
        await nc.flush()

    async def on_agent_response(msg) -> None:
        parsed = parse_agent_response(msg.data)
        if parsed is None:
            return
        trace_id, text = parsed

        try:
            pcm_bytes, sample_rate, channels, duration_ms = await asyncio.to_thread(
                tts.synthesize, text
            )
        except Exception:
            logger.exception("tts synthesis failed", extra={"trace_id": trace_id})
            return

        audio_id = trace_id
        audio_store.put(
            audio_id,
            AudioClip(
                trace_id=trace_id,
                pcm_data=pcm_bytes,
                sample_rate=sample_rate,
                channels=channels,
                duration_ms=duration_ms,
            ),
        )

        meta_env = make_audio_play_envelope(
            trace_id=trace_id,
            audio_id=audio_id,
            sample_rate=sample_rate,
            channels=channels,
            duration_ms=duration_ms,
            text=text,
        )
        await nc.publish(SUBJECT_AUDIO_PLAY, meta_env)
        await nc.flush()
        logger.info(
            "published tts audio metadata",
            extra={
                "trace_id": trace_id,
                "audio_id": audio_id,
                "sample_rate": sample_rate,
                "duration_ms": round(duration_ms, 2),
            },
        )

    sub = await nc.subscribe(SUBJECT_AGENT_RESPONSE, cb=on_agent_response)

    server = grpc.aio.server()
    servicer = AudioPipelineServicer(stt, audio_store, publish_text, logger)
    audio_pb2_grpc.add_AudioPipelineServicer_to_server(servicer, server)
    server.add_insecure_port(cfg.grpc_bind)
    await server.start()

    startup_env = make_envelope(
        trace_id="ml-python-startup",
        source="ml-python/worker",
        priority="low",
        payload={
            "status": "ready",
            "stt_model": cfg.stt_model,
            "tts_engine": cfg.tts_engine,
            "piper_voice": cfg.piper_voice,
            "grpc_bind": cfg.grpc_bind,
        },
    )
    await nc.publish(SUBJECT_SYS_STATE_ML, startup_env)
    await nc.flush()

    logger.info(
        f"ml-python worker started on {cfg.grpc_bind} (stt={cfg.stt_model}, tts={cfg.tts_engine})"
    )

    stop_event = asyncio.Event()
    loop = asyncio.get_running_loop()
    for sig in (signal.SIGINT, signal.SIGTERM):
        loop.add_signal_handler(sig, stop_event.set)

    await stop_event.wait()
    logger.info("shutting down ml-python worker")
    await sub.unsubscribe()
    await server.stop(grace=5)
    await nc.drain()


def main() -> None:
    asyncio.run(run())


if __name__ == "__main__":
    main()
