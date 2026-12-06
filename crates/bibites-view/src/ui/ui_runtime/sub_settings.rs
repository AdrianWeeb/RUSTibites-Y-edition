//! The Graphics page's open sub-panels (`SubSettingsGroupHandle`: the gear of *Show Grid* and *Show Experimental Background* opens a
//! `SubPanel` under the master row with a header (title, reset, close) and the group's rows).
//!
//! The captures hold the page with every `SubPanel` closed: inactive, its nodes without a place. [`expand`] gives an open one its place
//! (header, rows cloned from the page's own `ColorPicker` / `SettingSlider` / `SettingToggle` rows) and moves everything below it down.
//!
//! ASSUMPTION (no capture of an open panel): the header is 60 high with the buttons 40 square inset 10 from its top and 15 from its
//! sides, the first row starts 10 below it, rows keep the page's 60 pitch and the panel ends 20 under the last row. These are the values of
//! the same prefab in the in-world settings panel (`dyn_panel`); see [`crate::user_settings::sub_panel_height`].

use super::{Node, RuntimeSession};

const HEADER: f32 = 60.0;
const ROW_PITCH: f32 = 60.0;
const FIRST_ROW_GAP: f32 = 10.0;

/// The label of a group's master check box (`SubSettingMasterTogglePrefab/Name`), for the `SubSettingsGroupPrefab` node.
pub(super) fn group_label(node: &Node) -> Option<String> {
    if !node.name.starts_with("SubSettingsGroupPrefab") {
        return None;
    }
    node.children
        .iter()
        .find(|child| child.name == "ToggleHolder")?
        .children
        .iter()
        .find(|child| child.name.starts_with("SubSettingMasterTogglePrefab"))?
        .children
        .iter()
        .find(|child| child.name == "Name")?
        .texts
        .first()
        .map(|text| text.text.clone())
}

/// `session` with the sub-panels whose master check boxes are the settings `open` (in the order of the page) laid out.
#[must_use]
pub(super) fn expand(session: &RuntimeSession, open: &[u16]) -> RuntimeSession {
    let mut out = session.clone();
    let wanted: Vec<&str> = open
        .iter()
        .filter_map(|&index| crate::user_settings::DEFS.get(usize::from(index)))
        .map(|def| def.label)
        .collect();
    for canvas in &mut out.canvases {
        let mut groups = Vec::new();
        collect_groups(canvas, &wanted, &mut Vec::new(), &mut groups);
        for route in groups {
            expand_group(canvas, &route);
        }
    }
    out
}

/// Child-index routes (from the canvas) of the wanted groups, top to bottom (the page lists them in that order). The paths of two groups are
/// the same string, so a group is told apart by where it sits in the tree.
fn collect_groups(node: &Node, wanted: &[&str], route: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
    if let Some(label) = group_label(node)
        && node.active_in_hierarchy
        && wanted.iter().any(|name| name.eq_ignore_ascii_case(&label))
    {
        out.push(route.clone());
    }
    for (index, child) in node.children.iter().enumerate() {
        route.push(index);
        collect_groups(child, wanted, route, out);
        route.pop();
    }
}

fn at<'a>(node: &'a Node, route: &[usize]) -> Option<&'a Node> {
    route
        .iter()
        .try_fold(node, |node, &index| node.children.get(index))
}

fn at_mut<'a>(node: &'a mut Node, route: &[usize]) -> Option<&'a mut Node> {
    route
        .iter()
        .try_fold(node, |node, &index| node.children.get_mut(index))
}

/// First active row named `name` (`ColorPicker(Clone)`...) that is not inside a sub-panel.
fn template<'a>(node: &'a Node, name: &str) -> Option<&'a Node> {
    if node.name == name
        && node.active_in_hierarchy
        && node.native_rect.is_some()
        && !node.path.contains("/SubPanel/")
    {
        return Some(node);
    }
    node.children.iter().find_map(|child| template(child, name))
}

fn set_rect(node: &mut Node, rect: [f32; 4]) {
    node.native_rect = Some(rect);
}

fn activate(node: &mut Node, parent: bool) {
    node.active_in_hierarchy = parent && node.active;
    let here = node.active_in_hierarchy;
    for child in &mut node.children {
        activate(child, here);
    }
}

/// Moves `node` and its descendants by `dy` (reference px, y up) and their paths from `from` to `to`.
fn relocate(node: &mut Node, dy: f32, from: &str, to: &str) {
    if let Some([x0, y0, x1, y1]) = node.native_rect {
        node.native_rect = Some([x0, y0 + dy, x1, y1 + dy]);
    }
    if let Some(rest) = node.path.strip_prefix(from) {
        node.path = format!("{to}{rest}");
    }
    for child in &mut node.children {
        relocate(child, dy, from, to);
    }
}

