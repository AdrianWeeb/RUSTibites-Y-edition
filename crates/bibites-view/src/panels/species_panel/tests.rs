use super::*;
use crate::app::LoadedWorld;

/// An app with a world that has had its species recorded, the panel open.
fn app_with_species() -> App {
    let loaded = LoadedWorld::load(None, 41, 10, 1).expect("starter world");
    let mut app = App::new(loaded, Vec2::new(1920.0, 1080.0), None);
    // The tests do not depend on the player's own options: extinct lineages show.
    app.lineage_options = Some(crate::lineage_tree::TreeSettings {
        hide_extinct: false,
        ..crate::lineage_tree::TreeSettings::default()
    });
    app.world.run(2000);
    app.refresh_lineage();
    app.panels.open(crate::ui::PanelKind::Lineage);
    app
}

fn frame_of(app: &App) -> UiFrame {
    let mut frame = UiFrame::new(1.0);
    emit(&mut frame, app, &UiAssets::empty(), None, 1920.0, 1080.0);
    frame
}

fn texts(frame: &UiFrame) -> Vec<String> {
    frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::Text { text, .. } => Some(text.trim().to_owned()),
            _ => None,
        })
        .collect()
}

/// A root species and an extinct child of it, both templates (no members). The child lived for two logs
/// and has been gone from the last two (`totalIndexOfDisappearance > 0`, two present points: within the
/// prune point limit), which is what the Prune button asks for.
fn family(app: &mut App) -> (SpeciesId, SpeciesId) {
    let (genome, brain) = {
        let (_, record) = app.world.bibites.iter().next().expect("a bibite");
        (record.genome.clone(), record.brain.clone())
    };
    let root =
        app.world
            .species
            .add_template_species("Zzroot zzspecies", "root notes", &genome, &brain);
    let child = app
        .world
        .species
        .add_template_species("Zzchild zzspecies", "", &genome, &brain);
    {
        let record = app.world.species.get_mut(child).expect("child");
        record.parent = Some(root);
        record.root = root;
    }
    app.world
        .species
        .get_mut(root)
        .expect("root")
        .children
        .push(child);
    {
        use bibites_core::species_log::SpeciesDataPoint;
        let log = &mut app.world.species.get_mut(root).expect("root").stats.log;
        for _ in 0..8 {
            log.push(SpeciesDataPoint::from_counts(1, 5.0));
        }
        let log = &mut app.world.species.get_mut(child).expect("child").stats.log;
        for point in [
            SpeciesDataPoint::from_counts(1, 5.0),
            SpeciesDataPoint::from_counts(1, 5.0),
            SpeciesDataPoint::default(),
            SpeciesDataPoint::default(),
        ] {
            log.push(point);
        }
    }
    app.refresh_lineage();
    (root, child)
}

fn key(app: &mut App, input: FrameInput) {
    app.handle_input(&FrameInput { dt: 0.016, ..input });
}

#[test]
fn clicking_the_name_opens_a_text_field_and_enter_renames_the_species() {
    let mut app = app_with_species();
    let (root, _) = family(&mut app);
    app.select_species_info(Some(root));
    app.apply_ui_actions(&[UiAction::SpeciesNameEdit]);
    assert_eq!(app.species_ui.name.as_deref(), Some("Zzroot zzspecies"));
    // Keys edit the field and are not hotkeys meanwhile (`R` would select a random bibite).
    for _ in 0.."zzspecies".len() {
        key(
            &mut app,
            FrameInput {
                backspace: true,
                ..FrameInput::default()
            },
        );
    }
    app.typed = "orca".to_owned();
    key(
        &mut app,
        FrameInput {
            select_random_bibite: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.species_ui.name.as_deref(), Some("Zzroot orca"));
    assert!(app.selected.is_none(), "the field blocks the hotkeys");
    key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert!(app.species_ui.name.is_none());
    assert_eq!(app.world.species.get(root).unwrap().name(), "Zzroot orca");
    assert_eq!(app.species_info_entry().unwrap().name, "Zzroot orca");
    // A name of the wrong form is dropped when the field ends, and Escape drops it too.
    app.apply_ui_actions(&[UiAction::SpeciesNameEdit]);
    app.species_ui.name = Some("orca".to_owned());
    key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.world.species.get(root).unwrap().name(), "Zzroot orca");
    app.apply_ui_actions(&[UiAction::SpeciesNameEdit]);
    app.species_ui.name = Some("Valid name".to_owned());
    key(
        &mut app,
        FrameInput {
            quit: true,
            ..FrameInput::default()
        },
    );
    assert!(app.species_ui.name.is_none());
    assert_eq!(app.world.species.get(root).unwrap().name(), "Zzroot orca");
    assert_eq!(app.species_info, Some(root), "Escape ended the field only");
    // Pressing another control ends the field and applies a valid name first.
    app.apply_ui_actions(&[UiAction::SpeciesNameEdit]);
    app.species_ui.name = Some("Valid name".to_owned());
    app.apply_ui_actions(&[UiAction::SetLineageTab(2)]);
    assert!(app.species_ui.name.is_none());
    assert_eq!(app.world.species.get(root).unwrap().name(), "Valid name");
}

#[test]
fn the_notes_field_saves_as_you_type_and_escape_restores_what_it_started_with() {
    let mut app = app_with_species();
    let (root, _) = family(&mut app);
    app.select_species_info(Some(root));
    app.apply_ui_actions(&[UiAction::SpeciesNotes]);
    assert_eq!(app.species_ui.notes.as_deref(), Some("root notes"));
    app.typed = " more".to_owned();
    key(&mut app, FrameInput::default());
    key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    app.typed = "line".to_owned();
    key(&mut app, FrameInput::default());
    let notes = |app: &App| app.world.species.get(root).unwrap().description.clone();
    assert_eq!(notes(&app), "root notes more\nline");
    assert_eq!(app.species_info_entry().unwrap().description, notes(&app));
    key(
        &mut app,
        FrameInput {
            backspace: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(notes(&app), "root notes more\nlin");
    // Escape: the field goes back to its text at the start of the edit.
    key(
        &mut app,
        FrameInput {
            quit: true,
            ..FrameInput::default()
        },
    );
    assert!(app.species_ui.notes.is_none());
    assert_eq!(notes(&app), "root notes");
    // Typed text outside a field goes nowhere.
    app.typed = "xyz".to_owned();
    key(&mut app, FrameInput::default());
    assert_eq!(notes(&app), "root notes");
}

#[test]
fn the_favorite_toggle_and_the_prune_button_follow_the_games_rules() {
    let mut app = app_with_species();
    let (root, child) = family(&mut app);
    // A root is always kept: no pruning. An extinct child that is not a favourite can be.
    app.select_species_info(Some(root));
    assert!(!app.species_can_prune());
    app.select_species_info(Some(child));
    assert!(app.species_can_prune());
    let prune_hit = |app: &App| {
        frame_of(app)
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::SpeciesPrune)
    };
    assert!(prune_hit(&app), "the enabled button takes clicks");
    // The favourite toggle flips the flag; the handler leaves Prune disabled (a game quirk).
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SpeciesToggleFavorite)]);
    assert!(app.species_info_entry().unwrap().favorite);
    assert!(!app.species_can_prune());
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SpeciesToggleFavorite)]);
    assert!(!app.species_info_entry().unwrap().favorite);
    assert!(!app.species_can_prune(), "until the panel is filled again");
    assert!(!prune_hit(&app), "a disabled button takes no clicks");
    app.select_species_info(Some(child));
    assert!(app.species_can_prune());
}

#[test]
fn pruning_asks_first_merges_into_the_parent_and_can_skip_the_question() {
    use crate::warnings::ActionWarning;
    let mut app = app_with_species();
    let (root, child) = family(&mut app);
    app.select_species_info(Some(child));
    app.apply_ui_actions(&[UiAction::SpeciesPrune]);
    assert_eq!(app.confirm_dialog, Some(ConfirmKind::PruneSpecies(child)));
    assert_eq!(
        ConfirmKind::PruneSpecies(child).warning(),
        Some(ActionWarning::PruneSpecies)
    );
    // Cancel keeps it.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::Cancel)]);
    assert!(app.confirm_dialog.is_none());
    assert!(app.world.species.get(child).is_some());
    // Yes, with "do not show again" ticked, prunes it and selects the parent it merged into.
    app.apply_ui_actions(&[UiAction::SpeciesPrune]);
    app.confirm_do_not_show = true;
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::Confirm)]);
    assert!(app.world.species.get(child).is_none());
    assert_eq!(app.species_info, Some(root));
    assert!(app.lineage_species.iter().all(|entry| entry.id != child));
    assert!(app.warning_off(ActionWarning::PruneSpecies));
    // The next one goes at once.
    let (_, second) = family(&mut app);
    app.select_species_info(Some(second));
    app.apply_ui_actions(&[UiAction::SpeciesPrune]);
    assert!(app.confirm_dialog.is_none());
    assert!(app.world.species.get(second).is_none());
    // The root cannot be pruned.
    app.select_species_info(Some(root));
    app.apply_ui_actions(&[UiAction::SpeciesPrune]);
    assert!(app.world.species.get(root).is_some() && app.confirm_dialog.is_none());
}

