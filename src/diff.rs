//! Compare the classic PC San Andreas data files (`data/*.dat`, `handling.cfg`)
//! with the copies the Definitive Edition keeps in its `OriginalData` folder,
//! field by field. `mta.rs` turns the result into an MTA:SA resource.
//!
//! Nothing here embeds game data: both sides are read from the user's own installs.

use anyhow::{bail, Context, Result};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
};

/// A folder of loose data files (`handling.cfg`, `*.dat`, `vehicles.ide`).
pub struct Source {
    pub dir: PathBuf,
}

impl Source {
    /// A classic install, its `data` folder, or any folder holding `handling.cfg`.
    pub fn classic(path: &Path) -> Result<Self> {
        for dir in [path.join("data"), path.to_path_buf()] {
            if dir.join("handling.cfg").is_file() {
                return Ok(Source { dir });
            }
        }
        bail!("no handling.cfg in {} or its data folder", path.display())
    }

    /// The Definitive Edition's extracted `data` folder, or the folder `rage pak extract`
    /// wrote to (searched for `.../OriginalData/GTASA/data`).
    pub fn definitive(path: &Path) -> Result<Self> {
        if let Ok(s) = Self::classic(path) {
            return Ok(s);
        }
        let nested = path.join("Gameface/Content/OriginalData/GTASA/data");
        if nested.join("handling.cfg").is_file() {
            return Ok(Source { dir: nested });
        }
        bail!(
            "no handling.cfg in {} or {}; extract the Definitive Edition data first (see README)",
            path.display(),
            nested.display()
        )
    }

    pub fn describe(&self) -> String {
        self.dir.display().to_string()
    }

    /// Lowercase file name to its bytes, for the `.dat`/`.cfg`/`.ide` files directly in the folder.
    pub fn files(&self) -> Result<BTreeMap<String, Vec<u8>>> {
        let wanted = |n: &str| [".dat", ".cfg", ".ide"].iter().any(|e| n.ends_with(e));
        let mut out = BTreeMap::new();
        for e in fs::read_dir(&self.dir).with_context(|| format!("reading {}", self.dir.display()))? {
            let e = e?;
            let name = e.file_name().to_string_lossy().to_ascii_lowercase();
            if e.file_type()?.is_file() && wanted(&name) {
                out.insert(name, fs::read(e.path())?);
            }
        }
        Ok(out)
    }
}

/// One keyed line of a data file.
#[derive(Clone, Debug)]
pub struct Record {
    /// Line type within the file, such as `car`, `flying`, `gun`, `melee`, `object`.
    pub kind: &'static str,
    pub key: String,
    pub fields: Vec<String>,
    /// The comment lines directly above it, which in DE often explain the change.
    pub note: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Identical,
    /// Same records and values; only spacing, tabs, ordering or comments differ.
    Formatting,
    Changed,
}

#[derive(Clone, Debug)]
pub struct FieldChange {
    pub kind: &'static str,
    pub key: String,
    pub field: String,
    /// `None` when the line has no such column on that side.
    pub classic: Option<String>,
    pub definitive: Option<String>,
    pub note: String,
}

#[derive(Clone, Debug, Default)]
pub struct FileDiff {
    pub fields: Vec<FieldChange>,
    pub added: Vec<Record>,
    pub removed: Vec<Record>,
    /// Records of the file, keyed, for callers that need full lines (e.g. object.dat).
    pub classic: BTreeMap<(String, String), Record>,
    pub definitive: BTreeMap<(String, String), Record>,
}

pub struct FileReport {
    pub name: String,
    pub status: Status,
    pub diff: FileDiff,
}

pub struct Report {
    pub classic: String,
    pub definitive: String,
    pub files: Vec<FileReport>,
    pub only_classic: Vec<String>,
    pub only_definitive: Vec<String>,
    /// Handling ID (uppercase) to vehicle model IDs, from the classic `vehicles.ide`.
    pub handling_models: BTreeMap<String, Vec<u32>>,
}

