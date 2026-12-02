//! The plug-in catalog: which vendor and product a plug-in really is, across
//! formats and OSes, and the newest version we know of.
//!
//! Product IDs from the scanners are name-based slugs (decision #20), so the
//! same plug-in can arrive as `fabfilter/fabfilter-pro-q-4` (a VST3 named
//! after its file), `fabfilter-software-instruments/pro-q-4` (an AU with the
//! full company name) or `unknown/pro-q-4` (no vendor readable). The catalog
//! knows each vendor's other names and each product's other spellings, and
//! [`Catalog::canonicalize`] rewrites a manifest to one ID per product.
//!
//! A copy ships inside the app (`data/catalog.json`). A newer one, fetched by
//! the app from the public releases repo (decision #47), replaces it with
//! [`install`]. Matching is deliberately conservative: an ID is only changed
//! when its vendor is known, or when an unknown-vendor name matches exactly
//! one catalog product.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, OnceLock, RwLock};

use patchpilot_core::{ItemKind, Manifest, PortablePath, ProductId};
use serde::{Deserialize, Serialize};

/// Version of the catalog JSON format this build reads.
pub const CATALOG_VERSION: u32 = 1;

const BUNDLED: &str = include_str!("../data/catalog.json");
const UNKNOWN: &str = "unknown";
/// A vendor name glued to a product name ("ValhallaVintageVerb") is only
/// stripped for vendor keys at least this long, so "NI" never eats "Nice".
const MIN_GLUED_PREFIX: usize = 6;
/// A vendor glued to the front of an unknown-vendor name ("ValhallaShimmer")
/// only names the vendor for keys at least this long: long enough that the
/// name can't be a word of its own ("Output" + "Meter").
const MIN_GLUED_VENDOR: usize = 8;

/// The catalog file, as written in `data/catalog.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogFile {
    pub catalog_version: u32,
    /// When the catalog was last edited, `YYYY-MM-DD`. A fetched catalog only
    /// replaces the bundled one when it is newer.
    pub updated: String,
    #[serde(default)]
    pub vendors: Vec<Vendor>,
    #[serde(default)]
    pub products: Vec<CatalogProduct>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Vendor {
    /// Slug used as the first half of product IDs, e.g. `fabfilter`.
    pub id: String,
    /// Display name.
    pub name: String,
    /// Other names the vendor's plug-ins report (company names, short forms).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogProduct {
    /// A [`Vendor::id`].
    pub vendor: String,
    /// Display name, without the vendor in front unless the vendor brands it so.
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// The newest release we know of. Absent until someone has checked it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest: Option<Release>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    /// The vendor's version string, as their plug-ins report it.
    pub version: String,
    /// Release date, `YYYY-MM-DD`, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error(
        "catalog version {0} is newer than this build supports ({CATALOG_VERSION}); update Patch Pilot"
    )]
    UnsupportedVersion(u32),
    #[error("invalid catalog JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("catalog product {product:?} names unknown vendor {vendor:?}")]
    UnknownVendor { vendor: String, product: String },
}

/// What [`Catalog::resolve`] found for a product ID.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub id: ProductId,
    /// The vendor's display name.
    pub vendor: String,
    /// The catalog product, when the product itself (not just its vendor) is known.
    pub product: Option<CatalogProduct>,
    /// For a known vendor but unknown product: the product name with the
    /// vendor's name taken off the front, if it had one.
    stripped_name: bool,
}

/// A loaded catalog with its lookup tables.
#[derive(Debug)]
pub struct Catalog {
    file: CatalogFile,
    /// Compact vendor key (any of its names) -> index into `file.vendors`.
    vendor_by_key: HashMap<String, usize>,
    /// Vendor index -> its keys as slugs, longest first, for prefix stripping.
    vendor_slugs: Vec<Vec<String>>,
    /// (vendor index, compact product key) -> index into `file.products`.
    product_by_key: HashMap<(usize, String), usize>,
    /// Compact product key -> product indexes, for unknown-vendor IDs.
    product_by_name: HashMap<String, Vec<usize>>,
}

impl Catalog {
    /// The catalog compiled into this build.
    pub fn bundled() -> Self {
        Self::from_json(BUNDLED).expect("bundled catalog is valid")
    }

    pub fn from_json(json: &str) -> Result<Self, CatalogError> {
        #[derive(Deserialize)]
        struct Header {
            catalog_version: u32,
        }
        let Header { catalog_version } = serde_json::from_str(json)?;
        if catalog_version > CATALOG_VERSION {
            return Err(CatalogError::UnsupportedVersion(catalog_version));
        }
        Self::new(serde_json::from_str(json)?)
    }

