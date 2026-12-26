use super::cell_layers::BACKGROUND_CELLS;
use super::*;

// ---------------------------------------------------------------------------
// Window backend (macroquad)
// ---------------------------------------------------------------------------

/// Uploads the CPU atlases to GPU textures for the interactive window.
///
/// Must be called with a live macroquad context (inside the window loop's
/// async main). Point filtering matches the game's `FilterMode.Point` sprites.
#[must_use]
pub fn upload_atlases(assets: Option<&GameAssets>) -> Vec<macroquad::prelude::Texture2D> {
    let Some(assets) = assets else {
        return Vec::new();
    };
    assets
        .atlases
        .iter()
        .map(|atlas| {
            let texture = macroquad::prelude::Texture2D::from_rgba8(
                atlas.width as u16,
                atlas.height as u16,
                &atlas.rgba,
            );
            texture.set_filter(macroquad::prelude::FilterMode::Nearest);
            texture
        })
        .collect()
}

/// Vertex shader of the hue material: macroquad's own (`color0` is a byte vector, hence `/ 255.0`), nothing more.
pub(super) const HUE_VERTEX_SHADER: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
attribute vec4 normal;

varying mediump vec2 uv;
varying mediump vec4 vcolor;
varying mediump vec2 v_effects;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
    vcolor = color0 / 255.0;
    v_effects = normal.xy;
}"#;

/// Fragment shader of the hue material: the game's skin shader (`crate::skin`) on the art texel and the tint. The tint is the
/// vertex colour (what the default pipeline would multiply with), so no uniform changes between sprites; `skin_params` are the
/// shader globals (`_FromHue`, `_VminAtS0`, `_VmaxAtS0`), set once per frame.
pub(super) const HUE_FRAGMENT_SHADER: &str = r#"#version 100
precision mediump float;

varying mediump vec2 uv;
varying mediump vec4 vcolor;
varying mediump vec2 v_effects;

uniform sampler2D Texture;
uniform vec3 skin_params;

vec3 rgb2hsv(vec3 c) {
    vec4 K = vec4(0.0, -1.0 / 3.0, 2.0 / 3.0, -1.0);
    vec4 p = mix(vec4(c.bg, K.wz), vec4(c.gb, K.xy), step(c.b, c.g));
    vec4 q = mix(vec4(p.xyw, c.r), vec4(c.r, p.yzx), step(p.x, c.r));
    float d = q.x - min(q.w, q.y);
    // No epsilon in a denominator: with `q.x + 1.0e-7` a pure black tint (q.x = 0, d = 0) is 0 / 1.0e-7 = 0 in the maths (and in the tests' replica), but in the
    // real window every texel of a pigments-1 bibite came out black (the game keeps its outline and arms grey) while a tint of 0.02 was right: what a card
    // does with that quotient (a lost epsilon makes it 0 / 0 = NaN) is not something a test can see. Zero saturation and hue are what the epsilon stood
    // for, so they are chosen outright.
    float hue = d > 0.0 ? abs(q.z + (q.w - q.y) / (6.0 * d)) : 0.0;
    float sat = q.x > 0.0 ? d / q.x : 0.0;
    return vec3(hue, sat, q.x);
}

vec3 hsv2rgb(vec3 c) {
    vec4 K = vec4(1.0, 2.0 / 3.0, 1.0 / 3.0, 3.0);
    vec3 p = abs(fract(c.xxx + K.xyz) * 6.0 - K.www);
    return c.z * mix(K.xxx, clamp(p - K.xxx, 0.0, 1.0), c.y);
}

void main() {
    vec4 tex = texture2D(Texture, uv);
    float alpha = tex.a - 0.75 * v_effects.y;
    if (tex.a <= 0.0 || vcolor.a <= 0.0 || alpha <= 0.0) {
        discard;
    }
    vec3 art = rgb2hsv(tex.rgb);
    vec3 color = rgb2hsv(vcolor.rgb * (1.0 - v_effects.y));
    float widened = skin_params.z + color.y * (1.0 - skin_params.z);
    float lifted = color.z * (widened - skin_params.y) + skin_params.y;
    float shade = clamp(lifted, min(widened, skin_params.y), max(widened, skin_params.y));
    vec3 hsv = vec3(art.x - skin_params.x + color.x, color.y * art.y, art.z * (1.0 - art.y * (1.0 - shade)));
    vec3 skin = hsv2rgb(hsv);
    skin = mix(skin, vec3(1.0, 0.1011, 0.0), 0.75 * v_effects.x);
    gl_FragColor = vec4(skin, alpha * vcolor.a);
}"#;

/// GPU material for the bibites' skin, eye and egg sprites: the game's skin shader maths ([`crate::skin`]), the same as the
/// software rasteriser's `hue_shift` path.
///
/// The extracted part art is one blue hue (0.549) with the shading in its saturation and value, so the default pipeline's
/// plain `art * tint` multiplication gives blue bibites whatever their genes ("the basic bibite looks blue": its light grey
/// body, saturation 0, needs the art's colour removed, not multiplied). The window therefore draws those sprites with this
/// material; the tint travels in the vertex colour, so the sprites of one atlas still go out in one batch.
///
/// `--screenshot` uses the software rasteriser, which has the same maths.
pub struct GpuHueMaterial {
    pub(super) material: macroquad::material::Material,
}

impl GpuHueMaterial {
    /// Compiles the GLSL hue material. Must be called with a live macroquad
    /// context (window path only); OpenGL backends only.
    pub fn load(params: SkinParams) -> Result<Self, String> {
        use macroquad::material::{MaterialParams, load_material};
        use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
        use macroquad::miniquad::{UniformDesc, UniformType};
        use macroquad::prelude::{PipelineParams, ShaderSource};

        let pipeline_params = PipelineParams {
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            )),
            ..Default::default()
        };
        let material = load_material(
            ShaderSource::Glsl {
                vertex: HUE_VERTEX_SHADER,
                fragment: HUE_FRAGMENT_SHADER,
            },
            MaterialParams {
                pipeline_params,
                uniforms: vec![UniformDesc::new("skin_params", UniformType::Float3)],
                ..Default::default()
            },
        )
        .map_err(|error| format!("GPU hue material failed: {error}"))?;
        let loaded = Self { material };
        loaded.set_params(params);
        Ok(loaded)
    }

    /// Sets the shader globals (`_FromHue`, `_VminAtS0`, `_VmaxAtS0`).
    pub fn set_params(&self, params: SkinParams) {
        self.material.set_uniform(
            "skin_params",
            [params.from_hue, params.vmin_at_s0, params.vmax_at_s0],
        );
    }
}

/// Builds the display-list primitive for one composed sprite.
pub(super) fn sprite_primitive(sprite: crate::sprites::SpriteInstance) -> Primitive {
    Primitive::Sprite {
        sprite: sprite.sprite,
        anchor: sprite.anchor,
        size: sprite.size,
        pivot: sprite.pivot,
        rotation: sprite.rotation,
        tint: sprite.tint,
        flip_x: sprite.flip_x,
        flip_y: sprite.flip_y,
        hue_shift: sprite.hue_shift,
        effects: sprite.effects,
        warp: sprite.warp,
    }
}

/// A [`Primitive::Spinner`] as the sprite it is at this moment.
pub(super) fn spinner_sprite(primitive: Primitive) -> Primitive {
    let Primitive::Spinner {
        sprite,
        anchor,
        size,
        pivot,
        tint,
        turns,
    } = primitive
    else {
        return primitive;
    };
    sprite_primitive(crate::sprites::SpriteInstance {
        sprite,
        anchor,
        size,
        pivot,
        rotation: effect_time() * turns * std::f32::consts::TAU,
        tint,
        flip_x: false,
        flip_y: false,
        hue_shift: false,
        effects: crate::skin::SkinEffects::NONE,
        warp: None,
    })
}

/// Reorders `primitives[first..]` so that the sprites that use the same atlas texture come one after the other (the other
/// primitives first, each group in its original order).
///
/// The window ends a batch of draw calls whenever the texture changes, and pellets of different sizes use different atlases and
/// alternate in the store's order: with 55,000 pellets in view that was 24,000 texture changes, 110 ms of draw calls per frame
/// (8 frames per second on a GTX 1660 SUPER); grouped, there is one batch per atlas. Pellets of one material that overlap
/// would swap places in the draw order only if their sprites were in different atlases.
pub(super) fn group_sprites_by_atlas(
    primitives: &mut [Primitive],
    first: usize,
    scratch: &mut Vec<Primitive>,
) {
    let start = first.min(primitives.len());
    let tail = &mut primitives[start..];
    // Nothing to do when the atlas never changes between neighbours.
    let mut last = None;
    let mut max_atlas = 0_usize;
    let mut switches = false;
    for primitive in tail.iter() {
        if let Primitive::Sprite { sprite, .. } | Primitive::Spinner { sprite, .. } = primitive {
            max_atlas = max_atlas.max(usize::from(sprite.atlas));
            switches |= last.is_some_and(|atlas| atlas != sprite.atlas);
            last = Some(sprite.atlas);
        }
    }
    if !switches || tail.is_empty() {
        return;
    }
    // Counting sort: bucket 0 holds everything that is not a sprite, bucket 1 + atlas the sprites of that atlas.
    let bucket = |primitive: &Primitive| match primitive {
        Primitive::Sprite { sprite, .. } | Primitive::Spinner { sprite, .. } => {
            1 + usize::from(sprite.atlas)
        }
        _ => 0,
    };
    let mut starts = vec![0_usize; max_atlas + 3];
    for primitive in tail.iter() {
        starts[bucket(primitive) + 1] += 1;
    }
    for index in 1..starts.len() {
        starts[index] += starts[index - 1];
    }
    scratch.clear();
    scratch.resize(tail.len(), tail[0]);
    for primitive in tail.iter() {
        let slot = &mut starts[bucket(primitive)];
        scratch[*slot] = *primitive;
        *slot += 1;
    }
    tail.copy_from_slice(scratch);
}

/// Whether the window draws a primitive with the hue material: the sprites that carry a skin, eye or egg tint
/// (`hue_shift`). Everything else (pellets, shapes, lines) uses the default material.
pub(super) fn wants_hue_material(primitive: &Primitive) -> bool {
    // A sprite with the virus, the rainbow or the producer pattern is drawn from a picture the software rasteriser makes with the game's whole pixel program.
    matches!(
        primitive,
        Primitive::Sprite {
            hue_shift: true,
            effects,
            ..
        } if !effects.needs_program()
    )
}

/// How the window paints a primitive (see [`painting_of`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Painting {
    /// From a picture the software rasteriser makes of the sprite: the picture is already coloured and goes out with the default material.
    Picture,
    /// With the hue material: a skin, eye or egg sprite straight from its sheet.
    HueMaterial,
    /// Without the hue material (a shader the driver did not take, or `--no-gpu-hue-shader`): a skin, eye or egg sprite from a copy of its cell of the sheet that the
    /// skin shader's maths has recoloured on the processor ([`draw_recoloured_sprite`]), drawn with the default material. Multiplied with the tint the blue art
    /// turns blue, and a black tint (the pigments at 1) turns the whole bibite black, the outline and the arms the game keeps grey included.
    Recoloured,
    /// With the default material.
    Default,
}

/// How the window paints `primitive`: special skins (virus, rainbow, producer: the game's whole pixel program) still need a rasterised picture. A large bent body
/// uses that picture only when the GPU hue material is unavailable; with the material it is drawn from a subdivided atlas mesh. Other `hue_shift` sprites use the
/// hue material, or, without it, a recoloured copy of their cell ([`Painting::Recoloured`]; without software atlases they are multiplied with their tint).
///
/// One decision for the material binding and the sprite itself: a finished picture drawn while the hue material was bound had its colour taken away again (its
/// white vertex colour is a saturation of 0), so a coloured body turned grey while its arms, mouth and eyes, which carry their own tint, kept theirs.
pub(super) fn painting_of(
    primitive: &Primitive,
    camera: &Camera,
    has_hue_material: bool,
    has_atlases: bool,
) -> Painting {
    if has_atlases && drawn_from_picture(primitive, camera, has_hue_material) {
        Painting::Picture
    } else if wants_hue_material(primitive) {
        match (has_hue_material, has_atlases) {
            (true, _) => Painting::HueMaterial,
            (false, true) => Painting::Recoloured,
            (false, false) => Painting::Default,
        }
    } else {
        Painting::Default
    }
}

pub(super) fn bind_painting_material(
    painting: Painting,
    material: Option<&GpuHueMaterial>,
    bound: &mut bool,
    skin: SkinParams,
) {
    use macroquad::material::{gl_use_default_material, gl_use_material};

    let Some(material) = material else {
        return;
    };
    let wants_hue = painting == Painting::HueMaterial;
    if wants_hue != *bound {
        if wants_hue {
            gl_use_material(&material.material);
            material.set_params(skin);
        } else {
            gl_use_default_material();
        }
        *bound = wants_hue;
    }
}

/// See [`painting_of`]: a sprite with a pixel-program skin, or a bent one that is more than 24 pixels across.
pub(super) fn drawn_from_picture(
    primitive: &Primitive,
    camera: &Camera,
    has_hue_material: bool,
) -> bool {
    let Primitive::Sprite {
        size,
        effects,
        warp,
        ..
    } = *primitive
    else {
        return false;
    };
    let bent_and_big = warp.is_some_and(|warp| warp.angle0.abs().max(warp.angle1.abs()) > 0.01)
        && size.x.max(size.y) * camera.zoom > 24.0;
    effects.needs_program() || (bent_and_big && !has_hue_material)
}

