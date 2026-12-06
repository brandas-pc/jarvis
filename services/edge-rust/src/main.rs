mod events;

use std::io::{self, Write};
use std::process::ExitCode;
use std::time::Duration;

use async_nats::Subscriber;
use futures::StreamExt;
use tokio::io::{AsyncBufReadExt, BufReader};

use events::{
    parse_agent_response, AgentReply, Envelope, SUBJECT_AGENT_RESPONSE, SUBJECT_INPUT_TEXT,
    SUBJECT_SYS_STATE_EDGE,
};

enum CliMode {
    Help,
    Once(String),
    Interactive,
}

fn parse_args() -> Result<CliMode, String> {
    let mut args = std::env::args().skip(1);
    let Some(first) = args.next() else {
        return Ok(CliMode::Interactive);
    };

    match first.as_str() {
        "-h" | "--help" => Ok(CliMode::Help),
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
        "jarvis-edge — native host CLI for Jarvis\n\n\
         USAGE:\n  \
           jarvis-edge                Start interactive REPL\n  \
           jarvis-edge --once <TEXT>  Send one prompt and exit\n  \
           jarvis-edge -p <TEXT>      Alias for --once\n  \
           jarvis-edge --help         Show this help message\n\n\
         ENV:\n  \
           NATS_URL                   NATS server URL (default: nats://127.0.0.1:4222)\n  \
           RESPONSE_TIMEOUT_SECS      Response timeout in seconds (default: 300)"
    );
}

async fn send_and_wait(
    client: &async_nats::Client,
    subscriber: &mut Subscriber,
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

    tokio::time::timeout(timeout, async {
        while let Some(msg) = subscriber.next().await {
            match parse_agent_response(&msg.payload) {
                Ok((resp_env, reply)) => {
                    if resp_env.trace_id == trace_id {
                        return Ok((trace_id.clone(), reply));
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
    .map_err(|_| format!("timed out after {}s waiting for trace={trace_id}", timeout.as_secs()))?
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

    // Subscribe before publishing so no fast reply is missed.
    let mut subscriber = match client.subscribe(SUBJECT_AGENT_RESPONSE).await {
        Ok(s) => s,
        Err(err) => {
            eprintln!("failed to subscribe to {SUBJECT_AGENT_RESPONSE}: {err}");
            return ExitCode::FAILURE;
        }
    };

    if let Ok(state_bytes) = serde_json::to_vec(&Envelope::new_state("ready")) {
        let _ = client.publish(SUBJECT_SYS_STATE_EDGE, state_bytes.into()).await;
    }

    match mode {
        CliMode::Help => ExitCode::SUCCESS,
        CliMode::Once(prompt) => match send_and_wait(&client, &mut subscriber, &prompt, timeout).await {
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
        },
        CliMode::Interactive => {
            println!("Jarvis Edge CLI connected to {nats_url}. Type a prompt (or /quit to exit).");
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
                                match send_and_wait(&client, &mut subscriber, trimmed, timeout).await {
                                    Ok((trace_id, reply)) => print_reply(&trace_id, &reply),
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
