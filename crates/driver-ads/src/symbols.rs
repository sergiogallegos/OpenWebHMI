//! ADS symbol metadata and primitive value mapping.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use openwebhmi_driver_api::{DriverError, DriverResult, TagAddress, TagNode};
use openwebhmi_protocol::TagValue;

/// ADS/TwinCAT primitive type supported by OpenWebHMI v1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AdsDataType {
    /// `BOOL`
    Bool,
    /// `SINT`
    Sint,
    /// `USINT` / `BYTE`
    Usint,
    /// `INT`
    Int,
    /// `UINT` / `WORD`
    Uint,
    /// `DINT`
    Dint,
    /// A read-only DINT derived from an uploaded array's layout.
    IndexedDint,
    /// `UDINT` / `DWORD`
    Udint,
    /// `LINT`
    Lint,
    /// `ULINT` / `LWORD`
    Ulint,
    /// `REAL`
    Real,
    /// `LREAL`
    Lreal,
    /// `STRING(n)`
    String,
}

impl AdsDataType {
    /// Infer a supported primitive from ADS base type and TwinCAT type name.
    pub fn from_ads(base_type: u32, typ: &str) -> Option<Self> {
        let normalized = typ
            .split('(')
            .next()
            .unwrap_or(typ)
            .trim()
            .to_ascii_uppercase();
        match (base_type, normalized.as_str()) {
            (33, _) | (_, "BOOL") => Some(Self::Bool),
            (16, _) | (_, "SINT") => Some(Self::Sint),
            (17, _) | (_, "USINT" | "BYTE") => Some(Self::Usint),
            (2, _) | (_, "INT") => Some(Self::Int),
            (18, _) | (_, "UINT" | "WORD") => Some(Self::Uint),
            (3, _) | (_, "DINT") => Some(Self::Dint),
            (19, _) | (_, "UDINT" | "DWORD") => Some(Self::Udint),
            (20, _) | (_, "LINT") => Some(Self::Lint),
            (21, _) | (_, "ULINT" | "LWORD") => Some(Self::Ulint),
            (4, _) | (_, "REAL") => Some(Self::Real),
            (5, _) | (_, "LREAL") => Some(Self::Lreal),
            (30, _) => Some(Self::String),
            (_, typ) if typ.starts_with("STRING") => Some(Self::String),
            _ => None,
        }
    }
}

/// One browsable TwinCAT symbol.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SymbolEntry {
    /// Symbol name.
    pub name: String,
    /// ADS index group.
    pub index_group: u32,
    /// ADS index offset.
    pub index_offset: u32,
    /// TwinCAT type name.
    pub type_name: String,
    /// Value size in bytes.
    pub size: usize,
    /// ADS base type.
    pub base_type: u32,
    /// Decoded OpenWebHMI primitive type, if supported.
    pub data_type: Option<AdsDataType>,
}

/// Symbol table used for browse and type-aware decode.
#[derive(Debug, Clone, Default)]
pub struct SymbolTable {
    by_name: BTreeMap<String, SymbolEntry>,
    dint_arrays: BTreeMap<String, OnceLock<Vec<SymbolEntry>>>,
}

// ADS uploads can describe just the parent. Derive byte offsets only for
// small contiguous, zero-based DINT arrays with an exact size match.
fn dint_array(entry: &SymbolEntry) -> bool {
    if entry.size == 0 || entry.size > 4096 || !entry.size.is_multiple_of(4) {
        return false;
    }
    let compact = entry.type_name.split_ascii_whitespace().collect::<String>();
    compact.eq_ignore_ascii_case(&format!("ARRAY[0..{}]OFDINT", entry.size / 4 - 1))
        && entry
            .index_offset
            .checked_add(entry.size as u32 - 1)
            .is_some()
}

