//! The rig key: one 32-byte secret shared by every linked machine. Everything
//! else is derived from it with BLAKE3, each use under its own context.

use std::fmt;
use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;

use patchpilot_core::{Bundle, ContentHash};
use rand_core::{OsRng, RngCore};

use crate::{Error, Result, envelope};

const ID_CONTEXT: &str = "Patch Pilot 2026-10-24 rig id v1";
const TOKEN_CONTEXT: &str = "Patch Pilot 2026-10-24 relay token v1";
const ENCRYPT_CONTEXT: &str = "Patch Pilot 2026-10-24 rig encryption v1";
const FILE_CONTEXT: &str = "Patch Pilot 2026-10-24 file name v1";
const LAN_CONTEXT: &str = "Patch Pilot 2026-10-27 home network v1";
const BACKUP_CONTEXT: &str = "Patch Pilot 2026-10-31 backup signature v1";
const STORED_PREFIX: &str = "pprig1:";
const BACKUP_SIG_PREFIX: &str = "ppsig1:";
const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];
/// Unpacked size cap, so a corrupt object can't fill memory.
const MAX_BUNDLE_JSON: u64 = 256 * 1024 * 1024;
/// The largest object the relay stores (`MAX_OBJECT_BYTES` in
/// `relay/src/index.ts`: a Durable Object row tops out at 2 MB). Bigger puts
/// get 413.
pub const MAX_OBJECT_BYTES: usize = 2_000_000;
/// Size of one part of a bundle too big to store whole.
const PART_BYTES: usize = 1_500_000;
/// Where a machine's object lists its parts, next to an empty bundle's fields.
const PARTS_FIELD: &str = "parts";

/// A bundle sealed for the relay ([`RigKey::seal_bundle_for_relay`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedBundle {
    /// What goes under the machine's object name. Put it after the parts.
    pub object: Vec<u8>,
    /// Name and bytes of each part, in order; empty when the bundle fits
    /// whole. Named by their (encrypted) content, so a new upload never
    /// overwrites a part another machine is still fetching.
    pub parts: Vec<(String, Vec<u8>)>,
}

