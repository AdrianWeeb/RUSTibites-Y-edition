use super::*;

#[test]
fn dot_mesh_keeps_pixel_alignment_and_u16_indices_within_each_batch() {
    let camera = Camera::new(Vec2::ZERO, 2.0, Vec2::new(100.0, 100.0));
    let mut mesh = macroquad::models::Mesh {
        vertices: Vec::with_capacity(DOT_BATCH_MAX_VERTICES),
        indices: Vec::with_capacity(DOT_BATCH_MAX_POINTS * 6),
        texture: None,
    };
    let dot = Dot {
        center: Vec2::new(1.0, 2.0),
        half: 0.1,
        color: [10, 20, 30, 40],
    };
    assert!(append_dot_mesh(&mut mesh, &camera, dot));
    assert_eq!(mesh.vertices.len(), 4);
    assert_eq!(mesh.indices, [0, 1, 2, 0, 2, 3]);
    assert_eq!(
        (mesh.vertices[0].position.x, mesh.vertices[0].position.y),
        (52.0, 46.0)
    );
    assert_eq!(
        (mesh.vertices[2].position.x, mesh.vertices[2].position.y),
        (53.0, 47.0)
    );

    mesh.vertices.clear();
    mesh.indices.clear();
    for _ in 0..DOT_BATCH_MAX_POINTS {
        assert!(append_dot_mesh(&mut mesh, &camera, dot));
    }
    assert_eq!(mesh.vertices.len(), DOT_BATCH_MAX_VERTICES);
    assert_eq!(mesh.indices.len(), DOT_BATCH_MAX_POINTS * 6);
    assert_eq!(
        mesh.indices.iter().copied().max(),
        Some((DOT_BATCH_MAX_VERTICES - 1) as u16)
    );
    assert!(DOT_BATCH_MAX_VERTICES <= usize::from(u16::MAX) + 1);
}

#[test]
fn batch_caps_stay_strictly_below_macroquad_defaults() {
    let conf = macroquad::conf::Conf::default();
    let max_verts = conf.draw_call_vertex_capacity;
    let max_indices = conf.draw_call_index_capacity;
    assert!(
        BIBITE_BATCH_MAX_VERTICES < max_verts,
        "bibite vertices {BIBITE_BATCH_MAX_VERTICES} must be < {max_verts}"
    );
    assert!(
        BIBITE_BATCH_MAX_INDICES < max_indices,
        "bibite indices {BIBITE_BATCH_MAX_INDICES} must be < {max_indices}"
    );
    assert!(
        DOT_BATCH_MAX_VERTICES < max_verts,
        "dot vertices {DOT_BATCH_MAX_VERTICES} must be < {max_verts}"
    );
    assert!(
        DOT_BATCH_MAX_INDICES < max_indices,
        "dot indices {DOT_BATCH_MAX_INDICES} must be < {max_indices}"
    );
}

#[test]
fn dot_batch_chunking_covers_all_points_in_order_within_cap() {
    let total = DOT_BATCH_MAX_POINTS * 3 + 17;
    let indices: Vec<usize> = (0..total).collect();
    let mut visited = Vec::with_capacity(total);
    for chunk in indices.chunks(DOT_BATCH_MAX_POINTS) {
        assert!(!chunk.is_empty());
        assert!(chunk.len() <= DOT_BATCH_MAX_POINTS);
        assert!(chunk.len() * 4 <= DOT_BATCH_MAX_VERTICES);
        assert!(chunk.len() * 6 <= DOT_BATCH_MAX_INDICES);
        visited.extend_from_slice(chunk);
    }
    assert_eq!(visited, indices);
}

#[test]
fn bibite_batch_flush_rule_never_exceeds_cap_or_splits_bent_tail_sprite() {
    // Sequence of 1-strip and 6-strip sprites crossing multiple batch boundaries,
    // including the exact boundary where a 6-strip sprite would overflow by 1 strip.
    let mut pattern = vec![1usize; DRAW_BATCH_MAX_QUADS - 3];
    pattern.push(TAIL_WARP_MESH_SEGMENTS);
    pattern.extend(std::iter::repeat_n(TAIL_WARP_MESH_SEGMENTS, 200));
    pattern.extend(std::iter::repeat_n(1usize, 900));

    let mut cur_v = 0usize;
    let mut cur_i = 0usize;
    let mut flushes = 0usize;
    for &segments in &pattern {
        if should_flush_bibite_batch(cur_v, cur_i, segments) {
            assert!(cur_v > 0 && cur_i > 0);
            assert!(cur_v <= BIBITE_BATCH_MAX_VERTICES);
            assert!(cur_i <= BIBITE_BATCH_MAX_INDICES);
            cur_v = 0;
            cur_i = 0;
            flushes += 1;
        }
        cur_v += segments * 4;
        cur_i += segments * 6;
        assert!(cur_v <= BIBITE_BATCH_MAX_VERTICES);
        assert!(cur_i <= BIBITE_BATCH_MAX_INDICES);
    }
    assert!(flushes >= 3);
}

#[test]
fn dot_mesh_skips_non_finite_centres_without_changing_the_batch() {
    let camera = Camera::new(Vec2::ZERO, 1.0, Vec2::new(100.0, 100.0));
    let mut mesh = macroquad::models::Mesh {
        vertices: Vec::new(),
        indices: Vec::new(),
        texture: None,
    };
    let dot = Dot {
        center: Vec2::new(f32::NAN, 0.0),
        half: 1.0,
        color: [255; 4],
    };
    assert!(!append_dot_mesh(&mut mesh, &camera, dot));
    assert!(mesh.vertices.is_empty() && mesh.indices.is_empty());
}

/// All the cells `radio_cells` draws for a whole area at `time`: `(centre distance over the radius, rgba)`.
fn radio_field(radius: f32, time: f32) -> Vec<(f32, Rgba)> {
    let everything = (Vec2::new(-1.0e6, -1.0e6), Vec2::new(1.0e6, 1.0e6));
    let mut out = Vec::new();
    radio_cells(Vec2::ZERO, radius, time, everything, |a, b, rgba| {
        out.push((((a + b) * 0.5).length() / radius, rgba))
    });
    out
}

#[test]
fn a_radiation_area_pulses_with_the_games_program_and_fades_to_its_rim() {
    // At a quarter of the wave period (`_animationSpeed` 0.25: a pulse every 4 s) the glow is at its peak.
    let peak = radio_field(400.0, 1.0);
    assert!(peak.len() > 5_000, "{} cells", peak.len());
    for (distance, rgba) in &peak {
        // `_Color` (176, 255, 0, 128): the program multiplies it, the alpha is a multiple of 1 / 48 of at most 128 / 255.
        assert!(
            *distance <= 1.0 + 0.02,
            "a cell at {distance} of the radius"
        );
        assert_eq!((rgba[0], rgba[1], rgba[2]), (176, 255, 0));
        let steps = f32::from(rgba[3]) / 255.0 * 48.0;
        assert!(
            (steps - steps.round()).abs() < 0.2 && rgba[3] <= 128,
            "alpha {}",
            rgba[3]
        );
    }
    let mean = |from: f32, to: f32| {
        let cells: Vec<f32> = peak
            .iter()
            .filter(|(d, _)| *d >= from && *d < to)
            .map(|(_, c)| f32::from(c[3]))
            .collect();
        cells.iter().sum::<f32>() / cells.len().max(1) as f32
    };
    assert!(
        mean(0.0, 0.3) > 50.0 && mean(0.0, 0.3) > 2.0 * mean(0.6, 0.9),
        "centre {} rim {}",
        mean(0.0, 0.3),
        mean(0.6, 0.9)
    );
    // Three quarters of a period later (sin = -1) only the faintest ring is left (one step of 1 / 48), and the cells are 5 units across whatever the radius.
    assert!(
        radio_field(400.0, 3.0).iter().all(|(_, rgba)| rgba[3] <= 6),
        "the glow is gone at the trough"
    );
    assert!(peak.iter().any(|(_, rgba)| rgba[3] >= 60));
    let cells = |radius: f32| (2.0 * radius / RADIO_UPP).ceil() as usize;
    assert!(radio_field(250.0, 1.0).len() <= cells(250.0) * cells(250.0));
}

#[test]
fn a_radiation_area_draws_only_the_cells_in_view() {
    let mut inside = 0;
    radio_cells(
        Vec2::ZERO,
        400.0,
        1.0,
        (Vec2::new(-20.0, -20.0), Vec2::new(20.0, 20.0)),
        |a, b, _| {
            inside += 1;
            assert!((b.x - a.x - RADIO_UPP).abs() < 1e-3 && (b.y - a.y - RADIO_UPP).abs() < 1e-3);
            assert!(a.x >= -25.0 && b.x <= 25.0 && a.y >= -25.0 && b.y <= 25.0);
        },
    );
    assert!(inside > 0 && inside <= 81, "{inside}");
}

fn sprite_in(atlas: u16, id: f32) -> Primitive {
    Primitive::Sprite {
        sprite: crate::assets::SpriteRef {
            atlas,
            rect: [0, 0, 4, 4],
            ppu: 1.0,
            pivot: Vec2::new(0.5, 0.5),
        },
        anchor: Vec2::new(id, 0.0),
        size: Vec2::new(1.0, 1.0),
        pivot: Vec2::new(0.5, 0.5),
        rotation: 0.0,
        tint: [255; 4],
        flip_x: false,
        flip_y: false,
        hue_shift: false,
        effects: crate::skin::SkinEffects::NONE,
        warp: None,
    }
}

fn atlas_and_id(primitive: &Primitive) -> (Option<u16>, f32) {
    match primitive {
        Primitive::Sprite { sprite, anchor, .. } => (Some(sprite.atlas), anchor.x),
        Primitive::Circle { center, .. } => (None, center.x),
        _ => (None, -1.0),
    }
}

#[test]
fn the_zone_shader_fades_a_centric_zone_to_its_rim_and_leaves_a_flat_one_at_half() {
    // `Shader Graphs/PelletSpawnPoint`: alpha = opacity * mask * (0.5 + c * (0.5 - d^2)).
    let centric = |d: f32| zone_alpha(d, 0.8, 1.0, None);
    assert!((centric(0.0) - 0.8).abs() < 1e-6);
    assert!((centric(0.5) - 0.8 * 0.75).abs() < 1e-6);
    assert!(centric(0.9) < centric(0.5) && centric(0.5) < centric(0.0));
    // Past the rim (1 % of the radius wide) nothing is left.
    assert_eq!(centric(1.0), 0.0);
    assert_eq!(centric(1.2), 0.0);
    // Flat: half the opacity everywhere; exterior: nothing at the centre, `opacity * d^2` toward the rim.
    assert!((zone_alpha(0.3, 0.8, 0.0, None) - 0.4).abs() < 1e-6);
    assert!(zone_alpha(0.0, 0.8, -1.0, None).abs() < 1e-6);
    assert!((zone_alpha(0.5, 0.8, -1.0, None) - 0.8 * 0.25).abs() < 1e-6);
    // A ring measures from its middle: the middle of a 0.5 ring (0.75) is its brightest point and both edges close it.
    let ring = |d: f32| zone_alpha(d, 0.8, 1.0, Some(0.5));
    assert!((ring(0.75) - 0.8).abs() < 1e-6);
    assert_eq!(ring(0.4), 0.0);
    assert_eq!(ring(1.0), 0.0);
    assert!(ring(0.6) < ring(0.75));
}

