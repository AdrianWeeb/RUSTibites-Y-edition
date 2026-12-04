use super::*;

/// Probe: the rectangles `hit_row` tests clicks against (`menu_button_rects`) and the buttons the title frame draws, at the sizes a window can be.
#[test]
fn the_title_buttons_hit_where_they_are_drawn_at_any_window_size() {
    let Ok(Some(runtime)) = RuntimeUi::discover() else {
        return;
    };
    let Ok(Some(ui)) = UiAssets::discover() else {
        return;
    };
    for (scale, (w, h)) in [1.0_f32, 0.5, 0.75, 1.15, 1.25, 1.5]
        .into_iter()
        .flat_map(|scale| {
            [
                (1280.0, 720.0),
                (1920.0, 1080.0),
                (2560.0, 1440.0),
                (2048.0, 1152.0),
                (1706.0, 960.0),
                (3840.0, 2160.0),
                (2560.0, 1080.0),
            ]
            .into_iter()
            .map(move |size| (scale, size))
        })
    {
        crate::ui::set_ui_scale_settings(true, 1.0, scale);
        eprintln!("ui scale {scale}");
        let frame = runtime
            .build_menu_frame(false, &ui, w, h, None)
            .expect("title frame");
        let hit_rects = runtime.menu_button_rects(w, h);
        assert_eq!(hit_rects.len(), 9);
        // The drawn buttons: the frame's hit rectangles that are button sized.
        let mut worst = 0.0_f32;
        for (pos, size) in &hit_rects {
            let centre = Vec2::new(pos.x + size.x / 2.0, pos.y + size.y / 2.0);
            // Some drawn hit rectangle must contain this centre and have about this size.
            let found = frame.hits.iter().any(|(_, p, s)| {
                centre.x >= p.x
                    && centre.x <= p.x + s.x
                    && centre.y >= p.y
                    && centre.y <= p.y + s.y
                    && (s.x - size.x).abs() < 2.0
                    && (s.y - size.y).abs() < 2.0
            });
            if !found {
                let nearest = frame
                    .hits
                    .iter()
                    .map(|(_, p, s)| ((p.x - pos.x).abs() + (p.y - pos.y).abs(), *p, *s))
                    .min_by(|a, b| a.0.total_cmp(&b.0));
                worst = worst.max(nearest.map_or(9999.0, |n| n.0));
                eprintln!(
                    "{w}x{h}: hit rect {pos:?} {size:?} has no drawn twin; nearest drawn {nearest:?}"
                );
            }
        }
        eprintln!("{w}x{h}: worst offset {worst}");
        // The drawn images (the buttons' sprites): is there one at each hit rectangle?
        let mut missing = 0;
        for (pos, size) in &hit_rects {
            let drawn = frame.draws.iter().any(|draw| match draw {
                UiDraw::NineSlice {
                    pos: p, size: s, ..
                }
                | UiDraw::Image {
                    pos: p, size: s, ..
                } => {
                    (p.x - pos.x).abs() < 3.0
                        && (p.y - pos.y).abs() < 3.0
                        && (s.x - size.x).abs() < 3.0
                        && (s.y - size.y).abs() < 3.0
                }
                _ => false,
            });
            if !drawn {
                missing += 1;
                if missing == 1 {
                    let mut near: Vec<_> = frame
                        .draws
                        .iter()
                        .filter_map(|draw| match draw {
                            UiDraw::NineSlice {
                                pos: p, size: s, ..
                            }
                            | UiDraw::Image {
                                pos: p, size: s, ..
                            } => Some(((p.y - pos.y).abs() + (s.y - size.y).abs() * 0.2, *p, *s)),
                            _ => None,
                        })
                        .collect();
                    near.sort_by(|a, b| a.0.total_cmp(&b.0));
                    let same_size: Vec<_> = frame
                        .draws
                        .iter()
                        .filter_map(|draw| match draw {
                            UiDraw::NineSlice {
                                pos: p, size: s, ..
                            }
                            | UiDraw::Image {
                                pos: p, size: s, ..
                            } if (s.x - size.x).abs() < 1.0 && (s.y - size.y).abs() < 1.0 => {
                                Some((*p, *s))
                            }
                            _ => None,
                        })
                        .collect();
                    eprintln!("   drawn images of the buttons' size: {same_size:?}");
                    eprintln!(
                        "   rect {pos:?} {size:?}; nearest drawn images {:?}",
                        &near[..near.len().min(3)]
                    );
                }
            }
        }
        eprintln!("{w}x{h}: {missing} of 9 hit rectangles have no drawn image at them");
        assert_eq!(
            missing, 0,
            "title buttons are drawn where they are clicked (UI scale {scale}, window {w}x{h})"
        );
        // And they are on the screen (at another UI scale the whole menu was shifted by the capture's half canvas, off it).
        // (The game's UI scales are 0.5 to 1.25: at more the panel is taller than the canvas.)
        assert!(
            scale > 1.25
                || hit_rects
                    .iter()
                    .all(|(pos, size)| pos.x >= 0.0 && pos.x + size.x <= w && pos.y >= 0.0),
            "title buttons on screen (UI scale {scale}, window {w}x{h}): {hit_rects:?}"
        );
    }
}

