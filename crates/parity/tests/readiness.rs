use std::collections::BTreeSet;
use std::path::PathBuf;

use patchpilot_core::{
    ItemKind, MachineInfo, Manifest, Matcher, Os, PathMap, PluginFormat, PortablePath, Product,
    ProductId, ProfileRule, RuleAction, TargetProfile,
};
use patchpilot_parity::reaper::{PluginRef, REAPER_RESOURCES, template_items};
use patchpilot_parity::{
    ParityState, ScoreWeights, TemplateReadiness, align_products, required_products, score_machine,
    target_readiness, template_readiness,
};

fn resource_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/parity/reaper/REAPER")
}

fn slug(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

/// Stand-in for `patchpilot_scanner::product_id`; stock JSFX are skipped.
fn product_of(r: &PluginRef) -> Option<ProductId> {
    (r.format != PluginFormat::Jsfx).then(|| {
        let vendor = r.vendor.as_deref().map_or("unknown".into(), slug);
        ProductId(format!("{vendor}/{}", slug(&r.name)))
    })
}

/// A Windows machine with the fixture templates and these Acme plug-ins.
fn machine(plugins: &[&str]) -> Manifest {
    let info = MachineInfo {
        id: "studio".into(),
        name: "Studio".into(),
        os: Os::Windows,
        arch: patchpilot_core::Arch::X86_64,
        os_version: None,
        path_map: PathMap::new(Os::Windows),
        disks: Vec::new(),
    };
    let mut m = Manifest::new(info, 0);
    let (products, items) = template_items(&resource_dir(), Os::Windows, product_of);
    m.products = products;
    m.items = items;
    for name in plugins {
        let id = ProductId(format!("acme-audio/{}", slug(name)));
        m.products.push(Product {
            canonical_id: id.clone(),
            vendor: "Acme Audio".into(),
            name: (*name).into(),
        });
        let mut item = patchpilot_core::Item::plugin(
            PluginFormat::Vst3,
            Os::Windows,
            PortablePath::logical("VST3_SYSTEM", format!("{name}.vst3")),
        );
        item.product_id = Some(id);
        item.version = Some("1.0".into());
        m.items.push(item);
    }
    m
}

const ALL: &[&str] = &[
    "Acme Verb",
    "Acme Comp",
    "Acme Delay",
    "Acme Synth",
    "Acme Piano",
    "Acme EQ (Mono)",
];

#[test]
fn templates_become_portable_items_with_requirements() {
    let (products, items) = template_items(&resource_dir(), Os::Macos, product_of);
    let names: Vec<_> = products.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "ColorThemes/Studio Dark.ReaperTheme",
            "FXChains/Bus Glue.RfxChain",
            "ProjectTemplates/Mix Template.RPP",
            "Scripts/Tools/Nudge.lua",
            "TrackTemplates/Vocals/Lead Vocal.RTrackTemplate",
        ]
    );
    // Scripts and themes are tracked (#45) but need no plug-ins; compiled
    // code, hidden folders and `__pycache__` under Scripts/ are skipped.
    assert_eq!(items.len(), 5);
    let ids: Vec<_> = products.iter().map(|p| p.canonical_id.0.as_str()).collect();
    assert!(
        ids.contains(&"reaper-script/scripts-tools-nudge-lua"),
        "{ids:?}"
    );
    assert!(
        ids.contains(&"reaper-theme/colorthemes-studio-dark-reapertheme"),
        "{ids:?}"
    );
    assert_eq!(items.iter().filter(|i| !i.requires.is_empty()).count(), 3);
    let lead = items
        .iter()
        .find(|i| {
            i.path
                == PortablePath::logical(
                    REAPER_RESOURCES,
                    "TrackTemplates/Vocals/Lead Vocal.RTrackTemplate",
                )
        })
        .expect("lead vocal template");
    assert_eq!(lead.kind, ItemKind::DawAsset);
    assert!(lead.platform_portable && lead.content_hash.is_some());
    let req: Vec<_> = lead.requires.iter().map(|p| p.0.as_str()).collect();
    // JSFX are left out by `product_of`; sorted and unique.
    assert_eq!(req, ["acme-audio/acme-comp", "acme-audio/acme-verb"]);
}

#[test]
fn readiness_names_the_missing_plugin() {
    let all_but_comp: Vec<_> = ALL.iter().copied().filter(|n| *n != "Acme Comp").collect();
    let m = machine(&all_but_comp);
    let ready = template_readiness(&m);
    assert_eq!(ready.len(), 3);
    let lead = ready
        .iter()
        .find(|t| t.name.ends_with("Lead Vocal.RTrackTemplate"))
        .unwrap();
    assert!(!lead.is_ready());
    assert_eq!(lead.missing, [ProductId::from("acme-audio/acme-comp")]);
    assert!(
        ready.iter().filter(|t| t.is_ready()).count() == 2,
        "{ready:?}"
    );
    assert!(
        template_readiness(&machine(ALL))
            .iter()
            .all(|t| t.is_ready())
    );
}