// ---------------------------------------------------------------- field names

const CAR: &[&str] = &[
    "mass", "turnMass", "dragCoeff", "centerOfMass.x", "centerOfMass.y", "centerOfMass.z",
    "percentSubmerged", "tractionMultiplier", "tractionLoss", "tractionBias", "numberOfGears",
    "maxVelocity", "engineAcceleration", "engineInertia", "driveType", "engineType",
    "brakeDeceleration", "brakeBias", "ABS", "steeringLock", "suspensionForceLevel",
    "suspensionDamping", "suspensionHighSpeedDamping", "suspensionUpperLimit", "suspensionLowerLimit",
    "suspensionFrontRearBias", "suspensionAntiDiveMultiplier", "seatOffsetDistance",
    "collisionDamageMultiplier", "monetary", "modelFlags", "handlingFlags", "headLight", "tailLight",
    "animGroup",
];
const BIKE: &[&str] = &[
    "leanFwdCOM", "leanFwdForce", "leanBakCOM", "leanBakForce", "maxLean", "fullAnimLean",
    "desLean", "speedSteer", "slipSteer", "noPlayerCOMz", "wheelieAng", "stoppieAng",
    "wheelieSteer", "wheelieStabMult", "stoppieStabMult",
];
const FLYING: &[&str] = &[
    "thrust", "thrustFallOff", "yaw", "yawStab", "sideSlip", "roll", "rollStab", "pitch",
    "pitchStab", "formLift", "attackLift", "gearUpR", "gearDownL", "windMult", "moveRes",
    "turnRes.x", "turnRes.y", "turnRes.z", "speedRes.x", "speedRes.y", "speedRes.z",
];
const BOAT: &[&str] = &[
    "thrustY", "thrustZ", "thrustAppZ", "aqPlaneForce", "aqPlaneLimit", "aqPlaneOffset",
    "waveAudioMult", "moveRes.x", "moveRes.y", "moveRes.z", "turnRes.x", "turnRes.y", "turnRes.z",
    "lookLRBehindCamHeight",
];
const GUN: &[&str] = &[
    "fireType", "targetRange", "weaponRange", "modelId1", "modelId2", "slot", "animGroup",
    "ammoClip", "damage", "fireOffset.x", "fireOffset.y", "fireOffset.z", "skill", "requiredStat",
    "accuracy", "moveSpeed", "animLoopStart", "animLoopEnd", "animLoopFire", "anim2LoopStart",
    "anim2LoopEnd", "anim2LoopFire", "breakoutTime", "flags", "speed", "radius", "lifespan", "spread",
];
const MELEE: &[&str] =
    &["fireType", "targetRange", "weaponRange", "modelId1", "modelId2", "slot", "baseCombo", "numCombos", "flags", "stealthAnimGroup"];
pub const OBJECT: &[&str] = &[
    "mass", "turnMass", "airResistance", "elasticity", "percentSubmerged", "uprootLimit",
    "colDamageMultiplier", "colDamageEffect", "specialColResponse", "cameraAvoid", "causesExplosion",
    "fxType", "fxOffset.x", "fxOffset.y", "fxOffset.z", "fxName", "smashMultiplier",
    "breakVelocity.x", "breakVelocity.y", "breakVelocity.z", "breakVelocityRand", "gunBreakMode",
    "sparksOnImpact",
];

fn field_name(kind: &str, index: usize) -> String {
    let names: &[&str] = match kind {
        "car" => CAR,
        "bike" => BIKE,
        "flying" => FLYING,
        "boat" => BOAT,
        "gun" => GUN,
        "melee" => MELEE,
        "object" => OBJECT,
        "water" => &["flags"],
        _ => &[],
    };
    names.get(index).map_or_else(|| format!("column{}", index + 1), |n| n.to_string())
}

