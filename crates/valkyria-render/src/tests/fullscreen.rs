use super::*;

/// A real, visible swapchain test. Run explicitly on an idle desktop.
/// No keyboard injection or saved game settings. Esc and close stop the test.
#[cfg(target_os = "windows")]
#[test]
#[ignore = "Requires a visible interactive Windows desktop and Vulkan"]
#[allow(deprecated)]
fn bench_f11_swapchain() {
    use std::{
        sync::Arc,
        time::{Duration, Instant},
    };
    use winit::{
        event::{ElementState, Event, WindowEvent},
        event_loop::EventLoop,
        keyboard::{KeyCode, PhysicalKey},
        platform::{pump_events::EventLoopExtPumpEvents, windows::EventLoopBuilderExtWindows},
        window::{Fullscreen, Window},
    };
    let assets = super::benchmarks::benchmark_vanilla_assets();
    let snap = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
        &assets,
        &[],
        None,
        "en_US",
        4,
    )
    .expect("benchmark needs vanilla textures");
    let resources = RenderResources::from_reload_snapshot(&snap, None);
    let mut events = EventLoop::builder().with_any_thread(true).build().unwrap();
    let window = Arc::new(
        events
            .create_window(
                Window::default_attributes()
                    .with_title("VALK / F11 benchmark / Esc to stop")
                    .with_visible(false)
                    .with_inner_size(winit::dpi::PhysicalSize::new(1280, 720)),
            )
            .unwrap(),
    );
    let mut gpu = GpuState::new(window.clone(), &resources);
    assert!(gpu.vk_fast.as_ref().is_some_and(|v| v.has_swapchain()));
    let monitor = window
        .current_monitor()
        .or_else(|| window.primary_monitor())
        .unwrap();
    let native = monitor.size();
    eprintln!(
        "DISPLAY {} {}x{} rate={:?}",
        gpu.adapter_name,
        native.width,
        native.height,
        monitor.refresh_rate_millihertz()
    );
    let world = ClientWorld::generate_showcase(8);
    let opts = MesherOptions {
        greedy_enabled: true,
        ..Default::default()
    };
    let mut chunks: Vec<_> = world.chunks.keys().copied().collect();
    chunks.sort_unstable_by_key(|p| (p.z, p.x));
    for cp in chunks {
        let mesh = mesher::mesh_chunk_with_settings(&world, cp, &resources.block_atlas, None, opts);
        gpu.upload_chunk(cp, &mesh);
    }
    let mut cam = Camera {
        pos: DVec3::new(8., 85., 8.),
        yaw: 0.65,
        pitch: -0.35,
        fov_deg: 70.,
    };
    let mut ex = FrameExtras::default();
    ex.hud = Some(valkyria_ui::VanillaHudState::default());
    let mut canceled = false;
    let mut pump = |gpu: &mut GpuState, wait: Duration| {
        events.pump_events(Some(wait), |event, _| {
            if let Event::WindowEvent { event, .. } = event {
                match event {
                    WindowEvent::CloseRequested => canceled = true,
                    WindowEvent::KeyboardInput { event, .. }
                        if event.state == ElementState::Pressed
                            && event.physical_key == PhysicalKey::Code(KeyCode::Escape) =>
                    {
                        canceled = true
                    }
                    WindowEvent::Resized(sz)
                        if sz.width > 0
                            && sz.height > 0
                            && (sz.width, sz.height) != (gpu.config.width, gpu.config.height) =>
                    {
                        gpu.resize_window(sz, window.fullscreen().is_some())
                    }
                    _ => {}
                }
            }
        });
        !canceled
    };
    let secs = std::env::var("VALK_F11_SECS")
        .ok()
        .and_then(|v| v.parse::<f64>().ok())
        .unwrap_or(1.5)
        .clamp(0.35, 15.);
    let modes = std::env::var("VALK_F11_SEQ").unwrap_or_else(|_| "max,full,max,full,max".into());
    let mut exclusive = false;
    window.set_visible(true);
    for mode in modes.split(',') {
        gpu.vk_fast.as_ref().unwrap().wait_idle();
        if exclusive {
            gpu.set_fullscreen_exclusive(false, 0);
        }
        let full = matches!(mode, "full" | "exclusive" | "fifo");
        if full {
            window.set_fullscreen(Some(Fullscreen::Borderless(Some(monitor.clone()))));
        } else {
            window.set_fullscreen(None);
            window.set_maximized(mode == "max");
        }
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(380) {
            if !pump(&mut gpu, Duration::from_millis(10)) {
                return;
            }
        }
        let size = window.inner_size();
        if (size.width, size.height) != (gpu.config.width, gpu.config.height) {
            gpu.resize_window(size, full)
        }
        ex.fullscreen_gameplay = full;
        ex.vsync = Some(mode == "fifo");
        gpu.set_vsync(mode == "fifo");
        exclusive = mode == "exclusive"
            && gpu.set_fullscreen_exclusive(true, crate::vk_fast::window_hmonitor(&window));
        let render = |gpu: &mut GpuState, cam: &Camera| {
            gpu.render(
                cam,
                &ex,
                &resources.block_atlas,
                Some(LightmapParams::overworld_noon(0.5)),
                [0.03125, 0.96875],
                &[],
                None,
            );
            assert!(!gpu.lost_device());
        };
        let warm = Instant::now();
        while warm.elapsed() < Duration::from_millis(480) {
            if !pump(&mut gpu, Duration::ZERO) {
                return;
            }
            render(&mut gpu, &cam);
        }
        gpu.vk_fast.as_ref().unwrap().wait_idle();
        let mut times = Vec::with_capacity(64000);
        let mut waits = [0u64; 4];
        let began = Instant::now();
        let mut prev = began;
        while began.elapsed().as_secs_f64() < secs {
            if !pump(&mut gpu, Duration::ZERO) {
                return;
            }
            cam.yaw = 0.65 + (began.elapsed().as_secs_f32() * 3.).sin() * 0.32;
            render(&mut gpu, &cam);
            let f = gpu.last_perf;
            for (dest, val) in
                waits
                    .iter_mut()
                    .zip([f.wait_ns, f.acquire_ns, f.encode_submit_ns, f.present_ns])
            {
                *dest += val
            }
            let now = Instant::now();
            times.push((now - prev).as_micros() as u64);
            prev = now;
        }
        let vk = gpu.vk_fast.as_ref().unwrap();
        vk.wait_idle();
        let dt = began.elapsed().as_secs_f64();
        times.sort_unstable();
        let n = times.len();
        eprintln!(
            "F11 mode={mode} actual={} focus={} size={}x{} world={}x{} n={n} sec={dt:.4} fps={:.1} p50us={} p95us={} p99us={} wait_acquire_encode_present_us={:?}",
            vk.present_mode_label(),
            window.has_focus(),
            size.width,
            size.height,
            vk.last_world_size.0,
            vk.last_world_size.1,
            n as f64 / dt,
            times[n / 2],
            times[n * 95 / 100],
            times[n * 99 / 100],
            waits.map(|v| v / 1000 / n as u64)
        );
    }
    if exclusive {
        gpu.set_fullscreen_exclusive(false, 0);
    }
    window.set_fullscreen(None);
    window.set_visible(false);
}

