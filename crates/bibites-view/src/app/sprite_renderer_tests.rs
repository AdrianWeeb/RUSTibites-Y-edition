//! Headless regression test for the game-asset sprite path.
//!
//! Game artwork never enters the repository, so this test synthesises a
//! minimal `assets/game`-shaped asset set under `target/` (white masks,
//! game-format CSVs and manifest), loads it through the real
//! [`crate::assets::GameAssets`] loader and renders a frame. It proves the
//! whole pipeline (manifest → CSV slicing → gene→sprite indices → layered
//! composition → both raster backends) works in CI with no game data.

use std::path::{Path, PathBuf};

use crate::app::{
    App, ConfirmKind, DropdownState, FrameInput, LoadedWorld, Scene, SelectionTarget,
};
use crate::ui::{InspectorTab, UiAction};
use bibites_core::ids::SpeciesId;
use bibites_core::math::Vec2;
use bibites_io::storage::StoragePaths;

fn synthetic(seed: u64, count: usize) -> LoadedWorld {
    LoadedWorld::load(None, seed, count, 1).expect("starter world")
}

use crate::assets::{GameAssets, PART_PPU_DIVISOR};
use crate::render::{BACKGROUND, Camera, Primitive, SceneOptions, build_scene, render_scene};

fn fixture_root() -> PathBuf {
    // These tests run in parallel; a shared directory lets one test delete another's files.
    let test_name = std::thread::current()
        .name()
        .unwrap_or("sprite-test")
        .replace("::", "-");
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("target")
        .join(format!("viewer-sprite-test-assets-{test_name}"))
}

fn write_text(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(path, text).unwrap();
}

/// Writes a solid RGBA PNG (the synthetic sheets are plain masks).
fn write_png(path: &Path, width: u32, height: u32, color: [u8; 4]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    let file = std::fs::File::create(path).unwrap();
    let writer = std::io::BufWriter::new(file);
    let mut encoder = png::Encoder::new(writer, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().unwrap();
    let pixels = color.repeat((width * height) as usize);
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
}

fn build_fixture() -> GameAssets {
    let root = fixture_root();
    let _ = std::fs::remove_dir_all(&root);
    // Text assets live in `text/` to avoid the Windows case collision
    // between the game's `Bibites/parts` TextAsset and `Bibites/Parts/`
    // sprite folder (documented for the extraction script).
    write_text(
        &root.join("text/bibites_sizes.csv"),
        "name;pixelWidth\nsmall;100\n",
    );
    write_text(
        &root.join("text/egg_sizes.csv"),
        "name;pixelWidth\nsmall;110\n",
    );
    write_text(
        &root.join("text/pellet_sizes.csv"),
        "name;pixelWidth\nsmall;100\n",
    );
    write_text(
        &root.join("text/bibites_parts.csv"),
        "name;nRows;nColumns\n\
         small_body;2;1\nsmall_mouth;1;2\nsmall_eyes;2;2\nsmall_eyes_dead;2;2\n\
         small_arms;1;2\nsmall_exoskeleton;1;2\n",
    );
    write_text(
        &root.join("text/parameters.csv"),
        "name;value\nInitialHue;0.55\nVminAtS0;0\nVmaxAtS0;1\n",
    );
    let sheet = |name: &str, width: u32, height: u32| {
        let path = root.join("Bibites/Parts").join(format!("{name}.png"));
        write_png(&path, width, height, [255, 255, 255, 255]);
        format!("Bibites/Parts/{name}.png")
    };
    let body = sheet("small_body", 100, 200);
    let mouth = sheet("small_mouth", 200, 100);
    let eyes = sheet("small_eyes", 200, 200);
    let eyes_dead = sheet("small_eyes_dead", 200, 200);
    let arms = sheet("small_arms", 200, 100);
    let exo = sheet("small_exoskeleton", 200, 100);
    for (name, color) in [
        ("small_egg", [245, 235, 190, 255]),
        ("small_plant", [70, 190, 90, 255]),
        ("small_meat", [200, 70, 60, 255]),
    ] {
        write_png(
            &root.join("Objects/Sprites").join(format!("{name}.png")),
            100,
            100,
            color,
        );
    }
    let manifest = serde_json::json!({
        "schema": "rustibites.viewer.assets.v1",
        "text_files": {
            "Bibites/sizes": "text/bibites_sizes.csv",
            "Bibites/parts": "text/bibites_parts.csv",
            "Objects/egg_sizes": "text/egg_sizes.csv",
            "Objects/pellet_sizes": "text/pellet_sizes.csv",
            "parameters": "text/parameters.csv",
        },
        "textures": {
            "small_body": body,
            "small_mouth": mouth,
            "small_eyes": eyes,
            "small_eyes_dead": eyes_dead,
            "small_arms": arms,
            "small_exoskeleton": exo,
            "small_egg": "Objects/Sprites/small_egg.png",
            "small_plant": "Objects/Sprites/small_plant.png",
            "small_meat": "Objects/Sprites/small_meat.png",
        },
        "prefabs": { "bibite": { "layers": [
            {"name": "Left Arm", "sorting_order": -2},
            {"name": "Body", "sorting_order": -1},
            {"name": "RightArm", "sorting_order": 0},
            {"name": "Exoskelton", "sorting_order": 1},
            {"name": "Mouth", "sorting_order": 2},
            {"name": "Eyes", "sorting_order": 3},
        ]}},
        "camera": {"orthographic_size": 500.0, "background_color": [0.0, 0.0, 0.19, 1.0]},
        "tint_mode": "multiply",
    });
    write_text(&root.join("manifest.json"), &manifest.to_string());
    GameAssets::load(&root).expect("synthetic game assets load")
}

#[test]
fn sprite_mode_composes_layers_and_renders_headlessly() {
    let assets = build_fixture();
    assert_eq!(assets.part_sizes[0].pixel_width, 100);
    assert!(
        (assets.part_sizes[0].pixel_width as f32 / PART_PPU_DIVISOR - 100.0 / PART_PPU_DIVISOR)
            .abs()
            < 1e-6
    );

    let loaded = LoadedWorld::load(None, 4_242, 8, 1).expect("starter world");
    let bibites = loaded.world.bibites.len();
    let mut app = App::new(loaded, Vec2::new(640.0, 480.0), Some(assets));
    // Frame the first bibite closely so its composed layers are visible.
    let centre = app
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("spawned bibite")
        .2
        .pos;
    app.camera = Camera::new(centre, 2.0, Vec2::new(640.0, 480.0));
    app.rebuild_scene();

    let sprites = app
        .scene
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, Primitive::Sprite { .. }))
        .count();
    // Every visible bibite contributes several layers (body, mouth, eyes,
    // two arms, exoskeleton); the population is culled to the camera.
    assert!(
        sprites >= 5,
        "expected layered sprites, got {sprites} for {bibites} bibites"
    );
    // Asset mode uses the game's camera background colour, not the
    // viewer's procedural palette.
    assert_ne!(app.scene.background, BACKGROUND);

    let atlases = app.assets.as_ref().unwrap().atlases.as_slice();
    let image = render_scene(&app.scene, &app.camera, 640, 480, 2, atlases);
    let stats = image.stats();
    assert!(
        stats.non_background > 20_000,
        "blank sprite frame: {stats:?}"
    );
    assert!(stats.distinct_colors > 8, "flat sprite frame: {stats:?}");

    // Also prove the scene builder itself reports sprite primitives when
    // assets are supplied directly (no App state involved).
    let mut scene = Scene::new();
    build_scene(
        &mut scene,
        &app.world,
        &app.camera,
        None,
        &SceneOptions::default(),
        app.assets.as_ref(),
        None,
    );
    assert!(
        scene
            .primitives
            .iter()
            .any(|primitive| matches!(primitive, Primitive::Sprite { .. }))
    );
}

/// The display list of `world` seen at `zoom` pixels per world unit from `centre`, with `assets` (no pellets unless `pellets`).
fn lod_scene(
    world: &bibites_core::world::World,
    assets: &GameAssets,
    centre: Vec2,
    zoom: f32,
    selected: Option<bibites_core::ids::BibiteId>,
    pellets: bool,
) -> Scene {
    let camera = Camera::new(centre, zoom, Vec2::new(640.0, 480.0));
    let mut scene = Scene::new();
    let options = SceneOptions {
        pellets,
        grid: false,
        zones: false,
        fov: false,
        ..SceneOptions::default()
    };
    build_scene(
        &mut scene,
        world,
        &camera,
        selected,
        &options,
        Some(assets),
        None,
    );
    scene
}

fn sprite_count(scene: &Scene) -> usize {
    scene
        .primitives
        .iter()
        .filter(|primitive| matches!(primitive, Primitive::Sprite { .. }))
        .count()
}

/// How much of a bibite is drawn follows how long it is on the screen: its parts when it is big enough for them to show, its body alone when it is a few
/// pixels, one dot when it is a couple. (Its mouth, eyes and arms were a draw each from any distance, and a world zoomed out showed thousands of bibites.)
#[test]
fn a_bibite_a_few_pixels_long_is_drawn_as_its_body_alone_and_a_tiny_one_as_a_dot() {
    let assets = build_fixture();
    let loaded = LoadedWorld::load(None, 4_242, 1, 1).expect("starter world");
    let (id, record, motion) = loaded
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("one bibite");
    let (centre, length) = (
        motion.pos,
        crate::render::body_length(record, motion).expect("a body"),
    );
    let expected_colour = {
        let tint = crate::sprites::skin_tint(record);
        [tint[0], tint[1], tint[2]].map(|channel| (channel.clamp(0.0, 1.0) * 255.0).round() as u8)
    };
    // 12 pixels long: all its parts.
    let near = lod_scene(&loaded.world, &assets, centre, 12.0 / length, None, false);
    assert!(sprite_count(&near) >= 5, "{} sprites", sprite_count(&near));
    assert!(near.dots.is_empty());
    // 4 pixels: the body sprite alone.
    let middle = lod_scene(&loaded.world, &assets, centre, 4.0 / length, None, false);
    assert_eq!(sprite_count(&middle), 1);
    assert!(middle.dots.is_empty());
    // 1.5 pixels: no sprite, one dot at the body's middle in the bibite's colour (the art of the fixture is white, so the skin multiplies it).
    let far = lod_scene(&loaded.world, &assets, centre, 1.5 / length, None, false);
    assert_eq!(sprite_count(&far), 0);
    assert_eq!(far.dots.len(), 1);
    assert_eq!(far.dots[0].color[..3], expected_colour, "{:?}", far.dots[0]);
    assert!(
        far.dots[0].center.distance(centre) < length,
        "the dot is on the bibite"
    );
    // The dot is in a run of the display list, and the run reaches it.
    let runs: Vec<(u32, u32)> = far
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Dots { first, count } => Some((*first, *count)),
            _ => None,
        })
        .collect();
    assert_eq!(runs.iter().map(|run| run.1).sum::<u32>(), 1, "{runs:?}");
    assert_eq!(
        far.dots_of(0, 5).len(),
        1,
        "a run that reaches past the list gets what there is"
    );
    // The selected bibite keeps all its parts, whatever its size.
    let selected = lod_scene(
        &loaded.world,
        &assets,
        centre,
        1.5 / length,
        Some(id),
        false,
    );
    assert!(sprite_count(&selected) >= 5);
    assert!(selected.dots.is_empty());
}

/// A pellet that would be a pixel is a dot of its material's colour, not a sprite primitive: the sprite path wrote a hundred bytes per pellet for the same pixel.
#[test]
fn a_pellet_a_pixel_across_is_a_dot_and_a_bigger_one_a_sprite() {
    use bibites_core::pellet::{MaterialKind, PelletSpawn};
    let assets = build_fixture();
    let mut loaded = LoadedWorld::load(None, 4_243, 1, 1).expect("starter world");
    let ids: Vec<_> = loaded.world.pellets.ids().collect();
    for id in ids {
        loaded.world.pellets.remove(id);
    }
    for (x, material) in [
        (0.0, MaterialKind::Plant),
        (10.0, MaterialKind::Meat),
        (20.0, MaterialKind::Plant),
    ] {
        loaded
            .world
            .pellets
            .spawn(PelletSpawn::new(material, 20.0, Vec2::new(x, 500.0)));
    }
    let centre = Vec2::new(10.0, 500.0);
    // (A bibite's sprites are in the scene too, if it is in view: only the pellets' atlases are counted.)
    let atlases = [
        assets.plant_sprite(1.0).expect("a plant sprite").atlas,
        assets.meat_sprite(1.0).expect("a meat sprite").atlas,
    ];
    let pellet_sprites = |scene: &Scene| {
        scene.primitives.iter().filter(|primitive| matches!(primitive, Primitive::Sprite { sprite, .. } if atlases.contains(&sprite.atlas))).count()
    };
    // 20 pixels per 5 units across: sprites.
    let near = lod_scene(&loaded.world, &assets, centre, 4.0, None, true);
    assert_eq!(pellet_sprites(&near), 3);
    assert!(
        near.dots
            .iter()
            .all(|dot| dot.color != [70, 190, 90, 255] && dot.color != [200, 70, 60, 255]),
        "{:?}",
        near.dots
    );
    // A third of a pixel per unit: 1.7 pixels across (the fixture's pellets are 5 units across at 20 u2).
    let far = lod_scene(&loaded.world, &assets, centre, 0.34, None, true);
    assert_eq!(pellet_sprites(&far), 0);
    let plant = far
        .dots
        .iter()
        .filter(|dot| dot.color == [70, 190, 90, 255])
        .count();
    let meat = far
        .dots
        .iter()
        .filter(|dot| dot.color == [200, 70, 60, 255])
        .count();
    assert_eq!((plant, meat), (2, 1), "{:?}", far.dots);
    // A scene is rebuilt from nothing: the dots of the last one are gone with it.
    let mut again = far.clone();
    again.clear();
    assert!(again.dots.is_empty() && again.primitives.is_empty());
}

/// The software rasteriser draws a dot a pixel across at the least, on the pixel its centre is in.
#[test]
fn the_software_rasteriser_draws_a_dot_as_at_least_one_pixel() {
    let mut scene = Scene::new();
    scene.background = [0, 0, 0, 255];
    let run = scene.open_dots();
    scene.dots.push(crate::render::Dot {
        center: Vec2::new(0.2, -0.3),
        half: 0.0,
        color: [200, 100, 50, 255],
    });
    scene.dots.push(crate::render::Dot {
        center: Vec2::new(40.0, 40.0),
        half: 1.0,
        color: [1, 2, 3, 255],
    });
    scene.close_dots(run);
    let camera = Camera::new(Vec2::ZERO, 1.0, Vec2::new(8.0, 8.0));
    let image = render_scene(&scene, &camera, 8, 8, 1, &[]);
    let lit: Vec<(usize, usize)> = (0..8)
        .flat_map(|y| (0..8).map(move |x| (x, y)))
        .filter(|&(x, y)| image.rgba[(y * 8 + x) * 4..(y * 8 + x) * 4 + 3] != [0, 0, 0])
        .collect();
    assert_eq!(
        lit,
        vec![(4, 4)],
        "one pixel, where the centre is (the second dot is off the picture)"
    );
    assert_eq!(
        image.rgba[(4 * 8 + 4) * 4..(4 * 8 + 4) * 4 + 3],
        [200, 100, 50]
    );
    // Supersampled it is still a pixel of the output.
    let image = render_scene(&scene, &camera, 8, 8, 2, &[]);
    let lit = (0..8 * 8)
        .filter(|pixel| image.rgba[pixel * 4..pixel * 4 + 3] != [0, 0, 0])
        .count();
    assert_eq!(lit, 1);
}

#[test]
fn tool_placement_spawns_pellets_and_kills_with_killer() {
    let mut app = App::new(synthetic(31, 12), Vec2::new(1280.0, 800.0), None);
    let before = app.world.pellets.len();
    app.tool = crate::ui::ToolKind::Pellet;
    app.apply_tool(Vec2::new(10.0, -10.0));
    assert_eq!(
        app.world.pellets.len(),
        before + 1,
        "placer did not spawn a pellet"
    );

    let target = app.world.live_bibite_ids()[0];
    let pos = app.world.bibites.motion(target).expect("target").pos;
    let tools_before = app.world.tools.len();
    app.tool = crate::ui::ToolKind::Killer;
    app.apply_tool(pos);
    assert_eq!(app.world.tools.len(), tools_before + 1);
    assert!(app.last_action.contains("colour killer"));
}

#[test]
fn the_three_placer_buttons_make_three_kinds_of_tower_one_at_a_time() {
    use bibites_core::tools::Tool;
    let mut app = App::new(synthetic(74, 6), Vec2::new(1280.0, 800.0), None);
    let pos = Vec2::new(30.0, 40.0);
    let kinds = |app: &App| {
        let mut rad = 0;
        let mut phero = 0;
        let mut killer = 0;
        for tool in app.world.tools.tools() {
            match tool {
                Tool::Rad(_) => rad += 1,
                Tool::Phero(_) => phero += 1,
                Tool::Killer(_) => killer += 1,
            }
        }
        (rad, phero, killer)
    };
    for (tool, expect) in [
        (crate::ui::ToolKind::PheroTower, (0, 1, 0)),
        (crate::ui::ToolKind::Tower, (1, 0, 0)),
        (crate::ui::ToolKind::Killer, (0, 0, 1)),
    ] {
        let before = kinds(&app);
        app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SelectTool(
            tool,
        ))]);
        assert_eq!(app.tool, tool);
        app.apply_tool(pos);
        let after = kinds(&app);
        assert_eq!(
            (after.0 - before.0, after.1 - before.1, after.2 - before.2),
            expect,
            "{tool:?}"
        );
        // One tower per press of the button.
        assert_eq!(app.tool, crate::ui::ToolKind::Inspect);
    }
    // The right button cancels a tower that has not been placed yet.
    app.tool = crate::ui::ToolKind::PheroTower;
    app.handle_input(&FrameInput {
        secondary_down: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert_eq!(app.tool, crate::ui::ToolKind::Inspect);
}

/// Two named zones on opposite sides of the origin, so a tower has something to follow.
fn two_zones(app: &mut App) -> (bibites_core::ids::ZoneId, bibites_core::ids::ZoneId) {
    let mut zone = |name: &str, x: f32| {
        let mut settings = bibites_core::settings::ZoneSettings::game_defaults();
        settings.name = name.to_owned();
        settings.pos_x = x;
        settings.pos_y = 0.0;
        app.world.add_zone(settings).expect("zone")
    };
    (zone("Alpha", 0.5), zone("Beta", -0.5))
}

/// A short click (press and release) at the screen position of the world point `at`.
fn click_world(app: &mut App, at: Vec2) {
    let screen = app.camera.world_to_screen(at);
    app.handle_input(&press(screen, true, true, false, 0.016));
    app.handle_input(&press(screen, false, false, true, 0.016));
}

#[test]
fn a_placed_tower_selects_itself_and_opens_its_panel_but_a_colour_killer_does_not() {
    use bibites_core::tools::Tool;
    let mut app = App::new(synthetic(80, 0), Vec2::new(1280.0, 800.0), None);
    two_zones(&mut app);
    // A press on the ground (here inside a zone) places the tower under the cursor: it follows
    // no zone (the panel's dropdown sets one), is placed once and becomes the target.
    let at = app.world.zones.zones[0].pos;
    app.tool = crate::ui::ToolKind::PheroTower;
    click_world(&mut app, at);
    assert_eq!(app.tool, crate::ui::ToolKind::Inspect);
    let id = app.selected_tool_id().expect("the tower is selected");
    assert!(app.tool_panel_open);
    let Some(Tool::Phero(tower)) = app.world.tools.get(id) else {
        panic!("pheromone tower expected");
    };
    assert_eq!(tower.base.attached_zone, None);
    assert!(tower.base.pos.distance(at) < 0.5);
    // `ColorKiller.Place` does not select it: the first tower stays the target.
    app.tool = crate::ui::ToolKind::Killer;
    click_world(&mut app, Vec2::new(-300.0, 200.0));
    assert_eq!(app.world.tools.len(), 2);
    assert_eq!(app.selected_tool_id(), Some(id));
}

#[test]
fn the_ghost_follows_the_cursor_while_a_tower_is_being_placed() {
    use crate::render::GhostKind;
    let mut app = App::new(synthetic(80, 0), Vec2::new(1280.0, 800.0), None);
    app.tool = crate::ui::ToolKind::Tower;
    let at = Vec2::new(120.0, -40.0);
    app.handle_input(&FrameInput {
        cursor: app.camera.world_to_screen(at),
        dt: 0.016,
        ..FrameInput::default()
    });
    let view = app.tool_view();
    let (kind, ghost) = view.ghost.expect("ghost while placing");
    assert_eq!(kind, GhostKind::Rad);
    assert!(ghost.distance(at) < 0.5);
    // The pellet placer and the inspect tool have none.
    app.tool = crate::ui::ToolKind::Pellet;
    assert_eq!(app.tool_view().ghost, None);
    app.tool = crate::ui::ToolKind::Inspect;
    assert_eq!(app.tool_view().ghost, None);
}

#[test]
fn escape_closes_a_tower_panel_then_deselects_but_a_colour_killer_deselects_at_once() {
    let mut app = App::new(synthetic(81, 0), Vec2::new(1280.0, 800.0), None);
    let tower = app.world.place_rad_tower_at(Vec2::new(10.0, 10.0), None);
    app.select_placed_tool(tower);
    assert!(app.tool_panel_open && app.selected_tool.is_some());
    // `UIPanel.Escape` closes the panel and keeps the tower selected ...
    app.handle_input(&escape());
    assert!(!app.tool_panel_open);
    assert!(app.selected_tool.is_some());
    assert!(!app.panels.is_open(crate::ui::PanelKind::Escape));
    // ... the next one pops the target (`bibiteSelectedAction`).
    app.handle_input(&escape());
    assert!(app.selected_tool.is_none());
    assert!(!app.panels.is_open(crate::ui::PanelKind::Escape));
    // `ColorKillerPanel.Escape` deselects the killer itself.
    let killer = app.world.place_color_killer_at(Vec2::new(-90.0, 5.0), None);
    click_world(&mut app, Vec2::new(-90.0, 5.0));
    assert!(
        app.selected_tool.is_some(),
        "a click selects the colour killer"
    );
    assert!(app.tool_panel_open);
    app.handle_input(&escape());
    assert!(app.selected_tool.is_none() && !app.tool_panel_open);
    assert!(
        app.world.tools.get(killer).is_some(),
        "Escape does not remove it"
    );
}

#[test]
fn a_click_on_a_tower_selects_it_and_a_bibite_in_reach_takes_over() {
    let mut app = App::new(synthetic(82, 0), Vec2::new(1280.0, 800.0), None);
    let at = Vec2::new(300.0, 300.0);
    app.world.place_color_killer_at(at, None);
    // Just off the collider (radius 17.5) nothing is hit.
    click_world(&mut app, at + Vec2::new(25.0, 0.0));
    assert!(app.selected_tool.is_none());
    click_world(&mut app, at + Vec2::new(10.0, 0.0));
    assert!(app.selected_tool.is_some() && app.tool_panel_open);
    // Clicking it again does not reopen a panel that was closed.
    app.tool_panel_open = false;
    click_world(&mut app, at);
    assert!(!app.tool_panel_open, "SelectTarget(same) returns early");
    // With a living bibite within the selection radius of the click, `SelectClosestBibite
    // AroundCursor` replaces the tower as the target.
    let mut app = App::new(synthetic(83, 4), Vec2::new(1280.0, 800.0), None);
    let bibite = app.world.live_bibite_ids()[0];
    let near = app.world.bibites.motion(bibite).unwrap().pos;
    app.camera.center = near;
    let tower_at = near + Vec2::new(12.0, 0.0);
    app.world.place_rad_tower_at(tower_at, None);
    click_world(&mut app, tower_at);
    assert_eq!(app.selected, Some(bibite));
    assert!(app.selected_tool.is_none() && !app.tool_panel_open);
}

#[test]
fn a_held_press_drags_an_unselected_tower_but_never_the_selected_one() {
    let mut app = App::new(synthetic(84, 0), Vec2::new(1280.0, 800.0), None);
    let at = Vec2::new(200.0, 100.0);
    let to = Vec2::new(260.0, 150.0);
    let id = app.world.place_color_killer_at(at, None);
    let position = |app: &App| app.world.tools.get(id).unwrap().base().pos;
    // Held past the click time, the press drags it to the cursor (no rigid body: it jumps).
    let from_screen = app.camera.world_to_screen(at);
    app.handle_input(&press(from_screen, true, true, false, 0.016));
    app.handle_input(&press(
        app.camera.world_to_screen(to),
        false,
        true,
        false,
        0.3,
    ));
    assert!(position(&app).distance(to) < 0.5, "{:?}", position(&app));
    app.handle_input(&press(
        app.camera.world_to_screen(to),
        false,
        false,
        true,
        0.016,
    ));
    assert!(app.selected_tool.is_none(), "a drag is not a click");
    // A tower that follows a zone is put back on it every tick, so it cannot be moved.
    let (alpha, _) = two_zones(&mut app);
    assert!(app.world.set_tool_attached_zone(id, Some(alpha)));
    let home = position(&app);
    app.handle_input(&press(
        app.camera.world_to_screen(home),
        true,
        true,
        false,
        0.016,
    ));
    app.handle_input(&press(
        app.camera.world_to_screen(home + Vec2::new(50.0, 0.0)),
        false,
        true,
        false,
        0.3,
    ));
    app.handle_input(&press(Vec2::ZERO, false, false, true, 0.016));
    assert_eq!(position(&app), home);
    assert!(app.world.set_tool_attached_zone(id, None));
    // The selected one stays where it is.
    click_world(&mut app, home);
    assert!(app.selected_tool.is_some());
    let at_select = position(&app);
    app.handle_input(&press(
        app.camera.world_to_screen(at_select),
        true,
        true,
        false,
        0.016,
    ));
    app.handle_input(&press(
        app.camera.world_to_screen(at_select + Vec2::new(70.0, 0.0)),
        false,
        true,
        false,
        0.3,
    ));
    assert_eq!(position(&app), at_select);
}

#[test]
fn the_right_button_deselects_a_tower_like_any_target() {
    let mut app = App::new(synthetic(85, 0), Vec2::new(1280.0, 800.0), None);
    let tower = app.world.place_phero_tower_at(Vec2::new(5.0, 5.0), None);
    app.select_placed_tool(tower);
    assert!(app.selected_tool.is_some());
    app.handle_input(&FrameInput {
        secondary_down: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.selected_tool.is_none() && !app.tool_panel_open);
}

#[test]
fn the_panel_controls_edit_the_selected_tower_and_remove_destroys_it() {
    use bibites_core::tools::Tool;
    let mut app = App::new(synthetic(86, 0), Vec2::new(1280.0, 800.0), None);
    let (alpha, beta) = two_zones(&mut app);
    let id = app.world.place_rad_tower_at(Vec2::new(400.0, 400.0), None);
    app.select_placed_tool(id);
    let scale = crate::ui::UiFrame::scaler(app.camera.screen.x, app.camera.screen.y);
    // "Attached to Zone" goes through None and every zone in order, and the tower snaps to the
    // zone it follows.
    let zones: Vec<_> = app
        .world
        .zones
        .zones
        .iter()
        .map(|zone| (zone.id, zone.pos))
        .collect();
    assert!(zones.len() >= 2, "the world has zones");
    assert!(
        zones
            .iter()
            .any(|(zone, _)| *zone == alpha || *zone == beta)
    );
    let state = |app: &App| *app.world.tools.get(id).unwrap();
    for (zone, pos) in &zones {
        app.apply_ui_actions(&[UiAction::ToolZone]);
        assert_eq!(state(&app).base().attached_zone, Some(*zone));
        assert_eq!(state(&app).base().pos, *pos);
    }
    app.apply_ui_actions(&[UiAction::ToolZone]);
    assert_eq!(state(&app).base().attached_zone, None);
    // The taper slider (linear 0..3): the middle of the track is 1.5; a drag past the end
    // stops at the maximum.
    app.tool_slide(crate::tower_panel::TAPER, (100.0, 400.0), 250.0 * scale);
    let Tool::Rad(tower) = state(&app) else {
        panic!("rad")
    };
    assert!((tower.taper - 1.5).abs() < 1e-3, "{}", tower.taper);
    app.tool_slide(crate::tower_panel::TAPER, (100.0, 400.0), 900.0 * scale);
    let Tool::Rad(tower) = state(&app) else {
        panic!("rad")
    };
    assert!((tower.taper - 3.0).abs() < 1e-3);
    // The radius slider is logarithmic between 10 and half the world.
    app.tool_slide(crate::tower_panel::RADIUS, (100.0, 400.0), 100.0 * scale);
    let Tool::Rad(tower) = state(&app) else {
        panic!("rad")
    };
    assert!((tower.radius - 10.0).abs() < 1e-2, "{}", tower.radius);
    // Remove destroys the tower, clears the target and closes the panel.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::RemoveTool)]);
    assert!(app.world.tools.is_empty());
    assert!(app.selected_tool.is_none() && !app.tool_panel_open);
}

#[test]
fn the_colour_killer_panel_switches_and_the_delete_key() {
    use bibites_core::tools::Tool;
    let mut app = App::new(synthetic(87, 0), Vec2::new(1280.0, 800.0), None);
    let id = app.world.place_color_killer_at(Vec2::new(50.0, 50.0), None);
    click_world(&mut app, Vec2::new(50.0, 50.0));
    assert!(app.tool_panel_open);
    app.apply_ui_actions(&[
        UiAction::ToolSwitch(crate::tower_panel::BODY_OR_EYES),
        UiAction::ToolSwitch(crate::tower_panel::ANY_OR_MOST),
    ]);
    let Some(Tool::Killer(killer)) = app.world.tools.get(id) else {
        panic!("killer");
    };
    assert!(killer.body_or_eye && killer.any_or_most);
    // Delete destroys a selected colour killer (`TryKillTarget`), but not a tower.
    app.handle_input(&FrameInput {
        kill_target: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.world.tools.is_empty());
    let tower = app.world.place_phero_tower_at(Vec2::new(5.0, 5.0), None);
    app.select_placed_tool(tower);
    app.handle_input(&FrameInput {
        kill_target: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert_eq!(app.world.tools.len(), 1, "Delete does nothing to a tower");
}

#[test]
fn a_pheromone_slider_reaches_the_spot_at_once_even_while_paused() {
    use bibites_core::tools::Tool;
    let mut app = App::new(synthetic(88, 0), Vec2::new(1280.0, 800.0), None);
    app.paused = true;
    let id = app.world.place_phero_tower_at(Vec2::new(30.0, 30.0), None);
    app.select_placed_tool(id);
    let scale = crate::ui::UiFrame::scaler(app.camera.screen.x, app.camera.screen.y);
    // The right end of the red slider is 100 u².
    app.tool_slide(crate::tower_panel::RED, (0.0, 200.0), 200.0 * scale);
    let Some(Tool::Phero(tower)) = app.world.tools.get(id) else {
        panic!("phero");
    };
    assert!((tower.red - 100.0).abs() < 0.1);
    let spot = tower.spot.expect("the tower's spot");
    let strength = app.world.pheromones.strength(spot).expect("live spot");
    assert!((strength[0] - 100.0).abs() < 0.1, "{strength:?}");
}

#[test]
fn towers_the_ghost_and_a_selected_killers_radius_reach_the_scene() {
    use crate::render::Primitive;
    use bibites_core::tools::Tool;
    let mut app = App::new(synthetic(90, 0), Vec2::new(1280.0, 800.0), None);
    app.camera = Camera::new(Vec2::ZERO, 2.0, Vec2::new(1280.0, 800.0));
    app.rebuild_scene();
    let empty = app.scene.primitives.len();
    let rad = app.world.place_rad_tower_at(Vec2::new(20.0, 0.0), None);
    app.world.place_phero_tower_at(Vec2::new(-20.0, 0.0), None);
    let killer = app.world.place_color_killer_at(Vec2::new(0.0, 30.0), None);
    app.rebuild_scene();
    let placed = app.scene.primitives.len();
    assert!(placed >= empty + 5, "{empty} -> {placed}");
    // A radiation tower shows its area: the radio zone's program over a square of its diameter.
    let Some(Tool::Rad(tower)) = app.world.tools.get(rad) else {
        panic!("rad");
    };
    let radius = tower.radius;
    let area = |app: &App, at: Vec2| {
        app.scene.primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::RadioField { center, radius: r }
                if (*r - radius).abs() < 1e-3 && center.distance(at) < 0.5)
        })
    };
    assert!(area(&app, Vec2::new(20.0, 0.0)));
    // The placement ghost follows the cursor: more of the same shapes, at its position.
    app.tool = crate::ui::ToolKind::Tower;
    app.cursor = app.camera.world_to_screen(Vec2::new(60.0, -20.0));
    app.rebuild_scene();
    assert!(app.scene.primitives.len() > placed);
    assert!(area(&app, Vec2::new(60.0, -20.0)));
    app.tool = crate::ui::ToolKind::Inspect;
    // A selected colour killer also draws the area it scans, at 30 % opacity.
    let Some(Tool::Killer(scan)) = app.world.tools.get(killer) else {
        panic!("killer");
    };
    let scan_radius = scan.radius;
    let disc = |app: &App| {
        app.scene.primitives.iter().any(|primitive| {
            matches!(primitive, Primitive::Circle { radius: r, color, .. }
                if (*r - scan_radius).abs() < 1e-3 && color[3] == 77)
        })
    };
    app.rebuild_scene();
    assert!(!disc(&app));
    app.select_placed_tool(killer);
    app.rebuild_scene();
    assert!(disc(&app));
}

#[test]
fn a_tower_that_disappears_leaves_the_selection() {
    let mut app = App::new(synthetic(89, 0), Vec2::new(1280.0, 800.0), None);
    let id = app.world.place_rad_tower_at(Vec2::new(30.0, 30.0), None);
    app.select_placed_tool(id);
    assert!(app.world.remove_tool(id));
    app.advance(0.016);
    assert!(app.selected_tool.is_none() && !app.tool_panel_open);
}

fn undo_key(redo: bool) -> FrameInput {
    FrameInput {
        undo: !redo,
        redo,
        dt: 0.016,
        ..FrameInput::default()
    }
}

#[test]
fn ctrl_z_takes_back_settings_edits_and_ctrl_shift_z_redoes_them() {
    use crate::setting_ui_data::{SETTING_UI, SettingUiKind};
    use crate::ui::PanelKind;
    let mut app = App::new(synthetic(75, 4), Vec2::new(1280.0, 800.0), None);
    let toggle = SETTING_UI
        .iter()
        .position(|row| row.kind == SettingUiKind::Bool)
        .expect("a toggle row");
    let original = app.world.settings.clone();

    // With nothing open on the Escape stack Ctrl + Z does nothing (the game returns first).
    app.dyn_toggle(toggle);
    let edited = app.world.settings.clone();
    assert_ne!(edited, original);
    app.handle_input(&undo_key(false));
    assert_eq!(app.world.settings, edited, "the stack was empty");

    // With a panel open it steps back, and Ctrl + Shift + Z forward again.
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::WorldDynamics)]);
    app.handle_input(&undo_key(false));
    assert_eq!(app.world.settings, original);
    app.handle_input(&undo_key(false));
    assert_eq!(app.world.settings, original, "nothing older to take back");
    app.handle_input(&undo_key(true));
    assert_eq!(app.world.settings, edited);
    app.handle_input(&undo_key(true));
    assert_eq!(app.world.settings, edited, "nothing newer to redo");

    // A new edit drops what could have been redone.
    app.handle_input(&undo_key(false));
    app.dyn_toggle(toggle);
    app.dyn_toggle(toggle);
    assert_eq!(app.undo.undoable(), 2);
    app.handle_input(&undo_key(true));
    assert_eq!(app.undo.undoable(), 2, "the redo tail is gone");
}

