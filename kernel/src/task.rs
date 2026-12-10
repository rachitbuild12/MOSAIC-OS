//! Cooperative task foundation.
//!
//! NOTE: This is strictly a cooperative `Poll`-based task runner.
//! It does NOT implement preemptive multitasking, register context switching,
//! or per-task kernel stacks.

use alloc::collections::VecDeque;
use alloc::boxed::Box;
use core::task::Poll;

pub trait CooperativeTask {
    #[allow(dead_code)]
    fn name(&self) -> &'static str;
    fn poll(&mut self) -> Poll<()>;
}

pub struct CooperativeExecutor {
    queue: VecDeque<Box<dyn CooperativeTask>>,
}

impl CooperativeExecutor {
    pub fn new() -> Self {
        Self {
            queue: VecDeque::new(),
        }
    }

    pub fn spawn(&mut self, task: Box<dyn CooperativeTask>) {
        self.queue.push_back(task);
    }

    /// Runs queued tasks cooperatively until all return `Poll::Ready(())`
    /// or `max_steps` iterations are reached.
    pub fn run_until_idle(&mut self, max_steps: usize) -> usize {
        let mut completed = 0;
        let mut steps = 0;
        while let Some(mut task) = self.queue.pop_front() {
            if steps >= max_steps {
                self.queue.push_front(task);
                break;
            }
            steps += 1;
            match task.poll() {
                Poll::Ready(()) => completed += 1,
                Poll::Pending => self.queue.push_back(task),
            }
        }
        completed
    }
}
