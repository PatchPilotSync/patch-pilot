//! Identity resolution between manifests.
//!
//! v1 product IDs are `<vendor>/<name>` slugs (see `patchpilot-scanner`).
//! When a scanner couldn't read a vendor (e.g. a VST3 with only an
//! `Info.plist`), the ID is `unknown/<name>`. [`align_products`] renames those
//! to the one known `<vendor>/<name>` with the same name across both
//! manifests, if there is exactly one.
//!
//! What templates require gets a second, looser pass (decision #138): a set
//! or rack names a plug-in as the DAW shows it ("Kick 2", "TR5 One",
//! "Pro-C 3"), while the scan names it from the file's metadata ("Kick2",
//! "One", "FabFilter Pro-C"). See [`loose_requirement_renames`].
//!
//! First, both manifests go through the plug-in catalog
//! ([`patchpilot_catalog::Catalog::canonicalize`]), which knows vendors'
//! other names and products' other spellings. Scans are canonicalized when
//! they are taken; doing it again here covers scans and Primary Rig versions saved
//! by older builds or against an older catalog.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use patchpilot_core::{ItemKind, Manifest, PortablePath, ProductId};

const UNKNOWN: &str = "unknown/";

/// Canonicalize both manifests through the catalog, then align
/// `unknown/<name>` product IDs between them. Returns how many distinct IDs
/// were renamed.
pub fn align_products(a: &mut Manifest, b: &mut Manifest) -> usize {
    // With the vendors the user set (decision #139).
    let canonical =
        patchpilot_catalog::canonicalize_for_user(a) + patchpilot_catalog::canonicalize_for_user(b);
    // name slug -> known IDs with that name
    let mut known: BTreeMap<String, Vec<ProductId>> = BTreeMap::new();
    for p in a.products.iter().chain(&b.products) {
        let id = &p.canonical_id.0;
        if id.starts_with(UNKNOWN) {
            continue;
        }
        if let Some((_, name)) = id.split_once('/') {
            let ids = known.entry(name.to_owned()).or_default();
            if !ids.contains(&p.canonical_id) {
                ids.push(p.canonical_id.clone());
            }
        }
    }
    // Unknown IDs come from products and from what templates require.
    let unknown: Vec<ProductId> = a
        .products
        .iter()
        .chain(&b.products)
        .map(|p| &p.canonical_id)
        .chain(a.items.iter().chain(&b.items).flat_map(|i| &i.requires))
        .filter(|id| id.0.starts_with(UNKNOWN))
        .cloned()
        .collect();
    let renames: BTreeMap<ProductId, ProductId> = unknown
        .into_iter()
        .filter_map(|id| {
            let name = id.0.strip_prefix(UNKNOWN)?;
            match known.get(name).map(Vec::as_slice) {
                Some([only]) => Some((id.clone(), only.clone())),
                _ => None,
            }
        })
        .collect();
    for m in [&mut *a, &mut *b] {
        rename(m, &renames);
    }
    let loose = loose_requirement_renames(a, b);
    for m in [&mut *a, &mut *b] {
        rename_requirements(m, &loose);
    }
    canonical + renames.len() + loose.len()
}

