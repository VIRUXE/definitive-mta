//! End-to-end tests of the binary. The fixtures are short synthetic lines written
//! for these tests, not game files. `real_install` runs only when both
//! DEFINITIVE_MTA_CLASSIC and DEFINITIVE_MTA_DE point at local data folders.

use std::{fs, path::PathBuf, process::Command};

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("definitive-mta-test-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(dir: &PathBuf, files: &[(&str, &[u8])]) {
    fs::create_dir_all(dir).unwrap();
    for (name, body) in files {
        fs::write(dir.join(name), body).unwrap();
    }
}

fn run(args: &[&str]) -> (bool, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_definitive-mta")).args(args).output().unwrap();
    (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
}

const CAR_A: &str = "BOATY 5000.0 25520.8 1.0 0.0 0.0 0.0 15 0.75 0.8 0.5 5 190.0 0.7 5.0 R P 0.01 0.5 0 30.0 1.0 0.1 0.0 0.1 -0.1 0.5 0.0 0.0 0.1 22000 8000000 0 1 1 0\n$ PLANE 0.5 0.3\n";
const CAR_B: &str = "BOATY\t5000.0 25520.8 1.0 0.0 0.0 0.0 8 0.75 0.8 0.5 5 190.0 0.7 5.0 R P 0.01 0.5 0 30.0 1.0 0.1 0.0 0.1 -0.1 0.5 0.0 0.0 0.1 22000 8000000 0 1 1 0\n$ PLANE 0.6 0.3\n";

fn fixtures(root: &PathBuf) -> (PathBuf, PathBuf) {
    let classic = root.join("classic/data");
    let de = root.join("extracted/Gameface/Content/OriginalData/GTASA/data");
    write(&classic, &[
        ("handling.cfg", CAR_A.as_bytes()),
        ("vehicles.ide", b"cars\n900, boaty, boaty, boat, BOATY, BOATY, null, ignore, 5, 0, 0, -1, 0.7, 0.7, -1\nend\n"),
        ("weapon.dat", b"\xa3 KNIFE MELEE 10.0 1.6 335 -1 1 KNIFE 1 1 stealth_kn\n$ SPRAYCAN AREA_EFFECT 4.0 6.1 365 -1 9 spraycan 500 1 0.2 0.0 -0.1 1 0 1.0 1.0 12 58 13 11 58 13 99 0431 0.05 0.5 1000.0 0.01\n"),
        ("object.dat", b"thing1 50.0, 100.0 0.99, 0.05, 50.0, 1000.0, 2.0, 200, 1, 1, 0, 0\n"),
        ("fonts.dat", b"1 2 3\n"),
        ("timecyc.dat", b"1  2 3\n"),
    ]);
    write(&de, &[
        ("handling.cfg", CAR_B.as_bytes()),
        ("vehicles.ide", b"cars\n900, boaty, boaty, boat, BOATY, BOATY, null, ignore, 5, 0, 0, -1, 0.7, 0.7, -1\nend\n"),
        ("weapon.dat", b"\xa3 KNIFE MELEE 10.0 1.76 335 -1 1 KNIFE 1 1 stealth_kn\n$ SPRAYCAN AREA_EFFECT 4.0 6.1 365 -1 9 spraycan 500 1 0.2 0.0 -0.1 1 0 1.0 1.0 12 58 13 11 58 13 99 0431 0.05 0.75 1000.0 0.01\n"),
        ("object.dat", b"; a note\nthing1 50.0, 50.0 0.99, 0.05, 50.0, 0.0, 1.0, 1, 0, 1, 0, 0\n"),
        ("fonts.dat", b"1 2 4\n"),
        ("timecyc.dat", b"1 2\t3\n"),
    ]);
    (root.join("classic"), root.join("extracted"))
}

#[test]
fn generates_resource_from_synthetic_files() {
    let root = scratch("gen");
    let (classic, de) = fixtures(&root);
    let out = root.join("res");
    let (ok, log) = run(&["mta", "--classic", classic.to_str().unwrap(), "--definitive", de.to_str().unwrap(), "-o", out.to_str().unwrap()]);
    assert!(ok, "{log}");

    let data = fs::read_to_string(out.join("shared/data.lua")).unwrap();
    assert!(data.contains(r#"id = "handling/boaty/percentsubmerged", models = {900}, property = "percentSubmerged", mode = "scale", classic = 15, definitive = 8, integer = true"#), "{data}");
    assert!(data.contains(r#"model = "thing1""#) && data.contains(r#"property = "turn_mass", value = 50"#), "{data}");
    assert!(data.contains(r#"property = "col_damage_effect", value = "change_model""#), "{data}");
    assert!(!data.contains("PLANE") && !data.contains("plane"), "flying handling must not be applied: {data}");

    let readme = fs::read_to_string(out.join("README.md")).unwrap();
    for needle in ["MTA has no function for flying handling", "rejects melee weapons", "MTA has no weapon property for radius", "character widths", "| timecyc.dat | formatting only |"] {
        assert!(readme.contains(needle), "README lacks {needle:?}:\n{readme}");
    }
    let meta = fs::read_to_string(out.join("meta.xml")).unwrap();
    assert!(meta.contains(r#"<info name="res""#) && meta.contains(r#"src="client/main.lua" type="client""#));
    let scripts: Vec<&str> = meta.split(r#"<script src=""#).skip(1).map(|s| s.split('"').next().unwrap()).collect();
    assert_eq!(scripts.first(), Some(&"shared/data.lua"), "{meta}");
    for f in &scripts {
        assert!(out.join(f).is_file(), "{f} listed in meta.xml but not written");
    }

    // Regenerating over our own output is allowed; over a foreign folder it is not.
    assert!(run(&["mta", "--classic", classic.to_str().unwrap(), "--definitive", de.to_str().unwrap(), "-o", out.to_str().unwrap()]).0);
    let foreign = root.join("foreign");
    write(&foreign, &[("meta.xml", b"<meta/>")]);
    assert!(!run(&["mta", "--classic", classic.to_str().unwrap(), "--definitive", de.to_str().unwrap(), "-o", foreign.to_str().unwrap()]).0);
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn diff_lists_fields() {
    let root = scratch("diff");
    let (classic, de) = fixtures(&root);
    let (ok, log) = run(&["diff", "--classic", classic.to_str().unwrap(), "--definitive", de.to_str().unwrap()]);
    assert!(ok, "{log}");
    assert!(log.contains("percentSubmerged") && log.contains("15 -> 8"), "{log}");
    assert!(log.contains("1 formatting only"), "{log}");
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn real_install() {
    let (Ok(classic), Ok(de)) = (std::env::var("DEFINITIVE_MTA_CLASSIC"), std::env::var("DEFINITIVE_MTA_DE")) else {
        eprintln!("skipped: set DEFINITIVE_MTA_CLASSIC and DEFINITIVE_MTA_DE to run");
        return;
    };
    let out = scratch("real").join("definitive");
    let (ok, log) = run(&["mta", "--classic", &classic, "--definitive", &de, "-o", out.to_str().unwrap()]);
    assert!(ok, "{log}");
    let data = fs::read_to_string(out.join("shared/data.lua")).unwrap();
    assert!(data.contains(r#"id = "handling/reefer/percentsubmerged", models = {453}"#), "{data}");
    for model in ["aw_streettree1", "newstandnew1", "cr_guncrate"] {
        assert!(data.to_ascii_lowercase().contains(&format!("model = \"{model}\"")), "{model} missing:\n{data}");
    }
}
