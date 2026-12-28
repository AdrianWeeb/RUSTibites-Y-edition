#![allow(clippy::module_inception)]

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::genome::{DefaultGenomeSettings, Genome, GenomeSettings, MutationFactor};

    /// Combined settings shim for tests: the eventual `SimSettings` will
    /// implement both traits; until then the two default shims are glued here.
    struct TestSettings {
        brain: DefaultBrainSettings,
        genome: DefaultGenomeSettings,
    }

    impl TestSettings {
        fn new() -> Self {
            Self {
                brain: DefaultBrainSettings::game_defaults(),
                genome: DefaultGenomeSettings::game_defaults(),
            }
        }
    }

    impl BrainSettings for TestSettings {
        fn synapse_mutation_chance(&self) -> f32 {
            self.brain.synapse_mutation_chance()
        }
        fn synapse_add_chance(&self) -> f32 {
            self.brain.synapse_add_chance()
        }
        fn synapse_change_chance(&self) -> f32 {
            self.brain.synapse_change_chance()
        }
        fn synapse_flip_chance(&self) -> f32 {
            self.brain.synapse_flip_chance()
        }
        fn synapse_toggle_chance(&self) -> f32 {
            self.brain.synapse_toggle_chance()
        }
        fn synapse_remove_chance(&self) -> f32 {
            self.brain.synapse_remove_chance()
        }
        fn neuron_default_chance(&self) -> f32 {
            self.brain.neuron_default_chance()
        }
        fn neuron_change_chance(&self) -> f32 {
            self.brain.neuron_change_chance()
        }
        fn neuron_add_chance(&self) -> f32 {
            self.brain.neuron_add_chance()
        }
        fn neuron_remove_chance(&self) -> f32 {
            self.brain.neuron_remove_chance()
        }
        fn disable_herding(&self) -> bool {
            self.brain.disable_herding()
        }
    }

    impl GenomeSettings for TestSettings {
        fn background_mutation_chance(&self) -> f32 {
            self.genome.background_mutation_chance()
        }
        fn background_mutation_variance(&self) -> f32 {
            self.genome.background_mutation_variance()
        }
        fn relative_mutation_share(&self) -> f32 {
            self.genome.relative_mutation_share()
        }
        fn prevent_mutations(&self) -> bool {
            self.genome.prevent_mutations()
        }
        fn energy_usage_efficiency(&self) -> f32 {
            self.genome.energy_usage_efficiency()
        }
        fn base_body_growth_cost(&self) -> f32 {
            self.genome.base_body_growth_cost()
        }
        fn view_angle_added_cost(&self) -> f32 {
            self.genome.view_angle_added_cost()
        }
        fn view_radius_added_cost(&self) -> f32 {
            self.genome.view_radius_added_cost()
        }
        fn armor_energy_density(&self) -> f32 {
            self.genome.armor_energy_density()
        }
        fn storable_energy_per_area(&self) -> f32 {
            self.genome.storable_energy_per_area()
        }
        fn health_energy_factor(&self) -> f32 {
            self.genome.health_energy_factor()
        }
    }

    pub(super) fn approx(a: f32, b: f32) {
        assert!((a - b).abs() < 1e-5, "expected {b}, got {a}");
    }

    fn starter_with_hidden(
        node_type: NodeType,
        bias: f32,
        incoming: &[(usize, f32)],
        outgoing: &[(usize, f32)],
    ) -> Brain {
        let base = Brain::starter();
        let mut nodes = base.to_node_records();
        let mut synapses = base.to_synapse_records();
        let hidden = nodes.len() as u32;
        nodes.push(NodeRecord {
            node_type,
            index: hidden,
            innovation: hidden as i64 + 1,
            desc: Some("Hidden0".to_string()),
            base_activation: bias,
            value: 0.0,
            last_input: 0.0,
            last_output: 0.0,
        });
        let mut inov = 100;
        for (input, weight) in incoming {
            synapses.push(SynapseRecord {
                innovation: inov,
                node_in: *input as u32,
                node_out: hidden,
                weight: *weight,
                enabled: true,
            });
            inov += 1;
        }
        for (output, weight) in outgoing {
            synapses.push(SynapseRecord {
                innovation: inov,
                node_in: hidden,
                node_out: (FIRST_OUTPUT + output) as u32,
                weight: *weight,
                enabled: true,
            });
            inov += 1;
        }
        Brain::from_template_records(&nodes, &synapses, 0.5).expect("valid test brain")
    }

    #[test]
    fn enums_match_game_order() {
        assert_eq!(ALL_INPUTS.len(), 33);
        assert_eq!(ALL_OUTPUTS.len(), 15);
        for (i, input) in ALL_INPUTS.iter().enumerate() {
            assert_eq!(input.index(), i);
            assert_eq!(Input::from_index(i), Some(*input));
            assert!(!input.name().is_empty());
        }
        for (i, output) in ALL_OUTPUTS.iter().enumerate() {
            assert_eq!(output.index(), i);
            assert_eq!(Output::from_index(i), Some(*output));
            assert!(!output.name().is_empty());
        }
        assert_eq!(Input::RotationSpeed.index(), 5);
        assert_eq!(Output::Want2Attack.index(), 14);
        assert_eq!(Input::from_index(33), None);
        assert_eq!(Output::from_index(15), None);
        assert_eq!(NodeType::from_u8(0), Some(NodeType::Input));
        assert_eq!(NodeType::from_u8(13), Some(NodeType::SoftLatch));
        assert_eq!(NodeType::from_u8(14), None);
    }

    #[test]
    fn node_type_bias_rules() {
        assert!(!NodeType::Input.has_bias());
        assert!(!NodeType::Integrator.has_bias());
        assert!(NodeType::Sigmoid.has_bias());
        assert!(NodeType::Mult.has_bias());
        for kind in [
            NodeType::Integrator,
            NodeType::Mult,
            NodeType::Inhibitory,
            NodeType::SoftLatch,
        ] {
            assert!(kind.uses_bias_differently(), "{kind:?}");
        }
        assert!(!NodeType::TanH.uses_bias_differently());
    }

    #[test]
    fn stateless_activations() {
        let period = 0.1;
        approx(
            activation(NodeType::Linear, 0.0, 0.5, 0.0, 0.0, period).0,
            0.5,
        );
        approx(
            activation(NodeType::Linear, 0.5, 0.5, 0.0, 0.0, period).0,
            1.0,
        );
        approx(
            activation(NodeType::Sigmoid, 0.0, 0.5, 0.0, 0.0, period).0,
            sigmoid(0.5),
        );
        approx(
            activation(NodeType::TanH, 0.5, 0.0, 0.0, 0.0, period).0,
            tanh(0.5),
        );
        approx(
            activation(NodeType::Sine, 0.0, 0.5, 0.0, 0.0, period).0,
            0.5_f32.sin(),
        );
        approx(
            activation(NodeType::ReLu, 0.0, -2.0, 0.0, 0.0, period).0,
            0.0,
        );
        approx(
            activation(NodeType::Abs, 0.0, -2.0, 0.0, 0.0, period).0,
            2.0,
        );
        approx(
            activation(NodeType::Gaussian, 0.0, 2.0, 0.0, 0.0, period).0,
            1.0 / 5.0,
        );
        // `ExecuteNeuron` adds the bias for every type but the four that use it differently (`!TypeUsesBiasDifferently`, `NEATBrain.cs:614`), the Input type
        // included (an input node's bias is 0 and a brain never executes it).
        approx(
            activation(NodeType::Input, 5.0, 0.25, 0.0, 0.0, period).0,
            5.25,
        );
    }

    /// The game does the arithmetic of one C# expression in double and rounds to float only at a store, a call argument and a return (see
    /// `activation_function`): these are cases where float steps give another float (found with `brain_vs_game` against the original game, 2026-11-19).
    /// A save written while children kept their parents' running node values can hold a stale value in a node nothing feeds: healing puts it back to `f(bias)` and leaves
    /// everything else (a fed node, a value that already is `f(bias)`) alone.
    #[test]
    fn loading_heals_a_stale_value_in_an_unfed_node() {
        let base = Brain::starter();
        let nodes = base.to_node_records();
        let synapses = base.to_synapse_records();
        let unfed: Vec<usize> = (FIRST_OUTPUT..FIRST_HIDDEN)
            .filter(|&i| {
                !synapses
                    .iter()
                    .any(|s| s.enabled && s.node_out as usize == i)
            })
            .collect();
        assert!(
            unfed.len() >= 3,
            "the starter brain leaves outputs unfed: {unfed:?}"
        );
        let (a, b, c) = (unfed[0], unfed[1], unfed[2]);
        let mut stale = nodes.clone();
        for index in [a, b] {
            stale[index].value = 5.0;
            stale[index].last_output = 5.0;
        }
        let mut loaded = Brain::from_records(&stale, &synapses).expect("brain");
        assert_eq!(
            loaded.node_value(a),
            Some(5.0),
            "from_records keeps the records' state exactly"
        );
        loaded.heal_unfed_nodes();
        for index in [a, b] {
            assert_eq!(
                loaded.node_value(index).map(f32::to_bits),
                Some(nodes[index].value.to_bits()),
                "node {index} is back to f(bias)"
            );
        }
        assert_eq!(
            loaded.node_value(c).map(f32::to_bits),
            Some(nodes[c].value.to_bits()),
            "a value that already is f(bias) is left alone"
        );
        // a fed node keeps whatever it holds
        let fed = (0..nodes.len())
            .filter(|&i| i >= FIRST_OUTPUT)
            .find(|&i| {
                synapses
                    .iter()
                    .any(|s| s.enabled && s.node_out as usize == i)
            })
            .expect("a fed node");
        let mut running = nodes.clone();
        running[fed].value = 0.3;
        running[fed].last_output = 0.3;
        let mut loaded = Brain::from_records(&running, &synapses).expect("brain");
        loaded.heal_unfed_nodes();
        assert_eq!(loaded.node_value(fed), Some(0.3));
    }

    /// A child brain starts fresh (`CopyBrain` + `FinalizeEditing`): a node that nothing feeds rests at `f(bias)`, whatever its parent's node held when the copy was made.
    #[test]
    fn a_reset_brain_has_no_stale_node_values() {
        let base = Brain::starter();
        let nodes = base.to_node_records();
        let mut synapses = base.to_synapse_records();
        let phere = FIRST_OUTPUT + Output::PhereOut1.index();
        let feed = synapses.len();
        synapses.push(SynapseRecord {
            innovation: 40,
            node_in: Input::EnergyRatio.index() as u32,
            node_out: phere as u32,
            weight: 2.0,
            enabled: true,
        });
        let mut parent = Brain::from_template_records(&nodes, &synapses, 0.1).expect("brain");
        let mut inputs = BrainInputs::new();
        inputs.set(Input::EnergyRatio, 0.8);
        for _ in 0..3 {
            let _ = parent.step(&inputs, 0.1);
        }
        let running = parent.output_value(Output::PhereOut1);
        assert!(running > 1.0, "the parent emits pheromone: {running}");
        // The child is a clone whose synapse into PhereOut1 ends up disabled (a mutation, or an edit in the Bibite Editor): the clone still holds the parent's value, and nothing
        // runs the node any more.
        let mut child = parent.clone();
        assert!(child.set_synapse_enabled(feed, false));
        for _ in 0..3 {
            let _ = child.step(&inputs, 0.1);
        }
        assert_eq!(
            child.output_value(Output::PhereOut1),
            running,
            "the stale value is kept (what the reset is for)"
        );
        // The reset: every node is what a freshly built brain holds.
        child.reset_runtime_state(0.1);
        let fresh = Brain::from_template_records(&nodes, &synapses, 0.1).expect("brain");
        assert_eq!(child.output_value(Output::PhereOut1), 0.0);
        for i in 0..child.node_count() {
            let (a, b) = (
                child.node_state(i).expect("node"),
                fresh.node_state(i).expect("node"),
            );
            if i < FIRST_OUTPUT {
                assert_eq!(
                    (a.value, a.last_input, a.last_output),
                    (0.0, 0.0, 0.0),
                    "input node {i}"
                );
            } else if i != phere {
                assert_eq!(
                    (
                        a.value.to_bits(),
                        a.last_input.to_bits(),
                        a.last_output.to_bits()
                    ),
                    (
                        b.value.to_bits(),
                        b.last_input.to_bits(),
                        b.last_output.to_bits()
                    ),
                    "node {i}"
                );
            }
        }
        for _ in 0..3 {
            let _ = child.step(&inputs, 0.1);
        }
        assert_eq!(
            child.output_value(Output::PhereOut1),
            0.0,
            "nothing feeds it, no bias: it stays at 0"
        );
    }

    #[test]
    fn expressions_are_evaluated_the_games_way() {
        // Sigmoid at x = 11.674102 (bits 0x413ac91f): the game gave 0x3f7fff71, float steps 0x3f7fff72.
        assert_eq!(sigmoid(f32::from_bits(0x413a_c91f)).to_bits(), 0x3f7f_ff71);
        assert_eq!(sigmoid(f32::from_bits(0x3bc6_2ba7)).to_bits(), 0x3f00_6316);
        assert_eq!(sigmoid(f32::from_bits(0x4043_407b)).to_bits(), 0x3f74_6eec);
        // Gaussian at x = -1.1747949 / 0.44233978 / -2.8215325 / -0.06625184: the game 0x3ed71cf6 / 0x3f561b5d / 0x3de48b75 / 0x3f7ee199.
        for (x, game) in [
            (0xbf96_5fae_u32, 0x3ed7_1cf6_u32),
            (0x3ee2_7a5c, 0x3f56_1b5d),
            (0xc034_93fd, 0x3de4_8b75),
            (0xbd87_af0b, 0x3f7e_e199),
        ] {
            assert_eq!(
                gaussian(f32::from_bits(x)).to_bits(),
                game,
                "gaussian({x:08x})"
            );
        }
        // Inhibitory (bias 0.10207629, period 0.13333334, x 0.11302659, last input 0.082166806, last output -0.016380552): the game 0x3c70db0d, float steps 0x3c70db0c.
        let out = activation_function(
            NodeType::Inhibitory,
            0.102_076_29,
            0.113_026_59,
            -0.016_380_552,
            0.082_166_806,
            0.133_333_34,
        );
        assert_eq!(out.to_bits(), 0x3c70_db0d, "inhibitory gave {out:e}");
    }

    /// With herding off the game still computes the Herding output: `ComputeProcessingStructure` skips `NodeOut != 2` (an input node), not node 35.
    #[test]
    fn herding_off_still_runs_the_herding_output() {
        let base = Brain::starter();
        let nodes = base.to_node_records();
        let mut synapses = base.to_synapse_records();
        synapses.push(SynapseRecord {
            innovation: 40,
            node_in: Input::EnergyRatio.index() as u32,
            node_out: HERDING_OUTPUT_NODE as u32,
            weight: 1.0,
            enabled: true,
        });
        let mut on = Brain::from_template_records(&nodes, &synapses, 0.1).expect("brain");
        let mut off = on.clone();
        off.set_herding_enabled(false);
        let mut inputs = BrainInputs::new();
        inputs.set(Input::EnergyRatio, 0.75);
        // (the synapses read the inputs of the tick before: two steps)
        for _ in 0..2 {
            let _ = on.step(&inputs, 0.1);
            let _ = off.step(&inputs, 0.1);
        }
        assert_eq!(
            on.output_value(Output::Herding).to_bits(),
            off.output_value(Output::Herding).to_bits(),
            "the Herding output must not depend on the herding switch"
        );
        assert_ne!(off.node_value(HERDING_OUTPUT_NODE), Some(0.0));
    }

    #[test]
    fn output_clamp_applies() {
        approx(
            activation(NodeType::Linear, 0.0, 2000.0, 0.0, 0.0, 0.1).0,
            OUTPUT_CLAMP,
        );
        approx(
            activation(NodeType::Linear, 0.0, -2000.0, 0.0, 0.0, 0.1).0,
            -OUTPUT_CLAMP,
        );
        // Integrator is unbounded except for the clamp.
        approx(
            activation(NodeType::Integrator, 0.0, 1000.0, 1000.0, 0.0, 1.0).0,
            OUTPUT_CLAMP,
        );
    }

    #[test]
    fn stateful_activations() {
        let period = 0.2;
        // Latch: thresholds inclusive, otherwise holds previous output.
        approx(
            activation(NodeType::Latch, 0.0, 0.5, 0.7, 0.0, period).0,
            0.7,
        );
        approx(
            activation(NodeType::Latch, 0.0, 1.0, 0.7, 0.0, period).0,
            1.0,
        );
        approx(
            activation(NodeType::Latch, 0.0, 0.0, 0.7, 0.0, period).0,
            0.0,
        );
        // Latch bias is added normally (not a "bias differently" type).
        approx(
            activation(NodeType::Latch, 0.6, 0.5, 0.0, 0.0, period).0,
            1.0,
        );
        // Differential: (x - lastInput) / period, last_input is x.
        let (out, last_in) = activation(NodeType::Differential, 0.0, 1.0, 0.0, 0.5, period);
        approx(out, (1.0 - 0.5) / period);
        approx(last_in, 1.0);
        // Integrator: ignores additive bias, Euler accumulation.
        approx(
            activation(NodeType::Integrator, 5.0, 2.0, 1.0, 0.0, period).0,
            1.0 + 2.0 * period,
        );
        // Inhibitory: x - lastInput + lastOutput * exp(-bias * period).
        approx(
            activation(NodeType::Inhibitory, 0.5, 1.0, 2.0, 0.5, period).0,
            0.5 + 2.0 * (-0.5 * period).exp(),
        );
        // SoftLatch saturation and hysteresis branch.
        approx(
            activation(NodeType::SoftLatch, 5.0, 0.999, 0.0, 0.0, period).0,
            1.0,
        );
        approx(
            activation(NodeType::SoftLatch, 5.0, 0.001, 1.0, 0.0, period).0,
            0.0,
        );
        let expected = 0.8 / (1.0 - (-2.0_f32 * 0.5).exp()) * (1.0 - (-2.0_f32 * 0.2).exp());
        approx(
            activation(NodeType::SoftLatch, 2.0, 0.2, 0.8, 0.5, period).0,
            expected,
        );
    }

    #[test]
    fn starter_structure_and_upkeep() {
        let brain = Brain::starter();
        assert_eq!(brain.node_count(), 48);
        assert_eq!(brain.synapse_count(), 3);
        assert_eq!(brain.hidden_count(), 0);
        assert_eq!(
            brain.upkeep(),
            BrainUpkeep {
                synapses: 3,
                hidden: 0
            }
        );
        approx(
            brain.upkeep().energy_per_second(0.00025, 0.001),
            3.0 * 0.00025,
        );
        assert_eq!(brain.node_max_innovation(), 49);
        assert_eq!(brain.connection_max_innovation(), 4);
        brain.validate().expect("starter is valid");
    }

    #[test]
    fn starter_bias_only_outputs() {
        let mut brain = Brain::starter();
        let outs = brain.step(&BrainInputs::default(), 0.5);
        approx(outs.get(Output::Accelerate), tanh(0.453_592_9));
        approx(outs.get(Output::Rotate), 0.0);
        approx(outs.get(Output::Herding), 0.0);
        approx(outs.get(Output::EggProduction), tanh(0.2));
        approx(outs.get(Output::Want2Lay), 0.5);
        approx(outs.get(Output::Want2Eat), tanh(1.228));
        approx(outs.get(Output::Digestion), sigmoid(-2.066_895_5));
        approx(outs.get(Output::Grab), 0.0);
        approx(outs.get(Output::ClkReset), 0.5);
        approx(outs.get(Output::PhereOut1), 0.0);
        approx(outs.get(Output::PhereOut2), 0.0);
        approx(outs.get(Output::PhereOut3), 0.0);
        approx(outs.get(Output::Want2Grow), 0.5);
        approx(outs.get(Output::Want2Heal), 0.5);
        approx(outs.get(Output::Want2Attack), 0.5);
    }

    #[test]
    fn inputs_are_one_brain_tick_stale() {
        let mut brain = Brain::starter();
        let mut inputs = BrainInputs::new();
        inputs.set(Input::PlantAngle, 1.0);
        inputs.set(Input::PlantCloseness, 1.0);
        inputs.set(Input::Fullness, 1.0);
        // Tick 1 sees the initial (zero) input history.
        let outs1 = brain.step(&inputs, 0.5);
        approx(outs1.get(Output::Rotate), 0.0);
        approx(outs1.get(Output::Accelerate), tanh(0.453_592_9));
        approx(outs1.get(Output::Digestion), sigmoid(-2.066_895_5));
        // Tick 2 sees tick 1's inputs.
        let outs2 = brain.step(&inputs, 0.5);
        approx(outs2.get(Output::Rotate), tanh(1.159_251_3));
        approx(outs2.get(Output::Accelerate), tanh(0.453_592_9 - 0.401_356));
        approx(
            outs2.get(Output::Digestion),
            sigmoid(-2.066_895_5 + 4.072_957_5),
        );
    }

    #[test]
    fn integrator_hidden_node_accumulates() {
        let mut brain = starter_with_hidden(
            NodeType::Integrator,
            0.0,
            &[(Input::Fullness.index(), 1.0)],
            &[(Output::Accelerate.index(), 1.0)],
        );
        let mut inputs = BrainInputs::new();
        inputs.set(Input::Fullness, 1.0);
        let _ = brain.step(&inputs, 0.5);
        let hidden_after_1 = brain.to_node_records()[48].last_output;
        approx(hidden_after_1, 0.0);
        let _ = brain.step(&inputs, 0.5);
        let hidden_after_2 = brain.to_node_records()[48].last_output;
        approx(hidden_after_2, 0.5);
        let _ = brain.step(&inputs, 0.5);
        let hidden_after_3 = brain.to_node_records()[48].last_output;
        approx(hidden_after_3, 1.0);
    }

    #[test]
    fn mult_hidden_node_multiplies_inputs_and_bias() {
        let mut brain = starter_with_hidden(
            NodeType::Mult,
            2.0,
            &[
                (Input::Fullness.index(), 1.0),
                (Input::PlantCloseness.index(), 1.0),
            ],
            &[(Output::Accelerate.index(), 1.0)],
        );
        let mut inputs = BrainInputs::new();
        inputs.set(Input::Fullness, 3.0);
        inputs.set(Input::PlantCloseness, 4.0);
        let _ = brain.step(&inputs, 0.5);
        let _ = brain.step(&inputs, 0.5);
        let records = brain.to_node_records();
        approx(records[48].value, 2.0 * 3.0 * 4.0);
    }

    #[test]
    fn records_roundtrip_preserves_state() {
        let mut a = Brain::starter();
        let inputs = BrainInputs::new();
        let _ = a.step(&inputs, 0.5);
        let b =
            Brain::from_records(&a.to_node_records(), &a.to_synapse_records()).expect("round-trip");
        b.validate().expect("valid");
        assert_eq!(a.to_node_records(), b.to_node_records());
        assert_eq!(a.to_synapse_records(), b.to_synapse_records());
        let mut a2 = a.clone();
        let mut b2 = b;
        let mut sense = BrainInputs::new();
        sense.set(Input::PlantAngle, 0.3);
        let out_a = a2.step(&sense, 0.5);
        let out_b = b2.step(&sense, 0.5);
        for output in ALL_OUTPUTS {
            assert_eq!(out_a.get(output), out_b.get(output), "{output:?}");
        }
    }

    #[test]
    fn template_construction_repairs_floating_hidden() {
        let base = Brain::starter();
        let mut nodes = base.to_node_records();
        nodes.push(NodeRecord::template(NodeType::TanH, 48, 49, 0.0));
        let mut synapses = base.to_synapse_records();
        synapses.push(SynapseRecord {
            innovation: 10,
            node_in: 48,
            node_out: FIRST_OUTPUT as u32,
            weight: 1.0,
            enabled: true,
        });
        let brain =
            Brain::from_template_records(&nodes, &synapses, 0.5).expect("valid after repair");
        assert_eq!(brain.node_count(), 48);
        assert_eq!(brain.hidden_count(), 0);
    }

    #[test]
    fn constructors_reject_malformed_brains() {
        assert!(Brain::from_template_records(&[], &[], 0.5).is_err());
        let in_ = vec![NodeRecord::template(NodeType::Input, 0, 1, 0.0); 32];
        assert!(Brain::from_template_records(&in_, &[], 0.5).is_err());
        let mut nodes = Brain::starter().to_node_records();
        nodes[0] = NodeRecord::template(NodeType::TanH, 0, 1, 0.0);
        assert!(Brain::from_template_records(&nodes, &[], 0.5).is_err());
        let nodes = Brain::starter().to_node_records();
        let bad = [SynapseRecord {
            innovation: 1,
            node_in: 0,
            node_out: 999,
            weight: 1.0,
            enabled: true,
        }];
        assert!(Brain::from_template_records(&nodes, &bad, 0.5).is_err());
    }

    #[test]
    fn mutate_is_deterministic() {
        let settings = TestSettings::new();
        let genome = Genome::starter();
        let factor = MutationFactor {
            probability_increase: 4.0,
            intensity_increase: 0.2,
        };
        let mut a = Brain::starter();
        let mut b = Brain::starter();
        a.mutate(&mut Rng::from_seed(42), &settings, &genome, &factor);
        b.mutate(&mut Rng::from_seed(42), &settings, &genome, &factor);
        assert_eq!(a.to_node_records(), b.to_node_records());
        assert_eq!(a.to_synapse_records(), b.to_synapse_records());
    }

    /// A brain steps as a brain rebuilt from its own records does: three steps on different inputs give the same bits.
    fn steps_like_a_rebuilt_brain(brain: &mut Brain, what: &str) {
        let mut fresh = Brain::from_records(&brain.to_node_records(), &brain.to_synapse_records())
            .expect("a brain's own records rebuild it");
        fresh.set_herding_enabled(brain.herding_enabled());
        for round in 0..3 {
            let mut inputs = BrainInputs::new();
            inputs.set(Input::Fullness, 0.3 + 0.2 * round as f32);
            inputs.set(Input::PlantCloseness, 0.9 - 0.2 * round as f32);
            inputs.set(Input::PlantAngle, -0.5 + 0.4 * round as f32);
            let ours = brain.step(&inputs, DEFAULT_BRAIN_PERIOD);
            let theirs = fresh.step(&inputs, DEFAULT_BRAIN_PERIOD);
            assert!(
                ours.values()
                    .iter()
                    .zip(theirs.values())
                    .all(|(a, b)| a.to_bits() == b.to_bits()),
                "{what}: round {round}: {:?} against {:?}",
                ours.values(),
                theirs.values()
            );
        }
    }

    /// The compiled plan copies weights, biases and kinds: every edit of one of them, in the editor or by mutation, reaches the
    /// next step.
    #[test]
    fn edits_and_mutations_reach_the_next_step() {
        let mut brain = Brain::starter();
        steps_like_a_rebuilt_brain(&mut brain, "starter");
        assert!(brain.set_synapse_weight(0, 3.25));
        steps_like_a_rebuilt_brain(&mut brain, "a weight");
        assert!(brain.set_node_bias_at(FIRST_OUTPUT + Output::Accelerate.index(), -0.75));
        steps_like_a_rebuilt_brain(&mut brain, "a bias");
        brain.set_output_bias(Output::Digestion, 1.5);
        steps_like_a_rebuilt_brain(&mut brain, "an output bias");
        let hidden = brain
            .add_hidden_node(NodeType::TanH, Some("h"))
            .expect("a hidden node fits");
        assert!(
            brain
                .add_synapse_connection(Input::PlantCloseness.index(), hidden, 0.8, true)
                .is_some()
        );
        assert!(
            brain
                .add_synapse_connection(hidden, FIRST_OUTPUT + Output::Rotate.index(), -1.1, true)
                .is_some()
        );
        steps_like_a_rebuilt_brain(&mut brain, "a hidden node");
        assert!(brain.set_hidden_node_type(hidden, NodeType::Sigmoid));
        steps_like_a_rebuilt_brain(&mut brain, "a node type");
        assert!(brain.set_hidden_node_type(hidden, NodeType::Mult));
        steps_like_a_rebuilt_brain(&mut brain, "a multiplier");
        assert!(brain.set_synapse_enabled(1, false));
        steps_like_a_rebuilt_brain(&mut brain, "a disabled synapse");
        assert!(brain.set_synapse_enabled(1, true));
        steps_like_a_rebuilt_brain(&mut brain, "an enabled synapse");
        brain.set_herding_enabled(false);
        steps_like_a_rebuilt_brain(&mut brain, "herding off");
        // A loaded brain whose soft latch has a bias outside the range the game clamps it to.
        let mut nodes = Brain::starter().to_node_records();
        let mut synapses = Brain::starter().to_synapse_records();
        nodes.push(NodeRecord::template(
            NodeType::SoftLatch,
            FIRST_HIDDEN as u32,
            50,
            0.0,
        ));
        synapses.push(SynapseRecord {
            innovation: 4,
            node_in: Input::PlantCloseness.index() as u32,
            node_out: FIRST_HIDDEN as u32,
            weight: 1.3,
            enabled: true,
        });
        synapses.push(SynapseRecord {
            innovation: 5,
            node_in: FIRST_HIDDEN as u32,
            node_out: (FIRST_OUTPUT + Output::Rotate.index()) as u32,
            weight: 0.9,
            enabled: true,
        });
        let mut latched =
            Brain::from_records(&nodes, &synapses).expect("a brain with a soft latch");
        assert!(latched.to_node_records()[FIRST_HIDDEN].base_activation >= 0.1);
        steps_like_a_rebuilt_brain(&mut latched, "a soft latch with a bias out of range");
        let settings = TestSettings::new();
        let genome = Genome::starter();
        let factor = MutationFactor {
            probability_increase: 6.0,
            intensity_increase: 0.3,
        };
        let mut rng = Rng::from_seed(2024);
        for round in 0..120 {
            brain.mutate(&mut rng, &settings, &genome, &factor);
            steps_like_a_rebuilt_brain(&mut brain, &format!("mutation {round}"));
        }
    }

    #[test]
    fn mutate_keeps_brain_valid() {
        let settings = TestSettings::new();
        let genome = Genome::starter();
        let factor = MutationFactor {
            probability_increase: 50.0,
            intensity_increase: 0.2,
        };
        let mut brain = Brain::starter();
        let mut rng = Rng::from_seed(7);
        for _ in 0..200 {
            brain.mutate(&mut rng, &settings, &genome, &factor);
            brain.validate().expect("brain valid after mutation");
            assert!(brain.node_count() <= MAX_NODES);
            assert!(brain.synapse_count() <= MAX_SYNAPSES);
            let mut inputs = BrainInputs::new();
            inputs.set(Input::Fullness, 0.5);
            let outs = brain.step(&inputs, DEFAULT_BRAIN_PERIOD);
            assert!(outs.values().iter().all(|v| v.is_finite()));
        }
    }

    #[test]
    fn disable_herding_blocks_herding_synapses() {
        let mut settings = TestSettings::new();
        settings.brain.disable_herding = true;
        let genome = Genome::starter();
        let factor = MutationFactor {
            probability_increase: 100.0,
            intensity_increase: 0.2,
        };
        let mut brain = Brain::starter();
        let mut rng = Rng::from_seed(99);
        for _ in 0..50 {
            brain.mutate(&mut rng, &settings, &genome, &factor);
        }
        assert!(!brain.herding_enabled());
        for syn in brain.to_synapse_records() {
            assert_ne!(
                syn.node_out as usize, HERDING_OUTPUT_NODE,
                "synapse targeting Herding with herding disabled"
            );
        }
    }

    #[test]
    fn distance_zer_for_identical_brains() {
        let brain = Brain::starter();
        approx(brain.distance(&brain.clone(), &()), 0.0);
    }

    #[test]
    fn distance_weight_change_uses_template_weight_denominator() {
        let brain = Brain::starter();
        let mut nodes = brain.to_node_records();
        let mut synapses = brain.to_synapse_records();
        // Change the first synapse weight by +1.
        let template_weight = synapses[0].weight;
        synapses[0].weight += 1.0;
        nodes.truncate(FIRST_HIDDEN);
        let other = Brain::from_template_records(&nodes, &synapses, 0.5).expect("valid");
        let expected = (1.0 / (template_weight.abs() + 1.0)).abs() / (3.0_f32).sqrt();
        approx(brain.distance(&other, &()), expected);
    }

    #[test]
    fn distance_counts_toggled_synapses() {
        let brain = Brain::starter();
        let nodes = brain.to_node_records();
        let mut synapses = brain.to_synapse_records();
        synapses[0].enabled = false;
        let other = Brain::from_template_records(&nodes, &synapses, 0.5).expect("valid");
        approx(brain.distance(&other, &()), 1.0 / 3.0);
    }

    #[test]
    fn distance_includes_disjoint_and_bias_terms() {
        let a = Brain::starter();
        let mut nodes = a.to_node_records();
        // Add a hidden node with a bias and two synapses (present only in `b`).
        nodes.push(NodeRecord {
            node_type: NodeType::TanH,
            index: 48,
            innovation: 100,
            desc: Some("Hidden0".to_string()),
            base_activation: 0.5,
            value: 0.0,
            last_input: 0.0,
            last_output: 0.0,
        });
        let mut synapses = a.to_synapse_records();
        synapses.push(SynapseRecord {
            innovation: 200,
            node_in: 0,
            node_out: 48,
            weight: 1.0,
            enabled: true,
        });
        synapses.push(SynapseRecord {
            innovation: 201,
            node_in: 48,
            node_out: FIRST_OUTPUT as u32,
            weight: 1.0,
            enabled: true,
        });
        let b = Brain::from_template_records(&nodes, &synapses, 0.5).expect("valid");
        let distance = b.distance(&a, &());
        // b vs a: two extra (disjoint) synapses over max(5,3) connections.
        // Node bias deltas only count nodes matched by innovation, so the new
        // hidden node's bias does not contribute (it has no counterpart).
        approx(distance, 2.0 / 5.0);
        approx(a.distance(&b, &()), 2.0 / 5.0);
    }

    // -----------------------------------------------------------------------
    // task-17: usage masks, compiled-plan reference check, parity accessors
    // -----------------------------------------------------------------------

    fn brute_force_masks(brain: &Brain) -> (u64, u16) {
        let mut inputs = 0_u64;
        let mut outputs = 0_u16;
        for syn in brain.to_synapse_records() {
            let a = syn.node_in as usize;
            let b = syn.node_out as usize;
            if a != b {
                if a < N_INPUTS {
                    inputs |= 1_u64 << (a as u64);
                }
                if (FIRST_OUTPUT..FIRST_HIDDEN).contains(&b) {
                    outputs |= 1_u16 << ((b - FIRST_OUTPUT) as u16);
                }
            }
        }
        (inputs, outputs)
    }

    #[test]
    fn starter_usage_masks_match_game_laziness() {
        let brain = Brain::starter();
        let expected_inputs = input_bit(Input::Fullness)
            | input_bit(Input::PlantCloseness)
            | input_bit(Input::PlantAngle);
        assert_eq!(brain.used_input_mask(), expected_inputs);
        let expected_outputs = output_bit(Output::Accelerate)
            | output_bit(Output::Rotate)
            | output_bit(Output::Digestion);
        assert_eq!(brain.used_output_mask(), expected_outputs);
        assert!(brain.uses_input(Input::PlantAngle));
        assert!(!brain.uses_input(Input::EnergyRatio));
        assert!(brain.uses_output(Output::Digestion));
        assert!(!brain.uses_output(Output::Want2Attack));
        // Game StartUsedSystems: bibites/meat/phero off, plants on.
        assert!(!brain.needs_bibite_vision());
        assert!(brain.needs_plant_vision());
        assert!(!brain.needs_meat_vision());
        assert!(!brain.needs_pheromone_sensing());
    }

    #[test]
    fn usage_masks_follow_topology_changes() {
        // Add a pheromone input synapse and wire the Herding output.
        let base = Brain::starter();
        let nodes = base.to_node_records();
        let mut synapses = base.to_synapse_records();
        synapses.push(SynapseRecord {
            innovation: 10,
            node_in: Input::PheroSense1.index() as u32,
            node_out: (FIRST_OUTPUT + Output::Accelerate.index()) as u32,
            weight: 1.0,
            enabled: false, // disabled synapses still count in the game's masks
        });
        synapses.push(SynapseRecord {
            innovation: 11,
            node_in: Input::PlantAngle.index() as u32,
            node_out: HERDING_OUTPUT_NODE as u32,
            weight: 1.0,
            enabled: true,
        });
        let brain =
            Brain::from_template_records(&nodes, &synapses, 0.5).expect("valid template brain");
        assert!(brain.uses_input(Input::PheroSense1));
        assert!(brain.needs_pheromone_sensing());
        assert!(brain.uses_output(Output::Herding));
        assert!(brain.needs_bibite_vision());
        // Clearing herding removes the bibite-vision dependency again.
        let mut brain = brain;
        brain.set_herding_enabled(false);
        assert!(!brain.needs_bibite_vision());
        // Rebuild from records without the extra synapses.
        let mut nodes = base.to_node_records();
        nodes.truncate(FIRST_HIDDEN);
        let synapses = base.to_synapse_records();
        let brain = Brain::from_template_records(&nodes, &synapses, 0.5).expect("valid");
        assert!(!brain.needs_bibite_vision());
        assert!(!brain.needs_pheromone_sensing());
    }

    #[test]
    fn usage_masks_stay_valid_after_mutations() {
        let settings = TestSettings::new();
        let genome = Genome::starter();
        let factor = MutationFactor {
            probability_increase: 4.0,
            intensity_increase: 0.1,
        };
        for seed in 0..100_u64 {
            let mut brain = Brain::starter();
            let mut rng = Rng::from_seed(seed);
            for _ in 0..10 {
                brain.mutate(&mut rng, &settings, &genome, &factor);
                let (mask_in, mask_out) = brute_force_masks(&brain);
                assert_eq!(brain.used_input_mask(), mask_in, "seed {seed}");
                assert_eq!(brain.used_output_mask(), mask_out, "seed {seed}");
                assert_eq!(
                    brain.needs_pheromone_sensing(),
                    mask_in & PHEROMONE_INPUT_MASK != 0
                );
                assert_eq!(
                    brain.needs_plant_vision(),
                    mask_in & VISION_PLANT_INPUT_MASK != 0
                );
                assert_eq!(
                    brain.needs_meat_vision(),
                    mask_in & VISION_MEAT_INPUT_MASK != 0
                );
            }
        }
    }

    #[test]
    fn parity_accessors_read_write_state() {
        let mut brain = Brain::starter();
        assert_eq!(brain.input_count(), N_INPUTS);
        assert_eq!(brain.output_count(), N_OUTPUTS);
        assert_eq!(brain.node_count(), 48);
        assert_eq!(brain.synapse_count(), 3);
        assert_eq!(brain.hidden_count(), 0);
        let (nodes, synapses, enabled, hidden) = brain.digest_counts();
        assert_eq!((nodes, synapses, enabled, hidden), (48, 3, 3, 0));
        assert_eq!(brain.node_type(0), Some(NodeType::Input));
        assert_eq!(brain.node_type(FIRST_OUTPUT), Some(NodeType::TanH));
        assert_eq!(brain.node_innovation(0), Some(1));
        assert_eq!(brain.node_type(9999), None);
        approx(brain.input_value(Input::PlantAngle), 0.0);
        approx(brain.output_value(Output::Digestion), sigmoid(-2.066_895_5));
        approx(brain.output_bias(Output::Accelerate), 0.453_592_9);
        brain.set_output_bias(Output::Rotate, 0.25);
        approx(brain.output_bias(Output::Rotate), 0.25);
        let state = NodeRuntimeState {
            value: 0.5,
            last_input: 0.25,
            last_output: 0.75,
        };
        assert!(brain.set_node_state(FIRST_OUTPUT + 3, state));
        assert_eq!(brain.node_state(FIRST_OUTPUT + 3), Some(state));
        assert!(!brain.set_node_state(9999, state));
        assert_eq!(brain.node_state(9999), None);
        brain.set_output_value(Output::Rotate, 0.125);
        approx(brain.output_value(Output::Rotate), 0.125);
    }

    /// Independent reference interpretation of one brain tick: builds the
    /// destination groups by scanning the synapse array and sums in synapse order
    /// (no precompiled CSR), then returns the outputs and full node state.
    /// Mirrors `NEATBrain.Thinker`.
    fn reference_step(
        brain: &Brain,
        inputs: &BrainInputs,
        period: f32,
    ) -> (BrainOutputs, Vec<NodeRuntimeState>) {
        let n = brain.node_count();
        let mut value: Vec<f32> = (0..n).map(|i| brain.runtime[brain.val_idx(i)]).collect();
        let mut last_out: Vec<f32> = (0..n)
            .map(|i| brain.runtime[brain.last_out_idx(i)])
            .collect();
        let mut last_in: Vec<f32> = (0..n)
            .map(|i| brain.runtime[brain.last_in_idx(i)])
            .collect();
        last_out[..N_INPUTS].copy_from_slice(&value[..N_INPUTS]);
        value[..N_INPUTS].copy_from_slice(&inputs.values()[..]);
        let mut targets: Vec<usize> = Vec::new();
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for s in 0..brain.synapse_count() {
            if !brain.topo.syn_enabled[s] {
                continue;
            }
            let out = brain.topo.syn_out[s] as usize;
            if !brain.topo.herding_enabled && out == HERDING_SKIPPED_NODE {
                continue;
            }
            match targets.iter().position(|target| *target == out) {
                Some(group) => groups[group].push(s),
                None => {
                    targets.push(out);
                    groups.push(vec![s]);
                }
            }
        }
        for (group, target) in targets.iter().enumerate() {
            let target = *target;
            let kind = brain.topo.kind[target];
            let mut acc = if kind == NodeType::Mult { 1.0_f32 } else { 0.0 };
            for s in &groups[group] {
                let term = brain.topo.syn_weight[*s] * last_out[brain.topo.syn_in[*s] as usize];
                if kind == NodeType::Mult {
                    acc *= term;
                } else {
                    acc += term;
                }
            }
            let (out, last_input) = activation(
                kind,
                brain.topo.bias[target],
                acc,
                last_out[target],
                last_in[target],
                period,
            );
            value[target] = out;
            last_out[target] = out;
            last_in[target] = last_input;
        }
        let mut values = [0.0_f32; N_OUTPUTS];
        values.copy_from_slice(&value[FIRST_OUTPUT..FIRST_HIDDEN]);
        let states = (0..brain.node_count())
            .map(|i| NodeRuntimeState {
                value: value[i],
                last_input: last_in[i],
                last_output: last_out[i],
            })
            .collect();
        (BrainOutputs { values }, states)
    }

    fn random_inputs(seed: u64) -> BrainInputs {
        let mut rng = Rng::from_seed(seed);
        let mut inputs = BrainInputs::new();
        for input in ALL_INPUTS {
            inputs.set(input, rng.f32_range(-2.0, 2.0));
        }
        inputs
    }

    #[test]
    fn compiled_step_matches_reference_interpreter() {
        // 1000 randomized brains ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Â ÃƒÂ¢Ã¢â€šÂ¬Ã¢â€žÂ¢ÃƒÆ’Ã†â€™ÃƒÂ¢Ã¢â€šÂ¬Ã‚Â ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬ÃƒÂ¢Ã¢â‚¬Å¾Ã‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€ Ã¢â‚¬â„¢ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â‚¬Å¡Ã‚Â¬Ãƒâ€¦Ã‚Â¡ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã†â€™Ãƒâ€šÃ‚Â¢ÃƒÆ’Ã‚Â¢ÃƒÂ¢Ã¢â€šÂ¬Ã…Â¡Ãƒâ€šÃ‚Â¬ÃƒÆ’Ã¢â‚¬Å¡Ãƒâ€šÃ‚Â 5 ticks, comparing every output and every
        // node's Value/LastInput/LastOutput bitwise against the reference.
        let settings = TestSettings::new();
        let genome = Genome::starter();
        let factor = MutationFactor {
            probability_increase: 2.0,
            intensity_increase: 0.1,
        };
        let period = 2.0 / 30.0;
        for seed in 0..1_000_u64 {
            let mut brain = Brain::starter();
            brain.mutate(
                &mut Rng::from_seed(seed.wrapping_mul(3).wrapping_add(1)),
                &settings,
                &genome,
                &factor,
            );
            for tick in 0..5_u64 {
                let inputs = random_inputs(seed.wrapping_mul(17).wrapping_add(tick));
                let mut engine = brain.clone();
                let (expected_outputs, expected_states) = reference_step(&engine, &inputs, period);
                let actual_outputs = engine.step(&inputs, period);
                for output in ALL_OUTPUTS {
                    assert_eq!(
                        actual_outputs.get(output).to_bits(),
                        expected_outputs.get(output).to_bits(),
                        "seed {seed} tick {tick} output {output:?}"
                    );
                }
                for (i, expected_state) in expected_states.iter().enumerate() {
                    let actual_state = engine.node_state(i).expect("node in range");
                    assert_eq!(
                        actual_state.value.to_bits(),
                        expected_state.value.to_bits(),
                        "seed {seed} tick {tick} node {i} value"
                    );
                    assert_eq!(
                        actual_state.last_input.to_bits(),
                        expected_state.last_input.to_bits(),
                        "seed {seed} tick {tick} node {i} last_input"
                    );
                    assert_eq!(
                        actual_state.last_output.to_bits(),
                        expected_state.last_output.to_bits(),
                        "seed {seed} tick {tick} node {i} last_output"
                    );
                }
                brain = engine;
            }
        }
    }

    #[test]
    fn step_is_deterministic_over_many_ticks() {
        let mut a = Brain::starter();
        let mut b = Brain::starter();
        let mut rng = Rng::from_seed(1234);
        for _ in 0..200 {
            let mut inputs = BrainInputs::new();
            for input in ALL_INPUTS {
                inputs.set(input, rng.f32_range(-1.0, 1.0));
            }
            let out_a = a.step(&inputs, 2.0 / 30.0);
            let out_b = b.step(&inputs, 2.0 / 30.0);
            for output in ALL_OUTPUTS {
                assert_eq!(
                    out_a.get(output).to_bits(),
                    out_b.get(output).to_bits(),
                    "{output:?}"
                );
            }
        }
    }

    #[test]
    fn extreme_inputs_stay_finite_and_clamped() {
        let mut brain = starter_with_hidden(
            NodeType::Integrator,
            0.0,
            &[(Input::Fullness.index(), 1.0)],
            &[(Output::Accelerate.index(), 1.0)],
        );
        for tick in 0..2_000 {
            let mut inputs = BrainInputs::new();
            let magnitude = 1.0e6;
            for input in ALL_INPUTS {
                inputs.set(input, magnitude);
            }
            let outputs = brain.step(&inputs, 2.0 / 30.0);
            for output in ALL_OUTPUTS {
                let value = outputs.get(output);
                assert!(value.is_finite(), "tick {tick} {output:?} {value}");
                assert!(value.abs() <= OUTPUT_CLAMP);
            }
        }
    }

    #[test]
    fn step_plan_rebuilds_after_topology_change() {
        let mut brain = Brain::starter();
        assert!(!brain.plan_dirty());
        Arc::make_mut(&mut brain.topo).plan_dirty = true; // simulate an un-rebuilt topology edit
        assert!(brain.plan_dirty());
        let outputs = brain.step(&BrainInputs::new(), 2.0 / 30.0);
        assert!(!brain.plan_dirty(), "step must rebuild a dirty plan");
        assert!(outputs.values().iter().all(|value| value.is_finite()));
        let before = outputs.get(Output::Digestion);
        let outputs = brain.step(&BrainInputs::new(), 2.0 / 30.0);
        approx(outputs.get(Output::Digestion), before);
    }

    #[test]
    fn step_batch_same_topo_is_bit_exact_to_scalar() {
        let mut rng = Rng::from_seed(42);
        let genome = Genome::starter();
        let settings = TestSettings::new();
        let mut base = Brain::starter();
        for _ in 0..8 {
            base.mutate(&mut rng, &settings, &genome, &MutationFactor::default());
        }
        // 13 clones sharing the exact same Arc<BrainTopology> (triggers 8-wide + 4-wide + 1 scalar)
        // plus 2 distinct mutated brains interleaved.
        let mut other = base.clone();
        other.mutate(
            &mut rng,
            &settings,
            &genome,
            &MutationFactor {
                probability_increase: 3.0,
                intensity_increase: 0.5,
            },
        );
        let mut batched: Vec<Brain> = Vec::new();
        for i in 0..15 {
            batched.push(if i == 3 || i == 11 {
                other.clone()
            } else {
                base.clone()
            });
        }
        let mut scalar = batched.clone();
        let period = DEFAULT_BRAIN_PERIOD;
        for step in 0..10 {
            let mut inputs = Vec::with_capacity(15);
            for i in 0..15 {
                let mut inp = BrainInputs::new();
                for (k, &node) in ALL_INPUTS.iter().enumerate() {
                    inp.set(node, ((i * 31 + k * 7 + step * 13) as f32 * 0.17).sin());
                }
                inputs.push(inp);
            }
            let mut refs: Vec<&mut Brain> = batched.iter_mut().collect();
            let mut batch_out = vec![BrainOutputs::default(); 15];
            Brain::step_batch(&mut refs, &inputs, period, &mut batch_out);
            for i in 0..15 {
                let scalar_out = scalar[i].step(&inputs[i], period);
                assert_eq!(
                    batch_out[i].values().map(f32::to_bits),
                    scalar_out.values().map(f32::to_bits),
                    "step {step} lane {i} outputs differ"
                );
                assert_eq!(
                    batched[i], scalar[i],
                    "step {step} lane {i} runtime differs"
                );
            }
        }
    }

    #[test]
    fn timing_report_for_starter_and_grown_brain() {
        use std::time::Instant;
        let period = 2.0f32 / 30.0;
        let inputs = BrainInputs::new();
        let mut starter = Brain::starter();
        let iterations = 200_000_u32;
        let start = Instant::now();
        for _ in 0..iterations {
            let _ = starter.step(&inputs, period);
        }
        let elapsed = start.elapsed();
        let ns_per_step = elapsed.as_nanos() as f64 / f64::from(iterations);
        println!(
            "brain step timing: starter (48 nodes/3 synapses) = {ns_per_step:.1} ns/step \
             ({:.2} M steps/s)",
            1_000.0 / ns_per_step
        );

        // Grow a ~50-node brain via mutation, then time it.
        let settings = TestSettings::new();
        let genome = Genome::starter();
        let factor = MutationFactor {
            probability_increase: 200.0,
            intensity_increase: 0.2,
        };
        let mut grown = Brain::starter();
        let mut rng = Rng::from_seed(7);
        while grown.node_count() < 64 {
            grown.mutate(&mut rng, &settings, &genome, &factor);
        }
        let iterations = 20_000_u32;
        let start = Instant::now();
        for _ in 0..iterations {
            let _ = grown.step(&inputs, period);
        }
        let elapsed = start.elapsed();
        let ns_per_step = elapsed.as_nanos() as f64 / f64::from(iterations);
        println!(
            "brain step timing: grown ({} nodes/{} synapses, {} hidden) = {ns_per_step:.1} ns/step \
             ({:.2} M steps/s)",
            grown.node_count(),
            grown.synapse_count(),
            grown.hidden_count(),
            1_000.0 / ns_per_step
        );
    }

    #[test]
    fn step_batch_is_bit_identical_to_serial() {
        let settings = TestSettings::new();
        let mut rng = Rng::from_seed(0x5EED_0042);
        let mut brains: Vec<Brain> = Vec::new();
        for index in 0..32_usize {
            let mut brain = Brain::starter();
            for _ in 0..(index % 7) {
                brain.mutate(
                    &mut rng,
                    &settings,
                    &Genome::starter(),
                    &MutationFactor::default(),
                );
            }
            brains.push(brain);
        }
        let mut inputs: Vec<BrainInputs> = Vec::new();
        for _ in 0..brains.len() {
            let mut brain_inputs = BrainInputs::new();
            brain_inputs.set(Input::EnergyRatio, rng.f32_range(0.0, 1.0));
            brain_inputs.set(Input::Fullness, rng.f32_range(0.0, 1.0));
            brain_inputs.set(Input::PlantAngle, rng.f32_range(-1.0, 1.0));
            brain_inputs.set(Input::PlantCloseness, rng.f32_range(0.0, 1.0));
            brain_inputs.set(Input::TimeAlive, rng.f32_range(0.0, 500.0));
            inputs.push(brain_inputs);
        }

        let mut serial = brains.clone();
        let serial_outputs: Vec<BrainOutputs> = serial
            .iter_mut()
            .zip(&inputs)
            .map(|(brain, brain_inputs)| brain.step(brain_inputs, 1.0 / 15.0))
            .collect();

        let count = brains.len();
        let mut brain_refs: Vec<&mut Brain> = brains.iter_mut().collect();
        let mut batch_outputs = vec![BrainOutputs::default(); count];
        Brain::step_batch(&mut brain_refs, &inputs, 1.0 / 15.0, &mut batch_outputs);

        for (serial_out, batch_out) in serial_outputs.iter().zip(&batch_outputs) {
            for output in ALL_OUTPUTS {
                assert_eq!(
                    serial_out.get(output).to_bits(),
                    batch_out.get(output).to_bits(),
                    "output {output:?} differs between serial and batch step"
                );
            }
        }
        assert_eq!(
            serial, brains,
            "brain runtime state differs after batch step"
        );
    }

    #[test]
    fn mutate_neurons_subtracts_add_chance_before_removal_check() {
        // Case 1: normalized settings with neuron_remove_chance <= neuron_add_chance / 2.
        // Vanilla 0.6.3.1 subtracted neuron_remove_chance twice, giving 0% removal;
        // the fixed partition must trigger removal at ~5%.
        let mut settings = TestSettings::new();
        settings.brain.neuron_default_chance = 0.75;
        settings.brain.neuron_change_chance = 0.10;
        settings.brain.neuron_add_chance = 0.10;
        settings.brain.neuron_remove_chance = 0.05;

        let base = starter_with_hidden(NodeType::TanH, 0.0, &[(0, 1.0)], &[(0, 1.0)]);
        let mut rng = Rng::from_seed(0xBAD_C0DE);
        let trials = 10_000_usize;
        let mut removals = 0_usize;
        let mut split_disabled = Vec::new();
        for _ in 0..trials {
            let mut brain = base.clone();
            split_disabled.clear();
            brain.mutate_neurons(&mut rng, &settings, 0.05, 0.75, &mut split_disabled);
            if brain.hidden_count() < base.hidden_count() {
                removals += 1;
            }
        }
        let rate = removals as f64 / trials as f64;
        assert!(
            (0.035..=0.065).contains(&rate),
            "expected ~5% neuron removal rate, got {:.4} ({removals}/{trials})",
            rate
        );

        // Case 2: unnormalized settings with sum < 1.0 and neuron_remove_chance == 0.0.
        // Keeping the final `if u < s.neuron_remove_chance()` guard ensures no removal occurs.
        settings.brain.neuron_default_chance = 0.50;
        settings.brain.neuron_change_chance = 0.10;
        settings.brain.neuron_add_chance = 0.10;
        settings.brain.neuron_remove_chance = 0.0;

        let mut removals_when_zero = 0_usize;
        for _ in 0..2_000 {
            let mut brain = base.clone();
            split_disabled.clear();
            brain.mutate_neurons(&mut rng, &settings, 0.05, 0.75, &mut split_disabled);
            if brain.hidden_count() < base.hidden_count() {
                removals_when_zero += 1;
            }
        }
        assert_eq!(
            removals_when_zero, 0,
            "neuron_remove_chance == 0.0 must never remove neurons even when chances sum < 1.0"
        );
    }
}

