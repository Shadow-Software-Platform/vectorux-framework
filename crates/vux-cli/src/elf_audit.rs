#![forbid(unsafe_code)]
//! Pure-Rust ELF32 Little-Endian Section & `.symtab` Auditor (`VUX-SPEC-03` §3.6, `DEF-P3-02`).
//!
//! Parses real linked ARMv6-M (`thumbv6m-none-eabi`) ELF32 files with zero external tools
//! (`objdump`/`readelf` unnecessary) and `#![forbid(unsafe_code)]`:
//! - Sums `SHF_ALLOC` sections into `.text` (executable), `.rodata` (read-only progbits),
//!   `.data` (writable progbits), and `.bss` (writable nobits).
//! - Parses `SHT_SYMTAB` + linked string table to detect AND measure all defined
//!   (`st_shndx != SHN_UNDEF`) `__aeabi_d*`, `__aeabi_f*`, soft-float helpers, and
//!   `__rust_alloc*` heap allocation symbols (`STB_LOCAL`, `STB_GLOBAL`, `STB_WEAK`).

use std::collections::BTreeMap;

use vux_math::VuxError;

// ELF32 Constants
const ELF_MAGIC: [u8; 4] = [0x7F, b'E', b'L', b'F'];
const ELFCLASS32: u8 = 1;
const ELFDATA2LSB: u8 = 1;
pub const EM_ARM: u16 = 40;

const SHT_PROGBITS: u32 = 1;
const SHT_SYMTAB: u32 = 2;
const SHT_STRTAB: u32 = 3;
const SHT_NOBITS: u32 = 8;

const SHF_WRITE: u32 = 0x1;
const SHF_ALLOC: u32 = 0x2;
const SHF_EXECINSTR: u32 = 0x4;

const SHN_UNDEF: u16 = 0;

/// Defined symbol hit recorded during ELF32 `.symtab` auditing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditedSymbol {
    pub name: String,
    pub bind: u8,
    pub sym_type: u8,
    pub shndx: u16,
    pub value: u32,
    pub size: u32,
}

/// Complete deterministic audit report for a linked ARMv6-M ELF32 artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ElfAuditReport {
    pub e_machine: u16,
    pub section_count: u16,
    pub text_bytes: u64,
    pub rodata_bytes: u64,
    pub data_bytes: u64,
    pub bss_bytes: u64,
    pub other_alloc_bytes: u64,
    pub section_sizes: BTreeMap<String, u64>,
    pub total_defined_symbols: usize,
    pub aeabi_d_symbols: Vec<AuditedSymbol>,
    pub aeabi_f_symbols: Vec<AuditedSymbol>,
    pub rust_alloc_symbols: Vec<AuditedSymbol>,
    pub aeabi_d_bytes: u64,
    pub aeabi_f_bytes: u64,
}

impl ElfAuditReport {
    /// Total read-only Flash footprint (`.text + .rodata`).
    #[inline]
    pub const fn text_plus_rodata_bytes(&self) -> u64 {
        self.text_bytes + self.rodata_bytes
    }

    /// Total Flash image footprint (`.text + .rodata + .data + other_alloc`).
    #[allow(dead_code)]
    #[inline]
    pub const fn flash_bytes(&self) -> u64 {
        self.text_bytes + self.rodata_bytes + self.data_bytes + self.other_alloc_bytes
    }

    /// Total static SRAM footprint (`.data + .bss`).
    #[inline]
    pub const fn static_sram_bytes(&self) -> u64 {
        self.data_bytes + self.bss_bytes
    }

    /// Returns `true` iff the ELF32 binary is an ARM binary with zero defined soft-float
    /// symbols (`__aeabi_d*`/`__aeabi_f*`), zero heap allocator symbols (`__rust_alloc*`),
    /// and `.text + .rodata <= max_flash_bytes`.
    pub fn is_clean_q16_baremetal(&self, max_flash_bytes: u64) -> bool {
        self.e_machine == EM_ARM
            && self.aeabi_d_symbols.is_empty()
            && self.aeabi_f_symbols.is_empty()
            && self.rust_alloc_symbols.is_empty()
            && self.text_plus_rodata_bytes() <= max_flash_bytes
    }
}