#[test]
fn the_red_death_bloom_creeps_in_from_the_shade_and_is_the_games_pixel_program() {
    // Nothing is claimed at fill 0: the ring lies outside the shade's end (a world of 2000: the shade ends at 4000), 1000 wide.
    let (inner, outer) = red_bloom_ring(0.0, 4000.0);
    assert!(
        (inner - 4000.0).abs() < 1e-3 && (outer - 5000.0).abs() < 1e-3,
        "{inner} {outer}"
    );
    // The outer edge falls with the fill (the fade narrows from 1000 toward 10 as it goes) and reaches the middle at a full fill.
    let (_, half) = red_bloom_ring(0.5, 4000.0);
    assert!(
        (half - 0.5 * (0.25 * 10.0 + 0.75 * 1000.0 + 4000.0)).abs() < 1e-2,
        "{half}"
    );
    assert!(red_bloom_ring(1.0, 4000.0).1.abs() < 1e-3);
    // The program itself: nothing at the middle of the world, solid purple and red cells beyond the ring.
    let camera = Camera::new(Vec2::ZERO, 1.0, Vec2::new(1920.0, 1080.0));
    assert!(red_bloom_cells(Vec2::ZERO, &camera, 0.0, 0.0, 4000.0).is_none());
    let beyond = red_bloom_cells(Vec2::new(5200.0, 100.0), &camera, 12.0, 0.0, 4000.0)
        .expect("bloom beyond the shade");
    assert!((beyond[3] - 1.0).abs() < 1e-4, "solid: {beyond:?}");
    assert!(
        beyond[0] >= 0.27
            && beyond[0] <= 1.0
            && beyond[1] == 0.0
            && beyond[2] >= 0.16
            && beyond[2] <= 0.22,
        "between the two colours: {beyond:?}"
    );
    // A fill moves the edge in: a point inside the old ring is bloom now (the ring at 0.5 runs from 1623 to 2376).
    assert!(red_bloom_cells(Vec2::new(2000.0, 0.0), &camera, 0.0, 0.5, 4000.0).is_some());
    assert!(red_bloom_cells(Vec2::new(1500.0, 0.0), &camera, 0.0, 0.5, 4000.0).is_none());
}

/// `nearest` of the window's cell shaders (`CELL_FUNCTIONS`), over the same hash function ([`cell_hashes`]).
fn nearest(cell: [f32; 2], angle: f32) -> f32 {
    let ic = [cell[0].floor(), cell[1].floor()];
    let fc = [cell[0] - ic[0], cell[1] - ic[1]];
    let mut best = 8.0_f32;
    for j in -1..=1 {
        for i in -1..=1 {
            let n = [i as f32, j as f32];
            let (a, b) = cell_hashes((ic[0] + n[0]) as i32, (ic[1] + n[1]) as i32);
            let o = [
                0.5 * (a as f32 * angle * 5.960_465e-8).sin(),
                0.5 * (b as f32 * angle * 5.960_465e-8).cos(),
            ];
            let d = [n[0] + o[0] - fc[0] + 0.5, n[1] + o[1] - fc[1] + 0.5];
            best = best.min((d[0] * d[0] + d[1] * d[1]).sqrt());
        }
    }
    best
}

/// `band` of the window's cell shaders.
fn band(dist: f32, limit: f32, thickness: f32, width: f32) -> f32 {
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    smooth((dist - limit) * (-1.0 / width)) * smooth((dist - (limit - thickness)) / width)
}

/// The window's bloom program (`bloom_fragment_shader`) written out in Rust over the same hash function ([`cell_hashes`]): the window's GLSL program is a line for line copy of this.
fn bloom_reference(
    world: Vec2,
    camera: &Camera,
    time: f32,
    fill: f32,
    shade_end: f32,
) -> Option<[f32; 4]> {
    let slots = gpu::red_bloom_constants(fill);
    let (s3, s4, s5) = (slots[3], slots[4], slots[5]);
    let (s6, s7, s8) = (slots[6], slots[7], slots[8]);
    let fill2 = fill * fill;
    let spread = fill2 * 10.0 + (1.0 - fill2) * 1000.0;
    let ring =
        ((world.length() - (1.0 - fill) * (spread + shade_end)) / spread + 1.0).clamp(0.0, 1.0);
    if ring <= 0.0 {
        return None;
    }
    let half = Vec2::new(
        camera.screen.x / camera.zoom * 0.5,
        camera.screen.y / camera.zoom * 0.5,
    );
    let p = Vec2::new(world.x.floor(), world.y.floor());
    let to_camera = [
        camera.center.x - p.x,
        camera.center.y - p.y,
        (half.x + half.y) * 0.5,
    ];
    let length =
        (to_camera[0] * to_camera[0] + to_camera[1] * to_camera[1] + to_camera[2] * to_camera[2])
            .sqrt();
    let slope = [
        to_camera[0] / length / (to_camera[2] / length),
        to_camera[1] / length / (to_camera[2] / length),
    ];
    let cell = |scale: f32, shift: f32| {
        [
            (p.x - shift * slope[0]) * scale,
            (p.y - shift * slope[1]) * scale,
        ]
    };
    let mut total = 0.0;
    total += band(
        nearest(cell(s3[3], s5[0]), time * s7[0] + 25.0),
        s4[0],
        s4[3],
        0.5 * s4[3] * s6[3],
    );
    total += band(
        nearest(cell(s7[3], s5[3]), time * s8[0] + 87.0),
        s8[1],
        s6[0],
        0.5 * s3[1] * s6[0],
    );
    total += band(
        nearest(cell(s4[1], s7[1]), time * s8[0] + 54.0),
        s5[1],
        s6[1],
        0.5 * s3[0] * s6[1],
    );
    total += band(
        nearest(cell(s4[2], s7[2]), time * s8[0] + 7.0),
        s5[2],
        s6[2],
        0.5 * s3[2] * s6[2],
    );
    let cells = (total * s8[3] * 0.25 + 0.5).floor() / s8[3];
    let mix = |a: f32, b: f32| a + (b - a) * cells;
    Some([
        mix(0.278_431_4, 1.0),
        mix(0.0, 0.0),
        mix(0.211_764_71, 0.166_115_76),
        ring,
    ])
}

#[test]
fn the_bloom_program_read_from_the_game_is_what_the_window_shader_computes() {
    // The translated game program against the line for line Rust copy of the window's GLSL, at a spread of places, fills and times. The posterising to
    // 1/16 and a tie in `round_ne` can move a pixel by a step (1/16 x 0.72 of red = 11 levels) now and then: almost every point must agree to a level.
    let camera = Camera::new(Vec2::new(300.0, -200.0), 0.5, Vec2::new(1920.0, 1080.0));
    let mut seed = 12345_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    let (mut compared, mut differing) = (0, 0);
    for (fill, time) in [
        (0.0_f32, 20.0_f32),
        (0.5, 20.0),
        (0.684, 357.25),
        (0.9, 12.5),
    ] {
        for _ in 0..400 {
            let world = Vec2::new((next() - 0.5) * 9000.0, (next() - 0.5) * 9000.0);
            let game = red_bloom_cells(world, &camera, time, fill, 4000.0);
            let copy = bloom_reference(world, &camera, time, fill, 4000.0);
            assert_eq!(
                game.is_some(),
                copy.is_some(),
                "discard at {world:?} fill {fill}"
            );
            if let (Some(game), Some(copy)) = (game, copy) {
                compared += 1;
                if (0..4).any(|k| (game[k] - copy[k]).abs() * 255.0 > 1.5) {
                    differing += 1;
                }
            }
        }
    }
    assert!(
        compared > 300,
        "only {compared} points were inside the bloom"
    );
    assert!(
        differing * 50 <= compared,
        "{differing} of {compared} points differ by more than a level"
    );
}

#[test]
fn cell_hashes_are_the_programs_integer_maths() {
    // A few values worked out by hand from the program's instructions (`y ^ 0x41c64e6d`, `y' * (y' + x)`, `t ^ t >> 5`, `* 0x27d4eb2d`, `<< 3`, `>> 8`).
    let (a, b) = cell_hashes(0, 0);
    let y = 0x41c6_4e6d_u32;
    let product = y.wrapping_mul(y);
    let mixed = product ^ (product >> 5);
    let scrambled = mixed.wrapping_mul(0x27d4_eb2d);
    assert_eq!((a, b), ((((scrambled << 3) ^ y) >> 8), scrambled >> 8));
    // Negative cells go through `ftoi` as two's complement.
    assert_ne!(cell_hashes(-1, 0), cell_hashes(1, 0));
    assert!(a < 1 << 24 && b < 1 << 24);
}

#[test]
fn grid_lines_fade_with_the_camera_size_like_the_games_update_lines_alpha() {
    // A 1080 px screen and lines 1 unit wide: the threshold is 540. Solid under half of it, a linear ramp up to it, gone from there on.
    assert_eq!(grid_lines_alpha(100.0, 540.0), 1.0);
    assert_eq!(grid_lines_alpha(269.9, 540.0), 1.0);
    assert!((grid_lines_alpha(405.0, 540.0) - 0.5).abs() < 1e-6);
    assert_eq!(grid_lines_alpha(540.0, 540.0), 0.0);
    assert_eq!(grid_lines_alpha(2000.0, 540.0), 0.0);
    // No width, no line.
    assert_eq!(grid_lines_alpha(10.0, 0.0), 0.0);
}

#[test]
fn grid_lines_are_world_wide_masks_that_do_not_add_up_where_they_cross() {
    // A line is solid within 0.9 of its half width and soft over the rest.
    assert_eq!(grid_line_mask(0.0, 100.0, 4.0), 1.0);
    assert_eq!(grid_line_mask(100.0, 100.0, 4.0), 1.0);
    assert_eq!(grid_line_mask(50.0, 100.0, 4.0), 0.0);
    assert!(
        grid_line_mask(1.7, 100.0, 4.0) == 1.0
            && (grid_line_mask(1.9, 100.0, 4.0) - 0.5).abs() < 1e-4
            && grid_line_mask(2.05, 100.0, 4.0) == 0.0
    );
    // 4 px per unit, fine lines every 10 u (2 u wide), coarse every 50 u (4 u wide), the origin in the middle of a 400 x 400 picture.
    let camera = Camera::new(Vec2::ZERO, 4.0, Vec2::new(400.0, 400.0));
    let mut scene = Scene::new();
    scene.background = [0, 0, 0, 255];
    scene.push(Primitive::GridLines {
        fine_step: 10.0,
        fine_width: 2.0,
        fine_color: [255, 255, 255, 100],
        coarse_step: 50.0,
        coarse_width: 4.0,
        coarse_color: [255, 255, 255, 200],
    });
    let image = render_scene(&scene, &camera, 400, 400, 1, &[]);
    let at = |x: f32, y: f32| {
        let p = camera.world_to_screen(Vec2::new(x, y));
        image.rgba[((p.y as usize) * 400 + p.x as usize) * 4]
    };
    // A fine line, and two of them crossing: the same grey. A coarse line (and the crossing of two) is brighter; a fine line is not
    // drawn under it (the origin is a coarse crossing).
    assert_eq!(at(10.0, 5.0), 100);
    assert_eq!(at(10.0, 10.0), 100);
    assert_eq!(at(50.0, 5.0), 200);
    assert_eq!(at(0.0, 0.0), 200);
    assert_eq!(at(5.0, 5.0), 0);
}

#[test]
fn a_zone_disc_is_painted_with_its_radial_fade() {
    let camera = Camera::new(Vec2::ZERO, 1.0, Vec2::new(64.0, 64.0));
    let mut scene = Scene::new();
    scene.background = [0, 0, 0, 255];
    scene.push(Primitive::ZoneDisc {
        center: Vec2::ZERO,
        radius: 30.0,
        rgb: [200, 100, 0],
        opacity: 1.0,
        coefficient: 1.0,
        inside: None,
    });
    let image = render_scene(&scene, &camera, 64, 64, 1, &[]);
    let red = |x: usize, y: usize| image.rgba[(y * 64 + x) * 4];
    // The centre has the whole colour, halfway out it has three quarters of it, the corner outside the disc none.
    assert!(red(32, 32) >= 198, "{}", red(32, 32));
    assert!((i32::from(red(47, 32)) - 150).abs() <= 4, "{}", red(47, 32));
    assert_eq!(red(1, 1), 0);
}

#[test]
fn sprites_of_one_atlas_are_drawn_together_in_their_own_order() {
    let circle = |id: f32| Primitive::Circle {
        center: Vec2::new(id, 0.0),
        radius: 1.0,
        color: [1, 2, 3, 4],
    };
    // Everything before `first` stays where it is; after it the non-sprites come first, then the atlases in order.
    let mut primitives = vec![
        sprite_in(5, -1.0),
        sprite_in(2, 0.0),
        sprite_in(1, 1.0),
        circle(2.0),
        sprite_in(2, 3.0),
        sprite_in(1, 4.0),
        sprite_in(2, 5.0),
        circle(6.0),
        sprite_in(1, 7.0),
    ];
    let mut scratch = Vec::new();
    group_sprites_by_atlas(&mut primitives, 1, &mut scratch);
    let order: Vec<(Option<u16>, f32)> = primitives.iter().map(atlas_and_id).collect();
    assert_eq!(
        order,
        vec![
            (Some(5), -1.0),
            (None, 2.0),
            (None, 6.0),
            (Some(1), 1.0),
            (Some(1), 4.0),
            (Some(1), 7.0),
            (Some(2), 0.0),
            (Some(2), 3.0),
            (Some(2), 5.0),
        ]
    );
    // A run that never changes atlas is left alone.
    let mut same = vec![sprite_in(3, 0.0), sprite_in(3, 1.0), circle(2.0)];
    let before = same.clone();
    group_sprites_by_atlas(&mut same, 0, &mut scratch);
    assert_eq!(same, before);
    group_sprites_by_atlas(&mut Vec::new(), 0, &mut scratch);
}

