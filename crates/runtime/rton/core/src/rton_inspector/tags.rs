use serde_rton::RtonTag;

use super::types::RtonTagInfo;

pub fn rton_tag_info(byte: u8) -> Option<RtonTagInfo> {
    Some(match RtonTag::try_from(byte).ok()? {
        RtonTag::BooleanFalse => RtonTagInfo {
            name: "BoolFalse",
            category: "bool",
            payload_kind: "none",
        },
        RtonTag::BooleanTrue => RtonTagInfo {
            name: "BoolTrue",
            category: "bool",
            payload_kind: "none",
        },
        RtonTag::StringAsterisk => RtonTagInfo {
            name: "StringAsterisk",
            category: "string",
            payload_kind: "literal *",
        },
        RtonTag::I8 => RtonTagInfo {
            name: "Int8",
            category: "number",
            payload_kind: "i8",
        },
        RtonTag::I8Zero => RtonTagInfo {
            name: "Int8Zero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::U8 => RtonTagInfo {
            name: "UInt8",
            category: "number",
            payload_kind: "u8",
        },
        RtonTag::U8Zero => RtonTagInfo {
            name: "UInt8Zero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::I16 => RtonTagInfo {
            name: "Int16",
            category: "number",
            payload_kind: "i16le",
        },
        RtonTag::I16Zero => RtonTagInfo {
            name: "Int16Zero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::U16 => RtonTagInfo {
            name: "UInt16",
            category: "number",
            payload_kind: "u16le",
        },
        RtonTag::U16Zero => RtonTagInfo {
            name: "UInt16Zero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::I32 => RtonTagInfo {
            name: "Int32",
            category: "number",
            payload_kind: "i32le",
        },
        RtonTag::I32Zero => RtonTagInfo {
            name: "Int32Zero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::F32 => RtonTagInfo {
            name: "Float",
            category: "number",
            payload_kind: "f32le",
        },
        RtonTag::F32Zero => RtonTagInfo {
            name: "FloatZero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::I32RawVarInt => RtonTagInfo {
            name: "I32RawVarInt",
            category: "varint",
            payload_kind: "raw varint i32",
        },
        RtonTag::I32ZigZagVarInt => RtonTagInfo {
            name: "I32ZigZagVarInt",
            category: "varint",
            payload_kind: "zigzag i32",
        },
        RtonTag::U32 => RtonTagInfo {
            name: "UInt32",
            category: "number",
            payload_kind: "u32le",
        },
        RtonTag::U32Zero => RtonTagInfo {
            name: "UInt32Zero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::U32VarInt => RtonTagInfo {
            name: "U32VarInt",
            category: "varint",
            payload_kind: "varint u32",
        },
        RtonTag::I64 => RtonTagInfo {
            name: "Int64",
            category: "number",
            payload_kind: "i64le",
        },
        RtonTag::I64Zero => RtonTagInfo {
            name: "Int64Zero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::F64 => RtonTagInfo {
            name: "Double",
            category: "number",
            payload_kind: "f64le",
        },
        RtonTag::F64Zero => RtonTagInfo {
            name: "DoubleZero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::I64RawVarInt => RtonTagInfo {
            name: "I64RawVarInt",
            category: "varint",
            payload_kind: "raw varint i64",
        },
        RtonTag::I64ZigZagVarInt => RtonTagInfo {
            name: "I64ZigZagVarInt",
            category: "varint",
            payload_kind: "zigzag i64",
        },
        RtonTag::U64 => RtonTagInfo {
            name: "UInt64",
            category: "number",
            payload_kind: "u64le",
        },
        RtonTag::U64Zero => RtonTagInfo {
            name: "UInt64Zero",
            category: "number",
            payload_kind: "zero",
        },
        RtonTag::U64VarInt => RtonTagInfo {
            name: "U64VarInt",
            category: "varint",
            payload_kind: "varint u64",
        },
        RtonTag::StringLatin1Direct => RtonTagInfo {
            name: "StringLatin1Direct",
            category: "string",
            payload_kind: "Latin-1 direct",
        },
        RtonTag::StringWideDirect => RtonTagInfo {
            name: "StringWideDirect",
            category: "string",
            payload_kind: "wide direct",
        },
        RtonTag::Rtid => RtonTagInfo {
            name: "Rtid",
            category: "rtid",
            payload_kind: "rtid payload",
        },
        RtonTag::RtidNull => RtonTagInfo {
            name: "RtidNull",
            category: "rtid",
            payload_kind: "none",
        },
        RtonTag::ObjectBegin => RtonTagInfo {
            name: "ObjectStart",
            category: "container",
            payload_kind: "object entries",
        },
        RtonTag::ArrayBegin => RtonTagInfo {
            name: "ArrayStart",
            category: "container",
            payload_kind: "array capacity",
        },
        RtonTag::BinaryBlob => RtonTagInfo {
            name: "BinaryBlob",
            category: "binary",
            payload_kind: "binary blob",
        },
        RtonTag::StringLatin1Definition => RtonTagInfo {
            name: "StringLatin1Definition",
            category: "string table",
            payload_kind: "Latin-1 definition",
        },
        RtonTag::StringLatin1Reference => RtonTagInfo {
            name: "StringLatin1Reference",
            category: "string table",
            payload_kind: "Latin-1 reference",
        },
        RtonTag::StringWideDefinition => RtonTagInfo {
            name: "StringWideDefinition",
            category: "string table",
            payload_kind: "wide definition",
        },
        RtonTag::StringWideReference => RtonTagInfo {
            name: "StringWideReference",
            category: "string table",
            payload_kind: "wide reference",
        },
        RtonTag::IndexedLatin1StringDefinition => RtonTagInfo {
            name: "StrIndexedLatin1Def",
            category: "indexed string table",
            payload_kind: "Latin-1 definition",
        },
        RtonTag::IndexedLatin1StringReference => RtonTagInfo {
            name: "StrIndexedLatin1Ref",
            category: "indexed string table",
            payload_kind: "Latin-1 reference",
        },
        RtonTag::IndexedUtf32StringDefinition => RtonTagInfo {
            name: "StrIndexedUtf32Def",
            category: "indexed string table",
            payload_kind: "UTF-32LE definition",
        },
        RtonTag::IndexedUtf32StringReference => RtonTagInfo {
            name: "StrIndexedUtf32Ref",
            category: "indexed string table",
            payload_kind: "UTF-32LE reference",
        },
        RtonTag::IndexedLatin1StringDefinitionWithValueEndOffset => RtonTagInfo {
            name: "StrIndexedLatin1DefWithValueEndOffset",
            category: "indexed string table",
            payload_kind: "Latin-1 definition + value-end offset",
        },
        RtonTag::IndexedLatin1StringReferenceWithValueEndOffset => RtonTagInfo {
            name: "StrIndexedLatin1RefWithValueEndOffset",
            category: "indexed string table",
            payload_kind: "Latin-1 reference + value-end offset",
        },
        RtonTag::IndexedUtf32StringDefinitionWithValueEndOffset => RtonTagInfo {
            name: "StrIndexedUtf32DefWithValueEndOffset",
            category: "indexed string table",
            payload_kind: "UTF-32LE definition + value-end offset",
        },
        RtonTag::IndexedUtf32StringReferenceWithValueEndOffset => RtonTagInfo {
            name: "StrIndexedUtf32RefWithValueEndOffset",
            category: "indexed string table",
            payload_kind: "UTF-32LE reference + value-end offset",
        },
        RtonTag::IndexedObjectBegin => RtonTagInfo {
            name: "ObjectStartIndexed",
            category: "container",
            payload_kind: "object entries",
        },
        RtonTag::IndexedArrayBegin => RtonTagInfo {
            name: "ArrayStartIndexed",
            category: "container",
            payload_kind: "u32 capacity + offset table",
        },
        RtonTag::IndexedRtid => RtonTagInfo {
            name: "RtidIndexed",
            category: "rtid",
            payload_kind: "rtid payload",
        },
        RtonTag::IndexedBinaryBlob => RtonTagInfo {
            name: "BinaryBlobIndexed",
            category: "binary",
            payload_kind: "binary blob",
        },
        RtonTag::IndexedBoolean => RtonTagInfo {
            name: "BoolIndexed",
            category: "bool",
            payload_kind: "u8 bool",
        },
        RtonTag::ArrayCapacity => RtonTagInfo {
            name: "ArrayCapacity",
            category: "container",
            payload_kind: "array capacity",
        },
        RtonTag::ArrayEnd => RtonTagInfo {
            name: "ArrayEnd",
            category: "container",
            payload_kind: "none",
        },
        RtonTag::ObjectEnd => RtonTagInfo {
            name: "ObjectEnd",
            category: "container",
            payload_kind: "none",
        },
    })
}
