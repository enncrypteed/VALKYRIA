//! Command-line tools for recording and comparing protocol 47 sessions.

use std::net::{SocketAddr, TcpListener};
use std::path::PathBuf;
use std::time::Duration;

use valkyria_replay::{
    LockstepScenario, ManagedVanillaServer, McTrace, MultiScenarioLockstepReport,
    ScenarioRunResult, audit_trace_s2c_decode, compare_lockstep_summaries, proxy_single_connection,
    run_diff_c2s_pipeline, run_on_direct_harness_with_config, run_on_live_vanilla_server,
    run_on_live_vanilla_server_with_hook,
};
use valkyria_server::IntegratedServerConfig;

enum ScenarioSelection {
    Single(LockstepScenario),
    All,
}

fn parse_scenario_arg(args: &[String]) -> Result<ScenarioSelection, String> {
    let mut raw: Option<&str> = None;
    let mut idx = 1usize;
    while idx < args.len() {
        let arg = args[idx].as_str();
        if arg == "--scenario" {
            let Some(val) = args.get(idx + 1) else {
                return Err(
                    "Missing value after --scenario (expected: standard|survival|containers|entities-vehicles|redstone-world|deep-mechanics|all)"
                        .to_owned(),
                );
            };
            raw = Some(val.as_str());
            idx += 2;
            continue;
        }
        if let Some(val) = arg.strip_prefix("--scenario=") {
            raw = Some(val);
        }
        idx += 1;
    }

    match raw {
        None => Ok(ScenarioSelection::Single(LockstepScenario::Standard)),
        Some(v) if v.eq_ignore_ascii_case("all") => Ok(ScenarioSelection::All),
        Some(v) => LockstepScenario::parse(v).map(ScenarioSelection::Single).ok_or_else(|| {
            format!(
                "Unknown --scenario '{v}' (expected: standard|survival|containers|entities-vehicles|redstone-world|deep-mechanics|all)"
            )
        }),
    }
}

fn default_lockstep_config() -> IntegratedServerConfig {
    // Match `.local/test_server/server.properties`: seed=189, gamemode=1, difficulty=0
    IntegratedServerConfig {
        seed: 189,
        gamemode: 1,
        difficulty: 0,
        ..IntegratedServerConfig::default()
    }
}