#[derive(Debug, Clone, Copy)]
struct Shdr32 {
    sh_name: u32,
    sh_type: u32,
    sh_flags: u32,
    sh_offset: u32,
    sh_size: u32,
    sh_link: u32,
    sh_entsize: u32,
}

fn read_u16_le(buf: &[u8], off: usize) -> Result<u16, VuxError> {
    let end = off.checked_add(2).ok_or(VuxError::CorruptStream)?;
    if end > buf.len() {
        return Err(VuxError::CorruptStream);
    }
    Ok(u16::from_le_bytes([buf[off], buf[off + 1]]))
}

fn read_u32_le(buf: &[u8], off: usize) -> Result<u32, VuxError> {
    let end = off.checked_add(4).ok_or(VuxError::CorruptStream)?;
    if end > buf.len() {
        return Err(VuxError::CorruptStream);
    }
    Ok(u32::from_le_bytes([
        buf[off],
        buf[off + 1],
        buf[off + 2],
        buf[off + 3],
    ]))
}

fn read_cstr(strtab: &[u8], name_off: u32) -> String {
    let start = name_off as usize;
    if start >= strtab.len() {
        return String::new();
    }
    let slice = &strtab[start..];
    let len = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
    String::from_utf8_lossy(&slice[..len]).into_owned()
}

fn is_double_softfloat_symbol(name: &str) -> bool {
    name.starts_with("__aeabi_d")
        || name.starts_with("__aeabi_i2d")
        || name.starts_with("__aeabi_ui2d")
        || name.starts_with("__aeabi_l2d")
        || name.starts_with("__aeabi_ul2d")
        || name.starts_with("__aeabi_cd")
        || matches!(
            name,
            "__adddf3"
                | "__subdf3"
                | "__muldf3"
                | "__divdf3"
                | "__cmpdf2"
                | "__eqdf2"
                | "__nedf2"
                | "__ltdf2"
                | "__ledf2"
                | "__gtdf2"
                | "__gedf2"
                | "__unorddf2"
                | "__fixdfsi"
                | "__fixunsdfsi"
                | "__fixdfdi"
                | "__fixunsdfdi"
                | "__floatsidf"
                | "__floatunsidf"
                | "__floatdidf"
                | "__floatundidf"
        )
}

fn is_single_softfloat_symbol(name: &str) -> bool {
    name.starts_with("__aeabi_f")
        || name.starts_with("__aeabi_i2f")
        || name.starts_with("__aeabi_ui2f")
        || name.starts_with("__aeabi_l2f")
        || name.starts_with("__aeabi_ul2f")
        || name.starts_with("__aeabi_cf")
        || matches!(
            name,
            "__addsf3"
                | "__subsf3"
                | "__mulsf3"
                | "__divsf3"
                | "__cmpsf2"
                | "__eqsf2"
                | "__nesf2"
                | "__ltsf2"
                | "__lesf2"
                | "__gtsf2"
                | "__gesf2"
                | "__unordsf2"
                | "__extendsfdf2"
                | "__truncdfsf2"
        )
}

fn is_rust_alloc_symbol(name: &str) -> bool {
    name.starts_with("__rust_alloc")
        || name.starts_with("__rust_realloc")
        || name.starts_with("__rust_dealloc")
        || name.starts_with("__rdl_alloc")
        || name.contains("alloc_error_handler")
}

