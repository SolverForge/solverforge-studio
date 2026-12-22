//! The scripted fake Hermes gateway as a standalone process: pair it with
//! `ci/fakegw/hermes` on PATH and Studio talks to a scripted owner instead
//! of a model. Log method names and queue state without user input.
//!
//! ```sh
//! cargo build -p studio-agent --example fake-gateway
//! target/debug/examples/fake-gateway 9677 --turn 3 --busy steer
//! ```

use std::net::TcpListener;
use std::sync::Arc;
use std::time::Duration;
use studio_agent::fake::Script;

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(port) = args.next().and_then(|a| a.parse::<u16>().ok()) else {
        eprintln!(
            "usage: fake-gateway <port> [--rich] [--turn SECONDS] [--refuse-interrupts] [--busy MODE] [--lose-queue-reply] [--competing-approvals]"
        );
        std::process::exit(2);
    };
    let script = Arc::new(Script::new());
    script.auto_turn(Duration::from_secs(3));
    let mut flags = args;
    while let Some(flag) = flags.next() {
        match flag.as_str() {
            "--rich" => script.rich_transcript(),
            "--competing-approvals" => script.competing_approvals(),
            "--lose-queue-reply" => script.lose_next_queue_reply(),
            "--turn" => {
                let secs: f64 = flags.next().and_then(|v| v.parse().ok()).unwrap_or(3.0);
                script.auto_turn(Duration::from_secs_f64(secs));
            }
            "--refuse-interrupts" => {
                script.refuse_interrupts();
            }
            "--busy" => {
                let mode = flags.next().unwrap_or_default();
                script.busy_input_mode(match mode.as_str() {
                    "steer" => "steer",
                    "queue" => "queue",
                    _ => "interrupt",
                });
            }
            other => {
                eprintln!("unknown flag {other}");
                std::process::exit(2);
            }
        }
    }
    let listener = TcpListener::bind(("127.0.0.1", port)).expect("bind loopback");

    println!("serving a scripted gateway on 127.0.0.1:{port}");
    studio_agent::fake::serve(listener, script).expect("serve");
}