impl SymbolTable {
    /// Build a table from symbol entries.
    pub fn new(entries: impl IntoIterator<Item = SymbolEntry>) -> Self {
        let by_name: BTreeMap<_, _> = entries
            .into_iter()
            .map(|entry| (entry.name.clone(), entry))
            .collect();
        let dint_arrays = by_name
            .values()
            .filter(|entry| dint_array(entry))
            .map(|entry| (entry.name.clone(), OnceLock::new()))
            .collect();
        Self {
            by_name,
            dint_arrays,
        }
    }

    /// Return a symbol by name.
    pub fn get(&self, name: &str) -> Option<&SymbolEntry> {
        if let Some(entry) = self.by_name.get(name) {
            return Some(entry);
        }
        let (root, subscript) = name.strip_suffix(']')?.rsplit_once('[')?;
        let index = subscript.parse::<usize>().ok()?;
        let cache = self.dint_arrays.get(root)?;
        let parent = self.by_name.get(root)?;
        if index >= parent.size / 4 || subscript != index.to_string() {
            return None;
        }
        let members = cache.get_or_init(|| {
            (0..parent.size / 4)
                .map(|position| SymbolEntry {
                    name: format!("{root}[{position}]"),
                    index_group: parent.index_group,
                    index_offset: parent.index_offset + (position * 4) as u32,
                    size: 4,
                    base_type: 3,
                    type_name: "DINT".to_owned(),
                    data_type: Some(AdsDataType::IndexedDint),
                })
                .collect()
        });
        members.get(index)
    }

    /// Return all entries in sorted name order.
    pub fn entries(&self) -> impl Iterator<Item = &SymbolEntry> {
        self.by_name.values()
    }

    /// Build a flat browse tree for v1.
    pub fn browse(&self, prefix: Option<&str>) -> Vec<TagNode> {
        self.entries()
            .filter(|entry| prefix.map(|p| entry.name.starts_with(p)).unwrap_or(true))
            .map(|entry| TagNode {
                name: entry.name.clone(),
                address: Some(TagAddress::new(entry.name.clone())),
                data_type: Some(entry.type_name.clone()),
                children: Vec::new(),
            })
            .collect()
    }
}

/// Convert `ads::symbol::Symbol` values to an OpenWebHMI symbol table.
pub fn table_from_ads(symbols: Vec<ads::symbol::Symbol>) -> SymbolTable {
    SymbolTable::new(symbols.into_iter().map(|symbol| SymbolEntry {
        data_type: AdsDataType::from_ads(symbol.base_type, &symbol.typ),
        name: symbol.name,
        index_group: symbol.ix_group,
        index_offset: symbol.ix_offset,
        type_name: symbol.typ,
        size: symbol.size,
        base_type: symbol.base_type,
    }))
}

/// Decode raw ADS bytes into an OpenWebHMI tag value.
pub fn decode_ads_value(data_type: AdsDataType, bytes: &[u8]) -> DriverResult<TagValue> {
    match data_type {
        AdsDataType::Bool => require(bytes, 1).map(|value| TagValue::Bool(value[0] != 0)),
        AdsDataType::Sint => {
            require(bytes, 1).map(|b| TagValue::Int(i8::from_le_bytes([b[0]]) as i64))
        }
        AdsDataType::Usint => require(bytes, 1).map(|b| TagValue::Int(b[0] as i64)),
        AdsDataType::Int => {
            require(bytes, 2).map(|b| TagValue::Int(i16::from_le_bytes([b[0], b[1]]) as i64))
        }
        AdsDataType::Uint => {
            require(bytes, 2).map(|b| TagValue::Int(u16::from_le_bytes([b[0], b[1]]) as i64))
        }
        AdsDataType::Dint | AdsDataType::IndexedDint => require(bytes, 4)
            .map(|b| TagValue::Int(i32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i64)),
        AdsDataType::Udint => require(bytes, 4)
            .map(|b| TagValue::Int(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as i64)),
        AdsDataType::Lint => require(bytes, 8)
            .map(|b| TagValue::Int(i64::from_le_bytes(b[..8].try_into().expect("len")))),
        AdsDataType::Ulint => {
            let raw = bytes
                .first_chunk::<8>()
                .ok_or_else(|| short_read(bytes, 8))?;
            i64::try_from(u64::from_le_bytes(*raw))
                .map(TagValue::Int)
                .map_err(|_| DriverError::UnsupportedType {
                    device_type: "ULINT value exceeds OpenWebHMI signed integer range".to_string(),
                })
        }
        AdsDataType::Real => require(bytes, 4)
            .map(|b| TagValue::Real(f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64)),
        AdsDataType::Lreal => require(bytes, 8)
            .map(|b| TagValue::Real(f64::from_le_bytes(b[..8].try_into().expect("len")))),
        AdsDataType::String => {
            let end = bytes
                .iter()
                .position(|byte| *byte == 0)
                .unwrap_or(bytes.len());
            String::from_utf8(bytes[..end].to_vec())
                .map(TagValue::String)
                .map_err(|err| DriverError::RemoteFault {
                    code: "ads-string-utf8".to_string(),
                    message: err.to_string(),
                })
        }
    }
}