#[test]
fn bibite_sprites_are_stably_grouped_by_part_layer_painting_class_and_atlas() {
    let mut scene = Scene::new();
    for (layer, class, atlas, id) in [
        (1, 1, 2, 0.0),
        (0, 1, 3, 1.0),
        (0, 1, 2, 2.0),
        (0, 1, 2, 3.0),
        (0, 0, 3, 4.0),
    ] {
        scene.bibite_draw_items.push(BibiteDrawItem {
            layer,
            class,
            atlas,
            primitive: sprite_in(atlas, id),
            sprite: true,
        });
    }
    scene.finish_bibite_draw_items();
    let order: Vec<f32> = scene
        .primitives
        .iter()
        .filter_map(|primitive| match primitive {
            Primitive::Sprite { anchor, .. } => Some(anchor.x),
            _ => None,
        })
        .collect();
    assert_eq!(order, vec![4.0, 2.0, 3.0, 1.0, 0.0]);
}

#[test]
fn a_sprite_samples_its_cell_inset_by_a_fraction_of_a_pixel() {
    // A body cell (11 x 9 texels) at 18.7 pixels per texel, the zoom of the player's picture: the rectangle is in by 0.75 px on every side.
    let [x, y, w, h] = inset_rect(
        [0, 9, 11, 9],
        [11.0 * 18.7, 9.0 * 18.7],
        SPRITE_INSET_PIXELS,
    );
    let (px_x, px_y) = (0.75 / 18.7, 0.75 / 18.7);
    assert!(
        (x - px_x).abs() < 1e-5 && (y - (9.0 + px_y)).abs() < 1e-5,
        "{x} {y}"
    );
    assert!(
        (w - (11.0 - 2.0 * px_x)).abs() < 1e-5 && (h - (9.0 - 2.0 * px_y)).abs() < 1e-5,
        "{w} {h}"
    );
    // The inset in screen pixels is what the constant says, whatever the zoom (while the cap does not bind: from 1.7 pixels per texel on).
    for pixels_per_texel in [1.7_f32, 2.0, 4.5, 18.7, 60.0] {
        let [x, _, w, _] = inset_rect(
            [30, 0, 20, 15],
            [20.0 * pixels_per_texel, 15.0 * pixels_per_texel],
            SPRITE_INSET_PIXELS,
        );
        assert!(
            ((x - 30.0) * pixels_per_texel - SPRITE_INSET_PIXELS).abs() < 1e-3,
            "{pixels_per_texel}"
        );
        assert!(
            ((20.0 - w) / 2.0 * pixels_per_texel - SPRITE_INSET_PIXELS).abs() < 1e-3,
            "{pixels_per_texel}"
        );
        // An extrapolated texture coordinate (half a pixel's diagonal, 0.71 px, outside the quad) stays inside the cell.
        assert!((x - 30.0) * pixels_per_texel > 0.71, "{pixels_per_texel}");
    }
    // A sprite shown at about a pixel per texel keeps its edge texels: the inset stops at 0.45 texel, so a cell is never emptied.
    for (cell, shown) in [
        ([0, 0, 11, 9], [11.0, 9.0]),
        ([0, 0, 1, 1], [1.0, 1.0]),
        ([0, 0, 27, 19], [3.0, 2.0]),
    ] {
        let [x, y, w, h] = inset_rect(cell, shown, SPRITE_INSET_PIXELS);
        assert!(
            x <= SPRITE_INSET_MAX_TEXELS + 1e-6 && y <= SPRITE_INSET_MAX_TEXELS + 1e-6,
            "{cell:?}"
        );
        assert!(
            w >= cell[2] as f32 - 2.0 * SPRITE_INSET_MAX_TEXELS - 1e-6 && w > 0.0 && h > 0.0,
            "{cell:?}"
        );
    }
    // The two axes are independent, and a degenerate quad (zero, negative or infinite size) leaves its axis alone.
    let [_, _, w, h] = inset_rect([0, 0, 10, 10], [100.0, 0.0], SPRITE_INSET_PIXELS);
    assert!(w < 10.0 && h == 10.0);
    let rect = inset_rect([4, 5, 6, 7], [f32::INFINITY, -3.0], SPRITE_INSET_PIXELS);
    assert_eq!(rect, [4.0, 5.0, 6.0, 7.0]);
}

#[test]
fn a_sprite_drawn_from_a_picture_does_not_get_the_colour_material() {
    let camera = |zoom: f32| Camera::new(Vec2::new(0.0, 0.0), zoom, Vec2::new(1280.0, 720.0));
    // A body sprite 10 x 8 world units, a skin sprite (`hue_shift`).
    let skin = |warp: Option<TailWarp>, effects: crate::skin::SkinEffects| Primitive::Sprite {
        sprite: crate::assets::SpriteRef {
            atlas: 0,
            rect: [0, 0, 4, 4],
            ppu: 1.0,
            pivot: Vec2::new(0.5, 0.5),
        },
        anchor: Vec2::new(0.0, 0.0),
        size: Vec2::new(10.0, 8.0),
        pivot: Vec2::new(0.5, 0.5),
        rotation: 0.0,
        tint: [255; 4],
        flip_x: false,
        flip_y: false,
        hue_shift: true,
        effects,
        warp,
    };
    let bend = |angle: f32| {
        Some(TailWarp {
            angle0: angle,
            angle1: 0.0,
            bend_row: 0.5,
            size_scale: 13,
        })
    };
    let plain = skin(None, crate::skin::SkinEffects::NONE);
    // A straight body goes through the hue material, at any zoom. Without the material it comes from a recoloured copy of its cell (a window whose driver
    // did not take the shader, or `--no-gpu-hue-shader`: multiplied with the tint a black bibite was black all over and the others blue), and without the
    // software atlases either nothing changes.
    assert_eq!(
        painting_of(&plain, &camera(40.0), true, true),
        Painting::HueMaterial
    );
    assert_eq!(
        painting_of(&plain, &camera(1.0), true, true),
        Painting::HueMaterial
    );
    assert_eq!(
        painting_of(&plain, &camera(40.0), false, true),
        Painting::Recoloured
    );
    assert_eq!(
        painting_of(&plain, &camera(40.0), false, false),
        Painting::Default
    );
    // A bent one more than 24 pixels across uses a GPU-deformed atlas mesh when the hue material is present.
    let bent = skin(bend(0.2), crate::skin::SkinEffects::NONE);
    assert_eq!(
        painting_of(&bent, &camera(40.0), true, true),
        Painting::HueMaterial
    );
    assert_eq!(
        painting_of(&bent, &camera(2.5), true, true),
        Painting::HueMaterial,
        "25 px across"
    );
    // Small bends stay on the ordinary quad; without a hue material the software picture remains the fallback.
    assert_eq!(
        painting_of(&bent, &camera(2.0), true, true),
        Painting::HueMaterial
    );
    assert_eq!(
        painting_of(
            &skin(bend(0.005), crate::skin::SkinEffects::NONE),
            &camera(40.0),
            true,
            true
        ),
        Painting::HueMaterial
    );
    assert_eq!(
        painting_of(&bent, &camera(40.0), true, false),
        Painting::HueMaterial
    );
    // Without the material the bent body still uses the software picture.
    assert_eq!(
        painting_of(&bent, &camera(40.0), false, true),
        Painting::Picture
    );
    assert_eq!(
        painting_of(&bent, &camera(2.0), false, true),
        Painting::Recoloured
    );
    // The pixel-program skins always come from the picture (while there are atlases), bent or not, big or not; never through the hue material.
    let rainbow = skin(
        None,
        crate::skin::SkinEffects {
            rainbow: true,
            ..crate::skin::SkinEffects::NONE
        },
    );
    assert_eq!(
        painting_of(&rainbow, &camera(1.0), true, true),
        Painting::Picture
    );
    assert_eq!(
        painting_of(&rainbow, &camera(1.0), true, false),
        Painting::Default
    );
    assert_eq!(
        painting_of(&rainbow, &camera(1.0), false, true),
        Painting::Picture
    );
    // Anything that is not a sprite is painted with the default material.
    let circle = Primitive::Circle {
        center: Vec2::new(0.0, 0.0),
        radius: 1.0,
        color: [1, 2, 3, 4],
    };
    assert_eq!(
        painting_of(&circle, &camera(40.0), true, true),
        Painting::Default
    );
}

/// A 5 x 4 atlas with a 3 x 2 cell at (1, 1): art texels of the one blue hue, one of them clear, junk around the cell.
fn atlas_with_a_cell() -> (Atlas, [[u8; 4]; 6]) {
    let art = |saturation: f32, value: f32| {
        let c = crate::assets::hsv_to_rgb(0.549, saturation, value)
            .map(|channel| (channel * 255.0).round() as u8);
        [c[0], c[1], c[2], 255]
    };
    let texels = [
        art(0.17, 0.9),
        art(0.54, 0.55),
        art(0.7, 0.3),
        [10, 20, 30, 0],
        art(0.4, 1.0),
        art(0.25, 0.78),
    ];
    let mut rgba = vec![9_u8; 5 * 4 * 4];
    for (index, texel) in texels.iter().enumerate() {
        let offset = ((1 + index / 3) * 5 + 1 + index % 3) * 4;
        rgba[offset..offset + 4].copy_from_slice(texel);
    }
    (
        Atlas {
            name: String::new(),
            width: 5,
            height: 4,
            rgba,
        },
        texels,
    )
}

#[test]
fn a_recoloured_cell_is_the_skin_shaders_colour_of_every_texel_with_the_reapers_and_the_flashs_amounts()
 {
    let (atlas, texels) = atlas_with_a_cell();
    let skin = SkinParams::default();
    let byte =
        |color: [f32; 3]| color.map(|channel| (channel * 255.0).round().clamp(0.0, 255.0) as u8);
    for tint in [[0_u8, 0, 0], [230, 230, 230], [255, 0, 0], [10, 200, 90]] {
        let (width, height, cell) =
            recoloured_cell(&atlas, [1, 1, 3, 2], tint, 0.0, 0.0, skin).expect("inside the atlas");
        assert_eq!((width, height, cell.len()), (3, 2, 24));
        for (index, texel) in texels.iter().enumerate() {
            let got = &cell[index * 4..index * 4 + 4];
            if texel[3] == 0 {
                assert_eq!(got, [0, 0, 0, 0], "a clear texel stays clear");
                continue;
            }
            let want = SkinTint::new(tint.map(|channel| f32::from(channel) / 255.0), skin)
                .apply([texel[0], texel[1], texel[2]].map(|channel| f32::from(channel) / 255.0));
            assert_eq!(got[..3], byte(want), "tint {tint:?}, texel {index}");
            assert_eq!(got[3], 255);
        }
    }
    // A cell that is not inside the atlas, or has no size, gives nothing.
    assert!(recoloured_cell(&atlas, [3, 1, 3, 2], [0; 3], 0.0, 0.0, skin).is_none());
    assert!(recoloured_cell(&atlas, [0, 0, 0, 2], [0; 3], 0.0, 0.0, skin).is_none());
    // The reaper: its colour times `1 - k`, a quarter of the alpha at k = 1. The flash: a texel mixed toward (1, 0.1011, 0) by 0.75 of the hurt amount.
    let (_, _, reaper) =
        recoloured_cell(&atlas, [1, 1, 3, 2], [200, 200, 200], 1.0, 0.0, skin).expect("reaper");
    let (_, _, black) =
        recoloured_cell(&atlas, [1, 1, 3, 2], [0, 0, 0], 0.0, 0.0, skin).expect("black");
    assert_eq!(reaper[..3], black[..3], "a reaper is the black tint");
    assert_eq!(reaper[3], 64, "255 - 191.25");
    let (_, _, hurt) =
        recoloured_cell(&atlas, [1, 1, 3, 2], [0, 0, 0], 0.0, 1.0, skin).expect("hurt");
    let base = SkinTint::new([0.0; 3], skin).apply(
        [texels[0][0], texels[0][1], texels[0][2]].map(|channel| f32::from(channel) / 255.0),
    );
    assert_eq!(
        hurt[0],
        byte([base[0] + (1.0 - base[0]) * 0.75, 0.0, 0.0])[0]
    );
    assert_eq!(
        hurt[1],
        byte([0.0, base[1] + (0.1011 - base[1]) * 0.75, 0.0])[1]
    );
}