/// How far in from the border of its cell the window keeps the rectangle it samples for an atlas sprite, in screen pixels.
///
/// The window's surface is multisampled (`Conf` asks for `sample_count: 1` and the WGL pixel-format chooser takes the smallest multisampled format: 2x on
/// an NVIDIA card). A pixel on the edge of a sprite's quad whose centre lies outside the quad but one of whose samples lies inside runs the fragment
/// program with the texture coordinate extrapolated past the quad, by up to the distance of a sample from the pixel's centre (0.35 px at 2x, 0.4 at 4x, at
/// most 0.71 for any pattern), and the part sheets are packed cell against cell with art on the cells' borders: such a pixel showed the neighbouring cell's
/// texel at the coverage of its samples, a faint dotted line along the sprite's rectangle where the game and the software rasteriser (strict
/// texture-coordinate tests) draw nothing (measured in the real window: 48 such pixels in empty space round a bibite at 17.5 px per world unit without the
/// inset, none with it).
/// With the sampled rectangle kept this far inside the cell, the extrapolated coordinate stays in the sprite's own cell, whose edge texel is what the
/// software rasteriser shows there. The quad itself is not changed, so the silhouette and the pixels it covers are the same; the price is that the
/// texel boundaries inside the sprite move by less than this (the mapping is scaled by a fraction of a percent about the cell's middle).
///
/// `RUSTIBITES_SPRITE_INSET_PIXELS` overrides it (0 switches the inset off) to compare values in a real window (`tools/window_hairline_probe.ps1`).
pub(super) const SPRITE_INSET_PIXELS: f32 = 0.75;
/// The most the inset takes from a texel: a sprite shown at about a pixel per texel keeps its edge texels (an inset of half a texel would sample the
/// middle of the edge texel; more would make the outermost pixels read the second one).
pub(super) const SPRITE_INSET_MAX_TEXELS: f32 = 0.45;

/// [`SPRITE_INSET_PIXELS`], or the value of `RUSTIBITES_SPRITE_INSET_PIXELS` when it is set to a number.
pub(super) fn sprite_inset_pixels() -> f32 {
    static INSET: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *INSET.get_or_init(|| {
        std::env::var("RUSTIBITES_SPRITE_INSET_PIXELS")
            .ok()
            .and_then(|value| value.trim().parse::<f32>().ok())
            .filter(|value| value.is_finite() && *value >= 0.0)
            .unwrap_or(SPRITE_INSET_PIXELS)
    })
}

/// The rectangle of its atlas (`[x, y, width, height]` in texels) that the window samples for a sprite whose quad is `destination` pixels wide and
/// high: see [`inset_rect`].
pub(super) fn inset_sprite_source(rect: [u32; 4], destination: [f32; 2]) -> [f32; 4] {
    inset_rect(rect, destination, sprite_inset_pixels())
}

/// The sprite's own cell, inset by `inset_pixels` screen pixels on every side (at most [`SPRITE_INSET_MAX_TEXELS`] of a texel).
pub(super) fn inset_rect(rect: [u32; 4], destination: [f32; 2], inset_pixels: f32) -> [f32; 4] {
    let rect = rect.map(|value| value as f32);
    // The inset along one axis, in texels, for a cell `texels` wide shown `pixels` wide; a degenerate size leaves that axis alone.
    let inset = |texels: f32, pixels: f32| {
        if texels > 0.0 && pixels > 0.0 && pixels.is_finite() {
            (inset_pixels * texels / pixels).min(SPRITE_INSET_MAX_TEXELS)
        } else {
            0.0
        }
    };
    let (inset_x, inset_y) = (
        inset(rect[2], destination[0]),
        inset(rect[3], destination[1]),
    );
    [
        rect[0] + inset_x,
        rect[1] + inset_y,
        rect[2] - 2.0 * inset_x,
        rect[3] - 2.0 * inset_y,
    ]
}

/// The clock of the animated shaders that run on the game's `Time.time` (a paused world goes on animating: the game's time scale stays 1), in seconds:
/// the window sets it every frame; a screenshot has the 0 it starts with.
pub(super) static EFFECT_TIME: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// See [`EFFECT_TIME`].
pub fn set_effect_time(seconds: f32) {
    EFFECT_TIME.store(seconds.to_bits(), std::sync::atomic::Ordering::Relaxed);
}

/// See [`EFFECT_TIME`].
#[must_use]
pub fn effect_time() -> f32 {
    f32::from_bits(EFFECT_TIME.load(std::sync::atomic::Ordering::Relaxed))
}

/// `RadioArea`'s material (`Shader Graphs/radioZone`): the asset's wave period, animation speed, units per pixel and quantisation steps (`_size` is set
/// to the area's diameter by `RadioArea.UpdateProperties`, `_Color` to `RadioArea.color` (176, 255, 0, 128)).
pub(super) const RADIO_WAVE_PERIOD: f32 = 4.0;
/// See [`RADIO_WAVE_PERIOD`].
pub(super) const RADIO_ANIMATION_SPEED: f32 = 0.25;
/// World units per cell of the area's pixel grid (`_upp`).
pub(super) const RADIO_UPP: f32 = 5.0;
/// See [`RADIO_WAVE_PERIOD`].
pub(super) const RADIO_STEPS: f32 = 48.0;
/// Most cells one area draws in a frame; farther out the cells are smaller than a pixel and every few are drawn.
pub(super) const RADIO_MAX_CELLS: i64 = 40_000;

/// The cells of a radiation area inside `view` (world corners) that the game's pixel program draws: `emit(min, max, colour)` for each one that is not discarded,
/// the colour straight RGBA. The program only reads `floor(uv * cells)`, so a cell is one evaluation (at its middle); the picture is the pixel-art grid
/// of the game.
pub(super) fn radio_cells(
    center: Vec2,
    radius: f32,
    time: f32,
    view: (Vec2, Vec2),
    mut emit: impl FnMut(Vec2, Vec2, Rgba),
) {
    // The glow moves by 1 / 48 of an alpha at a time: the clock is kept to 30 steps a second and the cells of the last frames are kept, so a window at
    // 144 frames a second runs the program for a fifth of them (and a paused picture for none after the first).
    type RadioCells = Vec<(Vec2, Vec2, Rgba)>;
    thread_local! {
        static CACHE: std::cell::RefCell<Vec<(RadioKey, RadioCells)>> = const { std::cell::RefCell::new(Vec::new()) };
    }
    const RADIO_HZ: f32 = 30.0;
    let step = (time * RADIO_HZ).floor();
    let key = RadioKey {
        center: [center.x.to_bits(), center.y.to_bits()],
        radius: radius.to_bits(),
        step: step as i64,
        view: [
            view.0.x.to_bits(),
            view.0.y.to_bits(),
            view.1.x.to_bits(),
            view.1.y.to_bits(),
        ],
    };
    let hit = CACHE.with(|cache| {
        let cache = cache.borrow();
        cache
            .iter()
            .find(|(known, _)| *known == key)
            .is_some_and(|(_, cells)| {
                for &(a, b, rgba) in cells {
                    emit(a, b, rgba);
                }
                true
            })
    });
    if hit {
        return;
    }
    let mut cells = Vec::new();
    radio_cells_uncached(center, radius, step / RADIO_HZ, view, |a, b, rgba| {
        cells.push((a, b, rgba))
    });
    for &(a, b, rgba) in &cells {
        emit(a, b, rgba);
    }
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.len() >= 6 {
            cache.remove(0);
        }
        cache.push((key, cells));
    });
}

/// What a cached run of [`radio_cells`] is for.
#[derive(Clone, PartialEq)]
pub(super) struct RadioKey {
    pub(super) center: [u32; 2],
    pub(super) radius: u32,
    pub(super) step: i64,
    pub(super) view: [u32; 4],
}

/// [`radio_cells`] without the cache: one evaluation of the game's program per cell.
pub(super) fn radio_cells_uncached(
    center: Vec2,
    radius: f32,
    time: f32,
    view: (Vec2, Vec2),
    mut emit: impl FnMut(Vec2, Vec2, Rgba),
) {
    let size = 2.0 * radius;
    #[allow(clippy::neg_cmp_op_on_partial_ord)]
    if !(size > 0.0) {
        return;
    }
    let cells = size / RADIO_UPP;
    let origin = center - Vec2::new(radius, radius);
    let last = cells.ceil() as i64;
    let range = |lo: f32, hi: f32, from: f32| -> (i64, i64) {
        let a = (((lo - from) / size * cells).floor() as i64).max(0);
        let b = (((hi - from) / size * cells).ceil() as i64).min(last);
        (a, b)
    };
    let ((i0, i1), (j0, j1)) = (
        range(view.0.x, view.1.x, origin.x),
        range(view.0.y, view.1.y, origin.y),
    );
    if i1 <= i0 || j1 <= j0 {
        return;
    }
    // Far out each step of the loop covers several cells.
    let stride = (((i1 - i0) * (j1 - j0)) as f32 / RADIO_MAX_CELLS as f32)
        .sqrt()
        .ceil()
        .max(1.0) as i64;
    let mut cb0 = vec![[0.0f32; 4]; 131];
    cb0[130][0] = time;
    let f = |c: u8| f32::from(c) / 255.0;
    let cb1 = [
        [f(176), f(255), f(0), f(128)],
        [RADIO_WAVE_PERIOD, RADIO_ANIMATION_SPEED, size, RADIO_UPP],
        [RADIO_STEPS, 0.0, 0.0, 0.0],
    ];
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut j = j0;
    while j < j1 {
        let mut i = i0;
        while i < i1 {
            // The middle of the part of the step that lies on the quad (the last cell of a size that is not a whole number of cells is short).
            let middle = |i: i64| (i as f32 + 0.5 * (cells - i as f32).min(stride as f32)) / cells;
            let uv = [middle(i), middle(j)];
            if let Some(out) =
                crate::internals_shaders::radio_pixel(uv, [1.0; 4], &cb0, &cb1, &|_| [1.0; 4])
                && out[3] > 0.0
            {
                let corner = |i: i64, j: i64| {
                    origin
                        + Vec2::new(
                            (i as f32).min(cells) / cells * size,
                            (j as f32).min(cells) / cells * size,
                        )
                };
                emit(
                    corner(i, j),
                    corner(i + stride, j + stride),
                    [byte(out[0]), byte(out[1]), byte(out[2]), byte(out[3])],
                );
            }
            i += stride;
        }
        j += stride;
    }
}

/// The material constants of the background program (`UnityPerMaterial` of `Shader Graphs/background`), in the shader's own order, with its grid switched off
/// (the grid is drawn apart, see [`GRID_FRAGMENT_SHADER`]).
pub(super) fn background_constants(color: Rgba, cell: Rgba) -> [[f32; 4]; 13] {
    let unit = |rgba: Rgba| rgba.map(|channel| f32::from(channel) / 255.0);
    let [s7, s8, s9, s10, s11, s12] = BACKGROUND_CELLS.slots([1.0, 0.0]);
    [
        // _Color
        unit(color),
        // _LineWidth, _LineWidth2
        [1.5, 3.0, 0.0, 0.0],
        // _LineColor, _LineColor2 (clear)
        [1.0, 1.0, 1.0, 0.0],
        [1.0, 1.0, 1.0, 0.0],
        // _LineStep, _LineStep2, _LineFuziness, _showGrid
        [100.0, 1000.0, 0.1, 0.0],
        // _LineAlpha, _LineAlpha2
        [0.0, 0.0, 0.0, 0.0],
        // _CellColor
        unit(cell),
        // the four layers; the last slot ends with _ShowTexture
        s7,
        s8,
        s9,
        s10,
        s11,
        s12,
    ]
}

/// The experimental background at a world point: the game's own pixel program with the values of `backgroundMat` ([`background_constants`]). The globals
/// it reads are, by the shader's names, `_TimeParameters` (`cb0[19]`), `_WorldSpaceCameraPos` (`cb0[21]`) and `unity_OrthoParams` (`cb0[25]`, the half
/// width and half height of the view in world units).
pub(super) fn background_cells(
    world: Vec2,
    camera: &Camera,
    time: f32,
    color: Rgba,
    cell: Rgba,
) -> Option<[f32; 4]> {
    let half = Vec2::new(
        camera.screen.x / camera.zoom * 0.5,
        camera.screen.y / camera.zoom * 0.5,
    );
    let cb0: Vec<[f32; 4]> = (0..26)
        .map(|slot| match slot {
            19 => [time, 0.0, 0.0, 0.0],
            21 => [camera.center.x, camera.center.y, 0.0, 0.0],
            25 => [half.x, half.y, 0.0, 0.0],
            _ => [0.0; 4],
        })
        .collect();
    crate::internals_shaders::bg_pixel(
        [0.5, 0.5],
        [1.0; 4],
        [world.x, world.y],
        &cb0,
        &background_constants(color, cell),
        &|_| [1.0; 4],
    )
}

/// Where the Red Death bloom is, from the program's own ring maths (`Shader Graphs/algeaBloom`): `(inner, outer)` radii in world units. The bloom is clear
/// inside `inner`, fades in up to `outer` and is solid beyond. `shade_end` is `_ShadeEnd`, the global the program's ring reads (1.5 x the simulation size + 1000;
/// fitted to the original game's pictures: its opacity by radius at fills 0.5 and 0.9 follows it exactly). At `_Fill` 0 the ring lies from `shade_end` to
/// `shade_end + 1000`, behind the shade's opaque part; as the fill grows the outer edge falls to `(1 - fill) x (width + shade_end)` and the fade narrows
/// from the fade distance to `_minFade`.
pub(super) fn red_bloom_ring(fill: f32, shade_end: f32) -> (f32, f32) {
    const FADE: f32 = 1000.0;
    const MIN_FADE: f32 = 10.0;
    let width = fill * fill * MIN_FADE + (1.0 - fill * fill) * FADE;
    let outer = (1.0 - fill) * (width + shade_end);
    (outer - width, outer)
}