/// Encode an OpenWebHMI tag value into TwinCAT little-endian bytes.
pub fn encode_ads_value(
    data_type: AdsDataType,
    value: TagValue,
    size: usize,
) -> DriverResult<Vec<u8>> {
    let bytes = match (data_type, value) {
        (AdsDataType::Bool, TagValue::Bool(value)) => vec![u8::from(value)],
        (AdsDataType::Sint, TagValue::Int(value)) => {
            checked_integer(value, "SINT", i8::to_le_bytes)?
        }
        (AdsDataType::Usint, TagValue::Int(value)) => {
            checked_integer(value, "USINT", u8::to_le_bytes)?
        }
        (AdsDataType::Int, TagValue::Int(value)) => {
            checked_integer(value, "INT", i16::to_le_bytes)?
        }
        (AdsDataType::Uint, TagValue::Int(value)) => {
            checked_integer(value, "UINT", u16::to_le_bytes)?
        }
        (AdsDataType::Dint, TagValue::Int(value)) => {
            checked_integer(value, "DINT", i32::to_le_bytes)?
        }
        (AdsDataType::Udint, TagValue::Int(value)) => {
            checked_integer(value, "UDINT", u32::to_le_bytes)?
        }
        (AdsDataType::Lint, TagValue::Int(value)) => value.to_le_bytes().to_vec(),
        (AdsDataType::Ulint, TagValue::Int(value)) => {
            checked_integer(value, "ULINT", u64::to_le_bytes)?
        }
        (AdsDataType::Real, TagValue::Real(value)) => (value as f32).to_le_bytes().to_vec(),
        (AdsDataType::Lreal, TagValue::Real(value)) => value.to_le_bytes().to_vec(),
        (AdsDataType::String, TagValue::String(value)) => {
            if value.len() + 1 > size {
                return Err(DriverError::UnsupportedType {
                    device_type: format!(
                        "STRING payload length {} exceeds ADS size {size}",
                        value.len()
                    ),
                });
            }
            let mut bytes = vec![0; size];
            bytes[..value.len()].copy_from_slice(value.as_bytes());
            bytes
        }
        (data_type, value) => {
            return Err(DriverError::UnsupportedType {
                device_type: format!("cannot write {value:?} to {data_type:?}"),
            });
        }
    };
    Ok(bytes)
}

fn checked_integer<T: TryFrom<i64>, const WIDTH: usize>(
    value: i64,
    target_type: &str,
    encode: fn(T) -> [u8; WIDTH],
) -> DriverResult<Vec<u8>> {
    T::try_from(value)
        .map(|integer| encode(integer).to_vec())
        .map_err(|_| DriverError::UnsupportedType {
            device_type: format!("value {value} out of range for ADS {target_type}"),
        })
}