#[test]
fn a_black_bibites_recoloured_cells_keep_the_greys_of_the_game_and_are_not_black_all_over() {
    // The report: a bibite whose three pigments are 1 was drawn black all over (outline, arms and tail too) by a window without the GPU hue material, which
    // multiplied the art with the tint (0, 0, 0). The game's own picture of it has a black core and a mid to light grey outline and arms.
    let Some(assets) = local_game_assets() else {
        eprintln!("skipping: extracted game art absent");
        return;
    };
    let loaded = crate::app::LoadedWorld::load(None, 7, 1, 1).expect("starter world");
    let (_, starter, motion) = loaded
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("one bibite");
    let mut record = starter.clone();
    record.genome.genes[5] = 1.0;
    record.genome.genes[6] = 1.0;
    record.genome.genes[7] = 1.0;
    // The tester's was one of the big ones (the huge tier: 19 pixels wide).
    let d1 = 19.0_f32 / 9.0;
    record.body.geometry.d1_size = d1;
    record.growth.growth = d1 * d1;
    let skin = SkinParams::from(&assets.parameters);
    let body_tint =
        crate::sprites::skin_tint(&record).map(|channel| (channel * 255.0).round() as u8);
    assert_eq!(
        body_tint,
        [0, 0, 0],
        "pigments at 1 are the colour (0, 0, 0)"
    );
    let (mut opaque, mut light, mut dark) = (0_usize, 0_usize, 0_usize);
    for sprite in crate::sprites::bibite_sprites(&assets, &record, motion, None) {
        // The body, arms, mouth and exoskeleton carry the body tint; the eyes have their own colour.
        if !sprite.hue_shift || [sprite.tint[0], sprite.tint[1], sprite.tint[2]] != body_tint {
            continue;
        }
        let atlas = &assets.atlases[usize::from(sprite.sprite.atlas)];
        let (_, _, cell) = recoloured_cell(atlas, sprite.sprite.rect, body_tint, 0.0, 0.0, skin)
            .expect("a cell of the atlas");
        for texel in cell.chunks_exact(4).filter(|texel| texel[3] > 0) {
            opaque += 1;
            let brightest = texel[0].max(texel[1]).max(texel[2]);
            light += usize::from(brightest >= 100);
            dark += usize::from(brightest <= 30);
        }
    }
    assert!(opaque > 100, "{opaque} opaque texels");
    assert!(
        light * 5 >= opaque,
        "the outline stays grey: {light} of {opaque} texels are 100 or brighter"
    );
    assert!(
        dark > 0,
        "and the core is dark: {dark} texels are 30 or darker"
    );
}

#[test]
fn the_recolour_cache_makes_each_cell_once_and_starts_over_when_the_shader_globals_change_or_it_is_full()
 {
    let key = |n: u32| RecolourKey {
        atlas: 0,
        rect: [n, 0, 4, 4],
        tint: [1, 2, 3],
        killer: 0,
        hurt: 0,
    };
    let globals = [0.55, 0.0, 0.75];
    let mut cache: RecolourCache<u32> = RecolourCache::new();
    let mut made = 0;
    for _ in 0..3 {
        assert_eq!(
            cache.get_or_make(globals, key(1), || {
                made += 1;
                Some(7)
            }),
            Some(&7)
        );
    }
    assert_eq!(made, 1, "made once");
    // A cell that cannot be made is not kept; the next ask makes it.
    assert_eq!(cache.get_or_make(globals, key(2), || None), None);
    assert_eq!(cache.get_or_make(globals, key(2), || Some(9)), Some(&9));
    // Other shader globals: everything is made again.
    assert_eq!(
        cache.get_or_make([0.5, 0.0, 0.75], key(1), || {
            made += 1;
            Some(8)
        }),
        Some(&8)
    );
    assert_eq!(made, 2);
    // A full cache starts over and stays within its limit.
    for n in 0..RECOLOUR_CACHE_LIMIT as u32 + 10 {
        assert!(
            cache
                .get_or_make([0.5, 0.0, 0.75], key(1000 + n), || Some(n))
                .is_some()
        );
    }
    assert!(cache.cells.len() <= RECOLOUR_CACHE_LIMIT);
}

#[test]
fn procedural_picture_cache_reuses_entries_and_evicts_the_least_recently_used() {
    let key = |n: u32| ProgramPictureKey {
        atlas: 0,
        rect: [n, 0, 4, 4],
        tint: [255; 4],
        float_bits: [0; 30],
        time_step: 0,
        flags: 0,
        warp_size_scale: 0,
    };
    let mut cache = ProgramPictureCache::new(2, 8);
    assert_eq!(cache.get_or_make(key(1), 4, || Some(11)).copied(), Some(11));
    assert_eq!(cache.get_or_make(key(2), 4, || Some(22)).copied(), Some(22));
    assert_eq!(
        cache.get_or_make(key(1), 4, || Some(99)).copied(),
        Some(11),
        "a hit refreshes recency"
    );
    assert_eq!(cache.get_or_make(key(3), 4, || Some(33)).copied(), Some(33));
    assert_eq!(
        cache
            .entries
            .iter()
            .map(|(cached, _, _)| cached.rect[0])
            .collect::<Vec<_>>(),
        [1, 3]
    );
    assert_eq!(cache.bytes, 8);
}

#[test]
fn procedural_picture_time_is_quantised_to_thirty_frames_per_second() {
    assert_eq!(quantized_program_time(2.0), quantized_program_time(2.01));
    assert_ne!(quantized_program_time(2.0), quantized_program_time(2.02));
}

#[test]
fn gpu_tail_warp_matches_the_software_rows_displacement_at_the_tail_tip() {
    let sprite = crate::assets::SpriteRef {
        atlas: 0,
        rect: [0, 0, 100, 20],
        ppu: 1.0,
        pivot: Vec2::ZERO,
    };
    let warp = TailWarp {
        angle0: 0.2,
        angle1: 0.4,
        bend_row: 0.5,
        size_scale: 13,
    };
    assert_eq!(tail_warp_output_offset(1.0, sprite, warp), 0.0);
    assert_eq!(tail_warp_output_offset(0.5, sprite, warp), 0.0);
    let expected = warp.angle1.tan() * 0.5 * 5.0;
    assert!((tail_warp_output_offset(0.0, sprite, warp) - expected).abs() < 1e-6);
}

#[test]
fn camera_round_trips_screen_and_world() {
    let camera = Camera::new(Vec2::new(120.0, -40.0), 0.75, Vec2::new(1280.0, 800.0));
    for screen in [
        Vec2::new(0.0, 0.0),
        Vec2::new(640.0, 400.0),
        Vec2::new(1279.0, 799.0),
        Vec2::new(123.0, 456.0),
    ] {
        let world = camera.screen_to_world(screen);
        let back = camera.world_to_screen(world);
        assert!(
            back.approx_eq(screen, 1e-3),
            "round trip failed: {screen:?} -> {world:?} -> {back:?}"
        );
    }
}

#[test]
fn camera_fit_keeps_world_inside_viewport() {
    let min = Vec2::new(-2000.0, -2000.0);
    let max = Vec2::new(2000.0, 2000.0);
    let screen = Vec2::new(1280.0, 800.0);
    let camera = Camera::fit(min, max, screen, 24.0);
    let a = camera.world_to_screen(min);
    let b = camera.world_to_screen(max);
    assert!(
        a.x >= 23.0 && a.y >= 23.0,
        "world does not fit: {a:?} {b:?}"
    );
    assert!(b.x <= screen.x - 23.0 && b.y <= screen.y - 23.0);
    // The world is square and the viewport is wide: fit is height-limited.
    let height_zoom = (screen.y - 48.0) / 4000.0;
    assert!((camera.zoom - height_zoom).abs() < 1e-5);
}

#[test]
fn zoom_at_keeps_anchor_fixed() {
    let mut camera = Camera::new(Vec2::ZERO, 1.0, Vec2::new(800.0, 600.0));
    let anchor = Vec2::new(210.0, 140.0);
    let before = camera.screen_to_world(anchor);
    camera.zoom_at(anchor, 2.5);
    let after = camera.screen_to_world(anchor);
    assert!(before.approx_eq(after, 1e-3), "{before:?} != {after:?}");
    assert!((camera.zoom - 2.5).abs() < 1e-6);
}

#[test]
fn pan_moves_the_world_with_the_cursor() {
    let mut camera = Camera::new(Vec2::ZERO, 2.0, Vec2::new(800.0, 600.0));
    let world_before = camera.screen_to_world(Vec2::new(400.0, 300.0));
    camera.pan_screen(Vec2::new(10.0, -6.0));
    let world_after = camera.screen_to_world(Vec2::new(400.0, 300.0));
    // Panning right/up moves the camera centre left/down in world space.
    assert!(world_before.approx_eq(world_after + Vec2::new(5.0, 3.0), 1e-4));
}

#[test]
fn tiny_scene_rasterises_to_the_background() {
    let camera = Camera::new(Vec2::ZERO, 1.0, Vec2::new(32.0, 24.0));
    let scene = Scene::new();
    let image = render_scene(&scene, &camera, 32, 24, 1, &[]);
    assert_eq!(image.width, 32);
    assert_eq!(image.height, 24);
    assert_eq!(image.rgba.len(), 32 * 24 * 4);
    assert!(image.rgba.chunks_exact(4).all(|p| p == BACKGROUND));
    let stats = image.stats();
    assert_eq!(stats.non_background, 0);
    assert_eq!(stats.distinct_colors, 1);
}

#[test]
fn supersampled_raster_draws_shapes() {
    let mut scene = Scene::new();
    // The red rect is behind; the green circle is drawn on top of it.
    scene.push(Primitive::Rect {
        min: Vec2::new(-8.0, -8.0),
        max: Vec2::new(8.0, 8.0),
        color: [255, 0, 0, 120],
    });
    scene.push(Primitive::Circle {
        center: Vec2::ZERO,
        radius: 4.0,
        color: [0, 255, 0, 255],
    });
    let camera = Camera::new(Vec2::ZERO, 4.0, Vec2::new(64.0, 64.0));
    let image = render_scene(&scene, &camera, 64, 64, 3, &[]);
    let stats = image.stats();
    assert!(stats.green > 100, "green pixels: {}", stats.green);
    assert!(stats.red > 100, "red pixels: {}", stats.red);
    assert!(stats.non_background > 500);
    // The green circle is drawn after the red rect, so its centre is green.
    let centre = image.pixel(32, 32).expect("centre pixel");
    assert!(centre[1] > 200, "centre should be green: {centre:?}");
}

#[test]
fn ui_only_render_keeps_transparent_alpha() {
    let Ok(Some(assets)) = crate::ui::UiAssets::discover() else {
        eprintln!("skipping: UI atlas absent");
        return;
    };
    let Ok(mut fonts) = crate::ui::FontSet::load(&assets) else {
        return;
    };
    let mut frame = crate::ui::UiFrame::new(1.0);
    frame.rect(Vec2::new(2.0, 2.0), Vec2::new(4.0, 4.0), [255, 0, 0, 255]);
    let overlay = UiOverlay {
        assets: &assets,
        frame: &frame,
        fonts: &mut fonts,
    };
    let image = render_ui_only(8, 8, 1, Some(overlay));
    assert_eq!((image.width, image.height), (8, 8));
    let inside = image.pixel(3, 3).expect("inside");
    assert_eq!(inside[3], 255, "UI pixel alpha");
    assert!(
        inside[0] > 200 && inside[1] < 40,
        "UI pixel red: {inside:?}"
    );
    let outside = image.pixel(7, 7).expect("outside");
    assert_eq!(outside[3], 0, "background alpha must stay transparent");
}

// ----- bibite colours: the window's GPU material must be the software rasteriser's maths -----

