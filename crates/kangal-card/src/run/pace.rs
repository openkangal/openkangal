// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sends steps to the card in submissions of a few milliseconds. The card
//! takes the submissions of all programs and of the window in turn, but does
//! not break one off: a long one is a picture that comes late.
//! Design: `docs/design/card.md`, "Short pieces of work".

use super::plan::Step;
use crate::card::Card;
use kangal_linsolve::place::Declined;
use std::collections::VecDeque;
use std::time::Instant;

/// How long a submission should take, seconds.
const LONG: f64 = 0.004;
/// Submissions the card has at a time: one it works on and one that follows
/// without a gap.
const WAITING: usize = 2;
/// Bytes a card goes through in a second, before that is known: few.
const SLOWEST: f64 = 8e9;

pub struct Pace {
    /// Bytes in a second.
    speed: f64,
    sent: VecDeque<(wgpu::SubmissionIndex, usize)>,
    /// When the last submission was seen to end.
    ended: Option<Instant>,
    commands: Option<wgpu::CommandEncoder>,
    bytes: usize,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace {
            speed: SLOWEST,
            sent: VecDeque::new(),
            ended: None,
            commands: None,
            bytes: 0,
        }
    }
}

impl Pace {
    /// Sends `steps`; the last ones may wait for more.
    pub fn run(
        &mut self,
        card: &Card,
        steps: &[Step],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), Declined> {
        let mut steps = steps.iter().peekable();
        while steps.peek().is_some() {
            let most = (LONG * self.speed) as usize;
            if self.bytes >= most {
                self.send(card)?;
                if stopped() {
                    self.wait(card, 0)?;
                    return Err(Declined::Stopped);
                }
            }
            let make = || card.device.create_command_encoder(&Default::default());
            let commands = self.commands.get_or_insert_with(make);
            let mut pass = commands.begin_compute_pass(&Default::default());
            while let Some(step) = steps.next_if(|_| self.bytes < most) {
                pass.set_pipeline(&step.pipeline);
                pass.set_bind_group(0, &step.bindings, &[]);
                pass.dispatch_workgroups(step.groups, 1, 1);
                self.bytes += step.bytes;
            }
        }
        Ok(())
    }

    fn send(&mut self, card: &Card) -> Result<(), Declined> {
        if let Some(commands) = self.commands.take() {
            if self.sent.is_empty() {
                self.ended = Some(Instant::now());
            }
            let index = card.queue.submit([commands.finish()]);
            self.sent
                .push_back((index, std::mem::take(&mut self.bytes)));
        }
        self.wait(card, WAITING - 1)
    }

    /// Until no more than `left` submissions are on the way.
    fn wait(&mut self, card: &Card, left: usize) -> Result<(), Declined> {
        while self.sent.len() > left {
            let Some((index, bytes)) = self.sent.pop_front() else {
                break;
            };
            card.settle(Some(index))?;
            let now = Instant::now();
            if let Some(before) = self.ended.replace(now) {
                let took = (now - before).as_secs_f64();
                // Slower at once, quicker by and by.
                let speed = bytes as f64 / took.max(1e-5);
                self.speed = speed.clamp(0.25 * self.speed, 1.25 * self.speed);
            }
        }
        Ok(())
    }

    /// Sends what waits and reads the first numbers of `buffer`.
    pub fn read(
        &mut self,
        card: &Card,
        buffer: &wgpu::Buffer,
        count: usize,
    ) -> Result<Vec<f32>, Declined> {
        self.send(card)?;
        self.wait(card, 0)?;
        card.read(buffer, count)
    }
}