    pub fn new(file: CatalogFile) -> Result<Self, CatalogError> {
        let mut vendor_by_key = HashMap::new();
        let mut vendor_slugs = Vec::new();
        for (i, v) in file.vendors.iter().enumerate() {
            let mut slugs: Vec<String> = [v.id.as_str(), v.name.as_str()]
                .into_iter()
                .chain(v.aliases.iter().map(String::as_str))
                .map(vendor_slug)
                .filter(|s| !s.is_empty())
                .collect();
            slugs.sort_by_key(|s| std::cmp::Reverse(s.len()));
            slugs.dedup();
            for s in &slugs {
                vendor_by_key.entry(compact(s)).or_insert(i);
            }
            vendor_slugs.push(slugs);
        }
        let mut catalog = Self {
            file,
            vendor_by_key,
            vendor_slugs,
            product_by_key: HashMap::new(),
            product_by_name: HashMap::new(),
        };
        for (i, p) in catalog.file.products.iter().enumerate() {
            let v = catalog
                .file
                .vendors
                .iter()
                .position(|v| v.id == p.vendor)
                .ok_or_else(|| CatalogError::UnknownVendor {
                    vendor: p.vendor.clone(),
                    product: p.name.clone(),
                })?;
            let names = std::iter::once(&p.name).chain(&p.aliases);
            for name in names {
                let key = compact(&catalog.strip_vendor(v, &slug(name)).0);
                catalog.product_by_key.entry((v, key.clone())).or_insert(i);
                // By the name as branded too ("ValhallaDelay", not just "Delay").
                for key in [key, compact(&slug(name))] {
                    let by_name = catalog.product_by_name.entry(key).or_default();
                    if !by_name.contains(&i) {
                        by_name.push(i);
                    }
                }
            }
        }
        Ok(catalog)
    }

    pub fn file(&self) -> &CatalogFile {
        &self.file
    }

    /// `YYYY-MM-DD` of the last edit.
    pub fn updated(&self) -> &str {
        &self.file.updated
    }

    pub fn vendor(&self, id: &str) -> Option<&Vendor> {
        self.file.vendors.iter().find(|v| v.id == id)
    }

    /// The canonical ID of a catalog product.
    pub fn product_id(&self, p: &CatalogProduct) -> ProductId {
        ProductId(format!("{}/{}", p.vendor, slug(&p.name)))
    }

    /// The catalog product with this canonical ID, if any.
    pub fn product(&self, id: &ProductId) -> Option<&CatalogProduct> {
        self.file
            .products
            .iter()
            .find(|p| &self.product_id(p) == id)
    }

    /// Where this `<vendor>/<name>` product ID belongs, if the catalog knows
    /// its vendor (or, for `unknown/<name>`, exactly one product of that name).
    pub fn resolve(&self, id: &ProductId) -> Option<Resolved> {
        let (vendor_part, name_part) = id.0.split_once('/')?;
        if name_part.is_empty() {
            return None;
        }
        let vendor = if vendor_part == UNKNOWN {
            self.vendor_from_name(name_part)
        } else {
            self.vendor_by_key
                .get(&compact(&vendor_slug(vendor_part)))
                .copied()
        };
        let Some(v) = vendor else {
            if vendor_part != UNKNOWN {
                return None;
            }
            // No vendor anywhere: a unique catalog name still places it.
            return match self
                .product_by_name
                .get(&compact(name_part))
                .map(Vec::as_slice)
            {
                Some(&[only]) => Some(self.resolved_product(only)),
                _ => None,
            };
        };
        let (name, stripped) = self.strip_vendor(v, name_part);
        if let Some(&p) = self.product_by_key.get(&(v, compact(&name))) {
            return Some(self.resolved_product(p));
        }
        let vendor = &self.file.vendors[v];
        // Glued prefixes are only stripped for matching, not in the ID.
        let name = if stripped == Strip::Words {
            name
        } else {
            name_part.to_owned()
        };
        Some(Resolved {
            id: ProductId(format!("{}/{}", vendor.id, name)),
            vendor: vendor.name.clone(),
            product: None,
            stripped_name: stripped == Strip::Words,
        })
    }

    fn resolved_product(&self, i: usize) -> Resolved {
        let p = &self.file.products[i];
        Resolved {
            id: self.product_id(p),
            vendor: self
                .vendor(&p.vendor)
                .map_or_else(String::new, |v| v.name.clone()),
            product: Some(p.clone()),
            stripped_name: false,
        }
    }

