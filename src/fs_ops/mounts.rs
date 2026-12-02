//! The mounts the drive strip offers, and how full each is.

use super::*;

/// A mount's kind, for the UI to pick an icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountKind {
    Home,
    /// A disk fm84 cannot tell more of.
    Disk,
    /// A solid-state disk, by the kernel's rotational flag.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Ssd,
    /// A spinning disk.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Hdd,
    /// Where the system boots from: /boot, /efi.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Boot,
    /// /tmp and /var/tmp.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Temp,
    /// A cloud drive mounted through fuse: rclone and its kind.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Cloud,
    /// Detected on Linux and Windows; other platforms have no cheap way.
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    Removable,
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    Network,
    #[cfg_attr(not(any(windows, target_os = "linux")), allow(dead_code))]
    Optical,
}

/// A place a panel can jump to: a filesystem mount, or home.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mount {
    pub path: PathBuf,
    pub label: String,
    pub kind: MountKind,
    /// On an encrypted device: dm-crypt, or LVM over it.
    pub encrypted: bool,
    /// Nine tenths full or more.
    pub full: bool,
}

/// A mount at least this full is marked, in tenths.
const FULL_TENTHS: u64 = 9;

/// Mount points worth offering: root, home, then the rest by path - each
/// marked when it is nearly full. Network and cloud mounts are not asked,
/// since a dead one would hang the asking.
pub fn list_mounts() -> Vec<Mount> {
    let mut mounts = platform_mounts();
    for mount in &mut mounts {
        if !matches!(mount.kind, MountKind::Network | MountKind::Cloud | MountKind::Optical) {
            mount.full = disk_usage(&mount.path).is_some_and(|(used, total)| total > 0 && used.saturating_mul(10) >= total.saturating_mul(FULL_TENTHS));
        }
    }
    mounts
}

/// Home, listed right after root because that is where people go.
fn home_mount() -> Option<Mount> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(Mount {
        path: PathBuf::from(home),
        label: "~".to_string(),
        kind: MountKind::Home,
        encrypted: false,
        full: false,
    })
}

/// Root, home, then the rest by path.
#[cfg(target_os = "linux")]
fn platform_mounts() -> Vec<Mount> {
    // As bytes: a mount point can be any name, and a non-UTF-8 one would
    // otherwise lose the whole table.
    let table = fs::read("/proc/mounts").unwrap_or_default();
    let mut mounts = vec![root_mount(&table)];
    mounts.extend(home_mount());
    mounts.extend(parse_proc_mounts(&table));
    mounts
}

/// A /proc/mounts line's device, mount point and filesystem type.
#[cfg(target_os = "linux")]
fn mount_fields(line: &[u8]) -> Option<(String, PathBuf, String)> {
    use std::os::unix::ffi::OsStringExt;
    let mut fields = line.split(u8::is_ascii_whitespace).filter(|field| !field.is_empty());
    let (source, target, fstype) = (fields.next()?, fields.next()?, fields.next()?);
    Some((String::from_utf8_lossy(source).into_owned(), PathBuf::from(OsString::from_vec(unescape_octal(target))), String::from_utf8_lossy(fstype).into_owned()))
}

/// Root, of the kind its device is. The last line for / is the one in
/// force, as one mounted over another hides it.
#[cfg(target_os = "linux")]
fn root_mount(table: &[u8]) -> Mount {
    let root = Path::new("/");
    let (kind, encrypted) = table
        .split(|&byte| byte == b'\n')
        .filter_map(mount_fields)
        .rfind(|(_, target, _)| target == root)
        .map_or((MountKind::Disk, false), |(source, _, fstype)| classify_mount(&source, &fstype, root));
    Mount {
        path: root.to_path_buf(),
        label: "/".to_string(),
        // The system's own disk, not where it boots from or a scratch space.
        kind: if matches!(kind, MountKind::Boot | MountKind::Temp) { MountKind::Disk } else { kind },
        encrypted,
        full: false,
    }
}