#[test]
fn the_parent_and_root_buttons_move_the_selection_and_escape_closes_the_species_first() {
    let mut app = app_with_species();
    let (root, child) = family(&mut app);
    app.select_species_info(Some(child));
    app.apply_ui_actions(&[UiAction::SpeciesParent]);
    assert_eq!(app.species_info, Some(root));
    // A root has no parent: the button does nothing.
    app.apply_ui_actions(&[UiAction::SpeciesParent]);
    assert_eq!(app.species_info, Some(root));
    app.select_species_info(Some(child));
    app.apply_ui_actions(&[UiAction::SpeciesRoot]);
    assert_eq!(app.species_info, Some(root));
    // The node of the graph and the close tab.
    let index = app
        .lineage
        .as_ref()
        .and_then(|tree| tree.nodes.iter().position(|node| node.id == child))
        .expect("the child's node");
    app.apply_ui_actions(&[UiAction::SelectLineageNode(child.value())]);
    assert_eq!(app.species_info, Some(child));
    assert_eq!(app.lineage_selected, Some(index));
    app.apply_ui_actions(&[UiAction::SpeciesClose]);
    assert_eq!(app.species_info, None);
    // Escape closes the species panels before the lineage panel.
    app.select_species_info(Some(child));
    key(
        &mut app,
        FrameInput {
            quit: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.species_info, None);
    assert!(app.panels.is_open(crate::ui::PanelKind::Lineage));
    // Opening the panel again starts with no species (`SelectSpecies(null)`); it needs five
    // records of the species log first.
    app.select_species_info(Some(child));
    app.panels.close(crate::ui::PanelKind::Lineage);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenLineage)]);
    assert!(
        !app.panels.is_open(crate::ui::PanelKind::Lineage),
        "not enough data"
    );
    app.world.species.set_n_records(5);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenLineage)]);
    assert!(app.panels.is_open(crate::ui::PanelKind::Lineage));
    assert_eq!(app.species_info, None);
}

#[test]
fn place_starts_the_placer_with_the_species_template() {
    let mut app = app_with_species();
    let (root, _) = family(&mut app);
    app.select_species_info(Some(root));
    // Place: the panel closes and the placer holds the template.
    app.apply_ui_actions(&[UiAction::SpeciesPlace]);
    assert!(!app.panels.is_open(crate::ui::PanelKind::Lineage));
    let placer = app.placer.as_ref().expect("the placer starts");
    assert_eq!(placer.template.name, "Zzroot zzspecies.bb8template");
}