#[cfg(test)]
mod eval_order_tests {
    use super::super::*;

    fn node(index: usize, kind: NodeType) -> NodeRecord {
        NodeRecord {
            node_type: kind,
            index: index as u32,
            innovation: index as i64 + 1,
            desc: None,
            base_activation: 0.0,
            value: 10.0 + index as f32,
            last_input: 20.0 + index as f32,
            last_output: 30.0 + index as f32,
        }
    }

    fn hidden_fixture() -> (Vec<NodeRecord>, Vec<SynapseRecord>) {
        let mut nodes = Vec::with_capacity(51);
        for index in 0..N_INPUTS {
            nodes.push(node(index, NodeType::Input));
        }
        for index in N_INPUTS..N_INPUTS + N_OUTPUTS {
            nodes.push(node(index, NodeType::Sigmoid));
        }
        nodes.push(node(48, NodeType::Linear));
        nodes.push(node(49, NodeType::TanH));
        nodes.push(node(50, NodeType::Sigmoid));

        let synapses = vec![
            SynapseRecord {
                innovation: 1_001,
                node_in: 0,
                node_out: 50,
                weight: 1.0,
                enabled: true,
            },
            SynapseRecord {
                innovation: 1_002,
                node_in: 1,
                node_out: 34,
                weight: 1.0,
                enabled: true,
            },
            SynapseRecord {
                innovation: 1_003,
                node_in: 50,
                node_out: 49,
                weight: 1.0,
                enabled: true,
            },
            SynapseRecord {
                innovation: 1_004,
                node_in: 49,
                node_out: 34,
                weight: 1.0,
                enabled: true,
            },
            SynapseRecord {
                innovation: 1_005,
                node_in: 48,
                node_out: 50,
                weight: 1.0,
                enabled: true,
            },
            // Disabled: counts for floating-node repair (game NIn/NOut include
            // disabled synapses) but must not create a CSR target.
            SynapseRecord {
                innovation: 1_006,
                node_in: 2,
                node_out: 48,
                weight: 1.0,
                enabled: false,
            },
        ];
        (nodes, synapses)
    }

