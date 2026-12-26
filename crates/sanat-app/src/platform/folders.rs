use etcetera::BaseStrategy;
use sanat_store::{
    SYNC_MARKERS, SystemFolders, Volumes, dropbox_roots, read_mount_table, resolved_path,
};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const OWN_FOLDER: &str = "sanat";
const FORMER_OWN_FOLDER: [&str; 2] = ["scribe", "rust"];
const FORMER_COPIES: [&str; 3] = ["scribe", "scribe", "WorkingCopies"];
const ONE_DRIVE_VARIABLES: [&str; 3] = ["OneDrive", "OneDriveConsumer", "OneDriveCommercial"];
const DROPBOX_FILE: &str = "info.json";
const MOUNT_TABLE: &str = "/proc/self/mounts";

pub trait Folders: Send + Sync {
    fn data(&self) -> PathBuf;
    fn documents(&self) -> PathBuf;
    fn former_copies(&self) -> PathBuf;
    fn is_shared(&self, file: &Path) -> bool;
}

pub struct FoldersOfThisComputer {
    home: PathBuf,
    data: PathBuf,
    former_copies: PathBuf,
    system: OnceLock<SystemFolders>,
}

fn joined(folder: PathBuf, name: &&str) -> PathBuf {
    folder.join(name)
}

fn own_folder(data: &Path) -> PathBuf {
    let own = data.join(OWN_FOLDER);
    let former = FORMER_OWN_FOLDER.iter().fold(data.to_owned(), joined);
    let is_still_there = !own.exists() && former.is_dir();
    if is_still_there && fs::rename(&former, &own).is_err() {
        return former;
    }
    own
}

impl FoldersOfThisComputer {
    pub fn find() -> Option<Self> {
        let base = etcetera::choose_base_strategy().ok()?;
        let data = if cfg!(windows) {
            base.cache_dir()
        } else {
            base.data_dir()
        };
        Some(Self {
            home: base.home_dir().to_owned(),
            former_copies: FORMER_COPIES.iter().fold(data.clone(), joined),
            data: own_folder(&data),
            system: OnceLock::new(),
        })
    }

    fn system(&self) -> &SystemFolders {
        self.system.get_or_init(|| SystemFolders {
            volumes: volumes(),
            sync_roots: sync_roots(&self.home),
        })
    }
}

impl Folders for FoldersOfThisComputer {
    fn data(&self) -> PathBuf {
        self.data.clone()
    }

    fn documents(&self) -> PathBuf {
        let documents = self.home.join("Documents");
        if documents.is_dir() {
            documents
        } else {
            self.home.clone()
        }
    }

    fn former_copies(&self) -> PathBuf {
        self.former_copies.clone()
    }

    fn is_shared(&self, file: &Path) -> bool {
        let Ok(file) = resolved_path(file) else {
            return true;
        };
        let folder = file.parent().unwrap_or(&file);
        let Some(name) = folder.to_str() else {
            return true;
        };
        self.system().is_shared(name, &marked_folders(folder))
    }
}

fn volumes() -> Volumes {
    if cfg!(windows) {
        return Volumes::Drives(windows::local_drives());
    }
    let table = fs::read_to_string(MOUNT_TABLE).unwrap_or_default();
    Volumes::Mounts(read_mount_table(&table))
}

fn sync_roots(home: &Path) -> Vec<String> {
    let one_drive = ONE_DRIVE_VARIABLES.iter().filter_map(env::var_os);
    let one_drive = one_drive.filter_map(|root| root.into_string().ok());
    let settings = ["APPDATA", "LOCALAPPDATA"]
        .iter()
        .filter_map(env::var_os)
        .map(|folder| PathBuf::from(folder).join("Dropbox"))
        .chain([home.join(".dropbox")]);
    let dropbox = settings
        .filter_map(|folder| fs::read_to_string(folder.join(DROPBOX_FILE)).ok())
        .flat_map(|info| dropbox_roots(&info));
    one_drive
        .chain(dropbox)
        .chain(windows::registered_sync_roots())
        .filter(|root| !root.is_empty())
        .collect()
}

#[cfg(windows)]
mod windows {
    use sanat_store::{Drive, DriveKind};
    use sysinfo::Disks;
    use windows_registry::{Key, LOCAL_MACHINE};

    const SYNC_ROOTS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";
    const USERS: &str = "UserSyncRoots";

