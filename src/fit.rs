// SPDX-License-Identifier: MIT
//! How one thing sits in the space of another: a turn, a size, and a move after them.

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fit {
    pub r: [[f32; 3]; 3],
    pub t: [f32; 3],
    pub k: f32,
}

const LEVEL: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

impl Fit {
    pub const STILL: Fit = Fit { r: LEVEL, t: [0.0; 3], k: 1.0 };

    pub fn shift(t: [f32; 3]) -> Self {
        Fit { t, ..Self::STILL }
    }

    pub fn size(k: f32) -> Self {
        Fit { k, ..Self::STILL }
    }

    pub fn turn(r: [[f32; 3]; 3]) -> Self {
        Fit { r, ..Self::STILL }
    }

    pub fn x(degrees: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Self::turn([[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]])
    }

    pub fn y(degrees: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Self::turn([[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]])
    }

    pub fn z(degrees: f32) -> Self {
        let (s, c) = degrees.to_radians().sin_cos();
        Self::turn([[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]])
    }

    /// The shortest turn that brings the unit direction `from` to `to`.
    pub fn between(from: [f32; 3], to: [f32; 3]) -> Self {
        let axis = cross(from, to);
        let cos = dot(from, to);
        // Upside down: any way round is as short, and none is worth a jump.
        if cos < -0.999 {
            return Self::STILL;
        }
        let k = 1.0 / (1.0 + cos);
        let skew = [[0.0, -axis[2], axis[1]], [axis[2], 0.0, -axis[0]], [-axis[1], axis[0], 0.0]];
        Self::turn(std::array::from_fn(|i| {
            std::array::from_fn(|j| axis[i] * axis[j] * k + skew[i][j] + if i == j { cos } else { 0.0 })
        }))
    }

    /// `self`, applied after `b`.
    pub fn of(self, b: Fit) -> Fit {
        let r = std::array::from_fn(|i| {
            std::array::from_fn(|j| (0..3).map(|k| self.r[i][k] * b.r[k][j]).sum())
        });
        Fit { r, t: self.at(b.t), k: self.k * b.k }
    }

    pub fn at(&self, p: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|i| self.t[i] + self.k * (0..3).map(|j| self.r[i][j] * p[j]).sum::<f32>())
    }

    pub fn undone(self) -> Fit {
        let r: [[f32; 3]; 3] = std::array::from_fn(|i| std::array::from_fn(|j| self.r[j][i]));
        let k = 1.0 / self.k;
        let t = std::array::from_fn(|i| -k * (0..3).map(|j| r[i][j] * self.t[j]).sum::<f32>());
        Fit { r, t, k }
    }

    /// The same on the other side of the view.
    pub fn mirrored(mut self) -> Fit {
        self.t[0] = -self.t[0];
        for i in 0..3 {
            for j in 0..3 {
                if (i == 0) != (j == 0) {
                    self.r[i][j] = -self.r[i][j];
                }
            }
        }
        self
    }

    /// Pitch, yaw and roll in degrees, as the game's hand pose takes them: roll first.
    pub fn angles(&self) -> [f32; 3] {
        let r = &self.r;
        let yaw = r[0][2].clamp(-1.0, 1.0).asin();
        // Looking straight along the pitch axis, pitch and roll are one turn: give it to pitch.
        let (pitch, roll) = if r[0][2].abs() > 0.99999 {
            (r[2][1].atan2(r[1][1]), 0.0)
        } else {
            ((-r[1][2]).atan2(r[2][2]), (-r[0][1]).atan2(r[0][0]))
        };
        [pitch, yaw, roll].map(f32::to_degrees)
    }

    /// From a move and the game's three angles.
    pub fn from_angles(t: [f32; 3], [pitch, yaw, roll]: [f32; 3], k: f32) -> Fit {
        Fit { t, k, ..Self::x(pitch).of(Self::y(yaw)).of(Self::z(roll)) }
    }

    /// One turn about an axis through the origin: the axis and the degrees.
    pub fn about(&self) -> ([f32; 3], f32) {
        let r = &self.r;
        let [x, y, z, w] = quaternion(r);
        let long = (x * x + y * y + z * z).sqrt();
        if long < 1e-6 {
            return ([0.0, 1.0, 0.0], 0.0);
        }
        ([x / long, y / long, z / long], 2.0 * long.atan2(w).to_degrees())
    }

    pub fn sane(&self) -> bool {
        self.k.is_finite() && self.k > 0.0 && self.t.iter().chain(self.r.iter().flatten()).all(|v| v.is_finite())
    }
}

