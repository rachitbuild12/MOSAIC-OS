use mosaic_abi::{BlockDevice, OsError};
use spin::Mutex;
use x86_64::instructions::port::Port;

pub const SECTOR_SIZE: usize = 512;
const MAX_LBA28: u64 = 0x0FFF_FFFF;
const POLL_LIMIT: usize = 1_000_000;

const STATUS_ERR: u8 = 0x01;
const STATUS_DRQ: u8 = 0x08;
const STATUS_DF: u8 = 0x20;
const STATUS_BSY: u8 = 0x80;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AtaDrive {
    PrimaryMaster,
    PrimarySlave,
}

impl AtaDrive {
    const fn io_base(self) -> u16 {
        0x1F0
    }

    const fn ctrl_port(self) -> u16 {
        0x3F6
    }

    const fn select_identify(self) -> u8 {
        match self {
            AtaDrive::PrimaryMaster => 0xA0,
            AtaDrive::PrimarySlave => 0xB0,
        }
    }

    const fn select_lba(self) -> u8 {
        match self {
            AtaDrive::PrimaryMaster => 0xE0,
            AtaDrive::PrimarySlave => 0xF0,
        }
    }
}

/// 28-bit LBA IDE/ATA PIO block device driver.
pub struct AtaPioDevice {
    drive: AtaDrive,
    sector_count: u64,
    lock: Mutex<()>,
}

impl AtaPioDevice {
    /// Probes and identifies an ATA PIO drive, validating sector count and device type.
    pub fn probe(drive: AtaDrive) -> Result<Self, OsError> {
        let base = drive.io_base();
        let ctrl = drive.ctrl_port();

        // SAFETY: Standard PC/AT primary IDE I/O ports (0x1F0..0x1F7, 0x3F6).
        unsafe {
            let mut status_port = Port::<u8>::new(base + 7);
            if status_port.read() == 0xFF {
                return Err(OsError::NotFound);
            }

            Port::<u8>::new(base + 6).write(drive.select_identify());
            io_delay(ctrl);

            Port::<u8>::new(base + 2).write(0);
            Port::<u8>::new(base + 3).write(0);
            Port::<u8>::new(base + 4).write(0);
            Port::<u8>::new(base + 5).write(0);
            status_port.write(0xEC); // IDENTIFY DEVICE
            io_delay(ctrl);

            let mut status = status_port.read();
            if status == 0 {
                return Err(OsError::NotFound);
            }

            for _ in 0..POLL_LIMIT {
                status = status_port.read();
                if (status & STATUS_BSY) == 0 {
                    break;
                }
            }
            if (status & STATUS_BSY) != 0 {
                return Err(OsError::HardwareFault);
            }

            // Reject ATAPI / non-ATA devices (e.g. CD-ROM)
            let lba_mid = Port::<u8>::new(base + 4).read();
            let lba_hi = Port::<u8>::new(base + 5).read();
            if lba_mid != 0 || lba_hi != 0 {
                return Err(OsError::Unsupported);
            }

            for _ in 0..POLL_LIMIT {
                status = status_port.read();
                if (status & STATUS_ERR) != 0 {
                    return Err(OsError::HardwareFault);
                }
                if (status & STATUS_DRQ) != 0 {
                    break;
                }
            }
            if (status & STATUS_DRQ) == 0 {
                return Err(OsError::HardwareFault);
            }

            let mut data_port = Port::<u16>::new(base);
            let mut identify = [0u16; 256];
            for word in &mut identify {
                *word = data_port.read();
            }

            let lba28_sectors = ((identify[61] as u64) << 16) | (identify[60] as u64);
            if lba28_sectors == 0 {
                return Err(OsError::NotFound);
            }

            Ok(Self {
                drive,
                sector_count: lba28_sectors.min(MAX_LBA28 + 1),
                lock: Mutex::new(()),
            })
        }
    }

    pub fn flush(&self) -> Result<(), OsError> {
        let _guard = self.lock.lock();
        let base = self.drive.io_base();
        let ctrl = self.drive.ctrl_port();

        // SAFETY: Standard ATA CACHE FLUSH (0xE7) on probed ATA drive.
        unsafe {
            Port::<u8>::new(base + 6).write(self.drive.select_lba());
            io_delay(ctrl);
            let mut status_port = Port::<u8>::new(base + 7);
            status_port.write(0xE7);
            wait_not_busy(&mut status_port)
        }
    }
}

