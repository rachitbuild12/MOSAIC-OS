use core::fmt;
use hadris_io::{Error, ErrorKind, ErrorType};
use hadris_storage::sync::BlockDevice as HadrisBlockDevice;
use hadris_storage::{BlockIndex, BlockSize};
use mosaic_abi::{BlockDevice, OsError};

#[derive(Clone, Copy, Debug)]
pub struct BlockDeviceError(pub OsError);

impl fmt::Display for BlockDeviceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BlockDeviceError({:?})", self.0)
    }
}

impl core::error::Error for BlockDeviceError {}

/// Adapts any `mosaic_abi::BlockDevice` to `hadris_storage::sync::BlockDevice`.
pub struct HadrisBlockAdapter<D: BlockDevice> {
    device: D,
}

impl<D: BlockDevice> HadrisBlockAdapter<D> {
    pub fn new(device: D) -> Self {
        Self { device }
    }
}

impl<D: BlockDevice> ErrorType for HadrisBlockAdapter<D> {
    type Error = BlockDeviceError;
}

fn to_hadris_err(err: OsError) -> Error<BlockDeviceError> {
    Error::device(BlockDeviceError(err), "block device error")
}

impl<D: BlockDevice> HadrisBlockDevice for HadrisBlockAdapter<D> {
    fn block_size(&self) -> BlockSize {
        BlockSize::new(self.device.block_size() as u32).expect("power-of-two block size")
    }

    fn block_count(&self) -> u64 {
        self.device.block_count()
    }

    fn writable(&self) -> bool {
        true
    }

    fn read_blocks(
        &mut self,
        first: BlockIndex,
        buf: &mut [u8],
    ) -> Result<(), Error<Self::Error>> {
        let bsize = self.device.block_size();
        if bsize == 0 || buf.len() % bsize != 0 {
            return Err(Error::new(ErrorKind::InvalidInput, "unaligned block buffer"));
        }
        let sectors = buf.len() / bsize;
        let base_lba = first.get();
        for i in 0..sectors {
            let lba = base_lba + (i as u64);
            let slice = &mut buf[i * bsize..(i + 1) * bsize];
            self.device.read_block(lba, slice).map_err(to_hadris_err)?;
        }
        Ok(())
    }

    fn write_blocks(&mut self, first: BlockIndex, buf: &[u8]) -> Result<(), Error<Self::Error>> {
        let bsize = self.device.block_size();
        if bsize == 0 || buf.len() % bsize != 0 {
            return Err(Error::new(ErrorKind::InvalidInput, "unaligned block buffer"));
        }
        let sectors = buf.len() / bsize;
        let base_lba = first.get();
        for i in 0..sectors {
            let lba = base_lba + (i as u64);
            let slice = &buf[i * bsize..(i + 1) * bsize];
            self.device.write_block(lba, slice).map_err(to_hadris_err)?;
        }
        Ok(())
    }

    fn flush(&mut self) -> Result<(), Error<Self::Error>> {
        Ok(())
    }
}
