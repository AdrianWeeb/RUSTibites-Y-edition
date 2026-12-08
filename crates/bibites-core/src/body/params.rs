use super::*;

// ---------------------------------------------------------------------------
// Structural constants (spec 02 §1.3, §1.7, §3)
// ---------------------------------------------------------------------------

/// `baseBodyArea = 80 * d2Size` (`BibiteGenes.cs:87,133`; `BibiteBody.cs:298`).
pub const AREA_PER_D2: f32 = 80.0;
/// `bodyLength = 12.5 * d1Size` (`BibiteGenes.cs:89`; `BibiteBody.cs:296`).
pub const LENGTH_PER_D1: f32 = 12.5;
/// `NormalBodyPointAtSize1` — declared in `BibiteBody.cs:69` but unused in the game.
pub const BODY_POINT_AT_SIZE_1: f32 = 100.0;
/// Fat inflation fraction at maximum overflow: `maxInflateAmount = area * 0.35`
/// (`BibiteFatOrgan.cs:52,85`).
pub const FAT_INFLATE_FRACTION: f32 = 0.35;
/// Capsule collider offset (local units) at `inflateFactor = 0` (`BibiteBody.cs:733`).
pub const CAPSULE_OFFSET_NOT_INFLATED: f32 = -4.7;
/// Capsule collider offset (local units) at `inflateFactor = 1` (`BibiteBody.cs:733`).
pub const CAPSULE_OFFSET_FULLY_INFLATED: f32 = -5.5;
/// Capsule collider width (local units) at `inflateFactor = 0` (`BibiteBody.cs:734`).
pub const CAPSULE_WIDTH_NOT_INFLATED: f32 = 5.0;
/// Capsule collider width (local units) at `inflateFactor = 1` (`BibiteBody.cs:734`).
pub const CAPSULE_WIDTH_FULLY_INFLATED: f32 = 8.5;
/// Capsule collider height (local units) at `inflateFactor = 0` (`BibiteBody.cs:734`).
pub const CAPSULE_HEIGHT_NOT_INFLATED: f32 = 7.0;
/// Capsule collider height (local units) at `inflateFactor = 1` (`BibiteBody.cs:734`).
pub const CAPSULE_HEIGHT_FULLY_INFLATED: f32 = 10.5;

/// Multiplicative decay base of `attackedDmg` per second (`BibiteBody.cs:624`).
pub const ATTACKED_DMG_DECAY_BASE: f32 = 0.707_16;
/// Linear decay of `attackedDmg` per second (`BibiteBody.cs:624`).
pub const ATTACKED_DMG_DECAY_LINEAR: f32 = 0.003;
/// Ongoing bites apply `dt / (5 * bitePeriod)` of the base damage
/// (`BibiteMouth.cs:720-723`).
pub const ONGOING_BITE_PERIODS: f32 = 5.0;

// ---------------------------------------------------------------------------
// Tunable settings subset needed by body math (spec 02 §12.1)
// ---------------------------------------------------------------------------

/// Tunable settings used by the pure body math. Defaults are the game's
/// scenario defaults. B2 replaces this with the fields from `settings.rs`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodySettings {
    /// `healthPerArea` — max HP per u² of base body area. Default `1.25`.
    pub health_per_area: f32,
    /// `storableEnergyPerArea` — active energy per u². Default `1.5`.
    pub storable_energy_per_area: f32,
    /// `bibiteMassDensity` — grams per u². Default `0.025`.
    pub bibite_mass_density: f32,
    /// `baseBodyGrowthCost` — energy per u² of body built. Default `2.0`.
    pub base_body_growth_cost: f32,
    /// `viewAngleAddedCost` — extra body energy density per degree of FOV. Default `0.003`.
    pub view_angle_added_cost: f32,
    /// `viewRadiusAddedCost` — extra body energy density per unit view radius. Default `0.002`.
    pub view_radius_added_cost: f32,
    /// `MatterMaterialManager.Armor.EnergyDensity`, used by `BodyEnergyDensity`.
    /// Default `1.5` E/u².
    pub armor_energy_density: f32,
    /// `healthEnergyFactor` — blood energy density relative to body density. Default `0.5`.
    pub health_energy_factor: f32,
    /// `baseMetabolismCost` — E/(u²·s). Default `0.001`.
    pub base_metabolism_cost: f32,
    /// `energyUsageEfficiency` — base of `efficiency^SpeedRatio`. Default `0.8`.
    pub energy_usage_efficiency: f32,
    /// `healRate` — fraction of max HP per second at size 1. Default `0.001`.
    pub heal_rate: f32,
    /// `healPowerFactor` — size exponent of healing. Default `1.0`.
    pub heal_power_factor: f32,
    /// `healEfficiency` — energy-to-health multiplier divisor. Default `1.0`.
    pub heal_efficiency: f32,
    /// `ageingThreshold` — hours until ageing starts at SpeedRatio 1. Default `1.0`.
    pub base_aging_threshold: f32,
    /// `ageStrengthPenalties` — strength loss per ageing factor unit. Default `0.25`.
    pub age_strength_penalties: f32,
    /// `ageMetabolismPenalties` — metabolism increase per ageing factor unit. Default `0.5`.
    pub age_metabolism_penalties: f32,
    /// `corpseDecayFactor` — metabolism multiplier of corpse decay. Default `1.0`.
    pub corpse_decay_factor: f32,
    /// `dragCoefficient` — drag constant. Default `5.0`.
    pub drag_coefficient: f32,
    /// `collisionDamageConstant` — damage per u/s above the threshold. Default `0.1`.
    pub collision_damage_constant: f32,
    /// `collisionDamageThreshold` — minimum collision speed to hurt. Default `50.0`.
    pub collision_damage_threshold: f32,
    /// `bitingDamageFactor` — damage multiplier of a bite. Default `5.0`.
    pub biting_damage_factor: f32,
    /// Energy-material energy density (E per energy unit).
    ///
    /// PARITY-CAPTURED(BQ-1): `MatterMaterialManager.Energy.EnergyDensity = 1.0`
    /// (`NormalEnergyAtScale1` = 20 with `NormalAmountAtScale1` = 20).
    pub energy_material_density: f32,
    /// Health-material energy density (E per HP).
    ///
    /// PARITY-CAPTURED(BQ-1): `MatterMaterialManager.Health.EnergyDensity = 0.25`
    /// (`NormalEnergyAtScale1` = 5 with `NormalAmountAtScale1` = 20). Used for
    /// starvation damage (`UseEnergy` deficit -> HP, 4 HP per energy unit) and
    /// for the corpse energy offset/decay.
    pub health_material_density: f32,
}

