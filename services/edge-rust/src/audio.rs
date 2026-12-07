use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};

pub const TARGET_SAMPLE_RATE: u32 = 16_000;

/// Downmixes multi-channel f32 audio and resamples linearly to 16 kHz mono signed 16-bit PCM.
pub fn resample_to_16k_mono_i16(samples: &[f32], channels: usize, in_rate: u32) -> Vec<i16> {
    let ch = channels.max(1);
    let frames = samples.len() / ch;
    if frames == 0 || in_rate == 0 {
        return Vec::new();
    }

    let mut mono = Vec::with_capacity(frames);
    for frame in samples.chunks_exact(ch) {
        let sum: f32 = frame.iter().copied().sum();
        mono.push((sum / ch as f32).clamp(-1.0, 1.0));
    }

    if in_rate == TARGET_SAMPLE_RATE || mono.len() == 1 {
        return mono
            .into_iter()
            .map(|s| (s * i16::MAX as f32).round() as i16)
            .collect();
    }

    let out_len = ((mono.len() as u64 * TARGET_SAMPLE_RATE as u64) / in_rate as u64).max(1) as usize;
    let mut out = Vec::with_capacity(out_len);
    let last_idx = mono.len() - 1;

    for i in 0..out_len {
        let pos = (i as f64) * (in_rate as f64) / (TARGET_SAMPLE_RATE as f64);
        let idx = (pos.floor() as usize).min(last_idx);
        let frac = (pos - idx as f64) as f32;
        let s0 = mono[idx];
        let s1 = mono[(idx + 1).min(last_idx)];
        let interp = s0 + (s1 - s0) * frac;
        out.push((interp.clamp(-1.0, 1.0) * i16::MAX as f32).round() as i16);
    }

    out
}

pub fn pcm_i16_to_le_bytes(samples: &[i16]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(samples.len() * 2);
    for &s in samples {
        bytes.extend_from_slice(&s.to_le_bytes());
    }
    bytes
}

pub fn le_bytes_to_pcm_i16(bytes: &[u8]) -> Vec<i16> {
    bytes
        .chunks_exact(2)
        .map(|c| i16::from_le_bytes([c[0], c[1]]))
        .collect()
}

pub struct RecordingSession {
    stream: Stream,
    buffer: Arc<Mutex<Vec<f32>>>,
    channels: usize,
    sample_rate: u32,
}

impl RecordingSession {
    pub fn start() -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_input_device()
            .ok_or_else(|| "no default audio input device found".to_string())?;
        let supported = device
            .default_input_config()
            .map_err(|e| format!("failed to query default input config: {e}"))?;

