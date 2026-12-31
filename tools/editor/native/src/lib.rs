//! Engine-backed scene preview and validation used by the editor.
pub mod benchmark;
pub mod frames;
pub mod objects;
pub mod packs;
pub mod preview;
pub mod scene;
pub mod world_benchmark;

pub fn source() -> &'static str {
    option_env!("GITHUB_SHA").unwrap_or("unversioned")
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: winit::platform::android::activity::AndroidApp) {
    let saves = app.internal_data_path().map(|p| p.join("preview.saves"));
    let result = (|| -> peach_client::Result<()> {
        let scene = serde_json::from_str(include_str!("../../demo.json"))?;
        let saves = saves.ok_or("missing Android application data directory")?;
        let preview = preview::Preview::new(scene, peach_save::SaveStore::new(saves))?;
        peach_client::run(preview, app)
    })();
    if let Err(error) = result {
        eprintln!("PeachCore scene preview failed: {error}");
    }
}