impl Default for BodySettings {
    fn default() -> Self {
        Self {
            health_per_area: 1.25,
            storable_energy_per_area: 1.5,
            bibite_mass_density: 0.025,
            base_body_growth_cost: 2.0,
            view_angle_added_cost: 0.003,
            view_radius_added_cost: 0.002,
            armor_energy_density: 1.5,
            health_energy_factor: 0.5,
            base_metabolism_cost: 0.001,
            energy_usage_efficiency: 0.8,
            heal_rate: 0.001,
            heal_power_factor: 1.0,
            heal_efficiency: 1.0,
            base_aging_threshold: 1.0,
            age_strength_penalties: 0.25,
            age_metabolism_penalties: 0.5,
            corpse_decay_factor: 1.0,
            drag_coefficient: 5.0,
            collision_damage_constant: 0.1,
            collision_damage_threshold: 50.0,
            biting_damage_factor: 5.0,
            energy_material_density: 1.0,
            health_material_density: 0.25,
        }
    }
}

// ---------------------------------------------------------------------------
// Per-bibite gene-derived parameters
// ---------------------------------------------------------------------------

/// Per-bibite gene-derived constants used by body math.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyParams {
    /// `SpeedRatio` gene (`metabolicRate` in the C#).
    pub metabolic_rate: f32,
    /// `energyUsageEfficiency ^ SpeedRatio` (`BibiteGenes.cs:137`).
    pub metabolic_efficiency: f32,
    /// `gene.BodyEnergyDensity` (E/u²) (`BibiteGenes.cs:121`).
    pub base_energy_density: f32,
    /// `BodyEnergyDensity * healthEnergyFactor` (E per HP) (`BibiteGenes.cs:123`).
    pub health_energy_ratio: f32,
    /// `BodyEnergyDensity * (1 + healthEnergyFactor)` (E/u²) (`BibiteGenes.cs:119`).
    pub sum_body_health_energy_ratio: f32,
    /// Health-material energy density used to convert energy debt to HP
    /// (0.25 E/HP captured from the game; 1 energy unit of debt = 4 HP).
    pub health_material_density: f32,
}

impl BodyParams {
    /// Builds the parameters from gene-derived density and `SpeedRatio`.
    ///
    /// `base_energy_density` is [`body_energy_density`]'s result (the genome
    /// module computes it in B2).
    pub fn new(metabolic_rate: f32, base_energy_density: f32, settings: &BodySettings) -> Self {
        let health_energy_ratio = base_energy_density * settings.health_energy_factor;
        Self {
            metabolic_rate,
            metabolic_efficiency: settings.energy_usage_efficiency.powf(metabolic_rate),
            base_energy_density,
            health_energy_ratio,
            sum_body_health_energy_ratio: base_energy_density
                * (1.0 + settings.health_energy_factor),
            health_material_density: settings.health_material_density,
        }
    }

    /// Convenience constructor from the genes that feed [`body_energy_density`].
    pub fn from_genes(
        metabolic_rate: f32,
        view_angle: f32,
        view_radius: f32,
        armor_area_portion: f32,
        settings: &BodySettings,
    ) -> Self {
        Self::new(
            metabolic_rate,
            body_energy_density(view_angle, view_radius, armor_area_portion, settings),
            settings,
        )
    }
}

/// `BodyEnergyDensity = baseBodyGrowthCost + ViewAngle*cost + ViewRadius*cost
/// + armorPortion*Armor.EnergyDensity` (`BibiteGenes.cs:121`).
pub fn body_energy_density(
    view_angle: f32,
    view_radius: f32,
    armor_area_portion: f32,
    settings: &BodySettings,
) -> f32 {
    settings.base_body_growth_cost
        + view_angle * settings.view_angle_added_cost
        + view_radius * settings.view_radius_added_cost
        + armor_area_portion * settings.armor_energy_density
}

// ---------------------------------------------------------------------------
// Matter pools (Energy / Health)
// ---------------------------------------------------------------------------

/// A game `Matter` pool: an `amount` of a material with a `max_amount` and an
/// energy density (E per amount unit). `Matter.cs:8-57`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MatterPool {
    /// Current amount (E for energy, HP for health).
    pub amount: f32,
    /// Maximum amount; not clamped when changed (matches the game's
    /// `Energy.MaxAmount = ...` assignment in `Set2DSize`).
    pub max_amount: f32,
    /// Energy per amount unit (1.0 for energy; `health_material_density` for HP).
    pub density: f32,
}

impl MatterPool {
    /// Creates a pool.
    pub fn new(amount: f32, max_amount: f32, density: f32) -> Self {
        Self {
            amount,
            max_amount,
            density,
        }
    }

    /// `max(amount / max_amount, 0)`; `0` when the maximum is not positive
    /// (`Matter.cs:16`).
    pub fn fullness(&self) -> f32 {
        if self.max_amount > 0.0 {
            (self.amount / self.max_amount).max(0.0)
        } else {
            0.0
        }
    }

    /// `max(amount - max_amount, 0)` (`Matter.cs:22`).
    pub fn overflow(&self) -> f32 {
        (self.amount - self.max_amount).max(0.0)
    }

    /// `max(max_amount - amount, 0)` (`Matter.cs:24`).
    pub fn available(&self) -> f32 {
        (self.max_amount - self.amount).max(0.0)
    }

    /// `Mathf.Approximately(amount, 0)` equivalent (`Matter.cs:18`).
    pub fn is_empty(&self) -> bool {
        self.amount.abs() <= EPS
    }

    /// `Mathf.Approximately(available, 0)` equivalent (`Matter.cs:20`).
    pub fn is_full(&self) -> bool {
        self.available() <= EPS
    }

    /// `sqrt(amount / PI)` — the circular radius of the amount (`Matter.cs:26`).
    pub fn radius(&self) -> f32 {
        (self.amount / PI).sqrt()
    }

    /// `amount * density`.
    pub fn energy(&self) -> f32 {
        self.amount * self.density
    }

    /// Converts an amount of this matter to energy (`MatterMaterial.EnergyOfAmount`).
    pub fn energy_of_amount(&self, amount: f32) -> f32 {
        amount * self.density
    }

    /// Converts energy to an amount of this matter (`MatterMaterial.AmountOfEnergy`).
    pub fn amount_of_energy(&self, energy: f32) -> f32 {
        energy / self.density
    }
}

// ---------------------------------------------------------------------------
// Geometry
// ---------------------------------------------------------------------------

/// Local-space capsule collider shape (`CapsuleCollider2D`; size and offset are
/// multiplied by `d1Size` by the transform scale). `BibiteBody.cs:728-737`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CapsuleGeometry {
    /// Local width × height.
    pub size: Vec2,
    /// Local offset from the body origin.
    pub offset: Vec2,
}

impl CapsuleGeometry {
    /// Capsule shape at a given inflation factor (`BibiteBody.UpdateInflateFactor`).
    pub fn at_inflate(inflate_factor: f32) -> Self {
        let t = clamp01(inflate_factor);
        Self {
            size: Vec2::new(
                crate::math::lerp(CAPSULE_WIDTH_NOT_INFLATED, CAPSULE_WIDTH_FULLY_INFLATED, t),
                crate::math::lerp(
                    CAPSULE_HEIGHT_NOT_INFLATED,
                    CAPSULE_HEIGHT_FULLY_INFLATED,
                    t,
                ),
            ),
            offset: Vec2::new(
                0.0,
                crate::math::lerp(
                    CAPSULE_OFFSET_NOT_INFLATED,
                    CAPSULE_OFFSET_FULLY_INFLATED,
                    t,
                ),
            ),
        }
    }

