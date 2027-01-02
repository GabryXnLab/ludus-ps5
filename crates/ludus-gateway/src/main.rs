use std::process::ExitCode;
use std::sync::Arc;

use ludus_gateway::tokens::{self, Tokens};
use ludus_gateway::{router, Gateway};

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        [] => serve().await,
        ["token", "add", name] => token_add(name),
        _ => Err("uso: ludus-gateway [token add <nome>]".into()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ludus-gateway: {e}");
            ExitCode::FAILURE
        }
    }
}

fn token_add(name: &str) -> Result<(), String> {
    let path = tokens::default_path();
    let mut all = Tokens::load(&path).map_err(|e| e.to_string())?;
    if all.contains(name) {
        return Err(format!("il dispositivo {name} ha già un token in {}", path.display()));
    }
    let token = tokens::generate();
    all.insert(name, &token);
    all.save(&path).map_err(|e| e.to_string())?;
    println!("{token}");
    eprintln!("token di {name} mostrato una sola volta; su disco ({}) c'è solo l'hash", path.display());
    Ok(())
}

async fn serve() -> Result<(), String> {
    let path = tokens::default_path();
    let tokens = Tokens::load(&path).map_err(|e| e.to_string())?;
    let addr = std::env::var("LUDUS_GATEWAY_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".into());
    let listener = tokio::net::TcpListener::bind(&addr).await.map_err(|e| format!("bind {addr}: {e}"))?;
    eprintln!("ludus-gateway in ascolto su {addr}");
    let ice_ip = match std::env::var("LUDUS_GATEWAY_ICE_IP") {
        Ok(v) => v.parse().map_err(|e| format!("LUDUS_GATEWAY_ICE_IP: {e}"))?,
        Err(_) => listener.local_addr().map_err(|e| e.to_string())?.ip(),
    };
    let sock = ludus_proto::socket_path();
    let video = Arc::new(ludus_gateway::video::DaemonFrames::new(sock.clone()));
    let encoder = ludus_gateway::h264::ffmpeg_factory(ludus_gateway::video::H264_FPS, sock.clone());
    let gateway = Arc::new(Gateway { tokens, sock, video, encoder, ice_ip, owner: Default::default() });
    axum::serve(listener, router(gateway)).await.map_err(|e| e.to_string())
}
