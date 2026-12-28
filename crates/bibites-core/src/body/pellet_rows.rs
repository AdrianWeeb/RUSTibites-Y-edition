//! What the physics step needs of a pellet that touches nothing (SPEC-077, D6 and D7): its radius, how hard it is to push and its drag.
//!
//! A pellet's body is made of its amount, its material and a few settings, and costs a square root and three divisions. Those do not
//! change from tick to tick, so they are kept by slot until the pellet is written to (the store lists the slots, see
//! `PelletStore::take_phys_dirty`). With them the box of an awake pellet and its free motion are worked out from its pose, and only a
//! pellet that a candidate pair or a weld names gets a [`phys::PhysicsBody`] ([`build_pellet_physics_body`], the reference of all this).

use super::physics_bridge::build_pellet_physics_body;
use super::*;

/// The constants of one pellet.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct PelletRow {
    radius: f32,
    mass: f32,
    inv_mass: f32,
    inv_inertia: f32,
    linear_damping: f32,
    friction: f32,
    restitution: f32,
    /// `Rigidbody2D.freezeRotation`: the body has no spin.
    frozen: bool,
    /// The [`PelletRows::version`] the row holds for (0: none).
    version: u32,
}

/// The rows of the pellets, by slot of the store.
#[derive(Clone, Debug, Default)]
pub(super) struct PelletRows {
    rows: Vec<PelletRow>,
    /// The rows of another version do not hold. (All of them stop holding at once without a write to any: a scenario may animate the drag.)
    version: u32,
    /// The settings and the store the rows were worked out for.
    stamp: ([u32; 7], u64),
}

impl PelletRows {
    /// Forgets the rows that no longer hold: those of the slots `written` since the last call, or all of them when the store was replaced,
    /// a setting they depend on changed, or nobody knows what was written (`None`).
    pub(super) fn begin_tick(
        &mut self,
        pellets: &PelletStore,
        settings: &SimSettings,
        written: Option<&[u32]>,
    ) {
        let scenario = &settings.scenario;
        let density = |kind| pellets.materials().get(kind).mass_density.to_bits();
        let stamp = (
            [
                scenario.drag_coefficient.to_bits(),
                u32::from(scenario.pellet_collision),
                u32::from(scenario.disable_drag_on_held_pellet),
                density(MaterialKind::Plant),
                density(MaterialKind::Meat),
                density(MaterialKind::Fat),
                density(MaterialKind::Armor),
            ],
            pellets.epoch(),
        );
        match written {
            Some(slots) if self.stamp == stamp => {
                for &slot in slots {
                    if let Some(row) = self.rows.get_mut(slot as usize) {
                        row.version = 0;
                    }
                }
            }
            _ => {
                self.version = self.version.checked_add(1).unwrap_or_else(|| {
                    self.rows.clear();
                    1
                });
                self.stamp = stamp;
            }
        }
    }

    /// Makes sure that the row of a pellet of the step is there.
    #[inline]
    pub(super) fn refresh(&mut self, pellets: &PelletStore, id: PelletId, settings: &SimSettings) {
        let slot = id.handle().slot() as usize;
        if self.rows.len() <= slot {
            self.rows.resize(slot + 1, PelletRow::default());
        }
        if self.rows[slot].version != self.version
            && let Some(body) = build_pellet_physics_body(pellets, id, settings)
        {
            let collider = &body.colliders()[0];
            let radius = match collider.shape {
                phys::Shape::Circle { radius } => radius,
                _ => f32::NAN,
            };
            self.rows[slot] = PelletRow {
                radius,
                mass: body.mass,
                inv_mass: body.inv_mass,
                inv_inertia: body.inv_inertia,
                linear_damping: body.linear_damping,
                friction: collider.friction,
                restitution: collider.restitution,
                frozen: !settings.scenario.pellet_collision || pellets.is_rotation_frozen(id),
                version: self.version,
            };
        }
    }

    #[inline]
    fn row(&self, id: PelletId) -> &PelletRow {
        &self.rows[id.handle().slot() as usize]
    }

    /// The pose the pellet's body has when the step finds the pellet in `pose` (a frozen body has no spin).
    #[inline]
    pub(super) fn body_pose(&self, id: PelletId, mut pose: PelletPose) -> PelletPose {
        if self.row(id).frozen {
            pose.angular_velocity = 0.0;
        }
        pose
    }

    /// [`phys::PhysicsBody::aabb`] of the pellet's body in `pose`.
    #[inline]
    pub(super) fn aabb(
        &self,
        pellets: &PelletStore,
        id: PelletId,
        pose: &PelletPose,
        settings: &SimSettings,
    ) -> Option<phys::Aabb> {
        let found = phys::circle_aabb(self.row(id).radius, pose.pos, pose.rotation, pose.velocity)
            .or_else(|| {
                // (A size or a pose the plain circle does not answer for.)
                let mut body = build_pellet_physics_body(pellets, id, settings)?;
                (body.pos, body.rot, body.vel) = (pose.pos, pose.rotation, pose.velocity);
                body.aabb()
            });
        #[cfg(test)]
        {
            let mut body = build_pellet_physics_body(pellets, id, settings).expect("a live pellet");
            (body.pos, body.rot, body.vel) = (pose.pos, pose.rotation, pose.velocity);
            assert_eq!(
                format!("{found:?}"),
                format!("{:?}", body.aabb()),
                "the box of pellet {id:?} is not its body's"
            );
        }
        found
    }

