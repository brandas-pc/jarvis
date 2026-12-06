mod audio;
mod events;
mod grpc_client;

use std::io::{self, Write};
use std::process::ExitCode;
use std::time::Duration;

use async_nats::Subscriber;
use futures::StreamExt;
use tokio::io::{AsyncBufReadExt, BufReader};
use uuid::Uuid;

use audio::{play_pcm_i16, RecordingSession, TARGET_SAMPLE_RATE};
use events::{
    parse_agent_response, parse_audio_play, AgentReply, AudioPlayMeta, Envelope,
    SUBJECT_AGENT_RESPONSE, SUBJECT_AUDIO_PLAY, SUBJECT_INPUT_TEXT, SUBJECT_SYS_STATE_EDGE,
};

enum CliMode {
    Help,
    Once(String),
    PushToTalk,
    Interactive,
}

fn parse_args() -> Result<CliMode, String> {
    let mut args = std::env::args().skip(1);
    let Some(first) = args.next() else {
        return Ok(CliMode::Interactive);
    };

    match first.as_str() {
        "-h" | "--help" => Ok(CliMode::Help),
        "--ptt" => Ok(CliMode::PushToTalk),
        "--once" | "-p" => {
            let rest: Vec<String> = args.collect();
            let prompt = rest.join(" ").trim().to_string();
            if prompt.is_empty() {
                return Err(format!("{first} requires a non-empty prompt"));
            }
            Ok(CliMode::Once(prompt))
        }
        other => Err(format!("unknown argument: {other}")),
    }
}

fn print_usage() {
    println!(
        "jarvis-edge — native host CLI and push-to-talk audio edge for Jarvis\n\n\
         USAGE:\n  \
           jarvis-edge                Start interactive REPL (type /ptt for push-to-talk)\n  \
           jarvis-edge --ptt          Record one push-to-talk voice command and exit\n  \
           jarvis-edge --once <TEXT>  Send one text prompt and exit\n  \
           jarvis-edge -p <TEXT>      Alias for --once\n  \
           jarvis-edge --help         Show this help message\n\n\
         ENV:\n  \
           NATS_URL                   NATS server URL (default: nats://127.0.0.1:4222)\n  \
           ML_GRPC_URL                ml-python gRPC URL (default: http://127.0.0.1:50051)\n  \
           AUDIO_PLAYBACK             Play TTS audio over speakers (default: true)\n  \
           RESPONSE_TIMEOUT_SECS      Response timeout in seconds (default: 300)"
    );
}

async fn wait_for_agent_reply(
    subscriber: &mut Subscriber,
    trace_id: &str,
    timeout: Duration,
) -> Result<AgentReply, String> {
    tokio::time::timeout(timeout, async {
        while let Some(msg) = subscriber.next().await {
            match parse_agent_response(&msg.payload) {
                Ok((resp_env, reply)) => {
                    if resp_env.trace_id == trace_id {
                        return Ok(reply);
                    }
                }
                Err(err) => {
                    eprintln!("warning: ignored invalid agent response: {err}");
                }
            }
        }
        Err("NATS subscription closed before response arrived".to_string())
    })
    .await
    .map_err(|_| {
        format!(
            "timed out after {}s waiting for trace={trace_id}",
            timeout.as_secs()
        )
    })?
}

async fn wait_for_audio_play(
    subscriber: &mut Subscriber,
    trace_id: &str,
    timeout: Duration,
) -> Result<AudioPlayMeta, String> {
    tokio::time::timeout(timeout, async {
        while let Some(msg) = subscriber.next().await {
            match parse_audio_play(&msg.payload) {
                Ok((env, meta)) => {
                    if env.trace_id == trace_id {
                        return Ok(meta);
                    }
                }
                Err(err) => {
                    eprintln!("warning: ignored invalid audio.play event: {err}");
                }
            }
        }
        Err("NATS audio.play subscription closed".to_string())
    })
    .await
    .map_err(|_| {
        format!(
            "timed out after {}s waiting for TTS audio on trace={trace_id}",
            timeout.as_secs()
        )
    })?
}