/// Moves what lies under the group down by `d` and grows the nodes that contain the group.
fn push_down(node: &mut Node, here: &mut Vec<usize>, group: &[usize], bottom: f32, d: f32) {
    if here.as_slice() == group {
        return;
    }
    if let Some([x0, y0, x1, y1]) = node.native_rect {
        if group.starts_with(here) {
            node.native_rect = Some([x0, y0 - d, x1, y1]);
        } else if node.path.contains("/Viewport/Content/") && y1 <= bottom + 0.5 {
            node.native_rect = Some([x0, y0 - d, x1, y1 - d]);
        }
    }
    for (index, child) in node.children.iter_mut().enumerate() {
        here.push(index);
        push_down(child, here, group, bottom, d);
        here.pop();
    }
}

fn expand_group(canvas: &mut Node, route: &[usize]) {
    let Some(group) = at(canvas, route) else {
        return;
    };
    let Some([x0, bottom, x1, _]) = group.native_rect else {
        return;
    };
    let Some(panel) = group.children.iter().find(|child| child.name == "SubPanel") else {
        return;
    };
    let Some(holder) = panel
        .children
        .iter()
        .find(|child| child.name == "SubSettingsHolder")
    else {
        return;
    };
    let rows = holder.children.len();
    let holder_path = holder.path.clone();
    let panel_index = group
        .children
        .iter()
        .position(|child| child.name == "SubPanel");
    // The rows are the page's own: the placeholder rows of the capture have no place, so a copy of a row of the same kind takes theirs.
    let kinds: Vec<(String, String)> = holder
        .children
        .iter()
        .map(|row| {
            let label = row
                .children
                .iter()
                .find(|child| child.name == "Name")
                .and_then(|child| child.texts.first())
                .map(|text| text.text.clone())
                .unwrap_or_default();
            (row.name.clone(), label)
        })
        .collect();
    let templates: Vec<Option<Node>> = kinds
        .iter()
        .map(|(name, _)| template(canvas, name).cloned())
        .collect();
    let d = crate::user_settings::sub_panel_height(rows);
    push_down(canvas, &mut Vec::new(), route, bottom, d);
    let Some(panel) = at_mut(canvas, route).and_then(|group| group.children.get_mut(panel_index?))
    else {
        return;
    };
    panel.active = true;
    set_rect(panel, [x0, bottom - d, x1, bottom]);
    for child in &mut panel.children {
        match child.name.as_str() {
            "SubSettingsHeader" => {
                set_rect(child, [x0, bottom - HEADER, x1, bottom]);
                for part in &mut child.children {
                    let rect = match part.name.as_str() {
                        "Title" => [x0 + 80.0, bottom - HEADER + 5.0, x1 - 160.0, bottom - 5.0],
                        "CloseButton" => [x1 - 55.0, bottom - 50.0, x1 - 15.0, bottom - 10.0],
                        "ResetButton" => [x0 + 15.0, bottom - 50.0, x0 + 55.0, bottom - 10.0],
                        _ => continue,
                    };
                    set_rect(part, rect);
                    for inner in &mut part.children {
                        set_rect(inner, rect);
                    }
                }
            }
            "SubSettingsHolder" => {
                set_rect(child, [x0, bottom - d, x1, bottom - HEADER - FIRST_ROW_GAP]);
                for (index, (row, template)) in
                    child.children.iter_mut().zip(&templates).enumerate()
                {
                    let Some(template) = template else {
                        continue;
                    };
                    let top = bottom - HEADER - FIRST_ROW_GAP - ROW_PITCH * index as f32;
                    let Some([tx0, _, _, ty1]) = template.native_rect else {
                        continue;
                    };
                    let label = kinds[index].1.clone();
                    let mut copy = template.clone();
                    let from = copy.path.clone();
                    relocate(
                        &mut copy,
                        top - ty1,
                        &from,
                        &format!("{holder_path}/{}", row.name),
                    );
                    let dx = x0 - tx0;
                    if dx.abs() > f32::EPSILON {
                        shift_x(&mut copy, dx);
                    }
                    if let Some(name) = copy.children.iter_mut().find(|child| child.name == "Name")
                        && let Some(text) = name.texts.first_mut()
                    {
                        text.text = label;
                    }
                    copy.sibling_index = index as i32;
                    *row = copy;
                }
            }
            _ => {}
        }
    }
    let parent_active = true;
    activate(panel, parent_active);
}

fn shift_x(node: &mut Node, dx: f32) {
    if let Some([x0, y0, x1, y1]) = node.native_rect {
        node.native_rect = Some([x0 + dx, y0, x1 + dx, y1]);
    }
    for child in &mut node.children {
        shift_x(child, dx);
    }
}
