use crate::{Error, Location};

/// A closed, axis-aligned rectangle in metres. Robots are modelled as points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Obstacle {
    min_x: f64,
    min_y: f64,
    max_x: f64,
    max_y: f64,
}

impl Obstacle {
    /// Create a nonempty rectangle. Bounds and extents must be finite;
    /// boundaries count as collisions, and coordinates use metres.
    pub fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Result<Self, Error> {
        if ![min_x, min_y, max_x, max_y, max_x - min_x, max_y - min_y]
            .iter()
            .all(|v| v.is_finite())
            || min_x >= max_x
            || min_y >= max_y
        {
            return Err(Error::new(
                Location { line: 1, column: 1 },
                "obstacle requires finite bounds with min_x < max_x and min_y < max_y",
            ));
        }
        Ok(Self {
            min_x,
            min_y,
            max_x,
            max_y,
        })
    }

    /// Rectangle bounds in metres: [min_x, min_y, max_x, max_y].
    pub fn bounds(&self) -> [f64; 4] {
        [self.min_x, self.min_y, self.max_x, self.max_y]
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }

    // Intersect a bounded ray with a rectangle using the slab method.
    // Exact zero directions are handled separately; trigonometric roundoff
    // is left intact so very shallow rays remain valid over long distances.
    fn ray_hit(&self, x: f64, y: f64, dx: f64, dy: f64, range: f64) -> Option<f64> {
        let mut near: f64 = 0.0;
        let mut far = range;
        for (position, direction, lower, upper) in [
            (x, dx, self.min_x, self.max_x),
            (y, dy, self.min_y, self.max_y),
        ] {
            if direction == 0.0 {
                if position < lower || position > upper {
                    return None;
                }
            } else {
                let first = (lower - position) / direction;
                let second = (upper - position) / direction;
                near = near.max(first.min(second));
                far = far.min(first.max(second));
                if near > far {
                    return None;
                }
            }
        }
        Some(near)
    }
}

/// Static obstacles and the maximum range of the ideal front distance sensor.
#[derive(Clone, Debug)]
pub struct World {
    obstacles: Vec<Obstacle>,
    sensor_range: f64,
}

impl Default for World {
    fn default() -> Self {
        Self {
            obstacles: Vec::new(),
            sensor_range: 10.0,
        }
    }
}

impl World {
    /// Create a static world with a finite, positive sensing range in metres.
    /// With no hit, `distance_ahead()` returns this range.
    pub fn new(obstacles: Vec<Obstacle>, sensor_range: f64) -> Result<Self, Error> {
        if !sensor_range.is_finite() || sensor_range <= 0.0 {
            return Err(Error::new(
                Location { line: 1, column: 1 },
                "sensor range must be finite and positive",
            ));
        }
        Ok(Self {
            obstacles,
            sensor_range,
        })
    }

    pub fn obstacles(&self) -> &[Obstacle] {
        &self.obstacles
    }

    /// Maximum front sensing distance in metres.
    pub fn sensor_range(&self) -> f64 {
        self.sensor_range
    }

    pub(crate) fn contains(&self, x: f64, y: f64) -> bool {
        self.obstacles
            .iter()
            .any(|obstacle| obstacle.contains(x, y))
    }

    pub(crate) fn distance_ahead(&self, x: f64, y: f64, heading: f64) -> f64 {
        let (dx, dy) = direction(heading);
        self.obstacles
            .iter()
            .filter_map(|obstacle| obstacle.ray_hit(x, y, dx, dy, self.sensor_range))
            .fold(self.sensor_range, f64::min)
    }

    pub(crate) fn collides(&self, x: f64, y: f64, heading: f64, distance: f64) -> bool {
        let (mut dx, mut dy) = direction(heading);
        if distance < 0.0 {
            dx = -dx;
            dy = -dy;
        }
        self.obstacles
            .iter()
            .any(|obstacle| obstacle.ray_hit(x, y, dx, dy, distance.abs()).is_some())
    }
}

pub(crate) fn direction(heading: f64) -> (f64, f64) {
    // Preserve exact cardinal headings, including boundary/grazing hits.
    match heading {
        0.0 => (1.0, 0.0),
        90.0 => (0.0, 1.0),
        180.0 => (-1.0, 0.0),
        270.0 => (0.0, -1.0),
        _ => (heading.to_radians().cos(), heading.to_radians().sin()),
    }
}
