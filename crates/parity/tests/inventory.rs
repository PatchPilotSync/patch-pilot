use std::path::PathBuf;

use patchpilot_core::{
    Confidence, ItemKind, Manifest, PluginFormat, PortablePath, Product, ProductId,
};
use patchpilot_parity::inventory;

fn load(rel: &str) -> Manifest {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures")
        .join(rel);
    Manifest::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn groups_plugins_by_vendor_with_counts() {
    let inv = inventory(&load("parity/plan/golden.json"));
    assert_eq!((inv.plugins, inv.products, inv.templates), (7, 6, 1));
    let formats: Vec<_> = inv.formats.iter().map(|f| (f.format, f.count)).collect();
    assert_eq!(formats, [(PluginFormat::Vst3, 6), (PluginFormat::Aax, 1)]);
    let vendors: Vec<_> = inv.vendors.iter().map(|v| v.vendor.as_str()).collect();
    assert_eq!(
        vendors,
        ["Acme Audio", "FabFilter", "Native Instruments", "Waves"]
    );
    let verb = &inv.vendors[0].products[1];
    assert_eq!(verb.name, "Acme Verb");
    assert_eq!(verb.formats, [PluginFormat::Vst3, PluginFormat::Aax]);
    let apps: Vec<_> = inv.apps.iter().map(|a| (a.name.as_str(), a.kind)).collect();
    assert_eq!(
        apps,
        [
            ("iLok License Manager", ItemKind::LicenseTool),
            ("Native Access", ItemKind::VendorApp),
            ("PACE License Support", ItemKind::LicenseTool),
            ("Waves Central", ItemKind::VendorApp),
        ]
    );
}

#[test]
fn newest_version_best_confidence_unknown_vendor_last() {
    let mut m = load("parity/plan/golden.json");
    let verb = m
        .items
        .iter()
        .find(|i| i.format == Some(PluginFormat::Vst3) && i.version.as_deref() == Some("2.1.0"))
        .unwrap()
        .clone();
    let verb_confidence = verb.confidence;
    assert_ne!(verb_confidence, Confidence::Low);
    let mut old_vst2 = verb.clone();
    old_vst2.format = Some(PluginFormat::Vst2);
    old_vst2.version = Some("2.0".into());
    old_vst2.confidence = Confidence::Low;
    m.items.push(old_vst2);

    let id = patchpilot_core::ProductId("unknown/mystery".into());
    m.products.push(patchpilot_core::Product {
        canonical_id: id.clone(),
        vendor: String::new(),
        name: "Mystery".into(),
    });
    let mut mystery = verb;
    mystery.product_id = Some(id);
    m.items.push(mystery);

    let inv = inventory(&m);
    let row = &inv.vendors[0].products[1];
    assert_eq!(
        row.formats,
        [PluginFormat::Vst3, PluginFormat::Aax, PluginFormat::Vst2]
    );
    assert_eq!(row.version.as_deref(), Some("2.1.0"));
    // The VST3 was read from metadata, so the name-only VST2 doesn't drag
    // the product down (Arturia's Windows AAX shims have no version info).
    assert_eq!(row.confidence, verb_confidence);
    let last = inv.vendors.last().unwrap();
    assert_eq!(last.vendor, "");
    assert_eq!(last.products[0].name, "Mystery");
}

#[test]
fn preset_folders_carry_their_full_path_on_the_machine() {
    let mut m = load("parity/plan/golden.json");
    m.machine
        .path_map
        .roots
        .insert("PRESETS_USER".into(), r"C:\Users\sam\Documents".into());
    let template = m.items[0].clone();
    let folder = |id: &str, path: PortablePath| {
        let mut item = template.clone();
        item.kind = ItemKind::Folder;
        item.format = None;
        item.version = None;
        item.product_id = Some(ProductId(id.into()));
        item.path = path;
        item.size = Some(1024);
        item
    };
    for (id, path) in [
        (
            "presets/component-a",
            PortablePath::logical("PRESETS_USER", "Acme/Component"),
        ),
        (
            "presets/component-b",
            PortablePath::logical("NOT_MAPPED_HERE", "Other/Component"),
        ),
    ] {
        m.products.push(Product {
            canonical_id: ProductId(id.into()),
            vendor: String::new(),
            name: "Component presets".into(),
        });
        m.items.push(folder(id, path));
    }

    let inv = inventory(&m);
    let paths: Vec<_> = inv.presets.iter().map(|p| p.path.as_deref()).collect();
    assert_eq!(
        paths,
        [Some(r"C:\Users\sam\Documents\Acme\Component"), None]
    );
    // The UI reads `path` as optional, so it's left out rather than null.
    let json = serde_json::to_value(&inv.presets[1]).unwrap();
    assert!(json.get("path").is_none(), "{json}");
}
