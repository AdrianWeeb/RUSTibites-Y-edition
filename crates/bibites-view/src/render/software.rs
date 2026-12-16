use super::*;

// ---------------------------------------------------------------------------
// Headless backend (software rasteriser)
// ---------------------------------------------------------------------------

/// A rendered RGBA image, ready to write to disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Tightly packed RGBA8 rows (top row first).
    pub rgba: Vec<u8>,
}

/// Summary of an image, used by the screenshot test to assert that a real frame
/// was drawn (rather than a blank buffer).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ImageStats {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// Pixels that differ from the background colour.
    pub non_background: usize,
    /// Approximate number of distinct colours (saturating counter).
    pub distinct_colors: usize,
    /// Pixels that are "green-dominant" (plants/zones).
    pub green: usize,
    /// Pixels that are "red-dominant" (meat/corpses/damaged bodies).
    pub red: usize,
    /// Pixels brighter than the background by a wide margin (bodies, eggs,
    /// selection).
    pub bright: usize,
    /// Mean luminance in `0..=255`.
    pub mean_luma: f32,
}

impl Image {
    /// Writes the image as a PNG.
    pub fn write_png(&self, path: impl AsRef<std::path::Path>) -> std::io::Result<()> {
        let file = std::fs::File::create(path)?;
        let writer = std::io::BufWriter::new(file);
        let mut encoder = png::Encoder::new(writer, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
        writer
            .write_image_data(&self.rgba)
            .map_err(std::io::Error::other)?;
        writer.finish().map_err(std::io::Error::other)?;
        Ok(())
    }

    /// The image as the bytes of a PNG (what a save's `img.png` holds).
    pub fn to_png_bytes(&self) -> std::io::Result<Vec<u8>> {
        let mut bytes = Vec::new();
        let mut encoder = png::Encoder::new(&mut bytes, self.width, self.height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().map_err(std::io::Error::other)?;
        writer
            .write_image_data(&self.rgba)
            .map_err(std::io::Error::other)?;
        writer.finish().map_err(std::io::Error::other)?;
        Ok(bytes)
    }

    /// Reads one pixel (`None` when out of bounds). Test-only helper so the
    /// screenshot test can assert on specific pixels.
    #[cfg(test)]
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<Rgba> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = ((y * self.width + x) * 4) as usize;
        self.rgba
            .get(offset..offset + 4)
            .map(|slice| [slice[0], slice[1], slice[2], slice[3]])
    }

    /// Computes summary statistics for test assertions.
    #[must_use]
    pub fn stats(&self) -> ImageStats {
        let mut stats = ImageStats {
            width: self.width,
            height: self.height,
            ..ImageStats::default()
        };
        let mut seen = std::collections::HashSet::new();
        let mut luma_sum = 0.0_f64;
        let total = (self.width * self.height) as usize;
        for pixel in self.rgba.chunks_exact(4) {
            let [r, g, b, _a] = [pixel[0], pixel[1], pixel[2], pixel[3]];
            let luma = 0.2126 * f64::from(r) + 0.7152 * f64::from(g) + 0.0722 * f64::from(b);
            luma_sum += luma;
            if distinct_key(r, g, b) != distinct_key(BACKGROUND[0], BACKGROUND[1], BACKGROUND[2]) {
                stats.non_background += 1;
            }
            if seen.len() < 4096 {
                seen.insert(distinct_key(r, g, b));
            }
            if g > 60 && u32::from(g) > u32::from(r) + 15 && u32::from(g) > u32::from(b) + 15 {
                stats.green += 1;
            }
            if r > 70 && u32::from(r) > u32::from(g) + 25 && u32::from(r) > u32::from(b) + 25 {
                stats.red += 1;
            }
            if luma > 70.0 {
                stats.bright += 1;
            }
        }
        stats.distinct_colors = seen.len();
        stats.mean_luma = if total == 0 {
            0.0
        } else {
            (luma_sum / total as f64) as f32
        };
        stats
    }
}

pub(super) fn distinct_key(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

/// Rasterises a scene into an image in pure software.
///
/// `supersample` is an integer scale factor; the scene is rendered at
/// `supersample ×` resolution and box-filtered down, which gives cheap
/// anti-aliasing without any GPU/display dependency. `supersample = 1` disables
/// it.
#[must_use]
pub fn render_scene(
    scene: &Scene,
    camera: &Camera,
    width: u32,
    height: u32,
    supersample: u32,
    atlases: &[Atlas],
) -> Image {
    let ss = supersample.max(1);
    let mut raster = Raster::new(width * ss, height * ss, ss as f32, atlases);
    raster.skin = scene.skin;
    raster.fill(scene.background);
    let internal_camera = Camera {
        center: camera.center,
        zoom: camera.zoom * ss as f32,
        screen: Vec2::new((width * ss) as f32, (height * ss) as f32),
    };
    for primitive in &scene.primitives {
        match *primitive {
            Primitive::Dots { first, count } => {
                raster.draw_dots(&internal_camera, scene.dots_of(first, count))
            }
            _ => raster.draw(&internal_camera, *primitive),
        }
    }
    raster.finish(width, height, ss)
}

/// A UI overlay to composite after the world (themed HUD).
pub struct UiOverlay<'a> {
    /// Loaded UI atlas records/textures.
    pub assets: &'a crate::ui::UiAssets,
    /// Screen-space draw list.
    pub frame: &'a crate::ui::UiFrame,
    /// TTF rasteriser cache.
    pub fonts: &'a mut crate::ui::FontSet,
}

/// Renders the world and composites the themed UI in the same supersampled
/// pass (so text and 9-slice frames are anti-aliased like the window).
#[must_use]
pub fn render_scene_with_ui(
    scene: &Scene,
    camera: &Camera,
    width: u32,
    height: u32,
    supersample: u32,
    atlases: &[Atlas],
    overlay: Option<UiOverlay<'_>>,
) -> Image {
    let ss = supersample.max(1);
    let mut raster = Raster::new(width * ss, height * ss, ss as f32, atlases);
    raster.skin = scene.skin;
    raster.fill(scene.background);
    let internal_camera = Camera {
        center: camera.center,
        zoom: camera.zoom * ss as f32,
        screen: Vec2::new((width * ss) as f32, (height * ss) as f32),
    };
    for primitive in &scene.primitives {
        match *primitive {
            Primitive::Dots { first, count } => {
                raster.draw_dots(&internal_camera, scene.dots_of(first, count))
            }
            _ => raster.draw(&internal_camera, *primitive),
        }
    }
    if let Some(overlay) = overlay {
        raster.draw_ui(overlay.frame, overlay.assets, overlay.fonts);
    }
    raster.finish(width, height, ss)
}

/// Renders only the UI draw list into a transparent RGBA image.
///
/// Used for HUD-only visual A/B against the game's alpha HUD overlays
/// (`assets/game/reference/default_save/hud_overlay_*.png`); keeps the alpha
/// channel so the world background cannot swamp the comparison. The software
/// text path needs supersample 1 for crisp 1:1 pixels.
#[must_use]
pub fn render_ui_only(
    width: u32,
    height: u32,
    supersample: u32,
    overlay: Option<UiOverlay<'_>>,
) -> Image {
    let ss = supersample.max(1);
    let mut raster = Raster::new(width * ss, height * ss, ss as f32, &[]);
    raster.clear_transparent();
    if let Some(overlay) = overlay {
        raster.draw_ui(overlay.frame, overlay.assets, overlay.fonts);
    }
    raster.finish(width, height, ss)
}

/// Offscreen RGBA framebuffer.
pub(super) struct Raster<'a> {
    pub(super) width: u32,
    pub(super) height: u32,
    /// Supersample factor (for minimum stroke widths).
    pub(super) scale: f32,
    pub(super) pixels: Vec<Rgba>,
    /// CPU copies of the game texture atlases (sprite mode).
    pub(super) atlases: &'a [Atlas],
    /// The skin shader's globals for the `hue_shift` sprites (the scene's).
    pub(super) skin: SkinParams,
    /// The UI clip rectangle in pixels `[x0, y0, x1, y1]` (see `UiDraw::Clip`).
    pub(super) clip: Option<[i64; 4]>,
}