fn run_single_scenario_diff(
    scenario: LockstepScenario,
    spawn_vanilla: bool,
    vanilla_addr: Option<&str>,
) -> ScenarioRunResult {
    let cfg = default_lockstep_config();
    let actions = scenario.actions();
    let candidate = run_on_direct_harness_with_config(cfg.clone(), "ValkLockstep", &actions);

    let reference = if spawn_vanilla {
        let root = std::env::current_dir().expect("cwd");
        let mut srv = ManagedVanillaServer::spawn(&root, Duration::from_secs(45))
            .expect("spawn local vanilla 1.8.9 server.jar");
        let port = srv.port();
        let vanilla_res = run_on_live_vanilla_server_with_hook(
            "127.0.0.1",
            port,
            "LockstepAudit",
            &actions,
            || {
                let _ = srv.send_command("op LockstepAudit");
            },
        );
        srv.stop();
        vanilla_res.expect("live vanilla server lockstep")
    } else if let Some(addr) = vanilla_addr {
        let (host, port_s) = addr.rsplit_once(':').expect("host:port");
        let port: u16 = port_s.parse().expect("port u16");
        run_on_live_vanilla_server(host, port, "VanillaLockstep", &actions)
            .expect("live vanilla server lockstep")
    } else {
        run_on_direct_harness_with_config(cfg, "LocalReference", &actions)
    };

    let diff = compare_lockstep_summaries(reference, candidate);
    ScenarioRunResult {
        scenario: scenario.as_str().to_owned(),
        passed: diff.is_clean(),
        diff_count: diff.mismatches.len(),
        mismatches: diff.mismatches,
        notes: diff.notes,
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("Usage:");
        eprintln!("  valkyria-replay mitm <listen_ip:port> <upstream_ip:port> <out.mctrace>");
        eprintln!("  valkyria-replay audit <trace.mctrace>");
        eprintln!("  valkyria-replay diff-c2s <trace.mctrace> [actual.mctrace | --against <actual.mctrace>] [--include-keepalive]");
        eprintln!("  valkyria-replay dual-server [--scenario <standard|survival|containers|entities-vehicles|redstone-world|deep-mechanics|all>] [--vanilla host:port | --spawn-vanilla]");
        std::process::exit(2);
    };

    match cmd {
        "mitm" => {
            if args.len() < 4 {
                eprintln!("Expected: mitm <listen> <upstream> <out.mctrace>");
                std::process::exit(2);
            }
            let listen: SocketAddr = args[1].parse().expect("valid listen addr");
            let upstream: SocketAddr = args[2].parse().expect("valid upstream addr");
            let out_path = PathBuf::from(&args[3]);
            let listener = TcpListener::bind(listen).expect("bind MITM listener");
            println!(
                "MITM listening on {} -> forwarding to {} (output: {})",
                listen,
                upstream,
                out_path.display()
            );
            let summary = proxy_single_connection(&listener, upstream).expect("MITM proxy");
            summary.trace.save_file(&out_path).expect("save .mctrace");
            println!(
                "Saved {} ({} C2S, {} S2C, {} ticks, user='{}')",
                out_path.display(),
                summary.c2s_count,
                summary.s2c_count,
                summary.ticks,
                summary.trace.username
            );
        }
        "audit" => {
            if args.len() < 2 {
                eprintln!("Expected: audit <trace.mctrace>");
                std::process::exit(2);
            }
            let trace = McTrace::load_file(&PathBuf::from(&args[1])).expect("load .mctrace");
            let report = audit_trace_s2c_decode(&trace);
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            if !report.is_clean() {
                std::process::exit(1);
            }
        }
        "diff-c2s" => {
            if args.len() < 2 {
                eprintln!(
                    "Expected: diff-c2s <trace.mctrace> [actual.mctrace | --against <actual.mctrace>] [--include-keepalive]"
                );
                std::process::exit(2);
            }
            let ignore_keepalive = !args.iter().any(|a| a == "--include-keepalive");
            let mut positional: Vec<&str> = Vec::new();
            let mut against_path: Option<&str> = None;
            let mut idx = 1usize;
            while idx < args.len() {
                let a = args[idx].as_str();
                if a == "--include-keepalive" {
                    idx += 1;
                } else if a == "--against" {
                    let Some(p) = args.get(idx + 1) else {
                        eprintln!("Missing path after --against");
                        std::process::exit(2);
                    };
                    against_path = Some(p.as_str());
                    idx += 2;
                } else if let Some(p) = a.strip_prefix("--against=") {
                    against_path = Some(p);
                    idx += 1;
                } else {
                    positional.push(a);
                    idx += 1;
                }
            }
            let Some(expected_path) = positional.first().copied() else {
                eprintln!("Expected: diff-c2s <trace.mctrace> [actual.mctrace]");
                std::process::exit(2);
            };
            let actual_path = against_path.or_else(|| positional.get(1).copied());
            let expected = McTrace::load_file(&PathBuf::from(expected_path))
                .expect("load expected .mctrace");
            let actual = actual_path.map(|p| {
                McTrace::load_file(&PathBuf::from(p)).expect("load actual .mctrace")
            });
            let report = run_diff_c2s_pipeline(&expected, actual.as_ref(), ignore_keepalive);
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            if !report.is_clean() {
                std::process::exit(1);
            }
        }
        "dual-server" => {
            let selection = match parse_scenario_arg(&args) {
                Ok(sel) => sel,
                Err(e) => {
                    eprintln!("{e}");
                    std::process::exit(2);
                }
            };
            let spawn_vanilla = args.iter().any(|a| a == "--spawn-vanilla");
            let vanilla_addr = args
                .iter()
                .position(|a| a == "--vanilla")
                .and_then(|pos| args.get(pos + 1))
                .map(String::as_str);

            match selection {
                ScenarioSelection::All => {
                    let mut results = Vec::with_capacity(LockstepScenario::ALL.len());
                    for scenario in LockstepScenario::ALL {
                        let res = run_single_scenario_diff(scenario, spawn_vanilla, vanilla_addr);
                        eprintln!(
                            "[{}] {} (diffs={})",
                            if res.passed { "PASS" } else { "FAIL" },
                            res.scenario,
                            res.diff_count
                        );
                        results.push(res);
                    }
                    let report = MultiScenarioLockstepReport::from_results(results);
                    println!("{}", serde_json::to_string_pretty(&report).unwrap());
                    if !report.is_clean() {
                        std::process::exit(1);
                    }
                }
                ScenarioSelection::Single(scenario) => {
                    let cfg = default_lockstep_config();
                    let actions = scenario.actions();
                    let candidate =
                        run_on_direct_harness_with_config(cfg, "ValkLockstep", &actions);

                    if spawn_vanilla {
                        let root = std::env::current_dir().expect("cwd");
                        let mut srv = ManagedVanillaServer::spawn(&root, Duration::from_secs(45))
                            .expect("spawn local vanilla 1.8.9 server.jar");
                        let port = srv.port();
                        let vanilla_res = run_on_live_vanilla_server_with_hook(
                            "127.0.0.1",
                            port,
                            "LockstepAudit",
                            &actions,
                            || {
                                let _ = srv.send_command("op LockstepAudit");
                            },
                        );
                        srv.stop();
                        let vanilla = vanilla_res.expect("live vanilla server lockstep");
                        let diff = compare_lockstep_summaries(vanilla, candidate);
                        println!("{}", serde_json::to_string_pretty(&diff).unwrap());
                        if !diff.is_clean() {
                            std::process::exit(1);
                        }
                    } else if let Some(addr) = vanilla_addr {
                        let (host, port_s) = addr.rsplit_once(':').expect("host:port");
                        let port: u16 = port_s.parse().expect("port u16");
                        let vanilla =
                            run_on_live_vanilla_server(host, port, "VanillaLockstep", &actions)
                                .expect("live vanilla server lockstep");
                        let diff = compare_lockstep_summaries(vanilla, candidate);
                        println!("{}", serde_json::to_string_pretty(&diff).unwrap());
                        if !diff.is_clean() {
                            std::process::exit(1);
                        }
                    } else {
                        println!("{}", serde_json::to_string_pretty(&candidate).unwrap());
                    }
                }
            }
        }
        other => {
            eprintln!("Unknown command: {other}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_scenario_arg_handles_default_named_equals_all_and_invalid() {
        let mk = |items: &[&str]| items.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();

        assert!(matches!(
            parse_scenario_arg(&mk(&["dual-server"])),
            Ok(ScenarioSelection::Single(LockstepScenario::Standard))
        ));
        assert!(matches!(
            parse_scenario_arg(&mk(&["dual-server", "--scenario", "survival"])),
            Ok(ScenarioSelection::Single(LockstepScenario::Survival))
        ));
        assert!(matches!(
            parse_scenario_arg(&mk(&["dual-server", "--scenario=containers"])),
            Ok(ScenarioSelection::Single(LockstepScenario::Containers))
        ));
        assert!(matches!(
            parse_scenario_arg(&mk(&["dual-server", "--scenario", "entities-vehicles"])),
            Ok(ScenarioSelection::Single(LockstepScenario::EntitiesVehicles))
        ));
        assert!(matches!(
            parse_scenario_arg(&mk(&["dual-server", "--scenario=redstone-world"])),
            Ok(ScenarioSelection::Single(LockstepScenario::RedstoneWorld))
        ));
        assert!(matches!(
            parse_scenario_arg(&mk(&["dual-server", "--scenario", "deep-mechanics"])),
            Ok(ScenarioSelection::Single(LockstepScenario::DeepMechanics))
        ));
        assert!(matches!(
            parse_scenario_arg(&mk(&["dual-server", "--scenario=deep-mechanics"])),
            Ok(ScenarioSelection::Single(LockstepScenario::DeepMechanics))
        ));
        assert!(matches!(
            parse_scenario_arg(&mk(&["dual-server", "--scenario", "all"])),
            Ok(ScenarioSelection::All)
        ));
        assert!(parse_scenario_arg(&mk(&["dual-server", "--scenario"])).is_err());
        assert!(parse_scenario_arg(&mk(&["dual-server", "--scenario", "bogus"])).is_err());
    }
}
