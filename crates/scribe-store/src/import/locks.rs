use std::io;
use std::path::Path;

#[cfg(windows)]
pub(super) fn is_locked(path: &Path) -> io::Result<bool> {
    use std::fs::{File, TryLockError};
    match File::open(path)?.try_lock_shared() {
        Ok(()) => Ok(false),
        Err(TryLockError::WouldBlock) => Ok(true),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

#[cfg(target_os = "linux")]
pub(super) fn is_locked(path: &Path) -> io::Result<bool> {
    use std::fs::{self, File};
    use std::os::fd::AsRawFd;
    use std::os::unix::fs::MetadataExt;
    let file = File::open(path)?;
    let about = fs::read_to_string(format!("/proc/self/fdinfo/{}", file.as_raw_fd()));
    let about = about.unwrap_or_default();
    let inode = kernel::field(&about, "ino").map_or(file.metadata()?.ino(), |inode| inode);
    let mounts = fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
    let device = kernel::field(&about, "mnt_id").and_then(|id| kernel::device_of(&mounts, id));
    let locks = fs::read_to_string("/proc/locks").unwrap_or_default();
    Ok(kernel::holds_write_lock(&locks, device, inode))
}

#[cfg(not(any(windows, target_os = "linux")))]
pub(super) fn is_locked(_: &Path) -> io::Result<bool> {
    Ok(false)
}

#[cfg(any(target_os = "linux", test))]
mod kernel {
    type Device = (u32, u32);

    pub(super) fn field(about: &str, name: &str) -> Option<u64> {
        let mut lines = about.lines().filter_map(|line| line.split_once(':'));
        let (_, value) = lines.find(|(field, _)| *field == name)?;
        value.trim().parse().ok()
    }

    pub(super) fn device_of(mounts: &str, id: u64) -> Option<Device> {
        let mut mounts = mounts.lines().map(|line| line.split(' '));
        let id = id.to_string();
        let device =
            mounts.find_map(|mut fields| (fields.next()? == id).then(|| fields.nth(1)))??;
        let (major, minor) = device.split_once(':')?;
        Some((major.parse().ok()?, minor.parse().ok()?))
    }

    fn place(text: &str) -> Option<(Device, u64)> {
        let mut parts = text.split(':');
        let mut hexadecimal = || u32::from_str_radix(parts.next()?, 16).ok();
        let device = (hexadecimal()?, hexadecimal()?);
        Some((device, parts.next()?.parse().ok()?))
    }

    pub(super) fn holds_write_lock(locks: &str, device: Option<Device>, inode: u64) -> bool {
        locks.lines().any(|line| {
            let mut fields = line.split_whitespace().skip(1);
            let is_whole = fields.next() == Some("POSIX");
            let is_write = fields.nth(1) == Some("WRITE");
            let place = fields.nth(1).and_then(place);
            let is_here = place.is_some_and(|(on, number)| {
                number == inode && device.is_none_or(|device| device == on)
            });
            is_whole && is_write && is_here
        })
    }

    #[cfg(test)]
    mod tests {
        use super::{device_of, field, holds_write_lock};

        const LOCKS: &str = "\
1: POSIX  ADVISORY  WRITE 812 08:20:4711 1073741824 1073742335
1: -> POSIX  ADVISORY  WRITE 813 08:20:99 1073741824 1073742335
2: POSIX  ADVISORY  READ  812 00:2f:4712 1073741826 1073742335
3: FLOCK  ADVISORY  WRITE 900 08:20:4713 0 EOF
4: POSIX  ADVISORY  WRITE 812 00:2f:4714 0 EOF
";
        const MOUNTS: &str = "\
27 1 8:32 / / rw,relatime shared:1 - ext4 /dev/sdc rw
41 27 0:47 /home /home rw,relatime shared:2 - btrfs /dev/sdd rw
";

        #[test]
        fn a_lock_counts_only_on_the_same_disk() {
            let root = device_of(MOUNTS, 27);
            let home = device_of(MOUNTS, 41);
            assert_eq!((root, home), (Some((8, 32)), Some((0, 47))));
            assert_eq!(device_of(MOUNTS, 7), None);
            assert!(holds_write_lock(LOCKS, root, 4711));
            assert!(!holds_write_lock(LOCKS, home, 4711));
            assert!(holds_write_lock(LOCKS, home, 4714));
            assert!(holds_write_lock(LOCKS, None, 4711));
        }

        #[test]
        fn readers_waiting_programs_and_other_kinds_of_locks_do_not_count() {
            for inode in [99, 813, 4712, 4713, 471] {
                assert!(!holds_write_lock(LOCKS, None, inode), "{inode}");
            }
        }

        #[test]
        fn the_numbers_of_an_open_file_are_found() {
            let about = "pos:\t0\nflags:\t02100000\nmnt_id:\t41\nino:\t4714\n";
            assert_eq!(field(about, "mnt_id"), Some(41));
            assert_eq!(field(about, "ino"), Some(4714));
            assert_eq!(field(about, "size"), None);
        }
    }
}
