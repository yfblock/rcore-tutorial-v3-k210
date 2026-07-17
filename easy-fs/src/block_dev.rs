use crate::BLOCK_SZ;
use core::any::Any;

pub trait BlockDevice: Send + Sync + Any {
    fn read_block(&self, block_id: usize, buf: &mut [u8]);
    fn write_block(&self, block_id: usize, buf: &[u8]);

    fn read_blocks(&self, start_block_id: usize, buf: &mut [u8]) {
        assert!(!buf.is_empty() && buf.len().is_multiple_of(BLOCK_SZ));
        for (index, block) in buf.chunks_mut(BLOCK_SZ).enumerate() {
            self.read_block(start_block_id + index, block);
        }
    }

    fn write_blocks(&self, start_block_id: usize, buf: &[u8]) {
        assert!(!buf.is_empty() && buf.len().is_multiple_of(BLOCK_SZ));
        for (index, block) in buf.chunks(BLOCK_SZ).enumerate() {
            self.write_block(start_block_id + index, block);
        }
    }
}
