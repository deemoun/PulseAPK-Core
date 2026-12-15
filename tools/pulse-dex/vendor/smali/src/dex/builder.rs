use crate::dex::annotations::AnnotationItem;
use crate::dex::dex_file::{
    CallSiteId, ClassDataItem, ClassDefItem, CodeItem, DBG_ADVANCE_LINE, DBG_ADVANCE_PC,
    DBG_END_LOCAL, DBG_END_SEQUENCE, DBG_FIRST_SPECIAL, DBG_LINE_BASE, DBG_LINE_RANGE,
    DBG_RESTART_LOCAL, DBG_SET_EPILOGUE_BEGIN, DBG_SET_FILE, DBG_SET_PROLOGUE_END,
    DBG_START_LOCAL, DBG_START_LOCAL_EXTENDED, DEX_FILE_MAGIC, DebugInfo, DexString,
    ENDIAN_CONSTANT, EncodedCatchHandler, EncodedField, EncodedMethod, EncodedTypeAddrPair,
    FieldItem, Header, MethodHandle, MethodItem, NO_INDEX, PrototypeItem, TryItem, TypeList,
};
use crate::dex::encoded_values::{
    AnnotationElement as DexAnnotationElement, EncodedAnnotation, EncodedValue, write_encoded_array,
};
use crate::dex::error::DexError;
use crate::dex::leb::{decode_sleb128, decode_uleb128, decode_uleb128p1};
use crate::dex::opcode_format::assemble::{
    AssemblerIndexResolver, DebugDirective, DebugDirectiveEvent, LineEvent, MethodAssembler,
    MethodAssemblyResult,
};
use crate::dex::{write_sleb128, write_u2, write_u4, write_uleb128, write_uleb128p1};
use crate::smali_ops::{DexOp, FieldRef, MethodRef, parse_literal_int, unescape_smali_string};
use crate::smali_parse::parse_java_array;
use crate::types::{
    AnnotationValue, AnnotationVisibility, CatchDirective, MethodSignature, Modifier,
    ObjectIdentifier, SmaliAnnotation, SmaliClass, SmaliField, SmaliMethod, SmaliOp,
    TypeSignature, parse_methodsignature, parse_typesignature,
};

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};
use std::convert::TryFrom;

use adler::adler32_slice;
use sha1::{Digest, Sha1};

const TYPE_HEADER_ITEM: u16 = 0x0000;
const TYPE_STRING_ID_ITEM: u16 = 0x0001;
const TYPE_TYPE_ID_ITEM: u16 = 0x0002;
const TYPE_PROTO_ID_ITEM: u16 = 0x0003;
const TYPE_FIELD_ID_ITEM: u16 = 0x0004;
const TYPE_METHOD_ID_ITEM: u16 = 0x0005;
const TYPE_CLASS_DEF_ITEM: u16 = 0x0006;
const TYPE_CALL_SITE_ID_ITEM: u16 = 0x0007;
const TYPE_METHOD_HANDLE_ITEM: u16 = 0x0008;
const TYPE_CLASS_DATA_ITEM: u16 = 0x2000;
const TYPE_MAP_LIST: u16 = 0x1000;
const TYPE_TYPE_LIST: u16 = 0x1001;
const TYPE_ANNOTATION_SET_REF_LIST: u16 = 0x1002;
const TYPE_ANNOTATION_SET_ITEM: u16 = 0x1003;
const TYPE_STRING_DATA_ITEM: u16 = 0x2002;
const TYPE_ANNOTATION_ITEM: u16 = 0x2004;
const TYPE_ANNOTATIONS_DIRECTORY_ITEM: u16 = 0x2006;
const TYPE_ENCODED_ARRAY_ITEM: u16 = 0x2005;
const TYPE_CODE_ITEM: u16 = 0x2001;
const TYPE_DEBUG_INFO_ITEM: u16 = 0x2003;

const DEFAULT_API_LEVEL: i32 = 33;
const DEFAULT_ART_VERSION: i32 = 200;

/// Canonicalized string/type/proto/field/method tables built from a set of `SmaliClass` items.
///
/// The entries are stored in DEX-sorted order (lexicographic by descriptor/name), ready to be
/// turned into on-disk sections once offsets are known.
#[derive(Debug, Default)]
pub struct DexIndexPools {
    pub strings: Vec<String>,
    pub string_index: HashMap<String, u32>,

    pub types: Vec<TypeEntry>,
    pub type_index: HashMap<String, u32>,

    pub protos: Vec<ProtoEntry>,
    proto_index: HashMap<PrototypeKey, u32>,

    pub fields: Vec<FieldEntry>,
    field_index: HashMap<FieldKey, u32>,

    pub methods: Vec<MethodEntry>,
    method_index: HashMap<MethodKey, u32>,

    pub method_handles: Vec<MethodHandle>,
    method_handle_index: HashMap<MethodHandleKey, u32>,

    pub call_sites: Vec<CallSiteId>,
    call_site_index: HashMap<CallSiteKey, u32>,

    annotation_elements: HashMap<String, HashMap<String, TypeSignature>>,
}

struct PoolIndexResolver<'a> {
    pools: &'a DexIndexPools,
}

impl<'a> PoolIndexResolver<'a> {
    fn new(pools: &'a DexIndexPools) -> Self {
        PoolIndexResolver { pools }
    }
}

impl<'a> AssemblerIndexResolver for PoolIndexResolver<'a> {
    fn string_index(&self, value: &str) -> Result<u32, DexError> {
        self.pools
            .string_index(value)
            .ok_or_else(|| DexError::new("missing string index"))
    }

    fn type_index(&self, descriptor: &str) -> Result<u32, DexError> {
        self.pools
            .type_index(descriptor)
            .ok_or_else(|| DexError::new("missing type index"))
    }

    fn field_index(&self, class_desc: &str, name: &str, type_desc: &str) -> Result<u32, DexError> {
        self.pools
            .field_index(class_desc, name, type_desc)
            .ok_or_else(|| DexError::new("missing field index"))
    }

    fn method_index(
        &self,
        class_desc: &str,
        name: &str,
        proto: &MethodSignature,
    ) -> Result<u32, DexError> {
        self.pools
            .method_index(class_desc, name, proto)
            .ok_or_else(|| DexError::new("missing method index"))
    }

    fn proto_index(&self, proto: &MethodSignature) -> Result<u32, DexError> {
        self.pools
            .proto_index(proto)
            .ok_or_else(|| DexError::new("missing proto index"))
    }

    fn call_site_index(&self, literal: &str) -> Result<u32, DexError> {
        self.pools
            .call_site_index_by_literal(literal)
            .ok_or_else(|| DexError::new("missing call site index"))
    }

    fn method_handle_index(&self, _literal: &str) -> Result<u32, DexError> {
        let key = parse_method_handle_literal(_literal)
            .ok_or_else(|| DexError::new("invalid method handle literal"))?;
        self.pools
            .method_handle_index(&key)
            .ok_or_else(|| DexError::new("missing method handle index"))
    }
}

#[derive(Debug)]
pub struct DexIdTables {
    pub strings: Vec<DexString>,
    pub type_ids: Vec<u32>,
    pub proto_ids: Vec<PrototypeItem>,
    pub field_ids: Vec<FieldItem>,
    pub method_ids: Vec<MethodItem>,
}

/// High-level plan describing how the various ID sections and data-area payloads should be
/// arranged inside a future DEX file.
#[derive(Debug)]
pub struct DexLayoutPlan {
    pub pools: DexIndexPools,
    pub ids: DexIdTables,
    pub sections: SectionOffsets,
    pub data_section: DataSectionPlan,
    pub class_defs: Vec<ClassDefPlan>,
    pub string_data_offsets: Vec<u32>,
    pub proto_parameter_offsets: Vec<Option<u32>>,
    pub method_handle_offset: Option<u32>,
    pub call_site_ids_offset: Option<u32>,
}

/// Build a binary DEX file from the provided classes, returning the serialized bytes.
///
/// This function emits exactly one DEX. If the input requires more than 65,536
/// type, field, method or prototype references, assembly will fail. Use
/// [`build_multi_dex_bytes`] to automatically split across `classes.dex`,
/// `classes2.dex`, ... when that limit would be exceeded.
pub fn build_dex_file_bytes(classes: &[SmaliClass]) -> Result<Vec<u8>, DexError> {
    let plan = DexLayoutPlan::from_classes(classes)?;
    emit_dex_file(plan)
}

/// Hard 16-bit reference cap for DEX index pools (methods, fields, types, protos).
/// Strings can technically exceed this via `const-string/jumbo`, but we still cap
/// them here so produced files stay compatible with all toolchains.
pub const DEX_REF_LIMIT: usize = 0xFFFF + 1;

/// Build one or more DEX files, splitting on overflow. Returns the bytes of each
/// DEX in the order they should be packaged (`classes.dex`, `classes2.dex`, ...).
///
/// Splitting strategy:
/// - Group classes into "families" by inheritance (a class shares a family with
///   its superclass and any interfaces it implements that are also in the input).
/// - Pack families greedily: try the next family in the current DEX; if any
///   reference pool would exceed [`DEX_REF_LIMIT`], finalise the current DEX and
///   put the family in a new one.
/// - Families are tried in topological order (super before sub) so dependencies
///   line up across DEXes when possible.
///
/// Errors if a single family alone exceeds the per-DEX limit, since splitting
/// such a family would break its inheritance chain across DEXes.
pub fn build_multi_dex_bytes(classes: &[SmaliClass]) -> Result<Vec<Vec<u8>>, DexError> {
    build_multi_dex_bytes_with_limit(classes, DEX_REF_LIMIT)
}

/// Same as [`build_multi_dex_bytes`] but lets the caller (typically a test)
/// override the per-DEX reference limit.
pub fn build_multi_dex_bytes_with_limit(
    classes: &[SmaliClass],
    limit: usize,
) -> Result<Vec<Vec<u8>>, DexError> {
    if classes.is_empty() {
        return Ok(vec![build_dex_file_bytes(classes)?]);
    }

    // Topological sort followed by family grouping. Families coalesce a class
    // with its superclass/interfaces (when those are also in the input) via a
    // simple union-find.
    let order = topo_sort_class_indices(classes);
    let families = group_into_families(classes, &order);

    let mut dexes: Vec<Vec<usize>> = Vec::new();
    let mut current_pool: Option<DexPoolBuilder> = None;
    let mut current_classes: Vec<usize> = Vec::new();

    for family in &families {
        // Ingest straight into the running pool rather than into a copy of it.
        // On the success path the pool keeps the family; on the failure path it
        // is replaced wholesale below, so the speculative insertions are never
        // observed. Copying first would cost O(pool) per family, and the pool
        // grows to DEX_REF_LIMIT entries.
        let probe = current_pool.get_or_insert_with(DexPoolBuilder::default);
        for &class_idx in family {
            probe.ingest_class(&classes[class_idx]);
        }
        if pool_within_limits(probe, limit) {
            current_classes.extend(family.iter().copied());
            continue;
        }

        // Doesn't fit. Flush the current DEX (if any) and try the family alone.
        if !current_classes.is_empty() {
            dexes.push(std::mem::take(&mut current_classes));
        }
        let mut fresh = DexPoolBuilder::default();
        for &class_idx in family {
            fresh.ingest_class(&classes[class_idx]);
        }
        if !pool_within_limits(&fresh, limit) {
            return Err(DexError::new(&format!(
                "class family rooted at '{}' exceeds the {limit} reference limit on its own; \
                 splitting would break inheritance",
                classes[family[0]].name.as_jni_type()
            )));
        }
        current_pool = Some(fresh);
        current_classes = family.clone();
    }
    if !current_classes.is_empty() {
        dexes.push(current_classes);
    }

    // Materialise each DEX from its class subset.
    let mut out = Vec::with_capacity(dexes.len());
    for class_indices in dexes {
        let subset: Vec<SmaliClass> = class_indices
            .into_iter()
            .map(|i| classes[i].clone())
            .collect();
        out.push(build_dex_file_bytes(&subset)?);
    }
    Ok(out)
}

fn pool_within_limits(pool: &DexPoolBuilder, limit: usize) -> bool {
    pool.type_descriptors.len() <= limit
        && pool.proto_keys.len() <= limit
        && pool.field_keys.len() <= limit
        && pool.method_key_set.len() <= limit
        && pool.strings.0.len() <= limit
}

/// Group classes into inheritance-related families. Classes that share a
/// superclass or implemented interface (when that target is also in the input)
/// land in the same family. The returned families are in dependency order:
/// a family that contains a superclass appears before families that depend on it.
fn group_into_families(classes: &[SmaliClass], order: &[usize]) -> Vec<Vec<usize>> {
    let n = classes.len();
    let mut parent: Vec<usize> = (0..n).collect();

    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    fn union(parent: &mut [usize], a: usize, b: usize) {
        let ra = find(parent, a);
        let rb = find(parent, b);
        if ra != rb {
            parent[ra] = rb;
        }
    }

    let mut idx_by_desc: HashMap<String, usize> = HashMap::with_capacity(n);
    for (i, c) in classes.iter().enumerate() {
        idx_by_desc.insert(c.name.as_jni_type(), i);
    }
    for (i, c) in classes.iter().enumerate() {
        let super_desc = c.super_class.as_jni_type();
        if let Some(&j) = idx_by_desc.get(&super_desc) {
            union(&mut parent, i, j);
        }
        for iface in &c.implements {
            let iface_desc = iface.as_jni_type();
            if let Some(&j) = idx_by_desc.get(&iface_desc) {
                union(&mut parent, i, j);
            }
        }
    }

    // Group classes by root, preserving the topo-sorted order within each family.
    let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    let mut family_first_seen: HashMap<usize, usize> = HashMap::new();
    for (rank, &class_idx) in order.iter().enumerate() {
        let root = find(&mut parent, class_idx);
        by_root.entry(root).or_default().push(class_idx);
        family_first_seen.entry(root).or_insert(rank);
    }
    let mut families: Vec<(usize, Vec<usize>)> = by_root.into_iter().collect();
    families.sort_by_key(|(root, _)| family_first_seen[root]);
    families.into_iter().map(|(_, members)| members).collect()
}

#[derive(Debug, Clone, Copy)]
pub struct SectionInfo {
    pub count: u32,
    pub offset: u32,
}

#[derive(Debug)]
pub struct SectionOffsets {
    pub string_ids: SectionInfo,
    pub type_ids: SectionInfo,
    pub proto_ids: SectionInfo,
    pub field_ids: SectionInfo,
    pub method_ids: SectionInfo,
    pub class_defs: SectionInfo,
    pub data_off: u32,
    pub data_size: u32,
}