pub fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn unit(a: [f32; 3]) -> [f32; 3] {
    let long = dot(a, a).sqrt().max(1e-6);
    a.map(|v| v / long)
}

/// A turn as x, y, z, w.
pub fn quaternion(r: &[[f32; 3]; 3]) -> [f32; 4] {
    let trace = r[0][0] + r[1][1] + r[2][2];
    let q = if trace > 0.0 {
        [r[2][1] - r[1][2], r[0][2] - r[2][0], r[1][0] - r[0][1], 1.0 + trace]
    } else if r[0][0] > r[1][1] && r[0][0] > r[2][2] {
        [1.0 + r[0][0] - r[1][1] - r[2][2], r[0][1] + r[1][0], r[0][2] + r[2][0], r[2][1] - r[1][2]]
    } else if r[1][1] > r[2][2] {
        [r[0][1] + r[1][0], 1.0 + r[1][1] - r[0][0] - r[2][2], r[1][2] + r[2][1], r[0][2] - r[2][0]]
    } else {
        [r[0][2] + r[2][0], r[1][2] + r[2][1], 1.0 + r[2][2] - r[0][0] - r[1][1], r[1][0] - r[0][1]]
    };
    let long = q.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-12);
    q.map(|v| v / long)
}

/// The turn of a quaternion of any length.
pub fn turned(q: [f32; 4]) -> Fit {
    let long = q.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-12);
    let [x, y, z, w] = q.map(|v| v / long);
    Fit::turn([
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
        [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn near(a: &Fit, b: &Fit) -> bool {
        [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
            .iter()
            .all(|p| a.at(*p).iter().zip(b.at(*p)).all(|(x, y)| (x - y).abs() < 2e-3))
    }

    fn some() -> impl Iterator<Item = Fit> {
        (-180..=180).step_by(30).flat_map(|pitch| {
            (-90..=90).step_by(15).flat_map(move |yaw| {
                (-180..=180).step_by(30).map(move |roll| {
                    Fit::from_angles([0.1, 0.2, 0.3], [pitch as f32, yaw as f32, roll as f32], 1.25)
                })
            })
        })
    }

    #[test]
    fn a_turn_survives_being_split_and_rebuilt() {
        for m in some() {
            assert!(near(&m, &Fit::from_angles(m.t, m.angles(), m.k)), "{m:?}");
            assert!(near(&m, &Fit { t: m.t, k: m.k, ..turned(quaternion(&m.r)) }), "{m:?}");
            assert!(near(&m.of(m.undone()), &Fit::STILL));
            assert!(near(&m.mirrored().mirrored(), &m));
        }
    }

    #[test]
    fn one_turn_about_an_axis_is_the_same_turn() {
        for m in some() {
            let ([x, y, z], degrees) = m.about();
            let (s, c) = degrees.to_radians().sin_cos();
            let a = [x, y, z];
            let skew = [[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]];
            let r = std::array::from_fn(|i| {
                std::array::from_fn(|j| a[i] * a[j] * (1.0 - c) + skew[i][j] * s + if i == j { c } else { 0.0 })
            });
            assert!(near(&Fit::turn(r), &Fit::turn(m.r)), "{m:?}");
        }
    }

    #[test]
    fn the_shortest_turn_brings_one_direction_to_another() {
        let (a, b) = (unit([0.2, 0.9, -0.4]), unit([-0.5, 0.3, 0.1]));
        let got = Fit::between(a, b).at(a);
        assert!((0..3).all(|i| (got[i] - b[i]).abs() < 1e-5));
        assert_eq!(Fit::between(a, a.map(|v| -v)), Fit::STILL);
    }
}
