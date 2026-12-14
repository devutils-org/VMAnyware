//! System tab bar for the iOS client.
//!
//! The web view keeps navigation state. The native side only renders a
//! `UITabBar` (Liquid Glass on iOS 26+) and reports taps as `select` events.
//! Other platforms register the plugin without a native part, so `set_tabs`
//! fails there and the web navigation stays in use.

use tauri::{
    plugin::{Builder, TauriPlugin},
    Runtime,
};

#[cfg(target_os = "ios")]
tauri::ios_plugin_binding!(init_plugin_native_tabs);

pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("native-tabs")
        .setup(|_app, api| {
            #[cfg(target_os = "ios")]
            api.register_ios_plugin(init_plugin_native_tabs)?;
            let _ = api;
            Ok(())
        })
        .build()
}
