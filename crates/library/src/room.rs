//! DATA-04: is there room on the device for what is about to be written?
//!
//! The app reads the free space (platform code in `app/src-tauri`); this
//! module decides, so the rule is the same on every device and testable.
//! A refusal is the text `no-room:<needed MB>:<free MB>`, which the UI puts
//! in the user's language (`lib/roomError.ts`).

/// Space always left free for the system and the app's own files.
pub const RESERVE: u64 = 100 * MB;

const MB: u64 = 1024 * 1024;

/// What fetching a set of `size` bytes takes: the received copy (the
/// peer-to-peer store) and the library's copy of its files, plus the reserve.
pub fn for_set(size: u64) -> u64 {
    size.saturating_mul(2).saturating_add(RESERVE)
}

/// What importing `size` bytes that are already on the device takes.
pub fn for_import(size: u64) -> u64 {
    size.saturating_add(RESERVE)
}

/// Ok when `free` covers `needed`. An unknown free space (`None`) never
/// blocks: the write itself then reports a full disk.
pub fn check(needed: u64, free: Option<u64>) -> Result<(), String> {
    match free {
        Some(f) if f < needed => Err(format!("no-room:{}:{}", mb(needed), f / MB)),
        _ => Ok(()),
    }
}

/// Megabytes, rounded up so a need is never shown smaller than it is.
fn mb(b: u64) -> u64 {
    b.div_ceil(MB)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_04_a_set_needs_twice_its_size_and_the_reserve() {
        assert_eq!(for_set(10 * MB), 20 * MB + RESERVE);
        assert_eq!(for_import(10 * MB), 10 * MB + RESERVE);
        assert_eq!(for_set(u64::MAX), u64::MAX);
    }

    #[test]
    fn data_04_too_little_space_is_refused_with_needed_and_free_in_mb() {
        let need = for_set(30 * MB);
        assert_eq!(check(need, Some(need)), Ok(()));
        assert_eq!(check(need, Some(10 * MB)), Err("no-room:160:10".into()));
        // A need of a part of a megabyte is shown as a whole one.
        assert_eq!(check(1, Some(0)), Err("no-room:1:0".into()));
    }

    #[test]
    fn data_04_unknown_free_space_does_not_block() {
        assert_eq!(check(u64::MAX, None), Ok(()));
    }
}