/// Pick the useful lines from /proc/mounts. Filesystem type alone cannot tell
/// machinery from media: what does is being backed by a real device, or being a
/// fuse mount where the user chose.
#[cfg(target_os = "linux")]
fn parse_proc_mounts(table: &[u8]) -> Vec<Mount> {
    let mut found: Vec<Mount> = Vec::new();

    for line in table.split(|&byte| byte == b'\n') {
        let Some((source, path, fstype)) = mount_fields(line) else {
            continue;
        };

        // Root is listed separately. The rest of these trees are machinery:
        // credentials, portals and gvfs under /run, and fusectl under /sys,
        // which a type check alone would let through. Compared by component, so
        // /development or /system are not caught.
        const MACHINERY: [&str; 4] = ["/run", "/sys", "/proc", "/dev"];
        // One branch of /run is not machinery: udisks2 mounts removable media
        // under /run/media, where a desktop's plugged-in sticks appear - inside
        // it, not the directory itself.
        const REMOVABLE_MEDIA: &str = "/run/media";
        let removable = path.starts_with(REMOVABLE_MEDIA) && path != Path::new(REMOVABLE_MEDIA);
        let machinery = MACHINERY.iter().any(|prefix| path.starts_with(prefix)) && !removable;
        if path == Path::new("/") || machinery {
            continue;
        }

        let is_device = source.starts_with("/dev/");
        let is_fuse = fstype.starts_with("fuse");
        if !is_device && !is_fuse && !NETWORK_FILESYSTEMS.contains(&fstype.as_str()) {
            continue;
        }

        if found.iter().any(|mount| mount.path == path) {
            continue;
        }
        let label = path.file_name().map_or_else(|| path.to_string_lossy().into_owned(), |name| name.to_string_lossy().into_owned());
        let (kind, encrypted) = classify_mount(&source, &fstype, &path);
        found.push(Mount { label, kind, path, encrypted, full: false });
    }

    found.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// A /proc/mounts field decoded. The kernel writes space, tab, newline and
/// backslash as `\\` plus three octal digits, which would otherwise split the
/// line or be misread.
#[cfg(target_os = "linux")]
fn unescape_octal(field: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(field.len());
    let mut index = 0;
    while index < field.len() {
        let digits = field.get(index + 1..index + 4).filter(|digits| digits.iter().all(|digit| (b'0'..=b'7').contains(digit)));
        match (field[index], digits) {
            (b'\\', Some(digits)) => {
                out.push(digits.iter().fold(0u8, |byte, digit| byte.wrapping_mul(8).wrapping_add(digit - b'0')));
                index += 4;
            }
            (byte, _) => {
                out.push(byte);
                index += 1;
            }
        }
    }
    out
}

/// Shares served over the network, mounted by the kernel.
#[cfg(target_os = "linux")]
const NETWORK_FILESYSTEMS: [&str; 5] = ["nfs", "nfs4", "cifs", "smb3", "smbfs"];

/// Fuse filesystems that are a cloud drive.
#[cfg(target_os = "linux")]
const CLOUD_FILESYSTEMS: [&str; 7] = ["fuse.rclone", "fuse.gcsfuse", "fuse.s3fs", "fuse.goofys", "fuse.onedriver", "fuse.google-drive-ocamlfuse", "fuse.pcloud"];

/// What a mount is, and whether it is encrypted. Optical media by filesystem
/// type; boot and scratch spaces by where they are; fuse and network shares
/// by their type; the rest by what /sys says of the disks under the device.
#[cfg(target_os = "linux")]
fn classify_mount(source: &str, fstype: &str, path: &Path) -> (MountKind, bool) {
    if matches!(fstype, "iso9660" | "udf") {
        return (MountKind::Optical, false);
    }
    let fstype_lower = fstype.to_ascii_lowercase();
    if CLOUD_FILESYSTEMS.contains(&fstype_lower.as_str()) {
        return (MountKind::Cloud, false);
    }
    if fstype.starts_with("fuse") || NETWORK_FILESYSTEMS.contains(&fstype) {
        return (MountKind::Network, false);
    }
    let place = if ["/boot", "/efi", "/boot/efi"].iter().any(|boot| path == Path::new(boot)) {
        Some(MountKind::Boot)
    } else if path == Path::new("/tmp") || path == Path::new("/var/tmp") || fstype == "tmpfs" {
        Some(MountKind::Temp)
    } else {
        None
    };
    let Some(name) = kernel_name(source) else {
        return (place.unwrap_or(MountKind::Disk), false);
    };
    let (kind, encrypted) = classify_device(&name, Path::new("/sys"));
    (place.unwrap_or(kind), encrypted)
}

/// The kernel's name for a device: sda1, nvme0n1p5, dm-0 - through the links
/// /dev/mapper and /dev/disk keep.
#[cfg(target_os = "linux")]
fn kernel_name(source: &str) -> Option<String> {
    let source = Path::new(source);
    let resolved = fs::canonicalize(source).unwrap_or_else(|_| source.to_path_buf());
    Some(resolved.strip_prefix("/dev").ok()?.to_str()?.to_string())
}

/// A device by what `sys` says of it: removable, spinning or solid, and
/// encrypted.
#[cfg(target_os = "linux")]
fn classify_device(name: &str, sys: &Path) -> (MountKind, bool) {
    let disks = whole_disks(name, sys, 0);
    let flag = |disk: &String, file: &str| fs::read_to_string(sys.join("block").join(disk).join(file)).ok().map(|flag| flag.trim() == "1");
    let encrypted = is_encrypted(name, sys, 0);
    if disks.iter().any(|disk| flag(disk, "removable") == Some(true)) {
        return (MountKind::Removable, encrypted);
    }
    let spinning: Vec<bool> = disks.iter().filter_map(|disk| flag(disk, "queue/rotational")).collect();
    let kind = if spinning.is_empty() {
        MountKind::Disk
    } else if spinning.contains(&true) {
        MountKind::Hdd
    } else {
        MountKind::Ssd
    };
    (kind, encrypted)
}

/// How deep a stack of mapped devices is followed: LVM on dm-crypt on RAID is
/// three.
#[cfg(target_os = "linux")]
const STACK_MOST: u8 = 6;

/// The whole disks under a device: itself when it is one, a partition's
/// disk, and for a mapped device - dm-crypt, LVM, RAID - the disks of what it
/// maps.
#[cfg(target_os = "linux")]
fn whole_disks(name: &str, sys: &Path, depth: u8) -> Vec<String> {
    if depth > STACK_MOST {
        return Vec::new();
    }
    let block = sys.join("block").join(name);
    if let Ok(slaves) = fs::read_dir(block.join("slaves")) {
        let under: Vec<String> = slaves.flatten().flat_map(|slave| whole_disks(&slave.file_name().to_string_lossy(), sys, depth + 1)).collect();
        if !under.is_empty() {
            return under;
        }
    }
    if block.is_dir() {
        return vec![name.to_string()];
    }
    // A partition: /sys/class/block/sda1 leads into its disk's directory.
    if let Ok(real) = fs::canonicalize(sys.join("class/block").join(name))
        && real.join("partition").is_file()
        && let Some(disk) = real.parent().and_then(Path::file_name)
    {
        return vec![disk.to_string_lossy().into_owned()];
    }
    vec![base_device(name).to_string()]
}

/// Whether a device is dm-crypt, or maps one: LVM over LUKS.
#[cfg(target_os = "linux")]
fn is_encrypted(name: &str, sys: &Path, depth: u8) -> bool {
    if depth > STACK_MOST {
        return false;
    }
    let block = sys.join("block").join(name);
    if fs::read_to_string(block.join("dm/uuid")).is_ok_and(|uuid| uuid.starts_with("CRYPT-")) {
        return true;
    }
    fs::read_dir(block.join("slaves")).is_ok_and(|slaves| slaves.flatten().any(|slave| is_encrypted(&slave.file_name().to_string_lossy(), sys, depth + 1)))
}

/// The whole-disk name behind a partition. NVMe and SD cards put a 'p' before
/// the partition number; others just append it.
#[cfg(target_os = "linux")]
fn base_device(name: &str) -> &str {
    if let Some(index) = name.rfind('p') {
        let (head, tail) = name.split_at(index);
        let digits = &tail[1..];
        if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) && head.bytes().last().is_some_and(|byte| byte.is_ascii_digit()) {
            return head;
        }
    }
    name.trim_end_matches(|c: char| c.is_ascii_digit())
}

