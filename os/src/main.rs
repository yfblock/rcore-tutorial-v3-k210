#![no_std]
#![no_main]
#![feature(alloc_error_handler)]

extern crate alloc;

#[macro_use]
extern crate bitflags;

macro_rules! fn_addr {
    ($function:path) => {
        $function as *const () as usize
    };
}

#[cfg(feature = "board_k210")]
#[path = "boards/k210.rs"]
mod board;
#[cfg(not(any(feature = "board_k210")))]
#[path = "boards/qemu.rs"]
mod board;

#[macro_use]
mod console;
mod config;
mod drivers;
mod fs;
mod lang_items;
mod mm;
mod sbi;
mod sync;
mod syscall;
mod task;
mod timer;
mod trap;

use core::arch::global_asm;

global_asm!(include_str!("entry.asm"));

fn clear_bss() {
    extern "C" {
        fn sbss();
        fn ebss();
    }
    unsafe {
        let start = fn_addr!(sbss);
        let end = fn_addr!(ebss);
        core::slice::from_raw_parts_mut(start as *mut u8, end - start).fill(0);
    }
}

#[no_mangle]
pub fn rust_main() -> ! {
    clear_bss();
    println!("[kernel] Hello, world!");
    mm::init();
    mm::remap_test();
    trap::init();
    #[cfg(feature = "board_k210")]
    let _block_device = drivers::BLOCK_DEVICE.clone();
    trap::enable_timer_interrupt();
    timer::set_next_trigger();
    fs::list_apps();
    #[cfg(feature = "board_k210")]
    fs::benchmark_read("usertests");
    task::add_initproc();
    task::run_tasks();
    panic!("Unreachable in rust_main!");
}