    /// World-space shape after applying the body's uniform scale (`d1Size`).
    pub fn scaled(&self, d1_size: f32) -> Self {
        Self {
            size: self.size * d1_size,
            offset: self.offset * d1_size,
        }
    }
}

/// Derived body geometry. Recomputing this is the Rust equivalent of
/// `BibiteBody.Set2DSize`/`UpdateInflateFactor`/`UpdateMetabolism` geometry
/// side effects (`BibiteBody.cs:699-748`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BodyGeometry {
    /// `d2Size` state variable (`growth * SizeRatio²`).
    pub d2_size: f32,
    /// `sqrt(d2Size)` (`BibiteBody.cs:705`).
    pub d1_size: f32,
    /// `80 * d2Size` (`BibiteBody.cs:298`).
    pub base_body_area: f32,
    /// `12.5 * d1Size` (`BibiteBody.cs:296`).
    pub body_length: f32,
    /// Fat inflation factor, `0..=1` (`BibiteFatOrgan.cs:118-126`).
    pub inflate_factor: f32,
    /// `base_body_area * (1 + inflate_factor)` (`BibiteBody.cs:300`).
    pub real_body_area: f32,
    /// `sqrt(real_body_area / PI)` (`BibiteBody.cs:250`).
    pub effective_radius: f32,
    /// Armor shell thickness supplied by the armor organ; reduces the bite
    /// radius (`BibiteBody.cs:252`, `BibiteArmor.cs:58-62`).
    pub armor_thickness: f32,
    /// `effective_radius - armor_thickness` (`BibiteBody.cs:252`).
    pub internals_radius: f32,
    /// `bibiteMassDensity * base_body_area` (`BibiteBody.cs:724`).
    pub base_mass: f32,
    /// `healthPerArea * base_body_area` (`BibiteBody.cs:719`).
    pub max_health: f32,
    /// `base_body_area * storableEnergyPerArea` (`BibiteBody.cs:720`).
    pub max_energy: f32,
}

impl BodyGeometry {
    /// Builds geometry for a size and inflation state with no armor.
    pub fn from_d2(d2_size: f32, inflate_factor: f32, settings: &BodySettings) -> Self {
        let mut geometry = Self {
            d2_size,
            inflate_factor,
            ..Self::default()
        };
        geometry.recompute(settings);
        geometry
    }

    /// Recomputes all derived quantities from `d2_size`, `inflate_factor` and
    /// `armor_thickness`.
    ///
    /// Mirrors `Set2DSize` (area/length/mass/caps) plus `realBodyArea` and the
    /// two radii. Deliberately does **not** clamp `d2_size`: a negative value
    /// produces the same NaN the game would.
    pub fn recompute(&mut self, settings: &BodySettings) {
        self.d1_size = self.d2_size.sqrt();
        self.base_body_area = AREA_PER_D2 * self.d2_size;
        self.body_length = LENGTH_PER_D1 * self.d1_size;
        self.real_body_area = self.base_body_area * (1.0 + self.inflate_factor);
        self.effective_radius = (self.real_body_area / PI).sqrt();
        self.internals_radius = self.effective_radius - self.armor_thickness;
        self.base_mass = settings.bibite_mass_density * self.base_body_area;
        self.max_health = settings.health_per_area * self.base_body_area;
        self.max_energy = self.base_body_area * settings.storable_energy_per_area;
    }

    /// Sets the size and recomputes; returns the delta of `base_body_area`
    /// (`num2` in `Set2DSize`, `BibiteBody.cs:703-706`: `(new_size - d2Size) * 80`).
    pub fn set_d2(&mut self, new_d2_size: f32, settings: &BodySettings) -> f32 {
        let delta_d2 = new_d2_size - self.d2_size;
        self.d2_size = new_d2_size;
        self.recompute(settings);
        delta_d2 * AREA_PER_D2
    }

    /// Sets the fat inflation factor and recomputes area/radii.
    pub fn set_inflate(&mut self, inflate_factor: f32, settings: &BodySettings) {
        self.inflate_factor = inflate_factor;
        self.recompute(settings);
    }

    /// Sets the armor thickness (owned by the armor organ) and recomputes the
    /// internal radius.
    pub fn set_armor_thickness(&mut self, armor_thickness: f32) {
        self.armor_thickness = armor_thickness;
        self.internals_radius = self.effective_radius - armor_thickness;
    }

    /// Capsule collider shape at the current inflation factor.
    pub fn capsule(&self) -> CapsuleGeometry {
        CapsuleGeometry::at_inflate(self.inflate_factor)
    }

    /// Uniform sprite/transform scale (`Vector3.one * d1Size`,
    /// `BibiteBody.cs:709`).
    pub fn sprite_scale(&self) -> f32 {
        self.d1_size
    }

    /// `energyDensity = totalEnergy / realBodyArea` (`BibiteBody.cs:302`).
    pub fn energy_density(&self, total_energy: f32) -> f32 {
        total_energy / self.real_body_area
    }
}

// ---------------------------------------------------------------------------
// Aggregate body dynamics
// ---------------------------------------------------------------------------

/// Mass contributions of the mass-bearing organs (`BibiteBody.mass`,
/// `BibiteBody.cs:230`). The mouth and propulsion organs contribute zero.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OrganMasses {
    /// Stomach content mass (content mass × `stomachContentContribution`).
    pub stomach: f32,
    /// Stored-egg mass (`eggMassDensity * eggSize * eggProgress`).
    pub egg_layer: f32,
    /// Fat reserve mass.
    pub fat: f32,
    /// Armor shell mass.
    pub armor: f32,
}

impl OrganMasses {
    /// Sum of all organ masses.
    pub fn total(&self) -> f32 {
        self.stomach + self.egg_layer + self.fat + self.armor
    }
}

/// Rigid-body properties derived from the body (`BibiteBody.cs:636-637,741-742`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RigidBodyProperties {
    /// `rb2d.mass` (g).
    pub mass: f32,
    /// `rb2d.inertia = mass / 2 * realBodyArea / PI` (mass·u²).
    pub inertia: f32,
    /// `rb2d.linearDamping = dragCoefficient * d1Size / mass`.
    pub linear_damping: f32,
    /// `rb2d.angularDamping`, equal to the linear damping.
    pub angular_damping: f32,
}

/// Result of a generic energy spend.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EnergySpend {
    /// Energy actually removed from the active pool (after efficiency).
    pub energy: f32,
    /// Health damage caused by an energy deficit (0 when the pool covered it).
    pub health_damage: f32,
    /// True when the spend killed the bibite.
    pub died: bool,
    /// True when the health debt was applied while already dead (corpse burst).
    pub exploded: bool,
}

/// Result of a damage application.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HurtReport {
    /// Damage actually applied (capped at `health + 0.01`).
    pub dealt: f32,
    /// True when the hit took health below zero for a living bibite.
    pub died: bool,
    /// True when the hit took a corpse below zero (corpse bursts into meat).
    pub exploded: bool,
}

