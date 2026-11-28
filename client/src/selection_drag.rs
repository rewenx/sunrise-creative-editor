use crate::{State, protocol::*};
use mod_api::ClientHost;

pub const REACH: f32 = 200.;

#[derive(Clone, Copy)]
pub struct Ray {
    pub origin: [f64; 3],
    pub direction: [f64; 3],
}

impl Ray {
    pub fn player(h: &dyn ClientHost) -> Option<Self> {
        let entity = h.local_player()?.entity();
        let origin = entity.eye_position(h)?;
        let [yaw, pitch] = entity
            .rotation(h)?
            .map(|angle| f64::from(angle).to_radians());
        let direction = [
            -yaw.sin() * pitch.cos(),
            -pitch.sin(),
            yaw.cos() * pitch.cos(),
        ];
        Some(Self { origin, direction })
    }

    fn at(self, distance: f64) -> [f64; 3] {
        std::array::from_fn(|i| self.origin[i] + self.direction[i] * distance)
    }

    pub fn face(self, bounds: Bounds) -> Option<(usize, bool, f64)> {
        let mut enter = (0, false, f64::NEG_INFINITY);
        let mut leave = (0, true, f64::INFINITY);
        for axis in 0..3 {
            let low = f64::from(bounds.min[axis]);
            let high = f64::from(bounds.max[axis]) + 1.;
            let speed = self.direction[axis];
            if speed.abs() < 1e-8 {
                if !(low..=high).contains(&self.origin[axis]) {
                    return None;
                }
                continue;
            }
            let t_low = (low - self.origin[axis]) / speed;
            let t_high = (high - self.origin[axis]) / speed;
            let (near, far) = if speed > 0. {
                (t_low, t_high)
            } else {
                (t_high, t_low)
            };
            if near > enter.2 {
                enter = (axis, speed < 0., near);
            }
            if far < leave.2 {
                leave = (axis, speed > 0., far);
            }
        }
        let hit = if enter.2 >= 0. { enter } else { leave };
        (enter.2 <= leave.2 && (0. ..=f64::from(REACH)).contains(&hit.2)).then_some(hit)
    }
}

#[derive(Clone, Copy)]
enum Grip {
    Face { axis: usize, corner: usize },
    Corner { depth: usize, corner: usize },
}

pub struct Drag {
    start: [Point; 2],
    pub preview: [Point; 2],
    held: [f64; 3],
    grip: Grip,
}

impl Drag {
    fn begin(h: &dyn ClientHost, a: Point, b: Point) -> Option<Self> {
        let ray = Ray::player(h)?;
        let (axis, high, distance) = ray.face(Bounds::between(a, b))?;
        let held = ray.at(distance);
        if let Some(block) = h.raycast(REACH) {
            let point = [block.x, block.y, block.z];
            if separation(point, ray.origin) + 0.15 < distance {
                return None;
            }
        }
        let start = [a, b];
        let named = start.iter().position(|corner| {
            (0..3).all(|i| {
                (f64::from(corner[i]) - 0.08..=f64::from(corner[i]) + 1.08).contains(&held[i])
            })
        });
        let grip = if let Some(corner) = named {
            // Move across the clicked face's plane, including inward from its corner.
            let depth = axis;
            Grip::Corner { depth, corner }
        } else {
            let corner = usize::from(if high {
                b[axis] >= a[axis]
            } else {
                b[axis] < a[axis]
            });
            Grip::Face { axis, corner }
        };
        Some(Self {
            start,
            preview: start,
            held,
            grip,
        })
    }

    pub fn update(&mut self, ray: Ray) {
        let mut result = self.start;
        let shift = |amount: f64| amount.round().clamp(-f64::from(REACH), f64::from(REACH)) as i32;
        match self.grip {
            Grip::Face { axis, corner } => {
                // Closest point between the new aim ray and the line along the face normal.
                let transverse = 1. - ray.direction[axis].powi(2);
                if transverse < 1e-6 {
                    return;
                }
                let distance = (0..3)
                    .filter(|&i| i != axis)
                    .map(|i| (self.held[i] - ray.origin[i]) * ray.direction[i])
                    .sum::<f64>()
                    / transverse;
                if distance < 0. {
                    return;
                }
                let new = self.start[corner][axis]
                    .saturating_add(shift(ray.at(distance)[axis] - self.held[axis]));
                let other = self.start[1 - corner][axis];
                result[corner][axis] = if self.start[corner][axis] > other
                    || (self.start[corner][axis] == other && corner == 1)
                {
                    new.max(other)
                } else {
                    new.min(other)
                };
            }
            Grip::Corner { depth, corner } => {
                if ray.direction[depth].abs() < 1e-6 {
                    return;
                }
                let distance = (self.held[depth] - ray.origin[depth]) / ray.direction[depth];
                if distance < 0. {
                    return;
                }
                let aimed = ray.at(distance);
                for axis in (0..3).filter(|&axis| axis != depth) {
                    result[corner][axis] = self.start[corner][axis]
                        .saturating_add(shift(aimed[axis] - self.held[axis]));
                }
            }
        }
        self.preview = result;
    }
}

fn separation(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.into_iter()
        .zip(b)
        .map(|(a, b)| (a - b).powi(2))
        .sum::<f64>()
        .sqrt()
}

impl State {
    pub fn toggle_drag(&mut self, h: &dyn ClientHost) {
        if let Some(mut drag) = self.drag.take() {
            if let Some(ray) = Ray::player(h) {
                drag.update(ray);
            }
            let [a, b] = drag.preview;
            self.set_selection(Some(a), Some(b));
            return;
        }
        self.drag = self.a.zip(self.b).and_then(|(a, b)| Drag::begin(h, a, b));
        if self.drag.is_none() {
            self.notify("Aim at a selection face or corner to drag it");
        }
    }

    pub fn render_corners(&self) -> [Option<Point>; 2] {
        self.drag
            .as_ref()
            .map_or([self.a, self.b], |drag| drag.preview.map(Some))
    }
}
