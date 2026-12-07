//! NEAT neural network: node/connection model, CSR execution, mutation, distance.
//!
//! Faithful port of `Here/SimulationScripts.BibiteScripts/NEATBrain.cs`; the
//! authoritative write-up with line-by-line references is
//! `docs/spec/01-brain-genetics.md`.
//!
//! # Execution model
//!
//! Every neuron reads the **previous brain tick's** output (`LastOutput` in the
//! game), so the update is synchronous: evaluation order does not affect the
//! result, only the fixed `f32` summation order does. [`crate::brain::Brain`] groups synapses
//! by destination in the game's "first appearance in the synapse array" order
//! and evaluates each destination exactly once per [`crate::brain::Brain::step`].
//!
//! Inputs are one brain tick stale by construction: [`crate::brain::Brain::step`] shifts the
//! previous input values into their `LastOutput` slots before writing the new
//! values, mirroring the game's `UpdateSenses` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¾ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ `Thinker` order.
//!
//! Every node output is clamped to `[-1024, 1024]` (`NEATBrain.cs:622-639`).

use crate::error::{Error, Result};
use crate::genome::{self, Genome, GenomeSettings, MutationFactor};
use crate::math::{clamp, exp, gaussian, relu, sigmoid, sin, tanh};
use crate::rng::Rng;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, Weak};

/// Number of input nodes (`NEATBrain.NInputs`, `NEATBrain.cs:243`).
pub const N_INPUTS: usize = 33;
/// Number of output nodes (`NEATBrain.NOutputs`, `NEATBrain.cs:245`).
pub const N_OUTPUTS: usize = 15;
/// Index of the first output node in the node array (`33`).
pub const FIRST_OUTPUT: usize = N_INPUTS;
/// Index of the first hidden node in the node array (`48`).
pub const FIRST_HIDDEN: usize = N_INPUTS + N_OUTPUTS;
/// Output clamp applied by `ExecuteNeuron` (`NEATBrain.cs:639`).
pub const OUTPUT_CLAMP: f32 = 1024.0;
/// Node index of the `Herding` output (`33 + 2`, `NEATBrain.cs:694`).
pub const HERDING_OUTPUT_NODE: usize = FIRST_OUTPUT + 2;
/// The node `ComputeProcessingStructure` leaves out when herding is off (`NEATBrain.cs:515`: `herdingEnabled || Synapses[i].NodeOut != 2`). The author meant the
/// Herding output, but the line compares with the literal `2`, which is an INPUT node (`LifeRatio`) that no synapse ends in: with herding off the game still
/// computes the Herding output when synapses end in it (found 2026-11-19 against the original game: its value moves tick by tick, `brain_vs_game` in
/// `crates/bibites-cli/examples`). The port copies the literal. (`AddSynapse`, `:694`, does compare with `NInputs + 2`, and does not create such a synapse.)
pub const HERDING_SKIPPED_NODE: usize = 2;
/// Default brain period (s) at the game's default settings: `brain_tps/sim_tps`
/// = `2/30` (`docs/spec/01-brain-genetics.md` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§3.1).
pub const DEFAULT_BRAIN_PERIOD: f32 = 2.0 / 30.0;
/// Bit of an [`Input`] inside [`Brain::used_input_mask`].
#[inline]
pub const fn input_bit(input: Input) -> u64 {
    1_u64 << (input as u64)
}
/// Bit of an [`Output`] inside [`Brain::used_output_mask`].
#[inline]
pub const fn output_bit(output: Output) -> u16 {
    1_u16 << (output as u16)
}
/// Inputs 9,10,11 (seen bibites) and 18,19,20 (closest bibite colour) ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â the
/// bibite-vision category (`NEATBrain.StartUsedSystems`, `NEATBrain.cs:533-551`).
pub const VISION_BIBITE_INPUT_MASK: u64 = input_bit(Input::BibiteCloseness)
    | input_bit(Input::BibiteAngle)
    | input_bit(Input::NBibites)
    | input_bit(Input::RedBibite)
    | input_bit(Input::GreenBibite)
    | input_bit(Input::BlueBibite);
/// Inputs 12,13,14 ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â the plant-vision category.
pub const VISION_PLANT_INPUT_MASK: u64 =
    input_bit(Input::PlantCloseness) | input_bit(Input::PlantAngle) | input_bit(Input::NPlants);
/// Inputs 15,16,17 ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â the meat-vision category.
pub const VISION_MEAT_INPUT_MASK: u64 =
    input_bit(Input::MeatCloseness) | input_bit(Input::MeatAngle) | input_bit(Input::NMeats);
/// Inputs 24..=32 ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â all pheromone channels.
pub const PHEROMONE_INPUT_MASK: u64 = input_bit(Input::PheroSense1)
    | input_bit(Input::PheroSense2)
    | input_bit(Input::PheroSense3)
    | input_bit(Input::Phero1Angle)
    | input_bit(Input::Phero2Angle)
    | input_bit(Input::Phero3Angle)
    | input_bit(Input::Phero1Heading)
    | input_bit(Input::Phero2Heading)
    | input_bit(Input::Phero3Heading);
/// Inputs 0..=8 ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â body-internal senses.
pub const BODY_INPUT_MASK: u64 = input_bit(Input::EnergyRatio)
    | input_bit(Input::Maturity)
    | input_bit(Input::LifeRatio)
    | input_bit(Input::Fullness)
    | input_bit(Input::Speed)
    | input_bit(Input::RotationSpeed)
    | input_bit(Input::IsGrabbing)
    | input_bit(Input::AttackedDamage)
    | input_bit(Input::EggStored);
/// Inputs 21,22,23 ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â internal clock channels.
pub const CLOCK_INPUT_MASK: u64 =
    input_bit(Input::Tic) | input_bit(Input::Minute) | input_bit(Input::TimeAlive);

/// Defensive node cap. The game has no cap; this protects the Rust engine from
/// pathological mutation growth (documented deviation).
pub const MAX_NODES: usize = 4096;
/// Defensive synapse cap; see [`MAX_NODES`].
pub const MAX_SYNAPSES: usize = 65_536;

/// Activation function type of a neuron, in the game's `NodeType` order
/// (`NEATBrain.cs:70-86`).
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeType {
    /// Raw pass-through (input nodes).
    Input = 0,
    /// `1 / (1 + exp(-x))`.
    Sigmoid = 1,
    /// `x`.
    Linear = 2,
    /// `tanh(x)`.
    TanH = 3,
    /// `sin(x)`.
    Sine = 4,
    /// `max(x, 0)`.
    ReLu = 5,
    /// `1 / (1 + xÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â²)`.
    Gaussian = 6,
    /// Two-level switch with memory (spec ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§2.2).
    Latch = 7,
    /// `(x - lastInput) / period`.
    Differential = 8,
    /// `abs(x)`.
    Abs = 9,
    /// Product of inputs, bias as a multiplier.
    Mult = 10,
    /// `lastOutput + x * period` (no bias).
    Integrator = 11,
    /// `x - lastInput + lastOutput * exp(-bias * period)`.
    Inhibitory = 12,
    /// Saturating hysteresis latch.
    SoftLatch = 13,
}

impl NodeType {
    /// Number of node types (`NEATBrain.NNodesTypes = 14`).
    pub const COUNT: usize = 14;

    /// Maps the game's integer node type to a [`NodeType`].
    pub fn from_u8(value: u8) -> Option<Self> {
        Some(match value {
            0 => Self::Input,
            1 => Self::Sigmoid,
            2 => Self::Linear,
            3 => Self::TanH,
            4 => Self::Sine,
            5 => Self::ReLu,
            6 => Self::Gaussian,
            7 => Self::Latch,
            8 => Self::Differential,
            9 => Self::Abs,
            10 => Self::Mult,
            11 => Self::Integrator,
            12 => Self::Inhibitory,
            13 => Self::SoftLatch,
            _ => return None,
        })
    }

    /// The game's `NodeType.ToString()` name (`"Sigmoid"`, ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¦).
    pub fn name(self) -> &'static str {
        match self {
            Self::Input => "Input",
            Self::Sigmoid => "Sigmoid",
            Self::Linear => "Linear",
            Self::TanH => "TanH",
            Self::Sine => "Sine",
            Self::ReLu => "ReLu",
            Self::Gaussian => "Gaussian",
            Self::Latch => "Latch",
            Self::Differential => "Differential",
            Self::Abs => "Abs",
            Self::Mult => "Mult",
            Self::Integrator => "Integrator",
            Self::Inhibitory => "Inhibitory",
            Self::SoftLatch => "SoftLatch",
        }
    }

    /// `NEATBrain.TypeHasBias`: false for `Input` and `Integrator`
    /// (`NEATBrain.cs:285-292`).
    pub fn has_bias(self) -> bool {
        !matches!(self, Self::Input | Self::Integrator)
    }

    /// `NEATBrain.TypeUsesBiasDifferently`: `Integrator`, `Mult`, `Inhibitory`,
    /// `SoftLatch` (`NEATBrain.cs:294-301`).
    pub fn uses_bias_differently(self) -> bool {
        matches!(
            self,
            Self::Integrator | Self::Mult | Self::Inhibitory | Self::SoftLatch
        )
    }

    /// `NEATBrain.TypeIsNonLinear`: `Differential`, `Inhibitory`, `Integrator`,
    /// `Latch`, `SoftLatch` (`NEATBrain.cs:303-310`). Used by the node editor to
    /// show its nonlinear disclaimer.
    #[must_use]
    pub fn is_non_linear(self) -> bool {
        matches!(
            self,
            Self::Differential
                | Self::Inhibitory
                | Self::Integrator
                | Self::Latch
                | Self::SoftLatch
        )
    }
}

/// Brain inputs, in the game's `NEATBrain.Inputs` order (`NEATBrain.cs:14-49`).
#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Input {
    /// Energy / max energy.
    EnergyRatio = 0,
    /// Raw growth value.
    Maturity = 1,
    /// Health / max health.
    LifeRatio = 2,
    /// Stomach fullness.
    Fullness = 3,
    /// Forward speed / body length.
    Speed = 4,
    /// Angular speed in revolutions per second.
    RotationSpeed = 5,
    /// Number of held objects.
    IsGrabbing = 6,
    /// Normalized recent damage.
    AttackedDamage = 7,
    /// Completed eggs stored.
    EggStored = 8,
    /// Seen bibites closeness.
    BibiteCloseness = 9,
    /// Seen bibites angle.
    BibiteAngle = 10,
    /// Seen bibites count / 4.
    NBibites = 11,
    /// Seen plants closeness.
    PlantCloseness = 12,
    /// Seen plants angle.
    PlantAngle = 13,
    /// Seen plants count / 4.
    NPlants = 14,
    /// Seen meat closeness.
    MeatCloseness = 15,
    /// Seen meat angle.
    MeatAngle = 16,
    /// Seen meat count / 4.
    NMeats = 17,
    /// Closest bibite red gene.
    RedBibite = 18,
    /// Closest bibite green gene.
    GreenBibite = 19,
    /// Closest bibite blue gene.
    BlueBibite = 20,
    /// Clock square wave (0/1).
    Tic = 21,
    /// Minutes since clock reset.
    Minute = 22,
    /// Minutes alive.
    TimeAlive = 23,
    /// Red pheromone strength, `tanh(sum/5)`.
    PheroSense1 = 24,
    /// Green pheromone strength.
    PheroSense2 = 25,
    /// Blue pheromone strength.
    PheroSense3 = 26,
    /// Red pheromone angle.
    Phero1Angle = 27,
    /// Green pheromone angle.
    Phero2Angle = 28,
    /// Blue pheromone angle.
    Phero3Angle = 29,
    /// Red pheromone heading.
    Phero1Heading = 30,
    /// Green pheromone heading.
    Phero2Heading = 31,
    /// Blue pheromone heading.
    Phero3Heading = 32,
}

/// All 33 inputs in enum order.
pub const ALL_INPUTS: [Input; N_INPUTS] = {
    use Input::*;
    [
        EnergyRatio,
        Maturity,
        LifeRatio,
        Fullness,
        Speed,
        RotationSpeed,
        IsGrabbing,
        AttackedDamage,
        EggStored,
        BibiteCloseness,
        BibiteAngle,
        NBibites,
        PlantCloseness,
        PlantAngle,
        NPlants,
        MeatCloseness,
        MeatAngle,
        NMeats,
        RedBibite,
        GreenBibite,
        BlueBibite,
        Tic,
        Minute,
        TimeAlive,
        PheroSense1,
        PheroSense2,
        PheroSense3,
        Phero1Angle,
        Phero2Angle,
        Phero3Angle,
        Phero1Heading,
        Phero2Heading,
        Phero3Heading,
    ]
};

impl Input {
    /// Index into [`BrainInputs`].
    #[inline]
    pub fn index(self) -> usize {
        self as usize
    }

    /// The game's enum name (`"EnergyRatio"`, ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¦).
    pub fn name(self) -> &'static str {
        match self {
            Self::EnergyRatio => "EnergyRatio",
            Self::Maturity => "Maturity",
            Self::LifeRatio => "LifeRatio",
            Self::Fullness => "Fullness",
            Self::Speed => "Speed",
            Self::RotationSpeed => "RotationSpeed",
            Self::IsGrabbing => "IsGrabbing",
            Self::AttackedDamage => "AttackedDamage",
            Self::EggStored => "EggStored",
            Self::BibiteCloseness => "BibiteCloseness",
            Self::BibiteAngle => "BibiteAngle",
            Self::NBibites => "NBibites",
            Self::PlantCloseness => "PlantCloseness",
            Self::PlantAngle => "PlantAngle",
            Self::NPlants => "NPlants",
            Self::MeatCloseness => "MeatCloseness",
            Self::MeatAngle => "MeatAngle",
            Self::NMeats => "NMeats",
            Self::RedBibite => "RedBibite",
            Self::GreenBibite => "GreenBibite",
            Self::BlueBibite => "BlueBibite",
            Self::Tic => "Tic",
            Self::Minute => "Minute",
            Self::TimeAlive => "TimeAlive",
            Self::PheroSense1 => "PheroSense1",
            Self::PheroSense2 => "PheroSense2",
            Self::PheroSense3 => "PheroSense3",
            Self::Phero1Angle => "Phero1Angle",
            Self::Phero2Angle => "Phero2Angle",
            Self::Phero3Angle => "Phero3Angle",
            Self::Phero1Heading => "Phero1Heading",
            Self::Phero2Heading => "Phero2Heading",
            Self::Phero3Heading => "Phero3Heading",
        }
    }

    /// Maps an input index to an [`Input`].
    #[inline]
    pub fn from_index(index: usize) -> Option<Self> {
        ALL_INPUTS.get(index).copied()
    }
}

/// Brain outputs, in the game's `NEATBrain.Outputs` order (`NEATBrain.cs:51-68`).
#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Output {
    /// Forward acceleration.
    Accelerate = 0,
    /// Turn torque (positive = counter-clockwise / left; spec ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§0).
    Rotate = 1,
    /// Herding blend.
    Herding = 2,
    /// Egg organ activity.
    EggProduction = 3,
    /// Lay stored eggs if >= 0.25.
    Want2Lay = 4,
    /// Mouth opening / swallow intent.
    Want2Eat = 5,
    /// Stomach acid level.
    Digestion = 6,
    /// Grab strength.
    Grab = 7,
    /// Reset internal clock if > 0.75.
    ClkReset = 8,
    /// Red pheromone production.
    PhereOut1 = 9,
    /// Green pheromone production.
    PhereOut2 = 10,
    /// Blue pheromone production.
    PhereOut3 = 11,
    /// Growth multiplier.
    Want2Grow = 12,
    /// Healing multiplier.
    Want2Heal = 13,
    /// Bite strength.
    Want2Attack = 14,
}

/// All 15 outputs in enum order.
pub const ALL_OUTPUTS: [Output; N_OUTPUTS] = {
    use Output::*;
    [
        Accelerate,
        Rotate,
        Herding,
        EggProduction,
        Want2Lay,
        Want2Eat,
        Digestion,
        Grab,
        ClkReset,
        PhereOut1,
        PhereOut2,
        PhereOut3,
        Want2Grow,
        Want2Heal,
        Want2Attack,
    ]
};

impl Output {
    /// Index into [`BrainOutputs`].
    #[inline]
    pub fn index(self) -> usize {
        self as usize
    }

    /// The game's enum name (`"Accelerate"`, ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¦).
    pub fn name(self) -> &'static str {
        match self {
            Self::Accelerate => "Accelerate",
            Self::Rotate => "Rotate",
            Self::Herding => "Herding",
            Self::EggProduction => "EggProduction",
            Self::Want2Lay => "Want2Lay",
            Self::Want2Eat => "Want2Eat",
            Self::Digestion => "Digestion",
            Self::Grab => "Grab",
            Self::ClkReset => "ClkReset",
            Self::PhereOut1 => "PhereOut1",
            Self::PhereOut2 => "PhereOut2",
            Self::PhereOut3 => "PhereOut3",
            Self::Want2Grow => "Want2Grow",
            Self::Want2Heal => "Want2Heal",
            Self::Want2Attack => "Want2Attack",
        }
    }

    /// Maps an output index to an [`Output`].
    #[inline]
    pub fn from_index(index: usize) -> Option<Self> {
        ALL_OUTPUTS.get(index).copied()
    }

    /// The fixed activation type the game assigns to this output in
    /// `NEATBrain.SetBaseNeuronsTypeAndDesc` (`NEATBrain.cs:1029-1056`).
    pub fn node_type(self) -> NodeType {
        match self {
            Self::Accelerate
            | Self::Rotate
            | Self::Herding
            | Self::EggProduction
            | Self::Want2Eat
            | Self::Grab => NodeType::TanH,
            Self::PhereOut1 | Self::PhereOut2 | Self::PhereOut3 => NodeType::ReLu,
            Self::Want2Lay
            | Self::Digestion
            | Self::ClkReset
            | Self::Want2Grow
            | Self::Want2Heal
            | Self::Want2Attack => NodeType::Sigmoid,
        }
    }
}

