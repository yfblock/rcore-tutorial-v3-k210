#![no_std]

mod registers;

use core::convert::TryInto;
use k210_hal::prelude::*;
use k210_pac::Peripherals;
use k210_soc::{sleep::usleep, sysctl};
use registers::{
    CentralClockEnable, ClockThreshold1, FpioaIo, FpioaRegisters, GpioHsRegisters,
    PeripheralClockEnable, SpiControl, SpiExtendedControl, SpiRegisters, SysctlRegisters,
    FPIOA_BASE, GPIOHS_BASE, SPI0_BASE, SYSCTL_BASE,
};
use tock_registers::interfaces::{ReadWriteable, Readable, Writeable};

pub const BLOCK_SIZE: usize = 512;

const SD_CS_GPIOHS_PIN: u8 = 7;
const SPI_ENGINE_CHIP_SELECT: u32 = 3;
const RESPONSE_ATTEMPTS: usize = 0x0fff;
const WRITE_BUSY_ATTEMPTS: usize = 1_000_000;
const READY_CONFIRM_BYTES: usize = 8;
const DEFAULT_DATA_CLOCK_HZ: u32 = 25_000_000;
const HIGH_SPEED_DATA_CLOCK_HZ: u32 = 50_000_000;

const FPIOA_SPI0_MISO: usize = 26;
const FPIOA_SPI0_SCLK: usize = 27;
const FPIOA_SPI0_MOSI: usize = 28;
const FPIOA_SPI0_CS: usize = 29;

const SPI0_D0_DEFAULT: u32 = 0x00b0_3f04;
const SPI0_D1_DEFAULT: u32 = 0x00b0_3f05;
const SPI0_SCLK_DEFAULT: u32 = 0x0000_1f11;
const GPIOHS7_DEFAULT: u32 = 0x0090_1f1f;

const START_DATA_TOKEN: u8 = 0xfe;
const START_MULTI_WRITE_TOKEN: u8 = 0xfc;
const STOP_MULTI_WRITE_TOKEN: u8 = 0xfd;

#[repr(u8)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    GoIdle = 0,
    SwitchFunction = 6,
    SendIfCondition = 8,
    SendCsd = 9,
    SendCid = 10,
    StopTransmission = 12,
    ReadSingleBlock = 17,
    ReadMultipleBlock = 18,
    SetWriteBlockEraseCount = 23,
    WriteSingleBlock = 24,
    WriteMultipleBlock = 25,
    SendOperatingCondition = 41,
    ApplicationCommand = 55,
    ReadOcr = 58,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    ClockSetup,
    CommandFailed(Command, u8),
    CardCapacityStatusNotSet([u8; 4]),
    CardInfo,
    DataToken(usize, u8),
    DataResponse(u8),
    InvalidBufferLength,
    RegisterToken(Command, u8),
    SwitchToken(u8),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CardInfo {
    pub capacity_bytes: u64,
    pub block_size: u64,
    pub high_speed: bool,
}

pub struct SdCard {
    spi: Spi0,
}

impl SdCard {
    /// Takes ownership of the K210 SD-card pins and SPI0 peripheral.
    ///
    /// # Safety
    ///
    /// The caller must ensure that no other code accesses SPI0 or GPIOHS pin 7.
    pub unsafe fn new() -> Result<(Self, CardInfo), Error> {
        usleep(100_000);

        let peripherals = Peripherals::steal();
        let pll0_hz =
            sysctl::pll_set_freq(sysctl::pll::PLL0, 800_000_000).map_err(|_| Error::ClockSetup)?;
        sysctl::pll_set_freq(sysctl::pll::PLL1, 300_000_000).map_err(|_| Error::ClockSetup)?;
        sysctl::pll_set_freq(sysctl::pll::PLL2, 45_158_400).map_err(|_| Error::ClockSetup)?;

        let clocks = k210_hal::clock::Clocks::new();
        peripherals.UARTHS.configure(115_200.bps(), &clocks);

        let spi = Spi0::new(pll0_hz / 2);
        spi.initialize();
        let card = Self { spi };
        let info = card.initialize_card()?;
        Ok((card, info))
    }