async fn maybe_play_tts(
    audio_sub: &mut Subscriber,
    grpc_url: &str,
    trace_id: &str,
    playback_enabled: bool,
) {
    if !playback_enabled {
        return;
    }
    match wait_for_audio_play(audio_sub, trace_id, Duration::from_secs(60)).await {
        Ok(meta) => match grpc_client::fetch_audio(grpc_url, trace_id, &meta.audio_id).await {
            Ok((pcm, rate)) => {
                let effective_rate = if rate > 0 { rate } else { meta.sample_rate };
                if let Err(err) =
                    tokio::task::spawn_blocking(move || play_pcm_i16(&pcm, effective_rate))
                        .await
                        .map_err(|e| format!("playback task panicked: {e}"))
                        .and_then(|r| r)
                {
                    eprintln!("warning: audio playback failed: {err}");
                }
            }
            Err(err) => eprintln!("warning: failed to fetch TTS audio via gRPC: {err}"),
        },
        Err(err) => eprintln!("warning: {err}"),
    }
}

async fn send_text_and_wait(
    client: &async_nats::Client,
    resp_sub: &mut Subscriber,
    prompt: &str,
    timeout: Duration,
) -> Result<(String, AgentReply), String> {
    let env = Envelope::new_input_text(prompt);
    let trace_id = env.trace_id.clone();
    let payload =
        serde_json::to_vec(&env).map_err(|err| format!("failed to serialize request: {err}"))?;

    client
        .publish(SUBJECT_INPUT_TEXT, payload.into())
        .await
        .map_err(|err| format!("failed to publish to {SUBJECT_INPUT_TEXT}: {err}"))?;
    client
        .flush()
        .await
        .map_err(|err| format!("failed to flush NATS connection: {err}"))?;

    eprintln!("[thinking | trace={trace_id}] ...");
    let reply = wait_for_agent_reply(resp_sub, &trace_id, timeout).await?;
    Ok((trace_id, reply))
}

async fn run_push_to_talk(
    lines: &mut tokio::io::Lines<BufReader<tokio::io::Stdin>>,
    resp_sub: &mut Subscriber,
    audio_sub: &mut Subscriber,
    grpc_url: &str,
    timeout: Duration,
    playback_enabled: bool,
) -> Result<(), String> {
    let session = RecordingSession::start()?;
    println!("[PTT] Recording... press Enter to stop.");
    let _ = io::stdout().flush();

    let _ = lines.next_line().await;
    let pcm_bytes = session.stop()?;
    if pcm_bytes.is_empty() {
        return Err("no audio captured".to_string());
    }

    let trace_id = Uuid::now_v7().to_string();
    let transcript = grpc_client::transcribe_pcm(
        grpc_url,
        &trace_id,
        pcm_bytes,
        TARGET_SAMPLE_RATE as i32,
    )
    .await?;

    if transcript.text.trim().is_empty() {
        return Err(format!("STT returned empty transcript (trace={trace_id})"));
    }

    println!("[stt | trace={trace_id}] {}", transcript.text.trim());
    eprintln!("[thinking | trace={trace_id}] ...");

    let reply = wait_for_agent_reply(resp_sub, &trace_id, timeout).await?;
    print_reply(&trace_id, &reply);
    if reply.error.is_none() {
        maybe_play_tts(audio_sub, grpc_url, &trace_id, playback_enabled).await;
    }
    Ok(())
}