/// World-provided senses consumed by the brain (21 of the 33 inputs).
///
/// The world's `SenseOutputs` (`docs/INTERFACES.md` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§6) implements this trait;
/// keeping the trait in `brain.rs` avoids a core dependency from `brain` to
/// `world`/`senses`.
pub trait WorldSenseSource {
    /// 0..1: weighted-average bibite closeness.
    fn bibite_closeness(&self) -> f32;
    /// Normalized angle to the weighted-average bibite.
    fn bibite_angle(&self) -> f32;
    /// Number of seen bibites divided by four.
    fn n_bibites(&self) -> f32;
    /// 0..1: weighted-average plant closeness.
    fn plant_closeness(&self) -> f32;
    /// Normalized angle to the weighted-average plant pellet.
    fn plant_angle(&self) -> f32;
    /// Number of seen plant pellets divided by four.
    fn n_plants(&self) -> f32;
    /// 0..1: weighted-average meat closeness.
    fn meat_closeness(&self) -> f32;
    /// Normalized angle to the weighted-average meat.
    fn meat_angle(&self) -> f32;
    /// Number of seen meat objects divided by four.
    fn n_meats(&self) -> f32;
    /// Red gene of the closest seen bibite.
    fn red_bibite(&self) -> f32;
    /// Green gene of the closest seen bibite.
    fn green_bibite(&self) -> f32;
    /// Blue gene of the closest seen bibite.
    fn blue_bibite(&self) -> f32;
    /// `tanh(pheroSum1 / 5)`.
    fn phero_sense_1(&self) -> f32;
    /// `tanh(pheroSum2 / 5)`.
    fn phero_sense_2(&self) -> f32;
    /// `tanh(pheroSum3 / 5)`.
    fn phero_sense_3(&self) -> f32;
    /// Normalized red pheromone angle.
    fn phero_1_angle(&self) -> f32;
    /// Normalized green pheromone angle.
    fn phero_2_angle(&self) -> f32;
    /// Normalized blue pheromone angle.
    fn phero_3_angle(&self) -> f32;
    /// Normalized red pheromone heading.
    fn phero_1_heading(&self) -> f32;
    /// Normalized green pheromone heading.
    fn phero_2_heading(&self) -> f32;
    /// Normalized blue pheromone heading.
    fn phero_3_heading(&self) -> f32;
}

/// Body-provided internal senses consumed by the brain (12 of the 33 inputs).
pub trait InternalSenseSource {
    /// Energy / max energy.
    fn energy_ratio(&self) -> f32;
    /// Raw growth value (`BibiteGrowth.growth`).
    fn maturity(&self) -> f32;
    /// Health / max health.
    fn life_ratio(&self) -> f32;
    /// Stomach fullness.
    fn fullness(&self) -> f32;
    /// Signed forward speed / body length.
    fn speed(&self) -> f32;
    /// Angular velocity in revolutions per second.
    fn rotation_speed(&self) -> f32;
    /// Number of held objects.
    fn is_grabbing(&self) -> f32;
    /// Normalized recent attack damage.
    fn attacked_damage(&self) -> f32;
    /// Completed eggs stored.
    fn egg_stored(&self) -> f32;
    /// Clock square wave 0/1.
    fn tic(&self) -> f32;
    /// Minutes since the last clock reset.
    fn minute(&self) -> f32;
    /// Minutes since birth.
    fn time_alive(&self) -> f32;
}

/// One brain update's input vector.
#[derive(Clone, Copy, Debug)]
pub struct BrainInputs {
    values: [f32; N_INPUTS],
}

impl Default for BrainInputs {
    fn default() -> Self {
        Self {
            values: [0.0; N_INPUTS],
        }
    }
}

impl BrainInputs {
    /// All-zero inputs.
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes one input by name.
    #[inline]
    pub fn set(&mut self, input: Input, value: f32) {
        self.values[input.index()] = value;
    }

    /// Reads one input by name.
    #[inline]
    pub fn get(&self, input: Input) -> f32 {
        self.values[input.index()]
    }

    /// Raw input values (io/testing).
    #[inline]
    pub fn values(&self) -> &[f32; N_INPUTS] {
        &self.values
    }

    /// Fills the 12 body-internal inputs.
    pub fn write_internal<S: InternalSenseSource + ?Sized>(&mut self, state: &S) {
        self.set(Input::EnergyRatio, state.energy_ratio());
        self.set(Input::Maturity, state.maturity());
        self.set(Input::LifeRatio, state.life_ratio());
        self.set(Input::Fullness, state.fullness());
        self.set(Input::Speed, state.speed());
        self.set(Input::RotationSpeed, state.rotation_speed());
        self.set(Input::IsGrabbing, state.is_grabbing());
        self.set(Input::AttackedDamage, state.attacked_damage());
        self.set(Input::EggStored, state.egg_stored());
        self.set(Input::Tic, state.tic());
        self.set(Input::Minute, state.minute());
        self.set(Input::TimeAlive, state.time_alive());
    }

    /// Fills the 21 world-derived inputs (vision + pheromone).
    pub fn write_world_senses<S: WorldSenseSource + ?Sized>(&mut self, senses: &S) {
        self.set(Input::BibiteCloseness, senses.bibite_closeness());
        self.set(Input::BibiteAngle, senses.bibite_angle());
        self.set(Input::NBibites, senses.n_bibites());
        self.set(Input::PlantCloseness, senses.plant_closeness());
        self.set(Input::PlantAngle, senses.plant_angle());
        self.set(Input::NPlants, senses.n_plants());
        self.set(Input::MeatCloseness, senses.meat_closeness());
        self.set(Input::MeatAngle, senses.meat_angle());
        self.set(Input::NMeats, senses.n_meats());
        self.set(Input::RedBibite, senses.red_bibite());
        self.set(Input::GreenBibite, senses.green_bibite());
        self.set(Input::BlueBibite, senses.blue_bibite());
        self.set(Input::PheroSense1, senses.phero_sense_1());
        self.set(Input::PheroSense2, senses.phero_sense_2());
        self.set(Input::PheroSense3, senses.phero_sense_3());
        self.set(Input::Phero1Angle, senses.phero_1_angle());
        self.set(Input::Phero2Angle, senses.phero_2_angle());
        self.set(Input::Phero3Angle, senses.phero_3_angle());
        self.set(Input::Phero1Heading, senses.phero_1_heading());
        self.set(Input::Phero2Heading, senses.phero_2_heading());
        self.set(Input::Phero3Heading, senses.phero_3_heading());
    }
}

/// One brain update's output vector.
#[derive(Clone, Debug)]
pub struct BrainOutputs {
    values: [f32; N_OUTPUTS],
}

impl Default for BrainOutputs {
    fn default() -> Self {
        Self {
            values: [0.0; N_OUTPUTS],
        }
    }
}

impl BrainOutputs {
    /// Reads one output by name.
    #[inline]
    pub fn get(&self, output: Output) -> f32 {
        self.values[output.index()]
    }

    /// Raw output values (io/testing).
    #[inline]
    pub fn values(&self) -> &[f32; N_OUTPUTS] {
        &self.values
    }
}

/// Counts used by the body to charge brain upkeep.
///
/// The game's `brainUpkeepCost = nSynaps * synapseUpkeepCost + nHidden *
/// neuronUpkeepCost` (`NEATBrain.cs:283`) is a **per-second** rate; the body
/// multiplies by the settings and `dt` (`BibiteBody.cs:603`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BrainUpkeep {
    /// Number of synapses (enabled or not ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â all cost upkeep).
    pub synapses: u32,
    /// Number of hidden neurons (inputs/outputs are free).
    pub hidden: u32,
}

impl BrainUpkeep {
    /// Energy per second at the given upkeep settings.
    #[inline]
    pub fn energy_per_second(&self, synapse_upkeep: f32, neuron_upkeep: f32) -> f32 {
        // `(float)nSynaps * synapseUpkeepCost + (float)nHidden * neuronUpkeepCost` is one expression of the game's `double` arithmetic, rounded once as the property
        // returns it (see `activation_function`).
        (f64::from(self.synapses as f32) * f64::from(synapse_upkeep)
            + f64::from(self.hidden as f32) * f64::from(neuron_upkeep)) as f32
    }
}

/// Runtime state of one node (`Value`, `LastInput`, `LastOutput` in the game),
/// used by the parity harness to capture/restore exact brain state
/// (`docs/PARITY.md` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§6.3 brain digests).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct NodeRuntimeState {
    /// `Node.Value`: current output.
    pub value: f32,
    /// `Node.LastInput`: previous full activation `x`.
    pub last_input: f32,
    /// `Node.LastOutput`: value readable by the network this tick.
    pub last_output: f32,
}

/// Serialized node record (the `.bb8` node object, or the `.bb8template` subset
/// when `value`/`last_input`/`last_output` are zero and `desc` is `None`).
///
/// See `docs/spec/01-brain-genetics.md` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§1.2 and ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§10.1 for the JSON mapping.
#[derive(Clone, Debug, PartialEq)]
pub struct NodeRecord {
    /// Activation function.
    pub node_type: NodeType,
    /// Node array position (informational; constructors use slice order).
    pub index: u32,
    /// Innovation number.
    pub innovation: i64,
    /// Custom description. `None` for base nodes (name derived from index).
    pub desc: Option<String>,
    /// Bias / default activation.
    pub base_activation: f32,
    /// Current output (`Node.Value`).
    pub value: f32,
    /// Previous full activation (`Node.LastInput`).
    pub last_input: f32,
    /// Previous output (`Node.LastOutput`).
    pub last_output: f32,
}

impl NodeRecord {
    /// Creates a record in the `.bb8template` shape (no runtime state).
    pub fn template(
        node_type: NodeType,
        index: u32,
        innovation: i64,
        base_activation: f32,
    ) -> Self {
        Self {
            node_type,
            index,
            innovation,
            desc: None,
            base_activation,
            value: 0.0,
            last_input: 0.0,
            last_output: 0.0,
        }
    }
}

/// Serialized synapse record (`Synaps` in the game, `NEATBrain.cs:172-183`).
#[derive(Clone, Debug, PartialEq)]
pub struct SynapseRecord {
    /// Innovation number (primary key for cross-genome alignment).
    pub innovation: i64,
    /// Source node index.
    pub node_in: u32,
    /// Destination node index.
    pub node_out: u32,
    /// Connection weight.
    pub weight: f32,
    /// Whether the connection transmits.
    pub enabled: bool,
}

/// Read-only node row for brain-graph panels.
#[derive(Clone, Debug, PartialEq)]
pub struct BrainNodeView {
    /// Array index (stable for this graph view).
    pub index: usize,
    /// Activation function.
    pub node_type: NodeType,
    /// Innovation number.
    pub innovation: i64,
    /// Input/output enum name for base nodes, custom hidden description otherwise.
    pub label: String,
    /// Bias / default activation.
    pub base_activation: f32,
    /// Current runtime value (`Node.Value`).
    pub value: f32,
    /// Previous full activation.
    pub last_input: f32,
    /// Previous output.
    pub last_output: f32,
}

/// Read-only synapse row for brain-graph panels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrainSynapseView {
    /// Array index in this graph view.
    pub index: usize,
    /// Innovation number.
    pub innovation: i64,
    /// Source node index.
    pub node_in: usize,
    /// Destination node index.
    pub node_out: usize,
    /// Connection weight.
    pub weight: f32,
    /// Whether the connection is enabled.
    pub enabled: bool,
}

/// Complete read-only snapshot for a brain-graph panel.
#[derive(Clone, Debug, PartialEq)]
pub struct BrainGraphView {
    /// Nodes in the graph's array order.
    pub nodes: Vec<BrainNodeView>,
    /// Synapses in template order.
    pub synapses: Vec<BrainSynapseView>,
    /// Current output values (input values live in the caller's [`BrainInputs`]).
    pub outputs: [f32; N_OUTPUTS],
}

/// Draft-editor validation result.
///
/// Unlike [`Brain::validate`] this permits disconnected/floating hidden nodes
/// while the user is drawing the graph. Errors describe editor-breaking
/// structure; `floating_hidden` is advisory and does not make the draft invalid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BrainEditorValidation {
    /// Structural errors (base-node types, endpoints, self/duplicate links).
    pub errors: Vec<String>,
    /// Hidden node indices with no incoming or no outgoing synapse.
    pub floating_hidden: Vec<usize>,
}

impl BrainEditorValidation {
    /// True when no blocking structural error was found.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Settings needed by brain mutation.
///
/// Like [`crate::genome::GenomeSettings`] this decouples `brain.rs` from fmt-dev's
/// `SimSettings`; when `settings.rs` lands, implement `BrainSettings` for it.
/// Values are scenario settings from `Here/SettingScripts/ScenarioSettings.cs`.
pub trait BrainSettings {
    /// `synapseMutationChance` (default 0.6).
    fn synapse_mutation_chance(&self) -> f32;
    /// `synapseAddChance` (default 0.1).
    fn synapse_add_chance(&self) -> f32;
    /// `synapseChangeChance` (default 0.75).
    fn synapse_change_chance(&self) -> f32;
    /// `synapseFlipChance` (default 0.025).
    fn synapse_flip_chance(&self) -> f32;
    /// `synapseToggleChance` (default 0.025).
    fn synapse_toggle_chance(&self) -> f32;
    /// `synapseRemoveChance` (default 0.1).
    fn synapse_remove_chance(&self) -> f32;
    /// `neuronDefaultChance` (default 0.7).
    fn neuron_default_chance(&self) -> f32;
    /// `neuronChangeChance` (default 0.1).
    fn neuron_change_chance(&self) -> f32;
    /// `neuronAddChance` (default 0.1).
    fn neuron_add_chance(&self) -> f32;
    /// `neuronRemoveChance` (default 0.1).
    fn neuron_remove_chance(&self) -> f32;
    /// `disableHerding` (default false): hides the Herding output and prevents
    /// new synapses from targeting it.
    fn disable_herding(&self) -> bool;
}

/// Captured game defaults for [`BrainSettings`].
///
/// Temporary shim until fmt-dev's `SimSettings` implements [`BrainSettings`];
/// production code must not depend on it (same policy as
/// `genome::DefaultGenomeSettings`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DefaultBrainSettings {
    /// `synapseMutationChance`.
    pub synapse_mutation_chance: f32,
    /// `synapseAddChance`.
    pub synapse_add_chance: f32,
    /// `synapseChangeChance`.
    pub synapse_change_chance: f32,
    /// `synapseFlipChance`.
    pub synapse_flip_chance: f32,
    /// `synapseToggleChance`.
    pub synapse_toggle_chance: f32,
    /// `synapseRemoveChance`.
    pub synapse_remove_chance: f32,
    /// `neuronDefaultChance`.
    pub neuron_default_chance: f32,
    /// `neuronChangeChance`.
    pub neuron_change_chance: f32,
    /// `neuronAddChance`.
    pub neuron_add_chance: f32,
    /// `neuronRemoveChance`.
    pub neuron_remove_chance: f32,
    /// `disableHerding`.
    pub disable_herding: bool,
}

impl DefaultBrainSettings {
    /// Captured 0.6.3.1 defaults (`ScenarioSettings.cs:56-219,257-263`).
    pub fn game_defaults() -> Self {
        Self {
            synapse_mutation_chance: 0.6,
            synapse_add_chance: 0.1,
            synapse_change_chance: 0.75,
            synapse_flip_chance: 0.025,
            synapse_toggle_chance: 0.025,
            synapse_remove_chance: 0.1,
            neuron_default_chance: 0.7,
            neuron_change_chance: 0.1,
            neuron_add_chance: 0.1,
            neuron_remove_chance: 0.1,
            disable_herding: false,
        }
    }
}

impl BrainSettings for DefaultBrainSettings {
    fn synapse_mutation_chance(&self) -> f32 {
        self.synapse_mutation_chance
    }
    fn synapse_add_chance(&self) -> f32 {
        self.synapse_add_chance
    }
    fn synapse_change_chance(&self) -> f32 {
        self.synapse_change_chance
    }
    fn synapse_flip_chance(&self) -> f32 {
        self.synapse_flip_chance
    }
    fn synapse_toggle_chance(&self) -> f32 {
        self.synapse_toggle_chance
    }
    fn synapse_remove_chance(&self) -> f32 {
        self.synapse_remove_chance
    }
    fn neuron_default_chance(&self) -> f32 {
        self.neuron_default_chance
    }
    fn neuron_change_chance(&self) -> f32 {
        self.neuron_change_chance
    }
    fn neuron_add_chance(&self) -> f32 {
        self.neuron_add_chance
    }
    fn neuron_remove_chance(&self) -> f32 {
        self.neuron_remove_chance
    }
    fn disable_herding(&self) -> bool {
        self.disable_herding
    }
}

/// Production seam: the aggregate simulation settings implement the brain's
/// mutation settings view (`docs/INTERFACES.md` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§4). Field paths are maintained
/// by fmt-dev's `settings.rs`.
impl BrainSettings for crate::settings::SimSettings {
    fn synapse_mutation_chance(&self) -> f32 {
        self.scenario.synapse_mutation_chance
    }
    fn synapse_add_chance(&self) -> f32 {
        self.scenario.synapse_add_chance
    }
    fn synapse_change_chance(&self) -> f32 {
        self.scenario.synapse_change_chance
    }
    fn synapse_flip_chance(&self) -> f32 {
        self.scenario.synapse_flip_chance
    }
    fn synapse_toggle_chance(&self) -> f32 {
        self.scenario.synapse_toggle_chance
    }
    fn synapse_remove_chance(&self) -> f32 {
        self.scenario.synapse_remove_chance
    }
    fn neuron_default_chance(&self) -> f32 {
        self.scenario.neuron_default_chance
    }
    fn neuron_change_chance(&self) -> f32 {
        self.scenario.neuron_change_chance
    }
    fn neuron_add_chance(&self) -> f32 {
        self.scenario.neuron_add_chance
    }
    fn neuron_remove_chance(&self) -> f32 {
        self.scenario.neuron_remove_chance
    }
    fn disable_herding(&self) -> bool {
        self.scenario.disable_herding
    }
}

/// The activation math shared by all nodes (`NEATBrain.ExecuteNeuron`,
/// `NEATBrain.cs:612-641`, plus `SoftLatchFunc`, `:1105-1133`).
///
/// Returns `(output, last_input)` where `output` is clamped to
/// `[-1024, 1024]` and `last_input` is the full activation `x` stored as
/// `Node.LastInput` (after bias handling).
#[inline]
pub(crate) fn activation(
    kind: NodeType,
    bias: f32,
    raw_input: f32,
    prev_out: f32,
    prev_in: f32,
    period: f32,
) -> (f32, f32) {
    // `if (!TypeUsesBiasDifferently(Type)) input += baseActivation; else if (Type == Mult) input *= baseActivation;` (`input` is a `float` parameter: the result is
    // stored as a `float`).
    let x = if kind.uses_bias_differently() {
        if kind == NodeType::Mult {
            raw_input * bias
        } else {
            raw_input
        }
    } else {
        raw_input + bias
    };
    (
        clamp(
            activation_function(kind, bias, x, prev_out, prev_in, period),
            -OUTPUT_CLAMP,
            OUTPUT_CLAMP,
        ),
        x,
    )
}

