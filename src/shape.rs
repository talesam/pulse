//! Regular polygon walked along its perimeter at constant speed.

use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    pub fn offset(self, direction: Self, distance: f64) -> Self {
        Self::new(
            self.x + direction.x * distance,
            self.y + direction.y * distance,
        )
    }

    pub const fn orthogonal(self) -> Self {
        Self::new(self.y, -self.x)
    }
}

/// Centered on the origin, first vertex up.
pub struct Shape {
    vertices: Vec<Point>,
    side: f64,
    pub perimeter: f64,
}

impl Shape {
    pub fn new(sides: u32, radius: f64) -> Self {
        let vertices: Vec<Point> = (0..sides)
            .map(|i| {
                let (sin, cos) = (f64::from(i) / f64::from(sides) * TAU).sin_cos();
                Point::new(sin * radius, -cos * radius)
            })
            .collect();
        let side = 2.0 * radius * (TAU / f64::from(sides) / 2.0).sin();
        Self {
            vertices,
            side,
            perimeter: side * f64::from(sides),
        }
    }

    pub fn vertices(&self) -> &[Point] {
        &self.vertices
    }

    /// Ends of the side under `position`, and how far along it that is (0..1).
    fn side_at(&self, position: f64) -> (Point, Point, f64) {
        let along = position.rem_euclid(self.perimeter) / self.side;
        let index = (along as usize).min(self.vertices.len() - 1);
        let next = (index + 1) % self.vertices.len();
        (
            self.vertices[index],
            self.vertices[next],
            along - index as f64,
        )
    }

    pub fn point_at(&self, position: f64) -> Point {
        let (from, to, t) = self.side_at(position);
        Point::new(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t)
    }

    pub fn tangent_at(&self, position: f64) -> Point {
        let (from, to, _) = self.side_at(position);
        Point::new((to.x - from.x) / self.side, (to.y - from.y) / self.side)
    }

    /// Shortest way between two positions, in either direction.
    pub fn distance(&self, a: f64, b: f64) -> f64 {
        let ahead = (a - b).rem_euclid(self.perimeter);
        ahead.min(self.perimeter - ahead)
    }

    /// The real corners are part of the segment, so a zone never cuts one.
    pub fn segment(&self, center: f64, half: f64) -> Vec<Point> {
        let (start, end) = (center - half, center + half);
        let mut points = vec![self.point_at(start)];
        let mut corner = (start / self.side).floor() + 1.0;
        while corner * self.side < end {
            let index = corner.rem_euclid(self.vertices.len() as f64) as usize;
            points.push(self.vertices[index % self.vertices.len()]);
            corner += 1.0;
        }
        points.push(self.point_at(end));
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walks_a_square_corner_to_corner() {
        let square = Shape::new(4, 100.0);
        let side = 100.0 * 2.0_f64.sqrt();
        assert!((square.perimeter - 4.0 * side).abs() < 1e-9);
        let right = square.point_at(side);
        assert!((right.x - 100.0).abs() < 1e-9 && right.y.abs() < 1e-9);
        let wrapped = square.point_at(-side);
        assert!((wrapped.x + 100.0).abs() < 1e-9 && wrapped.y.abs() < 1e-9);
    }

    #[test]
    fn distance_takes_the_short_way_over_the_start() {
        let square = Shape::new(4, 100.0);
        assert!((square.distance(5.0, square.perimeter - 5.0) - 10.0).abs() < 1e-9);
    }

    #[test]
    fn segment_keeps_the_corner_it_crosses() {
        let square = Shape::new(4, 100.0);
        let points = square.segment(0.0, 20.0);
        assert_eq!(points.len(), 3);
        assert!(points[1].x.abs() < 1e-9 && (points[1].y + 100.0).abs() < 1e-9);
    }
}