#[cfg(all(test, target_os = "linux"))]
mod mount_tests {
    use super::{MountKind, parse_proc_mounts};

    /// Verbatim lines from a real /proc/mounts, machinery and media mixed.
    const TABLE: &str = "\
devtmpfs /dev devtmpfs rw,nosuid 0 0
run /run tmpfs rw,nosuid 0 0
/dev/nvme0n1p4 / ext4 rw,relatime 0 0
tmpfs /dev/shm tmpfs rw,nosuid 0 0
/dev/nvme0n1p3 /tmp ext4 rw,relatime 0 0
/dev/nvme0n1p5 /mnt/laserbeak ext4 rw,relatime 0 0
/dev/sda1 /mnt/grimlock ext4 rw,relatime 0 0
/dev/nvme0n1p2 /boot vfat rw,relatime 0 0
none /run/credentials/getty@tty1.service tmpfs ro 0 0
tmpfs /run/user/1000 tmpfs rw,nosuid 0 0
pcloud: /mnt/pcloud fuse.rclone rw,nosuid 0 0
portal /run/user/1000/doc fuse.portal rw,nosuid 0 0
gvfsd-fuse /run/user/1000/gvfs fuse.gvfsd-fuse rw,nosuid 0 0
fusectl /sys/fs/fuse/connections fusectl rw,nosuid 0 0
/dev/sdb1 /media/My\\040Backup ext4 rw,relatime 0 0
/dev/sr0 /run/media/colt/AUDIO iso9660 ro,nosuid 0 0
/dev/sdb1 /run/media/colt/ravage ntfs3 rw,nosuid 0 0
/dev/sdc1 /media/stick vfat rw,nosuid 0 0";

