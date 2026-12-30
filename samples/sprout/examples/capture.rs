use peach_client::{Game, Hud, Offscreen, Result};
use sprout::Valley;

fn main() -> Result<()> {
    let world = Valley::default();
    let mut hud = Hud::default();
    std::fs::create_dir_all("artifacts")?;
    for (name, width, touch, paused) in [
        ("desktop", 1280, false, false),
        ("touch", 1600, true, false),
        ("settings", 1280, false, true),
    ] {
        hud.touch = touch;
        hud.paused = paused;
        hud.overlay = world.overlay();
        let bytes = Offscreen::new(&world, width, 720)?.frame(&world, world.camera(), &hud)?;
        std::fs::write(format!("artifacts/{name}.rgba"), bytes)?;
    }
    Ok(())
}