    pub fn read_blocks(&self, sector: u32, buffer: &mut [u8]) -> Result<(), Error> {
        if buffer.is_empty() || !buffer.len().is_multiple_of(BLOCK_SIZE) {
            return Err(Error::InvalidBufferLength);
        }
        self.prepare_command()?;

        let multiple = buffer.len() != BLOCK_SIZE;
        self.send_command(
            if multiple {
                Command::ReadMultipleBlock
            } else {
                Command::ReadSingleBlock
            },
            sector,
            0,
        );
        let response = self.response();
        if response != 0 {
            self.finish_command();
            return Err(Error::CommandFailed(
                if multiple {
                    Command::ReadMultipleBlock
                } else {
                    Command::ReadSingleBlock
                },
                response,
            ));
        }

        for (block_index, chunk) in buffer.chunks_mut(BLOCK_SIZE).enumerate() {
            let token = self.response();
            if token != START_DATA_TOKEN {
                self.finish_command();
                return Err(Error::DataToken(block_index, token));
            }
            self.spi.receive_data_block(chunk);
        }

        if multiple {
            self.send_command(Command::StopTransmission, 0, 0);
            let mut stuff_byte = [0];
            self.spi.receive(&mut stuff_byte);
            let response = self.response();
            if response != 0 {
                self.finish_command();
                return Err(Error::CommandFailed(Command::StopTransmission, response));
            }
            let ready = self.wait_ready();
            self.finish_command();
            ready?;
            return Ok(());
        }
        self.finish_command();
        Ok(())
    }

    pub fn data_clock_hz(&self) -> u32 {
        self.spi.clock_rate()
    }

    pub fn write_blocks(&self, sector: u32, buffer: &[u8]) -> Result<(), Error> {
        if buffer.is_empty() || !buffer.len().is_multiple_of(BLOCK_SIZE) {
            return Err(Error::InvalidBufferLength);
        }
        self.prepare_command()?;

        let multiple = buffer.len() != BLOCK_SIZE;
        let token = if multiple {
            self.send_command(Command::ApplicationCommand, 0, 0);
            let response = self.response();
            self.finish_command();
            if response != 0 {
                return Err(Error::CommandFailed(Command::ApplicationCommand, response));
            }

            self.send_command(
                Command::SetWriteBlockEraseCount,
                (buffer.len() / BLOCK_SIZE).try_into().unwrap(),
                0,
            );
            let _ = self.response();
            self.finish_command();
            self.send_command(Command::WriteMultipleBlock, sector, 0);
            START_MULTI_WRITE_TOKEN
        } else {
            self.send_command(Command::WriteSingleBlock, sector, 0);
            START_DATA_TOKEN
        };

        let response = self.response();
        if response != 0 {
            self.finish_command();
            return Err(Error::CommandFailed(
                if multiple {
                    Command::WriteMultipleBlock
                } else {
                    Command::WriteSingleBlock
                },
                response,
            ));
        }

        for block in buffer.chunks(BLOCK_SIZE) {
            self.spi.transmit_data_block(token, block);
            if let Err(error) = self.data_response() {
                if multiple {
                    self.spi.transmit(&[0xff, STOP_MULTI_WRITE_TOKEN]);
                    let _ = self.wait_ready();
                }
                self.finish_command();
                return Err(error);
            }
        }
        if multiple {
            self.spi.transmit(&[0xff, STOP_MULTI_WRITE_TOKEN]);
            let ready = self.wait_ready();
            self.finish_command();
            ready?;
            return Ok(());
        }
        self.finish_command();
        Ok(())
    }

