use super::*;

// ---------------------------------------------------------------------------
// Checkpoint byte codec (world snapshot extensions 0x0101 / 0x0102)
// ---------------------------------------------------------------------------

pub(super) mod checkpoint_codec {
    use super::*;
    use crate::brain::{Brain, NodeRecord, NodeType, SynapseRecord};

    const MAX_RECORDS: u32 = 1_000_000;
    const MAX_STRING: u32 = 1 << 20;
    const MAX_NODES: u32 = 1 << 20;
    const MAX_SYNAPSES: u32 = 1 << 22;

    fn bad(message: &str) -> crate::error::Error {
        crate::error::Error::invalid_data(format!("checkpoint: {message}"))
    }

    struct CkptW {
        out: Vec<u8>,
    }

    impl CkptW {
        fn new() -> Self {
            Self { out: Vec::new() }
        }
        fn u8(&mut self, value: u8) {
            self.out.push(value);
        }
        fn u32(&mut self, value: u32) {
            self.out.extend_from_slice(&value.to_le_bytes());
        }
        fn i64(&mut self, value: i64) {
            self.out.extend_from_slice(&value.to_le_bytes());
        }
        fn u64(&mut self, value: u64) {
            self.out.extend_from_slice(&value.to_le_bytes());
        }
        fn f32(&mut self, value: f32) {
            self.u32(value.to_bits());
        }
        fn f64(&mut self, value: f64) {
            self.i64(value.to_bits() as i64);
        }
        fn bool(&mut self, value: bool) {
            self.u8(u8::from(value));
        }
        fn len(&mut self, len: usize) {
            self.u32(len as u32);
        }
        fn string(&mut self, value: &str) {
            self.len(value.len());
            self.out.extend_from_slice(value.as_bytes());
        }
        fn opt_string(&mut self, value: Option<&str>) {
            match value {
                Some(value) => {
                    self.u8(1);
                    self.string(value);
                }
                None => self.u8(0),
            }
        }
        fn vec2(&mut self, value: Vec2) {
            self.f32(value.x);
            self.f32(value.y);
        }
        fn id(&mut self, value: BibiteId) {
            let handle = value.handle();
            self.u32(handle.slot());
            self.u32(handle.generation());
        }
        fn opt_id(&mut self, value: Option<BibiteId>) {
            match value {
                Some(value) => {
                    self.u8(1);
                    self.id(value);
                }
                None => self.u8(0),
            }
        }
    }

