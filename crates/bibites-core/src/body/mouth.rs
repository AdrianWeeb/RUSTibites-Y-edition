use super::*;

pub(super) fn tick_mouth(
    record: &mut BibiteRecord,
    motion: &BodyMotion,
    ctx: &mut BibiteTickCtx<'_>,
    targets: &[TargetSnapshot],
) {
    let settings = ctx.settings;
    // `OnTriggerExit2D` -> `ReleaseTargetIfHeld`: what left the mouth trigger is let go. A target the last step did not see is out.
    let mut held_at = 0;
    while held_at < record.n_held_targets as usize {
        let tag = record.held_targets[held_at];
        let inside = (0..record.n_mouth_targets as usize)
            .any(|at| record.mouth_targets[at] == tag && record.mouth_target_ages[at] == 0);
        if inside {
            held_at += 1;
        } else {
            record.release_tag(tag, ctx);
        }
    }
    let bite_period = record.mouth_derived.bite_period;
    for target in targets {
        if target.is_egg {
            continue;
        }
        if target.is_pellet {
            tick_mouth_pellet(record, motion, ctx, *target, bite_period);
            continue;
        }
        let Some(target_id) = bibite_id_from_tag(target.tag) else {
            continue;
        };
        if target_id == record.id {
            continue;
        }
        if record.mouth.desire_grab >= MOUTH_DEAD_ZONE
            && !record.is_held(target.tag)
            && record.n_held_targets < record.held_targets.len() as u8
        {
            record.add_held(target.tag);
        }
        let grabbed = record.is_held(target.tag);
        let can_swallow = record.mouth.can_swallow
            && if grabbed {
                record.mouth.desire_eat >= record.mouth.desire_grab
            } else {
                record.mouth.desire_eat > MOUTH_DEAD_ZONE
            };
        if can_swallow {
            match try_swallow_bibite(
                target.body_length,
                target.meat_amount,
                target.stomach_amount,
                record.stomach.available_space(),
                record.mouth.mouth_opening,
                record.mouth.bite_progress,
                bite_period,
            ) {
                BibiteSwallow::Swallow => {
                    if target.body_length > record.mouth.mouth_opening / 2.0 {
                        if record.mouth.bite_progress < bite_period {
                            continue;
                        }
                        record.mouth.consume_bite_period(bite_period);
                    }
                    record.feeding.bibite_swallow_events += 1;
                    record.feeding.bibite_consumed_u2 +=
                        f64::from(target.meat_amount.max(0.0) + target.stomach_amount.max(0.0));
                    ctx.scratch.swallows.push(PendingSwallow {
                        predator: record.id,
                        prey: target_id,
                    });
                    continue;
                }
                BibiteSwallow::NeedsBite | BibiteSwallow::NoSpace | BibiteSwallow::TooBig => {}
            }
        }
        // `BibiteMouth.cs:618`: `MaybeAttack` returns once a bibite was hit
        // this tick, so only the first (nearest) target is ever attacked.
        if record.mouth.attacked_this_frame || record.mouth.desire_attack <= MOUTH_DEAD_ZONE {
            continue;
        }
        let ongoing = record.mouth.attacked_last_frame;
        if !ongoing && !record.mouth.bite_ready(bite_period) {
            continue;
        }
        if !ongoing {
            record.mouth.consume_bite_period(bite_period);
            record.mouth.record_first_bite();
            record.feeding.bibite_bite_events += 1;
        }
        // `BibiteMouth.cs:714`: mark the attack before the armor/damage checks
        // so the next tick's `attackedLastFrame` enables the sustained-damage
        // path while the target remains in the mouth.
        record.mouth.attacked_this_frame = true;
        let input = bibite_bite_input(
            record.mouth.bite_opening,
            record.mouth.bite_strength,
            target.armor_strength,
            target.internals_radius,
            target.effective_radius,
            ongoing,
            settings.materials.meat.cohesiveness,
        );
        let chunk = bite_chunk_area(&input);
        let damage = resolve_bite_damage(&BiteDamageInput {
            bite_strength: record.mouth.bite_strength,
            armor_strength: target.armor_strength,
            target_max_health: target.max_health,
            target_real_body_area: target.real_body_area,
            chunk_area: chunk,
            ongoing,
            bite_period,
            dt: settings.step_dt(),
            damage_factor: settings.scenario.biting_damage_factor,
        });
        if damage.armor_blocked {
            continue;
        }
        record.mouth.total_damage_dealt += damage.damage;
        record.feeding.bibite_damage_dealt += f64::from(damage.damage);
        ctx.scratch.bites.push(PendingBite {
            by: record.id,
            target: target_id,
            damage: damage.damage,
            drain: ongoing,
            // Only the initial bite imparts the throw impulse; sustained
            // (ongoing) attack ticks apply damage without re-knocking the
            // victim, and `BibiteMouth.MaybeAttack` skips the push when the
            // prey is held by the biter (`CheckIfTargetIsGrabbed`, requiring
            // `desireToGrab > 0`). The `otherBody.health <= 0` guard runs in
            // `resolve_bite` right after damage is applied.
            knockback: if ongoing || (grabbed && record.mouth.desire_grab > 0.0) {
                0.0
            } else {
                bite_knockback_impulse(
                    settings.scenario.throwing_force_factor,
                    settings.scenario.biting_throw_force_factor,
                    record.mouth.bite_strength,
                )
            },
            direction: (target.pos - motion.pos).normalized(),
        });
    }
}

