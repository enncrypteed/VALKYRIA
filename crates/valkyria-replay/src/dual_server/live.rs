//! Network transport and lifecycle of a local reference server.
use super::*;
use std::io::{BufRead, BufReader, Cursor, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use valkyria_protocol::{
    PROTOCOL_VERSION_189, read_packet, read_varint, write_packet_compressed, write_string,
    write_varint,
};

/// Run `actions` against a live offline-mode vanilla 1.8.9 server at `host:port`.
pub fn run_on_live_vanilla_server(
    host: &str,
    port: u16,
    username: &str,
    actions: &[LockstepAction],
) -> Result<ServerLockstepSummary, String> {
    run_on_live_vanilla_server_with_hook(host, port, username, actions, || {})
}

/// Run `actions` against a live offline-mode vanilla 1.8.9 server at `host:port`, invoking
/// `after_login` once the player has entered Play state (e.g. to run console `op <user>`).
pub fn run_on_live_vanilla_server_with_hook<F: FnOnce()>(
    host: &str,
    port: u16,
    username: &str,
    actions: &[LockstepAction],
    after_login: F,
) -> Result<ServerLockstepSummary, String> {
    let mut stream = TcpStream::connect(format!("{host}:{port}"))
        .map_err(|e| format!("connect {host}:{port}: {e}"))?;
    stream
        .set_nodelay(true)
        .map_err(|e| format!("set_nodelay: {e}"))?;
    stream
        .set_read_timeout(Some(Duration::from_millis(12)))
        .map_err(|e| format!("set_read_timeout: {e}"))?;

    // Handshake -> Login
    let mut hs = Vec::new();
    write_varint(&mut hs, PROTOCOL_VERSION_189).unwrap();
    write_string(&mut hs, host).unwrap();
    hs.extend_from_slice(&port.to_be_bytes());
    write_varint(&mut hs, 2).unwrap();
    write_packet_compressed(&mut stream, 0x00, &hs, None).map_err(|e| e.to_string())?;

    let mut ls = Vec::new();
    write_string(&mut ls, username).unwrap();
    write_packet_compressed(&mut stream, 0x00, &ls, None).map_err(|e| e.to_string())?;

    let mut compression: Option<i32> = None;
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if Instant::now() > deadline {
            return Err("timed out during vanilla login".to_owned());
        }
        match read_packet(&mut stream, compression) {
            Ok((0x03, payload)) => {
                let mut cur = Cursor::new(&payload);
                let t = read_varint(&mut cur).map_err(|e| e.to_string())?;
                compression = if t >= 0 { Some(t) } else { None };
            }
            Ok((0x02, _)) => break,
            Ok((0x00, payload)) => {
                return Err(format!(
                    "vanilla server disconnected during login: {}",
                    String::from_utf8_lossy(&payload)
                ));
            }
            Ok(_) => {}
            Err(valkyria_protocol::ProtoError::Io(ref e))
                if e.kind() == std::io::ErrorKind::TimedOut
                    || e.kind() == std::io::ErrorKind::WouldBlock => {}
            Err(e) => return Err(format!("login read error: {e}")),
        }
    }

    let mut summary = ServerLockstepSummary {
        label: format!("vanilla-server ({host}:{port})"),
        player_username: username.to_owned(),
        ..Default::default()
    };
    register_scripted_blocks(&mut summary, actions);

    let drain_for = |stream: &mut TcpStream,
                     comp: &mut Option<i32>,
                     summary: &mut ServerLockstepSummary,
                     dur: Duration| {
        let until = Instant::now() + dur;
        while Instant::now() < until {
            match read_packet(stream, *comp) {
                Ok((id, payload)) => {
                    if id == 0x00 {
                        let _ = write_packet_compressed(stream, 0x00, &payload, *comp);
                    } else if id == 0x46 {
                        let mut cur = Cursor::new(&payload);
                        if let Ok(t) = read_varint(&mut cur) {
                            *comp = if t >= 0 { Some(t) } else { None };
                        }
                    }
                    summary.record_packet(id, &payload);
                    if let Some((x, y, z, yaw, pitch)) = summary.pending_s08_confirm.take() {
                        let confirm = ClientPacket::PlayerPosLook {
                            x,
                            y,
                            z,
                            yaw,
                            pitch,
                            on_ground: false,
                        };
                        if let Ok((cid, cpayload)) = confirm.encode() {
                            let _ = write_packet_compressed(stream, cid, &cpayload, *comp);
                        }
                    }
                }
                Err(valkyria_protocol::ProtoError::Io(ref e))
                    if e.kind() == std::io::ErrorKind::TimedOut
                        || e.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => break,
            }
        }
    };

    // Wait up to 3s for JoinGame + initial S08 spawn pos + initial chunks
    let spawn_deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < spawn_deadline {
        drain_for(
            &mut stream,
            &mut compression,
            &mut summary,
            Duration::from_millis(120),
        );
        if summary.join_game_received && summary.spawn_pos.is_some() && summary.chunks_received > 0
        {
            break;
        }
    }
    after_login();
    drain_for(
        &mut stream,
        &mut compression,
        &mut summary,
        Duration::from_millis(300),
    );
    summary.scenario_actions_started = true;
    let mut last_on_ground = true;
    let mut has_confirmed_spawn = false;

    for act in actions {
        if let Some(g) = action_on_ground(act) {
            last_on_ground = g;
            has_confirmed_spawn = true;
        }
        match act {
            LockstepAction::StepTicks(n) => {
                // Real 1.8.9 clients send a 20 Hz `C03` heartbeat every tick; vanilla's
                // `EntityPlayerMP.onUpdateEntity()` (food eating countdown, XP orb pickup,
                // `S1F` sync, vehicle dismount) only runs when `C03` arrives.
                for _ in 0..*n {
                    if has_confirmed_spawn {
                        let hb = ClientPacket::PlayerOnGround(last_on_ground);
                        let (id, payload) = hb.encode().map_err(|e| e.to_string())?;
                        write_packet_compressed(&mut stream, id, &payload, compression)
                            .map_err(|e| e.to_string())?;
                    }
                    drain_for(
                        &mut stream,
                        &mut compression,
                        &mut summary,
                        Duration::from_millis(50),
                    );
                }
            }
            LockstepAction::WatchRelBlock { .. } => {}
            LockstepAction::VerifySlotsCheckpoint { name, slots } => {
                summary.capture_slot_checkpoint(name.clone(), slots);
            }
            LockstepAction::CloseOpenWindow => {
                if let Some(pkt) = materialize_action(act, &summary) {
                    summary.current_open_window_id = None;
                    let (id, payload) = pkt.encode().map_err(|e| e.to_string())?;
                    write_packet_compressed(&mut stream, id, &payload, compression)
                        .map_err(|e| e.to_string())?;
                    drain_for(
                        &mut stream,
                        &mut compression,
                        &mut summary,
                        Duration::from_millis(55),
                    );
                }
            }
            other => {
                if let Some(pkt) = materialize_action(other, &summary) {
                    let (id, payload) = pkt.encode().map_err(|e| e.to_string())?;
                    write_packet_compressed(&mut stream, id, &payload, compression)
                        .map_err(|e| e.to_string())?;
                    drain_for(
                        &mut stream,
                        &mut compression,
                        &mut summary,
                        Duration::from_millis(55),
                    );
                }
            }
        }
    }

    drain_for(
        &mut stream,
        &mut compression,
        &mut summary,
        Duration::from_millis(200),
    );

    Ok(summary)
}