impl SealedBundle {
    fn whole(object: Vec<u8>) -> Self {
        Self {
            object,
            parts: Vec::new(),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct RigKey([u8; 32]);

impl RigKey {
    /// A new rig, made by the first machine that turns sync on.
    pub fn generate() -> Self {
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        Self(key)
    }

    pub(crate) fn from_bytes(key: [u8; 32]) -> Self {
        Self(key)
    }

    pub(crate) fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// What the relay files this rig's objects under. Derived one way from the
    /// key, so it reveals nothing about it.
    pub fn rig_id(&self) -> String {
        hex(&blake3::derive_key(ID_CONTEXT, &self.0)[..16])
    }

    /// Sent to the relay to prove this machine belongs to the rig. The relay
    /// keeps only a hash of it; it can't decrypt anything with it.
    pub fn relay_token(&self) -> String {
        hex(&blake3::derive_key(TOKEN_CONTEXT, &self.0))
    }

    /// The text form kept in the app-data directory.
    pub fn to_stored(&self) -> String {
        format!("{STORED_PREFIX}{}", hex(&self.0))
    }

    pub fn from_stored(s: &str) -> Result<Self> {
        let h = s.trim().strip_prefix(STORED_PREFIX).ok_or(Error::BadKey)?;
        if h.len() != 64 || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::BadKey);
        }
        let mut key = [0u8; 32];
        for (i, b) in key.iter_mut().enumerate() {
            *b = u8::from_str_radix(&h[2 * i..2 * i + 2], 16).map_err(|_| Error::BadKey)?;
        }
        Ok(Self(key))
    }

    /// Encrypt a bundle for storing under `object` on the relay. The JSON is
    /// gzipped first: a rig with thousands of ReaPack scripts is several MB of
    /// JSON, over the relay's 2 MB object limit, and compresses about 10x.
    pub fn seal_bundle(&self, object: &str, bundle: &Bundle) -> Result<Vec<u8>> {
        let json = serde_json::to_vec(bundle).expect("bundle serializes");
        self.seal_json(object, &json)
    }

    fn seal_json(&self, object: &str, json: &[u8]) -> Result<Vec<u8>> {
        check_object(object)?;
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(json).expect("writing to memory cannot fail");
        let packed = gz.finish().expect("writing to memory cannot fail");
        Ok(envelope::seal(
            &self.encryption_key(),
            &self.aad(object),
            &packed,
        ))
    }

    /// [`Self::seal_bundle`] for the relay, whatever the bundle's size
    /// (decision #150). The relay stores at most [`MAX_OBJECT_BYTES`] per
    /// object, and a big rig passes that: each Primary Rig version is a whole
    /// manifest next to the machine's own scan.
    ///
    /// 1. Sealed whole when it fits, leaving out the oldest Primary Rig
    ///    versions first (the latest always stays: a machine further behind
    ///    catches up from it, decision #146).
    /// 2. Otherwise the sealed bundle, with only the latest version, is cut
    ///    into parts stored under `part/<object's last segment>/<hash>`, and
    ///    `object` holds a small bundle that lists them
    ///    ([`Self::bundle_parts`], [`Self::open_bundle`] on the parts joined).
    ///    A build from before parts reads that small bundle as one with
    ///    nothing in it, so it stays online and just sees no news.
    pub fn seal_bundle_for_relay(&self, object: &str, bundle: &Bundle) -> Result<SealedBundle> {
        let mut sealed = self.seal_bundle(object, bundle)?;
        if sealed.len() <= MAX_OBJECT_BYTES {
            return Ok(SealedBundle::whole(sealed));
        }
        let mut trimmed = bundle.clone();
        while sealed.len() > MAX_OBJECT_BYTES && trimmed.golden.len() > 1 {
            trimmed.golden.remove(0);
            sealed = self.seal_bundle(object, &trimmed)?;
        }
        if sealed.len() <= MAX_OBJECT_BYTES {
            return Ok(SealedBundle::whole(sealed));
        }
        let prefix = part_prefix(object)?;
        let parts: Vec<(String, Vec<u8>)> = sealed
            .chunks(PART_BYTES)
            .map(|chunk| {
                let name = format!("{prefix}{}", hex(&blake3::hash(chunk).as_bytes()[..20]));
                (name, chunk.to_vec())
            })
            .collect();
        let stub = Bundle::new(bundle.exported_at, bundle.exported_from.clone());
        let mut index = serde_json::to_value(&stub).expect("bundle serializes");
        let names: Vec<&str> = parts.iter().map(|(name, _)| name.as_str()).collect();
        index[PARTS_FIELD] = serde_json::json!(names);
        let index = serde_json::to_vec(&index).expect("json serializes");
        Ok(SealedBundle {
            object: self.seal_json(object, &index)?,
            parts,
        })
    }

    /// The parts a machine's object lists, in order, when its bundle was too
    /// big to store whole; `None` for a whole bundle. Fetch them, join them
    /// and give that to [`Self::open_bundle`] under the same `object`. Only
    /// names under the object's own `part/` prefix are accepted.
    pub fn bundle_parts(&self, object: &str, sealed: &[u8]) -> Result<Option<Vec<String>>> {
        let json = self.open_json(object, sealed)?;
        #[derive(serde::Deserialize)]
        struct Index {
            #[serde(default)]
            parts: Vec<String>,
        }
        let Index { parts } = serde_json::from_slice(&json).map_err(|_| Error::Decrypt)?;
        if parts.is_empty() {
            return Ok(None);
        }
        let prefix = part_prefix(object)?;
        for name in &parts {
            check_object(name)?;
            if !name.starts_with(&prefix) {
                return Err(Error::BadObject(name.clone()));
            }
        }
        Ok(Some(parts))
    }

    /// Decrypt and parse what the relay holds under `object`. Refuses data
    /// from another rig, data moved from another name, and newer formats.
    pub fn open_bundle(&self, object: &str, sealed: &[u8]) -> Result<Bundle> {
        let json = self.open_json(object, sealed)?;
        let json = std::str::from_utf8(&json).map_err(|_| Error::Decrypt)?;
        Ok(Bundle::from_json(json)?)
    }

    fn open_json(&self, object: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        check_object(object)?;
        let plain = envelope::open(&self.encryption_key(), &self.aad(object), sealed)?;
        // Builds before 0.3.1 sealed plain JSON.
        if plain.starts_with(&GZIP_MAGIC) {
            let mut json = Vec::new();
            GzDecoder::new(&plain[..])
                .take(MAX_BUNDLE_JSON)
                .read_to_end(&mut json)
                .map_err(|_| Error::Decrypt)?;
            Ok(json)
        } else {
            Ok(plain)
        }
    }

    /// The relay object holding one user-owned file (a template, an FX
    /// chain), by its content hash: `file/<keyed hash>`. Keyed with the rig,
    /// so the relay can't match the name against files it knows.
    pub fn file_object(&self, hash: &ContentHash) -> String {
        let key = blake3::derive_key(FILE_CONTEXT, &self.0);
        let name = blake3::keyed_hash(&key, hash.as_str().as_bytes());
        format!("file/{}", hex(&name.as_bytes()[..20]))
    }

    /// Encrypt a file's bytes for storing under [`Self::file_object`].
    pub fn seal_file(&self, hash: &ContentHash, bytes: &[u8]) -> Vec<u8> {
        let object = self.file_object(hash);
        envelope::seal(&self.encryption_key(), &self.aad(&object), bytes)
    }

    /// Decrypt a file and check it is the one `hash` names.
    pub fn open_file(&self, hash: &ContentHash, sealed: &[u8]) -> Result<Vec<u8>> {
        let object = self.file_object(hash);
        let bytes = envelope::open(&self.encryption_key(), &self.aad(&object), sealed)?;
        if content_hash(&bytes) != *hash {
            return Err(Error::Decrypt);
        }
        Ok(bytes)
    }

    /// Encrypt a small object for storing under `object` on the relay, such
    /// as a machine's home-network report ([`net_object`]). Bound to its
    /// name, so it opens under no other.
    pub fn seal_object(&self, object: &str, bytes: &[u8]) -> Result<Vec<u8>> {
        check_object(object)?;
        Ok(envelope::seal(
            &self.encryption_key(),
            &self.aad(object),
            bytes,
        ))
    }

    /// Decrypt what [`Self::seal_object`] sealed under `object`.
    pub fn open_object(&self, object: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        check_object(object)?;
        envelope::open(&self.encryption_key(), &self.aad(object), sealed)
    }

    /// Encrypt a message between linked machines on the home network
    /// (decision #94). `label` says what it is (a beacon, a request, the
    /// answer to one request), so a message replayed as something else fails
    /// to open. Its own key, so nothing sent here opens as a relay object.
    pub fn seal_lan(&self, label: &str, bytes: &[u8]) -> Vec<u8> {
        envelope::seal(&self.lan_key(), &self.aad(label), bytes)
    }

    /// Decrypt a home-network message; another rig's, or one sealed under
    /// another label, fails.
    pub fn open_lan(&self, label: &str, sealed: &[u8]) -> Result<Vec<u8>> {
        envelope::open(&self.lan_key(), &self.aad(label), sealed)
    }

    /// Sign a backup's index (decision #118): the exact bytes of its
    /// `Backups/<stamp>.json`, which lists every file with its hash. Only
    /// machines holding the rig key can make it, so a backup dropped into a
    /// shared cloud folder or the GitHub repo by anyone else doesn't check.
    pub fn sign_backup(&self, index: &[u8]) -> String {
        format!("{BACKUP_SIG_PREFIX}{}", self.backup_mac(index).to_hex())
    }

    /// True when `signature` is [`Self::sign_backup`] of `index` for this rig.
    /// Compared in constant time.
    pub fn check_backup(&self, index: &[u8], signature: &str) -> bool {
        let Some(h) = signature.trim().strip_prefix(BACKUP_SIG_PREFIX) else {
            return false;
        };
        blake3::Hash::from_hex(h).is_ok_and(|theirs| theirs == self.backup_mac(index))
    }

    fn backup_mac(&self, index: &[u8]) -> blake3::Hash {
        blake3::keyed_hash(&blake3::derive_key(BACKUP_CONTEXT, &self.0), index)
    }

    fn lan_key(&self) -> [u8; 32] {
        blake3::derive_key(LAN_CONTEXT, &self.0)
    }

    fn encryption_key(&self) -> [u8; 32] {
        blake3::derive_key(ENCRYPT_CONTEXT, &self.0)
    }

    fn aad(&self, object: &str) -> Vec<u8> {
        format!("{}/{object}", self.rig_id()).into_bytes()
    }
}

/// Never print the key.
impl fmt::Debug for RigKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RigKey({})", self.rig_id())
    }
}

