//! Windows PE version resources, read from the file bytes.
//!
//! The file is memory-mapped read-only as data (never as an executable image)
//! and only the header and resource directory are parsed. No code runs.

use std::collections::HashMap;
use std::path::Path;

use patchpilot_core::Arch;
use pelite::{FileMap, PeFile};

use crate::ReadError;

/// The `VS_VERSIONINFO` fields we use, plus the machine type.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PeVersion {
    pub product_name: Option<String>,
    pub company_name: Option<String>,
    pub file_description: Option<String>,
    /// `LegalCopyright`, which names the maker when `CompanyName` is missing.
    pub legal_copyright: Option<String>,
    /// `FileVersion` string as the vendor wrote it.
    pub file_version: Option<String>,
    /// `ProductVersion` string as the vendor wrote it.
    pub product_version: Option<String>,
    /// Numeric `VS_FIXEDFILEINFO` product version, `major.minor.patch.build`.
    pub fixed_product_version: Option<String>,
    pub arch: Option<Arch>,
}

impl PeVersion {
    /// The best version string: the vendor's product version, then file
    /// version, then the numeric fixed version.
    pub fn version(&self) -> Option<&str> {
        self.product_version
            .as_deref()
            .or(self.file_version.as_deref())
            .or(self.fixed_product_version.as_deref())
    }
}

pub fn read_pe_version(path: &Path) -> Result<PeVersion, ReadError> {
    let map = FileMap::open(path).map_err(|source| ReadError::Io {
        path: path.to_owned(),
        source,
    })?;
    parse_pe_version(map.as_ref(), path)
}

pub(crate) fn parse_pe_version(bytes: &[u8], path: &Path) -> Result<PeVersion, ReadError> {
    let pe_err = |e: pelite::Error| ReadError::Pe {
        path: path.to_owned(),
        message: e.to_string(),
    };
    let file = PeFile::from_bytes(bytes).map_err(pe_err)?;
    let arch = match file.file_header().Machine {
        0x8664 => Some(Arch::X86_64),
        0xAA64 => Some(Arch::Aarch64),
        _ => None,
    };
    let no_info = || ReadError::NoVersionInfo {
        path: path.to_owned(),
    };
    let info = file
        .resources()
        .map_err(|_| no_info())?
        .version_info()
        .map_err(|_| no_info())?;

    let mut out = PeVersion {
        arch,
        fixed_product_version: info.fixed().map(|f| {
            let v = f.dwProductVersion;
            format!("{}.{}.{}.{}", v.Major, v.Minor, v.Patch, v.Build)
        }),
        ..PeVersion::default()
    };
    // The string table for the declared language: US English first, then
    // whatever the file declares first. Some files declare a translation
    // their string table doesn't use (UTF-8 declared, a 1252 table written:
    // Soundtower's editors), so fall back to the tables that are there.
    let langs = info.translation();
    let declared = langs
        .iter()
        .find(|l| l.lang_id == 0x0409)
        .or(langs.first())
        .copied();
    let mut strings: HashMap<String, String> = HashMap::new();
    if let Some(lang) = declared {
        info.strings(lang, |k, v| {
            strings.insert(k.to_owned(), v.to_owned());
        });
    }
    if strings.is_empty() {
        let mut tables: Vec<_> = info.file_info().strings.into_iter().collect();
        // US English first, then the lowest language id, so the pick is stable.
        tables.sort_by_key(|(l, _)| (l.lang_id != 0x0409, l.lang_id, l.charset_id));
        if let Some((_, table)) = tables.into_iter().next() {
            strings = table;
        }
    }
    let get = |key: &str| {
        strings
            .get(key)
            .map(|s| {
                s.trim_matches(|c: char| c.is_whitespace() || c == '\0')
                    .to_owned()
            })
            .filter(|s| !s.is_empty())
    };
    out.product_name = get("ProductName");
    out.company_name = get("CompanyName");
    out.file_description = get("FileDescription");
    out.legal_copyright = get("LegalCopyright");
    out.file_version = get("FileVersion");
    out.product_version = get("ProductVersion");
    Ok(out)
}

impl PeVersion {
    /// A copy-protection wrapper's own resource ("PACE Wrape Proxy" by PACE
    /// Anti-Piracy): it says nothing about the plug-in inside.
    pub fn is_wrapper(&self) -> bool {
        self.company_name
            .as_deref()
            .is_some_and(|c| c.to_ascii_lowercase().starts_with("pace anti-piracy"))
    }

    /// Who made the file: `CompanyName`, or the holder named in
    /// `LegalCopyright` when there is none ("IK Multimedia 2008-2023").
    pub fn vendor(&self) -> Option<String> {
        if self.is_wrapper() {
            return None;
        }
        self.company_name
            .clone()
            .or_else(|| self.legal_copyright.as_deref().and_then(copyright_holder))
    }
}

/// The company in a copyright line: "Copyright (c) 2023 Acme Audio, Inc.
/// All rights reserved." -> "Acme Audio". `None` when no short name is left.
pub(crate) fn copyright_holder(line: &str) -> Option<String> {
    const NOISE: &[&str] = &["copyright", "all", "rights", "reserved", "by"];
    let line = line
        .replace("(c)", " ")
        .replace("(C)", " ")
        .replace('©', " ");
    line.split([',', ';', '.'])
        .map(|part| {
            part.split_whitespace()
                .filter(|w| {
                    let lower = w.to_lowercase();
                    let bare = lower.trim_matches(|c: char| !c.is_alphanumeric());
                    !NOISE.contains(&bare)
                        && !bare.is_empty()
                        && !bare.chars().all(|c| c.is_ascii_digit() || c == '-')
                })
                .collect::<Vec<_>>()
                .join(" ")
        })
        .find(|s| s.chars().any(char::is_alphabetic))
        .filter(|s| s.len() <= 40 && s.split(' ').count() <= 5 && !s.contains("://"))
}

#[cfg(test)]
mod tests {
    use super::copyright_holder;

    #[test]
    fn copyright_holders() {
        let cases = [
            ("IK Multimedia 2008-2023", Some("IK Multimedia")),
            (
                "Copyright (c) 2023 Acme Audio, Inc. All rights reserved.",
                Some("Acme Audio"),
            ),
            ("© 2019 Valhalla DSP, LLC", Some("Valhalla DSP")),
            ("(C)2021 Acme", Some("Acme")),
            ("Copyright 2020", None),
            ("All rights reserved", None),
            (
                "This software is licensed to you under the terms of a very long agreement",
                None,
            ),
        ];
        for (line, want) in cases {
            assert_eq!(copyright_holder(line).as_deref(), want, "{line}");
        }
    }
}