#[test]
fn save_opens_the_save_dialog_on_the_species_and_writes_its_template_where_the_library_lists_it() {
    let mut app = app_with_species();
    let (root, _) = family(&mut app);
    let dir = std::env::temp_dir().join(format!("rustibites-species-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("the folder");
    app.storage = bibites_io::storage::StoragePaths::new(dir.clone());
    app.user_settings_path = Some(dir.join("settings.json"));
    app.world
        .species
        .get_mut(root)
        .expect("the species")
        .generation_of_first_specimen = 12;
    app.select_species_info(Some(root));
    assert!(!app.save_as_template && !app.paused);
    app.apply_ui_actions(&[UiAction::SpeciesSave]);
    // `SaveTemplateOfBibite`: the dialog opens on the species' name and notes with "Save as template" on (and the player's choice stored) and
    // locked, the game paused. Nothing is written yet.
    let dialog = app.save_dialog.as_ref().expect("the Save dialog");
    assert_eq!(dialog.name, "Zzroot zzspecies");
    assert_eq!(dialog.description, "root notes");
    assert!(dialog.as_template && !dialog.allow_saved);
    assert!(app.save_as_template && app.paused);
    assert!(
        crate::user_settings::UserSettings::load(Some(dir.join("settings.json")))
            .flag("Save as template")
    );
    assert!(!dir.join("Bibites").exists());
    // The box cannot be clicked off.
    app.apply_ui_actions(&[UiAction::SaveDialogToggle(0)]);
    assert!(
        app.save_dialog
            .as_ref()
            .is_some_and(|dialog| dialog.as_template)
            && app.save_as_template
    );
    // The player renames the template and rewrites the notes.
    {
        let dialog = app.save_dialog.as_mut().expect("the dialog");
        dialog.name = "Orca line".to_owned();
        dialog.description = "my notes".to_owned();
    }
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SaveDialogConfirm)]);
    assert!(app.save_dialog.is_none() && !app.paused);
    // `SaveBibiteDialogHandle.GetSavePath`: `Bibites/Templates/<name>.bb8template`; not next to the saved bibites, where no Library looks.
    let file = dir
        .join("Bibites")
        .join("Templates")
        .join("Orca line.bb8template");
    assert!(file.is_file(), "{}", file.display());
    assert!(
        !dir.join("Bibites")
            .join("Zzroot zzspecies.bb8template")
            .exists()
    );
    assert!(!dir.join("Bibites").join("Orca line.bb8template").exists());
    let loaded = bibites_io::load_template(&file).expect("a template the game can load");
    assert_eq!(loaded.template.description.as_deref(), Some("my notes"));
    assert_eq!(loaded.template.name.as_deref(), Some("Orca line"));
    assert_eq!(
        loaded.meta.generation, 12,
        "the generation of the species' first specimen"
    );
    // The Library lists it.
    let listed = bibites_io::storage::list_library_entries(&app.storage);
    let entry = listed
        .iter()
        .find(|entry| entry.path == file)
        .expect("the Library lists the saved template");
    assert_eq!(entry.name, "Orca line");
    assert_eq!(entry.kind, bibites_io::storage::TemplateKind::Template);
    // The species keeps its own name.
    assert_eq!(
        app.world
            .species
            .get(root)
            .map(|record| record.name())
            .as_deref(),
        Some("Zzroot zzspecies")
    );
    // Cancel writes nothing and gives the pause back.
    app.apply_ui_actions(&[UiAction::SpeciesSave]);
    assert!(app.save_dialog.is_some() && app.paused);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SaveDialogCancel)]);
    assert!(app.save_dialog.is_none() && !app.paused);
    assert_eq!(
        std::fs::read_dir(dir.join("Bibites").join("Templates"))
            .expect("the folder")
            .count(),
        1
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_save_dialog_is_over_the_species_panel_and_takes_its_clicks_and_its_wheel() {
    let (mut app, root, _) = app_with_tree();
    app.panels.open(crate::ui::PanelKind::Lineage);
    app.select_species_info(Some(root));
    app.lineage_view.zoom_to(1.0);
    let draw = |app: &App| {
        let mut frame = UiFrame::new(1.0);
        crate::hud::draw_extra_panels(
            &mut frame,
            app,
            &UiAssets::empty(),
            None,
            1920.0,
            1080.0,
            false,
        );
        frame
    };
    let centre_of = |frame: &UiFrame, wanted: UiAction| {
        let id = frame
            .actions
            .iter()
            .find(|(_, action)| *action == wanted)
            .map(|(id, _)| *id)
            .expect("the control is drawn");
        let (_, pos, size) = *frame
            .hits
            .iter()
            .find(|(hit, _, _)| *hit == id)
            .expect("with a rectangle");
        pos + size * 0.5
    };
    // The panel's own buttons answer while no dialog is up ...
    let before = draw(&app);
    let (place, save) = (
        centre_of(&before, UiAction::SpeciesPlace),
        centre_of(&before, UiAction::SpeciesSave),
    );
    assert_eq!(before.action_at(place), Some(UiAction::SpeciesPlace));
    // ... Save opens the dialog over them: its screen blocker takes their clicks, its own buttons answer, and it is drawn after the panel.
    app.apply_ui_actions(&[UiAction::SpeciesSave]);
    let after = draw(&app);
    assert_eq!(
        after.action_at(place),
        Some(UiAction::Consume),
        "the panel under the dialog is blocked"
    );
    assert_eq!(after.action_at(save), Some(UiAction::Consume));
    let confirm = UiAction::Invoke(ControlCommand::SaveDialogConfirm);
    assert_eq!(after.action_at(centre_of(&after, confirm)), Some(confirm));
    let first = |frame: &UiFrame, wanted: &str| {
        frame
            .draws
            .iter()
            .position(|draw| matches!(draw, UiDraw::Text { text, .. } if text.trim() == wanted))
    };
    let (panel_label, dialog_title) = (
        first(&after, "Species ID:").expect("the panel"),
        first(&after, "Save Bibite").expect("the dialog"),
    );
    assert!(
        dialog_title > panel_label,
        "the dialog is drawn over the panel"
    );
    // The tree under it gets neither the wheel nor the zoom of Ctrl + wheel while the dialog is up ...
    let at = Vec2::new(900.0, 500.0);
    let zoom_in = FrameInput {
        cursor: at,
        wheel: 1.0,
        ctrl_down: true,
        ..FrameInput::default()
    };
    let (zoom, pos) = (app.lineage_view.zoom, app.lineage_view.pos);
    key(&mut app, zoom_in);
    assert_eq!(
        (app.lineage_view.zoom, app.lineage_view.pos),
        (zoom, pos),
        "the view under the dialog stays"
    );
    // ... and gets them again once it is closed.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SaveDialogCancel)]);
    key(&mut app, zoom_in);
    assert!(
        app.lineage_view.zoom != zoom,
        "Ctrl + wheel zooms the tree without the dialog"
    );
}

#[test]
fn the_info_values_follow_the_games_formats() {
    let mut app = app_with_species();
    let (root, child) = family(&mut app);
    // The panel counts the members again when it opens, so the counts are set (as if the world had them) after.
    app.world.species.get_mut(root).unwrap().stats.count = 4;
    app.world.species.get_mut(child).unwrap().stats.count = 3;
    app.world.species.get_mut(root).unwrap().time_creation = 90_000.0 + 3660.0;
    app.world
        .species
        .get_mut(root)
        .unwrap()
        .generation_of_first_specimen = 12;
    app.refresh_species_list();
    let entry = app
        .lineage_species
        .iter()
        .find(|entry| entry.id == root)
        .expect("root")
        .clone();
    let values = info_values(&app, &entry);
    // 1 day, 2 hours, 1 minute; generation; members; members of the species and its children.
    assert_eq!(values[0], "1d 2:1");
    assert_eq!(values[1].trim(), "12");
    assert_eq!(values[2].trim(), "4");
    assert_eq!(values[3].trim(), "7");
}

#[test]
fn the_gene_lines_follow_the_games_order_formats_and_weights() {
    let same = [0.5_f32; 35];
    let rows = gene_rows(&same, &same, 1.0);
    assert_eq!(rows.len(), GENE_COUNT);
    // `BibiteEditorSettings.geneSettings` order: the colours first, the fat deadband last.
    assert_eq!(rows[0].name, "Red Color");
    assert_eq!(rows[1].name, "Green Color");
    assert_eq!(rows[2].name, "Blue Color");
    assert_eq!(rows[34].name, "Fat Storage Deadband");
    assert!(rows.iter().all(|row| !row.help.is_empty()));
    // Equal genes: no difference text, no tooltip, the prefab's colour.
    assert!(
        rows.iter()
            .all(|row| row.difference.is_empty() && row.breakdown.is_empty())
    );
    assert!(
        rows.iter()
            .all(|row| row.alpha.is_none() && row.contribution == 0.0)
    );
    assert!(
        rows.iter().all(|row| row.value == "0.500"),
        "{:?}",
        rows[0].value
    );
    // One gene differs by 0.25 (red colour: max 1) over a span of 2: it weighs 12.5 %.
    let mut other = same;
    other[Gene::ColorR.index()] = 0.25;
    let rows = gene_rows(&same, &other, 2.0);
    assert_eq!(rows[0].difference, "(+0.250)");
    assert!((rows[0].contribution - 0.125).abs() < 1e-6);
    assert_eq!(
        rows[0].breakdown,
        "Flat difference : 0.250\nRelative difference : 100.0%\nSpan difference : 0.250\nContribution to speciation : 12.5%"
    );
    // The heaviest line is solid black, the equal ones the faintest (`Lerp(0.15, 1, sqrt(share))`).
    assert!((rows[0].alpha.unwrap() - 1.0).abs() < 1e-6);
    assert!((rows[1].alpha.unwrap() - 0.15).abs() < 1e-6);
    // A negative difference is signed, and a gene that grew from zero reads "Infinity".
    other[Gene::ColorR.index()] = 0.75;
    assert_eq!(gene_rows(&same, &other, 1.0)[0].difference, "(-0.250)");
    other[Gene::ColorR.index()] = 0.0;
    assert!(
        gene_rows(&same, &other, 1.0)[0]
            .breakdown
            .contains("Infinity%")
    );
}

#[test]
fn the_header_distances_read_like_the_games_handles() {
    // `(+58.1%)`: the gene distance to the parent over the species span, a percentage with its sign.
    assert_eq!(parent_distance_text(0.581 * 3.0, 3.0), "(+58.1%)");
    assert_eq!(parent_distance_text(0.0, 3.0), "(+0.0%)");
    // `(0.581)`: the gene distance to the compared species.
    assert_eq!(compared_distance_text(0.581), "(0.581)");
    assert_eq!(compared_distance_text(12.0), "(12.000)");
}

#[test]
fn the_genes_panel_fits_the_screen_and_its_header_is_the_prefabs() {
    // The live game's panel for a species with a parent: 405.91 x 839.61 (390.91 inside).
    let layout = genes_layout(390.91, true);
    assert!((layout.panel[2] - 405.91).abs() < 0.01);
    assert!(
        (layout.panel[3] - 839.61).abs() < 0.01,
        "{}",
        layout.panel[3]
    );
    assert!(layout.panel[1] + layout.panel[3] < 1080.0);
    // The header rows are 3 apart (name 23.44, rows 20.41) and end 70.26 below its top.
    assert!((layout.parent_title[1] - layout.name[1] - 26.44).abs() < 0.01);
    assert!((layout.compared_title[1] - layout.parent_title[1] - 23.41).abs() < 0.01);
    assert!((layout.compared_title[1] + 20.41 - (layout.name[1] + 70.26)).abs() < 0.01);
    // Title 150, button 155.91, distance 80: they fill the row but 5.
    assert!((layout.compared_dropdown[2] - 155.91).abs() < 0.01);
    let right = layout.compared_distance[0] + layout.compared_distance[2];
    assert!((right - (layout.name[0] + 390.91 - 5.0)).abs() < 0.01);
    // The last gene line ends 10 above the panel's bottom edge.
    let last = layout.rows_top + 34.0 * GENE_PITCH + GENE_ROW;
    assert!((last + 10.0 - (layout.panel[1] + layout.panel[3])).abs() < 0.01);
    // A root species has no parent button: its row is 16.41 high and the panel 4 shorter (835.61 in the game).
    let root = genes_layout(390.91, false);
    assert!((root.panel[3] - 835.61).abs() < 0.01, "{}", root.panel[3]);
    assert!((root.parent_title[3] - 16.41).abs() < 0.01);
    assert!((root.compared_title[1] - layout.compared_title[1] + 4.0).abs() < 0.01);
}

/// The game's fonts, when they have been extracted.
fn game_fonts() -> Option<crate::text_sdf::SdfFonts> {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..");
    crate::text_sdf::SdfFonts::discover(&root)
}

#[test]
fn the_genes_panel_is_as_wide_as_its_widest_row_like_the_live_game() {
    let Some(fonts) = game_fonts() else {
        eprintln!("SDF font assets not present; skipping");
        return;
    };
    let measure = crate::stats_states::text_measure(Some(&fonts));
    // The captured game (`GET /d/ui` after opening each species on the Genes tab): 405.91, 405.91 and 445.75 wide.
    let width = |name: &str,
                 parent: Option<&str>,
                 parent_distance: &str,
                 compared: &str,
                 distance: &str| {
        layout::genes_inner_width(
            &layout::GenesTexts {
                name,
                parent,
                parent_distance,
                compared,
                compared_distance: distance,
            },
            &measure,
        ) + 15.0
    };
    // The longest gene name ("Pheromones Sensing Radius:", 185.91 wide) decides.
    let got = width(
        "Rouxkhous memetifius",
        Some("Neo via"),
        "(+614.0%)",
        "Neo via",
        "(9.209)",
    );
    assert!((got - 405.91).abs() < 1.5, "{got}");
    let got = width("Turny boy", None, "", "Turny boy", "(0.000)");
    assert!((got - 405.91).abs() < 1.5, "{got}");
    // A long compared species' name (the dropdown, 30 of padding) widens the panel.
    let got = width(
        "Ignitomeleagris  deldrisus",
        Some("Rouxkhous pierrotarthurei"),
        "(+196.8%)",
        "Rouxkhous pierrotarthurei",
        "(2.952)",
    );
    assert!((got - 445.75).abs() < 1.5, "{got}");
}

#[test]
fn the_genes_tab_compares_with_the_parent_and_the_dropdown_picks_another_species() {
    let mut app = app_with_species();
    let (root, child) = family(&mut app);
    app.world
        .species
        .get_mut(child)
        .unwrap()
        .template
        .genome
        .set_gene(Gene::LayTime, 40.0);
    app.select_species_info(Some(child));
    // A species is compared with its parent; a root with itself.
    assert_eq!(app.species_compared, Some(root));
    app.select_species_info(Some(root));
    assert_eq!(app.species_compared, Some(root));
    app.select_species_info(Some(child));
    app.apply_ui_actions(&[UiAction::SetLineageTab(u32::from(TAB_GENES))]);
    let frame = frame_of(&app);
    let shown = texts(&frame);
    // The header, the genes and the one difference.
    for label in [
        "Parent species:",
        "Compared species:",
        "Red Color:",
        "Fat Storage Deadband:",
    ] {
        assert!(shown.iter().any(|text| text == label), "{label}");
    }
    assert!(
        shown
            .iter()
            .filter(|text| *text == "Zzroot zzspecies")
            .count()
            >= 2
    );
    assert!(
        shown
            .iter()
            .any(|text| text.starts_with("(+") && text.ends_with("%)"))
    );
    assert_eq!(
        shown
            .iter()
            .filter(|text| text.starts_with("(+") && text.ends_with(')') && !text.ends_with("%)"))
            .count(),
        1,
        "the lay time differs: {shown:?}"
    );
    let breakdown = frame
        .tips
        .iter()
        .find(|rect| rect.tip.title == "Difference from target")
        .expect("the difference's tooltip");
    let root_value = app
        .world
        .species
        .get(root)
        .unwrap()
        .template
        .genome
        .values()[Gene::LayTime.index()];
    let child_value = app
        .world
        .species
        .get(child)
        .unwrap()
        .template
        .genome
        .values()[Gene::LayTime.index()];
    assert!(
        breakdown.tip.content.contains(&format!(
            "Flat difference : {:.3}",
            child_value - root_value
        )),
        "{}",
        breakdown.tip.content
    );
    assert!(frame.tips.iter().any(|rect| rect.tip.title == "Red Color"));
    // The dropdown lists the species of the graph and the picked one is what the genes are compared with.
    let at = frame
        .actions
        .iter()
        .find(|(_, action)| *action == UiAction::DropdownOpen(DropdownTarget::SpeciesCompared))
        .and_then(|(id, _)| frame.hits.iter().find(|hit| hit.0 == *id))
        .map(|hit| (hit.1, hit.2))
        .expect("the compared dropdown");
    app.click_rect = [at.0.x, at.0.y, at.1.x, at.1.y];
    app.apply_ui_actions(&[UiAction::DropdownOpen(DropdownTarget::SpeciesCompared)]);
    let open = app.dropdown_open.as_ref().expect("the list opens");
    let names: Vec<&str> = open.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(names.len(), app.species_displayed().len());
    assert!(names.contains(&"Zzroot zzspecies") && names.contains(&"Zzchild zzspecies"));
    assert_eq!(open.choices[open.selected].label, "Zzroot zzspecies");
    let own = names
        .iter()
        .position(|name| *name == "Zzchild zzspecies")
        .unwrap();
    app.apply_ui_actions(&[UiAction::DropdownPick(own as u16)]);
    assert_eq!(app.species_compared, Some(child));
    let shown = texts(&frame_of(&app));
    assert!(
        !shown
            .iter()
            .any(|text| text.starts_with("(+") && text.ends_with(')') && !text.ends_with("%)")),
        "compared with itself nothing differs"
    );
    // The Genes tab's own image is a finished button.
    assert!(frame_of(&app).hits.iter().any(|hit| hit.0 == HIT_TAB + 1));
}

fn info_texts<'a>(name: &'a str, root: &'a str, parent: Option<&'a str>) -> layout::InfoTexts<'a> {
    layout::InfoTexts {
        name,
        id: "2310".to_owned(),
        root,
        parent,
        values: [
            "3d 9:55".to_owned(),
            "345".to_owned(),
            "0".to_owned(),
            "26".to_owned(),
        ],
        editing: None,
    }
}

