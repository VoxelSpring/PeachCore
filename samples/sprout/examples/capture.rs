use peach_client::{Game, Hud, Result, capture};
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
        let bytes = capture(world.scenery(), world.camera(), &hud, width, 720)?;
        std::fs::write(format!("artifacts/{name}.rgba"), bytes)?;
    }
    Ok(())
}
