//! Just enough of Git's object and wire formats to push a commit over smart
//! HTTP (decision #73): blob, tree and commit objects, a pack of them
//! (whole objects, no deltas) and the `git-receive-pack` request and its
//! status report. GitHub's REST API makes one request per file, which its
//! rate limits stop after a few hundred; a pack carries thousands in one.
//! And the other way (decision #140): a `git-upload-pack` fetch of exactly
//! the files a machine lacks, and reading the pack that comes back, deltas
//! included.

use std::collections::BTreeMap;
use std::io::Write;

use flate2::Compression;
use flate2::write::ZlibEncoder;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Commit = 1,
    Tree = 2,
    Blob = 3,
}

impl Kind {
    fn name(self) -> &'static str {
        match self {
            Kind::Commit => "commit",
            Kind::Tree => "tree",
            Kind::Blob => "blob",
        }
    }
}

/// A Git object's ID (hex SHA-1).
pub fn object_id(kind: Kind, body: &[u8]) -> String {
    let mut h = sha1_smol::Sha1::new();
    h.update(format!("{} {}\0", kind.name(), body.len()).as_bytes());
    h.update(body);
    h.digest().to_string()
}

fn hex_bytes(id: &str) -> Result<[u8; 20], String> {
    let mut out = [0u8; 20];
    if id.len() != 40 {
        return Err(format!("not an object ID: {id}"));
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&id[i * 2..i * 2 + 2], 16)
            .map_err(|_| format!("not an object ID: {id}"))?;
    }
    Ok(out)
}

enum Node {
    File(String),
    Dir(BTreeMap<String, Node>),
}

/// Objects as (ID, body).
pub type Objects = Vec<(String, Vec<u8>)>;

/// The tree objects for `files` (`/`-separated path to blob ID): the root
/// tree's ID, and every tree.
pub fn trees(files: &BTreeMap<String, String>) -> Result<(String, Objects), String> {
    let mut root = BTreeMap::new();
    for (path, id) in files {
        let parts: Vec<&str> = path.split('/').collect();
        let (name, dirs) = parts.split_last().ok_or("empty path")?;
        let mut dir = &mut root;
        for d in dirs {
            let node = dir
                .entry((*d).to_owned())
                .or_insert_with(|| Node::Dir(BTreeMap::new()));
            dir = match node {
                Node::Dir(children) => children,
                Node::File(_) => return Err(format!("{path}: a file is in the way")),
            };
        }
        dir.insert((*name).to_owned(), Node::File(id.clone()));
    }
    let mut out = Vec::new();
    let id = write_tree(&root, &mut out)?;
    Ok((id, out))
}

