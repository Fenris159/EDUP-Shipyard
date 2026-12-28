use std::{
    io, thread,
    time::{Duration, Instant},
};

const PATIENCE: Duration = Duration::from_secs(1);

/// Does `step` again for as long as Windows refuses it because another program has the file open, but no longer than a second.
/// The game reads the settings, and virus scanners read every new file, for some milliseconds each.
pub fn patiently<T>(mut step: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let start = Instant::now();
    loop {
        match step() {
            Err(e) if in_use(&e) && start.elapsed() < PATIENCE => {
                thread::sleep(Duration::from_millis(10));
            }
            result => return result,
        }
    }
}

/// Windows says "access denied" to who would replace an open file, and "sharing" or "lock violation" to who would open it.
fn in_use(error: &io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn other_errors_are_told_at_once_and_an_open_file_within_two_seconds() {
        let mut tries = 0;
        let start = Instant::now();
        let missing = patiently(|| {
            tries += 1;
            Err::<(), _>(io::ErrorKind::NotFound.into())
        });
        assert_eq!(
            (missing.unwrap_err().kind(), tries),
            (io::ErrorKind::NotFound, 1)
        );
        assert!(patiently(|| Err::<(), _>(io::Error::from_raw_os_error(5))).is_err());
        assert!(start.elapsed() < Duration::from_secs(2));
    }
}
