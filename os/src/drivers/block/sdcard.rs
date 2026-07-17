use super::BlockDevice;
use crate::config::CLOCK_FREQ;
use crate::sync::UPSafeCell;
use crate::timer::get_time;
use alloc::vec;
use core::convert::TryInto;
use k210_sdcard::{CardInfo, SdCard, BLOCK_SIZE};

const BENCHMARK_BLOCKS: usize = 256;
const BENCHMARK_BYTES: usize = BENCHMARK_BLOCKS * BLOCK_SIZE;
const BENCHMARK_START_SECTOR: u64 = 64 * 1024 * 1024 / BLOCK_SIZE as u64;

pub struct SDCardWrapper(UPSafeCell<SdCard>);

impl SDCardWrapper {
    pub fn new() -> Self {
        let (sdcard, info) = unsafe { SdCard::new() }.unwrap();
        assert!(info.capacity_bytes / BLOCK_SIZE as u64 > 0);
        println!(
            "init sdcard! high-speed: {}, SPI: {} Hz",
            info.high_speed,
            sdcard.data_clock_hz()
        );
        benchmark(&sdcard, info);
        Self(unsafe { UPSafeCell::new(sdcard) })
    }
}

impl Default for SDCardWrapper {
    fn default() -> Self {
        Self::new()
    }
}

fn benchmark(sdcard: &SdCard, info: CardInfo) {
    let total_sectors = info.capacity_bytes / BLOCK_SIZE as u64;
    assert!(total_sectors > BENCHMARK_BLOCKS as u64 + 1);
    let start_sector = if total_sectors > BENCHMARK_START_SECTOR + BENCHMARK_BLOCKS as u64 {
        BENCHMARK_START_SECTOR
    } else {
        total_sectors - BENCHMARK_BLOCKS as u64 - 1
    };

    let mut original = vec![0u8; BENCHMARK_BYTES];
    let mut pattern = vec![0u8; BENCHMARK_BYTES];
    let mut read_back = vec![0u8; BENCHMARK_BYTES];

    read_sectors(sdcard, start_sector, &mut original);
    for (index, byte) in pattern.iter_mut().enumerate() {
        *byte = (index as u8).wrapping_mul(31) ^ 0xa5;
    }

    println!(
        "[sdcard] benchmarking {} KiB at sector {} (SPI {} Hz)",
        BENCHMARK_BYTES / 1024,
        start_sector,
        sdcard.data_clock_hz()
    );

    benchmark_single_block(sdcard, start_sector, &original, &pattern, &mut read_back);
    benchmark_multi_block(sdcard, start_sector, &original, &pattern, &mut read_back);
}

fn benchmark_single_block(
    sdcard: &SdCard,
    start_sector: u64,
    original: &[u8],
    pattern: &[u8],
    read_back: &mut [u8],
) {
    let write_start = get_time();
    write_sectors(sdcard, start_sector, pattern);
    let write_ticks = get_time() - write_start;

    let read_start = get_time();
    read_sectors(sdcard, start_sector, read_back);
    let read_ticks = get_time() - read_start;

    assert_eq!(read_back, pattern, "SD-card single-block data mismatch");
    write_sectors(sdcard, start_sector, original);
    read_sectors(sdcard, start_sector, read_back);
    assert_eq!(read_back, original, "SD-card single-block restore failed");

    print_result("single-block", "write", write_ticks);
    print_result("single-block", "read", read_ticks);
    println!("[sdcard] single-block benchmark data restored");
}

fn benchmark_multi_block(
    sdcard: &SdCard,
    start_sector: u64,
    original: &[u8],
    pattern: &[u8],
    read_back: &mut [u8],
) {
    let sector = start_sector.try_into().unwrap();
    let write_start = get_time();
    sdcard.write_blocks(sector, pattern).unwrap();
    let write_ticks = get_time() - write_start;

    let read_start = get_time();
    sdcard.read_blocks(sector, read_back).unwrap();
    let read_ticks = get_time() - read_start;

    assert_eq!(read_back, pattern, "SD-card multi-block data mismatch");
    sdcard.write_blocks(sector, original).unwrap();
    sdcard.read_blocks(sector, read_back).unwrap();
    assert_eq!(read_back, original, "SD-card multi-block restore failed");

    print_result("multi-block", "write", write_ticks);
    print_result("multi-block", "read", read_ticks);
    println!("[sdcard] multi-block benchmark data restored");
}

fn read_sectors(sdcard: &SdCard, start_sector: u64, buffer: &mut [u8]) {
    for (index, block) in buffer.chunks_mut(BLOCK_SIZE).enumerate() {
        sdcard
            .read_blocks((start_sector + index as u64).try_into().unwrap(), block)
            .unwrap();
    }
}

fn write_sectors(sdcard: &SdCard, start_sector: u64, buffer: &[u8]) {
    for (index, block) in buffer.chunks(BLOCK_SIZE).enumerate() {
        let sector = start_sector + index as u64;
        if let Err(error) = sdcard.write_blocks(sector.try_into().unwrap(), block) {
            panic!(
                "SD-card benchmark write failed at sector {}: {:?}",
                sector, error
            );
        }
    }
}

fn print_result(mode: &str, operation: &str, ticks: usize) {
    let ticks = ticks.max(1);
    let elapsed_ms = ticks as u128 * 1000 / CLOCK_FREQ as u128;
    let kib_per_second = BENCHMARK_BYTES as u128 * CLOCK_FREQ as u128 / ticks as u128 / 1024;
    println!(
        "[sdcard] {} {}: {} ms, {} KiB/s",
        mode, operation, elapsed_ms, kib_per_second
    );
}

impl BlockDevice for SDCardWrapper {
    fn read_block(&self, block_id: usize, buffer: &mut [u8]) {
        self.0
            .exclusive_access()
            .read_blocks(block_id.try_into().unwrap(), buffer)
            .unwrap();
    }

    fn write_block(&self, block_id: usize, buffer: &[u8]) {
        self.0
            .exclusive_access()
            .write_blocks(block_id.try_into().unwrap(), buffer)
            .unwrap();
    }

    fn read_blocks(&self, start_block_id: usize, buffer: &mut [u8]) {
        self.0
            .exclusive_access()
            .read_blocks(start_block_id.try_into().unwrap(), buffer)
            .unwrap();
    }

    fn write_blocks(&self, start_block_id: usize, buffer: &[u8]) {
        self.0
            .exclusive_access()
            .write_blocks(start_block_id.try_into().unwrap(), buffer)
            .unwrap();
    }
}
