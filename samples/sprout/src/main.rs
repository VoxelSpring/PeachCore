#[cfg(not(target_os = "android"))]
fn main() -> peach_client::Result<()> {
    peach_client::run(sprout::Valley::default())
}

#[cfg(target_os = "android")]
fn main() {}
