use serde_json::Value;

const DOS_VERBATIM: &str = r"\\?\";
const VERBATIM_SHARE: &str = r"\\?\unc\";
const CLOUD_DRIVE_LABELS: [&str; 1] = ["google drive"];
const LOCAL_FILE_SYSTEMS: [&str; 23] = [
    "apfs", "bcachefs", "btrfs", "ecryptfs", "exfat", "ext2", "ext3", "ext4", "f2fs", "fuseblk",
    "hfs", "hfsplus", "jfs", "msdos", "ntfs", "ntfs3", "overlay", "ramfs", "reiserfs", "tmpfs",
    "vfat", "xfs", "zfs",
];

pub const SYNC_MARKERS: [&str; 2] = [".stfolder", ".dropbox.cache"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Memory,
    Remote,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drive {
    pub root: String,
    pub kind: DriveKind,
    pub label: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mount {
    pub folder: String,
    pub file_system: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Volumes {
    Drives(Vec<Drive>),
    Mounts(Vec<Mount>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SystemFolders {
    pub volumes: Volumes,
    pub sync_roots: Vec<String>,
}

fn parts(path: &str, is_windows: bool) -> Vec<String> {
    let separators: &[char] = if is_windows { &['/', '\\'] } else { &['/'] };
    let parts = path.split(separators);
    parts
        .filter(|part| !part.is_empty() && *part != ".")
        .map(|part| match is_windows {
            true => part.to_lowercase(),
            false => part.to_owned(),
        })
        .collect()
}

fn without_verbatim(path: &str) -> String {
    let lower = path.to_lowercase();
    match (
        lower.strip_prefix(VERBATIM_SHARE),
        lower.strip_prefix(DOS_VERBATIM),
    ) {
        (Some(share), _) => format!(r"\\{share}"),
        (None, Some(plain)) => plain.to_owned(),
        (None, None) => lower,
    }
}

impl Drive {
    fn is_local(&self) -> bool {
        let is_kept_here = matches!(
            self.kind,
            DriveKind::Fixed | DriveKind::Removable | DriveKind::Memory
        );
        is_kept_here && !CLOUD_DRIVE_LABELS.contains(&self.label.to_lowercase().as_str())
    }
}

impl Mount {
    fn is_local(&self) -> bool {
        LOCAL_FILE_SYSTEMS.contains(&self.file_system.as_str())
    }
}

impl SystemFolders {
    pub fn is_shared(&self, resolved_folder: &str, marked_folders: &[String]) -> bool {
        let is_windows = matches!(self.volumes, Volumes::Drives(_));
        let folder = match is_windows {
            true => without_verbatim(resolved_folder),
            false => resolved_folder.to_owned(),
        };
        let place = parts(&folder, is_windows);
        let is_inside = |root: &str| {
            let root = match is_windows {
                true => without_verbatim(root),
                false => root.to_owned(),
            };
            let root = parts(&root, is_windows);
            !root.is_empty() && place.starts_with(&root)
        };
        let mut synced = self.sync_roots.iter().chain(marked_folders);
        !self.is_on_local_volume(&folder, &place)
            || place.iter().any(|part| part == "..")
            || synced.any(|root| is_inside(root))
    }

    fn is_on_local_volume(&self, folder: &str, place: &[String]) -> bool {
        match &self.volumes {
            Volumes::Drives(drives) => {
                let is_share = folder.starts_with(['\\', '/']);
                let holding = drives.iter().filter_map(|drive| {
                    let root = parts(&drive.root, true);
                    let holds = !root.is_empty() && place.starts_with(&root);
                    holds.then_some((root.len(), drive))
                });
                let nearest = holding.max_by_key(|(depth, _)| *depth);
                !is_share && nearest.is_some_and(|(_, drive)| drive.is_local())
            }
            Volumes::Mounts(mounts) => {
                let holding = mounts.iter().filter_map(|mount| {
                    let root = parts(&mount.folder, false);
                    place.starts_with(&root).then_some((root.len(), mount))
                });
                let nearest = holding.max_by_key(|(depth, _)| *depth);
                folder.starts_with('/') && nearest.is_some_and(|(_, mount)| mount.is_local())
            }
        }
    }
}

pub fn read_mount_table(table: &str) -> Vec<Mount> {
    let mount = |line: &str| {
        let mut fields = line.split_whitespace().skip(1);
        Some(Mount {
            folder: without_escapes(fields.next()?),
            file_system: fields.next()?.to_owned(),
        })
    };
    table.lines().filter_map(mount).collect()
}

fn without_escapes(field: &str) -> String {
    [
        (r"\040", " "),
        (r"\011", "\t"),
        (r"\012", "\n"),
        (r"\134", r"\"),
    ]
    .iter()
    .fold(field.to_owned(), |field, (escape, character)| {
        field.replace(escape, character)
    })
}

pub fn dropbox_roots(info_file: &str) -> Vec<String> {
    let accounts: Value = serde_json::from_str(info_file).unwrap_or_default();
    let accounts = accounts
        .as_object()
        .into_iter()
        .flat_map(|all| all.values());
    accounts
        .filter_map(|account| Some(account.get("path")?.as_str()?.to_owned()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Drive, DriveKind, Mount, SystemFolders, Volumes, dropbox_roots, read_mount_table};

    fn windows() -> SystemFolders {
        let drive = |root: &str, kind, label: &str| Drive {
            root: root.to_owned(),
            kind,
            label: label.to_owned(),
        };
        SystemFolders {
            volumes: Volumes::Drives(vec![
                drive(r"C:\", DriveKind::Fixed, "Windows"),
                drive(r"E:\", DriveKind::Removable, ""),
                drive(r"G:\", DriveKind::Fixed, "Google Drive"),
                drive(r"N:\", DriveKind::Remote, "Office"),
                drive(r"U:\", DriveKind::Unknown, ""),
            ]),
            sync_roots: vec![r"C:\Users\Zoë\OneDrive".to_owned(), String::new()],
        }
    }

    fn linux() -> SystemFolders {
        let table = "/dev/sda2 / ext4 rw 0 0\n\
            tmpfs /tmp tmpfs rw 0 0\n\
            server:/home /mnt/nfs nfs4 rw 0 0\n\
            rclone /home/zoe/Cloud fuse.rclone rw 0 0\n\
            /dev/sdb1 /media/USB\\040stick vfat rw 0 0\n\
            //nas/share /srv/new cifs rw 0 0\n\
            something /srv/odd wonderfs rw 0 0\n\
            broken\n";
        SystemFolders {
            volumes: Volumes::Mounts(read_mount_table(table)),
            sync_roots: vec!["/home/zoe/Dropbox".to_owned()],
        }
    }

    #[test]
    fn windows_folders_are_told_apart() {
        for (folder, is_shared) in [
            (r"C:\Users\Zoë\Documents", false),
            (r"\\?\C:\Users\Zoë\Documents", false),
            (r"E:\Texts", false),
            (r"C:\Users\Zoë\OneDrive\Texts", true),
            (r"\\?\c:\users\ZOË\onedrive", true),
            ("C:/Users/Zoë/OneDrive/Texts", true),
            (r"C:\Users\Zoë\OneDrive old", false),
            (r"C:\Users\Zoë\Texts\..\OneDrive", true),
            (r"G:\My Drive", true),
            (r"N:\Texts", true),
            (r"U:\Texts", true),
            (r"X:\Texts", true),
            (r"\\server\share\Texts", true),
            (r"\\?\UNC\server\share\Texts", true),
            (r"Texts", true),
            ("", true),
        ] {
            assert_eq!(windows().is_shared(folder, &[]), is_shared, "{folder}");
        }
    }

    #[test]
    fn linux_folders_are_told_apart() {
        for (folder, is_shared) in [
            ("/home/zoe/Texts", false),
            ("/tmp/x", false),
            ("/media/USB stick/Texts", false),
            ("/home/zoe/Dropbox", true),
            ("/home/zoe/dropbox", false),
            ("/home/zoe/Cloud/Texts", true),
            ("/mnt/nfs/Texts", true),
            ("/mnt/nfsother", false),
            ("/srv/new", true),
            ("/srv/odd/Texts", true),
            ("Texts", true),
            ("", true),
        ] {
            assert_eq!(linux().is_shared(folder, &[]), is_shared, "{folder}");
        }
    }

    #[test]
    fn a_folder_with_the_marker_of_a_sync_program_is_shared() {
        let marked = ["/home/zoe/Sync".to_owned()];
        assert!(linux().is_shared("/home/zoe/Sync/Texts", &marked));
        assert!(!linux().is_shared("/home/zoe/Texts", &marked));
    }

    #[test]
    fn the_last_mount_at_a_folder_counts_and_no_knowledge_means_shared() {
        let mut system = linux();
        if let Volumes::Mounts(mounts) = &mut system.volumes {
            mounts.push(Mount {
                folder: "/media/USB stick".to_owned(),
                file_system: "nfs".to_owned(),
            });
        }
        assert!(system.is_shared("/media/USB stick/Texts", &[]));
        for volumes in [Volumes::Mounts(Vec::new()), Volumes::Drives(Vec::new())] {
            let unknown = SystemFolders {
                volumes,
                sync_roots: Vec::new(),
            };
            assert!(unknown.is_shared("/home", &[]));
            assert!(unknown.is_shared(r"C:\Texts", &[]));
        }
    }

    #[test]
    fn dropbox_names_its_folders() {
        let info = r#"{"personal": {"path": "/home/zoe/Dropbox", "host": 1},
            "business": {"path": "/home/zoe/Dropbox (Work)"}, "odd": 3}"#;
        let found = dropbox_roots(info);
        assert_eq!(found, ["/home/zoe/Dropbox", "/home/zoe/Dropbox (Work)"]);
        assert!(dropbox_roots("damaged").is_empty());
    }
}