// ---------------------------------------------------------------- parsing

fn text(bytes: &[u8]) -> String {
    // The data files are Latin-1 (weapon.dat uses 0xA3 for melee lines).
    bytes.iter().map(|&b| b as char).collect()
}

fn records(name: &str, bytes: &[u8]) -> Option<Vec<Record>> {
    let parser: fn(&str) -> Option<(&'static str, String, Vec<String>)> = match name {
        "handling.cfg" => |l| {
            let (kind, rest) = match l.chars().next()? {
                '!' => ("bike", &l[1..]),
                '$' => ("flying", &l[1..]),
                '%' => ("boat", &l[1..]),
                '^' => ("anim", &l[1..]),
                c if c.is_ascii_alphanumeric() => ("car", l),
                _ => return None,
            };
            let mut t = rest.split_whitespace().map(str::to_string);
            let key = t.next()?;
            Some((kind, key, t.collect()))
        },
        "weapon.dat" => |l| {
            let (kind, rest) = match l.chars().next()? {
                '$' => ("gun", &l[1..]),
                '\u{a3}' => ("melee", &l['\u{a3}'.len_utf8()..]),
                '%' => ("animgroup", &l[1..]),
                _ => return None,
            };
            let fields: Vec<String> = rest.split_whitespace().map(str::to_string).collect();
            let name = fields.first()?.clone();
            // Guns repeat per skill level (column P).
            let key = match (kind, fields.get(13)) {
                ("gun", Some(skill)) => format!("{name}/skill{skill}"),
                _ => name,
            };
            Some((kind, key, fields[1..].to_vec()))
        },
        "object.dat" => |l| {
            if l.starts_with('*') {
                return None;
            }
            let mut t = l.split(|c: char| c.is_whitespace() || c == ',').filter(|s| !s.is_empty()).map(str::to_string);
            let key = t.next()?.to_ascii_lowercase();
            Some(("object", key, t.collect()))
        },
        "water.dat" => |l| {
            let t: Vec<String> = l.split_whitespace().map(str::to_string).collect();
            if t.len() < 8 || t[0].parse::<f64>().is_err() {
                return None;
            }
            // A quad or triangle is identified by its corners; the last value is its flags.
            let (corners, flags) = t.split_at(t.len() - 1);
            let key = corners.chunks(7).map(|v| format!("{},{},{}", v[0], v[1], v[2])).collect::<Vec<_>>().join(" ");
            Some(("water", key, flags.to_vec()))
        },
        _ => return None,
    };
    let mut out = Vec::new();
    let mut note = String::new();
    for raw in text(bytes).lines() {
        let line = raw.trim();
        if line.is_empty() {
            note.clear();
            continue;
        }
        if line.starts_with(';') || line.starts_with('#') {
            let c = line.trim_start_matches([';', '#']).trim();
            if !c.is_empty() && c.chars().any(char::is_alphabetic) {
                note = if note.is_empty() { c.to_string() } else { format!("{note} {c}") };
            }
            continue;
        }
        if let Some((kind, key, fields)) = parser(line) {
            out.push(Record { kind, key, fields, note: std::mem::take(&mut note) });
        } else {
            note.clear();
        }
    }
    Some(out)
}

pub fn same_value(a: &str, b: &str) -> bool {
    match (a.trim_end_matches(','), b.trim_end_matches(',')) {
        (a, b) if a.eq_ignore_ascii_case(b) => true,
        (a, b) => matches!((a.parse::<f64>(), b.parse::<f64>()), (Ok(x), Ok(y)) if (x - y).abs() <= 1e-9 * x.abs().max(1.0)),
    }
}

fn normalized_lines(bytes: &[u8]) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for l in text(bytes).lines() {
        let l = l.split_whitespace().collect::<Vec<_>>().join(" ");
        if !l.is_empty() && !l.starts_with(';') && !l.starts_with('#') {
            *out.entry(l).or_insert(0) += 1;
        }
    }
    out
}