    /// The game's `ComputeProcessingStructure` orders `brainTargets` by the
    /// **first appearance of the destination in the saved synapse array**
    /// (`NEATBrain.cs:509-531`), not by node index, innovation or a topological
    /// sort. Incoming links inside a target keep ascending synapse-array order.
    /// Loading must therefore preserve the `.bb8` node and synapse array order.
    #[test]
    fn hidden_node_target_order_is_first_synapse_appearance() {
        let (nodes, synapses) = hidden_fixture();
        let brain = Brain::from_records(&nodes, &synapses).expect("fixture loads");

        // Targets: 50 (synapse 0), 34 (synapse 1), 49 (synapse 2). Node 48 has
        // only a disabled incoming synapse, so it is never a target (game rule).
        let targets: Vec<u32> = brain
            .topo
            .plan_groups
            .iter()
            .map(|g| ((g.dst_off as usize - RUNTIME_NON_INPUT_BASE) / 3 + N_INPUTS) as u32)
            .collect();
        let ranges: Vec<(u32, u32)> = brain
            .topo
            .plan_groups
            .iter()
            .map(|g| (g.begin, g.end))
            .collect();
        let edge_sources: Vec<u32> = brain
            .topo
            .plan_edges
            .iter()
            .map(|e| {
                let off = e.src_off as usize;
                if off < RUNTIME_NON_INPUT_BASE {
                    (off - N_INPUTS) as u32
                } else {
                    ((off - RUNTIME_NON_INPUT_BASE - 1) / 3 + N_INPUTS) as u32
                }
            })
            .collect();
        let expected_sources: Vec<u32> = [0, 4, 1, 3, 2]
            .iter()
            .map(|&s| brain.topo.syn_in[s])
            .collect();
        assert_eq!(targets, vec![50, 34, 49]);
        assert_eq!(ranges, vec![(0, 2), (2, 4), (4, 5)]);
        assert_eq!(edge_sources, expected_sources);

        // Saved order, not innovation/index order, is what the plan follows.
        let synapse_innovations: Vec<i64> = brain
            .to_synapse_records()
            .iter()
            .map(|synapse| synapse.innovation)
            .collect();
        assert_eq!(
            synapse_innovations,
            synapses
                .iter()
                .map(|synapse| synapse.innovation)
                .collect::<Vec<_>>()
        );
    }