pub(super) fn tick_mouth_pellet(
    record: &mut BibiteRecord,
    motion: &BodyMotion,
    ctx: &mut BibiteTickCtx<'_>,
    target: TargetSnapshot,
    bite_period: f32,
) {
    let settings = ctx.settings;
    let Some(pellet_id) = pellet_id_from_tag(target.tag) else {
        return;
    };
    let plant = organ_material(&settings.materials.plant);
    let meat = organ_material(&settings.materials.meat);
    let material = if target.material == 0 {
        StomachMaterial::Plant
    } else {
        StomachMaterial::Meat
    };
    // `TryGrabTarget`: `if (nHeld < 10)` comes before `targetToGrab.TryGrab(this)`: a mouth that holds ten flags nothing as held (the pellet would be exempt from Red Death
    // and from sleeping, and lose its drag, with no holder ever to let it go).
    if record.mouth.desire_grab >= MOUTH_DEAD_ZONE
        && !record.is_held(target.tag)
        && (record.n_held_targets as usize) < record.held_targets.len()
        && ctx.pellets.set_held(pellet_id, true)
    {
        record.add_held(target.tag);
    }
    let grabbed = record.is_held(target.tag);
    let can_swallow = record.mouth.can_swallow
        && if grabbed {
            record.mouth.desire_eat >= record.mouth.desire_grab
        } else {
            record.mouth.desire_eat > MOUTH_DEAD_ZONE
        };
    if can_swallow {
        match try_swallow_pellet(
            target.radius,
            target.amount,
            record.stomach.available_space(),
            record.mouth.mouth_opening,
            record.mouth.bite_progress,
            bite_period,
        ) {
            PelletSwallow::Swallow => {
                if target.radius > record.mouth.mouth_opening / 4.0 {
                    if record.mouth.bite_progress < bite_period {
                        return;
                    }
                    record.mouth.consume_bite_period(bite_period);
                }
                ctx.pellets.remove(pellet_id);
                record
                    .stomach
                    .add_matter(material, target.amount, &plant, &meat);
                match material {
                    StomachMaterial::Plant => {
                        record.feeding.plant_swallow_events += 1;
                        record.feeding.plant_consumed_u2 += f64::from(target.amount);
                    }
                    StomachMaterial::Meat => {
                        record.feeding.meat_swallow_events += 1;
                        record.feeding.meat_consumed_u2 += f64::from(target.amount);
                    }
                }
                ctx.events.push(BibiteEvent::Swallowed {
                    by: record.id,
                    pellet: pellet_id,
                });
                record.release_tag(target.tag, ctx);
                return;
            }
            PelletSwallow::NeedsBite | PelletSwallow::NoSpace | PelletSwallow::TooBig => {}
        }
    }
    let wants_bite_pellet =
        record.mouth.desire_attack > MOUTH_DEAD_ZONE || record.mouth.desire_eat > MOUTH_DEAD_ZONE;
    if !wants_bite_pellet {
        return;
    }
    let ongoing = record.mouth.attacked_last_frame;
    if !ongoing && !record.mouth.bite_ready(bite_period) {
        return;
    }
    let cohesiveness = if target.material == 0 {
        plant.cohesiveness
    } else {
        meat.cohesiveness
    };
    let effective_bite_strength = if record.mouth.desire_attack > record.mouth.desire_eat {
        record.mouth.bite_strength
    } else {
        crate::organs::bite_force(
            record.mouth.desire_attack.max(record.mouth.desire_eat),
            record.mouth_derived.jaw_strength,
        )
    };
    let input = pellet_bite_input(
        record.mouth.mouth_opening,
        effective_bite_strength,
        cohesiveness,
        target.radius,
    );
    let chunk = bite_chunk_area(&input);
    if record.mouth.desire_attack > record.mouth.desire_eat {
        if !ongoing {
            record.mouth.consume_bite_period(bite_period);
        }
        let normal = (motion.pos - target.pos).normalized();
        if let Some(ripped) = ctx.pellets.rip_chunk(
            pellet_id,
            chunk,
            Some(normal),
            settings.scenario.min_pellet_size,
            ctx.rng,
        ) {
            match material {
                StomachMaterial::Plant => {
                    record.feeding.plant_bite_events += 1;
                    record.feeding.plant_ripped_u2 += f64::from(ripped.removed_amount);
                }
                StomachMaterial::Meat => {
                    record.feeding.meat_bite_events += 1;
                    record.feeding.meat_ripped_u2 += f64::from(ripped.removed_amount);
                }
            }
            return;
        }
    }
    let space = record.stomach.available_space();
    let amount = chunk.min(space).min(target.amount);
    if amount <= 0.0 {
        return;
    }
    if !ongoing && record.mouth.desire_attack <= record.mouth.desire_eat {
        record.mouth.consume_bite_period(bite_period);
    }
    let removed = if target.amount - amount < settings.scenario.min_pellet_size {
        ctx.pellets.remove(pellet_id);
        target.amount
    } else {
        -(ctx.pellets.change_amount(pellet_id, -amount))
    };
    if removed > 0.0 {
        record.stomach.add_matter(material, removed, &plant, &meat);
        match material {
            StomachMaterial::Plant => {
                record.feeding.plant_bite_events += 1;
                record.feeding.plant_consumed_u2 += f64::from(removed);
            }
            StomachMaterial::Meat => {
                record.feeding.meat_bite_events += 1;
                record.feeding.meat_consumed_u2 += f64::from(removed);
            }
        }
    }
}

