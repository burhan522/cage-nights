//! The ring: a polygon on flat ground.
pub type V3 = [f32; 3];

/// Eight, like a real cage.
pub const SIDES: usize = 8;
const STEP: f32 = std::f32::consts::TAU / SIDES as f32;

pub fn flat(a: V3, b: V3) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The angle of a direction. Taken in double: the single one of the newest C library is not there on older systems.
pub fn angle(y: f32, x: f32) -> f32 {
    f64::from(y).atan2(f64::from(x)) as f32
}

/// Heading in radians of the way from `a` to `b`: 0 looks along +y, growing counter-clockwise.
pub fn heading(a: V3, b: V3) -> f32 {
    angle(-(b[0] - a[0]), b[1] - a[1])
}

pub fn facing(heading: f32) -> [f32; 2] {
    [-heading.sin(), heading.cos()]
}

/// Smallest angle between two headings, 0 to pi.
pub fn turn(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(std::f32::consts::TAU);
    d.min(std::f32::consts::TAU - d)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub centre: V3,
    /// Distance from the centre to the middle of each side.
    pub inner: f32,
    /// Where the door side lies, seen from the centre. The door is side 0.
    pub door: f32,
}

impl Ring {
    pub fn inside(&self, p: V3, margin: f32) -> bool {
        let (dx, dy) = (p[0] - self.centre[0], p[1] - self.centre[1]);
        (0..SIDES).all(|i| {
            let a = self.door + STEP * i as f32;
            dx * a.cos() + dy * a.sin() <= self.inner + margin
        }) && (p[2] - self.centre[2]).abs() < 4.0
    }

    /// Middle of one side, and its direction seen from the centre.
    pub fn side(&self, i: usize) -> (V3, f32) {
        let a = self.door + STEP * i as f32;
        ([self.centre[0] + self.inner * a.cos(), self.centre[1] + self.inner * a.sin(), self.centre[2]], a)
    }

    pub fn side_length(&self) -> f32 {
        2.0 * self.inner * (std::f32::consts::PI / SIDES as f32).tan()
    }

    pub fn at(&self, angle: f32, radius: f32) -> V3 {
        [self.centre[0] + radius * angle.cos(), self.centre[1] + radius * angle.sin(), self.centre[2]]
    }
}

/// How far a spot's ground heights spread; `None` when a height is missing.
pub fn spread(heights: &[Option<f32>]) -> Option<f32> {
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for h in heights {
        let h = (*h)?;
        low = low.min(h);
        high = high.max(h);
    }
    (low <= high).then_some(high - low)
}

/// Spots to try around an anchor, nearest first.
pub fn candidates(anchor: V3, reach: f32) -> Vec<V3> {
    let mut out = vec![anchor];
    let mut r = 6.0;
    while r <= reach {
        let n = (r * 0.9) as usize;
        for i in 0..n {
            let a = std::f32::consts::TAU * i as f32 / n as f32 + r;
            out.push([anchor[0] + r * a.cos(), anchor[1] + r * a.sin(), anchor[2]]);
        }
        r += 6.0;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ring_is_a_polygon() {
        let ring = Ring { centre: [100.0, 50.0, 2.0], inner: 4.5, door: 0.0 };
        assert!(ring.inside([104.4, 50.0, 2.0], 0.0));
        assert!(!ring.inside([104.6, 50.0, 2.0], 0.0));
        let corner = ring.at(std::f32::consts::PI / SIDES as f32, 4.6);
        assert!(ring.inside(corner, 0.0), "corners reach further than the middle of a side");
        assert!(!ring.inside([100.0, 50.0, 9.0], 0.0));
        let total: f32 = ring.side_length() * SIDES as f32;
        assert!(total > std::f32::consts::TAU * 4.5 && total < 31.0);
    }

    #[test]
    fn headings_match_the_way_walked() {
        for (to, want) in [([0.0, 1.0, 0.0], 0.0), ([-1.0, 0.0, 0.0], std::f32::consts::FRAC_PI_2)] {
            let h = heading([0.0; 3], to);
            assert!((h - want).abs() < 1e-5);
            let f = facing(h);
            assert!((f[0] - to[0]).abs() < 1e-5 && (f[1] - to[1]).abs() < 1e-5);
        }
        assert!((turn(0.1, std::f32::consts::TAU - 0.1) - 0.2).abs() < 1e-5);
    }

    #[test]
    fn ground_needs_every_height() {
        assert_eq!(spread(&[Some(1.0), None]), None);
        assert_eq!(spread(&[Some(1.0), Some(1.5)]), Some(0.5));
        assert_eq!(spread(&[]), None);
        assert_eq!(candidates([1.0, 2.0, 3.0], 12.0)[0], [1.0, 2.0, 3.0]);
    }
}