/// Audits an ELF32 little-endian file byte slice (`thumbv6m-none-eabi` or compatible ELF32).
pub fn audit_elf32(bytes: &[u8]) -> Result<ElfAuditReport, VuxError> {
    if bytes.len() < 52 {
        return Err(VuxError::InvalidFormat);
    }
    if bytes[0..4] != ELF_MAGIC {
        return Err(VuxError::InvalidFormat);
    }
    if bytes[4] != ELFCLASS32 || bytes[5] != ELFDATA2LSB {
        return Err(VuxError::InvalidFormat);
    }

    let e_machine = read_u16_le(bytes, 18)?;
    let e_shoff = read_u32_le(bytes, 32)? as usize;
    let e_shentsize = read_u16_le(bytes, 46)? as usize;
    let e_shnum = read_u16_le(bytes, 48)?;
    let e_shstrndx = read_u16_le(bytes, 50)?;

    if e_shnum == 0 || e_shentsize < 40 {
        return Err(VuxError::InvalidFormat);
    }
    let sh_table_bytes = (e_shnum as usize)
        .checked_mul(e_shentsize)
        .ok_or(VuxError::CorruptStream)?;
    let sh_table_end = e_shoff
        .checked_add(sh_table_bytes)
        .ok_or(VuxError::CorruptStream)?;
    if sh_table_end > bytes.len() {
        return Err(VuxError::CorruptStream);
    }

    let mut sections = Vec::with_capacity(e_shnum as usize);
    for i in 0..(e_shnum as usize) {
        let base = e_shoff + i * e_shentsize;
        sections.push(Shdr32 {
            sh_name: read_u32_le(bytes, base)?,
            sh_type: read_u32_le(bytes, base + 4)?,
            sh_flags: read_u32_le(bytes, base + 8)?,
            sh_offset: read_u32_le(bytes, base + 16)?,
            sh_size: read_u32_le(bytes, base + 20)?,
            sh_link: read_u32_le(bytes, base + 24)?,
            sh_entsize: read_u32_le(bytes, base + 36)?,
        });
    }

    let shstrtab: &[u8] = if (e_shstrndx as usize) < sections.len() {
        let s = sections[e_shstrndx as usize];
        let off = s.sh_offset as usize;
        let end = off
            .checked_add(s.sh_size as usize)
            .ok_or(VuxError::CorruptStream)?;
        if end > bytes.len() {
            return Err(VuxError::CorruptStream);
        }
        &bytes[off..end]
    } else {
        &[]
    };

    let mut text_bytes = 0u64;
    let mut rodata_bytes = 0u64;
    let mut data_bytes = 0u64;
    let mut bss_bytes = 0u64;
    let mut other_alloc_bytes = 0u64;
    let mut section_sizes = BTreeMap::new();

    for sec in &sections {
        if (sec.sh_flags & SHF_ALLOC) == 0 {
            continue;
        }
        let name = read_cstr(shstrtab, sec.sh_name);
        let sz = sec.sh_size as u64;
        if !name.is_empty() {
            *section_sizes.entry(name.clone()).or_insert(0) += sz;
        }

        if (sec.sh_flags & SHF_EXECINSTR) != 0 || name.starts_with(".text") {
            text_bytes = text_bytes.saturating_add(sz);
        } else if sec.sh_type == SHT_NOBITS || name.starts_with(".bss") {
            bss_bytes = bss_bytes.saturating_add(sz);
        } else if (sec.sh_flags & SHF_WRITE) != 0 || name.starts_with(".data") {
            data_bytes = data_bytes.saturating_add(sz);
        } else if sec.sh_type == SHT_PROGBITS
            || name.starts_with(".rodata")
            || name.starts_with(".vector_table")
        {
            rodata_bytes = rodata_bytes.saturating_add(sz);
        } else {
            other_alloc_bytes = other_alloc_bytes.saturating_add(sz);
        }
    }

    let mut total_defined_symbols = 0usize;
    let mut aeabi_d_symbols = Vec::new();
    let mut aeabi_f_symbols = Vec::new();
    let mut rust_alloc_symbols = Vec::new();
    let mut aeabi_d_bytes = 0u64;
    let mut aeabi_f_bytes = 0u64;

    for sec in &sections {
        if sec.sh_type != SHT_SYMTAB {
            continue;
        }
        let entsize = if sec.sh_entsize >= 16 {
            sec.sh_entsize as usize
        } else {
            16usize
        };
        let off = sec.sh_offset as usize;
        let sz = sec.sh_size as usize;
        let end = off.checked_add(sz).ok_or(VuxError::CorruptStream)?;
        if end > bytes.len() {
            return Err(VuxError::CorruptStream);
        }
        let link = sec.sh_link as usize;
        if link >= sections.len() || sections[link].sh_type != SHT_STRTAB {
            return Err(VuxError::CorruptStream);
        }
        let str_sec = sections[link];
        let str_off = str_sec.sh_offset as usize;
        let str_end = str_off
            .checked_add(str_sec.sh_size as usize)
            .ok_or(VuxError::CorruptStream)?;
        if str_end > bytes.len() {
            return Err(VuxError::CorruptStream);
        }
        let strtab = &bytes[str_off..str_end];

        let count = sz / entsize;
        for idx in 0..count {
            let e_off = off + idx * entsize;
            let st_name = read_u32_le(bytes, e_off)?;
            let st_value = read_u32_le(bytes, e_off + 4)?;
            let st_size = read_u32_le(bytes, e_off + 8)?;
            let st_info = bytes[e_off + 12];
            let st_shndx = read_u16_le(bytes, e_off + 14)?;

            if st_shndx == SHN_UNDEF {
                continue;
            }
            let bind = st_info >> 4;
            let sym_type = st_info & 0x0F;
            let name = read_cstr(strtab, st_name);
            if name.is_empty() {
                continue;
            }
            total_defined_symbols += 1;

            let sym = AuditedSymbol {
                name: name.clone(),
                bind,
                sym_type,
                shndx: st_shndx,
                value: st_value,
                size: st_size,
            };

            if is_double_softfloat_symbol(&name) {
                aeabi_d_bytes = aeabi_d_bytes.saturating_add(st_size as u64);
                aeabi_d_symbols.push(sym);
            } else if is_single_softfloat_symbol(&name) {
                aeabi_f_bytes = aeabi_f_bytes.saturating_add(st_size as u64);
                aeabi_f_symbols.push(sym);
            } else if is_rust_alloc_symbol(&name) {
                rust_alloc_symbols.push(sym);
            }
        }
    }

    Ok(ElfAuditReport {
        e_machine,
        section_count: e_shnum,
        text_bytes,
        rodata_bytes,
        data_bytes,
        bss_bytes,
        other_alloc_bytes,
        section_sizes,
        total_defined_symbols,
        aeabi_d_symbols,
        aeabi_f_symbols,
        rust_alloc_symbols,
        aeabi_d_bytes,
        aeabi_f_bytes,
    })
}