/// Result of a bite (`BibiteBody.Attack`, `BibiteBody.cs:750-760`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AttackReport {
    /// Damage actually applied.
    pub dealt: f32,
    /// True when the victim died from this bite.
    pub died: bool,
    /// True when a corpse burst into meat from this bite.
    pub exploded: bool,
    /// Energy value of the flesh/blood removed (`dealt * HealthEnergyRatio`).
    pub energy_value: f32,
}

/// Result of a healing tick.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HealReport {
    /// Hit points gained (negative if `want_to_heal` is negative).
    pub hp: f32,
    /// Energy cost of the healing (before metabolic efficiency).
    pub energy_cost: f32,
    /// Spend outcome (includes efficiency and starvation damage).
    pub spend: EnergySpend,
}

/// Result of a size change (`Set2DSize`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SizeChange {
    /// Delta of `base_body_area` (the C# `num2`).
    pub delta_area: f32,
    /// Energy required to build that area (`delta_area * BodyEnergyDensity *
    /// (1 + healthEnergyFactor)`).
    pub energy_cost: f32,
}

/// Result of applying birth size (`StartBody`, `BibiteBody.cs:413-441`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BirthReport {
    /// Geometry/energy change of the initial size.
    pub size_change: SizeChange,
    /// Spend of the initial body build (no efficiency applied).
    pub build_spend: EnergySpend,
    /// Spend that removes the energy overflow above the new maximum.
    pub overflow_spend: EnergySpend,
}

/// Result of growing one size step (`BibiteGrowth.SetMaturity`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GrowthApplication {
    /// Geometry/energy change of the size update.
    pub size_change: SizeChange,
    /// Spend of the growth cost (metabolic efficiency applied).
    pub spend: EnergySpend,
    /// `growthCost / growthUpdatePeriod` (E/s, used by `EnergyFlowRate`).
    pub growth_cost_rate: f32,
}

/// Signal convention used for the collision normal speed.
///
/// ASSUMPTION(BQ-4): Unity does not document whether
/// `dot(contact.normal, collision.relativeVelocity)` is positive for a
/// head-on approach. The game uses it raw (`BibitePart.cs:57`); parity capture
/// will tell us whether [`AsIs`](CollisionSign::AsIs) or
/// [`Flipped`](CollisionSign::Flipped) is correct. [`Absolute`](CollisionSign::Absolute)
/// is a safe fallback if the sign proves irrelevant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CollisionSign {
    /// Use the raw dot product (mirrors the decompiled source).
    #[default]
    AsIs,
    /// Use the negated dot product.
    Flipped,
    /// Use the absolute value.
    Absolute,
}

/// Outcome of entering the corpse state (`BibiteBody.Die`, `BibiteBody.cs:788-833`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct DeathReport {
    /// The bibite became a decaying corpse.
    pub became_corpse: bool,
    /// The body was swallowed: destroy it and do not spawn meat.
    pub swallowed_and_destroyed: bool,
    /// Meat energy to spawn immediately (no corpses setting), or `None`.
    pub meat_energy: Option<f32>,
    /// True when the bibite was not born yet, so no corpse/meat is produced.
    pub unborn_no_meat: bool,
}

/// One corpse tick (`BibiteBody.CorpseUpdate`, `BibiteBody.cs:641-648`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CorpseTick {
    /// Health damage from the corpse's own metabolism.
    pub health_damage: f32,
    /// Visual decay factor in `0..=1`.
    pub corpse_decay: f32,
    /// True when the corpse fell below zero health and bursts into meat.
    pub exploded: bool,
}

// ---------------------------------------------------------------------------
// Body state
// ---------------------------------------------------------------------------

/// Pure body state: geometry + energy/health pools + damage/lifecycle
/// bookkeeping. This is the Rust analogue of the `BibiteBody` fields that are
/// not organs or the brain.
///
/// The fields are laid out in the order they are declared, the ones the turn of a bibite writes first, then those it only reads
/// (see [`BibiteRecord`]).
#[derive(Clone, Debug, PartialEq)]
#[repr(C)]
pub struct BodyState {
    /// Runtime-only cumulative energy removed via [`BodyState::use_energy`]
    /// (E; never serialized / fingerprinted).
    pub energy_spent_total: f64,
    /// Runtime-only cumulative energy accepted via [`BodyState::gain_energy`]
    /// (E; never serialized / fingerprinted).
    pub energy_gained_total: f64,
    /// Active energy pool (E).
    pub energy: MatterPool,
    /// Health pool (HP).
    pub health: MatterPool,
    /// Pain accumulator (`attackedDmg`, `BibiteBody.cs:622-625`).
    pub attacked_dmg: f32,
    /// Total bite damage suffered (`totalDamageSuffered`).
    pub total_damage_suffered: f32,
    /// Last healing tick's energy rate (E/s), used by `EnergyFlowRate`.
    pub healing_rate_energy_cost: f32,
    /// Last movement cost (E/s, `BibitePropulsion.movementCost`), used by `EnergyFlowRate`. Not saved.
    pub movement_cost: f32,
    /// Base metabolism (E/s), including the ageing penalty
    /// (`BibiteBody.cs:745-748`).
    pub metabolism: f32,
    /// Number of *distinct* first bites taken (`timesAttacked`).
    pub times_attacked: u32,
    /// Energy subtracted from a corpse's meat value
    /// (`corpseEnergyOffset`, `BibiteBody.cs:828`).
    pub corpse_energy_offset: f32,
    /// Visual corpse decay in `0..=1`.
    pub corpse_decay: f32,
    /// Set when death starts (`dying`).
    pub dying: bool,
    /// Corpse flag (`dead`).
    pub dead: bool,
    /// Runtime-only (never saved): how many `Hurting` calls of this tick left the health below zero of a body that was not dead yet.
    /// The game's `Die()` runs on the first and, with corpses off, bursts the body into its meat pile on the spot; the body is only
    /// destroyed at the end of the frame, so every `UseEnergy` / `Attack` after the first one finds a dead body below zero health and
    /// bursts it again: one more meat pile (and one more stomach spill) per call. A starving body gets four (metabolism, fat,
    /// muscles, healing). Read by [`BibiteStore::die_now`], reset by [`BodyState::die`].
    pub death_hurts: u8,
    /// Gene-derived parameters.
    pub params: BodyParams,
    /// Derived geometry (size, area, radii, caps).
    pub geometry: BodyGeometry,
}

impl BodyState {
    /// Creates an empty body (size 0) with pools at 0 for the given params.
    pub fn new(params: BodyParams, settings: &BodySettings) -> Self {
        Self {
            geometry: BodyGeometry::default(),
            params,
            energy: MatterPool::new(0.0, 0.0, settings.energy_material_density),
            health: MatterPool::new(0.0, 0.0, settings.health_material_density),
            metabolism: 0.0,
            healing_rate_energy_cost: 0.0,
            movement_cost: 0.0,
            attacked_dmg: 0.0,
            times_attacked: 0,
            total_damage_suffered: 0.0,
            dying: false,
            dead: false,
            death_hurts: 0,
            corpse_energy_offset: 0.0,
            corpse_decay: 0.0,
            energy_gained_total: 0.0,
            energy_spent_total: 0.0,
        }
    }

