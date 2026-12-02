//! Where a Windows plug-in's vendor comes from when `CompanyName` isn't
//! simply there (fixtures/scanner/pe-vendor).

use std::path::PathBuf;

use patchpilot_core::Confidence;
use patchpilot_scanner::{read_pe_version, read_vst2, read_vst3};

fn fixture(rel: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/scanner/pe-vendor")
        .join(rel)
}

#[test]
fn strings_under_another_charset_than_declared_are_read() {
    let m = read_vst2(&fixture("Acme Editor.dll"));
    assert_eq!(m.vendor.as_deref(), Some("Acme Tower"));
    assert_eq!(m.version.as_deref(), Some("1.5.3"));
    assert_eq!(m.name, "Acme Editor");
}

#[test]
fn vendor_from_the_copyright_when_there_is_no_company() {
    let pe = read_pe_version(&fixture("Acme Suite.dll")).unwrap();
    assert_eq!(pe.company_name, None);
    assert_eq!(
        pe.legal_copyright.as_deref(),
        Some("Acme Multimedia 2008-2023")
    );
    let m = read_vst2(&fixture("Acme Suite.dll"));
    assert_eq!(m.vendor.as_deref(), Some("Acme Multimedia"));
    assert_eq!(m.name, "Acme Suite 5");
}

#[test]
fn a_copy_protection_wrapper_is_not_the_plug_in() {
    let i = read_vst3(&fixture("Acme Wrapped.vst3"));
    assert_eq!(i.vendor, None);
    assert_eq!(i.name, "Acme Wrapped");
    assert_eq!(i.version, None);
    assert_eq!(i.confidence, Confidence::Low);
}