/// `HUE_FRAGMENT_SHADER`'s `rgb2hsv`, line by line (GLSL `mix` / `step` / swizzles).
fn glsl_rgb2hsv(c: [f32; 3]) -> [f32; 3] {
    let k = [0.0_f32, -1.0 / 3.0, 2.0 / 3.0, -1.0];
    let mix = |a: [f32; 4], b: [f32; 4], t: f32| -> [f32; 4] {
        std::array::from_fn(|i| a[i] * (1.0 - t) + b[i] * t)
    };
    let step = |edge: f32, x: f32| if x < edge { 0.0 } else { 1.0 };
    // vec4 p = mix(vec4(c.bg, K.wz), vec4(c.gb, K.xy), step(c.b, c.g));
    let p = mix(
        [c[2], c[1], k[3], k[2]],
        [c[1], c[2], k[0], k[1]],
        step(c[2], c[1]),
    );
    // vec4 q = mix(vec4(p.xyw, c.r), vec4(c.r, p.yzx), step(p.x, c.r));
    let q = mix(
        [p[0], p[1], p[3], c[0]],
        [c[0], p[1], p[2], p[0]],
        step(p[0], c[0]),
    );
    let d = q[0] - q[3].min(q[1]);
    // float hue = d > 0.0 ? abs(q.z + (q.w - q.y) / (6.0 * d)) : 0.0; float sat = q.x > 0.0 ? d / q.x : 0.0;
    [
        if d > 0.0 {
            (q[2] + (q[3] - q[1]) / (6.0 * d)).abs()
        } else {
            0.0
        },
        if q[0] > 0.0 { d / q[0] } else { 0.0 },
        q[0],
    ]
}

/// `HUE_FRAGMENT_SHADER`'s `hsv2rgb`.
fn glsl_hsv2rgb(c: [f32; 3]) -> [f32; 3] {
    let k = [1.0_f32, 2.0 / 3.0, 1.0 / 3.0];
    std::array::from_fn(|i| {
        let x = c[0] + k[i];
        let p = ((x - x.floor()) * 6.0 - 3.0).abs();
        c[2] * (1.0 * (1.0 - c[1]) + (p - 1.0).clamp(0.0, 1.0) * c[1])
    })
}

/// The fragment shader's `main`: texel and tint (the vertex colour) in, colour out.
fn glsl_hue_material(texel: [f32; 3], tint: [f32; 3], skin_params: [f32; 3]) -> [f32; 3] {
    let art = glsl_rgb2hsv(texel);
    let color = glsl_rgb2hsv(tint);
    let widened = skin_params[2] + color[1] * (1.0 - skin_params[2]);
    let lifted = color[2] * (widened - skin_params[1]) + skin_params[1];
    let shade = lifted
        .max(widened.min(skin_params[1]))
        .min(widened.max(skin_params[1]));
    glsl_hsv2rgb([
        art[0] - skin_params[0] + color[0],
        color[1] * art[1],
        art[2] * (1.0 - art[1] * (1.0 - shade)),
    ])
}

#[test]
fn the_hue_shader_formulas_equal_the_software_rasterisers_skin_shader() {
    // The extracted part art: one blue hue (0.549) whose shading is saturation and value.
    let mut texels = Vec::new();
    for saturation in [0.17_f32, 0.25, 0.4, 0.54, 0.65, 0.7] {
        for value in [0.3_f32, 0.55, 0.78, 0.9, 1.0] {
            texels.push(crate::assets::hsv_to_rgb(0.549, saturation, value));
        }
    }
    texels.push([1.0, 1.0, 1.0]);
    texels.push([0.0, 0.0, 0.0]);
    // Tints: the body and eye colours of a lattice of pigment genes, as the vertex colour carries them (8 bits).
    let mut tints = vec![
        [230_u8, 230, 230],
        [0, 255, 255],
        [255, 0, 0],
        [255, 255, 255],
    ];
    for r in 0..=5 {
        for g in 0..=5 {
            for b in 0..=5 {
                let mut genes = [0.0_f32; bibites_core::genome::N_GENES];
                genes[5] = r as f32 / 5.0;
                genes[6] = g as f32 / 5.0;
                genes[7] = b as f32 / 5.0;
                genes[25] = 0.37;
                for color in [
                    crate::assets::body_color(&genes),
                    crate::assets::eye_color(&genes),
                ] {
                    tints.push(color.map(|c| (c.clamp(0.0, 1.0) * 255.0).round() as u8));
                }
            }
        }
    }
    let mut worst = 0.0_f32;
    // The shipped parameters and a different set (a mod's `parameters.csv`).
    for params in [
        SkinParams::default(),
        SkinParams {
            from_hue: 0.5,
            vmin_at_s0: 0.2,
            vmax_at_s0: 1.0,
            time: 0.0,
        },
    ] {
        let skin_params = [params.from_hue, params.vmin_at_s0, params.vmax_at_s0];
        for tint in &tints {
            let tint = tint.map(|c| f32::from(c) / 255.0);
            for texel in &texels {
                let software = SkinTint::new(tint, params).apply(*texel);
                let gpu = glsl_hue_material(*texel, tint, skin_params);
                for channel in 0..3 {
                    worst = worst.max((software[channel] - gpu[channel]).abs());
                }
            }
        }
    }
    // 1/255 is 0.0039: the two are the same colour at 8 bits.
    assert!(worst < 0.002, "the shader's formulas differ by {worst}");
}

/// The black bibite of 2026-11-16 ("pure black like the player reported", seen in the real window with the GPU material on; the processor recolour and the
/// software shot were right): a tint of exactly (0, 0, 0) turned every texel black on the card, and none of the tints next to it (a pigment of 0.98) did.
/// The rust replica above cannot see what a card does to `0.0 / (0.0 + 1.0e-7)`, so the shader no longer has an epsilon to lose: a denominator that can be
/// zero is never divided by.
#[test]
fn the_hue_shader_has_no_epsilon_to_lose_and_keeps_a_pure_black_bibites_grey_outline() {
    let code: String = HUE_FRAGMENT_SHADER
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !code.contains("1.0e-"),
        "an epsilon in the hue shader can be lost by a card: 0 / 0 is NaN and the sprite comes out black"
    );
    assert!(HUE_FRAGMENT_SHADER.contains("float sat = q.x > 0.0 ? d / q.x : 0.0;"));
    assert!(
        HUE_FRAGMENT_SHADER
            .contains("float hue = d > 0.0 ? abs(q.z + (q.w - q.y) / (6.0 * d)) : 0.0;")
    );
    // The art's light, hardly saturated outline texels through the black tint stay light grey (the game's outline of a pigments-1 bibite), the dark
    // core stays dark, and nothing is NaN.
    let params = SkinParams::default();
    let skin_params = [params.from_hue, params.vmin_at_s0, params.vmax_at_s0];
    let outline = crate::assets::hsv_to_rgb(0.549, 0.17, 0.9);
    let core = crate::assets::hsv_to_rgb(0.549, 0.7, 0.3);
    for tint in [[0.0_f32; 3], [1.0 / 255.0; 3], [5.0 / 255.0; 3]] {
        let light = glsl_hue_material(outline, tint, skin_params);
        let dark = glsl_hue_material(core, tint, skin_params);
        assert!(
            light
                .iter()
                .chain(dark.iter())
                .all(|channel| channel.is_finite()),
            "NaN for tint {tint:?}"
        );
        assert!(light[0] > 0.6, "outline for tint {tint:?} is {light:?}");
        assert!(dark[0] < 0.3, "core for tint {tint:?} is {dark:?}");
        assert!((light[0] - SkinTint::new(tint, params).apply(outline)[0]).abs() < 0.002);
    }
    for texel in [[0.0_f32; 3], [1.0; 3], [0.5; 3]] {
        assert!(
            glsl_hue_material(texel, [0.0; 3], skin_params)
                .iter()
                .all(|channel| channel.is_finite())
        );
    }
}

/// The skin shader's own program (translated from its DXBC) on one texel.
fn skin_program(
    texel: [f32; 4],
    tint: [f32; 3],
    effects: crate::skin::SkinEffects,
    world: [f32; 2],
    time: f32,
) -> Option<[f32; 4]> {
    let cb0: Vec<[f32; 4]> = (0..131)
        .map(|slot| match slot {
            19 => [time, 0.0, 0.0, 0.0],
            130 => [0.55, 0.0, 0.75, time],
            _ => [0.0; 4],
        })
        .collect();
    let cb1 = [
        [0.0; 4],
        [effects.upp, 2.0, 0.5, 0.0],
        [tint[0], tint[1], tint[2], 1.0],
        [effects.hurt, effects.infected, 0.0, 0.0],
        [effects.virus[0], effects.virus[1], effects.virus[2], 1.0],
        [
            f32::from(u8::from(effects.rainbow)),
            f32::from(u8::from(effects.producer)),
            effects.killer,
            0.0,
        ],
        [
            effects.root[0],
            effects.root[1],
            effects.dir[0],
            effects.dir[1],
        ],
        [3.0, effects.body_width, 0.0, 0.0],
    ];
    crate::internals_shaders::skin_pixel([0.5, 0.5], [1.0; 4], world, &cb0, &cb1, &|_| texel)
}

#[test]
fn the_translated_skin_program_without_effects_is_the_hand_written_recolour() {
    // The whole program (DXBC -> Rust) must agree with `SkinTint` where no pattern is on: that is the check of its transcription.
    let mut worst = 0.0_f32;
    for tint in [
        [0.9, 0.9, 0.9],
        [0.2, 0.6, 0.3],
        [0.8, 0.1, 0.1],
        [0.05, 0.05, 0.3],
        [1.0, 1.0, 1.0],
    ] {
        for texel in [
            [0.549, 0.9, 0.3],
            [0.1, 0.5, 0.9],
            [0.0, 0.0, 0.8],
            [0.3, 0.3, 0.9],
            [0.2, 0.8, 0.5],
        ] {
            let out = skin_program(
                [texel[0], texel[1], texel[2], 1.0],
                tint,
                crate::skin::SkinEffects::NONE,
                [0.0, 0.0],
                0.0,
            )
            .expect("drawn");
            let hand = SkinTint::new(tint, SkinParams::default()).apply(texel);
            for k in 0..3 {
                worst = worst.max((out[k] - hand[k]).abs());
            }
            assert!((out[3] - 1.0).abs() < 1e-6);
        }
    }
    assert!(
        worst < 0.003,
        "the translated program differs from the recolour by {worst}"
    );
}

#[test]
fn the_rainbow_the_producer_and_the_virus_change_the_skin_and_move_with_time() {
    let tint = [0.6, 0.6, 0.6];
    let texel = [0.549, 0.5, 0.8, 1.0];
    let plain = skin_program(
        texel,
        tint,
        crate::skin::SkinEffects::NONE,
        [10.0, 20.0],
        0.0,
    )
    .expect("drawn");
    let base = crate::skin::SkinEffects {
        upp: 0.2,
        body_width: 15.0,
        root: [10.0, 20.0],
        dir: [0.0, 1.0],
        ..crate::skin::SkinEffects::NONE
    };
    let rainbow = crate::skin::SkinEffects {
        rainbow: true,
        ..base
    };
    let producer = crate::skin::SkinEffects {
        producer: true,
        ..base
    };
    let virus = crate::skin::SkinEffects {
        infected: 1.25,
        virus: [176.0 / 255.0, 1.0, 0.0],
        ..base
    };
    for (name, effects) in [
        ("rainbow", rainbow),
        ("producer", producer),
        ("virus", virus),
    ] {
        let seen: Vec<[f32; 4]> = [[9.0, 19.0], [10.5, 20.5], [12.0, 18.0]]
            .iter()
            .flat_map(|at| {
                [0.0, 1.0].map(|time| skin_program(texel, tint, effects, *at, time).expect("drawn"))
            })
            .collect();
        assert!(
            seen.iter()
                .any(|colour| (0..3).any(|k| (colour[k] - plain[k]).abs() > 0.02)),
            "{name} changes the skin: {seen:?}"
        );
        assert!(
            seen.windows(2).any(|pair| pair[0] != pair[1]),
            "{name} varies with place and time"
        );
    }
}

/// The zone fragment shader's `main` (`ZONE_FRAGMENT_SHADER`), line for line: the alpha at the pixel `at` for the uniforms `geom` =
/// (centre x, centre y, radius, opacity) and `shape` = (coefficient, inner radius over outer or -1, quad left, quad top), with the pixel's
/// place given as a `uv` over the quad of `size`.
fn glsl_zone_alpha(uv: [f32; 2], geom: [f32; 4], shape: [f32; 4], size: [f32; 2]) -> f32 {
    let at = [shape[2] + uv[0] * size[0], shape[3] + uv[1] * size[1]];
    let mut d = ((at[0] - geom[0]).powi(2) + (at[1] - geom[1]).powi(2)).sqrt() / geom[2];
    if shape[1] >= 0.0 {
        d = (d - (1.0 + shape[1]) * 0.5).abs() / ((1.0 - shape[1]) * 0.5);
    }
    let mask = ((1.0 - d) * 100.0).clamp(0.0, 1.0);
    geom[3] * mask * (0.5 + shape[0] * (0.5 - d * d))
}

