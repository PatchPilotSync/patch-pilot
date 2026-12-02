//! Vendors the user set for plug-ins (decision #141): "Set vendor" on a
//! plug-in in All plug-ins. Kept in the store, travel in sync bundles like
//! ignores, and apply to every manifest through
//! [`patchpilot_catalog::canonicalize_for_user`].

use patchpilot_catalog::{Catalog, set_vendor_fixes};
use patchpilot_core::{ProductId, VendorFix};
use patchpilot_store::Store;

/// Use the store's vendors from now on. Call after opening the store and
/// after anything that may change them (a fix here, an import).
pub fn load(store: &Store) -> Result<(), String> {
    set_vendor_fixes(store.vendor_map().map_err(|e| e.to_string())?);
    Ok(())
}

/// Set the vendor of the plug-in listed as `listed` (named `label`), or
/// with an empty `vendor` put back the one Patch Pilot detected. A plug-in
/// whose vendor was already set is listed under its new ID; the fix made then
/// is the one changed, so a plug-in never needs two. Returns whether
/// anything changed.
pub fn set_vendor(
    store: &mut Store,
    listed: &str,
    label: &str,
    vendor: &str,
    now: i64,
) -> Result<bool, String> {
    let catalog = patchpilot_catalog::current();
    let key = fix_key(
        &catalog,
        &store.vendor_map().map_err(|e| e.to_string())?,
        listed,
    );
    let changed = store
        .set_vendor_fix(&VendorFix {
            product_id: key,
            vendor: vendor.trim().to_owned(),
            label: label.to_owned(),
            at: now,
        })
        .map_err(|e| e.to_string())?;
    load(store)?;
    Ok(changed)
}

/// The fix's key for a plug-in listed as `listed`: the ID of the fix that put
/// it there, or the listed ID itself.
fn fix_key(
    catalog: &Catalog,
    fixes: &std::collections::BTreeMap<String, String>,
    listed: &str,
) -> String {
    fixes
        .iter()
        .find(|(id, v)| {
            catalog
                .vendor_fixed(&ProductId((*id).clone()), v)
                .is_some_and(|(new, _)| new.0 == listed)
        })
        .map_or_else(|| listed.to_owned(), |(id, _)| id.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn a_fixed_plug_in_is_fixed_again_under_its_first_id() {
        let catalog = Catalog::bundled();
        let fixes = BTreeMap::from([("unknown/rev2mmeditor".to_owned(), "Sequential".to_owned())]);
        assert_eq!(
            fix_key(&catalog, &fixes, "sequential/rev2mmeditor"),
            "unknown/rev2mmeditor"
        );
        assert_eq!(fix_key(&catalog, &fixes, "unknown/other"), "unknown/other");
    }

    #[test]
    fn fixes_travel_and_the_later_one_wins() {
        let mut pc = Store::open_in_memory().unwrap();
        let mut mac = Store::open_in_memory().unwrap();
        let fix = |vendor: &str, at| VendorFix {
            product_id: "unknown/morph".into(),
            vendor: vendor.into(),
            label: "MORPH".into(),
            at,
        };
        assert!(pc.set_vendor_fix(&fix("Zynaptiq", 10)).unwrap());
        assert!(
            !pc.set_vendor_fix(&fix("Zynaptiq", 11)).unwrap(),
            "same vendor"
        );
        let report = mac
            .import_bundle(&pc.export_bundle(&[], None, 12).unwrap(), None, 12)
            .unwrap();
        assert_eq!(report.vendors_changed, 1);
        assert_eq!(mac.vendor_map().unwrap()["unknown/morph"], "Zynaptiq");

        // Put back on the Mac; an older change from the PC doesn't undo that.
        assert!(mac.set_vendor_fix(&fix("", 20)).unwrap());
        assert!(!mac.set_vendor_fix(&fix("Other", 15)).unwrap());
        assert!(mac.vendor_map().unwrap().is_empty());
        let report = pc
            .import_bundle(&mac.export_bundle(&[], None, 21).unwrap(), None, 21)
            .unwrap();
        assert_eq!(report.vendors_changed, 1);
        assert!(pc.vendor_map().unwrap().is_empty());
    }
}