/// Probe: the title picture with the click rectangles drawn over it (`RUSTIBITES_PROBE_OUT` = a folder to write the PNGs to).
#[test]
fn the_title_picture_with_its_click_rectangles() {
    let Ok(out) = std::env::var("RUSTIBITES_PROBE_OUT") else {
        return;
    };
    let Ok(Some(runtime)) = RuntimeUi::discover() else {
        return;
    };
    let Ok(Some(ui)) = UiAssets::discover() else {
        return;
    };
    let Ok(mut fonts) = crate::ui::FontSet::load(&ui) else {
        return;
    };
    for (scale, w, h) in [
        (1.0_f32, 1920_u32, 1080_u32),
        (1.5, 1920, 1080),
        (0.75, 1920, 1080),
        (1.0, 2560, 1080),
    ] {
        crate::ui::set_ui_scale_settings(true, 1.0, scale);
        let sdf = fonts.sdf();
        let frame = runtime
            .build_menu_frame(false, &ui, w as f32, h as f32, sdf)
            .expect("frame");
        let rects = runtime.menu_button_rects(w as f32, h as f32);
        let overlay = crate::menu::menu_overlay(&ui, &frame, &mut fonts);
        let mut image = crate::render::render_ui_only(w, h, 1, Some(overlay));
        for (pos, size) in &rects {
            for x in (pos.x.max(0.0) as u32)..((pos.x + size.x).max(0.0) as u32).min(w) {
                for y in [pos.y, pos.y + size.y] {
                    if y >= 0.0 && (y as u32) < h {
                        let at = 4 * (y as usize * w as usize + x as usize);
                        image.rgba[at..at + 4].copy_from_slice(&[255, 0, 0, 255]);
                    }
                }
            }
        }
        let _ = image.write_png(format!("{out}/title_{scale}_{w}x{h}.png"));
        eprintln!(
            "{scale} {w}x{h}: rects {:?}",
            rects.iter().take(2).collect::<Vec<_>>()
        );
    }
    crate::ui::set_ui_scale_settings(true, 1.0, 1.0);
}

/// Probe: what one rebuild of the title menu's picture costs at a window's size (it runs on the window's thread at every hover change).
#[test]
fn the_title_menu_picture_costs_this_much_at_each_size() {
    let Ok(Some(runtime)) = RuntimeUi::discover() else {
        return;
    };
    let Ok(Some(ui)) = UiAssets::discover() else {
        return;
    };
    let Ok(mut fonts) = crate::ui::FontSet::load(&ui) else {
        return;
    };
    for (w, h) in [(1280_u32, 720_u32), (1920, 1080), (2560, 1440)] {
        let mut last = (0.0, 0.0);
        for _ in 0..4 {
            let started = std::time::Instant::now();
            let sdf = fonts.sdf();
            let frame = runtime
                .build_menu_frame(false, &ui, w as f32, h as f32, sdf)
                .expect("frame");
            let built = started.elapsed().as_secs_f64() * 1000.0;
            let overlay = crate::menu::menu_overlay(&ui, &frame, &mut fonts);
            let _ = crate::render::render_ui_only(w, h, 1, Some(overlay));
            last = (built, started.elapsed().as_secs_f64() * 1000.0);
        }
        eprintln!(
            "{w}x{h}: frame {:.0} ms, picture {:.0} ms in all",
            last.0, last.1
        );
    }
}