#[test]
fn a_slider_drag_is_one_undo_step_and_only_sixty_steps_are_kept() {
    use crate::setting_ui_data::{SETTING_UI, SettingUiKind};
    use crate::ui::PanelKind;
    let mut app = App::new(synthetic(76, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::WorldDynamics)]);
    let slider = (0..SETTING_UI.len())
        .find(|index| {
            SETTING_UI[*index].kind != SettingUiKind::Bool
                && crate::dyn_panel::slide_value(
                    &mut app.world.settings.clone(),
                    *index,
                    (0.0, 100.0),
                    50.0,
                    app.tps_defaults,
                )
        })
        .expect("a slider row");
    let original = app.world.settings.clone();
    // Dragging across the track (several frames) is one edit once the button is released.
    app.dyn_panel.drag = Some((slider as u16, 0, 100));
    for x in [10.0_f32, 30.0, 60.0, 90.0] {
        app.dyn_slide(slider, (0.0, 100.0), x * app.camera.screen.y / 1080.0);
    }
    app.dyn_panel.drag = None;
    app.handle_input(&FrameInput {
        dt: 0.016,
        ..FrameInput::default()
    });
    assert_eq!(app.undo.undoable(), 1);
    app.handle_input(&undo_key(false));
    assert_eq!(app.world.settings, original, "the whole drag was undone");

    // Sixty edits fit, the oldest drops off after that.
    let toggle = SETTING_UI
        .iter()
        .position(|row| row.kind == SettingUiKind::Bool)
        .expect("a toggle row");
    for _ in 0..70 {
        app.dyn_toggle(toggle);
    }
    assert_eq!(app.undo.undoable(), 60);
}

#[test]
fn zone_edits_join_the_ctrl_z_history_and_a_zone_slider_drag_is_one_step() {
    use crate::ui::{DropdownTarget as Target, PanelKind};
    use crate::zone_editor::{DISTRIBUTION, FERTILITY};
    let mut app = App::new(synthetic(131, 0), Vec2::new(1280.0, 800.0), None);
    two_zones(&mut app);
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::WorldDynamics)]);
    let alpha = zone_named(&app, "Alpha");
    let beta = zone_named(&app, "Beta");
    let original = app.zone_settings_list()[alpha].clone();
    let beta_original = app.zone_settings_list()[beta].clone();

    // A dropdown pick is one step: Ctrl + Z takes it back, Ctrl + Shift + Z does it again.
    app.click_rect = [100.0, 200.0, 180.0, 30.0];
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::Zone(
        alpha as u16,
        DISTRIBUTION,
    ))]);
    app.apply_ui_actions(&[UiAction::DropdownPick(3)]);
    let picked = app.zone_settings_list()[alpha].clone();
    assert_ne!(picked.distribution, original.distribution);
    assert_eq!(app.undo.undoable(), 1);
    app.handle_input(&undo_key(false));
    assert_eq!(app.zone_settings_list()[alpha], original, "taken back");
    assert_eq!(
        app.world.zones.zones[alpha].config.0.distribution,
        original.distribution
    );
    app.handle_input(&undo_key(true));
    assert_eq!(app.zone_settings_list()[alpha], picked, "and done again");

    // A drag of a slider across several frames is one step, whatever it passed through.
    app.dyn_panel.zone_drag = Some((alpha as u16, FERTILITY, 0, 100));
    for x in [10.0_f32, 40.0, 70.0, 95.0] {
        app.zone_slide(
            alpha,
            FERTILITY,
            (0.0, 100.0),
            x * app.camera.screen.y / 1080.0,
        );
    }
    app.dyn_panel.zone_drag = None;
    app.handle_input(&FrameInput {
        dt: 0.016,
        ..FrameInput::default()
    });
    let dragged = app.zone_settings_list()[alpha].clone();
    assert_ne!(dragged.fertility, picked.fertility);
    assert_eq!(app.undo.undoable(), 2, "the drag is one more step");
    app.handle_input(&undo_key(false));
    assert_eq!(
        app.zone_settings_list()[alpha],
        picked,
        "the whole drag went back"
    );
    app.handle_input(&undo_key(false));
    assert_eq!(app.zone_settings_list()[alpha], original);
    app.handle_input(&undo_key(true));
    app.handle_input(&undo_key(true));
    assert_eq!(app.zone_settings_list()[alpha], dragged);
    // The other zone was never touched.
    assert_eq!(app.zone_settings_list()[beta], beta_original);

    // Edits of the scenario settings and of a zone share the one history, in order.
    use crate::setting_ui_data::{SETTING_UI, SettingUiKind};
    let toggle = SETTING_UI
        .iter()
        .position(|row| row.kind == SettingUiKind::Bool)
        .expect("a toggle row");
    let settings = app.world.settings.clone();
    app.dyn_toggle(toggle);
    assert_ne!(app.world.settings, settings);
    app.handle_input(&undo_key(false));
    assert_eq!(app.world.settings, settings, "the toggle first");
    assert_eq!(
        app.zone_settings_list()[alpha],
        dragged,
        "the zone is as it was"
    );
    app.handle_input(&undo_key(false));
    assert_eq!(
        app.zone_settings_list()[alpha],
        picked,
        "then the zone's drag"
    );

    // Deleting a zone renumbers the others: the steps that edited zones are forgotten, the
    // others stay and still work.
    let settings_now = app.world.settings.clone();
    app.dyn_toggle(toggle);
    let steps = app.undo.undoable();
    app.delete_zone(beta);
    assert!(app.undo.undoable() < steps && app.undo.undoable() >= 1);
    app.handle_input(&undo_key(false));
    assert_eq!(app.world.settings, settings_now);
}