/// The relay object holding a machine's latest scan, Primary Rig versions and
/// profiles: `machine/<machine id>`.
pub fn machine_object(machine_id: &str) -> Result<String> {
    let name = format!("machine/{machine_id}");
    check_object(&name)?;
    Ok(name)
}

/// The relay object holding what a machine says about its home network
/// (decision #124): `net/<machine id>`.
pub fn net_object(machine_id: &str) -> Result<String> {
    let name = format!("net/{machine_id}");
    check_object(&name)?;
    Ok(name)
}

/// Lowercase letters, digits, `-` and `/`-separated segments only, so object
/// names are safe as relay keys and URL paths on every platform.
/// `part/<machine id>/`: where the parts of that machine's bundle live.
pub fn part_prefix(object: &str) -> Result<String> {
    check_object(object)?;
    let last = object.rsplit('/').next().unwrap_or(object);
    Ok(format!("part/{last}/"))
}

fn check_object(name: &str) -> Result<()> {
    let ok = !name.is_empty()
        && name.len() <= 128
        && name.split('/').all(|seg| {
            !seg.is_empty()
                && seg
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        });
    if ok {
        Ok(())
    } else {
        Err(Error::BadObject(name.to_owned()))
    }
}

/// The hash a manifest records for a user-owned file's bytes.
pub fn content_hash(bytes: &[u8]) -> ContentHash {
    ContentHash::try_from(format!("blake3:{}", blake3::hash(bytes).to_hex()))
        .expect("a BLAKE3 hex digest is a valid content hash")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use patchpilot_core::{BundleMachine, Manifest};

    fn bundle() -> Bundle {
        let json = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fixtures/parity/score/laptop.json"
        ))
        .unwrap();
        let mut b = Bundle::new(1_760_000_000, Some("Laptop".into()));
        b.machines.push(BundleMachine {
            manifest: Manifest::from_json(&json).unwrap(),
            profile_id: None,
        });
        b
    }

    #[test]
    fn small_objects_open_only_under_their_own_name_and_rig() {
        let rig = RigKey::generate();
        let name = net_object("a1").unwrap();
        assert_eq!(name, "net/a1");
        let sealed = rig.seal_object(&name, b"{}").unwrap();
        assert_eq!(rig.open_object(&name, &sealed).unwrap(), b"{}");
        assert!(rig.open_object("net/b2", &sealed).is_err());
        assert!(rig.open_object("machine/a1", &sealed).is_err());
        assert!(RigKey::generate().open_object(&name, &sealed).is_err());
        assert!(net_object("A1").is_err());
        assert!(rig.seal_object("net/../x", b"").is_err());
    }

    #[test]
    fn backup_signatures_check_only_for_the_same_rig_and_bytes() {
        let rig = RigKey::generate();
        let index = br#"{"machine_id":"pc","files":[]}"#;
        let sig = rig.sign_backup(index);
        assert!(sig.starts_with("ppsig1:"));
        assert!(rig.check_backup(index, &sig));
        assert!(rig.check_backup(index, &format!("{sig}\n")));
        assert!(!rig.check_backup(br#"{"machine_id":"pc","files":[1]}"#, &sig));
        assert!(!RigKey::generate().check_backup(index, &sig));
        assert!(!rig.check_backup(index, ""));
        assert!(!rig.check_backup(index, &sig["ppsig1:".len()..]));
        assert!(!rig.check_backup(index, "ppsig1:zz"));
        // Not the relay token, the rig id or any other derived value.
        assert!(!sig.contains(&rig.relay_token()));
    }

    #[test]
    fn a_bundle_round_trips_through_the_relay_form() {
        let rig = RigKey::generate();
        let name = machine_object("3f2a9c1e5b7d4e8a").unwrap();
        let sealed = rig.seal_bundle(&name, &bundle()).unwrap();
        assert_eq!(rig.open_bundle(&name, &sealed).unwrap(), bundle());
        // Encrypted: no plug-in names in what the relay sees.
        let laptop = String::from_utf8_lossy(&sealed).into_owned();
        assert!(!laptop.contains("Laptop"));
    }

    #[test]
    fn thousands_of_reapack_scripts_fit_the_relay_limit() {
        let mut b = bundle();
        let m = &mut b.machines[0].manifest;
        let template = m.items[0].clone();
        for n in 0..9000 {
            let id = patchpilot_core::ProductId(format!(
                "reapack/reateam-scripts/various/script-{n}-do-something-useful-lua"
            ));
            let mut item = template.clone();
            item.product_id = Some(id.clone());
            item.path = patchpilot_core::PortablePath::logical(
                "REAPACK",
                format!("ReaTeam Scripts/Various/Script {n}: do something useful.lua"),
            );
            m.items.push(item);
            let mut p = m.products[0].clone();
            p.canonical_id = id;
            p.name = format!("Script {n}: do something useful");
            m.products.push(p);
        }
        let json = serde_json::to_vec(&b).unwrap().len();
        let rig = RigKey::generate();
        let sealed = rig.seal_bundle("machine/a1", &b).unwrap();
        assert!(json > 2_000_000, "{json}");
        assert!(sealed.len() < 2_000_000 / 4, "{}", sealed.len());
        assert_eq!(rig.open_bundle("machine/a1", &sealed).unwrap(), b);
    }

    /// `copies` Primary Rig versions of a manifest that is about `items / 30`
    /// KB sealed: hashes hardly compress.
    fn big(items: usize, copies: u32) -> Bundle {
        let mut b = bundle();
        let m = &mut b.machines[0].manifest;
        let template = m.items[0].clone();
        for n in 0..items {
            let hash = content_hash(format!("preset {n}").as_bytes());
            let mut item = template.clone();
            item.path = patchpilot_core::PortablePath::logical(
                "PRESETS",
                format!("Vendor/{}.fxp", hash.as_str()),
            );
            m.items.push(item);
        }
        let manifest = b.machines[0].manifest.clone();
        for version in 1..=copies {
            b.golden.push(patchpilot_core::BundleGolden {
                version,
                created_at: 1_760_000_000 + i64::from(version),
                source_machine_id: None,
                note: None,
                manifest: manifest.clone(),
            });
        }
        b
    }

    fn versions(b: &Bundle) -> Vec<u32> {
        b.golden.iter().map(|g| g.version).collect()
    }

    /// A big rig's scan plus 5 Primary Rig versions, each a whole manifest,
    /// passed the relay's 2 MB on Joshua's PC (0.4.78): "this machine's list
    /// is too big for the sync service", and the link stayed offline.
    #[test]
    fn a_bundle_over_the_relay_limit_leaves_out_the_oldest_primary_rig_versions() {
        let b = big(15000, 5);
        let rig = RigKey::generate();
        let name = machine_object("a1").unwrap();
        assert!(rig.seal_bundle(&name, &b).unwrap().len() > MAX_OBJECT_BYTES);

        let sealed = rig.seal_bundle_for_relay(&name, &b).unwrap();
        assert!(sealed.parts.is_empty());
        assert!(sealed.object.len() <= MAX_OBJECT_BYTES);
        assert_eq!(rig.bundle_parts(&name, &sealed.object).unwrap(), None);
        let opened = rig.open_bundle(&name, &sealed.object).unwrap();
        assert_eq!(opened.machines, b.machines);
        // The newest versions stay, in order.
        let kept = versions(&opened);
        assert!((1..5).contains(&kept.len()), "{kept:?}");
        assert_eq!(kept, versions(&b)[5 - kept.len()..]);

        // A bundle under the limit goes as it is.
        let small = bundle();
        let sealed = rig.seal_bundle_for_relay(&name, &small).unwrap();
        assert!(sealed.parts.is_empty());
        assert_eq!(rig.open_bundle(&name, &sealed.object).unwrap(), small);
    }

    /// 0.4.79 left out old versions, and Joshua's PC still didn't fit: its
    /// scan and one Primary Rig version alone pass 2 MB.
    #[test]
    fn a_bundle_too_big_with_one_version_goes_in_parts() {
        let b = big(40000, 3);
        let rig = RigKey::generate();
        let name = machine_object("a1").unwrap();
        let sealed = rig.seal_bundle_for_relay(&name, &b).unwrap();
        assert!(sealed.parts.len() >= 2, "{}", sealed.parts.len());
        assert!(sealed.object.len() < 1000, "{}", sealed.object.len());
        for (part, bytes) in &sealed.parts {
            assert!(part.starts_with("part/a1/"), "{part}");
            assert!(bytes.len() <= MAX_OBJECT_BYTES);
        }

        let listed = rig.bundle_parts(&name, &sealed.object).unwrap().unwrap();
        let names: Vec<&String> = sealed.parts.iter().map(|(n, _)| n).collect();
        assert_eq!(listed.iter().collect::<Vec<_>>(), names);
        let joined: Vec<u8> = sealed.parts.iter().flat_map(|(_, b)| b.clone()).collect();
        let opened = rig.open_bundle(&name, &joined).unwrap();
        assert_eq!(opened.machines, b.machines);
        assert_eq!(versions(&opened), [3]);

        // A build from before parts reads the object as an empty bundle.
        let old = rig.open_bundle(&name, &sealed.object).unwrap();
        assert!(old.machines.is_empty() && old.golden.is_empty());
        assert_eq!(old.exported_from, b.exported_from);

        // Parts out of order, missing, or from another machine don't open.
        let mut swapped = sealed.parts.clone();
        swapped.swap(0, 1);
        let wrong: Vec<u8> = swapped.iter().flat_map(|(_, b)| b.clone()).collect();
        assert!(rig.open_bundle(&name, &wrong).is_err());
        let other = machine_object("b2").unwrap();
        assert!(rig.open_bundle(&other, &joined).is_err());
    }

    #[test]
    fn objects_from_older_builds_still_open() {
        let rig = RigKey::generate();
        let json = serde_json::to_vec(&bundle()).unwrap();
        let old = envelope::seal(&rig.encryption_key(), &rig.aad("machine/a1"), &json);
        assert_eq!(rig.open_bundle("machine/a1", &old).unwrap(), bundle());
    }

    #[test]
    fn another_rig_or_a_moved_object_cannot_open_it() {
        let rig = RigKey::generate();
        let sealed = rig.seal_bundle("machine/a1", &bundle()).unwrap();
        assert!(matches!(
            RigKey::generate().open_bundle("machine/a1", &sealed),
            Err(Error::Decrypt)
        ));
        assert!(matches!(
            rig.open_bundle("machine/b2", &sealed),
            Err(Error::Decrypt)
        ));
    }

    #[test]
    fn newer_bundles_are_refused_after_decrypting() {
        let rig = RigKey::generate();
        let mut b = bundle();
        b.bundle_version = patchpilot_core::BUNDLE_VERSION + 1;
        let sealed = rig.seal_bundle("machine/a1", &b).unwrap();
        assert!(matches!(
            rig.open_bundle("machine/a1", &sealed),
            Err(Error::Bundle(_))
        ));
    }

    #[test]
    fn derived_names_are_stable_and_distinct() {
        let rig = RigKey::from_bytes([1; 32]);
        assert_eq!(rig.rig_id(), RigKey::from_bytes([1; 32]).rig_id());
        assert_eq!(rig.rig_id().len(), 32);
        assert_eq!(rig.relay_token().len(), 64);
        assert!(!rig.relay_token().starts_with(&rig.rig_id()));
        assert_ne!(rig.rig_id(), RigKey::from_bytes([2; 32]).rig_id());
        assert!(!rig.to_stored().contains(&rig.relay_token()));
    }

    #[test]
    fn stored_form_round_trips_and_rejects_junk() {
        let rig = RigKey::generate();
        assert_eq!(RigKey::from_stored(&rig.to_stored()).unwrap(), rig);
        assert_eq!(
            RigKey::from_stored(&format!("{}\n", rig.to_stored())).unwrap(),
            rig
        );
        for bad in ["", "pprig1:", "pprig1:zz", &rig.to_stored()[1..]] {
            assert!(RigKey::from_stored(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn debug_never_shows_the_key() {
        let rig = RigKey::from_bytes([0xab; 32]);
        assert!(!format!("{rig:?}").contains("abab"));
    }

    #[test]
    fn files_round_trip_by_hash_and_names_hide_the_hash() {
        let rig = RigKey::generate();
        let bytes = b"<TRACK\n<FXCHAIN\n>\n>\n";
        let hash = content_hash(bytes);
        let object = rig.file_object(&hash);
        assert!(check_object(&object).is_ok());
        assert!(!object.contains(&hash.as_str()["blake3:".len()..][..16]));
        assert_ne!(object, RigKey::generate().file_object(&hash));
        let sealed = rig.seal_file(&hash, bytes);
        assert_eq!(rig.open_file(&hash, &sealed).unwrap(), bytes);
        assert!(!String::from_utf8_lossy(&sealed).contains("FXCHAIN"));
        // Another rig, or a file stored under another hash, fails.
        assert!(RigKey::generate().open_file(&hash, &sealed).is_err());
        let other = content_hash(b"other");
        assert!(rig.open_file(&other, &sealed).is_err());
    }

    #[test]
    fn home_network_messages_open_only_for_the_rig_and_label() {
        let rig = RigKey::generate();
        let sealed = rig.seal_lan("beacon", b"hello");
        assert_eq!(rig.open_lan("beacon", &sealed).unwrap(), b"hello");
        assert!(rig.open_lan("request", &sealed).is_err());
        assert!(RigKey::generate().open_lan("beacon", &sealed).is_err());
        // Not a relay file either.
        let hash = content_hash(b"hello");
        assert!(rig.open_file(&hash, &sealed).is_err());
    }

    #[test]
    fn object_names_are_checked() {
        assert!(machine_object("3f2a9c1e5b7d4e8a").is_ok());
        for bad in ["", "../x", "A", "a b", "a/"] {
            assert!(machine_object(bad).is_err(), "{bad}");
        }
    }
}
