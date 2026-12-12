//! Turn a [`Report`] into an MTA:SA resource that applies, at runtime, every
//! difference MTA exposes a scripting function for, and documents the rest.
use crate::diff::{FieldChange, FileReport, Record, Report, Status};
use anyhow::{ensure, Context, Result};
use std::{collections::BTreeMap, fmt::Write as _, fs, path::Path};

/// The resource's scripts in load order (after `shared/data.lua`): path, MTA script type, source.
const SCRIPTS: &[(&str, &str, &str)] = &[
    ("shared/util.lua", "shared", include_str!("../lua/shared/util.lua")),
    ("server/settings.lua", "server", include_str!("../lua/server/settings.lua")),
    ("server/handling.lua", "server", include_str!("../lua/server/handling.lua")),
    ("server/weapons.lua", "server", include_str!("../lua/server/weapons.lua")),
    ("server/main.lua", "server", include_str!("../lua/server/main.lua")),
    ("client/groups.lua", "client", include_str!("../lua/client/groups.lua")),
    ("client/objects.lua", "client", include_str!("../lua/client/objects.lua")),
    ("client/main.lua", "client", include_str!("../lua/client/main.lua")),
];

/// SA weapon.dat names to weapon IDs.
const WEAPONS: &[(&str, u32)] = &[
    ("UNARMED", 0), ("BRASSKNUCKLE", 1), ("GOLFCLUB", 2), ("NIGHTSTICK", 3), ("KNIFE", 4),
    ("BASEBALLBAT", 5), ("SHOVEL", 6), ("POOLCUE", 7), ("KATANA", 8), ("CHAINSAW", 9),
    ("DILDO1", 10), ("DILDO2", 11), ("VIBE1", 12), ("VIBE2", 13), ("FLOWERS", 14), ("CANE", 15),
    ("GRENADE", 16), ("TEARGAS", 17), ("MOLOTOV", 18), ("PISTOL", 22), ("PISTOL_SILENCED", 23),
    ("DESERT_EAGLE", 24), ("SHOTGUN", 25), ("SAWNOFF", 26), ("SPAS12", 27), ("MICRO_UZI", 28),
    ("MP5", 29), ("AK47", 30), ("M4", 31), ("TEC9", 32), ("COUNTRYRIFLE", 33), ("SNIPERRIFLE", 34),
    ("RLAUNCHER", 35), ("RLAUNCHER_HS", 36), ("FTHROWER", 37), ("MINIGUN", 38),
    ("SATCHEL_CHARGE", 39), ("DETONATOR", 40), ("SPRAYCAN", 41), ("EXTINGUISHER", 42),
    ("CAMERA", 43), ("NIGHTVISION", 44), ("INFRARED", 45), ("PARACHUTE", 46),
];

/// Lua value literal.
#[derive(Clone, Debug)]
enum Lua {
    Num(f64),
    Str(String),
    Bool(bool),
    List(Vec<Lua>),
    Map(Vec<(&'static str, Lua)>),
}

impl Lua {
    fn write(&self, out: &mut String) {
        match self {
            Lua::Num(n) if n.fract() == 0.0 && n.abs() < 1e15 => write!(out, "{}", *n as i64).unwrap(),
            Lua::Num(n) => write!(out, "{n}").unwrap(),
            Lua::Str(s) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        c if (c as u32) < 0x20 || (c as u32) > 0x7e => {
                            // Lua 5.1 decimal escapes, one per UTF-8 byte.
                            for b in c.to_string().bytes() {
                                write!(out, "\\{b:03}").unwrap();
                            }
                        }
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Lua::Bool(b) => write!(out, "{b}").unwrap(),
            Lua::List(v) => {
                out.push('{');
                for (i, x) in v.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    x.write(out);
                }
                out.push('}');
            }
            Lua::Map(m) => {
                out.push('{');
                for (i, (k, x)) in m.iter().enumerate() {
                    if i > 0 {
                        out.push_str(", ");
                    }
                    write!(out, "{k} = ").unwrap();
                    x.write(out);
                }
                out.push('}');
            }
        }
    }
}

fn num(s: &str) -> Option<f64> {
    s.trim_end_matches(',').parse().ok()
}

/// What happens to one field change.
pub struct Outcome<'a> {
    pub file: &'a str,
    pub change: &'a FieldChange,
    /// `None` when applied; otherwise why not.
    pub skipped: Option<String>,
    pub id: String,
}