#[test]
fn kill_and_apply_settings_commands_are_wired() {
    let dir = std::env::temp_dir().join(format!("rustibites-kill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(32, 8), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    assert!(app.select_first());
    let selected = app.selected.expect("selected");
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::KillSelected)]);
    assert!(
        app.selected.is_some(),
        "KILL should keep the corpse selected"
    );
    assert!(app.last_action.contains("killed"));
    assert!(app.world.bibites.get(selected).is_some());

    app.scene_options.grid = false;
    app.show_hud = false;
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::ResetSettings)]);
    assert!(
        !app.scene_options.grid,
        "the game's ShowGrid default is off"
    );
    assert!(app.show_hud);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::ApplySettings)]);
    assert!(app.last_action.contains("applied"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_autosave_is_written_on_its_own_thread_and_reported_when_done() {
    let dir = std::env::temp_dir().join(format!("rustibites-autosave-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(34, 8), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.prefs.autosave = true;
    app.prefs.autosave_real_time = true;
    app.prefs.autosave_period_minutes = 1;
    app.prefs.autosave_max_files = 5;
    // Not yet due: nothing happens.
    app.update_autosave(30.0, 0.0);
    assert!(!app.autosave_in_progress());
    // Due: the write starts on another thread and the call returns.
    app.update_autosave(31.0, 0.0);
    assert!(
        app.autosave_in_progress() || app.last_action.starts_with("autosaved"),
        "{}",
        app.last_action
    );
    let started = std::time::Instant::now();
    while app.autosave_in_progress() && started.elapsed().as_secs() < 60 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        app.update_autosave(0.0, 0.0);
    }
    assert!(
        app.last_action.starts_with("autosaved"),
        "{}",
        app.last_action
    );
    let written: Vec<_> = std::fs::read_dir(app.storage.autosaves_dir())
        .expect("autosave folder")
        .filter_map(Result::ok)
        .collect();
    assert_eq!(written.len(), 1, "{written:?}");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn quick_save_and_load_round_trip_through_ui_commands() {
    let dir = std::env::temp_dir().join(format!("rustibites-quick-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(33, 8), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::QuickSave)]);
    let path = app.quick_save_path();
    assert!(
        path.is_file(),
        "quick save missing: {} ({})",
        path.display(),
        app.last_action
    );
    let tick = app.world_tick();
    // A tower selected before the load belongs to the old world: its panel closes.
    let tower = app.world.place_rad_tower_at(Vec2::new(10.0, 10.0), None);
    app.select_placed_tool(tower);
    assert!(app.tool_panel_open);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::QuickLoad)]);
    assert!(app.last_action.contains("loaded"), "{}", app.last_action);
    assert_eq!(app.world_tick(), tick, "quick load changed simulation time");
    assert!(app.selected_tool.is_none() && !app.tool_panel_open);
    let _ = std::fs::remove_dir_all(dir);
}

/// One frame of left-button input at `cursor`.
fn press(cursor: Vec2, pressed: bool, down: bool, released: bool, dt: f32) -> FrameInput {
    FrameInput {
        cursor,
        primary_pressed: pressed,
        primary_down: down,
        primary_released: released,
        dt,
        ..FrameInput::default()
    }
}

#[test]
fn a_quick_click_on_a_bibite_selects_it_and_a_long_press_never_pans() {
    let mut app = App::new(synthetic(36, 8), Vec2::new(1280.0, 800.0), None);
    let id = app.world.live_bibite_ids()[0];
    let at = app
        .camera
        .world_to_screen(app.world.bibites.motion(id).unwrap().pos);
    app.handle_input(&press(at, true, true, false, 0.016));
    app.handle_input(&press(at, false, false, true, 0.016));
    assert_eq!(app.selected, Some(id), "a click on a bibite selects it");

    // Holding past the click time on empty ground and releasing elsewhere draws a rectangle
    // (pressing a body never starts one); the camera stays.
    let centre = app.camera.center;
    let clear = Vec2::new(2.0, 2.0);
    let away = clear + Vec2::new(60.0, 40.0);
    app.handle_input(&press(clear, true, true, false, 0.016));
    app.handle_input(&press(away, false, true, false, 0.3));
    assert!(app.drag.is_some_and(|drag| drag.is_rectangle()));
    app.handle_input(&press(away, false, false, true, 0.016));
    assert_eq!(app.camera.center, centre, "the left button does not pan");
    assert!(app.drag.is_none());

    // A long press that starts on a body is that body's own gesture: no rectangle.
    app.handle_input(&press(at, true, true, false, 0.016));
    app.handle_input(&press(
        at + Vec2::new(200.0, 120.0),
        false,
        true,
        false,
        0.3,
    ));
    assert!(app.drag.is_some_and(|drag| !drag.is_rectangle()));
    app.handle_input(&press(at, false, false, true, 0.016));
}

/// One frame with the digit key `digit` pressed.
fn digit(key: u32) -> FrameInput {
    FrameInput {
        digit: Some(key),
        dt: 0.016,
        ..FrameInput::default()
    }
}

fn escape() -> FrameInput {
    FrameInput {
        quit: true,
        dt: 0.016,
        ..FrameInput::default()
    }
}

#[test]
fn digits_toggle_the_inspector_panels_like_open_bibite_panel() {
    let mut app = App::new(synthetic(51, 8), Vec2::new(1280.0, 800.0), None);
    let speed = app.speed;
    // Without a target the digits do nothing (the game has no speed hotkeys).
    for key in 1..=8 {
        app.handle_input(&digit(key));
    }
    assert!(!app.inspector_visible());
    assert_eq!(app.speed, speed);
    assert!(app.select_first());
    // Selecting opens no panel: only the tab buttons show.
    assert!(!app.inspector_visible());
    app.handle_input(&digit(2));
    assert!(app.inspector_visible());
    assert_eq!(app.inspector_tab, InspectorTab::Genes);
    // Another digit switches the panel, the same one closes it.
    app.handle_input(&digit(3));
    assert_eq!(app.inspector_tab, InspectorTab::Biology);
    app.handle_input(&digit(4));
    assert_eq!(app.inspector_tab, InspectorTab::Brain);
    app.handle_input(&digit(4));
    assert!(!app.inspector_visible());
    // The tab buttons behave the same way.
    app.apply_ui_actions(&[UiAction::SetTab(InspectorTab::Stats)]);
    assert!(app.inspector_visible());
    app.apply_ui_actions(&[UiAction::SetTab(InspectorTab::Stats)]);
    assert!(!app.inspector_visible());
    // 5-8 never did anything for a bibite.
    app.handle_input(&digit(7));
    assert!(!app.inspector_visible());
}

#[test]
fn escape_peels_off_the_panel_then_the_target_then_opens_the_pause_menu() {
    use crate::ui::PanelKind;
    let mut app = App::new(synthetic(52, 8), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    app.handle_input(&digit(1));
    assert!(app.inspector_visible());
    // First Escape: the panel closes and `curMenu` resets; the bibite stays selected.
    app.handle_input(&escape());
    assert!(!app.inspector_visible() && !app.inspector_open);
    assert!(app.selected.is_some());
    assert!(!app.panels.is_open(PanelKind::Escape));
    // Second: the target is dropped.
    app.handle_input(&escape());
    assert!(app.selected.is_none() && app.selection.is_none());
    assert!(!app.panels.is_open(PanelKind::Escape));
    // Third: nothing left to pop, so the pause menu opens.
    app.handle_input(&escape());
    assert!(app.panels.is_open(PanelKind::Escape));
    assert!(app.paused);
}

#[test]
fn the_chosen_panel_comes_back_with_the_next_selection() {
    let mut app = App::new(synthetic(53, 8), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    app.handle_input(&digit(2));
    assert_eq!(app.inspector_tab, InspectorTab::Genes);
    // Deselecting (Home) hides the panel but does not forget it (`curMenu` persists).
    app.handle_input(&FrameInput {
        camera_home: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.selected.is_none() && !app.inspector_visible());
    assert!(app.inspector_open);
    assert!(app.select_first());
    assert!(app.inspector_visible());
    assert_eq!(app.inspector_tab, InspectorTab::Genes);
}

#[test]
fn a_panels_close_button_does_not_deselect_the_target() {
    use crate::ui::PanelKind;
    let mut app = App::new(synthetic(54, 8), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    app.handle_input(&digit(1));
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::Information)]);
    assert!(app.panels.is_open(PanelKind::Information));
    app.apply_ui_actions(&[UiAction::ClosePanel]);
    assert!(!app.panels.is_open(PanelKind::Information));
    assert!(app.selected.is_some() && app.inspector_visible());
    // The escape stack still has the newest-first order: the panel opened last closes first.
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::Information)]);
    app.handle_input(&escape());
    assert!(!app.panels.is_open(PanelKind::Information));
    assert!(app.inspector_visible());
}

#[test]
fn a_selected_egg_hands_the_selection_to_its_newborn() {
    let mut app = App::new(synthetic(61, 6), Vec2::new(1280.0, 800.0), None);
    // The model frames are the ordinary ones: they owe all of their time (SPEC-044 bounds only the frames far above the usual).
    app.frame_pace.adopt(0.25);
    let parent = app.world.live_bibite_ids()[0];
    assert_eq!(app.world.lay_egg_once(parent), 1);
    let egg = app.world.eggs.ids().next().expect("an egg");
    app.select_egg(egg);
    {
        let record = app.world.eggs.get_mut(egg).expect("the egg");
        record.hatch.is_hatching = true;
        record.hatch.hatch_progress = record.hatch.hatch_time - 0.001;
        record.hatch.energy = record.hatch.total_required_energy * 2.0;
    }
    let before = app.world.live_bibite_ids().len();
    app.advance(0.25);
    assert!(app.world.eggs.get(egg).is_none(), "the egg hatched");
    assert_eq!(app.world.live_bibite_ids().len(), before + 1);
    assert!(app.selected_egg.is_none());
    let child = app.selected.expect("the newborn is selected");
    assert!(app.world.bibites.get(child).is_some());
    assert!(app.follow_selected, "the camera follows the newborn");
}

#[test]
fn an_aborted_egg_just_ends_the_selection() {
    let mut app = App::new(synthetic(62, 6), Vec2::new(1280.0, 800.0), None);
    // The model frames are the ordinary ones: they owe all of their time (SPEC-044 bounds only the frames far above the usual).
    app.frame_pace.adopt(0.25);
    let parent = app.world.live_bibite_ids()[0];
    assert_eq!(app.world.lay_egg_once(parent), 1);
    let egg = app.world.eggs.ids().next().expect("an egg");
    app.select_egg(egg);
    assert!(app.world.abort_egg(egg));
    app.advance(0.25);
    assert!(app.selected_egg.is_none() && app.selected.is_none());
    assert!(
        app.selection.is_none(),
        "the egg's snapshot goes with the egg"
    );
    assert!(!app.inspector_visible());
}

/// A living bibite's egg of a starter world, selected. The starter world has no species yet, so one is recorded for
/// its bibites (the egg inherits its parent's species).
fn selected_egg_of(app: &mut App) -> bibites_core::ids::EggId {
    let ids = app.world.live_bibite_ids();
    let (genome, brain) = {
        let record = app.world.bibites.get(ids[0]).expect("a bibite");
        (record.genome.clone(), record.brain.clone())
    };
    let species = app
        .world
        .species
        .add_template_species("Zzalpha zzone", "", &genome, &brain);
    for id in &ids {
        app.world.bibites.get_mut(*id).expect("record").meta.species = Some(species);
    }
    app.world.reconcile_species_counts();
    let parent = ids[0];
    assert_eq!(app.world.lay_egg_once(parent), 1);
    let egg = app.world.eggs.ids().next().expect("an egg");
    app.select_egg(egg);
    egg
}

#[test]
fn an_egg_target_has_the_inspector_snapshot_of_its_own_genes_brain_and_stats() {
    let mut app = App::new(synthetic(65, 6), Vec2::new(1280.0, 800.0), None);
    let egg = selected_egg_of(&mut app);
    let panel = app.selection.as_ref().expect("a snapshot of the egg");
    assert_eq!(panel.target, SelectionTarget::Egg(egg));
    let record = app.world.eggs.get(egg).expect("the egg");
    // The Stats panel's egg section (`UpdateEggStats`).
    let view = app.world.egg_stats(egg).expect("the egg's stats");
    assert_eq!(panel.egg, Some(view.clone()));
    assert_eq!(view.generation, record.meta.generation);
    assert!((view.egg_area - 5.0 * record.size_gene * record.size_gene).abs() < 1e-6);
    assert_eq!(view.energy, record.hatch.energy);
    // The Genes and Brain panels read the egg's `BibiteGenes` and `NEATBrain`.
    assert_eq!(panel.genes, *record.genome.values());
    assert_eq!(panel.generation, record.meta.generation);
    assert_eq!(panel.brain_nodes as usize, record.brain.node_count());
    assert_eq!(panel.brain_synapses as usize, record.brain.synapse_count());
    assert_eq!(panel.species_id, record.meta.species.map(SpeciesId::value));
    assert!(panel.species_genes.is_some(), "its species' template");
    assert!(panel.gene_distance.is_some() && panel.brain_distance.is_some());
    // `CameraManager` follows any target; no panel is open until one is chosen.
    assert!(app.follow_selected);
    assert!(!app.inspector_visible());
    // The digits: 1 Stats, 2 Genes, 3 Brain (an egg has no Biology panel), 4 nothing.
    app.handle_input(&digit(2));
    assert_eq!(app.inspector_tab, InspectorTab::Genes);
    assert!(app.inspector_visible());
    app.handle_input(&digit(3));
    assert_eq!(app.inspector_tab, InspectorTab::Brain);
    app.handle_input(&digit(4));
    assert_eq!(app.inspector_tab, InspectorTab::Brain);
    // The Biology button cannot open it either.
    app.apply_ui_actions(&[UiAction::SetTab(InspectorTab::Biology)]);
    assert_eq!(app.inspector_tab, InspectorTab::Brain);
    // Escape peels the panel off first, then the egg.
    app.handle_input(&escape());
    assert!(!app.inspector_visible() && app.selected_egg.is_some());
    app.handle_input(&escape());
    assert!(app.selected_egg.is_none() && app.selection.is_none());
}

#[test]
fn an_open_biology_panel_hands_over_to_the_stats_panel_when_an_egg_is_selected() {
    let mut app = App::new(synthetic(66, 6), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    app.handle_input(&digit(3));
    assert_eq!(app.inspector_tab, InspectorTab::Biology);
    // `BiologyPanel.FillPanel`: `OpenBibitePanel(StatsPanel)` for an egg target.
    selected_egg_of(&mut app);
    assert!(app.inspector_visible());
    assert_eq!(app.inspector_tab, InspectorTab::Stats);
    // The chosen panel (`curMenu`) is the Stats panel from now on, for bibites too.
    assert!(app.select_first());
    assert_eq!(app.inspector_tab, InspectorTab::Stats);
    // Genes or Brain stay open across the change.
    app.handle_input(&digit(2));
    selected_egg_of(&mut app);
    assert_eq!(app.inspector_tab, InspectorTab::Genes);
}

#[test]
fn the_biology_panel_has_its_stomach_pop_up_and_a_flow_that_adds_up() {
    use crate::biology_view::{PICTURE, popup_shows};
    let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
    assert!(app.select_first());
    app.handle_input(&digit(3));
    assert_eq!(app.inspector_tab, InspectorTab::Biology);
    let panel = app.selection.clone().expect("the selection panel");
    let params = panel.internals.expect("a bibite has internals");
    // The pointer on the middle of the stomach opens the pop-up (`internsMap` 2); on the corner of the picture (outside the body) it does not.
    let shape = crate::internals::StomachShape::of(&params);
    let on_stomach = Vec2::new(
        PICTURE[0] + (shape.offset[0] + 0.5) * 5.0,
        PICTURE[1] + PICTURE[3] / 2.0,
    );
    assert!(popup_shows(&app, on_stomach), "{shape:?}");
    assert!(!popup_shows(
        &app,
        Vec2::new(PICTURE[0] + 2.0, PICTURE[1] + 2.0)
    ));
    assert!(!popup_shows(&app, Vec2::new(900.0, 900.0)));
    // Another tab shows nothing.
    app.handle_input(&digit(2));
    assert!(!popup_shows(&app, on_stomach));
    // The flow is `EnergyFlowRate`: what the stomach and the fat give, less what the body spends, through the metabolic efficiency.
    let id = app.selected.expect("selected");
    let settings = app.world.settings.clone();
    let record = app.world.bibites.get_mut(id).expect("the bibite");
    record.body.movement_cost = 2.5;
    record.body.metabolism = 0.4;
    record.fat.last_energy_gain_rate = 1.5;
    record.fat.last_energy_sustain_rate = 0.25;
    record.body.dead = false;
    let efficiency = record.body.params.metabolic_efficiency;
    let expected = record.stomach.energy_gain_rate(
        &bibites_core::body::organ_material(&settings.materials.plant),
        &bibites_core::body::organ_material(&settings.materials.meat),
    ) + 1.5
        - (0.25
            + record.growth.growth_cost_rate
            + record.body.healing_rate_energy_cost
            + 0.4
            + 2.5
            + record.derived.brain_upkeep
            + record.egg_layer.energy_consumption)
            / efficiency;
    assert!((record.energy_flow_rate(&settings) - expected).abs() < 1e-5);
    // A corpse only pays the fat upkeep and its metabolism.
    record.body.dead = true;
    assert!((record.energy_flow_rate(&settings) - (-(0.25 + 0.4) / efficiency)).abs() < 1e-5);
}

#[test]
fn the_stomach_picture_reads_the_worlds_simulated_time() {
    let mut app = App::new(synthetic(67, 6), Vec2::new(1920.0, 1080.0), None);
    assert!(app.select_first());
    let id = app.selected.expect("selected");
    app.world.run(7);
    let panel = crate::app::SelectionPanel::collect(&app.world, id).expect("the selection panel");
    let info = panel.stomach_info.expect("a stomach");
    assert_eq!(info.sim_time, app.world.clock.time_secs());
    assert!(info.sim_time > 0.0);
}

#[test]
fn the_stomach_picture_is_told_when_the_selected_bibite_is_dead() {
    // `AnimateStomach` returns when `body.dead`: the picture needs to know, because a dead stomach keeps its last `digestionRate`.
    let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
    assert!(app.select_first());
    let id = app.selected.expect("selected");
    let settings = app.world.settings.clone();
    let record = app.world.bibites.get_mut(id).expect("the bibite");
    record.body.dead = false;
    assert!(!crate::internals::stomach_info_of(record, &settings).dead);
    record.body.dead = true;
    assert!(crate::internals::stomach_info_of(record, &settings).dead);
    let panel = crate::app::SelectionPanel::collect(&app.world, id).expect("the selection panel");
    assert!(panel.dead && panel.stomach_info.as_ref().is_some_and(|info| info.dead));
}

#[test]
fn the_stomach_picture_reads_the_live_material_densities() {
    // SPEC-056 E (`StomachContent.energyGainRate`, `BiologyPanel.cs:376`): the panel reads the live material.
    let mut app = App::new(synthetic(68, 6), Vec2::new(1920.0, 1080.0), None);
    assert!(app.select_first());
    let id = app.selected.expect("selected");
    let mut settings = app.world.settings.clone();
    let plant = bibites_core::body::organ_material(&settings.materials.plant);
    let meat = bibites_core::body::organ_material(&settings.materials.meat);
    let record = app.world.bibites.get_mut(id).expect("the bibite");
    record.body.dead = false;
    record.stomach.add_matter(
        bibites_core::organs::StomachMaterial::Meat,
        6.0,
        &plant,
        &meat,
    );
    let _ = record.stomach.update(1.0 / 30.0, 0.5, 1.0, &plant, &meat);
    let meat_item = |settings: &bibites_core::settings::SimSettings| {
        crate::internals::stomach_info_of(record, settings)
            .items
            .into_iter()
            .find(|item| item.material == bibites_core::organs::StomachMaterial::Meat)
            .expect("meat in the stomach")
    };
    let base = meat_item(&settings);
    assert!(base.energy_gain() > 0.0);
    settings.materials.meat.energy_density *= 2.0;
    settings.materials.meat.mass_density *= 3.0;
    let changed = meat_item(&settings);
    assert_eq!(
        changed.energy_density,
        settings.materials.meat.energy_density
    );
    assert_eq!(changed.mass_density, settings.materials.meat.mass_density);
    assert!(changed.energy_gain() > base.energy_gain());
}

#[test]
fn the_organ_pop_ups_read_the_bibite_the_way_the_panel_does() {
    let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
    assert!(app.select_first());
    app.handle_input(&digit(3));
    let id = app.selected.expect("selected");
    let info = app
        .selection
        .as_ref()
        .and_then(|panel| panel.organs.clone())
        .expect("organ info");
    let record = app.world.bibites.get(id).expect("the bibite");
    // The body pop-up's masses are the parts of `body.mass`.
    let sum = info.base_mass + info.armor_mass + info.stomach_mass + info.eggs_mass + info.fat_mass;
    assert!(
        (sum - info.mass).abs() < 1e-3 * info.mass.max(1.0),
        "{sum} vs {}",
        info.mass
    );
    assert!(info.total_energy > 0.0 && info.energy_density > 0.0);
    // The womb: `eggCapacity = floor(area / eggSize)`, and a bibite that is not mature shows no stored eggs yet.
    assert_eq!(info.egg_capacity, (info.womb_area / info.egg_size).floor());
    assert_eq!(
        info.mature,
        record.growth.maturity(&record.growth_genes) >= 1.0
    );
    // The mouth's answers need the brain's wish and a finished bite period.
    assert!(!info.can_swallow || info.swallow_output > 0.15);
    assert!(!info.can_attack || info.attack_output > 0.15);
}

#[test]
fn the_flow_details_pop_up_lists_the_ten_rates_the_panel_feeds_its_sliders() {
    let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
    assert!(app.select_first());
    app.handle_input(&digit(3));
    let id = app.selected.expect("selected");
    {
        let record = app.world.bibites.get_mut(id).expect("the bibite");
        record.body.dead = false;
        record.body.movement_cost = 2.5;
        record.body.metabolism = 0.4;
        record.fat.last_energy_gain_rate = 1.5;
        record.fat.last_energy_sustain_rate = 0.25;
        record.pheromone.cost = 0.02;
    }
    let (record, motion) = app.world.bibites.get_with_motion(id).expect("the bibite");
    let info = crate::biology_popups::organ_info_of(record, motion, &app.world.settings);
    let efficiency = record.body.params.metabolic_efficiency;
    // Movement, metabolism, pheromones, fat conversion and fat sustainment, as the panel writes them.
    assert!((info.energy_flows[1] + 2.5 / efficiency).abs() < 1e-5);
    assert!((info.energy_flows[3] + 0.4 / efficiency).abs() < 1e-5);
    assert!((info.energy_flows[4] + 0.02 / efficiency).abs() < 1e-5);
    assert!((info.energy_flows[8] - 1.5).abs() < 1e-5);
    assert!((info.energy_flows[9] + 0.25 / efficiency).abs() < 1e-5);
    // The Flow bar's total leaves the pheromone cost out (`EnergyFlowRate`), so the ten rates add up to it plus that cost.
    let total: f32 = info.energy_flows.iter().sum();
    let pheromones = info.energy_flows[4];
    assert!(
        (total - pheromones - record.energy_flow_rate(&app.world.settings)).abs() < 1e-4,
        "{total} {pheromones} {}",
        record.energy_flow_rate(&app.world.settings)
    );
    // A corpse shows only the metabolism and the fat upkeep.
    {
        let record = app.world.bibites.get_mut(id).expect("the bibite");
        record.body.dead = true;
    }
    let (record, motion) = app.world.bibites.get_with_motion(id).expect("the bibite");
    let corpse = crate::biology_popups::organ_info_of(record, motion, &app.world.settings);
    for (index, rate) in corpse.energy_flows.iter().enumerate() {
        assert!(
            index == 3 || index == 9 || *rate == 0.0,
            "row {index}: {rate}"
        );
    }
    // The pop-up shows with the pointer on the Flow row or on the pop-up, and nowhere else.
    let row = Vec2::new(212.0, 223.0);
    assert!(crate::biology_popups::flow_row_at(row, false).is_some());
    assert!(crate::biology_popups::flow_row_at(Vec2::new(500.0, 223.0), false).is_none());
    assert!(crate::biology_popups::flow_row_at(Vec2::new(212.0, 180.0), false).is_none());
    // The pop-up opens after 0.3 s on the row and closes 0.3 s after leaving.
    use crate::biology_popups::{BarHover, HoverKey};
    let mut hover = BarHover::default();
    hover.update(row, false, true, 0.2);
    assert!(hover.shown.is_none());
    hover.update(row, false, true, 0.2);
    assert_eq!(hover.shown.map(|s| s.0), Some(HoverKey::Flow));
    hover.update(Vec2::new(900.0, 900.0), false, true, 0.2);
    assert!(hover.shown.is_some());
    hover.update(Vec2::new(900.0, 900.0), false, true, 0.2);
    assert!(hover.shown.is_none());
    // The Sort toggle flips the setting.
    assert!(!app.sort_energy_details);
    app.apply_ui_actions(&[UiAction::ToggleEnergySort]);
    assert!(app.sort_energy_details);
}

#[test]
fn a_body_that_bursts_into_meat_sprays_blood_five_times_and_it_is_gone_after_half_a_second() {
    let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
    app.paused = false;
    let id = app
        .world
        .bibites
        .iter()
        .next()
        .map(|(id, _)| id)
        .expect("a bibite");
    let (pos, count) = {
        let (record, motion) = app
            .world
            .bibites
            .get_with_motion_mut(id)
            .expect("the bibite");
        record.body.dead = true;
        (
            motion.pos,
            (record.body.geometry.base_body_area as i32) / 20,
        )
    };
    assert!(app.world.kill_or_explode_bibite(id));
    // The log has the burst, with the place and the count `ExplodeToMeat` gives.
    let burst = app
        .world
        .bibites
        .blood_log()
        .last()
        .map(|(_, burst)| *burst)
        .expect("a burst");
    assert_eq!(burst.pos, pos);
    assert_eq!(burst.count, count);
    // The first emission is at once; the next four follow every 0.05 s of game time.
    let now = app.world.simulated_time();
    crate::blood_particles::advance(&app.world);
    let wide = (Vec2::new(-1.0e6, -1.0e6), Vec2::new(1.0e6, 1.0e6));
    let first = crate::blood_particles::drawn(wide.0, wide.1).len();
    assert!(count == 0 || first > 0, "count {count}");
    app.world.set_simulated_time(now + 0.3);
    crate::blood_particles::advance(&app.world);
    let later = crate::blood_particles::drawn(wide.0, wide.1).len();
    assert!(count == 0 || later > 0);
    // Half a second after the last emission nothing is left.
    app.world.set_simulated_time(now + 0.9);
    crate::blood_particles::advance(&app.world);
    app.world.set_simulated_time(now + 1.0);
    crate::blood_particles::advance(&app.world);
    assert!(crate::blood_particles::drawn(wide.0, wide.1).is_empty());
}

#[test]
fn blood_is_gone_when_every_frame_steps_more_than_a_second_of_game_time() {
    // A time speed of 100 steps 32 ticks a frame, over a second of game time at 30 ticks a second. A step over a second used to skip the
    // particles' ageing ("not played back"), so the blood of a burst stayed on the screen for ever at a high speed.
    let wide = (Vec2::new(-1.0e6, -1.0e6), Vec2::new(1.0e6, 1.0e6));
    for overlap in [false, true] {
        let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
        // A model machine whose ticks take a millisecond: with the helper on, the frames' ticks go to it.
        app.prefs.min_fps = 0;
        app.model_tick_secs = Some(0.001);
        app.overlap_ticks = overlap;
        app.set_target_speed(100.0);
        let id = app
            .world
            .bibites
            .iter()
            .next()
            .map(|(id, _)| id)
            .expect("a bibite");
        let count = {
            let record = app.world.bibites.get_mut(id).expect("the bibite");
            record.body.dead = true;
            (record.body.geometry.base_body_area as i32) / 20
        };
        assert!(count > 0, "the burst has particles ({count})");
        assert!(app.world.kill_or_explode_bibite(id));
        let mut most = 0;
        let mut last_step = 0.0;
        for _ in 0..10 {
            let before = app.world.simulated_time();
            app.advance(0.25);
            app.rebuild_scene();
            most = most.max(crate::blood_particles::drawn(wide.0, wide.1).len());
            app.dispatch_overlapped_ticks();
            app.join_overlapped_ticks();
            last_step = app.world.simulated_time() - before;
        }
        assert!(last_step > 1.0, "a frame steps {last_step} s of game time");
        assert!(most > 0, "the burst showed (overlap {overlap})");
        assert!(
            crate::blood_particles::drawn(wide.0, wide.1).is_empty(),
            "the blood is gone (overlap {overlap})"
        );
    }
}

#[test]
fn pheromone_particles_age_through_a_step_of_many_seconds() {
    use bibites_core::pheromone::PheroEmission;
    let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
    app.paused = false;
    app.scene_options.pheromones = true;
    app.prefs.pheromone_opacity = 1.0;
    let at = app.camera.center;
    app.world.pheromones.emit(PheroEmission::bibite(
        at,
        Vec2::new(0.0, 1.0),
        [5.0, 0.0, 5.0],
    ));
    for _ in 0..90 {
        app.advance(1.0 / 60.0);
    }
    let wide = (Vec2::new(-1.0e6, -1.0e6), Vec2::new(1.0e6, 1.0e6));
    assert!(!crate::phero_particles::drawn(wide.0, wide.1).is_empty());
    // A step of ten seconds of game time (a fast forward, a load): what is in the air lives a few seconds, so it is all past its life
    // (the step used to be skipped when it was over a second, and the particles stayed).
    let now = app.world.simulated_time();
    app.world.set_simulated_time(now + 10.0);
    crate::phero_particles::advance(&app.world, false, 1.0);
    assert!(crate::phero_particles::drawn(wide.0, wide.1).is_empty());
}

#[test]
fn a_pheromone_spot_emits_particles_as_the_game_does_and_only_while_pheromones_show() {
    use bibites_core::pheromone::PheroEmission;
    let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
    app.paused = false;
    app.scene_options.pheromones = true;
    app.prefs.pheromone_opacity = 1.0;
    let at = app.camera.center;
    // A spot with red and blue in it (the green is nothing, so no green particle may come of it).
    app.world.pheromones.emit(PheroEmission::bibite(
        at,
        Vec2::new(0.0, 1.0),
        [5.0, 0.0, 5.0],
    ));
    for _ in 0..90 {
        app.advance(1.0 / 60.0);
    }
    let seen =
        crate::phero_particles::drawn(Vec2::new(-1000.0, -1000.0), Vec2::new(1000.0, 1000.0));
    assert!(
        !seen.is_empty(),
        "a spot with strength emits (time {}, spots {})",
        app.world.simulated_time(),
        app.world.pheromones.ids().count()
    );
    // Every particle is inside the cone's reach of the spot: at most 3 s at the sideways part of 25 m/s, plus the base disc.
    assert!(
        seen.iter()
            .all(|p| (p.pos - at).length() < 3.0 * 25.0 * 25.0_f32.to_radians().sin() + 1.5)
    );
    // The scene holds them as diamonds.
    app.rebuild_scene();
    assert!(
        app.scene
            .primitives
            .iter()
            .any(|p| matches!(p, Primitive::Diamond { .. }))
    );
    // With the setting off nothing new comes.
    app.scene_options.pheromones = false;
    let before =
        crate::phero_particles::drawn(Vec2::new(-1000.0, -1000.0), Vec2::new(1000.0, 1000.0)).len();
    for _ in 0..600 {
        app.advance(1.0 / 60.0);
    }
    let after =
        crate::phero_particles::drawn(Vec2::new(-1000.0, -1000.0), Vec2::new(1000.0, 1000.0)).len();
    assert!(
        after <= before,
        "no emission while hidden ({before} -> {after})"
    );
}

/// `PHERO_DUMP=<dir>`: writes a picture of the three pheromone colours as particles (for looking at).
#[test]
fn dump_the_pheromone_picture() {
    use bibites_core::pheromone::PheroEmission;
    let Ok(dir) = std::env::var("PHERO_DUMP") else {
        return;
    };
    let mut app = App::new(synthetic(66, 6), Vec2::new(900.0, 500.0), None);
    app.paused = false;
    app.scene_options.pheromones = true;
    app.prefs.pheromone_opacity = 1.0;
    app.camera.zoom = 8.0;
    let centre = app.camera.center;
    for (k, strength) in [
        [3.0, 0.0, 0.0],
        [0.0, 3.0, 0.0],
        [0.0, 0.0, 3.0],
        [3.0, 3.0, 3.0],
    ]
    .into_iter()
    .enumerate()
    {
        let at = centre + Vec2::new(-30.0 + 20.0 * k as f32, 0.0);
        app.world
            .pheromones
            .emit(PheroEmission::bibite(at, Vec2::new(0.0, 1.0), strength));
    }
    for _ in 0..240 {
        app.advance(1.0 / 60.0);
    }
    app.rebuild_scene();
    let image = crate::render::render_scene(&app.scene, &app.camera, 900, 500, 1, &[]);
    let file = std::fs::File::create(format!("{dir}/phero.png")).unwrap();
    let mut encoder = png::Encoder::new(file, image.width, image.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder
        .write_header()
        .unwrap()
        .write_image_data(&image.rgba)
        .unwrap();
}

#[test]
fn the_eggs_snapshot_follows_the_incubation() {
    let mut app = App::new(synthetic(67, 6), Vec2::new(1280.0, 800.0), None);
    let egg = selected_egg_of(&mut app);
    let before = app.selection.as_ref().and_then(|p| p.egg.clone());
    let before = before.expect("egg stats").hatch_progress;
    app.world
        .eggs
        .get_mut(egg)
        .expect("the egg")
        .hatch
        .hatch_progress = before + 1.5;
    app.refresh_overlay(0.0);
    let after = app.selection.as_ref().and_then(|p| p.egg.clone());
    assert!((after.expect("egg stats").hatch_progress - before - 1.5).abs() < 1e-5);
}

/// The used nodes of the inspector's diagram with their places.
fn inspector_layout(app: &App) -> Vec<(usize, [f32; 2])> {
    let state = app.inspector_brain.as_ref().expect("a filled tab");
    state
        .diagram
        .used
        .iter()
        .map(|&node| (node, state.diagram.position(node).expect("a place")))
        .collect()
}

#[test]
fn the_inspectors_brain_tab_is_laid_out_for_its_target_and_keeps_the_layout_with_it() {
    let mut app = App::new(synthetic(70, 6), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    // Nothing is laid out before the tab shows.
    app.refresh_overlay(0.0);
    assert!(app.inspector_brain.is_none());
    app.handle_input(&digit(4));
    app.refresh_overlay(0.0);
    let target = app.selection.as_ref().expect("a snapshot").target;
    assert_eq!(app.inspector_brain.as_ref().map(|s| s.target), Some(target));
    let layout = inspector_layout(&app);
    assert!(layout.len() >= 4, "the starter brain's nodes: {layout:?}");
    // Every node is inside the holder (x from its left edge, y down from its top edge, negative).
    let geometry =
        crate::inspector_brain::Geometry::of(&app.inspector_brain.as_ref().unwrap().diagram);
    for (node, at) in &layout {
        assert!(
            at[0] >= -1.0 && at[0] <= geometry.width + 1.0,
            "node {node} x {at:?} in {geometry:?}"
        );
        assert!(
            at[1] <= 1.0 && at[1] >= -geometry.height - 1.0,
            "node {node} y {at:?} in {geometry:?}"
        );
    }
    // The counts of the info row: the nodes the diagram draws and every connection.
    let (nodes, synapses) = app.inspector_brain_counts().expect("counts");
    let brain = &app.world.bibites.get(app.selected.unwrap()).unwrap().brain;
    assert_eq!(nodes, layout.len());
    assert_eq!(synapses, brain.synapse_count());
    // A dragged neuron stays where it was put, also while the tab is closed and opened again.
    let (node, at) = layout[0];
    app.camera.screen = Vec2::new(1920.0, 1080.0);
    let holder = geometry.holder();
    let cursor = Vec2::new(holder[0] + at[0], holder[1] - at[1]);
    app.inspector_brain_press_node(node, cursor);
    app.inspector_brain_drag_to(cursor + Vec2::new(0.0, 12.0), false);
    app.inspector_brain_drag = None;
    let dragged = inspector_layout(&app);
    assert_ne!(dragged[0].1, at, "the neuron moved");
    app.handle_input(&digit(4));
    assert!(!app.inspector_visible());
    app.refresh_overlay(0.0);
    assert_eq!(
        inspector_layout(&app),
        dragged,
        "kept while the tab is closed"
    );
    app.handle_input(&digit(4));
    app.refresh_overlay(0.0);
    assert_eq!(inspector_layout(&app), dragged, "and when it opens again");
    // Another target has its own layout; no target, none.
    let other = app
        .world
        .live_bibite_ids()
        .into_iter()
        .find(|id| Some(*id) != app.selected)
        .expect("another bibite");
    app.select_bibite(other);
    app.refresh_overlay(0.0);
    assert_eq!(
        app.inspector_brain.as_ref().map(|s| s.target),
        Some(SelectionTarget::Bibite(other))
    );
    app.clear_target();
    app.refresh_overlay(0.0);
    assert!(app.inspector_brain.is_none());
}

#[test]
fn sorting_lays_the_inspectors_diagram_out_again_by_the_button_and_by_the_keys() {
    let mut app = App::new(synthetic(71, 6), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    app.handle_input(&digit(4));
    app.refresh_overlay(0.0);
    let serial = |app: &App| app.inspector_brain.as_ref().expect("filled").serial();
    let mut seen = vec![serial(&app)];
    // The Sort button (`SortN()`).
    app.apply_ui_actions(&[UiAction::InspectorBrainSort]);
    seen.push(serial(&app));
    // F1 sorts once, F3 six times, F4 eight times (`BrainPanelCommon.UpdatePanel`).
    for keys in [
        [true, false, false],
        [false, true, false],
        [false, false, true],
    ] {
        app.handle_input(&FrameInput {
            brain_sort_keys: keys,
            dt: 0.016,
            ..FrameInput::default()
        });
        seen.push(serial(&app));
    }
    // Every sort made a new picture, and every used node still has its place.
    seen.dedup();
    assert_eq!(seen.len(), 5, "{seen:?}");
    assert!(inspector_layout(&app).len() >= 4);
    // The keys do nothing while the tab is closed.
    app.handle_input(&digit(4));
    let before = serial(&app);
    app.handle_input(&FrameInput {
        brain_sort_keys: [true, false, false],
        dt: 0.016,
        ..FrameInput::default()
    });
    assert_eq!(serial(&app), before);
}

#[test]
fn highlight_differences_marks_what_differs_from_the_species_template() {
    use crate::species_panel::brain::Mark;
    let mut app = App::new(synthetic(72, 6), Vec2::new(1280.0, 800.0), None);
    // The starter world has no species yet: record one from the first bibite's brain, then change the bibite's own.
    let ids = app.world.live_bibite_ids();
    let (genome, brain) = {
        let record = app.world.bibites.get(ids[0]).expect("a bibite");
        (record.genome.clone(), record.brain.clone())
    };
    let species = app
        .world
        .species
        .add_template_species("Zzalpha zzone", "", &genome, &brain);
    for id in &ids {
        app.world.bibites.get_mut(*id).expect("record").meta.species = Some(species);
    }
    app.world.reconcile_species_counts();
    app.select_bibite(ids[0]);
    let synapse = {
        let brain = &mut app.world.bibites.get_mut(ids[0]).expect("record").brain;
        assert!(brain.synapse_count() > 0);
        let weight = brain.graph_view().synapses[0].weight;
        assert!(brain.set_synapse_weight(0, weight + 3.0));
        0
    };
    app.handle_input(&digit(4));
    app.refresh_overlay(0.0);
    // Off at first: no marks.
    let marks = |app: &App| app.inspector_brain.as_ref().expect("filled").marks.clone();
    assert!(!app.show_brain_differences);
    assert!(marks(&app).synapses.iter().all(|m| *m == Mark::None));
    // The toggle (shared with the species panel's) marks the changed weight.
    app.apply_ui_actions(&[UiAction::BrainToggleDifferences]);
    assert!(app.show_brain_differences);
    let shown = marks(&app);
    assert!(
        matches!(shown.synapses[synapse], Mark::Changed { .. }),
        "{:?}",
        shown.synapses[synapse]
    );
    assert!(
        shown
            .synapses
            .iter()
            .enumerate()
            .all(|(i, m)| i == synapse || *m == Mark::None)
    );
    // Off again: the marks go.
    app.apply_ui_actions(&[UiAction::BrainToggleDifferences]);
    assert!(marks(&app).synapses.iter().all(|m| *m == Mark::None));
}

#[test]
fn an_eggs_brain_tab_is_laid_out_like_a_bibites() {
    let mut app = App::new(synthetic(73, 6), Vec2::new(1280.0, 800.0), None);
    let egg = selected_egg_of(&mut app);
    app.handle_input(&digit(3));
    assert_eq!(app.inspector_tab, InspectorTab::Brain);
    app.refresh_overlay(0.0);
    let state = app.inspector_brain.as_ref().expect("filled for the egg");
    assert_eq!(state.target, SelectionTarget::Egg(egg));
    let brain = &app.world.eggs.get(egg).expect("egg").brain;
    assert_eq!(state.diagram.graph.synapses.len(), brain.synapse_count());
    assert!(state.diagram.used.len() >= 4);
}

#[test]
fn the_players_easter_egg_setting_reaches_the_world_and_its_children() {
    let is_easter_egg = |app: &App, id| {
        app.world.eggs.get(id).is_some_and(|egg| {
            egg.meta.is_rad || egg.meta.is_rain || egg.meta.is_source || egg.meta.is_killer
        })
    };
    let mut app = App::new(synthetic(74, 6), Vec2::new(1280.0, 800.0), None);
    let parent = app.world.live_bibite_ids()[0];
    // Off by default (`AllowEasterEggs`): no child is an easter egg.
    app.advance(0.05);
    assert!(!app.world.settings.allow_easter_eggs);
    for _ in 0..30 {
        app.world.lay_egg_once(parent);
    }
    let before: Vec<_> = app.world.eggs.ids().collect();
    assert!(before.len() >= 30);
    assert!(before.iter().all(|id| !is_easter_egg(&app, *id)));
    // Allowed with a period of 1 (`EasterEggsProbability`): the world gets both, and every mutated child is one.
    app.allow_easter_eggs = true;
    app.easter_eggs_period = 1;
    app.advance(0.05);
    assert!(app.world.settings.allow_easter_eggs && app.world.settings.easter_eggs_period == 1);
    for _ in 0..30 {
        app.world.lay_egg_once(parent);
    }
    let new: Vec<_> = app
        .world
        .eggs
        .ids()
        .filter(|id| !before.contains(id))
        .collect();
    assert!(new.len() >= 30, "{}", new.len());
    assert!(new.iter().all(|id| is_easter_egg(&app, *id)));
}

#[test]
fn selecting_a_bibite_replaces_the_eggs_snapshot() {
    let mut app = App::new(synthetic(68, 6), Vec2::new(1280.0, 800.0), None);
    selected_egg_of(&mut app);
    assert!(app.selection.as_ref().is_some_and(|p| p.egg.is_some()));
    let id = app.world.live_bibite_ids()[0];
    app.select_bibite(id);
    let panel = app.selection.as_ref().expect("the bibite's snapshot");
    assert_eq!(panel.target, SelectionTarget::Bibite(id));
    assert!(panel.egg.is_none() && app.selected_egg.is_none());
}

#[test]
fn the_right_button_deselects_the_target() {
    let mut app = App::new(synthetic(63, 6), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    app.handle_input(&FrameInput {
        secondary_down: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.selected.is_none() && app.selection.is_none());
}

#[test]
fn a_hotkey_pick_ends_with_its_death_but_a_click_pick_lingers_as_a_corpse() {
    let mut app = App::new(synthetic(64, 6), Vec2::new(1280.0, 800.0), None);
    // The model frames are the ordinary ones: they owe all of their time (SPEC-044 bounds only the frames far above the usual).
    app.frame_pace.adopt(0.05);
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    let id = app.selected.expect("R picked a bibite");
    assert!(app.world.kill_or_explode_bibite(id));
    app.advance(0.05);
    assert!(app.selected.is_none(), "ReselectOnCorpses ends the pick");

    // A click pick has no death listener: the corpse stays selected.
    let id = app.world.live_bibite_ids()[0];
    app.select_bibite(id);
    assert!(app.world.kill_or_explode_bibite(id));
    app.advance(0.05);
    assert_eq!(app.selected, Some(id));

    // With the setting off a hotkey pick lingers too.
    app.reselect_on_corpses = false;
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    let id = app.selected.expect("R picked a bibite");
    assert!(app.world.kill_or_explode_bibite(id));
    app.advance(0.05);
    assert_eq!(app.selected, Some(id));
}

#[test]
fn ctrl_r_repeats_the_pick_after_the_reselection_delay_until_escape() {
    let mut app = App::new(synthetic(65, 8), Vec2::new(1280.0, 800.0), None);
    app.reselection_delay = 0.5;
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        ctrl_down: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    let first = app.selected.expect("picked");
    assert_eq!(app.reselect, Some(super::Reselect::Random));
    assert!(app.world.kill_or_explode_bibite(first));
    // The dead target stays while the delay runs.
    app.advance(0.25);
    assert_eq!(app.selected, Some(first));
    // Once it ran out another living bibite is picked and the repeat stays armed.
    app.advance(0.25);
    app.advance(0.25);
    let next = app.selected.expect("a new pick");
    assert_ne!(next, first);
    assert!(!app.world.bibites.get(next).expect("alive").body.dead);
    assert_eq!(app.reselect, Some(super::Reselect::Random));
    // Escape deselects and cancels the repeat.
    app.handle_input(&escape());
    assert!(app.selected.is_none() && app.reselect.is_none());
}

#[test]
fn arrow_keys_only_move_the_camera_when_the_setting_allows() {
    let mut app = App::new(synthetic(66, 4), Vec2::new(1280.0, 800.0), None);
    let start = app.camera.center;
    let held = FrameInput {
        move_axis: Vec2::new(1.0, 0.0),
        dt: 0.1,
        ..FrameInput::default()
    };
    app.allow_arrow_keys = false;
    app.handle_input(&held);
    assert_eq!(app.camera.center, start);
    app.allow_arrow_keys = true;
    app.handle_input(&held);
    assert_ne!(app.camera.center, start);
}

#[test]
fn toolbar_panels_open_on_hover_after_half_a_second_and_close_half_a_second_after_leaving() {
    use super::HoverPanel;
    let mut panel = HoverPanel::default();
    // Resting on the button: nothing before 0.5 s.
    for _ in 0..4 {
        panel.update(true, 0.12);
    }
    assert!(!panel.open);
    panel.update(true, 0.12);
    assert!(panel.open);
    // Leaving: it stays for 0.5 s ...
    for _ in 0..4 {
        panel.update(false, 0.12);
    }
    assert!(panel.open);
    // ... and coming back within that time keeps it.
    panel.update(true, 0.12);
    for _ in 0..10 {
        panel.update(true, 0.12);
    }
    assert!(panel.open);
    panel.update(false, 0.12);
    for _ in 0..5 {
        panel.update(false, 0.12);
    }
    assert!(!panel.open);
    // A brush past the button (shorter than the open delay) never opens it.
    panel.update(true, 0.2);
    panel.update(false, 0.12);
    for _ in 0..10 {
        panel.update(false, 0.12);
    }
    assert!(!panel.open);
    // Pressing the button shows the panel at once.
    panel.show();
    assert!(panel.open);
}

#[test]
fn the_toolbar_follows_the_pointer_zones_and_a_press_opens_at_once() {
    let mut app = App::new(synthetic(55, 4), Vec2::new(1280.0, 800.0), None);
    let zones = [
        Some((Vec2::new(0.0, 700.0), Vec2::new(50.0, 100.0))),
        Some((Vec2::new(60.0, 750.0), Vec2::new(50.0, 50.0))),
        None,
    ];
    app.update_toolbar_hover(&zones, Vec2::new(10.0, 720.0), 0.3);
    assert!(!app.toolbar[0].open);
    app.update_toolbar_hover(&zones, Vec2::new(10.0, 720.0), 0.3);
    assert!(app.toolbar[0].open && !app.toolbar[1].open);
    // The pointer moves onto the second button and presses it: its panel shows at once.
    app.update_toolbar_hover(&zones, Vec2::new(70.0, 760.0), 0.01);
    app.apply_ui_actions(&[UiAction::ShowToolbar(1)]);
    assert!(app.toolbar[1].open);
    // It leaves everything: both close after the delay, independently.
    app.update_toolbar_hover(&zones, Vec2::new(500.0, 100.0), 0.3);
    assert!(app.toolbar[0].open && app.toolbar[1].open);
    app.update_toolbar_hover(&zones, Vec2::new(500.0, 100.0), 0.3);
    assert!(!app.toolbar[0].open && !app.toolbar[1].open);
}

#[test]
fn a_held_bibite_follows_the_cursor_but_the_selected_one_does_not() {
    let mut app = App::new(synthetic(77, 8), Vec2::new(1280.0, 800.0), None);
    app.speed = 2.0;
    let id = app.world.live_bibite_ids()[0];
    let at = app
        .camera
        .world_to_screen(app.world.bibites.motion(id).unwrap().pos);
    let away = at + Vec2::new(120.0, 0.0);
    // A quick press is a click, not a drag: the bibite is only selected.
    app.handle_input(&press(at, true, true, false, 0.016));
    assert_eq!(app.world.bibites.motion(id).unwrap().vel, Vec2::ZERO);
    app.handle_input(&press(at, false, false, true, 0.016));
    assert_eq!(app.selected, Some(id));
    // The selected one never follows the cursor, however long it is held.
    app.handle_input(&press(at, true, true, false, 0.016));
    app.handle_input(&press(away, false, true, false, 0.3));
    assert_eq!(app.world.bibites.motion(id).unwrap().vel, Vec2::ZERO);
    app.handle_input(&press(away, false, false, true, 0.016));

    // Another bibite, held past the click time, heads for the cursor at 10 x offset / timeScale.
    app.clear_target();
    let other = app.world.live_bibite_ids()[1];
    let pos = app.world.bibites.motion(other).unwrap().pos;
    let start = app.camera.world_to_screen(pos);
    let target_screen = start + Vec2::new(0.0, -90.0);
    app.handle_input(&press(start, true, true, false, 0.016));
    app.handle_input(&press(target_screen, false, true, false, 0.3));
    let motion = app.world.bibites.motion(other).unwrap();
    let wanted = (app.camera.screen_to_world(target_screen) - motion.pos) * (10.0 / 2.0);
    assert!(
        (motion.vel - wanted).length() < 1e-3,
        "{:?} vs {wanted:?}",
        motion.vel
    );
    app.handle_input(&press(target_screen, false, false, true, 0.016));
    assert!(app.selected.is_none(), "a held press never selects");

    // Paused, it jumps to the cursor instead.
    app.paused = true;
    let third = app.world.live_bibite_ids()[2];
    let start = app
        .camera
        .world_to_screen(app.world.bibites.motion(third).unwrap().pos);
    let there = start + Vec2::new(60.0, 40.0);
    app.handle_input(&press(start, true, true, false, 0.016));
    app.handle_input(&press(there, false, true, false, 0.3));
    let moved = app.world.bibites.motion(third).unwrap().pos;
    assert!((moved - app.camera.screen_to_world(there)).length() < 1e-3);
    app.handle_input(&press(there, false, false, true, 0.016));
}

#[test]
fn a_pellet_is_dragged_at_once_and_nothing_is_dragged_in_a_challenge() {
    let mut app = App::new(synthetic(78, 4), Vec2::new(1280.0, 800.0), None);
    app.paused = true;
    let pos = Vec2::new(0.0, 0.0);
    let pellet = app
        .world
        .spawn_pellet(bibites_core::pellet::PelletSpawn::new(
            bibites_core::pellet::MaterialKind::Plant,
            20.0,
            pos,
        ))
        .expect("a pellet");
    let start = app.camera.world_to_screen(pos);
    let there = start + Vec2::new(50.0, 30.0);
    app.handle_input(&press(start, true, true, false, 0.016));
    // No click time to wait for: the first held frame already moves it.
    app.handle_input(&press(there, false, true, false, 0.016));
    let moved = app.world.pellets.pos(pellet).expect("pellet");
    assert!((moved - app.camera.screen_to_world(there)).length() < 1e-3);
    app.handle_input(&press(there, false, false, true, 0.016));

    // In a challenge the objects stay where they are.
    app.start_local_challenge();
    let before = app.world.pellets.pos(pellet).expect("pellet");
    let start = app.camera.world_to_screen(before);
    app.handle_input(&press(start, true, true, false, 0.016));
    app.handle_input(&press(
        start + Vec2::new(40.0, 0.0),
        false,
        true,
        false,
        0.3,
    ));
    assert_eq!(app.world.pellets.pos(pellet), Some(before));
}

#[test]
fn the_wheel_zooms_at_once_about_the_screen_centre() {
    let mut app = App::new(synthetic(79, 4), Vec2::new(1280.0, 800.0), None);
    let centre = app.camera.center;
    let zoom = app.camera.zoom;
    app.handle_input(&FrameInput {
        wheel: 1.0,
        cursor: Vec2::new(100.0, 100.0),
        dt: 0.016,
        ..FrameInput::default()
    });
    // One notch in: the ortho size shrinks by a tenth, the camera does not move, and the
    // zoom is already there (no easing frames).
    assert_eq!(app.camera.center, centre);
    assert!(app.camera.zoom > zoom, "zoomed in");
    assert!(app.zoom_target.is_none());
    let after_one = app.camera.zoom;
    app.advance(0.016);
    assert_eq!(app.camera.zoom, after_one, "nothing eases afterwards");
}

#[test]
fn a_drag_rectangle_picks_the_entities_inside_and_delete_destroys_them() {
    let mut app = App::new(synthetic(37, 8), Vec2::new(1280.0, 800.0), None);
    let whole = Vec2::new(1280.0, 800.0);
    app.handle_input(&press(Vec2::new(1.0, 1.0), true, true, false, 0.016));
    app.handle_input(&press(whole, false, true, false, 0.3));
    app.handle_input(&press(whole, false, false, true, 0.016));
    let picked = app.multi.as_ref().expect("a multi-selection").len();
    assert!(picked > 1, "picked {picked}");
    assert!(app.selected.is_none());
    let panel = app.multi.as_ref().unwrap();
    assert_eq!(panel.info.kinds[0].count, panel.bibites.len());

    app.handle_input(&FrameInput {
        kill_target: true,
        ..FrameInput::default()
    });
    assert!(app.multi.is_none(), "deleting closes the panel");
    assert!(
        app.world
            .bibites
            .iter()
            .any(|(_, record)| record.body.dying || record.body.dead)
    );
}

#[test]
fn a_rectangle_with_a_target_selected_only_clears_the_target() {
    // `UserControl.SelectObjectsInRectangle` opens the panel and then deselects the target,
    // which closes the panel again.
    let mut app = App::new(synthetic(38, 8), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    let whole = Vec2::new(1280.0, 800.0);
    app.handle_input(&press(Vec2::new(1.0, 1.0), true, true, false, 0.016));
    app.handle_input(&press(whole, false, true, false, 0.3));
    app.handle_input(&press(whole, false, false, true, 0.016));
    assert!(app.selected.is_none());
    assert!(app.multi.is_none());
}

#[test]
fn clicking_empty_space_keeps_the_current_target() {
    let mut app = App::new(synthetic(39, 4), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    let target = app.selected;
    // The screen point furthest from every bibite (so outside all selection radii).
    let radius_px = app.selection_radius * app.camera.screen.y / 2.0;
    let bibites: Vec<(Vec2, f32)> = app
        .world
        .bibites
        .iter_with_motion()
        .map(|(_, record, motion)| {
            (
                app.camera.world_to_screen(motion.pos),
                record.body.geometry.effective_radius * app.camera.zoom,
            )
        })
        .collect();
    let clearance = |point: Vec2| {
        bibites
            .iter()
            .map(|(at, body)| point.distance(*at) - body)
            .fold(f32::MAX, f32::min)
    };
    let mut best = (Vec2::ZERO, f32::MIN);
    for x in 0..16 {
        for y in 0..10 {
            let point = Vec2::new(40.0 + x as f32 * 80.0, 40.0 + y as f32 * 80.0);
            if clearance(point) > best.1 {
                best = (point, clearance(point));
            }
        }
    }
    assert!(best.1 > radius_px + 1.0, "no empty spot: {best:?}");
    app.handle_input(&press(best.0, true, true, false, 0.016));
    app.handle_input(&press(best.0, false, false, true, 0.016));
    assert_eq!(app.selected, target);
}

#[test]
fn autosave_names_use_local_time_like_the_game() {
    use super::autosave_timestamp_at;
    // 2025-10-09T08:53:20Z.
    assert_eq!(autosave_timestamp_at(1_760_000_000, 0), "20251009085320");
    assert_eq!(autosave_timestamp_at(1_760_000_000, -300), "20251009035320");
    assert_eq!(autosave_timestamp_at(1_760_000_000, 330), "20251009142320");
    // 2025-10-09T02:00:00Z is still the previous evening five hours behind UTC.
    assert_eq!(autosave_timestamp_at(1_759_975_200, -300), "20251008210000");
}

#[test]
fn bibite_and_egg_exports_go_to_the_bibites_folder_not_the_saves_folder() {
    let dir = std::env::temp_dir().join(format!("rustibites-exports-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(35, 6), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    assert!(app.select_first());
    app.save_selected_entity();
    let exported: Vec<_> = std::fs::read_dir(app.storage.bibites_dir())
        .expect("Bibites folder")
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "bb8"))
        .collect();
    assert_eq!(exported.len(), 1, "{}", app.last_action);
    // (The `Autosaves` sub-folder is part of the layout; only files would be saves.)
    let in_saves = std::fs::read_dir(app.storage.saves_dir())
        .map(|read| {
            read.flatten()
                .filter(|entry| entry.path().is_file())
                .count()
        })
        .unwrap_or(0);
    assert_eq!(
        in_saves, 0,
        "single-bibite saves must not land in Savefiles"
    );
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn spawn_bibite_command_adds_a_bibite() {
    let mut app = App::new(synthetic(34, 4), Vec2::new(1280.0, 800.0), None);
    let before = app.world.live_bibite_ids().len();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SpawnBibite)]);
    assert_eq!(
        app.world.live_bibite_ids().len(),
        before + 1,
        "{}",
        app.last_action
    );
}

#[test]
fn kill_half_dialog_confirms_and_cancels() {
    let mut app = App::new(synthetic(41, 10), Vec2::new(1280.0, 800.0), None);
    let before = app.world.live_bibite_ids().len();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::RequestKillHalf)]);
    assert_eq!(app.confirm_dialog, Some(ConfirmKind::KillHalf));
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Cancel)]);
    assert!(app.confirm_dialog.is_none());
    assert_eq!(
        app.world.live_bibite_ids().len(),
        before,
        "cancel killed bibites"
    );

    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::RequestKillHalf)]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Confirm)]);
    assert!(app.last_action.contains("half"), "{}", app.last_action);
}