    #[test]
    fn keeps_media_and_drops_machinery() {
        let mounts = parse_proc_mounts(TABLE.as_bytes());
        let paths: Vec<String> = mounts.iter().map(|m| m.path.display().to_string()).collect();

        assert_eq!(
            paths,
            ["/boot", "/media/My Backup", "/media/stick", "/mnt/grimlock", "/mnt/laserbeak", "/mnt/pcloud", "/run/media/colt/AUDIO", "/run/media/colt/ravage", "/tmp",],
            "should keep device-backed and user fuse mounts, sorted"
        );

        // The rest of /run is still machinery: the portal and gvfs are fuse
        // mounts, which the next check would otherwise let through.
        assert!(!paths.iter().any(|path| path.starts_with("/run/user")));

        // Root is added by the caller, not here.
        assert!(!paths.iter().any(|p| p == "/"));
        // fusectl matches a bare "fuse" prefix but is machinery, not media.
        assert!(!paths.iter().any(|p| p.starts_with("/sys")));
        // rclone is a cloud drive; /boot is where the system boots from, and
        // /tmp a scratch space, whatever disk they are on.
        let kind = |label: &str| mounts.iter().find(|m| m.label == label).unwrap().kind;
        assert_eq!(kind("pcloud"), MountKind::Cloud);
        assert_eq!(kind("boot"), MountKind::Boot);
        assert_eq!(kind("tmp"), MountKind::Temp);
        // Octal escapes are decoded for display.
        assert!(mounts.iter().any(|m| m.label == "My Backup"));
    }