#[test]
fn the_zone_shader_formula_equals_the_software_rasterisers() {
    // The pixels of a quad over a zone, each worked out the way the GPU does (from the quad's uv) and the way the software
    // rasteriser does (from the pixel's centre): the same alpha, for a disc of each distribution and for a ring.
    let (centre, radius) = (Vec2::new(300.5, 200.25), 120.0_f32);
    let (left, top, right, bottom) = (150.0_f32, 60.0_f32, 460.0_f32, 340.0_f32);
    let size = [right - left, bottom - top];
    for (opacity, coefficient, inside) in [
        (0.8, 1.0, None),
        (0.8, -1.0, None),
        (0.5, 0.0, None),
        (0.7, 1.0, Some(0.4)),
        (0.7, -1.0, Some(0.75)),
    ] {
        for y in (60..340).step_by(7) {
            for x in (150..460).step_by(7) {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let uv = [(px - left) / size[0], (py - top) / size[1]];
                let gpu = glsl_zone_alpha(
                    uv,
                    [centre.x, centre.y, radius, opacity],
                    [coefficient, inside.unwrap_or(-1.0), left, top],
                    size,
                );
                let software = zone_alpha(
                    ((px - centre.x).powi(2) + (py - centre.y).powi(2)).sqrt() / radius,
                    opacity,
                    coefficient,
                    inside,
                );
                assert!(
                    (gpu - software).abs() < 2e-5,
                    "({x}, {y}) {opacity} {coefficient} {inside:?}: gpu {gpu}, software {software}"
                );
            }
        }
    }
}

#[test]
fn a_zones_quad_is_its_box_cut_to_the_window() {
    let camera = Camera {
        center: Vec2::ZERO,
        zoom: 2.0,
        screen: Vec2::new(800.0, 600.0),
    };
    // A zone in the middle of the window: its box, a pixel more each side.
    let (x0, y0, x1, y1) = zone_quad(&camera, Vec2::ZERO, 50.0).expect("on the window");
    assert_eq!((x0, y0, x1, y1), (299.0, 199.0, 501.0, 401.0));
    // One that is bigger than the window: the window.
    assert_eq!(
        zone_quad(&camera, Vec2::ZERO, 5000.0),
        Some((0.0, 0.0, 800.0, 600.0))
    );
    // One that sticks out of a side: cut there.
    let (x0, _, x1, _) =
        zone_quad(&camera, Vec2::new(-190.0, 0.0), 50.0).expect("partly on the window");
    assert_eq!((x0, x1), (0.0, 121.0));
    // One that is off the window, and ones that have no size.
    assert_eq!(zone_quad(&camera, Vec2::new(5000.0, 0.0), 50.0), None);
    assert_eq!(zone_quad(&camera, Vec2::ZERO, 0.0), None);
    assert_eq!(zone_quad(&camera, Vec2::ZERO, f32::NAN), None);
}

#[test]
fn the_hue_material_reads_its_tint_from_the_vertex_colour_which_macroquad_gives_in_bytes() {
    // Latent bug of the first version: macroquad's `color0` is a byte vector (its own shader divides by 255).
    assert!(HUE_VERTEX_SHADER.contains("vcolor = color0 / 255.0;"));
    assert!(HUE_VERTEX_SHADER.contains("attribute vec4 normal;"));
    assert!(HUE_VERTEX_SHADER.contains("v_effects = normal.xy;"));
    assert!(HUE_FRAGMENT_SHADER.contains("rgb2hsv(vcolor.rgb * (1.0 - v_effects.y))"));
    assert!(HUE_FRAGMENT_SHADER.contains("0.75 * v_effects.x"));
    assert!(HUE_FRAGMENT_SHADER.contains("alpha * vcolor.a"));
    // Hurt and reaper are vertex data, so a change between bibites does not split the atlas batch.
    assert_eq!(HUE_FRAGMENT_SHADER.matches("uniform ").count(), 2);
    assert!(HUE_FRAGMENT_SHADER.contains("uniform vec3 skin_params;"));
    assert!(!HUE_FRAGMENT_SHADER.contains("uniform vec2 effects;"));
    assert!(!HUE_VERTEX_SHADER.contains("uniform float"));
}

#[test]
fn only_the_tinted_sprites_use_the_hue_material() {
    let mut tinted = sprite_in(0, 0.0);
    if let Primitive::Sprite { hue_shift, .. } = &mut tinted {
        *hue_shift = true;
    }
    assert!(wants_hue_material(&tinted));
    // Pellets are pre-coloured art, shapes and lines have no texture.
    assert!(!wants_hue_material(&sprite_in(0, 0.0)));
    assert!(!wants_hue_material(&Primitive::Circle {
        center: Vec2::ZERO,
        radius: 1.0,
        color: [1, 2, 3, 4],
    }));
}

/// The extracted game art, when this checkout has it (it is local-only).
fn local_game_assets() -> Option<GameAssets> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .join("assets")
        .join("game");
    if !root.join("manifest.json").is_file() {
        return None;
    }
    GameAssets::load(&root).ok()
}

#[test]
fn the_selected_bibites_field_of_view_is_drawn_under_its_sprites() {
    // `FieldOfViewDisplay` is on sorting layer -2: above the zones, below eggs, pellets and bibites. Drawn last it tinted the
    // selected bibite's colours green inside the cone.
    let loaded = crate::app::LoadedWorld::load(None, 7, 1, 1).expect("starter world");
    let (id, _, motion) = loaded
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("one bibite");
    let camera = Camera::new(motion.pos, 10.0, Vec2::new(320.0, 320.0));
    let mut scene = Scene::new();
    build_scene(
        &mut scene,
        &loaded.world,
        &camera,
        Some(id),
        &SceneOptions::default(),
        None,
        None,
    );
    let cone = scene
        .primitives
        .iter()
        .position(|primitive| matches!(primitive, Primitive::Sector { .. }))
        .expect("the cone's fill");
    let body = scene
        .primitives
        .iter()
        .position(|primitive| matches!(primitive, Primitive::Capsule { .. }))
        .expect("the bibite");
    assert!(cone < body, "cone at {cone}, bibite at {body}");
    // Nothing of the cone comes after the bibite: its white border lines are under it too.
    let last_border = scene.primitives.iter().rposition(
        |primitive| matches!(primitive, Primitive::Line { color, .. } if *color == [255, 255, 255, 255]),
    );
    assert!(
        last_border.is_some_and(|line| line < body),
        "{last_border:?} {body}"
    );
}

#[test]
fn the_capsule_stand_in_is_the_games_light_grey_for_the_basic_bibite() {
    // With no game art the body is a capsule: its colour is `GenesToColor` of the genes (230 grey), not the raw 0.1 pigment
    // (which was 26, lifted to 90).
    let loaded = crate::app::LoadedWorld::load(None, 7, 1, 1).expect("starter world");
    let (id, record) = loaded.world.bibites.iter().next().expect("one bibite");
    let color = skin_color(id, record);
    assert_eq!(color[..3], [230, 230, 230], "{color:?}");
    assert_eq!(pigment_rgb([0.1, 0.1, 0.1]), [230, 230, 230]);
    assert_eq!(pigment_rgb([1.0, 0.0, 0.0]), [255, 0, 0]);
}

/// The dot a far-away bibite becomes is the colour it is made of: close to the mean of the pixels of its body drawn in full (the population's colours are
/// what a zoomed-out view is for).
#[test]
fn a_bibites_dot_has_the_colour_of_its_body_drawn_in_full() {
    use bibites_core::genome::Gene;
    let Some(assets) = local_game_assets() else {
        eprintln!("skipping: extracted game art absent");
        return;
    };
    let loaded = crate::app::LoadedWorld::load(None, 7, 1, 1).expect("starter world");
    let (_, record, motion) = loaded
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("a bibite");
    for (r, g, b) in [
        (1.0, 0.1, 0.1),
        (0.1, 0.8, 0.2),
        (0.2, 0.3, 1.0),
        (0.9, 0.8, 0.1),
        (0.5, 0.5, 0.5),
    ] {
        let mut record = record.clone();
        record.genome.set_gene(Gene::ColorR, r);
        record.genome.set_gene(Gene::ColorG, g);
        record.genome.set_gene(Gene::ColorB, b);
        let mut motion = *motion;
        motion.pos = Vec2::ZERO;
        motion.rot = 0.0;
        let dot = crate::sprites::bibite_dot_colour(&assets, &record, None).expect("a dot colour");
        let mut scene = Scene::new();
        scene.background = [0, 0, 0, 0];
        scene.skin = SkinParams::from(&assets.parameters);
        for sprite in crate::sprites::bibite_body_sprite(&assets, &record, &motion, None) {
            scene.push(sprite_primitive(sprite));
        }
        let camera = Camera::new(Vec2::ZERO, 8.0, Vec2::new(256.0, 256.0));
        let image = render_scene(&scene, &camera, 256, 256, 1, &assets.atlases);
        let (mut sum, mut count) = ([0.0_f64; 3], 0.0_f64);
        for pixel in image.rgba.chunks_exact(4).filter(|pixel| pixel[3] >= 128) {
            for channel in 0..3 {
                sum[channel] += f64::from(pixel[channel]);
            }
            count += 1.0;
        }
        assert!(count > 100.0, "the body was drawn: {count} pixels");
        let mean = [0, 1, 2].map(|channel| (sum[channel] / count) as i32);
        for channel in 0..3 {
            assert!(
                (mean[channel] - i32::from(dot[channel])).abs() <= 30,
                "colour ({r}, {g}, {b}): the dot is {dot:?}, the body's mean pixel {mean:?}"
            );
        }
    }
}

/// Renders a rad, a rainbow, a producer and a plain bibite side by side (`SKIN_DUMP=<dir>` writes the picture; always checks that they differ).
#[test]
fn rad_rainbow_and_producer_bibites_draw_their_patterns() {
    let Some(assets) = local_game_assets() else {
        eprintln!("skipping: extracted game art absent");
        return;
    };
    let loaded = crate::app::LoadedWorld::load(None, 7, 1, 1).expect("starter world");
    let (_, record, motion) = loaded
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("one bibite");
    let mut scene = Scene::new();
    scene.skin = SkinParams::from(&assets.parameters);
    scene.skin.time = 3.0;
    let mut pictures = Vec::new();
    for (index, flags) in [
        (false, false, false),
        (true, false, false),
        (false, true, false),
        (false, false, true),
    ]
    .into_iter()
    .enumerate()
    {
        let mut record = record.clone();
        let mut motion = *motion;
        motion.pos = Vec2::new(index as f32 * 10.0, 0.0);
        record.meta.is_rad = flags.0;
        record.meta.is_rain = flags.1;
        record.meta.is_source = flags.2;
        let before = scene.primitives.len();
        for sprite in crate::sprites::bibite_sprites(&assets, &record, &motion, None) {
            scene.push(sprite_primitive(sprite));
        }
        pictures.push(scene.primitives.len() - before);
    }
    assert!(pictures.iter().all(|count| *count >= 3));
    let camera = Camera::new(Vec2::new(15.0, 0.0), 25.0, Vec2::new(1000.0, 250.0));
    let image = render_scene(&scene, &camera, 1000, 250, 1, &assets.atlases);
    // Four columns: the plain bibite and the three with a pattern must not look alike.
    let column = |k: usize| -> Vec<u8> {
        image
            .rgba
            .chunks_exact(4 * 1000)
            .flat_map(|row| row[k * 250 * 4..(k + 1) * 250 * 4].to_vec())
            .collect()
    };
    for k in 1..4 {
        assert_ne!(column(0), column(k), "bibite {k} looks like the plain one");
    }
    if let Ok(dir) = std::env::var("SKIN_DUMP") {
        std::fs::write(
            std::path::Path::new(&dir).join("skin_patterns.png"),
            image.to_png_bytes().expect("png"),
        )
        .expect("write");
    }
}

