//! Bounded, offline validation of BitTorrent metainfo. Never opens files or sockets.
//! A valid info hash authenticates the metainfo identity, not its upstream provenance.
use data_encoding::{BASE32_NOPAD, HEXLOWER};
use serde::Serialize;
use sha1::Sha1;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

pub const MAX_METAINFO_BYTES: usize = 2 * 1024 * 1024;
const MAX_MAGNET_BYTES: usize = 4096;
const MAX_NODES: usize = 32_768;
const MAX_DEPTH: usize = 32;
const MAX_FILES: usize = 2048;
const MAX_PATH_BYTES: usize = 1024;
const BLOCK: u64 = 16 * 1024;
type Result<T> = std::result::Result<T, TorrentError>;
type Dict<'a> = Vec<(&'a [u8], Node<'a>)>;

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub struct TorrentError(pub &'static str);
impl std::fmt::Display for TorrentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for TorrentError {}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct InfoHashes {
    pub v1: Option<String>,
    pub v2: Option<String>,
}
impl InfoHashes {
    /// A magnet with only verified exact topics. No web seeds, trackers, or peer hints.
    pub fn magnet_uri(&self) -> String {
        let mut topics = Vec::new();
        if let Some(v1) = &self.v1 {
            topics.push(format!("xt=urn:btih:{v1}"));
        }
        if let Some(v2) = &self.v2 {
            topics.push(format!("xt=urn:btmh:1220{v2}"));
        }
        format!("magnet:?{}", topics.join("&"))
    }
    /// Check every advertised digest. A hybrid metainfo can satisfy a one-topic claim.
    pub fn matches_claim(&self, claim: &Self) -> bool {
        (claim.v1.is_some() || claim.v2.is_some())
            && claim.v1.as_ref().is_none_or(|v| self.v1.as_ref() == Some(v))
            && claim.v2.as_ref().is_none_or(|v| self.v2.as_ref() == Some(v))
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Serialize)]
pub struct File {
    /// File path relative to the torrent root, slash-separated.
    pub path: String,
    pub length: u64,
    /// BitTorrent v2's Merkle root, not the SHA-256 checksum of the file.
    pub pieces_root: Option<String>,
}

#[derive(Debug, Clone, Eq, PartialEq)]
pub struct Metainfo {
    pub name: String,
    pub hashes: InfoHashes,
    pub files: Vec<File>,
    pub total_bytes: u64,
    pub piece_length: u64,
    /// Rebuilt top-level dictionary containing only validated info and piece layers.
    /// This preserves exact info bytes while removing untrusted tracker/web-seed hints.
    pub sanitized_bytes: Vec<u8>,
}

/// Accepts BEP 9 v1 hex/base32 and BEP 52 sha2-256 multihash hex. Ignores non-topic hints.
pub fn parse_magnet(uri: &str) -> Result<InfoHashes> {
    let q = uri.strip_prefix("magnet:?").ok_or(TorrentError("expected magnet URI"))?;
    if uri.len() > MAX_MAGNET_BYTES || uri.bytes().any(|b| b.is_ascii_control() || b == b'#' || b == b' ') {
        return Err(TorrentError("invalid magnet URI"));
    }
    let mut result = InfoHashes { v1: None, v2: None };
    for (k, v) in form_urlencoded::parse(q.as_bytes()) {
        if k != "xt" {
            continue;
        }
        let (slot, hash) = if let Some(raw) = v.strip_prefix("urn:btih:") {
            let normalized = if raw.len() == 32 && raw.is_ascii() {
                BASE32_NOPAD.decode(raw.to_ascii_uppercase().as_bytes())
                    .ok().map(|bytes| HEXLOWER.encode(&bytes))
            } else {
                hex(raw, 40)
            };
            (&mut result.v1, normalized)
        } else if let Some(raw) = v.strip_prefix("urn:btmh:") {
            (&mut result.v2, raw.strip_prefix("1220").and_then(|h| hex(h, 64)))
        } else {
            continue;
        };
        let hash = hash.ok_or(TorrentError("invalid magnet info hash"))?;
        if slot.as_ref().is_some_and(|already| already != &hash) {
            return Err(TorrentError("conflicting magnet info hashes"));
        }
        *slot = Some(hash);
    }
    if result.v1.is_none() && result.v2.is_none() {
        return Err(TorrentError("missing supported magnet info hash"));
    }
    Ok(result)
}
fn hex(s: &str, size: usize) -> Option<String> {
    (s.len() == size && s.bytes().all(|b| b.is_ascii_hexdigit())).then(|| s.to_ascii_lowercase())
}

#[derive(Debug)]
enum Value<'a> {
    Int(i64),
    Bytes(&'a [u8]),
    List(Vec<Node<'a>>),
    Dict(Dict<'a>),
}
#[derive(Debug)]
struct Node<'a> {
    value: Value<'a>,
    raw: &'a [u8],
}
impl<'a> Node<'a> {
    fn dict(&self) -> Result<&Dict<'a>> {
        match &self.value {
            Value::Dict(v) => Ok(v),
            _ => Err(TorrentError("expected dictionary")),
        }
    }
    fn bytes(&self) -> Result<&'a [u8]> {
        match self.value {
            Value::Bytes(v) => Ok(v),
            _ => Err(TorrentError("expected byte string")),
        }
    }
    fn positive_or_zero(&self) -> Result<u64> {
        match self.value {
            Value::Int(v) => u64::try_from(v).map_err(|_| TorrentError("negative integer")),
            _ => Err(TorrentError("expected integer")),
        }
    }
    fn list(&self) -> Result<&[Node<'a>]> {
        match &self.value {
            Value::List(v) => Ok(v),
            _ => Err(TorrentError("expected list")),
        }
    }
}
fn get<'a, 'b>(dict: &'b Dict<'a>, key: &[u8]) -> Option<&'b Node<'a>> {
    dict.binary_search_by(|(k, _)| k.cmp(&key)).ok().map(|i| &dict[i].1)
}
fn need<'a, 'b>(dict: &'b Dict<'a>, key: &[u8]) -> Result<&'b Node<'a>> {
    get(dict, key).ok_or(TorrentError("missing required torrent field"))
}