    /// Load preserves all saved `Value`/`LastInput`/`LastOutput` state
    /// (`SaveSystem.LoadBibite` -> `SerializationHelper.DeserializeObject` then
    /// `ResumeBrain`, which only recomputes degrees/targets and does not
    /// re-execute neurons when there is no floating hidden node).
    #[test]
    fn from_records_preserves_game_runtime_state() {
        let (nodes, synapses) = hidden_fixture();
        let brain = Brain::from_records(&nodes, &synapses).expect("fixture loads");
        let records = brain.to_node_records();
        for (index, record) in records.iter().enumerate() {
            assert_eq!(record.value, nodes[index].value);
            assert_eq!(record.last_input, nodes[index].last_input);
            assert_eq!(record.last_output, nodes[index].last_output);
        }
        assert_eq!(brain.node_count(), 51);
        assert_eq!(brain.hidden_count(), 3);
    }

    /// `ComputeActiveNeurons` clamps SoftLatch bias to [0.1, 100] on load
    /// (`NEATBrain.cs:475-478`); other node types are left untouched.
    #[test]
    fn load_clamps_soft_latch_bias_only() {
        let (mut nodes, synapses) = hidden_fixture();
        let hidden: Vec<usize> = (FIRST_HIDDEN..nodes.len()).collect();
        nodes[hidden[0]].node_type = NodeType::SoftLatch;
        nodes[hidden[0]].base_activation = 1000.0;
        nodes[hidden[1]].node_type = NodeType::SoftLatch;
        nodes[hidden[1]].base_activation = -3.0;
        nodes[hidden[2]].node_type = NodeType::Sigmoid;
        nodes[hidden[2]].base_activation = 1000.0;
        let brain = Brain::from_records(&nodes, &synapses).expect("fixture loads");
        let records = brain.to_node_records();
        assert_eq!(records[hidden[0]].base_activation, 100.0);
        assert_eq!(records[hidden[1]].base_activation, 0.1);
        assert_eq!(records[hidden[2]].base_activation, 1000.0);
    }