/// The `switch` of `ExecuteNeuron` on the node's full activation `x` (before the `Mathf.Clamp`).
///
/// The game runs on Mono, which does the arithmetic of a C# expression in `double` and rounds to `float` only where the value is stored in a variable or field,
/// passed to a method (`Mathf.Exp`, `Mathf.Pow`, `Mathf.Clamp`) or returned. Every expression below that holds more than one operation is therefore written as
/// ONE `double` expression with the roundings at those places; `f32` steps give 1 ulp differences that the nodes after then carry on (checked against the
/// original game with `tools/braincheck/game_diff`: Sigmoid 4,593, Gaussian 2,605, Integrator 653, Inhibitory 1,306 and SoftLatch 658 nodes, all bit-exact now;
/// with `f32` steps 3,841, 1,768, 649, 1,281 and 631 of them were). A single operation is the same either way (`double` holds the exact result of one
/// `f32` operation, and rounding that once is the `f32` operation).
#[inline]
fn activation_function(
    kind: NodeType,
    bias: f32,
    x: f32,
    prev_out: f32,
    prev_in: f32,
    period: f32,
) -> f32 {
    match kind {
        NodeType::Input | NodeType::Linear | NodeType::Mult => x,
        NodeType::Sigmoid => sigmoid(x),
        NodeType::TanH => tanh(x),
        NodeType::Sine => sin(x),
        NodeType::ReLu => relu(x),
        NodeType::Gaussian => gaussian(x),
        NodeType::Latch => {
            if x >= 1.0 {
                1.0
            } else if x <= 0.0 {
                0.0
            } else {
                prev_out
            }
        }
        // `(input - node.LastInput) / period`
        NodeType::Differential => ((f64::from(x) - f64::from(prev_in)) / f64::from(period)) as f32,
        NodeType::Abs => x.abs(),
        // `node.LastOutput + input * period`
        NodeType::Integrator => (f64::from(prev_out) + f64::from(x) * f64::from(period)) as f32,
        // `input - node.LastInput + node.LastOutput * Mathf.Exp((0f - node.baseActivation) * period)`: the `Exp` takes and returns a float.
        NodeType::Inhibitory => {
            ((f64::from(x) - f64::from(prev_in))
                + f64::from(prev_out) * f64::from(exp(-bias * period))) as f32
        }
        NodeType::SoftLatch => soft_latch(bias, x, prev_out, prev_in),
    }
}

/// The activation functions alone, for the game-vs-port test (`brain_vs_game --acts`): `x` is the node's FULL activation (what the game keeps as `LastInput`: the sum
/// with the bias already added or multiplied in), and the result is the node's new output, clamped as `ExecuteNeuron` clamps it, and `x` again.
#[doc(hidden)]
#[must_use]
pub fn execute_neuron_from_activation(
    kind: NodeType,
    bias: f32,
    x: f32,
    prev_out: f32,
    prev_in: f32,
    period: f32,
) -> (f32, f32) {
    (
        clamp(
            activation_function(kind, bias, x, prev_out, prev_in, period),
            -OUTPUT_CLAMP,
            OUTPUT_CLAMP,
        ),
        x,
    )
}

/// `NEATBrain.ExecuteNeuron` on plain numbers, for a simulator that steps nodes one by one (the Bibite Editor's brain tab): returns
/// the node's new output (also its `Value` and `LastOutput`, clamped to +-1024) and the full activation it keeps as `LastInput`.
#[must_use]
pub fn execute_neuron(
    kind: NodeType,
    bias: f32,
    input: f32,
    last_output: f32,
    last_input: f32,
    period: f32,
) -> (f32, f32) {
    activation(kind, bias, input, last_output, last_input, period)
}

/// `NEATBrain.SoftLatchFunc` (`NEATBrain.cs:1105-1133`), exact branch structure and the game's evaluation (see [`activation_function`]): the `Mathf.Exp` calls
/// take and return floats, `num3` is a float local, the rest of each `return` expression is one `double` expression.
#[inline]
pub(crate) fn soft_latch(bias: f32, x: f32, last_output: f32, last_input: f32) -> f32 {
    if x >= 0.999 {
        return 1.0;
    }
    if x <= 0.001 {
        return 0.0;
    }
    let mut li = last_input;
    if li >= 0.999 {
        li = 1.0;
    }
    if li <= 0.001 {
        li = 0.0;
    }
    let lo = f64::from(last_output);
    if x < li {
        // `lastOutput / (1f - Mathf.Exp((0f - baseActivation) * num)) * (1f - Mathf.Exp((0f - baseActivation) * x))`
        let a = f64::from(exp(-bias * li));
        let c = f64::from(exp(-bias * x));
        return (lo / (1.0 - a) * (1.0 - c)) as f32;
    }
    // `baseActivation * (num - 1f)` is one double expression handed to `Mathf.Exp` as a float.
    let e1 = f64::from(exp((f64::from(bias) * (f64::from(li) - 1.0)) as f32));
    let num3 = ((lo - e1) / (1.0 - e1)) as f32; // a float local
    let e2 = f64::from(exp((f64::from(bias) * (f64::from(x) - 1.0)) as f32));
    (f64::from(num3) + (1.0 - f64::from(num3)) * e2) as f32
}

/// Extracts 4 disjoint mutable references at strictly increasing indices in 100% safe Rust.
#[inline]
fn take_4_mut<T>(slice: &mut [T], idx: [usize; 4]) -> [&mut T; 4] {
    let (a, r) = slice
        .split_at_mut(idx[0])
        .1
        .split_first_mut()
        .expect("idx[0]");
    let (b, r) = r
        .split_at_mut(idx[1] - idx[0] - 1)
        .1
        .split_first_mut()
        .expect("idx[1]");
    let (c, r) = r
        .split_at_mut(idx[2] - idx[1] - 1)
        .1
        .split_first_mut()
        .expect("idx[2]");
    let (d, _) = r
        .split_at_mut(idx[3] - idx[2] - 1)
        .1
        .split_first_mut()
        .expect("idx[3]");
    [a, b, c, d]
}

/// Extracts 8 disjoint mutable references at strictly increasing indices in 100% safe Rust.
#[inline]
fn take_8_mut<T>(slice: &mut [T], idx: [usize; 8]) -> [&mut T; 8] {
    let (a, r) = slice
        .split_at_mut(idx[0])
        .1
        .split_first_mut()
        .expect("idx[0]");
    let (b, r) = r
        .split_at_mut(idx[1] - idx[0] - 1)
        .1
        .split_first_mut()
        .expect("idx[1]");
    let (c, r) = r
        .split_at_mut(idx[2] - idx[1] - 1)
        .1
        .split_first_mut()
        .expect("idx[2]");
    let (d, r) = r
        .split_at_mut(idx[3] - idx[2] - 1)
        .1
        .split_first_mut()
        .expect("idx[3]");
    let (e, r) = r
        .split_at_mut(idx[4] - idx[3] - 1)
        .1
        .split_first_mut()
        .expect("idx[4]");
    let (f, r) = r
        .split_at_mut(idx[5] - idx[4] - 1)
        .1
        .split_first_mut()
        .expect("idx[5]");
    let (g, r) = r
        .split_at_mut(idx[6] - idx[5] - 1)
        .1
        .split_first_mut()
        .expect("idx[6]");
    let (h, _) = r
        .split_at_mut(idx[7] - idx[6] - 1)
        .1
        .split_first_mut()
        .expect("idx[7]");
    [a, b, c, d, e, f, g, h]
}

/// One node of the compiled plan that has incoming synapses: its edges are `plan_edges[begin..end]`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PlanGroup {
    /// Precomputed offset in `Brain::runtime` for `(value, last_out, last_in)`.
    dst_off: u32,
    begin: u32,
    end: u32,
    bias: f32,
    kind: NodeType,
}

/// One enabled synapse of the compiled plan.
#[derive(Clone, Copy, Debug, PartialEq)]
struct PlanEdge {
    /// Precomputed offset in `Brain::runtime` for the source node's `last_out`.
    src_off: u32,
    weight: f32,
}

/// Offset in `Brain::runtime` where non-input node `(value, last_out, last_in)` triples begin.
/// Layout of `runtime` (length `node_count * 3`, one contiguous heap allocation):
/// - `[0 .. N_INPUTS]`: input bank 0
/// - `[N_INPUTS .. 2 * N_INPUTS]`: input bank 1 (banks alternate on `step` with zero copy)
/// - `[2 * N_INPUTS .. 3 * N_INPUTS]`: input `last_in` (cold, kept for exact save/checkpoint round-trip)
/// - `[3 * N_INPUTS ..]`: for each non-input node `i >= N_INPUTS`, `[value, last_out, last_in]`
const RUNTIME_NON_INPUT_BASE: usize = N_INPUTS * 3;

/// A NEAT brain: node/synapse SoA plus a CSR execution plan.
///
/// Construct with [`Brain::starter`], [`Brain::from_records`] (runtime snapshot
/// semantics: state fields honoured) or [`Brain::from_template_records`]
/// (template semantics: state zeroed and bias-initialised like the game's
/// `FinalizeEditing`).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BrainTopology {
    /// Compiled execution plan: one record per node with enabled incoming synapses, in CSR target order.
    plan_groups: Vec<PlanGroup>,
    /// Compiled enabled synapse edges grouped by target.
    plan_edges: Vec<PlanEdge>,
    /// Cached bitmask of inputs with at least one outgoing synapse (enabled or not).
    used_input_mask: u64,
    /// Set when topology changed and the CSR plan/masks need a rebuild before the next step.
    plan_dirty: bool,
    /// Cached bitmask of outputs with at least one incoming synapse.
    used_output_mask: u16,
    herding_enabled: bool,

    kind: Vec<NodeType>,
    bias: Vec<f32>,
    innovation: Vec<i64>,
    custom_desc: Vec<Option<Box<str>>>,
    syn_in: Vec<u32>,
    syn_out: Vec<u32>,
    syn_weight: Vec<f32>,
    syn_enabled: Vec<bool>,
    syn_innovation: Vec<i64>,
    in_degree: Vec<u16>,
    out_degree: Vec<u16>,
    node_max_innovation: i64,
    connection_max_innovation: i64,
}

impl BrainTopology {
    fn recompute_degrees(&mut self) {
        let n = self.kind.len();
        self.in_degree.clear();
        self.in_degree.resize(n, 0);
        self.out_degree.clear();
        self.out_degree.resize(n, 0);
        self.used_input_mask = 0;
        self.used_output_mask = 0;
        for s in 0..self.syn_in.len() {
            let a = self.syn_in[s] as usize;
            let b = self.syn_out[s] as usize;
            if a != b {
                self.out_degree[a] += 1;
                self.in_degree[b] += 1;
                if a < N_INPUTS {
                    self.used_input_mask |= 1_u64 << (a as u64);
                }
                if (FIRST_OUTPUT..FIRST_HIDDEN).contains(&b) {
                    self.used_output_mask |= 1_u16 << ((b - FIRST_OUTPUT) as u16);
                }
            }
        }
    }

    fn rebuild_csr(&mut self) {
        self.compile_plan();
    }

    fn compile_plan(&mut self) {
        let (groups, edges) = self.compiled_plan();
        self.plan_groups = groups;
        self.plan_edges = edges;
    }

    fn compiled_plan(&self) -> (Vec<PlanGroup>, Vec<PlanEdge>) {
        let n = self.kind.len();
        let mut targets = Vec::new();
        let mut scratch = vec![0_u32; n * 3];
        let (slot, rest) = scratch.split_at_mut(n);
        slot.fill(u32::MAX);
        let (counts, cursor) = rest.split_at_mut(n);
        for s in 0..self.syn_in.len() {
            if !self.syn_enabled[s] {
                continue;
            }
            let out = self.syn_out[s] as usize;
            if !self.herding_enabled && out == HERDING_SKIPPED_NODE {
                continue;
            }
            if slot[out] == u32::MAX {
                slot[out] = targets.len() as u32;
                targets.push(out as u32);
            }
            counts[out] += 1;
        }
        let mut groups = Vec::with_capacity(targets.len());
        let mut acc = 0_u32;
        for (g, &target) in targets.iter().enumerate() {
            let begin = acc;
            acc += counts[target as usize];
            cursor[g] = begin;
            groups.push(PlanGroup {
                dst_off: (RUNTIME_NON_INPUT_BASE + (target as usize - N_INPUTS) * 3) as u32,
                begin,
                end: acc,
                bias: self.bias[target as usize],
                kind: self.kind[target as usize],
            });
        }
        let mut edges = vec![
            PlanEdge {
                src_off: 0,
                weight: 0.0
            };
            acc as usize
        ];
        for s in 0..self.syn_in.len() {
            if !self.syn_enabled[s] {
                continue;
            }
            let out = self.syn_out[s] as usize;
            if !self.herding_enabled && out == HERDING_SKIPPED_NODE {
                continue;
            }
            let g = slot[out] as usize;
            let src = self.syn_in[s] as usize;
            let src_off = if src < N_INPUTS {
                (N_INPUTS + src) as u32
            } else {
                (RUNTIME_NON_INPUT_BASE + (src - N_INPUTS) * 3 + 1) as u32
            };
            edges[cursor[g] as usize] = PlanEdge {
                src_off,
                weight: self.syn_weight[s],
            };
            cursor[g] += 1;
        }
        (groups, edges)
    }

    fn find_synapse(&self, node_in: u32, node_out: u32) -> Option<usize> {
        self.syn_in
            .iter()
            .zip(self.syn_out.iter())
            .position(|(a, b)| *a == node_in && *b == node_out)
    }

    fn push_synapse(&mut self, node_in: u32, node_out: u32, weight: f32, enabled: bool) -> usize {
        mutation_counters::add_synapse_added(1);
        let index = self.syn_in.len();
        self.syn_in.push(node_in);
        self.syn_out.push(node_out);
        self.syn_weight.push(weight);
        self.syn_enabled.push(enabled);
        let inov = self.connection_max_innovation;
        self.connection_max_innovation += 1;
        self.syn_innovation.push(inov);
        if node_in != node_out {
            self.out_degree[node_in as usize] += 1;
            self.in_degree[node_out as usize] += 1;
            if (node_in as usize) < N_INPUTS {
                self.used_input_mask |= 1_u64 << (node_in as u64);
            }
            if (FIRST_OUTPUT..FIRST_HIDDEN).contains(&(node_out as usize)) {
                self.used_output_mask |= 1_u16 << ((node_out - FIRST_OUTPUT as u32) as u16);
            }
        }
        self.plan_dirty = true;
        index
    }

    fn compact_synapses_where(&mut self, mut remove: impl FnMut(usize, u32, u32) -> bool) {
        let len = self.syn_in.len();
        let mut write = 0_usize;
        for read in 0..len {
            let a = self.syn_in[read];
            let b = self.syn_out[read];
            if remove(read, a, b) {
                continue;
            }
            if write != read {
                self.syn_in[write] = a;
                self.syn_out[write] = b;
                self.syn_weight[write] = self.syn_weight[read];
                self.syn_enabled[write] = self.syn_enabled[read];
                self.syn_innovation[write] = self.syn_innovation[read];
            }
            write += 1;
        }
        mutation_counters::add_synapse_removed((len - write) as u64);
        self.syn_in.truncate(write);
        self.syn_out.truncate(write);
        self.syn_weight.truncate(write);
        self.syn_enabled.truncate(write);
        self.syn_innovation.truncate(write);
    }
}

/// Lightweight weak-reference interning table used during save loading so loaded clones of
/// the same species share one [`Arc<BrainTopology>`] without leaking memory once they die.
#[derive(Clone, Debug, Default)]
pub(crate) struct BrainTopologyInterner {
    entries: HashMap<u64, Vec<Weak<BrainTopology>>>,
}

impl BrainTopologyInterner {
    pub(crate) fn intern(&mut self, brain: &mut Brain) {
        let key = brain.topology_hash();
        let bucket = self.entries.entry(key).or_default();
        bucket.retain(|weak| weak.strong_count() > 0);
        for weak in bucket.iter() {
            if let Some(existing) = weak.upgrade()
                && *existing == *brain.topo
            {
                brain.topo = existing;
                return;
            }
        }
        if bucket.len() < 8 {
            bucket.push(Arc::downgrade(&brain.topo));
        }
        if self.entries.len() > 2048 {
            self.entries.retain(|_, list| {
                list.retain(|weak| weak.strong_count() > 0);
                !list.is_empty()
            });
        }
    }
}

/// A NEAT brain: compact hot runtime state plus copy-on-write shared topology.
///
/// Hot state (`runtime`, `topo` handle, `cur_input_bank`) occupies 40 bytes inline so
/// `BibiteRecord` shrinks by 320 bytes and unmutated clones share a single compiled
/// topology allocation across the population.
#[derive(Clone, Debug)]
#[repr(C)]
pub struct Brain {
    /// Unified runtime node state (`node_count * 3` floats; see [`RUNTIME_NON_INPUT_BASE`]).
    runtime: Vec<f32>,
    /// Copy-on-write shared topology and compiled CSR execution plan (`Arc::make_mut` on edit/mutation).
    topo: Arc<BrainTopology>,
    /// Active input bank (`0` or `1`) in `runtime[0..2*N_INPUTS]`; flipped on every `step`.
    cur_input_bank: u8,
}

impl PartialEq for Brain {
    fn eq(&self, other: &Self) -> bool {
        if !Arc::ptr_eq(&self.topo, &other.topo) && *self.topo != *other.topo {
            return false;
        }
        // Compare logical input banks and non-input triples independent of `cur_input_bank`.
        let sc = self.cur_input_base();
        let oc = other.cur_input_base();
        let sp = self.prev_input_base();
        let op = other.prev_input_base();
        self.runtime[sc..sc + N_INPUTS] == other.runtime[oc..oc + N_INPUTS]
            && self.runtime[sp..sp + N_INPUTS] == other.runtime[op..op + N_INPUTS]
            && self.runtime[N_INPUTS * 2..] == other.runtime[N_INPUTS * 2..]
    }
}

impl Brain {
    #[inline]
    fn cur_input_base(&self) -> usize {
        usize::from(self.cur_input_bank) * N_INPUTS
    }

    #[inline]
    fn prev_input_base(&self) -> usize {
        usize::from(self.cur_input_bank ^ 1) * N_INPUTS
    }

    #[inline]
    fn val_idx(&self, index: usize) -> usize {
        if index < N_INPUTS {
            self.cur_input_base() + index
        } else {
            RUNTIME_NON_INPUT_BASE + (index - N_INPUTS) * 3
        }
    }

    #[inline]
    fn last_out_idx(&self, index: usize) -> usize {
        if index < N_INPUTS {
            self.prev_input_base() + index
        } else {
            RUNTIME_NON_INPUT_BASE + (index - N_INPUTS) * 3 + 1
        }
    }

    #[inline]
    fn last_in_idx(&self, index: usize) -> usize {
        if index < N_INPUTS {
            N_INPUTS * 2 + index
        } else {
            RUNTIME_NON_INPUT_BASE + (index - N_INPUTS) * 3 + 2
        }
    }
    /// The official "Basic bibite" starter brain: 48 nodes, 3 enabled synapses,
    /// captured from `testdata/real/templates_current/Basic_bibite_0.6.3.1.bb8template`.
    ///
    /// Synapses: `Fullness(3) -> Digestion(39) w=4.07295752`,
    /// `PlantAngle(13) -> Rotate(34) w=1.15925133`,
    /// `PlantCloseness(12) -> Accelerate(33) w=-0.401356`.
    /// Output biases: `Accelerate=0.4535929`, `EggProduction=0.2`,
    /// `Want2Eat=1.228`, `Digestion=-2.06689548`; all other biases 0.
    pub fn starter() -> Self {
        Self::starter_with_period(DEFAULT_BRAIN_PERIOD)
    }