fn diff_file(name: &str, a: &[u8], b: &[u8]) -> (Status, FileDiff) {
    if a == b {
        return (Status::Identical, FileDiff::default());
    }
    let mut diff = FileDiff::default();
    if let (Some(ra), Some(rb)) = (records(name, a), records(name, b)) {
        let index = |rs: Vec<Record>| -> BTreeMap<(String, String), Record> {
            rs.into_iter().map(|r| ((r.kind.to_string(), r.key.clone()), r)).collect()
        };
        let (ma, mb) = (index(ra), index(rb));
        for (k, ca) in &ma {
            let Some(cb) = mb.get(k) else {
                diff.removed.push(ca.clone());
                continue;
            };
            for i in 0..ca.fields.len().max(cb.fields.len()) {
                let (x, y) = (ca.fields.get(i), cb.fields.get(i));
                if x.zip(y).is_some_and(|(x, y)| same_value(x, y)) {
                    continue;
                }
                diff.fields.push(FieldChange {
                    kind: ca.kind,
                    key: ca.key.clone(),
                    field: field_name(ca.kind, i),
                    classic: x.cloned(),
                    definitive: y.cloned(),
                    note: cb.note.clone(),
                });
            }
        }
        diff.added = mb.iter().filter(|(k, _)| !ma.contains_key(*k)).map(|(_, r)| r.clone()).collect();
        diff.classic = ma;
        diff.definitive = mb;
    } else {
        // No record layout known: compare whitespace-normalised lines as multisets.
        let (la, lb) = (normalized_lines(a), normalized_lines(b));
        let line = |l: &str| Record { kind: "line", key: l.to_string(), fields: vec![], note: String::new() };
        for (l, &n) in &la {
            for _ in lb.get(l).copied().unwrap_or(0)..n {
                diff.removed.push(line(l));
            }
        }
        for (l, &n) in &lb {
            for _ in la.get(l).copied().unwrap_or(0)..n {
                diff.added.push(line(l));
            }
        }
    }
    let changed = !(diff.fields.is_empty() && diff.added.is_empty() && diff.removed.is_empty());
    (if changed { Status::Changed } else { Status::Formatting }, diff)
}

/// `vehicles.ide`: model ID, name, txd, type, handling ID, ...
fn handling_models(ide: &[u8]) -> BTreeMap<String, Vec<u32>> {
    let mut out: BTreeMap<String, Vec<u32>> = BTreeMap::new();
    for l in text(ide).lines() {
        let t: Vec<&str> = l.split(',').map(str::trim).collect();
        if let (Some(Ok(id)), Some(h)) = (t.first().map(|s| s.parse::<u32>()), t.get(4)) {
            out.entry(h.to_ascii_uppercase()).or_default().push(id);
        }
    }
    out
}

