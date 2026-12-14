#[cfg(target_os = "android")]
mod android_identity;
#[cfg(target_os = "android")]
mod android_tls;
mod control_plane;
mod device_secret;
mod local_definitions;
mod proxmox_direct;
mod remote_connection;
mod ssh;
use tauri::Manager;

#[tauri::command]
fn runtime_platform() -> &'static str {
    std::env::consts::OS
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_native_tabs::init())
        .setup(|app| {
            app.manage(local_definitions::LocalDefinitions::new(
                app.path().app_local_data_dir()?.join("definitions-v1"),
            ));
            app.manage(proxmox_direct::DirectProxmox::with_journal(
                app.path().app_local_data_dir()?.join("proxmox-actions-v1"),
            ));
            app.manage(remote_connection::RemoteConnection::default());
            #[cfg(unix)]
            app.manage(ssh::identity::IdentityStore::new(
                app.path().app_local_data_dir()?.join("ssh-identity-v1"),
            ));
            #[cfg(unix)]
            {
                let hosts = ssh::HostManager::new(
                    app.path()
                        .app_local_data_dir()
                        .map_err(|_| {
                            std::io::Error::other("SSH application data path unavailable")
                        })?
                        .join("ssh-host-trust-v1"),
                );
                let agents = ssh::AgentManager::new(hosts.clone(), None)
                    .with_identity(app.state::<ssh::identity::IdentityStore>().inner().clone());
                app.manage(ssh::SessionManager::new(agents.clone()));
                app.manage(agents);
                app.manage(hosts);
            }
            #[cfg(not(unix))]
            app.manage(ssh::HostManager);
            #[cfg(not(unix))]
            app.manage(ssh::AgentManager);
            #[cfg(not(unix))]
            app.manage(ssh::SessionManager);
            Ok(())
        })
        .on_window_event(|window, event| {
            #[cfg(unix)]
            if matches!(event, tauri::WindowEvent::Destroyed) {
                if let Some(manager) = window.try_state::<ssh::HostManager>() {
                    manager.forget_owner(window.label());
                }
                if let Some(manager) = window.try_state::<ssh::AgentManager>() {
                    manager.cancel(window.label());
                }
                if let Some(manager) = window.try_state::<ssh::SessionManager>() {
                    manager.forget_owner(window.label());
                }
            }
            #[cfg(not(unix))]
            let _ = (window, event);
        })
        .invoke_handler(tauri::generate_handler![
            local_definitions::validate_local_definition,
            local_definitions::list_local_definitions,
            local_definitions::save_local_definition,
            local_definitions::remove_local_definition,
            proxmox_direct::provisioning::read_proxmox_creation_resources,
            proxmox_direct::provisioning::plan::read_proxmox_creation_plan,
            proxmox_direct::provisioning::plan::prepare_proxmox_creation,
            proxmox_direct::actions::confirm_proxmox_creation,
            proxmox_direct::actions::resources::prepare_proxmox_cpu_memory,
            proxmox_direct::actions::resources::confirm_proxmox_cpu_memory,
            proxmox_direct::actions::resources::cancel_proxmox_cpu_memory,
            proxmox_direct::actions::workflow::prepare_proxmox_workflow,
            proxmox_direct::actions::workflow::approve_proxmox_workflow,
            proxmox_direct::actions::workflow::pause_proxmox_workflow,
            proxmox_direct::actions::workflow::advance_proxmox_workflow,
            proxmox_direct::actions::deletion::execution::confirm_proxmox_deletion,
            proxmox_direct::actions::deletion::execution::reconciliation::reconcile_proxmox_deletion,
            proxmox_direct::actions::deletion::execution::read_proxmox_deletion,
            proxmox_direct::actions::deletion::execution::attach_proxmox_deletion_task,
            proxmox_direct::actions::creation_recovery::prepare_proxmox_creation_cleanup,
            proxmox_direct::actions::creation_recovery::inspect_proxmox_creation_recovery,
            proxmox_direct::actions::deletion::prepare_proxmox_deletion_review,
            proxmox_direct::actions::environments::list_local_proxmox_environments,
            proxmox_direct::actions::environments::observe_proxmox_environment,
            proxmox_direct::actions::environments::prepare_proxmox_environment_ssh,
            proxmox_direct::actions::provisioned::finish_proxmox_provisioning,
            proxmox_direct::actions::post_snapshot::prepare_proxmox_post_snapshot,
            proxmox_direct::actions::post_snapshot::confirm_proxmox_post_snapshot,
            proxmox_direct::actions::post_snapshot::cancel_proxmox_post_snapshot,
            proxmox_direct::actions::post_snapshot::attach_proxmox_post_snapshot_task,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::guest_network::cloud_probe::packages::prepare_proxmox_packages,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::guest_network::cloud_probe::packages::confirm_proxmox_packages,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::guest_network::cloud_probe::packages::verify_proxmox_packages,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::guest_network::cloud_probe::packages::cancel_proxmox_packages,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::guest_network::cloud_probe::prepare_proxmox_cloud_probe,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::guest_network::cloud_probe::confirm_proxmox_cloud_probe,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::guest_network::cloud_probe::cancel_proxmox_cloud_probe,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::guest_network::read_proxmox_guest_network,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::guest_network::prepare_proxmox_guest_ssh,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::prepare_proxmox_first_start,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::confirm_proxmox_first_start,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::cancel_proxmox_first_start,
            proxmox_direct::actions::cloud_init::seed::regeneration::first_start::attach_proxmox_first_start_task,
            proxmox_direct::actions::cloud_init::seed::regeneration::prepare_proxmox_seed_regeneration,
            proxmox_direct::actions::cloud_init::seed::regeneration::confirm_proxmox_seed_regeneration,
            proxmox_direct::actions::cloud_init::seed::regeneration::cancel_proxmox_seed_regeneration,
            proxmox_direct::actions::cloud_init::seed::inspect_proxmox_cloud_init_seed,
            proxmox_direct::actions::cloud_init::prepare_proxmox_cloud_init,
            proxmox_direct::actions::cloud_init::confirm_proxmox_cloud_init,
            proxmox_direct::actions::cloud_init::cancel_proxmox_cloud_init,
            proxmox_direct::actions::disk::prepare_proxmox_primary_disk,
            proxmox_direct::actions::disk::confirm_proxmox_primary_disk,
            proxmox_direct::actions::disk::cancel_proxmox_primary_disk,
            proxmox_direct::actions::disk::attach_proxmox_primary_disk_task,
            proxmox_direct::connect_proxmox,
            proxmox_direct::refresh_proxmox,
            proxmox_direct::snapshots::list_proxmox_snapshots,
            proxmox_direct::snapshots::prepare_proxmox_snapshot,
            proxmox_direct::snapshots::inspect_proxmox_restore,
            proxmox_direct::actions::prepare_proxmox_restore,
            proxmox_direct::actions::confirm_proxmox_restore,
            proxmox_direct::disconnect_proxmox,
            proxmox_direct::credentials::proxmox_token_store_support,
            proxmox_direct::credentials::forget_proxmox_token,
            proxmox_direct::actions::prepare_proxmox_action,
            proxmox_direct::actions::confirm_proxmox_action,
            proxmox_direct::actions::read_proxmox_action,
            proxmox_direct::actions::list_proxmox_actions,
            proxmox_direct::actions::cancel_proxmox_action,
            proxmox_direct::actions::attach_proxmox_task,
            proxmox_direct::actions::acknowledge_proxmox_action,
            proxmox_direct::actions::clear_proxmox_history,
            runtime_platform,
            ssh::identity_support,
            ssh::app_identity_exists,
            ssh::system_identity_support,
            ssh::remember_app_identity,
            ssh::unlock_system_app_identity,
            ssh::forget_app_identity,
            ssh::list_system_ssh_identity,
            ssh::ssh_agent_support,
            ssh::list_app_ssh_identity,
            ssh::create_app_identity,
            ssh::unlock_app_identity,
            remote_connection::lifecycle::confirm_remote_lifecycle,
            remote_connection::lifecycle::read_remote_lifecycle_operation,
            remote_connection::lifecycle_recovery::read_remote_lifecycle_history,
            remote_connection::lifecycle_recovery::recover_remote_lifecycle,
            remote_connection::lifecycle::prepare_remote_lifecycle,
            remote_connection::lifecycle::clear_remote_lifecycle,
            remote_connection::instance_status::read_remote_instance_status,
            remote_connection::instance_detail::read_remote_instance_detail,
            remote_connection::connect_remote,
            remote_connection::disconnect_remote,
            remote_connection::recreation_recovery::read_remote_recreation_history,
            remote_connection::recreation_recovery::recover_remote_recreation,
            remote_connection::recreation::prepare_remote_recreation,
            remote_connection::recreation::confirm_remote_recreation,
            remote_connection::recreation::read_remote_recreation_operation,
            remote_connection::recreation::clear_remote_recreation,
            remote_connection::create::prepare_remote_create,
            remote_connection::create::confirm_remote_create,
            remote_connection::create::read_remote_create,
            remote_connection::create::read_remote_creations,
            remote_connection::create::recover_remote_creation,
            remote_connection::create::progress::read_remote_provisioning_progress,
            remote_connection::read_remote_images,
            remote_connection::read_remote_environments,
            remote_connection::snapshots::read_remote_snapshots,
            remote_connection::deletion_recovery::read_remote_deletion_history,
            remote_connection::deletion_recovery::recover_remote_deletion,
            remote_connection::deletion::prepare_remote_deletion,
            remote_connection::deletion::confirm_remote_deletion,
            remote_connection::deletion::read_remote_deletion_operation,
            remote_connection::deletion::clear_remote_deletion,
            remote_connection::snapshot_restore::prepare_remote_snapshot_restore,
            remote_connection::snapshot_restore::confirm_remote_snapshot_restore,
            remote_connection::snapshot_restore::read_remote_snapshot_restore_operation,
            remote_connection::snapshot_restore::clear_remote_snapshot_restore,
            remote_connection::snapshot_create::prepare_remote_snapshot,
            remote_connection::snapshot_create::confirm_remote_snapshot,
            remote_connection::snapshot_create::read_remote_snapshot_operation,
            remote_connection::snapshot_create::clear_remote_snapshot,
            remote_connection::restore_recovery::read_remote_restore_history,
            remote_connection::restore_recovery::recover_remote_restore,
            remote_connection::snapshot_recovery::read_remote_snapshot_history,
            remote_connection::snapshot_recovery::recover_remote_snapshot,
            ssh::ssh_host_support,
            ssh::inspect_ssh_host,
            ssh::confirm_ssh_host,
            ssh::replace_ssh_host,
            ssh::list_ssh_hosts,
            ssh::forget_ssh_host,
            ssh::cancel_ssh_host,
            ssh::list_ssh_identities,
            ssh::check_ssh_authentication,
            ssh::cancel_ssh_authentication,
            ssh::start_ssh_session,
            ssh::read_ssh_session,
            ssh::write_ssh_session,
            ssh::resize_ssh_session,
            ssh::close_ssh_session,
            control_plane::check_control_plane,
            control_plane::inspect_control_plane,
            control_plane::list_definitions,
            control_plane::save_definition,
            control_plane::validate_definition,
            control_plane::begin_inventory_refresh,
            control_plane::read_operation,
            control_plane::list_operations,
            control_plane::list_instances,
            control_plane::begin_instance_refresh,
            control_plane::read_instance_operation,
            control_plane::check_instance_lifecycle,
            control_plane::begin_lifecycle_action,
            control_plane::read_lifecycle_operation,
            control_plane::creation::begin_local_creation,
            control_plane::creation::read_local_creation,
            control_plane::preview_provisioning,
            control_plane::preflight_provisioning
        ])
        .run(tauri::generate_context!())
        .expect("failed to run VMAnyware");
}