    /// Every kernel escape is decoded, names need not be UTF-8, and machinery
    /// is matched by whole directory names.
    #[test]
    fn escapes_and_lookalike_names_are_read_as_they_are() {
        use std::os::unix::ffi::OsStrExt;
        let table = b"/dev/sdd1 /mnt/a\\134b\\012c ext4 rw 0 0\n\
/dev/sde1 /development ext4 rw 0 0\n\
/dev/sdf1 /system ext4 rw 0 0\n\
/dev/sdg1 /mnt/caf\xe9 ext4 rw 0 0\n\
/dev/sdh1 /run/media ext4 rw 0 0\n";
        let mounts = parse_proc_mounts(table);
        let paths: Vec<&[u8]> = mounts.iter().map(|m| m.path.as_os_str().as_bytes()).collect();
        assert_eq!(paths, [&b"/development"[..], b"/mnt/a\\b\nc", b"/mnt/caf\xe9", b"/system"]);
    }

    #[test]
    fn kinds_by_filesystem_and_place() {
        use std::path::Path;
        let kind = |source, fstype, path| super::classify_mount(source, fstype, Path::new(path)).0;
        assert_eq!(kind("/dev/sr0", "iso9660", "/run/media/me/CD"), MountKind::Optical);
        assert_eq!(kind("/dev/sr0", "udf", "/run/media/me/DVD"), MountKind::Optical);
        assert_eq!(kind("pcloud:", "fuse.rclone", "/mnt/pcloud"), MountKind::Cloud);
        assert_eq!(kind("me@host:/", "fuse.sshfs", "/mnt/host"), MountKind::Network);
        assert_eq!(kind("//nas/share", "cifs", "/mnt/nas"), MountKind::Network);
        assert_eq!(kind("nas:/export", "nfs4", "/mnt/export"), MountKind::Network);
        assert_eq!(kind("/dev/nowhere1", "vfat", "/boot/efi"), MountKind::Boot);
        assert_eq!(kind("tmpfs", "tmpfs", "/scratch"), MountKind::Temp);
        // A device /sys knows nothing of is a disk, no more.
        assert_eq!(kind("/dev/nowhere1", "ext4", "/mnt/x"), MountKind::Disk);
    }