    /// Builds a body at a given size and full health/energy (load/spawn path
    /// minus the birth energy spend; see [`BodyState::birth`]).
    pub fn with_size(
        params: BodyParams,
        d2_size: f32,
        health: f32,
        energy: f32,
        settings: &BodySettings,
    ) -> Self {
        let mut body = Self::new(params, settings);
        body.geometry = BodyGeometry::from_d2(d2_size, 0.0, settings);
        body.health = MatterPool::new(
            health,
            body.geometry.max_health,
            settings.health_material_density,
        );
        body.energy = MatterPool::new(
            energy,
            body.geometry.max_energy,
            settings.energy_material_density,
        );
        body
    }

    /// `body.mass` = base mass + mass-bearing organs (`BibiteBody.cs:230`).
    pub fn mass(&self, organs: OrganMasses) -> f32 {
        self.geometry.base_mass + organs.total()
    }

    /// Rigid-body properties for the current geometry and organ masses
    /// (`BibiteBody.cs:636-637,741-742`).
    pub fn rigid_body(&self, organs: OrganMasses, settings: &BodySettings) -> RigidBodyProperties {
        let mass = self.mass(organs);
        let inertia = if mass != 0.0 {
            mass / 2.0 * self.geometry.real_body_area / PI
        } else {
            0.0
        };
        let damping = if mass > 0.0 {
            settings.drag_coefficient * self.geometry.d1_size / mass
        } else {
            0.0
        };
        RigidBodyProperties {
            mass,
            inertia,
            linear_damping: damping,
            angular_damping: damping,
        }
    }

    /// `Energy.Amount / Energy.MaxAmount`.
    pub fn energy_ratio(&self) -> f32 {
        self.energy.fullness()
    }

    /// The brain's energy input, exactly `NEATBrain.UpdateSenses`: `Energy.Amount / Energy.MaxAmount` with no floor at 0 (unlike `Matter.fullness`, which
    /// [`Self::energy_ratio`] copies) and no guard for a zero maximum (the division gives the game's inf/NaN).
    #[inline]
    pub fn brain_energy_ratio(&self) -> f32 {
        self.energy.amount / self.energy.max_amount
    }

    /// The brain's life input, exactly `BibiteBody.healthRatio`: `Health.Amount / Health.MaxAmount`, unguarded as in the game.
    #[inline]
    pub fn brain_health_ratio(&self) -> f32 {
        self.health.amount / self.health.max_amount
    }

    /// `Health.Amount / Health.MaxAmount`.
    pub fn health_ratio(&self) -> f32 {
        if self.health.max_amount > 0.0 {
            self.health.amount / self.health.max_amount
        } else {
            0.0
        }
    }

    /// `totalEnergy` (`BibiteBody.cs:256-266`). `extra_stored_energy` is the
    /// stored-egg energy plus fat-reserve energy, which live in organs.
    pub fn total_energy(&self, extra_stored_energy: f32) -> f32 {
        let corpse_offset = if self.dead {
            self.corpse_energy_offset
        } else {
            0.0
        };
        self.params.sum_body_health_energy_ratio * self.geometry.base_body_area
            + self.energy.amount
            + extra_stored_energy
            - corpse_offset
    }

    /// Energy content of a full health bar (`Health.Material.EnergyOfAmount(max)`).
    pub fn health_energy_of_max(&self) -> f32 {
        self.health.max_amount * self.params.health_material_density
    }

    /// Recomputes [`BodyState::metabolism`] from the area and the current age.
    /// This is the Rust equivalent of `BibiteBody.UpdateMetabolism`
    /// (`BibiteBody.cs:745-748`), which the game calls on `Set2DSize` and every
    /// 120 s of ageing.
    pub fn update_metabolism(&mut self, age_hours: f32, settings: &BodySettings) {
        let factor = ageing_factor(
            age_hours,
            settings.base_aging_threshold,
            self.params.metabolic_rate,
        );
        self.metabolism = settings.base_metabolism_cost
            * self.geometry.base_body_area
            * (1.0 + factor * settings.age_metabolism_penalties);
    }

    /// `(1/d2Size)^healPowerFactor * healRate * SpeedRatio` — fraction of max
    /// HP per second (`BibiteBody.cs:244`).
    pub fn heal_max_rate(&self, settings: &BodySettings) -> f32 {
        if self.geometry.d2_size > 0.0 {
            (1.0 / self.geometry.d2_size).powf(settings.heal_power_factor)
                * settings.heal_rate
                * self.params.metabolic_rate
        } else {
            0.0
        }
    }

    /// `UseEnergy` (`BibiteBody.cs:658-669`).
    ///
    /// An energy deficit is converted to health damage through the health
    /// material density and can kill the bibite (or burst a corpse).
    pub fn use_energy(&mut self, qty_e: f32, use_efficiency: bool) -> EnergySpend {
        let mut qty = if use_efficiency {
            qty_e / self.params.metabolic_efficiency
        } else {
            qty_e
        };
        if self.energy.amount > qty {
            self.energy.amount -= qty;
            self.energy_spent_total += f64::from(qty);
            return EnergySpend {
                energy: qty,
                ..EnergySpend::default()
            };
        }
        qty -= self.energy.amount;
        let spent = self.energy.amount;
        self.energy.amount = 0.0;
        self.energy_spent_total += f64::from(spent);
        let damage = qty / self.params.health_material_density;
        let hurt = self.hurt(damage);
        EnergySpend {
            energy: spent,
            health_damage: hurt.dealt,
            died: hurt.died,
            exploded: hurt.exploded,
        }
    }

    /// `GainEnergy` (`BibiteBody.cs:687-697`). Negative `qty_e` drains energy
    /// (used by fat storage and shrinking growth).
    pub fn gain_energy(&mut self, qty_e: f32) -> f32 {
        // A gain that is NaN is no gain: the comparison below is false for it, which fills the energy bar (the game's `GainEnergy` does the
        // same: a NaN digestion or fat output would give a bibite a full bar every tick).
        if qty_e.is_nan() {
            return 0.0;
        }
        let available = self.energy.available();
        let accepted = if available > qty_e {
            self.energy.amount += qty_e;
            qty_e
        } else {
            self.energy.amount = self.energy.max_amount;
            available
        };
        self.energy_gained_total += f64::from(accepted.max(0.0));
        accepted
    }

