//! Pure-Rust, read-only HDF5 reader for the subset NetCDF-4 files use.
//!
//! Supported: superblock versions 0–3; object headers v1 and v2 with
//! continuation chunks; groups stored as symbol tables (v1 B-tree + local
//! heap), as compact link messages, or densely (fractal heap + v2 B-tree);
//! datasets with compact, contiguous and chunked layouts (layout messages v3
//! with the v1 chunk B-tree, and v4 with single-chunk, implicit and fixed-array
//! indexes); shuffle, deflate and fletcher32 filters; fixed-point, IEEE
//! floating-point, fixed and variable-length string types; compact and dense
//! attributes. Extensible-array and v2 B-tree chunk indexes, soft links,
//! compound types and other filters are reported as unsupported.
//!
//! Everything is decoded from an in-memory byte slice.

use std::collections::HashMap;
use std::io::Read;

pub use crate::netcdf3::AttrValue;

#[derive(Clone, Debug)]
pub enum DType {
    Int {
        size: usize,
        signed: bool,
        little: bool,
    },
    Float {
        size: usize,
        little: bool,
    },
    /// Fixed-length string of `size` bytes.
    String {
        size: usize,
    },
    /// Variable-length string (global heap reference).
    VlenString,
    Other(String),
}

impl DType {
    fn size(&self) -> usize {
        match self {
            DType::Int { size, .. } | DType::Float { size, .. } | DType::String { size } => *size,
            DType::VlenString => 16,
            DType::Other(_) => 0,
        }
    }
}

#[derive(Clone, Debug)]
enum ChunkIndex {
    BTreeV1(u64),
    Single { addr: u64, size: u64 },
    Implicit(u64),
    FixedArray(u64),
    Unsupported(&'static str),
}

#[derive(Clone, Debug)]
enum Layout {
    Compact(Vec<u8>),
    Contiguous {
        addr: u64,
        size: u64,
    },
    Chunked {
        chunk_dims: Vec<u64>,
        index: ChunkIndex,
    },
}

#[derive(Clone, Copy, Debug)]
struct Filter {
    id: u16,
    client: [u32; 4],
}

#[derive(Clone, Debug)]
pub struct Dataset {
    pub path: String,
    pub shape: Vec<u64>,
    pub dtype: DType,
    pub attrs: HashMap<String, AttrValue>,
    layout: Layout,
    filters: Vec<Filter>,
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub path: String,
    pub is_group: bool,
    pub addr: u64,
}

pub struct Hdf5<'a> {
    data: &'a [u8],
    o: usize,
    l: usize,
    root: u64,
}

type R<T> = Result<T, String>;

/// One stored chunk: element offsets, file address, stored size and filter mask.
type ChunkRef = (Vec<u64>, u64, u64, u32);

fn err<T>(m: impl Into<String>) -> R<T> {
    Err(m.into())
}

impl<'a> Hdf5<'a> {
    pub fn is_hdf5(data: &[u8]) -> bool {
        data.len() >= 8 && &data[..8] == b"\x89HDF\r\n\x1a\n"
    }

    pub fn open(data: &'a [u8]) -> R<Self> {
        // The signature may sit at 0, 512, 1024, ... (user block); only offset 0 is common.
        if !Self::is_hdf5(data) {
            return err("not an HDF5 file");
        }
        let version = data[8];
        let mut h = Self {
            data,
            o: 8,
            l: 8,
            root: 0,
        };
        match version {
            0 | 1 => {
                h.o = data[13] as usize;
                h.l = data[14] as usize;
                let mut p = 24;
                if version == 1 {
                    p += 4;
                }
                p += 4 * h.o; // base, free-space, eof, driver
                              // Root group symbol table entry: name offset, object header address.
                p += h.o;
                h.root = h.addr_at(p)?;
            }
            2 | 3 => {
                h.o = data[9] as usize;
                h.l = data[10] as usize;
                let p = 12 + 3 * h.o;
                h.root = h.addr_at(p)?;
            }
            v => return err(format!("unsupported HDF5 superblock version {v}")),
        }
        if !matches!(h.o, 2 | 4 | 8) || !matches!(h.l, 2 | 4 | 8) {
            return err("unsupported HDF5 offset or length size");
        }
        Ok(h)
    }

    // ------------------------------------------------------------ primitives