    /// The editor's brain is stored as it is edited: the repair of `from_records` (a hidden node without a connection in or out
    /// goes, a soft latch's bias is clamped to 0.1 ..= 100) is not applied by `from_records_unrepaired`.
    #[test]
    fn unrepaired_records_keep_a_floating_node_and_a_large_soft_latch_bias() {
        let (mut nodes, mut synapses) = hidden_fixture();
        // Nothing comes into node 48 any more.
        synapses.retain(|synapse| synapse.innovation != 1_006);
        nodes[49].node_type = NodeType::SoftLatch;
        nodes[49].base_activation = 1000.0;

        let repaired = Brain::from_records(&nodes, &synapses).expect("fixture loads");
        assert_eq!(repaired.node_count(), 50, "the floating node is removed");
        assert_eq!(repaired.to_node_records()[48].base_activation, 100.0);

        let raw = Brain::from_records_unrepaired(&nodes, &synapses).expect("fixture loads");
        assert_eq!(raw.node_count(), 51);
        assert_eq!(raw.to_node_records()[49].base_activation, 1000.0);
        assert_eq!(raw.to_synapse_records().len(), synapses.len());
    }

    /// Template construction is the only game path that executes neurons on
    /// load (`FinalizeEditing`, `NEATBrain.cs:453-460`, index order); it must
    /// remain distinct from the live-save path above.
    #[test]
    fn template_records_still_initialize_states() {
        let (nodes, synapses) = hidden_fixture();
        let brain = Brain::from_template_records(&nodes, &synapses, DEFAULT_BRAIN_PERIOD)
            .expect("fixture loads");
        let records = brain.to_node_records();
        // Inputs are not executed by game FinalizeEditing; outputs/hidden are.
        assert_eq!(records[33].value, 0.5);
        assert!(records[48].value.is_finite());
        assert_ne!(records[48].last_input, nodes[48].last_input);
    }
}

