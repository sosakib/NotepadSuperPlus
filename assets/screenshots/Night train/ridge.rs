use std::time::Duration;

/// One part of the way, from door to door.
#[derive(Debug, Clone)]
struct Leg {
    from: &'static str,
    to: &'static str,
    metres: u32,
    climb: u32,
}

impl Leg {
    /// Four kilometres an hour, and an hour for every 400 m of climb.
    fn time(&self) -> Duration {
        let flat = self.metres as f32 / 4_000.0;
        let up = self.climb as f32 / 400.0;
        Duration::from_secs_f32((flat + up) * 3_600.0)
    }
}

fn main() {
    let ridge = Leg {
        from: "Cabin",
        to: "Ridge",
        metres: 7_800,
        climb: 420,
    };
    println!("{} to {}: {:?}", ridge.from, ridge.to, ridge.time());
}