pub struct Plan<'a> {
    handling: Vec<Lua>,
    weapons: Vec<Lua>,
    objects: Vec<Lua>,
    pub outcomes: Vec<Outcome<'a>>,
    /// Whole files with no MTA scripting equivalent, and why.
    pub files: Vec<(&'a FileReport, String)>,
}

fn change_id(file: &str, c: &FieldChange) -> String {
    format!("{}/{}/{}", file.split('.').next().unwrap_or(file), c.key, c.field).to_ascii_lowercase()
}

fn handling(report: &Report, file: &str, c: &FieldChange) -> Result<Lua, String> {
    if c.kind != "car" {
        return Err(format!("MTA has no function for {} handling", c.kind));
    }
    let models = report
        .handling_models
        .get(&c.key.to_ascii_uppercase())
        .ok_or("no vehicle in the classic vehicles.ide uses this handling ID")?;
    let (Some(a), Some(b)) = (c.classic.as_deref(), c.definitive.as_deref()) else {
        return Err("the field is missing from one version".into());
    };
    let (property, axis) = match c.field.split_once('.') {
        Some((p, axis)) => (p.to_string(), Some(axis)),
        None => (c.field.clone(), None),
    };
    let mut entry = vec![
        ("id", Lua::Str(change_id(file, c))),
        ("models", Lua::List(models.iter().map(|&m| Lua::Num(m as f64)).collect())),
        ("property", Lua::Str(property.clone())),
    ];
    match property.as_str() {
        "ABS" => return Err("San Andreas ignores the ABS flag".into()),
        "monetary" => return Err("monetary value only matters to single-player payouts".into()),
        "animGroup" => return Err("MTA documents the animGroup handling property as having no effect".into()),
        "headLight" | "tailLight" => {
            let v = match b {
                "0" => "long", "1" => "small", "2" => "big", "3" => "tall",
                _ => return Err(format!("unknown light type {b:?}")),
            };
            entry.extend([("mode", Lua::Str("set".into())), ("value", Lua::Str(v.into()))]);
        }
        "driveType" | "engineType" => {
            let v = match b.to_ascii_uppercase().as_str() {
                "F" => "fwd", "R" => "rwd", "4" => "awd",
                "P" => "petrol", "D" => "diesel", "E" => "electric",
                _ => return Err(format!("unknown {property} {b:?}")),
            };
            entry.extend([("mode", Lua::Str("set".into())), ("value", Lua::Str(v.into()))]);
        }
        "modelFlags" | "handlingFlags" => {
            let v = u32::from_str_radix(b, 16).map_err(|_| format!("{b:?} is not hex"))?;
            entry.extend([("mode", Lua::Str("set".into())), ("value", Lua::Num(v as f64))]);
        }
        _ => {
            let (Some(x), Some(y)) = (num(a), num(b)) else {
                return Err("not a number".into());
            };
            // Fields MTA reports in cfg units (checked against a server, or plain metres),
            // where server/handling.lua writes the Definitive value as-is when the classic one is 0.
            let same_units = matches!(property.as_str(), "maxVelocity" | "percentSubmerged" | "centerOfMass");
            if x == 0.0 && !same_units {
                return Err("the classic value is 0, so the unit MTA uses for it cannot be inferred".into());
            }
            // MTA reports some fields in game units (engineAcceleration is 0.4x the
            // cfg value), so scale the original by the cfg ratio rather than
            // writing cfg numbers. Every conversion SA makes is a plain factor.
            entry.extend([("mode", Lua::Str("scale".into())), ("classic", Lua::Num(x)), ("definitive", Lua::Num(y))]);
            if let Some(axis) = axis {
                let i = ["x", "y", "z"].iter().position(|a| *a == axis).unwrap() + 1;
                entry.push(("axis", Lua::Num(i as f64)));
            }
            if matches!(property.as_str(), "percentSubmerged" | "numberOfGears") {
                entry.push(("integer", Lua::Bool(true)));
            }
        }
    }
    Ok(Lua::Map(entry))
}