/// `unknown/<name>` IDs that templates require and no product shares a
/// name with, matched to the one product that is plainly the same plug-in:
///
/// 1. the same letters and digits (`kick-2` and `kick2`, `little-plate`
///    and `littleplate`), also without the vendor's name in front;
/// 2. the same as one of its plug-in files' names (`TR5 One.vst3` for a
///    product the file's metadata calls `One`, `FabFilter Pro-C 3.vst3` for
///    `FabFilter Pro-C`), without `x64` and the vendor's name;
/// 3. either of those, when the name ends in a point release spelled as a
///    second number (`Imagiro Piano 2 2` for `Imagiro Piano 2`).
///
/// A name that fits more than one product is left alone, as is anything a
/// product carries: only what templates require is renamed, so a missing
/// plug-in is never hidden by a guess about something installed.
fn loose_requirement_renames(a: &Manifest, b: &Manifest) -> BTreeMap<ProductId, ProductId> {
    let product_ids: HashSet<&ProductId> = a
        .products
        .iter()
        .chain(&b.products)
        .map(|p| &p.canonical_id)
        .collect();
    let mut by_name: BTreeMap<String, HashSet<&ProductId>> = BTreeMap::new();
    let mut by_file: BTreeMap<String, HashSet<&ProductId>> = BTreeMap::new();
    for p in a.products.iter().chain(&b.products) {
        let Some((vendor, name)) = p.canonical_id.0.split_once('/') else {
            continue;
        };
        let vendors = [words(vendor), words(&p.vendor)];
        for key in keys(&words(name), &vendors) {
            by_name.entry(key).or_default().insert(&p.canonical_id);
        }
    }
    for i in a.items.iter().chain(&b.items) {
        let (ItemKind::Plugin, Some(id), PortablePath::Logical { rel, .. }) =
            (i.kind, &i.product_id, &i.path)
        else {
            continue;
        };
        let Some(stem) = file_stem(rel) else { continue };
        let vendor = id.0.split_once('/').map_or("", |(v, _)| v);
        let product_vendor = a
            .product(id)
            .or_else(|| b.product(id))
            .map_or("", |p| p.vendor.as_str());
        let vendors = [words(vendor), words(product_vendor)];
        for key in keys(&without_arch(words(stem)), &vendors) {
            by_file.entry(key).or_default().insert(id);
        }
    }
    // The products a key fits, other than the requirement itself.
    let fits = |map: &BTreeMap<String, HashSet<&ProductId>>, key: &str, me: &ProductId| {
        map.get(key).map_or_else(Vec::new, |ids| {
            ids.iter()
                .filter(|id| **id != me)
                .map(|id| (*id).clone())
                .collect()
        })
    };
    let required: BTreeSet<&ProductId> = a
        .items
        .iter()
        .chain(&b.items)
        .flat_map(|i| &i.requires)
        .filter(|id| id.0.starts_with(UNKNOWN) && !product_ids.contains(id))
        .collect();
    required
        .into_iter()
        .filter_map(|id| {
            let name = without_arch(words(id.0.strip_prefix(UNKNOWN)?));
            let point_release = match name.as_slice() {
                [.., major, minor] if is_number(major) && is_number(minor) => {
                    Some(compact(&name[..name.len() - 1]))
                }
                _ => None,
            };
            // The first rule anything fits decides: one product, or none.
            let mut found = std::iter::once(compact(&name))
                .chain(point_release)
                .flat_map(|key| [fits(&by_name, &key, id), fits(&by_file, &key, id)])
                .find(|ids| !ids.is_empty())?;
            (found.len() == 1).then(|| (id.clone(), found.remove(0)))
        })
        .collect()
}

/// Lowercase ASCII-alphanumeric words.
fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

fn compact(words: &[String]) -> String {
    words.concat()
}

fn is_number(w: &str) -> bool {
    w.bytes().all(|b| b.is_ascii_digit())
}

/// Without a trailing `x64`, `x86_64`, `Win64` or `64bit`, as plug-in files
/// on Windows are often named (`Kick 2 x64.vst3`).
fn without_arch(mut w: Vec<String>) -> Vec<String> {
    const TAGS: &[&str] = &["x64", "win64", "64bit", "x32", "win32", "32bit"];
    if w.len() > 2 && w[w.len() - 2] == "x86" && w[w.len() - 1] == "64" {
        w.truncate(w.len() - 2);
    } else if w.len() > 1 && TAGS.contains(&w[w.len() - 1].as_str()) {
        w.pop();
    }
    w
}

