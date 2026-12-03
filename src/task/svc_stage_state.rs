//! Correlated diagnostic samples, separate from the acceptance statistics.
#![allow(dead_code)]

pub const CAPACITY: usize = 8;
pub const POINTS: usize = 14;
#[derive(Clone, Copy)]
#[repr(usize)]
pub enum Point {
    P1, BeginBefore, BeginAfter, P2, P3, P4, P5, P6a, P6b,
    EndBefore, EndAfter, PublishAfter, HandlerPublished, P7,
}

#[derive(Clone, Copy)]
#[repr(C)]
pub struct Record {
    pub sequence: u32,
    pub operation: u32,
    pub arena: u32,
    pub payload: u32,
    pub wait_kind: u32,
    pub wait_ticks: u32,
    pub status: u32,
    pub outcome: u32,
    pub valid: u32,
    pub basepri_in: u32,
    pub primask_in: u32,
    pub basepri_out: u32,
    pub primask_out: u32,
    pub expired: u32,
    pub queue_steps: u32,
    pub uart_steps: u32,
    pub stamps: [u32; POINTS],
}
impl Record {
    pub const fn new() -> Self {
        Self { sequence: 0, operation: 0, arena: 0, payload: u32::MAX,
            wait_kind: u32::MAX, wait_ticks: 0, status: u32::MAX,
            outcome: u32::MAX, valid: 0, basepri_in: 0, primask_in: 0,
            basepri_out: 0, primask_out: 0, expired: 0, queue_steps: 0,
            uart_steps: 0, stamps: [0; POINTS] }
    }
    pub fn stamp(&mut self, point: Point, cycles: u32) {
        if self.valid & (1 << point as usize) != 0 { self.valid |= 1 << 31; }
        self.stamps[point as usize] = cycles;
        self.valid |= 1 << point as usize;
    }
    pub fn delta(&self, from: Point, to: Point) -> Option<u32> {
        let bits = (1 << from as usize) | (1 << to as usize);
        if self.valid & bits != bits || self.valid & (1 << 31) != 0 { return None; }
        let cycles = self.stamps[to as usize].wrapping_sub(self.stamps[from as usize]);
        (cycles < 0x8000_0000).then_some(cycles)
    }
}