fn weapon(file: &str, c: &FieldChange) -> Result<Lua, String> {
    if c.kind == "melee" {
        return Err("MTA's setWeaponProperty rejects melee weapons (IDs 0-15)".into());
    }
    if c.kind != "gun" {
        return Err("MTA has no function for weapon animation groups".into());
    }
    let (name, skill) = c.key.split_once("/skill").unwrap_or((&c.key, "1"));
    let id = WEAPONS
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .ok_or_else(|| format!("{name} has no MTA weapon ID"))?
        .1;
    let property = match c.field.as_str() {
        "targetRange" => "target_range",
        "weaponRange" => "weapon_range",
        "ammoClip" => "maximum_clip_ammo",
        "damage" => "damage",
        "accuracy" => "accuracy",
        "moveSpeed" => "move_speed",
        "animLoopStart" => "anim_loop_start",
        "animLoopEnd" => "anim_loop_stop",
        "animLoopFire" => "anim_loop_bullet_fire",
        "anim2LoopStart" => "anim2_loop_start",
        "anim2LoopEnd" => "anim2_loop_stop",
        "anim2LoopFire" => "anim2_loop_bullet_fire",
        "breakoutTime" => "anim_breakout_time",
        "flags" => "flags",
        other => return Err(format!("MTA has no weapon property for {other}")),
    };
    let skill = match skill {
        "0" => "poor",
        "1" => "std",
        "2" => "pro",
        other => return Err(format!("MTA has no weapon skill level {other} (only poor, std and pro)")),
    };
    let b = c.definitive.as_deref().ok_or("the field is missing from the Definitive Edition")?;
    let mut entry = vec![
        ("id", Lua::Str(change_id(file, c))),
        ("weapon", Lua::Num(id as f64)),
        ("skill", Lua::Str(skill.into())),
        ("property", Lua::Str(property.into())),
    ];
    if property == "flags" {
        // setWeaponProperty(..., "flags", bit) toggles one flag, so list the bits that differ.
        let a = c.classic.as_deref().ok_or("the field is missing from the classic file")?;
        let hex = |v: &str| u32::from_str_radix(v, 16).map_err(|_| format!("{v:?} is not hex"));
        let (x, y) = (hex(a)?, hex(b)?);
        let bits = (0..32).map(|i| 1u32 << i).filter(|bit| (x ^ y) & bit != 0);
        entry.extend([
            ("classic", Lua::Num(x as f64)),
            ("value", Lua::Num(y as f64)),
            ("toggle", Lua::List(bits.map(|b| Lua::Num(b as f64)).collect())),
        ]);
    } else {
        entry.push(("value", Lua::Num(num(b).ok_or("not a number")?)));
    }
    Ok(Lua::Map(entry))
}

fn enumerate(field: &str, v: f64) -> Option<&'static str> {
    let i = v as i64;
    Some(match field {
        "colDamageEffect" => match i {
            0 => "none", 1 => "change_model", 20 => "smash", 21 => "change_smash",
            200 => "breakable", 202 => "breakable_remove", _ => return None,
        },
        "specialColResponse" => *["none", "lamppost", "small_box", "big_box", "fence_part", "grenade", "swingdoor", "lockdoor", "hanging", "poolball"].get(usize::try_from(i).ok()?)?,
        "fxType" => *["none", "play_on_hit", "play_on_destroyed", "play_on_hitdestroyed"].get(usize::try_from(i).ok()?)?,
        "gunBreakMode" => *["not_by_gun", "by_gun", "smashable"].get(usize::try_from(i).ok()?)?,
        _ => return None,
    })
}

fn no_fx(name: &str) -> bool {
    let name = name.trim_end_matches(',');
    name.eq_ignore_ascii_case("none") || name == "0" || name == "-"
}

