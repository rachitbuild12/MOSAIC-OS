//! Bounded Notification Service for MOSAIC OS.

use std::collections::VecDeque;

use crate::core::kernel::uptime_ms;

pub const MAX_NOTIFICATIONS: usize = 32;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationLevel {
    Info,
    Warning,
    Success,
}

#[derive(Debug, Clone)]
pub struct Notification {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub source_service: String,
    pub level: NotificationLevel,
    pub timestamp_ms: u64,
    pub dismissed: bool,
}

#[derive(Debug, Clone)]
pub struct NotificationCenter {
    next_id: u64,
    items: VecDeque<Notification>,
}

impl NotificationCenter {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            items: VecDeque::new(),
        }
    }

    pub fn push(
        &mut self,
        source_service: &str,
        title: &str,
        body: &str,
        level: NotificationLevel,
    ) -> u64 {
        if self.items.len() >= MAX_NOTIFICATIONS {
            self.items.pop_front();
        }
        let id = self.next_id;
        self.next_id += 1;
        self.items.push_back(Notification {
            id,
            title: title.to_string(),
            body: body.to_string(),
            source_service: source_service.to_string(),
            level,
            timestamp_ms: uptime_ms(),
            dismissed: false,
        });
        id
    }

    pub fn active(&self) -> Vec<&Notification> {
        self.items.iter().filter(|n| !n.dismissed).rev().collect()
    }

    pub fn total_stored(&self) -> usize {
        self.items.len()
    }

    pub fn active_count(&self) -> usize {
        self.items.iter().filter(|n| !n.dismissed).count()
    }

    pub fn dismiss(&mut self, id: u64) -> bool {
        if let Some(item) = self.items.iter_mut().find(|n| n.id == id && !n.dismissed) {
            item.dismissed = true;
            true
        } else {
            false
        }
    }

    pub fn dismiss_all(&mut self) {
        for item in &mut self.items {
            item.dismissed = true;
        }
    }
}