    /// A /sys as the kernel lays it out: disks under block/, partitions found
    /// from class/block/, mapped devices with their slaves and dm/uuid.
    #[test]
    fn devices_by_what_sys_says() {
        use super::classify_device;
        use std::fs;
        use std::path::Path;
        let sys = std::env::temp_dir().join(format!("fm84-sys-{}", std::process::id()));
        let _ = fs::remove_dir_all(&sys);
        let write = |path: &str, text: &str| {
            let path = sys.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        let link = |from: &str, to: &str| {
            let from = sys.join(from);
            fs::create_dir_all(from.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(to, from).unwrap();
        };
        for (disk, rotational, removable) in [("nvme0n1", "0", "0"), ("sda", "1", "0"), ("sdc", "1", "1")] {
            write(&format!("block/{disk}/queue/rotational"), rotational);
            write(&format!("block/{disk}/removable"), removable);
        }
        for (disk, partition) in [("nvme0n1", "nvme0n1p5"), ("nvme0n1", "nvme0n1p6"), ("sda", "sda1"), ("sdc", "sdc1")] {
            write(&format!("block/{disk}/{partition}/partition"), "1");
            link(&format!("class/block/{partition}"), &format!("../../block/{disk}/{partition}"));
        }
        // LUKS on an NVMe partition, and LVM on top of it.
        write("block/dm-0/dm/uuid", "CRYPT-LUKS2-0123-root");
        write("block/dm-0/slaves/nvme0n1p6", "");
        write("block/dm-1/dm/uuid", "LVM-abcdef");
        write("block/dm-1/slaves/dm-0", "");
        // LVM on a spinning disk, not encrypted.
        write("block/dm-2/dm/uuid", "LVM-ghijkl");
        write("block/dm-2/slaves/sda1", "");

        let classify = |name: &str| classify_device(name, Path::new(&sys));
        assert_eq!(classify("nvme0n1p5"), (MountKind::Ssd, false));
        assert_eq!(classify("sda1"), (MountKind::Hdd, false));
        assert_eq!(classify("sda"), (MountKind::Hdd, false));
        assert_eq!(classify("sdc1"), (MountKind::Removable, false));
        assert_eq!(classify("dm-0"), (MountKind::Ssd, true));
        assert_eq!(classify("dm-1"), (MountKind::Ssd, true));
        assert_eq!(classify("dm-2"), (MountKind::Hdd, false));
        assert_eq!(classify("loop7"), (MountKind::Disk, false));
        fs::remove_dir_all(&sys).unwrap();
    }

    #[test]
    fn partitions_reduce_to_their_whole_device() {
        assert_eq!(super::base_device("sda1"), "sda");
        assert_eq!(super::base_device("sda"), "sda");
        assert_eq!(super::base_device("nvme0n1p5"), "nvme0n1");
        assert_eq!(super::base_device("mmcblk0p1"), "mmcblk0");
        // 'p' only splits after a digit, so sdp1 is not sd.
        assert_eq!(super::base_device("sdp1"), "sdp");
    }
}

/// On macOS every mounted volume appears under /Volumes.
#[cfg(target_vendor = "apple")]
fn platform_mounts() -> Vec<Mount> {
    let mut mounts = vec![Mount {
        path: PathBuf::from("/"),
        label: "/".to_string(),
        kind: MountKind::Disk,
        encrypted: false,
        full: false,
    }];
    mounts.extend(home_mount());

    let Ok(entries) = read_dir("/Volumes") else {
        return mounts;
    };
    let mut found: Vec<Mount> = entries
        .flatten()
        .map(|entry| Mount {
            label: entry.file_name().to_string_lossy().into_owned(),
            path: entry.path(),
            kind: MountKind::Disk,
            encrypted: false,
            full: false,
        })
        .collect();

    found.sort_by(|a, b| a.path.cmp(&b.path));
    mounts.extend(found);
    mounts
}

#[cfg(windows)]
fn platform_mounts() -> Vec<Mount> {
    // Declared here instead of pulling in windows-sys, as elsewhere.
    unsafe extern "system" {
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
    }
    const DRIVE_REMOVABLE: u32 = 2;
    const DRIVE_FIXED: u32 = 3;
    const DRIVE_REMOTE: u32 = 4;
    const DRIVE_CDROM: u32 = 5;

    // SAFETY: no arguments, and the bitmask is just read.
    let mask = unsafe { GetLogicalDrives() };
    let mut mounts = Vec::new();
    mounts.extend(home_mount());

    for letter in 0..26u32 {
        if mask & (1 << letter) == 0 {
            continue;
        }
        let root = format!("{}:\\", (b'A' + letter as u8) as char);
        let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: wide is NUL-terminated and outlives the call.
        let kind = match unsafe { GetDriveTypeW(wide.as_ptr()) } {
            DRIVE_REMOVABLE => MountKind::Removable,
            DRIVE_REMOTE => MountKind::Network,
            DRIVE_CDROM => MountKind::Optical,
            DRIVE_FIXED => MountKind::Disk,
            _ => continue,
        };
        mounts.push(Mount {
            path: PathBuf::from(&root),
            label: root[..2].to_string(),
            kind,
            encrypted: false,
            full: false,
        });
    }
    mounts
}

#[cfg(not(any(target_os = "linux", target_vendor = "apple", windows)))]
fn platform_mounts() -> Vec<Mount> {
    home_mount().into_iter().collect()
}

/// The free space of the filesystem holding `path`, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub total: u64,
    /// Free, including root's reserved blocks, as `df` counts used.
    pub free: u64,
    /// What a non-root user can still write: free minus root's reserved blocks.
    pub available: u64,
}

/// Bytes used and total for the filesystem holding `path`, as `df` counts. None
/// when the call fails, so a dead network mount shows nothing instead of an
/// error.
pub fn disk_usage(path: &Path) -> Option<(u64, u64)> {
    space(path).map(|space| (space.total.saturating_sub(space.free), space.total))
}

/// Whether the filesystem holding `path` records access times. With noatime it
/// does not, and every access time equals the file's age; relatime keeps it
/// within a day, close enough for years.
#[cfg(target_os = "linux")]
pub fn keeps_access_times(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    let Ok(c_path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return true };
    // SAFETY: a valid NUL-terminated path, and stats read only on success.
    unsafe {
        let mut stats = std::mem::zeroed::<libc::statvfs>();
        libc::statvfs(c_path.as_ptr(), &mut stats) != 0 || stats.f_flag & libc::ST_NOATIME == 0
    }
}

/// Elsewhere there is no way to ask, so times are taken as they come.
#[cfg(not(target_os = "linux"))]
pub fn keeps_access_times(_path: &Path) -> bool {
    true
}

/// Bytes still writable on the filesystem holding `path`, or None when the
/// platform will not say.
pub fn free_space(path: &Path) -> Option<u64> {
    space(path).map(|space| space.available)
}

#[cfg(all(unix, not(target_vendor = "apple")))]
fn space(path: &Path) -> Option<Space> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: c_path is a valid NUL-terminated string, and stats is read only
    // after statvfs succeeds.
    let stats = unsafe {
        let mut stats = std::mem::zeroed::<libc::statvfs>();
        if libc::statvfs(c_path.as_ptr(), &mut stats) != 0 {
            return None;
        }
        stats
    };