#[cfg(test)]
mod feeding_diagnostic {
    use super::super::*;
    use crate::body::{BibiteSpawn, SpawnVitals};
    use crate::genome::GenomeMeta;
    use crate::ids::BibiteId;
    use crate::ids::PelletId;
    use crate::math::Vec2;
    use crate::settings::SimSettings;
    use crate::world::{ScenarioData, World};

    fn world(seed: u64) -> World {
        let mut settings = SimSettings::game_defaults();
        settings.independents.virgin_spawn_rate = 0.0;
        let mut world = World::new(settings, ScenarioData::with_default_zone_group(), seed)
            .expect("diagnostic world");
        let _ = world.seed_scenario_world();
        world
    }

    fn spawn_runtime(world: &mut World, brain: Brain, pos: Vec2) -> BibiteId {
        let spawn = BibiteSpawn {
            pos,
            rot: 0.0,
            vel: Vec2::ZERO,
            ang_vel: 0.0,
            genome: Genome::starter(),
            meta: GenomeMeta::default(),
            brain,
            vitals: SpawnVitals::Adult,
            energy: None,
            health: None,
        };
        let id = world.bibites.spawn(spawn).expect("spawn runtime bibite");
        world.register_bibite(id);

        id
    }

    fn first_pellet(world: &World) -> PelletId {
        world.pellets.ids().next().expect("scenario plant pellet")
    }