impl BlockDevice for AtaPioDevice {
    fn block_size(&self) -> usize {
        SECTOR_SIZE
    }

    fn block_count(&self) -> u64 {
        self.sector_count
    }

    fn read_block(&self, lba: u64, buf: &mut [u8]) -> Result<(), OsError> {
        if buf.len() != SECTOR_SIZE || lba >= self.sector_count || lba > MAX_LBA28 {
            return Err(OsError::InvalidArgument);
        }

        let _guard = self.lock.lock();
        let base = self.drive.io_base();
        let ctrl = self.drive.ctrl_port();

        // SAFETY: Validated 512-byte buffer and LBA28 bounds on probed ATA drive.
        unsafe {
            let mut status_port = Port::<u8>::new(base + 7);
            wait_not_busy(&mut status_port)?;

            Port::<u8>::new(base + 6).write(self.drive.select_lba() | (((lba >> 24) & 0x0F) as u8));
            io_delay(ctrl);
            Port::<u8>::new(base + 2).write(1);
            Port::<u8>::new(base + 3).write((lba & 0xFF) as u8);
            Port::<u8>::new(base + 4).write(((lba >> 8) & 0xFF) as u8);
            Port::<u8>::new(base + 5).write(((lba >> 16) & 0xFF) as u8);
            status_port.write(0x20); // READ SECTORS

            wait_drq(&mut status_port)?;

            let mut data_port = Port::<u16>::new(base);
            for i in 0..256 {
                let w = data_port.read();
                buf[i * 2] = (w & 0xFF) as u8;
                buf[i * 2 + 1] = (w >> 8) as u8;
            }
            Ok(())
        }
    }

    fn write_block(&mut self, lba: u64, buf: &[u8]) -> Result<(), OsError> {
        if buf.len() != SECTOR_SIZE || lba >= self.sector_count || lba > MAX_LBA28 {
            return Err(OsError::InvalidArgument);
        }

        let _guard = self.lock.lock();
        let base = self.drive.io_base();
        let ctrl = self.drive.ctrl_port();

        // SAFETY: Validated 512-byte buffer and LBA28 bounds on probed ATA drive.
        unsafe {
            let mut status_port = Port::<u8>::new(base + 7);
            wait_not_busy(&mut status_port)?;

            Port::<u8>::new(base + 6).write(self.drive.select_lba() | (((lba >> 24) & 0x0F) as u8));
            io_delay(ctrl);
            Port::<u8>::new(base + 2).write(1);
            Port::<u8>::new(base + 3).write((lba & 0xFF) as u8);
            Port::<u8>::new(base + 4).write(((lba >> 8) & 0xFF) as u8);
            Port::<u8>::new(base + 5).write(((lba >> 16) & 0xFF) as u8);
            status_port.write(0x30); // WRITE SECTORS

            wait_drq(&mut status_port)?;

            let mut data_port = Port::<u16>::new(base);
            for i in 0..256 {
                let w = (buf[i * 2] as u16) | ((buf[i * 2 + 1] as u16) << 8);
                data_port.write(w);
            }

            // Flush write cache after sector write
            status_port.write(0xE7);
            wait_not_busy(&mut status_port)
        }
    }
}

#[inline]
unsafe fn io_delay(ctrl_port: u16) {
    let mut ctrl = Port::<u8>::new(ctrl_port);
    for _ in 0..4 {
        let _ = ctrl.read();
    }
}

unsafe fn wait_not_busy(status_port: &mut Port<u8>) -> Result<(), OsError> {
    for _ in 0..POLL_LIMIT {
        let s = status_port.read();
        if (s & STATUS_BSY) == 0 {
            if (s & (STATUS_ERR | STATUS_DF)) != 0 {
                return Err(OsError::HardwareFault);
            }
            return Ok(());
        }
    }
    Err(OsError::HardwareFault)
}

unsafe fn wait_drq(status_port: &mut Port<u8>) -> Result<(), OsError> {
    for _ in 0..POLL_LIMIT {
        let s = status_port.read();
        if (s & STATUS_BSY) == 0 {
            if (s & (STATUS_ERR | STATUS_DF)) != 0 {
                return Err(OsError::HardwareFault);
            }
            if (s & STATUS_DRQ) != 0 {
                return Ok(());
            }
        }
    }
    Err(OsError::HardwareFault)
}