    /// [`Brain::starter`] with an explicit period for the initial activation.
    pub fn starter_with_period(period: f32) -> Self {
        static STARTER_TOPO: OnceLock<Arc<BrainTopology>> = OnceLock::new();
        let topo = Arc::clone(STARTER_TOPO.get_or_init(|| {
            let mut nodes = Vec::with_capacity(FIRST_HIDDEN);
            for (i, input) in ALL_INPUTS.iter().enumerate() {
                nodes.push(NodeRecord {
                    node_type: NodeType::Input,
                    index: i as u32,
                    innovation: i as i64 + 1,
                    desc: Some(input.name().to_string()),
                    base_activation: 0.0,
                    value: 0.0,
                    last_input: 0.0,
                    last_output: 0.0,
                });
            }
            let biases = [
                0.453_592_9_f32, // Accelerate
                0.0,             // Rotate
                0.0,             // Herding
                0.2,             // EggProduction
                0.0,             // Want2Lay
                1.228,           // Want2Eat
                -2.066_895_5,    // Digestion
                0.0,             // Grab
                0.0,             // ClkReset
                0.0,             // PhereOut1
                0.0,             // PhereOut2
                0.0,             // PhereOut3
                0.0,             // Want2Grow
                0.0,             // Want2Heal
                0.0,             // Want2Attack
            ];
            for (i, output) in ALL_OUTPUTS.iter().enumerate() {
                let index = FIRST_OUTPUT + i;
                nodes.push(NodeRecord {
                    node_type: output.node_type(),
                    index: index as u32,
                    innovation: index as i64 + 1,
                    desc: Some(output.name().to_string()),
                    base_activation: biases[i],
                    value: 0.0,
                    last_input: 0.0,
                    last_output: 0.0,
                });
            }
            let synapses = [
                SynapseRecord {
                    innovation: 1,
                    node_in: Input::Fullness.index() as u32,
                    node_out: FIRST_OUTPUT as u32 + Output::Digestion.index() as u32,
                    weight: 4.072_957_5,
                    enabled: true,
                },
                SynapseRecord {
                    innovation: 2,
                    node_in: Input::PlantAngle.index() as u32,
                    node_out: FIRST_OUTPUT as u32 + Output::Rotate.index() as u32,
                    weight: 1.159_251_3,
                    enabled: true,
                },
                SynapseRecord {
                    innovation: 3,
                    node_in: Input::PlantCloseness.index() as u32,
                    node_out: FIRST_OUTPUT as u32 + Output::Accelerate.index() as u32,
                    weight: -0.401_356,
                    enabled: true,
                },
            ];
            let mut brain =
                Self::build(&nodes, &synapses, true).expect("starter brain records are valid");
            brain.repair_floating_hidden();
            let t = Arc::make_mut(&mut brain.topo);
            t.node_max_innovation = FIRST_HIDDEN as i64 + 1; // 49; next hidden gets 50
            t.connection_max_innovation = 4; // next new synapse gets Inov 4
            brain.topo
        }));
        let mut brain = Self {
            runtime: vec![0.0_f32; topo.kind.len() * 3],
            topo,
            cur_input_bank: 0,
        };
        brain.initialize_states(period);
        brain
    }

    /// Builds a brain from plain records, keeping their runtime state
    /// (`value`/`last_input`/`last_output`) ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â the `.bb8`/save-bundle shape.
    ///
    /// CSR and degree counters are rebuilt and floating hidden nodes are
    /// repaired (game `ComputeActiveNeurons`).
    pub fn from_records(nodes: &[NodeRecord], synapses: &[SynapseRecord]) -> Result<Self> {
        let mut brain = Self::build(nodes, synapses, false)?;
        brain.repair_floating_hidden();
        Ok(brain)
    }

    /// A node with no enabled incoming synapse is never run (`brainTargets` holds only the nodes some enabled synapse ends in), so in the game it holds what `FinalizeEditing`
    /// gave it for ever: `f(0 + bias)` (measured on the original game's own saves: 4,881 such nodes of 622 evolved bibites, none holds anything else). A save the port wrote
    /// while a child kept its parent's running node values (before [`Brain::reset_runtime_state`]) can hold the parent's last output in such a node, a constant pheromone or
    /// herding output with the synapse disabled and no bias; this puts those back. A value that already is `f(bias)` (every value a game save holds, to a rounding) is left alone.
    ///
    /// The world calls this when it loads a bibite from a save; [`Brain::from_records`] itself keeps the records' node state exactly (the replay of the game's brain ticks and the
    /// editor depend on that).
    pub fn heal_unfed_nodes(&mut self) {
        let mut fed = vec![false; self.topo.kind.len()];
        for (index, &enabled) in self.topo.syn_enabled.iter().enumerate() {
            if enabled && let Some(slot) = fed.get_mut(self.topo.syn_out[index] as usize) {
                *slot = true;
            }
        }
        for i in FIRST_OUTPUT..self.topo.kind.len() {
            if fed[i] {
                continue;
            }
            let (fresh, last_in) =
                activation(self.topo.kind[i], self.topo.bias[i], 0.0, 0.0, 0.0, 1.0);
            let tolerance = 1e-4 * fresh.abs().max(1.0);
            let close =
                |held: f32| (held - fresh).abs() <= tolerance || held.to_bits() == fresh.to_bits();
            let off = RUNTIME_NON_INPUT_BASE + (i - N_INPUTS) * 3;
            if !close(self.runtime[off]) || !close(self.runtime[off + 1]) {
                self.runtime[off] = fresh;
                self.runtime[off + 1] = fresh;
                self.runtime[off + 2] = last_in;
            }
        }
    }

    /// Builds a brain from records exactly as they are: no repair of a floating hidden node and no clamp of a soft latch's bias.
    /// This is what the Bibite Editor saves (`BibiteEditorPanel.SaveTemplate` keeps the edited nodes and connections; the repair is
    /// `ComputeActiveNeurons`'s, and happens when a brain is loaded to run).
    pub fn from_records_unrepaired(
        nodes: &[NodeRecord],
        synapses: &[SynapseRecord],
    ) -> Result<Self> {
        Self::build(nodes, synapses, false)
    }

    /// Builds a brain from template records: runtime state is discarded, then
    /// every non-input node is executed once with `input = 0` and `period`,
    /// exactly like `NEATBrain.FinalizeEditing` (`NEATBrain.cs:453-460`).
    pub fn from_template_records(
        nodes: &[NodeRecord],
        synapses: &[SynapseRecord],
        period: f32,
    ) -> Result<Self> {
        let mut brain = Self::build(nodes, synapses, true)?;
        brain.repair_floating_hidden();
        brain.initialize_states(period);
        Ok(brain)
    }

    fn build(nodes: &[NodeRecord], synapses: &[SynapseRecord], zero_state: bool) -> Result<Self> {
        if nodes.len() < FIRST_HIDDEN {
            return Err(Error::invalid_data(format!(
                "brain has {} nodes, expected at least {FIRST_HIDDEN}",
                nodes.len()
            )));
        }
        if nodes.len() > MAX_NODES {
            return Err(Error::invalid_data(format!(
                "brain has {} nodes, cap is {MAX_NODES}",
                nodes.len()
            )));
        }
        if synapses.len() > MAX_SYNAPSES {
            return Err(Error::invalid_data(format!(
                "brain has {} synapses, cap is {MAX_SYNAPSES}",
                synapses.len()
            )));
        }
        let n = nodes.len();
        let mut kind = Vec::with_capacity(n);
        let mut bias = Vec::with_capacity(n);
        let mut innovation = Vec::with_capacity(n);
        let mut custom_desc: Vec<Option<Box<str>>> = Vec::with_capacity(n - FIRST_HIDDEN);
        let mut runtime = vec![0.0_f32; n * 3];
        let mut node_max = FIRST_HIDDEN as i64 + 1;
        for (i, node) in nodes.iter().enumerate() {
            if i < N_INPUTS && node.node_type != NodeType::Input {
                return Err(Error::invalid_data(format!(
                    "node {i} is in the input range but has type {}",
                    node.node_type.name()
                )));
            }
            if (N_INPUTS..FIRST_HIDDEN).contains(&i) && node.node_type == NodeType::Input {
                return Err(Error::invalid_data(format!(
                    "output node {i} has Input activation"
                )));
            }
            kind.push(node.node_type);
            bias.push(node.base_activation);
            innovation.push(node.innovation);
            if i >= FIRST_HIDDEN {
                custom_desc.push(node.desc.as_deref().map(Box::from));
            }
            if !zero_state {
                if i < N_INPUTS {
                    runtime[i] = node.value;
                    runtime[N_INPUTS + i] = node.last_output;
                    runtime[N_INPUTS * 2 + i] = node.last_input;
                } else {
                    let off = RUNTIME_NON_INPUT_BASE + (i - N_INPUTS) * 3;
                    runtime[off] = node.value;
                    runtime[off + 1] = node.last_output;
                    runtime[off + 2] = node.last_input;
                }
            }
            node_max = node_max.max(node.innovation);
        }
        let mut syn_in = Vec::with_capacity(synapses.len());
        let mut syn_out = Vec::with_capacity(synapses.len());
        let mut syn_weight = Vec::with_capacity(synapses.len());
        let mut syn_enabled = Vec::with_capacity(synapses.len());
        let mut syn_innovation = Vec::with_capacity(synapses.len());
        let mut conn_max = 1_i64;
        for (i, syn) in synapses.iter().enumerate() {
            let a = syn.node_in as usize;
            let b = syn.node_out as usize;
            if a >= n || b >= n {
                return Err(Error::invalid_data(format!(
                    "synapse {i} endpoints ({a}->{b}) out of range for {n} nodes"
                )));
            }
            syn_in.push(syn.node_in);
            syn_out.push(syn.node_out);
            syn_weight.push(syn.weight);
            syn_enabled.push(syn.enabled);
            syn_innovation.push(syn.innovation);
            conn_max = conn_max.max(syn.innovation + 1);
        }
        let mut topo = BrainTopology {
            kind,
            bias,
            innovation,
            custom_desc,
            syn_in,
            syn_out,
            syn_weight,
            syn_enabled,
            syn_innovation,
            plan_groups: Vec::new(),
            plan_edges: Vec::new(),
            in_degree: vec![0; n],
            out_degree: vec![0; n],
            node_max_innovation: node_max,
            connection_max_innovation: conn_max,
            herding_enabled: true,
            used_input_mask: 0,
            used_output_mask: 0,
            plan_dirty: false,
        };
        topo.recompute_degrees();
        topo.rebuild_csr();
        Ok(Self {
            runtime,
            topo: Arc::new(topo),
            cur_input_bank: 0,
        })
    }

    /// Number of nodes.
    #[inline]
    pub fn node_count(&self) -> usize {
        self.topo.kind.len()
    }

    /// Number of synapses (enabled or not).
    #[inline]
    pub fn synapse_count(&self) -> usize {
        self.topo.syn_in.len()
    }

    /// Number of hidden nodes.
    #[inline]
    pub fn hidden_count(&self) -> usize {
        self.topo.kind.len() - FIRST_HIDDEN
    }

    /// Upkeep counters for the body.
    #[inline]
    pub fn upkeep(&self) -> BrainUpkeep {
        BrainUpkeep {
            synapses: self.synapse_count() as u32,
            hidden: self.hidden_count() as u32,
        }
    }

    /// Next hidden-node innovation number (game `nodeMaxInov`).
    #[inline]
    pub fn node_max_innovation(&self) -> i64 {
        self.topo.node_max_innovation
    }

    /// Next connection innovation number (game `connectionMaxInov`).
    #[inline]
    pub fn connection_max_innovation(&self) -> i64 {
        self.topo.connection_max_innovation
    }

    /// Seeds the innovation counters from world/lineage state (io load).
    pub fn set_innovations(&mut self, node_max: i64, connection_max: i64) {
        let node_max = node_max.max(FIRST_HIDDEN as i64 + 1);
        let connection_max = connection_max.max(1);
        if self.topo.node_max_innovation != node_max
            || self.topo.connection_max_innovation != connection_max
        {
            let topo = Arc::make_mut(&mut self.topo);
            topo.node_max_innovation = node_max;
            topo.connection_max_innovation = connection_max;
        }
    }

    /// Enables/disables herding for CSR construction (game `herdingEnabled`).
    pub fn set_herding_enabled(&mut self, enabled: bool) {
        if self.topo.herding_enabled != enabled {
            let topo = Arc::make_mut(&mut self.topo);
            topo.herding_enabled = enabled;
            topo.plan_dirty = true;
        }
    }

    /// Whether herding synapses are included in execution.
    #[inline]
    pub fn herding_enabled(&self) -> bool {
        self.topo.herding_enabled
    }

    /// Whether the CSR execution plan needs rebuilding before the next
    /// [`crate::brain::Brain::step`] (set by topology or herding changes).
    ///
    /// [`crate::brain::Brain::step`] rebuilds lazily, but callers running brains on worker
    /// threads (e.g. the body's parallel brain pass) can check this first and
    /// call [`Brain::rebuild`] on the owning thread to keep the workers
    /// allocation-free.
    #[inline]
    pub fn plan_dirty(&self) -> bool {
        self.topo.plan_dirty
    }

    /// Rebuilds the CSR execution plan (and usage masks) after topology or
    /// herding changes.
    pub fn rebuild(&mut self) {
        let topo = Arc::make_mut(&mut self.topo);
        topo.recompute_degrees();
        topo.rebuild_csr();
        topo.plan_dirty = false;
    }

    fn ensure_plan(&mut self) {
        if self.topo.plan_dirty {
            self.rebuild();
        }
    }

    // -----------------------------------------------------------------------
    // Sensing-usage masks (game `ComputeActiveNeurons`/`StartUsedSystems`)
    // -----------------------------------------------------------------------

    /// Bitmask of inputs with at least one outgoing synapse (enabled or not) ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â
    /// the game's `Node.NOut > 0` test used to decide which senses to compute
    /// (`NEATBrain.cs:467-551`, spec ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§4.3).
    ///
    /// Valid after any public mutation (mutations rebuild the plan) and after
    /// load; call [`Brain::rebuild`] if you edit topology through internal
    /// helpers in tests.
    #[inline]
    pub fn used_input_mask(&self) -> u64 {
        self.topo.used_input_mask
    }

    /// Whether an input has at least one outgoing synapse (`Node.NOut > 0`).
    #[inline]
    pub fn uses_input(&self, input: Input) -> bool {
        self.topo.used_input_mask & input_bit(input) != 0
    }

    /// Bitmask of outputs with at least one incoming synapse (enabled or not).
    #[inline]
    pub fn used_output_mask(&self) -> u16 {
        self.topo.used_output_mask
    }

    /// Whether an output has at least one incoming synapse (`Node.NIn > 0`).
    #[inline]
    pub fn uses_output(&self, output: Output) -> bool {
        self.topo.used_output_mask & output_bit(output) != 0
    }

    /// `StartUsedSystems` bibite-vision rule: the bibite category is computed if
    /// any bibite input is wired **or** the Herding output is wired/biased while
    /// herding is enabled (`NEATBrain.cs:542`).
    pub fn needs_bibite_vision(&self) -> bool {
        let herding_used = self.topo.herding_enabled
            && (self.uses_output(Output::Herding) || self.topo.bias[HERDING_OUTPUT_NODE] != 0.0);
        herding_used || self.topo.used_input_mask & VISION_BIBITE_INPUT_MASK != 0
    }

    /// Plant-vision category is needed if any plant input is wired
    /// (`NEATBrain.cs:543`).
    #[inline]
    pub fn needs_plant_vision(&self) -> bool {
        self.topo.used_input_mask & VISION_PLANT_INPUT_MASK != 0
    }

    /// Meat-vision category is needed if any meat input is wired
    /// (`NEATBrain.cs:544`).
    #[inline]
    pub fn needs_meat_vision(&self) -> bool {
        self.topo.used_input_mask & VISION_MEAT_INPUT_MASK != 0
    }

    /// Pheromone sensing is needed if any pheromone input is wired
    /// (`StartPherosensing`, `NEATBrain.cs:535-538`).
    #[inline]
    pub fn needs_pheromone_sensing(&self) -> bool {
        self.topo.used_input_mask & PHEROMONE_INPUT_MASK != 0
    }

    // -----------------------------------------------------------------------
    // Parity accessors (docs/PARITY.md ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§6.3)
    // -----------------------------------------------------------------------

    /// Number of inputs (constant 33).
    #[inline]
    pub fn input_count(&self) -> usize {
        N_INPUTS
    }

    /// Number of outputs (constant 15).
    #[inline]
    pub fn output_count(&self) -> usize {
        N_OUTPUTS
    }

    /// Reads a node's runtime state (`Value`/`LastInput`/`LastOutput`).
    #[inline]
    pub fn node_state(&self, index: usize) -> Option<NodeRuntimeState> {
        if index >= self.topo.kind.len() {
            return None;
        }
        Some(NodeRuntimeState {
            value: self.runtime[self.val_idx(index)],
            last_input: self.runtime[self.last_in_idx(index)],
            last_output: self.runtime[self.last_out_idx(index)],
        })
    }

    /// Restores a node's runtime state (save loading / parity replay). Returns
    /// false if the index is out of range.
    #[inline]
    pub fn set_node_state(&mut self, index: usize, state: NodeRuntimeState) -> bool {
        if index >= self.topo.kind.len() {
            return false;
        }
        let vi = self.val_idx(index);
        let li = self.last_in_idx(index);
        let lo = self.last_out_idx(index);
        self.runtime[vi] = state.value;
        self.runtime[li] = state.last_input;
        self.runtime[lo] = state.last_output;
        true
    }

    /// Current `Node.Value` of a node, or `None` if out of range.
    #[inline]
    pub fn node_value(&self, index: usize) -> Option<f32> {
        if index >= self.topo.kind.len() {
            return None;
        }
        Some(self.runtime[self.val_idx(index)])
    }

    /// Copies all output node values in [`Output`] order (bulk read for the
    /// body organ pass; one array copy instead of N indexed calls).
    #[inline]
    pub fn output_values_copy(&self) -> [f32; N_OUTPUTS] {
        let mut values = [0.0f32; N_OUTPUTS];
        for (o, dst) in values.iter_mut().enumerate() {
            *dst = self.runtime[RUNTIME_NON_INPUT_BASE + o * 3];
        }
        values
    }

    /// Current value of an output node (parity `output_digest`).
    #[inline]
    pub fn output_value(&self, output: Output) -> f32 {
        self.runtime[RUNTIME_NON_INPUT_BASE + output.index() * 3]
    }