    /// Applies a size change (`Set2DSize`, `BibiteBody.cs:699-726`).
    ///
    /// Mirrors the game exactly:
    /// * no health delta when `initial_set`,
    /// * `health += healthPerArea * delta_area` otherwise (can go negative),
    /// * max health/energy recomputed afterwards (no clamping of amounts),
    /// * metabolism recomputed at `age_hours`.
    pub fn set_2d_size(
        &mut self,
        new_d2_size: f32,
        initial_set: bool,
        age_hours: f32,
        settings: &BodySettings,
    ) -> SizeChange {
        let delta_area = self.geometry.set_d2(new_d2_size, settings);
        if !initial_set {
            self.health.amount += settings.health_per_area * delta_area;
        }
        self.health.max_amount = self.geometry.max_health;
        self.energy.max_amount = self.geometry.max_energy;
        self.update_metabolism(age_hours, settings);
        SizeChange {
            delta_area,
            energy_cost: delta_area
                * self.params.base_energy_density
                * (1.0 + settings.health_energy_factor),
        }
    }

    /// Sets the fat inflation factor (collider/sprite/armor geometry side).
    pub fn set_inflate_factor(&mut self, inflate_factor: f32, settings: &BodySettings) {
        self.geometry.set_inflate(inflate_factor, settings);
    }

    /// Sets the armor thickness supplied by the armor organ.
    pub fn set_armor_thickness(&mut self, armor_thickness: f32) {
        self.geometry.set_armor_thickness(armor_thickness);
    }

    /// Birth path of `StartBody` (`BibiteBody.cs:413-441`):
    /// initial size, full health, build the body from energy without
    /// efficiency, then remove energy overflow above the new maximum.
    pub fn birth(&mut self, new_d2_size: f32, settings: &BodySettings) -> BirthReport {
        let size_change = self.set_2d_size(new_d2_size, true, 0.0, settings);
        self.health.amount = self.health.max_amount;
        let build_spend = self.use_energy(size_change.energy_cost, false);
        let overflow = self.energy.overflow();
        let overflow_spend = if overflow > 0.0 {
            self.use_energy(overflow, false)
        } else {
            EnergySpend::default()
        };
        BirthReport {
            size_change,
            build_spend,
            overflow_spend,
        }
    }

    /// `Heal` (`BibiteBody.cs:671-685`). Note the game applies
    /// `healEfficiency` here and `MetabolicEfficiency` again inside
    /// `UseEnergy` (double penalty) — reproduce both.
    pub fn heal(&mut self, want_to_heal: f32, dt: f32, settings: &BodySettings) -> HealReport {
        if self.health.amount >= self.health.max_amount {
            self.healing_rate_energy_cost = 0.0;
            return HealReport::default();
        }
        let hp = (self.health.max_amount * self.heal_max_rate(settings) * want_to_heal * dt)
            .min(self.health.max_amount - self.health.amount);
        let cost = hp * self.params.health_energy_ratio / settings.heal_efficiency;
        self.healing_rate_energy_cost = if dt > 0.0 { cost / dt } else { 0.0 };
        let spend = self.use_energy(cost, true);
        self.health.amount += hp;
        HealReport {
            hp,
            energy_cost: cost,
            spend,
        }
    }

    /// `Hurting` (`BibiteBody.cs:762-779`). Does not perform the death
    /// transition itself; the caller inspects the report and calls
    /// [`BodyState::die`] / handles the corpse burst.
    pub fn hurt(&mut self, dmg: f32) -> HurtReport {
        let dealt = dmg.min(self.health.amount + 0.01);
        self.health.amount -= dealt;
        if self.health.amount < 0.0 {
            if self.dead {
                HurtReport {
                    dealt,
                    died: false,
                    exploded: true,
                }
            } else {
                self.death_hurts = self.death_hurts.saturating_add(1);
                HurtReport {
                    dealt,
                    died: true,
                    exploded: false,
                }
            }
        } else {
            HurtReport {
                dealt,
                died: false,
                exploded: false,
            }
        }
    }

    /// `Attack` (`BibiteBody.cs:750-760`).
    pub fn attack(&mut self, dmg: f32, drain: bool) -> AttackReport {
        let hurt = self.hurt(dmg);
        self.attacked_dmg += hurt.dealt;
        self.total_damage_suffered += hurt.dealt;
        if !drain {
            self.times_attacked += 1;
        }
        AttackReport {
            dealt: hurt.dealt,
            died: hurt.died,
            exploded: hurt.exploded,
            energy_value: hurt.dealt * self.params.health_energy_ratio,
        }
    }

    /// Starts death (`BibiteBody.Die`, `BibiteBody.cs:788-833`).
    ///
    /// `extra_stored_energy` is stored-egg energy + fat energy (organs). With
    /// corpses disabled, returns the meat-pile energy to spawn. With corpses
    /// enabled and `swallowed` true, the body is destroyed without meat.
    pub fn die(
        &mut self,
        corpses_enabled: bool,
        born: bool,
        swallowed: bool,
        extra_stored_energy: f32,
    ) -> DeathReport {
        self.dying = true;
        if self.dead {
            return DeathReport::default();
        }
        self.dead = true;
        self.death_hurts = 0;
        if !corpses_enabled {
            return DeathReport {
                meat_energy: Some(self.total_energy(extra_stored_energy)),
                ..DeathReport::default()
            };
        }
        if !born {
            return DeathReport {
                unborn_no_meat: true,
                ..DeathReport::default()
            };
        }
        if swallowed {
            return DeathReport {
                swallowed_and_destroyed: true,
                ..DeathReport::default()
            };
        }
        self.corpse_energy_offset = self.health_energy_of_max() - self.energy.amount;
        self.energy.amount = 0.0;
        self.health.amount = self.health.max_amount;
        DeathReport {
            became_corpse: true,
            ..DeathReport::default()
        }
    }

    /// One corpse tick (`CorpseUpdate`, `BibiteBody.cs:641-648`): the corpse
    /// burns `metabolism * corpseDecayFactor` from an empty energy pool, so it
    /// damages health. `damagedFlash` is visual-only and omitted.
    pub fn corpse_tick(&mut self, dt: f32, settings: &BodySettings) -> CorpseTick {
        self.dying = false;
        let spend = self.use_energy(self.metabolism * settings.corpse_decay_factor * dt, true);
        let ratio = self.health_ratio();
        // Mathf.InverseLerp clamps to 0..1.
        self.corpse_decay = clamp01(inv_lerp(1.0, 0.5, ratio));
        CorpseTick {
            health_damage: spend.health_damage,
            corpse_decay: self.corpse_decay,
            exploded: spend.died || spend.exploded || self.health.amount < 0.0,
        }
    }

    /// Energy of the meat pile spawned when this corpse bursts (dead body, so
    /// `corpse_energy_offset` is subtracted).
    pub fn corpse_meat_energy(&self, extra_stored_energy: f32) -> f32 {
        self.total_energy(extra_stored_energy)
    }