    fn initialize_card(&self) -> Result<CardInfo, Error> {
        self.spi.set_clock_rate(200_000);
        self.spi.set_chip_select(true);
        self.spi.transmit(&[0xff; 10]);

        let mut response = 0xff;
        for _ in 0..10 {
            self.send_command(Command::GoIdle, 0, 0x95);
            response = self.response();
            self.finish_command();
            if response == 1 {
                break;
            }
            usleep(1_000);
        }
        if response != 1 {
            return Err(Error::CommandFailed(Command::GoIdle, response));
        }

        self.send_command(Command::SendIfCondition, 0x01aa, 0x87);
        response = self.response();
        let mut condition = [0u8; 4];
        self.spi.receive(&mut condition);
        self.finish_command();
        if response != 1 {
            return Err(Error::CommandFailed(Command::SendIfCondition, response));
        }

        for attempt in 0..255 {
            self.send_command(Command::ApplicationCommand, 0, 0);
            response = self.response();
            self.finish_command();
            if response != 1 {
                return Err(Error::CommandFailed(Command::ApplicationCommand, response));
            }

            self.send_command(Command::SendOperatingCondition, 0x4000_0000, 0);
            response = self.response();
            self.finish_command();
            if response == 0 {
                break;
            }
            if attempt == 254 {
                return Err(Error::CommandFailed(
                    Command::SendOperatingCondition,
                    response,
                ));
            }
        }

        let mut ocr = [0u8; 4];
        for attempt in 0..255 {
            self.send_command(Command::ReadOcr, 0, 1);
            response = self.response();
            self.spi.receive(&mut ocr);
            self.finish_command();
            if response == 0 {
                break;
            }
            if attempt == 254 {
                return Err(Error::CommandFailed(Command::ReadOcr, response));
            }
        }
        if ocr[0] & 0x40 == 0 {
            return Err(Error::CardCapacityStatusNotSet(ocr));
        }

        self.spi.set_clock_rate(DEFAULT_DATA_CLOCK_HZ);
        let mut info = self.read_card_info()?;
        info.high_speed = self.enable_high_speed().unwrap_or(false);
        Ok(info)
    }

    fn enable_high_speed(&self) -> Result<bool, Error> {
        const HIGH_SPEED_FUNCTION: u8 = 1;
        const QUERY_HIGH_SPEED: u32 = 0x00ff_fff0 | HIGH_SPEED_FUNCTION as u32;
        const SWITCH_HIGH_SPEED: u32 = 0x80ff_fff0 | HIGH_SPEED_FUNCTION as u32;

        let query = self.switch_function(QUERY_HIGH_SPEED)?;
        if query[13] & (1 << HIGH_SPEED_FUNCTION) == 0 {
            return Ok(false);
        }

        let switched = self.switch_function(SWITCH_HIGH_SPEED)?;
        if switched[16] & 0x0f != HIGH_SPEED_FUNCTION {
            return Ok(false);
        }

        self.spi.set_clock_rate(HIGH_SPEED_DATA_CLOCK_HZ);
        if self.read_register(Command::SendCsd).is_err() {
            self.spi.set_clock_rate(DEFAULT_DATA_CLOCK_HZ);
            return Ok(false);
        }
        Ok(true)
    }

    fn switch_function(&self, argument: u32) -> Result<[u8; 64], Error> {
        self.prepare_command()?;
        self.send_command(Command::SwitchFunction, argument, 0);
        let response = self.response();
        if response != 0 {
            self.finish_command();
            return Err(Error::CommandFailed(Command::SwitchFunction, response));
        }
        let token = self.response();
        if token != START_DATA_TOKEN {
            self.finish_command();
            return Err(Error::SwitchToken(token));
        }
        let mut status = [0u8; 64];
        self.spi.receive(&mut status);
        let mut crc = [0u8; 2];
        self.spi.receive(&mut crc);
        self.finish_command();
        Ok(status)
    }

    fn read_card_info(&self) -> Result<CardInfo, Error> {
        let csd = self.read_register(Command::SendCsd)?;
        let _cid = self.read_register(Command::SendCid)?;
        let read_block_length = csd[5] & 0x0f;
        let device_size =
            ((u32::from(csd[7]) & 0x3f) << 16) | (u32::from(csd[8]) << 8) | u32::from(csd[9]);
        let block_size = 1u64 << read_block_length;
        let capacity_bytes = (u64::from(device_size) + 1) * 1024 * block_size;
        if capacity_bytes == 0 {
            return Err(Error::CardInfo);
        }
        Ok(CardInfo {
            capacity_bytes,
            block_size,
            high_speed: false,
        })
    }

    fn read_register(&self, command: Command) -> Result<[u8; 18], Error> {
        self.send_command(command, 0, 0);
        let response = self.response();
        if response != 0 {
            self.finish_command();
            return Err(Error::CommandFailed(command, response));
        }
        let token = self.response();
        if token != START_DATA_TOKEN {
            self.finish_command();
            return Err(Error::RegisterToken(command, token));
        }
        let mut data = [0u8; 18];
        self.spi.receive(&mut data);
        self.finish_command();
        Ok(data)
    }