#[test]
fn the_basic_bibite_has_the_grey_body_and_cyan_eyes_of_the_games_capture() {
    let Some(assets) = local_game_assets() else {
        eprintln!("skipping: extracted game art absent");
        return;
    };
    // One adult starter bibite: the captured basic bibite, pigment genes 0.1 / 0.1 / 0.1.
    let loaded = crate::app::LoadedWorld::load(None, 7, 1, 1).expect("starter world");
    let (_, record, motion) = loaded
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("one bibite");
    let sprites = crate::sprites::bibite_sprites(&assets, record, motion, None);
    assert!(sprites.len() >= 3, "body, eyes and mouth at least");
    // The tints themselves: a light grey skin (230) and cyan eyes (the hue offset by the EyeOffset gene).
    let skin = crate::sprites::skin_tint(record).map(|c| (c * 255.0).round() as i32);
    assert_eq!(skin, [230, 230, 230]);
    let eye = crate::sprites::eye_tint(record).map(|c| (c * 255.0).round() as i32);
    assert_eq!(eye, [0, 255, 255]);

    let mut scene = Scene::new();
    scene.skin = SkinParams::from(&assets.parameters);
    for sprite in sprites {
        scene.push(sprite_primitive(sprite));
    }
    let camera = Camera::new(motion.pos, 10.0, Vec2::new(320.0, 320.0));
    let image = render_scene(&scene, &camera, 320, 320, 1, &assets.atlases);
    let mut levels = std::collections::BTreeMap::new();
    let mut cyan = 0;
    let mut blue = 0;
    for pixel in image.rgba.chunks_exact(4) {
        if pixel == BACKGROUND {
            continue;
        }
        let (r, g, b) = (
            i32::from(pixel[0]),
            i32::from(pixel[1]),
            i32::from(pixel[2]),
        );
        if (r - g).abs() <= 1 && (g - b).abs() <= 1 {
            *levels.entry(r).or_insert(0_u32) += 1;
        }
        if r < g - 80 && (g - b).abs() <= 30 {
            cyan += 1;
        }
        // The art multiplied with a grey would be this: blue (b well above g).
        if b > g + 40 && b > r + 40 {
            blue += 1;
        }
    }
    assert!(cyan > 30, "the eyes are cyan: {cyan} cyan pixels");
    assert_eq!(blue, 0, "no blue pixel: {blue}");
    // The body's grey levels, the game's (`assets/game/reference/default/bibite_closeup.png`: 100 123 156 172 177 199 200
    // 214): the darkest is 100, not the art's value 142, because the shader pulls the art's saturation into the value.
    let common: Vec<i32> = levels
        .iter()
        .filter(|(_, count)| **count >= 60)
        .map(|(level, _)| *level)
        .collect();
    let game = [100, 123, 156, 172, 177, 199, 200, 214];
    assert!(
        common
            .iter()
            .all(|level| game.iter().any(|g| (g - level).abs() <= 1)),
        "grey levels {common:?} are not the game's {game:?}"
    );
    assert!(
        common.iter().any(|level| (level - 100).abs() <= 1),
        "the darkest body level is 100: {common:?}"
    );
    assert!(common.len() >= 4, "{common:?}");
}

/// Where the rasteriser (and the window's `draw_texture_ex`) puts the four corners of a composed sprite: its rectangle runs from `-pivot` to
/// `1 - pivot` of its size round the anchor, the pivot counted from the TOP of the picture, and it is turned by the rotation (positive is
/// counter-clockwise).
fn drawn_corners(sprite: &crate::sprites::SpriteInstance) -> [Vec2; 4] {
    let (sin, cos) = sprite.rotation.sin_cos();
    [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)].map(|(u, v)| {
        let across = (u - sprite.pivot.x) * sprite.size.x;
        let down = (v - sprite.pivot.y) * sprite.size.y;
        sprite.anchor + Vec2::new(cos * across + sin * down, sin * across - cos * down)
    })
}