    /// The box for the step of the body of a pellet that is in `pose`.
    #[inline]
    pub(super) fn boxed(
        &self,
        pellets: &PelletStore,
        id: PelletId,
        pose: &PelletPose,
        settings: &SimSettings,
    ) -> phys::BodyBox {
        self.aabb(pellets, id, pose, settings)
            .map_or(phys::BodyBox::INVALID, |aabb| {
                phys::BodyBox::new(aabb, pellet_tag(id), phys::LAYER_PELLETS)
            })
    }

    /// The solver's copy of the pellet's body in `pose`.
    #[inline]
    fn solver_body(
        &self,
        id: PelletId,
        pose: &PelletPose,
        settings: &SimSettings,
    ) -> phys::SolverBody {
        let row = self.row(id);
        let drive = phys::Drive {
            pos: pose.pos,
            rot: pose.rotation,
            vel: pose.velocity,
            ang_vel: pose.angular_velocity,
            inv_mass: row.inv_mass,
            inv_inertia: row.inv_inertia,
            linear_damping: row.linear_damping,
            angular_damping: settings.scenario.drag_coefficient / 2.0,
            force: Vec2::ZERO,
            torque: 0.0,
        };
        // (One circle on the body's origin: the centre of mass is there too.)
        phys::SolverBody::from_drive(&drive, Vec2::ZERO, (0.0, 1.0))
    }

    /// Makes the body of a pellet that the step asks for and that is in `pose`, in place of whatever `body` was, and the solver's copy of it.
    #[inline]
    pub(super) fn make(
        &self,
        #[cfg_attr(not(test), allow(unused_variables))] pellets: &PelletStore,
        (id, pose): (PelletId, &PelletPose),
        settings: &SimSettings,
        body: &mut phys::PhysicsBody,
        solved: &mut phys::SolverBody,
    ) {
        let row = self.row(id);
        let pose = self.body_pose(id, *pose);
        let circle = phys::Shape::circle(row.radius);
        let collider = if settings.scenario.pellet_collision {
            phys::Collider::solid(circle).with_material(row.friction, row.restitution)
        } else {
            phys::Collider::sensor(circle)
        };
        *solved = self.solver_body(id, &pose, settings);
        body.become_free_body(pellet_tag(id), phys::LAYER_PELLETS, collider, solved);
        body.mass = row.mass;
        body.inertia = row.mass * 0.5 * row.radius * row.radius;
        body.grabbable = true;
        #[cfg(test)]
        {
            let fresh = build_pellet_physics_body(pellets, id, settings).expect("a live pellet");
            let mut copy = phys::SolverBody::default();
            phys::mirror_body(&fresh, &mut copy);
            assert_eq!(
                format!(
                    "{:?} {:?} {solved:?}",
                    body.without_colliders(),
                    body.colliders()
                ),
                format!(
                    "{:?} {:?} {copy:?}",
                    fresh.without_colliders(),
                    fresh.colliders()
                ),
                "the body of pellet {id:?} is not the one a fresh build makes"
            );
        }
    }

    /// Where the step leaves the pellet, which starts it in `pose`, if nothing holds it ([`phys::coast_free`] of its body).
    #[inline]
    pub(super) fn free_step(
        &self,
        id: PelletId,
        pose: &PelletPose,
        settings: &SimSettings,
        config: &phys::PhysicsConfig,
        dt: f32,
    ) -> PelletPose {
        let moved = phys::free_motion(self.solver_body(id, pose, settings), config, dt);
        PelletPose {
            pos: moved.pos,
            velocity: moved.vel,
            rotation: moved.rot,
            angular_velocity: moved.ang_vel,
        }
    }

    /// Tests: the row says what a fresh body does, and its free step is the one the step gives that body.
    #[cfg(test)]
    pub(super) fn check(
        &self,
        pellets: &PelletStore,
        id: PelletId,
        settings: &SimSettings,
        config: &phys::PhysicsConfig,
        dt: f32,
    ) {
        let mut body = build_pellet_physics_body(pellets, id, settings).expect("a live pellet");
        let start = self.body_pose(id, pellets.pose(id).unwrap_or_default());
        phys::coast_free(&mut body, config, dt);
        let bits = |pose: &PelletPose| {
            [
                pose.pos.x,
                pose.pos.y,
                pose.velocity.x,
                pose.velocity.y,
                pose.rotation,
                pose.angular_velocity,
            ]
            .map(|value| if value.is_nan() { 0 } else { value.to_bits() })
        };
        let ends = PelletPose {
            pos: body.pos,
            velocity: body.vel,
            rotation: body.rot,
            angular_velocity: body.ang_vel,
        };
        assert_eq!(
            bits(&self.free_step(id, &start, settings, config, dt)),
            bits(&ends),
            "the free step of pellet {id:?} is not its body's"
        );
    }
}