        let sample_format = supported.sample_format();
        let config: StreamConfig = supported.into();
        let channels = config.channels as usize;
        let sample_rate = config.sample_rate.0;
        let buffer: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::new()));
        let buf_clone = Arc::clone(&buffer);

        let err_fn = |err| eprintln!("audio input stream error: {err}");
        let stream = match sample_format {
            SampleFormat::F32 => device.build_input_stream(
                &config,
                move |data: &[f32], _| {
                    if let Ok(mut guard) = buf_clone.lock() {
                        guard.extend_from_slice(data);
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::I16 => device.build_input_stream(
                &config,
                move |data: &[i16], _| {
                    if let Ok(mut guard) = buf_clone.lock() {
                        guard.extend(data.iter().map(|&s| s as f32 / i16::MAX as f32));
                    }
                },
                err_fn,
                None,
            ),
            SampleFormat::U16 => device.build_input_stream(
                &config,
                move |data: &[u16], _| {
                    if let Ok(mut guard) = buf_clone.lock() {
                        guard.extend(
                            data.iter()
                                .map(|&s| (s as f32 - 32768.0) / 32768.0),
                        );
                    }
                },
                err_fn,
                None,
            ),
            other => return Err(format!("unsupported input sample format: {other:?}")),
        }
        .map_err(|e| format!("failed to build input stream: {e}"))?;

        stream
            .play()
            .map_err(|e| format!("failed to start input stream: {e}"))?;

        Ok(Self {
            stream,
            buffer,
            channels,
            sample_rate,
        })
    }

    pub fn stop(self) -> Result<Vec<u8>, String> {
        drop(self.stream);
        let raw = self
            .buffer
            .lock()
            .map_err(|_| "recording buffer lock poisoned".to_string())?
            .clone();
        let i16_16k = resample_to_16k_mono_i16(&raw, self.channels, self.sample_rate);
        Ok(pcm_i16_to_le_bytes(&i16_16k))
    }
}

pub fn play_pcm_i16(
    pcm_bytes: &[u8],
    src_sample_rate: u32,
    cancel: Arc<AtomicBool>,
) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    let mono_i16 = le_bytes_to_pcm_i16(pcm_bytes);
    if mono_i16.is_empty() {
        return Ok(());
    }

    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no default audio output device found".to_string())?;
    let supported = device
        .default_output_config()
        .map_err(|e| format!("failed to query default output config: {e}"))?;

    let sample_format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let out_channels = config.channels.max(1) as usize;
    let out_rate = config.sample_rate.0.max(1);

    let mono_f32: Vec<f32> = mono_i16
        .iter()
        .map(|&s| (s as f32 / i16::MAX as f32).clamp(-1.0, 1.0))
        .collect();
    let resampled = resample_mono_f32(&mono_f32, src_sample_rate.max(1), out_rate);
    let duration_ms = ((resampled.len() as u64 * 1000) / out_rate as u64).max(50);

    let mut interleaved = VecDeque::with_capacity(resampled.len() * out_channels);
    for s in resampled {
        for _ in 0..out_channels {
            interleaved.push_back(s);
        }
    }

    let queue = Arc::new(Mutex::new(interleaved));
    let queue_clone = Arc::clone(&queue);
    let err_fn = |err| eprintln!("audio output stream error: {err}");

    let stream = match sample_format {
        SampleFormat::F32 => device.build_output_stream(
            &config,
            move |data: &mut [f32], _| {
                if let Ok(mut q) = queue_clone.lock() {
                    for slot in data.iter_mut() {
                        *slot = q.pop_front().unwrap_or(0.0);
                    }
                }
            },
            err_fn,
            None,
        ),
        SampleFormat::I16 => device.build_output_stream(
            &config,
            move |data: &mut [i16], _| {
                if let Ok(mut q) = queue_clone.lock() {
                    for slot in data.iter_mut() {
                        let sample = q.pop_front().unwrap_or(0.0);
                        *slot = (sample * i16::MAX as f32).round() as i16;
                    }
                }
            },
            err_fn,
            None,
        ),
        other => return Err(format!("unsupported output sample format: {other:?}")),
    }
    .map_err(|e| format!("failed to build output stream: {e}"))?;

    stream
        .play()
        .map_err(|e| format!("failed to start output stream: {e}"))?;

    let deadline = Instant::now() + Duration::from_millis(duration_ms + 120);
    while Instant::now() < deadline {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if let Ok(q) = queue.lock() {
            if q.is_empty() && Instant::now() + Duration::from_millis(60) >= deadline {
                break;
            }
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    drop(stream);
    Ok(())
}

fn resample_mono_f32(samples: &[f32], in_rate: u32, out_rate: u32) -> Vec<f32> {
    if in_rate == out_rate || samples.len() <= 1 {
        return samples.to_vec();
    }
    let out_len = ((samples.len() as u64 * out_rate as u64) / in_rate as u64).max(1) as usize;
    let last_idx = samples.len() - 1;
    let mut out = Vec::with_capacity(out_len);
    for i in 0..out_len {
        let pos = (i as f64) * (in_rate as f64) / (out_rate as f64);
        let idx = (pos.floor() as usize).min(last_idx);
        let frac = (pos - idx as f64) as f32;
        let s0 = samples[idx];
        let s1 = samples[(idx + 1).min(last_idx)];
        out.push(s0 + (s1 - s0) * frac);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resample_downmixes_stereo_48k_to_mono_16k() {
        // 480 stereo frames at 48kHz (10 ms) -> 160 mono frames at 16kHz
        let mut stereo = Vec::with_capacity(480 * 2);
        for _ in 0..480 {
            stereo.push(0.5);
            stereo.push(0.5);
        }
        let out = resample_to_16k_mono_i16(&stereo, 2, 48_000);
        assert_eq!(out.len(), 160);
        assert!(out[0] > 16000 && out[0] < 16500);
    }

    #[test]
    fn pcm_le_bytes_round_trip() {
        let src = vec![-1234i16, 0, 32767, -32768];
        let bytes = pcm_i16_to_le_bytes(&src);
        let decoded = le_bytes_to_pcm_i16(&bytes);
        assert_eq!(decoded, src);
    }
}
