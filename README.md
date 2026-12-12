# definitive-mta

Compares the data files of classic GTA San Andreas (PC) with the copies the
Definitive Edition ships, and writes an [MTA:SA](https://multitheftauto.com)
resource that applies, at runtime, the differences MTA's Lua API can apply.
Every difference it cannot apply is listed in the generated resource's
`README.md` with the reason.

That is all it does: data-file changes in, one MTA resource out. It does not
touch models, textures, maps or scripts, and it does not modify either game.

No game files are included in this repository or in the generated resource
beyond the changed values themselves. You need your own copies of both games.

## What you need

- Classic GTA San Andreas for PC (the `data` folder of an install).
- GTA San Andreas – The Definitive Edition for PC (its
  `Gameface/Content/Paks/pakchunk0-WindowsNoEditor.pak`).
- [rage](https://github.com/VIRUXE/rage-cli), or any other Unreal Engine pak
  extractor, to unpack the Definitive Edition's data files. This tool does not
  read paks itself.
- Rust (to build), and an MTA:SA 1.6 server to run the resource.

## 1. Extract the Definitive Edition data

The Definitive Edition keeps the classic-format text files under
`Gameface/Content/OriginalData/GTASA/data` inside its main pak:

```
rage pak extract "<DE>\Gameface\Content\Paks\pakchunk0-WindowsNoEditor.pak" "*/OriginalData/GTASA/data/*" -o de
```

This writes `de/Gameface/Content/OriginalData/GTASA/data/` (about 700 files, 23 MB;
only the `.dat`, `.cfg` and `.ide` files directly in `data` are compared).

## 2. Compare

```
cargo run --release -- diff --classic "C:\Games\GTA San Andreas" --definitive de
```

`--classic` takes the install folder or its `data` folder. `--definitive` takes
the folder given to `-o` above or the extracted `data` folder itself. Both can
also come from the `GTASA_PATH` and `GTASA_DE_DATA` environment variables.
`diff --all` also lists files that are identical or differ only in formatting.

## 3. Generate the resource

```
cargo run --release -- mta --classic "C:\Games\GTA San Andreas" --definitive de -o out/definitive
```

Copy `out/definitive` into your server's `mods/deathmatch/resources` and
`start definitive`. The folder name is the resource name unless `--name` is
given. The command refuses to overwrite a folder it did not create unless you
pass `--force`.

The resource contains `meta.xml`, `shared/data.lua` (the changes), the scripts
that apply them (`server/` for handling and weapons, `client/` for object
physics, `shared/util.lua` for helpers both use) and a `README.md` with three
tables: changes applied, changes not applied and why, and the status of every
file compared.

### Using the resource

- Changes apply when the resource starts and are undone when it stops.
- Handling is changed only for models whose value is still the game default,
  so another resource's custom handling wins. Vehicles that already exist are
  updated too.
- The `*disabled` setting takes a comma-separated list of change IDs from the
  generated README (for example `handling/reefer/percentsubmerged` or
  `object/newstandnew1`) to leave out. Restart the resource after changing it.
- Messages go to the debug log, prefixed with `[definitive]`.

## What MTA can and cannot apply

| Data | Applied? | How, or why not |
|---|---|---|
| `handling.cfg` car lines | Yes, server-side | `setModelHandling`, for each model that uses the handling ID in the classic `vehicles.ide`. MTA reports some fields in internal units (`engineAcceleration` is 0.4 × the cfg value), so the original value is scaled by the Definitive/classic ratio instead of writing cfg numbers. |
| `handling.cfg` `ABS`, `monetary`, `animGroup` | No | SA ignores ABS; monetary only affects single-player payouts; MTA documents `animGroup` as having no effect. |
| `handling.cfg` bike, flying, boat lines | No | MTA has no function for these handling sections. |
| `weapon.dat` guns | Yes, server-side | `setWeaponProperty`, for the poor/std/pro skill levels and the properties MTA exposes. |
| `weapon.dat` melee | No | `setWeaponProperty` rejects weapons 0–15. |
| `weapon.dat` other gun fields (e.g. radius) | No | No matching weapon property in MTA. |
| `object.dat` | Yes, client-side | `engineSetObjectGroupPhysicalProperty`. SA folds identical lines into at most 160 shared groups, so a group other models use is never edited: the model moves to a group that already has the wanted values, or gets its own group (the one it has if nothing else uses it, else an unused one) filled with its values plus the changes. If no group is free the change is skipped and logged. |
| `water.dat` | No | MTA cannot change the flags of the world's water; `createWater` only adds new water. |
| `clothes.dat` | No | No function for the clothing rules. |
| `fonts.dat` | No | MTA cannot change the game font's character widths. |
| `shopping.dat` | No | No function for shop prices and stock. |
| `statdisp.dat` | No | No function for the single-player stats screen. |
| Anything else | No | No scripting function; the file is listed in the generated README. |

Whole lines that exist in only one of the two versions are listed but not
applied: the generator only ports changed values of existing records.

## Tests

`cargo test` runs on small synthetic fixtures. To also check against real data:

```
DEFINITIVE_MTA_CLASSIC=<classic data> DEFINITIVE_MTA_DE=<extracted de> cargo test real_install
```

## License

Released into the public domain under the [Unlicense](LICENSE).