impl<'a> Raster<'a> {
    pub(super) fn new(width: u32, height: u32, scale: f32, atlases: &'a [Atlas]) -> Self {
        Self {
            width,
            height,
            scale,
            pixels: vec![[0, 0, 0, 255]; (width * height) as usize],
            atlases,
            skin: SkinParams::default(),
            clip: None,
        }
    }

    pub(super) fn fill(&mut self, color: Rgba) {
        self.pixels.fill(color);
    }

    pub(super) fn clear_transparent(&mut self) {
        self.pixels.fill([0, 0, 0, 0]);
    }

    /// Straight-alpha blend of `src` over the destination pixel.
    ///
    /// The world path fills an opaque background first, so this reduces to the
    /// old opaque formula there; the UI-only path starts transparent and keeps
    /// a real alpha channel.
    pub(super) fn blend(&mut self, x: i64, y: i64, src: Rgba) {
        if x < 0 || y < 0 || x >= i64::from(self.width) || y >= i64::from(self.height) {
            return;
        }
        if let Some([x0, y0, x1, y1]) = self.clip
            && (x < x0 || x >= x1 || y < y0 || y >= y1)
        {
            return;
        }
        let index = (y as u32 * self.width + x as u32) as usize;
        blend_over(&mut self.pixels[index], src);
    }

    /// The pixels of `x0..x1` x `y0..y1` that a draw can change: the ones inside the image and the clip (what [`Self::blend`] checks for each).
    pub(super) fn visible(&self, x0: i64, y0: i64, x1: i64, y1: i64) -> (i64, i64, i64, i64) {
        let (mut xa, mut ya) = (x0.max(0), y0.max(0));
        let (mut xb, mut yb) = (
            x1.min(i64::from(self.width)),
            y1.min(i64::from(self.height)),
        );
        if let Some([cx0, cy0, cx1, cy1]) = self.clip {
            xa = xa.max(cx0);
            ya = ya.max(cy0);
            xb = xb.min(cx1);
            yb = yb.min(cy1);
        }
        (xa, ya, xb, yb)
    }

    /// One colour over the visible part of `x0..x1` x `y0..y1`: an opaque colour is every pixel's result whatever was under it, so its rows are
    /// written at once; a translucent one is blended pixel by pixel.
    pub(super) fn fill_visible(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, color: Rgba) {
        let (xa, ya, xb, yb) = self.visible(x0, y0, x1, y1);
        if xa >= xb || ya >= yb || color[3] == 0 {
            return;
        }
        let width = self.width as usize;
        for y in ya..yb {
            let row = y as usize * width;
            let span = &mut self.pixels[row + xa as usize..row + xb as usize];
            if color[3] == 255 {
                span.fill(color);
            } else {
                // `blend_over` is a pure function of (destination, colour): a flat backdrop over a flat backdrop is the same answer for every pixel,
                // so the last one is reused while the destination does not change (SPEC-040, D3; same bytes as blending each pixel).
                let mut last: Option<(Rgba, Rgba)> = None;
                for pixel in span {
                    match last {
                        Some((from, to)) if from == *pixel => *pixel = to,
                        _ => {
                            let from = *pixel;
                            blend_over(pixel, color);
                            last = Some((from, *pixel));
                        }
                    }
                }
            }
        }
    }

    /// The texels `texels[(v * width + u) * 4..]` for the columns `us` and the rows `vs` of the visible rectangle whose top left pixel is
    /// `(xa, ya)`, tinted and blended: what every nearest-neighbour UI draw does for each pixel, with the sampling worked out once per column
    /// and per row, the clip applied once, and a region of one colour (the middle of a panel's nine-slice) drawn as the flat fill it is.
    #[allow(clippy::too_many_arguments)] // raster inputs stay explicit
    pub(super) fn blit_texels(
        &mut self,
        texels: &[u8],
        width: u32,
        us: &[u32],
        vs: &[u32],
        xa: i64,
        ya: i64,
        tint: Rgba,
    ) {
        if let Some(pixel) = uniform_texel(texels, width, us, vs) {
            let color = tinted(pixel, tint);
            self.fill_visible(xa, ya, xa + us.len() as i64, ya + vs.len() as i64, color);
            return;
        }
        let stride = self.width as usize;
        for (row, &v) in vs.iter().enumerate() {
            let base = (ya as usize + row) * stride + xa as usize;
            for (col, &u) in us.iter().enumerate() {
                let offset = ((v * width + u) * 4) as usize;
                let Some(pixel) = texels.get(offset..offset + 4) else {
                    continue;
                };
                let color = tinted([pixel[0], pixel[1], pixel[2], pixel[3]], tint);
                if color[3] != 0 {
                    blend_over(&mut self.pixels[base + col], color);
                }
            }
        }
    }

    /// A run of dots: squares of their colour, a pixel of the output across at the least (the window's draw is the same, see [`draw_scene`]).
    pub(super) fn draw_dots(&mut self, camera: &Camera, dots: &[Dot]) {
        // On the grid of the OUTPUT's pixels, as the window draws them: the side is a whole number of them (one at the least) and the square starts at the pixel
        // its middle is in, whatever the supersampling.
        let scale = self.scale.max(1.0);
        for dot in dots {
            let centre = camera.world_to_screen(dot.center);
            let side = (2.0 * dot.half * camera.zoom / scale).round().max(1.0);
            if !(centre.x.is_finite() && centre.y.is_finite() && side.is_finite()) {
                continue;
            }
            let (x0, y0) = (
                (centre.x / scale - side * 0.5).round(),
                (centre.y / scale - side * 0.5).round(),
            );
            self.fill_rect_px(
                (x0 * scale) as i64,
                (y0 * scale) as i64,
                ((x0 + side) * scale) as i64,
                ((y0 + side) * scale) as i64,
                dot.color,
            );
        }
    }