    pub fn local_drives() -> Vec<Drive> {
        let disks = Disks::new_with_refreshed_list();
        let drive = |disk: &sysinfo::Disk| Drive {
            root: disk.mount_point().to_string_lossy().into_owned(),
            kind: if disk.is_removable() {
                DriveKind::Removable
            } else {
                DriveKind::Fixed
            },
            label: disk.name().to_string_lossy().into_owned(),
        };
        disks.iter().map(drive).collect()
    }

    pub fn registered_sync_roots() -> Vec<String> {
        let Ok(manager) = LOCAL_MACHINE.open(SYNC_ROOTS) else {
            return Vec::new();
        };
        let providers = manager.keys().into_iter().flatten();
        providers
            .filter_map(|provider| manager.open(format!(r"{provider}\{USERS}")).ok())
            .flat_map(|users| folders_in(&users))
            .collect()
    }

    fn folders_in(users: &Key) -> Vec<String> {
        let folders = users.values().into_iter().flatten();
        folders
            .filter_map(|(user, _)| users.get_string(user).ok())
            .collect()
    }
}

#[cfg(not(windows))]
mod windows {
    use sanat_store::Drive;

    pub fn local_drives() -> Vec<Drive> {
        Vec::new()
    }

    pub fn registered_sync_roots() -> Vec<String> {
        Vec::new()
    }
}

fn marked_folders(folder: &Path) -> Vec<String> {
    let is_marked = |folder: &&Path| {
        SYNC_MARKERS
            .iter()
            .any(|marker| folder.join(marker).exists())
    };
    folder
        .ancestors()
        .filter(is_marked)
        .filter_map(|folder| folder.to_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sanat_core::Id;

    #[test]
    fn a_folder_that_a_program_synchronises_is_shared_and_its_neighbour_is_not() {
        let place = env::temp_dir().join(format!("sanat-folders-{}", Id::generate()));
        let synchronised = place.join("shared").join("book");
        let own = place.join("own");
        for folder in [
            &synchronised,
            &own,
            &place.join("shared").join(SYNC_MARKERS[0]),
        ] {
            fs::create_dir_all(folder).unwrap();
        }
        let folders = FoldersOfThisComputer {
            home: place.clone(),
            data: place.join("data"),
            former_copies: place.join("former"),
            system: OnceLock::new(),
        };
        assert!(folders.is_shared(&synchronised.join("a.sana")));
        assert!(!folders.is_shared(&own.join("a.sana")));
        assert_eq!(folders.documents(), place);
        fs::create_dir(place.join("Documents")).unwrap();
        assert_eq!(folders.documents(), place.join("Documents"));
        fs::remove_dir_all(place).unwrap();
    }

    #[test]
    fn the_folder_with_the_former_name_moves_once_with_all_it_holds() {
        let place = env::temp_dir().join(format!("sanat-folders-{}", Id::generate()));
        let former = place.join("scribe").join("rust");
        fs::create_dir_all(former.join("work")).unwrap();
        fs::write(former.join("work").join("unsaved"), "text").unwrap();
        let own = own_folder(&place);
        assert_eq!(own, place.join("sanat"));
        assert_eq!(fs::read(own.join("work").join("unsaved")).unwrap(), b"text");
        assert!(!former.exists() && place.join("scribe").exists());
        fs::create_dir_all(&former).unwrap();
        assert_eq!(own_folder(&place), own);
        assert!(former.exists() && own.join("work").exists());
        fs::remove_dir_all(place).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_network_drive_with_a_letter_is_shared_once_its_path_is_resolved() {
        let system = SystemFolders {
            volumes: volumes(),
            sync_roots: Vec::new(),
        };
        for folder in [r"\\?\UNC\server\books\Büch", r"\\server\books\Büch"] {
            assert!(system.is_shared(folder, &[]), "{folder}");
        }
        for folder in [r"\\?\C:\books", r"D:\books"] {
            assert!(!system.is_shared(folder, &[]), "{folder}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn the_system_drive_is_local_and_a_share_is_not() {
        let drives = windows::local_drives();
        let roots = windows::registered_sync_roots();
        let system = env::var("SystemDrive").unwrap().to_lowercase();
        let is_system = |drive: &sanat_store::Drive| drive.root.to_lowercase().starts_with(&system);
        assert!(drives.iter().any(is_system));
        assert!(roots.iter().all(|root| Path::new(root).is_absolute()));
        let folders = SystemFolders {
            volumes: Volumes::Drives(drives),
            sync_roots: roots,
        };
        assert!(!folders.is_shared(&format!(r"{system}\Texts"), &[]));
        assert!(folders.is_shared(r"\\server\Texts", &[]));
    }
}
