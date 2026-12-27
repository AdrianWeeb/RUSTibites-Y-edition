//! Library root for `bibites-view`, organized by cohesive domains.

#![forbid(unsafe_code)]

pub mod app;
pub mod data;
pub mod editors;
pub mod host;
pub mod lineage;
pub mod panels;
pub mod render;
pub mod ui;

pub use app::{
    autopanner, importer, machine_calibration, pacing, selection, sim_thread, tick_overlap,
    time_format, time_keeper, user_settings, warnings,
};
pub use data::{
    biology_popups_data, brain_panel_layout_data, gene_info_data, item_help_data, node_info_data,
    setting_ui_data, species_info_layout_data, stats_layout_data, tooltip_data,
};
pub use editors::{
    animator_session, animators, bibite_editor, brain_editor, brain_editor_ui, brain_layout,
    expanded_brain, expanded_brain_ui, scenario_editor, scenario_saver, template_editor,
    template_editor_ui, zone_editor,
};
pub use host::{format_clock, load_native_sprite_manifest, route_ui_frame};
pub use lineage::{
    lineage_graph, lineage_mesh, lineage_mesh_view, lineage_settings, lineage_tree, lineage_view,
};
pub use panels::{
    achievements, biology_popups, biology_view, challenge_end, challenge_menu, challenge_run,
    challenge_tracker, dyn_panel, gene_analysis, hud, information_panel, inspector_brain,
    placer_panel, save_dialog, save_panel, settings_pages, species_panel, stats_states,
    stats_values, stomach_sim, target_weights, tower_panel, zone_cards, zone_preview,
};
pub use render::{
    assets, blood_particles, blood_sheet, internals, internals_shaders, phero_particles, preview,
    skin, sprite_export, sprites, tail_mesh,
};
pub use ui::{
    dropdown, error_popup, kerning, menu, menu_video, panel_layout, scrollbar, selection_ui,
    text_field, text_sdf, tooltip, ui_layout, ui_runtime, unity_layout, value_edit, warning_popup,
};

/// Runs the `rustibites-view` CLI/window entrypoint.
pub fn run_main() {
    host::run_main();
}