fn short_read(bytes: &[u8], len: usize) -> DriverError {
    DriverError::RemoteFault {
        code: "ads-short-read".to_string(),
        message: format!("expected {len} bytes, got {}", bytes.len()),
    }
}

fn require(bytes: &[u8], len: usize) -> DriverResult<&[u8]> {
    if bytes.len() < len {
        return Err(short_read(bytes, len));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_read_only_dint_arrays_without_exposing_synthetic_symbols_to_browse() {
        let array = SymbolEntry {
            name: "GVL.Status".to_owned(),
            index_group: 0x4040,
            index_offset: 1024,
            type_name: "ARRAY [0..105] OF DINT".to_owned(),
            size: 424,
            base_type: 65,
            data_type: None,
        };
        let table = SymbolTable::new([array.clone()]);
        let member = table.get("GVL.Status[105]").unwrap();
        assert_eq!(member.index_offset, 1444);
        assert_eq!(member.index_group, array.index_group);
        assert_eq!(member.size, 4);
        let kind = member.data_type.unwrap();
        let value = TagValue::Int(-120);
        assert_eq!(
            decode_ads_value(kind, &(-120_i32).to_le_bytes()).unwrap(),
            value
        );
        assert!(encode_ads_value(kind, value, 4).is_err());
        assert_eq!(table.entries().count(), 1);
        for name in [
            "GVL.Status[106]",
            "GVL.Status[-1]",
            "GVL.Status[0][1]",
            "GVL.Status[00]",
        ] {
            assert!(table.get(name).is_none());
        }
        for (typ, size, offset) in [
            ("ARRAY[0..19] OF DINT", 76, 0),
            ("ARRAY[0..19] OF DINT", 80, u32::MAX - 4),
            ("ARRAY[0..19] OF REAL", 80, 0),
            ("ARRAY[0..19,0..1] OF DINT", 160, 0),
        ] {
            let invalid = SymbolTable::new([SymbolEntry {
                type_name: typ.to_owned(),
                size,
                index_offset: offset,
                ..array.clone()
            }]);
            assert!(invalid.get("GVL.Status[0]").is_none());
        }
    }

    #[test]
    fn decodes_primitives() {
        assert!(matches!(
            decode_ads_value(AdsDataType::Bool, &[]),
            Err(DriverError::RemoteFault { code, .. }) if code == "ads-short-read"
        ));
        assert!(matches!(
            decode_ads_value(AdsDataType::Ulint, &[0; 7]),
            Err(DriverError::RemoteFault { code, message })
                if code == "ads-short-read" && message == "expected 8 bytes, got 7"
        ));
        assert_eq!(
            decode_ads_value(AdsDataType::Bool, &[1]).unwrap(),
            TagValue::Bool(true)
        );
        assert_eq!(
            decode_ads_value(AdsDataType::Dint, &42_i32.to_le_bytes()).unwrap(),
            TagValue::Int(42)
        );
        assert_eq!(
            decode_ads_value(AdsDataType::Real, &12.5_f32.to_le_bytes()).unwrap(),
            TagValue::Real(12.5)
        );
        assert_eq!(
            decode_ads_value(AdsDataType::String, b"hello\0\0").unwrap(),
            TagValue::String("hello".to_string())
        );
    }

    #[test]
    fn encodes_primitives() {
        assert_eq!(
            encode_ads_value(AdsDataType::Bool, TagValue::Bool(true), 1).unwrap(),
            vec![1]
        );
        assert_eq!(
            encode_ads_value(AdsDataType::Dint, TagValue::Int(42), 4).unwrap(),
            42_i32.to_le_bytes()
        );
        for (kind, value, expected) in [
            (AdsDataType::Sint, -128, vec![0x80]),
            (AdsDataType::Sint, 127, vec![0x7f]),
            (AdsDataType::Usint, 0, vec![0]),
            (AdsDataType::Usint, 255, vec![0xff]),
            (AdsDataType::Int, -32_768, vec![0, 0x80]),
            (AdsDataType::Int, 32_767, vec![0xff, 0x7f]),
            (AdsDataType::Uint, 0, vec![0; 2]),
            (AdsDataType::Uint, 65_535, vec![0xff; 2]),
            (AdsDataType::Dint, i64::from(i32::MIN), vec![0, 0, 0, 0x80]),
            (
                AdsDataType::Dint,
                i64::from(i32::MAX),
                vec![0xff, 0xff, 0xff, 0x7f],
            ),
            (AdsDataType::Udint, 0, vec![0; 4]),
            (AdsDataType::Udint, i64::from(u32::MAX), vec![0xff; 4]),
            (AdsDataType::Lint, i64::MIN, i64::MIN.to_le_bytes().to_vec()),
            (AdsDataType::Lint, i64::MAX, i64::MAX.to_le_bytes().to_vec()),
            (AdsDataType::Ulint, 0, vec![0; 8]),
            (
                AdsDataType::Ulint,
                i64::MAX,
                i64::MAX.to_le_bytes().to_vec(),
            ),
        ] {
            let encoded = encode_ads_value(kind, TagValue::Int(value), expected.len());
            assert_eq!(
                encoded.as_deref().ok(),
                Some(expected.as_slice()),
                "{kind:?} {value}"
            );
            assert_eq!(
                decode_ads_value(kind, &expected).ok(),
                Some(TagValue::Int(value))
            );
        }
    }

    #[test]
    fn rejects_out_of_range_integer_writes() {
        let cases = [
            (AdsDataType::Sint, "SINT", 1, -129),
            (AdsDataType::Sint, "SINT", 1, 128),
            (AdsDataType::Usint, "USINT", 1, -1),
            (AdsDataType::Usint, "USINT", 1, 256),
            (AdsDataType::Int, "INT", 2, -32_769),
            (AdsDataType::Int, "INT", 2, 32_768),
            (AdsDataType::Int, "INT", 2, 70_000),
            (AdsDataType::Uint, "UINT", 2, -1),
            (AdsDataType::Uint, "UINT", 2, 65_536),
            (AdsDataType::Dint, "DINT", 4, i64::from(i32::MIN) - 1),
            (AdsDataType::Dint, "DINT", 4, i64::from(i32::MAX) + 1),
            (AdsDataType::Udint, "UDINT", 4, -1),
            (AdsDataType::Udint, "UDINT", 4, i64::from(u32::MAX) + 1),
            (AdsDataType::Ulint, "ULINT", 8, -1),
        ];
        let mut failures = Vec::new();
        for (kind, name, size, value) in cases {
            let result = encode_ads_value(kind, TagValue::Int(value), size);
            if !matches!(&result, Err(DriverError::UnsupportedType { device_type })
                if device_type == &format!("value {value} out of range for ADS {name}"))
            {
                failures.push((name, value, result));
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn rejects_unrepresentable_ulint_reads() {
        for value in [1_u64 << 63, u64::MAX] {
            let result = decode_ads_value(AdsDataType::Ulint, &value.to_le_bytes());
            assert!(
                matches!(&result, Err(DriverError::UnsupportedType { device_type })
                if device_type == "ULINT value exceeds OpenWebHMI signed integer range"),
                "{result:?}"
            );
        }
    }

    #[test]
    fn builds_browse_nodes() {
        let table = SymbolTable::new([SymbolEntry {
            name: "MAIN.Speed".to_string(),
            index_group: 1,
            index_offset: 2,
            type_name: "REAL".to_string(),
            size: 4,
            base_type: 4,
            data_type: Some(AdsDataType::Real),
        }]);
        let nodes = table.browse(Some("MAIN"));
        assert_eq!(nodes.len(), 1);
        assert_eq!(
            nodes[0]
                .address
                .as_ref()
                .map(|address| address.raw.as_str()),
            Some("MAIN.Speed")
        );
    }
}