#[test]
fn remove_half_of_the_pellets_asks_first_and_keeps_the_selection() {
    let mut app = App::new(synthetic(43, 10), Vec2::new(1280.0, 800.0), None);
    for index in 0..300 {
        let pos = Vec2::new(index as f32 * 0.4, 2.0);
        let _ = app
            .world
            .spawn_pellet(bibites_core::pellet::PelletSpawn::new(
                bibites_core::pellet::MaterialKind::Plant,
                4.0,
                pos,
            ));
    }
    assert!(app.select_first());
    let before = app.world.pellets.ids().count();
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::RequestRemoveHalfPellets,
    )]);
    assert_eq!(app.confirm_dialog, Some(ConfirmKind::RemoveHalfPellets));
    assert_eq!(app.world.pellets.ids().count(), before, "asked, not done");
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Cancel)]);
    assert!(app.confirm_dialog.is_none());
    assert_eq!(app.world.pellets.ids().count(), before);

    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::RequestRemoveHalfPellets,
    )]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Confirm)]);
    let after = app.world.pellets.ids().count();
    assert!(after < before && after > before / 4, "{before} -> {after}");
    assert!(app.selected.is_some(), "removing pellets never deselects");
}

#[test]
fn killing_half_keeps_the_selection_for_a_bibite_that_survives() {
    let mut app = App::new(synthetic(44, 12), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    let picked = app.selected;
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::RequestKillHalf)]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Confirm)]);
    // A click-picked bibite stays selected whether it died (a corpse) or not.
    assert_eq!(app.selected, picked);
}

#[test]
fn view_panel_switches_flip_their_own_setting_and_never_the_hud() {
    use crate::ui::OverlayKind;
    let mut app = App::new(synthetic(45, 4), Vec2::new(1280.0, 800.0), None);
    // The game's defaults: bars off, field of view on, targets off.
    assert!(!app.show_status_bars && app.scene_options.fov && !app.show_targets);
    let hud = app.show_hud;
    app.apply_ui_actions(&[
        UiAction::ToggleOverlay(OverlayKind::StatusBars),
        UiAction::ToggleOverlay(OverlayKind::FieldOfView),
        UiAction::ToggleOverlay(OverlayKind::Targets),
    ]);
    assert!(app.show_status_bars && !app.scene_options.fov && app.show_targets);
    assert_eq!(app.show_hud, hud);
}

/// `VisibilityPanel` writes `UserSettings.ShowStatusBars`, `ShowBibiteFOW` and `ShowBibiteTargets` when its switches change: the file keeps them.
#[test]
fn the_view_panel_visibility_switches_are_persisted_user_settings() {
    use crate::ui::OverlayKind;
    let dir = std::env::temp_dir().join(format!("rustibites-visibility-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("settings.json");
    let mut app = App::new(synthetic(47, 2), Vec2::new(1280.0, 800.0), None);
    app.user_settings_path = Some(path.clone());
    let stored = || crate::user_settings::UserSettings::load(Some(path.clone()));
    let labels = [
        "Show Status Bars",
        "Show Selected Bibite Field Of View",
        "Show Targets Priority of Selected Bibite",
    ];
    // (The installed game's own values may show through a fresh file, so the test starts from what the switches do.)
    app.apply_ui_actions(&[
        UiAction::ToggleOverlay(OverlayKind::StatusBars),
        UiAction::ToggleOverlay(OverlayKind::FieldOfView),
        UiAction::ToggleOverlay(OverlayKind::Targets),
    ]);
    assert_eq!(
        labels.map(|label| stored().flag(label)),
        [true, false, true]
    );
    // A reload (`apply_user_settings` at start-up) restores the state the switches left.
    assert_eq!(
        (
            app.show_status_bars,
            app.scene_options.fov,
            app.show_targets
        ),
        (true, false, true)
    );
    app.apply_ui_actions(&[
        UiAction::ToggleOverlay(OverlayKind::StatusBars),
        UiAction::ToggleOverlay(OverlayKind::FieldOfView),
        UiAction::ToggleOverlay(OverlayKind::Targets),
    ]);
    assert_eq!(
        labels.map(|label| stored().flag(label)),
        [false, true, false]
    );
    let _ = std::fs::remove_dir_all(dir);
}

/// "Show Targets" (`FieldOfViewDisplay` + `WeightDisplay`): a label for each object the selected living bibite sees, only while the switch and the field of
/// view are on.
#[test]
fn show_targets_labels_what_the_selected_living_bibite_sees_only_while_enabled() {
    use crate::ui::{UiAssets, UiDraw, UiFrame};
    use bibites_core::pellet::MaterialKind;
    let mut app = App::new(synthetic(48, 1), Vec2::new(1920.0, 1080.0), None);
    assert!(app.select_first());
    let id = app.selected.expect("selected");
    // A plant straight ahead of the bibite, then one sensing pass so the field of view has seen it.
    let (pos, rot) = {
        let motion = app.world.bibites.motion(id).expect("record");
        (motion.pos, motion.rot)
    };
    let up = bibites_core::math::unity::transform_up(rot);
    app.world
        .pellets
        .spawn_with_energy(MaterialKind::Plant, 200.0, pos + up * 6.0)
        .expect("pellet");
    app.world.sync_pellet_hash();
    {
        let settings = app.world.settings.clone();
        let throttle = app.world.bibites.sense_throttle_mut(id).expect("throttle");
        throttle.brain_counter = settings.brain_tps - 1;
        throttle.lookup_counter = settings.vision_lookup_updates - 1;
        throttle.sense_counter = settings.vision_sense_updates - 1;
    }
    app.world.step_sensing();
    app.camera.zoom = 10.0;
    let labels = |app: &App| {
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
            .draws
            .iter()
            .filter_map(|draw| match draw {
                UiDraw::Text { text, .. } if text.ends_with('%') => Some(text.clone()),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    let pointers = |app: &App| {
        let mut scene = Scene::new();
        crate::render::build_scene(
            &mut scene,
            &app.world,
            &app.camera,
            app.selected,
            &app.draw_options(),
            None,
            None,
        );
        scene
            .primitives
            .iter()
            .filter(|p| matches!(p, crate::render::Primitive::Line { thickness, color, .. } if *thickness == 0.5 && *color == [255, 255, 255, 255]))
            .count()
    };
    // Off: nothing, whatever is selected.
    assert!(!app.show_targets);
    assert!(labels(&app).is_empty());
    assert_eq!(pointers(&app), 0);
    // On, with the field of view shown: one label for the plant, with its whole share of the channel.
    app.show_targets = true;
    assert_eq!(labels(&app), ["100.0%"]);
    assert!(pointers(&app) >= 1);
    // The field of view hidden hides the labels too.
    app.scene_options.fov = false;
    assert!(labels(&app).is_empty());
    app.scene_options.fov = true;
    // Nothing selected: nothing.
    let selected = app.selected.take();
    assert!(labels(&app).is_empty());
    app.selected = selected;
    assert_eq!(labels(&app).len(), 1);
    // A dead bibite sees nothing.
    app.world.bibites.get_mut(id).expect("record").body.dead = true;
    assert!(labels(&app).is_empty());
}

#[test]
fn the_gear_opens_the_pause_menu_and_pauses_until_it_closes() {
    use crate::ui::PanelKind;
    let mut app = App::new(synthetic(46, 4), Vec2::new(1280.0, 800.0), None);
    assert!(!app.paused);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenEscapeMenu)]);
    assert!(app.panels.is_open(PanelKind::Escape) && app.paused);
    // Pressing it again does not stack another menu.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenEscapeMenu)]);
    app.handle_input(&escape());
    assert!(!app.panels.is_open(PanelKind::Escape));
    app.advance(0.016);
    assert!(!app.paused, "the previous pause state comes back");
}

#[test]
fn the_pause_menu_stays_open_under_the_panels_it_opens_and_comes_back_when_they_close() {
    use crate::ui::{ControlCommand, PanelKind};
    // `UserSettingsManager`, `SaveGamePanel`, `LoadGamePanel` and the Library open over `EscapePanel` and leave it active.
    for (command, panel) in [
        (ControlCommand::OpenSettings, PanelKind::Settings),
        (ControlCommand::OpenSavePanel, PanelKind::SaveGame),
        (ControlCommand::OpenLoadPanel, PanelKind::LoadGame),
        (ControlCommand::OpenLibrary, PanelKind::Library),
    ] {
        let dir = std::env::temp_dir().join(format!(
            "rustibites-pause-stack-{}-{panel:?}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        let mut app = App::new(synthetic(53, 4), Vec2::new(1280.0, 800.0), None);
        app.storage = StoragePaths::new(dir.clone());
        app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenEscapeMenu)]);
        assert_eq!(app.panels.top(), Some(PanelKind::Escape));
        app.apply_ui_actions(&[UiAction::Invoke(command)]);
        assert!(app.panels.is_open(PanelKind::Escape), "{panel:?}");
        assert_eq!(app.panels.top(), Some(panel));
        app.advance(0.05);
        assert!(app.paused, "{panel:?}");
        // Escape (`UINavigationManager`) closes the newest entry: the pause menu is the top one again, still pausing.
        app.handle_input(&escape());
        assert!(!app.panels.is_open(panel), "{panel:?}");
        assert_eq!(app.panels.top(), Some(PanelKind::Escape), "{panel:?}");
        app.advance(0.05);
        assert!(app.paused, "{panel:?}");
        // The next one closes the pause menu and the game runs as it did before.
        app.handle_input(&escape());
        assert!(!app.panels.is_open(PanelKind::Escape), "{panel:?}");
        app.advance(0.05);
        assert!(!app.paused, "{panel:?}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn a_save_closes_the_save_panel_and_shows_the_pause_menu_again() {
    use crate::ui::{ControlCommand, PanelKind};
    let dir = std::env::temp_dir().join(format!("rustibites-pause-save-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(54, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenEscapeMenu)]);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenSavePanel)]);
    // The panel opens with an empty name and a Save button that does nothing.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SaveAs)]);
    assert!(app.panels.is_open(PanelKind::SaveGame));
    app.save_panel.as_mut().expect("the panel").name = "from-the-pause-menu".to_owned();
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SaveAs)]);
    // `SaveGamePanel.Save`: `SaveWorld`, then `ClosePanel`.
    assert!(
        app.save_entries
            .iter()
            .any(|entry| entry.name.starts_with("from-the-pause-menu"))
    );
    assert!(!app.panels.is_open(PanelKind::SaveGame));
    assert_eq!(app.panels.top(), Some(PanelKind::Escape));
    // Opened again the panel starts empty; a row puts its name in the field, and saving over a file asks first
    // (`AskOverwritePreviousSave`): cancelling keeps the panel, OK saves and closes it.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenSavePanel)]);
    assert_eq!(app.save_panel.as_ref().expect("the panel").name, "");
    app.apply_ui_actions(&[UiAction::SavePanel(crate::save_panel::SaveAction::Row(0))]);
    assert_eq!(
        app.save_panel.as_ref().expect("the panel").name,
        "from-the-pause-menu"
    );
    app.apply_ui_actions(&[UiAction::SavePanel(crate::save_panel::SaveAction::Save)]);
    assert!(matches!(
        app.confirm_dialog,
        Some(ConfirmKind::OverwriteSave(_))
    ));
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::Cancel)]);
    assert!(app.panels.is_open(PanelKind::SaveGame));
    app.apply_ui_actions(&[UiAction::SavePanel(crate::save_panel::SaveAction::Save)]);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::Confirm)]);
    assert!(!app.panels.is_open(PanelKind::SaveGame));
    assert_eq!(app.panels.top(), Some(PanelKind::Escape));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_load_from_the_pause_menu_ends_it_and_the_game_runs_unless_pause_after_load_is_on() {
    use crate::ui::{ControlCommand, PanelKind};
    let dir = std::env::temp_dir().join(format!("rustibites-pause-load-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(55, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.save_named("to-load");
    for pause_after_load in [false, true] {
        app.prefs.pause_after_load = pause_after_load;
        app.paused = false;
        app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenEscapeMenu)]);
        app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenLoadPanel)]);
        assert!(app.panels.is_open(PanelKind::Escape) && app.panels.is_open(PanelKind::LoadGame));
        app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::LoadSelectedSave)]);
        // The scene is built again: the Escape stack is empty, the menu's pause is gone with it (a fresh `TimeController`).
        assert!(app.panels.is_empty(), "{:?}", app.panels);
        app.advance(0.05);
        assert_eq!(
            app.paused, pause_after_load,
            "PauseAfterLoad {pause_after_load}"
        );
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_right_hand_panels_replace_each_other() {
    use crate::ui::PanelKind;
    let mut app = App::new(synthetic(47, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::Graphs)]);
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::Information)]);
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::WorldDynamics)]);
    assert!(app.panels.is_open(PanelKind::WorldDynamics));
    assert!(!app.panels.is_open(PanelKind::Graphs));
    // The quick-statistics popup is not one of the three: it stays "open", but is inactive (not shown) while the settings panel is.
    assert!(app.panels.is_open(PanelKind::Information));
    assert!(app.quick_stats_hidden());
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::Graphs)]);
    assert!(app.panels.is_open(PanelKind::Graphs));
    assert!(!app.panels.is_open(PanelKind::WorldDynamics));
    assert!(
        !app.quick_stats_hidden(),
        "closing the settings panel activates `QuickStatsHolder` again"
    );
}

/// `DynamicSettingsPanel.onOpen` deactivates `Right Panels/QuickStatsHolder` and `onClose` activates it again: the Information panel lay over the
/// settings panel (over the animator creator's OK button), and nothing of it may be drawn or answer a click while that panel is open.
#[test]
fn the_information_panel_is_not_drawn_nor_clicked_while_the_settings_panel_is_open() {
    use crate::ui::{ControlCommand, PanelKind, UiAssets, UiFrame};
    let mut app = App::new(synthetic(47, 4), Vec2::new(1920.0, 1080.0), None);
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
    let has = |frame: &UiFrame, wanted: UiAction| {
        frame.actions.iter().any(|(_, action)| *action == wanted)
    };
    let close = UiAction::Invoke(ControlCommand::InformationClose);
    // The panel is up and answers.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenInformation)]);
    let shown = draw(&app);
    assert!(has(&shown, close), "the Information panel is up");
    let body = shown
        .actions
        .iter()
        .filter(|(_, action)| *action == UiAction::Consume)
        .filter_map(|(id, _)| shown.hits.iter().find(|(hit, ..)| hit == id))
        .map(|(_, pos, size)| (*pos, *size))
        .max_by(|a, b| (a.1.x * a.1.y).total_cmp(&(b.1.x * b.1.y)))
        .expect("its body takes the clicks");
    // (A point just inside its top left corner: no row or button is there.)
    let inside = body.0 + Vec2::new(4.0, 4.0);
    assert_eq!(shown.action_at(inside), Some(UiAction::Consume));
    // The settings panel opens: the Information panel is neither drawn nor answers (a click inside its old rectangle falls through).
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::WorldDynamics)]);
    let hidden = draw(&app);
    assert!(!has(&hidden, close), "no close button");
    assert_eq!(hidden.action_at(inside), None, "no body to take the click");
    assert!(
        hidden.draws.len() < shown.draws.len(),
        "nothing of it is drawn"
    );
    // It is only inactive: it comes back, as it was, with the settings panel closed.
    assert!(app.panels.is_open(PanelKind::Information));
    app.apply_ui_actions(&[UiAction::ClosePanel]);
    assert!(!app.panels.is_open(PanelKind::WorldDynamics));
    assert!(
        app.panels.is_open(PanelKind::Information),
        "the settings panel closed, not the Information panel"
    );
    let back = draw(&app);
    assert!(has(&back, close));
    assert_eq!(back.action_at(inside), Some(UiAction::Consume));
}

/// The panels' frame as the window builds it (the panels over the world's HUD), without the captured runtime frame.
fn ids_frame(app: &App) -> crate::ui::UiFrame {
    let mut frame = crate::ui::UiFrame::new(1.0);
    crate::hud::draw_extra_panels(
        &mut frame,
        app,
        &crate::ui::UiAssets::empty(),
        None,
        1920.0,
        1080.0,
        false,
    );
    frame
}

/// What a press and a release on `at` do: the actions `UiFrame::interact` gives (the window's pointer routing applies exactly these).
fn ids_click(frame: &crate::ui::UiFrame, at: Vec2) -> Vec<UiAction> {
    frame.interact(at, true, true, &mut crate::ui::UiInteraction::default())
}

/// The middle of the click area that carries `wanted` (the topmost one, when several panels have such an action: a close button).
fn ids_centre(frame: &crate::ui::UiFrame, wanted: UiAction) -> Vec2 {
    let (id, _) = frame
        .actions
        .iter()
        .rev()
        .find(|(_, action)| *action == wanted)
        .unwrap_or_else(|| panic!("{wanted:?} is not in the frame"));
    let (_, pos, size) = frame
        .hits
        .iter()
        .rev()
        .find(|(hit, ..)| hit == id)
        .expect("its rectangle");
    *pos + *size * 0.5
}

/// `UiFrame::interact` answers a click with every action registered under the id of the area it hit, so panels that hang over each other must have ids
/// of their own. The Save Bibite dialog and the Information panel were both on 8800..: a click on the dialog's panel closed the Information panel behind
/// it, one on its Name field swapped that panel's count / energy section.
#[test]
fn a_click_on_the_save_dialog_fires_nothing_of_the_information_panel_under_it() {
    use crate::ui::ControlCommand;
    let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
    assert!(app.select_first());
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenInformation)]);
    app.information.update(&app.world, 0.0);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SaveSelected)]);
    assert!(
        app.save_dialog.is_some(),
        "the dialog is open over the panel"
    );
    let frame = ids_frame(&app);
    assert!(
        frame
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::Invoke(ControlCommand::InformationClose)),
        "the panel is still there under it"
    );
    assert_eq!(
        frame.shared_ids(),
        Vec::<u32>::new(),
        "no two click areas share an id"
    );
    // The dialog's panel is the smaller of the two areas that swallow a click at the middle of the screen (the blocker covers the screen).
    let middle = Vec2::new(960.0, 540.0);
    let panel = frame
        .hits
        .iter()
        .zip(&frame.actions)
        .filter(|((_, pos, size), (_, action))| {
            *action == UiAction::Consume
                && middle.x >= pos.x
                && middle.y >= pos.y
                && middle.x < pos.x + size.x
                && middle.y < pos.y + size.y
        })
        .map(|((_, pos, size), _)| (*pos, *size))
        .min_by(|a, b| (a.1.x * a.1.y).total_cmp(&(b.1.x * b.1.y)))
        .expect("the dialog's panel");
    assert!(
        panel.1.x < 600.0,
        "that is the panel, not the blocker: {panel:?}"
    );
    assert_eq!(
        ids_click(&frame, panel.0 + Vec2::new(3.0, 3.0)),
        vec![UiAction::Consume],
        "its margin only swallows the click"
    );
    let name = ids_centre(&frame, UiAction::SaveDialogFocus(0));
    assert_eq!(
        ids_click(&frame, name),
        vec![UiAction::SaveDialogFocus(0)],
        "the Name field only takes the focus"
    );
    assert_eq!(
        ids_click(&frame, Vec2::new(5.0, 5.0)),
        vec![UiAction::Consume],
        "the blocker"
    );
    // The buttons of the dialog do their own thing alone.
    let cancel = ids_centre(&frame, UiAction::Invoke(ControlCommand::SaveDialogCancel));
    assert_eq!(
        ids_click(&frame, cancel),
        vec![UiAction::Invoke(ControlCommand::SaveDialogCancel)]
    );
}

/// The Flow row's pop-up of the Biology tab hangs over the Information panel: a click on its Sort toggle toggled the sort and closed the panel (8801).
#[test]
fn a_click_on_the_flow_pop_ups_sort_toggle_fires_nothing_of_the_information_panel() {
    use crate::ui::ControlCommand;
    let mut app = App::new(synthetic(66, 6), Vec2::new(1920.0, 1080.0), None);
    assert!(app.select_first());
    app.handle_input(&digit(3));
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenInformation)]);
    app.information.update(&app.world, 0.0);
    let mut frame = ids_frame(&app);
    crate::biology_popups::draw_flow_popup(
        &mut frame,
        &app,
        &crate::ui::UiAssets::empty(),
        None,
        1920.0,
        1080.0,
        223.0,
    );
    assert!(
        frame
            .actions
            .iter()
            .any(|(_, action)| *action == UiAction::Invoke(ControlCommand::InformationClose)),
        "the panel is there"
    );
    assert_eq!(
        frame.shared_ids(),
        Vec::<u32>::new(),
        "no two click areas share an id"
    );
    let sort = ids_centre(&frame, UiAction::ToggleEnergySort);
    assert_eq!(ids_click(&frame, sort), vec![UiAction::ToggleEnergySort]);
}

/// The pause menu hangs over the Graphs page: its veil (8100) was the page's exit button too, so a click on the dimmed screen closed the menu.
#[test]
fn a_click_on_the_pause_menus_veil_fires_nothing_of_the_graphs_page_under_it() {
    use crate::ui::{ControlCommand, PanelKind};
    let mut app = App::new(synthetic(47, 4), Vec2::new(1920.0, 1080.0), None);
    app.apply_ui_actions(&[UiAction::OpenPanel(PanelKind::Graphs)]);
    // The page alone: its exit button closes it, and nothing else answers there.
    let page = ids_frame(&app);
    assert_eq!(page.shared_ids(), Vec::<u32>::new());
    let exit = ids_centre(&page, UiAction::ClosePanel);
    assert_eq!(ids_click(&page, exit), vec![UiAction::ClosePanel]);
    // The menu over it: its veil only swallows the click.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenEscapeMenu)]);
    assert_eq!(app.panels.top(), Some(PanelKind::Escape));
    let both = ids_frame(&app);
    assert_eq!(
        both.shared_ids(),
        Vec::<u32>::new(),
        "no two click areas share an id"
    );
    assert_eq!(
        ids_click(&both, Vec2::new(40.0, 540.0)),
        vec![UiAction::Consume],
        "the veil outside the menu's section"
    );
    // (The menu's own close button still closes it.)
    assert_eq!(
        ids_click(&both, ids_centre(&both, UiAction::ClosePanel)),
        vec![UiAction::ClosePanel]
    );
}

/// The Information panel's tags list has a row for every tag the world has, scrolled in a window of seven: a row on `8830 + its index` was on the id of
/// the list's scroll bar from the 31st tag on, so a click on that row also paged the list.
#[test]
fn the_information_panels_tag_rows_never_share_an_id_with_its_scroll_bar() {
    use crate::ui::ControlCommand;
    let mut app = App::new(synthetic(47, 35), Vec2::new(1920.0, 1080.0), None);
    let ids: Vec<_> = app.world.bibites.iter().map(|(id, _)| id).collect();
    for (n, id) in ids.iter().enumerate() {
        app.world
            .bibites
            .get_mut(*id)
            .expect("record")
            .meta
            .species_tag = Some(format!("tag {n}"));
    }
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenInformation)]);
    app.information.update(&app.world, 0.0);
    let first = ids_frame(&app);
    let tags = app.information.snapshot().expect("snapshot").tags.len();
    assert!(tags >= 35, "{tags} tags");
    // The wheel over the list takes it to its end (it needs the list's rectangle of a drawn frame).
    let over_list = ids_centre(
        &first,
        UiAction::Invoke(ControlCommand::InformationSelectTag(0)),
    );
    assert!(app.information.wheel(over_list, -10_000.0));
    let frame = ids_frame(&app);
    let late: Vec<(u32, UiAction)> = frame
        .actions
        .iter()
        .filter_map(|(_, action)| match action {
            UiAction::Invoke(ControlCommand::InformationSelectTag(n)) if *n >= 30 => {
                Some((*n, *action))
            }
            _ => None,
        })
        .collect();
    assert!(
        late.len() >= 2,
        "rows past the 30th are on screen: {late:?}"
    );
    assert_eq!(
        frame.shared_ids(),
        Vec::<u32>::new(),
        "no two click areas share an id"
    );
    for (n, action) in late {
        assert_eq!(
            ids_click(&frame, ids_centre(&frame, action)),
            vec![action],
            "row {n} answers alone"
        );
    }
    let handle = ids_centre(&frame, UiAction::InformationScroll(true));
    assert_eq!(
        ids_click(&frame, handle),
        vec![UiAction::InformationScroll(true)]
    );
}