    let block = stats.f_frsize as u64;
    Some(Space {
        total: (stats.f_blocks as u64).checked_mul(block)?,
        free: (stats.f_bfree as u64).checked_mul(block)?,
        available: (stats.f_bavail as u64).checked_mul(block)?,
    })
}

/// Apple declares statvfs block counts as a 32-bit fsblkcnt_t, truncating past
/// about 16 TiB. Its native statfs has u64 counts.
#[cfg(target_vendor = "apple")]
fn space(path: &Path) -> Option<Space> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let c_path = CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: c_path is a valid NUL-terminated string, and stats is read only
    // after statfs succeeds.
    let stats = unsafe {
        let mut stats = std::mem::zeroed::<libc::statfs>();
        if libc::statfs(c_path.as_ptr(), &mut stats) != 0 {
            return None;
        }
        stats
    };

    let block = stats.f_bsize as u64;
    Some(Space {
        total: stats.f_blocks.checked_mul(block)?,
        free: stats.f_bfree.checked_mul(block)?,
        available: stats.f_bavail.checked_mul(block)?,
    })
}

#[cfg(windows)]
fn space(path: &Path) -> Option<Space> {
    use std::os::windows::ffi::OsStrExt;

    // Declared here instead of pulling in windows-sys for one call.
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(directory: *const u16, free_to_caller: *mut u64, total: *mut u64, total_free: *mut u64) -> i32;
    }

    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let (mut free_to_caller, mut total, mut total_free) = (0u64, 0u64, 0u64);
    // SAFETY: wide is NUL-terminated, and the three outputs are read only after
    // the call succeeds.
    let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut free_to_caller, &mut total, &mut total_free) != 0 };
    if !ok {
        return None;
    }
    Some(Space {
        total,
        free: total_free,
        available: free_to_caller,
    })
}

#[cfg(not(any(unix, windows)))]
fn space(_path: &Path) -> Option<Space> {
    None
}

#[cfg(test)]
mod live_mount_probe {
    #[test]
    #[ignore = "machine-specific; run with --ignored to eyeball this host's mounts"]
    fn show() {
        for mount in super::list_mounts() {
            println!("  {:<24} {:<14} {:?} encrypted={} full={}", mount.path.display(), mount.label, mount.kind, mount.encrypted, mount.full);
        }
    }
}