fn write_tree(dir: &BTreeMap<String, Node>, out: &mut Objects) -> Result<String, String> {
    // Git sorts a tree's entries by name, a folder's name as if it ended in "/".
    let mut entries: Vec<(Vec<u8>, &str, String)> = Vec::new();
    for (name, node) in dir {
        match node {
            Node::File(id) => entries.push((name.as_bytes().to_vec(), "100644", id.clone())),
            Node::Dir(children) => {
                let id = write_tree(children, out)?;
                let mut key = name.as_bytes().to_vec();
                key.push(b'/');
                entries.push((key, "40000", id));
            }
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut body = Vec::new();
    for (key, mode, id) in &entries {
        let name = key.strip_suffix(b"/").unwrap_or(key);
        body.extend_from_slice(mode.as_bytes());
        body.push(b' ');
        body.extend_from_slice(name);
        body.push(0);
        body.extend_from_slice(&hex_bytes(id)?);
    }
    let id = object_id(Kind::Tree, &body);
    out.push((id.clone(), body));
    Ok(id)
}

/// A commit object's body, by Patch Pilot, at `time` (Unix seconds, UTC).
pub fn commit(tree: &str, parent: Option<&str>, message: &str, time: i64) -> Vec<u8> {
    let who = format!("Patch Pilot <patchpilot@users.noreply.github.com> {time} +0000");
    let mut s = format!("tree {tree}\n");
    if let Some(p) = parent {
        s.push_str(&format!("parent {p}\n"));
    }
    s.push_str(&format!("author {who}\ncommitter {who}\n\n{message}\n"));
    s.into_bytes()
}

/// A pack of whole objects. An object given twice (two folders with the
/// same files have the same tree) goes in once: Git refuses a pack with
/// the same object twice.
pub fn pack(objects: &[(Kind, &[u8])]) -> Vec<u8> {
    let mut seen = std::collections::HashSet::new();
    let objects: Vec<&(Kind, &[u8])> = objects
        .iter()
        .filter(|(kind, body)| seen.insert(object_id(*kind, body)))
        .collect();
    let mut out = Vec::new();
    out.extend_from_slice(b"PACK");
    out.extend_from_slice(&2u32.to_be_bytes());
    out.extend_from_slice(&(objects.len() as u32).to_be_bytes());
    for (kind, body) in objects {
        let mut size = body.len();
        let mut byte = ((*kind as u8) << 4) | (size & 0x0f) as u8;
        size >>= 4;
        while size > 0 {
            out.push(byte | 0x80);
            byte = (size & 0x7f) as u8;
            size >>= 7;
        }
        out.push(byte);
        let mut z = ZlibEncoder::new(Vec::new(), Compression::fast());
        z.write_all(body).expect("writing to memory");
        out.extend_from_slice(&z.finish().expect("writing to memory"));
    }
    let mut h = sha1_smol::Sha1::new();
    h.update(&out);
    out.extend_from_slice(&h.digest().bytes());
    out
}

fn pkt_line(s: &str) -> Vec<u8> {
    let mut out = format!("{:04x}", s.len() + 4).into_bytes();
    out.extend_from_slice(s.as_bytes());
    out
}

/// The body of a `git-receive-pack` request moving `branch` from `old` to
/// `new`, carrying `pack`.
pub fn receive_pack_request(old: &str, new: &str, branch: &str, pack: &[u8]) -> Vec<u8> {
    let mut out = pkt_line(&format!(
        "{old} {new} refs/heads/{branch}\0report-status agent=patch-pilot\n"
    ));
    out.extend_from_slice(b"0000");
    out.extend_from_slice(pack);
    out
}

/// What the server said about a push.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PushStatus {
    Ok,
    /// The branch moved meanwhile.
    Moved,
    Rejected(String),
}

/// The payloads of the pkt-lines in `data`, up to where they stop making sense.
fn pkt_lines(data: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut rest = data;
    while rest.len() >= 4 {
        let Some(len) = std::str::from_utf8(&rest[..4])
            .ok()
            .and_then(|h| usize::from_str_radix(h, 16).ok())
        else {
            break;
        };
        if len == 0 {
            rest = &rest[4..];
            continue;
        }
        if len < 4 || len > rest.len() {
            break;
        }
        out.push(&rest[4..len]);
        rest = &rest[len..];
    }
    out
}

/// Read a `report-status` response. GitHub may wrap some or all of it in
/// side-band channels (1: the report, 2: progress, 3: an error) even
/// unasked.
pub fn push_status(response: &[u8]) -> PushStatus {
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim_end().to_owned();
    let mut lines = Vec::new();
    let mut report = Vec::new();
    let mut error = String::new();
    for p in pkt_lines(response) {
        match p.split_first() {
            Some((1, data)) => report.extend_from_slice(data),
            Some((2, _)) => {}
            Some((3, data)) => error.push_str(&text(data)),
            _ => lines.push(text(p)),
        }
    }
    lines.extend(pkt_lines(&report).into_iter().map(text));
    if !error.is_empty() {
        return PushStatus::Rejected(error);
    }
    match lines.iter().find(|l| l.starts_with("unpack ")) {
        Some(unpack) if unpack != "unpack ok" => {
            return PushStatus::Rejected(format!(
                "it couldn't read the files sent ({})",
                unpack.trim_start_matches("unpack ")
            ));
        }
        Some(_) => {}
        None => {
            return PushStatus::Rejected("it didn't say whether it took the files".into());
        }
    }
    match lines.iter().find(|l| l.starts_with("ng ")) {
        None if lines.iter().any(|l| l.starts_with("ok ")) => PushStatus::Ok,
        None => PushStatus::Rejected("it didn't update the branch".into()),
        Some(ng) => {
            let why = ng.splitn(3, ' ').nth(2).unwrap_or_default().to_owned();
            if ["fast-forward", "fetch first", "stale info", "lock"]
                .iter()
                .any(|w| why.contains(w))
            {
                PushStatus::Moved
            } else {
                PushStatus::Rejected(why)
            }
        }
    }
}

/// The body of a `git-upload-pack` request (protocol v2, `command=fetch`)
/// for exactly the objects `ids`: what `git fetch` asks for, but for
/// files by their blob IDs, so only files this machine lacks come down
/// (GitHub allows any object in a repo to be asked for, as partial clones
/// do). No progress, and deltas only between objects sent.
pub fn fetch_request<S: AsRef<str>>(ids: &[S]) -> Vec<u8> {
    let mut out = pkt_line("command=fetch\n");
    out.extend(pkt_line("agent=patch-pilot\n"));
    out.extend(pkt_line("object-format=sha1\n"));
    out.extend_from_slice(b"0001");
    out.extend(pkt_line("no-progress\n"));
    out.extend(pkt_line("ofs-delta\n"));
    for id in ids {
        out.extend(pkt_line(&format!("want {}\n", id.as_ref())));
    }
    out.extend(pkt_line("done\n"));
    out.extend_from_slice(b"0000");
    out
}

/// The blobs in a `git-upload-pack` v2 fetch response, by ID.
pub fn fetched_blobs(response: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    Ok(read_pack(&fetched_pack(response)?)?.0)
}

/// The pack in a fetch response: after the `packfile` line, side-band
/// channel 1 (2 is progress, 3 an error).
fn fetched_pack(response: &[u8]) -> Result<Vec<u8>, String> {
    let cut = || "GitHub's answer was cut off.".to_owned();
    let mut rest = response;
    let mut in_pack = false;
    let mut pack = Vec::new();
    while rest.len() >= 4 {
        let len = std::str::from_utf8(&rest[..4])
            .ok()
            .and_then(|h| usize::from_str_radix(h, 16).ok())
            .ok_or_else(cut)?;
        if len < 4 {
            // flush (0000), delim (0001), response end (0002)
            rest = &rest[4..];
            if len == 0 && in_pack {
                return Ok(pack);
            }
            continue;
        }
        if len > rest.len() {
            return Err(cut());
        }
        let line = &rest[4..len];
        rest = &rest[len..];
        if in_pack {
            match line.split_first() {
                Some((1, data)) => pack.extend_from_slice(data),
                Some((2, _)) => {}
                Some((3, msg)) => {
                    return Err(format!(
                        "GitHub couldn't send the files: {}",
                        String::from_utf8_lossy(msg).trim()
                    ));
                }
                _ => return Err(cut()),
            }
        } else if line == b"packfile\n" {
            in_pack = true;
        } else if let Some(msg) = line.strip_prefix(b"ERR ") {
            return Err(format!(
                "GitHub couldn't send the files: {}",
                String::from_utf8_lossy(msg).trim()
            ));
        }
    }
    Err(cut())
}

/// Every object in a pack, with whole and delta objects (against an
/// object in the same pack) resolved: blobs by ID, and how many came as
/// deltas.
fn read_pack(pack: &[u8]) -> Result<(BTreeMap<String, Vec<u8>>, usize), String> {
    use std::collections::HashMap;
    use std::io::Read;
    let bad = |why: &str| format!("GitHub sent files Patch Pilot can't read ({why}).");
    if pack.len() < 32 || &pack[..4] != b"PACK" {
        return Err(bad("not a pack"));
    }
    let (body, sum) = pack.split_at(pack.len() - 20);
    let mut h = sha1_smol::Sha1::new();
    h.update(body);
    if h.digest().bytes() != sum {
        return Err(bad("checksum"));
    }
    let count = u32::from_be_bytes(pack[8..12].try_into().expect("4 bytes")) as usize;
    enum Raw {
        Whole(u8, Vec<u8>),
        Ofs(usize, Vec<u8>),
        Ref(String, Vec<u8>),
    }
    let mut raws: Vec<(usize, Raw)> = Vec::with_capacity(count);
    let mut pos = 12;
    for _ in 0..count {
        let start = pos;
        let byte = |p: usize| body.get(p).copied().ok_or_else(|| bad("cut short"));
        let mut c = byte(pos)?;
        pos += 1;
        let kind = (c >> 4) & 7;
        let mut size = (c & 0x0f) as usize;
        let mut shift = 4;
        while c & 0x80 != 0 {
            c = byte(pos)?;
            pos += 1;
            size |= ((c & 0x7f) as usize) << shift;
            shift += 7;
        }
        let mut base_ofs = None;
        let mut base_ref = None;
        match kind {
            6 => {
                let mut c = byte(pos)?;
                pos += 1;
                let mut ofs = (c & 0x7f) as usize;
                while c & 0x80 != 0 {
                    c = byte(pos)?;
                    pos += 1;
                    ofs = ((ofs + 1) << 7) | (c & 0x7f) as usize;
                }
                base_ofs = Some(start.checked_sub(ofs).ok_or_else(|| bad("delta base"))?);
            }
            7 => {
                let id = body.get(pos..pos + 20).ok_or_else(|| bad("cut short"))?;
                base_ref = Some(id.iter().map(|b| format!("{b:02x}")).collect::<String>());
                pos += 20;
            }
            1..=4 => {}
            _ => return Err(bad("object type")),
        }
        let mut z = flate2::bufread::ZlibDecoder::new(&body[pos..]);
        let mut data = Vec::with_capacity(size);
        z.read_to_end(&mut data)
            .map_err(|_| bad("compressed data"))?;
        if data.len() != size {
            return Err(bad("size"));
        }
        pos += z.total_in() as usize;
        let raw = match (base_ofs, base_ref) {
            (Some(o), _) => Raw::Ofs(o, data),
            (_, Some(r)) => Raw::Ref(r, data),
            _ => Raw::Whole(kind, data),
        };
        raws.push((start, raw));
    }
    // Resolve deltas: a base can come before or after its delta.
    let kind_of = |k: u8| match k {
        1 => "commit",
        2 => "tree",
        3 => "blob",
        _ => "tag",
    };
    let mut done: Vec<Option<(u8, Vec<u8>)>> = vec![None; raws.len()];
    let mut by_pos: HashMap<usize, usize> = HashMap::new();
    let mut by_id: HashMap<String, usize> = HashMap::new();
    let mut deltas = 0;
    for (i, (start, raw)) in raws.iter().enumerate() {
        by_pos.insert(*start, i);
        if let Raw::Whole(k, data) = raw {
            let mut hh = sha1_smol::Sha1::new();
            hh.update(format!("{} {}\0", kind_of(*k), data.len()).as_bytes());
            hh.update(data);
            by_id.insert(hh.digest().to_string(), i);
            done[i] = Some((*k, data.clone()));
        } else {
            deltas += 1;
        }
    }
    loop {
        let mut progressed = false;
        let mut left = false;
        for i in 0..raws.len() {
            if done[i].is_some() {
                continue;
            }
            let (base, delta) = match &raws[i].1 {
                Raw::Ofs(o, d) => (by_pos.get(o).copied(), d),
                Raw::Ref(r, d) => (by_id.get(r).copied(), d),
                Raw::Whole(..) => unreachable!("whole objects are done"),
            };
            let Some((k, data)) = base
                .and_then(|b| done[b].as_ref())
                .map(|(k, base)| (*k, apply_delta(base, delta)))
            else {
                left = true;
                continue;
            };
            let data = data.ok_or_else(|| bad("delta"))?;
            let mut hh = sha1_smol::Sha1::new();
            hh.update(format!("{} {}\0", kind_of(k), data.len()).as_bytes());
            hh.update(&data);
            by_id.insert(hh.digest().to_string(), i);
            done[i] = Some((k, data));
            progressed = true;
        }
        if !left {
            break;
        }
        if !progressed {
            return Err(bad("a delta without its base"));
        }
    }
    let mut blobs = BTreeMap::new();
    for (id, i) in by_id {
        if let Some((3, data)) = done[i].take() {
            blobs.insert(id, data);
        }
    }
    Ok((blobs, deltas))
}

/// Git's delta format: sizes, then copies from the base and literal inserts.
fn apply_delta(base: &[u8], delta: &[u8]) -> Option<Vec<u8>> {
    let mut pos = 0;
    let varint = |pos: &mut usize| -> Option<usize> {
        let mut n = 0usize;
        let mut shift = 0;
        loop {
            let c = *delta.get(*pos)?;
            *pos += 1;
            n |= ((c & 0x7f) as usize) << shift;
            shift += 7;
            if c & 0x80 == 0 {
                return Some(n);
            }
        }
    };
    let src = varint(&mut pos)?;
    let dst = varint(&mut pos)?;
    if src != base.len() {
        return None;
    }
    let mut out = Vec::with_capacity(dst);
    while pos < delta.len() {
        let c = delta[pos];
        pos += 1;
        if c & 0x80 != 0 {
            let mut ofs = 0usize;
            let mut size = 0usize;
            for i in 0..4 {
                if c & (1 << i) != 0 {
                    ofs |= (*delta.get(pos)? as usize) << (8 * i);
                    pos += 1;
                }
            }
            for i in 0..3 {
                if c & (0x10 << i) != 0 {
                    size |= (*delta.get(pos)? as usize) << (8 * i);
                    pos += 1;
                }
            }
            if size == 0 {
                size = 0x10000;
            }
            out.extend_from_slice(base.get(ofs..ofs.checked_add(size)?)?);
        } else if c != 0 {
            let n = c as usize;
            out.extend_from_slice(delta.get(pos..pos + n)?);
            pos += n;
        } else {
            return None;
        }
    }
    (out.len() == dst).then_some(out)
}

/// A `git-upload-pack` v2 fetch response carrying `pack`, as a server
/// sends it; for tests.
#[cfg(test)]
pub fn fetch_response(pack: &[u8]) -> Vec<u8> {
    let mut out = pkt_line("packfile\n");
    for chunk in pack.chunks(65000) {
        let mut line = vec![1u8];
        line.extend_from_slice(chunk);
        out.extend_from_slice(format!("{:04x}", line.len() + 4).as_bytes());
        out.extend_from_slice(&line);
    }
    out.extend_from_slice(b"0000");
    out
}

/// The IDs a [`fetch_request`] asks for; for tests.
#[cfg(test)]
pub fn wanted_ids(request: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(request)
        .split("want ")
        .skip(1)
        .map(|s| s[..40].to_owned())
        .collect()
}

/// Read a pack of whole objects (what [`pack`] writes); for tests.
#[cfg(test)]
pub fn unpack(pack: &[u8]) -> Vec<(Kind, Vec<u8>)> {
    use std::io::Read;
    assert_eq!(&pack[..4], b"PACK");
    let count = u32::from_be_bytes(pack[8..12].try_into().unwrap());
    let mut pos = 12;
    let mut out = Vec::new();
    for _ in 0..count {
        let first = pack[pos];
        let kind = match (first >> 4) & 7 {
            1 => Kind::Commit,
            2 => Kind::Tree,
            3 => Kind::Blob,
            k => panic!("object type {k}"),
        };
        let mut size = (first & 0x0f) as usize;
        let mut shift = 4;
        let mut byte = first;
        pos += 1;
        while byte & 0x80 != 0 {
            byte = pack[pos];
            size |= ((byte & 0x7f) as usize) << shift;
            shift += 7;
            pos += 1;
        }
        let mut z = flate2::read::ZlibDecoder::new(&pack[pos..]);
        let mut body = Vec::new();
        z.read_to_end(&mut body).unwrap();
        assert_eq!(body.len(), size);
        pos += z.total_in() as usize;
        out.push((kind, body));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_match_git() {
        // `printf 'hello\n' | git hash-object --stdin`
        assert_eq!(
            object_id(Kind::Blob, b"hello\n"),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
        // `git mktree < /dev/null`
        let (empty, _) = trees(&BTreeMap::new()).unwrap();
        assert_eq!(empty, "4b825dc642cb6eb9a060e54bf8d69288fbee4904");
    }

    #[test]
    fn trees_match_git() {
        // mkdir a "a b"; printf 'hello\n' > a/x; printf 'hello\n' > a.txt;
        // printf x > "a b/c"; git add .; git write-tree
        let hello = object_id(Kind::Blob, b"hello\n");
        let mut files = BTreeMap::from([
            ("a/x".to_owned(), hello.clone()),
            ("a.txt".to_owned(), hello.clone()),
        ]);
        assert_eq!(
            trees(&files).unwrap().0,
            "a9bae932899dbd616007c2ec028e2f137cef0266"
        );
        files.insert("a b/c".into(), object_id(Kind::Blob, b"x"));
        assert_eq!(
            trees(&files).unwrap().0,
            "550ab1aecc2489fcdd3c491b92ebed26c180f298"
        );
    }

    #[test]
    fn packs_round_trip() {
        let big = vec![7u8; 100_000];
        let p = pack(&[(Kind::Blob, b"hello\n"), (Kind::Blob, &big)]);
        let back = unpack(&p);
        assert_eq!(back[0], (Kind::Blob, b"hello\n".to_vec()));
        assert_eq!(back[1], (Kind::Blob, big));
    }

    #[test]
    fn reads_push_status() {
        let lines = |ls: &[&str]| {
            let mut v: Vec<u8> = ls
                .iter()
                .flat_map(|l| pkt_line(&format!("{l}\n")))
                .collect();
            v.extend_from_slice(b"0000");
            v
        };
        assert_eq!(
            push_status(&lines(&["unpack ok", "ok refs/heads/main"])),
            PushStatus::Ok
        );
        assert_eq!(
            push_status(&lines(&[
                "unpack ok",
                "ng refs/heads/main non-fast-forward"
            ])),
            PushStatus::Moved
        );
        assert_eq!(
            push_status(&lines(&[
                "unpack ok",
                "ng refs/heads/main protected branch hook declined"
            ])),
            PushStatus::Rejected("protected branch hook declined".into())
        );
        let unreadable =
            PushStatus::Rejected("it couldn't read the files sent (index-pack failed)".into());
        assert_eq!(
            push_status(&lines(&["unpack index-pack failed"])),
            unreadable
        );
        // What GitHub sent Joshua's PC: the first line on side-band 1, the
        // rest plain.
        let github =
            b"0022\x01001dunpack index-pack failed\n001eng refs/heads/main failed\n00000000";
        assert_eq!(push_status(github), unreadable);
        // All on side-band 1, with progress on 2.
        let mut banded = pkt_line("\x02Resolving deltas: 100%\n");
        banded.extend(pkt_line(&format!(
            "\x01{}",
            String::from_utf8(lines(&["unpack ok", "ok refs/heads/main"])).unwrap()
        )));
        banded.extend_from_slice(b"0000");
        assert_eq!(push_status(&banded), PushStatus::Ok);
        let mut refused = pkt_line("\x03The repository is over its size limit\n");
        refused.extend_from_slice(b"0000");
        assert_eq!(
            push_status(&refused),
            PushStatus::Rejected("The repository is over its size limit".into())
        );
    }
    #[test]
    fn applies_deltas() {
        // Copy 4 bytes from offset 2, insert "!", from a 10-byte base.
        let base = b"0123456789";
        let delta = [10, 5, 0x91, 2, 4, 1, b'!'];
        assert_eq!(apply_delta(base, &delta).unwrap(), b"2345!");
        assert!(apply_delta(b"short", &delta).is_none());
    }

    /// Real Git sends exactly the files asked for, deltas and all, and
    /// they read back whole. Skipped where Git isn't installed.
    #[test]
    fn real_git_sends_the_files_asked_for() {
        use std::process::{Command, Stdio};
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r.git");
        assert!(
            Command::new("git")
                .args(["init", "-q", "--bare"])
                .arg(&repo)
                .status()
                .unwrap()
                .success()
        );
        let git = |args: &[&str], input: &[u8]| {
            let mut child = Command::new("git")
                .arg("--git-dir")
                .arg(&repo)
                .args(args)
                .env("GIT_PROTOCOL", "version=2")
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(input).unwrap();
            let out = child.wait_with_output().unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            out.stdout
        };
        // Files alike enough for Git to send most as deltas.
        let text: String = (0..400)
            .map(|i| format!("line {i} of a preset\n"))
            .collect();
        let bodies: Vec<Vec<u8>> = (0..6)
            .map(|i| format!("{text}version {i}\n").into_bytes())
            .collect();
        let mut files = BTreeMap::new();
        for (i, b) in bodies.iter().enumerate() {
            let id = String::from_utf8(git(&["hash-object", "-w", "--stdin"], b)).unwrap();
            files.insert(format!("p/{i}.txt"), id.trim().to_owned());
        }
        let (tree, trees) = trees(&files).unwrap();
        for (_, t) in &trees {
            git(&["hash-object", "-w", "-t", "tree", "--stdin"], t);
        }
        let c = commit(&tree, None, "x", 0);
        let c =
            String::from_utf8(git(&["hash-object", "-w", "-t", "commit", "--stdin"], &c)).unwrap();
        git(&["update-ref", "refs/heads/main", c.trim()], b"");

        let want: Vec<&String> = files.values().skip(1).collect();
        let repo_arg = repo.to_string_lossy().into_owned();
        let response = git(
            &[
                "-c",
                "uploadpack.allowAnySHA1InWant=true",
                "upload-pack",
                "--stateless-rpc",
                &repo_arg,
            ],
            &fetch_request(&want),
        );
        let (blobs, deltas) = read_pack(&fetched_pack(&response).unwrap()).unwrap();
        assert_eq!(blobs.len(), 5);
        assert!(deltas > 0, "Git sent no deltas to read");
        for (i, b) in bodies.iter().enumerate().skip(1) {
            assert_eq!(&blobs[&object_id(Kind::Blob, b)], b, "file {i}");
        }
        assert_eq!(fetched_blobs(&response).unwrap(), blobs);
        // A response cut short is an error, not fewer files.
        assert!(fetched_blobs(&response[..response.len() / 2]).is_err());
    }

    /// Real Git takes what Patch Pilot pushes. Skipped where Git isn't installed.
    #[test]
    fn real_git_takes_the_push() {
        use std::process::{Command, Stdio};
        if Command::new("git").arg("--version").output().is_err() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("r.git");
        let git = |args: &[&str]| {
            let out = Command::new("git")
                .arg("--git-dir")
                .arg(&repo)
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "git {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap()
        };
        assert!(
            Command::new("git")
                .args(["init", "-q", "--bare"])
                .arg(&repo)
                .status()
                .unwrap()
                .success()
        );
        // Check every object and always use index-pack, as GitHub does.
        git(&["config", "receive.fsckObjects", "true"]);
        git(&["config", "transfer.unpackLimit", "1"]);
        // No gc or maintenance after a push: newer Git runs them detached,
        // and a repack writing a temp pack mid-fsck fails the test.
        git(&["config", "receive.autogc", "false"]);
        git(&["config", "gc.auto", "0"]);
        git(&["config", "maintenance.auto", "false"]);
        let push = |old: &str, files: &[(&str, &[u8])], parent: Option<&str>| {
            let map: BTreeMap<String, String> = files
                .iter()
                .map(|(p, b)| ((*p).to_owned(), object_id(Kind::Blob, b)))
                .collect();
            let (tree, trees) = trees(&map).unwrap();
            let c = commit(&tree, parent, "Studio PC: 2 files changed", 1_761_000_000);
            let id = object_id(Kind::Commit, &c);
            let mut objects: Vec<(Kind, &[u8])> =
                files.iter().map(|(_, b)| (Kind::Blob, *b)).collect();
            objects.extend(trees.iter().map(|(_, b)| (Kind::Tree, b.as_slice())));
            objects.push((Kind::Commit, &c));
            let body = receive_pack_request(old, &id, "main", &pack(&objects));
            let mut child = Command::new("git")
                .args(["receive-pack", "--stateless-rpc"])
                .arg(&repo)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .spawn()
                .unwrap();
            child.stdin.take().unwrap().write_all(&body).unwrap();
            let out = child.wait_with_output().unwrap();
            (id, push_status(&out.stdout))
        };
        let zero = "0".repeat(40);
        let (first, status) = push(
            &zero,
            // Two folders with the same file have the same tree: it goes once.
            &[
                ("Studio PC/a b.txt", b"hello\n"),
                ("Studio PC/a/x", b"x"),
                ("Studio PC/c/x", b"x"),
            ],
            None,
        );
        assert_eq!(status, PushStatus::Ok);
        assert_eq!(git(&["rev-parse", "main"]).trim(), first);
        let (second, status) = push(&first, &[("Studio PC/a b.txt", b"bye\n")], Some(&first));
        assert_eq!(status, PushStatus::Ok);
        assert_eq!(
            git(&["ls-tree", "-r", "--name-only", "main"]),
            "Studio PC/a b.txt\n"
        );
        git(&["fsck", "--strict"]);
        // A push on a commit that's no longer the latest: Git says "failed
        // to update ref", so sync looks at the branch again.
        let (_, status) = push(&first, &[("Studio PC/c", b"c")], Some(&first));
        assert_ne!(status, PushStatus::Ok);
        assert_eq!(git(&["rev-parse", "main"]).trim(), second);
    }
}