#[derive(Debug)]
pub struct ClassDefPlan {
    pub class_idx: u32,
    pub item: ClassDefItem,
    pub class_data: Option<ClassDataItem>,
    pub offsets: ClassDefOffsets,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct ClassDefOffsets {
    pub interfaces_off: u32,
    pub annotations_off: u32,
    pub class_data_off: u32,
    pub static_values_off: u32,
}

#[derive(Debug)]
pub struct DataSectionPlan {
    chunks: Vec<DataChunk>,
    pub size: u32,
}

#[derive(Debug, Clone)]
struct DataChunk {
    owner: DataChunkOwner,
    kind: DataChunkKind,
    align: u32,
    offset: u32,
    bytes: Vec<u8>,
    fixups: Vec<ChunkFixup>,
}

#[derive(Debug, Clone)]
struct ChunkFixup {
    position: usize,
    target_chunk: usize,
}

#[derive(Debug, Clone)]
struct PendingCodeAssignment {
    class_plan_idx: usize,
    method_idx: usize,
    is_direct: bool,
    chunk_index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DataChunkKind {
    MethodHandleIds,
    CallSiteIds,
    StringData,
    TypeList,
    EncodedArray,
    DebugInfo,
    ClassData,
    AnnotationItem,
    AnnotationSet,
    AnnotationSetRefList,
    AnnotationsDirectory,
    CodeItem,
}

#[derive(Debug, Clone)]
enum DataChunkOwner {
    MethodHandleIds,
    CallSiteIds,
    CallSiteItem(#[allow(dead_code)] usize),
    StringData(usize),
    ProtoParameters(usize),
    ClassInterfaces(usize),
    ClassStaticValues(usize),
    ClassData(usize),
    AnnotationItem,
    AnnotationSet,
    AnnotationSetRefList,
    DebugInfo {
        #[cfg_attr(not(test), allow(dead_code))]
        method_idx: usize,
    },
    ClassAnnotations {
        class_idx: usize,
        directory_rel_offset: u32,
    },
    MethodCode,
}

#[derive(Debug)]
struct MapItem {
    type_code: u16,
    size: u32,
    offset: u32,
}

impl MapItem {
    fn new(type_code: u16, size: u32, offset: u32) -> Self {
        MapItem {
            type_code,
            size,
            offset,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TypeEntry {
    pub descriptor: String,
    pub string_idx: u32,
}

#[derive(Debug, Clone)]
pub struct ProtoEntry {
    pub shorty_idx: u32,
    pub return_type_idx: u32,
    pub parameters: Vec<u32>,
}

fn cmp_proto_entries(a: &ProtoEntry, b: &ProtoEntry) -> Ordering {
    a.return_type_idx
        .cmp(&b.return_type_idx)
        .then_with(|| cmp_proto_parameters(&a.parameters, &b.parameters))
}

fn cmp_proto_parameters(a: &[u32], b: &[u32]) -> Ordering {
    for (lhs, rhs) in a.iter().zip(b.iter()) {
        match lhs.cmp(rhs) {
            Ordering::Equal => continue,
            other => return other,
        }
    }
    a.len().cmp(&b.len())
}

#[derive(Debug, Clone)]
pub struct FieldEntry {
    pub class_idx: u32,
    pub type_idx: u32,
    pub name_idx: u32,
}

#[derive(Debug, Clone)]
pub struct MethodEntry {
    pub class_idx: u32,
    pub proto_idx: u32,
    pub name_idx: u32,
}

impl DexIndexPools {
    pub fn from_classes(classes: &[SmaliClass]) -> Result<Self, DexError> {
        let mut builder = DexPoolBuilder::default();
        for class in classes {
            builder.ingest_class(class);
        }
        builder.finalize()
    }

    pub fn dex_strings(&self) -> Vec<DexString> {
        self.strings
            .iter()
            .map(|s| DexString::from_string(s))
            .collect()
    }

    pub fn build_id_tables(&self) -> DexIdTables {
        let strings = self.dex_strings();
        let type_ids = self.types.iter().map(|entry| entry.string_idx).collect();
        let proto_ids = self
            .protos
            .iter()
            .map(|entry| PrototypeItem {
                shorty_idx: usize::try_from(entry.shorty_idx).expect("shorty idx fits usize"),
                return_type_idx: usize::try_from(entry.return_type_idx)
                    .expect("return type idx fits usize"),
                parameters: TypeList::from_type_ids(
                    entry
                        .parameters
                        .iter()
                        .map(|idx| usize::try_from(*idx).expect("type idx fits usize"))
                        .collect(),
                ),
            })
            .collect();
        let field_ids = self
            .fields
            .iter()
            .map(|entry| FieldItem {
                class_idx: usize::try_from(entry.class_idx).expect("class idx fits usize"),
                type_idx: usize::try_from(entry.type_idx).expect("type idx fits usize"),
                name_idx: usize::try_from(entry.name_idx).expect("name idx fits usize"),
            })
            .collect();
        let method_ids = self
            .methods
            .iter()
            .map(|entry| MethodItem {
                class_idx: usize::try_from(entry.class_idx).expect("class idx fits usize"),
                proto_idx: usize::try_from(entry.proto_idx).expect("proto idx fits usize"),
                name_idx: usize::try_from(entry.name_idx).expect("name idx fits usize"),
            })
            .collect();

        DexIdTables {
            strings,
            type_ids,
            proto_ids,
            field_ids,
            method_ids,
        }
    }

    pub fn string_index(&self, value: &str) -> Option<u32> {
        self.string_index.get(value).copied()
    }

    pub fn type_index(&self, descriptor: &str) -> Option<u32> {
        self.type_index.get(descriptor).copied()
    }

    pub fn proto_index(&self, signature: &MethodSignature) -> Option<u32> {
        let key = PrototypeKey::from_signature(signature);
        self.proto_index.get(&key).copied()
    }

    pub fn field_index(&self, class_desc: &str, name: &str, type_desc: &str) -> Option<u32> {
        let key = FieldKey::new(
            class_desc.to_string(),
            name.to_string(),
            type_desc.to_string(),
        );
        self.field_index.get(&key).copied()
    }

    pub fn method_index(
        &self,
        class_desc: &str,
        name: &str,
        signature: &MethodSignature,
    ) -> Option<u32> {
        let proto = PrototypeKey::from_signature(signature);
        let key = MethodKey::new(class_desc.to_string(), name.to_string(), proto);
        self.method_index.get(&key).copied()
    }

    fn method_handle_index(&self, key: &MethodHandleKey) -> Option<u32> {
        self.method_handle_index.get(key).copied()
    }

    fn call_site_index_by_literal(&self, literal: &str) -> Option<u32> {
        let descriptor = parse_call_site_descriptor(literal)?;
        let bootstrap_proto = PrototypeKey::from_signature(&descriptor.bootstrap.proto);
        let bootstrap_method = MethodKey::new(
            descriptor.bootstrap.class_desc,
            descriptor.bootstrap.name,
            bootstrap_proto,
        );
        let key = CallSiteKey {
            bootstrap_method,
            method_name: descriptor.method_name,
            method_proto: PrototypeKey::from_signature(&descriptor.method_proto),
        };
        self.call_site_index.get(&key).copied()
    }

    fn annotation_element_type(
        &self,
        annotation_desc: &str,
        element: &str,
    ) -> Option<&TypeSignature> {
        self.annotation_elements
            .get(annotation_desc)
            .and_then(|m| m.get(element))
    }
}

impl SectionOffsets {
    const HEADER_SIZE: u32 = 0x70;
    const STRING_ID_ITEM_SIZE: u32 = 4;
    const TYPE_ID_ITEM_SIZE: u32 = 4;
    const PROTO_ID_ITEM_SIZE: u32 = 12;
    const FIELD_ID_ITEM_SIZE: u32 = 8;
    const METHOD_ID_ITEM_SIZE: u32 = 8;
    const CLASS_DEF_ITEM_SIZE: u32 = 32;

    fn new(ids: &DexIdTables, class_count: u32, data_size: u32) -> Self {
        let mut cursor = Self::HEADER_SIZE;

        let (string_ids, next) =
            Self::section(cursor, ids.strings.len() as u32, Self::STRING_ID_ITEM_SIZE);
        cursor = next;
        let (type_ids, next) =
            Self::section(cursor, ids.type_ids.len() as u32, Self::TYPE_ID_ITEM_SIZE);
        cursor = next;
        let (proto_ids, next) =
            Self::section(cursor, ids.proto_ids.len() as u32, Self::PROTO_ID_ITEM_SIZE);
        cursor = next;
        let (field_ids, next) =
            Self::section(cursor, ids.field_ids.len() as u32, Self::FIELD_ID_ITEM_SIZE);
        cursor = next;
        let (method_ids, next) = Self::section(
            cursor,
            ids.method_ids.len() as u32,
            Self::METHOD_ID_ITEM_SIZE,
        );
        cursor = next;
        let (class_defs, cursor) = Self::section(cursor, class_count, Self::CLASS_DEF_ITEM_SIZE);

        let data_off = cursor;
        let data_size_aligned = align_to(data_size, 4);

        SectionOffsets {
            string_ids,
            type_ids,
            proto_ids,
            field_ids,
            method_ids,
            class_defs,
            data_off,
            data_size: data_size_aligned,
        }
    }

    fn section(base: u32, count: u32, item_size: u32) -> (SectionInfo, u32) {
        if count == 0 {
            (
                SectionInfo {
                    count: 0,
                    offset: 0,
                },
                base,
            )
        } else {
            let offset = base;
            let next = base + count * item_size;
            (SectionInfo { count, offset }, next)
        }
    }
}

impl ClassDefPlan {
    fn new(class_idx: u32, item: ClassDefItem) -> Self {
        ClassDefPlan {
            class_idx,
            item,
            class_data: None,
            offsets: ClassDefOffsets::default(),
        }
    }
}

impl DataSectionPlan {
    fn collect_string_offsets(&self, count: usize, base: u32) -> Vec<u32> {
        let mut out = vec![0; count];
        for chunk in &self.chunks {
            if let DataChunkOwner::StringData(idx) = chunk.owner {
                out[idx] = base + chunk.offset;
            }
        }
        out
    }

    fn collect_proto_parameter_offsets(&self, count: usize, base: u32) -> Vec<Option<u32>> {
        let mut out = vec![None; count];
        for chunk in &self.chunks {
            if let DataChunkOwner::ProtoParameters(idx) = chunk.owner {
                out[idx] = Some(base + chunk.offset);
            }
        }
        out
    }

    fn collect_interface_offsets(&self, count: usize, base: u32) -> Vec<Option<u32>> {
        let mut out = vec![None; count];
        for chunk in &self.chunks {
            if let DataChunkOwner::ClassInterfaces(idx) = chunk.owner {
                out[idx] = Some(base + chunk.offset);
            }
        }
        out
    }

    fn collect_static_value_offsets(&self, count: usize, base: u32) -> Vec<Option<u32>> {
        let mut out = vec![None; count];
        for chunk in &self.chunks {
            if let DataChunkOwner::ClassStaticValues(idx) = chunk.owner {
                out[idx] = Some(base + chunk.offset);
            }
        }
        out
    }

    fn collect_annotation_directory_offsets(&self, count: usize, base: u32) -> Vec<Option<u32>> {
        let mut out = vec![None; count];
        for chunk in &self.chunks {
            if let DataChunkOwner::ClassAnnotations {
                class_idx,
                directory_rel_offset,
            } = chunk.owner
            {
                out[class_idx] = Some(base + chunk.offset + directory_rel_offset);
            }
        }
        out
    }

    fn collect_class_data_offsets(&self, count: usize, base: u32) -> Vec<Option<u32>> {
        let mut out = vec![None; count];
        for chunk in &self.chunks {
            if let DataChunkOwner::ClassData(idx) = chunk.owner {
                out[idx] = Some(base + chunk.offset);
            }
        }
        out
    }

    fn emit_bytes(&self) -> Vec<u8> {
        let mut chunks = self.chunks.clone();
        chunks.sort_by_key(|chunk| chunk.offset);
        let mut buf = Vec::with_capacity(self.size as usize);
        for chunk in chunks {
            if buf.len() > chunk.offset as usize {
                panic!(
                    "chunk {:?} (offset {}) overlaps previously written data",
                    chunk.owner, chunk.offset
                );
            }
            ensure_len(&mut buf, chunk.offset as usize);
            buf.extend_from_slice(&chunk.bytes);
        }
        buf
    }

    fn chunks(&self) -> &[DataChunk] {
        &self.chunks
    }

    fn apply_fixups(&mut self, base: u32) {
        let offsets: Vec<u32> = self.chunks.iter().map(|c| c.offset).collect();
        for chunk in &mut self.chunks {
            for fixup in &chunk.fixups {
                let absolute = base + offsets[fixup.target_chunk];
                overwrite_u32(&mut chunk.bytes, fixup.position, absolute);
            }
            // Clear fixups after applying to avoid double application if called again.
            // (Not strictly necessary but keeps future calls idempotent.)
            if !chunk.fixups.is_empty() {
                chunk.fixups.clear();
            }
        }
    }
}

struct DataSectionBuilder {
    chunks: Vec<DataChunk>,
}

impl DataSectionBuilder {
    fn new() -> Self {
        DataSectionBuilder { chunks: Vec::new() }
    }

    fn chunk_priority(kind: DataChunkKind) -> u32 {
        match kind {
            DataChunkKind::MethodHandleIds => 0,
            DataChunkKind::CallSiteIds => 1,
            DataChunkKind::StringData => 2,
            DataChunkKind::TypeList => 3,
            DataChunkKind::EncodedArray => 4,
            DataChunkKind::AnnotationItem => 5,
            DataChunkKind::AnnotationSetRefList => 6,
            DataChunkKind::AnnotationSet => 7,
            DataChunkKind::AnnotationsDirectory => 8,
            DataChunkKind::CodeItem => 9,
            DataChunkKind::DebugInfo => 10,
            DataChunkKind::ClassData => 11,
        }
    }

    fn reorder_chunks(&mut self) {
        let mut indexed: Vec<(usize, DataChunk)> = self.chunks.drain(..).enumerate().collect();
        indexed.sort_by_key(|(idx, chunk)| (Self::chunk_priority(chunk.kind), *idx));
        let mut remap = vec![0usize; indexed.len()];
        self.chunks.reserve(indexed.len());
        for (new_idx, (old_idx, chunk)) in indexed.into_iter().enumerate() {
            remap[old_idx] = new_idx;
            self.chunks.push(chunk);
        }
        for chunk in &mut self.chunks {
            for fixup in &mut chunk.fixups {
                fixup.target_chunk = remap[fixup.target_chunk];
            }
        }
    }

    fn recompute_offsets(&mut self) -> u32 {
        let mut cursor = 0u32;
        for chunk in &mut self.chunks {
            cursor = align_to(cursor, chunk.align);
            chunk.offset = cursor;
            cursor += chunk.bytes.len() as u32;
        }
        cursor
    }

    fn planned_offsets(&self) -> Vec<u32> {
        let mut indexed: Vec<(usize, &DataChunk)> = self.chunks.iter().enumerate().collect();
        indexed.sort_by_key(|(idx, chunk)| (Self::chunk_priority(chunk.kind), *idx));
        let mut offsets = vec![0u32; self.chunks.len()];
        let mut cursor = 0u32;
        for (original_idx, chunk) in indexed {
            cursor = align_to(cursor, chunk.align);
            offsets[original_idx] = cursor;
            cursor += chunk.bytes.len() as u32;
        }
        offsets
    }

    fn add_string_data(&mut self, strings: &[DexString]) {
        for (idx, string) in strings.iter().enumerate() {
            let mut bytes = Vec::new();
            string.write(&mut bytes);
            self.chunks.push(DataChunk {
                owner: DataChunkOwner::StringData(idx),
                kind: DataChunkKind::StringData,
                align: 1,
                offset: 0,
                bytes,
                fixups: Vec::new(),
            });
        }
    }

    fn add_method_handle_ids(&mut self, handles: &[MethodHandle]) {
        if handles.is_empty() {
            return;
        }
        let mut bytes = Vec::with_capacity(handles.len() * 8);
        for handle in handles {
            handle.write(&mut bytes);
        }
        self.chunks.push(DataChunk {
            owner: DataChunkOwner::MethodHandleIds,
            kind: DataChunkKind::MethodHandleIds,
            align: 4,
            offset: 0,
            bytes,
            fixups: Vec::new(),
        });
    }

    /// Emit each call site's encoded data as its own chunk, then a chunk for the
    /// `call_site_id_item` array (one `u4` offset per call site) with fixups
    /// pointing at each item.
    fn add_call_sites(&mut self, call_sites: &[CallSiteId]) {
        if call_sites.is_empty() {
            return;
        }
        let mut item_chunk_indices = Vec::with_capacity(call_sites.len());
        for (idx, cs) in call_sites.iter().enumerate() {
            let mut bytes = Vec::new();
            write_encoded_array(&cs.to_encoded_values(), &mut bytes);
            let chunk_idx = self.push_chunk(DataChunk {
                owner: DataChunkOwner::CallSiteItem(idx),
                kind: DataChunkKind::EncodedArray,
                align: 1,
                offset: 0,
                bytes,
                fixups: Vec::new(),
            });
            item_chunk_indices.push(chunk_idx);
        }
        let id_bytes = vec![0u8; call_sites.len() * 4];
        let fixups = item_chunk_indices
            .into_iter()
            .enumerate()
            .map(|(i, target_chunk)| ChunkFixup {
                position: i * 4,
                target_chunk,
            })
            .collect();
        self.chunks.push(DataChunk {
            owner: DataChunkOwner::CallSiteIds,
            kind: DataChunkKind::CallSiteIds,
            align: 4,
            offset: 0,
            bytes: id_bytes,
            fixups,
        });
    }

    fn add_proto_parameter_lists(&mut self, protos: &[PrototypeItem]) {
        for (idx, proto) in protos.iter().enumerate() {
            if proto.parameters.items().is_empty() {
                continue;
            }
            let mut bytes = Vec::new();
            proto.parameters.write(&mut bytes);
            self.chunks.push(DataChunk {
                owner: DataChunkOwner::ProtoParameters(idx),
                kind: DataChunkKind::TypeList,
                align: 4,
                offset: 0,
                bytes,
                fixups: Vec::new(),
            });
        }
    }

    fn add_class_interface_lists(&mut self, class_defs: &[ClassDefPlan]) {
        for (idx, plan) in class_defs.iter().enumerate() {
            if let Some(ifaces) = &plan.item.interfaces {
                if ifaces.items().is_empty() {
                    continue;
                }
                let mut bytes = Vec::new();
                ifaces.write(&mut bytes);
                self.chunks.push(DataChunk {
                    owner: DataChunkOwner::ClassInterfaces(idx),
                    kind: DataChunkKind::TypeList,
                    align: 4,
                    offset: 0,
                    bytes,
                    fixups: Vec::new(),
                });
            }
        }
    }

    fn add_static_values(&mut self, class_idx: usize, values: &[EncodedValue]) {
        let mut bytes = Vec::new();
        write_encoded_array(values, &mut bytes);
        self.chunks.push(DataChunk {
            owner: DataChunkOwner::ClassStaticValues(class_idx),
            kind: DataChunkKind::EncodedArray,
            align: 1,
            offset: 0,
            bytes,
            fixups: Vec::new(),
        });
    }

    fn add_class_data(&mut self, class_idx: usize, class_data: &ClassDataItem) -> usize {
        let mut bytes = Vec::new();
        class_data.write(&mut bytes);
        self.push_chunk(DataChunk {
            owner: DataChunkOwner::ClassData(class_idx),
            kind: DataChunkKind::ClassData,
            align: 1,
            offset: 0,
            bytes,
            fixups: Vec::new(),
        })
    }

    fn add_code_item(
        &mut self,
        _class_idx: usize,
        method_idx: usize,
        code_item: &CodeItem,
    ) -> Result<usize, DexError> {
        let mut bytes = Vec::new();
        code_item.write_without_debug_info(&mut bytes)?;
        let chunk_idx = self.push_chunk(DataChunk {
            owner: DataChunkOwner::MethodCode,
            kind: DataChunkKind::CodeItem,
            align: 4,
            offset: 0,
            bytes,
            fixups: Vec::new(),
        });
        if let Some(debug_info) = code_item.debug_info() {
            let mut debug_bytes = Vec::new();
            debug_info.write(&mut debug_bytes);
            let debug_chunk_idx = self.push_chunk(DataChunk {
                owner: DataChunkOwner::DebugInfo { method_idx },
                kind: DataChunkKind::DebugInfo,
                align: 1,
                offset: 0,
                bytes: debug_bytes,
                fixups: Vec::new(),
            });
            if let Some(chunk) = self.chunks.get_mut(chunk_idx) {
                chunk.fixups.push(ChunkFixup {
                    position: 8,
                    target_chunk: debug_chunk_idx,
                });
            }
        }
        Ok(chunk_idx)
    }

    fn finish(mut self) -> DataSectionPlan {
        self.reorder_chunks();
        let cursor = self.recompute_offsets();
        DataSectionPlan {
            chunks: self.chunks,
            size: cursor,
        }
    }

    fn push_chunk(&mut self, chunk: DataChunk) -> usize {
        let idx = self.chunks.len();
        self.chunks.push(chunk);
        idx
    }
}

impl DexLayoutPlan {
    pub fn from_classes(classes: &[SmaliClass]) -> Result<Self, DexError> {
        let pools = DexIndexPools::from_classes(classes)?;
        let ids = pools.build_id_tables();
        let order = topo_sort_class_indices(classes);

        let mut class_defs = build_class_def_plans_order(classes, &order, &pools)?;
        let mut class_plan_by_idx = HashMap::new();
        for (i, plan) in class_defs.iter().enumerate() {
            class_plan_by_idx.insert(plan.class_idx, i);
        }

        let preliminary_sections = SectionOffsets::new(&ids, class_defs.len() as u32, 0);
        let data_base = preliminary_sections.data_off;
        let resolver = PoolIndexResolver::new(&pools);
        let mut data_builder = DataSectionBuilder::new();
        data_builder.add_method_handle_ids(&pools.method_handles);
        data_builder.add_call_sites(&pools.call_sites);
        data_builder.add_string_data(&ids.strings);
        data_builder.add_proto_parameter_lists(&ids.proto_ids);
        data_builder.add_class_interface_lists(&class_defs);
        let mut annotation_jobs = Vec::new();
        let mut pending_class_data = Vec::new();
        let mut pending_code_assignments = Vec::new();
        // PulseAPK modification, 2026-12-15. Assemble independent class
        // chunks against immutable index pools. Indexed collection preserves
        // topological order regardless of which worker finishes first.
        use rayon::prelude::*;
        let parts = order.par_iter().map(|&class_src_idx| {
            let assembler = MethodAssembler::new(&resolver, DEFAULT_API_LEVEL, DEFAULT_ART_VERSION);
            let class = &classes[class_src_idx];
            let class_idx = pools.type_index(&class.name.as_jni_type())
                .ok_or_else(|| DexError::new("missing type index for class"))?;
            let plan_idx = *class_plan_by_idx.get(&class_idx)
                .ok_or_else(|| DexError::new("missing class plan entry"))?;
            let mut local = DataSectionBuilder::new();
            let mut codes = Vec::new();
            let values = build_static_value_array(class, &pools)?;
            if let Some(ref values) = values {
                local.add_static_values(plan_idx, values);
            }
            let data = build_class_data_item(class, &pools, plan_idx, &assembler,
                &mut local, &mut codes)?;
            Ok::<_, DexError>((plan_idx, values, data, local.chunks, codes))
        }).collect::<Result<Vec<_>, _>>()?;

        for (&src, (plan_idx, values, data, mut chunks, mut codes)) in order.iter().zip(parts) {
            // Both debug-info fixups and method bodies use local chunk indices.
            let base = data_builder.chunks.len();
            for chunk in &mut chunks {
                for fixup in &mut chunk.fixups {
                    fixup.target_chunk += base;
                }
            }
            for code in &mut codes {
                code.chunk_index += base;
            }
            data_builder.chunks.append(&mut chunks);
            pending_code_assignments.append(&mut codes);
            class_defs[plan_idx].item.static_values = values;
            if data.is_some() {
                class_defs[plan_idx].class_data = data;
                pending_class_data.push(plan_idx);
            }
            annotation_jobs.push((src, plan_idx));
        }
        for (class_src_idx, plan_idx) in annotation_jobs {
            let class = &classes[class_src_idx];
            build_class_annotations(class, plan_idx, &pools, &mut data_builder)?;
        }

        assign_code_offsets(
            &mut data_builder,
            data_base,
            &mut class_defs,
            &pending_code_assignments,
        )?;
        validate_method_code_assignments(classes, &class_defs, &pools)?;

        for plan_idx in pending_class_data {
            if let Some(class_data) = &class_defs[plan_idx].class_data {
                data_builder.add_class_data(plan_idx, class_data);
            }
        }
        let mut data_section = data_builder.finish();

        let sections = SectionOffsets::new(&ids, class_defs.len() as u32, data_section.size);
        debug_assert_eq!(data_base, sections.data_off);

        data_section.apply_fixups(data_base);
        let string_data_offsets = data_section.collect_string_offsets(ids.strings.len(), data_base);
        let proto_parameter_offsets =
            data_section.collect_proto_parameter_offsets(ids.proto_ids.len(), data_base);
        let interface_offsets = data_section.collect_interface_offsets(class_defs.len(), data_base);
        for (plan, offset) in class_defs.iter_mut().zip(interface_offsets.into_iter()) {
            if let Some(off) = offset {
                plan.offsets.interfaces_off = off;
            }
        }

        let static_value_offsets =
            data_section.collect_static_value_offsets(class_defs.len(), data_base);
        for (plan, offset) in class_defs.iter_mut().zip(static_value_offsets.into_iter()) {
            if let Some(off) = offset {
                plan.offsets.static_values_off = off;
            }
        }

        let class_data_offsets =
            data_section.collect_class_data_offsets(class_defs.len(), data_base);
        for (plan, offset) in class_defs.iter_mut().zip(class_data_offsets.into_iter()) {
            if let Some(off) = offset {
                plan.offsets.class_data_off = off;
            }
        }

        let annotation_offsets =
            data_section.collect_annotation_directory_offsets(class_defs.len(), data_base);
        for (plan, offset) in class_defs.iter_mut().zip(annotation_offsets.into_iter()) {
            if let Some(off) = offset {
                plan.offsets.annotations_off = off;
            }
        }

        let method_handle_offset = data_section
            .chunks()
            .iter()
            .find(|chunk| chunk.kind == DataChunkKind::MethodHandleIds)
            .map(|chunk| data_base + chunk.offset);

        let call_site_ids_offset = data_section
            .chunks()
            .iter()
            .find(|chunk| chunk.kind == DataChunkKind::CallSiteIds)
            .map(|chunk| data_base + chunk.offset);

        Ok(DexLayoutPlan {
            pools,
            ids,
            sections,
            data_section,
            class_defs,
            string_data_offsets,
            proto_parameter_offsets,
            method_handle_offset,
            call_site_ids_offset,
        })
    }
}

#[cfg(test)]
pub(crate) fn debug_info_offsets_by_method(plan: &DexLayoutPlan) -> HashMap<usize, u32> {
    let mut offsets = HashMap::new();
    let base = plan.sections.data_off;
    for chunk in plan.data_section.chunks() {
        if chunk.kind != DataChunkKind::DebugInfo {
            continue;
        }
        if let DataChunkOwner::DebugInfo { method_idx, .. } = chunk.owner {
            offsets.insert(method_idx, base + chunk.offset);
        }
    }
    offsets
}


fn emit_dex_file(plan: DexLayoutPlan) -> Result<Vec<u8>, DexError> {
    let mut data_bytes = plan.data_section.emit_bytes();
    let aligned_len = align_to(data_bytes.len() as u32, 4) as usize;
    if data_bytes.len() < aligned_len {
        data_bytes.resize(aligned_len, 0);
    }
    let data_bytes_len = data_bytes.len() as u32;
    let map_off = plan.sections.data_off + data_bytes_len;
    let map_items = build_map_items(&plan, map_off);
    let map_bytes = write_map_list(&map_items);
    data_bytes.extend_from_slice(&map_bytes);
    let total_data_size = data_bytes.len() as u32;

    let mut file = vec![0u8; SectionOffsets::HEADER_SIZE as usize];

    write_string_ids(
        &mut file,
        &plan.sections,
        &plan.string_data_offsets,
        plan.ids.strings.len(),
    )?;
    write_type_ids(&mut file, &plan.sections, &plan.ids.type_ids)?;
    write_proto_ids(
        &mut file,
        &plan.sections,
        &plan.ids.proto_ids,
        &plan.proto_parameter_offsets,
    )?;
    write_field_ids(&mut file, &plan.sections, &plan.ids.field_ids)?;
    write_method_ids(&mut file, &plan.sections, &plan.ids.method_ids)?;
    write_class_defs(&mut file, &plan.sections, &plan.class_defs)?;

    ensure_len(&mut file, plan.sections.data_off as usize);
    file.extend_from_slice(&data_bytes);

    let mut header = Header {
        magic: DEX_FILE_MAGIC,
        checksum: 0,
        signature: [0; 20],
        file_size: file.len() as u32,
        header_size: SectionOffsets::HEADER_SIZE,
        endian_tag: ENDIAN_CONSTANT,
        link_size: 0,
        link_off: 0,
        map_off,
        string_ids_size: plan.sections.string_ids.count,
        string_ids_off: plan.sections.string_ids.offset,
        type_ids_size: plan.sections.type_ids.count,
        type_ids_off: plan.sections.type_ids.offset,
        proto_ids_size: plan.sections.proto_ids.count,
        proto_ids_off: plan.sections.proto_ids.offset,
        field_ids_size: plan.sections.field_ids.count,
        field_ids_off: plan.sections.field_ids.offset,
        method_ids_size: plan.sections.method_ids.count,
        method_ids_off: plan.sections.method_ids.offset,
        class_defs_size: plan.sections.class_defs.count,
        class_defs_off: plan.sections.class_defs.offset,
        data_size: total_data_size,
        data_off: plan.sections.data_off,
    };

    overwrite_header(&mut file, &header);
    let signature = compute_sha1(&file[32..]);
    header.signature.copy_from_slice(&signature);
    overwrite_header(&mut file, &header);
    let checksum = adler32_slice(&file[12..]);
    header.checksum = checksum;
    overwrite_header(&mut file, &header);

    Ok(file)
}

fn build_map_items(plan: &DexLayoutPlan, map_off: u32) -> Vec<MapItem> {
    let mut items = vec![MapItem::new(TYPE_HEADER_ITEM, 1, 0)];
    let mut rest = Vec::new();
    if plan.sections.string_ids.count > 0 {
        rest.push(MapItem::new(
            TYPE_STRING_ID_ITEM,
            plan.sections.string_ids.count,
            plan.sections.string_ids.offset,
        ));
    }
    if plan.sections.type_ids.count > 0 {
        rest.push(MapItem::new(
            TYPE_TYPE_ID_ITEM,
            plan.sections.type_ids.count,
            plan.sections.type_ids.offset,
        ));
    }
    if plan.sections.proto_ids.count > 0 {
        rest.push(MapItem::new(
            TYPE_PROTO_ID_ITEM,
            plan.sections.proto_ids.count,
            plan.sections.proto_ids.offset,
        ));
    }
    if plan.sections.field_ids.count > 0 {
        rest.push(MapItem::new(
            TYPE_FIELD_ID_ITEM,
            plan.sections.field_ids.count,
            plan.sections.field_ids.offset,
        ));
    }
    if plan.sections.method_ids.count > 0 {
        rest.push(MapItem::new(
            TYPE_METHOD_ID_ITEM,
            plan.sections.method_ids.count,
            plan.sections.method_ids.offset,
        ));
    }
    if plan.sections.class_defs.count > 0 {
        rest.push(MapItem::new(
            TYPE_CLASS_DEF_ITEM,
            plan.sections.class_defs.count,
            plan.sections.class_defs.offset,
        ));
    }

    if !plan.pools.method_handles.is_empty()
        && let Some(offset) = plan.method_handle_offset
    {
        rest.push(MapItem::new(
            TYPE_METHOD_HANDLE_ITEM,
            plan.pools.method_handles.len() as u32,
            offset,
        ));
    }

    if !plan.pools.call_sites.is_empty()
        && let Some(offset) = plan.call_site_ids_offset
    {
        rest.push(MapItem::new(
            TYPE_CALL_SITE_ID_ITEM,
            plan.pools.call_sites.len() as u32,
            offset,
        ));
    }

    let string_count = plan.string_data_offsets.len() as u32;
    if string_count > 0 {
        let first = plan
            .string_data_offsets
            .iter()
            .copied()
            .min()
            .expect("string offsets present");
        rest.push(MapItem::new(TYPE_STRING_DATA_ITEM, string_count, first));
    }

    let (type_list_count, type_list_offset) = chunk_stats_by_kind(plan, DataChunkKind::TypeList);
    if type_list_count > 0 {
        rest.push(MapItem::new(
            TYPE_TYPE_LIST,
            type_list_count,
            type_list_offset.unwrap(),
        ));
    }

    let (encoded_count, encoded_offset) = chunk_stats_by_kind(plan, DataChunkKind::EncodedArray);
    if encoded_count > 0 {
        rest.push(MapItem::new(
            TYPE_ENCODED_ARRAY_ITEM,
            encoded_count,
            encoded_offset.unwrap(),
        ));
    }

    let (code_item_count, code_item_offset) = chunk_stats_by_kind(plan, DataChunkKind::CodeItem);
    if code_item_count > 0 {
        rest.push(MapItem::new(
            TYPE_CODE_ITEM,
            code_item_count,
            code_item_offset.unwrap(),
        ));
    }

    let (debug_count, debug_offset) = chunk_stats_by_kind(plan, DataChunkKind::DebugInfo);
    if debug_count > 0 {
        rest.push(MapItem::new(
            TYPE_DEBUG_INFO_ITEM,
            debug_count,
            debug_offset.unwrap(),
        ));
    }

    let (class_data_count, class_data_offset) =
        chunk_stats_by_kind(plan, DataChunkKind::ClassData);
    if class_data_count > 0 {
        rest.push(MapItem::new(
            TYPE_CLASS_DATA_ITEM,
            class_data_count,
            class_data_offset.unwrap(),
        ));
    }

    let (set_ref_count, set_ref_offset) =
        chunk_stats_by_kind(plan, DataChunkKind::AnnotationSetRefList);
    if set_ref_count > 0 {
        rest.push(MapItem::new(
            TYPE_ANNOTATION_SET_REF_LIST,
            set_ref_count,
            set_ref_offset.unwrap(),
        ));
    }

    let (set_count, set_offset) = chunk_stats_by_kind(plan, DataChunkKind::AnnotationSet);
    if set_count > 0 {
        rest.push(MapItem::new(
            TYPE_ANNOTATION_SET_ITEM,
            set_count,
            set_offset.unwrap(),
        ));
    }

    let (annotation_item_count, annotation_item_offset) =
        chunk_stats_by_kind(plan, DataChunkKind::AnnotationItem);
    if annotation_item_count > 0 {
        rest.push(MapItem::new(
            TYPE_ANNOTATION_ITEM,
            annotation_item_count,
            annotation_item_offset.unwrap(),
        ));
    }

    let (directory_count, directory_offset) =
        chunk_stats_by_kind(plan, DataChunkKind::AnnotationsDirectory);
    if directory_count > 0 {
        rest.push(MapItem::new(
            TYPE_ANNOTATIONS_DIRECTORY_ITEM,
            directory_count,
            directory_offset.unwrap(),
        ));
    }

    rest.push(MapItem::new(TYPE_MAP_LIST, 1, map_off));
    rest.sort_by_key(|item| item.offset);
    items.extend(rest);
    items
}

fn chunk_stats_by_kind(plan: &DexLayoutPlan, kind: DataChunkKind) -> (u32, Option<u32>) {
    let mut count = 0;
    let mut offset: Option<u32> = None;
    for chunk in plan.data_section.chunks() {
        if chunk.kind == kind {
            count += 1;
            let absolute = plan.sections.data_off + chunk.offset;
            let new_offset = match offset {
                Some(current) => current.min(absolute),
                None => absolute,
            };
            offset = Some(new_offset);
        }
    }
    (count, offset)
}

fn write_map_list(entries: &[MapItem]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(4 + entries.len() * 12);
    write_u4(&mut bytes, entries.len() as u32);
    for item in entries {
        write_u2(&mut bytes, item.type_code);
        write_u2(&mut bytes, 0);
        write_u4(&mut bytes, item.size);
        write_u4(&mut bytes, item.offset);
    }
    bytes
}

fn overwrite_header(buf: &mut [u8], header: &Header) {
    let mut header_bytes = Vec::with_capacity(SectionOffsets::HEADER_SIZE as usize);
    header.write(&mut header_bytes);
    buf[..SectionOffsets::HEADER_SIZE as usize].copy_from_slice(&header_bytes);
}

fn compute_sha1(data: &[u8]) -> [u8; 20] {
    let mut hasher = Sha1::new();
    hasher.update(data);
    let digest = hasher.finalize();
    let mut out = [0u8; 20];
    out.copy_from_slice(&digest);
    out
}

fn write_string_ids(
    buf: &mut Vec<u8>,
    sections: &SectionOffsets,
    offsets: &[u32],
    expected_strings: usize,
) -> Result<(), DexError> {
    if sections.string_ids.count == 0 {
        return Ok(());
    }
    if offsets.len() != expected_strings {
        return Err(DexError::new("string data offsets mismatch"));
    }
    if offsets.len() != sections.string_ids.count as usize {
        return Err(DexError::new("string ids size mismatch"));
    }
    ensure_len(buf, sections.string_ids.offset as usize);
    for offset in offsets {
        write_u4(buf, *offset);
    }
    Ok(())
}

fn write_type_ids(
    buf: &mut Vec<u8>,
    sections: &SectionOffsets,
    ids: &[u32],
) -> Result<(), DexError> {
    if sections.type_ids.count == 0 {
        return Ok(());
    }
    if ids.len() != sections.type_ids.count as usize {
        return Err(DexError::new("type ids size mismatch"));
    }
    ensure_len(buf, sections.type_ids.offset as usize);
    for idx in ids {
        write_u4(buf, *idx);
    }
    Ok(())
}

fn write_proto_ids(
    buf: &mut Vec<u8>,
    sections: &SectionOffsets,
    protos: &[PrototypeItem],
    param_offsets: &[Option<u32>],
) -> Result<(), DexError> {
    if sections.proto_ids.count == 0 {
        return Ok(());
    }
    if protos.len() != sections.proto_ids.count as usize || protos.len() != param_offsets.len() {
        return Err(DexError::new("proto ids size mismatch"));
    }
    ensure_len(buf, sections.proto_ids.offset as usize);
    for (proto, param) in protos.iter().zip(param_offsets.iter()) {
        proto.write(buf, param.unwrap_or(0));
    }
    Ok(())
}

fn write_field_ids(
    buf: &mut Vec<u8>,
    sections: &SectionOffsets,
    fields: &[FieldItem],
) -> Result<(), DexError> {
    if sections.field_ids.count == 0 {
        return Ok(());
    }
    if fields.len() != sections.field_ids.count as usize {
        return Err(DexError::new("field ids size mismatch"));
    }
    ensure_len(buf, sections.field_ids.offset as usize);
    for field in fields {
        field.write(buf);
    }
    Ok(())
}

fn write_method_ids(
    buf: &mut Vec<u8>,
    sections: &SectionOffsets,
    methods: &[MethodItem],
) -> Result<(), DexError> {
    if sections.method_ids.count == 0 {
        return Ok(());
    }
    if methods.len() != sections.method_ids.count as usize {
        return Err(DexError::new("method ids size mismatch"));
    }
    ensure_len(buf, sections.method_ids.offset as usize);
    for method in methods {
        method.write(buf);
    }
    Ok(())
}

fn write_class_defs(
    buf: &mut Vec<u8>,
    sections: &SectionOffsets,
    class_defs: &[ClassDefPlan],
) -> Result<(), DexError> {
    if sections.class_defs.count == 0 {
        return Ok(());
    }
    if class_defs.len() != sections.class_defs.count as usize {
        return Err(DexError::new("class defs size mismatch"));
    }
    ensure_len(buf, sections.class_defs.offset as usize);
    for plan in class_defs {
        plan.item.write_with_offsets(
            buf,
            plan.offsets.interfaces_off,
            plan.offsets.annotations_off,
            plan.offsets.class_data_off,
            plan.offsets.static_values_off,
        );
    }
    Ok(())
}

// Deliberately not `Clone`: the multi-DEX splitter probes families against a
// live pool that grows to DEX_REF_LIMIT entries, so copying it per family is
// quadratic in the size of the app. Keeping the type un-clonable makes that
// mistake a compile error rather than a silent 30x slowdown.
#[derive(Default)]
struct DexPoolBuilder {
    strings: StringCollector,
    type_descriptors: BTreeSet<String>,
    proto_keys: BTreeSet<PrototypeKey>,
    field_keys: BTreeSet<FieldKey>,
    method_keys: Vec<MethodKey>,
    method_key_set: BTreeSet<MethodKey>,
    method_handle_keys: BTreeSet<MethodHandleKey>,
    call_site_keys: BTreeSet<CallSiteKey>,
    annotation_elements: HashMap<String, HashMap<String, TypeSignature>>,
    string_aliases: HashMap<String, String>,
}

impl DexPoolBuilder {
    fn ingest_class(&mut self, class: &SmaliClass) {
        let class_desc = class.name.as_jni_type();
        self.insert_type_descriptor(&class_desc);
        if let Some(source) = &class.source {
            self.strings.insert(source);
        }

        if class
            .modifiers
            .iter()
            .any(|m| matches!(m, Modifier::Annotation))
        {
            let entry = self
                .annotation_elements
                .entry(class_desc.to_string())
                .or_default();
            for method in &class.methods {
                entry.insert(method.name.clone(), method.signature.result.clone());
            }
        }

        let super_desc = class.super_class.as_jni_type();
        self.insert_type_descriptor(&super_desc);

        for iface in &class.implements {
            let iface_desc = iface.as_jni_type();
            self.insert_type_descriptor(&iface_desc);
        }

        for ann in &class.annotations {
            self.collect_annotation(ann);
        }

        for field in &class.fields {
            self.collect_field(&class_desc, field);
        }

        for method in &class.methods {
            self.collect_method(&class_desc, method);
        }
    }

    fn finalize(self) -> Result<DexIndexPools, DexError> {
        let (strings, mut string_index) = self.strings.into_vec();
        for (raw, normalized) in self.string_aliases {
            if let Some(&idx) = string_index.get(&normalized) {
                string_index.insert(raw, idx);
            }
        }

        // `type_ids` is ordered by `string_idx`, not by descriptor text. Those
        // coincide for ASCII descriptors, but a class or type renamed to
        // something outside the BMP does not have to agree with the pool's
        // UTF-16 ordering, so take the order from the indices themselves.
        let mut type_entries = Vec::with_capacity(self.type_descriptors.len());
        for desc in self.type_descriptors.into_iter() {
            let string_idx = *string_index.get(&desc).ok_or_else(|| {
                DexError::new(&format!("missing string for type descriptor {desc}"))
            })?;
            type_entries.push((desc, string_idx));
        }
        type_entries.sort_by_key(|(_, string_idx)| *string_idx);

        let mut types = Vec::with_capacity(type_entries.len());
        let mut type_index = HashMap::with_capacity(type_entries.len());
        for (idx, (desc, string_idx)) in type_entries.into_iter().enumerate() {
            types.push(TypeEntry {
                descriptor: desc.clone(),
                string_idx,
            });
            type_index.insert(desc, idx as u32);
        }

        let mut proto_entries = Vec::with_capacity(self.proto_keys.len());
        for key in self.proto_keys.into_iter() {
            let shorty_idx = *string_index
                .get(key.shorty())
                .ok_or_else(|| DexError::new("missing string for shorty"))?;
            let return_type_idx = *type_index
                .get(key.return_type())
                .ok_or_else(|| DexError::new("missing type for prototype return"))?;
            let mut params = Vec::with_capacity(key.parameters().len());
            for param in key.parameters() {
                let idx = *type_index
                    .get(param)
                    .ok_or_else(|| DexError::new("missing type for prototype param"))?;
                params.push(idx);
            }
            proto_entries.push((key, ProtoEntry {
                shorty_idx,
                return_type_idx,
                parameters: params,
            }));
        }
        proto_entries.sort_by(|a, b| cmp_proto_entries(&a.1, &b.1));

        let mut protos = Vec::with_capacity(proto_entries.len());
        let mut proto_index_map = HashMap::with_capacity(proto_entries.len());
        for (idx, (key, entry)) in proto_entries.into_iter().enumerate() {
            protos.push(entry);
            proto_index_map.insert(key, idx as u32);
        }

        // Like `method_ids` below, `field_ids` is ordered by the resolved
        // indices rather than by the descriptors and names behind them: a field
        // named outside the BMP would otherwise be placed by scalar order while
        // its `name_idx` came from the UTF-16-ordered pool.
        let mut keyed_fields = Vec::with_capacity(self.field_keys.len());
        for key in self.field_keys.into_iter() {
            let class_idx = *type_index
                .get(key.class_descriptor())
                .ok_or_else(|| DexError::new("missing type for field class"))?;
            let type_idx = *type_index
                .get(key.type_descriptor())
                .ok_or_else(|| DexError::new("missing type for field"))?;
            let name_idx = *string_index
                .get(key.name())
                .ok_or_else(|| DexError::new("missing string for field name"))?;
            keyed_fields.push((key, class_idx, name_idx, type_idx));
        }
        keyed_fields.sort_by_key(|(_, class_idx, name_idx, type_idx)| {
            (*class_idx, *name_idx, *type_idx)
        });

        let mut fields = Vec::with_capacity(keyed_fields.len());
        let mut field_index_map = HashMap::with_capacity(keyed_fields.len());
        for (key, class_idx, name_idx, type_idx) in keyed_fields {
            let idx = fields.len() as u32;
            fields.push(FieldEntry {
                class_idx,
                type_idx,
                name_idx,
            });
            field_index_map.insert(key, idx);
        }

        let mut methods = Vec::with_capacity(self.method_keys.len());
        let mut method_index_map = HashMap::with_capacity(self.method_keys.len());
        let mut keyed_methods = Vec::with_capacity(self.method_keys.len());
        for key in self.method_keys.into_iter() {
            let class_idx = *type_index
                .get(key.class_descriptor())
                .ok_or_else(|| DexError::new("missing type for method class"))?;
            let name_idx = *string_index
                .get(key.name())
                .ok_or_else(|| DexError::new("missing string for method name"))?;
            let proto_idx = *proto_index_map
                .get(key.prototype())
                .ok_or_else(|| DexError::new("missing prototype for method"))?;
            keyed_methods.push((key, class_idx, name_idx, proto_idx));
        }
        keyed_methods.sort_by(|a, b| {
            (a.1, a.2, a.3).cmp(&(b.1, b.2, b.3))
        });
        for (key, class_idx, name_idx, proto_idx) in keyed_methods {
            let idx = methods.len() as u32;
            methods.push(MethodEntry {
                class_idx,
                proto_idx,
                name_idx,
            });
            method_index_map.insert(key, idx);
        }

        let mut method_handles = Vec::with_capacity(self.method_handle_keys.len());
        let mut method_handle_index = HashMap::with_capacity(self.method_handle_keys.len());
        for key in self.method_handle_keys.into_iter() {
            let target_id = match &key.target {
                MethodHandleTarget::Field(field_key) => *field_index_map
                    .get(field_key)
                    .ok_or_else(|| DexError::new("missing field for method handle"))?,
                MethodHandleTarget::Method(method_key) => *method_index_map
                    .get(method_key)
                    .ok_or_else(|| DexError::new("missing method for method handle"))?,
            };
            let idx = method_handles.len() as u32;
            method_handles.push(MethodHandle {
                handle_type: key.handle_type,
                unused: 0,
                field_or_method_id: target_id,
            });
            method_handle_index.insert(key, idx);
        }

        let mut call_sites = Vec::with_capacity(self.call_site_keys.len());
        let mut call_site_index = HashMap::with_capacity(self.call_site_keys.len());
        for key in self.call_site_keys.into_iter() {
            // The bootstrap method handle is implied by the smali literal as
            // `invoke-static {bootstrap_method}`. Look it up via its synthesized key.
            let handle_key = MethodHandleKey {
                handle_type: 0x04,
                target: MethodHandleTarget::Method(key.bootstrap_method.clone()),
            };
            let bootstrap_handle_idx = *method_handle_index.get(&handle_key).ok_or_else(|| {
                DexError::new("missing method handle for call site bootstrap")
            })?;
            let method_name_idx = *string_index.get(&key.method_name).ok_or_else(|| {
                DexError::new("missing string for call site method name")
            })?;
            let method_type_idx = *proto_index_map.get(&key.method_proto).ok_or_else(|| {
                DexError::new("missing prototype for call site method type")
            })?;
            let idx = call_sites.len() as u32;
            call_sites.push(CallSiteId {
                bootstrap_method_handle_idx: bootstrap_handle_idx,
                method_name_idx,
                method_type_idx,
                args: Vec::new(),
            });
            call_site_index.insert(key, idx);
        }

        Ok(DexIndexPools {
            strings,
            string_index,
            types,
            type_index,
            protos,
            proto_index: proto_index_map,
            fields,
            field_index: field_index_map,
            methods,
            method_index: method_index_map,
            method_handles,
            method_handle_index,
            call_sites,
            call_site_index,
            annotation_elements: self.annotation_elements,
        })
    }

    fn collect_field(&mut self, class_desc: &str, field: &SmaliField) {
        self.strings.insert(&field.name);
        if let Some(init) = &field.initial_value {
            self.collect_literal(init);
        }
        self.collect_annotations(&field.annotations);

        let field_type = canonical_type_descriptor(&field.signature);
        self.insert_type_descriptor(&field_type);
        let key = FieldKey::new(class_desc.to_string(), field.name.clone(), field_type);
        self.field_keys.insert(key);
    }

    fn collect_method(&mut self, class_desc: &str, method: &SmaliMethod) {
        self.strings.insert(&method.name);
        self.collect_annotations(&method.annotations);
        for param in &method.params {
            if let Some(name) = &param.name {
                self.strings.insert(name);
            }
            self.collect_annotations(&param.annotations);
        }

        for op in &method.ops {
            match op {
                SmaliOp::Catch(CatchDirective::Catch { exception, .. }) => {
                    self.insert_type_descriptor(exception);
                }
                SmaliOp::Catch(_) => {}
                SmaliOp::Op(dex_op) => self.collect_dex_op(dex_op),
                SmaliOp::Local {
                    name,
                    descriptor,
                    signature,
                    ..
                } => {
                    if let Some(name) = name {
                        self.strings.insert(name);
                    }
                    if let Some(desc) = descriptor {
                        self.insert_type_descriptor(desc);
                    }
                    if let Some(sig) = signature {
                        self.strings.insert(sig);
                    }
                }
                _ => {}
            }
        }

        let proto_key = PrototypeKey::from_signature(&method.signature);
        self.register_proto_components(&proto_key);
        self.proto_keys.insert(proto_key.clone());
        let key = MethodKey::new(class_desc.to_string(), method.name.clone(), proto_key);
        self.insert_method_key(key);
    }

    fn insert_method_key(&mut self, key: MethodKey) {
        if self.method_key_set.insert(key.clone()) {
            self.method_keys.push(key);
        }
    }

    fn collect_dex_op(&mut self, op: &DexOp) {
        match op {
            DexOp::ConstString { value, .. } | DexOp::ConstStringJumbo { value, .. } => {
                let normalized = unescape_smali_string(value);
                if normalized != *value {
                    self.string_aliases
                        .entry(value.clone())
                        .or_insert_with(|| normalized.clone());
                }
                self.strings.insert(normalized);
            }
            DexOp::ConstClass { class, .. }
            | DexOp::CheckCast { class, .. }
            | DexOp::InstanceOf { class, .. }
            | DexOp::NewInstance { class, .. }
            | DexOp::NewArray { class, .. }
            | DexOp::FilledNewArray { class, .. }
            | DexOp::FilledNewArrayRange { class, .. } => {
                self.insert_type_descriptor(class);
            }
            DexOp::IGet { field, .. }
            | DexOp::IGetWide { field, .. }
            | DexOp::IGetObject { field, .. }
            | DexOp::IGetBoolean { field, .. }
            | DexOp::IGetByte { field, .. }
            | DexOp::IGetChar { field, .. }
            | DexOp::IGetShort { field, .. }
            | DexOp::IPut { field, .. }
            | DexOp::IPutWide { field, .. }
            | DexOp::IPutObject { field, .. }
            | DexOp::IPutBoolean { field, .. }
            | DexOp::IPutByte { field, .. }
            | DexOp::IPutChar { field, .. }
            | DexOp::IPutShort { field, .. }
            | DexOp::SGet { field, .. }
            | DexOp::SGetWide { field, .. }
            | DexOp::SGetObject { field, .. }
            | DexOp::SGetBoolean { field, .. }
            | DexOp::SGetByte { field, .. }
            | DexOp::SGetChar { field, .. }
            | DexOp::SGetShort { field, .. }
            | DexOp::SPut { field, .. }
            | DexOp::SPutWide { field, .. }
            | DexOp::SPutObject { field, .. }
            | DexOp::SPutBoolean { field, .. }
            | DexOp::SPutByte { field, .. }
            | DexOp::SPutChar { field, .. }
            | DexOp::SPutShort { field, .. } => {
                self.collect_field_ref(field);
            }
            DexOp::InvokeVirtual { method, .. }
            | DexOp::InvokeSuper { method, .. }
            | DexOp::InvokeInterface { method, .. }
            | DexOp::InvokeVirtualRange { method, .. }
            | DexOp::InvokeSuperRange { method, .. }
            | DexOp::InvokeDirectRange { method, .. }
            | DexOp::InvokeStaticRange { method, .. }
            | DexOp::InvokeInterfaceRange { method, .. }
            | DexOp::InvokeDirect { method, .. }
            | DexOp::InvokeStatic { method, .. } => {
                self.collect_method_ref(method);
            }
            DexOp::InvokePolymorphic { method, proto, .. }
            | DexOp::InvokePolymorphicRange { method, proto, .. } => {
                self.collect_method_ref(method);
                self.collect_proto_descriptor(proto);
            }
            DexOp::InvokeCustom { call_site, .. } | DexOp::InvokeCustomRange { call_site, .. } => {
                self.strings.insert(call_site);
                self.collect_call_site_literal(call_site);
            }
            DexOp::ConstMethodHandle { method_handle, .. } => {
                self.strings.insert(method_handle);
                self.collect_method_handle_literal(method_handle);
            }
            DexOp::ConstMethodType { proto, .. } => {
                self.collect_proto_descriptor(proto);
            }
            _ => {}
        }
    }

    fn collect_field_ref(&mut self, field: &FieldRef) {
        self.insert_type_descriptor(&field.class);
        self.insert_type_descriptor(&field.descriptor);
        self.strings.insert(&field.name);
        let key = FieldKey::new(
            field.class.clone(),
            field.name.clone(),
            field.descriptor.clone(),
        );
        self.field_keys.insert(key);
    }

    fn collect_method_ref(&mut self, method: &MethodRef) {
        self.insert_type_descriptor(&method.class);
        self.strings.insert(&method.name);
        let signature = MethodSignature::from_jni(&method.descriptor);
        let proto_key = PrototypeKey::from_signature(&signature);
        self.register_proto_components(&proto_key);
        self.proto_keys.insert(proto_key.clone());
        let key = MethodKey::new(method.class.clone(), method.name.clone(), proto_key);
        self.insert_method_key(key);
    }

    fn collect_proto_descriptor(&mut self, descriptor: &str) {
        let signature = MethodSignature::from_jni(descriptor);
        let proto_key = PrototypeKey::from_signature(&signature);
        self.register_proto_components(&proto_key);
        self.proto_keys.insert(proto_key);
    }

    fn register_proto_components(&mut self, proto_key: &PrototypeKey) {
        self.strings.insert(proto_key.shorty());
        self.insert_type_descriptor(proto_key.return_type());
        for param in proto_key.parameters() {
            self.insert_type_descriptor(param);
        }
    }

    fn collect_annotation(&mut self, ann: &SmaliAnnotation) {
        let ty = canonical_type_descriptor(&ann.annotation_type);
        self.insert_type_descriptor(&ty);
        for element in &ann.elements {
            self.strings.insert(&element.name);
            self.collect_annotation_value(&element.value);
        }
    }

    fn collect_annotations(&mut self, annotations: &[SmaliAnnotation]) {
        for ann in annotations {
            self.collect_annotation(ann);
        }
    }

    fn register_enum_reference(
        &mut self,
        class_desc: &str,
        field_name: &str,
        field_type: &str,
    ) {
        self.insert_type_descriptor(class_desc);
        self.strings.insert(field_name);
        let key = FieldKey::new(
            class_desc.to_string(),
            field_name.to_string(),
            field_type.to_string(),
        );
        self.field_keys.insert(key);
    }

    fn collect_annotation_value(&mut self, value: &AnnotationValue) {
        match value {
            AnnotationValue::Single(v) => {
                if let Some((class_desc, field_name, field_type)) =
                    parse_enum_literal_components(v)
                {
                    self.register_enum_reference(&class_desc, &field_name, &field_type);
                } else if let Some(handle_key) = parse_method_handle_literal_unquoted(v) {
                    self.register_method_handle(handle_key);
                } else if let Some(signature) = parse_method_type_literal_unquoted(v) {
                    self.collect_method_type_signature(&signature);
                } else if let Some((class_desc, name, signature)) = parse_method_literal_components(v)
                {
                    let method = MethodRef {
                        class: class_desc,
                        name,
                        descriptor: signature.to_jni(),
                    };
                    self.collect_method_ref(&method);
                } else if let Some((class_desc, name, field_type)) =
                    parse_field_literal_components(v)
                {
                    let field = FieldRef {
                        class: class_desc,
                        name,
                        descriptor: field_type,
                    };
                    self.collect_field_ref(&field);
                } else if let Some(parsed) = parse_smali_string_literal(v) {
                    self.strings.insert(parsed);
                } else {
                    self.strings.insert(v);
                    if looks_like_type_descriptor(v.trim()) {
                        self.insert_type_descriptor(v.trim());
                    }
                }
            }
            AnnotationValue::Array(values) => {
                for v in values {
                    if let Some((class_desc, field_name, field_type)) =
                        parse_enum_literal_components(v)
                    {
                        self.register_enum_reference(&class_desc, &field_name, &field_type);
                        continue;
                    }
                    if let Some(handle_key) = parse_method_handle_literal_unquoted(v) {
                        self.register_method_handle(handle_key);
                        continue;
                    }
                    if let Some(signature) = parse_method_type_literal_unquoted(v) {
                        self.collect_method_type_signature(&signature);
                        continue;
                    }
                    if let Some((class_desc, name, signature)) = parse_method_literal_components(v) {
                        let method = MethodRef {
                            class: class_desc,
                            name,
                            descriptor: signature.to_jni(),
                        };
                        self.collect_method_ref(&method);
                        continue;
                    }
                    if let Some((class_desc, name, field_type)) =
                        parse_field_literal_components(v)
                    {
                        let field = FieldRef {
                            class: class_desc,
                            name,
                            descriptor: field_type,
                        };
                        self.collect_field_ref(&field);
                        continue;
                    }
                    if let Some(parsed) = parse_smali_string_literal(v) {
                        self.strings.insert(parsed);
                    } else {
                        self.strings.insert(v);
                        if looks_like_type_descriptor(v.trim()) {
                            self.insert_type_descriptor(v.trim());
                        }
                    }
                }
            }
            AnnotationValue::SubAnnotation(sub) => self.collect_annotation(sub),
            AnnotationValue::Enum(obj, name) => {
                let desc = canonical_object_descriptor(obj);
                self.register_enum_reference(&desc, name, &desc);
            }
        }
    }

    fn collect_method_handle_literal(&mut self, literal: &str) {
        if let Some(key) = parse_method_handle_literal(literal) {
            self.register_method_handle(key);
        } else if let Some(parsed) = parse_method_handle_descriptor(literal) {
            match parsed {
                ParsedMemberRef::Method(method) => self.collect_parsed_method(&method),
                ParsedMemberRef::Field(field) => self.collect_parsed_field(&field),
            }
        }
    }

    fn collect_method_type_signature(&mut self, signature: &MethodSignature) {
        let proto_key = PrototypeKey::from_signature(signature);
        self.register_proto_components(&proto_key);
        self.proto_keys.insert(proto_key);
    }

    fn register_method_handle(&mut self, key: MethodHandleKey) {
        match &key.target {
            MethodHandleTarget::Field(field_key) => {
                self.insert_type_descriptor(field_key.class_descriptor());
                self.insert_type_descriptor(field_key.type_descriptor());
                self.strings.insert(field_key.name());
                self.field_keys.insert(field_key.clone());
            }
            MethodHandleTarget::Method(method_key) => {
                self.insert_type_descriptor(method_key.class_descriptor());
                self.strings.insert(method_key.name());
                self.register_proto_components(method_key.prototype());
                self.proto_keys.insert(method_key.prototype().clone());
                self.insert_method_key(method_key.clone());
            }
        }
        self.method_handle_keys.insert(key);
    }

    fn collect_call_site_literal(&mut self, literal: &str) {
        if let Some(descriptor) = parse_call_site_descriptor(literal) {
            self.collect_parsed_method(&descriptor.bootstrap);
            self.strings.insert(&descriptor.method_name);
            let proto_key = PrototypeKey::from_signature(&descriptor.method_proto);
            self.register_proto_components(&proto_key);
            self.proto_keys.insert(proto_key.clone());

            // Smali's invoke-custom literal implies an invoke-static method handle
            // for the bootstrap method.
            let bootstrap_proto_key = PrototypeKey::from_signature(&descriptor.bootstrap.proto);
            let bootstrap_method_key = MethodKey::new(
                descriptor.bootstrap.class_desc.clone(),
                descriptor.bootstrap.name.clone(),
                bootstrap_proto_key,
            );
            self.register_method_handle(MethodHandleKey {
                handle_type: 0x04, // invoke-static
                target: MethodHandleTarget::Method(bootstrap_method_key.clone()),
            });

            self.call_site_keys.insert(CallSiteKey {
                bootstrap_method: bootstrap_method_key,
                method_name: descriptor.method_name,
                method_proto: proto_key,
            });
        }
    }

    fn collect_parsed_method(&mut self, method: &ParsedMethodRef) {
        self.insert_type_descriptor(&method.class_desc);
        self.strings.insert(&method.name);
        let proto_key = PrototypeKey::from_signature(&method.proto);
        self.register_proto_components(&proto_key);
        self.proto_keys.insert(proto_key.clone());
        let key = MethodKey::new(method.class_desc.clone(), method.name.clone(), proto_key);
        self.method_keys.push(key);
    }

    fn collect_parsed_field(&mut self, field: &ParsedFieldRef) {
        self.insert_type_descriptor(&field.class_desc);
        self.insert_type_descriptor(&field.type_desc);
        self.strings.insert(&field.name);
        let key = FieldKey::new(
            field.class_desc.clone(),
            field.name.clone(),
            field.type_desc.clone(),
        );
        self.field_keys.insert(key);
    }

    fn insert_type_descriptor(&mut self, desc: &str) {
        if desc.is_empty() {
            return;
        }
        self.strings.insert(desc);
        self.type_descriptors.insert(desc.to_string());
    }

    fn collect_literal(&mut self, literal: &str) {
        let trimmed = literal.trim();
        if trimmed.is_empty() {
            return;
        }
        if let Ok((_, entries)) = parse_java_array(trimmed) {
            for entry in entries {
                self.collect_literal(entry.trim());
            }
            return;
        }
        if let Some(parsed) = parse_smali_string_literal(trimmed) {
            self.strings.insert(parsed);
            return;
        }
        if looks_like_type_descriptor(trimmed) {
            self.insert_type_descriptor(trimmed);
        }
        self.strings.insert(trimmed);
    }
}

fn build_class_def_plans_order(
    classes: &[SmaliClass],
    order: &[usize],
    pools: &DexIndexPools,
) -> Result<Vec<ClassDefPlan>, DexError> {
    let mut plans = Vec::with_capacity(classes.len());

    for &idx in order {
        let class = &classes[idx];
        let class_desc = class.name.as_jni_type();
        let class_idx = pools
            .type_index(&class_desc)
            .ok_or_else(|| DexError::new(&format!("missing type for class {class_desc}")))?;
        let class_idx_usize = usize::try_from(class_idx)
            .map_err(|_| DexError::new("class index does not fit in usize"))?;

        let super_desc = class.super_class.as_jni_type();
        let superclass_idx = pools
            .type_index(&super_desc)
            .ok_or_else(|| DexError::new(&format!("missing type for superclass {super_desc}")))?;
        let superclass_idx_usize = usize::try_from(superclass_idx)
            .map_err(|_| DexError::new("superclass index does not fit in usize"))?;

        let access_flags = access_flags_from_modifiers(&class.modifiers);

        let source_file_idx = if let Some(source) = &class.source {
            pools
                .string_index(source)
                .map(|idx| usize::try_from(idx).expect("string idx fits usize"))
                .unwrap_or(NO_INDEX)
        } else {
            NO_INDEX
        };

        let interfaces: Vec<usize> = class
            .implements
            .iter()
            .map(|iface| type_idx_usize(pools, &iface.as_jni_type()))
            .collect::<Result<Vec<_>, _>>()?;

        let interfaces = if interfaces.is_empty() {
            None
        } else {
            Some(TypeList::from_type_ids(interfaces))
        };

        let item = ClassDefItem {
            class_idx: class_idx_usize,
            access_flags,
            superclass_idx: superclass_idx_usize,
            interfaces,
            source_file_idx,
            annotations: None,
            class_data: None,
            static_values: None,
        };

        plans.push(ClassDefPlan::new(class_idx, item));
    }

    Ok(plans)
}

fn topo_sort_class_indices(classes: &[SmaliClass]) -> Vec<usize> {
    let mut index_by_desc = HashMap::with_capacity(classes.len());
    for (idx, class) in classes.iter().enumerate() {
        index_by_desc.insert(class.name.as_jni_type(), idx);
    }

    let mut edges = vec![Vec::<usize>::new(); classes.len()];
    let mut indegree = vec![0usize; classes.len()];

    let mut add_edge = |from: usize, to: usize| {
        if from == to {
            return;
        }
        if edges[from].contains(&to) {
            return;
        }
        edges[from].push(to);
        indegree[to] += 1;
    };

    for (idx, class) in classes.iter().enumerate() {
        let super_desc = class.super_class.as_jni_type();
        if let Some(&super_idx) = index_by_desc.get(&super_desc) {
            add_edge(super_idx, idx);
        }
        for interface in &class.implements {
            let interface_desc = interface.as_jni_type();
            if let Some(&iface_idx) = index_by_desc.get(&interface_desc) {
                add_edge(iface_idx, idx);
            }
        }
    }

    let mut queue = VecDeque::new();
    for (idx, &deg) in indegree.iter().enumerate() {
        if deg == 0 {
            queue.push_back(idx);
        }
    }

    let mut order = Vec::with_capacity(classes.len());
    while let Some(idx) = queue.pop_front() {
        order.push(idx);
        for &child in &edges[idx] {
            indegree[child] -= 1;
            if indegree[child] == 0 {
                queue.push_back(child);
            }
        }
    }

    if order.len() < classes.len() {
        let mut seen = vec![false; classes.len()];
        for &idx in &order {
            seen[idx] = true;
        }
        for (idx, was_seen) in seen.iter().enumerate().take(classes.len()) {
            if !*was_seen {
                order.push(idx);
            }
        }
    }

    order
}

fn type_idx_usize(pools: &DexIndexPools, desc: &str) -> Result<usize, DexError> {
    let idx = pools
        .type_index(desc)
        .ok_or_else(|| DexError::new(&format!("missing type for descriptor {desc}")))?;
    usize::try_from(idx).map_err(|_| DexError::new("type index does not fit in usize"))
}

fn access_flags_from_modifiers(modifiers: &[Modifier]) -> u32 {
    let mut flags = 0u32;
    for modifier in modifiers {
        match modifier {
            Modifier::Public => flags |= crate::dex::dex_file::ACC_PUBLIC,
            Modifier::Private => flags |= crate::dex::dex_file::ACC_PRIVATE,
            Modifier::Protected => flags |= crate::dex::dex_file::ACC_PROTECTED,
            Modifier::Static => flags |= crate::dex::dex_file::ACC_STATIC,
            Modifier::Final => flags |= crate::dex::dex_file::ACC_FINAL,
            Modifier::Synchronized => flags |= crate::dex::dex_file::ACC_SYNCHRONIZED,
            Modifier::Volatile => flags |= crate::dex::dex_file::ACC_VOLATILE,
            Modifier::Bridge => flags |= crate::dex::dex_file::ACC_BRIDGE,
            Modifier::Transient => flags |= crate::dex::dex_file::ACC_TRANSIENT,
            Modifier::Varargs => flags |= crate::dex::dex_file::ACC_VARARGS,
            Modifier::Native => flags |= crate::dex::dex_file::ACC_NATIVE,
            Modifier::Interface => flags |= crate::dex::dex_file::ACC_INTERFACE,
            Modifier::Abstract => flags |= crate::dex::dex_file::ACC_ABSTRACT,
            Modifier::Strict => flags |= crate::dex::dex_file::ACC_STRICT,
            Modifier::Synthetic => flags |= crate::dex::dex_file::ACC_SYNTHETIC,
            Modifier::Annotation => flags |= crate::dex::dex_file::ACC_ANNOTATION,
            Modifier::Enum => flags |= crate::dex::dex_file::ACC_ENUM,
            Modifier::Constructor => flags |= crate::dex::dex_file::ACC_CONSTRUCTOR,
            Modifier::DeclaredSynchronized => {
                flags |= crate::dex::dex_file::ACC_DECLARED_SYNCHRONIZED
            }
        }
    }
    flags
}

/// Order two pool strings the way `string_ids` must be sorted.
///
/// The spec says "sorted by string contents, using UTF-16 code point values",
/// which reads like Unicode scalar order — what Rust's `str: Ord` gives — but
/// ART's `DexFileVerifier` compares UTF-16 *code units*. The two agree across
/// the whole BMP and disagree in exactly one place: a supplementary character
/// (>= U+10000) is encoded as a surrogate pair starting in `0xD800..=0xDBFF`,
/// which is *below* the BMP range `0xE000..=0xFFFF` even though its scalar
/// value is far above it. So any string starting in the private-use area or
/// beyond sorts on the wrong side of any string starting with a supplementary
/// character, and ART rejects the entire file:
///
/// ```text
/// Failure to verify dex file: Out-of-order string_ids: '<a>' then '<b>'
/// ```
///
/// `Iterator::cmp` supplies the shorter-is-less tie-break DEX also wants.
fn cmp_dex_strings(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

// PulseAPK modification, 2026-12-15. Deduplicate borrowed names before
// allocating or doing UTF-16 comparisons. Only distinct strings need sorting.
#[derive(Default, Clone)]
struct StringCollector(std::collections::HashSet<String>);

impl StringCollector {
    fn insert<S: AsRef<str>>(&mut self, value: S) {
        let value = value.as_ref();
        if !self.0.contains(value) {
            self.0.insert(value.to_owned());
        }
    }

    fn into_vec(self) -> (Vec<String>, HashMap<String, u32>) {
        let mut strings: Vec<_> = self.0.into_iter().collect();
        strings.sort_unstable_by(|a, b| {
            if a.is_ascii() && b.is_ascii() {
                a.cmp(b)
            } else {
                cmp_dex_strings(a, b)
            }
        });
        let index = strings.iter().enumerate()
            .map(|(i, s)| (s.clone(), i as u32)).collect();
        (strings, index)
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, PartialOrd, Ord)]
struct PrototypeKey {
    shorty: String,
    return_type: String,
    parameters: Vec<String>,
}

impl PrototypeKey {
    fn from_signature(sig: &crate::types::MethodSignature) -> Self {
        let return_type = canonical_type_descriptor(&sig.result);
        let mut parameters = Vec::with_capacity(sig.args.len());
        for arg in &sig.args {
            parameters.push(canonical_type_descriptor(arg));
        }
        let mut shorty = String::new();
        shorty.push(shorty_char(&sig.result));
        for arg in &sig.args {
            shorty.push(shorty_char(arg));
        }
        PrototypeKey {
            shorty,
            return_type,
            parameters,
        }
    }

    fn shorty(&self) -> &str {
        &self.shorty
    }

    fn return_type(&self) -> &str {
        &self.return_type
    }

    fn parameters(&self) -> &[String] {
        &self.parameters
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
struct FieldKey {
    class_descriptor: String,
    name: String,
    type_descriptor: String,
}

impl FieldKey {
    fn new(class_descriptor: String, name: String, type_descriptor: String) -> Self {
        FieldKey {
            class_descriptor,
            name,
            type_descriptor,
        }
    }

    fn class_descriptor(&self) -> &str {
        &self.class_descriptor
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn type_descriptor(&self) -> &str {
        &self.type_descriptor
    }
}

impl Ord for FieldKey {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.class_descriptor
            .cmp(&other.class_descriptor)
            .then_with(|| self.name.cmp(&other.name))
            .then_with(|| self.type_descriptor.cmp(&other.type_descriptor))
    }
}

impl PartialOrd for FieldKey {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, PartialOrd, Ord)]
struct MethodKey {
    class_descriptor: String,
    name: String,
    prototype: PrototypeKey,
}

impl MethodKey {
    fn new(class_descriptor: String, name: String, prototype: PrototypeKey) -> Self {
        MethodKey {
            class_descriptor,
            name,
            prototype,
        }
    }

    fn class_descriptor(&self) -> &str {
        &self.class_descriptor
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn prototype(&self) -> &PrototypeKey {
        &self.prototype
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, PartialOrd, Ord)]
enum MethodHandleTarget {
    Field(FieldKey),
    Method(MethodKey),
}

#[derive(Debug, Clone, Eq, PartialEq, Hash, PartialOrd, Ord)]
struct MethodHandleKey {
    handle_type: u16,
    target: MethodHandleTarget,
}

/// Identifies a call site for deduplication during pool construction.
///
/// In the smali surface syntax the bootstrap method handle is implicit (always
/// `invoke-static` of the named method), so we only need to remember the bootstrap
/// method, the dynamic method name, and its prototype to uniquely identify the call site.
#[derive(Debug, Clone, Eq, PartialEq, Hash, PartialOrd, Ord)]
struct CallSiteKey {
    bootstrap_method: MethodKey,
    method_name: String,
    method_proto: PrototypeKey,
}

fn shorty_char(sig: &TypeSignature) -> char {
    match sig {
        TypeSignature::Void => 'V',
        TypeSignature::Bool => 'Z',
        TypeSignature::Byte => 'B',
        TypeSignature::Char => 'C',
        TypeSignature::Short => 'S',
        TypeSignature::Int => 'I',
        TypeSignature::Long => 'J',
        TypeSignature::Float => 'F',
        TypeSignature::Double => 'D',
        _ => 'L',
    }
}

fn canonical_type_descriptor(sig: &TypeSignature) -> String {
    match sig {
        TypeSignature::Array(inner) => format!("[{}", canonical_type_descriptor(inner)),
        TypeSignature::Object(obj) => canonical_object_descriptor(obj),
        TypeSignature::Bool
        | TypeSignature::Byte
        | TypeSignature::Char
        | TypeSignature::Short
        | TypeSignature::Int
        | TypeSignature::Long
        | TypeSignature::Float
        | TypeSignature::Double
        | TypeSignature::Void => sig.to_jni(),
        TypeSignature::TypeParameters(_, rest) => canonical_type_descriptor(rest),
        TypeSignature::TypeParameter(_, inner) => canonical_type_descriptor(inner),
        TypeSignature::TypeVariableSignature(_)
        | TypeSignature::WildcardPlus
        | TypeSignature::WildcardMinus
        | TypeSignature::WildcardStar => "Ljava/lang/Object;".to_string(),
    }
}

fn canonical_object_descriptor(obj: &ObjectIdentifier) -> String {
    let mut s = String::from("L");
    s.push_str(&obj.class_name);
    if let Some(suffix) = &obj.suffix {
        s.push('.');
        s.push_str(suffix);
    }
    s.push(';');
    s
}

#[derive(Debug)]
struct ParsedMethodRef {
    class_desc: String,
    name: String,
    proto: MethodSignature,
}

#[derive(Debug)]
struct ParsedFieldRef {
    class_desc: String,
    name: String,
    type_desc: String,
}

#[derive(Debug)]
enum ParsedMemberRef {
    Method(ParsedMethodRef),
    Field(ParsedFieldRef),
}

#[derive(Debug)]
struct CallSiteDescriptor {
    bootstrap: ParsedMethodRef,
    method_name: String,
    method_proto: MethodSignature,
}

fn parse_method_handle_descriptor(literal: &str) -> Option<ParsedMemberRef> {
    let trimmed = literal.trim_matches('"').trim();
    if let Some(parsed) = parse_member_ref_literal(trimmed) {
        return Some(parsed);
    }
    for (idx, ch) in trimmed.char_indices() {
        if ch == 'L'
            && let Some(parsed) = parse_member_ref_literal(&trimmed[idx..])
        {
            return Some(parsed);
        }
    }
    None
}

fn parse_method_type_literal(literal: &str) -> Option<MethodSignature> {
    let trimmed = literal.trim().trim_matches('"');
    if !trimmed.starts_with('(') {
        return None;
    }
    let (rest, signature) = parse_methodsignature(trimmed).ok()?;
    if rest.trim().is_empty() {
        Some(signature)
    } else {
        None
    }
}

fn parse_method_type_literal_unquoted(literal: &str) -> Option<MethodSignature> {
    let trimmed = literal.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') {
        return None;
    }
    parse_method_type_literal(literal)
}

fn parse_method_handle_literal(literal: &str) -> Option<MethodHandleKey> {
    const KINDS: [(&str, u16); 9] = [
        ("static-put", 0x00),
        ("static-get", 0x01),
        ("instance-put", 0x02),
        ("instance-get", 0x03),
        ("invoke-static", 0x04),
        ("invoke-instance", 0x05),
        ("invoke-direct", 0x06),
        ("invoke-constructor", 0x07),
        ("invoke-interface", 0x08),
    ];
    let trimmed = literal.trim().trim_matches('"');
    let mut handle_type = None;
    let mut rest = trimmed;
    for (name, kind) in KINDS {
        if let Some(stripped) = trimmed.strip_prefix(name) {
            handle_type = Some(kind);
            rest = stripped.trim();
            break;
        }
    }
    let handle_type = handle_type?;
    if let Some(at_pos) = rest.find('@') {
        rest = rest[at_pos + 1..].trim();
    }
    if let Some(comma_pos) = rest.find(',') {
        rest = rest[comma_pos + 1..].trim();
    }
    let member_start = rest.find('L').map(|pos| &rest[pos..])?;
    let member = parse_member_ref_literal(member_start)?;
    let target = match member {
        ParsedMemberRef::Field(field) => {
            if handle_type > 0x03 {
                return None;
            }
            let key = FieldKey::new(field.class_desc, field.name, field.type_desc);
            MethodHandleTarget::Field(key)
        }
        ParsedMemberRef::Method(method) => {
            if handle_type <= 0x03 {
                return None;
            }
            let proto_key = PrototypeKey::from_signature(&method.proto);
            let key = MethodKey::new(method.class_desc, method.name, proto_key);
            MethodHandleTarget::Method(key)
        }
    };
    Some(MethodHandleKey {
        handle_type,
        target,
    })
}

fn parse_method_handle_literal_unquoted(literal: &str) -> Option<MethodHandleKey> {
    let trimmed = literal.trim();
    if trimmed.starts_with('"') && trimmed.ends_with('"') {
        return None;
    }
    parse_method_handle_literal(literal)
}

fn parse_call_site_descriptor(literal: &str) -> Option<CallSiteDescriptor> {
    let trimmed = literal.trim_matches('"').trim();
    let (bootstrap_part, target_part) = trimmed.split_once("::")?;
    let bootstrap = match parse_member_ref_literal(bootstrap_part.trim())? {
        ParsedMemberRef::Method(method) => method,
        ParsedMemberRef::Field(_) => return None,
    };
    let (method_name, method_proto) = parse_method_name_and_proto(target_part.trim())?;
    Some(CallSiteDescriptor {
        bootstrap,
        method_name,
        method_proto,
    })
}

fn parse_member_ref_literal(text: &str) -> Option<ParsedMemberRef> {
    let trimmed = text.trim();
    if !trimmed.starts_with('L') {
        return None;
    }
    let arrow_idx = trimmed.find("->")?;
    let class_desc = trimmed[..arrow_idx].trim().to_string();
    let remainder = trimmed[arrow_idx + 2..].trim();
    if let Some(paren_idx) = remainder.find('(') {
        let name = remainder[..paren_idx].trim().to_string();
        let descriptor_slice = &remainder[paren_idx..];
        let (_, signature) = parse_methodsignature(descriptor_slice).ok()?;
        return Some(ParsedMemberRef::Method(ParsedMethodRef {
            class_desc,
            name,
            proto: signature,
        }));
    }
    if let Some(colon_idx) = remainder.find(':') {
        let name = remainder[..colon_idx].trim().to_string();
        let descriptor_slice = &remainder[colon_idx + 1..];
        let (_, type_sig) = parse_typesignature(descriptor_slice).ok()?;
        let type_desc = canonical_type_descriptor(&type_sig);
        return Some(ParsedMemberRef::Field(ParsedFieldRef {
            class_desc,
            name,
            type_desc,
        }));
    }
    None
}

fn parse_method_name_and_proto(text: &str) -> Option<(String, MethodSignature)> {
    let trimmed = text.trim();
    let paren_idx = trimmed.find('(')?;
    let name = trimmed[..paren_idx].trim().to_string();
    let descriptor_slice = &trimmed[paren_idx..];
    let (_, signature) = parse_methodsignature(descriptor_slice).ok()?;
    Some((name, signature))
}

fn align_to(value: u32, alignment: u32) -> u32 {
    if alignment <= 1 {
        return value;
    }
    let mask = alignment - 1;
    (value + mask) & !mask
}

fn default_encoded_value(signature: &TypeSignature) -> EncodedValue {
    match signature {
        TypeSignature::Bool => EncodedValue::Boolean(false),
        TypeSignature::Byte => EncodedValue::Byte(0),
        TypeSignature::Short => EncodedValue::Short(0),
        TypeSignature::Char => EncodedValue::Char(0),
        TypeSignature::Int => EncodedValue::Int(0),
        TypeSignature::Long => EncodedValue::Long(0),
        TypeSignature::Float => EncodedValue::Float(0.0),
        TypeSignature::Double => EncodedValue::Double(0.0),
        _ => EncodedValue::Null,
    }
}

fn ensure_len(buf: &mut Vec<u8>, target: usize) {
    if buf.len() > target {
        panic!("buffer advanced past target offset");
    }
    if buf.len() < target {
        buf.resize(target, 0);
    }
}

fn overwrite_u32(buf: &mut [u8], position: usize, value: u32) {
    let bytes = value.to_le_bytes();
    buf[position..position + 4].copy_from_slice(&bytes);
}

fn build_static_value_array(
    class: &SmaliClass,
    pools: &DexIndexPools,
) -> Result<Option<Vec<EncodedValue>>, DexError> {
    let mut entries: Vec<(u32, Option<EncodedValue>, TypeSignature)> = Vec::new();
    let class_desc = class.name.as_jni_type();
    for field in &class.fields {
        if !field
            .modifiers
            .iter()
            .any(|m| matches!(m, Modifier::Static))
        {
            continue;
        }
        if let Some(init) = &field.initial_value {
            let value = literal_to_encoded_value(init, &field.signature, pools)?.ok_or_else(|| {
                DexError::new(&format!(
                    "invalid static field initial value for {}->{}:{} = {}",
                    class_desc,
                    field.name,
                    canonical_type_descriptor(&field.signature),
                    init
                ))
            })?;
            let field_type = canonical_type_descriptor(&field.signature);
            let field_idx = pools
                .field_index(&class_desc, &field.name, &field_type)
                .ok_or_else(|| DexError::new("missing field index for static value"))?;
            entries.push((field_idx, Some(value), field.signature.clone()));
        } else {
            let field_type = canonical_type_descriptor(&field.signature);
            let field_idx = pools
                .field_index(&class_desc, &field.name, &field_type)
                .ok_or_else(|| DexError::new("missing field index for static value"))?;
            entries.push((field_idx, None, field.signature.clone()));
        }
    }
    if entries.is_empty() {
        return Ok(None);
    }
    entries.sort_by_key(|(idx, _, _)| *idx);

    let last_with_value = entries
        .iter()
        .rposition(|(_, value, _)| value.is_some());
    let Some(last_index) = last_with_value else {
        return Ok(None);
    };

    let mut values = Vec::with_capacity(last_index + 1);
    for (_, value, signature) in entries.into_iter().take(last_index + 1) {
        if let Some(value) = value {
            values.push(value);
        } else {
            values.push(default_encoded_value(&signature));
        }
    }
    Ok(Some(values))
}

fn build_class_data_item(
    class: &SmaliClass,
    pools: &DexIndexPools,
    class_plan_idx: usize,
    assembler: &MethodAssembler<PoolIndexResolver<'_>>,
    data_builder: &mut DataSectionBuilder,
    pending_code: &mut Vec<PendingCodeAssignment>,
) -> Result<Option<ClassDataItem>, DexError> {
    let class_desc = class.name.as_jni_type();

    let mut static_fields = Vec::new();
    let mut instance_fields = Vec::new();
    for field in &class.fields {
        let field_type = canonical_type_descriptor(&field.signature);
        let field_idx = pools
            .field_index(&class_desc, &field.name, &field_type)
            .ok_or_else(|| DexError::new("missing field index for class data"))?;
        let field_idx = usize::try_from(field_idx)
            .map_err(|_| DexError::new("field index does not fit in usize"))?;
        let encoded = EncodedField {
            field_idx,
            access_flags: field_access_flags(&field.modifiers),
        };
        if field
            .modifiers
            .iter()
            .any(|m| matches!(m, Modifier::Static))
        {
            static_fields.push(encoded);
        } else {
            instance_fields.push(encoded);
        }
    }
    static_fields.sort_by_key(|f| f.field_idx);
    instance_fields.sort_by_key(|f| f.field_idx);

    let mut direct_methods = Vec::new();
    let mut virtual_methods = Vec::new();
    let mut seen_method_indices = std::collections::HashSet::new();
    for method in &class.methods {
        let needs_code = method_requires_code(method);

        let method_idx = pools
            .method_index(&class_desc, &method.name, &method.signature)
            .ok_or_else(|| DexError::new("missing method index for class data"))?;
        let method_idx = usize::try_from(method_idx)
            .map_err(|_| DexError::new("method index does not fit in usize"))?;
        if !seen_method_indices.insert(method_idx) {
            let msg = format!(
                "duplicate method in {}->{}{}",
                class_desc,
                method.name,
                method.signature.to_jni()
            );
            return Err(DexError::new(&msg));
        }

        let encoded = EncodedMethod {
            method_idx,
            access_flags: method_access_flags(method),
            code_off: 0,
            code: None,
        };

        let is_direct = is_direct_method(method);
        if needs_code {
            let code_item = assemble_concrete_method(&class_desc, method, assembler, pools)?;
            let chunk_index = data_builder.add_code_item(class_plan_idx, method_idx, &code_item)?;
            pending_code.push(PendingCodeAssignment {
                class_plan_idx,
                method_idx,
                is_direct,
                chunk_index,
            });
        }

        if is_direct {
            direct_methods.push(encoded);
        } else {
            virtual_methods.push(encoded);
        }
    }
    direct_methods.sort_by_key(|m| m.method_idx);
    virtual_methods.sort_by_key(|m| m.method_idx);

    if static_fields.is_empty()
        && instance_fields.is_empty()
        && direct_methods.is_empty()
        && virtual_methods.is_empty()
    {
        return Ok(None);
    }

    Ok(Some(ClassDataItem {
        static_fields,
        instance_fields,
        direct_methods,
        virtual_methods,
    }))
}

fn build_class_annotations(
    class: &SmaliClass,
    class_plan_idx: usize,
    pools: &DexIndexPools,
    builder: &mut DataSectionBuilder,
) -> Result<(), DexError> {
    let class_desc = class.name.as_jni_type();
    let class_annotations = write_annotation_set_chunk(&class.annotations, pools, builder)?;

    let mut field_entries = Vec::new();
    for field in &class.fields {
        if field.annotations.is_empty() {
            continue;
        }
        let field_type = canonical_type_descriptor(&field.signature);
        let field_idx = pools
            .field_index(&class_desc, &field.name, &field_type)
            .ok_or_else(|| DexError::new("missing field index for annotated field"))?;
        let set_idx = write_annotation_set_chunk(&field.annotations, pools, builder)?
            .expect("annotation set created for non-empty annotations");
        field_entries.push((field_idx, set_idx));
    }

    field_entries.sort_by_key(|(idx, _)| *idx);

    let mut method_entries = Vec::new();
    let mut parameter_entries = Vec::new();

    for method in &class.methods {
        let method_idx = pools
            .method_index(&class_desc, &method.name, &method.signature)
            .ok_or_else(|| DexError::new("missing method index for annotated method"))?;

        if !method.annotations.is_empty() {
            let set_idx = write_annotation_set_chunk(&method.annotations, pools, builder)?
                .expect("annotation set created for non-empty method annotations");
            method_entries.push((method_idx, set_idx));
        }

        let mut param_set_indices = Vec::with_capacity(method.params.len());
        for param in &method.params {
            if param.annotations.is_empty() {
                param_set_indices.push(None);
            } else {
                let set_idx = write_annotation_set_chunk(&param.annotations, pools, builder)?
                    .expect("annotation set created for parameter annotations");
                param_set_indices.push(Some(set_idx));
            }
        }
        if param_set_indices.iter().any(|entry| entry.is_some()) {
            let list_idx = write_annotation_set_ref_list_chunk(&param_set_indices, builder);
            parameter_entries.push((method_idx, list_idx));
        }
    }

    method_entries.sort_by_key(|(idx, _)| *idx);
    parameter_entries.sort_by_key(|(idx, _)| *idx);

    if class_annotations.is_none()
        && field_entries.is_empty()
        && method_entries.is_empty()
        && parameter_entries.is_empty()
    {
        return Ok(());
    }

    write_annotations_directory_chunk(
        class_plan_idx,
        class_annotations,
        &field_entries,
        &method_entries,
        &parameter_entries,
        builder,
    );

    Ok(())
}

fn assign_code_offsets(
    builder: &mut DataSectionBuilder,
    data_base: u32,
    class_defs: &mut [ClassDefPlan],
    pending: &[PendingCodeAssignment],
) -> Result<(), DexError> {
    if pending.is_empty() {
        return Ok(());
    }
    let planned_offsets = builder.planned_offsets();
    for entry in pending {
        let chunk = builder
            .chunks
            .get_mut(entry.chunk_index)
            .ok_or_else(|| DexError::new("code chunk missing during offset assignment"))?;
        let relative = planned_offsets
            .get(entry.chunk_index)
            .copied()
            .ok_or_else(|| DexError::new("missing planned offset for code chunk"))?;
        let code_off = data_base
            .checked_add(relative)
            .ok_or_else(|| DexError::new("code offset overflow"))?;
        patch_debug_info_pointer(chunk, code_off)?;
        let class_data = class_defs[entry.class_plan_idx]
            .class_data
            .as_mut()
            .ok_or_else(|| DexError::new("class data missing during code offset assignment"))?;
        let methods = if entry.is_direct {
            &mut class_data.direct_methods
        } else {
            &mut class_data.virtual_methods
        };
        let encoded = methods
            .iter_mut()
            .find(|m| m.method_idx == entry.method_idx)
            .ok_or_else(|| DexError::new("encoded method missing during code offset assignment"))?;
        encoded.code_off = code_off;
    }
    Ok(())
}

fn validate_method_code_assignments(
    classes: &[SmaliClass],
    class_defs: &[ClassDefPlan],
    pools: &DexIndexPools,
) -> Result<(), DexError> {
    for class in classes {
        if class.methods.is_empty() {
            continue;
        }
        let class_desc = class.name.as_jni_type();
        let class_idx = pools
            .type_index(&class_desc)
            .ok_or_else(|| DexError::new("missing type index for class"))?;
        let Some(class_def) = class_defs.iter().find(|def| def.class_idx == class_idx) else {
            return Err(DexError::new("missing class def for method validation"));
        };
        let Some(class_data) = class_def.class_data.as_ref() else {
            let msg = format!("missing class data for {}", class_desc);
            return Err(DexError::new(&msg));
        };
        for method in &class.methods {
            if !method_requires_code(method) {
                continue;
            }
            let method_idx = pools
                .method_index(&class_desc, &method.name, &method.signature)
                .ok_or_else(|| DexError::new("missing method index for validation"))?;
            let method_idx = usize::try_from(method_idx)
                .map_err(|_| DexError::new("method index does not fit in usize"))?;
            let encoded = class_data
                .direct_methods
                .iter()
                .chain(class_data.virtual_methods.iter())
                .find(|m| m.method_idx == method_idx)
                .ok_or_else(|| DexError::new("encoded method missing during validation"))?;
            if encoded.code_off == 0 {
                let msg = format!(
                    "missing code for {}->{}{}",
                    class_desc,
                    method.name,
                    method.signature.to_jni()
                );
                return Err(DexError::new(&msg));
            }
        }
    }
    Ok(())
}

fn patch_debug_info_pointer(chunk: &mut DataChunk, code_off: u32) -> Result<(), DexError> {
    if chunk.bytes.len() < 12 {
        return Ok(());
    }
    let mut buf = [0u8; 4];
    buf.copy_from_slice(&chunk.bytes[8..12]);
    let current = u32::from_le_bytes(buf);
    if current == 0 {
        return Ok(());
    }
    let absolute = code_off
        .checked_add(current)
        .ok_or_else(|| DexError::new("debug info offset overflow"))?;
    chunk.bytes[8..12].copy_from_slice(&absolute.to_le_bytes());
    Ok(())
}

const EMIT_DEBUG_INFO: bool = true;

fn assemble_concrete_method(
    class_desc: &str,
    method: &SmaliMethod,
    assembler: &MethodAssembler<PoolIndexResolver<'_>>,
    pools: &DexIndexPools,
) -> Result<CodeItem, DexError> {
    let assembly = assembler.assemble_method(class_desc, method)?;
    let (tries, handlers) = build_try_items(method, &assembly.label_offsets, pools)?;
    let debug_info = if EMIT_DEBUG_INFO {
        build_debug_info(class_desc, method, pools, &assembly)?
    } else {
        None
    };
    Ok(CodeItem::new(
        assembly.registers_size,
        assembly.ins_size,
        assembly.outs_size,
        assembly.encoded_code_units,
        tries,
        handlers,
        debug_info,
    ))
}

#[derive(Default)]
struct TryHandlerAccumulator {
    typed: Vec<(String, String)>,
    catch_all: Option<String>,
}

fn build_try_items(
    method: &SmaliMethod,
    label_offsets: &HashMap<String, u32>,
    pools: &DexIndexPools,
) -> Result<(Vec<TryItem>, Vec<EncodedCatchHandler>), DexError> {
    let mut accumulators: BTreeMap<(String, String), TryHandlerAccumulator> = BTreeMap::new();

    for op in &method.ops {
        if let SmaliOp::Catch(directive) = op {
            match directive {
                CatchDirective::Catch {
                    exception,
                    try_range,
                    handler,
                } => {
                    let key = (try_range.start.0.clone(), try_range.end.0.clone());
                    let entry = accumulators.entry(key).or_default();
                    entry.typed.push((exception.clone(), handler.0.clone()));
                }
                CatchDirective::CatchAll { try_range, handler } => {
                    let key = (try_range.start.0.clone(), try_range.end.0.clone());
                    let entry = accumulators.entry(key).or_default();
                    if entry.catch_all.is_some() {
                        return Err(DexError::new("duplicate catchall for the same try range"));
                    }
                    entry.catch_all = Some(handler.0.clone());
                }
            }
        }
    }

    if accumulators.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }

    let mut handlers = Vec::with_capacity(accumulators.len());
    let mut tries = Vec::with_capacity(accumulators.len());

    for ((start_label, end_label), acc) in accumulators {
        if acc.typed.is_empty() && acc.catch_all.is_none() {
            continue;
        }
        let start = resolve_label_offset(&start_label, label_offsets, "try start")?;
        let end = resolve_label_offset(&end_label, label_offsets, "try end")?;
        if end <= start {
            return Err(DexError::new(&format!(
                "try range {:} .. {:} has non-positive length",
                start_label, end_label
            )));
        }
        let insn_span = end - start;
        if insn_span > u16::MAX as u32 {
            return Err(DexError::new(
                "try range exceeds maximum encodable instruction span",
            ));
        }

        let mut typed_pairs = Vec::with_capacity(acc.typed.len());
        for (exception_desc, handler_label) in acc.typed {
            let type_idx = pools
                .type_index(&exception_desc)
                .ok_or_else(|| DexError::new("missing type index for catch handler"))?;
            let type_idx = usize::try_from(type_idx)
                .map_err(|_| DexError::new("type index does not fit in usize"))?;
            let addr = resolve_label_offset(&handler_label, label_offsets, "catch handler")?;
            typed_pairs.push(EncodedTypeAddrPair { type_idx, addr });
        }
        let catch_all_addr = if let Some(label) = acc.catch_all {
            Some(resolve_label_offset(
                &label,
                label_offsets,
                "catchall handler",
            )?)
        } else {
            None
        };

        let handler_idx = handlers.len();
        handlers.push(EncodedCatchHandler {
            handlers: typed_pairs,
            catch_all_addr,
        });
        tries.push(TryItem {
            start_addr: start,
            insn_count: insn_span as u16,
            handler_off: 0,
            handler_idx: Some(handler_idx),
        });
    }

    tries.sort_by_key(|t| t.start_addr);
    Ok((tries, handlers))
}

fn resolve_label_offset(
    label: &str,
    label_offsets: &HashMap<String, u32>,
    context: &str,
) -> Result<u32, DexError> {
    label_offsets.get(label).copied().ok_or_else(|| {
        DexError::new(&format!(
            "label :{} referenced in {} not defined",
            label, context
        ))
    })
}

fn build_debug_info(
    class_desc: &str,
    method: &SmaliMethod,
    pools: &DexIndexPools,
    assembly: &MethodAssemblyResult,
) -> Result<Option<DebugInfo>, DexError> {
    let mut line_events = assembly.line_events.clone();
    line_events.sort_by_key(|event| event.offset_cu);
    let mut debug_events = assembly.debug_events.clone();
    debug_events.sort_by_key(|event| event.offset_cu);

    let line_start = line_events
        .first()
        .map(|event| event.line)
        .or_else(|| {
            method.ops.iter().find_map(|op| {
                if let SmaliOp::Line(line) = op {
                    Some(*line)
                } else {
                    None
                }
            })
        })
        .unwrap_or(0);

    let mut parameter_names = Vec::with_capacity(method.params.len());
    let mut has_names = false;
    for param in &method.params {
        if let Some(name) = &param.name {
            let idx = pools
                .string_index(name)
                .ok_or_else(|| DexError::new("missing string index for parameter"))?;
            parameter_names.push(Some(idx));
            has_names = true;
        } else {
            parameter_names.push(None);
        }
    }

    let has_lines = !line_events.is_empty();
    let has_debug_directives = !debug_events.is_empty();
    if !has_lines && !has_names && !has_debug_directives {
        return Ok(None);
    }

    let debug_opcodes = encode_debug_opcodes(line_start, &line_events, &debug_events, pools)?;
    validate_debug_opcodes(&debug_opcodes, pools, class_desc, method)?;

    Ok(Some(DebugInfo {
        line_start,
        parameter_names,
        debug_opcodes,
    }))
}

fn validate_debug_opcodes(
    opcodes: &[u8],
    pools: &DexIndexPools,
    class_desc: &str,
    method: &SmaliMethod,
) -> Result<(), DexError> {
    let method_sig = method.signature.to_jni();
    let method_id = format!("{class_desc}->{}{}", method.name, method_sig);
    let mut ix = 0usize;
    while ix < opcodes.len() {
        let opcode = opcodes[ix];
        ix += 1;
        match opcode {
            DBG_END_SEQUENCE => return Ok(()),
            DBG_ADVANCE_PC => {
                read_uleb128_checked(opcodes, &mut ix, "advance_pc", &method_id)?;
            }
            DBG_ADVANCE_LINE => {
                read_sleb128_checked(opcodes, &mut ix, "advance_line", &method_id)?;
            }
            DBG_START_LOCAL => {
                read_uleb128_checked(opcodes, &mut ix, "start_local register", &method_id)?;
                let name_idx =
                    read_uleb128p1_checked(opcodes, &mut ix, "start_local name", &method_id)?;
                validate_string_index(pools, name_idx, "local name", &method_id)?;
                let type_idx =
                    read_uleb128p1_checked(opcodes, &mut ix, "start_local type", &method_id)?;
                validate_type_index(pools, type_idx, "local type", &method_id)?;
            }
            DBG_START_LOCAL_EXTENDED => {
                read_uleb128_checked(opcodes, &mut ix, "start_local_ext register", &method_id)?;
                let name_idx = read_uleb128p1_checked(
                    opcodes,
                    &mut ix,
                    "start_local_ext name",
                    &method_id,
                )?;
                validate_string_index(pools, name_idx, "local name", &method_id)?;
                let type_idx = read_uleb128p1_checked(
                    opcodes,
                    &mut ix,
                    "start_local_ext type",
                    &method_id,
                )?;
                validate_type_index(pools, type_idx, "local type", &method_id)?;
                let sig_idx = read_uleb128p1_checked(
                    opcodes,
                    &mut ix,
                    "start_local_ext signature",
                    &method_id,
                )?;
                validate_string_index(pools, sig_idx, "local signature", &method_id)?;
            }
            DBG_END_LOCAL | DBG_RESTART_LOCAL => {
                read_uleb128_checked(opcodes, &mut ix, "local register", &method_id)?;
            }
            DBG_SET_PROLOGUE_END | DBG_SET_EPILOGUE_BEGIN => {}
            DBG_SET_FILE => {
                let idx = read_uleb128p1_checked(opcodes, &mut ix, "set_file", &method_id)?;
                validate_string_index(pools, idx, "source file", &method_id)?;
            }
            other => {
                if other >= DBG_FIRST_SPECIAL {
                    // no payload
                } else {
                    return Err(DexError::new(&format!(
                        "unknown debug opcode 0x{other:02x} in {method_id}"
                    )));
                }
            }
        }
    }
    // The writer always appends DBG_END_SEQUENCE, so allow missing terminator here.
    Ok(())
}

fn read_uleb128_checked(
    bytes: &[u8],
    ix: &mut usize,
    context: &str,
    method_id: &str,
) -> Result<u32, DexError> {
    if *ix >= bytes.len() {
        return Err(DexError::new(&format!(
            "debug info truncated reading {context} in {method_id}"
        )));
    }
    let (val, size) = decode_uleb128(&bytes[*ix..]);
    if size == 0 || *ix + size > bytes.len() {
        return Err(DexError::new(&format!(
            "debug info invalid uleb128 for {context} in {method_id}"
        )));
    }
    *ix += size;
    Ok(val)
}

fn read_sleb128_checked(
    bytes: &[u8],
    ix: &mut usize,
    context: &str,
    method_id: &str,
) -> Result<i32, DexError> {
    if *ix >= bytes.len() {
        return Err(DexError::new(&format!(
            "debug info truncated reading {context} in {method_id}"
        )));
    }
    let (val, size) = decode_sleb128(&bytes[*ix..]);
    if size == 0 || *ix + size > bytes.len() {
        return Err(DexError::new(&format!(
            "debug info invalid sleb128 for {context} in {method_id}"
        )));
    }
    *ix += size;
    Ok(val)
}

fn read_uleb128p1_checked(
    bytes: &[u8],
    ix: &mut usize,
    context: &str,
    method_id: &str,
) -> Result<i32, DexError> {
    if *ix >= bytes.len() {
        return Err(DexError::new(&format!(
            "debug info truncated reading {context} in {method_id}"
        )));
    }
    let (val, size) = decode_uleb128p1(&bytes[*ix..]);
    if size == 0 || *ix + size > bytes.len() {
        return Err(DexError::new(&format!(
            "debug info invalid uleb128p1 for {context} in {method_id}"
        )));
    }
    *ix += size;
    Ok(val)
}

fn validate_string_index(
    pools: &DexIndexPools,
    idx: i32,
    context: &str,
    method_id: &str,
) -> Result<(), DexError> {
    if idx < 0 {
        return Ok(());
    }
    let idx = idx as usize;
    if idx >= pools.strings.len() {
        return Err(DexError::new(&format!(
            "debug info {context} index out of range in {method_id}: {idx} >= {}",
            pools.strings.len()
        )));
    }
    Ok(())
}

fn validate_type_index(
    pools: &DexIndexPools,
    idx: i32,
    context: &str,
    method_id: &str,
) -> Result<(), DexError> {
    if idx < 0 {
        return Ok(());
    }
    let idx = idx as usize;
    if idx >= pools.types.len() {
        return Err(DexError::new(&format!(
            "debug info {context} index out of range in {method_id}: {idx} >= {}",
            pools.types.len()
        )));
    }
    Ok(())
}

fn append_position_delta(
    ops: &mut Vec<u8>,
    target_pc: u32,
    target_line: u32,
    last_pc: u32,
    last_line: u32,
) {
    let mut pc_delta = target_pc.saturating_sub(last_pc);
    let mut line_delta = target_line as i32 - last_line as i32;

    while line_delta < DBG_LINE_BASE {
        ops.push(DBG_ADVANCE_LINE);
        write_sleb128(ops, -(DBG_LINE_RANGE as i32));
        line_delta += DBG_LINE_RANGE as i32;
    }
    while line_delta >= DBG_LINE_BASE + DBG_LINE_RANGE as i32 {
        ops.push(DBG_ADVANCE_LINE);
        write_sleb128(ops, DBG_LINE_RANGE as i32);
        line_delta -= DBG_LINE_RANGE as i32;
    }

    while pc_delta >= DBG_LINE_RANGE as u32 {
        let step = pc_delta - (DBG_LINE_RANGE as u32 - 1);
        ops.push(DBG_ADVANCE_PC);
        write_uleb128(ops, step);
        pc_delta -= step;
    }

    let special = DBG_FIRST_SPECIAL
        + ((line_delta - DBG_LINE_BASE) as u8)
        + (DBG_LINE_RANGE * pc_delta as u8);
    ops.push(special);
}

fn encode_debug_opcodes(
    line_start: u32,
    line_events: &[LineEvent],
    debug_events: &[DebugDirectiveEvent],
    pools: &DexIndexPools,
) -> Result<Vec<u8>, DexError> {
    let mut ops = Vec::new();
    let mut current_pc = 0u32;
    let mut current_line = line_start;
    let mut line_iter = line_events.iter().peekable();
    let mut directive_iter = debug_events.iter().peekable();

    while line_iter.peek().is_some() || directive_iter.peek().is_some() {
        let take_line = match (line_iter.peek(), directive_iter.peek()) {
            (Some(line), Some(dir)) => line.offset_cu <= dir.offset_cu,
            (Some(_), None) => true,
            (None, Some(_)) => false,
            (None, None) => false,
        };

        if take_line {
            let event = line_iter.next().unwrap();
            append_position_delta(
                &mut ops,
                event.offset_cu,
                event.line,
                current_pc,
                current_line,
            );
            current_pc = event.offset_cu;
            current_line = event.line;
        } else if let Some(event) = directive_iter.next() {
            advance_pc(&mut ops, &mut current_pc, event.offset_cu)?;
            encode_debug_directive(&mut ops, event, pools)?;
        }
    }

    ops.push(DBG_END_SEQUENCE);
    Ok(ops)
}

fn advance_pc(ops: &mut Vec<u8>, current_pc: &mut u32, target: u32) -> Result<(), DexError> {
    if target < *current_pc {
        return Err(DexError::new(
            "debug directive cannot move backwards in code",
        ));
    }
    if target == *current_pc {
        return Ok(());
    }
    ops.push(DBG_ADVANCE_PC);
    write_uleb128(ops, target - *current_pc);
    *current_pc = target;
    Ok(())
}

fn encode_debug_directive(
    ops: &mut Vec<u8>,
    event: &DebugDirectiveEvent,
    pools: &DexIndexPools,
) -> Result<(), DexError> {
    match &event.directive {
        DebugDirective::PrologueEnd => ops.push(DBG_SET_PROLOGUE_END),
        DebugDirective::EpilogueBegin => ops.push(DBG_SET_EPILOGUE_BEGIN),
        DebugDirective::StartLocal {
            register,
            name,
            descriptor,
            signature,
        } => {
            let name_idx = lookup_string_index(pools, name.as_deref(), "local name")?;
            let type_idx = lookup_type_index(pools, descriptor.as_deref(), "local type")?;
            let reg = *register as u32;
            if let Some(sig) = signature {
                let sig_idx = lookup_string_index(pools, Some(sig), "local signature")?;
                ops.push(DBG_START_LOCAL_EXTENDED);
                write_uleb128(ops, reg);
                write_uleb128p1(ops, name_idx);
                write_uleb128p1(ops, type_idx);
                write_uleb128p1(ops, sig_idx);
            } else {
                ops.push(DBG_START_LOCAL);
                write_uleb128(ops, reg);
                write_uleb128p1(ops, name_idx);
                write_uleb128p1(ops, type_idx);
            }
        }
        DebugDirective::EndLocal { register } => {
            ops.push(DBG_END_LOCAL);
            write_uleb128(ops, *register as u32);
        }
        DebugDirective::RestartLocal { register } => {
            ops.push(DBG_RESTART_LOCAL);
            write_uleb128(ops, *register as u32);
        }
    }
    Ok(())
}

fn lookup_string_index(
    pools: &DexIndexPools,
    value: Option<&str>,
    context: &str,
) -> Result<i32, DexError> {
    if let Some(val) = value {
        pools
            .string_index(val)
            .map(|idx| idx as i32)
            .ok_or_else(|| DexError::new(&format!("missing string index for {context}")))
    } else {
        Ok(-1)
    }
}

fn lookup_type_index(
    pools: &DexIndexPools,
    value: Option<&str>,
    context: &str,
) -> Result<i32, DexError> {
    if let Some(desc) = value {
        pools
            .type_index(desc)
            .map(|idx| idx as i32)
            .ok_or_else(|| DexError::new(&format!("missing type index for {context}")))
    } else {
        Ok(-1)
    }
}

fn write_annotation_set_chunk(
    annotations: &[SmaliAnnotation],
    pools: &DexIndexPools,
    builder: &mut DataSectionBuilder,
) -> Result<Option<usize>, DexError> {
    if annotations.is_empty() {
        return Ok(None);
    }

    let mut item_entries = Vec::with_capacity(annotations.len());
    for ann in annotations {
        let item = encode_annotation_item(ann, pools)?;
        let type_idx = item.annotation.type_idx;
        let mut bytes = Vec::new();
        item.write(&mut bytes);
        let chunk_idx = builder.push_chunk(DataChunk {
            owner: DataChunkOwner::AnnotationItem,
            kind: DataChunkKind::AnnotationItem,
            align: 1,
            offset: 0,
            bytes,
            fixups: Vec::new(),
        });
        item_entries.push((type_idx, chunk_idx));
    }

    item_entries.sort_by_key(|(type_idx, _)| *type_idx);

    let mut set_bytes = Vec::new();
    write_u4(&mut set_bytes, item_entries.len() as u32);
    let mut fixups = Vec::new();
    for (_, idx) in item_entries {
        let pos = set_bytes.len();
        write_u4(&mut set_bytes, 0);
        fixups.push(ChunkFixup {
            position: pos,
            target_chunk: idx,
        });
    }

    let chunk_idx = builder.push_chunk(DataChunk {
        owner: DataChunkOwner::AnnotationSet,
        kind: DataChunkKind::AnnotationSet,
        align: 4,
        offset: 0,
        bytes: set_bytes,
        fixups,
    });

    Ok(Some(chunk_idx))
}

fn encode_annotation_item(
    annotation: &SmaliAnnotation,
    pools: &DexIndexPools,
) -> Result<AnnotationItem, DexError> {
    let annotation_payload = encode_annotation_payload(annotation, pools)?;
    let visibility = encode_annotation_visibility(&annotation.visibility);
    Ok(AnnotationItem {
        visibility,
        annotation: annotation_payload,
    })
}

fn encode_annotation_payload(
    annotation: &SmaliAnnotation,
    pools: &DexIndexPools,
) -> Result<EncodedAnnotation, DexError> {
    let type_desc = canonical_type_descriptor(&annotation.annotation_type);
    let type_idx = pools
        .type_index(&type_desc)
        .ok_or_else(|| DexError::new("missing type index for annotation"))?;
    let mut elements = Vec::with_capacity(annotation.elements.len());
    for element in &annotation.elements {
        let name_idx = pools
            .string_index(&element.name)
            .ok_or_else(|| DexError::new("missing string index for annotation element"))?;
        let expected_type = pools.annotation_element_type(&type_desc, &element.name);
        let value = encode_annotation_value(&element.value, pools, expected_type)?;
        elements.push(DexAnnotationElement { name_idx, value });
    }
    elements.sort_by_key(|el| el.name_idx);
    Ok(EncodedAnnotation { type_idx, elements })
}

fn encode_annotation_visibility(vis: &AnnotationVisibility) -> u8 {
    match vis {
        AnnotationVisibility::Build => 0x00,
        AnnotationVisibility::Runtime => 0x01,
        AnnotationVisibility::System => 0x02,
    }
}

fn encode_annotation_value(
    value: &AnnotationValue,
    pools: &DexIndexPools,
    expected_type: Option<&TypeSignature>,
) -> Result<EncodedValue, DexError> {
    match value {
        AnnotationValue::Single(literal) => {
            if let Some(sig) = expected_type
                && let Some(encoded) = literal_to_encoded_value(literal, sig, pools)?
            {
                return Ok(encoded);
            }
            encode_annotation_literal(literal, pools)
        }
        AnnotationValue::Array(entries) => {
            let mut values = Vec::with_capacity(entries.len());
            let element_sig = match expected_type {
                Some(TypeSignature::Array(inner)) => Some(inner.as_ref()),
                _ => None,
            };
            for entry in entries {
                if let Some(sig) = element_sig
                    && let Some(encoded) = literal_to_encoded_value(entry, sig, pools)?
                {
                    values.push(encoded);
                    continue;
                }
                values.push(encode_annotation_literal(entry, pools)?);
            }
            Ok(EncodedValue::Array(values))
        }
        AnnotationValue::SubAnnotation(sub) => {
            let payload = encode_annotation_payload(sub, pools)?;
            Ok(EncodedValue::Annotation(payload))
        }
        AnnotationValue::Enum(obj, name) => {
            let class_desc = canonical_object_descriptor(obj);
            let field_type = class_desc.clone();
            let field_idx = pools
                .field_index(&class_desc, name, &field_type)
                .ok_or_else(|| DexError::new("missing enum field index"))?;
            Ok(EncodedValue::Enum(field_idx))
        }
    }
}

fn encode_annotation_literal(
    literal: &str,
    pools: &DexIndexPools,
) -> Result<EncodedValue, DexError> {
    let trimmed = literal.trim();
    if trimmed.is_empty() {
        return Err(DexError::new("empty annotation literal"));
    }

    if let Some(ch) = parse_char_literal(trimmed) {
        return Ok(EncodedValue::Char(ch as u16));
    }

    if trimmed.eq_ignore_ascii_case("true") {
        return Ok(EncodedValue::Boolean(true));
    }
    if trimmed.eq_ignore_ascii_case("false") {
        return Ok(EncodedValue::Boolean(false));
    }
    if trimmed.eq_ignore_ascii_case("null") {
        return Ok(EncodedValue::Null);
    }

    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2
        && let Some(parsed) = parse_smali_string_literal(trimmed) {
            let idx = pools.string_index(&parsed).ok_or_else(|| {
                DexError::new(&format!("missing string literal '{}' in pool", parsed))
            })?;
            return Ok(EncodedValue::String(idx));
        }

    if looks_like_type_descriptor(trimmed)
        && let Some(idx) = pools.type_index(trimmed) {
            return Ok(EncodedValue::Type(idx));
        }
    if let Some((class_desc, field_name, field_type)) = parse_enum_literal_components(trimmed) {
        let field_idx = pools
            .field_index(&class_desc, &field_name, &field_type)
            .ok_or_else(|| DexError::new("missing enum field index"))?;
        return Ok(EncodedValue::Enum(field_idx));
    }
    if let Some(handle_key) = parse_method_handle_literal_unquoted(trimmed) {
        let idx = pools
            .method_handle_index(&handle_key)
            .ok_or_else(|| DexError::new("missing method handle index"))?;
        return Ok(EncodedValue::MethodHandle(idx));
    }
    if let Some(signature) = parse_method_type_literal_unquoted(trimmed) {
        let idx = pools
            .proto_index(&signature)
            .ok_or_else(|| DexError::new("missing proto index for method type"))?;
        return Ok(EncodedValue::MethodType(idx));
    }
    if let Some((class_desc, field_name, signature)) = parse_method_literal_components(trimmed) {
        let method_idx = pools
            .method_index(&class_desc, &field_name, &signature)
            .ok_or_else(|| DexError::new("missing method index"))?;
        return Ok(EncodedValue::Method(method_idx));
    }
    if let Some((class_desc, field_name, field_type)) = parse_field_literal_components(trimmed) {
        let field_idx = pools
            .field_index(&class_desc, &field_name, &field_type)
            .ok_or_else(|| DexError::new("missing field index"))?;
        return Ok(EncodedValue::Field(field_idx));
    }

    let has_float_suffix = trimmed.ends_with('f') || trimmed.ends_with('F');
    let has_double_suffix = trimmed.ends_with('d') || trimmed.ends_with('D');
    let looks_fractional = has_float_suffix
        || has_double_suffix
        || trimmed.contains('.')
        || trimmed.contains('e')
        || trimmed.contains('E')
        || trimmed.contains('p')
        || trimmed.contains('P');
    if looks_fractional {
        if has_float_suffix
            && let Some(value) = parse_float_literal(trimmed) {
                return Ok(EncodedValue::Float(value));
            }
        if let Some(value) = parse_double_literal(trimmed) {
            return Ok(EncodedValue::Double(value));
        }
        if !has_float_suffix
            && let Some(value) = parse_float_literal(trimmed) {
                return Ok(EncodedValue::Float(value));
            }
    }

    if let Ok((_, value)) = parse_literal_int::<i32>(trim_numeric_literal_suffix(trimmed)) {
        return Ok(EncodedValue::Int(value));
    }
    if let Ok((_, value)) = parse_literal_int::<i64>(trim_numeric_literal_suffix(trimmed)) {
        return Ok(EncodedValue::Long(value));
    }

    if let Some(parsed) = parse_smali_string_literal(trimmed) {
        let idx = pools.string_index(&parsed).ok_or_else(|| {
            DexError::new(&format!("missing string literal '{}' in pool", parsed))
        })?;
        return Ok(EncodedValue::String(idx));
    }

    Err(DexError::new(&format!(
        "unsupported annotation literal: {trimmed}"
    )))
}

fn looks_like_type_descriptor(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    if value.contains("->") || value.contains(':') {
        return false;
    }
    if value.starts_with('L') && value.ends_with(';') {
        return true;
    }
    if value.starts_with('[') {
        return true;
    }
    matches!(
        value.chars().next().unwrap(),
        'V' | 'Z' | 'B' | 'S' | 'C' | 'I' | 'J' | 'F' | 'D'
    )
}

fn parse_enum_literal_components(literal: &str) -> Option<(String, String, String)> {
    let trimmed = literal.trim();
    let rest = trimmed.strip_prefix(".enum").unwrap_or(trimmed).trim();
    let (class_part, remainder) = rest.split_once("->")?;
    let (name_part, type_part) = remainder.split_once(':')?;
    Some((
        class_part.trim().to_string(),
        name_part.trim().to_string(),
        type_part.trim().to_string(),
    ))
}

fn parse_method_literal_components(literal: &str) -> Option<(String, String, MethodSignature)> {
    let trimmed = literal.trim();
    let (class_part, remainder) = trimmed.split_once("->")?;
    if !class_part.trim_start().starts_with('L') {
        return None;
    }
    let open_paren = remainder.find('(')?;
    let name_part = &remainder[..open_paren];
    let descriptor_part = &remainder[open_paren..];
    let (rest, signature) = parse_methodsignature(descriptor_part).ok()?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some((
        class_part.trim().to_string(),
        name_part.trim().to_string(),
        signature,
    ))
}

fn parse_field_literal_components(literal: &str) -> Option<(String, String, String)> {
    let trimmed = literal.trim();
    let (class_part, remainder) = trimmed.split_once("->")?;
    if !class_part.trim_start().starts_with('L') {
        return None;
    }
    let (name_part, descriptor_part) = remainder.split_once(':')?;
    let (rest, type_sig) = parse_typesignature(descriptor_part.trim()).ok()?;
    if !rest.trim().is_empty() {
        return None;
    }
    Some((
        class_part.trim().to_string(),
        name_part.trim().to_string(),
        type_sig.to_jni(),
    ))
}

fn write_annotation_set_ref_list_chunk(
    sets: &[Option<usize>],
    builder: &mut DataSectionBuilder,
) -> usize {
    let mut bytes = Vec::new();
    write_u4(&mut bytes, sets.len() as u32);
    let mut fixups = Vec::new();
    for set in sets {
        let pos = bytes.len();
        if let Some(idx) = set {
            write_u4(&mut bytes, 0);
            fixups.push(ChunkFixup {
                position: pos,
                target_chunk: *idx,
            });
        } else {
            write_u4(&mut bytes, 0);
        }
    }
    builder.push_chunk(DataChunk {
        owner: DataChunkOwner::AnnotationSetRefList,
        kind: DataChunkKind::AnnotationSetRefList,
        align: 4,
        offset: 0,
        bytes,
        fixups,
    })
}

fn write_annotations_directory_chunk(
    class_plan_idx: usize,
    class_annotations: Option<usize>,
    field_entries: &[(u32, usize)],
    method_entries: &[(u32, usize)],
    parameter_entries: &[(u32, usize)],
    builder: &mut DataSectionBuilder,
) {
    let mut bytes = Vec::new();
    let mut fixups = Vec::new();

    // class_annotations_off
    if let Some(idx) = class_annotations {
        let pos = bytes.len();
        write_u4(&mut bytes, 0);
        fixups.push(ChunkFixup {
            position: pos,
            target_chunk: idx,
        });
    } else {
        write_u4(&mut bytes, 0);
    }

    write_u4(&mut bytes, field_entries.len() as u32);
    write_u4(&mut bytes, method_entries.len() as u32);
    write_u4(&mut bytes, parameter_entries.len() as u32);

    for (field_idx, set_idx) in field_entries {
        write_u4(&mut bytes, *field_idx);
        let pos = bytes.len();
        write_u4(&mut bytes, 0);
        fixups.push(ChunkFixup {
            position: pos,
            target_chunk: *set_idx,
        });
    }

    for (method_idx, set_idx) in method_entries {
        write_u4(&mut bytes, *method_idx);
        let pos = bytes.len();
        write_u4(&mut bytes, 0);
        fixups.push(ChunkFixup {
            position: pos,
            target_chunk: *set_idx,
        });
    }

    for (method_idx, list_idx) in parameter_entries {
        write_u4(&mut bytes, *method_idx);
        let pos = bytes.len();
        write_u4(&mut bytes, 0);
        fixups.push(ChunkFixup {
            position: pos,
            target_chunk: *list_idx,
        });
    }

    builder.push_chunk(DataChunk {
        owner: DataChunkOwner::ClassAnnotations {
            class_idx: class_plan_idx,
            directory_rel_offset: 0,
        },
        kind: DataChunkKind::AnnotationsDirectory,
        align: 4,
        offset: 0,
        bytes,
        fixups,
    });
}

fn field_access_flags(modifiers: &[Modifier]) -> u32 {
    let mut flags = 0u32;
    for modifier in modifiers {
        match modifier {
            Modifier::Public => flags |= crate::dex::dex_file::ACC_PUBLIC,
            Modifier::Private => flags |= crate::dex::dex_file::ACC_PRIVATE,
            Modifier::Protected => flags |= crate::dex::dex_file::ACC_PROTECTED,
            Modifier::Static => flags |= crate::dex::dex_file::ACC_STATIC,
            Modifier::Final => flags |= crate::dex::dex_file::ACC_FINAL,
            Modifier::Volatile => flags |= crate::dex::dex_file::ACC_VOLATILE,
            Modifier::Transient => flags |= crate::dex::dex_file::ACC_TRANSIENT,
            Modifier::Synthetic => flags |= crate::dex::dex_file::ACC_SYNTHETIC,
            Modifier::Enum => flags |= crate::dex::dex_file::ACC_ENUM,
            _ => {}
        }
    }
    flags
}

fn method_access_flags(method: &SmaliMethod) -> u32 {
    let mut flags = 0u32;
    for modifier in &method.modifiers {
        match modifier {
            Modifier::Public => flags |= crate::dex::dex_file::ACC_PUBLIC,
            Modifier::Private => flags |= crate::dex::dex_file::ACC_PRIVATE,
            Modifier::Protected => flags |= crate::dex::dex_file::ACC_PROTECTED,
            Modifier::Static => flags |= crate::dex::dex_file::ACC_STATIC,
            Modifier::Final => flags |= crate::dex::dex_file::ACC_FINAL,
            Modifier::Synchronized => flags |= crate::dex::dex_file::ACC_SYNCHRONIZED,
            Modifier::Bridge => flags |= crate::dex::dex_file::ACC_BRIDGE,
            Modifier::Varargs => flags |= crate::dex::dex_file::ACC_VARARGS,
            Modifier::Native => flags |= crate::dex::dex_file::ACC_NATIVE,
            Modifier::Abstract => flags |= crate::dex::dex_file::ACC_ABSTRACT,
            Modifier::Strict => flags |= crate::dex::dex_file::ACC_STRICT,
            Modifier::Synthetic => flags |= crate::dex::dex_file::ACC_SYNTHETIC,
            Modifier::DeclaredSynchronized => {
                flags |= crate::dex::dex_file::ACC_DECLARED_SYNCHRONIZED
            }
            _ => {}
        }
    }
    if method.constructor {
        flags |= crate::dex::dex_file::ACC_CONSTRUCTOR;
    }
    flags
}

fn method_requires_code(method: &SmaliMethod) -> bool {
    let is_abstract = method
        .modifiers
        .iter()
        .any(|m| matches!(m, Modifier::Abstract));
    let is_native = method
        .modifiers
        .iter()
        .any(|m| matches!(m, Modifier::Native));
    !(is_abstract || is_native)
}

fn is_direct_method(method: &SmaliMethod) -> bool {
    let is_static = method
        .modifiers
        .iter()
        .any(|m| matches!(m, Modifier::Static));
    let is_private = method
        .modifiers
        .iter()
        .any(|m| matches!(m, Modifier::Private));
    is_static || is_private || method.constructor
}

fn literal_to_encoded_value(
    literal: &str,
    signature: &TypeSignature,
    pools: &DexIndexPools,
) -> Result<Option<EncodedValue>, DexError> {
    let trimmed = literal.trim();

    if let TypeSignature::Array(inner) = signature
        && let Ok((_, entries)) = parse_java_array(trimmed) {
            let mut values = Vec::with_capacity(entries.len());
            for entry in entries {
                let value = literal_to_encoded_value(entry.trim(), inner, pools)?
                    .ok_or_else(|| DexError::new("array literal element missing value"))?;
                values.push(value);
            }
            return Ok(Some(EncodedValue::Array(values)));
        }

    match signature {
        TypeSignature::Bool => {
            if let Some(val) = parse_boolean_literal(trimmed) {
                return Ok(Some(EncodedValue::Boolean(val)));
            }
        }
        TypeSignature::Byte => {
            if let Ok((_, value)) = parse_literal_int::<i8>(trim_numeric_literal_suffix(trimmed)) {
                return Ok(Some(EncodedValue::Byte(value)));
            }
        }
        TypeSignature::Short => {
            if let Ok((_, value)) = parse_literal_int::<i16>(trim_numeric_literal_suffix(trimmed)) {
                return Ok(Some(EncodedValue::Short(value)));
            }
        }
        TypeSignature::Char => {
            if let Some(ch) = parse_char_literal(trimmed) {
                return Ok(Some(EncodedValue::Char(ch as u16)));
            }
            if let Ok((_, value)) = parse_literal_int::<i32>(trim_numeric_literal_suffix(trimmed)) {
                let clamped = value & 0xFFFF;
                return Ok(Some(EncodedValue::Char(clamped as u16)));
            }
        }
        TypeSignature::Int => {
            if let Ok((_, value)) = parse_literal_int::<i32>(trim_numeric_literal_suffix(trimmed)) {
                return Ok(Some(EncodedValue::Int(value)));
            }
        }
        TypeSignature::Long => {
            if let Ok((_, value)) = parse_literal_int::<i64>(trim_numeric_literal_suffix(trimmed)) {
                return Ok(Some(EncodedValue::Long(value)));
            }
        }
        TypeSignature::Float => {
            if let Some(value) = parse_float_literal(trimmed) {
                return Ok(Some(EncodedValue::Float(value)));
            }
            if let Ok((_, bits)) = parse_literal_int::<i32>(trim_numeric_literal_suffix(trimmed)) {
                return Ok(Some(EncodedValue::Float(f32::from_bits(bits as u32))));
            }
        }
        TypeSignature::Double => {
            if let Some(value) = parse_double_literal(trimmed) {
                return Ok(Some(EncodedValue::Double(value)));
            }
            if let Ok((_, bits)) = parse_literal_int::<i64>(trim_numeric_literal_suffix(trimmed)) {
                return Ok(Some(EncodedValue::Double(f64::from_bits(bits as u64))));
            }
        }
        TypeSignature::Object(_) | TypeSignature::Array(_) => {
            if let TypeSignature::Object(obj) = signature {
                let desc = canonical_object_descriptor(obj);
                if desc == "Ljava/lang/invoke/MethodType;"
                    && let Some(sig) = parse_method_type_literal_unquoted(trimmed) {
                        let idx = pools
                            .proto_index(&sig)
                            .ok_or_else(|| DexError::new("missing proto index for method type"))?;
                        return Ok(Some(EncodedValue::MethodType(idx)));
                    }
                if desc == "Ljava/lang/invoke/MethodHandle;"
                    && let Some(handle_key) = parse_method_handle_literal_unquoted(trimmed) {
                        let idx = pools.method_handle_index(&handle_key).ok_or_else(|| {
                            DexError::new("missing method handle index")
                        })?;
                        return Ok(Some(EncodedValue::MethodHandle(idx)));
                    }
            }
            if trimmed.eq_ignore_ascii_case("null") {
                return Ok(Some(EncodedValue::Null));
            }
            if let Some(parsed) = parse_smali_string_literal(trimmed) {
                let idx = pools.string_index(&parsed).ok_or_else(|| {
                    DexError::new(&format!("missing string literal '{}' in pool", parsed))
                })?;
                return Ok(Some(EncodedValue::String(idx)));
            }
            if let Some((class_desc, field_name, field_type)) =
                parse_enum_literal_components(trimmed)
            {
                let field_idx = pools
                    .field_index(&class_desc, &field_name, &field_type)
                    .ok_or_else(|| DexError::new("missing enum field index"))?;
                return Ok(Some(EncodedValue::Enum(field_idx)));
            }
        }
        _ => {}
    }
    Ok(None)
}

fn parse_boolean_literal(literal: &str) -> Option<bool> {
    match literal {
        "true" | "TRUE" => Some(true),
        "false" | "FALSE" => Some(false),
        _ => None,
    }
}

fn parse_smali_string_literal(literal: &str) -> Option<String> {
    let trimmed = literal.trim();
    if trimmed.len() < 2 || !trimmed.starts_with('"') || !trimmed.ends_with('"') {
        return None;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    Some(unescape_smali_string(inner))
}

fn parse_char_literal(literal: &str) -> Option<char> {
    let trimmed = literal.trim();
    if trimmed.len() < 2 || !trimmed.starts_with('\'') || !trimmed.ends_with('\'') {
        return None;
    }
    let inner = &trimmed[1..trimmed.len() - 1];
    let decoded = unescape_smali_string(inner);
    let mut chars = decoded.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some(ch)
}

fn parse_float_literal(literal: &str) -> Option<f32> {
    let trimmed = literal.trim().trim_end_matches(['f', 'F']);
    trimmed.parse::<f32>().ok()
}

fn parse_double_literal(literal: &str) -> Option<f64> {
    let trimmed = literal.trim().trim_end_matches(['d', 'D']);
    trimmed.parse::<f64>().ok()
}

fn trim_numeric_literal_suffix(literal: &str) -> &str {
    let trimmed = literal.trim();
    if trimmed.starts_with("0x") || trimmed.starts_with("0X") {
        return trimmed.trim_end_matches(['t', 'T', 's', 'S', 'l', 'L']);
    }
    trimmed.trim_end_matches(|c: char| {
        matches!(c, 't' | 'T' | 's' | 'S' | 'l' | 'L' | 'f' | 'F' | 'd' | 'D')
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dex::dex_file::{
        DBG_END_LOCAL, DBG_RESTART_LOCAL, DBG_SET_EPILOGUE_BEGIN, DBG_SET_PROLOGUE_END,
        DBG_START_LOCAL, DBG_START_LOCAL_EXTENDED, DexFile,
    };
    use crate::types::{MethodSignature, SmaliClass};

    const ABSTRACT_CLASS: &str = r#"
.class public abstract Lcom/example/AbstractThing;
.super Ljava/lang/Object;
.implements Ljava/lang/Runnable;

.field public static final GREETING:Ljava/lang/String; = "hello"
.field public static final FLAG:Z = true
.field public value:I

.method public static native helper()V
.end method

.method public abstract compute()I
.end method
"#;

    #[test]
    fn builds_basic_indexes_from_class() {
        let smali = r#"
.class public Lcom/example/Foo;
.super Ljava/lang/Object;

.field public static THE_FIELD:Ljava/lang/String;

.method public foo(I)Ljava/lang/String;
    .locals 1
    return-object v0
.end method
"#;

        let class = SmaliClass::from_smali(smali).expect("parse class");
        let pools = DexIndexPools::from_classes(&[class]).expect("build pools");

        assert!(pools.string_index.contains_key("Lcom/example/Foo;"));
        assert!(pools.type_index.contains_key("Lcom/example/Foo;"));
        assert_eq!(pools.fields.len(), 1);
        assert_eq!(pools.methods.len(), 1);

        let proto = &pools.protos[0];
        assert_eq!(proto.parameters.len(), 1);
    }

    #[test]
    fn trim_numeric_literal_suffix_preserves_hex_digits() {
        assert_eq!(trim_numeric_literal_suffix("0xd"), "0xd");
        assert_eq!(trim_numeric_literal_suffix("0x1L"), "0x1");
        assert_eq!(trim_numeric_literal_suffix("42d"), "42");
        assert_eq!(trim_numeric_literal_suffix("17"), "17");
    }

    #[test]
    fn collects_references_from_bytecode() {
        let smali = r#"
.class public Lcom/example/Foo;
.super Ljava/lang/Object;

.method public test()V
    .locals 2
    const-string v0, "hello"
    sget-object v1, Ljava/lang/System;->out:Ljava/io/PrintStream;
    invoke-static {v1, v0}, Lcom/example/Bar;->log(Ljava/io/PrintStream;Ljava/lang/String;)V
    return-void
.end method
"#;

        let class = SmaliClass::from_smali(smali).expect("parse class");
        let pools = DexIndexPools::from_classes(&[class]).expect("build pools");

        assert!(pools.string_index.contains_key("hello"));
        let print_stream_idx = pools
            .type_index
            .get("Ljava/io/PrintStream;")
            .expect("print stream type");
        assert!(pools.types[*print_stream_idx as usize].descriptor == "Ljava/io/PrintStream;");

        let field_entry = pools
            .fields
            .iter()
            .find(|field| pools.types[field.class_idx as usize].descriptor == "Ljava/lang/System;")
            .expect("system field");
        assert_eq!(pools.strings[field_entry.name_idx as usize], "out");
        assert_eq!(
            pools.types[field_entry.type_idx as usize].descriptor,
            "Ljava/io/PrintStream;"
        );

        let method_entry = pools
            .methods
            .iter()
            .find(|method| pools.types[method.class_idx as usize].descriptor == "Lcom/example/Bar;")
            .expect("bar method");
        assert_eq!(pools.strings[method_entry.name_idx as usize], "log");
        let proto = &pools.protos[method_entry.proto_idx as usize];
        let param_types: Vec<&str> = proto
            .parameters
            .iter()
            .map(|idx| pools.types[*idx as usize].descriptor.as_str())
            .collect();
        assert_eq!(
            param_types,
            vec!["Ljava/io/PrintStream;", "Ljava/lang/String;"]
        );
    }

    #[test]
    fn builds_id_tables_ready_for_layout() {
        let smali = r#"
.class public Lcom/example/Foo;
.super Ljava/lang/Object;

.field public static message:Ljava/lang/String; = "hi"

.method public test()V
    .locals 2
    const-string v0, "world"
    sput-object v0, Lcom/example/Foo;->message:Ljava/lang/String;
    invoke-static {v0}, Lcom/example/Bar;->log(Ljava/lang/String;)V
    return-void
.end method
"#;

        let class = SmaliClass::from_smali(smali).expect("parse class");
        let pools = DexIndexPools::from_classes(&[class]).expect("build pools");
        let tables = pools.build_id_tables();

        assert_eq!(tables.strings.len(), pools.strings.len());
        let string_idx = pools
            .string_index("Ljava/lang/String;")
            .expect("string idx");
        let type_idx = pools.type_index("Ljava/lang/String;").expect("type idx");
        assert_eq!(tables.type_ids[type_idx as usize], string_idx);

        let field_idx = pools
            .field_index("Lcom/example/Foo;", "message", "Ljava/lang/String;")
            .expect("field index");
        let field = &tables.field_ids[field_idx as usize];
        assert_eq!(
            field.class_idx as u32,
            pools.type_index("Lcom/example/Foo;").unwrap()
        );
        assert_eq!(field.type_idx as u32, type_idx);

        let method_sig = MethodSignature::from_jni("(Ljava/lang/String;)V");
        let method_idx = pools
            .method_index("Lcom/example/Bar;", "log", &method_sig)
            .expect("method index");
        let method = &tables.method_ids[method_idx as usize];
        assert_eq!(
            method.class_idx as u32,
            pools.type_index("Lcom/example/Bar;").unwrap()
        );
        let proto = &pools.protos[method.proto_idx];
        assert_eq!(proto.parameters.len(), 1);
        assert_eq!(proto.parameters[0], type_idx);
    }

    #[test]
    fn plans_section_layout_with_data_offsets() {
        let class = SmaliClass::from_smali(ABSTRACT_CLASS).expect("parse class");
        let plan = DexLayoutPlan::from_classes(&[class]).expect("layout plan");

        assert!(plan.sections.type_ids.offset > plan.sections.string_ids.offset);
        assert!(plan.sections.data_off > plan.sections.class_defs.offset);
        assert_eq!(plan.string_data_offsets.len(), plan.pools.strings.len());
        for off in &plan.string_data_offsets {
            assert!(*off >= plan.sections.data_off);
        }

        // Runnable interface should allocate a TypeList chunk and assign a non-zero offset.
        assert_eq!(plan.class_defs.len(), 1);
        assert!(plan.class_defs[0].offsets.interfaces_off >= plan.sections.data_off);
        assert!(plan.class_defs[0].offsets.class_data_off >= plan.sections.data_off);
    }

    #[test]
    fn plans_static_value_offsets_for_string_fields() {
        let class = SmaliClass::from_smali(ABSTRACT_CLASS).expect("parse class");
        let plan = DexLayoutPlan::from_classes(&[class]).expect("layout plan");

        assert_eq!(plan.class_defs.len(), 1);
        let class_plan = &plan.class_defs[0];
        assert!(class_plan.item.static_values.is_some());
        assert!(class_plan.offsets.static_values_off >= plan.sections.data_off);
        assert!(plan.pools.strings.iter().any(|s| s == "hello"));
        assert!(class_plan.class_data.is_some());
        assert!(class_plan.offsets.class_data_off >= plan.sections.data_off);
        assert!(
            !class_plan
                .class_data
                .as_ref()
                .unwrap()
                .static_fields
                .is_empty()
        );
    }

    #[test]
    fn builds_binary_dex_file() {
        let class = SmaliClass::from_smali(ABSTRACT_CLASS).expect("parse class");
        let bytes = build_dex_file_bytes(&[class]).expect("build dex");

        assert!(bytes.starts_with(b"dex\n"));
        let mut ix = 0;
        let header = Header::read(&bytes, &mut ix).expect("parse header");
        assert_eq!(header.file_size as usize, bytes.len());
        assert!(header.map_off >= header.data_off);
        assert!(header.string_ids_size > 0);
    }

    #[test]
    fn roundtrips_static_numeric_and_array_literals() {
        let smali = r#"
.class public abstract Lcom/example/Literals;
.super Ljava/lang/Object;

.field public static final COUNT:I = 0x2a
.field public static final BIG:J = 0x100000000L
.field public static final FACTOR:F = 1.5f
.field public static final SCALE:D = 3.5
.field public static final LETTER:C = 'A'
.field public static final WORD:Ljava/lang/String; = "hello"
.field public static final INTS:[I = { 0x1, 0x2, 0x3 }
.field public static final WORDS:[Ljava/lang/String; = { "one", "two" }

.method public abstract noop()V
.end method
"#;

        let class = SmaliClass::from_smali(smali).expect("parse class");
        let bytes = build_dex_file_bytes(&[class]).expect("build dex");

        let dex = DexFile::from_bytes(&bytes).expect("read dex");
        assert_eq!(dex.class_defs.len(), 1);
        let class_def = &dex.class_defs[0];
        let class_data = class_def
            .class_data
            .as_ref()
            .expect("class data present for literals");
        let static_values = class_def
            .static_values
            .as_ref()
            .expect("static values encoded");
        assert_eq!(class_data.static_fields.len(), static_values.len());

        for (field_entry, value) in class_data.static_fields.iter().zip(static_values.iter()) {
            let field = &dex.fields[field_entry.field_idx];
            let name = dex.strings[field.name_idx as usize]
                .to_string()
                .expect("field name string");
            match (name.as_str(), value) {
                ("COUNT", EncodedValue::Int(v)) => assert_eq!(*v, 0x2a),
                ("BIG", EncodedValue::Long(v)) => assert_eq!(*v, 0x100000000),
                ("FACTOR", EncodedValue::Float(v)) => assert!((*v - 1.5).abs() < f32::EPSILON),
                ("SCALE", EncodedValue::Double(v)) => assert!((*v - 3.5).abs() < f64::EPSILON),
                ("LETTER", EncodedValue::Char(v)) => assert_eq!(*v, 'A' as u16),
                ("WORD", EncodedValue::String(idx)) => {
                    let s = dex.strings[*idx as usize].to_string().expect("word string");
                    assert_eq!(s, "hello");
                }
                ("INTS", EncodedValue::Array(values)) => {
                    let ints: Vec<i32> = values
                        .iter()
                        .map(|v| match v {
                            EncodedValue::Int(i) => *i,
                            _ => panic!("expected int in array"),
                        })
                        .collect();
                    assert_eq!(ints, vec![1, 2, 3]);
                }
                ("WORDS", EncodedValue::Array(values)) => {
                    let words: Vec<String> = values
                        .iter()
                        .map(|v| match v {
                            EncodedValue::String(idx) => {
                                dex.strings[*idx as usize].to_string().expect("word")
                            }
                            _ => panic!("expected string in array"),
                        })
                        .collect();
                    assert_eq!(words, vec!["one", "two"]);
                }
                other => panic!("unexpected literal {:?}", other),
            }
        }
    }

    const ANNOTATED_CLASS: &str = r#"
.class public abstract Lcom/example/Annotated;
.super Ljava/lang/Object;

.annotation runtime Lcom/example/ClassAnn;
    value = 0x2
.end annotation

.field public static final FLAG:Z = true
    .annotation system Lcom/example/FieldAnn;
        name = "field"
    .end annotation
.end field

.method public static native note(I)V
    .annotation runtime Lcom/example/MethodAnn;
        value = "method"
    .end annotation
    .param p0
        .annotation runtime Lcom/example/ParamAnn;
            name = "param"
        .end annotation
    .end param
.end method
"#;

    const ANNOTATION_LITERAL_CLASS: &str = r#"
.class public Lcom/example/Outer;
.super Ljava/lang/Object;

.annotation system Ldalvik/annotation/EnclosingMethod;
    value = Lcom/example/Outer;->doubleAdapter(Z)Lcom/google/gson/TypeAdapter;
.end annotation

.annotation system Lcom/example/HandleAnn;
    value = invoke-static@Lcom/example/Outer;->doubleAdapter(Z)Lcom/google/gson/TypeAdapter;
.end annotation

.annotation system Lcom/example/TypeAnn;
    value = (Z)Lcom/google/gson/TypeAdapter;
.end annotation

.method public doubleAdapter(Z)Lcom/google/gson/TypeAdapter;
    .locals 1
    const/4 v0, 0x0
    return-object v0
.end method
"#;

    #[test]
    fn plans_annotation_offsets_and_chunks() {
        let class = SmaliClass::from_smali(ANNOTATED_CLASS).expect("parse class");
        let plan = DexLayoutPlan::from_classes(&[class]).expect("layout plan");

        assert_eq!(plan.class_defs.len(), 1);
        let class_plan = &plan.class_defs[0];
        assert!(class_plan.offsets.annotations_off >= plan.sections.data_off);

        let kinds: Vec<DataChunkKind> = plan
            .data_section
            .chunks()
            .iter()
            .map(|chunk| chunk.kind)
            .collect();

        assert!(
            kinds
                .iter()
                .any(|k| matches!(k, DataChunkKind::AnnotationItem))
        );
        assert!(
            kinds
                .iter()
                .any(|k| matches!(k, DataChunkKind::AnnotationSet))
        );
        assert!(
            kinds
                .iter()
                .any(|k| matches!(k, DataChunkKind::AnnotationsDirectory))
        );
    }

    #[test]
    fn roundtrips_annotation_method_and_field_literals() {
        let class = SmaliClass::from_smali(ANNOTATION_LITERAL_CLASS).expect("parse class");
        let dex = DexFile::from_smali(&[class]).expect("build dex");
        let classes = dex.to_smali().expect("dex to smali");
        assert_eq!(classes.len(), 1);
        let smali = classes[0].to_smali();
        assert!(smali.contains(
            "Lcom/example/Outer;->doubleAdapter(Z)Lcom/google/gson/TypeAdapter;"
        ));
        assert!(smali.contains(
            "invoke-static@Lcom/example/Outer;->doubleAdapter(Z)Lcom/google/gson/TypeAdapter;"
        ));
        assert!(smali.contains("value = (Z)Lcom/google/gson/TypeAdapter;"));
    }

    #[test]
    fn orders_superclasses_before_subclasses() {
        let parent = r#"
.class public Lcom/example/Parent;
.super Ljava/lang/Object;
"#;
        let child = r#"
.class public Lcom/example/Child;
.super Lcom/example/Parent;
"#;
        let parent_class = SmaliClass::from_smali(parent).expect("parse parent");
        let child_class = SmaliClass::from_smali(child).expect("parse child");
        let dex = DexFile::from_smali(&[child_class, parent_class]).expect("build dex");

        let parent_idx = dex.class_defs[0].class_idx;
        let child_idx = dex.class_defs[1].class_idx;
        let parent_desc = dex.strings[dex.types[parent_idx]].to_string().expect("parent desc");
        let child_desc = dex.strings[dex.types[child_idx]].to_string().expect("child desc");
        assert_eq!(parent_desc, "Lcom/example/Parent;");
        assert_eq!(child_desc, "Lcom/example/Child;");
    }

    #[test]
    fn orders_interfaces_before_implementers() {
        let iface = r#"
.class public interface abstract Lcom/example/Marker;
.super Ljava/lang/Object;
"#;
        let impl_class = r#"
.class public Lcom/example/Impl;
.super Ljava/lang/Object;
.implements Lcom/example/Marker;
"#;
        let iface_class = SmaliClass::from_smali(iface).expect("parse interface");
        let impl_class = SmaliClass::from_smali(impl_class).expect("parse class");
        let dex = DexFile::from_smali(&[impl_class, iface_class]).expect("build dex");

        let iface_idx = dex.class_defs[0].class_idx;
        let impl_idx = dex.class_defs[1].class_idx;
        let iface_desc = dex.strings[dex.types[iface_idx]].to_string().expect("iface desc");
        let impl_desc = dex.strings[dex.types[impl_idx]].to_string().expect("impl desc");
        assert_eq!(iface_desc, "Lcom/example/Marker;");
        assert_eq!(impl_desc, "Lcom/example/Impl;");
    }

    #[test]
    fn static_values_align_with_missing_initializers() {
        let smali = r#"
.class public Lcom/example/Statics;
.super Ljava/lang/Object;

.field public static A:Ljava/lang/String;
.field public static M:I = 0x2
.field public static Z:Z
"#;
        let class = SmaliClass::from_smali(smali).expect("parse class");
        let dex = DexFile::from_smali(&[class]).expect("build dex");
        let class_def = &dex.class_defs[0];
        let values = class_def.static_values.as_ref().expect("static values");
        assert_eq!(values.len(), 2);
        match values[0] {
            EncodedValue::Null => {}
            _ => panic!("expected null default for A"),
        }
        match values[1] {
            EncodedValue::Int(v) => assert_eq!(v, 2),
            _ => panic!("expected int value for M"),
        }
    }

    #[test]
    fn plans_methods_with_code_items() {
        let smali = r#"
.class public Lcom/example/HasCode;
.super Ljava/lang/Object;

.method public constructor <init>()V
    .locals 1
    invoke-direct {p0}, Ljava/lang/Object;-><init>()V
    return-void
.end method
"#;

        let plan_class = SmaliClass::from_smali(smali).expect("parse class");
        let plan = DexLayoutPlan::from_classes(&[plan_class]).expect("layout plan with code");

        assert!(
            plan.data_section
                .chunks()
                .iter()
                .any(|chunk| matches!(chunk.kind, DataChunkKind::CodeItem))
        );

        let class_data = plan.class_defs[0]
            .class_data
            .as_ref()
            .expect("class data present");
        assert!(plan.class_defs[0].offsets.class_data_off >= plan.sections.data_off);
        let has_method = class_data.direct_methods.iter().any(|m| m.code_off > 0)
            || class_data.virtual_methods.iter().any(|m| m.code_off > 0);
        assert!(has_method, "expected at least one method with code");

        let dex_class = SmaliClass::from_smali(smali).expect("parse class for dex");
        let bytes = build_dex_file_bytes(&[dex_class]).expect("build dex");
        let dex = DexFile::from_bytes(&bytes).expect("read dex");
        let class_def = &dex.class_defs[0];
        let cd = class_def.class_data.as_ref().expect("class data in dex");
        let method = cd
            .direct_methods
            .iter()
            .chain(cd.virtual_methods.iter())
            .find(|m| m.code.is_some())
            .expect("method with code in dex");
        assert!(method.code_off > 0);
    }

    #[test]
    fn assembles_try_catch_blocks() {
        let smali = r#"
.class public Lcom/example/Catcher;
.super Ljava/lang/Object;

.method public static demo()V
    .locals 1
    :try_start
    const/4 v0, 0x0
    goto :try_end
    :handler
    move-exception v0
    :try_end
    return-void
.catch Ljava/lang/Exception; {:try_start .. :try_end} :handler
.end method
"#;

        let class = SmaliClass::from_smali(smali).expect("parse class");
        let bytes = build_dex_file_bytes(&[class]).expect("build dex");
        let dex = DexFile::from_bytes(&bytes).expect("read dex");
        let class_def = &dex.class_defs[0];
        let data = class_def.class_data.as_ref().expect("class data");
        let method = data
            .direct_methods
            .iter()
            .chain(data.virtual_methods.iter())
            .find(|m| m.code.is_some())
            .expect("method with code");
        assert!(method.code_off > 0);
    }

    #[test]
    fn encodes_debug_line_events() {
        let smali = r#"
.class public Lcom/example/Debuggable;
.super Ljava/lang/Object;

.method public static doWork()V
    .locals 1
    .line 10
    const/4 v0, 0x0
    .line 20
    return-void
.end method
"#;

        let class = SmaliClass::from_smali(smali).expect("parse class");
        let bytes = build_dex_file_bytes(&[class]).expect("build dex");
        let dex = DexFile::from_bytes(&bytes).expect("read dex");
        let class_def = &dex.class_defs[0];
        let data = class_def.class_data.as_ref().expect("class data");
        let method = data
            .direct_methods
            .iter()
            .find(|m| m.code.is_some())
            .expect("method with code");
        let code = method.code.as_ref().expect("code item");
        assert!(code.debug_info().is_some());
    }

    #[test]
    fn encodes_debug_local_directives() {
        let smali = r#"
.class public Lcom/example/DebugLocals;
.super Ljava/lang/Object;

.method public static trace()V
    .locals 2
    .prologue
    .line 1
    .local v0, "value":I, "Ljava/lang/Integer;"
    const/4 v0, 0x0
    .line 2
    .end local v0
    .line 3
    .restart local v0
    .epilogue
    return-void
.end method
"#;

        let class = SmaliClass::from_smali(smali).expect("parse class");
        let bytes = build_dex_file_bytes(&[class]).expect("build dex");
        let dex = DexFile::from_bytes(&bytes).expect("read dex");
        let class_def = &dex.class_defs[0];
        let data = class_def.class_data.as_ref().expect("class data");
        let method = data
            .direct_methods
            .iter()
            .find(|m| m.code.is_some())
            .expect("method with code");
        let debug = method
            .code
            .as_ref()
            .and_then(|code| code.debug_info())
            .expect("debug info");
        let opcodes = &debug.debug_opcodes;
        assert!(
            opcodes.contains(&DBG_START_LOCAL) || opcodes.contains(&DBG_START_LOCAL_EXTENDED),
            "missing start-local opcode"
        );
        assert!(opcodes.contains(&DBG_END_LOCAL), "missing end-local opcode");
        assert!(
            opcodes.contains(&DBG_RESTART_LOCAL),
            "missing restart-local opcode"
        );
        assert!(
            opcodes.contains(&DBG_SET_PROLOGUE_END),
            "missing prologue marker"
        );
        assert!(
            opcodes.contains(&DBG_SET_EPILOGUE_BEGIN),
            "missing epilogue marker"
        );
    }

    #[test]
    fn parses_method_handle_descriptor_variants() {
        let literal =
            "invoke-static {}, Lcom/example/Target;->doIt(Ljava/lang/String;)Ljava/lang/Object;";
        let parsed =
            parse_method_handle_descriptor(literal).expect("method handle descriptor parsed");
        match parsed {
            ParsedMemberRef::Method(method) => {
                assert_eq!(method.class_desc, "Lcom/example/Target;");
                assert_eq!(method.name, "doIt");
                assert_eq!(
                    method.proto.to_jni(),
                    "(Ljava/lang/String;)Ljava/lang/Object;"
                );
            }
            ParsedMemberRef::Field(_) => panic!("expected method"),
        }

        let field_literal = "static-get Lcom/example/Holder;->VALUE:Ljava/lang/String;";
        let parsed = parse_method_handle_descriptor(field_literal).expect("field descriptor");
        match parsed {
            ParsedMemberRef::Field(field) => {
                assert_eq!(field.class_desc, "Lcom/example/Holder;");
                assert_eq!(field.name, "VALUE");
                assert_eq!(field.type_desc, "Ljava/lang/String;");
            }
            ParsedMemberRef::Method(_) => panic!("expected field"),
        }
    }

    #[test]
    fn collects_method_handle_and_call_site_literals_into_pools() {
        let class = SmaliClass::from_smali(HANDLE_CLASS).expect("parse class");
        let pools = DexIndexPools::from_classes(&[class]).expect("build pools");

        let handle_sig = MethodSignature::from_jni("(Ljava/lang/String;)Ljava/lang/Object;");
        assert!(
            pools
                .method_index("Lcom/example/Target;", "doIt", &handle_sig)
                .is_some()
        );

        let bootstrap_sig = MethodSignature::from_jni(
            "(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;)Ljava/lang/invoke/CallSite;",
        );
        assert!(
            pools
                .method_index("Lcom/example/Bootstrap;", "bootstrap", &bootstrap_sig)
                .is_some()
        );

        let call_site_proto =
            MethodSignature::from_jni("(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;");
        assert!(pools.proto_index(&call_site_proto).is_some());
        assert!(pools.string_index("makeConcat").is_some());
    }

    const HANDLE_CLASS: &str = r#"
.class public Lcom/example/Handles;
.super Ljava/lang/Object;

.method public static bridge()V
    .locals 1
    const-method-handle v0, "invoke-static {}, Lcom/example/Target;->doIt(Ljava/lang/String;)Ljava/lang/Object;"
    invoke-custom {v0}, "Lcom/example/Bootstrap;->bootstrap(Ljava/lang/invoke/MethodHandles$Lookup;Ljava/lang/String;Ljava/lang/invoke/MethodType;)Ljava/lang/invoke/CallSite;::makeConcat(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;"
    return-void
.end method
"#;
}
