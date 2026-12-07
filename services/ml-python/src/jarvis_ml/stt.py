from pathlib import Path
from threading import Lock

import numpy as np


class WhisperSTT:
    """Lazy-loaded faster-whisper CPU speech-to-text engine."""

    def __init__(
        self,
        model_name: str,
        compute_type: str,
        cache_dir: str,
        language: str | None = None,
    ) -> None:
        self._model_name = model_name
        self._compute_type = compute_type
        self._cache_dir = Path(cache_dir) / "whisper"
        self._language = language
        self._model = None
        self._lock = Lock()

    def _get_model(self):
        with self._lock:
            if self._model is None:
                from faster_whisper import WhisperModel

                self._cache_dir.mkdir(parents=True, exist_ok=True)
                self._model = WhisperModel(
                    self._model_name,
                    device="cpu",
                    compute_type=self._compute_type,
                    download_root=str(self._cache_dir),
                )
            return self._model

    def transcribe(self, pcm_bytes: bytes, sample_rate: int = 16000) -> tuple[str, str, float]:
        if not pcm_bytes:
            return "", "en", 0.0

        rate = sample_rate if sample_rate > 0 else 16000
        samples = np.frombuffer(pcm_bytes, dtype="<i2").astype(np.float32) / 32768.0
        duration_ms = (len(samples) / rate) * 1000.0

        if rate != 16000 and len(samples) > 1:
            target_len = max(1, round(len(samples) * 16000 / rate))
            x_old = np.linspace(0.0, 1.0, num=len(samples), endpoint=False)
            x_new = np.linspace(0.0, 1.0, num=target_len, endpoint=False)
            samples = np.interp(x_new, x_old, samples).astype(np.float32)

        model = self._get_model()
        segments, info = model.transcribe(samples, language=self._language, vad_filter=True)
        text = " ".join(seg.text.strip() for seg in segments if seg.text.strip()).strip()
        language = getattr(info, "language", None) or "en"
        return text, language, duration_ms