/// The Red Death bloom at a world point: the game's pixel program (`algea_pixel`, `Shader Graphs/algeaBloom`) with the material's values (`redAlgaeMat`, sharedassets2)
/// and the camera globals the program reads (`cb0[19]` the time, `cb0[21]` the camera's place, `cb0[25]` the orthographic half sizes, `cb0[130].y` `_ShadeStart`).
/// The material's constants sit in the order the compiled program reads them: `_Color`, `_Fade`, `_CellColor`, then the smooths, densities, sizes,
/// thicknesses and parallax amounts of the cells, then `_cellSpeed1`, `_cellSpeed2`, `_Fill`, `_stepification`, `_pixelification` and `_minFade`. The four
/// components of each per-cell slot hold cells 3, 4, 1 and 2 (found by fitting the program's picture to the original game's, a world at several zooms and
/// places: of the 24 orders this one's red coverage, contrast and cell size match every view; the property order 1, 2, 3, 4 gave a fifth too little red and
/// cells that were too smooth). `None` where the program discards (no bloom).
pub(super) fn red_bloom_cells(
    world: Vec2,
    camera: &Camera,
    time: f32,
    fill: f32,
    shade_end: f32,
) -> Option<[f32; 4]> {
    let half = Vec2::new(
        camera.screen.x / camera.zoom * 0.5,
        camera.screen.y / camera.zoom * 0.5,
    );
    let cb0: Vec<[f32; 4]> = (0..131)
        .map(|slot| match slot {
            19 => [time, 0.0, 0.0, 0.0],
            21 => [camera.center.x, camera.center.y, 0.0, 0.0],
            25 => [half.x, half.y, 0.0, 0.0],
            130 => [0.0, shade_end, 0.0, 0.0],
            _ => [0.0; 4],
        })
        .collect();
    let cb1 = [
        [0.278_431_4, 0.0, 0.211_764_71, 1.0],
        [1000.0, 0.0, 0.0, 0.0],
        [1.0, 0.0, 0.166_115_76, 1.0],
        [1.26, 1.6, 1.31, 0.87],
        [0.0075, 0.01, 0.01, 0.01],
        [0.2, 0.6, 0.4, 0.2],
        [0.2, 0.5, 0.3, 0.2],
        [50.0, 100.0, -10.0, 10.0],
        [0.25, 0.15, fill, 16.0],
        [1.0, 10.0, 0.0, 0.0],
    ];
    crate::internals_shaders::algea_pixel(
        [0.5, 0.5],
        [1.0; 4],
        [world.x, world.y, 0.0],
        &cb0,
        &cb1,
        &|_| [1.0; 4],
    )
}

/// Draws the grid with the GPU material (see [`GRID_FRAGMENT_SHADER`]): one quad over the window, the shader's maths at every pixel.
pub(super) fn draw_grid_gpu(
    material: &macroquad::material::Material,
    camera: &Camera,
    primitive: Primitive,
) {
    use macroquad::material::{gl_use_default_material, gl_use_material};
    use macroquad::prelude::{WHITE, draw_rectangle};
    let Primitive::GridLines {
        fine_step,
        fine_width,
        fine_color,
        coarse_step,
        coarse_width,
        coarse_color,
    } = primitive
    else {
        return;
    };
    // Both sets faded out (the camera is too far for them): nothing to draw.
    if (fine_color[3] == 0 || fine_step <= 0.0) && (coarse_color[3] == 0 || coarse_step <= 0.0) {
        return;
    }
    let unit = |color: Rgba| {
        [
            f32::from(color[0]) / 255.0,
            f32::from(color[1]) / 255.0,
            f32::from(color[2]) / 255.0,
            f32::from(color[3]) / 255.0,
        ]
    };
    gl_use_material(material);
    // `_LineFuziness` is 0.1 in the game's material.
    material.set_uniform(
        "grid_cam",
        [camera.center.x, camera.center.y, camera.zoom, 0.1],
    );
    material.set_uniform(
        "grid_size",
        [camera.screen.x, camera.screen.y, fine_step, coarse_step],
    );
    material.set_uniform("grid_width", [fine_width, coarse_width]);
    material.set_uniform("grid_fine", unit(fine_color));
    material.set_uniform("grid_coarse", unit(coarse_color));
    draw_rectangle(0.0, 0.0, camera.screen.x, camera.screen.y, WHITE);
    gl_use_default_material();
}

/// Draws the Red Death bloom in the window: with the GPU material one quad over the window runs the program at every pixel; without it the program runs at a quarter of
/// the resolution (software) and the picture is stretched, like the background cells.
pub(super) fn draw_red_bloom(
    camera: &Camera,
    time: f32,
    fill: f32,
    shade_end: f32,
    gpu: Option<&GpuZoneMaterial>,
) {
    use macroquad::prelude::{DrawTextureParams, FilterMode, Texture2D, WHITE, draw_texture_ex};
    // Nothing of the bloom is on the screen while the whole view lies inside its clear disc.
    let corner = Vec2::new(camera.screen.x * 0.5, camera.screen.y * 0.5) / camera.zoom;
    if camera.center.length() + corner.length() < red_bloom_ring(fill, shade_end).0 {
        return;
    }
    if let Some(bloom) = gpu.and_then(|gpu| gpu.bloom.as_ref()) {
        use macroquad::material::{gl_use_default_material, gl_use_material};
        use macroquad::prelude::draw_rectangle;
        gl_use_material(&bloom.material);
        bloom.material.set_texture("hash_a", bloom.hash_a.clone());
        bloom.material.set_texture("hash_b", bloom.hash_b.clone());
        bloom.material.set_uniform(
            "bloom_cam",
            [camera.center.x, camera.center.y, camera.zoom, time],
        );
        bloom.material.set_uniform(
            "bloom_size",
            [camera.screen.x, camera.screen.y, shade_end, fill],
        );
        draw_rectangle(0.0, 0.0, camera.screen.x, camera.screen.y, WHITE);
        gl_use_default_material();
        return;
    }
    let (w, h) = (
        (camera.screen.x / 4.0).ceil().max(1.0),
        (camera.screen.y / 4.0).ceil().max(1.0),
    );
    let mini = Camera {
        center: camera.center,
        zoom: camera.zoom / 4.0,
        screen: Vec2::new(w, h),
    };
    let mut scene = Scene::new();
    scene.background = [0, 0, 0, 0];
    scene.skin.time = time;
    scene.push(Primitive::RedBloom { fill, shade_end });
    let image = render_scene(&scene, &mini, w as u32, h as u32, 1, &[]);
    let texture = Texture2D::from_rgba8(w as u16, h as u16, &image.rgba);
    texture.set_filter(FilterMode::Linear);
    draw_texture_ex(
        &texture,
        0.0,
        0.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(macroquad::prelude::vec2(camera.screen.x, camera.screen.y)),
            ..Default::default()
        },
    );
}

/// Draws the microscope shade in the window: the ring is computed at a quarter of the resolution and stretched (it is a smooth gradient).
pub(super) fn draw_microscope_shade(
    camera: &Camera,
    start: f32,
    fade: f32,
    gpu: Option<&GpuZoneMaterial>,
) {
    use macroquad::prelude::{DrawTextureParams, FilterMode, Texture2D, WHITE, draw_texture_ex};
    // Nothing of the shade is on the screen while the whole view lies inside the circle.
    let corner = Vec2::new(camera.screen.x * 0.5, camera.screen.y * 0.5) / camera.zoom;
    if (camera.center.length() + corner.length()) < start {
        return;
    }
    // The GPU draws it: one quad over the window, the shader's maths per pixel (see `GpuZoneMaterial`).
    if let Some(shade) = gpu.and_then(|gpu| gpu.shade.as_ref()) {
        use macroquad::material::{gl_use_default_material, gl_use_material};
        gl_use_material(shade);
        shade.set_uniform(
            "shade_cam",
            [camera.center.x, camera.center.y, camera.zoom, start],
        );
        shade.set_uniform("shade_size", [camera.screen.x, camera.screen.y, fade]);
        macroquad::prelude::draw_rectangle(0.0, 0.0, camera.screen.x, camera.screen.y, WHITE);
        gl_use_default_material();
        return;
    }
    let (w, h) = (
        (camera.screen.x / 4.0).ceil().max(1.0),
        (camera.screen.y / 4.0).ceil().max(1.0),
    );
    let mini = Camera {
        center: camera.center,
        zoom: camera.zoom / 4.0,
        screen: Vec2::new(w, h),
    };
    let mut scene = Scene::new();
    scene.background = [0, 0, 0, 0];
    scene.push(Primitive::MicroscopeShade { start, fade });
    let image = render_scene(&scene, &mini, w as u32, h as u32, 1, &[]);
    let texture = Texture2D::from_rgba8(w as u16, h as u16, &image.rgba);
    texture.set_filter(FilterMode::Linear);
    draw_texture_ex(
        &texture,
        0.0,
        0.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(macroquad::prelude::vec2(camera.screen.x, camera.screen.y)),
            ..Default::default()
        },
    );
}

/// One grid line's mask at the world coordinate `coordinate` (`Shader Graphs/background`): 1 within a solid core, falling to 0 over the outer tenth
/// of the half width (`_LineFuziness`), for lines every `step` units that are `width` across.
pub(super) fn grid_line_mask(coordinate: f32, step: f32, width: f32) -> f32 {
    const FUZZINESS: f32 = 0.1;
    let distance = (coordinate + step * 0.5).rem_euclid(step) - step * 0.5;
    let half = width * 0.5;
    let core = (1.0 - FUZZINESS) * half;
    let fade = half - core;
    if fade <= 0.0 {
        return if distance.abs() <= core { 1.0 } else { 0.0 };
    }
    (1.0 - (distance.abs() - core) / fade).clamp(0.0, 1.0)
}

/// The window's grid: the lines of [`Primitive::GridLines`] as strokes (fine lines are left out under a coarse one).
pub(super) fn grid_strokes(camera: &Camera, primitive: Primitive) -> Vec<(Vec2, Vec2, f32, Rgba)> {
    let Primitive::GridLines {
        fine_step,
        fine_width,
        fine_color,
        coarse_step,
        coarse_width,
        coarse_color,
    } = primitive
    else {
        return Vec::new();
    };
    let corners = [
        camera.screen_to_world(Vec2::ZERO),
        camera.screen_to_world(camera.screen),
    ];
    let (min, max) = (corners[0].min(corners[1]), corners[0].max(corners[1]));
    let mut strokes = Vec::new();
    for (index, (step, color, width)) in [
        (fine_step, fine_color, fine_width),
        (coarse_step, coarse_color, coarse_width),
    ]
    .into_iter()
    .enumerate()
    {
        if step <= 0.0 || color[3] == 0 {
            continue;
        }
        let under_coarse = |at: f32| {
            index == 0
                && coarse_step > 0.0
                && coarse_color[3] >= color[3]
                && ((at / coarse_step).round() * coarse_step - at).abs() < 1e-3 * coarse_step
        };
        let start_x = (min.x / step).floor() * step;
        let start_y = (min.y / step).floor() * step;
        let columns = ((max.x - start_x) / step).ceil().clamp(0.0, 512.0) as u32;
        let rows = ((max.y - start_y) / step).ceil().clamp(0.0, 512.0) as u32;
        for column in 0..=columns {
            let x = start_x + step * column as f32;
            if x <= max.x && !under_coarse(x) {
                strokes.push((Vec2::new(x, min.y), Vec2::new(x, max.y), width, color));
            }
        }
        for row in 0..=rows {
            let y = start_y + step * row as f32;
            if y <= max.y && !under_coarse(y) {
                strokes.push((Vec2::new(min.x, y), Vec2::new(max.x, y), width, color));
            }
        }
    }
    strokes
}