    /// A vendor named at the start of an unknown-vendor product name, as
    /// whole words ("FabFilter Pro-Q 4") or, for long vendor names, glued on
    /// ("ValhallaShimmer").
    fn vendor_from_name(&self, name_slug: &str) -> Option<usize> {
        let glued = compact(name_slug);
        self.vendor_slugs
            .iter()
            .enumerate()
            .flat_map(|(i, slugs)| slugs.iter().map(move |s| (i, s)))
            .filter(|(_, s)| {
                let words = name_slug
                    .strip_prefix(s.as_str())
                    .is_some_and(|rest| rest.len() > 1 && rest.starts_with('-'));
                let key = compact(s);
                words
                    || (key.len() >= MIN_GLUED_VENDOR
                        && glued.strip_prefix(&key).is_some_and(|rest| rest.len() >= 3))
            })
            .max_by_key(|(_, s)| s.len())
            .map(|(i, _)| i)
    }

    /// Take vendor `v`'s name off the front of a product name slug.
    fn strip_vendor(&self, v: usize, name_slug: &str) -> (String, Strip) {
        for s in &self.vendor_slugs[v] {
            if let Some(rest) = name_slug.strip_prefix(s.as_str())
                && let Some(rest) = rest.strip_prefix('-')
                && !rest.is_empty()
            {
                return (rest.to_owned(), Strip::Words);
            }
        }
        let glued = compact(name_slug);
        for s in &self.vendor_slugs[v] {
            let key = compact(s);
            if key.len() >= MIN_GLUED_PREFIX
                && let Some(rest) = glued.strip_prefix(&key)
                && !rest.is_empty()
            {
                return (rest.to_owned(), Strip::Glued);
            }
        }
        (name_slug.to_owned(), Strip::None)
    }

    /// Rewrite plug-in product IDs (and what templates require) to the
    /// catalog's, and use its vendor and product names. Returns how many
    /// distinct IDs changed. Products that end up with the same ID merge.
    pub fn canonicalize(&self, m: &mut Manifest) -> usize {
        let mut plugin_ids: Vec<ProductId> = m
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::Plugin)
            .filter_map(|i| i.product_id.clone())
            .chain(m.items.iter().flat_map(|i| i.requires.iter().cloned()))
            .collect();
        plugin_ids.sort();
        plugin_ids.dedup();
        let folders = self.folder_vendors(m);
        let mut resolved: BTreeMap<ProductId, Resolved> = BTreeMap::new();
        for id in plugin_ids.iter().cloned() {
            let r = match folders.get(&id) {
                Some(&v) => self.resolve(&ProductId(id.0.replacen(
                    UNKNOWN,
                    &self.file.vendors[v].id,
                    1,
                ))),
                None => self.resolve(&id),
            };
            if let Some(r) = r {
                resolved.insert(id, r);
            }
        }
        self.align_unknown(m, &plugin_ids, &mut resolved);
        let changed = resolved.iter().filter(|(old, r)| **old != r.id).count();

        for item in &mut m.items {
            if item.kind == ItemKind::Plugin
                && let Some(r) = item.product_id.as_ref().and_then(|id| resolved.get(id))
            {
                item.product_id = Some(r.id.clone());
            }
            if item.requires.iter().any(|id| resolved.contains_key(id)) {
                for id in &mut item.requires {
                    if let Some(r) = resolved.get(id) {
                        *id = r.id.clone();
                    }
                }
                item.requires.sort();
                item.requires.dedup();
            }
        }