    fn send_command(&self, command: Command, argument: u32, crc: u8) {
        self.spi.set_chip_select(false);
        self.spi.transmit(&[
            command as u8 | 0x40,
            (argument >> 24) as u8,
            (argument >> 16) as u8,
            (argument >> 8) as u8,
            argument as u8,
            crc,
        ]);
    }

    fn prepare_command(&self) -> Result<(), Error> {
        self.spi.set_chip_select(false);
        let ready = self.wait_ready();
        if ready.is_err() {
            self.finish_command();
        }
        ready
    }

    fn finish_command(&self) {
        self.spi.set_chip_select(true);
        self.spi.transmit(&[0xff]);
    }

    fn response(&self) -> u8 {
        let mut response = [0xff];
        for _ in 0..RESPONSE_ATTEMPTS {
            self.spi.receive(&mut response);
            if response[0] != 0xff {
                break;
            }
        }
        response[0]
    }

    fn data_response(&self) -> Result<(), Error> {
        let mut response = [0xff];
        for _ in 0..RESPONSE_ATTEMPTS {
            self.spi.receive(&mut response);
            if response[0] != 0xff {
                break;
            }
        }
        if response[0] & 0x1f != 0x05 {
            return Err(Error::DataResponse(response[0]));
        }
        self.wait_ready()
    }

    fn wait_ready(&self) -> Result<(), Error> {
        let mut response = [0];
        let mut ready_bytes = 0;
        for _ in 0..WRITE_BUSY_ATTEMPTS {
            self.spi.receive(&mut response);
            if response[0] == 0xff {
                ready_bytes += 1;
                if ready_bytes == READY_CONFIRM_BYTES {
                    return Ok(());
                }
            } else {
                ready_bytes = 0;
            }
        }
        Err(Error::DataResponse(0))
    }
}

struct Spi0 {
    source_clock_hz: u32,
}

impl Spi0 {
    fn new(source_clock_hz: u32) -> Self {
        Self { source_clock_hz }
    }

