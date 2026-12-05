//! SPEC-003 (D4): an independent f64 oracle of Box2D 2.4's contact step for circles, and the fixtures the port's contact start-up is compared with.
//!
//! The oracle follows `b2Island::Solve` / `b2ContactSolver` of Box2D 2.4 for circle-circle contacts with zero friction and zero restitution (so no
//! tangent rows and no `velocityBias`; a circle's contact point lies on the line of centres, so no angular term either):
//! * a contact exists only when the circles overlap or touch (`distance <= rA + rB`): there is no speculative contact in 2.4;
//! * warm start with the impulse the same pair ended the last step with (`dtRatio` is 1 at a fixed step);
//! * `velocity_iterations` sequential-impulse sweeps over the contacts in the given order, the accumulated impulse clamped at zero;
//! * positions integrated with the solved velocities, then `position_iterations` Baumgarte sweeps with `C = clamp(baumgarte * (s + slop), -maxCorrection, 0)`.
//!
//! Not checked against the game: it checks the port against the algorithm (`ASSUMPTION(BOX2D)`: the formulas are those of `b2ContactSolver.cpp` and
//! `b2Island.cpp` of Box2D 2.4 as remembered, not read from a copy of the source).

use super::*;

/// Box2D 2.4 / Unity constants of the captured settings (`docs/DEVIATIONS.md` D1).
pub(super) struct OracleParams {
    pub dt: f64,
    pub velocity_iterations: u32,
    pub position_iterations: u32,
    pub baumgarte: f64,
    pub linear_slop: f64,
    pub max_linear_correction: f64,
}

