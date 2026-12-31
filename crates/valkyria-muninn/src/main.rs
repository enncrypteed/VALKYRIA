//! VALKYRIA client entry point for Minecraft 1.8.9.
mod app_controller;
mod app_menus;
mod badges;
mod diagnostics;
mod item_icons;
mod launch;
mod local_capes;
mod night_menu;
mod paths;
mod qa_studio;
mod radio;
mod session;
mod singleplayer_sim;
mod terrain_preview;
#[cfg(test)]
#[path = "../../../tools/test_assets.rs"]
mod test_assets;
#[cfg(test)]
mod tests;
mod user_image;

pub(crate) use app_controller::SessionInputState;
pub(crate) use valkyria_core::game_paths::paths;

use crate::app_controller::load_saved_online_session;
use valkyria_launcher::game_profile::parse_server_address;
use valkyria_protocol::ping_server;
use std::path::PathBuf;
use std::time::Duration;

fn parse_host_port(raw: &str) -> (String, u16) {
    let trimmed = raw.trim();
    if let Ok((h, p)) = parse_server_address(trimmed) {
        return (h, p);
    }
    if trimmed.is_empty() {
        return ("127.0.0.1".to_owned(), 25565);
    }
    (trimmed.to_owned(), 25565)
}

/// Launch identity and connection options. File paths are resolved separately.
#[derive(Debug, Clone, PartialEq, Eq)]
struct VanillaCliArgs {
    explicit_user: Option<String>,
    server_target: Option<(String, u16)>,
    online_requested: bool,
    offline_forced: bool,
    account_uuid: Option<String>,
}

fn parse_vanilla_cli_args(args: &[String]) -> VanillaCliArgs {
    let arg_val = |flag: &str| -> Option<&str> {
        args.iter()
            .position(|a| a == flag)
            .and_then(|i| args.get(i + 1))
            .map(String::as_str)
    };
    let explicit_user = arg_val("--username")
        .or_else(|| arg_val("--user"))
        .map(str::to_owned);
    let server_target = if let Some(target) = arg_val("--connect") {
        Some(parse_host_port(target))
    } else if let Some(host) = arg_val("--server") {
        let port = arg_val("--port")
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(25565);
        Some((host.to_owned(), port))
    } else {
        None
    };
    let online_requested = args.iter().any(|a| a == "--online");
    let offline_forced = args.iter().any(|a| a == "--offline");
    let account_uuid = arg_val("--account").map(str::to_owned);
    VanillaCliArgs {
        explicit_user,
        server_target,
        online_requested,
        offline_forced,
        account_uuid,
    }
}