    fn snapshot(world: &mut World, id: BibiteId, pellet: PelletId) -> String {
        let Some((record, motion)) = world.bibites.get_with_motion(id) else {
            return "MISSING BIBITE".to_string();
        };
        let mut inputs = BrainInputs::new();
        inputs.write_internal(record);
        inputs.write_world_senses(&record.senses);
        let outputs: Vec<String> = ALL_OUTPUTS
            .iter()
            .map(|output| {
                format!(
                    "{}={:.4}",
                    output.name(),
                    record.brain.output_value(*output)
                )
            })
            .collect();
        let amount = world
            .pellets
            .get(pellet)
            .map_or(f32::NAN, |view| view.amount);
        format!(
            "pos=({:.3},{:.3}) rot={:.3} ready={} born={} energy={:.2} space={:.4} mouth_open={:.4} can_swallow={} pellet={:.3} \
             plant_in=closeness {:.4} angle {:.4} n {:.4} held_in={} n_in_mouth={} bite={:.3} \
             desire_eat={:.3} desire_grab={:.3} contacts={} held={} outputs[{}]",
            motion.pos.x,
            motion.pos.y,
            motion.rot,
            record.is_ready,
            record.born,
            record.body.energy.amount,
            record.stomach.available_space(),
            record.mouth.mouth_opening,
            record.mouth.can_swallow,
            amount,
            inputs.get(Input::PlantCloseness),
            inputs.get(Input::PlantAngle),
            inputs.get(Input::NPlants),
            inputs.get(Input::Fullness),
            record.mouth.n_in_mouth,
            record.mouth.bite_progress,
            record.mouth.desire_eat,
            record.mouth.desire_grab,
            record.n_mouth_targets,
            record.n_held_targets,
            outputs.join(","),
        )
    }

    /// Diagnostic for task-85/87: never-created-vs-loaded feeding.
    #[test]
    #[ignore = "task-87 diagnostic: run with --ignored --nocapture"]
    fn template_vs_loaded_feeding_probe() {
        // Use a scenario-grown plant pellet (the bug is in scenario feeding);
        // place the bibite 5 u behind it, facing +x.
        let template_seed_world = world(0xF00D);
        let plant = first_pellet(&template_seed_world);
        let plant_pos = template_seed_world
            .pellets
            .pos(plant)
            .expect("pellet position");
        let spawn_pos = plant_pos - Vec2::new(0.0, 5.0);
        drop(template_seed_world);

        // (a) runtime/template path: brain built from template records (the
        // scenario spawner path), then spawned through `BibiteStore::spawn`.
        let template_brain = {
            let starter = Brain::starter();
            Brain::from_template_records(
                &starter.to_node_records(),
                &starter.to_synapse_records(),
                DEFAULT_BRAIN_PERIOD,
            )
            .expect("template brain")
        };
        let mut template_world = world(0xF00D);
        let template_id = spawn_runtime(&mut template_world, template_brain, spawn_pos);
        let template_pellet = first_pellet(&template_world);

        // (b) save-loaded path for the same genome/brain: round-trip the
        // runtime record through BibiteSave and `spawn_loaded_bibite`.
        let mut source_world = world(0xF00D);
        let source_brain = {
            let starter = Brain::starter();
            Brain::from_records(&starter.to_node_records(), &starter.to_synapse_records())
                .expect("saved brain")
        };
        let source_id = spawn_runtime(&mut source_world, source_brain, spawn_pos);
        let save = source_world
            .bibites
            .to_save(source_id)
            .expect("serialize runtime bibite");
        let mut loaded_world = world(0xF00D);
        let loaded_id = loaded_world
            .spawn_loaded_bibite(save)
            .expect("load saved bibite");
        let loaded_pellet = first_pellet(&loaded_world);

        println!("=== task-87 feeding probe: runtime/template vs save-loaded ===");
        println!("template id {:?}, loaded id {:?}", template_id, loaded_id);
        for tick in 0..=1000_u64 {
            if matches!(tick, 0 | 10 | 25 | 50 | 100 | 200 | 400 | 600 | 800 | 1000) {
                println!("\n-- tick {tick} --");
                println!(
                    "template: {}",
                    snapshot(&mut template_world, template_id, template_pellet)
                );
                println!(
                    "loaded  : {}",
                    snapshot(&mut loaded_world, loaded_id, loaded_pellet)
                );
            }
            template_world.tick();
            loaded_world.tick();
        }
        println!(
            "\nfinal template: {}",
            snapshot(&mut template_world, template_id, template_pellet)
        );
        println!(
            "final loaded  : {}",
            snapshot(&mut loaded_world, loaded_id, loaded_pellet)
        );
    }
}

#[cfg(test)]
mod brain_checkpoint_tests {
    use super::super::*;

    fn with_inputs() -> BrainInputs {
        let mut inputs = BrainInputs::new();
        inputs.set(Input::EnergyRatio, 0.75);
        inputs.set(Input::PlantCloseness, 0.5);
        inputs.set(Input::PlantAngle, -0.25);
        inputs.set(Input::Maturity, 1.2);
        inputs
    }

    #[test]
    fn capture_encode_decode_restore_roundtrip_and_step_equality() {
        let mut original = Brain::starter();
        // Seed plausible runtime state and exercise all three arrays.
        for i in 0..original.node_count() {
            original.set_node_state(
                i,
                NodeRuntimeState {
                    value: i as f32 * 0.125,
                    last_output: i as f32 * 0.25,
                    last_input: i as f32 * -0.5,
                },
            );
        }
        original.set_innovations(1234, 5678);
        Arc::make_mut(&mut original.topo).plan_dirty = false;
        let checkpoint = original.capture_checkpoint();
        let bytes = checkpoint.encode();
        let decoded = BrainCheckpoint::decode(&bytes).expect("decode");
        assert_eq!(decoded, checkpoint);
        assert_eq!(decoded.encode(), bytes);

        let mut restored = original.clone();
        restored.runtime.fill(9.0);
        restored.restore_checkpoint(decoded).expect("restore");
        assert_eq!(restored, original);

        let inputs = with_inputs();
        let period = DEFAULT_BRAIN_PERIOD;
        let mut a = original.clone();
        let mut b = restored;
        let out_a = a.step(&inputs, period);
        let out_b = b.step(&inputs, period);
        for (x, y) in out_a.values().iter().zip(out_b.values()) {
            assert_eq!(x.to_bits(), y.to_bits(), "output bits differ");
        }
        assert_eq!(a.to_node_records(), b.to_node_records());
        assert_eq!(a.to_synapse_records(), b.to_synapse_records());
    }

    #[test]
    fn restore_rejects_wrong_topology_and_does_not_mutate() {
        let original = Brain::starter();
        let before = original.capture_checkpoint();
        let mut checkpoint = before.clone();
        checkpoint.node_count += 1;
        let mut brain = original.clone();
        assert!(brain.restore_checkpoint(checkpoint.clone()).is_err());
        assert_eq!(brain.capture_checkpoint(), before);
        checkpoint = before.clone();
        checkpoint.topology_hash ^= 1;
        assert!(brain.restore_checkpoint(checkpoint).is_err());
        assert_eq!(brain.capture_checkpoint(), before);
    }

    #[test]
    fn plan_dirty_flag_is_preserved_and_step_still_rebuilds() {
        let mut original = Brain::starter();
        let topo = Arc::make_mut(&mut original.topo);
        topo.plan_dirty = true;
        topo.herding_enabled = false;
        let checkpoint = original.capture_checkpoint();
        let decoded = BrainCheckpoint::decode(&checkpoint.encode()).expect("decode");
        assert!(decoded.plan_dirty);
        assert!(!decoded.herding_enabled);
        let mut restored = Brain::starter();
        restored.restore_checkpoint(decoded).expect("restore");
        assert!(restored.plan_dirty());
        assert!(!restored.herding_enabled());
        let out = restored.step(&with_inputs(), DEFAULT_BRAIN_PERIOD);
        assert!(out.values().iter().all(|value| value.is_finite()));
        assert!(!restored.plan_dirty());
    }