/// A bilinear sample of `source` at the texel coordinates `(u, v)` (texel centres at half integers), clamped at the edges.
/// Straight-alpha blend of `src` over `dst` (the arithmetic of [`Raster::blend`], for a pixel already known to be inside the image and the clip).
#[inline]
pub(super) fn blend_over(dst: &mut Rgba, src: Rgba) {
    let src_alpha = u32::from(src[3]);
    if src_alpha == 0 {
        return;
    }
    let dst_alpha = u32::from(dst[3]);
    if dst_alpha == 0 {
        *dst = src;
        return;
    }
    if src_alpha >= 255 && dst_alpha >= 255 {
        *dst = src;
        return;
    }
    let inv = 255 - src_alpha;
    if dst_alpha == 255 {
        // Over an opaque pixel the result's alpha is `src_alpha + 255 * inv / 255 = 255` and the numerator below is `255 * (src * src_alpha + dst * inv)`,
        // so each channel is `(src * src_alpha + dst * inv) / 255`: the same integers without a division by a value only known at run time.
        for channel in 0..3 {
            dst[channel] =
                ((u32::from(src[channel]) * src_alpha + u32::from(dst[channel]) * inv) / 255) as u8;
        }
        dst[3] = 255;
        return;
    }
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

/// A texel multiplied by a tint, channel by channel (`texel * tint / 255`, the alpha too).
#[inline]
pub(super) fn tinted(pixel: Rgba, tint: Rgba) -> Rgba {
    [
        (u32::from(pixel[0]) * u32::from(tint[0]) / 255) as u8,
        (u32::from(pixel[1]) * u32::from(tint[1]) / 255) as u8,
        (u32::from(pixel[2]) * u32::from(tint[2]) / 255) as u8,
        (u32::from(pixel[3]) * u32::from(tint[3]) / 255) as u8,
    ]
}

/// The one colour of every texel a draw samples, when there is one: the texels are the box that the columns `us` and the rows `vs` span.
/// `None` when two differ, or when a texel is missing from the data.
pub(super) fn uniform_texel(texels: &[u8], width: u32, us: &[u32], vs: &[u32]) -> Option<Rgba> {
    let (u0, u1) = (*us.iter().min()?, *us.iter().max()?);
    let (v0, v1) = (*vs.iter().min()?, *vs.iter().max()?);
    let first_at = ((v0 * width + u0) * 4) as usize;
    let first = texels.get(first_at..first_at + 4)?;
    for v in v0..=v1 {
        let from = ((v * width + u0) * 4) as usize;
        let row = texels.get(from..from + (u1 - u0 + 1) as usize * 4)?;
        if row.chunks_exact(4).any(|texel| texel != first) {
            return None;
        }
    }
    Some([first[0], first[1], first[2], first[3]])
}

/// What [`sample_bilinear`] works out from one coordinate of the texture point: the two texels it blends along that axis and their weights.
pub(super) struct FilterAxis {
    /// The first texel and the one after it (clamped to the texture).
    pub(super) first: u32,
    pub(super) second: u32,
    /// The weight of the second, and of the first (`1 - weight`).
    pub(super) weight: f32,
    pub(super) rest: f32,
}

impl FilterAxis {
    pub(super) fn of(point: f32, extent: u32) -> Self {
        let f = (point - 0.5).clamp(0.0, (extent - 1) as f32);
        let first = f.floor() as u32;
        let weight = f - first as f32;
        Self {
            first,
            second: (first + 1).min(extent - 1),
            weight,
            rest: 1.0 - weight,
        }
    }
}

/// [`sample_bilinear`] for a texture whose data holds every texel, with the axis terms already worked out: the same float operations in the same
/// order, so the same bytes.
#[inline]
pub(super) fn filter_texels(rgba: &[u8], width: u32, x: &FilterAxis, y: &FilterAxis) -> [u8; 4] {
    let (top, bottom) = (
        (y.first * width) as usize * 4,
        (y.second * width) as usize * 4,
    );
    let (a, b) = (top + x.first as usize * 4, top + x.second as usize * 4);
    let (c, d) = (
        bottom + x.first as usize * 4,
        bottom + x.second as usize * 4,
    );
    let mut out = [0_u8; 4];
    for channel in 0..4 {
        let upper = f32::from(rgba[a + channel]) * x.rest + f32::from(rgba[b + channel]) * x.weight;
        let lower = f32::from(rgba[c + channel]) * x.rest + f32::from(rgba[d + channel]) * x.weight;
        out[channel] = (upper * y.rest + lower * y.weight)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    out
}

pub(super) fn sample_bilinear(source: &crate::ui::UiTexture, u: f32, v: f32) -> [u8; 4] {
    let (width, height) = (source.width.max(1), source.height.max(1));
    let fx = (u - 0.5).clamp(0.0, (width - 1) as f32);
    let fy = (v - 0.5).clamp(0.0, (height - 1) as f32);
    let (x0, y0) = (fx.floor() as u32, fy.floor() as u32);
    let (x1, y1) = ((x0 + 1).min(width - 1), (y0 + 1).min(height - 1));
    let (wx, wy) = (fx - x0 as f32, fy - y0 as f32);
    let texel = |x: u32, y: u32| -> [f32; 4] {
        let at = ((y * width + x) * 4) as usize;
        source.rgba.get(at..at + 4).map_or([0.0; 4], |p| {
            [
                f32::from(p[0]),
                f32::from(p[1]),
                f32::from(p[2]),
                f32::from(p[3]),
            ]
        })
    };
    let (a, b, c, d) = (texel(x0, y0), texel(x1, y0), texel(x0, y1), texel(x1, y1));
    let mut out = [0_u8; 4];
    for channel in 0..4 {
        let top = a[channel] * (1.0 - wx) + b[channel] * wx;
        let bottom = c[channel] * (1.0 - wx) + d[channel] * wx;
        out[channel] = (top * (1.0 - wy) + bottom * wy).round().clamp(0.0, 255.0) as u8;
    }
    out
}

/// The alpha of the zone shader (`Shader Graphs/PelletSpawnPoint`) at `d`, the distance from the zone's centre over its radius.
pub(super) fn zone_alpha(d: f32, opacity: f32, coefficient: f32, inside: Option<f32>) -> f32 {
    // `Zone.UpdateMaterial`'s ring: the distance is taken from the ring's middle, over half its width.
    let d = match inside {
        Some(inner) => ((d - (1.0 + inner) * 0.5).abs()) / ((1.0 - inner) * 0.5),
        None => d,
    };
    // A hard edge 1 % of the radius wide (`saturate((1 - d) * 100)`).
    let mask = ((1.0 - d) * 100.0).clamp(0.0, 1.0);
    opacity * mask * (0.5 + coefficient * (0.5 - d * d))
}

/// Vertex shader of the zone material: macroquad's own, the quad's `uv` runs from 0 to 1 across it.
pub(super) const ZONE_VERTEX_SHADER: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;

varying highp vec2 uv;

uniform mat4 Model;
uniform mat4 Projection;

void main() {
    gl_Position = Projection * Model * vec4(position, 1.0);
    uv = texcoord;
}"#;

/// Fragment shader of the zone material: [`zone_alpha`] at the pixel (`Shader Graphs/PelletSpawnPoint`). The pixel's place is worked out from
/// the quad's own `uv` and its rectangle, in the window's drawing units (the same ones the centre and the radius are in).
pub(super) const ZONE_FRAGMENT_SHADER: &str = r#"#version 100
precision highp float;

varying highp vec2 uv;

// centre x, centre y, radius, opacity
uniform vec4 zone_geom;
// coefficient, the ring's inner radius over the outer (-1: a disc), the quad's left, the quad's top
uniform vec4 zone_shape;
// the quad's width and height
uniform vec2 zone_size;
uniform vec3 zone_rgb;

void main() {
    vec2 at = zone_shape.zw + uv * zone_size;
    float d = length(at - zone_geom.xy) / zone_geom.z;
    if (zone_shape.y >= 0.0) {
        d = abs(d - (1.0 + zone_shape.y) * 0.5) / ((1.0 - zone_shape.y) * 0.5);
    }
    float mask = clamp((1.0 - d) * 100.0, 0.0, 1.0);
    float alpha = zone_geom.w * mask * (0.5 + zone_shape.x * (0.5 - d * d));
    if (alpha <= 0.0) {
        discard;
    }
    gl_FragColor = vec4(zone_rgb, min(alpha, 1.0));
}"#;

/// GPU material for a zone's fill. The window used to work every zone out with the software rasteriser on a picture a quarter the size of
/// the window and stretch it over the window: a few milliseconds for each zone in view at 1080p, more for a bigger window (the time of
/// the CPU grew with the window's pixels, which the testers noticed as a simulation that ran slower in a bigger window), and a zone's hard
/// edge came out blurred. Now the GPU draws the quad that holds the zone, with the shader's maths, at the window's own resolution.
///
/// It holds the material of the microscope shade too (the black outside the world, [`draw_microscope_shade`]): the same kind of thing, and the same
/// reason. Zoomed out far enough to see past 1.5 x the simulation's size the window worked the shade out in software every frame, a picture a quarter of the
/// window's size made pixel by pixel and sent to the GPU as a new texture, which is why zooming out made a world slower; one full-window quad with the
/// shader's maths costs the CPU nothing.
pub struct GpuZoneMaterial {
    pub(super) material: macroquad::material::Material,
    /// `None` when the shade's program was refused: the software picture is the fallback.
    pub(super) shade: Option<macroquad::material::Material>,
    /// The background grid's program (the end of `Shader Graphs/background`), per pixel at the window's resolution; `None` when it was refused (the lines are strokes then).
    pub(super) grid: Option<macroquad::material::Material>,
    /// The animated background cells' program; `None` when refused (the software picture is the fallback).
    pub(super) background: Option<GpuBackground>,
    /// The Red Death bloom's program (`Shader Graphs/algeaBloom`); `None` when it was refused (a quarter-size software picture then).
    pub(super) bloom: Option<GpuBloom>,
}

/// The bloom's material and the table of cell hashes it reads: the game's program hashes the integer coordinates of a cell with 32-bit integer maths, which the
/// window's GLSL 1.00 cannot do, so the two 24-bit hashes of every cell of a 1024 x 1024 block of cells are made here with the program's own integer maths and
/// read from two textures (a cell that is further than 512 cells from the origin - 51,200 units at the densest layer - reads the table wrapped).
pub(super) struct GpuBloom {
    pub(super) material: macroquad::material::Material,
    pub(super) hash_a: macroquad::prelude::Texture2D,
    pub(super) hash_b: macroquad::prelude::Texture2D,
}

/// The animated background material and its shared cell-hash textures.
pub(super) struct GpuBackground {
    pub(super) material: macroquad::material::Material,
    pub(super) hash_a: macroquad::prelude::Texture2D,
    pub(super) hash_b: macroquad::prelude::Texture2D,
}

/// The two 24-bit hashes of the cell `(x, y)` of `Shader Graphs/algeaBloom` (and of `background`): the program's own integer maths, which the shader translation reads as
/// `ftoi`, `xor 0x41c64e6d`, `iadd`, `imul`, `ushr 5`, `xor`, `imul 0x27d4eb2d`, `ishl 3`, `xor` and `ushr 8`.
pub(super) fn cell_hashes(x: i32, y: i32) -> (u32, u32) {
    let y = (y as u32) ^ 0x41c6_4e6d;
    let sum = y.wrapping_add(x as u32);
    let product = y.wrapping_mul(sum);
    let mixed = product ^ (product >> 5);
    let scrambled = mixed.wrapping_mul(0x27d4_eb2d);
    (((scrambled << 3) ^ y) >> 8, scrambled >> 8)
}

/// The two hash textures (RGBA8, the 24 bits in the colour channels, 1024 x 1024 cells from -512).
pub(super) fn cell_hash_textures() -> (macroquad::prelude::Texture2D, macroquad::prelude::Texture2D)
{
    use macroquad::prelude::{FilterMode, Texture2D};
    const SIDE: i32 = 1024;
    let mut first = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    let mut second = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in -SIDE / 2..SIDE / 2 {
        for x in -SIDE / 2..SIDE / 2 {
            let (a, b) = cell_hashes(x, y);
            first.extend_from_slice(&[(a >> 16) as u8, (a >> 8) as u8, a as u8, 255]);
            second.extend_from_slice(&[(b >> 16) as u8, (b >> 8) as u8, b as u8, 255]);
        }
    }
    let make = |bytes: &[u8]| {
        let texture = Texture2D::from_rgba8(SIDE as u16, SIDE as u16, bytes);
        texture.set_filter(FilterMode::Nearest);
        texture
    };
    (make(&first), make(&second))
}

/// Fragment shader of the grid material: the end of `Shader Graphs/background`'s pixel program at the world point of the pixel. A line is solid within 0.9 of its half
/// width and falls to nothing over the rest (`_LineFuziness` 0.1); the mask of a line set is the larger of its two directions; the fine lines are the fine mask less
/// the coarse one; each set is blended over what is under it with its colour's alpha times its mask (the alpha already holds `_LineAlpha` / `_LineAlpha2`).
pub(super) const GRID_FRAGMENT_SHADER: &str = r#"#version 100
precision highp float;

varying highp vec2 uv;

// the camera's centre x and y, its zoom (pixels per world unit), the lines' fuzziness
uniform vec4 grid_cam;
// the window's width and height, the fine step, the coarse step
uniform vec4 grid_size;
// the fine width, the coarse width
uniform vec2 grid_width;
// rgb and alpha of each set
uniform vec4 grid_fine;
uniform vec4 grid_coarse;

float line_mask(float coord, float step_len, float width) {
    float d = mod(coord + step_len * 0.5, step_len) - step_len * 0.5;
    float half_width = width * 0.5;
    float core = (1.0 - grid_cam.w) * half_width;
    float fade = half_width - core;
    return clamp((core - abs(d)) / fade + 1.0, 0.0, 1.0);
}

void main() {
    vec2 at = uv * grid_size.xy;
    vec2 world = vec2(grid_cam.x + (at.x - grid_size.x * 0.5) / grid_cam.z, grid_cam.y - (at.y - grid_size.y * 0.5) / grid_cam.z);
    float coarse = 0.0;
    float fine = 0.0;
    if (grid_size.w > 0.0 && grid_width.y > 0.0) {
        coarse = max(line_mask(world.x, grid_size.w, grid_width.y), line_mask(world.y, grid_size.w, grid_width.y));
    }
    if (grid_size.z > 0.0 && grid_width.x > 0.0) {
        fine = max(max(line_mask(world.x, grid_size.z, grid_width.x), line_mask(world.y, grid_size.z, grid_width.x)) - coarse, 0.0);
    }
    float af = fine * grid_fine.a;
    float ac = coarse * grid_coarse.a;
    float alpha = 1.0 - (1.0 - af) * (1.0 - ac);
    if (alpha <= 0.0) {
        discard;
    }
    vec3 colour = (grid_fine.rgb * af * (1.0 - ac) + grid_coarse.rgb * ac) / alpha;
    gl_FragColor = vec4(colour, alpha);
}"#;

/// Fragment shader for the animated cells in `Shader Graphs/background`.
/// GLSL shared by the programs that draw cell layers: the hash of a cell, the distance to the nearest cell point and a layer's border. The hashes come from
/// two textures of 1024 x 1024 cells ([`cell_hash_textures`]) because this GLSL has no integer maths, so the pattern repeats beyond them.
const CELL_FUNCTIONS: &str = r#"
vec2 cell_hash(vec2 ic) {
    vec2 at = (mod(ic + 512.0, 1024.0) + 0.5) / 1024.0;
    vec3 a = floor(texture2D(hash_a, at).rgb * 255.0 + 0.5);
    vec3 b = floor(texture2D(hash_b, at).rgb * 255.0 + 0.5);
    return vec2(a.r * 65536.0 + a.g * 256.0 + a.b, b.r * 65536.0 + b.g * 256.0 + b.b);
}

float nearest(vec2 cell, float angle) {
    vec2 ic = floor(cell);
    vec2 fc = cell - ic;
    float best = 8.0;
    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            vec2 n = vec2(float(i), float(j));
            vec2 h = cell_hash(ic + n);
            vec2 o = 0.5 * vec2(sin(h.x * angle * 5.9604652e-8), cos(h.y * angle * 5.9604652e-8));
            best = min(best, length(n + o - fc + 0.5));
        }
    }
    return best;
}