#[test]
fn the_info_panel_has_the_prefabs_height_and_its_parts_fit_inside() {
    let fonts = game_fonts();
    let measure = crate::stats_states::text_measure(fonts.as_ref());
    let layout = layout::info_layout(
        &info_texts("Rouxkhous memetifius", "Neo via", Some("Neo via")),
        &measure,
    );
    // The line heights are the fonts' (without them the estimates are close but not exact).
    if fonts.is_some() {
        assert!(
            (layout.panel[3] - 489.71).abs() < 0.05,
            "{}",
            layout.panel[3]
        );
    }
    let (right, bottom) = (
        layout.panel[0] + layout.panel[2],
        layout.panel[1] + layout.panel[3],
    );
    let inside = |rect: [f32; 4]| {
        rect[0] >= layout.panel[0] - 0.01
            && rect[1] >= layout.panel[1] - 0.01
            && rect[0] + rect[2] <= right + 0.01
            && rect[1] + rect[3] <= bottom + 0.01
    };
    for rect in [
        layout.name_row,
        layout.id_row,
        layout.preview,
        layout.root_button,
        layout.parent_button,
        layout.notes_label,
        layout.notes,
    ] {
        assert!(inside(rect), "{rect:?}");
    }
    for rect in layout.buttons.iter().chain(layout.lines.iter()) {
        assert!(inside(*rect), "{rect:?}");
    }
    // The notes field ends 10 above the panel's bottom edge, the buttons are a 44 pitch column.
    assert!((layout.notes[1] + layout.notes[3] + 10.0 - bottom).abs() < 0.01);
    for pair in layout.buttons[..5].windows(2) {
        assert!((pair[1][1] - pair[0][1] - 44.0).abs() < 0.01);
    }
    assert!((right - (layout.buttons[0][0] + 35.0) - 10.0).abs() < 0.01);
    // "Notes:" has 10 of padding over it: the field starts one 12-point line under the label.
    if fonts.is_some() {
        assert!((layout.notes[1] - layout.notes_label[1] - 14.07).abs() < 0.05);
        // The 5 of spacing between the body's rows and the section's 10 of padding.
        assert!((layout.notes_label[1] - (layout.lines[3][1] + 16.41) - 15.0).abs() < 0.05);
    }
}

#[test]
fn the_info_panel_is_as_wide_as_its_texts_ask_like_the_live_game() {
    let Some(fonts) = game_fonts() else {
        eprintln!("SDF font assets not present; skipping");
        return;
    };
    let measure = crate::stats_states::text_measure(Some(&fonts));
    // The captured game (`GET /d/ui` after opening each species), the panel's width and its Preview Section's:
    // the 125 of the titles and the longer of the two reference names decide for a short name.
    let cases = [
        (
            "Rouxkhous memetifius",
            "Neo via",
            Some("Neo via"),
            308.44,
            243.44,
        ),
        ("Turny boy", "Turny boy", None, 273.21, 208.21),
        (
            "Ignitomeleagris  deldrisus",
            "Neo via",
            Some("Rouxkhous pierrotarthurei"),
            375.75,
            310.75,
        ),
        (
            "Enoninjus joeylianus ",
            "Neo via",
            Some("Enoninjus hernandius "),
            347.09,
            282.09,
        ),
    ];
    for (name, root, parent, panel, preview) in cases {
        let layout = layout::info_layout(&info_texts(name, root, parent), &measure);
        assert!(
            (layout.panel[2] - panel).abs() < 1.5,
            "{name}: {} against {panel}",
            layout.panel[2]
        );
        // The preview frame is the Preview Section's width and 151.59 high; the buttons hang 10 from its right edge.
        assert!(
            (layout.preview[2] - preview).abs() < 1.5,
            "{name}: {}",
            layout.preview[2]
        );
        assert!((layout.preview[3] - 151.59).abs() < 0.01);
        assert!(
            (layout.buttons[0][0] - (layout.preview[0] + layout.preview[2] + 10.0)).abs() < 0.01,
            "{name}"
        );
        // The notes field follows the panel's width less its padding.
        assert!(
            (layout.notes[2] - (layout.panel[2] - 20.0)).abs() < 0.01,
            "{name}"
        );
    }
}

#[test]
fn the_close_tab_ends_ten_before_the_panels_right_edge() {
    // Live: the close tab's middle is 30 from the right end of a 308.44, 405.91, 598.46 or 420 wide panel.
    for width in [308.44, 405.91, 598.46, 420.0] {
        let rect = close_tab_rect(width);
        assert!((rect[0] + 20.0 - (OVERLAY.x + width - 30.0)).abs() < 0.01);
        // Raised: its middle is 34 from the top, over the other tabs' 45.
        assert!((rect[1] + 20.0 - 34.0).abs() < 0.01);
    }
}

#[test]
fn the_tabs_sit_in_a_row_and_a_selected_one_rises_eleven() {
    for index in 0..4 {
        let resting = tab_rect(index, false);
        let raised = tab_rect(index, true);
        assert_eq!(resting[0], raised[0]);
        assert!((resting[1] - raised[1] - TAB_RISE).abs() < 0.01);
        assert_eq!((resting[2], resting[3]), (40.0, 40.0));
    }
    let xs: Vec<f32> = (0..4)
        .map(|index| tab_rect(index, false)[0] + 20.0)
        .collect();
    assert_eq!(xs, [45.0, 95.0, 145.0, 195.0]);
    // Exit is the right-most of the top bar's four buttons.
    assert!(bar_button(3)[0] > bar_button(0)[0]);
    assert_eq!(bar_button(3)[0] + 20.0, 1895.0);
}

#[test]
fn nothing_is_drawn_while_the_panel_is_closed_and_a_species_shows_its_tabs_and_info() {
    let mut app = app_with_species();
    app.panels.close(crate::ui::PanelKind::Lineage);
    assert!(frame_of(&app).draws.is_empty());
    app.panels.open(crate::ui::PanelKind::Lineage);
    // Without a selected species: the bar and the graph, no panel (`SelectSpecies(null)`).
    let frame = frame_of(&app);
    assert!(
        texts(&frame)
            .iter()
            .any(|text| text == "Ancestral Lineage Graph -")
    );
    assert!(!texts(&frame).iter().any(|text| text == "Species ID:"));
    assert!(
        !frame
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::SpeciesNameEdit)
    );
    // A species selected: the info panel with its labels.
    let (first, _) = family(&mut app);
    app.panels.open(crate::ui::PanelKind::Lineage);
    app.select_species_info(Some(first));
    let frame = frame_of(&app);
    let shown = texts(&frame);
    for label in [
        "Species ID:",
        "Root species:",
        "Parent species:",
        "Time of creation:",
        "Gen at creation:",
        "Number of alive members:",
        "Number of alive descendants:",
        "Notes:",
    ] {
        assert!(shown.iter().any(|text| text == label), "{label}: {shown:?}");
    }
    assert!(shown.contains(&"Zzroot zzspecies".to_owned()), "{shown:?}");
    for action in [
        UiAction::SpeciesNameEdit,
        UiAction::SpeciesNotes,
        UiAction::SpeciesSave,
        UiAction::SpeciesPlace,
        UiAction::SpeciesClose,
    ] {
        assert!(
            frame.actions.iter().any(|(_, found)| *found == action),
            "{action:?}"
        );
    }
    assert!(
        frame.tips.len() >= 8,
        "tooltips of the controls: {}",
        frame.tips.len()
    );
}

// ---- the lineage tree -------------------------------------------------------------------

/// The sprites of the tree from the repository (the tests that need them are skipped without).
fn tree_sprites() -> Option<UiAssets> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../assets/game/reference/functional_ui_native");
    let mut ui = UiAssets::empty();
    for name in [
        "lineage-vertical",
        "lineage-horizontal",
        "lineage-elbow-right",
        "lineage-elbow-left",
        "lineage-junction-left",
        "lineage-junction-right",
        "lineage-arrowhead",
        "lineage-template",
        "lineage-termination",
        "lineage-node-small",
    ] {
        ui.add_texture_alias(name, &dir.join("lineage").join(format!("{name}.png")))
            .ok()?;
    }
    for name in [
        "Long_UI",
        "Background",
        "UISprite",
        "base_circle_icon",
        "base_icon",
        "checkmark_icon",
        "Button_UI",
    ] {
        ui.add_texture_alias(name, &dir.join(format!("sprites/{name}.png")))
            .ok()?;
    }
    ui.add_texture_alias(
        "Reset settings icon-1.png",
        &dir.join("sprites/Reset_settings_icon-1.png.png"),
    )
    .ok()?;
    Some(ui)
}

/// A world whose family has the root alive for a long time (a tall tree) and the child gone.
fn app_with_tree() -> (App, SpeciesId, SpeciesId) {
    use bibites_core::species_log::SpeciesDataPoint;
    let mut app = app_with_species();
    let (root, child) = family(&mut app);
    let log = &mut app.world.species.get_mut(root).expect("root").stats.log;
    for _ in 0..120 {
        log.push(SpeciesDataPoint::from_counts(1, 5.0));
    }
    app.refresh_lineage();
    assert!(app.lineage_view.layout.built);
    (app, root, child)
}

