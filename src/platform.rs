use std::collections::BTreeMap;
use wayland_client::{protocol::wl_registry, Connection, Dispatch, QueueHandle};

const INTERFACES: [&str; 8] = [
    "zwp_input_method_v1",
    "zwp_input_method_manager_v2",
    "zwp_text_input_manager_v1",
    "zwp_text_input_manager_v2",
    "zwp_text_input_manager_v3",
    "zwlr_layer_shell_v1",
    "zwp_virtual_keyboard_manager_v1",
    "org_kde_kwin_fake_input",
];

#[derive(Default)]
struct Registry(BTreeMap<u32, (String, u32)>);

impl Dispatch<wl_registry::WlRegistry, ()> for Registry {
    fn event(
        state: &mut Self,
        _: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } => {
                state.0.insert(name, (interface, version));
            }
            wl_registry::Event::GlobalRemove { name } => {
                state.0.remove(&name);
            }
            _ => {}
        }
    }
}

pub fn diagnose() -> Result<String, String> {
    let conn =
        Connection::connect_to_env().map_err(|e| format!("Wayland connection failed: {e}"))?;
    let mut queue = conn.new_event_queue::<Registry>();
    let _registry = conn.display().get_registry(&queue.handle(), ());
    let mut state = Registry::default();
    queue
        .roundtrip(&mut state)
        .map_err(|e| format!("Wayland registry query failed: {e}"))?;
    let interfaces: Vec<_> = state.0.values().map(|(s, v)| (s.as_str(), *v)).collect();
    Ok(registry_report(&interfaces))
}

fn registry_report(interfaces: &[(&str, u32)]) -> String {
    let mut output = String::from("Wayland registry (query only)");
    for protocol in INTERFACES {
        output.push('\n');
        output.push_str(protocol);
        output.push_str(": ");
        let version = interfaces
            .iter()
            .filter_map(|&(name, v)| (name == protocol).then_some(v))
            .max();
        match version {
            Some(v) => output.push_str(&format!("v{v}")),
            None => output.push_str("not advertised"),
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_protocols_independently_and_only_by_exact_name() {
        let report = registry_report(&[
            ("wl_seat", 9),
            ("zwp_input_method_manager_v2", 1),
            ("zwp_text_input_manager_v3", 1),
            ("zwlr_layer_shell_v1", 5),
            ("org_kde_kwin_fake_input", 6),
            ("zwp_virtual_keyboard_manager_v1_extra", 9),
        ]);
        assert_eq!(
            report,
            "Wayland registry (query only)\n\
             zwp_input_method_v1: not advertised\n\
             zwp_input_method_manager_v2: v1\n\
             zwp_text_input_manager_v1: not advertised\n\
             zwp_text_input_manager_v2: not advertised\n\
             zwp_text_input_manager_v3: v1\n\
             zwlr_layer_shell_v1: v5\n\
             zwp_virtual_keyboard_manager_v1: not advertised\n\
             org_kde_kwin_fake_input: v6"
        );
    }
}