float smooth_step(float t) {
    t = clamp(t, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

float band(float dist, float limit, float thickness, float width) {
    return smooth_step((dist - limit) * (-1.0 / width)) * smooth_step((dist - (limit - thickness)) / width);
}
"#;

/// The constant buffer slots of a cell material as GLSL constants `s<first>`, `s<first + 1>`, ...
fn glsl_slots(first: usize, slots: &[[f32; 4]]) -> String {
    slots
        .iter()
        .enumerate()
        .map(|(i, [x, y, z, w])| {
            format!(
                "const vec4 s{} = vec4({x:?}, {y:?}, {z:?}, {w:?});\n",
                first + i
            )
        })
        .collect()
}

/// Fragment shader of the experimental background: `Shader Graphs/background`'s pixel program read from its compiled form (`bg_pixel`), without its grid.
/// Four layers of cell borders, each slid against the view by its depth (`_ParallaxAmountN`), add up and take the colour from `_Color` toward `_CellColor`.
/// The slots are those of [`background_constants`], from the same table.
pub(super) fn background_fragment_shader() -> String {
    let slots = BACKGROUND_CELLS.slots([1.0, 0.0]);
    format!(
        "{BACKGROUND_HEAD}{}{CELL_FUNCTIONS}{BACKGROUND_MAIN}",
        glsl_slots(7, &slots)
    )
}

const BACKGROUND_HEAD: &str = r#"#version 100
precision highp float;

varying highp vec2 uv;

uniform sampler2D hash_a;
uniform sampler2D hash_b;
// the camera's centre x and y, its zoom (pixels per world unit), the time
uniform vec4 bg_cam;
// the window's width and height
uniform vec2 bg_size;
// _Color and _CellColor
uniform vec4 bg_color;
uniform vec4 bg_cell;

// the material's slots, in the order of the game's constant buffer
"#;

const BACKGROUND_MAIN: &str = r#"
// Where a point of the view falls in a layer that lies `parallax` units below the world.
vec2 layer_place(vec2 world, float parallax, vec2 offset) {
    vec2 half_view = bg_size / bg_cam.z * 0.5;
    float eye = (half_view.x + half_view.y) * 0.5;
    return (world - bg_cam.xy) * ((eye + parallax) / eye - 1.0) + world + offset;
}

void main() {
    vec2 at = uv * bg_size;
    vec2 world = vec2(bg_cam.x + (at.x - bg_size.x * 0.5) / bg_cam.z, bg_cam.y - (at.y - bg_size.y * 0.5) / bg_cam.z);
    float angle1 = bg_cam.w * s11.x + 25.0;
    float angle2 = bg_cam.w * s12.x + 25.0;
    float total = 0.0;
    total += band(nearest(layer_place(world, s9.x, vec2(-100.0, 500.0)) * s7.w, angle1), s8.x, s8.w, 0.5 * s8.w * s10.w);
    total += band(nearest(layer_place(world, s9.w, vec2(310.0, -5463.0)) * s11.w, angle2), s12.y, s10.x, 0.5 * s7.x * s10.x);
    total += band(nearest(layer_place(world, s11.y, vec2(-4327.0, -43200.0)) * s8.y, angle2), s9.y, s10.y, 0.5 * s7.y * s10.y);
    total += band(nearest(layer_place(world, s11.z, vec2(34543.0, 987.0)) * s8.z, angle2), s9.z, s10.z, 0.5 * s7.z * s10.z);
    float cells = total * s12.z * 0.25;
    float alpha = clamp(bg_cell.a * cells + bg_color.a, 0.0, 1.0);
    if (alpha == 0.0) {
        discard;
    }
    gl_FragColor = vec4(mix(bg_color.rgb, bg_cell.rgb, cells), alpha);
}"#;

/// Fragment shader of the bloom material: `Shader Graphs/algeaBloom`'s pixel program read from its compiled form (`algea_pixel`), with the material's values
/// (`redAlgaeMat`) in the order the program reads its constant buffer (see `red_bloom_cells`). The world point of the pixel is snapped to `_pixelification`;
/// four layers of cells (a 3 x 3 search for the nearest of a hashed point per cell, shifted against the view by their parallax) each give a band of the distance
/// to it, the bands add up and are posterised to 1/16; the colour runs from `_Color` to `_CellColor` with them, and the whole is faded in by the ring that
/// grows in from `_ShadeEnd` (`_Fill`). The hashes come from the two textures.
pub(super) const BLOOM_FRAGMENT_SHADER: &str = r#"#version 100
precision highp float;

varying highp vec2 uv;

uniform sampler2D hash_a;
uniform sampler2D hash_b;

// the camera's centre x and y, its zoom (pixels per world unit), the time
uniform vec4 bloom_cam;
// the window's width and height, _ShadeEnd (the global the ring reads), _Fill
uniform vec4 bloom_size;

// the per-cell slots of the constant buffer (components hold cells 3, 4, 1 and 2): smooth, density, size, thickness, parallax
const vec4 s3 = vec4(1.26, 1.6, 1.31, 0.87);
const vec4 s4 = vec4(0.0075, 0.01, 0.01, 0.01);
const vec4 s5 = vec4(0.2, 0.6, 0.4, 0.2);
const vec4 s6 = vec4(0.2, 0.5, 0.3, 0.2);
const vec4 s7 = vec4(50.0, 100.0, -10.0, 10.0);
// _cellSpeed1, _cellSpeed2, (_Fill), _stepification
const vec4 s8 = vec4(0.25, 0.15, 0.0, 16.0);

vec2 cell_hash(vec2 ic) {
    vec2 at = (mod(ic + 512.0, 1024.0) + 0.5) / 1024.0;
    vec3 a = floor(texture2D(hash_a, at).rgb * 255.0 + 0.5);
    vec3 b = floor(texture2D(hash_b, at).rgb * 255.0 + 0.5);
    return vec2(a.r * 65536.0 + a.g * 256.0 + a.b, b.r * 65536.0 + b.g * 256.0 + b.b);
}

float nearest(vec2 cell, float angle) {
    vec2 ic = floor(cell);
    vec2 fc = cell - ic;
    float best = 8.0;
    for (int j = -1; j <= 1; j++) {
        for (int i = -1; i <= 1; i++) {
            vec2 n = vec2(float(i), float(j));
            vec2 h = cell_hash(ic + n);
            vec2 o = 0.5 * vec2(sin(h.x * angle * 5.9604652e-8), cos(h.y * angle * 5.9604652e-8));
            best = min(best, length(n + o - fc + 0.5));
        }
    }
    return best;
}

float smooth_step(float t) {
    t = clamp(t, 0.0, 1.0);
    return t * t * (3.0 - 2.0 * t);
}

float band(float dist, float limit, float thickness, float width) {
    return smooth_step((dist - limit) * (-1.0 / width)) * smooth_step((dist - (limit - thickness)) / width);
}

void main() {
    vec2 at = uv * bloom_size.xy;
    vec2 world = vec2(bloom_cam.x + (at.x - bloom_size.x * 0.5) / bloom_cam.z, bloom_cam.y - (at.y - bloom_size.y * 0.5) / bloom_cam.z);
    float fill = bloom_size.w;
    float fill2 = fill * fill;
    float spread = fill2 * 10.0 + (1.0 - fill2) * 1000.0;
    float ring = clamp((length(world) - (1.0 - fill) * (spread + bloom_size.z)) / spread + 1.0, 0.0, 1.0);
    if (ring <= 0.0) {
        discard;
    }
    float time = bloom_cam.w;
    vec2 half_view = bloom_size.xy / bloom_cam.z * 0.5;
    vec2 p = floor(world);
    vec3 to_camera = vec3(bloom_cam.xy - p, (half_view.x + half_view.y) * 0.5);
    vec3 unit = normalize(to_camera);
    vec2 slope = unit.xy / unit.z;
    float total = 0.0;
    total += band(nearest((p - s5.x * slope) * s3.w, time * s7.x + 25.0), s4.x, s4.w, 0.5 * s4.w * s6.w);
    total += band(nearest((p - s5.w * slope) * s7.w, time * s8.x + 87.0), s8.y, s6.x, 0.5 * s3.y * s6.x);
    total += band(nearest((p - s7.y * slope) * s4.y, time * s8.x + 54.0), s5.y, s6.y, 0.5 * s3.x * s6.y);
    total += band(nearest((p - s7.z * slope) * s4.z, time * s8.x + 7.0), s5.z, s6.z, 0.5 * s3.z * s6.z);
    float cells = floor(total * s8.w * 0.25 + 0.5) / s8.w;
    vec3 colour = mix(vec3(0.27843139, 0.0, 0.21176471), vec3(1.0, 0.0, 0.16611576), cells);
    gl_FragColor = vec4(colour, ring);
}"#;

/// Fragment shader of the shade material: black with the alpha of `Shader Graphs/microscopeShade`, `saturate((|p| - start) / fade)` at the world point `p` of the
/// pixel (the quad is the whole window: its `uv` times its size is the pixel's place, and the camera takes that to the world as `Camera::screen_to_world` does).
pub(super) const SHADE_FRAGMENT_SHADER: &str = r#"#version 100
precision highp float;

varying highp vec2 uv;

// the camera's centre x and y, its zoom (pixels per world unit), the shade's start
uniform vec4 shade_cam;
// the window's width and height, the fade distance
uniform vec3 shade_size;

void main() {
    vec2 at = uv * shade_size.xy;
    vec2 world = vec2(shade_cam.x + (at.x - shade_size.x * 0.5) / shade_cam.z, shade_cam.y - (at.y - shade_size.y * 0.5) / shade_cam.z);
    float alpha = clamp((length(world) - shade_cam.w) / shade_size.z, 0.0, 1.0);
    if (alpha <= 0.0) {
        discard;
    }
    gl_FragColor = vec4(0.0, 0.0, 0.0, alpha);
}"#;

impl GpuZoneMaterial {
    /// Compiles the GLSL zone material. Must be called with a live macroquad context (window path only); OpenGL backends only.
    pub fn load() -> Result<Self, String> {
        use macroquad::material::{MaterialParams, load_material};
        use macroquad::miniquad::{BlendFactor, BlendState, BlendValue, Equation};
        use macroquad::miniquad::{UniformDesc, UniformType};
        use macroquad::prelude::{PipelineParams, ShaderSource};

        let pipeline_params = PipelineParams {
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            )),
            ..Default::default()
        };
        let material = load_material(
            ShaderSource::Glsl {
                vertex: ZONE_VERTEX_SHADER,
                fragment: ZONE_FRAGMENT_SHADER,
            },
            MaterialParams {
                pipeline_params,
                uniforms: vec![
                    UniformDesc::new("zone_geom", UniformType::Float4),
                    UniformDesc::new("zone_shape", UniformType::Float4),
                    UniformDesc::new("zone_size", UniformType::Float2),
                    UniformDesc::new("zone_rgb", UniformType::Float3),
                ],
                ..Default::default()
            },
        )
        .map_err(|error| format!("GPU zone material failed: {error}"))?;
        let shade_pipeline = PipelineParams {
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            )),
            ..Default::default()
        };
        let shade = load_material(
            ShaderSource::Glsl {
                vertex: ZONE_VERTEX_SHADER,
                fragment: SHADE_FRAGMENT_SHADER,
            },
            MaterialParams {
                pipeline_params: shade_pipeline,
                uniforms: vec![UniformDesc::new("shade_cam", UniformType::Float4), UniformDesc::new("shade_size", UniformType::Float3)],
                ..Default::default()
            },
        )
        .map_err(|error| eprintln!("warning: GPU shade material failed: {error}; the microscope shade is drawn by the software rasteriser"))
        .ok();
        let blend = || PipelineParams {
            color_blend: Some(BlendState::new(
                Equation::Add,
                BlendFactor::Value(BlendValue::SourceAlpha),
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            )),
            ..Default::default()
        };
        let grid = load_material(
            ShaderSource::Glsl {
                vertex: ZONE_VERTEX_SHADER,
                fragment: GRID_FRAGMENT_SHADER,
            },
            MaterialParams {
                pipeline_params: blend(),
                uniforms: vec![
                    UniformDesc::new("grid_cam", UniformType::Float4),
                    UniformDesc::new("grid_size", UniformType::Float4),
                    UniformDesc::new("grid_width", UniformType::Float2),
                    UniformDesc::new("grid_fine", UniformType::Float4),
                    UniformDesc::new("grid_coarse", UniformType::Float4),
                ],
                ..Default::default()
            },
        )
        .map_err(|error| {
            eprintln!("warning: GPU grid material failed: {error}; the grid is drawn as strokes")
        })
        .ok();
        let bloom = load_material(
            ShaderSource::Glsl {
                vertex: ZONE_VERTEX_SHADER,
                fragment: BLOOM_FRAGMENT_SHADER,
            },
            MaterialParams {
                pipeline_params: blend(),
                uniforms: vec![UniformDesc::new("bloom_cam", UniformType::Float4), UniformDesc::new("bloom_size", UniformType::Float4)],
                textures: vec!["hash_a".to_owned(), "hash_b".to_owned()],
            },
        )
        .map_err(|error| eprintln!("warning: GPU bloom material failed: {error}; the Red Death bloom is drawn by the software rasteriser"))
        .ok()
        .map(|material| {
            let (hash_a, hash_b) = cell_hash_textures();
            GpuBloom { material, hash_a, hash_b }
        });
        let background = load_material(
            ShaderSource::Glsl {
                vertex: ZONE_VERTEX_SHADER,
                fragment: &background_fragment_shader(),
            },
            MaterialParams {
                pipeline_params: blend(),
                uniforms: vec![
                    UniformDesc::new("bg_cam", UniformType::Float4),
                    UniformDesc::new("bg_size", UniformType::Float2),
                    UniformDesc::new("bg_color", UniformType::Float4),
                    UniformDesc::new("bg_cell", UniformType::Float4),
                ],
                textures: vec!["hash_a".to_owned(), "hash_b".to_owned()],
            },
        )
        .map_err(|error| eprintln!("warning: GPU background material failed: {error}; background cells use the software rasteriser"))
        .ok()
        .map(|material| {
            let (hash_a, hash_b) = bloom.as_ref().map_or_else(cell_hash_textures, |bloom| (bloom.hash_a.clone(), bloom.hash_b.clone()));
            GpuBackground { material, hash_a, hash_b }
        });
        Ok(Self {
            material,
            shade,
            grid,
            background,
            bloom,
        })
    }
}

/// The screen rectangle `(left, top, right, bottom)` of the quad that holds a zone's fill: the disc's box (a pixel more each side) cut to the
/// window. `None` when it is off the window or the zone has no size.
pub(super) fn zone_quad(
    camera: &Camera,
    center: Vec2,
    radius: f32,
) -> Option<(f32, f32, f32, f32)> {
    let p = camera.world_to_screen(center);
    let r = radius * camera.zoom;
    if !r.is_finite() || r <= 0.0 || !p.is_finite() {
        return None;
    }
    let reach = r.ceil() + 1.0;
    let (x0, x1) = (
        (p.x - reach).floor().max(0.0),
        (p.x + reach).ceil().min(camera.screen.x),
    );
    let (y0, y1) = (
        (p.y - reach).floor().max(0.0),
        (p.y + reach).ceil().min(camera.screen.y),
    );
    (x1 > x0 && y1 > y0).then_some((x0, y0, x1, y1))
}

/// Draws a zone's fill with the GPU material (see [`GpuZoneMaterial`]).
pub(super) fn draw_zone_gpu(material: &GpuZoneMaterial, camera: &Camera, primitive: Primitive) {
    use macroquad::material::{gl_use_default_material, gl_use_material};
    use macroquad::prelude::{WHITE, draw_rectangle};
    let Primitive::ZoneDisc {
        center,
        radius,
        rgb,
        opacity,
        coefficient,
        inside,
    } = primitive
    else {
        return;
    };
    let Some((x0, y0, x1, y1)) = zone_quad(camera, center, radius) else {
        return;
    };
    let p = camera.world_to_screen(center);
    gl_use_material(&material.material);
    material
        .material
        .set_uniform("zone_geom", [p.x, p.y, radius * camera.zoom, opacity]);
    material
        .material
        .set_uniform("zone_shape", [coefficient, inside.unwrap_or(-1.0), x0, y0]);
    material
        .material
        .set_uniform("zone_size", [x1 - x0, y1 - y0]);
    material.material.set_uniform(
        "zone_rgb",
        [
            f32::from(rgb[0]) / 255.0,
            f32::from(rgb[1]) / 255.0,
            f32::from(rgb[2]) / 255.0,
        ],
    );
    draw_rectangle(x0, y0, x1 - x0, y1 - y0, WHITE);
    gl_use_default_material();
}