fn print_reply(trace_id: &str, reply: &AgentReply) {
    if let Some(err) = &reply.error {
        println!("jarvis [error | trace={trace_id}]> {err}");
    } else {
        let model = reply.model.as_deref().unwrap_or("unknown");
        println!("jarvis [{model} | trace={trace_id}]> {}", reply.text);
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let mode = match parse_args() {
        Ok(CliMode::Help) => {
            print_usage();
            return ExitCode::SUCCESS;
        }
        Ok(mode) => mode,
        Err(err) => {
            eprintln!("error: {err}");
            print_usage();
            return ExitCode::FAILURE;
        }
    };

    let nats_url =
        std::env::var("NATS_URL").unwrap_or_else(|_| "nats://127.0.0.1:4222".to_string());
    let grpc_url =
        std::env::var("ML_GRPC_URL").unwrap_or_else(|_| "http://127.0.0.1:50051".to_string());
    let playback_enabled = !matches!(
        std::env::var("AUDIO_PLAYBACK").ok().as_deref(),
        Some("false") | Some("0")
    );
    let timeout_secs: u64 = std::env::var("RESPONSE_TIMEOUT_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .filter(|&v| v > 0)
        .unwrap_or(300);
    let timeout = Duration::from_secs(timeout_secs);

    let client = match async_nats::connect(&nats_url).await {
        Ok(c) => c,
        Err(err) => {
            eprintln!("failed to connect to NATS at {nats_url}: {err}");
            return ExitCode::FAILURE;
        }
    };

    // Subscribe before publishing so no fast reply or TTS event is missed.
    let mut resp_sub = match client.subscribe(SUBJECT_AGENT_RESPONSE).await {
        Ok(s) => s,
        Err(err) => {
            eprintln!("failed to subscribe to {SUBJECT_AGENT_RESPONSE}: {err}");
            return ExitCode::FAILURE;
        }
    };
    let mut audio_sub = match client.subscribe(SUBJECT_AUDIO_PLAY).await {
        Ok(s) => s,
        Err(err) => {
            eprintln!("failed to subscribe to {SUBJECT_AUDIO_PLAY}: {err}");
            return ExitCode::FAILURE;
        }
    };

    if let Ok(state_bytes) = serde_json::to_vec(&Envelope::new_state("ready")) {
        let _ = client
            .publish(SUBJECT_SYS_STATE_EDGE, state_bytes.into())
            .await;
    }

    match mode {
        CliMode::Help => ExitCode::SUCCESS,
        CliMode::Once(prompt) => {
            match send_text_and_wait(&client, &mut resp_sub, &prompt, timeout).await {
                Ok((trace_id, reply)) => {
                    print_reply(&trace_id, &reply);
                    if reply.error.is_some() {
                        ExitCode::FAILURE
                    } else {
                        ExitCode::SUCCESS
                    }
                }
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        CliMode::PushToTalk => {
            let mut lines = BufReader::new(tokio::io::stdin()).lines();
            match run_push_to_talk(
                &mut lines,
                &mut resp_sub,
                &mut audio_sub,
                &grpc_url,
                timeout,
                playback_enabled,
            )
            .await
            {
                Ok(()) => ExitCode::SUCCESS,
                Err(err) => {
                    eprintln!("error: {err}");
                    ExitCode::FAILURE
                }
            }
        }
        CliMode::Interactive => {
            println!(
                "Jarvis Edge CLI connected to {nats_url} (gRPC: {grpc_url}). Type a prompt, /ptt for voice, or /quit to exit."
            );
            let mut lines = BufReader::new(tokio::io::stdin()).lines();

            loop {
                print!("you> ");
                let _ = io::stdout().flush();

                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {
                        println!("\nbye.");
                        break;
                    }
                    line_res = lines.next_line() => {
                        match line_res {
                            Ok(Some(line)) => {
                                let trimmed = line.trim();
                                if trimmed.is_empty() {
                                    continue;
                                }
                                if matches!(trimmed, "/quit" | "/exit") {
                                    println!("bye.");
                                    break;
                                }
                                if matches!(trimmed, "/ptt" | "/v") {
                                    if let Err(err) = run_push_to_talk(
                                        &mut lines,
                                        &mut resp_sub,
                                        &mut audio_sub,
                                        &grpc_url,
                                        timeout,
                                        playback_enabled,
                                    ).await {
                                        eprintln!("error: {err}");
                                    }
                                    continue;
                                }
                                match send_text_and_wait(&client, &mut resp_sub, trimmed, timeout).await {
                                    Ok((trace_id, reply)) => {
                                        print_reply(&trace_id, &reply);
                                        if reply.error.is_none() {
                                            maybe_play_tts(&mut audio_sub, &grpc_url, &trace_id, playback_enabled).await;
                                        }
                                    }
                                    Err(err) => eprintln!("error: {err}"),
                                }
                            }
                            Ok(None) => {
                                println!("\nbye.");
                                break;
                            }
                            Err(err) => {
                                eprintln!("stdin error: {err}");
                                return ExitCode::FAILURE;
                            }
                        }
                    }
                }
            }

            ExitCode::SUCCESS
        }
    }
}
