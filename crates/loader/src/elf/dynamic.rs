use crate::elf::tags::tags::DT_NEEDED;
use crate::helpers::{read_bytes, read_u64};
use std::io::{self, Read, Seek, SeekFrom};

pub const DT_NULL: i64 = 0;

#[derive(Debug)]
pub struct DynamicEntry {
    pub tag: i64,
    pub value: u64,
}

pub fn read_dynamic(reader: &mut impl Read, byte_size: u64) -> io::Result<Vec<DynamicEntry>> {
    const ENTRY_SIZE: u64 = 16;

    if byte_size % ENTRY_SIZE != 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Dynamic table size is not a multiple of 16",
        ));
    }

    let mut entries = Vec::new();

    for _ in 0..byte_size / ENTRY_SIZE {
        let tag = i64::from_le_bytes(read_bytes::<8>(reader)?);
        let value = read_u64(reader)?;

        if tag == DT_NULL {
            return Ok(entries);
        }

        entries.push(DynamicEntry { tag, value });
    }

    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "Dynamic table is missing DT_NULL",
    ))
}

pub fn read_needed_names(
    file: &mut (impl Read + Seek),
    entries: &[DynamicEntry],
    strtab_file_offset: u64,
    strtab_size: u64,
) -> io::Result<Vec<String>> {
    let mut names = Vec::new();

    for entry in entries.iter().filter(|entry| entry.tag == DT_NEEDED) {
        if entry.value >= strtab_size {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "DT_NEEDED offset exceeds string table",
            ));
        }

        let name_offset = strtab_file_offset
            .checked_add(entry.value)
            .ok_or_else(|| io::Error::other("String offset overflow"))?;

        file.seek(SeekFrom::Start(name_offset))?;

        let mut bytes = Vec::new();
        let max_length = strtab_size - entry.value;
        let mut terminated = false;

        for _ in 0..max_length {
            let mut byte = [0u8; 1];
            file.read_exact(&mut byte)?;

            if byte[0] == 0 {
                terminated = true;
                break;
            }

            bytes.push(byte[0]);
        }

        if !terminated {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Library name is not null-terminated",
            ));
        }

        let name =
            String::from_utf8(bytes).map_err(|_| io::Error::other("Invalid library name"))?;

        names.push(name);
    }

    Ok(names)
}
