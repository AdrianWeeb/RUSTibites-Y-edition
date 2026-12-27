use super::{
    Raster, Rgba, Vec2, clamp_ortho_size, ortho_to_zoom, sample_bilinear, smooth_zoom, tinted,
    wheel_zoom_ratio, zoom_to_ortho,
};

#[test]
fn wheel_ratio_matches_game() {
    assert!((wheel_zoom_ratio(1.0, 1.0) - 0.1).abs() < 1e-6);
    assert!((wheel_zoom_ratio(-2.0, 1.0) + 0.2).abs() < 1e-6);
    // Game: camSize -= camSize * ratio; one notch at scrollSpeed 1 => 90%.
    let ortho = 120.0;
    assert!((ortho - ortho * wheel_zoom_ratio(1.0, 1.0) - 108.0).abs() < 1e-5);
}

#[test]
fn ortho_clamp_matches_game() {
    assert!((clamp_ortho_size(1.0, 500.0) - 5.0).abs() < 1e-6);
    assert!((clamp_ortho_size(10_000.0, 500.0) - 1_000.0).abs() < 1e-3);
    assert!((clamp_ortho_size(10_000.0, 100.0) - 250.0).abs() < 1e-3);
}

#[test]
fn smoothing_converges_and_is_frame_rate_independent() {
    let mut a = 1.0;
    for _ in 0..120 {
        a = smooth_zoom(a, 2.0, 1.0 / 120.0, 0.12);
    }
    let mut b = 1.0;
    for _ in 0..60 {
        b = smooth_zoom(b, 2.0, 1.0 / 60.0, 0.12);
    }
    assert!((a - 2.0).abs() < 2e-3, "120 Hz target reached: {a}");
    assert!((b - 2.0).abs() < 2e-3, "60 Hz target reached: {b}");
    assert!((a - b).abs() < 5e-3, "frame-rate independence: {a} vs {b}");
    assert!(smooth_zoom(1.0, 2.0, 0.0, 0.12) == 1.0);
}

#[test]
fn ortho_zoom_round_trip() {
    let z = ortho_to_zoom(12.0, 720.0);
    assert!((zoom_to_ortho(z, 720.0) - 12.0).abs() < 1e-4);
}

/// A raster of 48 x 36 pixels with a few translucent and opaque pixels already on it, so that a draw blends over something.
fn busy_raster() -> Raster<'static> {
    let mut raster = Raster::new(48, 36, 1.0, &[]);
    raster.clear_transparent();
    let mut seed = 12_345_u32;
    for pixel in &mut raster.pixels {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        *pixel = match seed >> 28 {
            0..=5 => [0, 0, 0, 0],
            6..=9 => [
                (seed >> 8) as u8,
                (seed >> 16) as u8,
                (seed >> 4) as u8,
                255,
            ],
            _ => [
                (seed >> 12) as u8,
                (seed >> 20) as u8,
                (seed >> 2) as u8,
                (seed >> 24) as u8 | 1,
            ],
        };
    }
    raster
}

/// What the per-pixel draws did before they were worked out per column and row: every pixel of the box through [`Raster::blend`].
#[allow(clippy::too_many_arguments)]
fn blit_one_by_one(
    raster: &mut Raster<'_>,
    texels: &[u8],
    width: u32,
    us: &[u32],
    vs: &[u32],
    xa: i64,
    ya: i64,
    tint: Rgba,
) {
    for (row, &v) in vs.iter().enumerate() {
        for (col, &u) in us.iter().enumerate() {
            let offset = ((v * width + u) * 4) as usize;
            let Some(pixel) = texels.get(offset..offset + 4) else {
                continue;
            };
            let alpha = (u32::from(pixel[3]) * u32::from(tint[3]) / 255) as u8;
            if alpha == 0 {
                continue;
            }
            let color = [
                (u32::from(pixel[0]) * u32::from(tint[0]) / 255) as u8,
                (u32::from(pixel[1]) * u32::from(tint[1]) / 255) as u8,
                (u32::from(pixel[2]) * u32::from(tint[2]) / 255) as u8,
                alpha,
            ];
            raster.blend(xa + col as i64, ya + row as i64, color);
        }
    }
}