/// Audits an ELF32 file from disk path.
pub fn audit_elf32_file(path: &std::path::Path) -> Result<ElfAuditReport, VuxError> {
    let bytes = std::fs::read(path).map_err(|_| VuxError::ParseFailure)?;
    audit_elf32(&bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthesizes a valid little-endian ARMv6-M ELF32 file in memory for exact unit & negative-control testing.
    fn build_synthetic_arm_elf32(
        text_size: u32,
        rodata_size: u32,
        data_size: u32,
        bss_size: u32,
        symbols: &[(&str, u8, u16, u32)],
    ) -> Vec<u8> {
        let mut buf = vec![0u8; 52];
        // ELF header
        buf[0..4].copy_from_slice(&ELF_MAGIC);
        buf[4] = ELFCLASS32;
        buf[5] = ELFDATA2LSB;
        buf[6] = 1; // EV_CURRENT
        buf[16..18].copy_from_slice(&2u16.to_le_bytes()); // ET_EXEC
        buf[18..20].copy_from_slice(&EM_ARM.to_le_bytes());
        buf[20..24].copy_from_slice(&1u32.to_le_bytes()); // EV_CURRENT
        buf[40..42].copy_from_slice(&52u16.to_le_bytes()); // e_ehsize
        buf[46..48].copy_from_slice(&40u16.to_le_bytes()); // e_shentsize
        buf[48..50].copy_from_slice(&8u16.to_le_bytes()); // 8 sections (0..7)
        buf[50..52].copy_from_slice(&7u16.to_le_bytes()); // .shstrtab is section 7

        // Section payloads
        let text_off = buf.len() as u32;
        buf.resize(buf.len() + text_size as usize, 0x00);

        let rodata_off = buf.len() as u32;
        buf.resize(buf.len() + rodata_size as usize, 0xAA);

        let data_off = buf.len() as u32;
        buf.resize(buf.len() + data_size as usize, 0x55);

        // .strtab (section 6) and .symtab (section 5)
        let mut strtab = vec![0u8];
        let mut symtab = vec![0u8; 16]; // null symbol 0
        for &(name, bind, shndx, sz) in symbols {
            let name_off = strtab.len() as u32;
            strtab.extend_from_slice(name.as_bytes());
            strtab.push(0);

            symtab.extend_from_slice(&name_off.to_le_bytes()); // st_name
            symtab.extend_from_slice(&0x0800_0100u32.to_le_bytes()); // st_value
            symtab.extend_from_slice(&sz.to_le_bytes()); // st_size
            symtab.push((bind << 4) | 2); // STT_FUNC
            symtab.push(0); // st_other
            symtab.extend_from_slice(&shndx.to_le_bytes()); // st_shndx
        }

        let symtab_off = buf.len() as u32;
        let symtab_sz = symtab.len() as u32;
        buf.extend_from_slice(&symtab);

        let strtab_off = buf.len() as u32;
        let strtab_sz = strtab.len() as u32;
        buf.extend_from_slice(&strtab);

        // .shstrtab (section 7)
        let mut shstr = vec![0u8];
        let mut add_shname = |s: &str| -> u32 {
            let off = shstr.len() as u32;
            shstr.extend_from_slice(s.as_bytes());
            shstr.push(0);
            off
        };
        let n_text = add_shname(".text");
        let n_rodata = add_shname(".rodata");
        let n_data = add_shname(".data");
        let n_bss = add_shname(".bss");
        let n_symtab = add_shname(".symtab");
        let n_strtab = add_shname(".strtab");
        let n_shstr = add_shname(".shstrtab");

        let shstr_off = buf.len() as u32;
        let shstr_sz = shstr.len() as u32;
        buf.extend_from_slice(&shstr);

        // Align section header table to 4 bytes
        while !buf.len().is_multiple_of(4) {
            buf.push(0);
        }
        let shoff = buf.len() as u32;
        buf[32..36].copy_from_slice(&shoff.to_le_bytes());

        let push_shdr = |out: &mut Vec<u8>,
                         name: u32,
                         ty: u32,
                         flags: u32,
                         offset: u32,
                         size: u32,
                         link: u32,
                         entsize: u32| {
            out.extend_from_slice(&name.to_le_bytes());
            out.extend_from_slice(&ty.to_le_bytes());
            out.extend_from_slice(&flags.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes()); // sh_addr
            out.extend_from_slice(&offset.to_le_bytes());
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&link.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes()); // sh_info
            out.extend_from_slice(&4u32.to_le_bytes()); // sh_addralign
            out.extend_from_slice(&entsize.to_le_bytes());
        };

        // 0: SHT_NULL
        push_shdr(&mut buf, 0, 0, 0, 0, 0, 0, 0);
        // 1: .text
        push_shdr(
            &mut buf,
            n_text,
            SHT_PROGBITS,
            SHF_ALLOC | SHF_EXECINSTR,
            text_off,
            text_size,
            0,
            0,
        );
        // 2: .rodata
        push_shdr(
            &mut buf,
            n_rodata,
            SHT_PROGBITS,
            SHF_ALLOC,
            rodata_off,
            rodata_size,
            0,
            0,
        );
        // 3: .data
        push_shdr(
            &mut buf,
            n_data,
            SHT_PROGBITS,
            SHF_ALLOC | SHF_WRITE,
            data_off,
            data_size,
            0,
            0,
        );
        // 4: .bss
        push_shdr(
            &mut buf,
            n_bss,
            SHT_NOBITS,
            SHF_ALLOC | SHF_WRITE,
            data_off + data_size,
            bss_size,
            0,
            0,
        );
        // 5: .symtab (linked to section 6 .strtab)
        push_shdr(
            &mut buf,
            n_symtab,
            SHT_SYMTAB,
            0,
            symtab_off,
            symtab_sz,
            6,
            16,
        );
        // 6: .strtab
        push_shdr(&mut buf, n_strtab, SHT_STRTAB, 0, strtab_off, strtab_sz, 0, 0);
        // 7: .shstrtab
        push_shdr(&mut buf, n_shstr, SHT_STRTAB, 0, shstr_off, shstr_sz, 0, 0);

        buf
    }

    #[test]
    fn clean_q16_arm_elf32_passes_audit() {
        let elf = build_synthetic_arm_elf32(
            12_288,
            6_088,
            128,
            2_048,
            &[
                ("Reset", 1, 1, 64),
                ("vux_render_q16_frame", 1, 1, 1024),
                ("__aeabi_dadd", 1, SHN_UNDEF, 0), // UNDEF external ref must not count as defined!
            ],
        );
        let rep = audit_elf32(&elf).unwrap();
        assert_eq!(rep.e_machine, EM_ARM);
        assert_eq!(rep.text_bytes, 12_288);
        assert_eq!(rep.rodata_bytes, 6_088);
        assert_eq!(rep.data_bytes, 128);
        assert_eq!(rep.bss_bytes, 2_048);
        assert_eq!(rep.text_plus_rodata_bytes(), 18_376);
        assert_eq!(rep.static_sram_bytes(), 2_176);
        assert!(rep.aeabi_d_symbols.is_empty());
        assert!(rep.aeabi_f_symbols.is_empty());
        assert!(rep.rust_alloc_symbols.is_empty());
        assert!(rep.is_clean_q16_baremetal(32_768));
    }

    #[test]
    fn negative_control_catches_defined_softfloat_and_alloc_symbols() {
        let elf = build_synthetic_arm_elf32(
            28_000,
            2_048,
            64,
            512,
            &[
                ("Reset", 1, 1, 64),
                ("__aeabi_dadd", 1, 1, 780),
                ("__aeabi_dmul", 0, 1, 920), // STB_LOCAL defined soft-float must ALSO be caught!
                ("__aeabi_fadd", 1, 1, 410),
                ("__rust_alloc", 1, 1, 180),
            ],
        );
        let rep = audit_elf32(&elf).unwrap();
        assert_eq!(rep.aeabi_d_symbols.len(), 2);
        assert_eq!(rep.aeabi_d_bytes, 1700);
        assert_eq!(rep.aeabi_f_symbols.len(), 1);
        assert_eq!(rep.aeabi_f_bytes, 410);
        assert_eq!(rep.rust_alloc_symbols.len(), 1);
        assert!(!rep.is_clean_q16_baremetal(32_768));
    }

    #[test]
    fn malformed_and_truncated_elf_rejected_without_panic() {
        assert_eq!(audit_elf32(&[]), Err(VuxError::InvalidFormat));
        assert_eq!(audit_elf32(b"NOT_AN_ELF_FILE_AT_ALL_00000000000000000000000000000000"), Err(VuxError::InvalidFormat));
        let mut bad = build_synthetic_arm_elf32(64, 64, 0, 0, &[]);
        bad.truncate(80);
        assert!(audit_elf32(&bad).is_err());
    }
}
