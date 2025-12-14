#![no_std]
#![no_main]


extern crate alloc;

use uefi::prelude::*;
use uefi::proto::media::file::*;
use uefi::table::boot::*;
use core::fmt::Write;
use alloc::vec::Vec;
use core::slice;

mod elf;
use elf::{Elf64Header, Elf64ProgramHeader, PT_LOAD};


// // ---------------- ELF structures ----------------


// #[repr(C)]
// struct Elf64Header {
//     e_ident: [u8; 16],
//     e_type: u16,
//     e_machine: u16,
//     e_version: u32,
//     e_entry: u64,
//     e_phoff: u64,
//     e_shoff: u64,
//     e_flags: u32,
//     e_ehsize: u16,
//     e_phentsize: u16,
//     e_phnum: u16,
//     e_shentsize: u16,
//     e_shnum: u16,
//     e_shstrndx: u16,
// }


// #[repr(C)]
// struct Elf64ProgramHeader {
//     p_type: u32,
//     p_flags: u32,
//     p_offset: u64,
//     p_vaddr: u64,
//     p_paddr: u64,
//     p_filesz: u64,
//     p_memsz: u64,
//     p_align: u64,
// }


//const PT_LOAD: u32 = 1;


// Panic handler is provided by `uefi_services`; no local override


// ---------------- Entry point ----------------


#[entry]
fn efi_main(handle: Handle, mut st: SystemTable<Boot>) -> Status {
    // init UEFI services (logger, alloc)
    uefi_services::init(&mut st).unwrap();


    st.stdout().reset(false).unwrap();
    st.stdout().write_str("UEFI bootloader start\n").unwrap();


    let entry = load_kernel(handle, &mut st);


    st.stdout().write_str("Kernel loaded, exit boot services\n").unwrap();

    // Exit Boot Services (specify memory type for map buffer)
    let (_st, _map) = st.exit_boot_services(MemoryType::LOADER_DATA);


    if entry == 0 {
        loop {
            unsafe { core::arch::asm!("hlt") }
        }
    } else {
        let kernel: extern "C" fn() -> ! = unsafe {
            core::mem::transmute(entry)
        };
        kernel();
    }
}


// ---------------- ELF loader ----------------


fn load_kernel(handle: Handle, st: &mut SystemTable<Boot>) -> u64 {
    let bs = st.boot_services();

    // Open filesystem and root volume
    let mut fs = bs.get_image_file_system(handle).unwrap();
    let mut volume = fs.open_volume().unwrap();

    // Open kernel ELF file at \mos\kernel.elf
    let kernel_path = cstr16!("\\kernel.elf");
    let file = match volume.open(kernel_path, FileMode::Read, FileAttribute::empty()) {
        Ok(fh) => fh,
        Err(_) => return 0,
    };

    // Cast to RegularFile to read contents
    let mut reg = match file.into_regular_file() {
        Some(r) => r,
        None => return 0,
    };

    // Query file size via FileInfo
    let mut info_buf = [0u8; 512];
    let info = reg.get_info::<FileInfo>(&mut info_buf).unwrap();
    let file_size = info.file_size() as usize;

    // Read entire ELF into buffer
    let mut buf = Vec::with_capacity(file_size);
    unsafe { buf.set_len(file_size); }
    let mut read_slice = &mut buf[..];
    reg.read(read_slice).unwrap();

    // Parse ELF header
    if file_size < core::mem::size_of::<Elf64Header>() { return 0; }
    let hdr = unsafe { &*(buf.as_ptr() as *const Elf64Header) };

    // Basic sanity: 0x7F 'ELF' magic and 64-bit
    if hdr.e_ident[0] != 0x7F || hdr.e_ident[1] != b'E' || hdr.e_ident[2] != b'L' || hdr.e_ident[3] != b'F' {
        return 0;
    }

    // Program headers table
    let ph_offset = hdr.e_phoff as usize;
    let ph_entsize = hdr.e_phentsize as usize;
    let ph_num = hdr.e_phnum as usize;
    if ph_offset + ph_entsize * ph_num > file_size { return 0; }

    // Helper lambdas
    fn align_up(v: usize, a: usize) -> usize { (v + a - 1) & !(a - 1) }
    fn pages_from_bytes(bytes: usize) -> usize { align_up(bytes, 4096) / 4096 }

    // Load PT_LOAD segments
    for i in 0..ph_num {
        let off = ph_offset + i * ph_entsize;
        let ph = unsafe { &*(buf.as_ptr().add(off) as *const Elf64ProgramHeader) };
        if ph.p_type != PT_LOAD { continue; }

        let filesz = ph.p_filesz as usize;
        let memsz = ph.p_memsz as usize;
        let vaddr = ph.p_vaddr as usize; // place segment at virtual address
        let align = if ph.p_align == 0 { 4096 } else { ph.p_align as usize };

        // Allocate pages for segment at requested physical address
        let pages = pages_from_bytes(align_up(memsz, 4096));
        let mem_type = if (ph.p_flags & 0x1) != 0 { // PF_X
            MemoryType::LOADER_CODE
        } else {
            MemoryType::LOADER_DATA
        };

        // Reserve pages (physical) to ensure memory availability; mapping is assumed
        if bs.allocate_pages(AllocateType::AnyPages, mem_type, pages).is_err() {
            return 0;
        }

        // Destination where the segment should reside
        let dest_ptr = vaddr as *mut u8;

        // Copy file bytes to destination if within buffer
        if filesz > 0 {
            let src_off = ph.p_offset as usize;
            if src_off + filesz > buf.len() { return 0; }
            unsafe {
                core::ptr::copy_nonoverlapping(buf.as_ptr().add(src_off), dest_ptr, filesz);
            }
        }

        // Zero the BSS portion
        if memsz > filesz {
            let bss_len = memsz - filesz;
            unsafe { core::ptr::write_bytes(dest_ptr.add(filesz), 0, bss_len); }
        }
    }

    // Return ELF entry address (assumed to be physical for kernel_main)
    hdr.e_entry as u64
}