    /// Sets an output node's `Value` (parity replay/debug). Note this does not
    /// update `LastOutput`; use [`Brain::set_node_state`] for exact restoration.
    #[inline]
    pub fn set_output_value(&mut self, output: Output, value: f32) {
        self.runtime[RUNTIME_NON_INPUT_BASE + output.index() * 3] = value;
    }

    /// Current value of an input node (parity `sense_digest`).
    #[inline]
    pub fn input_value(&self, input: Input) -> f32 {
        self.runtime[self.cur_input_base() + input.index()]
    }

    /// Bias (`baseActivation`) of an output node.
    #[inline]
    pub fn output_bias(&self, output: Output) -> f32 {
        self.topo.bias[FIRST_OUTPUT + output.index()]
    }

    /// Sets an output node's bias (debug/editor).
    #[inline]
    pub fn set_output_bias(&mut self, output: Output, bias: f32) {
        let topo = Arc::make_mut(&mut self.topo);
        topo.bias[FIRST_OUTPUT + output.index()] = bias;
        topo.plan_dirty = true;
    }

    /// Adds an empty hidden node for the brain editor.
    ///
    /// The node is disconnected (like the game's `BibiteBrainEditor.AddNode`
    /// before the user draws connections), gets the next node innovation and a
    /// default bias (`Mult`/`Inhibitory` = 1, `SoftLatch` = 5, otherwise 0; game
    /// `NEATBrain.DefaultBaseActivationOfType`). Returns the new array index, or
    /// `None` for an input type or when the node cap is reached.
    pub fn add_hidden_node(&mut self, node_type: NodeType, label: Option<&str>) -> Option<usize> {
        if node_type == NodeType::Input || self.topo.kind.len() >= MAX_NODES {
            return None;
        }
        let topo = Arc::make_mut(&mut self.topo);
        let index = topo.kind.len();
        let bias = match node_type {
            NodeType::Mult | NodeType::Inhibitory => 1.0,
            NodeType::SoftLatch => 5.0,
            _ => 0.0,
        };
        let desc = label
            .map(str::to_owned)
            .unwrap_or_else(|| format!("Hidden{}", topo.kind.len() - FIRST_HIDDEN));
        topo.kind.push(node_type);
        topo.bias.push(bias);
        topo.innovation.push(topo.node_max_innovation);
        topo.node_max_innovation += 1;
        topo.custom_desc.push(Some(desc.into_boxed_str()));
        self.runtime.extend_from_slice(&[0.0, 0.0, 0.0]);
        topo.in_degree.push(0);
        topo.out_degree.push(0);
        topo.recompute_degrees();
        topo.rebuild_csr();
        topo.plan_dirty = false;
        Some(index)
    }

    /// Removes a hidden node and every synapse touching it, renumbering later
    /// nodes and synapse endpoints. Inputs/outputs cannot be removed. Returns
    /// false for a base/out-of-range index.
    pub fn remove_hidden_node(&mut self, index: usize) -> bool {
        if index < FIRST_HIDDEN || index >= self.topo.kind.len() {
            return false;
        }
        self.remove_node_compact(index);
        true
    }

    /// Adds an explicit editor connection.
    ///
    /// Validation mirrors the editor controls: endpoints must exist, a synapse
    /// may not target an input, outputs may not be sources, self-connections are
    /// rejected, and duplicate endpoint pairs are rejected. Returns the new
    /// synapse array index. Weight/enabled are editor values, not mutations.
    pub fn add_synapse_connection(
        &mut self,
        node_in: usize,
        node_out: usize,
        weight: f32,
        enabled: bool,
    ) -> Option<usize> {
        if node_in >= self.topo.kind.len()
            || node_out >= self.topo.kind.len()
            || node_out < FIRST_OUTPUT
            || node_in == node_out
            || (FIRST_OUTPUT..FIRST_HIDDEN).contains(&node_in)
            || self
                .topo
                .find_synapse(node_in as u32, node_out as u32)
                .is_some()
            || self.synapse_count() >= MAX_SYNAPSES
        {
            return None;
        }
        Some(Arc::make_mut(&mut self.topo).push_synapse(
            node_in as u32,
            node_out as u32,
            weight,
            enabled,
        ))
    }

    /// Removes one explicit editor connection without the game's mutation
    /// cascade. Returns false for an out-of-range index.
    pub fn remove_synapse_at(&mut self, index: usize) -> bool {
        if index >= self.synapse_count() {
            return false;
        }
        let topo = Arc::make_mut(&mut self.topo);
        topo.compact_synapses_where(|s, _, _| s == index);
        topo.recompute_degrees();
        topo.rebuild_csr();
        topo.plan_dirty = false;
        true
    }

    /// Sets one synapse weight for the editor. Returns false if out of range.
    pub fn set_synapse_weight(&mut self, index: usize, weight: f32) -> bool {
        if index >= self.topo.syn_weight.len() {
            return false;
        }
        let topo = Arc::make_mut(&mut self.topo);
        topo.syn_weight[index] = weight;
        topo.plan_dirty = true;
        true
    }

    /// Sets one synapse enabled flag for the editor and refreshes the execution
    /// plan on the next step.
    pub fn set_synapse_enabled(&mut self, index: usize, enabled: bool) -> bool {
        if index >= self.topo.syn_enabled.len() {
            return false;
        }
        let topo = Arc::make_mut(&mut self.topo);
        topo.syn_enabled[index] = enabled;
        topo.plan_dirty = true;
        true
    }

    /// Sets any node bias for the editor (base outputs included; use
    /// [`Brain::set_output_bias`] for the typed output accessor).
    pub fn set_node_bias_at(&mut self, index: usize, bias: f32) -> bool {
        if index >= self.topo.bias.len() {
            return false;
        }
        let topo = Arc::make_mut(&mut self.topo);
        topo.bias[index] = bias;
        topo.plan_dirty = true;
        true
    }

    /// Sets a hidden node's activation type. Inputs/outputs keep their fixed
    /// types, mirroring the node editor. Returns false for a base/out-of-range
    /// index or [`NodeType::Input`].
    pub fn set_hidden_node_type(&mut self, index: usize, node_type: NodeType) -> bool {
        if index < FIRST_HIDDEN || index >= self.topo.kind.len() || node_type == NodeType::Input {
            return false;
        }
        let topo = Arc::make_mut(&mut self.topo);
        topo.kind[index] = node_type;
        topo.plan_dirty = true;
        true
    }

    /// Sets a hidden node's display description. Returns false for a
    /// base/out-of-range index.
    pub fn set_hidden_node_label(&mut self, index: usize, label: &str) -> bool {
        if index < FIRST_HIDDEN || index >= self.topo.kind.len() {
            return false;
        }
        let topo = Arc::make_mut(&mut self.topo);
        topo.custom_desc[index - FIRST_HIDDEN] = Some(label.to_owned().into_boxed_str());
        true
    }

    /// Node type at an index.
    #[inline]
    pub fn node_type(&self, index: usize) -> Option<NodeType> {
        self.topo.kind.get(index).copied()
    }

    /// Innovation number of a node.
    #[inline]
    pub fn node_innovation(&self, index: usize) -> Option<i64> {
        self.topo.innovation.get(index).copied()
    }

    /// Read-only brain digest input: `(node_count, synapse_count,
    /// enabled_synapse_count, hidden_count)`.
    #[inline]
    pub fn digest_counts(&self) -> (usize, usize, usize, usize) {
        (
            self.node_count(),
            self.synapse_count(),
            self.topo
                .syn_enabled
                .iter()
                .filter(|enabled| **enabled)
                .count(),
            self.hidden_count(),
        )
    }

    /// Exports nodes as plain records (`.bb8` runtime shape).
    pub fn to_node_records(&self) -> Vec<NodeRecord> {
        (0..self.node_count())
            .map(|i| NodeRecord {
                node_type: self.topo.kind[i],
                index: i as u32,
                innovation: self.topo.innovation[i],
                desc: self.node_desc(i).map(str::to_string),
                base_activation: self.topo.bias[i],
                value: self.runtime[self.val_idx(i)],
                last_input: self.runtime[self.last_in_idx(i)],
                last_output: self.runtime[self.last_out_idx(i)],
            })
            .collect()
    }

    /// Exports synapses as plain records.
    pub fn to_synapse_records(&self) -> Vec<SynapseRecord> {
        (0..self.synapse_count())
            .map(|i| SynapseRecord {
                innovation: self.topo.syn_innovation[i],
                node_in: self.topo.syn_in[i],
                node_out: self.topo.syn_out[i],
                weight: self.topo.syn_weight[i],
                enabled: self.topo.syn_enabled[i],
            })
            .collect()
    }

    /// Complete read-only graph snapshot for brain panels.
    ///
    /// This is a copy: the viewer can hold it while the simulation continues.
    #[must_use]
    pub fn graph_view(&self) -> BrainGraphView {
        let outputs = self.output_values_copy();
        let nodes = (0..self.node_count())
            .map(|i| BrainNodeView {
                index: i,
                node_type: self.topo.kind[i],
                innovation: self.topo.innovation[i],
                label: self.node_desc(i).unwrap_or("").to_string(),
                base_activation: self.topo.bias[i],
                value: self.runtime[self.val_idx(i)],
                last_input: self.runtime[self.last_in_idx(i)],
                last_output: self.runtime[self.last_out_idx(i)],
            })
            .collect();
        let synapses = (0..self.synapse_count())
            .map(|i| BrainSynapseView {
                index: i,
                innovation: self.topo.syn_innovation[i],
                node_in: self.topo.syn_in[i] as usize,
                node_out: self.topo.syn_out[i] as usize,
                weight: self.topo.syn_weight[i],
                enabled: self.topo.syn_enabled[i],
            })
            .collect();
        BrainGraphView {
            nodes,
            synapses,
            outputs,
        }
    }

    /// Node description as serialized by the game: input/output enum names for
    /// base nodes, stored custom description for hidden nodes.
    pub fn node_desc(&self, index: usize) -> Option<&str> {
        if index < N_INPUTS {
            Some(Input::from_index(index)?.name())
        } else if index < FIRST_HIDDEN {
            Some(Output::from_index(index - FIRST_OUTPUT)?.name())
        } else {
            self.topo
                .custom_desc
                .get(index - FIRST_HIDDEN)
                .and_then(|desc| desc.as_deref())
        }
    }

    /// Runs one brain tick and writes the 15 output values directly into `out_values`.
    /// `period` is `brain_tps / sim_tps` seconds.
    pub fn step_into(
        &mut self,
        inputs: &BrainInputs,
        period: f32,
        out_values: &mut [f32; N_OUTPUTS],
    ) {
        self.ensure_plan();
        // `UpdateSenses`: fixed input layout (`[0..N_INPUTS]` = current, `[N_INPUTS..2*N_INPUTS]` = previous)
        // so `PlanEdge::src_off` is a constant direct index into `runtime` with zero per-edge branching.
        self.cur_input_bank = 0;
        self.runtime.copy_within(0..N_INPUTS, N_INPUTS);
        self.runtime[0..N_INPUTS].copy_from_slice(inputs.values());

        #[cfg(test)]
        self.assert_plan_is_current();
        let topo = &*self.topo;
        let runtime = &mut self.runtime;
        for group in &topo.plan_groups {
            let kind = group.kind;
            let edges = &topo.plan_edges[group.begin as usize..group.end as usize];
            let acc = if kind == NodeType::Mult {
                let mut prod = 1.0_f32;
                for edge in edges {
                    prod *= edge.weight * runtime[edge.src_off as usize];
                }
                prod
            } else {
                let mut sum = 0.0_f32;
                for edge in edges {
                    sum += edge.weight * runtime[edge.src_off as usize];
                }
                sum
            };
            let off = group.dst_off as usize;
            let (out, last_in) = activation(
                kind,
                group.bias,
                acc,
                runtime[off + 1],
                runtime[off + 2],
                period,
            );
            runtime[off] = out;
            runtime[off + 1] = out;
            runtime[off + 2] = last_in;
        }

        for (o, dst) in out_values.iter_mut().enumerate() {
            *dst = runtime[RUNTIME_NON_INPUT_BASE + o * 3];
        }
    }

    /// Runs one brain tick. `period` is `brain_tps / sim_tps` seconds.
    pub fn step(&mut self, inputs: &BrainInputs, period: f32) -> BrainOutputs {
        let mut values = [0.0_f32; N_OUTPUTS];
        self.step_into(inputs, period, &mut values);
        BrainOutputs { values }
    }

    /// Branchless auto-vectorizable pure-`f32` activation across `K` lanes (`--fast-math` only).
    #[inline]
    fn activation_fast_k<const K: usize>(
        kind: NodeType,
        bias: f32,
        raw_input: [f32; K],
        prev_out: [f32; K],
        prev_in: [f32; K],
        period: f32,
    ) -> ([f32; K], [f32; K]) {
        let mut xs = [0.0_f32; K];
        if kind.uses_bias_differently() {
            if kind == NodeType::Mult {
                for l in 0..K {
                    xs[l] = raw_input[l] * bias;
                }
            } else {
                xs = raw_input;
            }
        } else {
            for l in 0..K {
                xs[l] = raw_input[l] + bias;
            }
        }
        let mut outs = [0.0_f32; K];
        match kind {
            NodeType::Input | NodeType::Linear | NodeType::Mult => {
                outs = xs;
            }
            NodeType::TanH => {
                for l in 0..K {
                    let x = xs[l];
                    let x2 = x * x;
                    let a = x * (135_135.0 + x2 * (17_325.0 + x2 * (378.0 + x2)));
                    let b = 135_135.0 + x2 * (62_370.0 + x2 * (3_150.0 + x2 * 28.0));
                    let t = a / b;
                    outs[l] = if x >= 4.97 {
                        1.0
                    } else if x <= -4.97 {
                        -1.0
                    } else {
                        t
                    };
                }
            }
            NodeType::Sigmoid => {
                for l in 0..K {
                    let x = 0.5 * xs[l];
                    let x2 = x * x;
                    let a = x * (135_135.0 + x2 * (17_325.0 + x2 * (378.0 + x2)));
                    let b = 135_135.0 + x2 * (62_370.0 + x2 * (3_150.0 + x2 * 28.0));
                    let t = if x >= 4.97 {
                        1.0
                    } else if x <= -4.97 {
                        -1.0
                    } else {
                        a / b
                    };
                    outs[l] = 0.5 + 0.5 * t;
                }
            }
            NodeType::Gaussian => {
                for l in 0..K {
                    let x = xs[l];
                    outs[l] = 1.0 / (1.0 + x * x);
                }
            }
            NodeType::ReLu => {
                for l in 0..K {
                    let x = xs[l];
                    outs[l] = if x > 0.0 { x } else { 0.0 };
                }
            }
            NodeType::Abs => {
                for l in 0..K {
                    outs[l] = xs[l].abs();
                }
            }
            NodeType::Latch => {
                for l in 0..K {
                    let x = xs[l];
                    outs[l] = if x >= 1.0 {
                        1.0
                    } else if x <= 0.0 {
                        0.0
                    } else {
                        prev_out[l]
                    };
                }
            }
            NodeType::Differential => {
                let inv_period = 1.0 / period;
                for l in 0..K {
                    outs[l] = (xs[l] - prev_in[l]) * inv_period;
                }
            }
            NodeType::Integrator => {
                for l in 0..K {
                    outs[l] = prev_out[l] + xs[l] * period;
                }
            }
            NodeType::Inhibitory => {
                let decay = (-bias * period).exp();
                for l in 0..K {
                    outs[l] = (xs[l] - prev_in[l]) + prev_out[l] * decay;
                }
            }
            NodeType::Sine => {
                for l in 0..K {
                    outs[l] = xs[l].sin();
                }
            }
            NodeType::SoftLatch => {
                for l in 0..K {
                    outs[l] = soft_latch(bias, xs[l], prev_out[l], prev_in[l]);
                }
            }
        }
        for out in &mut outs {
            *out = clamp(*out, -OUTPUT_CLAMP, OUTPUT_CLAMP);
        }
        (outs, xs)
    }

    /// Evaluates `K` brains that share the exact same [`BrainTopology`] simultaneously.
    ///
    /// - Loads `plan_groups` and `plan_edges` once across all `K` lanes (8× plan-load amortization).
    /// - In default mode (`!fast_math_enabled()`): **100% bit-identical** to `K` calls to [`Brain::step_into`].
    /// - In `--fast-math` mode: evaluates [`Brain::activation_fast_k`] with branchless auto-vectorizable SIMD.
    fn step_same_topo_k<const K: usize>(
        topo: &BrainTopology,
        runtimes: [&mut [f32]; K],
        inputs: [&BrainInputs; K],
        period: f32,
        out_values: [&mut [f32; N_OUTPUTS]; K],
    ) {
        let fast = crate::math::fast_math_enabled();
        for lane in 0..K {
            runtimes[lane].copy_within(0..N_INPUTS, N_INPUTS);
            runtimes[lane][0..N_INPUTS].copy_from_slice(inputs[lane].values());
        }
        for group in &topo.plan_groups {
            let kind = group.kind;
            let edges = &topo.plan_edges[group.begin as usize..group.end as usize];
            let mut acc = if kind == NodeType::Mult {
                [1.0_f32; K]
            } else {
                [0.0_f32; K]
            };
            if kind == NodeType::Mult {
                for edge in edges {
                    let src = edge.src_off as usize;
                    let w = edge.weight;
                    for lane in 0..K {
                        acc[lane] *= w * runtimes[lane][src];
                    }
                }
            } else {
                for edge in edges {
                    let src = edge.src_off as usize;
                    let w = edge.weight;
                    for lane in 0..K {
                        acc[lane] += w * runtimes[lane][src];
                    }
                }
            }
            let off = group.dst_off as usize;
            let bias = group.bias;
            if fast {
                let mut prev_out = [0.0_f32; K];
                let mut prev_in = [0.0_f32; K];
                for lane in 0..K {
                    prev_out[lane] = runtimes[lane][off + 1];
                    prev_in[lane] = runtimes[lane][off + 2];
                }
                let (outs, last_ins) =
                    Self::activation_fast_k::<K>(kind, bias, acc, prev_out, prev_in, period);
                for lane in 0..K {
                    runtimes[lane][off] = outs[lane];
                    runtimes[lane][off + 1] = outs[lane];
                    runtimes[lane][off + 2] = last_ins[lane];
                }
            } else {
                for lane in 0..K {
                    let (out, last_in) = activation(
                        kind,
                        bias,
                        acc[lane],
                        runtimes[lane][off + 1],
                        runtimes[lane][off + 2],
                        period,
                    );
                    runtimes[lane][off] = out;
                    runtimes[lane][off + 1] = out;
                    runtimes[lane][off + 2] = last_in;
                }
            }
        }
        for lane in 0..K {
            for (o, dst) in out_values[lane].iter_mut().enumerate() {
                *dst = runtimes[lane][RUNTIME_NON_INPUT_BASE + o * 3];
            }
        }
    }

