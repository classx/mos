#![no_std]
#![no_main]

use core::panic::PanicInfo;

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    loop {}
}

#[no_mangle]
pub extern "C" fn kernel_main() -> ! {
    // Init serial (COM1 at 0x3F8) and write a message to QEMU stdio
    serial_init();
    serial_write(b"Hello from kernel via serial!\r\n");

    loop {
        unsafe { core::arch::asm!("hlt") }
    }
}

#[inline(always)]
fn outb(port: u16, val: u8) {
    unsafe { core::arch::asm!("out dx, al", in("dx") port, in("al") val, options(nostack, preserves_flags)) }
}

#[inline(always)]
fn inb(port: u16) -> u8 {
    let mut val: u8 = 0;
    unsafe { core::arch::asm!("in al, dx", in("dx") port, out("al") val, options(nostack, preserves_flags)) }
    val
}

fn serial_init() {
    // Disable interrupts
    outb(0x3F8 + 1, 0x00);
    // Enable DLAB
    outb(0x3F8 + 3, 0x80);
    // Set baud divisor to 3 (38400 baud)
    outb(0x3F8 + 0, 0x03);
    outb(0x3F8 + 1, 0x00);
    // 8 bits, no parity, one stop bit
    outb(0x3F8 + 3, 0x03);
    // Enable FIFO, clear, 14-byte threshold
    outb(0x3F8 + 2, 0xC7);
    // IRQs enabled, RTS/DSR set
    outb(0x3F8 + 4, 0x0B);
}

fn serial_write(buf: &[u8]) {
    for &b in buf {
        // Wait for Transmitter Holding Register Empty
        while (inb(0x3F8 + 5) & 0x20) == 0 {}
        outb(0x3F8, b);
    }
}