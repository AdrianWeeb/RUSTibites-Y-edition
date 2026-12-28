//! Pure body math for a bibite: geometry, mass/inertia, energy/health accounting,
//! growth, ageing, damage and death bookkeeping.
//!
//! This module deliberately has **no dependency on the genome, brain, stores or
//! the settings façade**. Callers pass primitive parameter structs
//! ([`crate::body::BodySettings`], [`crate::body::BodyParams`], [`crate::body::GrowthGenes`]). B2 wires these to
//! `genome.rs`/`settings.rs`; the formulas here follow `Here/` (`BibiteBody.cs`
//! and organ scripts) and are unit-tested against starter-bibite numbers.
//!
//! Unity reference anchors (from `Here/`):
//! * `BibiteBody.cs` — the hub this mirrors.
//! * `BibiteGenes.cs` — gene-derived density/area formulas.
//! * `BibiteGrowth.cs` — growth ODE, maturity and growth energy cost.
//!
//! All values are `f32`; no allocation, no randomness, no I/O.

use crate::arena::Handle;
use crate::brain::{Brain, BrainInputs, BrainOutputs, InternalSenseSource, N_OUTPUTS, Output};
use crate::genome::{Gene, Genome, GenomeMeta, MutationFactor};
pub use crate::ids::EggId;
use crate::ids::{BibiteId, PelletId, ZoneId};
use crate::math::{EPS, PI, Vec2, clamp, clamp01, inv_lerp};
use crate::organs::{
    self, ArmorOrgan, BibiteSwallow, BiteDamageInput, Egg, EggLayer, EggTick, FatOrgan,
    InternalClock, LAYING_THRESHOLD, MOUTH_DEAD_ZONE, MaterialParams, MouthDerived, MouthSettings,
    MouthState, MovementInput, PHEROMONE_EMIT_PERIOD, PelletSwallow, PheromoneOrgan,
    PropulsionDerived, PropulsionSettings, PropulsionState, STOMACH_SLOTS, Stomach, StomachContent,
    StomachMaterial, bibite_bite_input, bite_chunk_area, bite_knockback_impulse,
    blend_turn_towards, compute_movement, egg_energy_investment, egg_required_energy,
    mouth_derived, movement_penalty, out_of_bound_dist_sq, pellet_bite_input, propulsion_derived,
    resolve_bite_damage, shade_avoidance_steering, try_swallow_bibite, try_swallow_pellet,
    void_avoidance_weight, world_wrap_position,
};
use crate::pellet::{MaterialKind, PelletPose, PelletStore};
use crate::pellet_sleep::{PelletSleep, REST_ROTATION_NOISE, STAMP_LEN};
use crate::pheromone::{PheromoneStore, bibite_emission_sum, bibite_emission_triggers};
use crate::physics as phys;
use rayon::prelude::*;

/// Physics ticks a mouth target survives without a fresh sensor overlap
/// (matches Unity's persistent OnTriggerEnter/Exit list across one missed
/// narrowphase tick).
const MOUTH_CONTACT_GRACE_DEFAULT: u8 = 0;

/// EXPERIMENT: `RUSTIBITES_GRACE=<ticks>` overrides the mouth contact grace.
fn mouth_contact_grace_ticks() -> u8 {
    static GRACE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *GRACE.get_or_init(|| {
        std::env::var("RUSTIBITES_GRACE")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(MOUTH_CONTACT_GRACE_DEFAULT)
    })
}
use crate::senses::SenseOutputs;
use crate::settings::{GrowthAtSpawn, SimSettings};

mod checkpoint;
mod corpse_sleep;
mod motion;
mod mouth;
mod params;
mod pellet_rows;
mod physics_bridge;
mod stomach;
mod store;
#[cfg(test)]
mod tests;
mod tick;

pub use corpse_sleep::CorpseSleepStats;
pub use motion::BodyMotion;
use motion::*;
use mouth::*;
pub use params::*;
use physics_bridge::*;
pub use stomach::*;
pub use store::*;
pub use tick::*;