    struct CkptR<'a> {
        data: &'a [u8],
        at: usize,
    }

    impl<'a> CkptR<'a> {
        fn new(data: &'a [u8]) -> Self {
            Self { data, at: 0 }
        }
        fn take(&mut self, len: usize) -> crate::error::Result<&'a [u8]> {
            let end = self.at.checked_add(len).ok_or_else(|| bad("truncated"))?;
            if end > self.data.len() {
                return Err(bad("truncated"));
            }
            let slice = &self.data[self.at..end];
            self.at = end;
            Ok(slice)
        }
        fn u8(&mut self) -> crate::error::Result<u8> {
            Ok(self.take(1)?[0])
        }
        fn u32(&mut self) -> crate::error::Result<u32> {
            let b = self.take(4)?;
            Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        }
        fn i64(&mut self) -> crate::error::Result<i64> {
            let b = self.take(8)?;
            let mut v = [0u8; 8];
            v.copy_from_slice(b);
            Ok(i64::from_le_bytes(v))
        }
        fn u64(&mut self) -> crate::error::Result<u64> {
            let b = self.take(8)?;
            let mut v = [0u8; 8];
            v.copy_from_slice(b);
            Ok(u64::from_le_bytes(v))
        }
        fn f32(&mut self) -> crate::error::Result<f32> {
            Ok(f32::from_bits(self.u32()?))
        }
        fn f64(&mut self) -> crate::error::Result<f64> {
            Ok(f64::from_bits(self.i64()? as u64))
        }
        fn bool(&mut self) -> crate::error::Result<bool> {
            match self.u8()? {
                0 => Ok(false),
                1 => Ok(true),
                value => Err(bad(&format!("invalid bool {value} at {}", self.at))),
            }
        }
        fn len(&mut self, max: u32) -> crate::error::Result<usize> {
            let len = self.u32()?;
            if len > max {
                return Err(bad("length limit exceeded"));
            }
            Ok(len as usize)
        }
        fn string(&mut self) -> crate::error::Result<String> {
            let len = self.len(MAX_STRING)?;
            let bytes = self.take(len)?;
            String::from_utf8(bytes.to_vec()).map_err(|_| bad("invalid UTF-8"))
        }
        fn opt_string(&mut self) -> crate::error::Result<Option<String>> {
            match self.u8()? {
                0 => Ok(None),
                1 => Ok(Some(self.string()?)),
                _ => Err(bad("invalid option tag")),
            }
        }
        fn vec2(&mut self) -> crate::error::Result<Vec2> {
            Ok(Vec2::new(self.f32()?, self.f32()?))
        }
        fn id(&mut self) -> crate::error::Result<BibiteId> {
            Ok(BibiteId::from_handle(Handle::new(self.u32()?, self.u32()?)))
        }
        fn opt_id(&mut self) -> crate::error::Result<Option<BibiteId>> {
            match self.u8()? {
                0 => Ok(None),
                1 => Ok(Some(self.id()?)),
                _ => Err(bad("invalid option tag")),
            }
        }
        fn finish(&self) -> crate::error::Result<()> {
            if self.at != self.data.len() {
                return Err(bad("trailing bytes"));
            }
            Ok(())
        }
    }

    fn write_meta(w: &mut CkptW, meta: &GenomeMeta) {
        w.u32(meta.generation);
        match meta.species {
            Some(species) => {
                w.u8(1);
                w.u32(species.value());
            }
            None => w.u8(0),
        }
        w.opt_string(meta.species_tag.as_deref());
        w.bool(meta.is_mutant);
        w.bool(meta.is_rad);
        w.bool(meta.is_rain);
        w.bool(meta.is_killer);
        w.bool(meta.is_source);
        w.bool(meta.deux_parent);
        w.opt_id(meta.parent1);
        w.opt_id(meta.parent2);
    }

    fn read_meta(r: &mut CkptR<'_>) -> crate::error::Result<GenomeMeta> {
        let generation = r.u32()?;
        let species = match r.u8()? {
            0 => None,
            1 => Some(crate::ids::SpeciesId::new(r.u32()?)),
            _ => return Err(bad("invalid species tag")),
        };
        Ok(GenomeMeta {
            generation,
            species,
            species_tag: r.opt_string()?,
            is_mutant: r.bool()?,
            is_rad: r.bool()?,
            is_rain: r.bool()?,
            is_killer: r.bool()?,
            is_source: r.bool()?,
            deux_parent: r.bool()?,
            parent1: r.opt_id()?,
            parent2: r.opt_id()?,
        })
    }

    fn write_brain(w: &mut CkptW, brain: &Brain) {
        let nodes = brain.to_node_records();
        w.len(nodes.len());
        for node in &nodes {
            w.u8(node.node_type as u8);
            w.u32(node.index);
            w.i64(node.innovation);
            w.opt_string(node.desc.as_deref());
            w.f32(node.base_activation);
            w.f32(node.value);
            w.f32(node.last_input);
            w.f32(node.last_output);
        }
        let synapses = brain.to_synapse_records();
        w.len(synapses.len());
        for synapse in &synapses {
            w.i64(synapse.innovation);
            w.u32(synapse.node_in);
            w.u32(synapse.node_out);
            w.f32(synapse.weight);
            w.bool(synapse.enabled);
        }
        w.i64(brain.node_max_innovation());
        w.i64(brain.connection_max_innovation());
        w.bool(brain.herding_enabled());
    }

    fn read_brain(r: &mut CkptR<'_>) -> crate::error::Result<Brain> {
        let node_count = r.len(MAX_NODES)?;
        let mut nodes = Vec::with_capacity(node_count);
        for _ in 0..node_count {
            let node_type = NodeType::from_u8(r.u8()?).ok_or_else(|| bad("invalid node type"))?;
            nodes.push(NodeRecord {
                node_type,
                index: r.u32()?,
                innovation: r.i64()?,
                desc: r.opt_string()?,
                base_activation: r.f32()?,
                value: r.f32()?,
                last_input: r.f32()?,
                last_output: r.f32()?,
            });
        }
        let synapse_count = r.len(MAX_SYNAPSES)?;
        let mut synapses = Vec::with_capacity(synapse_count);
        for _ in 0..synapse_count {
            synapses.push(SynapseRecord {
                innovation: r.i64()?,
                node_in: r.u32()?,
                node_out: r.u32()?,
                weight: r.f32()?,
                enabled: r.bool()?,
            });
        }
        let node_max = r.i64()?;
        let connection_max = r.i64()?;
        let herding_enabled = r.bool()?;
        let mut brain = Brain::from_records(&nodes, &synapses)
            .map_err(|error| bad(&format!("invalid brain: {error}")))?;
        brain.set_innovations(node_max, connection_max);
        brain.set_herding_enabled(herding_enabled);
        Ok(brain)
    }

    fn write_bibite_save(w: &mut CkptW, save: &BibiteSave) {
        w.vec2(save.pos);
        w.vec2(save.vel);
        w.f32(save.rot);
        w.f32(save.ang_vel);
        for gene in save.genome.genes {
            w.f32(gene);
        }
        write_meta(w, &save.meta);
        write_brain(w, &save.brain);
        for value in [
            save.energy,
            save.health,
            save.d2_size,
            save.attacked_dmg,
            save.total_damage_suffered,
            save.brain_ticks,
            save.vision_lookup,
            save.vision_sensing,
            save.corpse_energy_offset,
            save.growth,
            save.bite_progress,
            save.total_damage_dealt,
            save.murdered_area,
            save.egg_progress,
            save.fat_amount,
            save.phero_progress,
            save.tic_progress,
            save.time_alive,
            save.chrono_time,
            save.total_travel,
        ] {
            w.f32(value);
        }
        w.bool(save.dying);
        w.bool(save.dead);
        w.u32(save.times_attacked);
        for content in &save.stomach {
            w.u8(content.material);
            w.f32(content.amount);
            w.f32(content.average_chunk_amount);
        }
        w.u8(save.n_stomach);
        w.bool(save.attacked_last_frame);
        w.u32(save.bibites_bitten);
        w.u32(save.total_murders);
        w.u32(save.n_eggs_laid);
        w.len(save.children.len());
        for child in &save.children {
            w.id(*child);
        }
        w.u8(save.tic);
    }

    fn read_bibite_save(r: &mut CkptR<'_>) -> crate::error::Result<BibiteSave> {
        let pos = r.vec2()?;
        let vel = r.vec2()?;
        let rot = r.f32()?;
        let ang_vel = r.f32()?;
        let mut genes = [0.0f32; crate::genome::N_GENES];
        for gene in &mut genes {
            *gene = r.f32()?;
        }
        let genome = crate::genome::Genome::from_values(genes);
        let meta = read_meta(r)?;
        let brain = read_brain(r)?;
        let mut floats = [0.0f32; 20];
        for value in &mut floats {
            *value = r.f32()?;
        }
        let dying = r.bool()?;
        let dead = r.bool()?;
        let times_attacked = r.u32()?;
        let mut stomach = [StomachContentSave {
            material: 0,
            amount: 0.0,
            average_chunk_amount: 0.0,
        }; STOMACH_SLOTS];
        for content in &mut stomach {
            content.material = r.u8()?;
            content.amount = r.f32()?;
            content.average_chunk_amount = r.f32()?;
        }
        let n_stomach = r.u8()?;
        if n_stomach as usize > STOMACH_SLOTS {
            return Err(bad("too many stomach slots"));
        }
        let attacked_last_frame = r.bool()?;
        let bibites_bitten = r.u32()?;
        let total_murders = r.u32()?;
        let n_eggs_laid = r.u32()?;
        let child_count = r.len(MAX_RECORDS)?;
        let mut children = Vec::with_capacity(child_count);
        for _ in 0..child_count {
            children.push(r.id()?);
        }
        let tic = r.u8()?;
        Ok(BibiteSave {
            pos,
            vel,
            rot,
            ang_vel,
            genome,
            meta,
            brain,
            energy: floats[0],
            health: floats[1],
            d2_size: floats[2],
            attacked_dmg: floats[3],
            total_damage_suffered: floats[4],
            brain_ticks: floats[5],
            vision_lookup: floats[6],
            vision_sensing: floats[7],
            corpse_energy_offset: floats[8],
            growth: floats[9],
            bite_progress: floats[10],
            total_damage_dealt: floats[11],
            murdered_area: floats[12],
            egg_progress: floats[13],
            fat_amount: floats[14],
            phero_progress: floats[15],
            tic_progress: floats[16],
            time_alive: floats[17],
            chrono_time: floats[18],
            total_travel: floats[19],
            dying,
            dead,
            times_attacked,
            stomach,
            n_stomach,
            attacked_last_frame,
            bibites_bitten,
            total_murders,
            n_eggs_laid,
            children,
            tic,
        })
    }

    fn write_geometry(w: &mut CkptW, geometry: &BodyGeometry) {
        for value in [
            geometry.d2_size,
            geometry.d1_size,
            geometry.base_body_area,
            geometry.body_length,
            geometry.inflate_factor,
            geometry.real_body_area,
            geometry.effective_radius,
            geometry.armor_thickness,
            geometry.internals_radius,
            geometry.base_mass,
            geometry.max_health,
            geometry.max_energy,
        ] {
            w.f32(value);
        }
    }

    fn read_geometry(r: &mut CkptR<'_>) -> crate::error::Result<BodyGeometry> {
        Ok(BodyGeometry {
            d2_size: r.f32()?,
            d1_size: r.f32()?,
            base_body_area: r.f32()?,
            body_length: r.f32()?,
            inflate_factor: r.f32()?,
            real_body_area: r.f32()?,
            effective_radius: r.f32()?,
            armor_thickness: r.f32()?,
            internals_radius: r.f32()?,
            base_mass: r.f32()?,
            max_health: r.f32()?,
            max_energy: r.f32()?,
        })
    }

    fn write_params(w: &mut CkptW, params: &BodyParams) {
        for value in [
            params.metabolic_rate,
            params.metabolic_efficiency,
            params.base_energy_density,
            params.health_energy_ratio,
            params.sum_body_health_energy_ratio,
            params.health_material_density,
        ] {
            w.f32(value);
        }
    }

    fn read_params(r: &mut CkptR<'_>) -> crate::error::Result<BodyParams> {
        Ok(BodyParams {
            metabolic_rate: r.f32()?,
            metabolic_efficiency: r.f32()?,
            base_energy_density: r.f32()?,
            health_energy_ratio: r.f32()?,
            sum_body_health_energy_ratio: r.f32()?,
            health_material_density: r.f32()?,
        })
    }

    fn write_derived(w: &mut CkptW, rigid: &RigidBodyProperties, derived: &BibiteDerived) {
        for value in [
            rigid.mass,
            rigid.inertia,
            rigid.linear_damping,
            rigid.angular_damping,
            derived.d1_size,
            derived.d2_size,
            derived.base_body_area,
            derived.body_length,
            derived.brain_upkeep,
        ] {
            w.f32(value);
        }
    }

    fn read_derived(
        r: &mut CkptR<'_>,
    ) -> crate::error::Result<(RigidBodyProperties, BibiteDerived)> {
        let rigid = RigidBodyProperties {
            mass: r.f32()?,
            inertia: r.f32()?,
            linear_damping: r.f32()?,
            angular_damping: r.f32()?,
        };
        let derived = BibiteDerived {
            d1_size: r.f32()?,
            d2_size: r.f32()?,
            base_body_area: r.f32()?,
            body_length: r.f32()?,
            brain_upkeep: r.f32()?,
        };
        Ok((rigid, derived))
    }

    fn write_collider(w: &mut CkptW, collider: &crate::physics::Collider) {
        match collider.shape {
            crate::physics::Shape::Circle { radius } => {
                w.u8(0);
                w.f32(radius);
            }
            crate::physics::Shape::Capsule {
                half_height,
                radius,
            } => {
                w.u8(1);
                w.f32(half_height);
                w.f32(radius);
            }
            crate::physics::Shape::Box { half_extents } => {
                w.u8(2);
                w.vec2(half_extents);
            }
        }
        w.vec2(collider.offset);
        w.f32(collider.rotation);
        w.bool(collider.is_sensor);
        w.f32(collider.friction);
        w.f32(collider.restitution);
    }

    fn read_collider(r: &mut CkptR<'_>) -> crate::error::Result<crate::physics::Collider> {
        let shape = match r.u8()? {
            0 => crate::physics::Shape::Circle { radius: r.f32()? },
            1 => crate::physics::Shape::Capsule {
                half_height: r.f32()?,
                radius: r.f32()?,
            },
            2 => crate::physics::Shape::Box {
                half_extents: r.vec2()?,
            },
            _ => return Err(bad("invalid collider shape")),
        };
        Ok(crate::physics::Collider {
            shape,
            offset: r.vec2()?,
            rotation: r.f32()?,
            is_sensor: r.bool()?,
            friction: r.f32()?,
            restitution: r.f32()?,
        })
    }

    fn write_growth(w: &mut CkptW, growth: &GrowthState) {
        for value in [
            growth.growth,
            growth.applied_growth,
            growth.progress,
            growth.update_period,
            growth.growth_cost_rate,
        ] {
            w.f32(value);
        }
        w.bool(growth.mature);
        w.bool(growth.growing);
    }

    fn read_growth(r: &mut CkptR<'_>) -> crate::error::Result<GrowthState> {
        Ok(GrowthState {
            growth: r.f32()?,
            applied_growth: r.f32()?,
            progress: r.f32()?,
            update_period: r.f32()?,
            growth_cost_rate: r.f32()?,
            mature: r.bool()?,
            growing: r.bool()?,
        })
    }

    fn write_clock(w: &mut CkptW, clock: &organs::InternalClock) {
        w.u8(clock.tic);
        for value in [
            clock.tic_progress,
            clock.time_alive,
            clock.chrono_time,
            clock.period,
            clock.age_progress,
        ] {
            w.f32(value);
        }
        w.bool(clock.counting);
        w.bool(clock.day_triggered);
    }

    fn read_clock(r: &mut CkptR<'_>) -> crate::error::Result<organs::InternalClock> {
        Ok(organs::InternalClock {
            tic: r.u8()?,
            tic_progress: r.f32()?,
            time_alive: r.f32()?,
            chrono_time: r.f32()?,
            period: r.f32()?,
            age_progress: r.f32()?,
            counting: r.bool()?,
            day_triggered: r.bool()?,
        })
    }

    fn write_fat(w: &mut CkptW, fat: &organs::FatOrgan) {
        for value in [
            fat.amount,
            fat.max_amount,
            fat.area,
            fat.base_capacity,
            fat.max_inflate_amount,
            fat.threshold,
            fat.deadband,
            fat.inflate_factor,
            fat.last_inflate_factor,
            fat.last_activation,
            fat.last_amount_delta,
            fat.last_amount_rate,
            fat.last_affinity,
            fat.last_energy_gain,
            fat.last_energy_gain_rate,
            fat.last_energy_sustain_rate,
        ] {
            w.f32(value);
        }
    }

    fn read_fat(r: &mut CkptR<'_>) -> crate::error::Result<organs::FatOrgan> {
        Ok(organs::FatOrgan {
            amount: r.f32()?,
            max_amount: r.f32()?,
            area: r.f32()?,
            base_capacity: r.f32()?,
            max_inflate_amount: r.f32()?,
            threshold: r.f32()?,
            deadband: r.f32()?,
            inflate_factor: r.f32()?,
            last_inflate_factor: r.f32()?,
            last_activation: r.f32()?,
            last_amount_delta: r.f32()?,
            last_amount_rate: r.f32()?,
            last_affinity: r.f32()?,
            last_energy_gain: r.f32()?,
            last_energy_gain_rate: r.f32()?,
            last_energy_sustain_rate: r.f32()?,
        })
    }

    fn write_armor(w: &mut CkptW, armor: &organs::ArmorOrgan) {
        w.f32(armor.portion);
        w.f32(armor.thickness);
        w.f32(armor.strength);
    }

    fn read_armor(r: &mut CkptR<'_>) -> crate::error::Result<organs::ArmorOrgan> {
        Ok(organs::ArmorOrgan {
            portion: r.f32()?,
            thickness: r.f32()?,
            strength: r.f32()?,
        })
    }

    fn write_egg_layer(w: &mut CkptW, layer: &organs::EggLayer) {
        w.bool(layer.is_mature);
        w.u32(layer.capacity);
        w.u32(layer.n_laid);
        for value in [
            layer.progress,
            layer.egg_size,
            layer.egg_energy,
            layer.laying_period,
            layer.area,
            layer.progress_rate,
            layer.energy_consumption,
        ] {
            w.f32(value);
        }
    }

    fn read_egg_layer(r: &mut CkptR<'_>) -> crate::error::Result<organs::EggLayer> {
        Ok(organs::EggLayer {
            is_mature: r.bool()?,
            capacity: r.u32()?,
            n_laid: r.u32()?,
            progress: r.f32()?,
            egg_size: r.f32()?,
            egg_energy: r.f32()?,
            laying_period: r.f32()?,
            area: r.f32()?,
            progress_rate: r.f32()?,
            energy_consumption: r.f32()?,
        })
    }

    fn write_stomach_scalars(w: &mut CkptW, record: &BibiteCheckpointRecord) {
        w.len(record.stomach_contents.len());
        for content in &record.stomach_contents {
            w.u8(match content.material {
                StomachMaterial::Plant => 0,
                StomachMaterial::Meat => 1,
            });
            w.f32(content.amount);
            w.f32(content.average_chunk_amount);
            w.f32(content.efficiency);
            w.f32(content.digestion_rate);
            w.f32(content.last_conversion_efficiency);
        }
        for value in [
            record.stomach_area,
            record.stomach_total_content,
            record.stomach_acid_level,
            record.stomach_acid_ratio,
            record.stomach_digestion_effectiveness,
            record.stomach_digestion_potential_bonus,
            record.stomach_efficiency_malus,
        ] {
            w.f32(value);
        }
    }

    fn write_mouth(w: &mut CkptW, mouth: &organs::MouthState) {
        w.f32(mouth.bite_progress);
        w.bool(mouth.attacked_last_frame);
        w.bool(mouth.attacked_this_frame);
        w.u32(mouth.bibites_bitten);
        w.f32(mouth.total_damage_dealt);
        w.u32(mouth.total_murders);
        for value in [
            mouth.murdered_area,
            mouth.desire_attack,
            mouth.desire_eat,
            mouth.desire_grab,
            mouth.mouth_opening,
            mouth.bite_opening,
            mouth.bite_strength,
        ] {
            w.f32(value);
        }
        w.bool(mouth.can_swallow);
        w.len(mouth.n_in_mouth);
        w.len(mouth.n_held);
    }

    fn read_mouth(r: &mut CkptR<'_>) -> crate::error::Result<organs::MouthState> {
        Ok(organs::MouthState {
            bite_progress: r.f32()?,
            attacked_last_frame: r.bool()?,
            attacked_this_frame: r.bool()?,
            bibites_bitten: r.u32()?,
            total_damage_dealt: r.f32()?,
            total_murders: r.u32()?,
            murdered_area: r.f32()?,
            desire_attack: r.f32()?,
            desire_eat: r.f32()?,
            desire_grab: r.f32()?,
            mouth_opening: r.f32()?,
            bite_opening: r.f32()?,
            bite_strength: r.f32()?,
            can_swallow: r.bool()?,
            n_in_mouth: r.len(MAX_RECORDS)?,
            n_held: r.len(MAX_RECORDS)?,
        })
    }

    fn write_pool(w: &mut CkptW, pool: &MatterPool) {
        w.f32(pool.amount);
        w.f32(pool.max_amount);
        w.f32(pool.density);
    }

    fn read_pool(r: &mut CkptR<'_>) -> crate::error::Result<MatterPool> {
        Ok(MatterPool {
            amount: r.f32()?,
            max_amount: r.f32()?,
            density: r.f32()?,
        })
    }

    fn write_body(w: &mut CkptW, body: &BodyState) {
        write_geometry(w, &body.geometry);
        write_params(w, &body.params);
        write_pool(w, &body.energy);
        write_pool(w, &body.health);
        w.f32(body.metabolism);
        w.f32(body.healing_rate_energy_cost);
        w.f32(body.movement_cost);
        w.f32(body.attacked_dmg);
        w.u32(body.times_attacked);
        w.f32(body.total_damage_suffered);
        w.bool(body.dying);
        w.bool(body.dead);
        w.f32(body.corpse_energy_offset);
        w.f32(body.corpse_decay);
        w.f64(body.energy_gained_total);
        w.f64(body.energy_spent_total);
    }

    fn read_body(r: &mut CkptR<'_>) -> crate::error::Result<BodyState> {
        Ok(BodyState {
            geometry: read_geometry(r)?,
            params: read_params(r)?,
            energy: read_pool(r)?,
            health: read_pool(r)?,
            metabolism: r.f32()?,
            healing_rate_energy_cost: r.f32()?,
            movement_cost: r.f32()?,
            attacked_dmg: r.f32()?,
            times_attacked: r.u32()?,
            total_damage_suffered: r.f32()?,
            dying: r.bool()?,
            dead: r.bool()?,
            lethal_hurt: false,
            corpse_energy_offset: r.f32()?,
            corpse_decay: r.f32()?,
            energy_gained_total: r.f64()?,
            energy_spent_total: r.f64()?,
        })
    }

    fn write_feeding(w: &mut CkptW, feeding: &FeedingCounters) {
        for value in [
            feeding.plant_bite_events,
            feeding.meat_bite_events,
            feeding.bibite_bite_events,
            feeding.plant_swallow_events,
            feeding.meat_swallow_events,
            feeding.bibite_swallow_events,
        ] {
            w.u64(value);
        }
        for value in [
            feeding.plant_consumed_u2,
            feeding.meat_consumed_u2,
            feeding.bibite_consumed_u2,
            feeding.plant_ripped_u2,
            feeding.meat_ripped_u2,
            feeding.bibite_damage_dealt,
            feeding.stomach_digested_u2,
            feeding.stomach_energy_gain_e,
            feeding.energy_gained_e,
            feeding.energy_spent_e,
            feeding.live_seconds,
        ] {
            w.f64(value);
        }
        for value in [
            feeding.bibite_kills,
            feeding.mouth_contact_ticks,
            feeding.plant_contact_ticks,
            feeding.mouth_contact_enter_events,
        ] {
            w.u64(value);
        }
        w.bool(feeding.contact_latched);
    }

    fn read_feeding(r: &mut CkptR<'_>) -> crate::error::Result<FeedingCounters> {
        let mut u64s = [0u64; 6];
        for value in &mut u64s {
            *value = r.u64()?;
        }
        let mut f64s = [0.0f64; 11];
        for value in &mut f64s {
            *value = r.f64()?;
        }
        let mut extra = [0u64; 4];
        for value in &mut extra {
            *value = r.u64()?;
        }
        Ok(FeedingCounters {
            plant_bite_events: u64s[0],
            meat_bite_events: u64s[1],
            bibite_bite_events: u64s[2],
            plant_swallow_events: u64s[3],
            meat_swallow_events: u64s[4],
            bibite_swallow_events: u64s[5],
            plant_consumed_u2: f64s[0],
            meat_consumed_u2: f64s[1],
            bibite_consumed_u2: f64s[2],
            plant_ripped_u2: f64s[3],
            meat_ripped_u2: f64s[4],
            bibite_damage_dealt: f64s[5],
            stomach_digested_u2: f64s[6],
            stomach_energy_gain_e: f64s[7],
            energy_gained_e: f64s[8],
            energy_spent_e: f64s[9],
            live_seconds: f64s[10],
            bibite_kills: extra[0],
            mouth_contact_ticks: extra[1],
            plant_contact_ticks: extra[2],
            mouth_contact_enter_events: extra[3],
            contact_latched: r.bool()?,
        })
    }

    fn write_bibite_runtime(w: &mut CkptW, record: &BibiteCheckpointRecord) {
        write_bibite_save(w, &record.save);
        w.f32(record.rot_radians);
        w.u32(record.throttle.brain_counter);
        w.u32(record.throttle.lookup_counter);
        w.u32(record.throttle.sense_counter);
        for value in record.senses.values() {
            w.f32(value);
        }
        w.bool(record.senses.has_herd);
        w.f32(record.senses.herd_sum_direction);
        w.f32(record.senses.herd_separation_projection);
        w.bool(record.steering.has_herd);
        w.f32(record.steering.herd_sum_direction_degrees);
        w.f32(record.steering.herd_separation_projection);
        w.vec2(record.steering.herd_velocity_match);
        w.f32(record.steering.nearest_separation_distance);
        w.vec2(record.steering.void_avoidance);
        w.len(record.fov_seen.pellets.len());
        for id in &record.fov_seen.pellets {
            let handle = id.handle();
            w.u32(handle.slot());
            w.u32(handle.generation());
        }
        w.len(record.fov_seen.bibites.len());
        for id in &record.fov_seen.bibites {
            let handle = id.handle();
            w.u32(handle.slot());
            w.u32(handle.generation());
        }
        w.vec2(record.pending_force);
        w.f32(record.pending_torque);
        for target in record.mouth_targets {
            w.u32((target >> 32) as u32);
            w.u32(target as u32);
        }
        w.u8(record.n_mouth_targets);
        for age in record.mouth_target_ages {
            w.u8(age);
        }
        for target in record.held_targets {
            w.u32((target >> 32) as u32);
            w.u32(target as u32);
        }
        w.u8(record.n_held_targets);
        match record.death_cause {
            Some(cause) => {
                w.u8(1);
                w.u8(death_cause_code(cause));
            }
            None => w.u8(0),
        }
        w.bool(record.is_corpse);
        w.bool(record.born);
        w.bool(record.is_ready);
        w.f32(record.mutation_factor.probability_increase);
        w.f32(record.mutation_factor.intensity_increase);
        w.i64(record.brain_node_max_innovation);
        w.i64(record.brain_connection_max_innovation);
        write_geometry(w, &record.body_geometry);
        write_params(w, &record.body_params);
        w.f32(record.body_metabolism);
        write_derived(w, &record.rigid_body, &record.derived);
        for collider in &record.colliders {
            write_collider(w, collider);
        }
        for value in [
            record.propulsion_derived.muscle_move_strength,
            record.propulsion_derived.muscle_turn_strength,
            record.propulsion_derived.base_acceleration_cost,
            record.propulsion_derived.base_turn_cost,
        ] {
            w.f32(value);
        }
        for value in [
            record.mouth_derived.jaw_area,
            record.mouth_derived.jaw_mass,
            record.mouth_derived.throat_width,
            record.mouth_derived.jaw_strength,
            record.mouth_derived.bite_period,
        ] {
            w.f32(value);
        }
        w.vec2(record.propulsion.last_pos);
        for value in [
            record.propulsion.total_travel,
            record.propulsion.signed_velocity,
            record.propulsion.normalized_velocity,
            record.propulsion.angular_velocity,
            record.propulsion.angle_degrees,
        ] {
            w.f32(value);
        }
        write_growth(w, &record.growth);
        write_clock(w, &record.clock);
        write_fat(w, &record.fat);
        write_armor(w, &record.armor);
        write_egg_layer(w, &record.egg_layer);
        write_stomach_scalars(w, record);
        w.f32(record.pheromone_progress);
        write_mouth(w, &record.mouth);
        write_body(w, &record.body);
        for value in record.color {
            w.f32(value);
        }
        w.f32(record.eye_offset);
        write_feeding(w, &record.feeding);
    }

    fn read_bibite_runtime(r: &mut CkptR<'_>) -> crate::error::Result<BibiteCheckpointRecord> {
        let save = read_bibite_save(r)?;
        let rot_radians = r.f32()?;
        let throttle = SenseThrottle {
            brain_counter: r.u32()?,
            lookup_counter: r.u32()?,
            sense_counter: r.u32()?,
        };
        let mut senses = [0.0f32; crate::senses::WORLD_INPUT_COUNT];
        for value in &mut senses {
            *value = r.f32()?;
        }
        let sense_has_herd = r.bool()?;
        let sense_herd_sum_direction = r.f32()?;
        let sense_herd_separation_projection = r.f32()?;
        let steering = SteeringInputs {
            has_herd: r.bool()?,
            herd_sum_direction_degrees: r.f32()?,
            herd_separation_projection: r.f32()?,
            herd_velocity_match: r.vec2()?,
            nearest_separation_distance: r.f32()?,
            void_avoidance: r.vec2()?,
        };
        let fov_seen = {
            let pellet_count = r.len(MAX_RECORDS)?;
            let mut pellets = Vec::with_capacity(pellet_count);
            for _ in 0..pellet_count {
                pellets.push(PelletId::from_handle(Handle::new(r.u32()?, r.u32()?)));
            }
            let bibite_count = r.len(MAX_RECORDS)?;
            let mut bibites = Vec::with_capacity(bibite_count);
            for _ in 0..bibite_count {
                bibites.push(BibiteId::from_handle(Handle::new(r.u32()?, r.u32()?)));
            }
            FovSeenCache { pellets, bibites }
        };
        let pending_force = r.vec2()?;
        let pending_torque = r.f32()?;
        let mut mouth_targets = [0u64; 10];
        for target in &mut mouth_targets {
            let hi = r.u32()? as u64;
            let lo = r.u32()? as u64;
            *target = (hi << 32) | lo;
        }
        let n_mouth_targets = r.u8()?;
        if n_mouth_targets as usize > mouth_targets.len() {
            return Err(bad("too many mouth targets"));
        }
        let mut mouth_target_ages = [0u8; 10];
        for age in &mut mouth_target_ages {
            *age = r.u8()?;
        }
        let mut held_targets = [0u64; 10];
        for target in &mut held_targets {
            let hi = r.u32()? as u64;
            let lo = r.u32()? as u64;
            *target = (hi << 32) | lo;
        }
        let n_held_targets = r.u8()?;
        if n_held_targets as usize > held_targets.len() {
            return Err(bad("too many held targets"));
        }
        let death_cause = match r.u8()? {
            0 => None,
            1 => Some(death_cause_from_code(r.u8()?)?),
            _ => return Err(bad("invalid death-cause tag")),
        };
        let is_corpse = r.bool()?;
        let born = r.bool()?;
        let is_ready = r.bool()?;
        let mutation_factor = MutationFactor {
            probability_increase: r.f32()?,
            intensity_increase: r.f32()?,
        };
        let brain_node_max_innovation = r.i64()?;
        let brain_connection_max_innovation = r.i64()?;
        let body_geometry = read_geometry(r)?;
        let body_params = read_params(r)?;
        let body_metabolism = r.f32()?;
        let (rigid_body, derived) = read_derived(r)?;
        let colliders = [read_collider(r)?, read_collider(r)?, read_collider(r)?];
        let propulsion_derived = organs::PropulsionDerived {
            muscle_move_strength: r.f32()?,
            muscle_turn_strength: r.f32()?,
            base_acceleration_cost: r.f32()?,
            base_turn_cost: r.f32()?,
        };
        let mouth_derived = organs::MouthDerived {
            jaw_area: r.f32()?,
            jaw_mass: r.f32()?,
            throat_width: r.f32()?,
            jaw_strength: r.f32()?,
            bite_period: r.f32()?,
        };
        let propulsion = organs::PropulsionState {
            last_pos: r.vec2()?,
            total_travel: r.f32()?,
            signed_velocity: r.f32()?,
            normalized_velocity: r.f32()?,
            angular_velocity: r.f32()?,
            angle_degrees: r.f32()?,
        };
        let growth = read_growth(r)?;
        let clock = read_clock(r)?;
        let fat = read_fat(r)?;
        let armor = read_armor(r)?;
        let egg_layer = read_egg_layer(r)?;
        let stomach_contents = {
            let count = r.len(STOMACH_SLOTS as u32)?;
            let mut contents = Vec::with_capacity(count);
            for _ in 0..count {
                let material = match r.u8()? {
                    0 => StomachMaterial::Plant,
                    1 => StomachMaterial::Meat,
                    _ => return Err(bad("invalid stomach material")),
                };
                contents.push(StomachContent {
                    material,
                    amount: r.f32()?,
                    average_chunk_amount: r.f32()?,
                    efficiency: r.f32()?,
                    digestion_rate: r.f32()?,
                    last_conversion_efficiency: r.f32()?,
                });
            }
            contents
        };
        let stomach_area = r.f32()?;
        let stomach_total_content = r.f32()?;
        let stomach_acid_level = r.f32()?;
        let stomach_acid_ratio = r.f32()?;
        let stomach_digestion_effectiveness = r.f32()?;
        let stomach_digestion_potential_bonus = r.f32()?;
        let stomach_efficiency_malus = r.f32()?;
        let pheromone_progress = r.f32()?;
        let mouth = read_mouth(r)?;
        Ok(BibiteCheckpointRecord {
            save,
            rot_radians,
            throttle,
            senses: {
                let mut senses = SenseOutputs::from_values(senses);
                senses.has_herd = sense_has_herd;
                senses.herd_sum_direction = sense_herd_sum_direction;
                senses.herd_separation_projection = sense_herd_separation_projection;
                senses
            },
            steering,
            fov_seen,
            pending_force,
            pending_torque,
            mouth_targets,
            n_mouth_targets,
            mouth_target_ages,
            held_targets,
            n_held_targets,
            death_cause,
            is_corpse,
            born,
            is_ready,
            mutation_factor,
            brain_node_max_innovation,
            brain_connection_max_innovation,
            body_geometry,
            body_params,
            body_metabolism,
            rigid_body,
            derived,
            colliders,
            propulsion_derived,
            mouth_derived,
            propulsion,
            growth,
            clock,
            fat,
            armor,
            egg_layer,
            stomach_area,
            stomach_total_content,
            stomach_acid_level,
            stomach_acid_ratio,
            stomach_digestion_effectiveness,
            stomach_digestion_potential_bonus,
            stomach_efficiency_malus,
            stomach_contents,
            pheromone_progress,
            mouth,
            body: read_body(r)?,
            color: [r.f32()?, r.f32()?, r.f32()?],
            eye_offset: r.f32()?,
            feeding: read_feeding(r)?,
        })
    }

    fn death_cause_code(cause: DeathCause) -> u8 {
        match cause {
            DeathCause::Starvation => 0,
            DeathCause::Bitten => 1,
            DeathCause::Swallowed => 2,
            DeathCause::Collision => 3,
            DeathCause::Hazard => 4,
            DeathCause::Removed => 5,
        }
    }

    fn death_cause_from_code(code: u8) -> crate::error::Result<DeathCause> {
        Ok(match code {
            0 => DeathCause::Starvation,
            1 => DeathCause::Bitten,
            2 => DeathCause::Swallowed,
            3 => DeathCause::Collision,
            4 => DeathCause::Hazard,
            5 => DeathCause::Removed,
            _ => return Err(bad("invalid death cause")),
        })
    }

    pub(super) fn encode_bibite_arena(arena: &BibiteCheckpointArena) -> Vec<u8> {
        let mut w = CkptW::new();
        w.len(arena.generations.len());
        for value in &arena.generations {
            w.u32(*value);
        }
        w.len(arena.free.len());
        for value in &arena.free {
            w.u32(*value);
        }
        w.len(arena.dense.len());
        for value in &arena.dense {
            w.u32(*value);
        }
        w.len(arena.records.len());
        for record in &arena.records {
            match record {
                Some(record) => {
                    w.u8(1);
                    write_bibite_runtime(&mut w, record);
                }
                None => w.u8(0),
            }
        }
        w.out
    }

    pub(super) fn decode_bibite_arena(bytes: &[u8]) -> crate::error::Result<BibiteCheckpointArena> {
        let mut r = CkptR::new(bytes);
        let generation_count = r.len(MAX_RECORDS)?;
        let mut generations = Vec::with_capacity(generation_count);
        for _ in 0..generation_count {
            generations.push(r.u32()?);
        }
        let free_count = r.len(MAX_RECORDS)?;
        let mut free = Vec::with_capacity(free_count);
        for _ in 0..free_count {
            free.push(r.u32()?);
        }
        let dense_count = r.len(MAX_RECORDS)?;
        let mut dense = Vec::with_capacity(dense_count);
        for _ in 0..dense_count {
            dense.push(r.u32()?);
        }
        let record_count = r.len(MAX_RECORDS)?;
        let record_count = record_count.max(generations.len());
        let mut records = Vec::with_capacity(record_count);
        for _ in 0..record_count {
            match r.u8()? {
                0 => records.push(None),
                1 => records.push(Some(read_bibite_runtime(&mut r)?)),
                value => return Err(bad(&format!("invalid record tag {value} at {}", r.at))),
            }
        }
        r.finish()?;
        Ok(BibiteCheckpointArena {
            generations,
            free,
            dense,
            records,
        })
    }

    fn write_egg_save(w: &mut CkptW, save: &EggSave) {
        w.vec2(save.pos);
        w.vec2(save.vel);
        w.f32(save.rot);
        w.f32(save.ang_vel);
        for gene in save.genome.genes {
            w.f32(gene);
        }
        write_meta(w, &save.meta);
        write_brain(w, &save.brain);
        for value in [
            save.energy,
            save.hatch_progress,
            save.hatch_time,
            save.total_required_energy,
            save.size_gene,
        ] {
            w.f32(value);
        }
        w.bool(save.is_hatching);
        w.bool(save.aborting);
        w.vec2(save.birth_orientation);
    }

    fn read_egg_save(r: &mut CkptR<'_>) -> crate::error::Result<EggSave> {
        let pos = r.vec2()?;
        let vel = r.vec2()?;
        let rot = r.f32()?;
        let ang_vel = r.f32()?;
        let mut genes = [0.0f32; crate::genome::N_GENES];
        for gene in &mut genes {
            *gene = r.f32()?;
        }
        let genome = crate::genome::Genome::from_values(genes);
        Ok(EggSave {
            pos,
            vel,
            rot,
            ang_vel,
            genome,
            meta: read_meta(r)?,
            brain: read_brain(r)?,
            energy: r.f32()?,
            hatch_progress: r.f32()?,
            hatch_time: r.f32()?,
            total_required_energy: r.f32()?,
            size_gene: r.f32()?,
            is_hatching: r.bool()?,
            aborting: r.bool()?,
            birth_orientation: r.vec2()?,
        })
    }

    pub(super) fn encode_egg_arena(arena: &EggCheckpointArena) -> Vec<u8> {
        let mut w = CkptW::new();
        w.len(arena.generations.len());
        for value in &arena.generations {
            w.u32(*value);
        }
        w.len(arena.free.len());
        for value in &arena.free {
            w.u32(*value);
        }
        w.len(arena.dense.len());
        for value in &arena.dense {
            w.u32(*value);
        }
        w.len(arena.records.len());
        for record in &arena.records {
            match record {
                Some(record) => {
                    w.u8(1);
                    write_egg_save(&mut w, &record.save);
                    w.f32(record.rot_radians);
                    w.bool(record.is_hatching);
                    w.bool(record.aborting);
                    w.vec2(record.birth_orientation);
                    w.f32(record.size_gene);
                }
                None => w.u8(0),
            }
        }
        w.out
    }

    pub(super) fn decode_egg_arena(bytes: &[u8]) -> crate::error::Result<EggCheckpointArena> {
        let mut r = CkptR::new(bytes);
        let generation_count = r.len(MAX_RECORDS)?;
        let mut generations = Vec::with_capacity(generation_count);
        for _ in 0..generation_count {
            generations.push(r.u32()?);
        }
        let free_count = r.len(MAX_RECORDS)?;
        let mut free = Vec::with_capacity(free_count);
        for _ in 0..free_count {
            free.push(r.u32()?);
        }
        let dense_count = r.len(MAX_RECORDS)?;
        let mut dense = Vec::with_capacity(dense_count);
        for _ in 0..dense_count {
            dense.push(r.u32()?);
        }
        let record_count = r.len(MAX_RECORDS)?;
        let record_count = record_count.max(generations.len());
        let mut records = Vec::with_capacity(record_count);
        for _ in 0..record_count {
            match r.u8()? {
                0 => records.push(None),
                1 => records.push(Some(EggCheckpointRecord {
                    save: read_egg_save(&mut r)?,
                    rot_radians: r.f32()?,
                    is_hatching: r.bool()?,
                    aborting: r.bool()?,
                    birth_orientation: r.vec2()?,
                    size_gene: r.f32()?,
                })),
                value => return Err(bad(&format!("invalid egg record tag {value} at {}", r.at))),
            }
        }
        r.finish()?;
        Ok(EggCheckpointArena {
            generations,
            free,
            dense,
            records,
        })
    }
}

impl BibiteCheckpointArena {
    /// Encodes this checkpoint arena as deterministic little-endian bytes
    /// (length-prefixed, f32 bit patterns preserved exactly).
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        checkpoint_codec::encode_bibite_arena(self)
    }

    /// Decodes bytes produced by [`BibiteCheckpointArena::encode`]. Fails closed
    /// on truncation, trailing bytes, unknown tags or oversized fields.
    ///
    /// # Errors
    ///
    /// Returns an invalid-data error for malformed/truncated input.
    pub fn decode(bytes: &[u8]) -> crate::error::Result<Self> {
        checkpoint_codec::decode_bibite_arena(bytes)
    }
}

impl EggCheckpointArena {
    /// Encodes this egg checkpoint arena as deterministic little-endian bytes.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        checkpoint_codec::encode_egg_arena(self)
    }

    /// Decodes bytes produced by [`EggCheckpointArena::encode`]. Fails closed on
    /// malformed input.
    ///
    /// # Errors
    ///
    /// Returns an invalid-data error for malformed/truncated input.
    pub fn decode(bytes: &[u8]) -> crate::error::Result<Self> {
        checkpoint_codec::decode_egg_arena(bytes)
    }
}