    /// Steps a batch of independent brains writing outputs directly into `&mut [f32; N_OUTPUTS]`,
    /// grouping brains that share `Arc::ptr_eq(&topo)` into 8-wide and 4-wide SIMD batches.
    pub(crate) fn step_batch_into(
        brains: &mut [&mut Brain],
        inputs: &[BrainInputs],
        period: f32,
        outputs: &mut [&mut [f32; N_OUTPUTS]],
    ) {
        let count = brains.len();
        debug_assert_eq!(count, inputs.len());
        debug_assert_eq!(count, outputs.len());
        if count < 4 {
            for i in 0..count {
                brains[i].step_into(&inputs[i], period, outputs[i]);
            }
            return;
        }
        for b in brains.iter_mut() {
            b.ensure_plan();
            b.cur_input_bank = 0;
            #[cfg(test)]
            b.assert_plan_is_current();
        }
        // Group indices by `Arc<BrainTopology>` pointer (up to 8 per batch) with small stack storage
        // for common sweep/chunk sizes and automatic fallback for larger slices.
        let mut visited_stack = [false; 64];
        let mut visited_heap: Vec<bool>;
        let visited: &mut [bool] = if count <= 64 {
            &mut visited_stack[..count]
        } else {
            visited_heap = vec![false; count];
            &mut visited_heap
        };
        let mut i = 0;
        while i < count {
            if visited[i] {
                i += 1;
                continue;
            }
            visited[i] = true;
            let ptr = Arc::as_ptr(&brains[i].topo);
            let mut lanes = [0usize; 8];
            lanes[0] = i;
            let mut n_lanes = 1usize;
            let mut j = i + 1;
            while j < count && n_lanes < 8 {
                if !visited[j] && std::ptr::eq(Arc::as_ptr(&brains[j].topo), ptr) {
                    visited[j] = true;
                    lanes[n_lanes] = j;
                    n_lanes += 1;
                }
                j += 1;
            }
            if n_lanes == 8 {
                let topo = Arc::clone(&brains[lanes[0]].topo);
                let picked_brains = take_8_mut(brains, lanes);
                let runtimes: [&mut [f32]; 8] = picked_brains.map(|b| b.runtime.as_mut_slice());
                let ins: [&BrainInputs; 8] = lanes.map(|idx| &inputs[idx]);
                let picked_outs = take_8_mut(outputs, lanes);
                let outs: [&mut [f32; N_OUTPUTS]; 8] = picked_outs.map(|o| &mut **o);
                Self::step_same_topo_k::<8>(&topo, runtimes, ins, period, outs);
            } else if n_lanes >= 4 {
                let lanes4 = [lanes[0], lanes[1], lanes[2], lanes[3]];
                let topo = Arc::clone(&brains[lanes4[0]].topo);
                let picked_brains = take_4_mut(brains, lanes4);
                let runtimes: [&mut [f32]; 4] = picked_brains.map(|b| b.runtime.as_mut_slice());
                let ins: [&BrainInputs; 4] = lanes4.map(|idx| &inputs[idx]);
                let picked_outs = take_4_mut(outputs, lanes4);
                let outs: [&mut [f32; N_OUTPUTS]; 4] = picked_outs.map(|o| &mut **o);
                Self::step_same_topo_k::<4>(&topo, runtimes, ins, period, outs);
                for &idx in &lanes[4..n_lanes] {
                    brains[idx].step_into(&inputs[idx], period, outputs[idx]);
                }
            } else {
                for &idx in &lanes[..n_lanes] {
                    brains[idx].step_into(&inputs[idx], period, outputs[idx]);
                }
            }
            i += 1;
        }
    }

    /// Steps a batch of **independent** brains with pre-assembled inputs, in
    /// caller order (brain-side half of the parallel brain-tick design).
    ///
    /// Intended body-side integration (see the task-42 hand-off and
    /// `docs/INTERFACES.md` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§4):
    ///
    /// 1. phase 5a (`World::step_sensing`) has already written every record's
    ///    world senses; the body then assembles each due record's
    ///    [`BrainInputs`] into one dense buffer, in dense slot order (assembly
    ///    reads only that record + immutable snapshots, so it is order-independent);
    /// 2. the body splits its record slice into disjoint `&mut` chunks with
    ///    `split_at_mut`, collects `&mut Brain` references per chunk, and calls
    ///    this helper from its worker pool;
    /// 3. output buffers are written in caller order and the body applies them
    ///    to organs in the same dense order as the serial loop.
    ///
    /// The result is bit-identical to calling [`crate::brain::Brain::step`] serially: each
    /// brain is fully independent (no shared state; `step` draws no RNG; all
    /// maths is per-brain f32), the pre-assembled inputs are identical, and
    /// every cross-brain effect (energy, position, collisions, births) is
    /// applied after the join in dense slot order.
    ///
    /// # Panics
    ///
    /// Panics if `brains`, `inputs` and `outputs` do not have equal lengths.
    pub fn step_batch(
        brains: &mut [&mut Brain],
        inputs: &[BrainInputs],
        period: f32,
        outputs: &mut [BrainOutputs],
    ) {
        assert_eq!(
            brains.len(),
            inputs.len(),
            "step_batch: brains/inputs length mismatch"
        );
        assert_eq!(
            brains.len(),
            outputs.len(),
            "step_batch: brains/outputs length mismatch"
        );
        if brains.len() < 4 {
            for (index, brain) in brains.iter_mut().enumerate() {
                brain.step_into(&inputs[index], period, &mut outputs[index].values);
            }
            return;
        }
        let mut out_refs: Vec<&mut [f32; N_OUTPUTS]> =
            outputs.iter_mut().map(|o| &mut o.values).collect();
        Self::step_batch_into(brains, inputs, period, &mut out_refs);
    }

    /// Executes every non-input node once with `input = 0` (game
    /// `FinalizeEditing`, `NEATBrain.cs:453-460`).
    fn initialize_states(&mut self, period: f32) {
        let topo = &*self.topo;
        for i in FIRST_OUTPUT..topo.kind.len() {
            let (out, last_in) = activation(topo.kind[i], topo.bias[i], 0.0, 0.0, 0.0, period);
            let off = RUNTIME_NON_INPUT_BASE + (i - N_INPUTS) * 3;
            self.runtime[off] = out;
            self.runtime[off + 1] = out;
            self.runtime[off + 2] = last_in;
        }
    }

    /// The state a brain has when the game has just built it for a new bibite or egg (`NEATBrain.CopyBrain(..)` then `FinalizeEditing()`): `CopyNode` copies only a node's
    /// structure (type, innovation, bias, ...), never its `Value`, `LastInput` or `LastOutput`, so the new node array starts at zero, and `FinalizeEditing` then runs every
    /// non-input node once with input 0 (`Value = f(0 + bias)`).
    ///
    /// A node with no enabled incoming synapse is never run again, so it rests at this value for ever: a child that kept its parent's live node values (a clone of the
    /// running brain) held the parent's last output in such a node for its whole life, for example a constant pheromone or herding output with the synapse disabled
    /// and no bias. Call this on every brain copied from a parent, an egg or a template; not on a brain loaded from a save (a save keeps its node values).
    pub fn reset_runtime_state(&mut self, period: f32) {
        let input_len = RUNTIME_NON_INPUT_BASE.min(self.runtime.len());
        self.runtime[..input_len].fill(0.0);
        self.cur_input_bank = 0;
        self.initialize_states(period);
    }

    /// Re-runs the game's `FinalizeEditing`/`ResumeBrain` state initialisation
    /// on a loaded brain, without touching input node state.
    ///
    /// Runtime saves normally preserve every node's `Value`/`LastInput`/
    /// `LastOutput`. If a load applies a structural `BrainUpdater` migration
    /// (old save version), the migrated node array no longer has meaningful
    /// runtime values for displaced output/hidden nodes; the game re-executes
    /// all non-input nodes once with zero input. This method is that step.
    /// `period` is `brain_tps / sim_tps` (for migrated Default saves, 2/30).
    pub fn initialize_runtime_states(&mut self, period: f32) {
        self.initialize_states(period);
    }

    /// Removes hidden nodes with no incoming or no outgoing synapse, like the
    /// game's `ComputeActiveNeurons` repair path (`NEATBrain.cs:488-495`).
    ///
    /// Also performs the first half of that method: every `SoftLatch` node's
    /// bias is clamped to `[0.1, 100]` (`NEATBrain.cs:475-478`,
    /// `Mathf.Clamp`, which leaves NaN untouched).
    pub fn repair_floating_hidden(&mut self) {
        self.clamp_soft_latch_biases();
        self.repair_floating_hidden_impl();
    }

    /// `ComputeActiveNeurons` SoftLatch bias repair (`NEATBrain.cs:475-478`).
    fn clamp_soft_latch_biases(&mut self) {
        let needs_clamp = self
            .topo
            .kind
            .iter()
            .zip(self.topo.bias.iter())
            .any(|(&kind, &bias)| {
                kind == NodeType::SoftLatch && bias.clamp(0.1, 100.0).to_bits() != bias.to_bits()
            });
        if !needs_clamp {
            return;
        }
        let topo = Arc::make_mut(&mut self.topo);
        for (kind, bias) in topo.kind.iter().zip(topo.bias.iter_mut()) {
            if *kind == NodeType::SoftLatch {
                // Unity `Mathf.Clamp`: NaN passes through (as `f32::clamp` does).
                *bias = (*bias).clamp(0.1, 100.0);
            }
        }
        if !topo.plan_dirty {
            topo.compile_plan();
        }
    }

    /// [`Brain::repair_floating_hidden`] returning whether anything was removed
    /// (lets the mutation hot path skip a full rebuild when topology is intact).
    fn repair_floating_hidden_impl(&mut self) -> bool {
        let mut removed = false;
        loop {
            let floating = (FIRST_HIDDEN..self.topo.kind.len())
                .find(|i| self.topo.in_degree[*i] < 1 || self.topo.out_degree[*i] < 1);
            let Some(index) = floating else { break };
            self.remove_node_compact(index);
            removed = true;
        }
        removed
    }

    /// Removes one hidden node and every synapse touching it, renumbering.
    fn remove_node_compact(&mut self, index: usize) {
        debug_assert!(index >= FIRST_HIDDEN);
        let topo = Arc::make_mut(&mut self.topo);
        topo.kind.remove(index);
        topo.bias.remove(index);
        topo.innovation.remove(index);
        topo.custom_desc.remove(index - FIRST_HIDDEN);
        let base = RUNTIME_NON_INPUT_BASE + (index - N_INPUTS) * 3;
        self.runtime.drain(base..base + 3);
        topo.in_degree.remove(index);
        topo.out_degree.remove(index);
        mutation_counters::add_node_removed(1);

        topo.compact_synapses_where(|_, a, b| a as usize == index || b as usize == index);
        for s in 0..topo.syn_in.len() {
            if topo.syn_in[s] as usize > index {
                topo.syn_in[s] -= 1;
            }
            if topo.syn_out[s] as usize > index {
                topo.syn_out[s] -= 1;
            }
        }
        topo.recompute_degrees();
        topo.rebuild_csr();
        topo.plan_dirty = false;
    }

    /// Tests: the compiled plan a step runs is the one the masters give (it was kept current by every edit).
    #[cfg(test)]
    fn assert_plan_is_current(&self) {
        if self.topo.plan_dirty {
            return;
        }
        let (groups, edges) = self.topo.compiled_plan();
        let same = groups.len() == self.topo.plan_groups.len()
            && edges.len() == self.topo.plan_edges.len()
            && groups.iter().zip(&self.topo.plan_groups).all(|(a, b)| {
                a.dst_off == b.dst_off
                    && a.begin == b.begin
                    && a.end == b.end
                    && a.kind == b.kind
                    && a.bias.to_bits() == b.bias.to_bits()
            })
            && edges
                .iter()
                .zip(&self.topo.plan_edges)
                .all(|(a, b)| a.src_off == b.src_off && a.weight.to_bits() == b.weight.to_bits());
        assert!(
            same,
            "the compiled plan of a brain is stale: an edit of a bias, a kind or a weight did not mark it"
        );
    }

    /// Validates a draft brain for the editor.
    ///
    /// Base input/output archetypes are fixed, endpoints must be non-self,
    /// unique, and oriented input/hidden → hidden/output; hidden nodes may be
    /// left floating while editing. Returns advisory [`BrainEditorValidation`]
    /// rather than an error so the viewer can show inline warnings.
    #[must_use]
    pub fn validate_editor(&self) -> BrainEditorValidation {
        let topo = &*self.topo;
        let mut errors = Vec::new();
        if topo.kind.len() < FIRST_HIDDEN {
            errors.push(format!(
                "brain has {} nodes; at least {FIRST_HIDDEN} base nodes are required",
                topo.kind.len()
            ));
        }
        for (index, &kind) in topo.kind.iter().enumerate().take(N_INPUTS) {
            if kind != NodeType::Input {
                errors.push(format!("input node {index} must have type Input"));
            }
        }
        for (index, &kind) in topo
            .kind
            .iter()
            .enumerate()
            .take(FIRST_HIDDEN)
            .skip(FIRST_OUTPUT)
        {
            if kind == NodeType::Input {
                errors.push(format!("output node {index} cannot have type Input"));
            }
        }
        for (index, &kind) in topo.kind.iter().enumerate().skip(FIRST_HIDDEN) {
            if kind == NodeType::Input {
                errors.push(format!("hidden node {index} cannot have type Input"));
            }
        }

        let mut in_degree = vec![0_u32; topo.kind.len()];
        let mut out_degree = vec![0_u32; topo.kind.len()];
        for s in 0..self.synapse_count() {
            let node_in = topo.syn_in[s] as usize;
            let node_out = topo.syn_out[s] as usize;
            if node_in >= topo.kind.len() || node_out >= topo.kind.len() {
                errors.push(format!("synapse {s} endpoints are out of range"));
                continue;
            }
            if node_in == node_out {
                errors.push(format!("synapse {s} connects node {node_in} to itself"));
            }
            if node_out < FIRST_OUTPUT {
                errors.push(format!("synapse {s} targets input node {node_out}"));
            }
            if (FIRST_OUTPUT..FIRST_HIDDEN).contains(&node_in) {
                errors.push(format!("synapse {s} starts at output node {node_in}"));
            }
            for earlier in 0..s {
                if topo.syn_in[earlier] == topo.syn_in[s]
                    && topo.syn_out[earlier] == topo.syn_out[s]
                {
                    errors.push(format!(
                        "synapse {s} duplicates endpoints of synapse {earlier}"
                    ));
                    break;
                }
            }
            if node_in != node_out {
                in_degree[node_out] += 1;
                out_degree[node_in] += 1;
            }
        }
        let floating_hidden = (FIRST_HIDDEN..topo.kind.len())
            .filter(|index| in_degree[*index] == 0 || out_degree[*index] == 0)
            .collect();
        BrainEditorValidation {
            errors,
            floating_hidden,
        }
    }

    /// Convenience bool for [`Brain::validate_editor`].
    #[must_use]
    pub fn editor_is_valid(&self) -> bool {
        self.validate_editor().is_valid()
    }

    /// Sanity-checks structural invariants (io boundary and tests).
    pub fn validate(&self) -> Result<()> {
        let topo = &*self.topo;
        if topo.kind.len() < FIRST_HIDDEN {
            return Err(Error::invalid_data("brain has fewer than 48 nodes"));
        }
        if topo.kind.len() != 48 + self.hidden_count() {
            return Err(Error::invalid_data("node count/hidden count mismatch"));
        }
        for s in 0..self.synapse_count() {
            if topo.syn_in[s] as usize >= topo.kind.len()
                || topo.syn_out[s] as usize >= topo.kind.len()
            {
                return Err(Error::invalid_data(format!(
                    "synapse {s} endpoints out of range"
                )));
            }
        }
        for i in FIRST_HIDDEN..topo.kind.len() {
            if topo.in_degree[i] < 1 || topo.out_degree[i] < 1 {
                return Err(Error::invalid_data(format!("hidden node {i} is floating")));
            }
        }
        if let Some(last) = topo.plan_groups.last()
            && last.end as usize != topo.plan_edges.len()
        {
            return Err(Error::internal(
                "compiled plan groups do not cover plan edges",
            ));
        }
        Ok(())
    }

    /// Mutates the brain in place with the game's two-level mutation algorithm
    /// (`NEATBrain.cs:643-961`).
    ///
    /// Count is `Poisson(BrainAverageMutation + backgroundMutationChance +
    /// factor.probabilityIncrease)`; each event is a synapse mutation with
    /// probability `synapseMutationChance`, otherwise a neuron mutation.
    /// Deterministic given `rng`.
    pub fn mutate<S>(&mut self, rng: &mut Rng, s: &S, genome: &Genome, factor: &MutationFactor)
    where
        S: BrainSettings + GenomeSettings,
    {
        let herding_enabled = !s.disable_herding();
        let herding_changed = self.topo.herding_enabled != herding_enabled;
        if s.prevent_mutations() {
            // A settings animator may have flipped `disableHerding`; keep the
            // lazy plan contract (`step` rebuilds) instead of leaving it stale.
            if herding_changed {
                let topo = Arc::make_mut(&mut self.topo);
                topo.herding_enabled = herding_enabled;
                topo.plan_dirty = true;
            }
            return;
        }
        let lambda = genome.gene(genome::Gene::BrainAverageMutation)
            + s.background_mutation_chance()
            + factor.probability_increase;
        let sigma = genome.gene(genome::Gene::BrainMutationSigma)
            + s.background_mutation_variance()
            + factor.intensity_increase;
        let count = genome::poisson(rng, f64::from(lambda.max(0.0)));
        // Fast path (~82% of births): zero mutations, unchanged herding, clean plan, no floating hidden nodes ->
        // keep sharing the parent's `Arc<BrainTopology>` with zero allocations!
        if count == 0
            && !herding_changed
            && !self.topo.plan_dirty
            && !(FIRST_HIDDEN..self.topo.kind.len())
                .any(|i| self.topo.in_degree[i] < 1 || self.topo.out_degree[i] < 1)
        {
            return;
        }
        if herding_changed {
            Arc::make_mut(&mut self.topo).herding_enabled = herding_enabled;
        }
        let relative_share = s.relative_mutation_share();
        let nodes_before = self.node_count();
        let synapses_before = self.synapse_count();
        let mut split_disabled: Vec<i64> = Vec::new();
        for _ in 0..count {
            mutation_counters::add_brain_event(1);
            if rng.f32() < s.synapse_mutation_chance() {
                self.mutate_synapses(rng, s, sigma, relative_share, &mut split_disabled);
            } else {
                self.mutate_neurons(rng, s, sigma, relative_share, &mut split_disabled);
            }
        }
        // The repair scan only looks at hidden-node degrees (cheap), while the
        // full rebuild re-derives degrees/masks and reallocates the CSR. Most
        // mutations (weight/bias/type) leave topology untouched, so skip the
        // rebuild entirely in that case.
        let repaired = self.repair_floating_hidden_impl();
        let topology_changed = repaired
            || self.node_count() != nodes_before
            || self.synapse_count() != synapses_before;
        if topology_changed {
            self.rebuild();
        } else if herding_changed || self.topo.plan_dirty {
            let topo = Arc::make_mut(&mut self.topo);
            topo.rebuild_csr();
            topo.plan_dirty = false;
        } else if count > 0 {
            // A weight, a bias or a kind may have changed: the plan copies them, the CSR plan does not care.
            Arc::make_mut(&mut self.topo).compile_plan();
        }
    }

