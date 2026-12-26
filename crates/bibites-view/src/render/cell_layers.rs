//! The cell layers of the game's two animated backgrounds: `Shader Graphs/background` (the experimental background) and `Shader Graphs/algeaBloom` (the Red
//! Death bloom).
//!
//! Each program draws four layers of thin borders between moving cells. The material values live here once, by name, and [`CellMaterial::slots`] puts them in
//! the order of the shaders' own constant buffers (`UnityPerMaterial`, read from `sharedassets2.assets`), so the headless picture and the window cannot
//! disagree.

/// One layer of cells (`_CellNSmooth`, `_CellNDensity`, `_CellNSize`, `_CellNThickness`, `_ParallaxAmountN`).
#[derive(Clone, Copy, Debug)]
pub(super) struct CellLayer {
    /// How soft the border is, as a multiple of its thickness.
    pub smooth: f32,
    /// Cells per world unit.
    pub density: f32,
    /// Distance from the cell's point, in cells, at which its border ends.
    pub size: f32,
    /// Width of the border, in cells.
    pub thickness: f32,
    /// How far below the world the layer lies, in world units.
    pub parallax: f32,
}

/// The four layers of a material and the speeds of their points (`_cellSpeed1` moves the first layer, `_cellSpeed2` the others).
#[derive(Clone, Copy, Debug)]
pub(super) struct CellMaterial {
    pub layers: [CellLayer; 4],
    pub speeds: [f32; 2],
}

/// `backgroundMat`.
pub(super) const BACKGROUND_CELLS: CellMaterial = CellMaterial {
    layers: [
        CellLayer {
            smooth: 1.49,
            density: 0.02,
            size: 0.8,
            thickness: 0.2,
            parallax: 100.0,
        },
        CellLayer {
            smooth: 1.75,
            density: 0.015,
            size: 0.8,
            thickness: 0.2,
            parallax: 200.0,
        },
        CellLayer {
            smooth: 1.87,
            density: 0.01,
            size: 0.8,
            thickness: 0.2,
            parallax: 500.0,
        },
        CellLayer {
            smooth: 2.0,
            density: 0.0075,
            size: 0.8,
            thickness: 0.3,
            parallax: 1000.0,
        },
    ],
    speeds: [0.1, 0.05],
};

/// `redAlgaeMat`.
pub(super) const RED_ALGAE_CELLS: CellMaterial = CellMaterial {
    layers: [
        CellLayer {
            smooth: 1.31,
            density: 0.01,
            size: 0.4,
            thickness: 0.3,
            parallax: -10.0,
        },
        CellLayer {
            smooth: 0.87,
            density: 0.01,
            size: 0.2,
            thickness: 0.2,
            parallax: 10.0,
        },
        CellLayer {
            smooth: 1.26,
            density: 0.0075,
            size: 0.2,
            thickness: 0.2,
            parallax: 50.0,
        },
        CellLayer {
            smooth: 1.6,
            density: 0.01,
            size: 0.6,
            thickness: 0.5,
            parallax: 100.0,
        },
    ],
    speeds: [0.25, 0.15],
};

impl CellMaterial {
    /// The six slots that hold the layers, in the order both programs share: from slot 7 of `background` and from slot 3 of `algeaBloom`. `last` is what the
    /// program keeps in the two components left (`_ShowTexture` and nothing, or `_Fill` and `_stepification`).
    pub(super) fn slots(&self, last: [f32; 2]) -> [[f32; 4]; 6] {
        let [one, two, three, four] = self.layers;
        let [speed_1, speed_2] = self.speeds;
        [
            [two.smooth, three.smooth, four.smooth, one.density],
            [one.size, three.density, four.density, one.thickness],
            [one.parallax, three.size, four.size, two.parallax],
            [two.thickness, three.thickness, four.thickness, one.smooth],
            [speed_1, three.parallax, four.parallax, two.density],
            [speed_2, two.size, last[0], last[1]],
        ]
    }
}