impl OracleParams {
    pub fn from_config(config: &PhysicsConfig, dt: f32) -> Self {
        Self {
            dt: f64::from(dt),
            velocity_iterations: config.velocity_iterations,
            position_iterations: config.position_iterations,
            baumgarte: f64::from(config.baumgarte),
            linear_slop: f64::from(config.linear_slop),
            max_linear_correction: f64::from(config.max_linear_correction),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct OracleBody {
    pub pos: [f64; 2],
    pub vel: [f64; 2],
    pub ang_vel: f64,
    pub inv_mass: f64,
    pub inv_inertia: f64,
    pub radius: f64,
    pub friction: f64,
    pub restitution: f64,
}

/// One oracle world: bodies in the order of their indices, and the impulses the pairs ended the last step with (normal, tangent).
pub(super) struct Oracle {
    pub bodies: Vec<OracleBody>,
    carried: std::collections::BTreeMap<(usize, usize), (f64, f64)>,
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}
fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
/// `w x r`.
fn spin(w: f64, r: [f64; 2]) -> [f64; 2] {
    [-w * r[1], w * r[0]]
}

struct Row {
    a: usize,
    b: usize,
    normal: [f64; 2],
    tangent: [f64; 2],
    ra: [f64; 2],
    rb: [f64; 2],
    normal_mass: f64,
    tangent_mass: f64,
    friction: f64,
    bias: f64,
    normal_impulse: f64,
    tangent_impulse: f64,
}

impl Oracle {
    pub fn new(bodies: Vec<OracleBody>) -> Self {
        Self {
            bodies,
            carried: std::collections::BTreeMap::new(),
        }
    }

    fn push(&mut self, row: &Row, p: [f64; 2]) {
        let (ma, mb) = (self.bodies[row.a].inv_mass, self.bodies[row.b].inv_mass);
        let (ia, ib) = (
            self.bodies[row.a].inv_inertia,
            self.bodies[row.b].inv_inertia,
        );
        for k in 0..2 {
            self.bodies[row.a].vel[k] -= ma * p[k];
            self.bodies[row.b].vel[k] += mb * p[k];
        }
        self.bodies[row.a].ang_vel -= ia * cross(row.ra, p);
        self.bodies[row.b].ang_vel += ib * cross(row.rb, p);
    }

    fn relative_velocity(&self, row: &Row) -> [f64; 2] {
        let (a, b) = (&self.bodies[row.a], &self.bodies[row.b]);
        let va = [
            a.vel[0] + spin(a.ang_vel, row.ra)[0],
            a.vel[1] + spin(a.ang_vel, row.ra)[1],
        ];
        let vb = [
            b.vel[0] + spin(b.ang_vel, row.rb)[0],
            b.vel[1] + spin(b.ang_vel, row.rb)[1],
        ];
        sub(vb, va)
    }

    /// One step; the contacts are solved in ascending pair order, friction before the normal row of each (`b2ContactSolver::SolveVelocityConstraints`),
    /// and the bounce is a `velocityBias` fixed when the contacts are initialised (`b2ContactSolver` constructor), not an impulse after the iterations.
    pub fn step(&mut self, params: &OracleParams, config: &PhysicsConfig) {
        let mut rows: Vec<Row> = Vec::new();
        for a in 0..self.bodies.len() {
            for b in a + 1..self.bodies.len() {
                let (ba, bb) = (self.bodies[a], self.bodies[b]);
                if ba.inv_mass == 0.0 && bb.inv_mass == 0.0 {
                    continue;
                }
                let d = sub(bb.pos, ba.pos);
                let reach = ba.radius + bb.radius;
                let distance_squared = dot(d, d);
                if distance_squared > reach * reach {
                    continue;
                }
                let length = distance_squared.sqrt();
                let normal = if length > 1e-12 {
                    [d[0] / length, d[1] / length]
                } else {
                    [0.0, 1.0]
                };
                let tangent = [normal[1], -normal[0]];
                // The point is the middle of the two surface points.
                let point = [
                    0.5 * (ba.pos[0] + ba.radius * normal[0] + bb.pos[0] - bb.radius * normal[0]),
                    0.5 * (ba.pos[1] + ba.radius * normal[1] + bb.pos[1] - bb.radius * normal[1]),
                ];
                let (ra, rb) = (sub(point, ba.pos), sub(point, bb.pos));
                let (rn_a, rn_b) = (cross(ra, normal), cross(rb, normal));
                let (rt_a, rt_b) = (cross(ra, tangent), cross(rb, tangent));
                let k_normal = ba.inv_mass
                    + bb.inv_mass
                    + ba.inv_inertia * rn_a * rn_a
                    + bb.inv_inertia * rn_b * rn_b;
                let k_tangent = ba.inv_mass
                    + bb.inv_mass
                    + ba.inv_inertia * rt_a * rt_a
                    + bb.inv_inertia * rt_b * rt_b;
                let friction = f64::from(
                    config
                        .friction_combine
                        .combine(ba.friction as f32, bb.friction as f32),
                );
                let restitution = f64::from(
                    config
                        .restitution_combine
                        .combine(ba.restitution as f32, bb.restitution as f32),
                );
                let (normal_impulse, tangent_impulse) =
                    self.carried.get(&(a, b)).copied().unwrap_or((0.0, 0.0));
                let mut row = Row {
                    a,
                    b,
                    normal,
                    tangent,
                    ra,
                    rb,
                    normal_mass: 1.0 / k_normal,
                    tangent_mass: 1.0 / k_tangent,
                    friction,
                    bias: 0.0,
                    normal_impulse,
                    tangent_impulse,
                };
                let closing = dot(normal, self.relative_velocity(&row));
                if closing < -f64::from(config.bounce_threshold) {
                    row.bias = -restitution * closing;
                }
                rows.push(row);
            }
        }
        // Warm start.
        for row in &rows {
            let p = [
                row.normal[0] * row.normal_impulse + row.tangent[0] * row.tangent_impulse,
                row.normal[1] * row.normal_impulse + row.tangent[1] * row.tangent_impulse,
            ];
            self.push(row, p);
        }
        for _ in 0..params.velocity_iterations {
            for row in rows.iter_mut() {
                // Friction first.
                let tangent_speed = dot(self.relative_velocity(row), row.tangent);
                let limit = row.friction * row.normal_impulse;
                let new_tangent =
                    (row.tangent_impulse - row.tangent_mass * tangent_speed).clamp(-limit, limit);
                let applied = new_tangent - row.tangent_impulse;
                row.tangent_impulse = new_tangent;
                let p = [row.tangent[0] * applied, row.tangent[1] * applied];
                self.push(row, p);
                // Then the normal.
                let normal_speed = dot(self.relative_velocity(row), row.normal);
                let new_normal =
                    (row.normal_impulse - row.normal_mass * (normal_speed - row.bias)).max(0.0);
                let applied = new_normal - row.normal_impulse;
                row.normal_impulse = new_normal;
                let p = [row.normal[0] * applied, row.normal[1] * applied];
                self.push(row, p);
            }
        }
        self.carried = rows
            .iter()
            .map(|row| ((row.a, row.b), (row.normal_impulse, row.tangent_impulse)))
            .collect();
        for body in &mut self.bodies {
            if body.inv_mass == 0.0 {
                continue;
            }
            body.pos[0] += params.dt * body.vel[0];
            body.pos[1] += params.dt * body.vel[1];
        }
        // Position iterations (a circle's contact normal passes through both centres: no angular term).
        for _ in 0..params.position_iterations {
            for row in &rows {
                let (ma, mb) = (self.bodies[row.a].inv_mass, self.bodies[row.b].inv_mass);
                let d = sub(self.bodies[row.b].pos, self.bodies[row.a].pos);
                let length = dot(d, d).sqrt();
                if length <= 1e-12 {
                    continue;
                }
                let normal = [d[0] / length, d[1] / length];
                let separation = length - self.bodies[row.a].radius - self.bodies[row.b].radius;
                let c = (params.baumgarte * (separation + params.linear_slop))
                    .clamp(-params.max_linear_correction, 0.0);
                let impulse = -c / (ma + mb);
                for k in 0..2 {
                    self.bodies[row.a].pos[k] -= ma * impulse * normal[k];
                    self.bodies[row.b].pos[k] += mb * impulse * normal[k];
                }
            }
        }
    }
}

/// A fixture body: where it starts, how it moves, how heavy and how big it is (a static body has `mass == 0`).
#[derive(Clone, Copy)]
pub(super) struct FixtureBody {
    pub pos: [f32; 2],
    pub vel: [f32; 2],
    pub mass: f32,
    pub radius: f32,
    pub friction: f32,
    pub restitution: f32,
}

/// The port's bodies of a fixture: circles with no friction, no restitution and no damping (the oracle's material).
pub(super) fn port_bodies(fixture: &[FixtureBody]) -> Vec<PhysicsBody> {
    fixture
        .iter()
        .enumerate()
        .map(|(index, f)| {
            let mut body = if f.mass > 0.0 {
                PhysicsBody::new_dynamic(
                    index as u64 + 1,
                    LAYER_BIBITE,
                    f.mass,
                    f.mass * 0.5 * f.radius * f.radius,
                )
            } else {
                PhysicsBody::new_static(index as u64 + 1, LAYER_BIBITE)
            };
            body.pos = Vec2::new(f.pos[0], f.pos[1]);
            body.vel = Vec2::new(f.vel[0], f.vel[1]);
            body.linear_damping = 0.0;
            body.angular_damping = 0.0;
            let _ = body.add_collider(
                Collider::solid(Shape::circle(f.radius)).with_material(f.friction, f.restitution),
            );
            body
        })
        .collect()
}

pub(super) fn oracle_of(fixture: &[FixtureBody]) -> Oracle {
    Oracle::new(
        fixture
            .iter()
            .map(|f| OracleBody {
                pos: [f64::from(f.pos[0]), f64::from(f.pos[1])],
                vel: [f64::from(f.vel[0]), f64::from(f.vel[1])],
                ang_vel: 0.0,
                inv_mass: if f.mass > 0.0 {
                    1.0 / f64::from(f.mass)
                } else {
                    0.0
                },
                inv_inertia: if f.mass > 0.0 {
                    1.0 / f64::from(f.mass * 0.5 * f.radius * f.radius)
                } else {
                    0.0
                },
                radius: f64::from(f.radius),
                friction: f64::from(f.friction),
                restitution: f64::from(f.restitution),
            })
            .collect(),
    )
}

/// What a run of the port differs from the oracle by: per tick, the largest velocity and displacement differences relative to the oracle's own
/// largest value of that tick (so a pile at rest does not turn rounding into a percentage).
#[derive(Debug, Clone)]
pub(super) struct Deviation {
    /// Per tick: (largest |velocity difference|, largest |velocity| of the oracle, largest |displacement difference|, largest |displacement| of the oracle).
    pub ticks: Vec<(f64, f64, f64, f64)>,
}

impl Deviation {
    /// The worst relative difference over the ticks (velocity and displacement).
    pub fn worst(&self) -> f64 {
        self.ticks
            .iter()
            .flat_map(|&(dv, v, dx, x)| [dv / v.max(1e-3), dx / x.max(1e-4)])
            .fold(0.0, f64::max)
    }
}

pub(super) fn run(fixture: &[FixtureBody], ticks: usize) -> Deviation {
    let config = PhysicsConfig::default();
    let dt = 1.0_f32 / 30.0;
    let params = OracleParams::from_config(&config, dt);
    let mut oracle = oracle_of(fixture);
    let mut bodies = port_bodies(fixture);
    let mut scratch = PhysicsScratch::new();
    let mut out = Vec::new();
    for _ in 0..ticks {
        let before: Vec<[f64; 2]> = oracle.bodies.iter().map(|b| b.pos).collect();
        oracle.step(&params, &config);
        let before_port: Vec<Vec2> = bodies.iter().map(|b| b.pos).collect();
        step(&mut bodies, &config, dt, &mut scratch);
        let (mut dv, mut v, mut dx, mut x) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
        for (index, o) in oracle.bodies.iter().enumerate() {
            let p = &bodies[index];
            let ov = [o.vel[0], o.vel[1]];
            let pv = [f64::from(p.vel.x), f64::from(p.vel.y)];
            let od = sub(o.pos, before[index]);
            let pd = [
                f64::from(p.pos.x - before_port[index].x),
                f64::from(p.pos.y - before_port[index].y),
            ];
            dv = dv.max(dot(sub(ov, pv), sub(ov, pv)).sqrt());
            v = v.max(dot(ov, ov).sqrt());
            dx = dx.max(dot(sub(od, pd), sub(od, pd)).sqrt());
            x = x.max(dot(od, od).sqrt());
        }
        out.push((dv, v, dx, x));
    }
    Deviation { ticks: out }
}

/// Material of a fixture's circles.
#[derive(Clone, Copy)]
pub(super) struct Material {
    pub friction: f32,
    pub restitution: f32,
}

/// No friction and no bounce: the oracle's plain contact.
pub(super) const PLAIN: Material = Material {
    friction: 0.0,
    restitution: 0.0,
};
/// Bounce only / friction only (to tell which of the two a deviation comes from).
pub(super) const BOUNCE: Material = Material {
    friction: 0.0,
    restitution: prefab::PLANT_RESTITUTION,
};
pub(super) const GRIP: Material = Material {
    friction: prefab::PLANT_FRICTION,
    restitution: 0.0,
};
/// A plant pellet (`prefab::PLANT_*`).
pub(super) const PLANT: Material = Material {
    friction: prefab::PLANT_FRICTION,
    restitution: prefab::PLANT_RESTITUTION,
};

/// A chain of `n` equal circles at rest, overlapping their neighbours by 0.001 (inside the slop: nothing to push out), and a mover of the same size
/// that starts `gap` away with speed `speed` towards them.
pub(super) fn chain(n: usize, gap: f32, speed: f32, m: Material) -> Vec<FixtureBody> {
    let r = 2.5;
    let mut out = vec![FixtureBody {
        pos: [-(2.0 * r + gap), 0.0],
        vel: [speed, 0.0],
        mass: 1.0,
        radius: r,
        friction: m.friction,
        restitution: m.restitution,
    }];
    for i in 0..n {
        out.push(FixtureBody {
            pos: [i as f32 * (2.0 * r - 0.001), 0.0],
            vel: [0.0, 0.0],
            mass: 1.0,
            radius: r,
            friction: m.friction,
            restitution: m.restitution,
        });
    }
    out
}

/// A circle driving into a static circle.
pub(super) fn wall(gap: f32, speed: f32, m: Material) -> Vec<FixtureBody> {
    vec![
        FixtureBody {
            pos: [-(2.5 + 20.0 + gap), 0.0],
            vel: [speed, 0.0],
            mass: 1.0,
            radius: 2.5,
            friction: m.friction,
            restitution: m.restitution,
        },
        FixtureBody {
            pos: [0.0, 0.0],
            vel: [0.0, 0.0],
            mass: 0.0,
            radius: 20.0,
            friction: m.friction,
            restitution: m.restitution,
        },
    ]
}

/// A hexagonal cluster (a circle and the six around it, overlapping by 0.001) and a mover.
pub(super) fn hex_cluster(gap: f32, speed: f32, m: Material) -> Vec<FixtureBody> {
    let r = 2.5_f32;
    let spacing = 2.0 * r - 0.001;
    let mut out = vec![FixtureBody {
        pos: [-(spacing + r + r + gap), 0.3],
        vel: [speed, 0.0],
        mass: 1.0,
        radius: r,
        friction: m.friction,
        restitution: m.restitution,
    }];
    out.push(FixtureBody {
        pos: [0.0, 0.0],
        vel: [0.0, 0.0],
        mass: 1.0,
        radius: r,
        friction: m.friction,
        restitution: m.restitution,
    });
    for k in 0..6 {
        let a = k as f32 * std::f32::consts::FRAC_PI_3;
        out.push(FixtureBody {
            pos: [spacing * a.cos(), spacing * a.sin()],
            vel: [0.0, 0.0],
            mass: 1.0,
            radius: r,
            friction: m.friction,
            restitution: m.restitution,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Within the 10 % of D1; the fixtures that hold today are far inside it.
    const TOLERANCE: f64 = 0.10;

    #[test]
    fn the_oracle_matches_the_closed_form_of_a_head_on_pair() {
        // Two equal masses at 10 and 0 u/s, touching, no bounce: one contact, solved in the first sweep, both leave at 5 u/s.
        let fixture = [
            FixtureBody {
                pos: [0.0, 0.0],
                vel: [10.0, 0.0],
                mass: 1.0,
                radius: 2.5,
                friction: 0.0,
                restitution: 0.0,
            },
            FixtureBody {
                pos: [4.999, 0.0],
                vel: [0.0, 0.0],
                mass: 1.0,
                radius: 2.5,
                friction: 0.0,
                restitution: 0.0,
            },
        ];
        let mut oracle = oracle_of(&fixture);
        let config = PhysicsConfig::default();
        oracle.step(&OracleParams::from_config(&config, 1.0 / 30.0), &config);
        assert!((oracle.bodies[0].vel[0] - 5.0).abs() < 1e-12);
        assert!((oracle.bodies[1].vel[0] - 5.0).abs() < 1e-12);
        // A mover against a static body stops (the impulse removes the whole closing speed), and with e = 0.4 it leaves at 0.4 of it.
        for (restitution, expected) in [(0.0, 0.0), (0.4, -4.0)] {
            let fixture = [
                FixtureBody {
                    pos: [0.0, 0.0],
                    vel: [10.0, 0.0],
                    mass: 1.0,
                    radius: 2.5,
                    friction: 0.0,
                    restitution,
                },
                FixtureBody {
                    pos: [4.999, 0.0],
                    vel: [0.0, 0.0],
                    mass: 0.0,
                    radius: 2.5,
                    friction: 0.0,
                    restitution,
                },
            ];
            let mut oracle = oracle_of(&fixture);
            oracle.step(&OracleParams::from_config(&config, 1.0 / 30.0), &config);
            assert!(
                (oracle.bodies[0].vel[0] - expected).abs() < 1e-6,
                "e = {restitution}: {}",
                oracle.bodies[0].vel[0]
            );
        }
    }

    fn assert_within(name: &str, fixture: &[FixtureBody]) {
        let deviation = run(fixture, 9);
        assert!(
            deviation.worst() <= TOLERANCE,
            "{name}: the port differs from the Box2D 2.4 oracle by {:.1} % (limit {:.0} %): {:?}",
            deviation.worst() * 100.0,
            TOLERANCE * 100.0,
            deviation.ticks
        );
    }

    /// Contact without bounce: the port's circle contacts already follow the oracle (what the audit found: the gap is not here).
    #[test]
    fn plain_and_gripping_circles_follow_the_oracle() {
        for (name, m) in [("plain", PLAIN), ("grip", GRIP)] {
            for n in [2, 5, 20] {
                assert_within(&format!("{name} chain {n}"), &chain(n, 0.5, 10.0, m));
            }
            assert_within(&format!("{name} wall"), &wall(0.5, 10.0, m));
            assert_within(&format!("{name} hex cluster"), &hex_cluster(0.5, 10.0, m));
        }
    }

    /// SPEC-003 test 1: contact with bounce (the plant pellets' 0.4). Was red until stage 2: the port applied the bounce after the iterations
    /// (`apply_restitution`) where Box2D 2.4 fixes it as a `velocityBias` of the contact, so the first 5 ticks differ by 29 - 89 %.
    #[test]
    fn bouncing_circles_follow_the_oracle() {
        for (name, m) in [("bounce", BOUNCE), ("plant", PLANT)] {
            for n in [2, 5, 20] {
                assert_within(&format!("{name} chain {n}"), &chain(n, 0.5, 10.0, m));
            }
            assert_within(&format!("{name} wall"), &wall(0.5, 10.0, m));
            assert_within(&format!("{name} hex cluster"), &hex_cluster(0.5, 10.0, m));
        }
    }
}

#[cfg(test)]
mod jam_probe {
    use super::*;

    /// A grid of pellets walled in by static circles, and a heavy driver (a bibite) pushing into it at `drive` u/s.
    fn jam(spacing: f32, drive: f32, m: Material) -> Vec<FixtureBody> {
        let mut fixture = Vec::new();
        let side = 15;
        for i in 0..side {
            for j in 0..side {
                let jitter = ((i * 31 + j * 17) % 7) as f32 * 0.05;
                fixture.push(FixtureBody {
                    pos: [i as f32 * spacing + jitter, j as f32 * spacing - jitter],
                    vel: [0.0; 2],
                    mass: 1.0,
                    radius: 2.5,
                    friction: m.friction,
                    restitution: m.restitution,
                });
            }
        }
        let size = side as f32 * spacing;
        for k in -2..(side * 2 + 2) {
            let t = k as f32 * spacing * 0.5;
            for pos in [[t, -8.0], [t, size + 4.0], [-8.0, t], [size + 4.0, t]] {
                fixture.push(FixtureBody {
                    pos,
                    vel: [0.0; 2],
                    mass: 0.0,
                    radius: 5.0,
                    friction: m.friction,
                    restitution: m.restitution,
                });
            }
        }
        fixture.push(FixtureBody {
            pos: [-4.0, size * 0.5],
            vel: [drive, 0.0],
            mass: 20.0,
            radius: 6.0,
            friction: m.friction,
            restitution: m.restitution,
        });
        fixture
    }

    /// The fastest pellet of a jam over 300 ticks, in the port and in the oracle (the driver is held at `drive` u/s).
    fn peaks(spacing: f32, drive: f32, m: Material, config: &PhysicsConfig) -> (f32, f64) {
        let fixture = jam(spacing, drive, m);
        let params = OracleParams::from_config(config, 1.0 / 30.0);
        let mut oracle = oracle_of(&fixture);
        let mut bodies = port_bodies(&fixture);
        let mut scratch = PhysicsScratch::new();
        let driver = bodies.len() - 1;
        let (mut port, mut reference) = (0.0_f32, 0.0_f64);
        for _ in 0..300 {
            bodies[driver].vel.x = drive;
            oracle.bodies[driver].vel[0] = f64::from(drive);
            oracle.step(&params, config);
            step(&mut bodies, config, 1.0 / 30.0, &mut scratch);
            for body in &bodies[..225] {
                let speed = body.vel.length();
                assert!(speed.is_finite(), "NaN velocity (spacing {spacing})");
                port = port.max(speed);
            }
            for body in &oracle.bodies[..225] {
                reference =
                    reference.max((body.vel[0] * body.vel[0] + body.vel[1] * body.vel[1]).sqrt());
            }
        }
        (port, reference)
    }

    /// The slack of D1 (10 %): the jam is chaotic (the contacts' order is not Box2D's), so two equal solvers differ by a few percent in a peak.
    const MARGIN: f64 = 0.10;

    /// SPEC-003 test 2 (D6): over the sweep of dense jams (spacing 3.6 - 4.6 for pellets of diameter 5: overlapping by 0.4 u or more; at 5.0 they only touch
    /// and there is no jam), the fastest pellet of the port stays under the fastest the Box2D 2.4 oracle reaches in the sweep of the same material, plus the
    /// 10 % of D1 (the throw of a dense jam is the bounce of the contacts, and the oracle throws as well), and under `max_translation_speed`.
    #[test]
    fn a_dense_jam_throws_no_faster_than_the_oracle_does() {
        let config = PhysicsConfig::default();
        let drive = 20.0_f32;
        for (name, m) in [
            ("plain", PLAIN),
            ("grip", GRIP),
            ("bounce", BOUNCE),
            ("plant", PLANT),
        ] {
            let runs: Vec<(f32, f32, f64)> = [3.6_f32, 3.8, 4.0, 4.2, 4.4, 4.6]
                .iter()
                .map(|&spacing| {
                    let (port, reference) = peaks(spacing, drive, m, &config);
                    (spacing, port, reference)
                })
                .collect();
            let bound = runs.iter().map(|run| run.2).fold(0.0, f64::max) * (1.0 + MARGIN);
            for (spacing, port, _) in runs {
                assert!(
                    f64::from(port) <= bound && port <= config.max_translation_speed,
                    "{name}, spacing {spacing}: a pellet left at {port} u/s, the oracle's sweep peaks at {bound:.1} u/s"
                );
            }
        }
    }

    /// A measurement, not a test (`--ignored --nocapture`): the fastest pellet of a jam against the oracle's, for SPEC-003 decision D6.
    #[test]
    #[ignore = "measurement probe"]
    fn jam_speed() {
        for (label, spacing, drive, m) in [
            ("plant 4.6 drive 20", 4.6_f32, 20.0_f32, PLANT),
            ("plant 4.0 drive 20", 4.0, 20.0, PLANT),
            ("plant 4.6 drive 60", 4.6, 60.0, PLANT),
            ("plain 4.6 drive 20", 4.6, 20.0, PLAIN),
        ] {
            let fixture = jam(spacing, drive, m);
            let config = PhysicsConfig::default();
            let mut bodies = port_bodies(&fixture);
            let mut scratch = PhysicsScratch::new();
            let driver = bodies.len() - 1;
            let (mut peak, mut peak_at) = (0.0_f32, 0);
            for t in 0..300 {
                bodies[driver].vel.x = drive;
                step(&mut bodies, &config, 1.0 / 30.0, &mut scratch);
                let top = bodies[..225]
                    .iter()
                    .map(|b| b.vel.length())
                    .fold(0.0, f32::max);
                assert!(top.is_finite());
                if top > peak {
                    peak = top;
                    peak_at = t + 1;
                }
            }
            let params = OracleParams::from_config(&config, 1.0 / 30.0);
            let mut oracle = oracle_of(&fixture);
            let (mut opeak, mut opeak_at) = (0.0_f64, 0);
            for t in 0..300 {
                oracle.bodies[driver].vel[0] = f64::from(drive);
                oracle.step(&params, &config);
                let top = oracle.bodies[..225]
                    .iter()
                    .map(|b| (b.vel[0] * b.vel[0] + b.vel[1] * b.vel[1]).sqrt())
                    .fold(0.0, f64::max);
                if top > opeak {
                    opeak = top;
                    opeak_at = t + 1;
                }
            }
            println!("{label}: oracle peak {opeak:.2} at tick {opeak_at}");
            println!(
                "{label}: pellet peak {peak:.2} u/s ({:.2} x drive) at tick {peak_at}",
                peak / drive
            );
        }
    }
}
