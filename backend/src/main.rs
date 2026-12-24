use agentboard::{collect, connections::Connections, http::serve, Roots};
use std::env;

fn usage() -> ! {
    eprintln!(
        "Usage:\n  agentboard serve [127.0.0.1:38741]\n  agentboard status [--pretty]\n  agentboard providers\n  agentboard connect <id>\n  agentboard disconnect <id>\n  agentboard allowlist\n  agentboard help"
    );
    std::process::exit(2);
}

fn print_json(value: &serde_json::Value, pretty: bool) {
    if pretty {
        println!(
            "{}",
            serde_json::to_string_pretty(value).unwrap_or_else(|_| value.to_string())
        );
    } else {
        println!("{value}");
    }
}

fn set_provider(id: &str, connected: bool) {
    let roots = Roots::from_env();
    let mut connections = Connections::load(&roots.connections_path);
    if let Err(error) = connections.set_connected(id, connected) {
        eprintln!("{error}");
        std::process::exit(1);
    }
    print_json(&collect(&roots), false);
}

fn main() {
    let mut args = env::args().skip(1);
    match args.next().as_deref() {
        Some("serve") => {
            let addr = args
                .next()
                .or_else(|| env::var("AGENTBOARD_ADDR").ok())
                .unwrap_or_else(|| "127.0.0.1:38741".into());
            if !agentboard::http::bind_allowed(&addr) {
                eprintln!(
                    "refusing to bind {addr}; use 127.0.0.1 or set AGENTBOARD_BIND_PUBLIC=1"
                );
                std::process::exit(1);
            }
            if let Err(error) = serve(&addr, Roots::from_env()) {
                eprintln!("bind {addr}: {error}");
                std::process::exit(1);
            }
        }
        Some("status") => {
            let pretty = args.any(|arg| arg == "--pretty");
            print_json(&collect(&Roots::from_env()), pretty);
        }
        Some("providers") => {
            let roots = Roots::from_env();
            let connections = Connections::load(&roots.connections_path);
            let ids: Vec<&str> = agentboard::detect::installed_harnesses(&roots)
                .into_iter()
                .filter_map(|spec| spec.provider_id)
                .fold(Vec::new(), |mut ids, id| {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                    ids
                });
            print_json(&connections.to_json_for(&ids), true);
        }
        Some("allowlist") => {
            print_json(
                &agentboard::allowlist::allowlist_json_for(Some(&Roots::from_env())),
                true,
            );
        }
        Some("connect") => {
            let Some(id) = args.next() else {
                usage();
            };
            set_provider(&id, true);
        }
        Some("disconnect") => {
            let Some(id) = args.next() else {
                usage();
            };
            set_provider(&id, false);
        }
        Some("help") | Some("--help") | Some("-h") => {
            println!(
                "Usage:\n  agentboard serve [127.0.0.1:38741]\n  agentboard status [--pretty]\n  agentboard providers\n  agentboard connect <id>\n  agentboard disconnect <id>\n  agentboard allowlist\n  agentboard help"
            );
        }
        _ => usage(),
    }
}