    /// Applies one [`GrowthStep`] to the body (`SetMaturity`,
    /// `BibiteGrowth.cs:124-144`): resize then spend the growth energy.
    ///
    /// **Ordering (game-faithful):** the game first fires `onGrowth` (organs
    /// recompute their `area` from the *old* `baseBodyArea`) and only then calls
    /// `Set2DSize`. B2 must therefore refresh organ areas before calling this
    /// method; B1 exposes the pre-change area in [`GrowthStep::organ_base_body_area`].
    pub fn apply_growth_step(
        &mut self,
        step: &GrowthStep,
        age_hours: f32,
        settings: &BodySettings,
    ) -> GrowthApplication {
        let size_change = self.set_2d_size(step.new_d2_size, false, age_hours, settings);
        let spend = self.use_energy(size_change.energy_cost, true);
        GrowthApplication {
            size_change,
            spend,
            growth_cost_rate: if step.period > 0.0 {
                size_change.energy_cost / step.period
            } else {
                0.0
            },
        }
    }
}

// ---------------------------------------------------------------------------
// Free formula helpers: ageing, metabolism, healing, damage
// ---------------------------------------------------------------------------

/// `age = timeAlive / 3600` hours (`BibiteBody.cs:304`).
pub fn age_hours(time_alive_seconds: f32) -> f32 {
    time_alive_seconds / 3600.0
}

/// `ageingFactor = max((age - agingThreshold) / agingThreshold, 0)` with
/// `agingThreshold = baseAgingThreshold / SpeedRatio` (`BibiteBody.cs:306-308`).
pub fn ageing_factor(age_hours: f32, base_aging_threshold: f32, metabolic_rate: f32) -> f32 {
    if metabolic_rate > 0.0 {
        let threshold = base_aging_threshold / metabolic_rate;
        ((age_hours - threshold) / threshold).max(0.0)
    } else {
        0.0
    }
}

/// `(1 - ageStrengthPenalties)^ageingFactor` (`BibiteBody.cs:310`).
#[inline]
pub fn age_strength_penalty_factor(ageing_factor: f32, settings: &BodySettings) -> f32 {
    if ageing_factor == 0.0 {
        1.0
    } else {
        (1.0 - settings.age_strength_penalties).powf(ageing_factor)
    }
}

/// `ageingFactor * ageMetabolismPenalties` (`BibiteBody.cs:312`).
pub fn age_metabolism_penalty_factor(ageing_factor: f32, settings: &BodySettings) -> f32 {
    ageing_factor * settings.age_metabolism_penalties
}

/// `attackedDmg = max(0, attackedDmg * 0.70716^dt - 0.003 * dt)`
/// (`BibiteBody.cs:622-625`).
pub fn attacked_dmg_decay(attacked_dmg: f32, dt: f32) -> f32 {
    (attacked_dmg * ATTACKED_DMG_DECAY_BASE.powf(dt) - ATTACKED_DMG_DECAY_LINEAR * dt).max(0.0)
}

/// Brain input `AttackedDamage = min(1, 2 * attackedDmg / health)`
/// (`NEATBrain.cs:583-584`).
pub fn attacked_dmg_brain_input(attacked_dmg: f32, health: f32) -> f32 {
    if health > 0.0 {
        // `Mathf.Min(1f, x)` is `1 < x ? 1 : x`: a NaN `x` stays NaN (`f32::min` would give 1).
        crate::math::unity::min(
            1.0,
            (2.0 * f64::from(attacked_dmg) / f64::from(health)) as f32,
        )
    } else {
        0.0
    }
}

/// Collision damage (`BibitePart.cs:47-66`).
///
/// ```text
/// impulseSpeed = 2 * otherMass * vn / (otherMass + selfMass)
/// damage       = max(0, impulseSpeed - threshold) * constant
/// ```
///
/// `vn` is `dot(contact.normal, other.relativeVelocity)`; see
/// [`CollisionSign`] for the (unverified) sign convention.
pub fn collision_damage(
    normal_speed: f32,
    self_mass: f32,
    settings: &BodySettings,
    sign: CollisionSign,
) -> f32 {
    let vn = match sign {
        CollisionSign::AsIs => normal_speed,
        CollisionSign::Flipped => -normal_speed,
        CollisionSign::Absolute => normal_speed.abs(),
    };
    // `BibitePart.cs:55-57`: `other.otherRigidbody` is the *receiving*
    // body's own rigidbody (Unity 2D `Collision2D`), so the mass term is
    // `2m / (m + m)` and the metric reduces to the normal speed.
    let total_mass = self_mass + self_mass;
    if total_mass == 0.0 {
        return 0.0;
    }
    let impulse_speed = 2.0 * self_mass * vn / total_mass;
    if impulse_speed < settings.collision_damage_threshold {
        0.0
    } else {
        (impulse_speed - settings.collision_damage_threshold) * settings.collision_damage_constant
    }
}

/// Bite damage to a bibite (`BibiteMouth.cs:715`):
/// `bitingDamageFactor * target.maxHealth * chunkArea / target.realBodyArea`.
pub fn bite_damage(
    target_max_health: f32,
    chunk_area: f32,
    target_real_body_area: f32,
    settings: &BodySettings,
) -> f32 {
    if target_real_body_area <= 0.0 {
        0.0
    } else {
        settings.biting_damage_factor * target_max_health * chunk_area / target_real_body_area
    }
}

/// Scale applied to ongoing-bite damage: `dt / (5 * bitePeriod)`
/// (`BibiteMouth.cs:720-723`).
pub fn ongoing_bite_damage_scale(dt: f32, bite_period: f32) -> f32 {
    if bite_period > 0.0 {
        dt / (ONGOING_BITE_PERIODS * bite_period)
    } else {
        0.0
    }
}

/// Armor blocks damage when `biteStrength <= armorStrength`
/// (`BibiteMouth.cs:716-719`). `armor_strength` must be the **doubled** value
/// exposed by `BibiteBody.armorStrength` (`BibiteBody.cs:246`).
pub fn armor_blocks(bite_strength: f32, armor_strength: f32) -> bool {
    bite_strength <= armor_strength
}

/// Bite force after the armor shell absorbs part of it on a first bite:
/// `max(biteStrength - armorStrength, 0)` (`BibiteMouth.cs:647-649`).
pub fn reduced_bite_force(bite_strength: f32, armor_strength: f32) -> f32 {
    (bite_strength - armor_strength).max(0.0)
}

// ---------------------------------------------------------------------------
// Growth ODE and maturity (spec 02 §3.4)
// ---------------------------------------------------------------------------

/// `growthAtBirth = (HatchTime / BroodTime)²` (`BibiteGenes.cs:163-166`).
pub fn growth_at_birth(hatch_time: f32, brood_time: f32) -> f32 {
    if brood_time > 0.0 {
        (hatch_time / brood_time).powi(2)
    } else {
        0.0
    }
}

/// `growthAtMature = max(1, growthAtBirth / max(wombPortion, 0.001))`
/// (`BibiteGenes.cs:168-171`).
pub fn growth_at_mature(growth_at_birth: f32, womb_area_portion: f32) -> f32 {
    (growth_at_birth / womb_area_portion.max(0.001)).max(1.0)
}

/// `AreaAtMature = 80 * growthAtMature * SizeRatio²` (`BibiteGenes.cs:173-176`).
pub fn area_at_mature(growth_at_mature: f32, size_ratio: f32) -> f32 {
    AREA_PER_D2 * growth_at_mature * size_ratio * size_ratio
}