    fn registers(&self) -> &'static SpiRegisters {
        unsafe { &*(SPI0_BASE as *const SpiRegisters) }
    }

    fn gpiohs(&self) -> &'static GpioHsRegisters {
        unsafe { &*(GPIOHS_BASE as *const GpioHsRegisters) }
    }

    fn fpioa(&self) -> &'static FpioaRegisters {
        unsafe { &*(FPIOA_BASE as *const FpioaRegisters) }
    }

    fn sysctl(&self) -> &'static SysctlRegisters {
        unsafe { &*(SYSCTL_BASE as *const SysctlRegisters) }
    }

    fn initialize(&self) {
        self.sysctl()
            .central_clock_enable
            .modify(CentralClockEnable::APB0::SET + CentralClockEnable::APB2::SET);
        self.sysctl()
            .peripheral_clock_enable
            .modify(PeripheralClockEnable::FPIOA::SET + PeripheralClockEnable::SPI0::SET);
        self.sysctl()
            .clock_threshold1
            .modify(ClockThreshold1::SPI0.val(0));

        self.fpioa().io[FPIOA_SPI0_SCLK].set(SPI0_SCLK_DEFAULT);
        self.fpioa().io[FPIOA_SPI0_MOSI].set(SPI0_D0_DEFAULT);
        self.fpioa().io[FPIOA_SPI0_MISO].set(SPI0_D1_DEFAULT);
        self.fpioa().io[FPIOA_SPI0_CS].set(GPIOHS7_DEFAULT);
        self.fpioa().io[FPIOA_SPI0_CS].modify(FpioaIo::PULL_UP::CLEAR + FpioaIo::PULL_DOWN::SET);

        let pin = 1u32 << SD_CS_GPIOHS_PIN;
        self.gpiohs()
            .output_enable
            .set(self.gpiohs().output_enable.get() | pin);
        self.gpiohs()
            .input_enable
            .set(self.gpiohs().input_enable.get() & !pin);
        self.set_chip_select(true);
        self.set_clock_rate(200_000);
    }

    fn set_chip_select(&self, high: bool) {
        let pin = 1u32 << SD_CS_GPIOHS_PIN;
        let value = self.gpiohs().output_value.get();
        self.gpiohs()
            .output_value
            .set(if high { value | pin } else { value & !pin });
    }

    fn set_clock_rate(&self, target_hz: u32) -> u32 {
        let divider = (self.source_clock_hz / target_hz).clamp(2, 65_534);
        self.registers().baud_rate.set(divider);
        self.source_clock_hz / divider
    }

    fn clock_rate(&self) -> u32 {
        self.source_clock_hz / self.registers().baud_rate.get()
    }

    fn configure(&self, receive: bool) {
        let registers = self.registers();
        registers.interrupt_mask.set(0);
        registers.dma_control.set(0);
        registers.dma_tx_level.set(0x10);
        registers.dma_rx_level.set(0);
        registers.slave_enable.set(0);
        registers.enable.set(0);
        registers.control0.write(
            SpiControl::WORK_MODE::Mode0
                + if receive {
                    SpiControl::TRANSFER_MODE::Receive
                } else {
                    SpiControl::TRANSFER_MODE::Transmit
                }
                + SpiControl::FRAME_FORMAT::Standard
                + SpiControl::DATA_LENGTH.val(7),
        );
        registers.extended_control.write(
            SpiExtendedControl::ADDRESS_TRANS_MODE::Standard
                + SpiExtendedControl::ADDRESS_LENGTH.val(0)
                + SpiExtendedControl::INSTRUCTION_LENGTH.val(0)
                + SpiExtendedControl::WAIT_CYCLES.val(0),
        );
        registers.endian.set(0);
    }

    fn transmit(&self, data: &[u8]) {
        if data.is_empty() {
            return;
        }
        self.transmit_slices(&[data]);
    }

    fn transmit_data_block(&self, token: u8, block: &[u8]) {
        let prefix = [0xff, token];
        let crc = [0xff, 0xff];
        self.transmit_slices(&[&prefix, block, &crc]);
    }

    fn transmit_slices(&self, slices: &[&[u8]]) {
        self.configure(false);
        let registers = self.registers();
        registers.slave_enable.set(1 << SPI_ENGINE_CHIP_SELECT);
        registers.enable.set(1);

        let mut fifo_space = 0;
        for data in slices {
            for byte in *data {
                while fifo_space == 0 {
                    fifo_space = 32 - registers.tx_fifo_level.get();
                }
                registers.data[0].set(u32::from(*byte));
                fifo_space -= 1;
            }
        }
        while registers.status.get() & 0x05 != 0x04 {}

        registers.slave_enable.set(0);
        registers.enable.set(0);
    }

    fn receive(&self, data: &mut [u8]) {
        if data.is_empty() {
            return;
        }
        self.configure(true);
        let registers = self.registers();
        registers.control1.set((data.len() - 1).try_into().unwrap());
        registers.enable.set(1);
        registers.data[0].set(u32::MAX);
        registers.slave_enable.set(1 << SPI_ENGINE_CHIP_SELECT);

        let mut fifo_level = 0;
        for byte in data {
            while fifo_level == 0 {
                fifo_level = registers.rx_fifo_level.get();
            }
            *byte = registers.data[0].get() as u8;
            fifo_level -= 1;
        }

        registers.slave_enable.set(0);
        registers.enable.set(0);
    }

    fn receive_data_block(&self, data: &mut [u8]) {
        debug_assert_eq!(data.len(), BLOCK_SIZE);
        self.configure(true);
        let registers = self.registers();
        registers
            .control1
            .set((data.len() + 2 - 1).try_into().unwrap());
        registers.enable.set(1);
        registers.data[0].set(u32::MAX);
        registers.slave_enable.set(1 << SPI_ENGINE_CHIP_SELECT);

        let mut fifo_level = 0;
        for index in 0..data.len() + 2 {
            while fifo_level == 0 {
                fifo_level = registers.rx_fifo_level.get();
            }
            let byte = registers.data[0].get() as u8;
            if index < data.len() {
                data[index] = byte;
            }
            fifo_level -= 1;
        }

        registers.slave_enable.set(0);
        registers.enable.set(0);
    }
}