/// Draws a zone's fill in the window without the GPU material: the program runs at a quarter of the resolution (software) and the picture is stretched.
pub(super) fn draw_zone_disc(camera: &Camera, primitive: Primitive) {
    use macroquad::prelude::{DrawTextureParams, FilterMode, Texture2D, WHITE, draw_texture_ex};
    let Primitive::ZoneDisc { center, radius, .. } = primitive else {
        return;
    };
    // Off the screen altogether.
    let corner = Vec2::new(camera.screen.x * 0.5, camera.screen.y * 0.5) / camera.zoom;
    if camera.center.distance(center) > radius + corner.length() {
        return;
    }
    let (w, h) = (
        (camera.screen.x / 4.0).ceil().max(1.0),
        (camera.screen.y / 4.0).ceil().max(1.0),
    );
    let mini = Camera {
        center: camera.center,
        zoom: camera.zoom / 4.0,
        screen: Vec2::new(w, h),
    };
    let mut scene = Scene::new();
    scene.background = [0, 0, 0, 0];
    scene.push(primitive);
    let image = render_scene(&scene, &mini, w as u32, h as u32, 1, &[]);
    let texture = Texture2D::from_rgba8(w as u16, h as u16, &image.rgba);
    texture.set_filter(FilterMode::Linear);
    draw_texture_ex(
        &texture,
        0.0,
        0.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(macroquad::prelude::vec2(camera.screen.x, camera.screen.y)),
            ..Default::default()
        },
    );
}

/// Draws the background cells in the window: the program runs at a quarter of the resolution (software) and the picture is stretched.
pub(super) fn draw_background_cells(camera: &Camera, time: f32, color: Rgba, cell: Rgba) {
    use macroquad::prelude::{DrawTextureParams, FilterMode, Texture2D, WHITE, draw_texture_ex};
    let (w, h) = (
        (camera.screen.x / 4.0).ceil().max(1.0),
        (camera.screen.y / 4.0).ceil().max(1.0),
    );
    let mini = Camera {
        center: camera.center,
        zoom: camera.zoom / 4.0,
        screen: Vec2::new(w, h),
    };
    let mut scene = Scene::new();
    scene.background = [0, 0, 0, 0];
    scene.skin.time = time;
    scene.push(Primitive::BackgroundCells { color, cell });
    let image = render_scene(&scene, &mini, w as u32, h as u32, 1, &[]);
    let texture = Texture2D::from_rgba8(w as u16, h as u16, &image.rgba);
    texture.set_filter(FilterMode::Linear);
    draw_texture_ex(
        &texture,
        0.0,
        0.0,
        WHITE,
        DrawTextureParams {
            dest_size: Some(macroquad::prelude::vec2(camera.screen.x, camera.screen.y)),
            ..Default::default()
        },
    );
}

/// Draws the animated background cells with their persistent GPU material.
pub(super) fn draw_background_gpu(
    material: &GpuBackground,
    camera: &Camera,
    time: f32,
    color: Rgba,
    cell: Rgba,
) {
    use macroquad::material::{gl_use_default_material, gl_use_material};
    use macroquad::prelude::{WHITE, draw_rectangle};
    let unit = |rgba: Rgba| rgba.map(|channel| f32::from(channel) / 255.0);
    gl_use_material(&material.material);
    material
        .material
        .set_texture("hash_a", material.hash_a.clone());
    material
        .material
        .set_texture("hash_b", material.hash_b.clone());
    material.material.set_uniform(
        "bg_cam",
        [camera.center.x, camera.center.y, camera.zoom, time],
    );
    material
        .material
        .set_uniform("bg_size", [camera.screen.x, camera.screen.y]);
    material.material.set_uniform("bg_color", unit(color));
    material.material.set_uniform("bg_cell", unit(cell));
    draw_rectangle(0.0, 0.0, camera.screen.x, camera.screen.y, WHITE);
    gl_use_default_material();
}

/// A copy of a sprite's cell of its atlas with the skin shader's maths applied, for [`Painting::Recoloured`]: `(width, height, RGBA8 texels with straight alpha)`; `None`
/// when the cell is not inside the atlas. The colours are `fill_sprite`'s: a reaper takes its colour times `1 - killer` and loses `0.75 killer` of its alpha, a hurt
/// bibite is mixed toward (1, 0.1011, 0) by `0.75 hurt` after the recolour, and the byte is the rounded, clamped channel.
pub(super) fn recoloured_cell(
    atlas: &Atlas,
    rect: [u32; 4],
    tint: [u8; 3],
    killer: f32,
    hurt: f32,
    skin: SkinParams,
) -> Option<(u32, u32, Vec<u8>)> {
    let [x0, y0, width, height] = rect;
    if width == 0
        || height == 0
        || x0.checked_add(width)? > atlas.width
        || y0.checked_add(height)? > atlas.height
    {
        return None;
    }
    let (killer, hurt) = (killer.clamp(0.0, 1.0), hurt.clamp(0.0, 1.0));
    let skin_tint = SkinTint::new(
        tint.map(|channel| f32::from(channel) / 255.0 * (1.0 - killer)),
        skin,
    );
    let flash = 0.75 * hurt;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in y0..y0 + height {
        for x in x0..x0 + width {
            let offset = ((y * atlas.width + x) * 4) as usize;
            let pixel = atlas.rgba.get(offset..offset + 4)?;
            let alpha = if killer > 0.0 {
                (f32::from(pixel[3]) - 191.25 * killer).max(0.0).round() as u8
            } else {
                pixel[3]
            };
            if alpha == 0 {
                rgba.extend_from_slice(&[0, 0, 0, 0]);
                continue;
            }
            let rgb = skin_tint
                .apply([pixel[0], pixel[1], pixel[2]].map(|channel| f32::from(channel) / 255.0));
            let rgb = [
                rgb[0] + (1.0 - rgb[0]) * flash,
                rgb[1] + (0.1011 - rgb[1]) * flash,
                rgb[2] + (0.0 - rgb[2]) * flash,
            ];
            rgba.extend(rgb.map(|channel| (channel * 255.0).round().clamp(0.0, 255.0) as u8));
            rgba.push(alpha);
        }
    }
    Some((width, height, rgba))
}

/// What a recoloured copy of a cell depends on: the cell, the tint, the reaper's amount (a byte) and the hurt flash (in eighths).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct RecolourKey {
    pub(super) atlas: u16,
    pub(super) rect: [u32; 4],
    pub(super) tint: [u8; 3],
    pub(super) killer: u8,
    pub(super) hurt: u8,
}

/// How many recoloured cells [`RecolourCache`] keeps before it starts over (a bibite with a colour of its own is a birth or a mutation; a cell is a few kilobytes).
pub(super) const RECOLOUR_CACHE_LIMIT: usize = 8192;

/// The recoloured copies [`draw_recoloured_sprite`] has made, kept until the skin shader's globals change or there are [`RECOLOUR_CACHE_LIMIT`] of them.
pub(super) struct RecolourCache<T> {
    pub(super) skin: [f32; 3],
    pub(super) cells: std::collections::HashMap<RecolourKey, T>,
}

impl<T> RecolourCache<T> {
    pub(super) fn new() -> Self {
        Self {
            skin: [f32::NAN; 3],
            cells: std::collections::HashMap::new(),
        }
    }

    /// The copy for `key` (made by `make` when there is none yet, `None` when `make` has none to give) for the shader globals `skin`.
    pub(super) fn get_or_make(
        &mut self,
        skin: [f32; 3],
        key: RecolourKey,
        make: impl FnOnce() -> Option<T>,
    ) -> Option<&T> {
        if self.skin != skin || self.cells.len() >= RECOLOUR_CACHE_LIMIT {
            self.cells.clear();
            self.skin = skin;
        }
        if let std::collections::hash_map::Entry::Vacant(entry) = self.cells.entry(key) {
            let cell = make()?;
            entry.insert(cell);
        }
        self.cells.get(&key)
    }
}

/// A procedural sprite picture depends on every value the pixel program reads,
/// including the camera (the program is anchored in world space) and its
/// quantised animation time.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct ProgramPictureKey {
    pub(super) atlas: u16,
    pub(super) rect: [u32; 4],
    pub(super) tint: Rgba,
    pub(super) float_bits: [u32; 30],
    pub(super) time_step: i32,
    pub(super) flags: u8,
    pub(super) warp_size_scale: u32,
}

pub(super) const PROGRAM_PICTURE_TIME_HZ: f32 = 30.0;
pub(super) const PROGRAM_TEXTURE_CACHE_MAX_ENTRIES: usize = 64;
pub(super) const PROGRAM_TEXTURE_CACHE_MAX_BYTES: usize = 64 * 1024 * 1024;

pub(super) fn quantized_program_time(time: f32) -> i32 {
    (time * PROGRAM_PICTURE_TIME_HZ).round() as i32
}

/// Bounded least-recently-used cache for the few sprite skins that still need
/// the CPU pixel program. The byte limit matters more than the entry count:
/// a zoomed-in sprite picture can be several megabytes.
pub(super) struct ProgramPictureCache<T> {
    pub(super) entries: VecDeque<(ProgramPictureKey, usize, T)>,
    pub(super) bytes: usize,
    pub(super) max_entries: usize,
    pub(super) max_bytes: usize,
}

impl<T> ProgramPictureCache<T> {
    pub(super) fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: VecDeque::new(),
            bytes: 0,
            max_entries,
            max_bytes,
        }
    }

    pub(super) fn get_or_make(
        &mut self,
        key: ProgramPictureKey,
        bytes: usize,
        make: impl FnOnce() -> Option<T>,
    ) -> Option<&T> {
        if let Some(index) = self
            .entries
            .iter()
            .position(|(cached, _, _)| *cached == key)
        {
            let entry = self.entries.remove(index)?;
            self.entries.push_back(entry);
            return self.entries.back().map(|(_, _, value)| value);
        }
        if self.max_entries == 0 || bytes > self.max_bytes {
            return None;
        }
        let value = make()?;
        while self.entries.len() >= self.max_entries
            || self.bytes.saturating_add(bytes) > self.max_bytes
        {
            let Some((_, removed_bytes, _)) = self.entries.pop_front() else {
                break;
            };
            self.bytes = self.bytes.saturating_sub(removed_bytes);
        }
        self.bytes = self.bytes.saturating_add(bytes);
        self.entries.push_back((key, bytes, value));
        self.entries.back().map(|(_, _, value)| value)
    }
}

/// Draws a skin, eye or egg sprite in the window without the hue material (see [`Painting::Recoloured`]): from the recoloured copy of its cell, made once per cell and
/// tint and kept, with the default material. The place, the turn, the flips and the inset of the sampled rectangle are the default draw's.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw_recoloured_sprite(
    camera: &Camera,
    skin: SkinParams,
    atlases: &[Atlas],
    sprite: crate::assets::SpriteRef,
    anchor: Vec2,
    size: Vec2,
    pivot: Vec2,
    rotation: f32,
    tint: Rgba,
    flip_x: bool,
    flip_y: bool,
    effects: crate::skin::SkinEffects,
) {
    use macroquad::prelude::{
        Color, DrawTextureParams, FilterMode, Rect, Texture2D, draw_texture_ex, vec2,
    };
    thread_local! {
        // Never dropped: a macroquad texture must not be deleted after the window's context is gone.
        static CELLS: std::mem::ManuallyDrop<std::cell::RefCell<RecolourCache<Texture2D>>> = std::mem::ManuallyDrop::new(std::cell::RefCell::new(RecolourCache::new()));
    }
    let Some(atlas) = atlases.get(usize::from(sprite.atlas)) else {
        return;
    };
    let key = RecolourKey {
        atlas: sprite.atlas,
        rect: sprite.rect,
        tint: [tint[0], tint[1], tint[2]],
        killer: (effects.killer.clamp(0.0, 1.0) * 255.0).round() as u8,
        hurt: (effects.hurt.clamp(0.0, 1.0) * 8.0).round() as u8,
    };
    let anchor_screen = camera.world_to_screen(anchor);
    let destination = vec2(
        (size.x * camera.zoom).max(1.0),
        (size.y * camera.zoom).max(1.0),
    );
    CELLS.with(|cells| {
        let mut cells = cells.borrow_mut();
        let make = || {
            let (width, height, rgba) = recoloured_cell(
                atlas,
                key.rect,
                key.tint,
                f32::from(key.killer) / 255.0,
                f32::from(key.hurt) / 8.0,
                skin,
            )?;
            let texture = Texture2D::from_rgba8(
                u16::try_from(width).ok()?,
                u16::try_from(height).ok()?,
                &rgba,
            );
            texture.set_filter(FilterMode::Nearest);
            Some(texture)
        };
        let Some(texture) =
            cells.get_or_make([skin.from_hue, skin.vmin_at_s0, skin.vmax_at_s0], key, make)
        else {
            return;
        };
        // The copy is the cell and nothing else: its own rectangle, a little inset (see `SPRITE_INSET_PIXELS`).
        let source = inset_sprite_source(
            [0, 0, sprite.rect[2], sprite.rect[3]],
            [destination.x, destination.y],
        );
        let params = DrawTextureParams {
            dest_size: Some(destination),
            source: Some(Rect::new(source[0], source[1], source[2], source[3])),
            // World y is up, screen y is down: negate the angle.
            rotation: -rotation,
            flip_x,
            flip_y,
            pivot: Some(vec2(anchor_screen.x, anchor_screen.y)),
        };
        draw_texture_ex(
            texture,
            anchor_screen.x - pivot.x * destination.x,
            anchor_screen.y - pivot.y * destination.y,
            Color::new(1.0, 1.0, 1.0, f32::from(tint[3]) / 255.0),
            params,
        );
    });
}