/// The name as is, and without a vendor's words in front.
fn keys(name: &[String], vendors: &[Vec<String>]) -> Vec<String> {
    let mut out = vec![compact(name)];
    for v in vendors {
        if !v.is_empty() && name.len() > v.len() && name.starts_with(v) {
            out.push(compact(&name[v.len()..]));
        }
    }
    out.retain(|k| !k.is_empty());
    out
}

/// A plug-in file's name without its extension: `Kick 2 x64` for
/// `Kick 2 x64.vst3`, or the bundle's name for a file inside one.
fn file_stem(rel: &str) -> Option<&str> {
    const EXTS: &[&str] = &[".vst3", ".dll", ".vst", ".component", ".aaxplugin", ".clap"];
    rel.split(['/', '\\']).rev().find_map(|part| {
        let lower = part.to_ascii_lowercase();
        EXTS.iter()
            .find(|e| lower.ends_with(*e))
            .map(|e| &part[..part.len() - e.len()])
            .filter(|s| !s.trim().is_empty())
    })
}

fn rename_requirements(m: &mut Manifest, renames: &BTreeMap<ProductId, ProductId>) {
    for item in &mut m.items {
        if item.requires.iter().any(|id| renames.contains_key(id)) {
            for id in &mut item.requires {
                if let Some(new) = renames.get(id) {
                    *id = new.clone();
                }
            }
            item.requires.sort();
            item.requires.dedup();
        }
    }
}