#[test]
fn a_sprite_cut_by_the_clip_is_a_region_of_it() {
    let Some(ui) = tree_sprites() else {
        return;
    };
    let texture = ui.texture_of_alias("lineage-vertical").expect("sprite");
    let size = ui
        .texture(texture)
        .map(|t| (t.width as f32, t.height as f32))
        .unwrap();
    let clip = [10.0, 0.0, 100.0, 100.0];
    // Inside: the whole sprite as it is.
    let mut frame = UiFrame::new(1.0);
    crate::lineage_graph::clip_image_for_tests(
        &mut frame,
        &ui,
        texture,
        [20.0, 10.0, 22.0, 22.0],
        clip,
    );
    assert!(matches!(frame.draws[..], [UiDraw::Image { .. }]));
    // Cut on the left: the right part of the sprite over the rest of the rectangle.
    let mut frame = UiFrame::new(1.0);
    crate::lineage_graph::clip_image_for_tests(
        &mut frame,
        &ui,
        texture,
        [0.0, 10.0, 22.0, 22.0],
        clip,
    );
    match frame.draws[..] {
        [
            UiDraw::ImageRegion {
                region,
                pos,
                size: dest,
                ..
            },
        ] => {
            assert_eq!((pos.x, dest.x), (10.0, 12.0));
            assert!(
                (region[0] - size.0 * 10.0 / 22.0).abs() < 1e-3,
                "{region:?}"
            );
            assert!(
                (region[2] - size.0 * 12.0 / 22.0).abs() < 1e-3,
                "{region:?}"
            );
            assert_eq!(region[1], 0.0);
            assert!((region[3] - size.1).abs() < 1e-3);
        }
        ref other => panic!("{other:?}"),
    }
    // Outside: nothing.
    let mut frame = UiFrame::new(1.0);
    crate::lineage_graph::clip_image_for_tests(
        &mut frame,
        &ui,
        texture,
        [200.0, 10.0, 22.0, 22.0],
        clip,
    );
    assert!(frame.draws.is_empty());
}

#[test]
fn the_tree_draws_its_species_with_hits_and_tooltips() {
    let Some(ui) = tree_sprites() else {
        return;
    };
    let (mut app, root, child) = app_with_tree();
    app.select_species_info(Some(root));
    let mut frame = UiFrame::new(1.0);
    emit(&mut frame, &app, &ui, None, 1920.0, 1080.0);
    // Every drawn species can be pressed.
    for id in [root, child] {
        assert!(
            frame
                .actions
                .iter()
                .any(|(_, action)| *action == UiAction::SelectLineageNode(id.value())),
            "species {} has no hit",
            id.value()
        );
    }
    // The game's tooltips of the parts: the child's birth, its extinction, the template's introduction.
    let titles: Vec<&str> = frame.tips.iter().map(|rect| rect.tip.title).collect();
    for wanted in ["Species' Birth", "Extinction", "Species' Introduction"] {
        assert!(titles.contains(&wanted), "{wanted} in {titles:?}");
    }
    let birth = frame
        .tips
        .iter()
        .find(|rect| rect.tip.title == "Species' Birth")
        .unwrap();
    assert!(birth.tip.instant, "`parentLink`'s trigger is instant");
    assert!(
        birth
            .tip
            .content
            .starts_with("Zzchild zzspecies diverged from Zzroot zzspecies approximately "),
        "{}",
        birth.tip.content
    );
    assert!(birth.tip.content.ends_with(" ago"));
    // The axis: "now" at the bottom, in both corners.
    let shown = texts(&frame);
    assert!(
        shown.iter().filter(|text| *text == "now").count() >= 2,
        "{shown:?}"
    );
    // The selected species is outlined: its parts are drawn again in the highlight colour.
    let yellow = frame
        .draws
        .iter()
        .filter(|draw| {
            matches!(
                draw,
                UiDraw::Image {
                    tint: [251, 255, 0, 255],
                    ..
                } | UiDraw::ImageRegion {
                    tint: [251, 255, 0, 255],
                    ..
                }
            )
        })
        .count();
    assert!(yellow > 0, "the selected species is outlined");
    // Nothing of the tree is drawn or pressable outside its viewport.
    let viewport = app.lineage_view.geometry().viewport;
    for (id, pos, size) in &frame.hits {
        if *id >= crate::lineage_graph::HIT_PART {
            assert!(
                pos.x >= viewport[0] - 0.5
                    && pos.y >= viewport[1] - 0.5
                    && pos.x + size.x <= viewport[0] + viewport[2] + 0.5
                    && pos.y + size.y <= viewport[1] + viewport[3] + 0.5,
                "hit {id} at {pos:?} {size:?} is outside {viewport:?}"
            );
        }
    }
}