impl BibiteRecord {
    /// `BibiteMouth.OnDeathStatusChange(alive: false)` (cs:510-519): a bibite that dies lets go of everything it holds, without a
    /// throw, and its mouth is off. A corpse that kept its holds stayed welded to what it held (a pellet flagged as held for good,
    /// or a live bibite dragged along by a body that cannot move on its own), and the weld of a dead holder was one of the
    /// joints that blew up in the glitch save of 2026-11-13.
    pub(super) fn let_go_on_death(&mut self, pellets: &mut PelletStore) {
        for index in 0..self.n_held_targets as usize {
            if let Some(id) = pellet_id_from_tag(self.held_targets[index]) {
                pellets.set_held(id, false);
            }
            self.held_targets[index] = 0;
        }
        self.n_held_targets = 0;
        self.mouth.n_held = 0;
        self.n_mouth_targets = 0;
        self.mouth.n_in_mouth = 0;
    }

    pub(super) fn add_held(&mut self, tag: u64) {
        if (self.n_held_targets as usize) < self.held_targets.len() {
            let index = self.n_held_targets as usize;
            self.held_targets[index] = tag;
            self.n_held_targets += 1;
            self.mouth.n_held = self.n_held_targets as usize;
        }
    }

    pub(crate) fn is_held(&self, tag: u64) -> bool {
        self.held_targets[..self.n_held_targets as usize].contains(&tag)
    }

    pub(super) fn release_tag(&mut self, tag: u64, ctx: &mut BibiteTickCtx<'_>) {
        let count = self.n_held_targets as usize;
        if let Some(index) = self.held_targets[..count].iter().position(|t| *t == tag) {
            ctx.scratch
                .pending_releases
                .push((bibite_tag(self.id), tag));
            self.held_targets[index] = self.held_targets[count - 1];
            self.n_held_targets -= 1;
            self.mouth.n_held = self.n_held_targets as usize;
            if let Some(id) = pellet_id_from_tag(tag) {
                ctx.pellets.set_held(id, false);
            }
        }
    }
}
