//! Percobaan ulang untuk pembacaan yang aman diulang. Tidak dipakai untuk unggahan, login, VHP, atau permintaan berbayar.

use anyhow::Result;
use std::{
    thread,
    time::{Duration, Instant},
};

const PAUSE: Duration = Duration::from_secs(1);
/// Percobaan pertama yang sudah selama ini tidak diulang, supaya satu sumber yang lambat tidak menahan semuanya.
const PATIENCE: Duration = Duration::from_secs(10);

/// Satu percobaan ulang bila jaringannya putus atau servernya menjawab 5xx. Penolakan akses dan batas kuota tidak diulang.
pub fn read<T>(code: impl Fn(&T) -> u16, attempt: impl Fn() -> Result<T>) -> Result<T> {
    paced(PAUSE, code, attempt)
}

fn paced<T>(pause: Duration, code: impl Fn(&T) -> u16, attempt: impl Fn() -> Result<T>) -> Result<T> {
    let started = Instant::now();
    let first = attempt();
    if first.as_ref().is_ok_and(|found| code(found) < 500) || started.elapsed() > PATIENCE {
        return first;
    }
    thread::sleep(pause);
    attempt()
}

#[cfg(test)]
mod tests {
    use super::*;
    use anyhow::bail;
    use std::cell::Cell;

    #[test]
    fn only_a_passing_fault_is_read_again_and_only_once() {
        let run = |answers: &[Option<u16>]| {
            let at = Cell::new(0);
            let found = paced(Duration::ZERO, |code| *code, || {
                at.set(at.get() + 1);
                match answers[at.get() - 1] {
                    Some(code) => Ok(code),
                    None => bail!("putus"),
                }
            });
            (found.ok(), at.get())
        };
        assert_eq!(run(&[Some(200)]), (Some(200), 1));
        assert_eq!(run(&[Some(503), Some(200)]), (Some(200), 2));
        assert_eq!(run(&[None, Some(200)]), (Some(200), 2));
        assert_eq!(run(&[None, None]), (None, 2));
        for refused in [401, 403, 404, 429] {
            assert_eq!(run(&[Some(refused)]), (Some(refused), 1), "{refused} tidak diulang");
        }
    }
}