/// One object.dat model: every changed field that MTA can set on its physical group.
fn object(file: &str, report: &FileReport, key: &str, changes: &[&FieldChange]) -> (Option<Lua>, Vec<(usize, String)>) {
    let mut set = Vec::new();
    let mut skipped = Vec::new();
    let de = &report.diff.definitive[&("object".to_string(), key.to_string())];
    let ca = &report.diff.classic[&("object".to_string(), key.to_string())];
    let field = |r: &Record, i: usize| r.fields.get(i).and_then(|s| num(s));
    let mut vectors_done = Vec::new();
    for (n, c) in changes.iter().enumerate() {
        let Some(b) = c.definitive.as_deref() else {
            skipped.push((n, "the Definitive Edition line has no such column".into()));
            continue;
        };
        let (prop, value): (&str, Lua) = match c.field.as_str() {
            "mass" | "turnMass" | "airResistance" | "elasticity" | "uprootLimit" | "colDamageMultiplier" | "smashMultiplier" | "breakVelocityRand" => {
                let Some(v) = num(b) else { skipped.push((n, "not a number".into())); continue };
                let p = match c.field.as_str() {
                    "mass" => "mass", "turnMass" => "turn_mass", "airResistance" => "air_resistance",
                    "elasticity" => "elasticity", "uprootLimit" => "uproot_limit",
                    "colDamageMultiplier" => "col_damage_multiplier", "smashMultiplier" => "smash_multiplier",
                    _ => "break_velocity_randomness",
                };
                (p, Lua::Num(v))
            }
            "percentSubmerged" => {
                // The game stores buoyancy, derived from percent submerged and mass.
                let (Some(pa), Some(pb), Some(ma), Some(mb)) = (field(ca, 4), field(de, 4), field(ca, 0), field(de, 0)) else {
                    skipped.push((n, "not a number".into()));
                    continue;
                };
                ("buoyancy_factor", Lua::Num(pa / pb * mb / ma))
            }
            "colDamageEffect" | "specialColResponse" | "fxType" | "gunBreakMode" => {
                let Some(v) = num(b).and_then(|v| enumerate(&c.field, v)) else {
                    skipped.push((n, format!("MTA has no name for value {b}")));
                    continue;
                };
                let p = match c.field.as_str() {
                    "colDamageEffect" => "col_damage_effect", "specialColResponse" => "special_col_response",
                    "fxType" => "fx_type", _ => "break_mode",
                };
                (p, Lua::Str(v.into()))
            }
            "cameraAvoid" | "causesExplosion" | "sparksOnImpact" => {
                let p = match c.field.as_str() { "cameraAvoid" => "avoid_camera", "causesExplosion" => "cause_explosion", _ => "sparks_on_impact" };
                (p, Lua::Bool(num(b).is_some_and(|v| v != 0.0)))
            }
            "fxName" => {
                if no_fx(b) {
                    ("fx_system", Lua::Bool(false))
                } else {
                    ("fx_system", Lua::Str(b.to_string()))
                }
            }
            f @ ("fxOffset.x" | "fxOffset.y" | "fxOffset.z" | "breakVelocity.x" | "breakVelocity.y" | "breakVelocity.z") => {
                let (base, p) = if f.starts_with("fx") { (12, "fx_offset") } else { (17, "break_velocity") };
                if vectors_done.contains(&p) {
                    continue;
                }
                let v: Option<Vec<f64>> = (base..base + 3).map(|i| field(de, i)).collect();
                let Some(v) = v else { skipped.push((n, "vector incomplete".into())); continue };
                vectors_done.push(p);
                (p, Lua::List(v.into_iter().map(Lua::Num).collect()))
            }
            other => {
                skipped.push((n, format!("MTA has no physical property for {other}")));
                continue;
            }
        };
        set.push(Lua::Map(vec![("property", Lua::Str(prop.into())), ("value", value)]));
    }
    // SA derives buoyancy from mass too, so a mass change alone also scales it.
    let has_buoyancy = changes.iter().any(|c| c.field == "percentSubmerged");
    if !has_buoyancy && changes.iter().any(|c| c.field == "mass") {
        if let (Some(ma), Some(mb)) = (field(ca, 0), field(de, 0)) {
            if ma != 0.0 {
                set.push(Lua::Map(vec![("property", Lua::Str("buoyancy_factor".into())), ("value", Lua::Num(mb / ma))]));
            }
        }
    }
    // MTA cannot read a group's effect back, so client/groups.lua could not copy it into a
    // free group: restate an unchanged effect so the copy keeps it.
    let fx_changed = changes.iter().any(|c| c.field == "fxName");
    if !set.is_empty() && !fx_changed {
        if let Some(fx) = de.fields.get(15).filter(|f| !no_fx(f)) {
            set.push(Lua::Map(vec![("property", Lua::Str("fx_system".into())), ("value", Lua::Str(fx.trim_end_matches(',').to_string()))]));
        }
    }
    let entry = (!set.is_empty()).then(|| {
        Lua::Map(vec![
            ("id", Lua::Str(format!("{}/{key}", file.split('.').next().unwrap_or(file)))),
            ("model", Lua::Str(key.to_string())),
            ("set", Lua::List(set)),
        ])
    });
    (entry, skipped)
}