    fn mutate_synapses<S>(
        &mut self,
        rng: &mut Rng,
        s: &S,
        sigma: f32,
        relative_share: f32,
        split_disabled: &mut Vec<i64>,
    ) where
        S: BrainSettings,
    {
        let mut u = rng.f32();
        if u < s.synapse_add_chance() {
            self.add_synapse(rng);
            return;
        }
        u -= s.synapse_add_chance();
        if u < s.synapse_change_chance() {
            self.change_synapse_strength(rng, sigma, relative_share);
            return;
        }
        u -= s.synapse_change_chance();
        if u < s.synapse_flip_chance() {
            self.flip_synapse(rng);
            return;
        }
        u -= s.synapse_flip_chance();
        if u < s.synapse_toggle_chance() {
            self.toggle_synapse(rng, split_disabled);
            return;
        }
        u -= s.synapse_toggle_chance();
        if u < s.synapse_remove_chance() {
            self.remove_disabled_synapse(rng, split_disabled);
        }
    }

    fn mutate_neurons<S>(
        &mut self,
        rng: &mut Rng,
        s: &S,
        sigma: f32,
        relative_share: f32,
        split_disabled: &mut Vec<i64>,
    ) where
        S: BrainSettings,
    {
        let mut u = rng.f32();
        if u < s.neuron_default_chance() {
            self.change_default_act(rng, sigma, relative_share);
            return;
        }
        u -= s.neuron_default_chance();
        if u < s.neuron_change_chance() {
            self.change_neuron_type(rng, split_disabled);
            return;
        }
        u -= s.neuron_change_chance();
        if u < s.neuron_add_chance() {
            self.add_neuron(rng, split_disabled);
            return;
        }
        // Decompiled quirk (`NEATBrain.cs:835-843`, spec ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§8.6 / Q9): the removal
        // chance is subtracted before the test; the final `else` is dead code.
        u -= s.neuron_remove_chance();
        if u < s.neuron_remove_chance() {
            self.remove_neuron(rng);
        }
    }

    /// Adds a random synapse (`NEATBrain.AddSynapse`, `:680-719`).
    ///
    /// Vanilla 0.6.3.1 had an off-by-one bug (`Random.Range(0, NInputs - 1)`)
    /// that excluded input 32 (`Phero3Heading`); SPEC-028 fixes this so all
    /// `[0, N_INPUTS)` inputs are selectable. With herding disabled the
    /// destination is re-rolled until it is not the `Herding` output.
    fn add_synapse(&mut self, rng: &mut Rng) {
        if self.synapse_count() >= MAX_SYNAPSES || self.topo.kind.len() >= MAX_NODES {
            return;
        }
        let n_hidden = self.hidden_count();
        let roll = rng.usize_below(N_INPUTS + n_hidden);
        let node_in = if roll < N_INPUTS {
            rng.usize_below(N_INPUTS) as u32
        } else {
            (FIRST_HIDDEN + rng.usize_below(n_hidden)) as u32
        };
        let mut node_out = (FIRST_OUTPUT + rng.usize_below(N_OUTPUTS + n_hidden)) as u32;
        if !self.topo.herding_enabled {
            let mut guard = 0;
            while node_out as usize == HERDING_OUTPUT_NODE && guard < 64 {
                node_out = (FIRST_OUTPUT + rng.usize_below(N_OUTPUTS + n_hidden)) as u32;
                guard += 1;
            }
            if node_out as usize == HERDING_OUTPUT_NODE {
                return;
            }
        }
        let strength = rng.normal_with(0.0, 0.5);
        let topo = Arc::make_mut(&mut self.topo);
        if let Some(existing) = topo.find_synapse(node_in, node_out) {
            topo.syn_weight[existing] += strength;
            return;
        }
        topo.push_synapse(node_in, node_out, strength, true);
    }

    /// `NEATBrain.ChangeSynapseStrength` (`:721-732`).
    fn change_synapse_strength(&mut self, rng: &mut Rng, sigma: f32, relative_share: f32) {
        if self.synapse_count() == 0 {
            self.add_synapse(rng);
            if self.synapse_count() == 0 {
                return;
            }
        }
        let index = rng.usize_below(self.synapse_count());
        let topo = Arc::make_mut(&mut self.topo);
        let delta = genome::next_mutation_value(
            rng,
            topo.syn_weight[index],
            sigma,
            1.0,
            false,
            relative_share,
        );
        topo.syn_weight[index] += delta;
    }

    /// `NEATBrain.FlipSynapse` (`:734-745`).
    fn flip_synapse(&mut self, rng: &mut Rng) {
        if self.synapse_count() == 0 {
            self.add_synapse(rng);
            if self.synapse_count() == 0 {
                return;
            }
        }
        let index = rng.usize_below(self.synapse_count());
        Arc::make_mut(&mut self.topo).syn_weight[index] *= -1.0;
    }

    /// `NEATBrain.ToggleSynapseEnabled` (`:747-767`).
    fn toggle_synapse(&mut self, rng: &mut Rng, split_disabled: &mut Vec<i64>) {
        if self.synapse_count() == 0 {
            self.add_synapse(rng);
            if self.synapse_count() == 0 {
                return;
            }
        }
        let index = rng.usize_below(self.synapse_count());
        let topo = Arc::make_mut(&mut self.topo);
        topo.syn_enabled[index] = !topo.syn_enabled[index];
        // A toggled synapse follows the list's add/remove rule (cs:758-763).
        let innovation = topo.syn_innovation[index];
        split_disabled.retain(|split| *split != innovation);
        mutation_counters::add_synapse_toggled(1);
        // Enabling state changes the CSR plan (masks count all synapses either
        // way, matching the game's Node.NIn/NOut).
        topo.plan_dirty = true;
    }

    /// `NEATBrain.RemoveDisabledSynapse` (`:769-780`): remove a random disabled
    /// synapse, or toggle a random synapse when none are disabled.
    fn remove_disabled_synapse(&mut self, rng: &mut Rng, split_disabled: &mut Vec<i64>) {
        let is_candidate = |topo: &BrainTopology, index: usize| {
            !topo.syn_enabled[index] && !split_disabled.contains(&topo.syn_innovation[index])
        };
        let disabled_count = (0..self.synapse_count())
            .filter(|index| is_candidate(&self.topo, *index))
            .count();
        if disabled_count == 0 {
            self.toggle_synapse(rng, split_disabled);
            return;
        }
        // Same RNG draw as the game's `disabledSynapses` list pick, without
        // materialising the list.
        let pick = rng.usize_below(disabled_count);
        let victim = (0..self.synapse_count())
            .filter(|index| is_candidate(&self.topo, *index))
            .nth(pick)
            .expect("pick is below the disabled count");
        self.remove_synapse(victim, split_disabled);
    }

    /// `NEATBrain.ChangeDefaultAct` (`:916-935`): mutate a bias of a random
    /// non-input node (outputs included); Integrator targets are re-rolled.
    fn change_default_act(&mut self, rng: &mut Rng, sigma: f32, relative_share: f32) {
        let n_hidden = self.hidden_count();
        let mut target = FIRST_OUTPUT + rng.usize_below(N_OUTPUTS + n_hidden);
        let mut guard = 0;
        while self.topo.kind[target] == NodeType::Integrator && guard < 1024 {
            target = FIRST_OUTPUT + rng.usize_below(N_OUTPUTS + n_hidden);
            guard += 1;
        }
        if self.topo.kind[target] == NodeType::Integrator {
            return;
        }
        let topo = Arc::make_mut(&mut self.topo);
        let kind = topo.kind[target];
        let delta = genome::next_mutation_value(
            rng,
            topo.bias[target],
            sigma,
            1.0,
            kind == NodeType::Inhibitory,
            relative_share,
        );
        let mut value = topo.bias[target] + delta;
        match kind {
            NodeType::Inhibitory => value = clamp(value, 0.0001, 10.0),
            NodeType::SoftLatch => value = clamp(value, 0.1, 100.0),
            _ => {}
        }
        topo.bias[target] = value;
    }

    /// `NEATBrain.ChangeNeuronType` (`:937-961`): retype a random hidden node.
    fn change_neuron_type(&mut self, rng: &mut Rng, split_disabled: &mut Vec<i64>) {
        if self.hidden_count() == 0 {
            self.add_neuron(rng, split_disabled);
            return;
        }
        let index = FIRST_HIDDEN + rng.usize_below(self.hidden_count());
        let kind = NodeType::from_u8((1 + rng.usize_below(NodeType::COUNT - 1)) as u8)
            .expect("node type in 1..=13");
        let topo = Arc::make_mut(&mut self.topo);
        topo.kind[index] = kind;
        match kind {
            NodeType::Inhibitory | NodeType::Mult => {
                topo.bias[index] = clamp(topo.bias[index].abs(), 0.1, 1.0);
            }
            NodeType::Integrator => topo.bias[index] = 0.0,
            NodeType::SoftLatch => {
                topo.bias[index] = clamp(topo.bias[index], 0.1, 100.0);
            }
            _ => {}
        }
    }

    /// `NEATBrain.AddNeuron` (`:877-914`): split a random synapse, insert a new
    /// hidden node of a random type, disable the split and add two synapses.
    fn add_neuron(&mut self, rng: &mut Rng, split_disabled: &mut Vec<i64>) {
        if self.synapse_count() == 0 {
            self.add_synapse(rng);
            if self.synapse_count() == 0 {
                return;
            }
        }
        if self.topo.kind.len() >= MAX_NODES || self.synapse_count() + 2 > MAX_SYNAPSES {
            return;
        }
        let split = rng.usize_below(self.synapse_count());
        // RNG order matches the game: type roll, bias roll, split-side roll.
        let kind = NodeType::from_u8((1 + rng.usize_below(NodeType::COUNT - 1)) as u8)
            .expect("node type in 1..=13");
        let default_bias = match kind {
            NodeType::Inhibitory => 10.0_f32.powf(rng.f32_range(-2.0, 1.0)),
            NodeType::Mult => 1.0,
            NodeType::SoftLatch => 10.0_f32.powf(rng.f32_range(-1.0, 1.0)),
            _ => 0.0,
        };
        let topo = Arc::make_mut(&mut self.topo);
        let node_index = topo.kind.len();
        let inov = topo.node_max_innovation;
        topo.node_max_innovation += 1;
        mutation_counters::add_node_added(1);
        let desc = format!("Hidden{}", topo.kind.len() - FIRST_HIDDEN);
        topo.kind.push(kind);
        topo.bias.push(default_bias);
        topo.innovation.push(inov);
        topo.custom_desc.push(Some(desc.into_boxed_str()));
        self.runtime.extend_from_slice(&[0.0, 0.0, 0.0]);
        topo.in_degree.push(0);
        topo.out_degree.push(0);

        let split_in = topo.syn_in[split];
        let split_out = topo.syn_out[split];
        let split_weight = topo.syn_weight[split];
        topo.syn_enabled[split] = false;
        split_disabled.push(topo.syn_innovation[split]);

        let flag = rng.f32() >= 0.5;
        let (in_weight, out_weight) = if flag {
            (split_weight, 1.0)
        } else {
            (1.0, split_weight)
        };
        topo.push_synapse(split_in, node_index as u32, in_weight, true);
        topo.push_synapse(node_index as u32, split_out, out_weight, true);
    }

    /// `NEATBrain.RemoveNeuron` (`:846-875`) + `FinishRemovalProcess`
    /// (`:963-1004`).
    fn remove_neuron(&mut self, rng: &mut Rng) {
        if self.hidden_count() == 0 {
            return;
        }
        let target = FIRST_HIDDEN + rng.usize_below(self.hidden_count());
        self.remove_node_compact(target);
    }

    /// `NEATBrain.RemoveSynapse` (`:782-813`) + `FinishRemovalProcess`.
    ///
    /// Reproduces the game's cascade: a hidden endpoint left without incoming or
    /// outgoing synapses is removed too (with the `> NInputs+NOutputs` strict
    /// comparison quirk that exempts node index 48).
    fn remove_synapse(&mut self, victim: usize, split_disabled: &mut Vec<i64>) {
        if self.synapse_count() == 0 || victim >= self.synapse_count() {
            return;
        }
        // `FinishRemovalProcess` rebuilds `disabledSynapses` from every
        // disabled synapse, split ones included (cs:996-1003).
        split_disabled.clear();
        let topo = Arc::make_mut(&mut self.topo);
        let node_in = topo.syn_in[victim] as usize;
        let node_out = topo.syn_out[victim] as usize;
        let self_loop = node_in == node_out;
        // Floating endpoints under the game's `> FIRST_HIDDEN` quirk, computed
        // from the maintained degree counters minus the victim's contribution
        // (the game scans the remaining connections; the result is identical).
        let mut floating = [0_usize; 2];
        let mut n_floating = 0_usize;
        for endpoint in [node_in, node_out] {
            if endpoint > FIRST_HIDDEN {
                let contributes_out = !self_loop && node_in == endpoint;
                let contributes_in = !self_loop && node_out == endpoint;
                let deg_out =
                    topo.out_degree[endpoint].saturating_sub(if contributes_out { 1 } else { 0 });
                let deg_in =
                    topo.in_degree[endpoint].saturating_sub(if contributes_in { 1 } else { 0 });
                if (deg_in < 1 || deg_out < 1) && !floating[..n_floating].contains(&endpoint) {
                    floating[n_floating] = endpoint;
                    n_floating += 1;
                }
            }
        }
        topo.compact_synapses_where(|s, a, b| {
            if s == victim {
                return true;
            }
            let (a, b) = (a as usize, b as usize);
            floating[..n_floating].contains(&a) || floating[..n_floating].contains(&b)
        });
        topo.recompute_degrees();
        topo.rebuild_csr();
        topo.plan_dirty = false;
        self.repair_floating_hidden_impl();
    }

    /// Genetic distance between two brains, as used for speciation
    /// (`docs/spec/01-brain-genetics.md` ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Â¦Ãƒâ€šÃ‚Â¡ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â§9.1).
    ///
    /// `self` plays the role of the species template and `other` the individual,
    /// so the metric is asymmetric when weights differ (the weight-distance
    /// denominator uses the template's weight). Arrays must be sorted by
    /// innovation number (the game's serialization invariant).
    pub fn distance<S>(&self, other: &Brain, _settings: &S) -> f32 {
        let a = &*self.topo;
        let b = &*other.topo;
        debug_assert!(a.syn_innovation.windows(2).all(|w| w[0] <= w[1]));
        debug_assert!(b.syn_innovation.windows(2).all(|w| w[0] <= w[1]));
        if Arc::ptr_eq(&self.topo, &other.topo) {
            return 0.0;
        }

        let n_max = self.synapse_count().max(other.synapse_count());
        let mut common = 0_u32;
        let mut disjoint = 0_u32;
        let mut toggled = 0_f32;
        let mut connection_distance = 0_f32;
        let (mut i, mut j) = (0_usize, 0_usize);
        while i < self.synapse_count() && j < other.synapse_count() {
            if a.syn_innovation[i] == b.syn_innovation[j] {
                common += 1;
                let delta = a.syn_weight[i] - b.syn_weight[j];
                if delta != 0.0 {
                    connection_distance += (delta / (a.syn_weight[i].abs() + 1.0)).abs();
                }
                if a.syn_enabled[i] != b.syn_enabled[j] {
                    toggled += 1.0;
                }
                i += 1;
                j += 1;
            } else if a.syn_innovation[i] > b.syn_innovation[j] {
                disjoint += 1;
                j += 1;
            } else {
                disjoint += 1;
                i += 1;
            }
        }
        disjoint += (self.synapse_count() - i) as u32 + (other.synapse_count() - j) as u32;

        let mut biased_common = 0_u32;
        let mut activation_distance = 0_f32;
        let (mut i, mut j) = (0_usize, 0_usize);
        while i < a.kind.len() && j < b.kind.len() {
            if a.innovation[i] == b.innovation[j] {
                if a.bias[i].abs() > 0.0 || b.bias[j].abs() > 0.0 {
                    biased_common += 1;
                    let delta = a.bias[i] - b.bias[j];
                    if delta != 0.0 {
                        activation_distance += delta.abs();
                    }
                }
                i += 1;
                j += 1;
            } else if a.innovation[i] > b.innovation[j] {
                j += 1;
            } else {
                i += 1;
            }
        }

        disjoint as f32 / n_max.max(1) as f32
            + toggled / common.max(1) as f32
            + connection_distance / (common.max(1) as f32).sqrt()
            + activation_distance / biased_common.max(1) as f32
    }