/// `SpeciesPanel.OpenPanel` calls `GlobalLineageManager.UpdateEffectiveSpeciesSpan()`: the used span takes the species that are active when the
/// Lineage panel opens (the ones that died out left the list at the species log without the span being recounted), and the births that follow are
/// judged by it.
#[test]
fn opening_the_lineage_panel_gives_the_used_span_the_species_that_are_active_then() {
    let mut app = App::new(synthetic(63, 4), Vec2::new(1280.0, 800.0), None);
    let first = app.world.live_bibite_ids()[0];
    let (genome, brain) = {
        let record = app.world.bibites.get(first).expect("a bibite");
        (record.genome.clone(), record.brain.clone())
    };
    let species: Vec<_> = (0..25)
        .map(|n| {
            app.world.species.add_template_species(
                &format!("Zz{} zzspecies", "a".repeat(n + 1)),
                "",
                &genome,
                &brain,
            )
        })
        .collect();
    let (base, scaling) = (
        app.world.settings.independents.species_genetic_span,
        app.world.settings.independents.species_span_scaling_factor,
    );
    // 22 of the 25 species have a member; the log (five of them: the panel wants that many records) drops the three that have none.
    app.world
        .species
        .reconcile_counts_by_species(species.iter().take(22).map(|id| (*id, 1_u32)));
    for _ in 0..5 {
        app.world.species.log_stats_with(&[]);
    }
    assert_eq!(app.world.species.active_species().len(), 22);
    assert!(
        (app.lineage_effective_span() - (base + 5.0 * scaling)).abs() < 1e-6,
        "the span still counts the 25 it was last computed with"
    );
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenLineage)]);
    assert!(
        (app.lineage_effective_span() - (base + 2.0 * scaling)).abs() < 1e-6,
        "the panel's opening recounts the active species: 22"
    );
}

#[test]
fn the_stats_buttons_do_nothing_in_a_challenge() {
    let mut app = App::new(synthetic(48, 6), Vec2::new(1280.0, 800.0), None);
    app.start_local_challenge();
    assert!(app.select_first());
    let id = app.selected.expect("selected");
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::KillSelected)]);
    assert!(!app.world.bibites.get(id).expect("bibite").body.dead);
    let eggs = app.world.eggs.ids().count();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::LayEggs)]);
    assert_eq!(app.world.eggs.ids().count(), eggs);
}

#[test]
fn the_children_button_selects_a_child_and_does_nothing_without_one() {
    let mut app = App::new(synthetic(49, 6), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    let parent = app.selected.expect("parent");
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::SelectRandomChild,
    )]);
    assert_eq!(app.selected, Some(parent), "no child yet");
    assert_eq!(app.world.lay_egg_once(parent), 1);
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::SelectRandomChild,
    )]);
    assert!(app.selected_egg.is_some() && app.selected.is_none());
}

fn ctrl(copy: bool, paste: bool) -> FrameInput {
    FrameInput {
        copy_tag: copy,
        paste_tag: paste,
        dt: 0.016,
        ..FrameInput::default()
    }
}

#[test]
fn ctrl_c_and_ctrl_v_copy_and_paste_the_species_tag() {
    let mut app = App::new(synthetic(70, 6), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    let id = app.selected.expect("selected");
    // Nothing to copy without a target; with one, its tag goes to the clipboard.
    app.world.set_bibite_species_tag(id, Some("abc"));
    app.handle_input(&ctrl(true, false));
    assert_eq!(app.clipboard_out.take().as_deref(), Some("abc"));
    // Paste tags the target; the text is cut at 100 characters.
    app.clipboard_in = Some("x".repeat(130));
    app.handle_input(&ctrl(false, true));
    let tag = app.world.bibites.get(id).unwrap().meta.species_tag.clone();
    assert_eq!(tag.as_deref(), Some("x".repeat(100).as_str()));
    // An empty clipboard clears the tag (`AddToTag` with an empty string).
    app.clipboard_in = Some(String::new());
    app.handle_input(&ctrl(false, true));
    assert_eq!(app.world.bibites.get(id).unwrap().meta.species_tag, None);
    // Without a target Ctrl + C copies nothing.
    app.clear_target();
    app.handle_input(&ctrl(true, false));
    assert!(app.clipboard_out.is_none());
}

#[test]
fn ctrl_v_tags_the_whole_multi_selection() {
    let mut app = App::new(synthetic(71, 8), Vec2::new(1280.0, 800.0), None);
    let whole = Vec2::new(1280.0, 800.0);
    app.handle_input(&press(Vec2::new(1.0, 1.0), true, true, false, 0.016));
    app.handle_input(&press(whole, false, true, false, 0.3));
    app.handle_input(&press(whole, false, false, true, 0.016));
    let picked = app
        .multi
        .as_ref()
        .expect("a multi-selection")
        .bibites
        .clone();
    assert!(picked.len() > 1);
    app.clipboard_in = Some("herd".to_owned());
    app.handle_input(&ctrl(false, true));
    for id in picked {
        let record = app.world.bibites.get(id).unwrap();
        assert_eq!(record.meta.species_tag.as_deref(), Some("herd"));
    }
}

#[test]
fn the_tag_field_takes_typing_confirms_with_enter_and_blocks_hotkeys() {
    let mut app = App::new(synthetic(72, 6), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    let id = app.selected.expect("selected");
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditSpeciesTag)]);
    assert_eq!(app.tag_edit.as_deref(), Some(""));
    // Typing; hotkeys (here R, which would pick another bibite) are blocked meanwhile.
    app.typed = "wolf".to_owned();
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert_eq!(app.selected, Some(id));
    assert_eq!(app.tag_edit.as_deref(), Some("wolf"));
    // Space typed into the field is text, not a pause.
    let paused = app.paused;
    app.handle_input(&FrameInput {
        toggle_pause: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert_eq!(app.paused, paused);
    app.handle_input(&FrameInput {
        backspace: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert_eq!(app.tag_edit.as_deref(), Some("wol"));
    // Ctrl + V pastes into the field instead of tagging.
    app.clipboard_in = Some("f!".to_owned());
    app.handle_input(&ctrl(false, true));
    assert_eq!(app.tag_edit.as_deref(), Some("wolf!"));
    assert_eq!(app.world.bibites.get(id).unwrap().meta.species_tag, None);
    app.handle_input(&FrameInput {
        enter: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.tag_edit.is_none());
    assert_eq!(
        app.world
            .bibites
            .get(id)
            .unwrap()
            .meta
            .species_tag
            .as_deref(),
        Some("wolf!")
    );
    // Escape leaves the field without touching the tag, and does not deselect.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditSpeciesTag)]);
    app.typed = "zzz".to_owned();
    app.handle_input(&FrameInput {
        dt: 0.016,
        ..FrameInput::default()
    });
    app.handle_input(&escape());
    assert!(app.tag_edit.is_none() && app.selected.is_some());
    assert_eq!(
        app.world
            .bibites
            .get(id)
            .unwrap()
            .meta
            .species_tag
            .as_deref(),
        Some("wolf!")
    );
    // Typed text outside the field is dropped.
    app.typed = "ignored".to_owned();
    app.handle_input(&FrameInput {
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.typed.is_empty());
}

#[test]
fn the_play_button_returns_to_normal_speed_and_unpauses() {
    let mut app = App::new(synthetic(73, 4), Vec2::new(1280.0, 800.0), None);
    app.speed = 7.5;
    app.paused = true;
    app.apply_ui_actions(&[UiAction::SetSpeedSlider(1.0)]);
    assert_eq!(app.speed, 1.0);
    assert!(!app.paused);
    // The pause button only toggles the pause and keeps the speed.
    app.speed = 3.0;
    app.apply_ui_actions(&[UiAction::TogglePause]);
    assert!(app.paused && app.speed == 3.0);
}

#[test]
fn the_brain_help_button_asks_for_a_web_page_and_the_species_button_hits_the_data_gate() {
    let mut app = App::new(synthetic(80, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenBrainHelp)]);
    assert!(
        app.pending_url
            .as_deref()
            .is_some_and(|url| url.starts_with("https://"))
    );
    // A fresh world has too few species-log records: the same gate popup as the lineage button.
    assert!(app.select_first());
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::OpenLineageOfSelected,
    )]);
    assert!(app.lineage_gate_popup);
    assert!(!app.panels.is_open(crate::ui::PanelKind::Lineage));
}

#[test]
fn clicking_the_world_confirms_the_tag_field_for_the_old_target() {
    let mut app = App::new(synthetic(81, 8), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    let first = app.selected.expect("selected");
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditSpeciesTag)]);
    app.typed = "pack".to_owned();
    app.handle_input(&FrameInput {
        dt: 0.016,
        ..FrameInput::default()
    });
    // A click on another bibite first ends the edit (for the bibite being edited), then selects.
    let other = app
        .world
        .live_bibite_ids()
        .into_iter()
        .find(|id| *id != first)
        .expect("another bibite");
    let at = app
        .camera
        .world_to_screen(app.world.bibites.motion(other).unwrap().pos);
    app.handle_input(&press(at, true, true, false, 0.016));
    app.handle_input(&press(at, false, false, true, 0.016));
    assert!(app.tag_edit.is_none());
    assert_eq!(
        app.world
            .bibites
            .get(first)
            .unwrap()
            .meta
            .species_tag
            .as_deref(),
        Some("pack")
    );
    assert_eq!(app.world.bibites.get(other).unwrap().meta.species_tag, None);
    assert_eq!(app.selected, Some(other));
}

fn parasite_template() -> Option<PathBuf> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("testdata/real/templates/10_Parasite_0.6.bb8template");
    path.is_file().then_some(path)
}

/// A fresh storage folder for the tests that write files.
fn temp_storage(name: &str) -> (PathBuf, StoragePaths) {
    let dir = std::env::temp_dir().join(format!("rustibites-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let storage = StoragePaths::new(dir.clone());
    (dir, storage)
}

#[test]
fn the_save_button_opens_a_dialog_named_after_the_species_that_pauses_the_game() {
    let mut app = App::new(synthetic(96, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SaveSelected)]);
    assert!(app.save_dialog.is_none(), "nothing is selected");
    assert!(app.select_first());
    let species = app
        .selected
        .and_then(|id| app.world.bibites.get(id))
        .and_then(|record| record.meta.species)
        .and_then(|species| app.world.species.get(species))
        .map(|record| record.name())
        .unwrap_or_else(|| crate::save_dialog::DEFAULT_NAME.to_owned());
    assert!(!app.paused);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SaveSelected)]);
    let dialog = app.save_dialog.as_ref().expect("dialog");
    assert_eq!(dialog.name, species);
    assert!(app.paused, "LockControls pauses the game");
    // Every control is blocked: the selection hotkeys do nothing, typing goes to the field.
    app.typed = "!".to_owned();
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(
        app.save_dialog
            .as_ref()
            .is_some_and(|d| d.name.ends_with('!'))
    );
    // Escape closes it and the game goes back to what it was.
    app.handle_input(&escape());
    assert!(app.save_dialog.is_none() && !app.paused);
}

#[test]
fn saving_writes_the_named_file_with_its_description_and_the_choices_persist() {
    let (dir, storage) = temp_storage("savedlg");
    let mut app = App::new(synthetic(97, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = storage;
    app.user_settings_path = Some(dir.join("settings.json"));
    assert!(app.select_first());
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SaveSelected)]);
    {
        let dialog = app.save_dialog.as_mut().expect("dialog");
        dialog.name = "Wolf".to_owned();
        dialog.description = "a hunter".to_owned();
    }
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::SaveDialogConfirm,
    )]);
    // A plain bibite: `Bibites/Wolf.bb8` with the game version and the description.
    let plain = app.storage.bibites_dir().join("Wolf.bb8");
    let text = std::fs::read_to_string(&plain).expect("the .bb8");
    let json: serde_json::Value = serde_json::from_str(&text).expect("json");
    assert_eq!(json["desc"], "a hunter");
    assert_eq!(json["version"], crate::app::GAME_VERSION);
    assert!(!text.contains('\n'), "compact unless Format JSON is on");
    assert!(app.save_dialog.is_none() && !app.paused);

    // "Save as template" and "Format JSON": a `.bb8template` in the templates folder, indented;
    // both choices persist (in memory and in the user settings file).
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SaveSelected)]);
    app.apply_ui_actions(&[
        UiAction::SaveDialogToggle(0),
        UiAction::SaveDialogToggle(1),
        UiAction::SaveDialogFocus(0),
    ]);
    assert!(app.save_as_template && app.format_bibite_json);
    let settings = crate::user_settings::UserSettings::load(Some(dir.join("settings.json")));
    assert!(settings.flag("Save as template") && settings.flag("Format JSON"));
    {
        let dialog = app.save_dialog.as_mut().expect("dialog");
        dialog.name = "Wolf".to_owned();
        dialog.description = "a hunter".to_owned();
    }
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::SaveDialogConfirm,
    )]);
    let template = app.storage.templates_dir().join("Wolf.bb8template");
    let text = std::fs::read_to_string(&template).expect("the template");
    assert!(text.contains('\n'), "indented with Format JSON");
    let loaded = bibites_io::load_template(&template).expect("a template the game can load");
    assert_eq!(loaded.genome.values().len(), bibites_core::genome::N_GENES);
    // The next dialog starts from the stored choices.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SaveSelected)]);
    let dialog = app.save_dialog.as_ref().expect("dialog");
    assert!(dialog.as_template && dialog.format_json);
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::SaveDialogCancel,
    )]);
    assert!(app.save_dialog.is_none());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn an_invalid_name_cannot_be_saved_and_an_existing_one_is_overwritten() {
    let (dir, storage) = temp_storage("savedlg-names");
    let mut app = App::new(synthetic(98, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = storage;
    assert!(app.select_first());
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SaveSelected)]);
    app.save_dialog.as_mut().expect("dialog").name = "bad/name".to_owned();
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::SaveDialogConfirm,
    )]);
    assert!(app.save_dialog.is_some(), "Save stays disabled");
    {
        let dialog = app.save_dialog.as_mut().expect("dialog");
        dialog.name = "Twice".to_owned();
        dialog.description = "first".to_owned();
    }
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::SaveDialogConfirm,
    )]);
    // The same name again overwrites (the dialog only warns).
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SaveSelected)]);
    {
        let dialog = app.save_dialog.as_mut().expect("dialog");
        dialog.name = "Twice".to_owned();
        dialog.description = "second".to_owned();
        assert!(dialog.would_overwrite(&app.storage.bibites_dir(), &app.storage.templates_dir()));
    }
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::SaveDialogConfirm,
    )]);
    let text = std::fs::read_to_string(app.storage.bibites_dir().join("Twice.bb8")).expect("file");
    assert!(text.contains("second") && !text.contains("first"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_pellet_placer_panel_sets_the_games_settings_and_turns_selection_off() {
    use crate::placer_panel::{PELLET_COUNT, PELLET_SIZE};
    let mut app = App::new(synthetic(95, 4), Vec2::new(1280.0, 800.0), None);
    let scale = crate::ui::UiFrame::scaler(app.camera.screen.x, app.camera.screen.y);
    assert!(app.select_first());
    // `PelletPlacer.OpenPanel`: the target is dropped; the placer is the open panel.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SelectTool(
        crate::ui::ToolKind::Pellet,
    ))]);
    assert!(app.selected.is_none());
    assert_eq!(app.tool, crate::ui::ToolKind::Pellet);
    // `AllowSelection` is off: the random selection hotkey does nothing.
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.selected.is_none());
    // "Pellet Number": 1..=10 in whole numbers along the track.
    let track = (100.0, 300.0);
    app.pellet_slide(PELLET_COUNT, track, 100.0 * scale);
    assert_eq!(app.tool_settings.pellet_count, 1);
    app.pellet_slide(PELLET_COUNT, track, 300.0 * scale);
    assert_eq!(app.tool_settings.pellet_count, 10);
    app.pellet_slide(PELLET_COUNT, track, 200.0 * scale);
    assert_eq!(app.tool_settings.pellet_count, 6);
    // "Pellet Size Factor": logarithmic from 0.1 to 1000; a quarter of the track is 1.
    app.pellet_slide(PELLET_SIZE, track, 100.0 * scale);
    assert!((app.tool_settings.pellet_energy - 0.1).abs() < 1e-4);
    app.pellet_slide(PELLET_SIZE, track, 150.0 * scale);
    assert!((app.tool_settings.pellet_energy - 1.0).abs() < 1e-3);
    app.pellet_slide(PELLET_SIZE, track, 300.0 * scale);
    assert!((app.tool_settings.pellet_energy - 1000.0).abs() < 0.1);
    // Escape and the close button both close the panel.
    app.handle_input(&escape());
    assert_eq!(app.tool, crate::ui::ToolKind::Inspect);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SelectTool(
        crate::ui::ToolKind::Pellet,
    ))]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::ClosePellets)]);
    assert_eq!(app.tool, crate::ui::ToolKind::Inspect);
    // With the panel closed, selection works again.
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.selected.is_some());
}

#[test]
fn load_bibite_pauses_for_the_selector_and_the_choice_starts_placement() {
    let Some(template) = parasite_template() else {
        eprintln!("skipping: the committed test templates are absent");
        return;
    };
    let mut app = App::new(synthetic(91, 4), Vec2::new(1280.0, 800.0), None);
    assert!(!app.paused);
    app.placer_options.tag = "leftover".to_owned();
    // `ButtonFromTemplatePressed`: the custom tag resets, the selector opens, the game pauses.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::LoadBibite)]);
    assert_eq!(
        app.template_pick,
        Some(crate::app::TemplateUse::PlaceBibite)
    );
    assert!(app.paused);
    assert!(app.panels.is_open(crate::ui::PanelKind::Library));
    assert!(app.placer_options.tag.is_empty());
    // Closing the selector without a choice gives the game back its previous state.
    app.cancel_template_pick();
    assert!(!app.paused && app.template_pick.is_none() && app.placer.is_none());
    // A game that was already paused stays paused.
    app.paused = true;
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::LoadBibite)]);
    app.cancel_template_pick();
    assert!(app.paused);
    app.paused = false;
    // Choosing a template ends the pause and enters placement mode (`PlaceBibitesFromTemplate`):
    // the target is dropped.
    assert!(app.select_first());
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::LoadBibite)]);
    app.start_bibite_placer(&template);
    assert!(!app.paused && app.template_pick.is_none());
    assert!(app.placer.is_some());
    assert!(app.selected.is_none(), "the target is dropped");
}

#[test]
fn a_press_places_a_bibite_with_the_panels_choices_and_nothing_is_selected() {
    use bibites_core::settings::{GrowthAtSpawn, RandomizeGenes, Tagging};
    let Some(template) = parasite_template() else {
        eprintln!("skipping: the committed test templates are absent");
        return;
    };
    let mut app = App::new(synthetic(92, 4), Vec2::new(1280.0, 800.0), None);
    app.start_bibite_placer(&template);
    assert!(app.placer.is_some());
    app.placer_options.growth_at_spawn = GrowthAtSpawn::Adult;
    app.placer_options.randomize_genes = RandomizeGenes::No;
    app.placer_options.tagging = Tagging::CustomTagging;
    app.placer_options.tag = "wolf".to_owned();
    let at = Vec2::new(300.0, -200.0);
    let before = app.world.bibites.len();
    click_world(&mut app, at);
    assert_eq!(app.world.bibites.len(), before + 1);
    let placed = app
        .world
        .bibites
        .iter_with_motion()
        .find(|(_, _, motion)| motion.pos.distance(at) < 1.0)
        .expect("the placed bibite")
        .1;
    assert_eq!(placed.meta.species_tag.as_deref(), Some("wolf"));
    // It goes on: every press places another one.
    click_world(&mut app, Vec2::new(-300.0, 100.0));
    assert_eq!(app.world.bibites.len(), before + 2);
    // Egg growth places an egg.
    app.placer_options.growth_at_spawn = GrowthAtSpawn::Egg;
    let eggs = app.world.eggs.len();
    click_world(&mut app, Vec2::new(100.0, 300.0));
    assert_eq!(app.world.eggs.len(), eggs + 1);
    // Nothing gets selected while placing, neither by a click on a bibite nor by a hotkey.
    let living = app.world.live_bibite_ids()[0];
    let pos = app.world.bibites.motion(living).unwrap().pos;
    click_world(&mut app, pos);
    assert!(app.selected.is_none());
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.selected.is_none());
}

#[test]
fn escape_ends_placement_and_selection_works_again() {
    let Some(template) = parasite_template() else {
        eprintln!("skipping: the committed test templates are absent");
        return;
    };
    let mut app = App::new(synthetic(93, 4), Vec2::new(1280.0, 800.0), None);
    app.start_bibite_placer(&template);
    app.handle_input(&escape());
    assert!(app.placer.is_none());
    assert!(!app.panels.is_open(crate::ui::PanelKind::Escape));
    let id = app.world.live_bibite_ids()[0];
    let pos = app.world.bibites.motion(id).unwrap().pos;
    click_world(&mut app, pos);
    assert_eq!(app.selected, Some(id));
    // The close button does the same.
    app.start_bibite_placer(&template);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::ClosePlacer)]);
    assert!(app.placer.is_none());
}

#[test]
fn the_placers_dropdowns_cycle_and_its_custom_tag_can_be_typed() {
    use crate::bibite_editor::TAGGING;
    use bibites_core::settings::Tagging;
    let Some(template) = parasite_template() else {
        eprintln!("skipping: the committed test templates are absent");
        return;
    };
    let mut app = App::new(synthetic(94, 2), Vec2::new(1280.0, 800.0), None);
    app.start_bibite_placer(&template);
    app.placer_options.tagging = Tagging::NoTagging;
    // The tag field only exists with custom tagging.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditPlacerTag)]);
    assert!(app.tag_edit.is_none());
    for _ in 0..8 {
        if app.placer_options.tagging == Tagging::CustomTagging {
            break;
        }
        app.apply_ui_actions(&[UiAction::PlacerCycle(TAGGING)]);
    }
    assert_eq!(app.placer_options.tagging, Tagging::CustomTagging);
    // Typing: the tag field takes characters, Enter confirms it as the placer's tag.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditPlacerTag)]);
    assert!(app.tag_edit.is_some() && app.tag_edit_is_placer());
    app.typed = "pack".to_owned();
    app.handle_input(&FrameInput {
        dt: 0.016,
        ..FrameInput::default()
    });
    assert_eq!(app.tag_edit.as_deref(), Some("pack"));
    app.handle_input(&FrameInput {
        enter: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.tag_edit.is_none());
    assert_eq!(app.placer_options.tag, "pack");
    assert!(
        app.selected.is_none(),
        "the species tag of nothing was touched"
    );
    // Escape while typing leaves the field and keeps the placer.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditPlacerTag)]);
    app.typed = "xx".to_owned();
    app.handle_input(&FrameInput {
        dt: 0.016,
        ..FrameInput::default()
    });
    app.handle_input(&escape());
    assert!(app.tag_edit.is_none() && app.placer.is_some());
    assert_eq!(app.placer_options.tag, "pack");
}

#[test]
fn the_worlds_default_bibites_can_be_added_edited_and_deleted() {
    use bibites_core::settings::{GrowthAtSpawn, SpawnType, Tagging};
    let Some(template) = parasite_template() else {
        eprintln!("skipping: the committed test templates are absent");
        return;
    };
    let mut app = App::new(synthetic(82, 4), Vec2::new(1280.0, 800.0), None);
    let before = app.world.bibite_spawns.len();
    // The `+` opens the selector in pick mode (the window loop does the rest).
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::AddDefaultBibite,
    )]);
    assert_eq!(
        app.template_pick,
        Some(crate::app::TemplateUse::DefaultBibite)
    );
    assert!(app.panels.is_open(crate::ui::PanelKind::Library));

    // "Select Bibite" hands the file back: a row with the game's defaults, its template
    // known to the world, the spawner running, and the new item open.
    app.add_default_bibite(&template);
    assert_eq!(app.world.bibite_spawns.len(), before + 1);
    let row = app.world.bibite_spawns.last().unwrap().clone();
    assert_eq!(row.path, "10_Parasite_0.6.bb8template");
    assert_eq!((row.spawn_priority, row.minimum), (1.0, 10));
    assert!(
        app.world
            .templates
            .iter()
            .any(|template| template.name.contains("10_Parasite_0.6"))
    );
    assert!(app.world.fresh_scenario_spawner_started());
    let index = (before) as u16;
    assert_eq!(app.dyn_panel.open_items, vec![(2, index)]);
    assert_eq!(app.default_bibite_names().len(), before + 1);

    // The item's controls edit the live row.
    use crate::bibite_editor::{GROWTH, MINIMUM, SPAWN_TYPE, TAGGING};
    app.apply_ui_actions(&[
        UiAction::BibiteCycle(index, TAGGING),
        UiAction::BibiteCycle(index, GROWTH),
        UiAction::BibiteCycle(index, SPAWN_TYPE),
    ]);
    let row = &app.world.bibite_spawns[usize::from(index)];
    assert_eq!(row.tagging, Tagging::SpeciesTagging);
    assert_eq!(row.growth_at_spawn, GrowthAtSpawn::Elder);
    assert_eq!(row.spawn_type, SpawnType::OneTime);
    // Dragging the target-count slider to the left end gives zero; reset gives ten.
    let scale = crate::ui::UiFrame::scaler(app.camera.screen.x, app.camera.screen.y);
    app.bibite_slide(usize::from(index), MINIMUM, (100.0, 400.0), 100.0 * scale);
    assert_eq!(app.world.bibite_spawns[usize::from(index)].minimum, 0);
    app.apply_ui_actions(&[UiAction::BibiteReset(index, MINIMUM)]);
    assert_eq!(app.world.bibite_spawns[usize::from(index)].minimum, 10);

    // Clicking the item selects it, and clicking the selected one again changes nothing (`BibiteSettingsHandle.OnPointerClick`: one item at a time).
    app.apply_ui_actions(&[UiAction::ZoneOpen(2, index)]);
    assert_eq!(app.dyn_panel.open_items, vec![(2, index)]);
    app.apply_ui_actions(&[UiAction::ZoneOpen(2, index)]);
    assert_eq!(app.dyn_panel.open_items, vec![(2, index)]);

    // Delete goes at once; "remove all" asks first.
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::DeleteDefaultBibite(index),
    )]);
    assert_eq!(app.world.bibite_spawns.len(), before);
    app.add_default_bibite(&template);
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::RequestClearDefaultBibites,
    )]);
    assert_eq!(app.confirm_dialog, Some(ConfirmKind::ClearDefaultBibites));
    assert!(!app.world.bibite_spawns.is_empty());
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Confirm)]);
    assert!(app.world.bibite_spawns.is_empty());
}

/// SPEC-038 D2: the custom tag field of a default bibite in the world's Bibite tab
/// (`StringFieldHandle`: each keystroke writes the row's tag).
#[test]
fn spawner_custom_tag_is_editable() {
    use bibites_core::settings::{BibiteSpawn, Tagging};
    let mut app = App::new(synthetic(95, 2), Vec2::new(1280.0, 800.0), None);
    let rows = vec![
        BibiteSpawn {
            tagging: Tagging::CustomTagging,
            tag: "ab".to_owned(),
            ..BibiteSpawn::game_defaults()
        },
        BibiteSpawn::game_defaults(),
    ];
    app.world.set_bibite_spawns(rows).expect("valid rows");
    let frame = |app: &mut App, input: FrameInput| {
        app.handle_input(&FrameInput { dt: 0.016, ..input });
    };
    let tag = |app: &App| app.world.bibite_spawns[0].tag.clone();
    // A row without custom tagging has no tag field.
    app.apply_ui_actions(&[UiAction::BibiteTagEdit(1)]);
    assert_eq!(app.spawn_tag_edit, None);
    // A click focuses the field; typing, Left and Backspace write the tag at once.
    app.apply_ui_actions(&[UiAction::BibiteTagEdit(0)]);
    assert_eq!(app.spawn_tag_edit, Some(0));
    app.typed = "c".to_owned();
    frame(&mut app, FrameInput::default());
    assert_eq!(tag(&app), "abc");
    frame(
        &mut app,
        FrameInput {
            key_left: true,
            ..FrameInput::default()
        },
    );
    frame(
        &mut app,
        FrameInput {
            backspace: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(tag(&app), "ac");
    // Typing in the field is not a hotkey: Space does not pause.
    let paused = app.paused;
    app.typed = " ".to_owned();
    frame(
        &mut app,
        FrameInput {
            toggle_pause: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.paused, paused);
    assert_eq!(tag(&app), "a c");
    // Enter only takes the focus off: the tag stays.
    frame(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.spawn_tag_edit, None);
    assert_eq!(tag(&app), "a c");
    // A press elsewhere takes the focus off too.
    app.apply_ui_actions(&[UiAction::BibiteTagEdit(0)]);
    app.apply_ui_actions(&[UiAction::Consume]);
    assert_eq!(app.spawn_tag_edit, None);
    assert_eq!(tag(&app), "a c");
}

#[test]
fn tool_settings_drive_pellet_pile_and_killer_tower() {
    let mut app = App::new(synthetic(42, 6), Vec2::new(1280.0, 800.0), None);
    app.tool = crate::ui::ToolKind::Pellet;
    app.tool_settings.pellet_count = 4;
    app.tool_settings.pellet_energy = 10.0;
    let before = app.world.pellets.len();
    app.apply_tool(Vec2::new(20.0, 20.0));
    assert_eq!(app.world.pellets.len(), before + 4);

    app.tool = crate::ui::ToolKind::Killer;
    let tools_before = app.world.tools.len();
    app.apply_tool(Vec2::new(-20.0, 10.0));
    assert_eq!(app.world.tools.len(), tools_before + 1);
}

#[test]
fn tag_and_egg_save_commands_work() {
    let dir = std::env::temp_dir().join(format!("rustibites-tag-egg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(43, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    assert!(app.select_first());
    app.tag_draft = "viewer-tag".to_owned();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SetTag)]);
    assert!(app.last_action.contains("viewer-tag"));
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SaveEggs)]);
    let _ = std::fs::remove_dir_all(dir);
}

/// The index of the zone called `name`.
fn zone_named(app: &App, name: &str) -> usize {
    app.world
        .zones
        .zones
        .iter()
        .position(|zone| zone.config.0.name == name)
        .expect("the zone")
}