#[test]
fn readiness_says_where_each_template_is() {
    let mut m = machine(ALL);
    assert!(template_readiness(&m).iter().all(|t| t.path.is_none()));
    m.machine.path_map = PathMap::new(Os::Windows).with_root(REAPER_RESOURCES, r"C:\Reaper\");
    let ready = template_readiness(&m);
    let lead = ready
        .iter()
        .find(|t| t.name.ends_with("Lead Vocal.RTrackTemplate"))
        .unwrap();
    assert_eq!(
        lead.path.as_deref(),
        Some(r"C:\Reaper\TrackTemplates\Vocals\Lead Vocal.RTrackTemplate")
    );
}

#[test]
fn score_reason_says_templates_need_it() {
    let golden = machine(ALL);
    let all_but_comp: Vec<_> = ALL.iter().copied().filter(|n| *n != "Acme Comp").collect();
    let laptop = machine(&all_but_comp);
    let deps = required_products(&[&golden, &laptop]);
    assert!(deps.contains(&ProductId::from("acme-audio/acme-comp")));

    let with = score_machine(
        &golden,
        &TargetProfile::default(),
        &laptop,
        &deps,
        &ScoreWeights::default(),
    );
    let without = score_machine(
        &golden,
        &TargetProfile::default(),
        &laptop,
        &BTreeSet::new(),
        &ScoreWeights::default(),
    );
    assert!(
        with.score < without.score,
        "{} vs {}",
        with.score,
        without.score
    );
    assert_eq!(
        with.reasons[0].text,
        "1 plug-in your templates need is missing"
    );
    assert_eq!(
        with.reasons[0].products,
        [ProductId::from("acme-audio/acme-comp")]
    );
    // Same templates on both machines: they're in parity.
    let lead = with
        .diff
        .products
        .iter()
        .find(|p| p.name.ends_with("Lead Vocal.RTrackTemplate"))
        .unwrap();
    assert_eq!(lead.state, ParityState::InParity);
}

#[test]
fn unknown_vendor_requirements_align() {
    let mut golden = machine(ALL);
    let mut laptop = machine(ALL);
    // A template written by an older Reaper with no vendor in the name.
    laptop.items[0].requires = vec![ProductId::from("unknown/acme-comp")];
    align_products(&mut golden, &mut laptop);
    assert_eq!(
        laptop.items[0].requires,
        [ProductId::from("acme-audio/acme-comp")]
    );
}

/// A target that leaves these out, as Ignore does (`Store::target_for`).
fn ignoring(matchers: Vec<Matcher>) -> TargetProfile {
    TargetProfile {
        rules: matchers
            .into_iter()
            .map(|matcher| ProfileRule {
                action: RuleAction::Exclude,
                matcher,
            })
            .collect(),
        ..TargetProfile::default()
    }
}

#[test]
fn an_ignored_plugin_is_no_longer_asked_for_by_templates() {
    let all_but_comp: Vec<_> = ALL.iter().copied().filter(|n| *n != "Acme Comp").collect();
    let m = machine(&all_but_comp);
    let golden = machine(ALL);
    let comp = ProductId::from("acme-audio/acme-comp");
    let not_ready = |r: &[TemplateReadiness]| r.iter().filter(|t| !t.is_ready()).count();

    // No rules: the same as plain readiness.
    let plain = target_readiness(&golden, &TargetProfile::default(), &m);
    assert_eq!(plain, template_readiness(&m));
    assert_eq!(not_ready(&plain), 1);

    // By name, which also works for a plug-in the Primary Rig doesn't have.
    let by_name = ignoring(vec![Matcher::Product(comp.clone())]);
    let ready = target_readiness(&golden, &by_name, &m);
    assert_eq!((ready.len(), not_ready(&ready)), (3, 0));
    let empty = Manifest::new(m.machine.clone(), 0);
    assert_eq!(not_ready(&target_readiness(&empty, &by_name, &m)), 0);

    // By a rule that leaves every item of it out of the target (its vendor).
    let by_vendor = ignoring(vec![Matcher::Vendor("acme audio".into())]);
    assert_eq!(not_ready(&target_readiness(&golden, &by_vendor, &m)), 0);
    // Only the Primary Rig knows its vendor: without it there, it's still asked for.
    assert_eq!(not_ready(&target_readiness(&empty, &by_vendor, &m)), 1);

    // A rule for another plug-in changes nothing.
    let other = ignoring(vec![Matcher::Product("acme-audio/acme-verb".into())]);
    assert_eq!(not_ready(&target_readiness(&golden, &other, &m)), 1);
}

#[test]
fn an_ignored_template_is_not_listed() {
    let all_but_comp: Vec<_> = ALL.iter().copied().filter(|n| *n != "Acme Comp").collect();
    let m = machine(&all_but_comp);
    let lead = template_readiness(&m)
        .into_iter()
        .find(|t| !t.is_ready())
        .unwrap();

    let by_name = ignoring(vec![Matcher::Product(lead.product_id.clone())]);
    let left = target_readiness(&machine(ALL), &by_name, &m);
    assert_eq!(left.len(), 2);
    assert!(left.iter().all(TemplateReadiness::is_ready), "{left:?}");

    // A folder of templates, as Ignore on a Reaper folder writes it.
    let by_folder = ignoring(vec![Matcher::PathGlob(format!(
        "{REAPER_RESOURCES}/TrackTemplates/**"
    ))]);
    let left = target_readiness(&machine(ALL), &by_folder, &m);
    assert!(left.iter().all(|t| !t.name.starts_with("TrackTemplates/")));
    assert!(left.iter().all(TemplateReadiness::is_ready), "{left:?}");
}