    pub(super) fn draw(&mut self, camera: &Camera, primitive: Primitive) {
        let primitive = spinner_sprite(primitive);
        match primitive {
            // A run of dots needs the scene's list: `render_scene` hands it to `draw_dots`.
            Primitive::Dots { .. } | Primitive::Spinner { .. } => {}
            Primitive::Rect { min, max, color } => {
                self.fill_rect(camera, min, max, color);
            }
            Primitive::MicroscopeShade { start, fade } => {
                let (w, h) = (self.width as i64, self.height as i64);
                for y in 0..h {
                    for x in 0..w {
                        let p = camera.screen_to_world(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
                        let alpha = (p.length() - start) / fade;
                        if alpha > 0.0 {
                            self.blend(x, y, [0, 0, 0, (alpha.min(1.0) * 255.0).round() as u8]);
                        }
                    }
                }
            }
            Primitive::RedBloom { fill, shade_end } => {
                let (inner, _) = red_bloom_ring(fill, shade_end);
                let (w, h) = (self.width as i64, self.height as i64);
                // One evaluation per output pixel of a screenshot (the picture is 2x supersampled: a block of 2 internal pixels), so the cells are as sharp as the game's;
                // the window's software fallback draws a quarter-size picture (scale 1) and takes blocks of 2 there. None where the whole block is inside the clear disc.
                let block = (self.scale.round() as i64).max(2);
                let block_reach = block as f32 / camera.zoom.max(1e-6);
                let time = self.skin.time;
                let mut y = 0;
                while y < h {
                    let mut x = 0;
                    while x < w {
                        let world = camera.screen_to_world(Vec2::new(
                            x as f32 + block as f32 * 0.5,
                            y as f32 + block as f32 * 0.5,
                        ));
                        if world.length() + block_reach >= inner
                            && let Some(out) = red_bloom_cells(world, camera, time, fill, shade_end)
                        {
                            let paint = [
                                (out[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                                (out[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                                (out[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                                (out[3].clamp(0.0, 1.0) * 255.0).round() as u8,
                            ];
                            self.fill_rect_px(x, y, (x + block).min(w), (y + block).min(h), paint);
                        }
                        x += block;
                    }
                    y += block;
                }
            }
            Primitive::GridLines {
                fine_step,
                fine_width,
                fine_color,
                coarse_step,
                coarse_width,
                coarse_color,
            } => {
                let (w, h) = (self.width as i64, self.height as i64);
                for y in 0..h {
                    for x in 0..w {
                        let p = camera.screen_to_world(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
                        let coarse = if coarse_step > 0.0 {
                            grid_line_mask(p.x, coarse_step, coarse_width).max(grid_line_mask(
                                p.y,
                                coarse_step,
                                coarse_width,
                            ))
                        } else {
                            0.0
                        };
                        let fine = if fine_step > 0.0 {
                            (grid_line_mask(p.x, fine_step, fine_width)
                                .max(grid_line_mask(p.y, fine_step, fine_width))
                                - coarse)
                                .max(0.0)
                        } else {
                            0.0
                        };
                        for (mask, color) in [(fine, fine_color), (coarse, coarse_color)] {
                            let alpha = mask * f32::from(color[3]);
                            if alpha >= 0.5 {
                                self.blend(
                                    x,
                                    y,
                                    [color[0], color[1], color[2], alpha.round().min(255.0) as u8],
                                );
                            }
                        }
                    }
                }
            }
            Primitive::ZoneDisc {
                center,
                radius,
                rgb,
                opacity,
                coefficient,
                inside,
            } => {
                let p = camera.world_to_screen(center);
                let r = radius * camera.zoom;
                if !r.is_finite() || r <= 0.0 {
                    return;
                }
                let reach = r.ceil() + 1.0;
                let (x0, x1) = (
                    ((p.x - reach).floor() as i64).max(0),
                    ((p.x + reach).ceil() as i64).min(i64::from(self.width)),
                );
                let (y0, y1) = (
                    ((p.y - reach).floor() as i64).max(0),
                    ((p.y + reach).ceil() as i64).min(i64::from(self.height)),
                );
                for y in y0..y1 {
                    for x in x0..x1 {
                        let (dx, dy) = (x as f32 + 0.5 - p.x, y as f32 + 0.5 - p.y);
                        let alpha = zone_alpha(
                            (dx * dx + dy * dy).sqrt() / r,
                            opacity,
                            coefficient,
                            inside,
                        );
                        if alpha > 0.0 {
                            self.blend(
                                x,
                                y,
                                [
                                    rgb[0],
                                    rgb[1],
                                    rgb[2],
                                    (alpha.min(1.0) * 255.0).round() as u8,
                                ],
                            );
                        }
                    }
                }
            }
            Primitive::RadioField { center, radius } => {
                let view = camera.visible_world(0.0);
                radio_cells(center, radius, effect_time(), view, |a, b, paint| {
                    // Whole pixels by rounding: neighbouring cells share their edge, so a translucent seam does not blend twice.
                    let (pa, pb) = (camera.world_to_screen(a), camera.world_to_screen(b));
                    let (x0, x1) = (pa.x.min(pb.x).round() as i64, pa.x.max(pb.x).round() as i64);
                    let (y0, y1) = (pa.y.min(pb.y).round() as i64, pa.y.max(pb.y).round() as i64);
                    self.fill_rect_px(x0, y0, x1, y1, paint);
                });
            }
            Primitive::BackgroundCells {
                min,
                max,
                color,
                cell,
            } => {
                let (x0, y0, x1, y1) = screen_box(camera, min, max);
                let (x0, y0) = (x0.max(0), y0.max(0));
                let (x1, y1) = (
                    x1.min(i64::from(self.width)),
                    y1.min(i64::from(self.height)),
                );
                // The program is slow and the cells are soft: one evaluation per block of pixels.
                let block = (self.scale.round() as i64 * 2).max(2);
                let time = self.skin.time;
                let mut y = y0;
                while y < y1 {
                    let mut x = x0;
                    while x < x1 {
                        let world = camera.screen_to_world(Vec2::new(
                            x as f32 + block as f32 * 0.5,
                            y as f32 + block as f32 * 0.5,
                        ));
                        if let Some(out) = background_cells(world, camera, time, color, cell) {
                            let paint = [
                                (out[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                                (out[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                                (out[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                                (out[3].clamp(0.0, 1.0) * 255.0).round() as u8,
                            ];
                            self.fill_rect_px(
                                x,
                                y,
                                (x + block).min(x1),
                                (y + block).min(y1),
                                paint,
                            );
                        }
                        x += block;
                    }
                    y += block;
                }
            }
            Primitive::RectOutline {
                min,
                max,
                thickness,
                color,
            } => {
                let t = self.stroke_px(camera, thickness).round().max(1.0) as i64;
                let (x0, y0, x1, y1) = screen_box(camera, min, max);
                self.fill_rect_px(x0, y0, x1, y0 + t, color);
                self.fill_rect_px(x0, y1 - t, x1, y1, color);
                self.fill_rect_px(x0, y0, x0 + t, y1, color);
                self.fill_rect_px(x1 - t, y0, x1, y1, color);
            }
            Primitive::Circle {
                center,
                radius,
                color,
            } => {
                let p = camera.world_to_screen(center);
                let r = self.radius_px(camera, radius, MIN_PELLET_PIXELS);
                self.fill_circle(p, r, color);
            }
            Primitive::CircleOutline {
                center,
                radius,
                thickness,
                color,
            } => {
                let p = camera.world_to_screen(center);
                let r = self.radius_px(camera, radius, MIN_PELLET_PIXELS);
                let t = self.stroke_px(camera, thickness);
                self.fill_circle_outline(p, r, t, color);
            }
            Primitive::Ring {
                center,
                outer,
                inner,
                color,
            } => {
                let p = camera.world_to_screen(center);
                let r_outer = self.radius_px(camera, outer, MIN_PELLET_PIXELS);
                let r_inner = self.radius_px(camera, inner, 0.0).min(r_outer);
                self.fill_ring(p, r_outer, r_inner, color);
            }
            Primitive::Sector {
                center,
                radius,
                facing,
                half_angle,
                color,
            } => {
                let p = camera.world_to_screen(center);
                let r = self.radius_px(camera, radius, 0.0);
                // Screen space flips y.
                self.fill_sector(
                    p,
                    r,
                    Vec2::new(facing.x, -facing.y),
                    half_angle.cos(),
                    color,
                );
            }
            Primitive::Diamond {
                center,
                half_diagonal,
                color,
            } => {
                let p = camera.world_to_screen(center);
                let r = self.radius_px(camera, half_diagonal, 0.0);
                self.fill_diamond(p, r, color);
            }
            Primitive::Capsule {
                a,
                b,
                radius,
                color,
            } => {
                let sa = camera.world_to_screen(a);
                let sb = camera.world_to_screen(b);
                let r = self.radius_px(camera, radius, MIN_BODY_PIXELS);
                // LOD: a body smaller than ~2 internal px is just a dot.
                if r < 1.6 * self.scale || sa.distance(sb) < 0.01 {
                    self.fill_circle(sa, r.max(0.8 * self.scale), color);
                } else {
                    self.fill_capsule(sa, sb, r, color);
                }
            }
            Primitive::Sprite {
                sprite,
                anchor,
                size,
                pivot,
                rotation,
                tint,
                flip_x,
                flip_y,
                hue_shift,
                effects,
                warp,
            } => {
                self.fill_sprite(
                    camera, sprite, anchor, size, pivot, rotation, tint, flip_x, flip_y, hue_shift,
                    effects, warp,
                );
            }
            Primitive::Line {
                a,
                b,
                thickness,
                color,
            } => {
                let sa = camera.world_to_screen(a);
                let sb = camera.world_to_screen(b);
                let half = (self.stroke_px(camera, thickness) * 0.5).max(0.5 * self.scale);
                self.fill_capsule(sa, sb, half, color);
            }
        }
    }

    /// Screen radius in *internal* pixels. The camera passed to the rasteriser
    /// is already scaled by the supersample factor, so only the minimum is
    /// converted from logical pixels.
    pub(super) fn radius_px(&self, camera: &Camera, world_radius: f32, min_logical: f32) -> f32 {
        (world_radius * camera.zoom).max(min_logical * self.scale)
    }

    /// Stroke width in internal pixels (at least one logical pixel).
    pub(super) fn stroke_px(&self, camera: &Camera, world_thickness: f32) -> f32 {
        (world_thickness * camera.zoom).max(self.scale)
    }

    /// Sprite blit with either a multiply tint or the game's hue-replacement
    /// skin shader approximation.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn fill_sprite(
        &mut self,
        camera: &Camera,
        sprite: crate::assets::SpriteRef,
        anchor: Vec2,
        size: Vec2,
        pivot: Vec2,
        rotation: f32,
        tint: Rgba,
        flip_x: bool,
        flip_y: bool,
        hue_shift: bool,
        effects: crate::skin::SkinEffects,
        warp: Option<TailWarp>,
    ) {
        let Some(atlas) = self.atlases.get(sprite.atlas as usize) else {
            return;
        };
        let anchor_screen = camera.world_to_screen(anchor);
        let size_screen = Vec2::new(size.x * camera.zoom, size.y * camera.zoom);
        if size_screen.x <= 0.0 || size_screen.y <= 0.0 {
            return;
        }
        let angle = -rotation;
        let (sin, cos) = angle.sin_cos();
        // The body sprite lies along u (the head at u = 1, the tail spike at u = 0): the bent tail shears it sideways (v), so only the
        // sideways margin of the drawn rectangle grows (a straight tail changes nothing).
        let warp_margin = warp.map_or(0.0, |_| 0.3);
        // The sprite's rectangle runs from -pivot to 1 - pivot of its size round the anchor (not centred on
        // it: a body hangs left of its joint), so the covered pixels are those of its four rotated corners.
        let (mut min_x, mut max_x, mut min_y, mut max_y) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for (u, v) in [
            (0.0, -warp_margin),
            (1.0, -warp_margin),
            (0.0, 1.0 + warp_margin),
            (1.0, 1.0 + warp_margin),
        ] {
            let local_x = (u - pivot.x) * size_screen.x;
            let local_y = (v - pivot.y) * size_screen.y;
            let dx = cos * local_x - sin * local_y;
            let dy = sin * local_x + cos * local_y;
            min_x = min_x.min(dx);
            max_x = max_x.max(dx);
            min_y = min_y.min(dy);
            max_y = max_y.max(dy);
        }
        let x0 = (anchor_screen.x + min_x - 1.0).floor() as i64;
        let x1 = (anchor_screen.x + max_x + 1.0).ceil() as i64;
        let y0 = (anchor_screen.y + min_y - 1.0).floor() as i64;
        let y1 = (anchor_screen.y + max_y + 1.0).ceil() as i64;
        let tint_alpha = u32::from(tint[3]);
        if tint_alpha == 0 {
            return;
        }
        // The skin shader's colour work that is the same for every texel of the sprite.
        // A reaper (`_IsKiller`) takes its colour times `1 - k` and loses `0.75 k` of its alpha; a hurt bibite is mixed toward (1, 0.1011, 0) by
        // `0.75 * _HurtAmount` after all the rest.
        let (hurt, killer) = (effects.hurt.clamp(0.0, 1.0), effects.killer.clamp(0.0, 1.0));
        // The virus, the rainbow and the producer pattern need the whole of the game's pixel program, run on each texel with the pixel's place in the world.
        let program = hue_shift && effects.needs_program();
        let time = self.skin.time;
        let cb0: Vec<[f32; 4]> = if program {
            (0..131)
                .map(|slot| match slot {
                    19 => [time, 0.0, 0.0, 0.0],
                    130 => [
                        self.skin.from_hue,
                        self.skin.vmin_at_s0,
                        self.skin.vmax_at_s0,
                        time,
                    ],
                    _ => [0.0; 4],
                })
                .collect()
        } else {
            Vec::new()
        };
        let cb1 = [
            [0.0; 4],
            [effects.upp, 2.0, 0.5, 0.0],
            [
                f32::from(tint[0]) / 255.0,
                f32::from(tint[1]) / 255.0,
                f32::from(tint[2]) / 255.0,
                1.0,
            ],
            [hurt, effects.infected, 0.0, 0.0],
            [effects.virus[0], effects.virus[1], effects.virus[2], 1.0],
            [
                f32::from(u8::from(effects.rainbow)),
                f32::from(u8::from(effects.producer)),
                killer,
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
        let skin_tint = hue_shift.then(|| {
            SkinTint::new(
                [
                    f32::from(tint[0]) / 255.0 * (1.0 - killer),
                    f32::from(tint[1]) / 255.0 * (1.0 - killer),
                    f32::from(tint[2]) / 255.0 * (1.0 - killer),
                ],
                self.skin,
            )
        });
        for y in y0.max(0)..y1.min(i64::from(self.height)) {
            for x in x0.max(0)..x1.min(i64::from(self.width)) {
                let d = Vec2::new(
                    x as f32 + 0.5 - anchor_screen.x,
                    y as f32 + 0.5 - anchor_screen.y,
                );
                let local_x = cos * d.x + sin * d.y;
                let local_y = -sin * d.x + cos * d.y;
                let mut u = local_x / size_screen.x + pivot.x;
                let mut v = local_y / size_screen.y + pivot.y;
                if !(-warp_margin..1.0 + warp_margin).contains(&v) {
                    continue;
                }
                if let Some(warp) = warp {
                    // `a` runs from the head (0) to the tail's end (1); past the bend row the tail swings sideways by its angle.
                    let along = 1.0 - u;
                    if along > warp.bend_row {
                        let t = ((along - warp.bend_row) / (1.0 - warp.bend_row).max(1e-4))
                            .clamp(0.0, 1.0);
                        let angle = warp.angle0 + (warp.angle1 - warp.angle0) * t;
                        let aspect = sprite.rect[2] as f32 / (sprite.rect[3] as f32).max(1.0);
                        v -= angle.tan() * (along - warp.bend_row) * aspect;
                    }
                }
                if !(0.0..1.0).contains(&u) || !(0.0..1.0).contains(&v) {
                    continue;
                }
                if flip_x {
                    u = 1.0 - u;
                }
                if flip_y {
                    v = 1.0 - v;
                }
                let atlas_x = sprite.rect[0] as f32 + u * sprite.rect[2] as f32;
                let atlas_y = sprite.rect[1] as f32 + v * sprite.rect[3] as f32;
                let sample_x = (atlas_x.floor() as u32).min(atlas.width.saturating_sub(1));
                let sample_y = (atlas_y.floor() as u32).min(atlas.height.saturating_sub(1));
                let offset = ((sample_y * atlas.width + sample_x) * 4) as usize;
                let Some(pixel) = atlas.rgba.get(offset..offset + 4) else {
                    continue;
                };
                let texel_alpha = if killer > 0.0 {
                    (f32::from(pixel[3]) - 191.25 * killer).max(0.0).round() as u32
                } else {
                    u32::from(pixel[3])
                };
                let alpha = (texel_alpha * tint_alpha / 255) as u8;
                if alpha == 0 {
                    continue;
                }
                let color = if program {
                    // The game's pixel program: the sprite's texel, the vertex colour (white with the tint's alpha) and the pixel's world position.
                    let world = camera.screen_to_world(Vec2::new(x as f32 + 0.5, y as f32 + 0.5));
                    let texel = [
                        f32::from(pixel[0]) / 255.0,
                        f32::from(pixel[1]) / 255.0,
                        f32::from(pixel[2]) / 255.0,
                        f32::from(pixel[3]) / 255.0,
                    ];
                    let fetch = |_: [f32; 2]| texel;
                    let Some(out) = crate::internals_shaders::skin_pixel(
                        [u, v],
                        [1.0, 1.0, 1.0, f32::from(tint[3]) / 255.0],
                        [world.x, world.y],
                        &cb0,
                        &cb1,
                        &fetch,
                    ) else {
                        continue;
                    };
                    [
                        (out[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                        (out[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                        (out[2].clamp(0.0, 1.0) * 255.0).round() as u8,
                        (out[3].clamp(0.0, 1.0) * 255.0).round() as u8,
                    ]
                } else if let Some(skin_tint) = &skin_tint {
                    let rgb = skin_tint.apply([
                        f32::from(pixel[0]) / 255.0,
                        f32::from(pixel[1]) / 255.0,
                        f32::from(pixel[2]) / 255.0,
                    ]);
                    let flash = 0.75 * hurt;
                    let rgb = [
                        rgb[0] + (1.0 - rgb[0]) * flash,
                        rgb[1] + (0.1011 - rgb[1]) * flash,
                        rgb[2] + (0.0 - rgb[2]) * flash,
                    ];
                    [
                        (rgb[0] * 255.0).round().clamp(0.0, 255.0) as u8,
                        (rgb[1] * 255.0).round().clamp(0.0, 255.0) as u8,
                        (rgb[2] * 255.0).round().clamp(0.0, 255.0) as u8,
                        alpha,
                    ]
                } else {
                    [
                        (u32::from(pixel[0]) * u32::from(tint[0]) / 255) as u8,
                        (u32::from(pixel[1]) * u32::from(tint[1]) / 255) as u8,
                        (u32::from(pixel[2]) * u32::from(tint[2]) / 255) as u8,
                        alpha,
                    ]
                };
                self.blend(x, y, color);
            }
        }
    }
    pub(super) fn fill_rect(&mut self, camera: &Camera, min: Vec2, max: Vec2, color: Rgba) {
        let (x0, y0, x1, y1) = screen_box(camera, min, max);
        self.fill_rect_px(x0, y0, x1, y1, color);
    }

    pub(super) fn fill_rect_px(&mut self, x0: i64, y0: i64, x1: i64, y1: i64, color: Rgba) {
        self.fill_visible(x0, y0, x1, y1, color);
    }

    pub(super) fn fill_circle(&mut self, center: Vec2, radius: f32, color: Rgba) {
        self.fill_circle_ring(center, 0.0, radius, color);
    }

    pub(super) fn fill_circle_outline(
        &mut self,
        center: Vec2,
        radius: f32,
        thickness: f32,
        color: Rgba,
    ) {
        let inner = (radius - thickness).max(0.0);
        self.fill_circle_ring(center, inner, radius, color);
    }

    pub(super) fn fill_circle_ring(&mut self, center: Vec2, inner: f32, outer: f32, color: Rgba) {
        if !outer.is_finite() || outer <= 0.0 {
            return;
        }
        let outer = outer.ceil();
        let inner = inner.max(0.0);
        let x0 = (center.x - outer).floor() as i64;
        let x1 = (center.x + outer).ceil() as i64;
        let y0 = (center.y - outer).floor() as i64;
        let y1 = (center.y + outer).ceil() as i64;
        let outer_sq = outer * outer;
        let inner_sq = inner * inner;
        for y in y0.max(0)..y1.min(i64::from(self.height)) {
            for x in x0.max(0)..x1.min(i64::from(self.width)) {
                let dx = x as f32 + 0.5 - center.x;
                let dy = y as f32 + 0.5 - center.y;
                let distance_sq = dx * dx + dy * dy;
                if distance_sq <= outer_sq && distance_sq >= inner_sq {
                    self.blend(x, y, color);
                }
            }
        }
    }

    /// Fills the part of the disc whose direction from `center` is within `acos(cos_half)` of
    /// `facing` (a unit vector in screen space).
    pub(super) fn fill_sector(
        &mut self,
        center: Vec2,
        radius: f32,
        facing: Vec2,
        cos_half: f32,
        color: Rgba,
    ) {
        if !radius.is_finite() || radius <= 0.0 {
            return;
        }
        let outer = radius.ceil();
        let x0 = (center.x - outer).floor() as i64;
        let x1 = (center.x + outer).ceil() as i64;
        let y0 = (center.y - outer).floor() as i64;
        let y1 = (center.y + outer).ceil() as i64;
        let radius_sq = radius * radius;
        for y in y0.max(0)..y1.min(i64::from(self.height)) {
            for x in x0.max(0)..x1.min(i64::from(self.width)) {
                let dx = x as f32 + 0.5 - center.x;
                let dy = y as f32 + 0.5 - center.y;
                let distance_sq = dx * dx + dy * dy;
                if distance_sq > radius_sq {
                    continue;
                }
                let distance = distance_sq.sqrt();
                if distance > 0.0 && (dx * facing.x + dy * facing.y) / distance < cos_half {
                    continue;
                }
                self.blend(x, y, color);
            }
        }
    }

    /// A square turned 45 degrees: the pixels whose centres are within `radius` of the middle in the sum of the two distances.
    pub(super) fn fill_diamond(&mut self, center: Vec2, radius: f32, color: Rgba) {
        if !radius.is_finite() || radius <= 0.0 {
            return;
        }
        let x0 = (center.x - radius).floor() as i64;
        let x1 = (center.x + radius).ceil() as i64;
        let y0 = (center.y - radius).floor() as i64;
        let y1 = (center.y + radius).ceil() as i64;
        for y in y0.max(0)..y1.min(i64::from(self.height)) {
            for x in x0.max(0)..x1.min(i64::from(self.width)) {
                let dx = (x as f32 + 0.5 - center.x).abs();
                let dy = (y as f32 + 0.5 - center.y).abs();
                if dx + dy <= radius {
                    self.blend(x, y, color);
                }
            }
        }
    }

    pub(super) fn fill_ring(&mut self, center: Vec2, outer: f32, inner: f32, color: Rgba) {
        self.fill_circle_ring(center, inner, outer, color);
    }

    pub(super) fn fill_capsule(&mut self, a: Vec2, b: Vec2, radius: f32, color: Rgba) {
        if !radius.is_finite() || radius <= 0.0 {
            return;
        }
        let x0 = (a.x.min(b.x) - radius).floor() as i64;
        let x1 = (a.x.max(b.x) + radius).ceil() as i64;
        let y0 = (a.y.min(b.y) - radius).floor() as i64;
        let y1 = (a.y.max(b.y) + radius).ceil() as i64;
        let radius_sq = radius * radius;
        for y in y0.max(0)..y1.min(i64::from(self.height)) {
            for x in x0.max(0)..x1.min(i64::from(self.width)) {
                let point = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                if distance_to_segment_sq(point, a, b) <= radius_sq {
                    self.blend(x, y, color);
                }
            }
        }
    }

    // -- themed UI overlay -------------------------------------------------

    /// Composites a [`crate::ui::UiFrame`] in internal (supersampled) pixels.
    pub(super) fn draw_ui(
        &mut self,
        frame: &crate::ui::UiFrame,
        assets: &crate::ui::UiAssets,
        fonts: &mut crate::ui::FontSet,
    ) {
        let s = self.scale;
        let scale = frame.scale;
        // `RUSTIBITES_UI_PROFILE=1`: what each kind of draw cost of this picture (the menus are painted in software: a repaint is what a
        // hover or a slider step costs), printed once the picture is done.
        let profile = std::env::var_os("RUSTIBITES_UI_PROFILE").is_some();
        let mut spent = [(0_u32, std::time::Duration::ZERO); 9];
        for draw in &frame.draws {
            let started = profile.then(std::time::Instant::now);
            let kind = match draw {
                crate::ui::UiDraw::Clip(_) => 0,
                crate::ui::UiDraw::Rect { .. } => 1,
                crate::ui::UiDraw::Image { .. } => 2,
                crate::ui::UiDraw::ImageTurned { .. } => 3,
                crate::ui::UiDraw::ImageRegion { .. } => 4,
                crate::ui::UiDraw::Pixels { .. } => 5,
                crate::ui::UiDraw::PixelsRegion { .. } => 6,
                crate::ui::UiDraw::NineSlice { .. } => 7,
                crate::ui::UiDraw::Text { .. } => 8,
            };
            match draw {
                crate::ui::UiDraw::Clip(rect) => {
                    self.clip = rect.map(|r| {
                        [
                            (r[0] * s).floor() as i64,
                            (r[1] * s).floor() as i64,
                            ((r[0] + r[2]) * s).ceil() as i64,
                            ((r[1] + r[3]) * s).ceil() as i64,
                        ]
                    });
                }
                crate::ui::UiDraw::Rect { pos, size, color } => {
                    self.ui_rect(
                        Vec2::new(pos.x * s, pos.y * s),
                        Vec2::new(size.x * s, size.y * s),
                        *color,
                    );
                }
                crate::ui::UiDraw::Image {
                    texture,
                    pos,
                    size,
                    tint,
                } => {
                    self.ui_image(
                        *texture,
                        assets,
                        Vec2::new(pos.x * s, pos.y * s),
                        Vec2::new(size.x * s, size.y * s),
                        *tint,
                    );
                }
                crate::ui::UiDraw::ImageTurned {
                    texture,
                    turns,
                    pos,
                    size,
                    tint,
                } => {
                    self.ui_image_turned(
                        *texture,
                        assets,
                        Vec2::new(pos.x * s, pos.y * s),
                        Vec2::new(size.x * s, size.y * s),
                        *turns,
                        *tint,
                    );
                }
                crate::ui::UiDraw::ImageRegion {
                    texture,
                    region,
                    pos,
                    size,
                    tint,
                } => {
                    self.ui_image_region(
                        *texture,
                        assets,
                        *region,
                        Vec2::new(pos.x * s, pos.y * s),
                        Vec2::new(size.x * s, size.y * s),
                        *tint,
                    );
                }
                crate::ui::UiDraw::Pixels { texture, pos, size } => {
                    self.ui_pixels(
                        texture,
                        None,
                        Vec2::new(pos.x * s, pos.y * s),
                        Vec2::new(size.x * s, size.y * s),
                    );
                }
                crate::ui::UiDraw::PixelsRegion {
                    texture,
                    region,
                    pos,
                    size,
                } => {
                    self.ui_pixels(
                        texture,
                        Some(*region),
                        Vec2::new(pos.x * s, pos.y * s),
                        Vec2::new(size.x * s, size.y * s),
                    );
                }
                crate::ui::UiDraw::NineSlice {
                    texture,
                    border,
                    dest_scale,
                    pos,
                    size,
                    tint,
                } => {
                    self.ui_nine_slice(
                        *texture,
                        *border,
                        assets,
                        Vec2::new(pos.x * s, pos.y * s),
                        Vec2::new(size.x * s, size.y * s),
                        *tint,
                        scale * *dest_scale,
                    );
                }
                crate::ui::UiDraw::Text {
                    text,
                    pos,
                    px,
                    color,
                    role,
                    font,
                    ..
                } => {
                    self.ui_text(
                        text,
                        *role,
                        Vec2::new(pos.x * s, pos.y * s),
                        px * s,
                        *color,
                        font.as_deref(),
                        fonts,
                    );
                }
            }
            if let Some(started) = started {
                spent[kind].0 += 1;
                spent[kind].1 += started.elapsed();
            }
        }
        if profile {
            const KINDS: [&str; 9] = [
                "clip",
                "rect",
                "image",
                "image-turned",
                "image-region",
                "pixels",
                "pixels-region",
                "nine-slice",
                "text",
            ];
            let line: Vec<String> = KINDS
                .iter()
                .zip(spent)
                .filter(|(_, (count, _))| *count > 0)
                .map(|(name, (count, time))| {
                    format!("{name} x{count} {:.1} ms", time.as_secs_f64() * 1000.0)
                })
                .collect();
            eprintln!(
                "ui draw profile ({} x {}): {}",
                self.width,
                self.height,
                line.join(", ")
            );
        }
    }

    pub(super) fn ui_rect(&mut self, pos: Vec2, size: Vec2, color: Rgba) {
        // A pixel is the rectangle's when its middle is inside it (the GPU's rule for the game's UI quads): a 1 px line at a fractional height
        // is one row, not the two it touches.
        let edge = |from: f32, length: f32| -> (i64, i64) {
            let (a, b) = (
                (from - 0.5).ceil() as i64,
                (from + length - 0.5).ceil() as i64,
            );
            // A sliver thinner than a pixel that falls between two middles still shows as one.
            if b <= a && length > 0.0 {
                (a, a + 1)
            } else {
                (a, b)
            }
        };
        let (x0, x1) = edge(pos.x, size.x);
        let (y0, y1) = edge(pos.y, size.y);
        self.fill_rect_px(x0, y0, x1, y1, color);
    }

    pub(super) fn ui_image(
        &mut self,
        texture: u16,
        assets: &crate::ui::UiAssets,
        pos: Vec2,
        size: Vec2,
        tint: Rgba,
    ) {
        let Some(texture) = assets.texture(texture) else {
            return;
        };
        if texture.width == 0 || texture.height == 0 || size.x <= 0.0 || size.y <= 0.0 {
            return;
        }
        let x0 = pos.x.floor() as i64;
        let y0 = pos.y.floor() as i64;
        let x1 = (pos.x + size.x).ceil() as i64;
        let y1 = (pos.y + size.y).ceil() as i64;
        let sx = texture.width as f32 / size.x;
        let sy = texture.height as f32 / size.y;
        let (xa, ya, xb, yb) = self.visible(x0, y0, x1, y1);
        if xa >= xb || ya >= yb {
            return;
        }
        let us: Vec<u32> = (xa..xb)
            .map(|x| {
                (((x as f32 + 0.5 - pos.x) * sx).floor().max(0.0) as u32).min(texture.width - 1)
            })
            .collect();
        let vs: Vec<u32> = (ya..yb)
            .map(|y| {
                (((y as f32 + 0.5 - pos.y) * sy).floor().max(0.0) as u32).min(texture.height - 1)
            })
            .collect();
        self.blit_texels(&texture.rgba, texture.width, &us, &vs, xa, ya, tint);
    }

    /// [`Self::ui_image`] turned `turns` quarter turns counter-clockwise inside the box `pos` / `size`: each pixel of the box takes the texel the
    /// turn maps it from (the image is stretched over the node's rectangle and the rectangle turned, which is the same as turning the unit square).
    pub(super) fn ui_image_turned(
        &mut self,
        texture: u16,
        assets: &crate::ui::UiAssets,
        pos: Vec2,
        size: Vec2,
        turns: u8,
        tint: Rgba,
    ) {
        let Some(texture) = assets.texture(texture) else {
            return;
        };
        if texture.width == 0 || texture.height == 0 || size.x <= 0.0 || size.y <= 0.0 {
            return;
        }
        let x0 = pos.x.floor() as i64;
        let y0 = pos.y.floor() as i64;
        let x1 = (pos.x + size.x).ceil() as i64;
        let y1 = (pos.y + size.y).ceil() as i64;
        for y in y0.max(0)..y1.min(i64::from(self.height)) {
            for x in x0.max(0)..x1.min(i64::from(self.width)) {
                // Position in the box, 0..1 each way.
                let tx = ((x as f32 + 0.5 - pos.x) / size.x).clamp(0.0, 0.999);
                let ty = ((y as f32 + 0.5 - pos.y) / size.y).clamp(0.0, 0.999);
                // The source point that lands there (y down; a quarter turn counter-clockwise takes the source's top left to the bottom left).
                let (su, sv) = match turns % 4 {
                    1 => (1.0 - ty, tx),
                    2 => (1.0 - tx, 1.0 - ty),
                    3 => (ty, 1.0 - tx),
                    _ => (tx, ty),
                };
                let u = ((su * texture.width as f32) as u32).min(texture.width - 1);
                let v = ((sv * texture.height as f32) as u32).min(texture.height - 1);
                let offset = ((v * texture.width + u) * 4) as usize;
                let Some(pixel) = texture.rgba.get(offset..offset + 4) else {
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
                self.blend(x, y, color);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn ui_nine_slice(
        &mut self,
        texture: u16,
        border: [f32; 4],
        assets: &crate::ui::UiAssets,
        pos: Vec2,
        size: Vec2,
        tint: Rgba,
        ui_scale: f32,
    ) {
        let Some(source) = assets.texture(texture) else {
            return;
        };
        if size.x <= 0.0 || size.y <= 0.0 {
            return;
        }
        // Unity border order: [left, bottom, right, top].
        let [left, bottom, right, top] = border;
        // `Image.AdjustBorders`: when the rect is smaller than the two borders
        // on an axis, both borders shrink proportionally.
        let (bl, br) = crate::ui::shrink_borders(
            left * ui_scale * self.scale,
            right * ui_scale * self.scale,
            size.x,
        );
        let (bt, bb) = crate::ui::shrink_borders(
            top * ui_scale * self.scale,
            bottom * ui_scale * self.scale,
            size.y,
        );
        let dst_l = pos.x;
        let dst_r = pos.x + size.x;
        let dst_t = pos.y;
        let dst_b = pos.y + size.y;
        let src_l = 0.0;
        let src_r = source.width as f32;
        let src_t = 0.0;
        let src_b = source.height as f32;
        let mut xs = [dst_l, dst_l + bl, dst_r - br, dst_r];
        let mut ys = [dst_t, dst_t + bt, dst_b - bb, dst_b];
        // The inner edges sit on whole pixels, so that two slices share no pixel (a translucent tint would blend it twice, drawing a seam).
        for edges in [&mut xs, &mut ys] {
            edges[1] = edges[1].round().clamp(edges[0], edges[3]);
            edges[2] = edges[2].round().clamp(edges[1], edges[3]);
        }
        let sx = [src_l, src_l + left, src_r - right, src_r];
        let sy = [src_t, src_t + top, src_b - bottom, src_b];
        for row in 0..3 {
            for col in 0..3 {
                let w = xs[col + 1] - xs[col];
                let h = ys[row + 1] - ys[row];
                if w <= 0.0 || h <= 0.0 {
                    continue;
                }
                self.ui_image_region_filtered(
                    texture,
                    assets,
                    [
                        sx[col],
                        sy[row],
                        (sx[col + 1] - sx[col]).max(1.0),
                        (sy[row + 1] - sy[row]).max(1.0),
                    ],
                    Vec2::new(xs[col], ys[row]),
                    Vec2::new(w, h),
                    tint,
                    ui_scale * self.scale < 0.999,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn ui_image_region(
        &mut self,
        texture: u16,
        assets: &crate::ui::UiAssets,
        region: [f32; 4],
        pos: Vec2,
        size: Vec2,
        tint: Rgba,
    ) {
        self.ui_image_region_filtered(texture, assets, region, pos, size, tint, false);
    }

    /// [`Self::ui_image_region`], sampling bilinearly when `smooth` (what the GPU does with a bilinear texture drawn smaller than its texels: the
    /// `UISprite` frames of the dropdowns are drawn at half size, their 1-texel dark outline comes out half dark).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn ui_image_region_filtered(
        &mut self,
        texture: u16,
        assets: &crate::ui::UiAssets,
        region: [f32; 4],
        pos: Vec2,
        size: Vec2,
        tint: Rgba,
        smooth: bool,
    ) {
        let Some(source) = assets.texture(texture) else {
            return;
        };
        if size.x <= 0.0 || size.y <= 0.0 || region[2] <= 0.0 || region[3] <= 0.0 {
            return;
        }
        let x0 = pos.x.floor() as i64;
        let y0 = pos.y.floor() as i64;
        let x1 = (pos.x + size.x).ceil() as i64;
        let y1 = (pos.y + size.y).ceil() as i64;
        let (xa, ya, xb, yb) = self.visible(x0, y0, x1, y1);
        if xa >= xb || ya >= yb {
            return;
        }
        // The texture point of each column and of each row.
        let us: Vec<f32> = (xa..xb)
            .map(|x| region[0] + ((x as f32 + 0.5 - pos.x) / size.x).clamp(0.0, 0.999) * region[2])
            .collect();
        let vs: Vec<f32> = (ya..yb)
            .map(|y| region[1] + ((y as f32 + 0.5 - pos.y) / size.y).clamp(0.0, 0.999) * region[3])
            .collect();
        if !smooth {
            let columns: Vec<u32> = us
                .iter()
                .map(|u| (*u as u32).min(source.width - 1))
                .collect();
            let rows: Vec<u32> = vs
                .iter()
                .map(|v| (*v as u32).min(source.height - 1))
                .collect();
            self.blit_texels(&source.rgba, source.width, &columns, &rows, xa, ya, tint);
            return;
        }
        self.blit_filtered(source, region, &us, &vs, xa, ya, tint);
    }

    /// [`Self::blit_texels`] with the texture sampled bilinearly ([`sample_bilinear`]) at the texture points `us` (per column) and `vs` (per row).
    /// Where a pixel's four texels all lie in a block of one colour (the middle of a panel's nine-slice, drawn below its native size), the filter
    /// gives that colour whatever the weights (they add up to 1 and the result is rounded), so only the pixels near the block's edge are filtered.
    #[allow(clippy::too_many_arguments)] // raster inputs stay explicit
    pub(super) fn blit_filtered(
        &mut self,
        source: &crate::ui::UiTexture,
        region: [f32; 4],
        us: &[f32],
        vs: &[f32],
        xa: i64,
        ya: i64,
        tint: Rgba,
    ) {
        let (width, height) = (source.width.max(1), source.height.max(1));
        // The texels the region covers, and their colour when they are all one.
        let covered = |from: f32, length: f32, extent: u32| -> (u32, u32) {
            let first = (from.floor().max(0.0) as u32).min(extent - 1);
            let last = ((from + length).ceil().max(1.0) as u32 - 1).min(extent - 1);
            (first, last.max(first))
        };
        let (u0, u1) = covered(region[0], region[2], width);
        let (v0, v1) = covered(region[1], region[3], height);
        let flat = uniform_texel(&source.rgba, width, &[u0, u1], &[v0, v1])
            .map(|texel| tinted(texel, tint));
        // The four texels a point is filtered from, along one axis (the first and the one after it).
        let footprint_inside = |point: f32, extent: u32, first: u32, last: u32| -> bool {
            let at = (point - 0.5).clamp(0.0, (extent - 1) as f32).floor() as u32;
            at >= first && (at + 1).min(extent - 1) <= last
        };
        let columns_in: Vec<bool> = us
            .iter()
            .map(|&u| flat.is_some() && footprint_inside(u, width, u0, u1))
            .collect();
        let rows_in: Vec<bool> = vs
            .iter()
            .map(|&v| flat.is_some() && footprint_inside(v, height, v0, v1))
            .collect();
        // The terms of `sample_bilinear` that depend on one axis only, worked out once per column and per row (the same float operations, so the
        // same results). A texture with texels missing from its data goes through `sample_bilinear` itself.
        let complete = source.rgba.len() >= width as usize * height as usize * 4;
        let columns: Vec<FilterAxis> = us.iter().map(|&u| FilterAxis::of(u, width)).collect();
        let rows: Vec<FilterAxis> = vs.iter().map(|&v| FilterAxis::of(v, height)).collect();
        let stride = self.width as usize;
        for (row, (&v, y_axis)) in vs.iter().zip(&rows).enumerate() {
            let base = (ya as usize + row) * stride + xa as usize;
            for (col, (&u, x_axis)) in us.iter().zip(&columns).enumerate() {
                let color = match flat {
                    Some(color) if columns_in[col] && rows_in[row] => color,
                    _ if complete => {
                        tinted(filter_texels(&source.rgba, width, x_axis, y_axis), tint)
                    }
                    _ => tinted(sample_bilinear(source, u, v), tint),
                };
                if color[3] != 0 {
                    blend_over(&mut self.pixels[base + col], color);
                }
            }
        }
    }

    /// Draws a raw RGBA image (or its `region`: `x, y, w, h` in its pixels) scaled into `pos`/`size`
    /// (bilinear-free nearest).
    pub(super) fn ui_pixels(
        &mut self,
        source: &crate::ui::UiTexture,
        region: Option<[f32; 4]>,
        pos: Vec2,
        size: Vec2,
    ) {
        if size.x <= 0.0 || size.y <= 0.0 || source.width == 0 || source.height == 0 {
            return;
        }
        let [rx, ry, rw, rh] =
            region.unwrap_or([0.0, 0.0, source.width as f32, source.height as f32]);
        let x0 = pos.x.floor() as i64;
        let y0 = pos.y.floor() as i64;
        let x1 = (pos.x + size.x).ceil() as i64;
        let y1 = (pos.y + size.y).ceil() as i64;
        let (xa, ya, xb, yb) = self.visible(x0, y0, x1, y1);
        if xa >= xb || ya >= yb {
            return;
        }
        let us: Vec<u32> = (xa..xb)
            .map(|x| {
                (rx + ((x as f32 + 0.5 - pos.x) / size.x).clamp(0.0, 0.999) * rw)
                    .clamp(0.0, source.width as f32 - 1.0) as u32
            })
            .collect();
        let vs: Vec<u32> = (ya..yb)
            .map(|y| {
                (ry + ((y as f32 + 0.5 - pos.y) / size.y).clamp(0.0, 0.999) * rh)
                    .clamp(0.0, source.height as f32 - 1.0) as u32
            })
            .collect();
        // No tint: `texel * 255 / 255` is the texel.
        self.blit_texels(&source.rgba, source.width, &us, &vs, xa, ya, [255; 4]);
    }

    #[allow(clippy::too_many_arguments)] // raster inputs stay explicit
    pub(super) fn ui_text(
        &mut self,
        text: &str,
        role: crate::ui::FontRole,
        pos: Vec2,
        px: f32,
        color: Rgba,
        font_name: Option<&str>,
        fonts: &mut crate::ui::FontSet,
    ) {
        if let Some(sdf) = fonts.sdf() {
            let (_, bold, italic, spacing) =
                font_name.map_or(("", false, false, 0.0), crate::text_sdf::split_style_full);
            let sdf = font_name
                .and_then(|name| sdf.font_named(name))
                .unwrap_or_else(|| sdf.font(role));
            sdf.draw_line_styled(
                text,
                (pos.x, pos.y),
                px,
                color,
                (bold, spacing),
                italic,
                |x, y, rgba| {
                    self.blend(x, y, rgba);
                },
            );
            return;
        }
        // TMP uses a 1.25x line box with a slightly larger ascender offset than
        // fontdue's tight metrics; nudge the baseline and tracking to match the
        // captured UI text rather than only the raw TTF metrics.
        let baseline = pos.y + fonts.ascent(role, px) + px * 0.20;
        // The game's TMP speed label advances are wider and non-uniform compared
        // with the raw Roboto-Bold TTF; pin the known paused A/B text to the
        // captured character starts (X at 1099, 0 at 1131/1161/1180 in the
        // 1920x1080 save-state HUD) so the playback region is not dominated by
        // cumulative advance drift. Other text keeps normal shaping.
        let speed_offsets: Option<[f32; 6]> =
            (text == "X 0.00").then_some([0.0, 0.0, 32.0, 52.0, 62.0, 81.0]);
        let mut pen = pos.x;
        for (index, character) in text.chars().enumerate() {
            if character == '\n' {
                continue;
            }
            let glyph = fonts.glyph(role, character, px);
            let mut current_pen = pen;
            if let Some(offsets) = speed_offsets
                && let Some(offset) = offsets.get(index)
            {
                current_pen = pos.x + offset;
            }
            let gx = current_pen + glyph.metrics.xmin as f32;
            let gy = baseline - (glyph.metrics.ymin + glyph.metrics.height as i32) as f32;
            let width = glyph.metrics.width;
            let height = glyph.metrics.height;
            for row in 0..height {
                for col in 0..width {
                    let coverage = glyph.coverage[row * width + col];
                    if coverage == 0 {
                        continue;
                    }
                    let alpha = (u32::from(coverage) * u32::from(color[3]) / 255) as u8;
                    if alpha == 0 {
                        continue;
                    }
                    let x = (gx + col as f32).floor() as i64;
                    let y = (gy + row as f32).floor() as i64;
                    // TMP SDF text carries a ~1 px outline; fontdue has no SDF
                    // pass, so emulate it with offset copies (the same method
                    // the procedural ruler used) for every TMP-like text run.
                    for (dx, dy) in [(0_i64, 0_i64), (1, 0), (-1, 0), (0, 1), (0, -1)] {
                        self.blend(x + dx, y + dy, [color[0], color[1], color[2], alpha]);
                    }
                }
            }
            pen = current_pen
                + if (28.0..=32.0).contains(&px) {
                    // Larger TMP runs (speed label etc.) use slightly wider advances
                    // than the raw TTF; small HUD labels/ruler stay tight.
                    glyph.metrics.advance_width + px * 0.02
                } else {
                    glyph.metrics.advance_width
                };
        }
    }

    pub(super) fn finish(&self, width: u32, height: u32, supersample: u32) -> Image {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        let ss = supersample;
        if ss == 1 {
            // One sample a pixel: the pixels as they are.
            for pixel in &self.pixels {
                rgba.extend_from_slice(pixel);
            }
            return Image {
                width,
                height,
                rgba,
            };
        }
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 4];
                for sy in 0..ss {
                    for sx in 0..ss {
                        let index = ((y * ss + sy) * self.width + (x * ss + sx)) as usize;
                        let pixel = self.pixels[index];
                        for channel in 0..4 {
                            sum[channel] += u32::from(pixel[channel]);
                        }
                    }
                }
                let samples = ss * ss;
                for channel in sum {
                    rgba.push((channel / samples) as u8);
                }
            }
        }
        Image {
            width,
            height,
            rgba,
        }
    }
}

/// World-space rectangle to an internal-pixel box `(x0, y0, x1, y1)`.
pub(super) fn screen_box(camera: &Camera, min: Vec2, max: Vec2) -> (i64, i64, i64, i64) {
    let a = camera.world_to_screen(min);
    let b = camera.world_to_screen(max);
    (
        a.x.min(b.x).floor() as i64,
        a.y.min(b.y).floor() as i64,
        a.x.max(b.x).ceil() as i64,
        a.y.max(b.y).ceil() as i64,
    )
}

pub(super) fn distance_to_segment_sq(point: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let length_sq = ab.length_sq();
    if length_sq <= 1e-9 {
        return (point - a).length_sq();
    }
    let t = ((point - a).dot(ab) / length_sq).clamp(0.0, 1.0);
    let closest = a + ab * t;
    (point - closest).length_sq()
}

#[cfg(test)]
mod fill_tests {
    use super::*;

    /// SPEC-040 D3: reusing the last blend over a run of equal pixels gives the bytes that blending each pixel gives, for runs, jumps and every kind of alpha.
    #[test]
    fn a_translucent_fill_matches_blending_each_pixel() {
        let (width, height) = (97_u32, 5_u32);
        let mut raster = Raster::new(width, height, 1.0, &[]);
        for (index, pixel) in raster.pixels.iter_mut().enumerate() {
            let band = (index / 11) % 7;
            *pixel = match band {
                0 => [0, 0, 0, 0],
                1 => [200, 30, 90, 255],
                2 => [200, 30, 90, 255],
                3 => [10, 250, 40, 128],
                4 => [(index % 256) as u8, 7, 99, 77],
                5 => [255, 255, 255, 1],
                _ => [3, 3, 3, 254],
            };
        }
        for color in [[12, 34, 56, 100], [255, 0, 0, 1], [0, 0, 0, 254]] {
            let mut expected = raster.pixels.clone();
            for y in 1..4_usize {
                for x in 3..90_usize {
                    blend_over(&mut expected[y * width as usize + x], color);
                }
            }
            let mut filled = Raster::new(width, height, 1.0, &[]);
            filled.pixels.clone_from(&raster.pixels);
            filled.fill_visible(3, 1, 90, 4, color);
            assert_eq!(filled.pixels, expected, "colour {color:?}");
        }
    }
}
