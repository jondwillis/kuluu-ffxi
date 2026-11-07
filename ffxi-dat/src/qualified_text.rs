//! Internal source qualification shared by the command and spell text adapters.

use crate::archive::DatRoot;
use crate::key_item_text::{
    read_u32_le, KeyItemTextError, ENTRY_COUNT_OFFSET, ENTRY_SIZE_OFFSET, HEADER_SIZE_OFFSET,
    INDEX_SIZE_OFFSET,
};
use crate::menu_text::{parse_menu_text, MenuTextTable};
use sha2::{Digest, Sha256};
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum QualifiedTextError {
    #[error("cannot resolve text resource file ID {file_id}: {source}")]
    Resolve {
        file_id: u32,
        #[source]
        source: crate::DatError,
    },
    #[error("cannot read text resource file ID {file_id} at {}: {source}", path.display())]
    Read {
        file_id: u32,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("text resource file ID {file_id} has unqualified SHA256 {sha256}")]
    WrongResource { file_id: u32, sha256: String },
    #[error("text resource file ID {file_id} has an unsupported fixed-row shape")]
    Shape { file_id: u32 },
    #[error("cannot decode text resource file ID {file_id}: {source}")]
    Parse {
        file_id: u32,
        #[source]
        source: KeyItemTextError,
    },
}

#[derive(Clone, Copy)]
pub(crate) struct ResourceSpec<'a> {
    pub(crate) file_id: u32,
    pub(crate) sha256: &'a str,
    pub(crate) stride: Option<usize>,
    pub(crate) count: usize,
}

/// SHA256 identity of resource bytes, without assigning source qualification.
pub fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(crate) fn qualified_table(
    bytes: &[u8],
    spec: ResourceSpec<'_>,
) -> Result<MenuTextTable, QualifiedTextError> {
    qualify_hash(bytes, spec.file_id, spec.sha256)?;
    let header = read_u32_le(bytes, HEADER_SIZE_OFFSET).map(|v| v as usize);
    let stride = read_u32_le(bytes, ENTRY_SIZE_OFFSET).unwrap_or(0) as usize;
    let fixed_size = spec
        .count
        .checked_mul(stride)
        .and_then(|size| header.and_then(|header| header.checked_add(size)));
    if header != Some(0x40)
        || read_u32_le(bytes, INDEX_SIZE_OFFSET) != Some(0)
        || stride == 0
        || spec.stride.is_some_and(|expected| expected != stride)
        || read_u32_le(bytes, ENTRY_COUNT_OFFSET).map(|v| v as usize) != Some(spec.count)
        || fixed_size != Some(bytes.len())
    {
        return Err(QualifiedTextError::Shape {
            file_id: spec.file_id,
        });
    }
    parse_menu_text(bytes).map_err(|source| QualifiedTextError::Parse {
        file_id: spec.file_id,
        source,
    })
}

pub(crate) fn qualify_hash(
    bytes: &[u8],
    file_id: u32,
    expected: &str,
) -> Result<(), QualifiedTextError> {
    let sha256 = digest(bytes);
    if sha256 != expected {
        return Err(QualifiedTextError::WrongResource { file_id, sha256 });
    }
    Ok(())
}

pub(crate) fn read_resource(root: &DatRoot, file_id: u32) -> Result<Vec<u8>, QualifiedTextError> {
    let location = root
        .resolve(file_id)
        .map_err(|source| QualifiedTextError::Resolve { file_id, source })?;
    let path = location.path_under(root);
    std::fs::read(&path).map_err(|source| QualifiedTextError::Read {
        file_id,
        path,
        source,
    })
}