#[test]
fn the_wheel_scrolls_ctrl_zooms_and_the_right_button_drags_the_tree() {
    let (mut app, _, _) = app_with_tree();
    // The tree opens fitted to the view; zoomed in it is taller than the viewport.
    app.lineage_view.zoom_to(1.0);
    let view = |app: &App| (app.lineage_view.zoom, app.lineage_view.pos);
    let at = Vec2::new(900.0, 500.0);
    let (zoom, pos) = view(&app);
    let g = app.lineage_view.geometry();
    let content = app.lineage_view.content_size();
    assert!(content[1] * zoom > g.viewport[3], "a tall tree");
    // The wheel scrolls up 35 a notch (content moves down).
    key(
        &mut app,
        FrameInput {
            cursor: at,
            wheel: 2.0,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.lineage_view.zoom, zoom);
    assert!(
        (app.lineage_view.pos[1] - (pos[1] - 70.0)).abs() < 1e-3,
        "{:?}",
        app.lineage_view.pos
    );
    // Ctrl zooms by a sixth a notch and does not scroll.
    let scrolled = app.lineage_view.pos;
    key(
        &mut app,
        FrameInput {
            cursor: at,
            wheel: 1.0,
            ctrl_down: true,
            ..FrameInput::default()
        },
    );
    assert!(
        app.lineage_view.zoom > zoom * 1.1 - 1e-4
            || app.lineage_view.zoom >= crate::lineage_tree::MAX_ZOOM - 1e-4
    );
    let _ = scrolled;
    // A right-button drag moves the content with the cursor.
    app.lineage_view.zoom_to(zoom);
    app.lineage_view.pos = [0.0, -200.0];
    key(
        &mut app,
        FrameInput {
            cursor: at,
            secondary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(matches!(
        app.lineage_view.drag,
        crate::lineage_view::Drag::Pan(_)
    ));
    key(
        &mut app,
        FrameInput {
            cursor: Vec2::new(at.x, at.y + 50.0),
            secondary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(
        (app.lineage_view.pos[1] - (-250.0)).abs() < 1e-3,
        "{:?}",
        app.lineage_view.pos
    );
    key(
        &mut app,
        FrameInput {
            cursor: Vec2::new(at.x, at.y + 50.0),
            ..FrameInput::default()
        },
    );
    assert_eq!(app.lineage_view.drag, crate::lineage_view::Drag::None);
    // Dragging the vertical bar's handle sets the position: the handle's bottom end is "now".
    let (_, vertical) = app.lineage_view.bars();
    let track = crate::lineage_view::vertical_track(app.lineage_view.geometry());
    let handle = crate::lineage_view::handle_rect(track, vertical, true);
    let grab = Vec2::new(handle[0] + handle[2] / 2.0, handle[1] + handle[3] / 2.0);
    key(
        &mut app,
        FrameInput {
            cursor: grab,
            primary_down: true,
            primary_pressed: true,
            ..FrameInput::default()
        },
    );
    key(
        &mut app,
        FrameInput {
            cursor: Vec2::new(grab.x, grab.y + 5000.0),
            primary_down: true,
            ..FrameInput::default()
        },
    );
    assert!(
        app.lineage_view.pos[1].abs() < 0.5,
        "dragged to the bottom: {:?}",
        app.lineage_view.pos
    );
    key(
        &mut app,
        FrameInput {
            cursor: Vec2::new(grab.x, grab.y - 5000.0),
            primary_down: true,
            ..FrameInput::default()
        },
    );
    let (_, now) = app.lineage_view.bars();
    assert!(now.value > 0.99, "dragged to the top: {now:?}");
    key(&mut app, FrameInput::default());
    assert_eq!(app.lineage_view.drag, crate::lineage_view::Drag::None);
}

/// What the window loop does with a frame (`route_ui_frame`): the panel's full-screen backdrop is a widget everywhere, so the loop takes the
/// wheel and the buttons from everything but the UI. The Lineage panel still has to get them (it had none of them in the window).
#[test]
fn the_window_loop_leaves_the_lineage_panel_its_wheel_and_its_scroll_bars() {
    let (mut app, _, _) = app_with_tree();
    app.lineage_view.zoom_to(1.0);
    let at = Vec2::new(900.0, 500.0);
    let route = |app: &mut App, raw: FrameInput| -> FrameInput {
        let mut frame = UiFrame::new(1.0);
        emit(&mut frame, app, &UiAssets::empty(), None, 1920.0, 1080.0);
        assert!(frame.widget_at(at).is_some(), "the backdrop is a widget");
        crate::route_ui_frame(app, &frame, raw, None, 1920.0, 1080.0)
    };
    // Ctrl (either one) and the wheel zoom the graph; the camera behind it gets no wheel.
    for (left, right) in [(true, false), (false, true)] {
        let before = app.lineage_view.zoom;
        let routed = route(
            &mut app,
            FrameInput {
                cursor: at,
                wheel: -1.0,
                ctrl_down: left,
                right_ctrl_down: right,
                ..FrameInput::default()
            },
        );
        assert_eq!(routed.wheel, 0.0, "the camera does not zoom");
        app.handle_input(&routed);
        assert!(
            app.lineage_view.zoom < before - 1e-4
                || app.lineage_view.zoom <= app.lineage_view.min_zoom() + 1e-4,
            "zoomed out: {before} -> {}",
            app.lineage_view.zoom
        );
        let before = app.lineage_view.zoom;
        let routed = route(
            &mut app,
            FrameInput {
                cursor: at,
                wheel: 1.0,
                ctrl_down: left,
                right_ctrl_down: right,
                ..FrameInput::default()
            },
        );
        app.handle_input(&routed);
        assert!(
            app.lineage_view.zoom > before + 1e-4
                || app.lineage_view.zoom >= crate::lineage_tree::MAX_ZOOM - 1e-4,
            "zoomed in: {before} -> {}",
            app.lineage_view.zoom
        );
    }
    // The plain wheel scrolls.
    app.lineage_view.zoom_to(1.0);
    let pos = app.lineage_view.pos;
    let routed = route(
        &mut app,
        FrameInput {
            cursor: at,
            wheel: 2.0,
            ..FrameInput::default()
        },
    );
    app.handle_input(&routed);
    assert!(
        (app.lineage_view.pos[1] - (pos[1] - 70.0)).abs() < 1e-3,
        "{pos:?} -> {:?}",
        app.lineage_view.pos
    );
    // The scroll bar's handle takes a press (the loop clears the primary button over the UI).
    let (_, vertical) = app.lineage_view.bars();
    let track = crate::lineage_view::vertical_track(app.lineage_view.geometry());
    let handle = crate::lineage_view::handle_rect(track, vertical, true);
    let grab = Vec2::new(handle[0] + handle[2] / 2.0, handle[1] + handle[3] / 2.0);
    let press = FrameInput {
        cursor: grab,
        primary_down: true,
        primary_pressed: true,
        ..FrameInput::default()
    };
    let routed = route(&mut app, press);
    app.handle_input(&routed);
    assert!(
        matches!(
            app.lineage_view.drag,
            crate::lineage_view::Drag::VerticalBar(_)
        ),
        "{:?}",
        app.lineage_view.drag
    );
}

// ---- the Settings panel -----------------------------------------------------------------

#[test]
fn the_gear_button_opens_the_settings_panel_with_its_toggles_and_sliders() {
    use crate::lineage_settings::LineageOption;
    let Some(ui) = tree_sprites() else {
        return;
    };
    let (mut app, _, _) = app_with_tree();
    assert!(!app.lineage_settings_open);
    let mut frame = UiFrame::new(1.0);
    emit(&mut frame, &app, &ui, None, 1920.0, 1080.0);
    // The gear is the third button of the top bar.
    let gear = frame
        .actions
        .iter()
        .find(|(_, action)| *action == UiAction::ToggleLineageSettings)
        .expect("the gear button");
    let hit = frame.hits.iter().find(|hit| hit.0 == gear.0).unwrap();
    assert_eq!((hit.1.x, hit.1.y), (bar_button(2)[0], bar_button(2)[1]));
    app.apply_ui_actions(&[UiAction::ToggleLineageSettings]);
    assert!(app.lineage_settings_open);
    let mut frame = UiFrame::new(1.0);
    emit(&mut frame, &app, &ui, None, 1920.0, 1080.0);
    // Its three toggles and its three sliders with their reset buttons.
    for option in [
        LineageOption::HideExtinct,
        LineageOption::ShowFavorites,
        LineageOption::ScaleSpecies,
    ] {
        assert!(
            frame
                .actions
                .iter()
                .any(|(_, action)| *action == UiAction::LineageOption(option.index())),
            "{}",
            option.label()
        );
    }
    let slides = frame
        .actions
        .iter()
        .filter(|(_, action)| matches!(action, UiAction::DynSlide(..)))
        .count();
    let resets = frame
        .actions
        .iter()
        .filter(|(_, action)| matches!(action, UiAction::DynReset(..)))
        .count();
    assert!(
        slides >= 1 && resets >= 1,
        "{slides} sliders, {resets} resets in view"
    );
    let shown = texts(&frame);
    for wanted in [
        "Lineage Panel Settings",
        "Effective Species Span:",
        "Hide Extinct Lineages",
    ] {
        assert!(
            shown.iter().any(|text| text == wanted),
            "{wanted} in {shown:?}"
        );
    }
    // The names have their tooltips; "Effective Species Span" shows the value the registry uses.
    let titles: Vec<&str> = frame.tips.iter().map(|rect| rect.tip.title).collect();
    assert!(titles.contains(&"Hide Extinct Lineages"), "{titles:?}");
    let span = format!("{:.3}", app.lineage_effective_span());
    assert!(shown.contains(&span), "{span} in {shown:?}");
    // Pressing the gear again closes it, and so does Escape.
    app.apply_ui_actions(&[UiAction::ToggleLineageSettings]);
    assert!(!app.lineage_settings_open);
    app.apply_ui_actions(&[UiAction::ToggleLineageSettings]);
    key(
        &mut app,
        FrameInput {
            quit: true,
            ..FrameInput::default()
        },
    );
    assert!(!app.lineage_settings_open);
    assert!(
        app.panels.is_open(crate::ui::PanelKind::Lineage),
        "the panel stays"
    );
}

#[test]
fn the_info_panel_and_the_tree_nodes_draw_the_templates_procedural_bibite() {
    let Some(ui) = tree_sprites() else {
        return;
    };
    let Some(assets) = crate::assets::GameAssets::discover().ok().flatten() else {
        return;
    };
    let (mut app, root, _) = app_with_tree();
    app.select_species_info(Some(root));
    let pictures = |app: &App| -> (Vec<(f32, f32)>, usize) {
        let mut frame = UiFrame::new(1.0);
        emit(&mut frame, app, &ui, None, 1920.0, 1080.0);
        let whole = frame
            .draws
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::Pixels { size, .. } => Some((size.x, size.y)),
                _ => None,
            })
            .collect();
        let cut = frame
            .draws
            .iter()
            .filter(|draw| matches!(draw, UiDraw::PixelsRegion { .. }))
            .count();
        (whole, cut)
    };
    // Without the game's sprites there is nothing to draw.
    assert_eq!(pictures(&app), (Vec::new(), 0));
    app.assets = Some(assets);
    let (whole, cut) = pictures(&app);
    // The info panel's `BibitePreview` is at least 200 wide (as wide as the panel's widest row, which the test's estimated text widths
    // decide) and about 151.59 high (what the 255 high top section leaves), and shows the bibite whole.
    assert_eq!(whole.len(), 1, "{whole:?}");
    assert!(
        whole[0].0 >= 200.0 && (whole[0].1 - 151.59).abs() < 1.0,
        "{whole:?}"
    );
    assert!(cut >= 1, "a node of the tree shows its bibite ({cut})");
    // The pictures are made once per size: drawing again adds none.
    let made = app.previews.len();
    let _ = pictures(&app);
    assert_eq!(app.previews.len(), made);
    // Another species shows another picture of its own genes.
    let other = app
        .species_picture(root, crate::preview::INFO_PANEL, [267.0, 151.59], 1.0)
        .unwrap();
    let again = app
        .species_picture(root, crate::preview::INFO_PANEL, [267.0, 151.59], 1.0)
        .unwrap();
    assert!(std::sync::Arc::ptr_eq(&other, &again));
}

#[test]
fn a_settings_slider_rows_value_text_opens_its_edit_field_in_place_of_the_slider() {
    use crate::dyn_panel::FieldRef;
    use crate::value_edit::ValueEdit;
    let Some(ui) = tree_sprites() else {
        return;
    };
    let (mut app, _, _) = app_with_tree();
    app.lineage_settings_open = true;
    let (index, row) = crate::dyn_panel::ui_of("speciesGeneticSpan").expect("the row");
    let field = FieldRef::Setting(index as u16);
    let acts = |app: &App| -> Vec<UiAction> {
        let mut frame = UiFrame::new(1.0);
        emit(&mut frame, app, &ui, None, 1920.0, 1080.0);
        frame.actions.iter().map(|(_, action)| *action).collect()
    };
    let before = acts(&app);
    assert!(
        before.contains(&UiAction::DynEditValue(field)),
        "the value text is a button"
    );
    assert!(
        before
            .iter()
            .any(|a| matches!(a, UiAction::DynSlide(at, ..) if usize::from(*at) == index))
    );
    assert!(before.contains(&UiAction::DynReset(index as u16)));
    // Open, the field takes the slider's and the reset button's place.
    let shown = crate::dyn_panel::read_value(&app.world.settings, row) * row.factor;
    app.value_edit = Some(ValueEdit::open(
        field,
        shown,
        crate::value_edit::Content::Decimal,
    ));
    let open = acts(&app);
    assert!(open.contains(&UiAction::ValueEditInside));
    assert!(open.contains(&UiAction::DynEditValue(field)));
    assert!(
        !open
            .iter()
            .any(|a| matches!(a, UiAction::DynSlide(at, ..) if usize::from(*at) == index))
    );
    assert!(!open.contains(&UiAction::DynReset(index as u16)));
    // The other rows keep theirs.
    assert!(open.iter().any(|a| matches!(a, UiAction::DynSlide(..))));
    // The typed text is drawn, and the value text follows it.
    app.value_edit.as_mut().unwrap().type_char('4');
    let mut frame = UiFrame::new(1.0);
    emit(&mut frame, &app, &ui, None, 1920.0, 1080.0);
    let shown = texts(&frame);
    assert!(shown.iter().any(|text| text == "4"), "{shown:?}");
    let preview = crate::dyn_panel::format_of(row).format(4.0);
    assert!(shown.contains(&preview), "{preview:?} in {shown:?}");
}

#[test]
fn toggling_an_option_builds_the_tree_again_and_drops_a_species_that_is_not_drawn() {
    use crate::lineage_settings::LineageOption;
    let (mut app, root, child) = app_with_tree();
    // Extinct lineages show in this fixture; the child is extinct and selected.
    assert!(app.lineage_view.layout.node_of(child).is_some());
    app.select_species_info(Some(child));
    assert_eq!(app.species_info, Some(child));
    app.apply_ui_actions(&[UiAction::LineageOption(LineageOption::HideExtinct.index())]);
    assert!(app.lineage_options.unwrap().hide_extinct);
    assert!(
        app.lineage_view.layout.node_of(child).is_none(),
        "an extinct lineage is hidden now"
    );
    assert!(app.lineage_view.layout.node_of(root).is_some());
    assert_eq!(
        app.species_info, None,
        "the hidden species leaves the panels"
    );
    // Showing favourites keeps a favourite's lineage; scaling only builds the tree again.
    app.world.species.set_favorite(child, true);
    app.refresh_lineage();
    app.apply_ui_actions(&[UiAction::LineageOption(
        LineageOption::ShowFavorites.index(),
    )]);
    assert!(
        app.lineage_view.layout.node_of(child).is_some(),
        "a favourite stays"
    );
    app.select_species_info(Some(child));
    app.apply_ui_actions(&[UiAction::LineageOption(LineageOption::ScaleSpecies.index())]);
    assert!(!app.lineage_options.unwrap().scale_species);
    assert_eq!(app.species_info, Some(child), "only the layout changed");
}

#[test]
fn the_sliders_change_the_species_span_at_once_and_the_column_scrolls() {
    let (mut app, _, _) = app_with_tree();
    app.lineage_settings_open = true;
    let before = app.lineage_effective_span();
    let (index, row) = crate::dyn_panel::ui_of("speciesGeneticSpan").expect("the row");
    // The slider's track runs 100 px; a press at 60 puts the value 60 % of the way.
    app.dyn_slide(index, (200.0, 300.0), 260.0);
    let after = app.lineage_effective_span();
    assert!(after != before, "{before} -> {after}");
    assert_eq!(
        app.world.settings.independents.species_genetic_span,
        crate::dyn_panel::read_value(&app.world.settings, row)
    );
    // The registry uses the new span for its next assignments.
    let span = app.world.settings.independents.species_genetic_span;
    assert!((app.world.species.current_used_span(&app.world.settings) - after).abs() < 1e-6);
    assert!(span > 0.0);
    // The wheel over the panel scrolls the column 35 a notch; elsewhere it does not.
    let max = crate::lineage_settings::layout(true).max_scroll();
    assert!(max > 30.0);
    let over = Vec2::new(1500.0, 400.0);
    key(
        &mut app,
        FrameInput {
            cursor: over,
            wheel: -1.0,
            ..FrameInput::default()
        },
    );
    assert!(
        (app.lineage_settings_scroll - 35.0_f32.min(max)).abs() < 1e-3,
        "{}",
        app.lineage_settings_scroll
    );
    key(
        &mut app,
        FrameInput {
            cursor: over,
            wheel: -5.0,
            ..FrameInput::default()
        },
    );
    assert!((app.lineage_settings_scroll - max).abs() < 1e-3, "clamped");
    key(
        &mut app,
        FrameInput {
            cursor: over,
            wheel: 9.0,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.lineage_settings_scroll, 0.0);
    // The tree under it did not move.
    let pos = app.lineage_view.pos;
    key(
        &mut app,
        FrameInput {
            cursor: over,
            wheel: 2.0,
            ..FrameInput::default()
        },
    );
    assert_eq!(
        app.lineage_view.pos, pos,
        "the wheel belongs to the panel while it is over it"
    );
}

/// A world with two species of known histories (twelve logs: the root with 6 bibites and 900 energy, its child with
/// 4 and 600), the Lineage panel open and the mesh view showing.
fn app_with_mesh() -> (App, SpeciesId, SpeciesId) {
    let mut app = app_with_species();
    let (genome, brain) = {
        let (_, record) = app.world.bibites.iter().next().expect("a bibite");
        (record.genome.clone(), record.brain.clone())
    };
    let root = app
        .world
        .species
        .add_template_species("Zzroot zzspecies", "", &genome, &brain);
    let child = app
        .world
        .species
        .add_template_species("Zzchild zzspecies", "", &genome, &brain);
    {
        let record = app.world.species.get_mut(child).expect("child");
        record.parent = Some(root);
        record.root = root;
    }
    app.world
        .species
        .get_mut(root)
        .expect("root")
        .children
        .push(child);
    for _ in 0..12 {
        for (id, count, energy) in [(root, 6, 900.0), (child, 4, 600.0)] {
            let record = app.world.species.get_mut(id).expect("species");
            record.stats.count = count;
            record.stats.energy = energy;
        }
        app.world.species.log_stats_with(&[]);
    }
    app.refresh_lineage();
    app.lineage_select_panel(false);
    (app, root, child)
}

/// The actions of the top bar's second button.
fn second_button(frame: &UiFrame) -> Option<UiAction> {
    frame
        .actions
        .iter()
        .find(|(id, _)| *id == HIT_BAR_BUTTON + 1)
        .map(|(_, action)| *action)
}

#[test]
fn the_mesh_and_tree_buttons_switch_the_view_and_the_settings_follow() {
    let (mut app, root, child) = app_with_mesh();
    assert!(app.lineage_view.mesh_mode && app.lineage_view.mesh.built);
    assert!(app.lineage_view.shows(root) && app.lineage_view.shows(child));
    // While the mesh shows, the button asks for the tree; while the tree shows, for the mesh.
    assert_eq!(
        second_button(&frame_of(&app)),
        Some(UiAction::SelectLineagePanel(true))
    );
    // The count in the title follows the view that shows.
    let displayed = app.lineage_view.displayed().len();
    assert!(
        texts(&frame_of(&app)).contains(&format!("({displayed} displayed)")),
        "{:?}",
        texts(&frame_of(&app))
    );
    app.select_species_info(Some(root));
    app.apply_ui_actions(&[UiAction::SelectLineagePanel(true)]);
    assert!(!app.lineage_view.mesh_mode && app.lineage_view.layout.built);
    assert_eq!(
        second_button(&frame_of(&app)),
        Some(UiAction::SelectLineagePanel(false))
    );
    // The species that was selected stays selected through the switch.
    assert_eq!(app.species_info, Some(root));
    app.apply_ui_actions(&[UiAction::SelectLineagePanel(false)]);
    assert!(app.lineage_view.mesh_mode && app.lineage_view.mesh.built);
    assert_eq!(app.species_info, Some(root));
    assert_eq!(
        (app.lineage_view.zoom, app.lineage_view.pos),
        (1.0, [0.0, 0.0])
    );
    // The view keeps its mode when the options change and the graph is made again.
    let before = app.lineage_view.mesh.serial;
    app.lineage_toggle_option(crate::lineage_settings::LineageOption::HideExtinct);
    assert!(app.lineage_view.mesh_mode);
    assert_ne!(app.lineage_view.mesh.serial, before, "made again");
}

#[test]
fn the_settings_panel_has_no_tree_group_while_the_mesh_shows() {
    let Some(ui) = tree_sprites() else {
        return;
    };
    let (mut app, _, _) = app_with_mesh();
    app.lineage_settings_open = true;
    let toggles = |app: &App| {
        let mut frame = UiFrame::new(1.0);
        emit(&mut frame, app, &ui, None, 1920.0, 1080.0);
        let has = |option: crate::lineage_settings::LineageOption| {
            frame
                .actions
                .iter()
                .any(|(_, action)| *action == UiAction::LineageOption(option.index()))
        };
        use crate::lineage_settings::LineageOption::{HideExtinct, ScaleSpecies, ShowFavorites};
        (has(HideExtinct), has(ShowFavorites), has(ScaleSpecies))
    };
    assert_eq!(toggles(&app), (true, true, false), "the mesh view");
    app.apply_ui_actions(&[UiAction::SelectLineagePanel(true)]);
    assert_eq!(toggles(&app), (true, true, true), "the tree view");
}

#[test]
fn the_shape_under_the_pointer_is_pressable_and_tells_its_rung() {
    let (mut app, root, child) = app_with_mesh();
    let (mesh, height) = {
        let mesh = app.lineage_view.mesh.mesh_of(root).expect("root shape");
        // Between the lines of the first and the second point.
        (mesh, mesh.bottom_height() + 80.0)
    };
    let profile = mesh.profile_at(height).expect("inside");
    let x = (profile.left + profile.right) / 2.0;
    let at = app
        .lineage_view
        .to_screen(crate::lineage_tree::SIDE_PADDING + x, height);
    // Nothing is pressable while the pointer is elsewhere (the shapes register no rectangles of their own).
    app.cursor = Vec2::new(5.0, 5.0);
    let idle = frame_of(&app);
    assert!(
        !idle
            .actions
            .iter()
            .any(|(_, action)| matches!(action, UiAction::SelectLineageNode(_)))
    );
    app.cursor = Vec2::new(at[0], at[1]);
    let frame = frame_of(&app);
    let pressed: Vec<UiAction> = frame
        .actions
        .iter()
        .map(|(_, action)| *action)
        .filter(|action| matches!(action, UiAction::SelectLineageNode(_)))
        .collect();
    assert_eq!(pressed, vec![UiAction::SelectLineageNode(root.value())]);
    let tip = frame
        .tips
        .iter()
        .rev()
        .find(|rect| rect.contains(app.cursor) && rect.tip.path.starts_with('@'))
        .expect("the shape's tooltip");
    assert_eq!(tip.tip.title, "Zzroot zzspecies");
    assert_eq!(tip.tip.path, format!("@lineage-mesh/{}", root.value()));
    assert!(
        tip.tip.content.contains("Count: 6") && tip.tip.content.contains("Energy: 900 E"),
        "{:?}",
        tip.tip.content
    );
    // The click selects the species.
    app.apply_ui_actions(&pressed);
    assert_eq!(app.species_info, Some(root));
    // The child's shape is the other one: a point of it presses the child.
    let other = app.lineage_view.mesh.mesh_of(child).expect("child shape");
    let profile = other.profile_at(height).expect("inside");
    let x = (profile.left + profile.right) / 2.0;
    let at = app
        .lineage_view
        .to_screen(crate::lineage_tree::SIDE_PADDING + x, height);
    app.cursor = Vec2::new(at[0], at[1]);
    let frame = frame_of(&app);
    assert!(
        frame
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::SelectLineageNode(child.value()))
    );
}

#[test]
fn each_shape_has_its_own_hit_and_a_panel_over_it_takes_its_tooltip() {
    use crate::tooltip::Target;
    let (mut app, _, _) = app_with_mesh();
    let view = app.lineage_view.clone();
    // A point of some shape under the Settings panel (it hangs from x 1134.5 and y 50 to 790).
    let mut found = None;
    'search: for height in [300.0, 350.0, 400.0] {
        for step in 0..60 {
            let screen = [1140.0 + 10.0 * step as f32, 0.0];
            let y = view.to_screen(0.0, height)[1];
            let at = view.to_content(screen[0], y);
            if let Some(mesh) = view
                .mesh
                .mesh_at(at[0] - crate::lineage_tree::SIDE_PADDING, height)
            {
                found = Some((Vec2::new(screen[0], y), mesh.species));
                break 'search;
            }
        }
    }
    let (cursor, species) = found.expect("a shape under the panel's place");
    app.cursor = cursor;
    // With nothing over it the shape's tooltip shows, and its hit is its own.
    let frame = frame_of(&app);
    let hit = frame
        .actions
        .iter()
        .find(|(_, action)| *action == UiAction::SelectLineageNode(species.value()))
        .map(|(id, _)| *id)
        .expect("the hovered shape is pressable");
    assert_eq!(
        hit,
        crate::lineage_graph::HIT_PART + species.value() % 9_999
    );
    app.update_tooltip(&frame, cursor, false, 0.6);
    match app.tooltip.shown() {
        Some((Target::Control(tip), _)) => assert!(tip.path.starts_with("@lineage-mesh/")),
        other => panic!("{other:?}"),
    }
    // The Settings panel is drawn over it afterwards: the pointer is not on the shape any more.
    app.lineage_settings_open = true;
    let frame = frame_of(&app);
    app.update_tooltip(&frame, cursor, true, 0.6);
    assert!(app.tooltip.shown().is_none(), "{:?}", app.tooltip.shown());
}

#[test]
fn the_mesh_is_drawn_as_pictures_inside_the_viewport() {
    let (mut app, root, _) = app_with_mesh();
    app.select_species_info(Some(root));
    let frame = frame_of(&app);
    let viewport = app.lineage_view.geometry().viewport;
    let pictures: Vec<(Vec2, Vec2)> = frame
        .draws
        .iter()
        .filter_map(|draw| match draw {
            UiDraw::PixelsRegion { pos, size, .. } => Some((*pos, *size)),
            _ => None,
        })
        .collect();
    assert!(!pictures.is_empty(), "the shapes are painted into tiles");
    for (pos, size) in &pictures {
        assert!(
            pos.x >= viewport[0] - 0.5
                && pos.y >= viewport[1] - 0.5
                && pos.x + size.x <= viewport[0] + viewport[2] + 0.5
                && pos.y + size.y <= viewport[1] + viewport[3] + 0.5,
            "{pos:?} {size:?} is outside {viewport:?}"
        );
    }
    // Scrolling does not paint again: the tiles that stay in view are the same pictures.
    let key = |frame: &UiFrame| -> Vec<usize> {
        frame
            .draws
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::PixelsRegion { texture, .. } => {
                    Some(std::sync::Arc::as_ptr(texture) as usize)
                }
                _ => None,
            })
            .collect()
    };
    // Zoomed in the graph is wider than the view, so it scrolls sideways.
    app.lineage_view.zoom_to(crate::lineage_tree::MAX_ZOOM);
    let first = key(&frame_of(&app));
    assert!(!first.is_empty());
    app.lineage_view.scroll(1.0, true);
    let second = key(&frame_of(&app));
    let kept = second.iter().filter(|tile| first.contains(tile)).count();
    assert!(kept > 0, "{first:?} then {second:?}");
}