fn main() {
    if std::env::args_os().nth(1).is_some_and(|arg| arg == "--version") {
        println!("VALKYRIA Muninn (Minecraft 1.8.9)");
        return;
    }
    // Exit before resolving game paths, initializing sign-in, or creating log files.
    if std::env::args_os()
        .nth(1)
        .is_some_and(|arg| arg == valkyria_core::gpu::LIST_ARG)
    {
        let adapters = valkyria_render::hardware::vulkan_adapters();
        println!("{}", serde_json::to_string(&adapters).expect("GPU list"));
        return;
    }

    std::panic::set_hook(Box::new(|info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let thread = std::thread::current();
        let tname = thread.name().unwrap_or("unnamed");
        let msg = format!(
            "=== Valkyria Muninn Crash Report ===\nThread: {tname}\nPanic: {info}\n\nBacktrace:\n{bt}\n"
        );
        eprintln!("{msg}");
        let _ = std::fs::create_dir_all(&paths().valk);
        let _ = std::fs::write(paths().valk.join("last_crash.log"), msg.as_bytes());
    }));
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();

    let args: Vec<String> = std::env::args().collect();

    if let Some(pos) = args.iter().position(|a| a == "--ping") {
        let target = args
            .get(pos + 1)
            .map(String::as_str)
            .unwrap_or("127.0.0.1:25565");
        let (host, port) = parse_host_port(target);
        println!(
            "Pinging {}:{} (Minecraft 1.8.9, protocol 47)...",
            host, port
        );
        match ping_server(&host, port, Duration::from_secs(5)) {
            Ok(resp) => {
                println!("Latency: {} ms", resp.latency_ms);
                println!("Status JSON:\n{}", resp.json);
            }
            Err(e) => {
                eprintln!("Ping failed: {}", e);
                std::process::exit(1);
            }
        }
        return;
    }

    let resolved = paths::from_args(&args).unwrap_or_else(|e| {
        eprintln!("Cannot resolve game paths: {e}");
        std::process::exit(1);
    });
    if args.iter().any(|a| a == "--check-studio") {
        valkyria_core::game_paths::install(resolved);
        if let Err(why) = night_menu::check_studio() {
            eprintln!("Studio check failed: {why}");
            std::process::exit(1);
        }
        return;
    }
    let jar_path = resolved.jar.clone();
    if !jar_path.is_file() {
        eprintln!(
            "Could not find Minecraft 1.8.9 client jar at '{}'. Pass --client-jar <path>.",
            jar_path.display()
        );
        std::process::exit(1);
    }

    if let Some(pos) = args.iter().position(|a| a == "--qa-studio") {
        let suite = args
            .get(pos + 1)
            .map(String::as_str)
            .unwrap_or("mobs-motion");
        if let Err(e) = qa_studio::run_cli(suite, &jar_path, &args) {
            eprintln!("QA_STUDIO FAILED: {e}");
            std::process::exit(1);
        }
        return;
    }

    valkyria_core::game_paths::install(resolved);
    let cli = parse_vanilla_cli_args(&args);
    let online_requested = cli.online_requested;
    if online_requested && cli.offline_forced {
        eprintln!("Conflicting sign-in flags.");
        std::process::exit(1);
    }
    let saved_online_session = if cli.offline_forced {
        None
    } else if online_requested || cli.explicit_user.is_none() {
        load_saved_online_session(cli.account_uuid.as_deref())
    } else {
        None
    };
    let open_menu = args.iter().any(|a| a == "--menu");
    let capture_at = args.iter().position(|a| a == "--capture-shots");
    let retail_menu = open_menu && !cfg!(debug_assertions) && capture_at.is_none();
    if online_requested || retail_menu {
        match &saved_online_session {
            Some(sess) => {
                log::info!(
                    "--online enabled: loaded cached online account '{}' (UUID {}) from .local/auth_cache.json",
                    sess.username,
                    sess.uuid
                );
            }
            None => {
                log::warn!("Microsoft sign-in required. Open VALKYRIA Launcher and sign in again.");
                std::process::exit(1);
            }
        }
    }
    let explicit_user = cli
        .explicit_user
        .filter(|_| !online_requested && !retail_menu);
    // The fallback name determines the UUID used by existing offline saves.
    let username = explicit_user
        .or_else(|| saved_online_session.as_ref().map(|s| s.username.clone()))
        .unwrap_or_else(|| "Player".to_owned());
    let capture_dir = capture_at.map(|pos| {
        args.get(pos + 1)
            .map(PathBuf::from)
            .unwrap_or_else(|| paths().screenshots.join("verify"))
    });
    let connect_arg = cli.server_target.or_else(|| {
        capture_dir
            .as_ref()
            .map(|_| ("127.0.0.1".to_owned(), 25565))
    });
    let is_connect_test = args.iter().any(|a| a == "--connect-test");
    if !is_connect_test && (open_menu || connect_arg.is_some()) {
        launch::run(
            if open_menu { None } else { connect_arg },
            jar_path,
            username,
            saved_online_session,
            capture_dir,
        );
    } else {
        diagnostics::run(&args, &jar_path, &username);
    }
}

#[cfg(test)]
#[path = "../../../tools/test_dir.rs"]
mod test_dir;
