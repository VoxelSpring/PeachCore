#[cfg(not(target_os = "android"))]
fn main() -> peach_client::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let valley = match args.as_slice() {
        [] => sprout::Valley::default(),
        [flag, dir] if flag == "--content" => sprout::Valley::from_directory(dir.as_ref())?,
        _ => return Err("usage: sprout [--content <directory>]".into()),
    };
    peach_client::run(valley)
}

#[cfg(target_os = "android")]
fn main() {}
