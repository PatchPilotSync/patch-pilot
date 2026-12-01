//! Template readiness (#37, strategy section 16 step 3): does a machine have
//! every plug-in its templates, racks and projects use?

use std::collections::{BTreeSet, HashMap};

use patchpilot_core::{Item, Manifest, Product, ProductId, TargetProfile};

use crate::reaper_ext::is_extension;

/// One template (or rack, or project) on a machine.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct TemplateReadiness {
    pub product_id: ProductId,
    /// Display name, e.g. `TrackTemplates/Vocals/Lead Vocal.RTrackTemplate`.
    pub name: String,
    /// Where it is on that machine, as the machine's OS spells it. `None` when
    /// its root isn't mapped there. Only openable on the machine itself.
    pub path: Option<String>,
    /// Required products the machine has no item for. Empty = ready.
    pub missing: Vec<ProductId>,
}

impl TemplateReadiness {
    pub fn is_ready(&self) -> bool {
        self.missing.is_empty()
    }
}

/// Readiness of every item on `machine` that requires other products,
/// in manifest order. Run [`crate::align_products`] first so `unknown/`
/// references match. The Reaper extensions scripts call are left out:
/// the extensions check reports those (decision #104).
pub fn template_readiness(machine: &Manifest) -> Vec<TemplateReadiness> {
    readiness(machine, |_| true, |_| true)
}

/// [`template_readiness`] through the machine's target (its profile plus
/// what was ignored there, `Store::target_for`), so Ignore reaches templates
/// too (decision #128): a template the target leaves out isn't listed, and a
/// plug-in it leaves out isn't asked for. That is a Primary Rig product with
/// every item excluded, or any product excluded by name, which is how a
/// plug-in that's installed nowhere gets ignored. Pass aligned manifests.
pub fn target_readiness(
    golden: &Manifest,
    profile: &TargetProfile,
    machine: &Manifest,
) -> Vec<TemplateReadiness> {
    if profile.rules.is_empty() {
        return template_readiness(machine);
    }
    fn products(m: &Manifest) -> HashMap<&ProductId, &Product> {
        m.products
            .iter()
            .rev()
            .map(|p| (&p.canonical_id, p))
            .collect()
    }
    let (golden_products, machine_products) = (products(golden), products(machine));
    let included = |i: &Item, of: &HashMap<&ProductId, &Product>| {
        profile.includes(i, i.product_id.as_ref().and_then(|id| of.get(id).copied()))
    };
    let (mut kept, mut left_out) = (BTreeSet::new(), BTreeSet::new());
    for i in &golden.items {
        if let Some(id) = &i.product_id {
            if included(i, &golden_products) {
                kept.insert(id);
            } else {
                left_out.insert(id);
            }
        }
    }
    readiness(
        machine,
        |i| included(i, &machine_products),
        |id| !profile.excludes_product(id) && (kept.contains(id) || !left_out.contains(id)),
    )
}

/// Readiness of the items `listed` accepts, asking only for the products
/// `wanted` accepts.
fn readiness(
    machine: &Manifest,
    listed: impl Fn(&Item) -> bool,
    wanted: impl Fn(&ProductId) -> bool,
) -> Vec<TemplateReadiness> {
    let have: BTreeSet<&ProductId> = machine
        .items
        .iter()
        .filter_map(|i| i.product_id.as_ref())
        .collect();
    machine
        .items
        .iter()
        .filter(|i| i.requires.iter().any(|r| !is_extension(r)))
        .filter(|i| listed(i))
        .filter_map(|i| {
            let id = i.product_id.clone()?;
            let name = machine
                .product(&id)
                .map_or_else(|| id.to_string(), |p| p.name.clone());
            Some(TemplateReadiness {
                missing: i
                    .requires
                    .iter()
                    .filter(|r| !have.contains(r) && !is_extension(r) && wanted(r))
                    .cloned()
                    .collect(),
                product_id: id,
                name,
                path: machine.machine.path_map.resolve(&i.path),
            })
        })
        .collect()
}

/// Every product something in these manifests requires: the set
/// [`crate::score_machine`] weighs up as template dependencies.
pub fn required_products(manifests: &[&Manifest]) -> BTreeSet<ProductId> {
    manifests
        .iter()
        .flat_map(|m| &m.items)
        .flat_map(|i| i.requires.iter().cloned())
        .filter(|r| !is_extension(r))
        .collect()
}
