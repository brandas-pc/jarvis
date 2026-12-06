import io
import subprocess
import sys
import wave
from pathlib import Path
from threading import Lock


class PiperTTS:
    """Lazy-loaded Piper TTS engine that auto-downloads the voice model on first use."""

    def __init__(self, voice_name: str, cache_dir: str) -> None:
        self._voice_name = voice_name
        self._voice_dir = Path(cache_dir) / "piper"
        self._voice = None
        self._lock = Lock()

    def _ensure_voice_downloaded(self) -> Path:
        self._voice_dir.mkdir(parents=True, exist_ok=True)
        onnx_path = self._voice_dir / f"{self._voice_name}.onnx"
        if not onnx_path.exists():
            subprocess.run(
                [
                    sys.executable,
                    "-m",
                    "piper.download_voices",
                    "--download-dir",
                    str(self._voice_dir),
                    self._voice_name,
                ],
                check=True,
            )
        return onnx_path

    def _get_voice(self):
        with self._lock:
            if self._voice is None:
                from piper import PiperVoice

                onnx_path = self._ensure_voice_downloaded()
                self._voice = PiperVoice.load(str(onnx_path))
            return self._voice

    def synthesize(self, text: str) -> tuple[bytes, int, int, float]:
        voice = self._get_voice()
        buf = io.BytesIO()
        with wave.open(buf, "wb") as wav_out:
            voice.synthesize_wav(text, wav_out)

        buf.seek(0)
        with wave.open(buf, "rb") as wav_in:
            sample_rate = wav_in.getframerate()
            channels = wav_in.getnchannels()
            sampwidth = wav_in.getsampwidth()
            frames = wav_in.getnframes()
            pcm_bytes = wav_in.readframes(frames)

        bytes_per_sample = max(1, sampwidth * channels)
        num_samples = len(pcm_bytes) / bytes_per_sample
        duration_ms = (num_samples / max(1, sample_rate)) * 1000.0
        return pcm_bytes, sample_rate, channels, duration_ms