pub fn plan(report: &Report) -> Plan<'_> {
    let mut p = Plan { handling: vec![], weapons: vec![], objects: vec![], outcomes: vec![], files: vec![] };
    for f in report.files.iter().filter(|f| f.status == Status::Changed) {
        let name = f.name.as_str();
        let reason = match name {
            "handling.cfg" | "weapon.dat" | "object.dat" => None,
            "water.dat" => Some("MTA cannot change the flags of the world's water; createWater only adds new water"),
            "clothes.dat" => Some("MTA has no function for the clothing rules (which items hide or replace others)"),
            "fonts.dat" => Some("MTA cannot change the game font's character widths"),
            "shopping.dat" => Some("MTA has no function for shop prices and stock; shops are single-player scripts"),
            "statdisp.dat" => Some("MTA has no function for the single-player stats screen"),
            _ => Some("MTA has no scripting function for this file"),
        };
        if let Some(reason) = reason {
            p.files.push((f, reason.to_string()));
            for c in &f.diff.fields {
                p.outcomes.push(Outcome { file: name, change: c, skipped: Some(reason.into()), id: change_id(name, c) });
            }
            continue;
        }
        if name == "object.dat" {
            let mut by_model: BTreeMap<&str, Vec<&FieldChange>> = BTreeMap::new();
            for c in &f.diff.fields {
                by_model.entry(&c.key).or_default().push(c);
            }
            for (key, changes) in by_model {
                let (entry, skipped) = object(name, f, key, &changes);
                if let Some(e) = entry {
                    p.objects.push(e);
                }
                for (n, c) in changes.iter().enumerate() {
                    let why = skipped.iter().find(|(i, _)| *i == n).map(|(_, w)| w.clone());
                    p.outcomes.push(Outcome { file: name, change: c, skipped: why, id: format!("object/{key}") });
                }
            }
        } else {
            for c in &f.diff.fields {
                let r = if name == "handling.cfg" { handling(report, name, c) } else { weapon(name, c) };
                let skipped = match r {
                    Ok(entry) => {
                        if name == "handling.cfg" { p.handling.push(entry) } else { p.weapons.push(entry) }
                        None
                    }
                    Err(why) => Some(why),
                };
                p.outcomes.push(Outcome { file: name, change: c, skipped, id: change_id(name, c) });
            }
        }
        if !f.diff.added.is_empty() || !f.diff.removed.is_empty() {
            p.files.push((f, format!("{} added and {} removed lines are listed but not applied", f.diff.added.len(), f.diff.removed.len())));
        }
    }
    p
}

fn data_lua(plan: &Plan, report: &Report) -> String {
    let mut out = String::new();
    writeln!(out, "-- Generated by `definitive-mta` from your own game files. Do not edit;\n-- regenerate instead. Classic: {}\n-- Definitive: {}", report.classic, report.definitive).unwrap();
    out.push_str("DEFINITIVE = {\n");
    for (name, list) in [("handling", &plan.handling), ("weapons", &plan.weapons), ("objects", &plan.objects)] {
        writeln!(out, "    {name} = {{").unwrap();
        for e in list.iter() {
            out.push_str("        ");
            e.write(&mut out);
            out.push_str(",\n");
        }
        out.push_str("    },\n");
    }
    out.push_str("}\n");
    out
}

fn meta_xml(name: &str) -> String {
    let scripts: String = SCRIPTS.iter().map(|(path, kind, _)| format!("    <script src=\"{path}\" type=\"{kind}\" />\n")).collect();
    format!(
        r#"<meta>
    <info name="{name}" author="definitive-mta" type="script" version="1.0.0"
          description="GTA San Andreas Definitive Edition data changes that MTA can apply" />
    <min_mta_version server="1.6.0" client="1.6.0" />
    <settings>
        <!-- Comma-separated change IDs from README.md to leave out, e.g. object/newstandnew1 -->
        <setting name="*disabled" value="" friendlyname="Disabled changes" accept="*" />
    </settings>
    <script src="shared/data.lua" type="shared" />
{scripts}</meta>
"#
    )
}

