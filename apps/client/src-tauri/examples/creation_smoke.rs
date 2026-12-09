//! Opt-in creation integration through the current DirectApp and real native IPC.
#[cfg(target_os = "macos")]
#[path = "../src/device_secret/mod.rs"]
#[allow(dead_code)]
mod device_secret;
#[cfg(target_os = "macos")]
#[path = "../src/local_definitions.rs"]
#[allow(dead_code)]
mod local_definitions;
#[cfg(target_os = "macos")]
#[path = "creation_smoke/peer.rs"]
mod peer;
#[cfg(target_os = "macos")]
#[path = "../src/proxmox_direct/mod.rs"]
#[allow(dead_code)]
mod proxmox_direct;
#[cfg(target_os = "macos")]
#[path = "../src/ssh/mod.rs"]
#[allow(dead_code)]
mod ssh;

#[cfg(target_os = "macos")]
#[path = "creation_smoke/guest_ssh.rs"]
mod guest_ssh;

#[cfg(target_os = "macos")]
mod smoke {
    use super::{
        guest_ssh::{self, OwnedSsh},
        local_definitions,
        peer::{Peer, SECRET},
        proxmox_direct, ssh,
    };
    use proxmox_direct::actions::cloud_init::seed::regeneration::{
        self as regeneration,
        first_start::{
            self as first_start,
            guest_network::{
                self as guest_network,
                cloud_probe::{self as cloud_probe, packages},
            },
        },
    };
    use std::sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    };
    use tauri::Manager;
    struct State {
        peer: Peer,
        root: Mutex<Option<tempfile::TempDir>>,
        reported: AtomicBool,
        width: u32,
        readiness: bool,
        ssh_enabled: bool,
        deletion: bool,
        recreation: bool,
    }
    #[tauri::command]
    fn direct_fixture_state(
        app: tauri::AppHandle,
        state: tauri::State<'_, State>,
    ) -> serde_json::Value {
        let mut result = state.peer.snapshot();
        if let Some(owned) = app.try_state::<OwnedSsh>() {
            result["ssh"] = owned.snapshot();
        }
        result
    }
    #[tauri::command]
    async fn smoke_report(
        app: tauri::AppHandle,
        state: tauri::State<'_, State>,
        ok: bool,
        step: u32,
        failure: Option<String>,
    ) -> Result<(), ()> {
        if state.reported.swap(true, Ordering::SeqCst) {
            return Ok(());
        }
        let peer = state.peer.snapshot();
        let root = state.root.lock().unwrap().take();
        let journal = root.as_ref().and_then(|root| {
            std::fs::read_to_string(root.path().join("actions/journal.json")).ok()
        });
        let durable = journal.as_ref().is_some_and(|text| {
            !text.contains(SECRET)
                && !text.contains(guest_ssh::PASSPHRASE)
                && serde_json::from_str::<serde_json::Value>(text).is_ok_and(|value| {
                    value["operations"].as_array().is_some_and(|ops| {
                        let stages: Vec<_> = if state.deletion {
                            value["environments"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .map(|row| &row["source"])
                                .collect()
                        } else {
                            ops.iter().collect()
                        };
                        let retained = if state.recreation {
                            let source = &value["environments"][0]["source"];
                            let old = &source["creation"]["instanceId"];
                            ops.len() == 2
                                && ops.iter().filter(|op| op["phase"] == "cancelled").count() == 1
                                && ops.iter().any(|op| {
                                    op["phase"] == "cloned"
                                        && op["creation"]["instanceId"] != *old
                                        && op["creation"]["inputs"]["recreationSource"]
                                            ["instanceId"]
                                            == *old
                                        && op["creation"]["canonicalYaml"]
                                            == source["creation"]["canonicalYaml"]
                                        && op["firstStart"].is_null()
                                        && op["provisioned"].is_null()
                                })
                        } else if state.deletion {
                            ops.is_empty()
                        } else {
                            ops.len() == 2
                                && ops.iter().filter(|op| op["phase"] == "cancelled").count() == 1
                        };
                        retained
                            && stages
                                .iter()
                                .filter(|op| {
                                    op["phase"]
                                        == if state.readiness {
                                            "provisioned"
                                        } else {
                                            "cloud_init_configured"
                                        }
                                        && (!state.readiness
                                            || (op["firstStart"]["phase"] == "started"
                                                && op["firstStart"]["cloudProbe"]["phase"]
                                                    == "clean"
                                                && op["packages"]["phase"] == "verified"
                                                && op["postSnapshot"]["phase"] == "verified"
                                                && op["provisioned"]["network"]["ipv4"]
                                                    == "192.0.2.41"))
                                        && op["resources"]["phase"] == "applied"
                                        && op["disk"]["phase"] == "applied"
                                        && op["cloudInit"]["phase"] == "applied"
                                })
                                .count()
                                == 1
                    })
                })
        });
        let retired = !state.deletion
            || journal
                .as_ref()
                .and_then(|text| serde_json::from_str::<serde_json::Value>(text).ok())
                .is_some_and(|value| {
                    value["environments"].as_array().is_some_and(|rows| {
                        rows.len() == 1
                            && rows[0]["deletionAttempt"]["phase"] == "deleted"
                            && rows[0]["deletionAttempt"]["retiredAt"].as_u64().is_some()
                            && rows[0]["source"]["creation"]["canonicalYaml"]
                                .as_str()
                                .is_some_and(|yaml| yaml.contains("name: owned-creation"))
                    })
                });
        if !ok || peer["verified"] != true || !durable || !retired {
            eprintln!("Owned creation peer state: {peer}");
            if let Some(failure) = failure
                .filter(|text| !text.contains(SECRET) && !text.contains(guest_ssh::PASSPHRASE))
            {
                eprintln!("Owned creation assertion step {step}: {failure}");
            }
        }
        let ssh_verified = if let Some(owned) = app.try_state::<OwnedSsh>() {
            owned.finish().await
        } else {
            !state.ssh_enabled
        };
        state.peer.stop();
        let removed = root.is_some_and(|root| root.close().is_ok());
        let passed =
            ok && peer["verified"] == true && durable && retired && removed && ssh_verified;
        eprintln!("Direct creation smoke: {} (mode={}, width={}, real IPC/HTTPS, step={step}, peer_and_journal={}, temporary_data_removed={removed})",if passed{"passed"}else{"FAILED"},if state.recreation{"recreation"}else if state.deletion{"deletion"}else if state.ssh_enabled{"ssh"}else if state.readiness{"readiness"}else{"config"},state.width,peer["verified"]==true && durable);
        app.exit(if passed { 0 } else { 1 });
        Ok(())
    }
    pub fn run() {
        let width: u32 = std::env::args()
            .nth(1)
            .unwrap_or_else(|| "390".into())
            .parse()
            .unwrap();
        assert!([390, 1440].contains(&width));
        let mode = std::env::args().nth(2).unwrap_or_else(|| "config".into());
        assert!(["config", "readiness", "ssh", "deletion", "recreation"].contains(&mode.as_str()));
        let readiness = mode != "config";
        let ssh_enabled = mode == "ssh";
        let recreation = mode == "recreation";
        let deletion = mode == "deletion" || recreation;
        let root = tempfile::tempdir().unwrap();
        let provider = proxmox_direct::DirectProxmox::with_journal(root.path().join("actions"));
        let definitions = local_definitions::LocalDefinitions::new(root.path().join("definitions"));
        let owned = if ssh_enabled {
            Some(tauri::async_runtime::block_on(OwnedSsh::start(
                root.path().to_path_buf(),
            )))
        } else {
            None
        };
        let peer = tauri::async_runtime::block_on(Peer::start(
            readiness,
            owned.as_ref().map(|owned| owned.public_key.clone()),
            deletion,
            recreation,
        ));
        let params = serde_json::json!({"endpoint":peer.endpoint,"ca":peer.ca,"secret":SECRET,"definition":peer.definition,"readiness":readiness,"deletion":deletion,"recreation":recreation,"ssh":owned.as_ref().map(|owned|owned.parameters())});
        let script = format!(
            "window.__ownedCreationFixture={params};\n{}",
            include_str!("../../../../experiments/proxmox-direct-native/creation.js")
        );
        let mut context = tauri::generate_context!();
        context.config_mut().identifier = "dev.vmanyware.owned-creation-fixture".into();
        context.config_mut().app.windows.clear();
        let mut builder = tauri::Builder::default()
            .manage(provider)
            .manage(definitions);
        if let Some(owned) = owned {
            builder = builder
                .manage(owned.identity.clone())
                .manage(owned.hosts.clone())
                .manage(owned.agents.clone())
                .manage(owned.sessions.clone())
                .manage(owned);
        }
        builder.manage(State{peer,root:Mutex::new(Some(root)),reported:AtomicBool::new(false),width,readiness,ssh_enabled,deletion,recreation})
        .invoke_handler(tauri::generate_handler![
            ssh::identity_support,
            ssh::system_identity_support,
            ssh::ssh_agent_support,
            ssh::app_identity_exists,
            local_definitions::validate_local_definition,
            local_definitions::save_local_definition,
            local_definitions::list_local_definitions,
            proxmox_direct::connect_proxmox,
            proxmox_direct::refresh_proxmox,
            proxmox_direct::disconnect_proxmox,
            proxmox_direct::credentials::proxmox_token_store_support,
            proxmox_direct::actions::environments::list_local_proxmox_environments,
            proxmox_direct::actions::list_proxmox_actions,
            proxmox_direct::actions::cancel_proxmox_action,
            proxmox_direct::actions::clear_proxmox_history,
            proxmox_direct::actions::prepare_proxmox_action,
            proxmox_direct::actions::confirm_proxmox_action,
            proxmox_direct::actions::environments::observe_proxmox_environment,
            proxmox_direct::actions::deletion::prepare_proxmox_deletion_review,
            proxmox_direct::actions::deletion::execution::confirm_proxmox_deletion,
            proxmox_direct::actions::deletion::execution::read_proxmox_deletion,
            proxmox_direct::actions::read_proxmox_action,
            proxmox_direct::provisioning::read_proxmox_creation_resources,
            proxmox_direct::provisioning::plan::read_proxmox_creation_plan,
            proxmox_direct::provisioning::plan::prepare_proxmox_creation,
            proxmox_direct::actions::confirm_proxmox_creation,
            proxmox_direct::actions::resources::prepare_proxmox_cpu_memory,
            proxmox_direct::actions::resources::confirm_proxmox_cpu_memory,
            proxmox_direct::actions::resources::cancel_proxmox_cpu_memory,
            proxmox_direct::actions::disk::prepare_proxmox_primary_disk,
            proxmox_direct::actions::disk::confirm_proxmox_primary_disk,
            proxmox_direct::actions::disk::cancel_proxmox_primary_disk,
            proxmox_direct::actions::cloud_init::prepare_proxmox_cloud_init,
            proxmox_direct::actions::cloud_init::confirm_proxmox_cloud_init,
            proxmox_direct::actions::cloud_init::cancel_proxmox_cloud_init,
            proxmox_direct::actions::cloud_init::seed::inspect_proxmox_cloud_init_seed,
            regeneration::prepare_proxmox_seed_regeneration,
            regeneration::confirm_proxmox_seed_regeneration,
            regeneration::cancel_proxmox_seed_regeneration,
            first_start::prepare_proxmox_first_start,
            first_start::confirm_proxmox_first_start,
            first_start::cancel_proxmox_first_start,
            guest_network::read_proxmox_guest_network,
            cloud_probe::prepare_proxmox_cloud_probe,
            cloud_probe::confirm_proxmox_cloud_probe,
            cloud_probe::cancel_proxmox_cloud_probe,
            packages::prepare_proxmox_packages,
            packages::confirm_proxmox_packages,
            packages::verify_proxmox_packages,
            packages::cancel_proxmox_packages,
            proxmox_direct::actions::post_snapshot::prepare_proxmox_post_snapshot,
            proxmox_direct::actions::post_snapshot::confirm_proxmox_post_snapshot,
            proxmox_direct::actions::post_snapshot::cancel_proxmox_post_snapshot,
            proxmox_direct::actions::provisioned::finish_proxmox_provisioning,
            guest_network::prepare_proxmox_guest_ssh,
            guest_ssh::owned_inspect_ssh_host,
            guest_ssh::smoke_rotate_host,
            ssh::confirm_ssh_host,
            ssh::cancel_ssh_host,
            ssh::list_app_ssh_identity,
            ssh::cancel_ssh_authentication,
            ssh::start_ssh_session,
            ssh::read_ssh_session,
            ssh::write_ssh_session,
            ssh::resize_ssh_session,
            ssh::close_ssh_session,
            direct_fixture_state,smoke_report
        ])
        .setup(move|app| {
            app.add_capability(r#"{"identifier":"owned-creation-report","windows":["main"],"permissions":["owned-direct-fixture"]}"#)?;
            if ssh_enabled {app.add_capability(r#"{"identifier":"owned-creation-ssh-report","windows":["main"],"permissions":["owned-fixture-report"]}"#)?;}
            let handle=app.handle().clone();tauri::async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(210)).await;
                eprintln!("Direct creation smoke deadline exceeded");
                if let Some(owned)=handle.try_state::<OwnedSsh>() {owned.abort();}
                let state=handle.state::<State>();state.peer.stop();state.root.lock().unwrap().take();handle.exit(1);
            });
            let window=tauri::WebviewWindowBuilder::new(app,"main",tauri::WebviewUrl::App("index.html".into())).title("VMAnyware owned creation fixture").inner_size(f64::from(width),1000.0).incognito(true).focused(false).initialization_script(script).build()?;
            if recreation {
                let tick_handle=app.handle().clone();
                tauri::async_runtime::spawn(async move {
                    while !tick_handle.state::<State>().reported.load(Ordering::SeqCst) {
                        if window.eval("window.__ownedCreationTick?.()").is_err() {break;}
                        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
                    }
                });
            }
            Ok(())
        }).on_window_event(|window,event| {if matches!(event,tauri::WindowEvent::Destroyed) {if let Some(owned)=window.try_state::<OwnedSsh>() {owned.abort();}}}).run(context).expect("owned creation fixture failed");
    }
}
#[cfg(target_os = "macos")]
fn main() {
    smoke::run();
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Owned creation acceptance requires macOS");
    std::process::exit(1);
}