    /// Read-only graph difference used by brain/species comparison panels
    /// (`Species.BrainDifferencesToIndividual`). `self` is the template and
    /// `other` the individual; the returned indices refer to the template's
    /// node/synapse arrays and are safe for UI highlighting.
    pub fn differences(&self, other: &Brain) -> BrainDiff {
        let a = &*self.topo;
        let b = &*other.topo;
        let n_max = self.synapse_count().max(other.synapse_count());
        let mut common = 0_u32;
        let mut disjoint = 0_u32;
        let mut toggled_count = 0_f32;
        let mut connection_deltas = Vec::new();
        let mut disjoint_template = Vec::new();
        let mut disjoint_individual = Vec::new();
        let mut toggled = Vec::new();
        let (mut i, mut j) = (0_usize, 0_usize);
        while i < self.synapse_count() && j < other.synapse_count() {
            if a.syn_innovation[i] == b.syn_innovation[j] {
                common += 1;
                let delta = a.syn_weight[i] - b.syn_weight[j];
                let distance = (delta / (a.syn_weight[i].abs() + 1.0)).abs();
                if delta != 0.0 {
                    connection_deltas.push(BrainConnectionDelta {
                        template_index: i,
                        innovation: a.syn_innovation[i],
                        delta,
                        distance,
                    });
                }
                if a.syn_enabled[i] != b.syn_enabled[j] {
                    toggled_count += 1.0;
                    toggled.push(a.syn_innovation[i]);
                }
                i += 1;
                j += 1;
            } else if a.syn_innovation[i] > b.syn_innovation[j] {
                disjoint += 1;
                if !disjoint_individual.contains(&b.syn_innovation[j]) {
                    disjoint_individual.push(b.syn_innovation[j]);
                }
                j += 1;
            } else {
                disjoint += 1;
                if !disjoint_template.contains(&a.syn_innovation[i]) {
                    disjoint_template.push(a.syn_innovation[i]);
                }
                i += 1;
            }
        }
        for innovation in &a.syn_innovation[i..] {
            disjoint += 1;
            if !disjoint_template.contains(innovation) {
                disjoint_template.push(*innovation);
            }
        }
        for innovation in &b.syn_innovation[j..] {
            disjoint += 1;
            if !disjoint_individual.contains(innovation) {
                disjoint_individual.push(*innovation);
            }
        }

        let mut biased_common = 0_u32;
        let mut activation_deltas = Vec::new();
        let (mut i, mut j) = (0_usize, 0_usize);
        while i < a.kind.len() && j < b.kind.len() {
            if a.innovation[i] == b.innovation[j] {
                if a.bias[i].abs() > 0.0 || b.bias[j].abs() > 0.0 {
                    biased_common += 1;
                    let delta = a.bias[i] - b.bias[j];
                    if delta != 0.0 {
                        activation_deltas.push(BrainActivationDelta {
                            template_index: i,
                            innovation: a.innovation[i],
                            delta,
                            distance: 0.0,
                        });
                    }
                }
                i += 1;
                j += 1;
            } else if a.innovation[i] > b.innovation[j] {
                j += 1;
            } else {
                i += 1;
            }
        }
        for delta in &mut activation_deltas {
            delta.distance = delta.delta.abs() / biased_common.max(1) as f32;
        }
        let inv_sqrt_common = 1.0 / (common.max(1) as f32).sqrt();
        for delta in &mut connection_deltas {
            delta.distance *= inv_sqrt_common;
        }

        BrainDiff {
            common_connections: common,
            disjoint_connections: disjoint,
            toggled_connections: toggled_count,
            max_connections: n_max,
            connection_deltas,
            activation_deltas,
            disjoint_template,
            disjoint_individual,
            toggled,
        }
    }
}

/// One changed common synapse in a [`Brain::differences`] result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrainConnectionDelta {
    /// Index in the template's synapse array (UI highlight target).
    pub template_index: usize,
    /// Synapse innovation number.
    pub innovation: i64,
    /// `template - individual` weight.
    pub delta: f32,
    /// Distance contribution for the total metric.
    pub distance: f32,
}

/// One changed common node bias in a [`Brain::differences`] result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrainActivationDelta {
    /// Index in the template's node array (UI highlight target).
    pub template_index: usize,
    /// Node innovation number.
    pub innovation: i64,
    /// `template - individual` bias.
    pub delta: f32,
    /// Distance contribution for the total metric.
    pub distance: f32,
}

/// Read-only brain comparison (`Species.BrainDifferencesToIndividual`).
///
/// UI panels can highlight the listed innovations/indices without mutating
/// either brain. `total_distance()` reproduces [`Brain::distance`] semantics.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrainDiff {
    /// Synapses present in both brains.
    pub common_connections: u32,
    /// Synapses present in only one brain (including tail entries).
    pub disjoint_connections: u32,
    /// Common synapses whose enabled flag differs.
    pub toggled_connections: f32,
    /// `max(template.synapse_count, individual.synapse_count)`.
    pub max_connections: usize,
    /// Changed common synapse weights.
    pub connection_deltas: Vec<BrainConnectionDelta>,
    /// Changed common node biases.
    pub activation_deltas: Vec<BrainActivationDelta>,
    /// Template-only synapse innovations.
    pub disjoint_template: Vec<i64>,
    /// Individual-only synapse innovations.
    pub disjoint_individual: Vec<i64>,
    /// Toggled synapse innovations.
    pub toggled: Vec<i64>,
}

impl BrainDiff {
    /// Distance portion of the speciation metric for this diff.
    #[must_use]
    pub fn total_distance(&self) -> f32 {
        let connection_distance: f32 = self.connection_deltas.iter().map(|d| d.distance).sum();
        let activation_distance: f32 = self.activation_deltas.iter().map(|d| d.distance).sum();
        self.disjoint_connections as f32 / self.max_connections.max(1) as f32
            + self.toggled_connections / self.common_connections.max(1) as f32
            + connection_distance
            + activation_distance
    }
}

/// Brain-mutation instrumentation for the evolution benchmark (task-48).
///
/// Always compiled (a few relaxed atomics on the birth path).
pub mod mutation_counters {
    use std::sync::atomic::{AtomicU64, Ordering};

    static BRAIN_EVENTS: AtomicU64 = AtomicU64::new(0);
    static SYNAPSES_ADDED: AtomicU64 = AtomicU64::new(0);
    static SYNAPSES_REMOVED: AtomicU64 = AtomicU64::new(0);
    static SYNAPSES_TOGGLED: AtomicU64 = AtomicU64::new(0);
    static NODES_ADDED: AtomicU64 = AtomicU64::new(0);
    static NODES_REMOVED: AtomicU64 = AtomicU64::new(0);

    /// Adds `count` brain mutation events (one Poisson event each).
    pub fn add_brain_event(count: u64) {
        BRAIN_EVENTS.fetch_add(count, Ordering::Relaxed);
    }
    /// Adds `count` structurally added synapses.
    pub fn add_synapse_added(count: u64) {
        SYNAPSES_ADDED.fetch_add(count, Ordering::Relaxed);
    }
    /// Adds `count` structurally removed synapses.
    pub fn add_synapse_removed(count: u64) {
        SYNAPSES_REMOVED.fetch_add(count, Ordering::Relaxed);
    }
    /// Adds `count` synapse enable/disable toggles.
    pub fn add_synapse_toggled(count: u64) {
        SYNAPSES_TOGGLED.fetch_add(count, Ordering::Relaxed);
    }
    /// Adds `count` structurally added hidden nodes.
    pub fn add_node_added(count: u64) {
        NODES_ADDED.fetch_add(count, Ordering::Relaxed);
    }
    /// Adds `count` structurally removed hidden nodes.
    pub fn add_node_removed(count: u64) {
        NODES_REMOVED.fetch_add(count, Ordering::Relaxed);
    }

    /// `(events, synapses_added, synapses_removed, synapses_toggled, nodes_added, nodes_removed)`.
    pub fn snapshot() -> (u64, u64, u64, u64, u64, u64) {
        (
            BRAIN_EVENTS.load(Ordering::Relaxed),
            SYNAPSES_ADDED.load(Ordering::Relaxed),
            SYNAPSES_REMOVED.load(Ordering::Relaxed),
            SYNAPSES_TOGGLED.load(Ordering::Relaxed),
            NODES_ADDED.load(Ordering::Relaxed),
            NODES_REMOVED.load(Ordering::Relaxed),
        )
    }

    /// Resets all instrumentation counters.
    pub fn reset() {
        for counter in [
            &BRAIN_EVENTS,
            &SYNAPSES_ADDED,
            &SYNAPSES_REMOVED,
            &SYNAPSES_TOGGLED,
            &NODES_ADDED,
            &NODES_REMOVED,
        ] {
            counter.store(0, Ordering::Relaxed);
        }
    }
}

// ---------------------------------------------------------------------------
// Brain runtime checkpoint (task-108): per-entity state that the game save
// does not persist in a way the world can restore bit-identically.
// ---------------------------------------------------------------------------

const BRAIN_CHECKPOINT_MAGIC: [u8; 8] = *b"BRCHK001";
const BRAIN_CHECKPOINT_VERSION: u16 = 1;
const BRAIN_CHECKPOINT_HEADER: usize = 8 + 2 + 2 + 4;

/// Per-entity brain state that is not restored from the game save: node runtime
/// values, innovation counters, the effective herding flag and the lazy-plan
/// dirty bit.
///
/// Topology (node/synapse arrays) comes from the save; `topology_hash` guards
/// against applying a checkpoint to a different brain. The CSR plan itself is
/// derived and is rebuilt on restore. Brain cadence counters and the world RNG
/// are not part of a brain: the body store owns cadence and the world owns RNG.
#[derive(Clone, Debug, PartialEq)]
pub struct BrainCheckpoint {
    /// Number of nodes in the brain this checkpoint belongs to.
    pub node_count: u32,
    /// Number of synapses in the brain this checkpoint belongs to.
    pub synapse_count: u32,
    /// FNV-1a fingerprint of the immutable topology (node types/innovations/
    /// biases + synapse endpoints/weights/enabled/innovations).
    pub topology_hash: u64,
    /// `Node.Value`, indexed by node position.
    pub value: Vec<f32>,
    /// `Node.LastOutput`, indexed by node position.
    pub last_output: Vec<f32>,
    /// `Node.LastInput`, indexed by node position.
    pub last_input: Vec<f32>,
    /// Next hidden-node innovation (`nodeMaxInov`).
    pub node_max_innovation: i64,
    /// Next connection innovation (`connectionMaxInov`).
    pub connection_max_innovation: i64,
    /// `herdingEnabled` used to build the CSR plan.
    pub herding_enabled: bool,
    /// Lazy-plan dirty flag at capture time.
    pub plan_dirty: bool,
}

impl Brain {
    /// Captures the runtime checkpoint state for this brain (task-108).
    pub fn capture_checkpoint(&self) -> BrainCheckpoint {
        let topo = &*self.topo;
        let n = topo.kind.len();
        let mut value = Vec::with_capacity(n);
        let mut last_output = Vec::with_capacity(n);
        let mut last_input = Vec::with_capacity(n);
        for i in 0..n {
            value.push(self.runtime[self.val_idx(i)]);
            last_output.push(self.runtime[self.last_out_idx(i)]);
            last_input.push(self.runtime[self.last_in_idx(i)]);
        }
        BrainCheckpoint {
            node_count: n as u32,
            synapse_count: topo.syn_in.len() as u32,
            topology_hash: self.topology_hash(),
            value,
            last_output,
            last_input,
            node_max_innovation: topo.node_max_innovation,
            connection_max_innovation: topo.connection_max_innovation,
            herding_enabled: topo.herding_enabled,
            plan_dirty: topo.plan_dirty,
        }
    }

    /// Restores a [`BrainCheckpoint`] captured from the same brain topology.
    ///
    /// Validates counts, value lengths and the topology fingerprint before
    /// mutating, then rebuilds the derived CSR plan. Returns `Err` on a mismatch
    /// (wrong brain, corrupt checkpoint); the brain is untouched in that case.
    pub fn restore_checkpoint(&mut self, checkpoint: BrainCheckpoint) -> crate::error::Result<()> {
        if checkpoint.node_count as usize != self.topo.kind.len() {
            return Err(Error::invalid_data(format!(
                "brain checkpoint has {} nodes, brain has {}",
                checkpoint.node_count,
                self.topo.kind.len()
            )));
        }
        if checkpoint.synapse_count as usize != self.topo.syn_in.len() {
            return Err(Error::invalid_data(format!(
                "brain checkpoint has {} synapses, brain has {}",
                checkpoint.synapse_count,
                self.topo.syn_in.len()
            )));
        }
        if checkpoint.topology_hash != self.topology_hash() {
            return Err(Error::invalid_data(
                "brain checkpoint topology does not match this brain",
            ));
        }
        let n = self.topo.kind.len();
        if checkpoint.value.len() != n
            || checkpoint.last_output.len() != n
            || checkpoint.last_input.len() != n
        {
            return Err(Error::invalid_data(
                "brain checkpoint runtime-vector length mismatch",
            ));
        }
        self.runtime.resize(n * 3, 0.0);
        self.cur_input_bank = 0;
        for i in 0..N_INPUTS.min(n) {
            self.runtime[i] = checkpoint.value[i];
            self.runtime[N_INPUTS + i] = checkpoint.last_output[i];
            self.runtime[N_INPUTS * 2 + i] = checkpoint.last_input[i];
        }
        for i in N_INPUTS..n {
            let off = RUNTIME_NON_INPUT_BASE + (i - N_INPUTS) * 3;
            self.runtime[off] = checkpoint.value[i];
            self.runtime[off + 1] = checkpoint.last_output[i];
            self.runtime[off + 2] = checkpoint.last_input[i];
        }
        let topo = Arc::make_mut(&mut self.topo);
        topo.node_max_innovation = checkpoint.node_max_innovation;
        topo.connection_max_innovation = checkpoint.connection_max_innovation;
        topo.herding_enabled = checkpoint.herding_enabled;
        // Cached degrees/usage masks are derived from the (restored) topology;
        // recompute them before building the CSR so sensing/plan decisions are
        // identical to the captured brain.
        topo.recompute_degrees();
        topo.rebuild_csr();
        topo.plan_dirty = checkpoint.plan_dirty;
        Ok(())
    }

    fn topology_hash(&self) -> u64 {
        let topo = &*self.topo;
        let mut hash = 0xcbf2_9ce4_8422_2325_u64;
        let mut mix = |value: u64| {
            hash ^= value;
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        };
        mix(topo.kind.len() as u64);
        mix(topo.syn_in.len() as u64);
        for i in 0..topo.kind.len() {
            mix(topo.kind[i] as u64);
            mix(topo.innovation[i] as u64);
            mix(u64::from(topo.bias[i].to_bits()));
        }
        for s in 0..topo.syn_in.len() {
            mix(topo.syn_innovation[s] as u64);
            mix(u64::from(topo.syn_in[s]));
            mix(u64::from(topo.syn_out[s]));
            mix(u64::from(topo.syn_weight[s].to_bits()));
            mix(u64::from(topo.syn_enabled[s]));
        }
        hash
    }
}

impl BrainCheckpoint {
    /// Encodes the checkpoint as deterministic little-endian bytes.
    pub fn encode(&self) -> Vec<u8> {
        let mut payload = Vec::new();
        put_u32(&mut payload, self.node_count);
        put_u32(&mut payload, self.synapse_count);
        put_u64(&mut payload, self.topology_hash);
        payload.push(u8::from(self.plan_dirty));
        payload.push(u8::from(self.herding_enabled));
        put_i64(&mut payload, self.node_max_innovation);
        put_i64(&mut payload, self.connection_max_innovation);
        for &value in &self.value {
            put_u32(&mut payload, value.to_bits());
        }
        for &value in &self.last_output {
            put_u32(&mut payload, value.to_bits());
        }
        for &value in &self.last_input {
            put_u32(&mut payload, value.to_bits());
        }
        let checksum = fnv1a(&payload);
        let mut out = Vec::with_capacity(BRAIN_CHECKPOINT_HEADER + payload.len() + 8);
        out.extend_from_slice(&BRAIN_CHECKPOINT_MAGIC);
        out.extend_from_slice(&BRAIN_CHECKPOINT_VERSION.to_le_bytes());
        out.extend_from_slice(&0_u16.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        out.extend_from_slice(&payload);
        out.extend_from_slice(&checksum.to_le_bytes());
        out
    }

    /// Decodes bytes produced by [`BrainCheckpoint::encode`].
    pub fn decode(bytes: &[u8]) -> crate::error::Result<Self> {
        let mut r = BrainCheckpointReader::new(bytes);
        if r.take(8)? != BRAIN_CHECKPOINT_MAGIC {
            return Err(Error::invalid_data("brain checkpoint magic mismatch"));
        }
        let version = r.u16()?;
        if version != BRAIN_CHECKPOINT_VERSION {
            return Err(Error::invalid_data(format!(
                "unsupported brain checkpoint version {version}"
            )));
        }
        let flags = r.u16()?;
        if flags != 0 {
            return Err(Error::invalid_data(
                "brain checkpoint has unsupported flags",
            ));
        }
        let payload_len = r.u32()? as usize;
        let payload = r.take(payload_len)?;
        let checksum = r.u64()?;
        if checksum != fnv1a(payload) {
            return Err(Error::invalid_data("brain checkpoint checksum mismatch"));
        }
        let mut p = BrainCheckpointReader::new(payload);
        let node_count = p.u32()?;
        let synapse_count = p.u32()?;
        if node_count as usize > MAX_NODES {
            return Err(Error::invalid_data(format!(
                "brain checkpoint node count {node_count} exceeds {MAX_NODES}"
            )));
        }
        if synapse_count as usize > MAX_SYNAPSES {
            return Err(Error::invalid_data(format!(
                "brain checkpoint synapse count {synapse_count} exceeds {MAX_SYNAPSES}"
            )));
        }
        let topology_hash = p.u64()?;
        let plan_dirty = match p.u8()? {
            0 => false,
            1 => true,
            _ => return Err(Error::invalid_data("invalid brain checkpoint plan flag")),
        };
        let herding_enabled = match p.u8()? {
            0 => false,
            1 => true,
            _ => return Err(Error::invalid_data("invalid brain checkpoint herding flag")),
        };
        let node_max_innovation = p.i64()?;
        let connection_max_innovation = p.i64()?;
        let n = node_count as usize;
        let mut value = Vec::with_capacity(n);
        for _ in 0..n {
            value.push(f32::from_bits(p.u32()?));
        }
        let mut last_output = Vec::with_capacity(n);
        for _ in 0..n {
            last_output.push(f32::from_bits(p.u32()?));
        }
        let mut last_input = Vec::with_capacity(n);
        for _ in 0..n {
            last_input.push(f32::from_bits(p.u32()?));
        }
        if !p.finished() {
            return Err(Error::invalid_data("brain checkpoint has trailing payload"));
        }
        if !r.finished() {
            return Err(Error::invalid_data("brain checkpoint has trailing bytes"));
        }
        Ok(Self {
            node_count,
            synapse_count,
            topology_hash,
            value,
            last_output,
            last_input,
            node_max_innovation,
            connection_max_innovation,
            herding_enabled,
            plan_dirty,
        })
    }
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn put_u64(out: &mut Vec<u8>, value: u64) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn put_i64(out: &mut Vec<u8>, value: i64) {
    out.extend_from_slice(&value.to_le_bytes());
}
fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

struct BrainCheckpointReader<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> BrainCheckpointReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }
    fn take(&mut self, len: usize) -> crate::error::Result<&'a [u8]> {
        let end = self
            .position
            .checked_add(len)
            .ok_or_else(|| Error::invalid_data("brain checkpoint length overflow"))?;
        if end > self.data.len() {
            return Err(Error::invalid_data("brain checkpoint is truncated"));
        }
        let result = &self.data[self.position..end];
        self.position = end;
        Ok(result)
    }
    fn u8(&mut self) -> crate::error::Result<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> crate::error::Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> crate::error::Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn u64(&mut self) -> crate::error::Result<u64> {
        let b = self.take(8)?;
        let mut bytes = [0_u8; 8];
        bytes.copy_from_slice(b);
        Ok(u64::from_le_bytes(bytes))
    }
    fn i64(&mut self) -> crate::error::Result<i64> {
        Ok(i64::from_le_bytes(self.take(8)?.try_into().map_err(
            |_| Error::invalid_data("brain checkpoint is truncated"),
        )?))
    }
    fn finished(&self) -> bool {
        self.position == self.data.len()
    }
}

#[cfg(test)]
mod tests;