struct Parser<'a> {
    bytes: &'a [u8],
    position: usize,
    budget: usize,
}
impl<'a> Parser<'a> {
    fn current(&self) -> Result<u8> {
        self.bytes.get(self.position).copied().ok_or(TorrentError("truncated bencode"))
    }
    fn consume_budget(&mut self) -> Result<()> {
        self.budget = self.budget.checked_sub(1).ok_or(TorrentError("too many bencode nodes"))?;
        Ok(())
    }
    fn until(&mut self, delim: u8, limit: usize) -> Result<&'a [u8]> {
        let start = self.position;
        while self.current()? != delim {
            self.position += 1;
            if self.position - start > limit {
                return Err(TorrentError("bencode numeric token too long"));
            }
        }
        let raw = &self.bytes[start..self.position];
        self.position += 1;
        Ok(raw)
    }
    fn string(&mut self) -> Result<&'a [u8]> {
        let len = self.until(b':', 7)?;
        if len.is_empty() || !len.iter().all(u8::is_ascii_digit) || (len.len() > 1 && len[0] == b'0') {
            return Err(TorrentError("invalid bencode string length"));
        }
        let count = len.iter().fold(0usize, |acc, c| acc * 10 + usize::from(c - b'0'));
        let end = self.position + count; // count has at most seven decimal digits
        let res = self.bytes.get(self.position..end).ok_or(TorrentError("truncated bencode string"))?;
        self.position = end;
        Ok(res)
    }
    fn node(&mut self, depth: usize) -> Result<Node<'a>> {
        if depth > MAX_DEPTH {
            return Err(TorrentError("bencode nesting exceeds limit"));
        }
        self.consume_budget()?;
        let start = self.position;
        let value = match self.current()? {
            b'0'..=b'9' => Value::Bytes(self.string()?),
            b'i' => {
                self.position += 1;
                let raw = self.until(b'e', 20)?;
                let digits = raw.strip_prefix(b"-").unwrap_or(raw);
                if digits.is_empty() || !digits.iter().all(u8::is_ascii_digit)
                    || (digits.len() > 1 && digits[0] == b'0') || raw == b"-0"
                {
                    return Err(TorrentError("noncanonical bencode integer"));
                }
                let n = std::str::from_utf8(raw).ok().and_then(|s| s.parse().ok())
                    .ok_or(TorrentError("bencode integer outside supported range"))?;
                Value::Int(n)
            }
            b'l' => {
                self.position += 1;
                let mut items = Vec::new();
                while self.current()? != b'e' {
                    items.push(self.node(depth + 1)?);
                }
                self.position += 1;
                Value::List(items)
            }
            b'd' => {
                self.position += 1;
                let mut items = Dict::new();
                while self.current()? != b'e' {
                    self.consume_budget()?;
                    let key = self.string()?;
                    if items.last().is_some_and(|(prev, _)| *prev >= key) {
                        return Err(TorrentError("unsorted or duplicate dictionary key"));
                    }
                    items.push((key, self.node(depth + 1)?));
                }
                self.position += 1;
                Value::Dict(items)
            }
            _ => return Err(TorrentError("invalid bencode token")),
        };
        Ok(Node { value, raw: &self.bytes[start..self.position] })
    }
}

