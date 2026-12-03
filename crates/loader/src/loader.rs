use crate::elf::dynamic::{DynamicEntry, read_dynamic, read_needed_names};
use crate::elf::enums::p_type::PType;
use crate::elf::header::ElfHeader;
use crate::elf::program_header::ElfProgramHeader;
use crate::self_format::header::SelfHeader;

use memory::address_space::AddressSpace;
use memory::permissions::Permissions;

use crate::elf::tags::tags::{DT_SCE_STRSZ, DT_SCE_STRTAB};
use crate::self_format::segment::{
    SelfSegment, copy_segment, elf_range_file_offset, segment_file_offset,
};
use std::fs::File;
use std::io;
use std::io::{Read, Seek, SeekFrom};

#[derive(Default)]
pub struct LoadedExecutable {
    pub self_header: Option<SelfHeader>,
    pub self_segments: Option<Vec<SelfSegment>>,
    pub elf_header: ElfHeader,
    pub elf_program_headers: Vec<ElfProgramHeader>,
    pub memory: AddressSpace,
    pub entry_point: u64,
    pub dynamic_entries: Vec<DynamicEntry>,
}

impl std::fmt::Debug for LoadedExecutable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LoadedExecutable")
            .field("self_header", &self.self_header)
            .field("self_segments", &self.self_segments)
            .field("elf_header", &self.elf_header)
            .field("elf_program_headers", &self.elf_program_headers)
            .field("entry_point", &self.entry_point)
            .field("dynamic_entries", &self.dynamic_entries)
            .finish_non_exhaustive()
    }
}

const LOAD_BIAS: u64 = 0x100000000;

pub fn load(mut f: File) -> io::Result<LoadedExecutable> {
    let loaded_executable = LoadedExecutable::default();

    // Identify the file format.
    let mut magic = [0u8; 4];
    f.read_exact(&mut magic)?;

    // Return to the beginning of the file.
    f.seek(SeekFrom::Start(0))?;

    match magic {
        [0x4F, 0x15, 0x3D, 0x1D] => {
            println!("Loading SELF Header");
            load_self(f, loaded_executable)
        }
        [0x7F, 0x45, 0x4C, 0x46] => {
            println!("Loading ELF Header");
            load_elf(f, loaded_executable)
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Unknown executable format",
        )),
    }
}

fn load_self(mut f: File, mut loaded_executable: LoadedExecutable) -> io::Result<LoadedExecutable> {
    let header = SelfHeader::read(&mut f)?;
    let mut segments: Vec<SelfSegment> = Vec::new();

    for _ in 0..header.segment_count {
        segments.push(SelfSegment::read(&mut f)?);
    }

    println!("Number of SELF segments: {}", segments.len());
    loaded_executable.self_header = Some(header);
    loaded_executable.self_segments = Some(segments);
    load_elf(f, loaded_executable)
}

fn load_elf(mut file: File, mut loaded_executable: LoadedExecutable) -> io::Result<LoadedExecutable> {
    let elf_base = file.stream_position()?;
    let elf = ElfHeader::read(&mut file)?;

    // ELF program header offsets are relative to the embedded ELF
    let ph_offset = elf_base
        .checked_add(elf.e_phoff)
        .ok_or_else(|| io::Error::other("Program header offset overflow"))?;

    file.seek(SeekFrom::Start(ph_offset))?;

    // Step 1: Read Header
    let mut headers = Vec::with_capacity(elf.e_phnum as usize);
    for _ in 0..elf.e_phnum {
        headers.push(ElfProgramHeader::read(&mut file)?);
    }
    println!("Number of ELF program headers: {}", headers.len());

    for (index, ph) in headers.iter().enumerate() {
        match ph.p_type {
            PType::PtLoad => {
                if ph.p_filesz > ph.p_memsz {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "ELF file size exceeds segment memory size",
                    ));
                }

                if ph.p_memsz == 0 {
                    continue;
                }

                let guest_address = LOAD_BIAS
                    .checked_add(ph.p_vaddr)
                    .ok_or_else(|| io::Error::other("Guest address overflow"))?;

                let memory_size = usize::try_from(ph.p_memsz)
                    .map_err(|_| io::Error::other("Segment size too large"))?;

                let permissions = Permissions::new(ph.p_flags);

                loaded_executable.memory
                    .map(guest_address, memory_size, permissions)
                    .map_err(io::Error::other)?;

                if ph.p_filesz > 0 {
                    let file_offset = segment_file_offset(index, ph, loaded_executable.self_segments.as_deref())?;
                    copy_segment(
                        &mut file,
                        &mut loaded_executable.memory,
                        file_offset,
                        guest_address,
                        ph.p_filesz,
                    )?;
                }

                println!(
                    "Loaded PT_LOAD {index}: base={guest_address:#X}, file_size={:#X}, memory_size={:#X}, flags={:#X}",
                    ph.p_filesz, ph.p_memsz, ph.p_flags
                );
            }
            PType::PtDynamic => {
                let file_offset = elf_range_file_offset(index, &headers, loaded_executable.self_segments.as_deref())?;
                println!("PT_DYNAMIC (Index: {index}):");
                println!("File offset:    {:#X}", ph.p_offset);
                println!("Virtual addr:   {:#X}", ph.p_vaddr);
                println!("File size:      {:#X}", ph.p_filesz);
                println!("Memory size:    {:#X}", ph.p_memsz);
                println!("Alignment:      {:#X}", ph.p_align);
                println!("PT_DYNAMIC actual file offset: {file_offset:#X}");

                file.seek(SeekFrom::Start(file_offset))?;
                let entries = read_dynamic(&mut file, ph.p_filesz)?;
                for entry in &entries {
                    println!("tag={:#X}, value={:#X}", entry.tag, entry.value);
                }
                loaded_executable.dynamic_entries.extend(entries);

                // Find the string table's offset within the dynamic-linking data.
                let strtab_offset = loaded_executable.dynamic_entries
                    .iter()
                    .find(|entry| entry.tag == DT_SCE_STRTAB)
                    .ok_or_else(|| io::Error::other("String table not found"))?
                    .value;

                // Find the size of the string table.
                let strtab_size = loaded_executable.dynamic_entries
                    .iter()
                    .find(|entry| entry.tag == DT_SCE_STRSZ)
                    .ok_or_else(|| io::Error::other("String table size not found"))?
                    .value;

                let dynlib_base = elf_range_file_offset(8, &headers, loaded_executable.self_segments.as_deref())?;

                let strtab_file_offset = dynlib_base
                    .checked_add(strtab_offset)
                    .ok_or_else(|| io::Error::other("String table offset overflow"))?;

                // Read every DT_NEEDED library name.
                let needed_names = read_needed_names(
                    &mut file,
                    &loaded_executable.dynamic_entries,
                    strtab_file_offset,
                    strtab_size,
                )?;

                for name in &needed_names {
                    println!("Required library: {name}");
                }

                loaded_executable.entry_point = LOAD_BIAS
                    .checked_add(elf.e_entry)
                    .ok_or_else(|| io::Error::other("Entry point overflow"))?;

                println!("Entry point: {:#X}", loaded_executable.entry_point);

                if let Ok(byte) = loaded_executable.memory.read_byte(loaded_executable.entry_point) {
                    println!("Entry point byte: {byte:#X}");
                }
            }
            _ => {
                continue;
            }
        }
    }

    println!("{:#?}", &loaded_executable);
    Ok(loaded_executable)
}
