//! Opt-in current DirectApp + production IPC + owned HTTPS peer; never shipped.
// This example includes production modules but registers only the slice under test.
#[cfg(target_os = "macos")]
#[path = "../src/device_secret/mod.rs"]
#[allow(dead_code)]
mod device_secret;
#[cfg(target_os = "macos")]
#[path = "../src/local_definitions.rs"]
#[allow(dead_code)]
mod local_definitions;
#[cfg(target_os = "macos")]
#[path = "../src/proxmox_direct/mod.rs"]
#[allow(dead_code)]
mod proxmox_direct;
#[cfg(target_os = "macos")]
#[path = "../src/ssh/mod.rs"]
#[allow(dead_code)]
mod ssh;

#[cfg(target_os = "macos")]
#[path = "direct_smoke/peer.rs"]
mod peer;

#[cfg(target_os = "macos")]
mod smoke {
    use super::{
        peer::{Mode, Peer},
        proxmox_direct,
    };
    use std::sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Mutex,
    };
    use tauri::Manager;
    const SECRET: &str = "owned-native-direct-secret";
    const PRIVATE: &str = "owned-provider-private-error";
    struct State {
        peer: Peer,
        directory: Mutex<Option<tempfile::TempDir>>,
        reported: AtomicBool,
        width: u32,
        mode: Mode,
        reconnect_checks: AtomicUsize,
        stage: String,
        journal: std::path::PathBuf,
    }
    #[tauri::command]
    fn direct_fixture_state(
        state: tauri::State<'_, State>,
        checkpoint: bool,
        trace: Option<String>,
    ) -> Result<serde_json::Value, String> {
        if let Some(trace) = trace {
            if ![
                "boot",
                "connected",
                "native-read",
                "peer-observed",
                "started",
                "shutdown",
            ]
            .contains(&trace.as_str())
            {
                return Err("Unknown owned trace".into());
            }
            eprintln!("Owned restart trace: {} {trace}", state.stage);
        }
        if checkpoint
            && (state.mode == Mode::Inventory
                || state.reconnect_checks.fetch_add(1, Ordering::SeqCst) != 0)
        {
            return Err("Unexpected fixture reconnect checkpoint".into());
        }
        Ok(state.peer.snapshot())
    }
    #[tauri::command]
    fn smoke_report(
        app: tauri::AppHandle,
        state: tauri::State<'_, State>,
        ok: bool,
        step: u32,
        failure: Option<String>,
    ) {
        if state.reported.swap(true, Ordering::SeqCst) {
            return;
        }
        let submitting = state.stage == "submit";
        let peer_clean = if submitting {
            let value = state.peer.snapshot();
            value["prefixVerified"] == true
                && value["startPosts"] == 1
                && value["shutdownPosts"] == 0
                && value["startReads"] == 0
                && value["invalid"] == false
        } else {
            state.peer.verify()
        };
        let journal_clean = if state.mode == Mode::Inventory {
            true
        } else {
            std::fs::read_to_string(&state.journal)
                .ok()
                .is_some_and(|text| {
                    !text.contains(SECRET)
                        && !text.contains(PRIVATE)
                        && serde_json::from_str::<serde_json::Value>(&text).is_ok_and(|value| {
                            value["operations"].as_array().is_some_and(|ops| {
                                if submitting {
                                    ops.len() == 2
                                        && ops
                                            .iter()
                                            .filter(|op| op["phase"] == "cancelled")
                                            .count()
                                            == 1
                                        && ops.iter().any(|op| {
                                            op["action"] == "start"
                                                && op["phase"]
                                                    == if state.mode == Mode::LostStart {
                                                        "uncertain"
                                                    } else {
                                                        "running"
                                                    }
                                        })
                                } else {
                                    ops.len() == 3
                                        && ops
                                            .iter()
                                            .filter(|op| op["phase"] == "cancelled")
                                            .count()
                                            == 1
                                        && ops
                                            .iter()
                                            .filter(|op| op["phase"] == "succeeded")
                                            .count()
                                            == 2
                                }
                            })
                        })
                })
                && state.reconnect_checks.load(Ordering::SeqCst) == 1
        };
        let clean = peer_clean && journal_clean;
        if !clean {
            eprintln!("Owned restart peer state: {}", state.peer.snapshot());
        }
        if let Some(failure) = failure {
            if !failure.contains(SECRET) && !failure.contains(PRIVATE) {
                eprintln!("Direct native UI assertion at step {step}: {failure}");
                eprintln!("Owned restart peer state: {}", state.peer.snapshot());
            }
        }
        state.peer.shutdown();
        let removed = state
            .directory
            .lock()
            .unwrap()
            .take()
            .is_some_and(|directory| directory.close().is_ok());
        let external = state.stage != "internal";
        let passed = ok && clean && (removed || external);
        eprintln!(
            "Direct native smoke: {} (mode={}, stage={}, width={}, real IPC/HTTPS, step={step}, peer_and_journal={clean}, temporary_data_removed={removed}, runner_owned_data={external})",
            if passed { "passed" } else { "FAILED" },
            state.mode.name(), state.stage, state.width
        );
        app.exit(if passed { 0 } else { 1 });
    }
    pub fn run() {
        let width: u32 = std::env::args()
            .nth(1)
            .unwrap_or_else(|| "390".into())
            .parse()
            .expect("fixture width");
        assert!(
            [390, 1440].contains(&width),
            "Only owned fixture viewport sizes are accepted"
        );
        let mode = Mode::parse(std::env::args().nth(2).as_deref().unwrap_or("inventory"));
        let stage = std::env::args().nth(3).unwrap_or_else(|| "internal".into());
        assert!(["internal", "submit", "resume"].contains(&stage.as_str()));
        let (peer, directory, root) = if stage == "internal" {
            let directory = tempfile::tempdir().unwrap();
            let root = directory.path().to_path_buf();
            (
                tauri::async_runtime::block_on(Peer::start(mode)),
                Some(directory),
                root,
            )
        } else {
            assert!(mode != Mode::Inventory);
            let root = super::peer::owned_root(
                &std::env::args().nth(4).expect("Owned restart root missing"),
            );
            (Peer::external(&root, mode), None, root)
        };
        let journal = root.join("actions/journal.json");
        let state = proxmox_direct::DirectProxmox::with_journal(root.join("actions"));
        let expected_operation_id = if stage == "resume" {
            let config: serde_json::Value = serde_json::from_slice(
                &std::fs::read(root.join("session.json")).expect("Owned resume metadata missing"),
            )
            .expect("Owned resume metadata invalid");
            Some(
                config["expectedOperationId"]
                    .as_str()
                    .expect("Owned operation identity missing")
                    .to_string(),
            )
        } else {
            None
        };
        let parameters = serde_json::json!({"endpoint":peer.endpoint,"ca":peer.ca,"secret":SECRET,"privateError":PRIVATE,"mode":mode.name(),"stage":stage,"expectedOperationId":expected_operation_id});
        let script = format!(
            "window.__directNativeFixture = {parameters};\n{}",
            include_str!("../../../../experiments/proxmox-direct-native/scenario.js")
        );
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = "dev.vmanyware.direct-native-fixture".into();
        context.config_mut().app.windows.clear();
        tauri::Builder::default().manage(state).manage(State { peer, directory: Mutex::new(directory), reported: AtomicBool::new(false), width, mode, stage, journal, reconnect_checks: AtomicUsize::new(0) })
            .invoke_handler(tauri::generate_handler![
                proxmox_direct::connect_proxmox, proxmox_direct::refresh_proxmox, proxmox_direct::disconnect_proxmox,
                proxmox_direct::credentials::proxmox_token_store_support,
                proxmox_direct::actions::list_proxmox_actions,
                proxmox_direct::actions::environments::list_local_proxmox_environments,
                proxmox_direct::actions::prepare_proxmox_action,
                proxmox_direct::actions::confirm_proxmox_action,
                proxmox_direct::actions::cancel_proxmox_action,
                proxmox_direct::actions::read_proxmox_action,
                proxmox_direct::actions::attach_proxmox_task,
                direct_fixture_state, smoke_report
            ])
            .setup(move |app| {
                app.add_capability(r#"{"identifier":"owned-direct-report","windows":["main"],"permissions":["owned-direct-fixture"]}"#)?;
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_secs(75)).await;
                    eprintln!("Direct native smoke deadline exceeded");
                    handle.state::<State>().peer.shutdown();
                    handle.state::<State>().directory.lock().unwrap().take();
                    handle.exit(1);
                });
                tauri::WebviewWindowBuilder::new(app,"main",tauri::WebviewUrl::App("index.html".into()))
                    .title("VMAnyware owned direct native fixture").inner_size(f64::from(width),900.0).incognito(true).focused(false).initialization_script(script).build()?;
                Ok(())
            }).run(context).expect("owned direct native fixture failed");
    }
}
#[cfg(target_os = "macos")]
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--serve") {
        peer::serve();
    } else {
        smoke::run();
    }
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("This owned direct native fixture requires macOS");
    std::process::exit(1);
}
