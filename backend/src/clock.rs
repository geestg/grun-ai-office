//! Jam aplikasi yang tidak pernah mundur untuk koreksi kecil. Jam WSL di Asus dikoreksi mundur sekitar 0,6 detik setiap
//! setengah menit, sehingga laporan yang terbit tepat sesudahnya sempat tercatat lebih tua daripada laporan sebelumnya.

use chrono::{DateTime, Utc};
use std::sync::atomic::{AtomicI64, Ordering};

/// Koreksi yang lebih besar dari ini adalah perbaikan jam yang sebenarnya, jadi diikuti.
const STEP: i64 = 5_000_000;

static LAST: AtomicI64 = AtomicI64::new(i64::MIN);

/// Waktu berikutnya dalam mikrodetik: selalu sesudah waktu terakhir, kecuali jamnya memang dikoreksi jauh ke belakang.
fn next(last: i64, real: i64) -> i64 {
    if last >= real && last - real < STEP { last + 1 } else { real }
}

pub(crate) fn now() -> DateTime<Utc> {
    let mut last = LAST.load(Ordering::Relaxed);
    loop {
        let found = next(last, Utc::now().timestamp_micros());
        match LAST.compare_exchange_weak(last, found, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return DateTime::from_timestamp_micros(found).expect("waktu mesin selalu sah"),
            Err(seen) => last = seen,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_small_step_back_never_reorders_and_a_real_correction_is_followed() {
        let start = 1_798_815_444_000_000;
        // Jam mundur 0,6 detik: waktu berikutnya tetap sesudah yang terakhir, sampai jam aslinya menyusul.
        let first = next(start, start - 600_000);
        assert_eq!([first, next(first, start - 500_000), next(first, start + 9)], [start + 1, start + 2, start + 9]);
        assert_eq!(next(start, start), start + 1, "dua waktu yang sama tetap punya urutan");
        assert_eq!(next(start, start - 3_600_000_000), start - 3_600_000_000);
        assert_eq!(next(i64::MIN, start), start);
    }

    #[test]
    fn times_read_by_several_threads_are_all_different() {
        let read = || (0..500).map(|_| now()).collect::<Vec<_>>();
        let mut found: Vec<_> = std::thread::scope(|scope| (0..4).map(|_| scope.spawn(read)).collect::<Vec<_>>().into_iter().flat_map(|one| one.join().unwrap()).collect());
        found.sort();
        found.dedup();
        assert_eq!(found.len(), 2000);
    }
}