/// `LengthAtMature = 12.5 * sqrt(growthAtMature) * SizeRatio`
/// (`BibiteGenes.cs:178-181`).
pub fn length_at_mature(growth_at_mature: f32, size_ratio: f32) -> f32 {
    LENGTH_PER_D1 * growth_at_mature.sqrt() * size_ratio
}

/// Gene-derived growth parameters (the subset of [`crate::genome`] the growth
/// ODE needs). Primitive struct so B1 does not depend on `genome.rs`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GrowthGenes {
    /// `gene.GrowthAtBigEnoughEggOrgan` = [`growth_at_mature`] value.
    pub growth_at_mature: f32,
    /// `SizeRatio` gene.
    pub size_ratio: f32,
    /// `GrowthScale` gene.
    pub growth_scale: f32,
    /// `GrowthMaturityFactor` gene.
    pub growth_maturity_factor: f32,
    /// `GrowthMaturityExponent` gene.
    pub growth_maturity_exponent: f32,
    /// `SpeedRatio` gene (= `metabolicRate`).
    pub metabolic_rate: f32,
    /// `HerdVelocityWeight` gene: the movement step of every bibite reads it every tick.
    pub herd_velocity_weight: f32,
}

/// `rate(maturity) = SpeedRatio / (1 + GrowthMaturityFactor * maturity^Exp)`
/// (`BibiteGrowth.cs:114-117`).
pub fn growth_rate(maturity: f32, genes: &GrowthGenes) -> f32 {
    // `Mathf.Pow` is a float (the double power rounded); the rest of the expression is one double expression rounded once on return (the game's arithmetic, see `math::sigmoid`).
    let power = f64::from(crate::math::pow(maturity, genes.growth_maturity_exponent));
    (f64::from(genes.metabolic_rate) / (1.0 + f64::from(genes.growth_maturity_factor) * power))
        as f32
}

/// One growth-step decision (`BibiteGrowth.FixedUpdate`, `BibiteGrowth.cs:91-107`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GrowthStep {
    /// New `growth` value after the step.
    pub new_growth: f32,
    /// New `d2Size = new_growth * SizeRatio²`.
    pub new_d2_size: f32,
    /// `baseBodyArea` **before** the step; organs that receive `onGrowth`
    /// before `Set2DSize` recompute their area from this value.
    pub organ_base_body_area: f32,
    /// Whether the transform scale should be updated
    /// (`(new-applied)/applied > 0.005`).
    pub update_scale: bool,
    /// Growth period used for this step (seconds).
    pub period: f32,
    /// The bibite crossed the maturity threshold in this step.
    pub became_mature: bool,
    /// The bibite dropped below the maturity threshold in this step.
    pub became_immature: bool,
}

/// Growth/maturity state machine (`BibiteGrowth`).
#[derive(Clone, Debug, PartialEq)]
pub struct GrowthState {
    /// Current growth state variable (`growth`), serialized by the game.
    pub growth: f32,
    /// Last growth value applied to the geometry (`appliedGrowth`).
    pub applied_growth: f32,
    /// Accumulated time towards the next growth step (`progress`).
    pub progress: f32,
    /// Current adaptive period (`growthUpdatePeriod`, starts at 0.2 s).
    pub update_period: f32,
    /// Last growth energy rate (E/s), used by `EnergyFlowRate`.
    pub growth_cost_rate: f32,
    /// Whether the bibite has reached maturity.
    pub mature: bool,
    /// Whether growth processing is enabled (`growing`).
    pub growing: bool,
}

impl GrowthState {
    /// Creates a growth state at a given growth value (`ResumeGrowth`,
    /// `BibiteGrowth.cs:74-89`).
    pub fn new(growth: f32, genes: &GrowthGenes) -> Self {
        Self {
            growth,
            applied_growth: growth,
            progress: 0.0,
            update_period: 0.2,
            growth_cost_rate: 0.0,
            mature: growth >= genes.growth_at_mature,
            growing: true,
        }
    }

    /// `maturity = growth / growthAtMature` (`BibiteGrowth.cs:52`).
    pub fn maturity(&self, genes: &GrowthGenes) -> f32 {
        if genes.growth_at_mature > 0.0 {
            self.growth / genes.growth_at_mature
        } else {
            0.0
        }
    }

    /// Advances the growth timer by `dt`; returns a step when one is due.
    ///
    /// At most one step per call (the game has no catch-up loop). Applies the
    /// growth/maturity state updates immediately; the caller then refreshes
    /// organ areas (game-faithful pre-size order) and calls
    /// [`BodyState::apply_growth_step`].
    pub fn tick(&mut self, dt: f32, want_to_grow: f32, genes: &GrowthGenes) -> Option<GrowthStep> {
        if !self.growing || dt <= 0.0 {
            return None;
        }
        self.progress += dt;
        let period = self.update_period.max(dt);
        if self.progress < period {
            return None;
        }
        self.update_period = period;
        self.progress -= period;

        let maturity = self.maturity(genes);
        let rate = growth_rate(maturity, genes);
        // `brain.Output(Want2Grow) * num * growthUpdatePeriod * growthScale / 100f`: one double expression, rounded once when stored.
        let delta = (f64::from(want_to_grow)
            * f64::from(rate)
            * f64::from(period)
            * f64::from(genes.growth_scale)
            / 100.0) as f32;
        let new_growth = self.growth + delta;
        let organ_base_body_area = AREA_PER_D2 * self.growth * genes.size_ratio * genes.size_ratio;
        let was_mature = self.mature;

        self.growth = new_growth;
        self.mature = new_growth >= genes.growth_at_mature;
        self.update_period = if rate > 0.0 {
            0.2 / rate
        } else {
            self.update_period
        };

        // `(growth - appliedGrowth) / appliedGrowth > 0.005f`: the quotient stays a double in the comparison.
        let update_scale = if self.applied_growth > 0.0 {
            (f64::from(new_growth) - f64::from(self.applied_growth))
                / f64::from(self.applied_growth)
                > f64::from(0.005_f32)
        } else {
            true
        };
        if update_scale {
            self.applied_growth = new_growth;
        }

        Some(GrowthStep {
            new_growth,
            // `body.Set2DSize(growth * sizeRatio * sizeRatio, ..)`: the argument is one double expression rounded once.
            new_d2_size: (f64::from(new_growth)
                * f64::from(genes.size_ratio)
                * f64::from(genes.size_ratio)) as f32,
            organ_base_body_area,
            update_scale,
            period,
            became_mature: !was_mature && self.mature,
            became_immature: was_mature && !self.mature,
        })
    }

    /// Records the growth cost rate computed by
    /// [`BodyState::apply_growth_step`].
    pub fn record_cost_rate(&mut self, growth_cost_rate: f32) {
        self.growth_cost_rate = growth_cost_rate;
    }

    /// Stops growth (`StopGrowth`).
    pub fn stop(&mut self) {
        self.growing = false;
        self.growth_cost_rate = 0.0;
    }
}