#[test]
fn a_flat_fill_leaves_the_pixels_the_per_pixel_blend_leaves() {
    // Opaque, translucent and clear colours, boxes partly outside the image, with and without a clip.
    for clip in [None, Some([5_i64, 4, 40, 30])] {
        for color in [
            [10, 20, 30, 255],
            [200, 100, 50, 128],
            [90, 90, 90, 1],
            [7, 7, 7, 0],
        ] {
            for (x0, y0, x1, y1) in [
                (3_i64, 2_i64, 20_i64, 15_i64),
                (-7, -5, 30, 12),
                (30, 20, 60, 50),
                (10, 10, 10, 20),
                (0, 0, 48, 36),
            ] {
                let (mut fast, mut slow) = (busy_raster(), busy_raster());
                fast.clip = clip;
                slow.clip = clip;
                fast.fill_rect_px(x0, y0, x1, y1, color);
                for y in y0.max(0)..y1.min(36) {
                    for x in x0.max(0)..x1.min(48) {
                        slow.blend(x, y, color);
                    }
                }
                assert_eq!(
                    fast.pixels, slow.pixels,
                    "colour {color:?}, box {x0},{y0}..{x1},{y1}, clip {clip:?}"
                );
            }
        }
    }
}

#[test]
fn texel_draws_worked_out_per_column_leave_the_pixels_the_per_pixel_blend_leaves() {
    // A texture of one opaque colour (a panel's middle), of one translucent colour, of one clear colour and a busy one; the columns and rows
    // stretch it unevenly (some texels twice, some left out) over a box that is partly outside the image, with and without a clip and a tint.
    let (tw, th) = (8_u32, 6_u32);
    let busy: Vec<u8> = {
        let mut seed = 99_u32;
        (0..tw * th * 4)
            .map(|_| {
                seed = seed.wrapping_mul(22_695_477).wrapping_add(1);
                (seed >> 16) as u8
            })
            .collect()
    };
    let flat = |color: [u8; 4]| -> Vec<u8> { (0..tw * th).flat_map(|_| color).collect() };
    let textures = [
        flat([40, 40, 44, 255]),
        flat([200, 100, 50, 128]),
        flat([9, 9, 9, 0]),
        busy,
    ];
    let us: Vec<u32> = (0..21).map(|x| (x * tw / 21).min(tw - 1)).collect();
    let vs: Vec<u32> = (0..13).map(|y| (y * th / 13).min(th - 1)).collect();
    for clip in [None, Some([8_i64, 6, 30, 20])] {
        for tint in [
            [255, 255, 255, 255],
            [200, 150, 255, 128],
            [255, 255, 255, 0],
        ] {
            for (index, texels) in textures.iter().enumerate() {
                for (xa, ya) in [(4_i64, 3_i64), (35, 25), (0, 0)] {
                    let (mut fast, mut slow) = (busy_raster(), busy_raster());
                    fast.clip = clip;
                    slow.clip = clip;
                    // The box the draw covers, as the draws clip it first.
                    let (ax, ay, bx, by) =
                        fast.visible(xa, ya, xa + us.len() as i64, ya + vs.len() as i64);
                    if ax >= bx || ay >= by {
                        continue;
                    }
                    let columns = &us[(ax - xa) as usize..(bx - xa) as usize];
                    let rows = &vs[(ay - ya) as usize..(by - ya) as usize];
                    fast.blit_texels(texels, tw, columns, rows, ax, ay, tint);
                    blit_one_by_one(&mut slow, texels, tw, columns, rows, ax, ay, tint);
                    assert_eq!(
                        fast.pixels, slow.pixels,
                        "texture {index}, tint {tint:?}, at {xa},{ya}, clip {clip:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_filtered_draw_keeps_the_pixels_the_per_pixel_filter_gives() {
    // A 12 x 10 sprite with a middle block of one colour (columns 3..9, rows 3..7) in a border of other colours, like a nine-slice's.
    let (tw, th) = (12_u32, 10_u32);
    let mut texels = Vec::new();
    for y in 0..th {
        for x in 0..tw {
            let inside = (3..9).contains(&x) && (3..7).contains(&y);
            texels.extend_from_slice(&if inside {
                [40, 40, 44, 255]
            } else {
                [(x * 20) as u8, (y * 25) as u8, 200, 255 - (x * 7) as u8]
            });
        }
    }
    let source = crate::ui::UiTexture {
        width: tw,
        height: th,
        rgba: texels,
    };
    // The regions a nine-slice draws: the middle block, a border strip, the whole sprite.
    for region in [
        [3.0_f32, 3.0, 6.0, 4.0],
        [0.0, 3.0, 3.0, 4.0],
        [0.0, 0.0, 12.0, 10.0],
    ] {
        for tint in [[255, 255, 255, 255], [200, 150, 255, 128]] {
            for clip in [None, Some([6_i64, 5, 40, 28])] {
                for (pos, size) in [
                    (Vec2::new(4.3, 2.7), Vec2::new(30.0, 22.0)),
                    (Vec2::new(-5.0, -3.0), Vec2::new(60.0, 50.0)),
                    (Vec2::new(20.0, 10.0), Vec2::new(13.0, 11.0)),
                ] {
                    let (mut fast, mut slow) = (busy_raster(), busy_raster());
                    fast.clip = clip;
                    slow.clip = clip;
                    let (ax, ay, bx, by) = fast.visible(
                        pos.x.floor() as i64,
                        pos.y.floor() as i64,
                        (pos.x + size.x).ceil() as i64,
                        (pos.y + size.y).ceil() as i64,
                    );
                    if ax >= bx || ay >= by {
                        continue;
                    }
                    let us: Vec<f32> = (ax..bx)
                        .map(|x| {
                            region[0]
                                + ((x as f32 + 0.5 - pos.x) / size.x).clamp(0.0, 0.999) * region[2]
                        })
                        .collect();
                    let vs: Vec<f32> = (ay..by)
                        .map(|y| {
                            region[1]
                                + ((y as f32 + 0.5 - pos.y) / size.y).clamp(0.0, 0.999) * region[3]
                        })
                        .collect();
                    fast.blit_filtered(&source, region, &us, &vs, ax, ay, tint);
                    for (row, &v) in vs.iter().enumerate() {
                        for (col, &u) in us.iter().enumerate() {
                            let color = tinted(sample_bilinear(&source, u, v), tint);
                            if color[3] != 0 {
                                slow.blend(ax + col as i64, ay + row as i64, color);
                            }
                        }
                    }
                    assert_eq!(
                        fast.pixels, slow.pixels,
                        "region {region:?}, tint {tint:?}, clip {clip:?}, box {pos:?} {size:?}"
                    );
                }
            }
        }
    }
}

/// The blend as it was written before the opaque-destination shortcut (the general formula for every pixel).
fn blend_by_the_general_formula(dst: &mut Rgba, src: Rgba) {
    let src_alpha = u32::from(src[3]);
    if src_alpha == 0 {
        return;
    }
    let dst_alpha = u32::from(dst[3]);
    if dst_alpha == 0 || (src_alpha >= 255 && dst_alpha >= 255) {
        *dst = src;
        return;
    }
    let inv = 255 - src_alpha;
    let out_alpha = src_alpha + dst_alpha * inv / 255;
    if out_alpha == 0 {
        *dst = [0, 0, 0, 0];
        return;
    }
    for channel in 0..3 {
        let numerator =
            u32::from(src[channel]) * src_alpha * 255 + u32::from(dst[channel]) * dst_alpha * inv;
        dst[channel] = (numerator / (255 * out_alpha)).min(255) as u8;
    }
    dst[3] = out_alpha as u8;
}

#[test]
fn the_blend_over_an_opaque_pixel_is_the_general_formulas_result_for_every_alpha_and_colour() {
    use super::blend_over;
    let channels = [0_u8, 1, 2, 63, 127, 128, 200, 254, 255];
    for src_alpha in 0..=255_u8 {
        for dst_alpha in [255_u8, 254, 200, 128, 1, 0] {
            for &sr in &channels {
                for &dr in &channels {
                    let src = [sr, sr / 2 + 3, 255 - sr, src_alpha];
                    let (mut fast, mut general) = (
                        [dr, 255 - dr, dr / 3, dst_alpha],
                        [dr, 255 - dr, dr / 3, dst_alpha],
                    );
                    blend_over(&mut fast, src);
                    blend_by_the_general_formula(&mut general, src);
                    assert_eq!(
                        fast,
                        general,
                        "src {src:?} over {:?}",
                        [dr, 255 - dr, dr / 3, dst_alpha]
                    );
                }
            }
        }
    }
}

#[test]
fn a_picture_with_one_sample_a_pixel_comes_out_as_it_is() {
    let raster = busy_raster();
    let image = raster.finish(48, 36, 1);
    assert_eq!(
        (image.width, image.height, image.rgba.len()),
        (48, 36, 48 * 36 * 4)
    );
    assert_eq!(&image.rgba[..4], &raster.pixels[0]);
    assert_eq!(
        &image.rgba[(48 * 36 - 1) * 4..],
        &raster.pixels[48 * 36 - 1]
    );
    // Two samples each way average four pixels.
    let doubled = Raster::new(8, 8, 2.0, &[]);
    assert_eq!(doubled.finish(4, 4, 2).rgba.len(), 4 * 4 * 4);
}