fn component(raw: &[u8]) -> Result<&str> {
    let name = std::str::from_utf8(raw).map_err(|_| TorrentError("non-UTF-8 path component"))?;
    let base = name.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let dos_device = matches!(base.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || ["COM", "LPT"].iter().any(|prefix| {
            base.strip_prefix(*prefix).is_some_and(|s| matches!(s, "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
        });
    if raw.is_empty() || raw.len() > 255 || name.trim() != name || name.ends_with('.') || dos_device
        || name.chars().any(|c| c.is_control()
            || matches!(c, '/' | '\\' | ':' | '<' | '>' | '"' | '|' | '?' | '*' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'))
    {
        return Err(TorrentError("unsafe torrent path component"));
    }
    Ok(name)
}

#[derive(Debug, Eq, PartialEq)]
struct Entry {
    path: String,
    length: u64,
    padding: bool,
    root: Option<[u8; 32]>,
}
fn path(items: &[Node<'_>]) -> Result<String> {
    if items.is_empty() || items.len() > MAX_DEPTH {
        return Err(TorrentError("invalid torrent file path depth"));
    }
    let parts = items.iter().map(|n| component(n.bytes()?)).collect::<Result<Vec<_>>>()?;
    join(&parts)
}
fn join(parts: &[&str]) -> Result<String> {
    let out = parts.join("/");
    if out.len() > MAX_PATH_BYTES {
        return Err(TorrentError("torrent file path too long"));
    }
    Ok(out)
}
fn attrs(d: &Dict<'_>) -> Result<bool> {
    let data = get(d, b"attr").map(Node::bytes).transpose()?.unwrap_or_default();
    if data.contains(&b'l') || get(d, b"symlink path").is_some() {
        return Err(TorrentError("symlinks are not allowed"));
    }
    Ok(data.contains(&b'p'))
}
fn name(d: &Dict<'_>) -> Result<String> {
    let main = component(need(d, b"name")?.bytes()?)?;
    if let Some(alt) = get(d, b"name.utf-8") {
        if component(alt.bytes()?)? != main {
            return Err(TorrentError("conflicting torrent names"));
        }
    }
    Ok(main.to_owned())
}
fn sum_entries(entries: &[Entry]) -> Result<u64> {
    entries.iter().try_fold(0u64, |total, f| {
        total.checked_add(f.length).filter(|n| *n <= i64::MAX as u64)
            .ok_or(TorrentError("torrent byte count exceeds supported range"))
    })
}
fn validate_paths(entries: &[Entry]) -> Result<()> {
    // Include parent directories to catch collisions under case-insensitive filesystems.
    let mut nodes = BTreeMap::<String, (&str, bool)>::new();
    for f in entries {
        if f.padding {
            continue;
        }
        let mut parts = f.path.match_indices('/').map(|(i, _)| (&f.path[..i], false))
            .chain(std::iter::once((f.path.as_str(), true)));
        parts.try_for_each(|(label, is_file)| {
            let key = label.to_lowercase();
            if let Some((prev, prev_file)) = nodes.get(&key) {
                if prev != &label || *prev_file || is_file {
                    return Err(TorrentError("conflicting or duplicate torrent paths"));
                }
            } else {
                nodes.insert(key, (label, is_file));
            }
            Ok(())
        })?;
    }
    Ok(())
}
fn v1_files(info: &Dict<'_>, name: &str, piece: u64) -> Result<Vec<Entry>> {
    let rows = match (get(info, b"length"), get(info, b"files")) {
        (Some(len), None) if !attrs(info)? => vec![Entry {
            path: name.to_owned(), length: len.positive_or_zero()?, padding: false, root: None,
        }],
        (None, Some(files)) => {
            let files = files.list()?;
            if files.is_empty() || files.len() > MAX_FILES {
                return Err(TorrentError("invalid torrent file count"));
            }
            files.iter().map(|f| {
                let d = f.dict()?;
                let p = path(need(d, b"path")?.list()?)?;
                if let Some(alt) = get(d, b"path.utf-8") {
                    if path(alt.list()?)? != p {
                        return Err(TorrentError("conflicting torrent paths"));
                    }
                }
                let padding = attrs(d)?;
                if padding && !p.starts_with(".pad/") {
                    return Err(TorrentError("padding file must use the reserved .pad directory"));
                }
                Ok(Entry { path: p, length: need(d, b"length")?.positive_or_zero()?, padding, root: None })
            }).collect::<Result<_>>()?
        }
        _ => return Err(TorrentError("expected exactly one v1 file layout")),
    };
    validate_paths(&rows)?;
    let bytes = sum_entries(&rows)?;
    let hashes = need(info, b"pieces")?.bytes()?;
    if hashes.len() % 20 != 0 || (hashes.len() / 20) as u64 != bytes.div_ceil(piece) {
        return Err(TorrentError("v1 piece count does not match byte length"));
    }
    Ok(rows)
}

fn v2_walk<'a>(
    node: &Node<'a>, parents: &mut Vec<&'a str>, out: &mut Vec<Entry>,
) -> Result<()> {
    let dict = node.dict()?;
    if dict.is_empty() {
        return Err(TorrentError("empty v2 file tree branch"));
    }
    if let Some(leaf) = get(dict, b"") {
        if parents.is_empty() || dict.len() != 1 || out.len() >= MAX_FILES {
            return Err(TorrentError("invalid v2 file tree leaf"));
        }
        let d = leaf.dict()?;
        if attrs(d)? {
            return Err(TorrentError("explicit padding in the v2 file tree"));
        }
        let length = need(d, b"length")?.positive_or_zero()?;
        let root = match (length, get(d, b"pieces root")) {
            (0, None) => None,
            (0, Some(_)) | (_, None) => return Err(TorrentError("invalid v2 pieces root presence")),
            (_, Some(node)) => Some(node.bytes()?.try_into().map_err(|_| TorrentError("invalid v2 pieces root length"))?),
        };
        out.push(Entry { path: join(parents)?, length, padding: false, root });
    } else {
        for (key, child) in dict {
            parents.push(component(key)?);
            v2_walk(child, parents, out)?;
            parents.pop();
        }
    }
    Ok(())
}

fn sha_pair(a: &[u8; 32], b: &[u8; 32]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(a);
    h.update(b);
    h.finalize().into()
}

fn v2_layers(layers: &Dict<'_>, entries: &[Entry], piece: u64) -> Result<()> {
    let mut expected = BTreeMap::<[u8; 32], u64>::new();
    for f in entries {
        if f.length > piece {
            let root = f.root.ok_or(TorrentError("missing v2 file root"))?;
            let count = f.length.div_ceil(piece);
            if expected.insert(root, count).is_some_and(|old| old != count) {
                return Err(TorrentError("inconsistent piece layer count for v2 root"));
            }
        }
    }
    if expected.len() != layers.len() {
        return Err(TorrentError("missing or unexpected v2 piece layer"));
    }
    let mut pad = [0u8; 32]; // present at the 16KiB block layer
    for _ in 0..(piece / BLOCK).trailing_zeros() {
        pad = sha_pair(&pad, &pad);
    }
    for (key, val) in layers {
        let root: [u8; 32] = (*key).try_into().map_err(|_| TorrentError("invalid v2 piece layer key"))?;
        let count = expected.get(&root).ok_or(TorrentError("unexpected v2 piece layer key"))?;
        let raw = val.bytes()?;
        if raw.len() % 32 != 0 || (raw.len() / 32) as u64 != *count {
            return Err(TorrentError("v2 piece layer size does not match file bytes"));
        }
        let mut level: Vec<[u8; 32]> = raw.chunks_exact(32)
            .map(|b| b.try_into().expect("chunk is exactly 32 bytes")).collect();
        level.resize(level.len().next_power_of_two(), pad);
        while level.len() > 1 {
            for i in 0..level.len() / 2 {
                level[i] = sha_pair(&level[2 * i], &level[2 * i + 1]);
            }
            level.truncate(level.len() / 2);
        }
        if level.first() != Some(&root) {
            return Err(TorrentError("v2 piece layer does not match Merkle root"));
        }
    }
    Ok(())
}

fn validate_hybrid(v1: &[Entry], v2: &[Entry], piece: u64) -> Result<()> {
    let mut observed = Vec::new();
    let mut offset = 0u64;
    let mut padding_pending = false;
    for item in v1 {
        let remainder = offset % piece;
        if item.padding {
            if remainder == 0 || item.length != piece - remainder || padding_pending {
                return Err(TorrentError("hybrid padding must fill exactly one alignment gap"));
            }
            padding_pending = true;
        } else {
            if item.length > 0 && remainder != 0 {
                return Err(TorrentError("hybrid files are not piece aligned"));
            }
            if item.length > 0 {
                padding_pending = false;
            }
            observed.push((item.path.as_str(), item.length));
        }
        offset = offset.checked_add(item.length).ok_or(TorrentError("hybrid length overflow"))?;
    }
    if observed.into_iter().ne(v2.iter().map(|f| (f.path.as_str(), f.length))) {
        return Err(TorrentError("v1 and v2 file layouts differ"));
    }
    Ok(())
}

/// Parse .torrent metadata and validate exact encoded info hashes, structural safety and v2 layers.
pub fn parse_metainfo(bytes: &[u8]) -> Result<Metainfo> {
    if bytes.is_empty() || bytes.len() > MAX_METAINFO_BYTES {
        return Err(TorrentError("torrent metadata size exceeds limit"));
    }
    let mut parser = Parser { bytes, position: 0, budget: MAX_NODES };
    let outer = parser.node(0)?;
    if parser.position != bytes.len() {
        return Err(TorrentError("trailing torrent metadata bytes"));
    }
    let top = outer.dict()?;
    let inode = need(top, b"info")?;
    let info = inode.dict()?;
    let v2 = match get(info, b"meta version").map(Node::positive_or_zero).transpose()? {
        None => false,
        Some(2) => true,
        _ => return Err(TorrentError("unsupported torrent metadata version")),
    };
    if !v2 && (get(info, b"file tree").is_some() || get(top, b"piece layers").is_some()) {
        return Err(TorrentError("v2 metadata requires a supported metadata version"));
    }
    if get(info, b"private").map(Node::positive_or_zero).transpose()?.unwrap_or(0) != 0 {
        return Err(TorrentError("private torrents are not accepted"));
    }
    let name = name(info)?;
    let piece_length = need(info, b"piece length")?.positive_or_zero()?;
    if piece_length == 0 || piece_length > (1 << 30) || (v2 && (piece_length < BLOCK || !piece_length.is_power_of_two())) {
        return Err(TorrentError("invalid torrent piece length"));
    }
    let v1 = !v2 || [b"pieces".as_slice(), b"files", b"length"].iter().any(|key| get(info, key).is_some());
    let legacy = if v1 { Some(v1_files(info, &name, piece_length)?) } else { None };
    let mut clean = b"d4:info".to_vec();
    clean.extend_from_slice(inode.raw);
    let entries = if v2 {
        let mut rows = Vec::new();
        v2_walk(need(info, b"file tree")?, &mut Vec::new(), &mut rows)?;
        validate_paths(&rows)?;
        let layers = need(top, b"piece layers")?;
        v2_layers(layers.dict()?, &rows, piece_length)?;
        if let Some(v1) = legacy.as_deref() {
            validate_hybrid(v1, &rows, piece_length)?;
        }
        clean.extend_from_slice(b"12:piece layers");
        clean.extend_from_slice(layers.raw);
        rows
    } else {
        legacy.ok_or(TorrentError("missing v1 layout"))?
    };
    clean.push(b'e');
    let payload = entries.into_iter().filter(|f| !f.padding).collect::<Vec<_>>();
    let total_bytes = sum_entries(&payload)?;
    if payload.is_empty() || total_bytes == 0 {
        return Err(TorrentError("torrent has no nonempty payload"));
    }
    let hashes = InfoHashes {
        v1: v1.then(|| HEXLOWER.encode(&Sha1::digest(inode.raw))),
        v2: v2.then(|| HEXLOWER.encode(&Sha256::digest(inode.raw))),
    };
    Ok(Metainfo {
        name, hashes, total_bytes, piece_length, sanitized_bytes: clean,
        files: payload.into_iter().map(|e| File {
            path: e.path, length: e.length, pieces_root: e.root.map(|r| HEXLOWER.encode(&r)),
        }).collect(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::borrow::Cow;

    fn bx(raw: &[u8]) -> Vec<u8> {
        [format!("{}:", raw.len()).as_bytes(), raw].concat()
    }
    fn bi(value: u64) -> Vec<u8> {
        format!("i{value}e").into_bytes()
    }
    fn bd<'a>(pairs: impl IntoIterator<Item = (&'a [u8], Vec<u8>)>) -> Vec<u8> {
        let pairs: BTreeMap<_, _> = pairs.into_iter().collect();
        let mut out = b"d".to_vec();
        for (k, v) in pairs {
            out.extend(bx(k));
            out.extend(v);
        }
        out.push(b'e');
        out
    }
    fn bl(items: impl IntoIterator<Item = Vec<u8>>) -> Vec<u8> {
        let mut out = b"l".to_vec();
        for item in items {
            out.extend(item);
        }
        out.push(b'e');
        out
    }
    fn v2_leaf(bytes: u64, root: Option<&[u8; 32]>) -> Vec<u8> {
        let mut keys = vec![(b"length".as_slice(), bi(bytes))];
        if let Some(root) = root {
            keys.push((b"pieces root".as_slice(), bx(root)));
        }
        bd([(b"".as_slice(), bd(keys))])
    }
    fn v1_torrent(name: &[u8]) -> Vec<u8> {
        let info = bd([
            (b"length".as_slice(), bi(8)),
            (b"name", bx(name)),
            (b"piece length", bi(BLOCK)),
            (b"pieces", bx(&[0x42; 20])),
        ]);
        // Malicious external hints must not be echoed to clients or resolved by the parser.
        bd([
            (b"announce".as_slice(), bx(b"https://tracker.example.invalid/announce")),
            (b"info", info),
            (b"url-list", bl([bx(b"https://other.example.invalid/file")])),
        ])
    }

    #[test]
    fn v1_hashes_exact_info_and_removes_top_level_hints() {
        let meta = parse_metainfo(&v1_torrent(b"model.bin")).unwrap();
        assert_eq!(meta.hashes.v1.as_deref(), Some("cf271021a9cf58862768c6a8db693b0f3546936f"));
        assert_eq!(meta.hashes.v2, None);
        assert_eq!(meta.files[0].path, "model.bin");
        assert_eq!(meta.total_bytes, 8);
        assert_eq!(meta.files[0].pieces_root, None);
        assert!(meta.sanitized_bytes.starts_with(b"d4:infod"));
        assert!(!String::from_utf8_lossy(&meta.sanitized_bytes).contains("invalid"));
        assert_eq!(parse_metainfo(&meta.sanitized_bytes).unwrap(), meta);
    }

    #[test]
    fn v2_honors_merkle_layer_shape_and_padding() {
        let hashes = [[1_u8; 32], [2_u8; 32], [3_u8; 32]];
        let pad = sha_pair(&[0; 32], &[0; 32]);
        let root = sha_pair(&sha_pair(&hashes[0], &hashes[1]), &sha_pair(&hashes[2], &pad));
        let tree = bd([(b"model.safetensors".as_slice(), v2_leaf(BLOCK * 4 + 1, Some(&root)))]);
        let info = bd([
            (b"file tree".as_slice(), tree),
            (b"meta version", bi(2)),
            (b"name", bx(b"model.safetensors")),
            (b"piece length", bi(BLOCK * 2)),
        ]);
        let check = |payload: Cow<'_, [u8]>| {
            let layers = bd([(root.as_slice(), bx(&payload))]);
            parse_metainfo(&bd([(b"info".as_slice(), info.clone()), (b"piece layers", layers)]))
        };
        let bytes = hashes.concat();
        let meta = check(Cow::Borrowed(&bytes)).unwrap();
        assert!(meta.hashes.v1.is_none());
        assert_eq!(meta.hashes.v2, Some(HEXLOWER.encode(&Sha256::digest(&info))));
        assert_eq!(meta.files[0].pieces_root.as_deref(), Some(HEXLOWER.encode(&root).as_str()));
        let mut corrupt = bytes.clone();
        corrupt[0] ^= 0x01;
        assert_eq!(check(Cow::Owned(corrupt)), Err(TorrentError("v2 piece layer does not match Merkle root")));
        assert_eq!(check(Cow::Borrowed(&bytes[..64])), Err(TorrentError("v2 piece layer size does not match file bytes")));
    }

    fn hybrid(pad: u64, second_name: &[u8]) -> Vec<u8> {
        let mk = |name: &[u8], len, is_padding| {
            let p = if is_padding { bl([bx(b".pad"), bx(name)]) } else { bl([bx(name)]) };
            let mut kv = vec![(b"length".as_slice(), bi(len)), (b"path", p)];
            if is_padding {
                kv.push((b"attr", bx(b"p")));
            }
            bd(kv)
        };
        let info = bd([
            (b"file tree".as_slice(), bd([
                (b"a".as_slice(), v2_leaf(1, Some(&[1; 32]))),
                (b"b", v2_leaf(1, Some(&[2; 32]))),
            ])),
            (b"files", bl([mk(b"a", 1, false), mk(b"unit", pad, true), mk(second_name, 1, false)])),
            (b"meta version", bi(2)),
            (b"name", bx(b"model")),
            (b"piece length", bi(BLOCK)),
            (b"pieces", bx(&[1; 40])),
        ]);
        bd([(b"info".as_slice(), info), (b"piece layers", bd([]))])
    }

    #[test]
    fn hybrid_accepts_both_hashes_and_excludes_padding() {
        let a = parse_metainfo(&hybrid(BLOCK - 1, b"b")).unwrap();
        assert_eq!(a.total_bytes, 2);
        assert_eq!(a.files.len(), 2);
        assert!(a.hashes.v1.is_some());
        assert!(a.hashes.v2.is_some());
        assert_eq!(parse_magnet(&a.hashes.magnet_uri()).unwrap(), a.hashes);
        let partial = InfoHashes { v1: a.hashes.v1.clone(), v2: None };
        assert!(a.hashes.matches_claim(&partial));
        assert!(!partial.matches_claim(&a.hashes));
        assert_eq!(
            parse_metainfo(&hybrid(BLOCK - 2, b"b")),
            Err(TorrentError("v1 piece count does not match byte length"))
        );
        assert_eq!(
            parse_metainfo(&hybrid(BLOCK, b"b")),
            Err(TorrentError("hybrid padding must fill exactly one alignment gap"))
        );
        assert_eq!(
            parse_metainfo(&hybrid(BLOCK - 1, b"c")),
            Err(TorrentError("v1 and v2 file layouts differ"))
        );
    }

    #[test]
    fn magnet_normalizes_base32_and_ignores_url_hints() {
        let mut raw = [0; 20];
        for (idx, byte) in raw.iter_mut().enumerate() {
            *byte = idx as u8;
        }
        let uri = format!(
            "magnet:?xt=urn%3Abtih%3A{}&tr=https%3A%2F%2Ftracker.example.invalid&dn=model",
            BASE32_NOPAD.encode(&raw).to_ascii_lowercase(),
        );
        let a = parse_magnet(&uri).unwrap();
        assert_eq!(a.magnet_uri(), format!("magnet:?xt=urn:btih:{}", HEXLOWER.encode(&raw)));
        assert!(parse_magnet(&format!("{uri}&xt=urn:btih:{}", "2f".repeat(20))).is_err());
        assert!(parse_magnet(&format!("magnet:?xt=urn:btmh:1114{}", "0f".repeat(20))).is_err());
        assert!(parse_magnet(&format!("magnet:?xt=urn:btmh:1220{}", "F0".repeat(32))).is_ok());
    }

    #[test]
    fn rejects_bad_input_early() {
        for bad in [b"..".as_slice(), b"bad\\name", b"bad/name", b" CON", b"CON.txt", b"x\0y", b"abc.", b"\xff"] {
            assert!(parse_metainfo(&v1_torrent(bad)).is_err());
        }
        for bad in [b"d4:infod4:name1:x4:name1:yee".as_slice(), b"d4:infod4:name01:xee", b"d4:infod4:namei-0eee", b"d1:z0:1:a0:e"] {
            assert!(parse_metainfo(bad).is_err());
        }
        let size = vec![b'a'; MAX_METAINFO_BYTES + 1];
        assert!(parse_metainfo(&size).is_err());
        let deep = [vec![b'l'; MAX_DEPTH + 2], vec![b'e'; MAX_DEPTH + 2]].concat();
        assert!(parse_metainfo(&deep).is_err());
        let many = [b"l".to_vec(), b"0:".repeat(MAX_NODES + 1), b"e".to_vec()].concat();
        assert!(parse_metainfo(&many).is_err());
    }
}

/// Parse a bounded HTTP scrape response for the exact requested v1 hash.
pub fn parse_v1_scrape(bytes: &[u8], hash: &[u8;20]) -> Result<(u64,u64)> {
    if bytes.len()>16384 {return Err(TorrentError("scrape reply too large"));}
    let mut parser=Parser{bytes,position:0,budget:256};
    let root=parser.node(0)?;
    if parser.position!=bytes.len(){return Err(TorrentError("trailing scrape bytes"));}
    let row=need(need(root.dict()?,b"files")?.dict()?,hash)?.dict()?;
    Ok((need(row,b"complete")?.positive_or_zero()?, need(row,b"incomplete")?.positive_or_zero()?))
}
