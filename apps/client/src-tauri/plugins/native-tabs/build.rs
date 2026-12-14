const COMMANDS: &[&str] = &["set_tabs", "set_compact", "register_listener", "remove_listener"];

fn main() {
    tauri_plugin::Builder::new(COMMANDS).ios_path("ios").build();
}