/// The four size tiers' arms against the game's own geometry (large bibites had the left arm hovering off the body, huge ones had it on top of it:
/// the old code moved the left arm by the normal tier's 3 units, measured once, for every tier).
///
/// The prefab hangs `RightArm` (`flipY`) at x = +4.5 and `Left Arm` (no flip) at x = -4.5, both turned 90 degrees, with the sprite's pivot at its bottom
/// right corner (Unity's, y up), and Unity turns a flipped sprite about its pivot. That, with each tier's own pixels per unit (`pixelWidth / 9`), is all
/// the game does: the renderer bounds of its live six-layer dump (11 bibites, `assets/game/reference/default_save/bibite_layers.json`) are reproduced
/// to 0.0001 by it. So each arm is a rectangle `arm width` long behind the joint (y from `-width` to 0) and `arm height` thick, outside the body's
/// side (|x| from 4.5 to 4.5 + height), the right one the mirror image of the left one, whatever the tier. `ARMS_DUMP=<dir>` writes a picture of the
/// four tiers.
#[test]
fn the_arms_of_every_size_tier_hang_from_the_body_where_the_games_prefab_puts_them() {
    let Some(assets) = local_game_assets() else {
        eprintln!("skipping: extracted game art absent");
        return;
    };
    let loaded = crate::app::LoadedWorld::load(None, 7, 1, 1).expect("starter world");
    let (_, starter, motion) = loaded
        .world
        .bibites
        .iter_with_motion()
        .next()
        .expect("one bibite");
    assert_eq!(assets.part_sizes.len(), 4, "tiny, normal, large and huge");
    let mut scene = Scene::new();
    scene.skin = SkinParams::from(&assets.parameters);
    // The picture reads tiny, normal, large, huge from left to right, 40 units apart.
    let mut widths: Vec<u32> = assets
        .part_sizes
        .iter()
        .map(|tier| tier.pixel_width)
        .collect();
    widths.sort_unstable();
    let mut arms = Vec::new();
    for (index, tier) in assets.part_sizes.iter().enumerate() {
        // The size the tier is picked by (`ClosestSizeIndex`: `pixelWidth / 9`), as the size gene, the growth and `d1` alike.
        let d1 = tier.pixel_width as f32 / 9.0;
        let slot = widths
            .iter()
            .position(|width| *width == tier.pixel_width)
            .expect("a tier");
        let mut record = starter.clone();
        let mut motion = *motion;
        motion.pos = Vec2::new(slot as f32 * 40.0, 0.0);
        motion.rot = 0.0;
        record.body.geometry.d1_size = d1;
        record.growth.growth = d1 * d1;
        let size_index = assets.closest_part_size_index(d1);
        assert_eq!(size_index, index, "{} is picked by its own size", tier.name);
        let arm = assets
            .arm_sprite(size_index, record.genome.values()[4])
            .expect("the tier's arm sprite");
        let sprites = crate::sprites::bibite_sprites(&assets, &record, &motion, None);
        for sprite in &sprites {
            scene.push(sprite_primitive(*sprite));
        }
        let mut pair: Vec<_> = sprites
            .into_iter()
            .filter(|sprite| sprite.sprite == arm)
            .collect();
        assert_eq!(pair.len(), 2, "{}: two arms", tier.name);
        pair.sort_by(|a, b| a.anchor.x.total_cmp(&b.anchor.x));
        arms.push((tier.name.clone(), d1, motion.pos, arm, pair));
    }
    if let Ok(dir) = std::env::var("ARMS_DUMP") {
        // 12 pixels per unit (an art pixel is one unit at these sizes); the joints are at y = 0 and the arms hang behind them.
        let camera = Camera::new(Vec2::new(60.0, -5.0), 12.0, Vec2::new(1900.0, 560.0));
        let image = render_scene(&scene, &camera, 1900, 560, 1, &assets.atlases);
        std::fs::write(
            std::path::Path::new(&dir).join("arms_by_tier.png"),
            image.to_png_bytes().expect("png"),
        )
        .expect("write");
    }
    let half_width = 4.5;
    // Every mismatch is collected, so a failure shows all the tiers at once.
    let mut wrong = Vec::new();
    for (name, d1, at, arm, pair) in &arms {
        let (length, thickness) = (arm.world_size().x, arm.world_size().y);
        let (left, right) = (&pair[0], &pair[1]);
        let boxes = [
            ("left", left, -(half_width + thickness), -half_width),
            ("right", right, half_width, half_width + thickness),
        ];
        for (side, sprite, from, to) in boxes {
            let corners = drawn_corners(sprite);
            let (low_x, high_x) = corners.iter().fold((f32::MAX, f32::MIN), |(low, high), c| {
                (low.min(c.x - at.x), high.max(c.x - at.x))
            });
            let (low_y, high_y) = corners.iter().fold((f32::MAX, f32::MIN), |(low, high), c| {
                (low.min(c.y - at.y), high.max(c.y - at.y))
            });
            let (want_low_x, want_high_x, want_low_y, want_high_y) =
                (from * d1, to * d1, -length * d1, 0.0);
            let tolerance = 1e-3 * d1;
            for (edge, got, want) in [
                ("x low", low_x, want_low_x),
                ("x high", high_x, want_high_x),
                ("back", low_y, want_low_y),
                ("front", high_y, want_high_y),
            ] {
                if (got - want).abs() > tolerance {
                    wrong.push(format!("{name} {side} arm, {edge}: drawn at {got:.4}, the game's at {want:.4} (arm {length:.3} x {thickness:.3}, d1 {d1:.3})"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "arms off the game's geometry:\n{}",
        wrong.join("\n")
    );
}

/// Golden of the game's synapse pixel program (`Shader Graphs/synapseActivation`) at a fixed input, tolerance 0. The texture is a synthetic
/// radial blob; the values are the program's own output, pinned so that a change to the port shows up.
#[test]
fn the_synapse_program_golden_at_fixed_inputs() {
    let cb0 = vec![[0.0f32; 4]; 5];
    let cb1 = [
        [0.2f32, 0.8, 0.1, 0.5],
        [0.2, 0.8, 0.1, 1.0],
        [1.0, 1.0, 1.0, 1.0],
        [0.6, 0.0, 0.0, 0.0],
        [0.0; 4],
        [0.0; 4],
    ];
    let tex = |uv: [f32; 2]| {
        let d = ((uv[0] - 0.5).powi(2) + (uv[1] - 0.5).powi(2)).sqrt();
        let a = (1.0 - d * 2.0).clamp(0.0, 1.0);
        [a, a * 0.5, a * 0.25, a]
    };
    let at = |uv: [f32; 2]| crate::internals_shaders::synapse_pixel(uv, [1.0; 4], &cb0, &cb1, &tex);
    assert_eq!(at([0.5, 0.5]), Some([0.2, 0.8, 0.1, 1.0]));
    assert_eq!(
        at([0.2, 0.7]),
        Some([0.078_089_14, 0.312_356_56, 0.039_044_57, 0.390_445_68])
    );
    assert_eq!(at([0.9, 0.1]), Some([0.0, 0.0, 0.0, 0.0]));
}

/// Golden of the experimental background's program with the camera fixed, at a fixed time (tolerance 0). It pins what the program
/// gives for the values of `backgroundMat` in the shader's own order (regenerated by SPEC-068: they used to sit in the wrong slots) and that moving the
/// camera moves the picture (parallax).
#[test]
fn the_background_program_golden_with_the_camera_fixed() {
    let color = [26u8, 51, 77, 255];
    let cell = [128u8, 128, 128, 255];
    let still = Camera::new(Vec2::new(0.0, 0.0), 0.5, Vec2::new(1280.0, 800.0));
    let moved = Camera::new(Vec2::new(300.0, -120.0), 0.5, Vec2::new(1280.0, 800.0));
    let world = Vec2::new(60.0, -40.0);
    assert_eq!(
        super::gpu::background_cells(world, &still, 1.5, color, cell),
        Some([0.132_031_59, 0.222_700_52, 0.316_996_2, 1.0])
    );
    assert_eq!(
        super::gpu::background_cells(world, &moved, 1.5, color, cell),
        Some([0.124_685_09, 0.217_154_62, 0.313_322_93, 1.0])
    );
}

#[test]
fn the_bloom_shader_text_has_no_rust_tokens_and_declares_every_constant_it_uses() {
    let source = gpu::bloom_fragment_shader();
    assert!(!source.contains("pub(super)"), "Rust visibility in GLSL");
    assert!(!source.contains("pub "), "Rust visibility in GLSL");
    // The same constants as the headless picture (`_Fill` is a uniform: 0 in the constant).
    let slots = gpu::red_bloom_constants(0.0);
    for (slot, [x, y, z, w]) in slots.iter().enumerate().take(9).skip(3) {
        let line = format!("const vec4 s{slot} = vec4({x:?}, {y:?}, {z:?}, {w:?});");
        assert!(source.contains(&line), "missing: {line}");
    }
}

#[test]
fn fertility_alpha_and_background_texture_propagate_to_scene() {
    let loaded = crate::app::LoadedWorld::load(None, 7, 1, 1).expect("starter world");
    let camera = Camera::new(Vec2::ZERO, 1.0, Vec2::new(640.0, 480.0));
    let mut assets = GameAssets::empty_for_tests();
    assets.background.color = [10, 20, 30, 255];
    assets.background.texture = Some([40, 50, 60, 255]);
    assets.background.zone_base = [11, 128, 0, 255];

    let mut scene_full = Scene::new();
    build_scene(
        &mut scene_full,
        &loaded.world,
        &camera,
        None,
        &SceneOptions::default(),
        Some(&assets),
        None,
    );
    let full_opacity = scene_full
        .primitives
        .iter()
        .find_map(|p| match *p {
            Primitive::ZoneDisc { rgb, opacity, .. } => Some((rgb, opacity)),
            _ => None,
        })
        .expect("at least one ZoneDisc in starter world");
    assert_eq!(full_opacity.0, [11, 128, 0]);
    assert!(full_opacity.1 > 0.0);

    // Background color & texture color reach `BackgroundCells`.
    let bg_cells = scene_full.primitives.iter().find_map(|p| match *p {
        Primitive::BackgroundCells { color, cell, .. } => Some((color, cell)),
        _ => None,
    });
    assert_eq!(bg_cells, Some(([10, 20, 30, 255], [40, 50, 60, 255])));

    // Halving Fertility Color alpha scales ZoneDisc opacity proportionally.
    assets.background.zone_base = [11, 128, 0, 128];
    let mut scene_half = Scene::new();
    build_scene(
        &mut scene_half,
        &loaded.world,
        &camera,
        None,
        &SceneOptions::default(),
        Some(&assets),
        None,
    );
    let half_opacity = scene_half
        .primitives
        .iter()
        .find_map(|p| match *p {
            Primitive::ZoneDisc { opacity, .. } => Some(opacity),
            _ => None,
        })
        .expect("ZoneDisc with half alpha");
    let expected = full_opacity.1 * (128.0 / 255.0);
    assert!(
        (half_opacity - expected).abs() < 1e-5,
        "half_opacity={half_opacity} vs expected={expected}"
    );
}

/// The floats of a committed material (`assets/game/materials`), read from the game's `sharedassets2.assets`.
fn material_floats(json: &str) -> HashMap<String, f32> {
    let value: serde_json::Value = serde_json::from_str(json).expect("material JSON");
    value["floats"]
        .as_object()
        .expect("floats")
        .iter()
        .map(|(name, v)| (name.clone(), v.as_f64().expect("a number") as f32))
        .collect()
}

/// Which property each component of the six per-layer slots holds, from the shaders' own constant buffer tables. Both programs share this order: it starts
/// at slot 7 of `Shader Graphs/background` and at slot 3 of `Shader Graphs/algeaBloom`. The last two components differ and are checked apart.
const LAYER_SLOT_NAMES: [[&str; 4]; 6] = [
    [
        "_Cell2Smooth",
        "_Cell3Smooth",
        "_Cell4Smooth",
        "_Cell1Density",
    ],
    [
        "_Cell1Size",
        "_Cell3Density",
        "_Cell4Density",
        "_Cell1Thickness",
    ],
    [
        "_ParallaxAmount1",
        "_Cell3Size",
        "_Cell4Size",
        "_ParallaxAmount2",
    ],
    [
        "_Cell2Thickness",
        "_Cell3Thickness",
        "_Cell4Thickness",
        "_Cell1Smooth",
    ],
    [
        "_cellSpeed1",
        "_ParallaxAmount3",
        "_ParallaxAmount4",
        "_Cell2Density",
    ],
    ["_cellSpeed2", "_Cell2Size", "", ""],
];

fn assert_layer_slots(slots: &[[f32; 4]], json: &str) {
    let floats = material_floats(json);
    for (slot, names) in slots.iter().zip(LAYER_SLOT_NAMES) {
        for (value, name) in slot.iter().zip(names) {
            if !name.is_empty() {
                assert_eq!(*value, floats[name], "{name}");
            }
        }
    }
}

#[test]
fn every_background_slot_holds_the_property_the_shader_names() {
    let json = include_str!("../../../../assets/game/materials/backgroundMat.json");
    let slots = gpu::background_constants([0, 0, 0, 255], [255; 4]);
    assert_layer_slots(&slots[7..13], json);
    assert_eq!(slots[12][2], material_floats(json)["_ShowTexture"]);
}

/// The first layer alone (the others get a size no distance is under), seen from so far that its parallax is nothing: the borders met along a straight line
/// are about a cell of `1 / 0.02` = 50 units apart, not the half unit a density of 2 gives.
#[test]
fn the_first_background_layer_has_the_spacing_of_its_density() {
    let mut slots = gpu::background_constants([0, 0, 0, 255], [255; 4]);
    // Its size, thickness and smoothness are set here, so the density is the only thing measured.
    slots[8][0] = 0.8;
    slots[8][3] = 0.2;
    slots[10][3] = 1.49;
    slots[12][1] = -10.0;
    slots[9][1] = -10.0;
    slots[9][2] = -10.0;
    let mut cb0 = [[0.0_f32; 4]; 26];
    cb0[25] = [1.0e9, 1.0e9, 0.0, 0.0];
    let at = |x: f32| {
        crate::internals_shaders::bg_pixel([0.5, 0.5], [1.0; 4], [x, 33.0], &cb0, &slots, &|_| {
            [1.0; 4]
        })
        .expect("an opaque background")[0]
    };
    // A layer adds at most a quarter of the way to the cell colour.
    let (length, step) = (20_000.0_f32, 0.25_f32);
    let (mut borders, mut inside) = (0, false);
    for i in 0..(length / step) as i32 {
        let on = at(i as f32 * step) > 0.06;
        borders += i32::from(on && !inside);
        inside = on;
    }
    let spacing = length / borders.max(1) as f32;
    assert!((25.0..=200.0).contains(&spacing), "{spacing} units");
}

/// The game's background is a sprite 500000 units wide: a view that holds none of the simulation square still shows the cells.
#[test]
fn the_background_cells_cover_a_view_outside_the_simulation_square() {
    let loaded = crate::app::LoadedWorld::load(None, 7, 1, 1).expect("starter world");
    let max = loaded.world.bounds.max();
    let camera = Camera::new(
        Vec2::new(max.x + 5000.0, max.y + 5000.0),
        0.5,
        Vec2::new(320.0, 240.0),
    );
    let mut assets = GameAssets::empty_for_tests();
    assets.background.color = [0, 0, 0, 255];
    assets.background.texture = Some([255, 255, 255, 255]);
    let mut scene = Scene::new();
    build_scene(
        &mut scene,
        &loaded.world,
        &camera,
        None,
        &SceneOptions::default(),
        Some(&assets),
        None,
    );
    scene
        .primitives
        .retain(|p| matches!(p, Primitive::BackgroundCells { .. }));
    let image = render_scene(&scene, &camera, 320, 240, 1, &[]);
    // Every quarter of the picture holds cells.
    for (x0, y0) in [(0, 0), (160, 0), (0, 120), (160, 120)] {
        let lit = (y0..y0 + 120)
            .flat_map(|y| (x0..x0 + 160).map(move |x| (y * 320 + x) * 4))
            .filter(|&at| image.rgba[at] > 20)
            .count();
        assert!(lit > 1000, "{lit} lit pixels in the quarter at {x0}, {y0}");
    }
}

/// The window's program holds the constants the headless picture runs with, and draws the game's four layers, each at its own depth.
#[test]
fn the_window_background_shader_is_the_games_program_with_the_same_constants() {
    let source = gpu::background_fragment_shader();
    assert!(!source.contains("pub "), "Rust visibility in GLSL");
    let slots = gpu::background_constants([0, 0, 0, 255], [255; 4]);
    for (slot, value) in slots.iter().enumerate().skip(7) {
        let [x, y, z, w] = value;
        let line = format!("const vec4 s{slot} = vec4({x:?}, {y:?}, {z:?}, {w:?});");
        assert!(source.contains(&line), "missing: {line}");
    }
    for parallax in ["s9.x", "s9.w", "s11.y", "s11.z"] {
        assert!(
            source.contains(&format!("layer_place(world, {parallax},")),
            "no layer lies at the depth {parallax}"
        );
    }
}

/// The window's background program written out in Rust, line for line.
fn background_reference(
    world: Vec2,
    camera: &Camera,
    time: f32,
    color: Rgba,
    cell: Rgba,
) -> [f32; 4] {
    let slots = gpu::background_constants(color, cell);
    let (s7, s8, s9) = (slots[7], slots[8], slots[9]);
    let (s10, s11, s12) = (slots[10], slots[11], slots[12]);
    let eye = (camera.screen.x + camera.screen.y) / camera.zoom * 0.5 * 0.5;
    let place = |parallax: f32, offset: [f32; 2], density: f32| {
        let slide = (eye + parallax) / eye - 1.0;
        [
            ((world.x - camera.center.x) * slide + world.x + offset[0]) * density,
            ((world.y - camera.center.y) * slide + world.y + offset[1]) * density,
        ]
    };
    let (angle1, angle2) = (time * s11[0] + 25.0, time * s12[0] + 25.0);
    let total = band(
        nearest(place(s9[0], [-100.0, 500.0], s7[3]), angle1),
        s8[0],
        s8[3],
        0.5 * s8[3] * s10[3],
    ) + band(
        nearest(place(s9[3], [310.0, -5463.0], s11[3]), angle2),
        s12[1],
        s10[0],
        0.5 * s7[0] * s10[0],
    ) + band(
        nearest(place(s11[1], [-4327.0, -43200.0], s8[1]), angle2),
        s9[1],
        s10[1],
        0.5 * s7[1] * s10[1],
    ) + band(
        nearest(place(s11[2], [34543.0, 987.0], s8[2]), angle2),
        s9[2],
        s10[2],
        0.5 * s7[2] * s10[2],
    );
    let cells = total * s12[2] * 0.25;
    let (from, to) = (slots[0], slots[6]);
    let mix = |k: usize| from[k] + (to[k] - from[k]) * cells;
    [
        mix(0),
        mix(1),
        mix(2),
        (to[3] * cells + from[3]).clamp(0.0, 1.0),
    ]
}

#[test]
fn the_background_program_read_from_the_game_is_what_the_window_shader_computes() {
    let (color, cell) = ([10, 40, 20, 255], [200, 255, 120, 255]);
    let mut seed = 777_u32;
    let mut next = || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as f32 / 16_777_216.0
    };
    let mut lit = 0;
    for (center, zoom, time) in [
        (Vec2::ZERO, 2.0_f32, 0.0_f32),
        (Vec2::new(300.0, -200.0), 0.5, 20.0),
        (Vec2::new(9000.0, 7000.0), 0.1, 357.25),
    ] {
        let camera = Camera::new(center, zoom, Vec2::new(1920.0, 1080.0));
        for _ in 0..400 {
            let world = camera.screen_to_world(Vec2::new(next() * 1920.0, next() * 1080.0));
            let game = gpu::background_cells(world, &camera, time, color, cell).expect("opaque");
            let copy = background_reference(world, &camera, time, color, cell);
            for k in 0..4 {
                assert!(
                    (game[k] - copy[k]).abs() * 255.0 < 1.5,
                    "{world:?} at zoom {zoom}: {game:?} against {copy:?}"
                );
            }
            lit += i32::from(game[0] > 0.06);
        }
    }
    assert!(lit > 200, "only {lit} points lie on a border");
}

#[test]
fn every_red_bloom_slot_holds_the_property_the_shader_names() {
    let json = include_str!("../../../../assets/game/materials/redAlgaeMat.json");
    let floats = material_floats(json);
    let slots = gpu::red_bloom_constants(0.25);
    assert_layer_slots(&slots[3..9], json);
    assert_eq!(slots[1][0], floats["_Fade"]);
    assert_eq!(slots[8][2], 0.25, "_Fill");
    assert_eq!(slots[8][3], floats["_stepification"]);
    assert_eq!(slots[9][0], floats["_pixelification"]);
    assert_eq!(slots[9][1], floats["_minFade"]);
}