fn rename(m: &mut Manifest, renames: &BTreeMap<ProductId, ProductId>) {
    for item in &mut m.items {
        if let Some(new) = item.product_id.as_ref().and_then(|id| renames.get(id)) {
            item.product_id = Some(new.clone());
        }
        if item.requires.iter().any(|id| renames.contains_key(id)) {
            for id in &mut item.requires {
                if let Some(new) = renames.get(id) {
                    *id = new.clone();
                }
            }
            item.requires.sort();
            item.requires.dedup();
        }
    }
    let mut products = std::mem::take(&mut m.products);
    for p in &mut products {
        if let Some(new) = renames.get(&p.canonical_id) {
            p.canonical_id = new.clone();
        }
    }
    // Drop duplicates created by the rename, keeping the entry that has a vendor.
    products.sort_by_key(|p| p.vendor.is_empty());
    let mut seen = HashSet::new();
    for p in products {
        if seen.insert(p.canonical_id.clone()) {
            m.products.push(p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use patchpilot_core::{
        Arch, Item, MachineInfo, Os, PathMap, PluginFormat, PortablePath, Product,
    };

    fn manifest(os: Os, products: &[(&str, &str)]) -> Manifest {
        let mut m = Manifest::new(
            MachineInfo {
                id: "m".into(),
                name: "m".into(),
                os,
                arch: Arch::X86_64,
                os_version: None,
                path_map: PathMap::new(os),
                disks: Vec::new(),
            },
            0,
        );
        for (id, vendor) in products {
            m.products.push(Product {
                canonical_id: (*id).into(),
                vendor: (*vendor).into(),
                name: id.split('/').nth(1).unwrap().into(),
            });
            let mut item = Item::plugin(
                PluginFormat::Vst3,
                os,
                PortablePath::logical("VST3_SYSTEM", *id),
            );
            item.product_id = Some((*id).into());
            m.items.push(item);
        }
        m
    }

    #[test]
    fn unknown_vendor_takes_the_unique_known_one() {
        let mut win = manifest(Os::Windows, &[("acme-audio/acme-delay", "Acme Audio")]);
        let mut mac = manifest(
            Os::Macos,
            &[("unknown/acme-delay", ""), ("unknown/solo", "")],
        );
        assert_eq!(align_products(&mut win, &mut mac), 1);
        assert_eq!(
            mac.items[0].product_id.as_ref().unwrap().0,
            "acme-audio/acme-delay"
        );
        assert_eq!(mac.items[1].product_id.as_ref().unwrap().0, "unknown/solo");
        assert_eq!(mac.products.len(), 2);
    }

    #[test]
    fn ambiguous_names_are_left_alone() {
        let mut a = manifest(
            Os::Windows,
            &[("acme/comp", "Acme"), ("other/comp", "Other")],
        );
        let mut b = manifest(Os::Macos, &[("unknown/comp", "")]);
        assert_eq!(align_products(&mut a, &mut b), 0);
        assert_eq!(b.items[0].product_id.as_ref().unwrap().0, "unknown/comp");
    }

    /// Joshua's PC (2026-12-02): an Ableton template names plug-ins as Live
    /// shows them, the scan names them from the files' metadata.
    #[test]
    fn templates_find_plugins_by_looser_names() {
        let mut pc = manifest(
            Os::Windows,
            &[
                ("sonic-academy/kick2", "Sonic Academy"),
                ("fabfilter/pro-c", "FabFilter"),
                ("ik-multimedia/one", "IK Multimedia"),
                ("fabfilter/one", "FabFilter"),
                ("unknown/littleplate", ""),
                ("imagiro/imagiro-piano-2", "imagiro"),
                ("valhalla-dsp/valhalladelay", "Valhalla DSP"),
            ],
        );
        for (item, file) in pc.items.iter_mut().zip([
            "Kick 2 x64.vst3",
            "FabFilter Pro-C 3.vst3",
            "TR5 One.vst3",
            "FabFilter One.vst3",
            "Soundtoys/LittlePlate.vst3",
            "imagiro piano 2.vst3",
            "ValhallaDelay.vst3",
        ]) {
            item.path = PortablePath::logical("VST3_SYSTEM", file);
        }
        let wanted = [
            "unknown/kick-2",
            "unknown/pro-c-3",
            "unknown/tr5-one",
            "unknown/little-plate",
            "unknown/imagiro-piano-2-2",
            "unknown/valhalladelay",
            "unknown/gullfoss-master",
            "unknown/valhallavintageverb",
            "unknown/one",
        ];
        let mut template = Item::plugin(
            PluginFormat::Vst3,
            Os::Windows,
            PortablePath::logical("ABLETON_USER_LIBRARY", "Templates/Main.als"),
        );
        template.kind = patchpilot_core::ItemKind::DawAsset;
        template.product_id = Some("ableton/lib/templates/main-als".into());
        template.requires = wanted.iter().map(|&w| w.into()).collect();
        pc.items.push(template);
        let mut golden = pc.clone();
        align_products(&mut golden, &mut pc);

        let have: HashSet<_> = pc
            .products
            .iter()
            .map(|p| p.canonical_id.0.as_str())
            .collect();
        let missing: Vec<_> = pc
            .items
            .last()
            .unwrap()
            .requires
            .iter()
            .map(|r| r.0.as_str())
            .filter(|r| !have.contains(r))
            .collect();
        // Gullfoss and VintageVerb aren't there (the catalog still names
        // VintageVerb's vendor, decision #139); "One" fits two plug-ins.
        assert_eq!(
            missing,
            [
                "unknown/gullfoss-master",
                "unknown/one",
                "valhalla-dsp/valhallavintageverb"
            ]
        );
        // Installed products keep their IDs.
        assert!(have.contains("sonic-academy/kick2") && have.contains("fabfilter/pro-c"));
    }

    #[test]
    fn a_different_major_version_is_still_missing() {
        let mut a = manifest(Os::Windows, &[("fabfilter/pro-c", "FabFilter")]);
        a.items[0].path = PortablePath::logical("VST3_SYSTEM", "FabFilter Pro-C 2.vst3");
        let mut b = a.clone();
        b.items[0].requires = vec!["unknown/pro-c-3".into(), "unknown/pro-c".into()];
        align_products(&mut a, &mut b);
        assert_eq!(
            b.items[0].requires,
            ["fabfilter/pro-c".into(), "unknown/pro-c-3".into()]
        );
    }
}
