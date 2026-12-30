#[cfg(not(target_os = "android"))]
fn main() -> peach_client::Result<()> {
    peach_client::run(range::RangeGame::default())
}

#[cfg(target_os = "android")]
fn main() {}