    fn bytes(&self, p: usize, n: usize) -> R<&'a [u8]> {
        if p.checked_add(n).is_none_or(|e| e > self.data.len()) {
            return err(format!("HDF5 read past end of file at {p}+{n}"));
        }
        Ok(&self.data[p..p + n])
    }
    fn uint(&self, p: usize, n: usize) -> R<u64> {
        let b = self.bytes(p, n)?;
        let mut v = 0u64;
        for (i, x) in b.iter().enumerate().take(8) {
            v |= (*x as u64) << (8 * i);
        }
        Ok(v)
    }
    fn addr_at(&self, p: usize) -> R<u64> {
        self.uint(p, self.o)
    }
    fn len_at(&self, p: usize) -> R<u64> {
        self.uint(p, self.l)
    }
    fn undef(&self, a: u64) -> bool {
        a == u64::MAX
            || (self.o == 4 && a == u32::MAX as u64)
            || (self.o == 2 && a == u16::MAX as u64)
    }

    // ------------------------------------------------------------ object headers

    /// All messages of an object header: (type, flags, data).
    fn messages(&self, addr: u64) -> R<Vec<(u16, u8, &'a [u8])>> {
        let p = addr as usize;
        let mut out = Vec::new();
        if self.bytes(p, 4)? == b"OHDR" {
            self.messages_v2(p, &mut out)?;
        } else {
            self.messages_v1(p, &mut out)?;
        }
        Ok(out)
    }

    fn messages_v1(&self, p: usize, out: &mut Vec<(u16, u8, &'a [u8])>) -> R<()> {
        if self.data.get(p) != Some(&1) {
            return err(format!("unknown object header version at {p}"));
        }
        let nmsg = self.uint(p + 2, 2)? as usize;
        let size = self.uint(p + 8, 4)? as usize;
        // Header is 16 bytes (12 + 4 alignment padding); messages follow.
        let mut chunks = vec![(p + 16, size)];
        let mut count = 0;
        while let Some((start, len)) = chunks.pop() {
            let mut q = start;
            while q + 8 <= start + len && count < nmsg {
                let ty = self.uint(q, 2)? as u16;
                let sz = self.uint(q + 2, 2)? as usize;
                let flags = self.data[q + 4];
                let data = self.bytes(q + 8, sz)?;
                q += 8 + sz;
                count += 1;
                if ty == 0x10 {
                    let a = self.addr_at(0)?; // placeholder to keep types; replaced below
                    let _ = a;
                    let caddr = self.uint_from(data, 0, self.o)? as usize;
                    let clen = self.uint_from(data, self.o, self.l)? as usize;
                    chunks.push((caddr, clen));
                } else {
                    out.push((ty, flags, data));
                }
            }
        }
        Ok(())
    }

    fn uint_from(&self, b: &[u8], p: usize, n: usize) -> R<u64> {
        if p + n > b.len() {
            return err("HDF5 message truncated");
        }
        let mut v = 0u64;
        for i in 0..n.min(8) {
            v |= (b[p + i] as u64) << (8 * i);
        }
        Ok(v)
    }

    fn messages_v2(&self, p: usize, out: &mut Vec<(u16, u8, &'a [u8])>) -> R<()> {
        let flags = self.data[p + 5];
        let mut q = p + 6;
        if flags & 0x20 != 0 {
            q += 16;
        }
        if flags & 0x10 != 0 {
            q += 4;
        }
        let size_len = 1usize << (flags & 3);
        let chunk_size = self.uint(q, size_len)? as usize;
        q += size_len;
        let track_order = flags & 0x04 != 0;
        let mut chunks = vec![(q, chunk_size)];
        while let Some((start, len)) = chunks.pop() {
            let mut r = start;
            let end = start + len; // checksum follows the chunk data
            while r + 4 <= end {
                let ty = self.data[r] as u16;
                let sz = self.uint(r + 1, 2)? as usize;
                let mflags = self.data[r + 3];
                r += 4;
                if track_order {
                    r += 2;
                }
                if r + sz > end {
                    break;
                }
                let data = self.bytes(r, sz)?;
                r += sz;
                if ty == 0 {
                    continue;
                }
                if ty == 0x10 {
                    let caddr = self.uint_from(data, 0, self.o)? as usize;
                    let clen = self.uint_from(data, self.o, self.l)? as usize;
                    if self.bytes(caddr, 4)? != b"OCHK" {
                        return err("bad HDF5 continuation chunk");
                    }
                    chunks.push((caddr + 4, clen - 8));
                } else {
                    out.push((ty, mflags, data));
                }
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------ groups

    /// Children of a group object header: (name, address).
    fn children(&self, addr: u64) -> R<Vec<(String, u64)>> {
        let msgs = self.messages(addr)?;
        let mut out = Vec::new();
        for (ty, _, d) in &msgs {
            match ty {
                0x11 => {
                    let btree = self.uint_from(d, 0, self.o)?;
                    let heap = self.uint_from(d, self.o, self.o)?;
                    self.symbol_table(btree, heap, &mut out)?;
                }
                0x06 => {
                    if let Some(l) = self.parse_link(d)? {
                        out.push(l);
                    }
                }
                0x02 => {
                    let flags = d[1];
                    let mut p = 2;
                    if flags & 1 != 0 {
                        p += 8;
                    }
                    let heap = self.uint_from(d, p, self.o)?;
                    let name_index = self.uint_from(d, p + self.o, self.o)?;
                    if !self.undef(heap) && !self.undef(name_index) {
                        for obj in self.btree_v2_records(name_index, heap)? {
                            if let Some(l) = self.parse_link(&obj)? {
                                out.push(l);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    }

    fn parse_link(&self, d: &[u8]) -> R<Option<(String, u64)>> {
        if d.first() != Some(&1) {
            return err("unsupported link message version");
        }
        let flags = d[1];
        let mut p = 2;
        let mut ltype = 0u8;
        if flags & 0x08 != 0 {
            ltype = d[p];
            p += 1;
        }
        if flags & 0x04 != 0 {
            p += 8;
        }
        if flags & 0x10 != 0 {
            p += 1;
        }
        let nlen_size = 1usize << (flags & 3);
        let nlen = self.uint_from(d, p, nlen_size)? as usize;
        p += nlen_size;
        let name = String::from_utf8_lossy(&d[p..p + nlen]).into_owned();
        p += nlen;
        if ltype != 0 {
            return Ok(None); // soft and external links are not followed
        }
        Ok(Some((name, self.uint_from(d, p, self.o)?)))
    }

    fn symbol_table(&self, btree: u64, heap: u64, out: &mut Vec<(String, u64)>) -> R<()> {
        // Local heap for names.
        let hp = heap as usize;
        if self.bytes(hp, 4)? != b"HEAP" {
            return err("bad HDF5 local heap");
        }
        let data_addr = self.addr_at(hp + 8 + 2 * self.l)? as usize;
        let name_at = |off: u64| -> R<String> {
            let s = data_addr + off as usize;
            let end = self.data[s..]
                .iter()
                .position(|&b| b == 0)
                .map(|n| s + n)
                .unwrap_or(self.data.len());
            Ok(String::from_utf8_lossy(&self.data[s..end]).into_owned())
        };
        let mut stack = vec![btree];
        while let Some(node) = stack.pop() {
            let np = node as usize;
            if self.bytes(np, 4)? != b"TREE" {
                return err("bad HDF5 v1 B-tree");
            }
            let level = self.data[np + 5];
            let used = self.uint(np + 6, 2)? as usize;
            let mut p = np + 8 + 2 * self.o; // after left/right siblings
            for _ in 0..used {
                p += self.l; // key
                let child = self.addr_at(p)?;
                p += self.o;
                if level > 0 {
                    stack.push(child);
                } else {
                    let sp = child as usize;
                    if self.bytes(sp, 4)? != b"SNOD" {
                        return err("bad HDF5 symbol table node");
                    }
                    let nsym = self.uint(sp + 6, 2)? as usize;
                    let mut e = sp + 8;
                    for _ in 0..nsym {
                        let name_off = self.addr_at(e)?;
                        let ohdr = self.addr_at(e + self.o)?;
                        out.push((name_at(name_off)?, ohdr));
                        e += 2 * self.o + 8 + 16;
                    }
                }
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------ v2 B-tree + fractal heap

    /// Heap objects referenced by every record of a v2 B-tree (types 5 and 8).
    fn btree_v2_records(&self, btree: u64, heap: u64) -> R<Vec<Vec<u8>>> {
        let bp = btree as usize;
        if self.bytes(bp, 4)? != b"BTHD" {
            return err("bad HDF5 v2 B-tree header");
        }
        let ty = self.data[bp + 5];
        let node_size = self.uint(bp + 6, 4)? as usize;
        let rec_size = self.uint(bp + 10, 2)? as usize;
        let depth = self.uint(bp + 12, 2)? as usize;
        let root = self.addr_at(bp + 16)?;
        let root_nrec = self.uint(bp + 16 + self.o, 2)? as usize;
        let fh = FractalHeap::open(self, heap)?;
        let mut ids = Vec::new();
        self.btree_v2_walk(root, root_nrec, depth, node_size, rec_size, ty, &mut ids)?;
        ids.iter().map(|id| fh.read(self, id)).collect()
    }

    #[allow(clippy::too_many_arguments)]
    fn btree_v2_walk(
        &self,
        node: u64,
        nrec: usize,
        depth: usize,
        node_size: usize,
        rec_size: usize,
        ty: u8,
        ids: &mut Vec<Vec<u8>>,
    ) -> R<()> {
        let np = node as usize;
        let sig = self.bytes(np, 4)?;
        let mut p = np + 6;
        let mut children = Vec::new();
        if sig == b"BTLF" {
            for _ in 0..nrec {
                ids.push(self.record_heap_id(self.bytes(p, rec_size)?, ty));
                p += rec_size;
            }
        } else if sig == b"BTIN" {
            // Child pointer: address, number of records (size from the largest
            // possible count below), and total records when depth > 1.
            let max_leaf = (node_size - 10) / rec_size;
            let size_of = |n: usize| -> usize {
                ((usize::BITS - n.leading_zeros()) as usize)
                    .div_ceil(8)
                    .max(1)
            };
            let mut max_nrec = vec![max_leaf];
            let mut tot = vec![max_leaf];
            for d in 1..depth {
                let ptr =
                    self.o + size_of(max_nrec[d - 1]) + if d > 1 { size_of(tot[d - 1]) } else { 0 };
                let m = (node_size - 10 - ptr) / (rec_size + ptr);
                max_nrec.push(m);
                tot.push(m + (m + 1) * tot[d - 1]);
            }
            let child_depth = depth - 1;
            let nrec_size = size_of(max_nrec[child_depth]);
            let tot_size = if child_depth > 0 {
                size_of(tot[child_depth])
            } else {
                0
            };
            let mut recs = Vec::new();
            for _ in 0..nrec {
                recs.push(self.record_heap_id(self.bytes(p, rec_size)?, ty));
                p += rec_size;
            }
            for _ in 0..=nrec {
                let addr = self.addr_at(p)?;
                p += self.o;
                let n = self.uint(p, nrec_size)? as usize;
                p += nrec_size + tot_size;
                children.push((addr, n));
            }
            ids.extend(recs);
        } else {
            return err("bad HDF5 v2 B-tree node");
        }
        for (addr, n) in children {
            self.btree_v2_walk(addr, n, depth - 1, node_size, rec_size, ty, ids)?;
        }
        Ok(())
    }

    fn record_heap_id(&self, rec: &[u8], ty: u8) -> Vec<u8> {
        match ty {
            5 => rec[4..11].to_vec(), // hash(4) + heap id(7)
            8 => rec[0..8].to_vec(),  // heap id(8) + flags + order + hash
            _ => rec[..rec.len().min(8)].to_vec(),
        }
    }

    // ------------------------------------------------------------ attributes

    fn attributes(&self, msgs: &[(u16, u8, &'a [u8])]) -> R<HashMap<String, AttrValue>> {
        let mut out = HashMap::new();
        for (ty, _, d) in msgs {
            match ty {
                0x0C => {
                    if let Some((k, v)) = self.parse_attribute(d)? {
                        out.insert(k, v);
                    }
                }
                0x15 => {
                    let flags = d[1];
                    let mut p = 2;
                    if flags & 1 != 0 {
                        p += 2;
                    }
                    let heap = self.uint_from(d, p, self.o)?;
                    let name_index = self.uint_from(d, p + self.o, self.o)?;
                    if !self.undef(heap) && !self.undef(name_index) {
                        for obj in self.btree_v2_records(name_index, heap)? {
                            if let Some((k, v)) = self.parse_attribute(&obj)? {
                                out.insert(k, v);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    }

    fn parse_attribute(&self, d: &[u8]) -> R<Option<(String, AttrValue)>> {
        let version = d[0];
        let (name_size, dt_size, ds_size, mut p) = match version {
            1 => (
                self.uint_from(d, 2, 2)? as usize,
                self.uint_from(d, 4, 2)? as usize,
                self.uint_from(d, 6, 2)? as usize,
                8,
            ),
            2 => (
                self.uint_from(d, 2, 2)? as usize,
                self.uint_from(d, 4, 2)? as usize,
                self.uint_from(d, 6, 2)? as usize,
                8,
            ),
            3 => (
                self.uint_from(d, 2, 2)? as usize,
                self.uint_from(d, 4, 2)? as usize,
                self.uint_from(d, 6, 2)? as usize,
                9,
            ),
            _ => return Ok(None),
        };
        let pad = |n: usize| if version == 1 { (n + 7) & !7 } else { n };
        let name = String::from_utf8_lossy(&d[p..p + name_size])
            .trim_end_matches('\0')
            .to_owned();
        p += pad(name_size);
        let dtype = self.parse_datatype(&d[p..p + dt_size])?;
        p += pad(dt_size);
        let dims = self.parse_dataspace(&d[p..p + ds_size])?;
        p += pad(ds_size);
        let n: u64 = dims.iter().product::<u64>().max(1);
        let value = match &dtype {
            DType::String { size } => AttrValue::Text(
                String::from_utf8_lossy(&d[p..(p + size).min(d.len())])
                    .trim_end_matches('\0')
                    .to_owned(),
            ),
            DType::VlenString => AttrValue::Text(self.read_vlen_string(&d[p..])?),
            DType::Int { .. } | DType::Float { .. } => AttrValue::Numbers(decode_numbers(
                &dtype,
                &d[p..(p + n as usize * dtype.size()).min(d.len())],
            )),
            DType::Other(_) => return Ok(None),
        };
        Ok(Some((name, value)))
    }

    fn read_vlen_string(&self, id: &[u8]) -> R<String> {
        let len = self.uint_from(id, 0, 4)? as usize;
        let coll = self.uint_from(id, 4, self.o)? as usize;
        let index = self.uint_from(id, 4 + self.o, 4)? as usize;
        if self.bytes(coll, 4)? != b"GCOL" {
            return err("bad HDF5 global heap");
        }
        let total = self.len_at(coll + 8)? as usize;
        let mut p = coll + 8 + self.l;
        while p + 8 + self.l <= coll + total {
            let idx = self.uint(p, 2)? as usize;
            let size = self.len_at(p + 8)? as usize;
            let dp = p + 8 + self.l;
            if idx == index {
                let s = self.bytes(dp, size.min(len.max(size)))?;
                let end = s.iter().position(|&b| b == 0).unwrap_or(s.len());
                return Ok(String::from_utf8_lossy(&s[..end]).into_owned());
            }
            if idx == 0 {
                break;
            }
            p = dp + ((size + 7) & !7);
        }
        err("HDF5 vlen string not found in global heap")
    }

    // ------------------------------------------------------------ datatype / dataspace

    fn parse_datatype(&self, d: &[u8]) -> R<DType> {
        let class = d[0] & 0x0f;
        let bits = [d[1], d[2], d[3]];
        let size = self.uint_from(d, 4, 4)? as usize;
        Ok(match class {
            0 => DType::Int {
                size,
                signed: bits[0] & 0x08 != 0,
                little: bits[0] & 1 == 0,
            },
            1 => DType::Float {
                size,
                little: bits[0] & 1 == 0,
            },
            3 => DType::String { size },
            9 if bits[0] & 0x0f == 1 => DType::VlenString,
            c => DType::Other(format!("class {c}")),
        })
    }

    fn parse_dataspace(&self, d: &[u8]) -> R<Vec<u64>> {
        let version = d[0];
        let rank = d[1] as usize;
        let p = if version == 1 { 8 } else { 4 };
        if version == 2 && d[3] == 0 {
            return Ok(vec![]); // scalar
        }
        let mut dims = Vec::with_capacity(rank);
        for i in 0..rank {
            dims.push(self.uint_from(d, p + i * self.l, self.l)?);
        }
        Ok(dims)
    }

    // ------------------------------------------------------------ datasets

    /// Recursively list the file's groups and datasets.
    pub fn list(&self) -> R<Vec<Entry>> {
        let mut out = Vec::new();
        let mut stack = vec![(String::new(), self.root)];
        let mut seen = std::collections::HashSet::new();
        while let Some((prefix, addr)) = stack.pop() {
            if !seen.insert(addr) {
                continue;
            }
            for (name, child) in self.children(addr)? {
                let path = format!("{prefix}/{name}");
                let msgs = self.messages(child)?;
                let is_group = msgs
                    .iter()
                    .any(|(t, _, _)| matches!(t, 0x11 | 0x02 | 0x06 | 0x0A))
                    && !msgs.iter().any(|(t, _, _)| *t == 0x08);
                out.push(Entry {
                    path: path.clone(),
                    is_group,
                    addr: child,
                });
                if is_group {
                    stack.push((path, child));
                }
            }
        }
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }

    pub fn dataset(&self, path: &str) -> R<Dataset> {
        let e = self
            .list()?
            .into_iter()
            .find(|e| {
                e.path == path || e.path.trim_start_matches('/') == path.trim_start_matches('/')
            })
            .ok_or_else(|| format!("no dataset {path}"))?;
        self.dataset_at(&e.path, e.addr)
    }

    fn dataset_at(&self, path: &str, addr: u64) -> R<Dataset> {
        let msgs = self.messages(addr)?;
        let mut shape = Vec::new();
        let mut dtype = None;
        let mut layout = None;
        let mut filters = Vec::new();
        for (ty, _, d) in &msgs {
            match ty {
                0x01 => shape = self.parse_dataspace(d)?,
                0x03 => dtype = Some(self.parse_datatype(d)?),
                0x08 => layout = Some(self.parse_layout(d)?),
                0x0B => filters = self.parse_filters(d)?,
                _ => {}
            }
        }
        let dtype = dtype.ok_or("dataset without datatype")?;
        let layout = layout.ok_or("dataset without layout")?;
        Ok(Dataset {
            path: path.to_owned(),
            shape,
            dtype,
            attrs: self.attributes(&msgs)?,
            layout,
            filters,
        })
    }

    fn parse_layout(&self, d: &[u8]) -> R<Layout> {
        let version = d[0];
        match version {
            3 | 4 => {
                let class = d[1];
                match class {
                    0 => {
                        let size = self.uint_from(d, 2, 2)? as usize;
                        Ok(Layout::Compact(d[4..4 + size].to_vec()))
                    }
                    1 => Ok(Layout::Contiguous {
                        addr: self.uint_from(d, 2, self.o)?,
                        size: self.uint_from(d, 2 + self.o, self.l)?,
                    }),
                    2 if version == 3 => {
                        let ndims = d[2] as usize; // rank + 1
                        let addr = self.uint_from(d, 3, self.o)?;
                        let mut dims = Vec::new();
                        for i in 0..ndims {
                            dims.push(self.uint_from(d, 3 + self.o + 4 * i, 4)?);
                        }
                        Ok(Layout::Chunked {
                            chunk_dims: dims,
                            index: ChunkIndex::BTreeV1(addr),
                        })
                    }
                    2 => {
                        let flags = d[2];
                        let ndims = d[3] as usize;
                        let enc = d[4] as usize;
                        let mut p = 5;
                        let mut dims = Vec::new();
                        for _ in 0..ndims {
                            dims.push(self.uint_from(d, p, enc)?);
                            p += enc;
                        }
                        let itype = d[p];
                        p += 1;
                        let index = match itype {
                            1 => {
                                let mut size = 0;
                                if flags & 2 != 0 {
                                    size = self.uint_from(d, p, self.l)?;
                                    p += self.l + 4;
                                }
                                ChunkIndex::Single {
                                    addr: self.uint_from(d, p, self.o)?,
                                    size,
                                }
                            }
                            2 => ChunkIndex::Implicit(self.uint_from(d, p, self.o)?),
                            3 => {
                                p += 1;
                                ChunkIndex::FixedArray(self.uint_from(d, p, self.o)?)
                            }
                            4 => ChunkIndex::Unsupported("extensible-array chunk index"),
                            _ => ChunkIndex::Unsupported("v2 B-tree chunk index"),
                        };
                        Ok(Layout::Chunked {
                            chunk_dims: dims,
                            index,
                        })
                    }
                    _ => err("virtual dataset layouts are not supported"),
                }
            }
            1 | 2 => {
                // Old layout message: dimensionality(1), class(1), reserved(5), [address], dims(4 each), [compact size + data]
                let ndims = d[1] as usize;
                let class = d[2];
                let mut p = 8;
                let addr = if class != 0 {
                    let a = self.uint_from(d, p, self.o)?;
                    p += self.o;
                    a
                } else {
                    0
                };
                let mut dims = Vec::new();
                for _ in 0..ndims {
                    dims.push(self.uint_from(d, p, 4)?);
                    p += 4;
                }
                match class {
                    0 => {
                        let size = self.uint_from(d, p, 4)? as usize;
                        Ok(Layout::Compact(d[p + 4..p + 4 + size].to_vec()))
                    }
                    1 => Ok(Layout::Contiguous {
                        addr,
                        size: dims.iter().product(),
                    }),
                    _ => Ok(Layout::Chunked {
                        chunk_dims: dims,
                        index: ChunkIndex::BTreeV1(addr),
                    }),
                }
            }
            v => err(format!("unsupported layout message version {v}")),
        }
    }

    fn parse_filters(&self, d: &[u8]) -> R<Vec<Filter>> {
        let version = d[0];
        let n = d[1] as usize;
        let mut p = if version == 1 { 8 } else { 2 };
        let mut out = Vec::new();
        for _ in 0..n {
            let id = self.uint_from(d, p, 2)? as u16;
            p += 2;
            let mut name_len = 0;
            if version == 1 || id >= 256 {
                name_len = self.uint_from(d, p, 2)? as usize;
                p += 2;
            }
            p += 2; // flags
            let ncv = self.uint_from(d, p, 2)? as usize;
            p += 2;
            if version == 1 {
                p += (name_len + 7) & !7;
            } else {
                p += name_len;
            }
            let mut client = [0u32; 4];
            for (i, c) in client.iter_mut().enumerate() {
                if i < ncv {
                    *c = self.uint_from(d, p + 4 * i, 4)? as u32;
                }
            }
            p += 4 * ncv;
            if version == 1 && ncv % 2 == 1 {
                p += 4;
            }
            out.push(Filter { id, client });
        }
        Ok(out)
    }

    /// Raw little-endian element bytes of a dataset, in row-major order.
    fn raw(&self, ds: &Dataset) -> R<Vec<u8>> {
        let esize = ds.dtype.size();
        let total: usize = ds.shape.iter().product::<u64>() as usize * esize;
        match &ds.layout {
            Layout::Compact(v) => Ok(v.clone()),
            Layout::Contiguous { addr, size } => {
                if self.undef(*addr) {
                    return Ok(vec![0; total]); // never written: fill value (zero)
                }
                Ok(self
                    .bytes(*addr as usize, (*size as usize).min(total))?
                    .to_vec())
            }
            Layout::Chunked { chunk_dims, index } => {
                let rank = ds.shape.len();
                let cdims: Vec<usize> = chunk_dims.iter().take(rank).map(|&c| c as usize).collect();
                let chunk_elems: usize = cdims.iter().product();
                let mut out = vec![0u8; total];
                let chunks = self.chunk_list(ds, index, &cdims)?;
                for (offsets, addr, size, mask) in chunks {
                    let mut bytes = self.bytes(addr as usize, size as usize)?.to_vec();
                    bytes = apply_filters(&ds.filters, mask, bytes, esize)?;
                    if bytes.len() < chunk_elems * esize {
                        return err("HDF5 chunk shorter than expected after filtering");
                    }
                    scatter_chunk(&bytes, &offsets, &cdims, &ds.shape, esize, &mut out);
                }
                Ok(out)
            }
        }
    }

    /// Every allocated chunk: (offsets, address, stored size, filter mask).
    fn chunk_list(&self, ds: &Dataset, index: &ChunkIndex, cdims: &[usize]) -> R<Vec<ChunkRef>> {
        let rank = ds.shape.len();
        let esize = ds.dtype.size() as u64;
        let chunk_bytes = cdims.iter().product::<usize>() as u64 * esize;
        let mut out = Vec::new();
        // Number of chunks along each dimension, row-major enumeration.
        let nchunks: Vec<u64> = (0..rank)
            .map(|i| ds.shape[i].div_ceil(cdims[i] as u64))
            .collect();
        let total_chunks: u64 = nchunks.iter().product();
        let offsets_of = |k: u64| -> Vec<u64> {
            let mut rem = k;
            let mut o = vec![0u64; rank];
            for i in (0..rank).rev() {
                o[i] = (rem % nchunks[i]) * cdims[i] as u64;
                rem /= nchunks[i];
            }
            o
        };
        match index {
            ChunkIndex::BTreeV1(addr) => {
                let mut stack = vec![*addr];
                while let Some(node) = stack.pop() {
                    if self.undef(node) {
                        continue;
                    }
                    let np = node as usize;
                    if self.bytes(np, 4)? != b"TREE" {
                        return err("bad HDF5 chunk B-tree");
                    }
                    let level = self.data[np + 5];
                    let used = self.uint(np + 6, 2)? as usize;
                    let key_size = 8 + 8 * (rank + 1);
                    let mut p = np + 8 + 2 * self.o;
                    for _ in 0..used {
                        let size = self.uint(p, 4)?;
                        let mask = self.uint(p + 4, 4)? as u32;
                        let mut offs = Vec::with_capacity(rank);
                        for i in 0..rank {
                            offs.push(self.uint(p + 8 + 8 * i, 8)?);
                        }
                        p += key_size;
                        let child = self.addr_at(p)?;
                        p += self.o;
                        if level > 0 {
                            stack.push(child);
                        } else {
                            out.push((offs, child, size, mask));
                        }
                    }
                }
            }
            ChunkIndex::Single { addr, size } => {
                let size = if *size == 0 { chunk_bytes } else { *size };
                out.push((vec![0; rank], *addr, size, 0));
            }
            ChunkIndex::Implicit(addr) => {
                for k in 0..total_chunks {
                    out.push((offsets_of(k), addr + k * chunk_bytes, chunk_bytes, 0));
                }
            }
            ChunkIndex::FixedArray(addr) => {
                let hp = *addr as usize;
                if self.bytes(hp, 4)? != b"FAHD" {
                    return err("bad HDF5 fixed array header");
                }
                let client = self.data[hp + 5];
                let entry_size = self.data[hp + 6] as usize;
                let page_bits = self.data[hp + 7] as u32;
                let nentries = self.len_at(hp + 8)? as usize;
                let dblock = self.addr_at(hp + 8 + self.l)? as usize;
                if self.undef(dblock as u64) {
                    return Ok(out);
                }
                if self.bytes(dblock, 4)? != b"FADB" {
                    return err("bad HDF5 fixed array data block");
                }
                let mut p = dblock + 6 + self.o;
                let page_size = 1usize << page_bits;
                let paged = nentries > page_size;
                if paged {
                    let npages = nentries.div_ceil(page_size);
                    p += npages.div_ceil(8); // page bitmap
                    p += 4; // data block checksum precedes the pages
                }
                for k in 0..nentries {
                    if paged && k > 0 && k % page_size == 0 {
                        p += 4; // page checksum
                    }
                    let a = self.addr_at(p)?;
                    let (size, mask) = if client == 1 {
                        let sz_len = entry_size - self.o - 4;
                        (
                            self.uint(p + self.o, sz_len)?,
                            self.uint(p + self.o + sz_len, 4)? as u32,
                        )
                    } else {
                        (chunk_bytes, 0)
                    };
                    p += entry_size;
                    if !self.undef(a) {
                        out.push((offsets_of(k as u64), a, size, mask));
                    }
                }
            }
            ChunkIndex::Unsupported(what) => return err(format!("unsupported HDF5 {what}")),
        }
        Ok(out)
    }

    /// Read a dataset as f64 with `scale_factor`, `add_offset` and
    /// `_FillValue`/`missing_value` applied.
    pub fn read_f64(&self, ds: &Dataset) -> R<Vec<f64>> {
        if let DType::Other(what) = &ds.dtype {
            return err(format!(
                "dataset {}: unsupported datatype ({what})",
                ds.path
            ));
        }
        let raw = self
            .raw(ds)
            .map_err(|e| format!("dataset {}: {e}", ds.path))?;
        let mut vals = decode_numbers(&ds.dtype, &raw);
        let fill = ds
            .attrs
            .get("_FillValue")
            .and_then(AttrValue::as_f64)
            .or_else(|| ds.attrs.get("missing_value").and_then(AttrValue::as_f64));
        let scale = ds
            .attrs
            .get("scale_factor")
            .and_then(AttrValue::as_f64)
            .unwrap_or(1.0);
        let offset = ds
            .attrs
            .get("add_offset")
            .and_then(AttrValue::as_f64)
            .unwrap_or(0.0);
        for x in &mut vals {
            if fill.is_some_and(|f| *x == f) {
                *x = f64::NAN;
            } else {
                *x = *x * scale + offset;
            }
        }
        Ok(vals)
    }

    /// Attributes of the root group.
    pub fn root_attrs(&self) -> R<HashMap<String, AttrValue>> {
        let msgs = self.messages(self.root)?;
        self.attributes(&msgs)
    }
}

fn decode_numbers(dt: &DType, b: &[u8]) -> Vec<f64> {
    let sz = dt.size();
    if sz == 0 {
        return Vec::new();
    }
    b.chunks_exact(sz)
        .map(|c| {
            let mut buf = [0u8; 8];
            match dt {
                DType::Int {
                    size,
                    signed,
                    little,
                } => {
                    if *little {
                        buf[..*size].copy_from_slice(c);
                    } else {
                        for (i, x) in c.iter().rev().enumerate() {
                            buf[i] = *x;
                        }
                    }
                    let u = u64::from_le_bytes(buf);
                    if *signed {
                        let shift = 64 - 8 * *size as u32;
                        (((u << shift) as i64) >> shift) as f64
                    } else {
                        u as f64
                    }
                }
                DType::Float { size, little } => {
                    let mut c8 = c.to_vec();
                    if !*little {
                        c8.reverse();
                    }
                    if *size == 4 {
                        f32::from_le_bytes([c8[0], c8[1], c8[2], c8[3]]) as f64
                    } else {
                        buf[..8].copy_from_slice(&c8[..8]);
                        f64::from_le_bytes(buf)
                    }
                }
                _ => f64::NAN,
            }
        })
        .collect()
}

fn apply_filters(filters: &[Filter], mask: u32, mut bytes: Vec<u8>, esize: usize) -> R<Vec<u8>> {
    // Filters are undone in reverse order of application.
    for (i, f) in filters.iter().enumerate().rev() {
        if mask & (1 << i) != 0 {
            continue; // this filter was skipped when the chunk was written
        }
        bytes = match f.id {
            1 => {
                let mut out = Vec::with_capacity(bytes.len() * 4);
                flate2::read::ZlibDecoder::new(&bytes[..])
                    .read_to_end(&mut out)
                    .map_err(|e| format!("deflate: {e}"))?;
                out
            }
            2 => {
                let n = if f.client[0] > 0 {
                    f.client[0] as usize
                } else {
                    esize
                };
                if n <= 1 || !bytes.len().is_multiple_of(n) {
                    bytes
                } else {
                    let count = bytes.len() / n;
                    let mut out = vec![0u8; bytes.len()];
                    for j in 0..n {
                        for k in 0..count {
                            out[k * n + j] = bytes[j * count + k];
                        }
                    }
                    out
                }
            }
            3 => {
                if bytes.len() >= 4 {
                    bytes.truncate(bytes.len() - 4);
                }
                bytes
            }
            id => return err(format!("unsupported HDF5 filter {id}")),
        };
    }
    Ok(bytes)
}

fn scatter_chunk(
    chunk: &[u8],
    offsets: &[u64],
    cdims: &[usize],
    shape: &[u64],
    esize: usize,
    out: &mut [u8],
) {
    let rank = shape.len();
    if rank == 0 {
        out[..esize.min(chunk.len())].copy_from_slice(&chunk[..esize.min(chunk.len())]);
        return;
    }
    // Iterate over all rows of the chunk except the last dimension, copying runs.
    let inner = cdims[rank - 1];
    let outer: usize = cdims[..rank - 1].iter().product();
    let strides: Vec<usize> = (0..rank)
        .map(|i| shape[i + 1..].iter().product::<u64>() as usize)
        .collect();
    for r in 0..outer {
        let mut rem = r;
        let mut idx = vec![0usize; rank];
        for i in (0..rank - 1).rev() {
            idx[i] = rem % cdims[i];
            rem /= cdims[i];
        }
        let mut inside = true;
        let mut dst = 0usize;
        for i in 0..rank - 1 {
            let g = offsets[i] as usize + idx[i];
            if g >= shape[i] as usize {
                inside = false;
                break;
            }
            dst += g * strides[i];
        }
        if !inside {
            continue;
        }
        let g0 = offsets[rank - 1] as usize;
        let n = inner.min((shape[rank - 1] as usize).saturating_sub(g0));
        if n == 0 {
            continue;
        }
        let src = r * inner * esize;
        let dst = (dst + g0) * esize;
        out[dst..dst + n * esize].copy_from_slice(&chunk[src..src + n * esize]);
    }
}

/// Fractal heap, read-only: managed objects in direct blocks (root direct or
/// indirect with doubling rows) and tiny objects embedded in the heap ID.
struct FractalHeap {
    id_len: usize,
    heap_off_size: usize,
    heap_len_size: usize,
    table_width: usize,
    start_block: u64,
    max_direct: u64,
    root: u64,
    root_rows: usize,
}

impl FractalHeap {
    fn open(h: &Hdf5, addr: u64) -> R<Self> {
        let p = addr as usize;
        if h.bytes(p, 4)? != b"FRHP" {
            return err("bad HDF5 fractal heap header");
        }
        let id_len = h.uint(p + 5, 2)? as usize;
        let filter_len = h.uint(p + 7, 2)? as usize;
        let flags = h.data[p + 9];
        let max_managed = h.uint(p + 10, 4)?;
        // Fixed fields through "number of tiny objects": 14 bytes, two addresses and ten lengths.
        let mut q = p + 14 + 2 * h.o + 10 * h.l;
        let table_width = h.uint(q, 2)? as usize;
        q += 2;
        let start_block = h.len_at(q)?;
        q += h.l;
        let max_direct = h.len_at(q)?;
        q += h.l;
        let max_heap_bits = h.uint(q, 2)? as usize;
        q += 2;
        q += 2; // starting rows in root indirect block
        let root = h.addr_at(q)?;
        q += h.o;
        let root_rows = h.uint(q, 2)? as usize;
        let _ = filter_len;
        let heap_off_size = max_heap_bits.div_ceil(8);
        let bits = |v: u64| ((64 - v.leading_zeros()) as usize).max(1);
        let heap_len_size = bits(max_managed)
            .div_ceil(8)
            .max(1)
            .min(heap_off_size.max(1));
        let _ = flags; // bit 1 (checksummed direct blocks) does not change object addressing
        Ok(Self {
            id_len,
            heap_off_size,
            heap_len_size,
            table_width,
            start_block,
            max_direct,
            root,
            root_rows,
        })
    }

    /// Fetch one object by heap ID.
    fn read(&self, h: &Hdf5, id: &[u8]) -> R<Vec<u8>> {
        let flags = id[0];
        match (flags >> 4) & 3 {
            0 => {
                let off = h.uint_from(id, 1, self.heap_off_size)?;
                let len = h.uint_from(id, 1 + self.heap_off_size, self.heap_len_size)? as usize;
                // Heap offsets count from the start of the direct block, header included.
                let (block_addr, block_off) = self.locate(h, off)?;
                h.bytes(block_addr as usize + block_off as usize, len)
                    .map(|b| b.to_vec())
            }
            1 => {
                // Tiny object: length in the flags (or an extra byte for long IDs).
                let (len, start) = if self.id_len > 18 {
                    (((flags & 0x0f) as usize) << 8 | id[1] as usize, 2)
                } else {
                    ((flags & 0x0f) as usize + 1, 1)
                };
                Ok(id[start..start + len].to_vec())
            }
            _ => err("huge fractal heap objects are not supported"),
        }
    }

    /// Direct block holding heap offset `off`: (block address, offset within block data).
    fn locate(&self, h: &Hdf5, off: u64) -> R<(u64, u64)> {
        if self.root_rows == 0 {
            // Root is a direct block.
            return Ok((self.root, off));
        }
        self.locate_in_indirect(h, self.root, 0, off)
    }

    fn row_size(&self, row: usize) -> u64 {
        if row < 2 {
            self.start_block
        } else {
            self.start_block << (row - 1)
        }
    }

    fn locate_in_indirect(
        &self,
        h: &Hdf5,
        iblock: u64,
        block_start: u64,
        off: u64,
    ) -> R<(u64, u64)> {
        let p = iblock as usize;
        if h.bytes(p, 4)? != b"FHIB" {
            return err("bad HDF5 fractal heap indirect block");
        }
        // Rows of child blocks follow the header: version, heap address, block offset.
        let mut q = p + 5 + h.o + self.heap_off_size;
        // Number of rows in this indirect block from its size: rows = log2(block size / start) + 1 ... use the
        // offset arithmetic instead: walk rows until the target offset falls inside.
        let mut row_start = block_start;
        let max_direct_rows = (self.max_direct / self.start_block).trailing_zeros() as usize + 2;
        for row in 0..64 {
            let size = self.row_size(row);
            let row_bytes = size * self.table_width as u64;
            if off < row_start + row_bytes {
                let col = ((off - row_start) / size) as usize;
                let entry = q + col * self.child_entry_size(h, row, max_direct_rows);
                let child = h.addr_at(entry)?;
                if h.undef(child) {
                    return err("HDF5 fractal heap object in an unallocated block");
                }
                return if row < max_direct_rows {
                    Ok((child, off - row_start - col as u64 * size))
                } else {
                    self.locate_in_indirect(h, child, row_start + col as u64 * size, off)
                };
            }
            q += self.table_width * self.child_entry_size(h, row, max_direct_rows);
            row_start += row_bytes;
        }
        err("HDF5 fractal heap offset out of range")
    }

    fn child_entry_size(&self, h: &Hdf5, row: usize, max_direct_rows: usize) -> usize {
        // Direct block entries carry (address [+ filtered size + mask]); indirect entries only an address.
        let _ = row.min(max_direct_rows);
        h.o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(bytes: &[u8]) {
        let h = Hdf5::open(bytes).unwrap();
        let list = h.list().unwrap();
        let paths: Vec<&str> = list.iter().map(|e| e.path.as_str()).collect();
        for want in [
            "/lat",
            "/lon",
            "/tec",
            "/NmF2",
            "/aux",
            "/aux/hmF2",
            "/time",
            "/int16",
            "/v00",
            "/v11",
        ] {
            assert!(paths.contains(&want), "missing {want} in {paths:?}");
        }
        let lat = h.dataset("/lat").unwrap();
        assert_eq!(
            h.read_f64(&lat).unwrap(),
            vec![-90.0, -60.0, -30.0, 0.0, 30.0, 60.0, 90.0]
        );
        assert_eq!(
            lat.attrs.get("units").and_then(AttrValue::as_text),
            Some("degrees_north")
        );
        let tec = h.dataset("/tec").unwrap();
        assert_eq!(tec.shape, vec![2, 7, 6]);
        assert_eq!(
            tec.attrs.get("units").and_then(AttrValue::as_text),
            Some("TECU")
        );
        assert_eq!(
            tec.attrs.get("_FillValue").and_then(AttrValue::as_f64),
            Some(-999.0)
        );
        let v = h.read_f64(&tec).unwrap();
        assert_eq!(v.len(), 84);
        // value = t*100 + i*10 + j
        assert_eq!(v[0], 0.0);
        assert_eq!(v[42 + 3 * 6 + 4], 134.0);
        assert_eq!(v[83], 165.0);
        let n = h.dataset("/NmF2").unwrap();
        let nv = h.read_f64(&n).unwrap();
        // scale 2, offset 1 on (t*100+i*10+j)*1e10 (computed in float32 by the generator)
        let want = (125f32 * 1e10f32) as f64 * 2.0 + 1.0;
        assert!(
            (nv[42 + 2 * 6 + 5] - want).abs() < 1.0,
            "{} vs {want}",
            nv[42 + 2 * 6 + 5]
        );
        for (k, x) in nv.iter().enumerate() {
            let (t, i, j) = (k / 42, (k % 42) / 6, k % 6);
            let w = (((t * 100 + i * 10 + j) as f32) * 1e10f32) as f64 * 2.0 + 1.0;
            assert!((x - w).abs() <= 1.0, "NmF2[{k}] = {x}, want {w}");
        }
        let i16v = h.read_f64(&h.dataset("/int16").unwrap()).unwrap();
        assert_eq!(i16v, vec![0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        let hm = h.read_f64(&h.dataset("/aux/hmF2").unwrap()).unwrap();
        assert_eq!(hm.len(), 42);
        assert!(hm.iter().all(|x| *x == 300.0));
        let ra = h.root_attrs().unwrap();
        assert_eq!(
            ra.get("title").and_then(AttrValue::as_text),
            Some("synthetic ipe")
        );
        assert_eq!(ra.get("version").and_then(AttrValue::as_f64), Some(3.0));
        let v11 = h.read_f64(&h.dataset("/v11").unwrap()).unwrap();
        assert_eq!(v11, vec![11.0]);
    }

    #[test]
    fn reads_earliest_format_file() {
        check(include_bytes!("../tests/data/h5_earliest.h5"));
    }

    #[test]
    fn reads_latest_format_file() {
        check(include_bytes!("../tests/data/h5_latest.h5"));
    }

    #[test]
    fn rejects_non_hdf5() {
        assert!(Hdf5::open(b"CDF\x01junk").is_err());
    }
}