/// Draws a sprite with a pattern (virus, rainbow, producer) in the window: the software rasteriser runs the game's pixel program on a picture of just
/// that sprite (its screen box), and the picture is drawn as it is.
#[allow(clippy::too_many_arguments)]
pub(super) fn program_picture_key(
    camera: &Camera,
    scene_skin: SkinParams,
    sprite: crate::assets::SpriteRef,
    anchor: Vec2,
    size: Vec2,
    pivot: Vec2,
    rotation: f32,
    tint: Rgba,
    flip_x: bool,
    flip_y: bool,
    effects: crate::skin::SkinEffects,
    warp: Option<TailWarp>,
    time_step: i32,
) -> ProgramPictureKey {
    let warp_values = warp.unwrap_or(TailWarp {
        angle0: 0.0,
        angle1: 0.0,
        bend_row: 0.0,
        size_scale: 0,
    });
    ProgramPictureKey {
        atlas: sprite.atlas,
        rect: sprite.rect,
        tint,
        float_bits: [
            camera.center.x.to_bits(),
            camera.center.y.to_bits(),
            camera.zoom.to_bits(),
            camera.screen.x.to_bits(),
            camera.screen.y.to_bits(),
            anchor.x.to_bits(),
            anchor.y.to_bits(),
            size.x.to_bits(),
            size.y.to_bits(),
            pivot.x.to_bits(),
            pivot.y.to_bits(),
            rotation.to_bits(),
            effects.hurt.to_bits(),
            effects.killer.to_bits(),
            effects.infected.to_bits(),
            effects.virus[0].to_bits(),
            effects.virus[1].to_bits(),
            effects.virus[2].to_bits(),
            effects.root[0].to_bits(),
            effects.root[1].to_bits(),
            effects.dir[0].to_bits(),
            effects.dir[1].to_bits(),
            effects.upp.to_bits(),
            effects.body_width.to_bits(),
            scene_skin.from_hue.to_bits(),
            scene_skin.vmin_at_s0.to_bits(),
            scene_skin.vmax_at_s0.to_bits(),
            warp_values.angle0.to_bits(),
            warp_values.angle1.to_bits(),
            warp_values.bend_row.to_bits(),
        ],
        time_step,
        flags: u8::from(flip_x)
            | (u8::from(flip_y) << 1)
            | (u8::from(effects.rainbow) << 2)
            | (u8::from(effects.producer) << 3)
            | (u8::from(warp.is_some()) << 4),
        warp_size_scale: warp_values.size_scale,
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_program_sprite(
    camera: &Camera,
    scene_skin: SkinParams,
    atlases: &[Atlas],
    sprite: crate::assets::SpriteRef,
    anchor: Vec2,
    size: Vec2,
    pivot: Vec2,
    rotation: f32,
    tint: Rgba,
    flip_x: bool,
    flip_y: bool,
    effects: crate::skin::SkinEffects,
    warp: Option<TailWarp>,
) {
    use macroquad::prelude::{FilterMode, Texture2D, WHITE, draw_texture};
    thread_local! {
        // Macroquad textures must not be dropped after the window context is gone.
        static PROGRAM_PICTURES: std::mem::ManuallyDrop<std::cell::RefCell<ProgramPictureCache<Texture2D>>> =
            std::mem::ManuallyDrop::new(std::cell::RefCell::new(ProgramPictureCache::new(
                PROGRAM_TEXTURE_CACHE_MAX_ENTRIES,
                PROGRAM_TEXTURE_CACHE_MAX_BYTES,
            )));
    }
    let anchor_screen = camera.world_to_screen(anchor);
    let size_screen = Vec2::new(size.x * camera.zoom, size.y * camera.zoom);
    if size_screen.x <= 0.0 || size_screen.y <= 0.0 {
        return;
    }
    let (sin, cos) = (-rotation).sin_cos();
    let warp_margin = if warp.is_some() { 0.3 } else { 0.0 };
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
    let x0 = (anchor_screen.x + min_x - 1.0).floor();
    let y0 = (anchor_screen.y + min_y - 1.0).floor();
    let x1 = (anchor_screen.x + max_x + 1.0).ceil();
    let y1 = (anchor_screen.y + max_y + 1.0).ceil();
    let (w, h) = ((x1 - x0).clamp(1.0, 2048.0), (y1 - y0).clamp(1.0, 2048.0));
    let time_step = quantized_program_time(scene_skin.time);
    let mut picture_skin = scene_skin;
    picture_skin.time = time_step as f32 / PROGRAM_PICTURE_TIME_HZ;
    let key = program_picture_key(
        camera,
        picture_skin,
        sprite,
        anchor,
        size,
        pivot,
        rotation,
        tint,
        flip_x,
        flip_y,
        effects,
        warp,
        time_step,
    );
    let bytes = (w as usize).saturating_mul(h as usize).saturating_mul(4);
    PROGRAM_PICTURES.with(|pictures| {
        let mut pictures = pictures.borrow_mut();
        let make = || {
            let mini = Camera {
                center: camera.screen_to_world(Vec2::new(x0 + w * 0.5, y0 + h * 0.5)),
                zoom: camera.zoom,
                screen: Vec2::new(w, h),
            };
            let mut scene = Scene::new();
            scene.background = [0, 0, 0, 0];
            scene.skin = picture_skin;
            scene.push(Primitive::Sprite {
                sprite,
                anchor,
                size,
                pivot,
                rotation,
                tint,
                flip_x,
                flip_y,
                hue_shift: true,
                effects,
                warp,
            });
            let image = render_scene(&scene, &mini, w as u32, h as u32, 1, atlases);
            let texture = Texture2D::from_rgba8(w as u16, h as u16, &image.rgba);
            texture.set_filter(FilterMode::Nearest);
            Some(texture)
        };
        if let Some(texture) = pictures.get_or_make(key, bytes, make) {
            draw_texture(texture, x0, y0, WHITE);
        }
    });
}

pub(super) const TAIL_WARP_MESH_SEGMENTS: usize = 6;
/// Maximum quads per macroquad draw call (SPEC-024): strictly below
/// `macroquad::conf::Conf::default()` (`10_000` vertices, `5_000` indices)
/// because macroquad clamps and warns when hitting or exceeding either cap.
pub(super) const DRAW_BATCH_MAX_QUADS: usize = 832;
pub(super) const BIBITE_BATCH_MAX_VERTICES: usize = DRAW_BATCH_MAX_QUADS * 4;
pub(super) const BIBITE_BATCH_MAX_INDICES: usize = DRAW_BATCH_MAX_QUADS * 6;
pub(super) const DOT_BATCH_MAX_POINTS: usize = DRAW_BATCH_MAX_QUADS;
pub(super) const DOT_BATCH_MAX_VERTICES: usize = DOT_BATCH_MAX_POINTS * 4;
pub(super) const DOT_BATCH_MAX_INDICES: usize = DOT_BATCH_MAX_POINTS * 6;

/// Returns `true` when appending a `segments`-strip sprite would exceed either
/// the vertex or index cap of a single macroquad draw call (SPEC-024 D2/D3).
#[must_use]
pub(super) const fn should_flush_bibite_batch(
    current_vertices: usize,
    current_indices: usize,
    segments: usize,
) -> bool {
    current_vertices + segments * 4 > BIBITE_BATCH_MAX_VERTICES
        || current_indices + segments * 6 > BIBITE_BATCH_MAX_INDICES
}

thread_local! {
    static BIBITE_SPRITE_BATCH: std::mem::ManuallyDrop<std::cell::RefCell<macroquad::models::Mesh>> =
        std::mem::ManuallyDrop::new(std::cell::RefCell::new(macroquad::models::Mesh {
            vertices: Vec::with_capacity(BIBITE_BATCH_MAX_VERTICES),
            indices: Vec::with_capacity(BIBITE_BATCH_MAX_INDICES),
            texture: None,
        }));
    static DOT_BATCH: std::mem::ManuallyDrop<std::cell::RefCell<macroquad::models::Mesh>> =
        std::mem::ManuallyDrop::new(std::cell::RefCell::new(macroquad::models::Mesh {
            vertices: Vec::with_capacity(DOT_BATCH_MAX_VERTICES),
            indices: Vec::with_capacity(DOT_BATCH_MAX_INDICES),
            texture: None,
        }));
}

/// Appends one pixel-aligned square to a screen-space mesh. Returns false for a non-finite centre,
/// as the old rectangle path did.
pub(super) fn append_dot_mesh(
    mesh: &mut macroquad::models::Mesh,
    camera: &Camera,
    dot: Dot,
) -> bool {
    use macroquad::models::Vertex;

    let centre = camera.world_to_screen(dot.center);
    if !centre.x.is_finite() || !centre.y.is_finite() {
        return false;
    }
    let side = (dot.half * 2.0 * camera.zoom).round().max(1.0);
    let left = (centre.x - side * 0.5).round();
    let top = (centre.y - side * 0.5).round();
    let right = left + side;
    let bottom = top + side;
    let base = mesh.vertices.len() as u16;
    let color = to_macroquad(dot.color);
    for (x, y) in [(left, top), (right, top), (right, bottom), (left, bottom)] {
        mesh.vertices.push(Vertex::new(x, y, 0.0, 0.0, 0.0, color));
    }
    mesh.indices
        .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    true
}

/// Draws dots as reusable mesh batches, keeping each chunk within u16 index range.
pub(super) fn draw_dots_mesh(camera: &Camera, dots: &[Dot]) {
    use macroquad::models::draw_mesh;

    for chunk in dots.chunks(DOT_BATCH_MAX_POINTS) {
        DOT_BATCH.with(|batch| {
            let mut mesh = batch.borrow_mut();
            debug_assert!(mesh.vertices.is_empty() && mesh.indices.is_empty());
            for &dot in chunk {
                append_dot_mesh(&mut mesh, camera, dot);
            }
            if !mesh.indices.is_empty() {
                draw_mesh(&mesh);
                mesh.vertices.clear();
                mesh.indices.clear();
            }
        });
    }
}

pub(super) fn bent_and_big(warp: Option<TailWarp>, size: Vec2, camera: &Camera) -> bool {
    warp.is_some_and(|warp| warp.angle0.abs().max(warp.angle1.abs()) > 0.01)
        && size.x.max(size.y) * camera.zoom > 24.0
}

/// Output-space displacement for one source row of the body sprite. `fill_sprite` samples the source at
/// `v - displacement`; the GPU mesh applies the inverse mapping by moving that source row by `displacement`.
pub(super) fn tail_warp_output_offset(
    u: f32,
    sprite: crate::assets::SpriteRef,
    warp: TailWarp,
) -> f32 {
    let along = 1.0 - u;
    if along <= warp.bend_row {
        return 0.0;
    }
    let t = ((along - warp.bend_row) / (1.0 - warp.bend_row).max(1e-4)).clamp(0.0, 1.0);
    let angle = warp.angle0 + (warp.angle1 - warp.angle0) * t;
    angle.tan() * (along - warp.bend_row) * sprite.rect[2] as f32 / (sprite.rect[3] as f32).max(1.0)
}

/// Appends a sprite quad (or the six tail strips) to the current atlas batch. Hurt and reaper values travel
/// in the otherwise unused vertex normal, so different bibites keep the same draw call.
#[allow(clippy::too_many_arguments)]
pub(super) fn append_bibite_sprite_mesh(
    camera: &Camera,
    texture: &macroquad::prelude::Texture2D,
    sprite: crate::assets::SpriteRef,
    anchor: Vec2,
    size: Vec2,
    pivot: Vec2,
    rotation: f32,
    tint: Rgba,
    flip_x: bool,
    flip_y: bool,
    warp: Option<TailWarp>,
    effects: [f32; 2],
) {
    use macroquad::models::{Vertex, draw_mesh};
    use macroquad::prelude::vec4;

    let destination = Vec2::new(
        (size.x * camera.zoom).max(1.0),
        (size.y * camera.zoom).max(1.0),
    );
    let anchor_screen = camera.world_to_screen(anchor);
    let (sin, cos) = (-rotation).sin_cos();
    let source = inset_sprite_source(sprite.rect, [destination.x, destination.y]);
    let tex_size = [texture.width().max(1.0), texture.height().max(1.0)];
    let color = to_macroquad(tint);
    let warp = warp.filter(|warp| bent_and_big(Some(*warp), size, camera));
    let segments = if warp.is_some() {
        TAIL_WARP_MESH_SEGMENTS
    } else {
        1
    };

    BIBITE_SPRITE_BATCH.with(|batch| {
        let mut mesh = batch.borrow_mut();
        if should_flush_bibite_batch(mesh.vertices.len(), mesh.indices.len(), segments) {
            draw_mesh(&mesh);
            mesh.vertices.clear();
            mesh.indices.clear();
        }
        if mesh.vertices.is_empty() {
            mesh.texture = Some(texture.clone());
        }

        for segment in 0..segments {
            let u0 = segment as f32 / segments as f32;
            let u1 = (segment + 1) as f32 / segments as f32;
            let base = mesh.vertices.len() as u16;
            for (u, v) in [(u0, 0.0), (u1, 0.0), (u1, 1.0), (u0, 1.0)] {
                let deformed_v =
                    warp.map_or(v, |warp| v + tail_warp_output_offset(u, sprite, warp));
                let local_x = (u - pivot.x) * destination.x;
                let local_y = (deformed_v - pivot.y) * destination.y;
                let screen_x = anchor_screen.x + cos * local_x - sin * local_y;
                let screen_y = anchor_screen.y + sin * local_x + cos * local_y;
                let sample_u = if flip_x { 1.0 - u } else { u };
                let sample_v = if flip_y { 1.0 - v } else { v };
                let atlas_u = (source[0] + sample_u * source[2]) / tex_size[0];
                let atlas_v = (source[1] + sample_v * source[3]) / tex_size[1];
                let mut vertex = Vertex::new(screen_x, screen_y, 0.0, atlas_u, atlas_v, color);
                vertex.normal = vec4(effects[0], effects[1], 0.0, 0.0);
                mesh.vertices.push(vertex);
            }
            mesh.indices
                .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    });
}

pub(super) fn flush_bibite_sprite_mesh() {
    use macroquad::models::draw_mesh;

    BIBITE_SPRITE_BATCH.with(|batch| {
        let mut mesh = batch.borrow_mut();
        if !mesh.indices.is_empty() {
            draw_mesh(&mesh);
            mesh.vertices.clear();
            mesh.indices.clear();
        }
    });
}

/// Draws the scene with macroquad. Call once per frame between
/// `clear_background`-equivalent setup and HUD drawing. When
/// `hue_material` is provided, `hue_shift` skin/eye/egg sprites use the GPU
/// hue-match material (the tint in the vertex colour, like the plain multiply);
/// everything else uses the default material. Without the material those
/// sprites are drawn from recoloured copies of their cells ([`Painting::Recoloured`]) when the software atlases are there (else they are multiplied with their
/// tint, which turns the blue art blue).
pub fn draw_scene(
    scene: &Scene,
    camera: &Camera,
    textures: &[macroquad::prelude::Texture2D],
    hue_material: Option<&GpuHueMaterial>,
    zone_material: Option<&GpuZoneMaterial>,
    atlases: &[Atlas],
) {
    use macroquad::material::gl_use_default_material;
    use macroquad::prelude::*;

    clear_background(to_macroquad(scene.background));
    // Hue effects are per vertex; consecutive sprites with the same atlas and material share one mesh draw.
    let mut hue_bound = false;
    let mut sprite_batch_key: Option<(Painting, u16)> = None;
    for primitive in &scene.primitives {
        let spun;
        let primitive = if let Primitive::Spinner { .. } = primitive {
            spun = spinner_sprite(*primitive);
            &spun
        } else {
            primitive
        };
        let painting = painting_of(
            primitive,
            camera,
            hue_material.is_some(),
            !atlases.is_empty(),
        );
        if let Primitive::Sprite {
            sprite,
            anchor,
            size,
            pivot,
            rotation,
            tint,
            flip_x,
            flip_y,
            effects,
            warp,
            ..
        } = primitive
            && matches!(painting, Painting::HueMaterial | Painting::Default)
        {
            let Some(texture) = textures.get(sprite.atlas as usize) else {
                if sprite_batch_key.is_some() {
                    flush_bibite_sprite_mesh();
                    sprite_batch_key = None;
                }
                continue;
            };
            let key = (painting, sprite.atlas);
            if sprite_batch_key != Some(key) {
                if sprite_batch_key.is_some() {
                    flush_bibite_sprite_mesh();
                }
                bind_painting_material(painting, hue_material, &mut hue_bound, scene.skin);
                sprite_batch_key = Some(key);
            }
            let vertex_effects = if painting == Painting::HueMaterial {
                [effects.hurt, effects.killer]
            } else {
                [0.0, 0.0]
            };
            append_bibite_sprite_mesh(
                camera,
                texture,
                *sprite,
                *anchor,
                *size,
                *pivot,
                *rotation,
                *tint,
                *flip_x,
                *flip_y,
                *warp,
                vertex_effects,
            );
            continue;
        }
        if sprite_batch_key.is_some() {
            flush_bibite_sprite_mesh();
            sprite_batch_key = None;
        }
        bind_painting_material(painting, hue_material, &mut hue_bound, scene.skin);
        match *primitive {
            // Turned into the sprite it is (above) before it gets here.
            Primitive::Spinner { .. } => {}
            // Squares a pixel across at the least, on the pixel grid (the software rasteriser's `draw_dots` does the same).
            Primitive::Dots { first, count } => {
                draw_dots_mesh(camera, scene.dots_of(first, count));
            }
            Primitive::Rect { min, max, color } => {
                let (x, y, w, h) = rect_screen(camera, min, max);
                draw_rectangle(x, y, w, h, to_macroquad(color));
            }
            Primitive::MicroscopeShade { start, fade } => {
                draw_microscope_shade(camera, start, fade, zone_material);
            }
            Primitive::RedBloom { fill, shade_end } => {
                draw_red_bloom(camera, scene.skin.time, fill, shade_end, zone_material);
            }
            Primitive::GridLines { .. } => {
                if let Some(material) = zone_material.and_then(|gpu| gpu.grid.as_ref()) {
                    draw_grid_gpu(material, camera, *primitive);
                    continue;
                }
                for (a, b, thickness, color) in grid_strokes(camera, *primitive) {
                    let (sa, sb) = (camera.world_to_screen(a), camera.world_to_screen(b));
                    draw_line(
                        sa.x,
                        sa.y,
                        sb.x,
                        sb.y,
                        screen_thickness(camera, thickness),
                        to_macroquad(color),
                    );
                }
            }
            Primitive::ZoneDisc { .. } => {
                if let Some(material) = zone_material {
                    draw_zone_gpu(material, camera, *primitive);
                } else {
                    draw_zone_disc(camera, *primitive);
                }
            }
            Primitive::BackgroundCells { color, cell } => {
                if let Some(material) = zone_material.and_then(|gpu| gpu.background.as_ref()) {
                    draw_background_gpu(material, camera, scene.skin.time, color, cell);
                } else {
                    draw_background_cells(camera, scene.skin.time, color, cell);
                }
            }
            Primitive::RadioField { center, radius } => {
                let view = camera.visible_world(0.0);
                radio_cells(center, radius, effect_time(), view, |a, b, paint| {
                    let (pa, pb) = (camera.world_to_screen(a), camera.world_to_screen(b));
                    let (x0, x1) = (pa.x.min(pb.x).round(), pa.x.max(pb.x).round());
                    let (y0, y1) = (pa.y.min(pb.y).round(), pa.y.max(pb.y).round());
                    if x1 > x0 && y1 > y0 {
                        draw_rectangle(x0, y0, x1 - x0, y1 - y0, to_macroquad(paint));
                    }
                });
            }
            Primitive::RectOutline {
                min,
                max,
                thickness,
                color,
            } => {
                let (x, y, w, h) = rect_screen(camera, min, max);
                let t = screen_thickness(camera, thickness);
                draw_rectangle_lines(x, y, w, h, t, to_macroquad(color));
            }
            Primitive::Circle {
                center,
                radius,
                color,
            } => {
                let p = camera.world_to_screen(center);
                let r = screen_radius(camera, radius, MIN_PELLET_PIXELS);
                draw_circle(p.x, p.y, r, to_macroquad(color));
            }
            Primitive::CircleOutline {
                center,
                radius,
                thickness,
                color,
            } => {
                let p = camera.world_to_screen(center);
                let r = screen_radius(camera, radius, MIN_PELLET_PIXELS);
                draw_circle_lines(
                    p.x,
                    p.y,
                    r,
                    screen_thickness(camera, thickness),
                    to_macroquad(color),
                );
            }
            Primitive::Ring {
                center,
                outer,
                inner,
                color,
            } => {
                draw_ring(camera, center, outer, inner, to_macroquad(color));
            }
            Primitive::Sector {
                center,
                radius,
                facing,
                half_angle,
                color,
            } => {
                let c = camera.world_to_screen(center);
                let steps = ((half_angle * 2.0).to_degrees() / 4.0)
                    .ceil()
                    .clamp(8.0, 96.0) as usize;
                let paint = to_macroquad(color);
                let rim = |a: f32| {
                    let direction = facing.rotate(a);
                    camera.world_to_screen(center + direction * radius)
                };
                let mut previous = rim(-half_angle);
                for step in 1..=steps {
                    let a = -half_angle + 2.0 * half_angle * step as f32 / steps as f32;
                    let next = rim(a);
                    draw_triangle(
                        macroquad::prelude::Vec2::new(c.x, c.y),
                        macroquad::prelude::Vec2::new(previous.x, previous.y),
                        macroquad::prelude::Vec2::new(next.x, next.y),
                        paint,
                    );
                    previous = next;
                }
            }
            Primitive::Diamond {
                center,
                half_diagonal,
                color,
            } => {
                let c = camera.world_to_screen(center);
                let r = half_diagonal * camera.zoom;
                let paint = to_macroquad(color);
                let (north, east, south, west) = (
                    macroquad::prelude::Vec2::new(c.x, c.y - r),
                    macroquad::prelude::Vec2::new(c.x + r, c.y),
                    macroquad::prelude::Vec2::new(c.x, c.y + r),
                    macroquad::prelude::Vec2::new(c.x - r, c.y),
                );
                draw_triangle(north, east, south, paint);
                draw_triangle(north, south, west, paint);
            }
            Primitive::Capsule {
                a,
                b,
                radius,
                color,
            } => {
                let sa = camera.world_to_screen(a);
                let sb = camera.world_to_screen(b);
                // The game's bodies are tiny; keep them clickable/visible when the
                // whole world is fitted by enforcing a minimum screen radius.
                let r = screen_radius(camera, radius, MIN_BODY_PIXELS);
                let paint = to_macroquad(color);
                // LOD: a one-pixel body is a dot, so skip the capsule's three
                // draw calls when zoomed far out (2k bibites stay 60 fps).
                if r < 1.6 || sa.distance(sb) < 0.01 {
                    draw_circle(sa.x, sa.y, r.max(0.8), paint);
                } else {
                    draw_line(sa.x, sa.y, sb.x, sb.y, r * 2.0, paint);
                    draw_circle(sa.x, sa.y, r, paint);
                    draw_circle(sb.x, sb.y, r, paint);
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
                // `hue_shift` selected the material above; the draw call is the same.
                hue_shift: _,
                effects,
                // TODO(tail): deform the macroquad sprite mesh once the window
                // tail path is validated; headless software path is authoritative.
                warp,
            } => {
                let Some(texture) = textures.get(sprite.atlas as usize) else {
                    continue;
                };
                // The special skins and a bent body seen big are drawn from the software picture (see `painting_of`), with the default material.
                if painting == Painting::Picture {
                    draw_program_sprite(
                        camera, scene.skin, atlases, sprite, anchor, size, pivot, rotation, tint,
                        flip_x, flip_y, effects, warp,
                    );
                    continue;
                }
                // Without the hue material a skin, eye or egg sprite comes from a recoloured copy of its cell (see `Painting::Recoloured`).
                if painting == Painting::Recoloured {
                    draw_recoloured_sprite(
                        camera, scene.skin, atlases, sprite, anchor, size, pivot, rotation, tint,
                        flip_x, flip_y, effects,
                    );
                    continue;
                }
                let anchor_screen = camera.world_to_screen(anchor);
                let anchor_glam = Vec2::new(anchor_screen.x, anchor_screen.y);
                let destination = Vec2::new(
                    (size.x * camera.zoom).max(1.0),
                    (size.y * camera.zoom).max(1.0),
                );
                // The cell the sprite is cut from, a little inset (`SPRITE_INSET_PIXELS`: the window's multisampled edge pixels must not reach the neighbouring cell).
                let source = inset_sprite_source(sprite.rect, [destination.x, destination.y]);
                let params = DrawTextureParams {
                    dest_size: Some(destination),
                    source: Some(Rect::new(source[0], source[1], source[2], source[3])),
                    // World y is up, screen y is down: negate the angle.
                    rotation: -rotation,
                    flip_x,
                    flip_y,
                    pivot: Some(anchor_glam),
                };
                // Batched sprite classes are emitted above; this path is only a defensive fallback.
                draw_texture_ex(
                    texture,
                    anchor_glam.x - pivot.x * destination.x,
                    anchor_glam.y - pivot.y * destination.y,
                    to_macroquad(tint),
                    params,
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
                draw_line(
                    sa.x,
                    sa.y,
                    sb.x,
                    sb.y,
                    screen_thickness(camera, thickness),
                    to_macroquad(color),
                );
            }
        }
    }
    if sprite_batch_key.is_some() {
        flush_bibite_sprite_mesh();
    }
    // The HUD that follows draws with macroquad's default material.
    if hue_bound {
        gl_use_default_material();
    }
}

/// Draws a filled annulus as a triangle strip (macroquad has no filled-ring
/// primitive; drawing an outer disc then an inner disc in the background colour
/// would erase whatever is underneath, so triangles are the correct choice).
pub(super) fn draw_ring(
    camera: &Camera,
    center: Vec2,
    outer: f32,
    inner: f32,
    color: macroquad::prelude::Color,
) {
    use macroquad::prelude::*;

    const SEGMENTS: usize = 96;
    let c = camera.world_to_screen(center);
    let r_outer = screen_radius(camera, outer, MIN_PELLET_PIXELS);
    let r_inner = screen_radius(camera, inner, 0.0).min(r_outer);
    for segment in 0..SEGMENTS {
        let t0 = segment as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let t1 = (segment + 1) as f32 / SEGMENTS as f32 * std::f32::consts::TAU;
        let (sin0, cos0) = t0.sin_cos();
        let (sin1, cos1) = t1.sin_cos();
        let outer0 = Vec2::new(c.x + cos0 * r_outer, c.y + sin0 * r_outer);
        let outer1 = Vec2::new(c.x + cos1 * r_outer, c.y + sin1 * r_outer);
        let inner0 = Vec2::new(c.x + cos0 * r_inner, c.y + sin0 * r_inner);
        let inner1 = Vec2::new(c.x + cos1 * r_inner, c.y + sin1 * r_inner);
        draw_triangle(outer0, outer1, inner0, color);
        draw_triangle(outer1, inner1, inner0, color);
    }
}

/// Screen-space rect `(x, y, w, h)` for the world-space rectangle.
pub(super) fn rect_screen(camera: &Camera, min: Vec2, max: Vec2) -> (f32, f32, f32, f32) {
    let a = camera.world_to_screen(min);
    let b = camera.world_to_screen(max);
    (
        a.x.min(b.x),
        a.y.min(b.y),
        (b.x - a.x).abs().max(0.0),
        (b.y - a.y).abs().max(0.0),
    )
}

/// Screen-space radius with a minimum in logical pixels.
pub(super) fn screen_radius(camera: &Camera, world_radius: f32, min_pixels: f32) -> f32 {
    (world_radius * camera.zoom).max(min_pixels)
}

/// Screen-space stroke width with a minimum of one logical pixel.
pub(super) fn screen_thickness(camera: &Camera, world_thickness: f32) -> f32 {
    (world_thickness * camera.zoom).max(1.0)
}

/// Converts the viewer's 8-bit RGBA to a macroquad colour.
#[must_use]
pub fn to_macroquad(color: Rgba) -> macroquad::prelude::Color {
    macroquad::prelude::Color::new(
        f32::from(color[0]) / 255.0,
        f32::from(color[1]) / 255.0,
        f32::from(color[2]) / 255.0,
        f32::from(color[3]) / 255.0,
    )
}
