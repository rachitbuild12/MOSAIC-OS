use alloc::collections::VecDeque;
use mosaic_abi::{IpcMessage, OsError};

pub const IPC_QUEUE_CAPACITY: usize = 16;
pub const MAX_IPC_PAYLOAD: usize = 256;

/// Strictly bounded per-service IPC ring buffer.
pub struct BoundedIpcQueue {
    queue: VecDeque<IpcMessage>,
    pub enqueued: u64,
    pub dequeued: u64,
    pub dropped: u64,
}

impl BoundedIpcQueue {
    pub fn new() -> Self {
        Self {
            queue: VecDeque::with_capacity(IPC_QUEUE_CAPACITY),
            enqueued: 0,
            dequeued: 0,
            dropped: 0,
        }
    }

    pub fn push(&mut self, msg: IpcMessage) -> Result<(), OsError> {
        if msg.sender.is_empty() || msg.target.is_empty() || msg.payload_len > MAX_IPC_PAYLOAD {
            return Err(OsError::InvalidArgument);
        }
        if self.queue.len() >= IPC_QUEUE_CAPACITY {
            self.dropped = self.dropped.saturating_add(1);
            return Err(OsError::QueueFull);
        }
        self.queue.push_back(msg);
        self.enqueued = self.enqueued.saturating_add(1);
        Ok(())
    }

    pub fn pop(&mut self) -> Option<IpcMessage> {
        let msg = self.queue.pop_front()?;
        self.dequeued = self.dequeued.saturating_add(1);
        Some(msg)
    }

    pub fn len(&self) -> usize {
        self.queue.len()
    }
}

pub fn make_message(sender: &'static str, target: &'static str, opcode: u32, data: &[u8]) -> Result<IpcMessage, OsError> {
    if sender.is_empty() || target.is_empty() || data.len() > MAX_IPC_PAYLOAD {
        return Err(OsError::InvalidArgument);
    }
    let mut payload = [0u8; MAX_IPC_PAYLOAD];
    payload[..data.len()].copy_from_slice(data);
    Ok(IpcMessage {
        sender,
        target,
        opcode,
        payload_len: data.len(),
        payload,
    })
}
