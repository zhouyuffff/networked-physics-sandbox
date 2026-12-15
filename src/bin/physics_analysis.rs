//! Reproducible numerical experiment used by the project report.

use sandbox::physics::{Bounds, Integrator, Shape, Vec2, World};
use std::fs;
use std::path::PathBuf;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = PathBuf::from("artifacts").join("integrator_comparison.csv");
    if let Some(parent) = output.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut csv = String::from("integrator,timestep,duration,final_position,analytic_position,absolute_error,energy_drift\n");

    for integrator in [Integrator::Euler, Integrator::Verlet] {
        for steps_per_second in [30_u32, 60, 120, 240] {
            let dt = 1.0 / f64::from(steps_per_second);
            let duration = 4.0_f64;
            let steps = (duration * f64::from(steps_per_second)).round() as usize;
            let gravity = Vec2::new(0.0, -9.81);
            let initial = Vec2::new(0.0, 100.0);
            let mut world = World::new(
                Bounds::new(Vec2::new(-1000.0, -1000.0), Vec2::new(1000.0, 1000.0)),
                gravity,
                integrator,
            );
            let id = world.add_body(Shape::Circle { radius: 0.1 }, initial, 1.0);
            let initial_energy = world.total_energy();
            for _ in 0..steps {
                world.step(dt);
            }
            let actual = world.body(id).expect("analysis body").position.y;
            let analytic = initial.y + 0.5 * gravity.y * duration * duration;
            let energy_drift = (world.total_energy() - initial_energy).abs();
            println!(
                "{integrator:?}: dt={dt:.6}, error={:.9}, energy drift={energy_drift:.9}",
                (actual - analytic).abs()
            );
            csv.push_str(&format!(
                "{:?},{dt},{duration},{actual},{analytic},{},{energy_drift}\n",
                integrator,
                (actual - analytic).abs()
            ));
        }
    }
    fs::write(&output, csv)?;
    println!("wrote {}", output.display());
    Ok(())
}