/// The lineage window stretches with the canvas: `LineageView` is anchored to all four sides, `TopRight` to the bar's right edge, `Middle` to the middle of the bar
/// and the Settings panel to the overlay's top right corner. It was drawn in a 1920 x 1080 corner of the window (grey beside it in a wider window, grey under it in a
/// taller one, the buttons and the title in the middle of the corner), and only that corner answered the wheel and the right button.
#[test]
fn the_lineage_panel_fills_a_window_of_any_shape() {
    let navy: Rgba = [0, 0, 27, 255];
    for (w, h) in [
        (1920.0_f32, 1080.0_f32),
        (2560.0, 1080.0),
        (1920.0, 1200.0),
        (3440.0, 1440.0),
        (1280.0, 800.0),
        (3840.0, 2160.0),
        (1000.0, 1000.0),
    ] {
        let (mut app, _, _) = app_with_tree();
        app.camera.set_screen(Vec2::new(w, h));
        app.sync_lineage_canvas();
        app.lineage_settings_open = true;
        let s = UiFrame::scaler(w, h);
        let canvas = [w / s, h / s];
        let mut frame = UiFrame::new(s);
        emit(&mut frame, &app, &UiAssets::empty(), None, w, h);
        let g = app.lineage_view.geometry();
        let label = format!("window {w} x {h}, canvas {canvas:?}");
        // The view reaches 10 short of the canvas' right and bottom edges, 15 and 50 from the left and the top.
        assert_eq!(g.view, crate::lineage_view::view_in(canvas), "{label}");
        assert!(
            (g.view[0] + g.view[2] - (canvas[0] - 10.0)).abs() < 0.01,
            "{label}"
        );
        assert!(
            (g.view[1] + g.view[3] - (canvas[1] - 10.0)).abs() < 0.01,
            "{label}"
        );
        // The navy viewport is drawn where the geometry says (the bars' room is what it gives up).
        let drawn = frame.draws.iter().find_map(|draw| match draw {
            UiDraw::Rect { pos, size, color } if *color == navy => Some((*pos, *size)),
            _ => None,
        });
        let (pos, size) = drawn.expect("the navy viewport");
        let (vx, vy, vw, vh) = (
            g.viewport[0] * s,
            g.viewport[1] * s,
            g.viewport[2] * s,
            g.viewport[3] * s,
        );
        assert!(
            (pos.x - vx).abs() < 0.01 && (pos.y - vy).abs() < 0.01,
            "{label}: {pos:?}"
        );
        assert!(
            (size.x - vw).abs() < 0.01 && (size.y - vh).abs() < 0.01,
            "{label}: {size:?}"
        );
        // The buttons keep to the bar's right edge (the Exit button's right edge is 5 in from the canvas', its middle 25), the Settings panel to the overlay's (40 in).
        let hit_of = |id: u32| {
            frame
                .hits
                .iter()
                .find(|(hit, _, _)| *hit == id)
                .map(|(_, pos, size)| (*pos, *size))
        };
        let (exit_pos, exit_size) = hit_of(HIT_BAR_BUTTON + 3).expect("the Exit button");
        assert!(
            ((exit_pos.x + exit_size.x) / s - (canvas[0] - 5.0)).abs() < 0.01,
            "{label}: the Exit button"
        );
        assert_eq!(bar_button_in(3, canvas[0])[0] + 20.0, canvas[0] - 25.0);
        let (panel_pos, panel_size) = hit_of(210_000).expect("the Settings panel");
        assert!(
            ((panel_pos.x + panel_size.x) / s - (canvas[0] - 40.0)).abs() < 0.01,
            "{label}"
        );
        assert!((panel_size.x / s - 745.5).abs() < 0.01, "{label}");
        // The title is centred on the canvas: its three runs are laid out about the middle.
        let px = 24.0 * s;
        let runs: Vec<(f32, usize, f32)> = frame
            .draws
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::Text {
                    text,
                    pos,
                    px: size,
                    ..
                } if (*size - px).abs() < 0.01 && pos.y < 50.0 * s => {
                    Some((pos.x, text.chars().count(), *size))
                }
                _ => None,
            })
            .collect();
        assert!(runs.len() >= 3, "{label}: {runs:?}");
        let (left, last) = (runs[0].0, runs[2]);
        let right = last.0 + last.1 as f32 * last.2 * 0.56;
        assert!(
            ((left + right) / 2.0 - canvas[0] / 2.0 * s).abs() < 1.5 * s,
            "{label}: the title is centred: {left} .. {right}"
        );
        // The tree was placed for the viewport: the content never leaves it (clamping changes nothing).
        let pos = app.lineage_view.pos;
        app.lineage_view.clamp();
        assert_eq!(app.lineage_view.pos, pos, "{label}");
        // The far corner of the view answers the right button (a drag pans) and the wheel; the corner of a 1920 x 1080 canvas did only.
        let corner = Vec2::new(
            (g.view[0] + g.view[2] - 40.0) * s,
            (g.view[1] + g.view[3] - 40.0) * s,
        );
        key(
            &mut app,
            FrameInput {
                cursor: corner,
                secondary_down: true,
                ..FrameInput::default()
            },
        );
        assert!(
            matches!(app.lineage_view.drag, crate::lineage_view::Drag::Pan(_)),
            "{label}: {:?}",
            app.lineage_view.drag
        );
        key(
            &mut app,
            FrameInput {
                cursor: corner,
                ..FrameInput::default()
            },
        );
        assert_eq!(
            app.lineage_view.drag,
            crate::lineage_view::Drag::None,
            "{label}"
        );
    }
}