    #[test]
    fn decode_rejects_malformed_checkpoints() {
        let bytes = Brain::starter().capture_checkpoint().encode();
        let mut bad = bytes.clone();
        bad[0] ^= 0xFF;
        assert!(BrainCheckpoint::decode(&bad).is_err());
        for cut in 0..bytes.len() {
            assert!(BrainCheckpoint::decode(&bytes[..cut]).is_err(), "cut {cut}");
        }
        let mut trailing = bytes.clone();
        trailing.push(0);
        assert!(BrainCheckpoint::decode(&trailing).is_err());
        let mut bad = bytes.clone();
        let len = bad.len();
        bad[len - 1] ^= 1;
        assert!(BrainCheckpoint::decode(&bad).is_err());
        // Oversized declared node count (header/payload parse) must fail, not allocate.
        let mut oversized = bytes.clone();
        let payload_start = 16 + 8; // magic/version/flags/len + topology header position
        if oversized.len() > payload_start + 8 {
            oversized[payload_start..payload_start + 4].copy_from_slice(&u32::MAX.to_le_bytes());
            assert!(BrainCheckpoint::decode(&oversized).is_err());
        }
    }
}

#[cfg(test)]
mod brain_checkpoint_grown_tests {
    use super::super::*;

    fn grown_brain() -> Brain {
        let starter = Brain::starter();
        let mut nodes = starter.to_node_records();
        // Two extra hidden nodes: 48 is fed by input 0 and feeds 49; 49 feeds
        // output 33. Both have in/out degree, so no floating-node repair.
        nodes.push(NodeRecord {
            node_type: NodeType::TanH,
            index: 48,
            innovation: 100,
            desc: None,
            base_activation: 0.1,
            value: 0.0,
            last_input: 0.0,
            last_output: 0.0,
        });
        nodes.push(NodeRecord {
            node_type: NodeType::Sigmoid,
            index: 49,
            innovation: 101,
            desc: None,
            base_activation: -0.2,
            value: 0.0,
            last_input: 0.0,
            last_output: 0.0,
        });
        let mut synapses = starter.to_synapse_records();
        synapses.push(SynapseRecord {
            innovation: 1000,
            node_in: 0,
            node_out: 48,
            weight: 0.75,
            enabled: true,
        });
        synapses.push(SynapseRecord {
            innovation: 1001,
            node_in: 48,
            node_out: 49,
            weight: -0.5,
            enabled: true,
        });
        synapses.push(SynapseRecord {
            innovation: 1002,
            node_in: 49,
            node_out: 33,
            weight: 0.25,
            enabled: true,
        });
        let mut brain = Brain::from_records(&nodes, &synapses).expect("grown brain");
        for i in 0..brain.node_count() {
            brain.set_node_state(
                i,
                NodeRuntimeState {
                    value: (i as f32).sin(),
                    last_output: (i as f32).cos(),
                    last_input: (i as f32) * 0.01,
                },
            );
        }
        brain.set_innovations(555, 777);
        brain
    }

    #[test]
    fn grown_brain_roundtrip_and_step_outputs_bit_equal() {
        let original = grown_brain();
        assert!(original.hidden_count() >= 2);
        let checkpoint = original.capture_checkpoint();
        let decoded = BrainCheckpoint::decode(&checkpoint.encode()).expect("decode");
        assert_eq!(decoded, checkpoint);
        let mut restored = grown_brain();
        restored.runtime.fill(123.0);
        restored.restore_checkpoint(decoded).expect("restore");
        assert_eq!(restored, original);

        let mut inputs = BrainInputs::new();
        inputs.set(Input::EnergyRatio, 0.4);
        inputs.set(Input::PlantCloseness, 0.9);
        inputs.set(Input::PlantAngle, 0.2);
        inputs.set(Input::Speed, 1.5);
        let period = DEFAULT_BRAIN_PERIOD;
        let mut a = original.clone();
        let mut b = restored;
        let out_a = a.step(&inputs, period);
        let out_b = b.step(&inputs, period);
        for (x, y) in out_a.values().iter().zip(out_b.values()) {
            assert_eq!(x.to_bits(), y.to_bits(), "grown output bits differ");
        }
        assert_eq!(a.to_node_records(), b.to_node_records());
        // Second step (plan clean path) also exact.
        let out_a = a.step(&inputs, period);
        let out_b = b.step(&inputs, period);
        for (x, y) in out_a.values().iter().zip(out_b.values()) {
            assert_eq!(x.to_bits(), y.to_bits(), "grown second-step bits differ");
        }
    }
    #[test]
    fn differences_expose_template_indices_and_match_distance() {
        let template = Brain::starter();
        let empty = template.differences(&template);
        assert_eq!(empty.total_distance(), 0.0);
        assert!(empty.connection_deltas.is_empty());
        assert!(empty.activation_deltas.is_empty());

        let mut nodes = template.to_node_records();
        nodes[39].base_activation += 0.5;
        let mut synapses = template.to_synapse_records();
        let first_innovation = synapses[0].innovation;
        synapses[0].weight += 1.0;
        synapses[0].enabled = !synapses[0].enabled;
        let individual = Brain::from_records(&nodes, &synapses).expect("valid brain");
        let diff = template.differences(&individual);
        assert!(
            diff.activation_deltas
                .iter()
                .any(|d| d.template_index == 39)
        );
        assert!(diff.connection_deltas.iter().any(|d| d.template_index == 0));
        assert!(diff.toggled.contains(&first_innovation));
        assert!((diff.total_distance() - template.distance(&individual, &())).abs() < 1e-5);
    }
}

#[cfg(test)]
mod brain_graph_view_tests {
    use super::super::*;

    #[test]
    fn graph_view_exposes_nodes_synapses_and_outputs() {
        let brain = Brain::starter();
        let view = brain.graph_view();
        assert_eq!(view.nodes.len(), brain.node_count());
        assert_eq!(view.synapses.len(), brain.synapse_count());
        assert_eq!(view.outputs, brain.output_values_copy());
        assert_eq!(view.nodes[0].label, "EnergyRatio");
        assert_eq!(view.nodes[33].label, "Accelerate");
        assert_eq!(view.nodes[33].node_type, NodeType::TanH);
        assert_eq!(view.synapses[0].node_in as u32, 3);
        assert_eq!(view.synapses[0].node_out as u32, 39);
        assert!(view.synapses[0].enabled);
        // The view is a copy: mutating the brain afterwards does not change it.
        let before = view.nodes[33].value;
        let mut brain = brain;
        brain.set_output_value(Output::Accelerate, before + 0.25);
        assert_eq!(view.nodes[33].value, before);
    }
}

#[cfg(test)]
mod editor_api_tests {
    use super::super::*;

    #[test]
    fn editor_add_edit_and_remove_graph_parts() {
        let mut brain = Brain::starter();
        let base_nodes = brain.node_count();
        let base_synapses = brain.synapse_count();
        let hidden = brain
            .add_hidden_node(NodeType::TanH, Some("Editor hidden"))
            .expect("hidden node");
        assert_eq!(hidden, base_nodes);
        assert_eq!(brain.node_count(), base_nodes + 1);
        assert_eq!(brain.node_desc(hidden), Some("Editor hidden"));
        assert_eq!(brain.node_type(hidden), Some(NodeType::TanH));
        let draft = brain.validate_editor();
        assert!(
            draft.is_valid(),
            "disconnected hidden nodes are allowed: {draft:?}"
        );
        assert_eq!(draft.floating_hidden, vec![hidden]);

        let input_to_hidden = brain
            .add_synapse_connection(0, hidden, 0.5, true)
            .expect("input -> hidden");
        let hidden_to_output = brain
            .add_synapse_connection(hidden, FIRST_OUTPUT, 0.25, true)
            .expect("hidden -> output");
        assert!(brain.validate_editor().floating_hidden.is_empty());
        assert_eq!(brain.synapse_count(), base_synapses + 2);
        assert!(brain.set_synapse_weight(input_to_hidden, 2.0));
        assert!(brain.set_synapse_enabled(hidden_to_output, false));
        assert!(brain.set_node_bias_at(hidden, 0.75));
        assert!(brain.set_hidden_node_type(hidden, NodeType::Linear));
        assert!(brain.set_hidden_node_label(hidden, "Renamed"));
        assert_eq!(brain.node_desc(hidden), Some("Renamed"));

        // Duplicate endpoints, self connections, output sources and input
        // destinations are rejected.
        assert!(brain.add_synapse_connection(0, hidden, 1.0, true).is_none());
        assert!(brain.add_synapse_connection(0, 0, 1.0, true).is_none());
        assert!(
            brain
                .add_synapse_connection(FIRST_OUTPUT, hidden, 1.0, true)
                .is_none()
        );
        assert!(brain.add_synapse_connection(hidden, 0, 1.0, true).is_none());

        let mut inputs = BrainInputs::new();
        inputs.set(Input::EnergyRatio, 1.0);
        brain.step(&inputs, 0.5);

        assert!(brain.remove_synapse_at(hidden_to_output));
        assert_eq!(brain.synapse_count(), base_synapses + 1);
        assert!(brain.remove_hidden_node(hidden));
        assert_eq!(brain.node_count(), base_nodes);
        assert_eq!(brain.synapse_count(), base_synapses);
        assert!(!brain.remove_hidden_node(hidden));
        assert!(!brain.remove_synapse_at(999));
    }

    #[test]
    fn add_synapse_can_select_phero3_heading_and_all_inputs() {
        let base_nodes = Brain::starter().to_node_records();
        let mut rng = Rng::from_seed(0x0028_0001);
        let mut counts = [0u32; N_INPUTS];
        for _ in 0..3_300 {
            let mut brain = Brain::from_records(&base_nodes, &[]).expect("empty brain");
            brain.add_synapse(&mut rng);
            assert_eq!(brain.synapse_count(), 1);
            let node_in = brain.to_synapse_records()[0].node_in as usize;
            assert!(node_in < N_INPUTS, "unexpected input index {node_in}");
            counts[node_in] += 1;
        }
        let phero3_heading = Input::Phero3Heading as usize;
        assert_eq!(phero3_heading, 32);
        assert!(
            counts[phero3_heading] >= 50,
            "Phero3Heading (index 32) should be selected ~100 times in 3300 draws, got {}",
            counts[phero3_heading]
        );
        for (idx, &count) in counts.iter().enumerate() {
            assert!(count > 0, "input {idx} was never selected");
        }
    }
}