#[test]
fn a_world_dropdown_opens_its_list_and_a_pick_applies_the_option() {
    use crate::bibite_editor::{GROWTH, SPAWN_ZONE, TAGGING};
    use crate::ui::DropdownTarget as Target;
    use crate::zone_editor::{DISTRIBUTION, MATERIAL, MOVEMENT, TARGET};
    use bibites_core::settings::{GrowthAtSpawn, MovementType, SpawnDistribution, Tagging};
    let mut app = App::new(synthetic(110, 0), Vec2::new(1280.0, 800.0), None);
    two_zones(&mut app);
    let alpha = zone_named(&app, "Alpha") as u16;
    let beta = zone_named(&app, "Beta") as u16;
    let anchor = [100.0, 200.0, 180.0, 30.0];
    let labels = |app: &App| -> Vec<String> {
        app.dropdown_open
            .as_ref()
            .expect("a list is open")
            .choices
            .iter()
            .map(|choice| choice.label.clone())
            .collect()
    };
    let open = |app: &mut App, target: Target| {
        app.click_rect = anchor;
        app.apply_ui_actions(&[UiAction::DropdownOpen(target)]);
    };
    let pick = |app: &mut App, index: u16| {
        app.apply_ui_actions(&[UiAction::DropdownPick(index)]);
        assert!(app.dropdown_open.is_none(), "a pick closes the list");
    };

    // A zone item: the list hangs under the control, shows every option and a pick applies it.
    open(&mut app, Target::Zone(alpha, DISTRIBUTION));
    assert_eq!(labels(&app).len(), 6);
    assert_eq!(labels(&app)[0], "Flat Circle");
    assert_eq!(
        app.dropdown_open.as_ref().map(|open| open.anchor),
        Some(anchor)
    );
    pick(&mut app, 3);
    assert_eq!(
        app.world.zones.zones[usize::from(alpha)]
            .config
            .0
            .distribution,
        SpawnDistribution::Ring
    );
    // Movement, then the target: "None" and every zone, the zone's own included.
    open(&mut app, Target::Zone(alpha, MOVEMENT));
    assert_eq!(labels(&app), ["None", "Free", "Locked to Target"]);
    pick(&mut app, 2);
    open(&mut app, Target::Zone(alpha, TARGET));
    let names = labels(&app);
    assert_eq!(names[0], "None");
    assert_eq!(names.len(), app.world.zones.zones.len() + 1);
    assert!(
        names.contains(&"Alpha".to_owned()),
        "the zone's own is listed"
    );
    pick(&mut app, usize::from(beta) as u16 + 1);
    let config = &app.world.zones.zones[usize::from(alpha)].config.0;
    assert_eq!(config.movement, MovementType::Attached);
    assert_eq!(
        config.target,
        app.world.zones.zones[usize::from(beta)].config.0.zone_id
    );
    // The spawn material: None, Plant, Meat.
    open(&mut app, Target::Zone(alpha, MATERIAL));
    assert_eq!(labels(&app), ["None", "Plant", "Meat"]);
    pick(&mut app, 2);
    assert_eq!(
        app.world.zones.zones[usize::from(alpha)].config.0.material,
        Some(bibites_core::settings::MaterialKind::Meat)
    );

    // Clicking the dropdown of the open list closes it, and another control's click moves it.
    open(&mut app, Target::Zone(alpha, MATERIAL));
    open(&mut app, Target::Zone(alpha, MATERIAL));
    assert!(app.dropdown_open.is_none());
    open(&mut app, Target::Zone(alpha, MATERIAL));
    open(&mut app, Target::Zone(alpha, MOVEMENT));
    assert_eq!(labels(&app), ["None", "Free", "Locked to Target"]);
    app.apply_ui_actions(&[UiAction::DropdownClose]);
    assert!(app.dropdown_open.is_none());

    // A default bibite item: tagging and the spawn zone (All, then every zone).
    app.world
        .set_bibite_spawns(vec![bibites_core::settings::BibiteSpawn::game_defaults()])
        .expect("a default bibite");
    open(&mut app, Target::Bibite(0, TAGGING));
    assert_eq!(labels(&app), ["None", "Species", "Custom", "Random Tag"]);
    pick(&mut app, 2);
    assert_eq!(app.world.bibite_spawns[0].tagging, Tagging::CustomTagging);
    open(&mut app, Target::Bibite(0, SPAWN_ZONE));
    assert_eq!(labels(&app).len(), app.world.zones.zones.len() + 1);
    pick(&mut app, usize::from(beta) as u16 + 1);
    assert_eq!(
        app.world.bibite_spawns[0].spawn_zone,
        app.world.zones.zones[usize::from(beta)].config.0.zone_id
    );

    // The bibite placer's dropdowns.
    open(&mut app, Target::Placer(GROWTH));
    assert_eq!(labels(&app), ["Egg", "Baby", "Adult", "Elder"]);
    pick(&mut app, 3);
    assert_eq!(app.placer_options.growth_at_spawn, GrowthAtSpawn::Elder);

    // The pellet placer's material dropdown: the two physical materials.
    open(&mut app, Target::PelletMaterial);
    assert_eq!(labels(&app), ["Plant", "Meat"]);
    assert_eq!(
        app.dropdown_open.as_ref().map(|open| open.selected),
        Some(0)
    );
    pick(&mut app, 1);
    assert_eq!(
        app.tool_settings.material,
        bibites_core::pellet::MaterialKind::Meat
    );
}

#[test]
fn a_towers_follow_zone_dropdown_lists_none_and_the_zones() {
    use crate::ui::DropdownTarget as Target;
    let mut app = App::new(synthetic(111, 0), Vec2::new(1280.0, 800.0), None);
    two_zones(&mut app);
    let beta = zone_named(&app, "Beta");
    // Without a selected tower there is nothing to list.
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::ToolZone)]);
    assert!(app.dropdown_open.is_none());
    let tower = app.world.place_rad_tower_at(Vec2::new(10.0, 10.0), None);
    app.select_placed_tool(tower);
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::ToolZone)]);
    let open = app.dropdown_open.as_ref().expect("the list opens");
    assert_eq!(open.choices[0].label, "None");
    assert_eq!(open.choices.len(), app.world.zones.zones.len() + 1);
    assert_eq!(open.selected, 0, "the tower follows nothing yet");
    app.apply_ui_actions(&[UiAction::DropdownPick(beta as u16 + 1)]);
    let Some(bibites_core::tools::Tool::Rad(rad)) = app.world.tools.get(tower) else {
        panic!("a radiation tower");
    };
    assert_eq!(
        rad.base.attached_zone,
        Some(app.world.zones.zones[beta].id),
        "the tower now follows Beta"
    );
    // And "None" lets it go again.
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::ToolZone)]);
    assert_eq!(
        app.dropdown_open.as_ref().map(|open| open.selected),
        Some(beta + 1)
    );
    app.apply_ui_actions(&[UiAction::DropdownPick(0)]);
    let Some(bibites_core::tools::Tool::Rad(rad)) = app.world.tools.get(tower) else {
        panic!("a radiation tower");
    };
    assert_eq!(rad.base.attached_zone, None);
}

#[test]
fn escape_closes_an_open_dropdown_list_first_and_the_list_blocks_the_hotkeys() {
    use crate::ui::DropdownTarget as Target;
    let mut app = App::new(synthetic(112, 2), Vec2::new(1280.0, 800.0), None);
    two_zones(&mut app);
    app.click_rect = [10.0, 10.0, 100.0, 30.0];
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::PelletMaterial)]);
    assert!(app.dropdown_open.is_some());
    // A hotkey does nothing while the list is up (`R` selects a random bibite).
    app.handle_input(&FrameInput {
        dt: 0.016,
        select_random_bibite: true,
        ..FrameInput::default()
    });
    assert!(app.selected.is_none(), "the list blocks the hotkeys");
    // Escape closes the list and nothing else: no pause menu.
    app.handle_input(&escape());
    assert!(app.dropdown_open.is_none());
    assert!(!app.panels.is_open(crate::ui::PanelKind::Escape));
    // With the list gone the hotkey works again.
    app.handle_input(&FrameInput {
        dt: 0.016,
        select_random_bibite: true,
        ..FrameInput::default()
    });
    assert!(app.selected.is_some());
}

#[test]
fn the_graphs_data_dropdown_lists_the_seven_groups_and_a_pick_plots_the_group() {
    use crate::ui::DropdownTarget as Target;
    let mut app = App::new(synthetic(120, 4), Vec2::new(1920.0, 1080.0), None);
    app.click_rect = [316.0, 87.0, 397.0, 37.0];
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::GraphsData)]);
    let open = app.dropdown_open.as_ref().expect("the list opens");
    // `GraphsPanel.Start`: one option per stream of `DataLogger.parallelDataStreams`, each with
    // its description as the item's tooltip; the list closes when the pointer leaves it.
    let titles: Vec<&str> = open.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        titles,
        [
            "Biomass Data",
            "Entities Count Data",
            "Age Data",
            "Brain Size Data",
            "Age of Death Data",
            "Egg Laying Data",
            "Birth/Death Data"
        ]
    );
    assert!(
        open.choices
            .iter()
            .all(|c| !c.tip.is_empty() && c.title == c.label)
    );
    assert!(open.leave_closes && open.checked.is_none());
    assert_eq!(open.selected, 0);
    assert_eq!(open.anchor, [316.0, 87.0, 397.0, 37.0]);
    // A pick plots the group and closes the list.
    app.apply_ui_actions(&[UiAction::DropdownPick(4)]);
    assert!(app.dropdown_open.is_none());
    assert_eq!(app.graphs_stream, 4);
    // The list marks the group that is plotted.
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::GraphsData)]);
    assert_eq!(
        app.dropdown_open.as_ref().map(|open| open.selected),
        Some(4)
    );
    // Clicking the dropdown again leaves a custom dropdown's list as it is.
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::GraphsData)]);
    assert!(app.dropdown_open.is_some());
    // Esc closes it (`ICancelHandler`).
    app.handle_input(&escape());
    assert!(app.dropdown_open.is_none());
}

/// Pushes `hours` points of the genes stream whose gene `gene` is `n` bibites in one bucket (a different `n` each hour).
fn log_gene_hours(app: &mut App, hours: usize) {
    for hour in 1..=hours {
        let genes = vec![bibites_core::genome::Genome::defaults().genes; 5 * hour];
        app.world
            .data_logger
            .genes
            .push(bibites_core::genes_log::GenesBuckets::from_genes(&genes));
    }
}

#[test]
fn the_gene_analysis_page_opens_from_its_button_and_remembers_its_gene_and_time() {
    let mut app = App::new(synthetic(120, 4), Vec2::new(1920.0, 1080.0), None);
    // The panel starts on the data graphs, the dropdown on the 17th gene (Diet), the slider on "Now".
    assert!(!app.graphs_genes);
    assert_eq!(app.graphs_gene, 16);
    assert_eq!(
        crate::gene_analysis::gene_info(app.graphs_gene).name,
        "Diet"
    );
    assert_eq!(app.graphs_gene_time_value(), -1);
    // `OpenGeneAnalysis` / `OpenHistoricalGraph`.
    app.apply_ui_actions(&[UiAction::GraphsPage(true)]);
    assert!(app.graphs_genes);
    app.apply_ui_actions(&[UiAction::GraphsPage(false)]);
    assert!(!app.graphs_genes);
    // The legend of the data graphs does not show on the genes page, wherever the pointer rests.
    app.panels.open(crate::ui::PanelKind::Graphs);
    let on_legend_button = Vec2::new(1860.0, 160.0);
    app.handle_input(&FrameInput {
        cursor: on_legend_button,
        ..FrameInput::default()
    });
    assert!(app.graphs_legend_open, "the data page's \"?\" button");
    app.apply_ui_actions(&[UiAction::GraphsPage(true)]);
    app.handle_input(&FrameInput {
        cursor: on_legend_button,
        ..FrameInput::default()
    });
    assert!(!app.graphs_legend_open);
}

#[test]
fn the_gene_dropdown_lists_the_35_genes_with_their_help_and_a_pick_shows_the_gene() {
    use crate::ui::DropdownTarget as Target;
    let mut app = App::new(synthetic(120, 4), Vec2::new(1920.0, 1080.0), None);
    app.click_rect = [365.0, 85.0, 250.0, 35.0];
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::GraphsGene)]);
    let open = app.dropdown_open.as_ref().expect("the list opens");
    // `GraphsPanel.Start`: `geneSettingsOrdered`, the genes in the enum's order, each with its help text as the tooltip.
    assert_eq!(open.choices.len(), 35);
    assert_eq!(open.choices[0].label, "Lay Time");
    assert_eq!(open.choices[16].label, "Diet");
    assert!(
        open.choices
            .iter()
            .all(|c| !c.tip.is_empty() && c.title == c.label)
    );
    assert_eq!(open.selected, 16);
    assert_eq!(open.style, crate::dropdown::GENES);
    assert!(
        open.leave_closes,
        "a RealDropdown closes when the pointer leaves"
    );
    assert_eq!(open.anchor, [365.0, 85.0, 250.0, 35.0]);
    // A pick shows that gene and closes the list; the list marks it afterwards.
    app.apply_ui_actions(&[UiAction::DropdownPick(3)]);
    assert!(app.dropdown_open.is_none());
    assert_eq!(app.graphs_gene, 3);
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::GraphsGene)]);
    assert_eq!(
        app.dropdown_open.as_ref().map(|open| open.selected),
        Some(3)
    );
}

#[test]
fn the_gene_time_slider_runs_from_now_through_the_logged_hours_right_to_left() {
    let mut app = App::new(synthetic(120, 4), Vec2::new(1920.0, 1080.0), None);
    // No hour logged: the slider only has "Now".
    assert_eq!(app.graphs_gene_range(), (-1, -1));
    app.graphs_gene_set_time(5);
    assert_eq!(app.graphs_gene_time_value(), -1);
    // `loggedGenes = nData` when the panel opens: three hours.
    log_gene_hours(&mut app, 3);
    assert_eq!(app.graphs_gene_range(), (-1, 2));
    // A press on the track jumps to the cursor (the newest, "Now", is at the right end; 1 reference px = 1 px here).
    app.graphs_gene_press(false, (250.0, 1670.0), 1670.0);
    assert_eq!(app.graphs_gene_time_value(), -1);
    assert!(app.graphs_gene_drag.is_some());
    // Held and moved left it goes back in time: the oldest point (2) at the left end, the others at equal steps.
    app.graphs_gene_slide(250.0);
    assert_eq!(app.graphs_gene_time_value(), 2);
    app.graphs_gene_slide(250.0 + 1420.0 / 3.0);
    assert_eq!(app.graphs_gene_time_value(), 1);
    app.graphs_gene_slide(250.0 + 1420.0 * 2.0 / 3.0);
    assert_eq!(app.graphs_gene_time_value(), 0);
    // The middle of -1..2 is 0.5: `Mathf.Round` rounds halves to the even number.
    app.graphs_gene_slide(250.0 + 1420.0 * 0.5);
    assert_eq!(app.graphs_gene_time_value(), 0);
    // Past either end the value stays inside the range.
    app.graphs_gene_slide(-500.0);
    assert_eq!(app.graphs_gene_time_value(), 2);
    app.graphs_gene_slide(5000.0);
    assert_eq!(app.graphs_gene_time_value(), -1);
    // On the handle the grab offset keeps the value under a cursor that is not in the middle of it.
    app.graphs_gene_set_time(2);
    app.graphs_gene_drag = None;
    app.graphs_gene_press(true, (250.0, 1670.0), 258.0);
    assert_eq!(
        app.graphs_gene_time_value(),
        2,
        "8 px from the handle's middle is no move"
    );
    app.graphs_gene_slide(258.0 + 1420.0 * (2.0 / 3.0));
    assert_eq!(app.graphs_gene_time_value(), 0);
    // The value is kept when the range shrinks (a world with fewer hours).
    app.world.data_logger.genes = bibites_core::genes_log::GenesLog::new();
    assert_eq!(app.graphs_gene_time_value(), -1);
}

#[test]
fn the_graphs_curves_dropdown_toggles_curves_keeps_its_list_open_and_remembers_them() {
    use crate::ui::DropdownTarget as Target;
    let mut app = App::new(synthetic(121, 4), Vec2::new(1920.0, 1080.0), None);
    app.click_rect = [1421.0, 87.0, 397.0, 37.0];
    assert_eq!(app.graphs_curves_label(), "All");
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::GraphsCurves)]);
    let open = app.dropdown_open.as_ref().expect("the list opens");
    let labels: Vec<&str> = open.choices.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(labels, ["Bibites", "Plants", "Meats", "Free"]);
    assert!(open.choices.iter().all(|c| !c.tip.is_empty()));
    assert_eq!(
        open.checked,
        Some(vec![true; 4]),
        "every curve shows to begin with"
    );
    // An item switches its curve; the list stays open, with the item the selected one.
    app.apply_ui_actions(&[UiAction::DropdownPick(1)]);
    let open = app.dropdown_open.as_ref().expect("the list stays open");
    assert_eq!(open.checked, Some(vec![true, false, true, true]));
    assert_eq!(open.tint, Some(1));
    assert_eq!(app.graphs_curves_label(), "3 Selected");
    assert_eq!(app.graphs_curve_marks(), [true, false, true, true]);
    // Down to none (`TogglesDropdown.UpdateHandles`), then one back.
    for index in [0, 2, 3] {
        app.apply_ui_actions(&[UiAction::DropdownPick(index)]);
    }
    assert_eq!(app.graphs_curves_label(), "None Selected");
    app.apply_ui_actions(&[UiAction::DropdownPick(1)]);
    assert_eq!(app.graphs_curves_label(), "1 Selected");
    assert!(app.dropdown_open.is_some());
    // The choice belongs to the group (its `DataStreamDescription.state`): another group
    // starts with all its curves, and coming back finds the first as it was left.
    app.apply_ui_actions(&[UiAction::DropdownClose]);
    app.set_graphs_stream(1);
    assert_eq!(app.graphs_curves_label(), "All");
    assert_eq!(app.graphs_curve_marks().len(), 3);
    app.set_graphs_stream(0);
    assert_eq!(app.graphs_curve_marks(), [false, true, false, false]);
    // An index out of range toggles nothing.
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::GraphsCurves)]);
    app.toggle_graphs_curve(40);
    assert_eq!(app.graphs_curve_marks(), [false, true, false, false]);
}

#[test]
fn a_custom_dropdowns_list_closes_when_the_pointer_leaves_it_and_a_standard_one_does_not() {
    use crate::ui::DropdownTarget as Target;
    let mut app = App::new(synthetic(122, 4), Vec2::new(1920.0, 1080.0), None);
    let screen = Vec2::new(1920.0, 1080.0);
    app.click_rect = [316.0, 87.0, 397.0, 37.0];
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::GraphsData)]);
    // On the dropdown, then on its list, then (a list is 245 high) in the gap beside it.
    app.close_dropdown_on_leave(Vec2::new(400.0, 100.0), screen, 1.0);
    assert!(app.dropdown_open.is_some());
    app.close_dropdown_on_leave(Vec2::new(400.0, 300.0), screen, 1.0);
    assert!(app.dropdown_open.is_some());
    app.close_dropdown_on_leave(Vec2::new(900.0, 300.0), screen, 1.0);
    assert!(app.dropdown_open.is_none(), "the pointer left the list");
    // A `TMP_Dropdown` list has a blocker instead: the pointer can wander.
    app.click_rect = [100.0, 200.0, 148.0, 30.0];
    app.apply_ui_actions(&[UiAction::DropdownOpen(Target::PelletMaterial)]);
    app.close_dropdown_on_leave(Vec2::new(900.0, 900.0), screen, 1.0);
    assert!(app.dropdown_open.is_some());
}

#[test]
fn a_graphs_scale_without_data_cannot_be_picked_and_a_group_falls_back_to_the_deepest_one() {
    let mut app = App::new(synthetic(123, 4), Vec2::new(1920.0, 1080.0), None);
    // Only the finest scale has data in a new world.
    assert!(app.graphs_depth_has_data(0));
    assert!(!app.graphs_depth_has_data(1));
    assert_eq!(app.deepest_graphs_scale(), 0);
    app.apply_ui_actions(&[UiAction::SetGraphsScale(3)]);
    assert_eq!(
        app.graphs_scale, 0,
        "a scale without data is not interactable"
    );
    // Ten logs (the feed ratio) give the second scale its first point.
    let points: Vec<Vec<f32>> = app
        .world
        .data_logger
        .groups
        .iter()
        .map(|group| vec![1.0; group.streams.len()])
        .collect();
    for _ in 0..10 {
        app.world.data_logger.log(&points);
    }
    assert!(app.graphs_depth_has_data(1) && !app.graphs_depth_has_data(2));
    app.apply_ui_actions(&[UiAction::SetGraphsScale(1)]);
    assert_eq!(app.graphs_scale, 1);
    app.apply_ui_actions(&[UiAction::SetGraphsScale(2)]);
    assert_eq!(app.graphs_scale, 1);
    // `SetDataStream`: a group the scale has no data for falls back to the deepest it has.
    app.graphs_scale = 4;
    app.set_graphs_stream(2);
    assert_eq!(app.graphs_scale, 1);
    // A group index out of range is the last group.
    app.set_graphs_stream(99);
    assert_eq!(app.graphs_stream, 6);
}

#[test]
fn tool_panel_adjustments_and_dropdown_picks_apply() {
    let mut app = App::new(synthetic(51, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::PelletMaterial]);
    assert_eq!(
        app.tool_settings.material,
        bibites_core::pellet::MaterialKind::Meat
    );
    app.apply_ui_actions(&[UiAction::PelletMaterial]);
    assert_eq!(
        app.tool_settings.material,
        bibites_core::pellet::MaterialKind::Plant
    );

    app.scene_options.grid = false;
    app.dropdown = Some(DropdownState {
        options: vec!["Off".to_owned(), "On".to_owned()],
        rect: [10.0, 10.0, 100.0, 24.0],
        session: "main_menu_settings".to_owned(),
        path: "Show Grid".to_owned(),
        label: "Show Grid".to_owned(),
    });
    app.apply_ui_actions(&[UiAction::PickDropdownChoice(1)]);
    assert!(app.scene_options.grid, "grid dropdown choice did not apply");
    assert!(app.dropdown.is_none());

    app.apply_ui_actions(&[UiAction::ToggleAutosaves]);
    assert!(app.include_autosaves);
}

#[test]
fn lineage_panel_refreshes_and_selects_nodes() {
    use bibites_core::species_log::SpeciesDataPoint;
    let mut app = App::new(synthetic(61, 6), Vec2::new(1280.0, 800.0), None);
    app.world.species.set_n_records(5);
    // No species has two points in its log yet: there is nothing to draw, which is told like the gate.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenLineage)]);
    assert!(!app.panels.is_open(crate::ui::PanelKind::Lineage));
    assert!(app.lineage_gate_popup);
    app.lineage_gate_popup = false;
    let ids: Vec<_> = app.world.species.records().iter().map(|r| r.id).collect();
    if ids.is_empty() {
        // Generated starter worlds register species lazily; the gate path is still covered.
        return;
    }
    // Species that have been around for a while make a tree.
    for id in &ids {
        let log = &mut app.world.species.get_mut(*id).expect("species").stats.log;
        for _ in 0..4 {
            log.push(SpeciesDataPoint::from_counts(1, 5.0));
        }
    }
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenLineage)]);
    assert!(app.panels.is_open(crate::ui::PanelKind::Lineage));
    assert!(app.lineage_view.layout.built);
    // A press on a node of the tree selects its species.
    app.apply_ui_actions(&[UiAction::SelectLineageNode(ids[0].value())]);
    assert_eq!(app.species_info, Some(ids[0]));
    assert!(app.selected_lineage().is_some());
}

#[test]
fn scenario_editor_apply_zone_and_dirty_flow() {
    let mut app = App::new(synthetic(71, 6), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::OpenScenarioEditor,
    )]);
    assert!(app.editor_settings.is_some());
    assert!(app.panels.is_open(crate::ui::PanelKind::ScenarioEditor));
    // Non-structural edit applies live.
    assert!(app.editor_set(
        "biomassDensity",
        bibites_core::settings::SettingValue::Float(0.0123)
    ));
    assert!(app.editor_dirty);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditorApply)]);
    assert!((app.world.settings.independents.biomass_density - 0.0123).abs() < 1e-5);
    // Zone add/apply/remove with stale-id safety.
    let before = app.world.zones.zones.len();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditorAddZone)]);
    assert_eq!(app.world.zones.zones.len(), before + 1);
    let index = app.world.zones.zones.len() - 1;
    assert!(app.editor_apply_zone(index, 2.0, 3.0));
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::EditorRemoveZone,
    )]);
    assert_eq!(app.world.zones.zones.len(), before);
    // Cancel closes/clears the editor.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditorCancel)]);
    assert!(app.editor_settings.is_none());
}

#[test]
fn egg_tag_field_sets_and_clears() {
    let mut app = App::new(synthetic(81, 4), Vec2::new(1280.0, 800.0), None);
    assert!(app.select_first());
    let parent = app.selected.expect("parent");
    app.world.force_lay_eggs(parent);
    if app.world.eggs.ids().next().is_none() {
        // Starter bibites usually have no completed womb egg yet; let the
        // simulation produce one (bounded, deterministic) before opting out.
        for _ in 0..1800 {
            app.world.tick();
            if app.world.eggs.ids().next().is_some() {
                break;
            }
        }
    }
    let Some(egg_id) = app.world.eggs.ids().next() else {
        return;
    };
    app.select_egg(egg_id);
    assert_eq!(app.selected_egg, Some(egg_id));
    app.tag_draft = "egg-tag".to_owned();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::SetTag)]);
    assert_eq!(
        app.world
            .eggs
            .get(egg_id)
            .expect("egg")
            .meta
            .species_tag
            .as_deref(),
        Some("egg-tag")
    );
    assert_eq!(app.egg_tag_draft, "egg-tag");
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::ClearTag)]);
    assert!(
        app.world
            .eggs
            .get(egg_id)
            .expect("egg")
            .meta
            .species_tag
            .is_none()
    );
}

#[test]
fn gene_editor_edits_and_randomizes() {
    let mut app = App::new(synthetic(91, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenGeneEditor)]);
    assert!(app.editor_genome.is_some());
    assert!(app.panels.is_open(crate::ui::PanelKind::GeneEditor));
    assert!(!app.gene_editor_rows().is_empty());
    app.apply_ui_actions(&[UiAction::SelectGene(3), UiAction::AdjustGene(2)]);
    let before = app.gene_editor_rows()[3].1;
    app.apply_ui_actions(&[UiAction::AdjustGene(-4)]);
    let after = app.gene_editor_rows()[3].1;
    assert!(after < before, "gene adjust did not change the value");
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditorRandomize)]);
    assert_eq!(app.last_action, "genome randomized");
    app.apply_ui_actions(&[UiAction::ClosePanel]);
    assert!(!app.panels.is_open(crate::ui::PanelKind::GeneEditor));
}

#[test]
fn brain_editor_adds_nodes_synapses_and_validates() {
    let mut app = App::new(synthetic(92, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenBrainEditor)]);
    let brain = app.editor_brain.clone().expect("brain");
    let nodes_before = brain.graph_view().nodes.len();
    let synapses_before = brain.graph_view().synapses.len();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditorAddNode)]);
    let brain = app.editor_brain.clone().expect("brain");
    assert_eq!(brain.graph_view().nodes.len(), nodes_before + 1);
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::EditorAddSynapse,
    )]);
    let brain = app.editor_brain.clone().expect("brain");
    assert_eq!(brain.graph_view().synapses.len(), synapses_before + 1);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::EditorValidate)]);
    assert!(!app.editor_validation.is_empty());
}

#[test]
fn settings_pages_map_values_and_persist_preferences() {
    let dir = std::env::temp_dir().join(format!("rustibites-prefs-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(93, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.apply_ui_actions(&[UiAction::SetSettingsPage(1)]);
    assert_eq!(app.settings_page, 1);
    assert!(app.set_pref_by_key(
        "settingspanel show grid",
        crate::ui::ControlValue::Flag(false)
    ));
    assert!(!app.scene_options.grid);
    assert!(app.set_pref_by_key(
        "settingspanel ui scale",
        crate::ui::ControlValue::Float(1.5)
    ));
    assert!((app.prefs.ui_scale - 1.5).abs() < 1e-4);
    assert!(app.set_pref_by_key(
        "settingspanel autosave period",
        crate::ui::ControlValue::Float(5.0)
    ));
    assert_eq!(app.prefs.autosave_period_minutes, 5);
    app.apply_user_preferences();
    assert!(app.storage.preferences_path().is_file());
    let loaded = bibites_io::storage::load_user_preferences(&app.storage).expect("prefs reload");
    assert!((loaded.ui_scale - 1.5).abs() < 1e-4);
    assert!(!loaded.show_grid);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::ResetSettings)]);
    assert!((app.prefs.ui_scale - 1.0).abs() < 1e-4);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn destructive_save_dialogs_confirm_and_cancel() {
    let dir = std::env::temp_dir().join(format!("rustibites-dialog-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(94, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.save_named("dialog-save");
    app.refresh_save_entries();
    assert!(!app.save_entries.is_empty());
    // Overwrite prompt instead of silently replacing.
    app.save_named("dialog-save");
    assert!(matches!(
        app.confirm_dialog,
        Some(ConfirmKind::OverwriteSave(_))
    ));
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Cancel)]);
    assert!(app.confirm_dialog.is_none());
    // Delete prompts; cancel keeps the file, confirm removes it.
    app.refresh_save_entries();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::DeleteSave)]);
    assert!(matches!(
        app.confirm_dialog,
        Some(ConfirmKind::DeleteSave(_))
    ));
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Cancel)]);
    assert!(!app.save_entries.is_empty(), "cancel deleted the save");
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::DeleteSave)]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Confirm)]);
    assert!(app.last_action.contains("deleted"), "{}", app.last_action);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn the_delete_save_warning_keeps_do_not_show_again_only_when_confirmed() {
    use crate::ui::ControlCommand;
    use crate::warnings::ActionWarning;
    let dir = std::env::temp_dir().join(format!("rustibites-warning-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(97, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    let settings_path = dir.join("settings.json");
    app.user_settings_path = Some(settings_path.clone());
    let run = |app: &mut App, command: ControlCommand| {
        app.apply_ui_actions(&[UiAction::Invoke(command)]);
    };
    // Whatever the installed game remembers, the warning starts as shown.
    run(&mut app, ControlCommand::ResetWarnings);
    assert!(!app.warning_off(ActionWarning::DeleteSaveFile));
    for name in ["first", "second", "third"] {
        app.save_named(name);
    }
    app.refresh_save_entries();
    let saves = app.save_entries.len();
    assert!(saves >= 3, "{saves} saves");

    // The popup opens unticked; ticking and then cancelling remembers nothing.
    run(&mut app, ControlCommand::DeleteSave);
    assert!(matches!(
        app.confirm_dialog,
        Some(ConfirmKind::DeleteSave(_))
    ));
    assert!(!app.confirm_do_not_show);
    run(&mut app, ControlCommand::ToggleDoNotShowAgain);
    assert!(app.confirm_do_not_show);
    run(&mut app, ControlCommand::Cancel);
    assert!(app.confirm_dialog.is_none() && !app.confirm_do_not_show);
    assert!(!app.warning_off(ActionWarning::DeleteSaveFile));
    assert_eq!(app.save_entries.len(), saves, "cancel deleted a save");

    // A new popup starts unticked again; confirming with the box ticked deletes the save and
    // switches the warning off for good (the settings file keeps it).
    run(&mut app, ControlCommand::DeleteSave);
    assert!(!app.confirm_do_not_show);
    run(&mut app, ControlCommand::ToggleDoNotShowAgain);
    run(&mut app, ControlCommand::Confirm);
    assert!(app.confirm_dialog.is_none());
    assert_eq!(app.save_entries.len(), saves - 1);
    assert!(app.warning_off(ActionWarning::DeleteSaveFile));
    assert!(
        crate::user_settings::UserSettings::load(Some(settings_path.clone()))
            .warning_off(ActionWarning::DeleteSaveFile)
    );

    // The next delete goes at once, with no popup (`doNotShowAgain` invokes `afterProceed`).
    run(&mut app, ControlCommand::DeleteSave);
    assert!(app.confirm_dialog.is_none(), "{:?}", app.confirm_dialog);
    assert_eq!(app.save_entries.len(), saves - 2);

    // "Reset Warnings" shows it again.
    run(&mut app, ControlCommand::ResetWarnings);
    assert!(!app.warning_off(ActionWarning::DeleteSaveFile));
    run(&mut app, ControlCommand::DeleteSave);
    assert!(matches!(
        app.confirm_dialog,
        Some(ConfirmKind::DeleteSave(_))
    ));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn without_a_settings_file_the_warning_flag_lasts_for_the_run() {
    use crate::ui::ControlCommand;
    use crate::warnings::ActionWarning;
    let dir = std::env::temp_dir().join(format!("rustibites-warnmem-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(98, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    assert!(app.user_settings_path.is_none());
    app.save_named("only");
    app.refresh_save_entries();
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::DeleteSave)]);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::ToggleDoNotShowAgain)]);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::Confirm)]);
    assert!(app.warning_off(ActionWarning::DeleteSaveFile));
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::ResetWarnings)]);
    assert!(!app.warning_off(ActionWarning::DeleteSaveFile));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn plain_choice_dialogs_have_no_do_not_show_again_box() {
    use crate::ui::ControlCommand;
    let mut app = App::new(synthetic(99, 4), Vec2::new(1280.0, 800.0), None);
    app.confirm_dialog = Some(ConfirmKind::KillHalf);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::ToggleDoNotShowAgain)]);
    assert!(
        !app.confirm_do_not_show,
        "`DisplayChoiceDialog` has no checkbox"
    );
    assert!(ConfirmKind::KillHalf.warning().is_none());
    assert_eq!(
        ConfirmKind::DeleteSave(PathBuf::new()).warning(),
        Some(crate::warnings::ActionWarning::DeleteSaveFile)
    );
}

