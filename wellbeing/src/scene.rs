use settings_core::screen_time::DESKTOP;
use solanum_common::sway::ipc::WindowChange;
use solanum_common::sway::{Event, Node, NodeType, Output};

pub fn app(window: &Node) -> String {
    let id = window.app_id.as_deref().filter(|id| !id.is_empty());
    let properties = window.window_properties.as_ref();
    let class = properties.and_then(|properties| properties.class.as_deref());
    id.or(class).unwrap_or(DESKTOP).to_string()
}

fn holds(node: &Node) -> bool {
    matches!(node.node_type, NodeType::Con | NodeType::FloatingCon) && node.nodes.is_empty()
}

pub fn front(tree: &Node) -> String {
    let mut left = vec![tree];
    while let Some(node) = left.pop() {
        if node.focused {
            return match holds(node) {
                true => app(node),
                false => DESKTOP.to_string(),
            };
        }
        left.extend(node.nodes.iter().chain(&node.floating_nodes));
    }
    DESKTOP.to_string()
}

pub fn lit(outputs: &[Output]) -> bool {
    outputs.iter().any(|output| output.active && output.dpms)
}

pub enum Change {
    Front(String),
    Look,
    Nothing,
}

pub fn change(event: &Event) -> Change {
    match event {
        Event::Window(said) => match said.change {
            WindowChange::Focus => Change::Front(app(&said.container)),
            WindowChange::Close | WindowChange::Move => Change::Look,
            _ => Change::Nothing,
        },
        Event::Workspace(_) => Change::Look,
        _ => Change::Nothing,
    }
}