/// Managed local `.local/test_server/server.jar` child process for live CLI dual-server lockstep.
pub struct ManagedVanillaServer {
    child: Child,
    stdin: ChildStdin,
    port: u16,
    temp_work_dir: Option<PathBuf>,
}

impl ManagedVanillaServer {
    /// Returns the TCP port this managed vanilla server instance is listening on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Spawns `.local/test_server/server.jar` with portable JDK 21 in an isolated temporary
    /// working directory on a free loopback port (so concurrent servers on 25565 or persistent
    /// worlds never collide), waits for `"Done ("` in stdout (up to `timeout`), and returns a
    /// handle ready for TCP connections on `127.0.0.1:<port>`.
    pub fn spawn(project_root: &Path, timeout: Duration) -> Result<Self, String> {
        let java_exe = project_root.join(r".local\tools\jdk21\jdk-21.0.13.1+2\bin\java.exe");
        let server_dir = project_root.join(r".local\test_server");
        let server_jar = server_dir.join("server.jar");
        if !server_jar.exists() {
            return Err(format!("missing vanilla server jar: {}", server_jar.display()));
        }

        // Bind an ephemeral loopback port so `--spawn-vanilla` works cleanly even when another
        // Minecraft server is already listening on 25565.
        let port = {
            let probe = TcpListener::bind("127.0.0.1:0")
                .map_err(|e| format!("allocate ephemeral port: {e}"))?;
            probe
                .local_addr()
                .map_err(|e| format!("read ephemeral port: {e}"))?
                .port()
        };

        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let work_dir = std::env::temp_dir().join(format!(
            "valk_vanilla_lockstep_{}_{}",
            std::process::id(),
            nanos
        ));
        std::fs::create_dir_all(&work_dir)
            .map_err(|e| format!("create temp vanilla work_dir: {e}"))?;
        std::fs::write(work_dir.join("eula.txt"), "eula=true\n")
            .map_err(|e| format!("write temp eula.txt: {e}"))?;

        let src_props = std::fs::read_to_string(server_dir.join("server.properties"))
            .unwrap_or_else(|_| {
                "difficulty=0\ngamemode=1\nlevel-seed=189\nlevel-type=DEFAULT\nonline-mode=false\nnetwork-compression-threshold=256\nserver-ip=127.0.0.1\nspawn-monsters=false\n".to_owned()
            });
        let mut props_out = String::with_capacity(src_props.len() + 96);
        let mut wrote_port = false;
        let mut wrote_level = false;
        let mut wrote_spawn_prot = false;
        for line in src_props.lines() {
            if line.starts_with("server-port=") {
                props_out.push_str(&format!("server-port={port}\n"));
                wrote_port = true;
            } else if line.starts_with("level-name=") {
                props_out.push_str("level-name=lockstep_world\n");
                wrote_level = true;
            } else if line.starts_with("spawn-protection=") {
                props_out.push_str("spawn-protection=0\n");
                wrote_spawn_prot = true;
            } else {
                props_out.push_str(line);
                props_out.push('\n');
            }
        }
        if !wrote_port {
            props_out.push_str(&format!("server-port={port}\n"));
        }
        if !wrote_level {
            props_out.push_str("level-name=lockstep_world\n");
        }
        if !wrote_spawn_prot {
            props_out.push_str("spawn-protection=0\n");
        }
        std::fs::write(work_dir.join("server.properties"), props_out)
            .map_err(|e| format!("write temp server.properties: {e}"))?;

        let jar_path_str = server_jar.to_string_lossy().into_owned();
        let port_str = port.to_string();

        let mut child = Command::new(&java_exe)
            .current_dir(&work_dir)
            .args([
                "-Xmx512m",
                "-Xms256m",
                "-jar",
                &jar_path_str,
                "nogui",
                "--port",
                &port_str,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("spawn vanilla server.jar: {e}"))?;

        let stdin = child.stdin.take().ok_or("no server stdin")?;
        let stdout = child.stdout.take().ok_or("no server stdout")?;

        let (tx, rx) = mpsc::channel::<Result<(), String>>();
        thread::spawn(move || {
            let reader = BufReader::new(stdout);
            let mut ready = false;
            let mut last_lines = Vec::new();
            for line in reader.lines().map_while(Result::ok) {
                if !ready && line.contains("Done (") {
                    ready = true;
                    let _ = tx.send(Ok(()));
                } else if !ready && line.contains("FAILED TO BIND TO PORT") {
                    let _ = tx.send(Err(line));
                    return;
                }
                if !ready {
                    if last_lines.len() >= 8 {
                        last_lines.remove(0);
                    }
                    last_lines.push(line);
                }
            }
            if !ready {
                let _ = tx.send(Err(format!(
                    "vanilla server exited before becoming ready: {:?}",
                    last_lines
                )));
            }
        });

        match rx.recv_timeout(timeout) {
            Ok(Ok(())) => Ok(Self {
                child,
                stdin,
                port,
                temp_work_dir: Some(work_dir),
            }),
            Ok(Err(e)) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&work_dir);
                Err(e)
            }
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_dir_all(&work_dir);
                Err(format!(
                    "timed out after {}s waiting for vanilla server.jar",
                    timeout.as_secs()
                ))
            }
        }
    }

    /// Sends a console command line (e.g. `"op VanillaLockstep"`) to the vanilla server stdin.
    pub fn send_command(&mut self, cmd: &str) -> Result<(), String> {
        writeln!(self.stdin, "{cmd}").map_err(|e| format!("write server stdin: {e}"))?;
        self.stdin
            .flush()
            .map_err(|e| format!("flush server stdin: {e}"))
    }

    /// Gracefully stops the vanilla server (`stop`), waits for exit, and cleans up temp world files.
    pub fn stop(mut self) {
        let _ = self.send_command("stop");
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut exited = false;
        while Instant::now() < deadline {
            if let Ok(Some(_)) = self.child.try_wait() {
                exited = true;
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
        if !exited {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if let Some(dir) = self.temp_work_dir.take() {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
