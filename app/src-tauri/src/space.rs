//! DATA-04: the free space on the disk that holds the app's files. The
//! rule (how much a write needs) is `cantor_library::room`.

use std::path::Path;

/// Bytes free for the app at `dir`, or `None` when the system does not say.
pub fn free(dir: &Path) -> Option<u64> {
    #[cfg(target_os = "ios")]
    if let Some(b) = ios_important(dir) {
        return Some(b);
    }
    fs4::available_space(dir).ok()
}

/// iOS counts space it can free on demand (caches, offloaded apps) for
/// "important" writes the user asked for; plain statvfs leaves it out and
/// would refuse sets that fit.
#[cfg(target_os = "ios")]
fn ios_important(dir: &Path) -> Option<u64> {
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{
        NSNumber, NSString, NSURLVolumeAvailableCapacityForImportantUsageKey, NSURL,
    };
    let url = NSURL::fileURLWithPath(&NSString::from_str(dir.to_str()?));
    let mut v: Option<Retained<AnyObject>> = None;
    // SAFETY: the key's value is an NSNumber; it is checked before use.
    unsafe {
        url.getResourceValue_forKey_error(&mut v, NSURLVolumeAvailableCapacityForImportantUsageKey)
            .ok()?;
    }
    let n = v?.downcast::<NSNumber>().ok()?;
    let b = n.longLongValue();
    (b > 0).then_some(b as u64)
}

#[cfg(test)]
mod tests {
    #[test]
    fn data_04_free_space_is_read_on_this_machine() {
        let dir = std::env::temp_dir();
        let b = super::free(&dir).expect("free space of the temp dir");
        assert!(b > 0);
        // A folder that does not exist yet has no answer, and never panics.
        assert_eq!(super::free(&dir.join("no/such/dir/data_04")), None);
    }
}