fn readme(plan: &Plan, report: &Report, name: &str) -> String {
    let mut out = format!(
        "# {name}\n\nGenerated by `definitive-mta`. Applies the GTA San Andreas Definitive Edition data\n\
         changes that MTA:SA can apply from a script. Generated from your own installs; do not\n\
         redistribute game data.\n\n- Classic: `{}`\n- Definitive: `{}`\n\n\
         Leave a change out with the `*disabled` setting, a comma-separated list of the IDs below.\n\
         Handling is applied only while a model's value is still the game default, so other\n\
         resources' custom handling wins. Everything is restored when the resource stops.\n\n## Applied\n\n\
         | ID | File | Record | Field | Classic | Definitive |\n|---|---|---|---|---|---|\n",
        report.classic, report.definitive
    );
    let cell = |s: &Option<String>| s.clone().unwrap_or_else(|| "(none)".into());
    let mut seen = BTreeMap::new();
    for o in plan.outcomes.iter().filter(|o| o.skipped.is_none()) {
        let c = o.change;
        let _ = writeln!(out, "| `{}` | {} | {} | {} | {} | {} |", o.id, o.file, c.key, c.field, cell(&c.classic), cell(&c.definitive));
        if !c.note.is_empty() {
            seen.insert(o.id.clone(), c.note.clone());
        }
    }
    if !seen.is_empty() {
        out.push_str("\nComments the Definitive Edition files carry beside these lines:\n\n");
        for (id, note) in seen {
            let _ = writeln!(out, "- `{id}`: {note}");
        }
    }
    out.push_str("\n## Not applied\n\n| File | Record | Field | Classic | Definitive | Why |\n|---|---|---|---|---|---|\n");
    for o in plan.outcomes.iter().filter(|o| o.skipped.is_some()) {
        let c = o.change;
        let _ = writeln!(out, "| {} | {} | {} | {} | {} | {} |", o.file, c.key.replace('|', "\\|"), c.field, cell(&c.classic), cell(&c.definitive), o.skipped.as_deref().unwrap());
    }
    for f in report.files.iter().filter(|f| f.status == Status::Changed) {
        let (a, r) = (f.diff.added.len(), f.diff.removed.len());
        if a + r > 0 {
            let why = plan
                .files
                .iter()
                .find(|(x, _)| x.name == f.name && !matches!(f.name.as_str(), "handling.cfg" | "weapon.dat" | "object.dat"))
                .map_or("whole records added or removed; this generator only ports changed values", |(_, w)| w.as_str());
            let _ = writeln!(out, "| {} | (whole lines) | | {r} only in classic | {a} only in Definitive | {why} |", f.name);
        }
    }
    out.push_str("\n## Files\n\n| File | Status |\n|---|---|\n");
    for f in &report.files {
        let note = plan.files.iter().find(|(r, _)| r.name == f.name).map(|(_, w)| format!(": {w}")).unwrap_or_default();
        let status = match f.status { Status::Identical => "identical", Status::Formatting => "formatting only", Status::Changed => "changed" };
        let _ = writeln!(out, "| {} | {status}{note} |", f.name);
    }
    out
}

/// Write the resource folder. Refuses to overwrite a folder it did not make.
pub fn write<'a>(report: &'a Report, out: &Path, name: &str, force: bool) -> Result<Plan<'a>> {
    ensure!(
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
        "resource name {name:?} must be letters, digits, '-' or '_'"
    );
    if out.exists() {
        let ours = fs::read_to_string(out.join("meta.xml")).is_ok_and(|m| m.contains("definitive-mta"));
        ensure!(ours || force, "{} exists and was not made by this command; pass --force to overwrite", out.display());
    }
    let plan = plan(report);
    let mut files = vec![
        ("meta.xml", meta_xml(name)),
        ("shared/data.lua", data_lua(&plan, report)),
        ("README.md", readme(&plan, report, name)),
    ];
    files.extend(SCRIPTS.iter().map(|(path, _, source)| (*path, source.to_string())));
    for (file, body) in files {
        let path = out.join(file);
        fs::create_dir_all(path.parent().unwrap()).with_context(|| format!("creating {}", out.display()))?;
        fs::write(path, body)?;
    }
    Ok(plan)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lua_literals() {
        let mut s = String::new();
        Lua::Map(vec![("a", Lua::Num(8.0)), ("b", Lua::List(vec![Lua::Num(0.4), Lua::Str("x\"y".into())]))]).write(&mut s);
        assert_eq!(s, r#"{a = 8, b = {0.4, "x\"y"}}"#);
        let mut s = String::new();
        Lua::Str("a\\b\né".into()).write(&mut s);
        assert_eq!(s, r#""a\\b\010\195\169""#);
    }

    #[test]
    fn enums_match_mta_names() {
        assert_eq!(enumerate("colDamageEffect", 200.0), Some("breakable"));
        assert_eq!(enumerate("colDamageEffect", 20.0), Some("smash"));
        assert_eq!(enumerate("gunBreakMode", 1.0), Some("by_gun"));
        assert_eq!(enumerate("colDamageEffect", 7.0), None);
    }
}