/// The mesh view is made for the viewport again when the window changes shape (`GenerateMesh` for the new `RectTransform`), and the tree view keeps its zoom.
#[test]
fn a_resized_window_places_the_tree_and_the_mesh_again() {
    let (mut app, _, _) = app_with_tree();
    let zoom = app.lineage_view.zoom;
    app.camera.set_screen(Vec2::new(2560.0, 1080.0));
    app.sync_lineage_canvas();
    let wide = app.lineage_view.geometry();
    assert!(wide.view[2] > 2000.0, "{:?}", wide.view);
    assert!(app.lineage_view.zoom >= app.lineage_view.min_zoom() - 1e-4);
    assert!(
        app.lineage_view.zoom >= zoom - 1e-4
            || app.lineage_view.zoom <= app.lineage_view.min_zoom() + 1e-4
    );
    app.lineage_select_panel(false);
    if app.lineage_view.mesh.built {
        let g = app.lineage_view.geometry();
        assert!(
            (app.lineage_view.mesh.size[0] - g.viewport[2]).abs() < 0.5,
            "{:?} vs {:?}",
            app.lineage_view.mesh.size,
            g.viewport
        );
        app.camera.set_screen(Vec2::new(1920.0, 1200.0));
        app.sync_lineage_canvas();
        let g = app.lineage_view.geometry();
        assert!((g.view[3] - 1140.0).abs() < 0.01, "{:?}", g.view);
        assert!(
            (app.lineage_view.mesh.size[0] - g.viewport[2]).abs() < 0.5,
            "{:?} vs {:?}",
            app.lineage_view.mesh.size,
            g.viewport
        );
    }
}