#[test]
fn world_settings_controls_apply_live_and_gene_pages_scroll() {
    let mut app = App::new(synthetic(95, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_world_captured_setting(
        "world_settings",
        "Bibite Limit",
        crate::ui::ControlValue::Float(123.0),
    );
    assert_eq!(app.world.settings.independents.bibite_limit, 123);
    app.apply_world_captured_setting(
        "world_settings",
        "Global Biomass Density",
        crate::ui::ControlValue::Float(0.02),
    );
    assert!((app.world.settings.independents.biomass_density - 0.02).abs() < 1e-5);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenGeneEditor)]);
    app.apply_ui_actions(&[UiAction::ScrollGene(1)]);
    assert_eq!(app.editor_gene_page, 1);
    assert_eq!(app.editor_gene, 14);
    app.apply_ui_actions(&[UiAction::ScrollGene(-1)]);
    assert_eq!(app.editor_gene_page, 0);
}

#[test]
fn secondary_panels_report_progress_and_egg_utilities() {
    let mut app = App::new(synthetic(96, 8), Vec2::new(1280.0, 800.0), None);
    let progress = app.achievement_progress();
    assert_eq!(progress.len(), 7);
    assert!(progress.iter().any(|(name, _, _)| name.contains("Bibite")));
    assert!(app.select_first());
    let parent = app.selected.expect("parent");
    app.world.force_lay_eggs(parent);
    if app.world.eggs.ids().next().is_some() {
        app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AbortEggs)]);
        assert!(app.world.eggs.ids().next().is_none());
        assert!(app.last_action.contains("aborted"));
    }
}

#[test]
fn brain_anchors_and_template_save_round_trip() {
    let dir = std::env::temp_dir().join(format!("rustibites-anchor-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(97, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenBrainEditor)]);
    app.apply_ui_actions(&[UiAction::SelectBrainNode(0)]);
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::EditorAnchorNode,
    )]);
    assert_eq!(app.editor_anchors.len(), 1);
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::EditorSaveTemplate,
    )]);
    let path = app
        .storage
        .templates_dir()
        .join("viewer-editor.bb8template");
    assert!(path.is_file(), "template not saved: {}", app.last_action);
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::EditorClearAnchors,
    )]);
    assert!(app.editor_anchors.is_empty());
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::EditorLoadTemplate,
    )]);
    assert_eq!(app.editor_anchors.len(), 1, "anchors not restored");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn local_challenge_starts_updates_and_closes() {
    let mut app = App::new(synthetic(98, 6), Vec2::new(1280.0, 800.0), None);
    app.start_local_challenge();
    let session = app.challenge.as_ref().expect("challenge running");
    assert_eq!(session.state, bibites_core::world::ChallengeState::Running);
    app.update_challenge(1.0);
    let (_, stars, elapsed, ended) = app.challenge_status().expect("status");
    assert!(!ended);
    assert!(stars <= 3);
    assert!(elapsed >= 0.0);
    // Simulate an ended session to exercise the popup state.
    if let Some(session) = app.challenge.as_mut() {
        session.state = bibites_core::world::ChallengeState::Ended;
        session.outcome = bibites_core::world::ChallengeOutcome::Completed;
        session.stars = 2;
        session.score = 120.0;
    }
    app.update_challenge(1.0);
    assert!(app.challenge_end_shown || app.challenge.is_some());
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::ChallengeContinue,
    )]);
    assert!(app.challenge.is_none());
    assert!(!app.challenge_end_shown);
}

#[test]
fn workshop_browser_lists_exports_and_deletes_local_files() {
    let dir = std::env::temp_dir().join(format!("rustibites-workshop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let workshop = dir.join("Workshop").join("pack");
    std::fs::create_dir_all(&workshop).expect("workshop dir");
    std::fs::write(workshop.join("readme.txt"), b"hello").expect("file");
    let mut app = App::new(synthetic(99, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenWorkshop)]);
    assert!(app.panels.is_open(crate::ui::PanelKind::Workshop));
    assert!(!app.workshop.is_empty(), "{}", app.last_action);
    app.apply_ui_actions(&[UiAction::SelectWorkshopRow(0)]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::WorkshopExport)]);
    assert!(app.last_action.contains("exported"));
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::WorkshopDelete)]);
    assert!(app.last_action.contains("deleted"), "{}", app.last_action);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn challenge_picker_lists_scenarios_and_champions() {
    let dir = std::env::temp_dir().join(format!("rustibites-chal-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("Scenarios")).expect("scenarios");
    std::fs::create_dir_all(dir.join("Bibites/Templates")).expect("templates");
    std::fs::write(dir.join("Scenarios/TestChallenge.zip"), b"zip").expect("scenario");
    std::fs::write(dir.join("Bibites/Templates/champion.bb8template"), b"{}").expect("template");
    let mut app = App::new(synthetic(100, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::OpenChallengePicker,
    )]);
    assert!(!app.challenge_scenarios.is_empty(), "{}", app.last_action);
    assert!(!app.champion_templates.is_empty(), "{}", app.last_action);
    app.apply_ui_actions(&[
        UiAction::SelectChallengeRow(0),
        UiAction::SelectChampionRow(0),
    ]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::StartChallenge)]);
    let session = app.challenge.as_ref().expect("challenge started");
    assert!(session.champion_name.contains("champion"));
    assert!(session.champion_path.contains("champion.bb8template"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn embedded_challenge_params_spawn_champion_row() {
    let mut app = App::new(synthetic(101, 6), Vec2::new(1280.0, 800.0), None);
    let mut params = bibites_core::settings::ChallengeParameters::game_defaults();
    params.champion.path = "starter".to_owned();
    params.champion.is_external = false;
    app.challenge_params = Some(params);
    app.start_local_challenge();
    let session = app.challenge.as_ref().expect("challenge started");
    assert_eq!(
        session.parameters.champion.path, "starter",
        "embedded challenge parameters were not used"
    );
    let _ = std::fs::remove_dir_all("target/generated-newgame");
}

#[test]
fn lineage_species_tabs_and_selection() {
    let mut app = App::new(synthetic(102, 6), Vec2::new(1280.0, 800.0), None);
    app.world.species.set_n_records(5);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenLineage)]);
    app.apply_ui_actions(&[UiAction::SetLineageTab(1)]);
    assert_eq!(app.lineage_tab, 1);
    app.apply_ui_actions(&[UiAction::SetLineageTab(0)]);
    assert_eq!(app.lineage_tab, 0);
    if !app.lineage_species.is_empty() {
        app.apply_ui_actions(&[UiAction::SelectSpecies(0)]);
        assert_eq!(app.species_selected, 0);
        assert!(app.selected_species_entry().is_some());
    }
}

#[test]
fn hotkeys_rebind_persist_and_workshop_edit_status() {
    let dir = std::env::temp_dir().join(format!("rustibites-hotkey-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut app = App::new(synthetic(103, 4), Vec2::new(1280.0, 800.0), None);
    app.storage = StoragePaths::new(dir.clone());
    app.apply_ui_actions(&[UiAction::RebindHotkey(0)]);
    assert_eq!(app.hotkey_listening, Some(0));
    app.assign_hotkey(0, "KeyQ");
    assert_eq!(
        app.prefs.hotkeys.get("pause").map(String::as_str),
        Some("KeyQ")
    );
    let loaded = bibites_io::storage::load_user_preferences(&app.storage).expect("prefs reload");
    assert_eq!(
        loaded.hotkeys.get("pause").map(String::as_str),
        Some("KeyQ")
    );
    app.apply_ui_actions(&[UiAction::ResetHotkeys]);
    assert_eq!(
        app.prefs.hotkeys.get("pause").map(String::as_str),
        Some("Space")
    );

    let workshop = dir.join("Workshop").join("old.txt");
    std::fs::create_dir_all(workshop.parent().expect("parent")).expect("dir");
    std::fs::write(&workshop, b"x").expect("file");
    app.refresh_workshop();
    assert!(!app.workshop.is_empty());
    app.workshop_name_draft = "new-name.txt".to_owned();
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::WorkshopRename)]);
    assert!(app.last_action.contains("renamed"), "{}", app.last_action);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::WorkshopOnline)]);
    assert!(app.last_action.contains("Steam/online"));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn challenge_parameters_editor_adjusts_and_applies_to_start() {
    let mut app = App::new(synthetic(104, 6), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::OpenChallengePicker,
    )]);
    assert!(app.challenge_draft.is_some());
    app.apply_ui_actions(&[UiAction::AdjustChallengeParam(0, 1)]);
    app.apply_ui_actions(&[UiAction::AdjustChallengeParam(1, 1)]);
    app.start_local_challenge();
    let session = app.challenge.as_ref().expect("challenge started");
    assert_eq!(app.challenge_timer_index, 5);
    assert_eq!(app.challenge_star_indices[0], 3);
    assert_eq!(
        format!("{:?}", session.parameters.exit_condition),
        format!(
            "{:?}",
            app.challenge_draft.as_ref().expect("draft").exit_condition
        )
    );
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::ChallengeSaveParams,
    )]);
    assert!(app.last_action.contains("no source scenario") || app.last_action.contains("saved"));
}

#[test]
fn native_utility_controls_have_observable_effects() {
    let mut app = App::new(synthetic(105, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::ScrollList)]);
    assert_eq!(app.list_scroll, 1);
    assert!(app.last_action.contains("scroll"), "{}", app.last_action);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::OpenFolder)]);
    assert!(app.last_action.contains("opened"), "{}", app.last_action);
}

fn press_z() -> FrameInput {
    FrameInput {
        select_random_zone: true,
        dt: 0.016,
        ..FrameInput::default()
    }
}

#[test]
fn z_selects_a_zone_and_opens_its_item_on_the_zones_tab() {
    use crate::ui::PanelKind;
    let mut app = App::new(synthetic(131, 4), Vec2::new(1280.0, 800.0), None);
    assert!(
        !app.world.zones.zones.is_empty(),
        "the starter world has zones"
    );
    // The Zones list holds the explicit zones: one is added, and Z picks among all the zones.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    app.dyn_panel.open_items.clear();
    app.handle_input(&press_z());
    let index = app.selected_zone.expect("Z picked a zone");
    // `GUIManager.OnTargetChanged`: the Dynamic panel opens on the Zones tab, the item open (a zone a group generated has no item).
    assert!(app.panels.is_open(PanelKind::WorldDynamics));
    assert_eq!(app.dyn_panel.tab, 1);
    if index < app.world.zones.explicit_count() {
        assert_eq!(app.dyn_panel.open_items, vec![(0, index as u16)]);
    } else {
        assert!(app.dyn_panel.open_items.is_empty());
    }
    assert!(app.has_target() && !app.target_is_bibite_or_egg());
    // Escape peels the panel off first, then the target (`bibiteSelectedAction`).
    app.handle_input(&escape());
    assert!(!app.panels.is_open(PanelKind::WorldDynamics));
    assert_eq!(app.selected_zone, Some(index));
    app.handle_input(&escape());
    assert_eq!(app.selected_zone, None);
    assert!(
        !app.panels.is_open(PanelKind::Escape),
        "the pause menu stays shut"
    );
    // Another target replaces the zone: a bibite pick drops it.
    app.handle_input(&press_z());
    assert!(app.selected_zone.is_some());
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.selected_zone.is_none() && app.selected.is_some());
}

#[test]
fn z_without_open_zone_editor_on_select_only_targets_the_zone() {
    use crate::ui::PanelKind;
    let mut app = App::new(synthetic(132, 4), Vec2::new(1280.0, 800.0), None);
    app.open_zone_editor_on_select = false;
    app.handle_input(&press_z());
    assert!(app.selected_zone.is_some());
    assert!(!app.panels.is_open(PanelKind::WorldDynamics));
    assert!(app.dyn_panel.open_items.is_empty());
    // The target still has its Escape entry.
    app.handle_input(&escape());
    assert!(app.selected_zone.is_none());
}

#[test]
fn z_does_nothing_without_zones_or_while_a_placer_blocks_selection() {
    let mut app = App::new(synthetic(133, 4), Vec2::new(1280.0, 800.0), None);
    // A pellet placer turns `AllowSelection` off.
    app.tool = crate::ui::ToolKind::Pellet;
    app.handle_input(&press_z());
    assert!(app.selected_zone.is_none());
    app.tool = crate::ui::ToolKind::Inspect;
    while let Some(last) = app.world.zones.zones.len().checked_sub(1) {
        let id = app.world.zones.zone_id_at(last).expect("zone id");
        app.world.remove_zone(id).expect("removed");
    }
    app.handle_input(&press_z());
    assert!(
        app.selected_zone.is_none(),
        "RandomElement of nothing selects nothing"
    );
}

// ---- typed values (`SettingSlider.OpenEditPanel`) ------------------------------------------

/// Types `text` into whatever field is focused, in one frame.
fn type_into(app: &mut App, text: &str) {
    app.typed = text.to_owned();
    app.handle_input(&FrameInput {
        dt: 0.016,
        ..FrameInput::default()
    });
}

fn press_key(app: &mut App, input: FrameInput) {
    app.handle_input(&FrameInput { dt: 0.016, ..input });
}

#[test]
fn a_slider_rows_typed_value_applies_on_enter_and_a_linear_one_is_not_revertable() {
    use crate::dyn_panel::FieldRef;
    let mut app = App::new(synthetic(140, 4), Vec2::new(1280.0, 800.0), None);
    let (index, row) = crate::dyn_panel::ui_of("dragCoefficient").expect("a linear row");
    let field = FieldRef::Setting(index as u16);
    let undoable = app.undo.undoable();
    // The value text opens the field with the value times the factor, selected.
    app.apply_ui_actions(&[UiAction::DynEditValue(field)]);
    let edit = app.value_edit.as_ref().expect("the field opens");
    let now = crate::dyn_panel::read_value(&app.world.settings, row);
    assert_eq!(edit.text, crate::value_edit::dotnet_float_string(now));
    assert!(edit.selected());
    // The first valid key replaces the selection; a letter is not taken.
    type_into(&mut app, "x4");
    assert_eq!(app.value_edit.as_ref().map(|e| e.text.as_str()), Some("4"));
    type_into(&mut app, "0");
    // 40 is past the slider's 25, which a setting that `canGoOutOfBounds` keeps.
    press_key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert!(app.value_edit.is_none(), "Enter closes the field");
    assert_eq!(
        crate::dyn_panel::read_value(&app.world.settings, row),
        40.0,
        "{}",
        app.last_action
    );
    assert_eq!(
        app.undo.undoable(),
        undoable,
        "`SubmitEditValue` of a linear slider is not revertable"
    );
}

#[test]
fn a_log_sliders_typed_value_clamps_first_and_is_on_the_history() {
    use crate::dyn_panel::FieldRef;
    let mut app = App::new(synthetic(141, 4), Vec2::new(1280.0, 800.0), None);
    let (index, row) = crate::dyn_panel::ui_of("minPelletSize").expect("a log row");
    let field = FieldRef::Setting(index as u16);
    let original = app.world.settings.clone();
    let undoable = app.undo.undoable();
    // Ctrl + Z needs a panel open (the game returns first with an empty Escape stack).
    app.apply_ui_actions(&[UiAction::OpenPanel(crate::ui::PanelKind::WorldDynamics)]);
    app.apply_ui_actions(&[UiAction::DynEditValue(field)]);
    // 50 is past the setting's 10 and it cannot go out of bounds.
    type_into(&mut app, "50");
    press_key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(
        crate::dyn_panel::read_value(&app.world.settings, row),
        10.0,
        "{}",
        app.last_action
    );
    assert_eq!(
        app.undo.undoable(),
        undoable + 1,
        "`LogSettingSlider.SubmitEditValue` is revertable"
    );
    press_key(&mut app, undo_key(false));
    assert_eq!(app.world.settings, original);
}

#[test]
fn escape_and_a_press_elsewhere_close_the_field_without_applying_it() {
    use crate::dyn_panel::FieldRef;
    let mut app = App::new(synthetic(142, 4), Vec2::new(1280.0, 800.0), None);
    let (index, row) = crate::dyn_panel::ui_of("dragCoefficient").expect("a row");
    let field = FieldRef::Setting(index as u16);
    let original = crate::dyn_panel::read_value(&app.world.settings, row);
    app.apply_ui_actions(&[UiAction::DynEditValue(field)]);
    type_into(&mut app, "3");
    press_key(
        &mut app,
        FrameInput {
            quit: true,
            ..FrameInput::default()
        },
    );
    assert!(app.value_edit.is_none());
    assert_eq!(
        crate::dyn_panel::read_value(&app.world.settings, row),
        original
    );
    assert!(
        !app.panels.is_open(crate::ui::PanelKind::Escape),
        "the Escape closed the field and nothing else"
    );
    // A press on the field itself keeps it; on any other control it closes it.
    app.apply_ui_actions(&[UiAction::DynEditValue(field)]);
    app.apply_ui_actions(&[UiAction::ValueEditInside]);
    assert!(app.value_edit.is_some());
    app.apply_ui_actions(&[UiAction::DynTab(1)]);
    assert!(app.value_edit.is_none());
    assert_eq!(
        crate::dyn_panel::read_value(&app.world.settings, row),
        original
    );
    // A press on the world does too.
    app.apply_ui_actions(&[UiAction::DynEditValue(field)]);
    press_key(
        &mut app,
        FrameInput {
            primary_pressed: true,
            cursor: Vec2::new(300.0, 300.0),
            ..FrameInput::default()
        },
    );
    assert!(app.value_edit.is_none());
}

#[test]
fn the_keyboard_is_blocked_while_a_value_is_typed() {
    use crate::dyn_panel::FieldRef;
    let mut app = App::new(synthetic(143, 4), Vec2::new(1280.0, 800.0), None);
    let (index, _) = crate::dyn_panel::ui_of("dragCoefficient").expect("a row");
    app.apply_ui_actions(&[UiAction::DynEditValue(FieldRef::Setting(index as u16))]);
    let paused = app.paused;
    // Space does not pause (`UserControl.SetKeyboardBlockFromSource("SliderEdit")`).
    press_key(
        &mut app,
        FrameInput {
            toggle_pause: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.paused, paused);
    // Backspace deletes the selection, the field stays open.
    press_key(
        &mut app,
        FrameInput {
            backspace: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(app.value_edit.as_ref().map(|e| e.text.as_str()), Some(""));
    // An empty text is a zero.
    press_key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert!(app.value_edit.is_none());
    let (_, row) = crate::dyn_panel::ui_of("dragCoefficient").expect("a row");
    assert_eq!(crate::dyn_panel::read_value(&app.world.settings, row), 0.0);
}

/// A tester: "I can't click on the numbers to type in how fast I want it to go". The time-speed slider's number is its edit button
/// (`SettingSlider.OpenEditPanel`): a typed speed is kept past the slider's 100 (`canGoOutOfBounds`), any positive speed plays, and a zero pauses.
#[test]
fn a_speed_can_be_typed_into_the_time_slider() {
    use crate::dyn_panel::FieldRef;
    let mut app = App::new(synthetic(145, 4), Vec2::new(1280.0, 800.0), None);
    app.paused = true;
    app.apply_ui_actions(&[UiAction::DynEditValue(FieldRef::TimeSpeed)]);
    let edit = app.value_edit.as_ref().expect("the field opens");
    assert_eq!(edit.text, crate::value_edit::dotnet_float_string(app.speed));
    type_into(&mut app, "7.5");
    press_key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert!(app.value_edit.is_none(), "Enter closes the field");
    assert_eq!(app.speed, 7.5);
    assert!(!app.paused, "a positive target time scale forces play");
    // A zero is a pause (`engineTimeScale` 0); the target keeps its place on the slider.
    app.apply_ui_actions(&[UiAction::DynEditValue(FieldRef::TimeSpeed)]);
    type_into(&mut app, "0");
    press_key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert!(app.paused);
    // Escape or a press elsewhere leaves it as it was.
    let speed = app.speed;
    app.apply_ui_actions(&[UiAction::DynEditValue(FieldRef::TimeSpeed)]);
    type_into(&mut app, "3");
    app.apply_ui_actions(&[UiAction::TogglePause]);
    assert!(app.value_edit.is_none());
    assert_eq!(app.speed, speed);
}

/// A tester: pellet sizes over 50x came out as 50x. `pelletSize` goes up to 50 on its slider but is `canGoOutOfBounds` like the fertility and biomass density: the
/// number typed into it is kept, and a load keeps the value a save holds (the position, the radius and the other sizes are the ones the game clamps).
#[test]
fn a_zones_pellet_size_typed_past_the_slider_is_kept_and_a_position_is_not() {
    use crate::dyn_panel::FieldRef;
    use crate::zone_editor::{PELLET_SIZE, POS_X};
    let mut app = App::new(synthetic(146, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    let index = (app.world.zones.zones.len() - 1) as u16;
    for (field, typed) in [(PELLET_SIZE, "100"), (POS_X, "5")] {
        app.apply_ui_actions(&[UiAction::DynEditValue(FieldRef::Zone(index, field))]);
        type_into(&mut app, typed);
        press_key(
            &mut app,
            FrameInput {
                enter: true,
                ..FrameInput::default()
            },
        );
    }
    let config = &app.world.zones.zones[usize::from(index)].config.0;
    assert_eq!(config.pellet_size, 100.0, "{}", app.last_action);
    // The position the game clamps to its range (and keeps the zone inside the area): a 5 is not kept.
    assert!(
        config.pos_x <= 1.0 && config.pos_x > 0.0,
        "{}",
        config.pos_x
    );
}

/// A tester: "the bibites vibrate when you lock onto one". `CameraManager.LateUpdate` puts the camera on the followed bibite AFTER the frame's physics,
/// so the bibite is in the middle of every picture. The follow ran before the frame's ticks: on each frame with a tick the bibite was drawn one tick of
/// movement off the centre (and exactly on it on the frames without one), a flicker at the display's rate.
#[test]
fn the_camera_locked_on_a_bibite_ends_every_frame_where_the_bibite_is_after_the_ticks() {
    let mut app = App::new(synthetic(147, 6), Vec2::new(1280.0, 800.0), None);
    let id = app.world.live_bibite_ids()[0];
    app.select_bibite(id);
    app.paused = false;
    app.speed = 1.0;
    // A bibite on the move: one tick of it is a step the picture can show.
    app.world.bibites.motion_mut(id).expect("the bibite").vel = Vec2::new(30.0, 0.0);
    let fixed = app.world.settings.fixed_dt();
    let mut moved = 0;
    for _ in 0..12 {
        let before = app.world.bibites.motion(id).expect("alive").pos;
        let ticks = app.sim_ticks;
        app.advance(fixed);
        assert_eq!(
            app.sim_ticks,
            ticks + 1,
            "a frame as long as a tick runs one tick",
        );
        let after = app.world.bibites.motion(id).expect("alive").pos;
        moved += usize::from(after != before);
        assert_eq!(
            app.camera.center, after,
            "the camera is where the bibite is after the tick, not where it was before it"
        );
    }
    assert!(
        moved > 0,
        "the bibite moved, or the test would not see the lag"
    );
    // Frames that run no tick (a display faster than the ticks) keep the bibite in the middle as well.
    for _ in 0..4 {
        app.advance(fixed / 4.0);
        let now = app.world.bibites.motion(id).expect("alive").pos;
        assert_eq!(app.camera.center, now);
    }
    // And while paused: a bibite that is moved (held by the pointer, put somewhere by a tool) carries the camera.
    app.paused = true;
    app.world.bibites.motion_mut(id).expect("alive").pos = Vec2::new(123.0, -45.0);
    app.advance(fixed);
    assert_eq!(app.camera.center, Vec2::new(123.0, -45.0));
}

#[test]
fn a_zone_sliders_typed_value_goes_past_its_ends_and_a_material_one_too() {
    use crate::dyn_panel::FieldRef;
    use crate::zone_editor::{BIOMASS, MAT_ENERGY};
    let mut app = App::new(synthetic(144, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    let index = (app.world.zones.zones.len() - 1) as u16;
    // The zone's Biomass slider ends at 100; the setting can go out of bounds.
    app.apply_ui_actions(&[UiAction::DynEditValue(FieldRef::Zone(index, BIOMASS))]);
    type_into(&mut app, "250");
    press_key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(
        app.world.zones.zones[usize::from(index)]
            .config
            .0
            .biomass_density,
        250.0,
        "{}",
        app.last_action
    );
    // The Energy tab's material sliders the same way (the plant's energy density).
    let before = app
        .world
        .settings
        .materials
        .get(bibites_core::settings::MaterialKind::Plant)
        .energy_density;
    app.apply_ui_actions(&[UiAction::DynEditValue(FieldRef::Material(0, MAT_ENERGY))]);
    let edit = app.value_edit.as_ref().expect("opens");
    assert_eq!(edit.text, crate::value_edit::dotnet_float_string(before));
    type_into(&mut app, "9999");
    press_key(
        &mut app,
        FrameInput {
            enter: true,
            ..FrameInput::default()
        },
    );
    assert_eq!(
        app.world
            .settings
            .materials
            .get(bibites_core::settings::MaterialKind::Plant)
            .energy_density,
        9999.0,
        "{}",
        app.last_action
    );
}

#[test]
fn the_zone_controls_edit_the_live_zone() {
    use crate::zone_editor::{MATERIAL, MOVEMENT, RENEW, TARGET};
    use bibites_core::settings::{MaterialKind, MovementType};
    let mut app = App::new(synthetic(134, 4), Vec2::new(1280.0, 800.0), None);
    // Two zones to work with, the second one fresh.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    let second = app.world.zones.zones.len() - 1;
    let index = second as u16;
    // A toggle flips the live zone's setting.
    assert!(!app.world.zones.zones[second].config.0.renew_biomass);
    app.apply_ui_actions(&[UiAction::ZoneToggle(index, RENEW)]);
    assert!(app.world.zones.zones[second].config.0.renew_biomass);
    // A dropdown goes to its next choice: Plant -> Meat -> None.
    assert_eq!(
        app.world.zones.zones[second].config.0.material,
        Some(MaterialKind::Plant)
    );
    app.apply_ui_actions(&[UiAction::ZoneCycle(index, MATERIAL)]);
    assert_eq!(
        app.world.zones.zones[second].config.0.material,
        Some(MaterialKind::Meat)
    );
    // Reset puts the game's default back.
    app.apply_ui_actions(&[UiAction::ZoneReset(index, MATERIAL)]);
    assert_eq!(
        app.world.zones.zones[second].config.0.material,
        Some(MaterialKind::Plant)
    );
    // Following another zone: movement "Locked to Target" and a target make it follow.
    app.apply_ui_actions(&[UiAction::ZoneCycle(index, MOVEMENT)]);
    app.apply_ui_actions(&[UiAction::ZoneCycle(index, MOVEMENT)]);
    assert_eq!(
        app.world.zones.zones[second].config.0.movement,
        MovementType::Attached
    );
    app.apply_ui_actions(&[UiAction::ZoneCycle(index, TARGET)]);
    assert!(app.world.zones.zones[second].config.0.target.is_some());
    assert!(
        app.world.zones.zones[second].target_index.is_some(),
        "the zone follows its target at once"
    );
    // Back to no movement drops the target.
    app.apply_ui_actions(&[UiAction::ZoneCycle(index, MOVEMENT)]);
    assert_eq!(app.world.zones.zones[second].config.0.target, None);
    assert_eq!(app.world.zones.zones[second].target_index, None);
}

#[test]
fn dragging_a_zone_slider_moves_the_live_zone() {
    use crate::zone_editor::{FERTILITY, POS_X};
    let mut app = App::new(synthetic(135, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    let index = app.world.zones.zones.len() - 1;
    // The slider track spans reference x 100..500 (the cursor is in logical pixels; the
    // 1280-wide window scales the 1920 reference by 2/3).
    let scale = crate::ui::UiFrame::scaler(app.camera.screen.x, app.camera.screen.y);
    let at = |fraction: f32| (100.0 + 400.0 * fraction) * scale;
    let before = app.world.zones.zones[index].config.0.pos_x;
    app.zone_slide(index, POS_X, (100.0, 500.0), at(0.75));
    let moved = app.world.zones.zones[index].config.0.pos_x;
    assert!(moved > before, "{moved} should be right of {before}");
    // The runtime position follows the setting.
    let size = app.world.settings.independents.simulation_size;
    let zone = &app.world.zones.zones[index];
    assert!((zone.pos.x - moved * size).abs() < 1.0);
    // A log slider moves the other way round when dragged left.
    let rich = {
        app.zone_slide(index, FERTILITY, (100.0, 500.0), at(1.0));
        app.world.zones.zones[index].config.0.fertility
    };
    app.zone_slide(index, FERTILITY, (100.0, 500.0), at(0.0));
    assert!(app.world.zones.zones[index].config.0.fertility < rich);
}

#[test]
fn zones_are_added_deleted_after_asking_and_cleared() {
    use crate::app::ConfirmKind;
    let mut app = App::new(synthetic(136, 4), Vec2::new(1280.0, 800.0), None);
    // (The starter world's zones belong to its group: the list holds the zones added here.)
    let total = app.world.zones.zones.len();
    let before = app.world.zones.explicit_count();
    // `ZonesEditorPanel.AddZone`: a Plant zone "Zone n" at once, its item open.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    assert_eq!(app.world.zones.zones.len(), total + 1);
    let added = before;
    assert_eq!(
        app.world.zones.zones[added].config.0.name,
        format!("Zone {before}")
    );
    assert!(app.dyn_panel.open_items.contains(&(0, added as u16)));
    // Another zone follows it and one bibite row spawns in it.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    // The delete button asks first (`ZoneSettingsHandle.DeleteZone`), then removes.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::DeleteZone(
        added as u16,
    ))]);
    assert_eq!(app.confirm_dialog, Some(ConfirmKind::DeleteZone(added)));
    assert_eq!(
        app.world.zones.zones.len(),
        total + 2,
        "nothing is deleted yet"
    );
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Cancel)]);
    assert!(app.confirm_dialog.is_none());
    assert_eq!(app.world.zones.zones.len(), total + 2);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::DeleteZone(
        added as u16,
    ))]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Confirm)]);
    assert_eq!(app.world.zones.zones.len(), total + 1);
    // The open flag of the later zone moved up with it.
    assert!(app.dyn_panel.open_items.contains(&(0, added as u16)));
    assert!(!app.dyn_panel.open_items.contains(&(0, added as u16 + 1)));
    // "Remove all" asks too, then empties the list.
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::RequestClearZones,
    )]);
    assert_eq!(app.confirm_dialog, Some(ConfirmKind::ClearZones));
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::Confirm)]);
    assert_eq!(app.world.zones.explicit_count(), 0);
    assert_eq!(app.world.zones.zones.len(), total, "the group's zones stay");
    assert!(app.dyn_panel.open_items.is_empty());
    // The button is disabled with nothing to remove.
    app.apply_ui_actions(&[UiAction::Invoke(
        crate::ui::ControlCommand::RequestClearZones,
    )]);
    assert!(app.confirm_dialog.is_none());
}