pub fn compare(classic: &Source, definitive: &Source) -> Result<Report> {
    let (fa, fb) = (classic.files()?, definitive.files()?);
    let names: BTreeSet<_> = fa.keys().chain(fb.keys()).cloned().collect();
    let mut report = Report {
        classic: classic.describe(),
        definitive: definitive.describe(),
        files: vec![],
        only_classic: vec![],
        only_definitive: vec![],
        handling_models: fa.get("vehicles.ide").map(|b| handling_models(b)).unwrap_or_default(),
    };
    for name in names {
        match (fa.get(&name), fb.get(&name)) {
            (Some(a), Some(b)) => {
                let (status, diff) = diff_file(&name, a, b);
                report.files.push(FileReport { name, status, diff });
            }
            (Some(_), None) => report.only_classic.push(name),
            _ => report.only_definitive.push(name),
        }
    }
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handling_fields_compare_by_value_not_spacing() {
        let a = b"; comment\nREEFER  5000.0 25520.8 1.0 0.0 0.0 0.0 15 -1.50\n$ RUSTLER 0.5 0.30\n";
        let b = b"REEFER\t5000.0  25520.8 1.0 0.0 0.0 0.0  8 -1.5\n$\tRUSTLER 0.5 0.3\n";
        let (status, d) = diff_file("handling.cfg", a, b);
        assert_eq!(status, Status::Changed);
        assert_eq!(d.fields.len(), 1);
        let f = &d.fields[0];
        assert_eq!((f.kind, f.key.as_str(), f.field.as_str()), ("car", "REEFER", "percentSubmerged"));
        assert_eq!((f.classic.as_deref(), f.definitive.as_deref()), (Some("15"), Some("8")));
    }

    #[test]
    fn spacing_only_is_formatting() {
        let (status, _) = diff_file("handling.cfg", b"BRAVURA 1300.0  2200.0\n", b"BRAVURA\t1300.0 2200.0\n");
        assert_eq!(status, Status::Formatting);
        let (status, _) = diff_file("unknown.dat", b"a  b\nc\n", b"c\na b\n");
        assert_eq!(status, Status::Formatting);
    }

    #[test]
    fn weapon_lines_are_keyed_by_skill_and_melee_marker() {
        let a = b"$ PISTOL INSTANT_HIT 35.0 35.0 346 -1 2 colt45 17 25 0.11 0.04 0.13 1 40 1.0\n\xa3 KNIFE MELEE 10.0 1.6 335 -1 1 KNIFE 1 1 stealth_kn\n";
        let b = b"$ PISTOL INSTANT_HIT 35.0 35.0 346 -1 2 colt45 17 26 0.11 0.04 0.13 1 40 1.0\n\xa3 KNIFE MELEE 10.0 1.76 335 -1 1 KNIFE 1 1 stealth_kn\n";
        let (_, d) = diff_file("weapon.dat", a, b);
        let got: Vec<_> = d.fields.iter().map(|f| (f.kind, f.key.as_str(), f.field.as_str())).collect();
        assert_eq!(got, [("gun", "PISTOL/skill1", "damage"), ("melee", "KNIFE", "weaponRange")]);
    }

    #[test]
    fn object_lines_tolerate_missing_commas_and_keep_notes() {
        let a = b"newstandnew1 50.0, 100.0 0.99, 0.05, 50.0, 1000.0, 2.0, 200, 1, 1, 0, 0\n";
        let b = b"; matching papermachine stats\nnewstandnew1 50.0, 50.0 0.99, 0.04, 50.0, 0.0, 1.0, 1, 0, 1, 0, 0\n";
        let (_, d) = diff_file("object.dat", a, b);
        assert_eq!(d.fields[0].field, "turnMass");
        assert_eq!(d.fields[0].note, "matching papermachine stats");
        assert!(d.fields.iter().any(|f| f.field == "colDamageEffect" && f.definitive.as_deref() == Some("1")));
    }

    #[test]
    fn water_is_keyed_by_corners() {
        let a = b"processed\n1.0 2.0 3.0 0 0 0 0 4.0 2.0 3.0 0 0 0 0 1.0 5.0 3.0 0 0 0 0 4.0 5.0 3.0 0 0 0 0 3\n";
        let b = b"processed\n1.0 2.0 3.0 0 0 0 0 4.0 2.0 3.0 0 0 0 0 1.0 5.0 3.0 0 0 0 0 4.0 5.0 3.0 0 0 0 0 2\n";
        let (_, d) = diff_file("water.dat", a, b);
        assert_eq!(d.fields.len(), 1);
        assert_eq!(d.fields[0].field, "flags");
    }

    #[test]
    fn vehicles_ide_maps_handling_ids() {
        let m = handling_models(b"cars\n453, reefer, reefer, boat, REEFER, REEFER, null, ignore, 5, 0, 0, -1, 0.75, 0.75, -1\nend\n");
        assert_eq!(m["REEFER"], vec![453]);
    }
}
