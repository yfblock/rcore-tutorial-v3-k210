use tock_registers::register_bitfields;
use tock_registers::register_structs;
use tock_registers::registers::{ReadOnly, ReadWrite};

pub const SPI0_BASE: usize = 0x5200_0000;
pub const GPIOHS_BASE: usize = 0x3800_1000;
pub const FPIOA_BASE: usize = 0x502b_0000;
pub const SYSCTL_BASE: usize = 0x5044_0000;

register_bitfields![
    u32,

    pub SpiControl [
        WORK_MODE OFFSET(6) NUMBITS(2) [
            Mode0 = 0
        ],
        TRANSFER_MODE OFFSET(8) NUMBITS(2) [
            Transmit = 1,
            Receive = 2
        ],
        DATA_LENGTH OFFSET(16) NUMBITS(5) [],
        FRAME_FORMAT OFFSET(21) NUMBITS(2) [
            Standard = 0
        ]
    ],

    pub SpiExtendedControl [
        ADDRESS_TRANS_MODE OFFSET(0) NUMBITS(2) [
            Standard = 0
        ],
        ADDRESS_LENGTH OFFSET(2) NUMBITS(4) [],
        INSTRUCTION_LENGTH OFFSET(8) NUMBITS(2) [],
        WAIT_CYCLES OFFSET(11) NUMBITS(5) []
    ],

    pub FpioaIo [
        PULL_UP OFFSET(16) NUMBITS(1) [],
        PULL_DOWN OFFSET(17) NUMBITS(1) []
    ],

    pub CentralClockEnable [
        APB0 OFFSET(3) NUMBITS(1) [],
        APB2 OFFSET(5) NUMBITS(1) []
    ],

    pub PeripheralClockEnable [
        SPI0 OFFSET(6) NUMBITS(1) [],
        FPIOA OFFSET(20) NUMBITS(1) []
    ],

    pub ClockThreshold1 [
        SPI0 OFFSET(0) NUMBITS(8) []
    ]
];

register_structs! {
    pub SpiRegisters {
        (0x000 => pub control0: ReadWrite<u32, SpiControl::Register>),
        (0x004 => pub control1: ReadWrite<u32>),
        (0x008 => pub enable: ReadWrite<u32>),
        (0x00c => _reserved0),
        (0x010 => pub slave_enable: ReadWrite<u32>),
        (0x014 => pub baud_rate: ReadWrite<u32>),
        (0x018 => _reserved1),
        (0x020 => pub tx_fifo_level: ReadOnly<u32>),
        (0x024 => pub rx_fifo_level: ReadOnly<u32>),
        (0x028 => pub status: ReadOnly<u32>),
        (0x02c => pub interrupt_mask: ReadWrite<u32>),
        (0x030 => _reserved2),
        (0x04c => pub dma_control: ReadWrite<u32>),
        (0x050 => pub dma_tx_level: ReadWrite<u32>),
        (0x054 => pub dma_rx_level: ReadWrite<u32>),
        (0x058 => _reserved3),
        (0x060 => pub data: [ReadWrite<u32>; 36]),
        (0x0f0 => _reserved4),
        (0x0f4 => pub extended_control: ReadWrite<u32, SpiExtendedControl::Register>),
        (0x0f8 => _reserved5),
        (0x118 => pub endian: ReadWrite<u32>),
        (0x11c => @END),
    },

    pub GpioHsRegisters {
        (0x000 => _reserved0),
        (0x004 => pub input_enable: ReadWrite<u32>),
        (0x008 => pub output_enable: ReadWrite<u32>),
        (0x00c => pub output_value: ReadWrite<u32>),
        (0x010 => _reserved1),
        (0x044 => @END),
    },

    pub FpioaRegisters {
        (0x000 => pub io: [ReadWrite<u32, FpioaIo::Register>; 48]),
        (0x0c0 => _reserved0),
        (0x100 => @END),
    },

    pub SysctlRegisters {
        (0x000 => _reserved0),
        (0x028 => pub central_clock_enable: ReadWrite<u32, CentralClockEnable::Register>),
        (0x02c => pub peripheral_clock_enable: ReadWrite<u32, PeripheralClockEnable::Register>),
        (0x030 => _reserved1),
        (0x03c => pub clock_threshold1: ReadWrite<u32, ClockThreshold1::Register>),
        (0x040 => @END),
    }
}