/// A complete event-loop round trip with real render jobs and no synthetic OS input.
#[cfg(target_os = "windows")]
#[ignore = "Visible Windows desktop test. Set VALK_BENCH_ASSETS to the 1.8.9 archive"]
#[test]
fn live_runner_restores_window_after_f11() {
    use crate::app_runner::{WorldSource, new_app};
    use std::{
        sync::{
            Arc,
            atomic::{AtomicBool, Ordering},
        },
        time::{Duration, Instant},
    };
    use winit::{
        event_loop::{ControlFlow, EventLoop},
        platform::{
            pump_events::{EventLoopExtPumpEvents, PumpStatus},
            windows::EventLoopBuilderExtWindows,
        },
    };
    struct Probe {
        toggle: Arc<AtomicBool>,
        fullscreen: bool,
    }
    impl crate::LiveController for Probe {
        fn update(
            &mut self,
            _: &mut ClientWorld,
            _: &crate::CameraState,
            _: &crate::FrameInput,
            _: f32,
            _: f32,
        ) -> FrameExtras {
            let switch = self.toggle.swap(false, Ordering::Relaxed);
            if switch {
                self.fullscreen = !self.fullscreen;
            }
            let mut frame = FrameExtras::default();
            frame.toggle_fullscreen = switch;
            frame.fullscreen_gameplay = self.fullscreen;
            frame.screen_open = true;
            frame.vsync = Some(false);
            frame.camera_override = Some(([8., 85., 8.], Some((0.65, -0.35))));
            frame.hud = Some(valkyria_ui::VanillaHudState::default());
            frame
        }
    }
    let snap = valkyria_assets::reload_snapshot::build_resource_reload_snapshot(
        &super::benchmarks::benchmark_vanilla_assets(),
        &[],
        None,
        "en_US",
        4,
    )
    .unwrap();
    let resources = RenderResources::from_reload_snapshot(&snap, None);
    let mut world = ClientWorld::generate_showcase(8);
    let dirty_set: std::collections::HashSet<_> = world.take_dirty_chunks().into_iter().collect();
    let dirty_queue = dirty_set.iter().copied().collect();
    let toggle = Arc::new(AtomicBool::new(false));
    let mut app = new_app(
        resources,
        WorldSource::Live {
            world,
            controller: Box::new(Probe {
                toggle: toggle.clone(),
                fullscreen: false,
            }),
            dirty_set,
            dirty_queue,
            worker: None,
        },
    );
    let mut events = EventLoop::builder().with_any_thread(true).build().unwrap();
    events.set_control_flow(ControlFlow::Poll);
    let mut pump = |app: &mut crate::app_runner::App, ms: u64| {
        let start = Instant::now();
        while start.elapsed() < Duration::from_millis(ms) {
            if matches!(
                events.pump_app_events(Some(Duration::ZERO), app),
                PumpStatus::Exit(_)
            ) {
                return false;
            }
        }
        true
    };
    if !pump(&mut app, 900) {
        return;
    }
    let win = app.window.as_ref().unwrap().clone();
    let original = win.inner_size();
    let monitor = win.current_monitor().unwrap().size();
    for i in 0..6 {
        toggle.store(true, Ordering::Relaxed);
        if !pump(&mut app, 850) {
            return;
        }
        let full = i % 2 == 0;
        let size = win.inner_size();
        eprintln!(
            "F11_ROUNDTRIP {i} full={full} hwnd={size:?} app={:?}",
            app.display_size
        );
        assert_eq!(win.fullscreen().is_some(), full);
        assert_eq!(size, if full { monitor } else { original });
        assert_eq!(app.display_size, (size.width, size.height));
    }
    app.shutdown_renderer();
    win.set_visible(false);
}
