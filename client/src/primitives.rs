use crate::{edit, protocol::*, schematic::Schematic};
use mod_api::{BlockState, Host, HostBlockStates};
use mod_serde::{Deserialize, Serialize};

pub fn solid_block(h: &dyn Host, name: &str, state: BlockState) -> bool {
    let name = edit::block(name);
    edit::is_air(name)
        || (!matches!(name, "minecraft:water" | "minecraft:lava")
            && h.state_outline(state)
                .is_some_and(|boxes| boxes == [[0., 0., 0., 1., 1., 1.]]))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(crate = "mod_serde")]
pub enum Primitive {
    #[default]
    Spheroid,
    Cuboid,
    Cylinder,
    Pyramid,
    Cone,
    Dome,
    Torus,
    Wedge,
}

impl Primitive {
    pub const ALL: [Self; 8] = [
        Self::Spheroid,
        Self::Cuboid,
        Self::Cylinder,
        Self::Pyramid,
        Self::Cone,
        Self::Dome,
        Self::Torus,
        Self::Wedge,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Spheroid => "Spheroid",
            Self::Cuboid => "Cuboid",
            Self::Cylinder => "Cylinder",
            Self::Pyramid => "Pyramid",
            Self::Cone => "Cone",
            Self::Dome => "Dome",
            Self::Torus => "Torus",
            Self::Wedge => "Wedge",
        }
    }

    pub fn generate(
        self,
        size: Point,
        materials: &[String],
        style: FillStyle,
        hollow: bool,
    ) -> Result<Schematic, String> {
        if materials.is_empty() {
            return Err("Choose a fill block first".into());
        }
        if size.iter().any(|&side| side < 1) {
            return Err("Choose positive dimensions".into());
        }
        let bounds = Bounds {
            min: [0; 3],
            max: size.map(|side| side - 1),
        };
        if bounds.volume().is_none_or(|volume| volume > MAX_EDIT) {
            return Err("Choose positive dimensions with a volume of at most 65,536 blocks".into());
        }
        let gradient = match style {
            FillStyle::Gradient {
                direction,
                dithering,
            } => Some((
                direction,
                edit::gradient_range(bounds, direction),
                dithering,
            )),
            FillStyle::Weighted { weights } if !edit::valid_weights(&weights, materials.len()) => {
                return Err("Enter a positive weight for each mix block".into());
            }
            FillStyle::Solid | FillStyle::Weighted { .. } => None,
        };
        let cells = bounds
            .cells()
            .filter(|&point| self.contains(point, size))
            .map(|point| {
                let index = match style {
                    FillStyle::Weighted { weights } => edit::weighted_index(point, &weights),
                    _ => gradient.map_or(0, |(direction, range, dithering)| {
                        edit::gradient_index(point, direction, range, materials.len(), dithering)
                    }),
                };
                let interior = hollow
                    && (0..3).all(|axis| {
                        [-1, 1].into_iter().all(|change| {
                            let mut neighbor = point;
                            neighbor[axis] += change;
                            (0..size[axis]).contains(&neighbor[axis])
                                && self.contains(neighbor, size)
                        })
                    });
                (
                    point,
                    Voxel {
                        state: if interior {
                            edit::AIR.into()
                        } else {
                            materials[index].clone()
                        },
                        decoration: None,
                    },
                )
            })
            .collect();
        Ok(Schematic {
            extent: Some(bounds),
            cells,
            ..Default::default()
        })
    }

    fn contains(self, point: Point, size: Point) -> bool {
        let [x, y, z] = std::array::from_fn(|axis| {
            (f64::from(point[axis]) + 0.5) * 2. / f64::from(size[axis]) - 1.
        });
        let radius = x.hypot(z);
        let center = |length: i32| {
            if length % 2 == 0 {
                1. / f64::from(length)
            } else {
                0.
            }
        };
        let apex = center(size[0]).hypot(center(size[2]));
        let rise = if size[1] == 1 {
            0.
        } else {
            f64::from(point[1]) / f64::from(size[1] - 1)
        };
        match self {
            Self::Spheroid => x * x + y * y + z * z <= 1.,
            Self::Cuboid => true,
            Self::Cylinder => x * x + z * z <= 1.,
            Self::Pyramid => {
                x.abs() <= (1. - rise).max(1. / f64::from(size[0])) + 1e-9
                    && z.abs() <= (1. - rise).max(1. / f64::from(size[2])) + 1e-9
            }
            Self::Cone => radius <= (1. - rise).max(apex) + 1e-9,
            Self::Dome => radius <= (1. - rise * rise).sqrt().max(apex) + 1e-9,
            Self::Torus if size[0].min(size[2]) < 3 => x * x + z * z <= 1.,
            Self::Torus => ((radius - 0.66) / 0.34).powi(2) + y * y <= 1.,
            Self::Wedge => {
                i64::from(point[1]) * i64::from(size[0] - 1)
                    <= i64::from(point[0]) * i64::from(size[1] - 1)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dome_torus_and_wedge_have_solid_shells_and_expected_profiles() {
        let shape = |primitive: Primitive| {
            primitive
                .generate([9; 3], &["minecraft:stone".into()], FillStyle::Solid, true)
                .unwrap()
        };
        let dome = shape(Primitive::Dome);
        assert!(dome.cells.contains_key(&[4, 8, 4]));
        assert!(!dome.cells.contains_key(&[0, 8, 4]));
        assert!(edit::is_air(&dome.cells[&[4, 3, 4]].state));
        let torus = shape(Primitive::Torus);
        assert!(!torus.cells.keys().any(|p| p[0] == 4 && p[2] == 4));
        assert!(torus.cells.contains_key(&[7, 8, 4]));
        let wedge = shape(Primitive::Wedge);
        assert!(!wedge.cells.contains_key(&[0, 1, 4]));
        assert!(wedge.cells.contains_key(&[8, 8, 4]));
        assert!(edit::is_air(&wedge.cells[&[5, 2, 4]].state));
        for primitive in Primitive::ALL {
            assert_eq!(
                primitive
                    .generate([1; 3], &[edit::AIR.into()], FillStyle::Solid, true)
                    .unwrap()
                    .cells
                    .len(),
                1
            );
        }
    }

    #[test]
    fn hollow_cuboid_clears_only_its_interior() {
        let shell = Primitive::Cuboid
            .generate(
                [5, 4, 3],
                &["minecraft:stone".into()],
                FillStyle::Solid,
                true,
            )
            .unwrap();
        assert_eq!(shell.cells.len(), 60);
        for (pos, voxel) in shell.cells {
            let inside = [1..4, 1..3, 1..2]
                .iter()
                .zip(pos)
                .all(|(axis, coordinate)| axis.contains(&coordinate));
            assert_eq!(edit::is_air(&voxel.state), inside, "{pos:?}");
        }
    }
}