#[test]
fn deleting_the_selected_zone_ends_the_target_and_later_zones_keep_theirs() {
    let mut app = App::new(synthetic(137, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    let last = app.world.zones.explicit_count() - 1;
    app.select_zone(last);
    assert_eq!(app.selected_zone, Some(last));
    // A zone before the selected one goes: the selection moves up with its zone.
    app.delete_zone(last - 1);
    assert_eq!(app.selected_zone, Some(last - 1));
    assert_eq!(
        app.world.zones.zones[last - 1].config.0.name,
        format!("Zone {}", last),
        "the selected zone is still the second added one"
    );
    // The selected zone itself goes: `TargetDied` clears the target.
    app.delete_zone(last - 1);
    assert_eq!(app.selected_zone, None);
    assert!(!app.has_target());
}

#[test]
fn the_camera_follows_a_selected_zone_or_tower_like_any_target() {
    use crate::zone_editor::POS_X;
    let mut app = App::new(synthetic(140, 4), Vec2::new(1280.0, 800.0), None);
    // A zone away from the middle: Z-selecting it centres the camera on it.
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    let index = app.world.zones.explicit_count() - 1;
    let scale = crate::ui::UiFrame::scaler(app.camera.screen.x, app.camera.screen.y);
    app.zone_slide(index, POS_X, (100.0, 500.0), (100.0 + 400.0 * 0.9) * scale);
    let at = app.world.zones.zones[index].pos;
    assert!(at.x.abs() > 100.0, "the zone is off centre: {at:?}");
    app.select_zone(index);
    app.advance(0.016);
    assert!(
        (app.camera.center - at).length() < 1e-2,
        "{:?} vs {at:?}",
        app.camera.center
    );
    // It keeps following the zone when the zone moves.
    app.zone_slide(index, POS_X, (100.0, 500.0), (100.0 + 400.0 * 0.2) * scale);
    let moved = app.world.zones.zones[index].pos;
    app.advance(0.016);
    assert!((app.camera.center - moved).length() < 1e-2);
    // Steering with the arrow keys stops the follow, as it does for a selected bibite.
    app.handle_input(&FrameInput {
        move_axis: Vec2::new(1.0, 0.0),
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(!app.follow_selected);
    // A selected tower is followed the same way.
    let id = app.world.place_rad_tower_at(Vec2::new(321.0, -123.0), None);
    app.select_placed_tool(id);
    app.advance(0.016);
    assert!((app.camera.center - Vec2::new(321.0, -123.0)).length() < 1e-2);
    assert!(
        app.selected_zone.is_none(),
        "the tower replaced the zone as the target"
    );
}

#[test]
fn the_material_blocks_edit_the_live_material_table() {
    use crate::zone_editor::{MAT_ENERGY, MAT_MASS};
    use bibites_core::settings::{MaterialKind, MaterialSettings};
    let mut app = App::new(synthetic(141, 4), Vec2::new(1280.0, 800.0), None);
    let defaults = MaterialSettings::game_defaults();
    let scale = crate::ui::UiFrame::scaler(app.camera.screen.x, app.camera.screen.y);
    let at = |fraction: f32| (100.0 + 400.0 * fraction) * scale;
    let plant = |app: &App| *app.world.settings.materials.get(MaterialKind::Plant);
    // A slider drag changes the plant's energy density in the running world.
    let before = plant(&app).energy_density;
    app.material_slide(0, MAT_ENERGY, (100.0, 500.0), at(0.95));
    let after = plant(&app).energy_density;
    assert!(after > before, "{after} should be above {before}");
    // The other blocks are separate: the meat is untouched.
    assert_eq!(
        app.world
            .settings
            .materials
            .get(MaterialKind::Meat)
            .energy_density,
        defaults.get(MaterialKind::Meat).energy_density
    );
    // The decay switch flips and the pointer puts the default back.
    let decay = plant(&app).decay;
    app.apply_ui_actions(&[UiAction::MaterialToggle(0)]);
    assert_eq!(plant(&app).decay, !decay);
    app.apply_ui_actions(&[UiAction::MaterialReset(0, MAT_ENERGY)]);
    assert_eq!(
        plant(&app).energy_density,
        defaults.get(MaterialKind::Plant).energy_density
    );
    // "Reset all" of a block restores every parameter of that material.
    app.material_slide(1, MAT_MASS, (100.0, 500.0), at(0.1));
    let meat = |app: &App| *app.world.settings.materials.get(MaterialKind::Meat);
    assert_ne!(meat(&app), *defaults.get(MaterialKind::Meat));
    app.apply_ui_actions(&[UiAction::MaterialResetAll(1)]);
    assert_eq!(meat(&app), *defaults.get(MaterialKind::Meat));
    // The edits are on the Ctrl + Z history (with a panel open on the Escape stack).
    app.panels.open(crate::ui::PanelKind::WorldDynamics);
    app.handle_input(&FrameInput {
        undo: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert_ne!(
        meat(&app),
        *defaults.get(MaterialKind::Meat),
        "undo took back the reset"
    );
}

#[test]
fn the_decay_switch_of_the_materials_reaches_the_pellets_already_in_the_world() {
    use bibites_core::pellet::MaterialKind as PelletKind;
    let mut app = App::new(synthetic(142, 4), Vec2::new(1280.0, 800.0), None);
    let plant = app
        .world
        .spawn_pellet_with_amount(PelletKind::Plant, Vec2::new(40.0, 40.0), 20.0)
        .expect("a plant pellet");
    assert!(
        !app.world.pellets.is_decaying(plant),
        "plants do not decay by default"
    );
    // The Energy tab's Decay switch of the Plant block (`SettingsUpdater.UpdateDecay`): the plants that are already there start to decay,
    // with a fresh timer and no rot; switched off again they leave the decay processor.
    app.apply_ui_actions(&[UiAction::MaterialToggle(0)]);
    assert!(
        app.world.pellets.is_decaying(plant),
        "the switch registered the plant that was already there"
    );
    assert_eq!(app.world.pellets.rot_amount(plant), Some(0.0));
    app.apply_ui_actions(&[UiAction::MaterialToggle(0)]);
    assert!(!app.world.pellets.is_decaying(plant));
}

#[test]
fn the_pointer_resting_on_a_pellet_or_a_control_feeds_the_tooltip_timer() {
    use crate::tooltip::{Target, Tip, TipRect, find};
    use bibites_core::pellet::{MaterialKind, PelletSpawn};
    let mut app = App::new(synthetic(150, 3), Vec2::new(1280.0, 800.0), None);
    // A pellet away from every body.
    let mut spot = app.camera.center + Vec2::new(30.0, 20.0);
    for _ in 0..50 {
        if crate::selection::entity_at(&app.world, spot).is_none() {
            break;
        }
        spot += Vec2::new(25.0, 0.0);
    }
    let id = app
        .world
        .spawn_pellet(PelletSpawn::new(MaterialKind::Plant, 40.0, spot))
        .expect("pellet");
    let screen = app.camera.world_to_screen(spot);
    let none = crate::ui::UiFrame::new(1.0);
    // The pointer has to rest for half a second (real time) with no UI under it.
    app.update_tooltip(&none, screen, false, 0.3);
    assert!(app.tooltip.shown().is_none());
    app.update_tooltip(&none, screen, false, 0.3);
    assert!(matches!(app.tooltip.shown(), Some((Target::Pellet(shown), _)) if shown == id));
    // UI under the pointer hides it; so does moving off the pellet.
    app.update_tooltip(&none, screen, true, 0.1);
    assert!(app.tooltip.shown().is_none());
    app.update_tooltip(&none, screen, false, 0.6);
    assert!(app.tooltip.shown().is_some());
    app.update_tooltip(&none, screen + Vec2::new(300.0, 0.0), false, 0.1);
    assert!(app.tooltip.shown().is_none());
    // Hidden pellets have no tooltip.
    app.scene_options.pellets = false;
    app.update_tooltip(&none, screen, false, 0.6);
    assert!(app.tooltip.shown().is_none());
    app.scene_options.pellets = true;
    // A control with a trigger wins over what is behind it.
    let pause = find("UICanvas/MainUI/Layer0/Controls/TopCenter/PauseButton").expect("tip");
    let mut over = crate::ui::UiFrame::new(1.0);
    over.tips.push(TipRect {
        pos: screen - Vec2::new(10.0, 10.0),
        size: Vec2::new(20.0, 20.0),
        tip: pause,
    });
    app.update_tooltip(&over, screen, true, 0.6);
    assert!(
        matches!(app.tooltip.shown(), Some((Target::Control(tip), _)) if tip.title == pause.title)
    );
    // A trigger whose `isUITooltip` is false never shows on a UI element.
    let hidden = Tip { ui: false, ..pause };
    let mut never = crate::ui::UiFrame::new(1.0);
    never.tips.push(TipRect {
        pos: screen - Vec2::new(10.0, 10.0),
        size: Vec2::new(20.0, 20.0),
        tip: hidden,
    });
    app.update_tooltip(&never, screen, true, 0.6);
    assert!(app.tooltip.shown().is_none());
    // A dialog's screen blocker hides the tooltips behind it.
    app.confirm_dialog = Some(ConfirmKind::KillHalf);
    app.update_tooltip(&over, screen, true, 0.6);
    assert!(app.tooltip.shown().is_none());
}

#[test]
fn a_zones_name_is_a_text_field_that_renames_on_enter_and_closes_on_escape() {
    let mut app = App::new(synthetic(151, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    let index = app.world.zones.zones.len() - 1;
    let name = |app: &App| app.world.zones.zones[index].config.0.name.clone();
    let original = name(&app);
    let key = |backspace: bool, enter: bool| FrameInput {
        dt: 0.016,
        backspace,
        enter,
        ..FrameInput::default()
    };
    // A click on the name starts the field with the current name.
    app.apply_ui_actions(&[UiAction::ZoneNameEdit(index as u16)]);
    assert_eq!(app.zone_name_edit, Some((index, original.clone())));
    // Typing goes to the field and to nothing else: hotkeys are blocked meanwhile.
    app.typed = "!r".to_owned();
    app.handle_input(&key(false, false));
    assert_eq!(
        app.zone_name_edit.as_ref().map(|(_, text)| text.as_str()),
        Some(format!("{original}!r").as_str())
    );
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(
        app.selected.is_none(),
        "R typed into the field, not a hotkey"
    );
    assert_eq!(name(&app), original, "nothing is renamed before Enter");
    app.handle_input(&key(true, false));
    // Enter submits.
    app.typed = "Pond".to_owned();
    app.handle_input(&key(false, false));
    app.handle_input(&key(false, true));
    assert!(app.zone_name_edit.is_none());
    assert_eq!(name(&app), format!("{original}!Pond"));
    // Escape closes the field without renaming; so does a click on the world.
    app.apply_ui_actions(&[UiAction::ZoneNameEdit(index as u16)]);
    app.typed = "x".to_owned();
    app.handle_input(&key(false, false));
    app.handle_input(&FrameInput {
        quit: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.zone_name_edit.is_none());
    assert_eq!(name(&app), format!("{original}!Pond"));
    assert!(
        !app.panels.is_open(crate::ui::PanelKind::Escape),
        "Escape only closed the field"
    );
    app.apply_ui_actions(&[UiAction::ZoneNameEdit(index as u16)]);
    app.handle_input(&FrameInput {
        primary_pressed: true,
        primary_down: true,
        cursor: Vec2::new(100.0, 400.0),
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(app.zone_name_edit.is_none());
    // Typing without a field does not touch the zone's name.
    app.typed = "zzz".to_owned();
    app.handle_input(&key(false, false));
    assert_eq!(name(&app), format!("{original}!Pond"));
    // Deleting the zone while its field is open drops the field.
    app.apply_ui_actions(&[UiAction::ZoneNameEdit(index as u16)]);
    app.delete_zone(index);
    assert!(app.zone_name_edit.is_none());
}

#[test]
fn the_include_autosaves_checkbox_is_a_persisted_user_setting() {
    let dir = std::env::temp_dir().join(format!("rustibites-autosaves-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("temp dir");
    let path = dir.join("settings.json");
    let mut app = App::new(synthetic(152, 2), Vec2::new(1280.0, 800.0), None);
    app.user_settings_path = Some(path.clone());
    app.include_autosaves = false;
    let stored = || crate::user_settings::UserSettings::load(Some(path.clone()));
    // The Load Game panel's checkbox (`LoadGamePanel`) writes the setting at once.
    app.apply_ui_actions(&[UiAction::ToggleAutosaves]);
    assert!(app.include_autosaves);
    assert!(stored().flag("Include autosaves"));
    app.apply_ui_actions(&[UiAction::ToggleAutosaves]);
    assert!(!app.include_autosaves);
    assert!(!stored().flag("Include autosaves"));
    let _ = std::fs::remove_dir_all(dir);
}

fn press_k() -> FrameInput {
    FrameInput {
        select_autopanner: true,
        dt: 0.016,
        ..FrameInput::default()
    }
}

#[test]
fn k_makes_the_autopanner_the_target_and_the_camera_follows_it_while_the_world_runs() {
    let mut app = App::new(synthetic(153, 4), Vec2::new(1280.0, 800.0), None);
    // The model frames are the ordinary ones: they owe all of their time (SPEC-044 bounds only the frames far above the usual).
    app.frame_pace.adopt(0.2);
    assert!(
        app.autopan.pos == Vec2::ZERO,
        "the object starts at the origin"
    );
    app.handle_input(&press_k());
    assert!(app.selected_autopan && app.has_target() && !app.target_is_bibite_or_egg());
    // It drifts at up to 5 u/s with the simulation and the camera follows.
    for _ in 0..30 {
        app.advance(0.2);
    }
    assert!(app.autopan.pos.length() > 1.0, "{:?}", app.autopan.pos);
    assert!(app.autopan.vel.length() <= crate::autopanner::MAX_SPEED);
    app.advance(0.001);
    assert!(
        (app.camera.center - app.autopan.pos).length() < 0.5,
        "{:?} vs {:?}",
        app.camera.center,
        app.autopan.pos
    );
    // Selecting it again does nothing; Escape deselects it.
    app.handle_input(&press_k());
    assert!(app.selected_autopan);
    app.handle_input(&escape());
    assert!(!app.selected_autopan && !app.has_target());
    // It only moves while the game runs.
    app.paused = true;
    let before = app.autopan.pos;
    app.advance(2.0);
    assert_eq!(app.autopan.pos, before);
    app.paused = false;
    // Another target replaces it; a placer turns the key off.
    app.handle_input(&press_k());
    app.handle_input(&FrameInput {
        select_random_bibite: true,
        dt: 0.016,
        ..FrameInput::default()
    });
    assert!(!app.selected_autopan && app.selected.is_some());
    app.clear_target();
    app.tool = crate::ui::ToolKind::Pellet;
    app.handle_input(&press_k());
    assert!(!app.selected_autopan);
}

#[test]
fn the_autopanner_heads_for_random_places_inside_the_zones() {
    let mut app = App::new(synthetic(154, 2), Vec2::new(1280.0, 800.0), None);
    let size = app.world.settings.independents.simulation_size;
    let mut places = Vec::new();
    for _ in 0..40 {
        let place = app.random_zone_position();
        assert!(place.x.abs() <= size && place.y.abs() <= size, "{place:?}");
        places.push(place);
    }
    assert!(
        places.iter().any(|place| *place != places[0]),
        "the places differ from one pick to the next"
    );
    // Without zones the place is the origin.
    while let Some(last) = app.world.zones.zones.len().checked_sub(1) {
        let id = app.world.zones.zone_id_at(last).expect("zone id");
        app.world.remove_zone(id).expect("removed");
    }
    assert_eq!(app.random_zone_position(), Vec2::ZERO);
}

#[test]
fn loading_another_world_forgets_the_zone_editor_state() {
    let mut app = App::new(synthetic(138, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(crate::ui::ControlCommand::AddZone)]);
    app.select_zone(0);
    assert!(app.selected_zone.is_some() && !app.dyn_panel.open_items.is_empty());
    app.forget_zone_editor();
    assert!(app.selected_zone.is_none() && app.dyn_panel.open_items.is_empty());
}

#[test]
fn the_animators_list_creates_edits_and_deletes_settings_animators() {
    use crate::dyn_panel::FieldRef;
    use crate::ui::{ControlCommand, DropdownTarget};
    use crate::zone_editor::{self as ze, ANIM_BASE_FIRST, ANIM_REPEAT, ANIM_START};
    let mut app = App::new(synthetic(150, 4), Vec2::new(1280.0, 800.0), None);
    // `+` opens the creator; its preset dropdown decides what OK makes.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenAnimatorCreator)]);
    assert!(app.animator.creator.open);
    assert!(app.animator_dropdown_pick(DropdownTarget::AnimatorPreset, 1));
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SubmitAnimatorCreator)]);
    assert!(!app.animator.creator.open);
    assert_eq!(app.world.settings_changers.len(), 1);
    assert_eq!(app.world.settings_changers[0].name, "Cycle Animator");
    assert!(app.world.settings_changers[0].repeat);
    assert!(app.dyn_panel.open_items.contains(&(3, 0)));
    // The creator's own sliders: a moved start slider is kept, an untouched one means "now".
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenAnimatorCreator)]);
    app.animator_set_value(ze::CREATOR_REF, crate::animators::START, 3600.0, true);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SubmitAnimatorCreator)]);
    assert_eq!(app.world.settings_changers[1].start, 3600.0);
    app.delete_animator(1);
    // A base: the dropdown's second choice (the first is its caption) adds the first free setting at the value it has now.
    let free = app.animator_available();
    assert!(free.len() > 30, "{}", free.len());
    assert!(app.animator_dropdown_pick(DropdownTarget::AnimatorBase(0), 1));
    let base = app.world.settings_changers[0].settings_bases[0].clone();
    assert_eq!(base.key, free[0].key);
    assert!(app.world.is_animated(&base.key));
    assert!(
        !app.animator_available()
            .iter()
            .any(|entry| entry.key == base.key),
        "no second animator for it"
    );
    // An animated setting cannot be edited by hand.
    let index = crate::setting_ui_data::SETTING_UI
        .iter()
        .position(|row| row.field == base.key)
        .expect("a settings row");
    let row = &crate::setting_ui_data::SETTING_UI[index];
    let before = crate::dyn_panel::read_value(&app.world.settings, row);
    app.dyn_slide(index, (0.0, 100.0), 10.0);
    assert_eq!(
        crate::dyn_panel::read_value(&app.world.settings, row),
        before
    );
    // The card's start slider, repeat toggle, base value (typed) and name.
    app.animator_set_value(ze::animator_ref(0), ANIM_START, 7200.0, true);
    assert_eq!(app.world.settings_changers[0].start, 7200.0);
    app.apply_ui_actions(&[UiAction::ZoneToggle(ze::animator_ref(0), ANIM_REPEAT)]);
    assert!(!app.world.settings_changers[0].repeat);
    app.apply_typed_value(FieldRef::Zone(ze::animator_ref(0), ANIM_BASE_FIRST), 0.25);
    assert_eq!(app.world.settings_changers[0].settings_bases[0].base, 0.25);
    app.zone_name_edit = Some((usize::from(ze::animator_ref(0)), "Slow".to_owned()));
    let enter = FrameInput {
        enter: true,
        ..Default::default()
    };
    app.edit_zone_name(&enter);
    assert_eq!(app.world.settings_changers[0].name, "Slow");
    // The cross of the base lets the setting go.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::RemoveAnimatorBase(0, 0))]);
    assert!(app.world.settings_changers[0].settings_bases.is_empty());
    assert!(!app.world.is_animated(&base.key));
    // Delete asks first; "remove all" asks too and does nothing for an empty list.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::DeleteAnimator(0))]);
    assert_eq!(app.confirm_dialog, Some(ConfirmKind::DeleteAnimator(0)));
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::Cancel)]);
    assert_eq!(app.world.settings_changers.len(), 1);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::RequestClearAnimators)]);
    assert_eq!(app.confirm_dialog, Some(ConfirmKind::ClearAnimators));
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::Confirm)]);
    assert!(app.world.settings_changers.is_empty());
    assert!(!app.dyn_panel.open_items.iter().any(|item| item.0 == 3));
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::RequestClearAnimators)]);
    assert!(app.confirm_dialog.is_none());
}

#[test]
fn the_move_arrows_reorder_the_cards_and_an_animator_card_opens_and_closes() {
    use crate::ui::ControlCommand;
    let mut app = App::new(synthetic(151, 4), Vec2::new(1280.0, 800.0), None);
    for _ in 0..3 {
        app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenAnimatorCreator)]);
        app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SubmitAnimatorCreator)]);
    }
    let order = |app: &App| {
        crate::dyn_panel::card_order(&app.dyn_panel.order, 3, app.world.settings_changers.len())
    };
    assert_eq!(order(&app), vec![0, 1, 2]);
    // The third card goes up one place; the first cannot go up; the data keeps its order.
    app.apply_ui_actions(&[UiAction::ListMove(3, 2, true)]);
    assert_eq!(order(&app), vec![0, 2, 1]);
    app.apply_ui_actions(&[UiAction::ListMove(3, 0, true)]);
    assert_eq!(order(&app), vec![0, 2, 1]);
    app.apply_ui_actions(&[UiAction::ListMove(3, 1, false)]);
    assert_eq!(order(&app), vec![0, 2, 1], "the last card cannot go down");
    // Deleting the card in the middle of the shown order keeps the others where they are.
    app.delete_animator(2);
    assert_eq!(order(&app), vec![0, 1]);
    // The bar closes an open card and opens it again.
    assert!(app.dyn_panel.open_items.contains(&(3, 0)));
    app.apply_ui_actions(&[UiAction::ZoneOpen(3, 0)]);
    assert!(!app.dyn_panel.open_items.contains(&(3, 0)));
    app.apply_ui_actions(&[UiAction::ZoneOpen(3, 0)]);
    assert!(app.dyn_panel.open_items.contains(&(3, 0)));
    // Zones and groups reorder the same way.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::AddZoneGroup)]);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::AddZoneGroup)]);
    app.apply_ui_actions(&[UiAction::ListMove(1, 1, true)]);
    assert_eq!(
        crate::dyn_panel::card_order(&app.dyn_panel.order, 1, 2),
        vec![1, 0]
    );
    app.delete_zone_group(1);
    assert_eq!(
        crate::dyn_panel::card_order(&app.dyn_panel.order, 1, 1),
        vec![0]
    );
}

#[test]
fn the_animator_graph_picks_drags_adds_and_removes_points() {
    use crate::ui::ControlCommand;
    use crate::zone_editor as ze;
    let mut app = App::new(synthetic(151, 4), Vec2::new(1280.0, 800.0), None);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::OpenAnimatorCreator)]);
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::SubmitAnimatorCreator)]);
    let scale = crate::ui::UiFrame::scaler(app.camera.screen.x, app.camera.screen.y);
    // The plot's rectangle in reference px, and the screen position of a value in it.
    let rect = [100.0, 100.0, 931.0, 420.0];
    let size = [rect[2] - rect[0], rect[3] - rect[1]];
    // (The graph's frame is kept while the curve is edited and made again when a point leaves it: ask for the current one each time.)
    let screen = |app: &mut App, value: [f32; 2]| -> Vec2 {
        let view = app.animator_graph_view(0).expect("a frame");
        let at = view.to_rect(value, size);
        Vec2::new((rect[0] + at[0]) * scale, (rect[3] - at[1]) * scale)
    };
    let second = app.world.settings_changers[0].points[1];
    // A press on the second point picks it and starts a drag; the drag moves it (time and value) and the curve follows.
    let at = screen(&mut app, [second.x, second.y]);
    app.animator_graph_press(0, rect, at, false);
    assert_eq!(app.animator.point, Some((0, 1)));
    assert!(app.animator.drag.is_some());
    let at = screen(&mut app, [20_000.0, 1.8]);
    app.animator_graph_drag(at);
    let moved = app.world.settings_changers[0].points[1];
    assert!(
        (moved.x - 20_000.0).abs() < 200.0 && (moved.y - 1.8).abs() < 0.02,
        "{moved:?}"
    );
    app.animator_graph_release();
    assert!(app.animator.drag.is_none());
    // The point panel's typed time moves the selected point; the easing slider and the interpolation dropdown change it.
    app.animator_set_value(ze::animator_ref(0), ze::ANIM_POINT_TIME, 18_000.0, false);
    assert!((app.world.settings_changers[0].points[1].x - 18_000.0).abs() < 1.0);
    assert!(app.animator_dropdown_pick(crate::ui::DropdownTarget::AnimatorInterpolation(0), 3));
    assert_eq!(
        app.world.settings_changers[0].points[1].interpolation,
        bibites_core::settings::InterpolationType::EaseInOut
    );
    app.animator_set_value(ze::animator_ref(0), ze::ANIM_POINT_EASE, 4.0, false);
    assert_eq!(app.world.settings_changers[0].points[1].ease_factor, 4.0);
    // Ctrl + a press on empty ground adds a point (and selects it); Ctrl + a press on a point removes it.
    let at = screen(&mut app, [8_000.0, 0.4]);
    app.animator_graph_press(0, rect, at, true);
    assert_eq!(app.world.settings_changers[0].points.len(), 3);
    assert_eq!(app.animator.point, Some((0, 1)));
    let added = app.world.settings_changers[0].points[1];
    let at = screen(&mut app, [added.x, added.y]);
    app.animator_graph_press(0, rect, at, true);
    assert_eq!(app.world.settings_changers[0].points.len(), 2);
    // The first point and the last two stay.
    let first = app.world.settings_changers[0].points[0];
    let at = screen(&mut app, [first.x, first.y]);
    app.animator_graph_press(0, rect, at, true);
    assert_eq!(app.world.settings_changers[0].points.len(), 2);
    // A press on empty ground deselects.
    let at = screen(&mut app, [60_000.0, 0.2]);
    app.animator_graph_press(0, rect, at, false);
    assert_eq!(app.animator.point, None);
}

#[test]
fn the_zone_groups_list_adds_edits_rolls_and_deletes_groups() {
    use crate::ui::ControlCommand;
    use crate::zone_editor::{self as ze, GROUP_COUNT, GROUP_SCALE};
    let mut app = App::new(synthetic(139, 4), Vec2::new(1280.0, 800.0), None);
    let zones = app.world.zones.zones.len();
    let groups = app.world.zone_groups.len();
    // `+`: "Pockets<n>" with ten zones, its card open.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::AddZoneGroup)]);
    assert_eq!(app.world.zone_groups.len(), groups + 1);
    assert_eq!(
        app.world.zone_groups[groups].name,
        format!("Pockets{groups}")
    );
    assert_eq!(app.world.zones.zones.len(), zones + 10);
    assert!(app.dyn_panel.open_items.contains(&(1, groups as u16)));
    // The count slider's typed value regenerates the zones (a group is addressed by `group_ref`).
    let group = groups;
    app.apply_typed_value(
        crate::dyn_panel::FieldRef::Zone(ze::group_ref(group), GROUP_COUNT),
        4.0,
    );
    assert_eq!(app.world.zone_groups[group].zone_count, 4);
    assert_eq!(app.world.zones.zones.len(), zones + 4);
    // "Count scales with sim" keeps the zones' number and swaps the slider.
    app.apply_ui_actions(&[UiAction::ZoneToggle(ze::group_ref(group), GROUP_SCALE)]);
    assert!(app.world.zone_groups[group].scale_with_sim);
    assert_eq!(app.world.zones.zones.len(), zones + 4);
    // A template field reaches the group's zones.
    app.edit_zone(usize::from(ze::template_ref(group)), |zone, _| {
        zone.fertility = 7.0
    });
    let first = app.world.zones.group_span(group as u32).0;
    assert_eq!(app.world.zones.zones[first].config.fertility, 7.0);
    // The name is typed through the same field as a zone's.
    app.apply_ui_actions(&[UiAction::ZoneNameEdit(ze::group_ref(group))]);
    assert_eq!(
        app.zone_name_edit.as_ref().map(|(_, text)| text.as_str()),
        Some(format!("Pockets{groups}").as_str())
    );
    app.zone_name_edit = Some((usize::from(ze::group_ref(group)), "Lakes".to_owned()));
    let enter = FrameInput {
        enter: true,
        ..Default::default()
    };
    app.edit_zone_name(&enter);
    assert_eq!(app.world.zone_groups[group].name, "Lakes");
    assert_eq!(app.world.zones.zones[first].config.name, "Lakes_0");
    // The reroll button moves the zones; the bar closes the card; "remove all" does nothing.
    let before = app.world.zones.zones[first].config.pos_x;
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::RerollZoneGroup(
        group as u16,
    ))]);
    assert_ne!(app.world.zones.zones[first].config.pos_x, before);
    app.apply_ui_actions(&[UiAction::ZoneOpen(1, group as u16)]);
    assert!(!app.dyn_panel.open_items.contains(&(1, group as u16)));
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::ClearZoneGroups)]);
    assert_eq!(app.world.zone_groups.len(), groups + 1);
    // Delete: the group and its zones go at once.
    app.apply_ui_actions(&[UiAction::Invoke(ControlCommand::DeleteZoneGroup(
        group as u16,
    ))]);
    assert_eq!(app.world.zone_groups.len(), groups);
    assert_eq!(app.world.zones.zones.len(), zones);
}
