use super::*;
use std::fs;

const SQUARE: &str = "v 0 0 0\nv 1 0 0\nv 1 1 0\nv 0 1 0\n";

fn parse(text: &str) -> Result<Mesh> {
    import_obj(text, [2, 8, 4], Material::Brass)
}

#[test]
fn obj_preserves_winding_uv_seams_and_independent_negative_indices() -> Result<()> {
    let text = format!(
        "\u{feff}# plate\r\n{SQUARE}vt 0 0\nvt 1 0\nvt 1 1\nvt 0 1\nvn 0 0 2\n\
         f -4/-4/-1 2/2/1 3/3/1 4/4/1  # front\n\
         f 1/4 4/1 3/2\n\
         f 1//1 2//1 4//1"
    );
    let mesh = parse(&text)?;
    assert_eq!(mesh.bounds(), Some((Vec3::ZERO, Vec3::X + Vec3::Y)));
    assert_eq!(mesh.indices, [0, 1, 2, 0, 2, 3, 4, 5, 6, 7, 8, 9]);
    assert_eq!(mesh.vertices[0].position, mesh.vertices[4].position);
    assert_eq!(mesh.vertices[0].uv, Vec2::ZERO);
    assert_eq!(mesh.vertices[4].uv, Vec2::Y);
    assert_eq!(mesh.vertices[2].normal, Vec3::Z);
    assert_eq!(mesh.vertices[4].normal, Vec3::NEG_Z);
    assert_eq!(mesh.vertices[7].normal, Vec3::Z);
    assert_eq!(mesh.vertices[7].uv, Vec2::ZERO);
    assert!(
        mesh.vertices
            .iter()
            .all(|v| v.material == Material::Brass && v.color == [2, 8, 4])
    );
    Ok(())
}

#[test]
fn malformed_obj_reports_source_line() {
    for bad in [
        "v nan 0 1",
        "vt 1 inf",
        "vn 0 0 0",
        "v 1 0",
        "f 1 2",
        "f 1 2 2",
        "f 0 2 3",
        "f -5 2 3",
        "f 1 2 5",
        "f 1/1 2/1 3/1",
        "f 1//1 2//1 3//1",
        "f 1/ 2 3",
        "f 1 2 4 3",
        "f 1 2 3 4 1",
        "f 1/// 2 3",
        "f 1 2 3//",
        "l 1 2",
    ] {
        let error = parse(&format!("{SQUARE}{bad}")).unwrap_err().to_string();
        assert!(error.starts_with("OBJ line 5:"), "{bad}: {error}");
    }
    assert!(parse(SQUARE).is_err());
}

#[test]
fn store_replaces_only_successful_decodes_and_keeps_existing_snapshots() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peach-assets-{}", std::process::id()));
    fs::create_dir(&dir)?;
    let file = dir.join("plate.obj");
    fs::write(&file, format!("{SQUARE}f 1 2 3"))?;
    let mut store = AssetStore::new(&dir, |bytes| parse(std::str::from_utf8(bytes)?))?;
    let key = "range/plate";
    let old = store.load(key, "plate.obj")?;
    assert!(store.load(key, "other.obj").is_err());
    for invalid in [
        "Range/plate",
        "range//plate",
        "",
        "../plate",
        "/plate",
        "a\\b",
    ] {
        assert!(store.load(invalid, "plate.obj").is_err());
    }
    for path in [
        "../plate.obj",
        "./plate.obj",
        "C:/plate.obj",
        "/plate.obj",
        "plate.obj:stream",
    ] {
        let error = store.load("other", path).unwrap_err().to_string();
        assert!(error.contains("relative asset path"), "{error}");
    }
    fs::write(&file, format!("{SQUARE}f 1 2 5"))?;
    assert!(Arc::ptr_eq(&old, &store.load(key, "plate.obj")?));
    let error = store.reload(key).unwrap_err().to_string();
    assert!(
        error.contains("range/plate (plate.obj): OBJ line 5:"),
        "{error}"
    );
    assert!(Arc::ptr_eq(&old, &store.get(key).unwrap()));
    fs::write(&file, format!("{SQUARE}f 1 2 3 4"))?;
    let new = store.reload(key)?;
    assert_eq!(old.indices.len(), 3);
    assert_eq!(new.indices.len(), 6);
    assert!(Arc::ptr_eq(&new, &store.get(key).unwrap()));
    assert!(store.invalidate(key));
    assert!(store.get(key).is_none());
    assert!(store.reload(key).is_err());
    fs::remove_file(file)?;
    fs::remove_dir(dir)?;
    Ok(())
}