        let products = std::mem::take(&mut m.products);
        for mut p in products {
            if let Some(r) = resolved.get(&p.canonical_id) {
                p.canonical_id = r.id.clone();
                p.vendor = r.vendor.clone();
                if let Some(cp) = &r.product {
                    p.name = cp.name.clone();
                } else if r.stripped_name {
                    p.name = strip_display_prefix(&p.name, &self.vendor_names(&r.vendor));
                }
            }
            if m.product(&p.canonical_id).is_none() {
                m.products.push(p);
            }
        }
        changed
    }

    /// An `unknown/` plug-in the catalog can't place takes the one vendor
    /// this manifest knows for the same name: an AAX without a vendor next to
    /// the VST3 that names it is one plug-in, not two.
    fn align_unknown(
        &self,
        m: &Manifest,
        plugin_ids: &[ProductId],
        resolved: &mut BTreeMap<ProductId, Resolved>,
    ) {
        let vendor_of =
            |id: &ProductId| m.product(id).map_or_else(String::new, |p| p.vendor.clone());
        // name slug -> the known IDs (after the catalog) with that name
        let mut known: BTreeMap<String, Vec<(ProductId, String)>> = BTreeMap::new();
        for id in plugin_ids {
            let (new, vendor) = match resolved.get(id) {
                Some(r) => (r.id.clone(), r.vendor.clone()),
                None => (id.clone(), vendor_of(id)),
            };
            let Some((v, name)) = new.0.split_once('/') else {
                continue;
            };
            if v == UNKNOWN {
                continue;
            }
            let ids = known.entry(name.to_owned()).or_default();
            if !ids.iter().any(|(k, _)| *k == new) {
                ids.push((new.clone(), vendor));
            }
        }
        for id in plugin_ids {
            if resolved.contains_key(id) {
                continue;
            }
            let Some(name) = id.0.strip_prefix(UNKNOWN).and_then(|n| n.strip_prefix('/')) else {
                continue;
            };
            if let Some([(only, vendor)]) = known.get(name).map(Vec::as_slice) {
                resolved.insert(
                    id.clone(),
                    Resolved {
                        id: only.clone(),
                        vendor: vendor.clone(),
                        product: None,
                        stripped_name: false,
                    },
                );
            }
        }
    }

    /// Vendors of `unknown/` plug-ins installed in a folder named after a
    /// known vendor (`VST3/MeldaProduction/Dynamics/MCompressor.vst3`).
    fn folder_vendors(&self, m: &Manifest) -> BTreeMap<ProductId, usize> {
        let mut out = BTreeMap::new();
        for item in m.items.iter().filter(|i| i.kind == ItemKind::Plugin) {
            let Some(id) = item.product_id.as_ref().filter(|id| {
                id.0.split_once('/')
                    .is_some_and(|(vendor, _)| vendor == UNKNOWN)
            }) else {
                continue;
            };
            let PortablePath::Logical { rel, .. } = &item.path else {
                continue;
            };
            let Some((folder, _)) = rel.split_once('/') else {
                continue;
            };
            if let Some(&v) = self.vendor_by_key.get(&compact(&vendor_slug(folder))) {
                out.entry(id.clone()).or_insert(v);
            }
        }
        out
    }

    /// Where a plug-in listed as `id` goes when the user says its vendor is
    /// `vendor` (decision #139): the new product ID and the vendor's display
    /// name. A vendor the catalog knows takes its ID and name, and its
    /// products their catalog IDs.
    pub fn vendor_fixed(&self, id: &ProductId, vendor: &str) -> Option<(ProductId, String)> {
        let vendor = vendor.trim();
        let (_, name) = id.0.split_once('/')?;
        if vendor.is_empty() || name.is_empty() {
            return None;
        }
        if let Some(v) = self.vendor_named(vendor) {
            let placed = ProductId(format!("{}/{name}", v.id));
            return Some(match self.resolve(&placed) {
                Some(r) => (r.id, r.vendor),
                None => (placed, v.name.clone()),
            });
        }
        let slug = vendor_slug(vendor);
        if slug.is_empty() {
            return None;
        }
        Some((ProductId(format!("{slug}/{name}")), vendor.to_owned()))
    }

    /// Give plug-ins the vendors the user set (`product ID -> vendor`), after
    /// [`Catalog::canonicalize`]. Returns how many distinct IDs changed.
    /// Products that end up with the same ID merge.
    pub fn apply_vendor_fixes(&self, m: &mut Manifest, fixes: &BTreeMap<String, String>) -> usize {
        if fixes.is_empty() {
            return 0;
        }
        let mut renames: BTreeMap<ProductId, (ProductId, String)> = BTreeMap::new();
        let ids = m
            .items
            .iter()
            .filter(|i| i.kind == ItemKind::Plugin)
            .filter_map(|i| i.product_id.as_ref())
            .chain(m.items.iter().flat_map(|i| &i.requires));
        for id in ids {
            if renames.contains_key(id) {
                continue;
            }
            if let Some(fixed) = fixes.get(&id.0).and_then(|v| self.vendor_fixed(id, v)) {
                renames.insert(id.clone(), fixed);
            }
        }
        if renames.is_empty() {
            return 0;
        }
        for item in &mut m.items {
            if let Some((new, _)) = item.product_id.as_ref().and_then(|id| renames.get(id)) {
                item.product_id = Some(new.clone());
            }
            if item.requires.iter().any(|id| renames.contains_key(id)) {
                for id in &mut item.requires {
                    if let Some((new, _)) = renames.get(id) {
                        *id = new.clone();
                    }
                }
                item.requires.sort();
                item.requires.dedup();
            }
        }
        let products = std::mem::take(&mut m.products);
        for mut p in products {
            if let Some((new, vendor)) = renames.get(&p.canonical_id) {
                p.canonical_id = new.clone();
                p.vendor = vendor.clone();
            }
            if m.product(&p.canonical_id).is_none() {
                m.products.push(p);
            }
        }
        renames.iter().filter(|(old, (new, _))| *old != new).count()
    }

    /// The product IDs plug-ins end up with under these user-set vendors.
    pub fn fixed_ids(
        &self,
        fixes: &BTreeMap<String, String>,
    ) -> std::collections::BTreeSet<String> {
        fixes
            .iter()
            .filter_map(|(id, v)| self.vendor_fixed(&ProductId(id.clone()), v))
            .map(|(id, _)| id.0)
            .collect()
    }

    /// The vendor with this name or alias, if the catalog knows it.
    pub fn vendor_named(&self, name: &str) -> Option<&Vendor> {
        let key = compact(&vendor_slug(name));
        if key.is_empty() {
            return None;
        }
        self.vendor_by_key.get(&key).map(|&v| &self.file.vendors[v])
    }

    fn vendor_names(&self, display: &str) -> Vec<String> {
        self.file
            .vendors
            .iter()
            .filter(|v| v.name == display)
            .flat_map(|v| std::iter::once(v.name.clone()).chain(v.aliases.iter().cloned()))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Strip {
    None,
    /// "FabFilter Pro-Q 4" -> "Pro-Q 4".
    Words,
    /// "ValhallaRoom" -> "Room", for matching only.
    Glued,
}

/// "FabFilter Pro-Q 4" -> "Pro-Q 4" when "FabFilter" is one of `vendors`.
fn strip_display_prefix(name: &str, vendors: &[String]) -> String {
    let mut best = name;
    for v in vendors {
        if name.len() > v.len()
            && name.is_char_boundary(v.len())
            && name[..v.len()].eq_ignore_ascii_case(v)
        {
            let rest = name[v.len()..].trim_start_matches([' ', '-', '_', ':']);
            if !rest.is_empty() && rest.len() < best.len() && name[v.len()..] != *rest {
                best = rest;
            }
        }
    }
    best.to_owned()
}

/// Lowercase alphanumeric words joined by `-`, the same as the scanner's slugs.
pub fn slug(s: &str) -> String {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

/// Vendor slug without company-form suffixes, matching the scanner's.
fn vendor_slug(v: &str) -> String {
    const SUFFIXES: &[&str] = &[
        "inc",
        "ltd",
        "llc",
        "gmbh",
        "ag",
        "ab",
        "co",
        "corp",
        "corporation",
        "limited",
        "sa",
        "bv",
        "srl",
        "kg",
        "pty",
    ];
    let mut words: Vec<String> = slug(v).split('-').map(str::to_owned).collect();
    while words.len() > 1 && words.last().is_some_and(|w| SUFFIXES.contains(&w.as_str())) {
        words.pop();
    }
    words.join("-")
}

fn compact(slug: &str) -> String {
    slug.chars().filter(|c| *c != '-').collect()
}

fn current_cell() -> &'static RwLock<Arc<Catalog>> {
    static CURRENT: OnceLock<RwLock<Arc<Catalog>>> = OnceLock::new();
    CURRENT.get_or_init(|| RwLock::new(Arc::new(Catalog::bundled())))
}

/// The catalog in use: the bundled one, or a newer one passed to [`install`].
pub fn current() -> Arc<Catalog> {
    current_cell()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Use `catalog` from now on if it is newer than the one in use. Returns
/// whether it was installed.
pub fn install(catalog: Catalog) -> bool {
    let mut cur = current_cell().write().unwrap_or_else(|e| e.into_inner());
    if catalog.updated() > cur.updated() {
        *cur = Arc::new(catalog);
        true
    } else {
        false
    }
}

fn fixes_cell() -> &'static RwLock<Arc<BTreeMap<String, String>>> {
    static FIXES: OnceLock<RwLock<Arc<BTreeMap<String, String>>>> = OnceLock::new();
    FIXES.get_or_init(Default::default)
}

/// The vendors the user set for plug-ins (decision #139), `product ID ->
/// vendor`, as last passed to [`set_vendor_fixes`].
pub fn vendor_fixes() -> Arc<BTreeMap<String, String>> {
    fixes_cell()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}

/// Use these user-set vendors from now on (the app passes the store's after
/// opening it and after every change or import).
pub fn set_vendor_fixes(fixes: BTreeMap<String, String>) {
    *fixes_cell().write().unwrap_or_else(|e| e.into_inner()) = Arc::new(fixes);
}

/// [`Catalog::canonicalize`], then the user's vendors: what every manifest
/// goes through before it is shown or compared.
pub fn canonicalize_for_user(m: &mut Manifest) -> usize {
    let catalog = current();
    catalog.canonicalize(m) + catalog.apply_vendor_fixes(m, &vendor_fixes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn id(s: &str) -> ProductId {
        ProductId(s.to_owned())
    }

    fn resolve(s: &str) -> Option<String> {
        Catalog::bundled().resolve(&id(s)).map(|r| r.id.0)
    }

    #[test]
    fn bundled_catalog_loads() {
        let c = Catalog::bundled();
        assert!(c.file().vendors.len() > 40);
        assert!(c.file().products.len() > 50);
    }

    #[test]
    fn spellings_of_one_product_share_an_id() {
        for raw in [
            "fabfilter/pro-q-4",
            "fabfilter/fabfilter-pro-q-4",
            "fabfilter-software-instruments/pro-q-4",
            "unknown/fabfilter-pro-q-4",
            "unknown/pro-q-4",
        ] {
            assert_eq!(resolve(raw).as_deref(), Some("fabfilter/pro-q-4"), "{raw}");
        }
        for raw in [
            "valhalla-dsp/valhallavintageverb",
            "valhalla-dsp/valhalla-vintage-verb",
            "valhalla/vintageverb",
        ] {
            assert_eq!(
                resolve(raw).as_deref(),
                Some("valhalla-dsp/valhallavintageverb"),
                "{raw}"
            );
        }
        assert_eq!(
            resolve("tokyo-dawn-labs/tdr-nova").as_deref(),
            Some("tokyo-dawn-records/tdr-nova")
        );
        assert_eq!(
            resolve("brainworx/bx-digital-v3").as_deref(),
            Some("plugin-alliance/bx-digital-v3")
        );
    }

    #[test]
    fn unknown_products_keep_their_name_under_the_vendor() {
        assert_eq!(
            resolve("fabfilter/fabfilter-future-thing").as_deref(),
            Some("fabfilter/future-thing")
        );
        // Glued prefixes help matching but never rewrite the name.
        assert_eq!(
            resolve("valhalla-dsp/valhallanewthing").as_deref(),
            Some("valhalla-dsp/valhallanewthing")
        );
        // Short aliases only strip whole words.
        assert_eq!(
            resolve("native-instruments/nice-drums").as_deref(),
            Some("native-instruments/nice-drums")
        );
    }

    #[test]
    fn unknown_vendors_are_left_alone() {
        assert_eq!(resolve("acme-audio/acme-verb"), None);
        assert_eq!(resolve("unknown/acme-verb"), None);
        assert_eq!(resolve("not-an-id"), None);
    }

    #[test]
    fn newer_catalogs_replace_older_ones_only() {
        let mut file = Catalog::bundled().file().clone();
        file.updated = "2000-01-01".into();
        assert!(!install(Catalog::new(file).unwrap()));
        let mut file = Catalog::bundled().file().clone();
        file.updated = "9999-01-01".into();
        assert!(install(Catalog::new(file).unwrap()));
        assert_eq!(current().updated(), "9999-01-01");
    }

    #[test]
    fn newer_format_is_refused() {
        let err = Catalog::from_json(r#"{"catalog_version": 99, "updated": "x"}"#).unwrap_err();
        assert!(matches!(err, CatalogError::UnsupportedVersion(99)));
    }

    #[test]
    fn display_prefix() {
        let v = vec!["FabFilter".to_owned()];
        assert_eq!(
            strip_display_prefix("FabFilter Future Thing", &v),
            "Future Thing"
        );
        assert_eq!(strip_display_prefix("FabFilterThing", &v), "FabFilterThing");
        assert_eq!(strip_display_prefix("FabFilter", &v), "FabFilter");
    }

    #[test]
    fn canonicalize_merges_spellings_and_fixes_requires() {
        use patchpilot_core::{
            Arch, Item, ItemKind, MachineInfo, Os, PathMap, PluginFormat, PortablePath, Product,
        };
        let mut m = Manifest::new(
            MachineInfo {
                id: "m".into(),
                name: "m".into(),
                os: Os::Macos,
                arch: Arch::Aarch64,
                os_version: None,
                path_map: PathMap::new(Os::Macos),
                disks: Vec::new(),
            },
            0,
        );
        for (pid, vendor, name, format) in [
            (
                "fabfilter/fabfilter-pro-q-4",
                "FabFilter",
                "FabFilter Pro-Q 4",
                PluginFormat::Vst3,
            ),
            (
                "fabfilter-software-instruments/pro-q-4",
                "FabFilter Software Instruments",
                "Pro-Q 4",
                PluginFormat::Au,
            ),
            (
                "fabfilter/fabfilter-new-thing",
                "FabFilter",
                "FabFilter New Thing",
                PluginFormat::Vst3,
            ),
        ] {
            m.products.push(Product {
                canonical_id: pid.into(),
                vendor: vendor.into(),
                name: name.into(),
            });
            let mut item = Item::plugin(format, Os::Macos, PortablePath::logical("X", pid));
            item.product_id = Some(pid.into());
            m.items.push(item);
        }
        let mut template = Item::plugin(
            PluginFormat::Vst3,
            Os::Macos,
            PortablePath::logical("T", "t"),
        );
        template.kind = ItemKind::DawAsset;
        template.format = None;
        template.requires = vec![id("fabfilter/fabfilter-pro-q-4"), id("fabfilter/pro-q-4")];
        m.items.push(template);

        assert_eq!(Catalog::bundled().canonicalize(&mut m), 3);
        let names: Vec<(&str, &str, &str)> = m
            .products
            .iter()
            .map(|p| {
                (
                    p.canonical_id.0.as_str(),
                    p.vendor.as_str(),
                    p.name.as_str(),
                )
            })
            .collect();
        assert_eq!(
            names,
            [
                ("fabfilter/pro-q-4", "FabFilter", "Pro-Q 4"),
                ("fabfilter/new-thing", "FabFilter", "New Thing"),
            ]
        );
        assert_eq!(m.items[3].requires, [id("fabfilter/pro-q-4")]);
    }

    #[test]
    fn a_vendor_folder_names_the_vendor() {
        use patchpilot_core::{Arch, Item, MachineInfo, Os, PathMap, PluginFormat, Product};
        let mut m = Manifest::new(
            MachineInfo {
                id: "m".into(),
                name: "m".into(),
                os: Os::Windows,
                arch: Arch::X86_64,
                os_version: None,
                path_map: PathMap::new(Os::Windows),
                disks: Vec::new(),
            },
            0,
        );
        for (pid, rel) in [
            (
                "unknown/mcompressor",
                "MeldaProduction/Dynamics/MCompressor.vst3",
            ),
            ("unknown/loose-thing", "Loose Thing.vst3"),
            ("unknown/other-thing", "Some Folder/Other Thing.vst3"),
            // A Mac's Kilohearts VST3s keep the "kHs" prefix the PC's VST2s drop.
            ("unknown/khs-3-band-eq", "Kilohearts/kHs 3-Band EQ.vst3"),
            // ...and a Mac's "kHs Stereo" is the PC's "Stereo".
            ("unknown/khs-stereo", "Kilohearts/kHs Stereo.vst3"),
        ] {
            m.products.push(Product {
                canonical_id: pid.into(),
                vendor: String::new(),
                name: pid.trim_start_matches("unknown/").into(),
            });
            let mut item = Item::plugin(
                PluginFormat::Vst3,
                Os::Windows,
                PortablePath::logical("VST3_SYSTEM", rel),
            );
            item.product_id = Some(pid.into());
            m.items.push(item);
        }
        Catalog::bundled().canonicalize(&mut m);
        let ids: Vec<(&str, &str)> = m
            .products
            .iter()
            .map(|p| (p.canonical_id.0.as_str(), p.vendor.as_str()))
            .collect();
        assert_eq!(
            ids,
            [
                ("meldaproduction/mcompressor", "MeldaProduction"),
                ("unknown/loose-thing", ""),
                ("unknown/other-thing", ""),
                ("kilohearts/3-band-eq", "Kilohearts"),
                ("kilohearts/stereo", "Kilohearts"),
            ]
        );
    }

    #[test]
    fn vendors_by_any_name() {
        let c = Catalog::bundled();
        assert_eq!(
            c.vendor_named("FabFilter Software Instruments")
                .map(|v| v.id.as_str()),
            Some("fabfilter")
        );
        assert_eq!(
            c.vendor_named("Waves Audio Ltd.").map(|v| v.id.as_str()),
            Some("waves")
        );
        assert_eq!(
            c.vendor_named("XFER  / steve@xferrecords.com")
                .map(|v| v.id.as_str()),
            Some("xfer-records")
        );
        assert!(c.vendor_named("Nobody Audio").is_none());
        assert!(c.vendor_named("").is_none());
    }

    /// A manifest of plug-ins: (product ID, vendor, name, format).
    fn plugins(list: &[(&str, &str, &str, patchpilot_core::PluginFormat)]) -> Manifest {
        use patchpilot_core::{Arch, Item, MachineInfo, Os, PathMap, Product};
        let mut m = Manifest::new(
            MachineInfo {
                id: "m".into(),
                name: "m".into(),
                os: Os::Windows,
                arch: Arch::X86_64,
                os_version: None,
                path_map: PathMap::new(Os::Windows),
                disks: Vec::new(),
            },
            0,
        );
        for (pid, vendor, name, format) in list {
            if m.product(&id(pid)).is_none() {
                m.products.push(Product {
                    canonical_id: id(pid),
                    vendor: vendor.to_string(),
                    name: name.to_string(),
                });
            }
            let mut item = Item::plugin(*format, Os::Windows, PortablePath::logical("X", *name));
            item.product_id = Some(id(pid));
            m.items.push(item);
        }
        m
    }

    fn listed(m: &Manifest) -> Vec<(&str, &str)> {
        let mut out: Vec<(&str, &str)> = m
            .products
            .iter()
            .map(|p| (p.canonical_id.0.as_str(), p.vendor.as_str()))
            .collect();
        out.sort();
        out
    }

    #[test]
    fn a_long_vendor_name_glued_on_names_the_vendor() {
        // Joshua's PC: old ValhallaDelay and ValhallaShimmer files without a company.
        assert_eq!(
            resolve("unknown/valhalladelay").as_deref(),
            Some("valhalla-dsp/valhalladelay")
        );
        assert_eq!(
            resolve("unknown/valhallashimmer").as_deref(),
            Some("valhalla-dsp/valhallashimmer")
        );
        assert_eq!(
            resolve("unknown/valhallanewthing").as_deref(),
            Some("valhalla-dsp/valhallanewthing")
        );
        // Short vendor names never claim a glued name ("Output" + "Meter").
        assert_eq!(resolve("unknown/outputmeter"), None);
    }

    #[test]
    fn plug_ins_without_a_vendor_the_catalog_knows() {
        for (unknown, placed) in [
            ("unknown/t-racks-5", "ik-multimedia/t-racks-5"),
            ("unknown/dynone3", "leapwing-audio/dynone3"),
            ("unknown/morph", "zynaptiq/morph"),
            ("unknown/morph-sc", "zynaptiq/morph-sc"),
            ("unknown/vision-4x", "excite-audio/vision-4x"),
        ] {
            assert_eq!(resolve(unknown).as_deref(), Some(placed), "{unknown}");
        }
    }

    #[test]
    fn an_unknown_format_joins_the_one_that_names_its_vendor() {
        use patchpilot_core::PluginFormat::{Aax, Vst3};
        let mut m = plugins(&[
            ("acme-audio/acme-gate", "Acme Audio", "Acme Gate", Vst3),
            ("unknown/acme-gate", "", "Acme Gate", Aax),
            // Two vendors with that name: no guessing.
            ("one-co/twin", "One Co", "Twin", Vst3),
            ("two-co/twin", "Two Co", "Twin", Vst3),
            ("unknown/twin", "", "Twin", Aax),
        ]);
        Catalog::bundled().canonicalize(&mut m);
        assert_eq!(
            listed(&m),
            [
                ("acme-audio/acme-gate", "Acme Audio"),
                ("one-co/twin", "One Co"),
                ("two-co/twin", "Two Co"),
                ("unknown/twin", ""),
            ]
        );
        assert!(m.items[1].product_id == Some(id("acme-audio/acme-gate")));
    }

    #[test]
    fn user_set_vendors() {
        use patchpilot_core::PluginFormat::{Vst2, Vst3};
        let c = Catalog::bundled();
        let mut m = plugins(&[
            ("unknown/rev2mmeditor", "", "REV2MMEditor", Vst2),
            ("unknown/acme-thing", "", "Acme Thing", Vst3),
            (
                "pace-anti-piracy/wrapped",
                "PACE Anti-Piracy",
                "Wrapped",
                Vst3,
            ),
            ("other/kept", "Other", "Kept", Vst3),
        ]);
        m.items[3].requires = vec![id("unknown/rev2mmeditor")];
        let fixes = BTreeMap::from([
            ("unknown/rev2mmeditor".to_owned(), "Sequential".to_owned()),
            // A vendor the catalog knows, by any of its names.
            ("unknown/acme-thing".to_owned(), "valhalla".to_owned()),
            (
                "pace-anti-piracy/wrapped".to_owned(),
                "  Zynaptiq ".to_owned(),
            ),
            ("not/here".to_owned(), "Nobody".to_owned()),
        ]);
        assert_eq!(c.apply_vendor_fixes(&mut m, &fixes), 3);
        assert_eq!(
            listed(&m),
            [
                ("other/kept", "Other"),
                ("sequential/rev2mmeditor", "Sequential"),
                ("valhalla-dsp/acme-thing", "Valhalla DSP"),
                ("zynaptiq/wrapped", "Zynaptiq"),
            ]
        );
        assert_eq!(m.items[3].requires, [id("sequential/rev2mmeditor")]);
        assert_eq!(
            c.fixed_ids(&fixes).into_iter().collect::<Vec<_>>(),
            [
                "nobody/here",
                "sequential/rev2mmeditor",
                "valhalla-dsp/acme-thing",
                "zynaptiq/wrapped"
            ]
        );
        // A fix that lands on a plug-in already listed merges with it.
        let mut m = plugins(&[
            (
                "valhalla-dsp/valhalladelay",
                "Valhalla DSP",
                "ValhallaDelay",
                Vst3,
            ),
            ("unknown/valhalla-delay-old", "", "ValhallaDelay", Vst2),
        ]);
        let fixes = BTreeMap::from([(
            "unknown/valhalla-delay-old".to_owned(),
            "Valhalla DSP".to_owned(),
        )]);
        c.apply_vendor_fixes(&mut m, &fixes);
        assert_eq!(m.products.len(), 2, "different names stay apart");
        assert_eq!(c.apply_vendor_fixes(&mut m, &BTreeMap::new()), 0);
    }
}
