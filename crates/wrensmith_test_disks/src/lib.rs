// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Makes a real disk in a file, with the tools of each system. Only tests use this crate.
//!
//! Linux and Windows need the rights of an administrator for it, so a test for them is `#[ignore]`d. The
//! computers of GitHub give that right. A test in a module `disks` runs alone, by `.config/nextest.toml`.
//!
//! A disk of somebody else must never be touched, and the systems give the names of devices again:
//!
//! - macOS: `hdiutil detach` and `newfs` only know the name of a device. So each step first asks `hdiutil info`
//!   whether that device still belongs to our own file and to the process that connected it. Between the
//!   answer and the step lies a moment. Only when another program takes our disk away in it, and a third one
//!   connects a disk in it, the step reaches that one
//! - Linux: `umount` gets the folder where the disk is connected, which lies in the folder of the test. The
//!   system lets go of the loop device by itself: <https://man7.org/linux/man-pages/man8/umount.8.html>
//! - Windows: `select vdisk` gets the file of the disk, and the steps after it act on that one. At the first
//!   error `diskpart` ends: <https://learn.microsoft.com/en-us/windows-server/administration/windows-commands/select-vdisk>
//!
//! How a disk is made:
//!
//! - macOS: an empty file that `newfs` formats, and `hdiutil` to connect it. Neither needs rights.
//!   `hdiutil create -fs` fails with "Resource busy" when another program looks at the new disk, and then it
//!   has to begin again: <https://github.com/actions/runner-images/issues/7522>. macOS 27 asks for `diskutil image`, and the computers of
//!   GitHub have macOS 26, where `hdiutil` is not deprecated yet
//! - Linux: `mkfs`, and `mount` through `sudo`, because only the administrator connects a disk
//! - Windows: `diskpart`, which only an administrator may start

use std::error::Error;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

type Answer = Result<(), Box<dyn Error>>;

/// How the disk keeps its files.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    /// The one of small USB sticks.
    Fat,
    /// The one of large USB sticks.
    ExFat,
    /// The older one of macOS, which keeps the time in whole seconds.
    #[cfg(target_os = "macos")]
    Hfs,
    /// The usual one of the system.
    Usual,
}

impl Kind {
    /// The kinds that keep the time of a change in coarse steps.
    pub const COARSE: &[Self] = &[
        Self::Fat,
        Self::ExFat,
        #[cfg(target_os = "macos")]
        Self::Hfs,
    ];

    /// The kinds whose first folder has the same number on each disk.
    pub const UNSURE: &[Self] = &[Self::Fat, Self::ExFat];

    #[cfg(target_os = "macos")]
    const fn name(self) -> &'static str {
        match self {
            Self::Fat => "msdos",
            Self::ExFat => "exfat",
            Self::Hfs => "hfs",
            Self::Usual => "apfs",
        }
    }

    #[cfg(target_os = "linux")]
    const fn name(self) -> &'static str {
        match self {
            Self::Fat => "vfat",
            Self::ExFat => "exfat",
            Self::Usual => "ext4",
        }
    }

    #[cfg(windows)]
    const fn name(self) -> &'static str {
        match self {
            Self::Fat => "fat32",
            Self::ExFat => "exfat",
            Self::Usual => "ntfs",
        }
    }
}

/// A disk that is connected at a folder, until it is dropped or taken away.
#[derive(Debug)]
pub struct Disk {
    kind: Kind,
    image: PathBuf,
    /// The folder where it is connected.
    pub at: PathBuf,
    is_connected: AtomicBool,
    #[cfg(target_os = "linux")]
    guard: Guard,
    #[cfg(target_os = "macos")]
    holder: std::sync::Mutex<Option<Holder>>,
}

/// Takes a disk away when this program ends in any way, also when its limit stops it.
///
/// It is a program of its own that waits for the end of its input. The limit of nextest ends the whole
/// group of a test, so it has another group.
#[cfg(target_os = "linux")]
#[derive(Debug)]
struct Guard(std::process::Child);

#[cfg(target_os = "linux")]
#[expect(clippy::disallowed_types, reason = "it has to outlive the test")]
impl Guard {
    fn begin(at: &Path) -> std::io::Result<Self> {
        use std::os::unix::process::CommandExt as _;
        use std::process::{Command, Stdio};
        // A disk that is being connected at that moment comes a little later.
        const WAITS: &str = "read -r _; for _ in 1 2 3; do \"$@\" && exit; sleep 2; done";
        let mut command = Command::new("/bin/sh");
        command.args(["-c", WAITS, "guard"]).args(TAKE_AWAY).arg(at);
        command.stdin(Stdio::piped()).stdout(Stdio::null());
        command.stderr(Stdio::null()).process_group(0);
        Ok(Self(command.spawn()?))
    }

    /// The disk is away already, so nothing is left to do.
    fn dismiss(&mut self) {
        let _ended = self.0.kill();
        let _gone = self.0.wait();
    }
}

/// The program that takes a disk away, although another one still has a file open.
#[cfg(target_os = "linux")]
const TAKE_AWAY: [&str; 4] = ["sudo", "-n", "umount", "--lazy"];

/// Connects a disk, and takes it away when this program lets go or ends in any way.
///
/// It is a program of its own that waits for the end of its input. The limit of nextest ends the whole
/// group of a test, so it has another group.
#[cfg(target_os = "macos")]
#[derive(Debug)]
struct Holder {
    process: std::process::Child,
    device: String,
    /// The process that holds the image, and the file, as `hdiutil info` says them.
    owner: String,
    /// The program `hdiutil`, or the one that stands in for it in a test.
    hdiutil: PathBuf,
}

#[cfg(target_os = "macos")]
#[expect(clippy::disallowed_types, reason = "it has to outlive the test")]
impl Holder {
    /// Gives these words to `hdiutil attach`. The last one is the image.
    fn attach(words: &[&OsStr]) -> Result<Self, Box<dyn Error>> {
        Self::attach_with(Path::new("/usr/bin/hdiutil"), words)
    }

    fn attach_with(hdiutil: &Path, words: &[&OsStr]) -> Result<Self, Box<dyn Error>> {
        use std::io::{BufRead as _, BufReader};
        use std::os::unix::process::CommandExt as _;
        use std::process::{Command, Stdio};
        // Without the trap a line that nobody reads any more would end it. APFS has more devices, and those
        // have a type. The one without stays until the disk is gone, and the folder goes away before that.
        // While another program reads the disk, `detach` can say that it is busy.
        const HOLDS: &str = r#"trap '' PIPE
            for image; do :; done
            said=$("$hdiutil" attach "$@") || exit
            device=$(printf '%s\n' "$said" | awk '$2 == "" || $2 ~ /^\// { print $1; exit }')
            for _ in $(seq 10); do
              owner=$(owner_of "$device") && [ "${owner#* }" -ef "$image" ] && break
              owner=
              sleep 1
            done
            echo "$device"
            echo "$owner"
            [ -n "$owner" ] || exit
            read -r _
            for _ in $(seq 30); do
              if now=$(owner_of "$device"); then
                [ "$now" = "$owner" ] || exit 0
                "$hdiutil" detach -force "$device" > /dev/null && exit
              fi
              sleep 1
            done
            exit 1"#;
        let mut process = Command::new("/bin/sh")
            .args(["-c", &format!("{OWNER_OF}{HOLDS}"), "holder"])
            .args(words)
            .env("hdiutil", hdiutil)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .process_group(0)
            .spawn()?;
        let mut output = BufReader::new(process.stdout.take().ok_or("no output")?);
        let mut line = || -> std::io::Result<String> {
            let mut line = String::new();
            output.read_line(&mut line)?;
            Ok(line.trim_end().to_owned())
        };
        let (device, owner) = (line()?, line()?);
        if !device.starts_with("/dev/disk") || owner.is_empty() {
            drop(process.stdin.take());
            process.wait()?;
            return Err(if device.is_empty() {
                format!("{words:?} does not connect").into()
            } else {
                // Taking it away by its name alone could reach another disk.
                format!("{device} stays connected, and nobody says that it is ours").into()
            });
        }
        let hdiutil = hdiutil.to_owned();
        Ok(Self {
            process,
            device,
            owner,
            hdiutil,
        })
    }

    /// Fails when the device is not the one of our image any more. Ask it before each step that names one.
    fn is_still_ours(&self) -> Answer {
        let done = std::process::Command::new("/bin/sh")
            .args(["-c", &format!("{OWNER_OF}owner_of \"$1\""), "owner"])
            .arg(&self.device)
            .env("hdiutil", &self.hdiutil)
            .output()?;
        let owner = String::from_utf8_lossy(&done.stdout);
        if done.status.success() && owner.trim_end() == self.owner {
            Ok(())
        } else {
            Err(format!("{} is not our disk any more", self.device).into())
        }
    }

    /// Takes the disk away, and waits until it is gone.
    fn let_go(mut self) -> Answer {
        drop(self.process.stdin.take());
        if self.process.wait()?.success() {
            Ok(())
        } else {
            Err(format!("{} stays connected", self.device).into())
        }
    }
}

/// Defines `owner_of`, which writes the process that holds the image of a device, and the file of it.
///
/// It writes nothing when no image has this device, and fails when `hdiutil` does not answer.
#[cfg(target_os = "macos")]
const OWNER_OF: &str = r#"
    owner_of() {
      all=$("$hdiutil" info -plist) || return
      image="//dict[key='system-entities']/array/dict/key[.='dev-entry']/following-sibling::*[1][.='$1']/../../.."
      process="$image/key[.='hdid-pid']/following-sibling::*[1]"
      file="$image/key[.='image-path']/following-sibling::*[1]"
      printf '%s' "$all" | /usr/bin/xmllint --nonet --xpath "concat($process, ' ', $file)" -
    }
"#;

#[expect(clippy::disallowed_types, reason = "only the system makes disks")]
fn run(program: &str, arguments: &[&OsStr]) -> Result<String, Box<dyn Error>> {
    let done = std::process::Command::new(program)
        .args(arguments)
        .output()?;
    if done.status.success() {
        Ok(String::from_utf8_lossy(&done.stdout).into_owned())
    } else {
        Err(format!("{program} {arguments:?}: {done:?}").into())
    }
}

/// Formats a disk that is an empty file.
#[cfg(target_os = "macos")]
fn format(kind: Kind, image: &Path) -> Answer {
    let holder = Holder::attach(&["-nomount".as_ref(), image.as_os_str()])?;
    let made = newfs(kind, &holder);
    let gone = holder.let_go();
    made.and(gone)
}

/// Formats a disk that is connected. `newfs_exfat` says that it is busy while another program reads it, such
/// as one that looks for viruses, so it gets some seconds.
#[cfg(target_os = "macos")]
fn newfs(kind: Kind, holder: &Holder) -> Answer {
    const TRIES: u32 = 20;
    let program = format!("/sbin/newfs_{}", kind.name());
    let words = ["-v", "small", &holder.device].map(OsStr::new);
    for _ in 1..TRIES {
        holder.is_still_ours()?;
        match run(&program, &words) {
            Err(error) if error.to_string().contains("Resource busy") => {
                std::thread::sleep(std::time::Duration::from_millis(500));
            }
            other => return other.map(drop),
        }
    }
    holder.is_still_ours()?;
    run(&program, &words).map(drop)
}

impl Disk {
    /// Makes a disk of so many megabytes in the file `image`, and connects it at `at`.
    ///
    /// The end of the name tells macOS and Windows what is in the file, so it gets the one that they know.
    ///
    /// # Errors
    ///
    /// Returns what the tool of the system said.
    pub fn make(
        kind: Kind,
        megabytes: u64,
        image: &Path,
        at: &Path,
    ) -> Result<Self, Box<dyn Error>> {
        let image = whole(&image.with_extension(if cfg!(windows) { "vhd" } else { "dmg" }))?;
        #[cfg(target_os = "macos")]
        {
            fs::File::create_new(&image)?.set_len(megabytes << 20)?;
            format(kind, &image)?;
        }
        #[cfg(target_os = "linux")]
        {
            fs::File::create_new(&image)?.set_len(megabytes << 20)?;
            // Two disks that were made in the same second are the hard case, so ext4 gets it each time.
            let time = "E2FSPROGS_FAKE_TIME=1700000000".as_ref();
            let newer = "SOURCE_DATE_EPOCH=1700000000".as_ref();
            let make = format!("mkfs.{}", kind.name());
            run("env", &[time, newer, make.as_ref(), image.as_os_str()])?;
        }
        #[cfg(windows)]
        diskpart(&[
            &format!(
                "create vdisk file=\"{}\" maximum={megabytes}",
                image.display()
            ),
            "attach vdisk",
            "create partition primary",
            &format!("format fs={} quick", kind.name()),
            "detach vdisk",
        ])?;
        Self::connected(kind, &image, at)
    }

    /// Connects a disk that is there already.
    ///
    /// # Errors
    ///
    /// Returns what the tool of the system said.
    pub fn connected(kind: Kind, image: &Path, at: &Path) -> Result<Self, Box<dyn Error>> {
        make_place(at)?;
        let (image, at) = (whole(image)?, whole(at)?);
        let disk = Self {
            kind,
            image,
            is_connected: AtomicBool::new(false),
            #[cfg(target_os = "linux")]
            guard: Guard::begin(&at)?,
            #[cfg(target_os = "macos")]
            holder: std::sync::Mutex::default(),
            at,
        };
        disk.connect()?;
        Ok(disk)
    }

    /// Connects it at its place again.
    ///
    /// # Errors
    ///
    /// Returns what the tool of the system said.
    pub fn connect(&self) -> Answer {
        self.connect_now()?;
        self.is_connected.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Takes it away, as somebody who pulls out a stick.
    ///
    /// # Errors
    ///
    /// Returns what the tool of the system said.
    pub fn take_away(&self) -> Answer {
        self.take_away_now()?;
        self.is_connected.store(false, Ordering::Relaxed);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn connect_now(&self) -> Answer {
        let start = ["-nobrowse", "-mountpoint"].map(OsStr::new);
        let places = [self.at.as_os_str(), self.image.as_os_str()];
        let holder = Holder::attach(&[&start[..], &places].concat())?;
        *self.holder() = Some(holder);
        Ok(())
    }

    #[cfg(target_os = "macos")]
    fn holder(&self) -> std::sync::MutexGuard<'_, Option<Holder>> {
        self.holder
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[cfg(target_os = "macos")]
    fn take_away_now(&self) -> Answer {
        let holder = self.holder().take().ok_or("the disk is away already")?;
        holder.let_go()
    }

    #[cfg(target_os = "linux")]
    fn take_away_now(&self) -> Answer {
        let [program, words @ ..] = TAKE_AWAY;
        let words = words.map(OsStr::new);
        run(program, &[&words[..], &[self.at.as_os_str()]].concat()).map(drop)
    }

    #[cfg(target_os = "linux")]
    fn connect_now(&self) -> Answer {
        use std::os::unix::fs::MetadataExt as _;
        // The disk has no owners, or belongs to the administrator at first.
        let me = self.image.metadata()?;
        let (owner, group) = (me.uid(), me.gid());
        let is_usual = self.kind == Kind::Usual;
        let options = if is_usual {
            "loop".to_owned()
        } else {
            format!("loop,uid={owner},gid={group}")
        };
        let start = ["-n", "mount", "-o", &options].map(OsStr::new);
        let places = [self.image.as_os_str(), self.at.as_os_str()];
        run("sudo", &[&start[..], &places].concat())?;
        if is_usual {
            let owner = format!("{owner}:{group}");
            // The folder that a new disk has is of the administrator too.
            let words = ["-n", "chown", "-R", &owner].map(OsStr::new);
            run("sudo", &[&words[..], &[self.at.as_os_str()]].concat())?;
        }
        Ok(())
    }

    #[cfg(windows)]
    fn connect_now(&self) -> Answer {
        make_place(&self.at)?;
        diskpart(&[
            &format!("select vdisk file=\"{}\"", self.image.display()),
            "attach vdisk",
            "select partition 1",
            // The system can remember a letter for it.
            "remove all noerr",
            &format!("assign mount=\"{}\"", self.at.display()),
        ])?;
        // The system connects it at its former folder too, a moment after it came back. Then that one is its
        // name, and a project here would be the one there.
        for _ in 0..5 {
            let there = whole(&self.at.join("there"))?;
            let there = there.parent().ok_or("a disk without a folder")?;
            if there == self.at {
                return Ok(());
            }
            diskpart(&[
                &format!("select vdisk file=\"{}\"", self.image.display()),
                "select partition 1",
                &format!("remove mount=\"{}\" noerr", there.display()),
            ])?;
        }
        Err("the disk has another folder all the time".into())
    }

    #[cfg(windows)]
    fn take_away_now(&self) -> Answer {
        diskpart(&[
            &format!("select vdisk file=\"{}\"", self.image.display()),
            "detach vdisk",
        ])
    }

    /// Copies the whole disk while it is away, as a person duplicates an image or a stick.
    ///
    /// # Errors
    ///
    /// Returns what the tool of the system said.
    pub fn duplicate(&self, image: &Path, at: &Path) -> Result<Self, Box<dyn Error>> {
        fs::copy(&self.image, image)?;
        Self::connected(self.kind, image, at)
    }

    /// Returns the file with the disk.
    #[must_use]
    pub fn image(&self) -> &Path {
        &self.image
    }
}

/// Copies a project as a person does it for a backup, with the moments of its folders.
///
/// # Errors
///
/// Returns what the tool of the system said, or that there is no `Cargo.toml` in the copy.
#[expect(clippy::disallowed_types, reason = "only these tools copy the moments")]
pub fn copy_whole(from: &Path, to: &Path) -> Result<(), Box<dyn Error>> {
    // The first folder of a disk takes no attributes on Windows, so there only the files come over.
    if cfg!(windows) && to.symlink_metadata().is_ok_and(|found| found.is_symlink()) {
        for file in from.read_dir()? {
            let file = file?;
            fs::copy(file.path(), to.join(file.file_name()))?;
        }
        return Ok(());
    }
    let mut command = std::process::Command::new(if cfg!(windows) {
        "robocopy"
    } else if cfg!(target_os = "macos") {
        "/usr/bin/ditto"
    } else {
        "cp"
    });
    if cfg!(target_os = "linux") {
        command.args(["--archive", "--no-target-directory"]);
        // FAT keeps no owner, and it says so.
        command.arg("--no-preserve=ownership");
    }
    // `robocopy` stumbles over a separator at the end.
    let to: PathBuf = to.components().collect();
    command.arg(from).arg(&to);
    if cfg!(windows) {
        // It would try a million times.
        command.args(["/E", "/COPY:DAT", "/DCOPY:DAT", "/R:1", "/W:1"]);
    }
    let done = command.output()?;
    // `robocopy` says with 1 to 7 what it did.
    let is_done = done
        .status
        .code()
        .is_some_and(|code| code == 0 || cfg!(windows) && code < 8);
    (is_done && to.join("Cargo.toml").is_file())
        .then_some(())
        .ok_or_else(|| format!("{done:?}").into())
}

/// Makes the empty folder in which a disk is connected.
fn make_place(at: &Path) -> std::io::Result<()> {
    // On Windows the place of a disk that went away still leads there, and it takes no other one.
    if at.symlink_metadata().is_ok_and(|found| found.is_symlink()) {
        fs::remove_dir(at)?;
    }
    fs::create_dir_all(at)
}

/// Writes out the short names in a path, such as `RUNNER~1`.
///
/// `diskpart` takes a file with such a name for another one than the disk that is connected, and then says
/// that it is not connected.
#[cfg(windows)]
fn whole(path: &Path) -> std::io::Result<PathBuf> {
    let (folder, name) = path
        .parent()
        .zip(path.file_name())
        .ok_or(std::io::ErrorKind::InvalidInput)?;
    let folder = folder.canonicalize()?;
    let plain = folder.to_str().and_then(|text| text.strip_prefix(r"\\?\"));
    Ok(plain
        .map_or_else(|| folder.clone(), PathBuf::from)
        .join(name))
}

#[cfg(unix)]
#[expect(clippy::unnecessary_wraps, reason = "it can fail on Windows")]
fn whole(path: &Path) -> std::io::Result<PathBuf> {
    Ok(path.to_owned())
}

/// Lets the tool of Windows do one step after the other. It ends with an error at the first that fails.
#[cfg(windows)]
fn diskpart(steps: &[&str]) -> Answer {
    let folder = tempfile::tempdir()?;
    let script = folder.path().join("steps.txt");
    fs::write(&script, steps.join("\r\n"))?;
    run("diskpart", &["/s".as_ref(), script.as_os_str()]).map(drop)
}

impl Drop for Disk {
    #[expect(
        clippy::print_stderr,
        reason = "a person who runs the tests has to know it"
    )]
    fn drop(&mut self) {
        let is_connected = self.is_connected.load(Ordering::Relaxed);
        let gone = if is_connected {
            self.take_away()
        } else {
            Ok(())
        };
        match gone {
            #[cfg(target_os = "linux")]
            Ok(()) => self.guard.dismiss(),
            #[cfg(not(target_os = "linux"))]
            Ok(()) => {}
            // On Linux the guard now tries some more times.
            Err(error) => eprintln!("The disk at {} stays connected: {error}", self.at.display()),
        }
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::thread;
    use std::time::Duration;

    use super::*;

    /// Another program reads this disk for a second. A disk in use only opens by its raw device.
    fn read(device: &str) -> std::io::Result<thread::JoinHandle<()>> {
        let reader = fs::File::open(device.replace("disk", "rdisk"))?;
        Ok(thread::spawn(move || {
            thread::sleep(Duration::from_secs(1));
            drop(reader);
        }))
    }

    fn is_connected(image: &Path) -> Result<bool, Box<dyn Error>> {
        let all = run("/usr/bin/hdiutil", &["info".as_ref()])?;
        Ok(all.contains(&*image.to_string_lossy()))
    }

    #[test]
    fn a_disk_that_somebody_reads_is_made_and_goes_away() -> Answer {
        let folder = tempfile::tempdir()?;
        // `newfs` minds a reader with the first, and the second has more devices.
        for &kind in &[Kind::ExFat, Kind::Usual] {
            let image = folder.path().join(format!("{kind:?}.dmg"));
            fs::File::create_new(&image)?.set_len(40 << 20)?;
            let holder = Holder::attach(&["-nomount".as_ref(), image.as_os_str()])?;
            let reader = read(&holder.device)?;
            newfs(kind, &holder)?;
            holder.let_go()?;
            reader.join().map_err(|error| format!("{error:?}"))?;

            let disk = Disk::connected(kind, &image, &folder.path().join("disk"))?;
            let device = disk.holder().as_ref().ok_or("no device")?.device.clone();
            let reader = read(&device)?;
            disk.take_away()?;
            if is_connected(&image)? {
                return Err(format!("{kind:?} stays connected").into());
            }
            reader.join().map_err(|error| format!("{error:?}"))?;
        }
        Ok(())
    }

    /// Stands in for `hdiutil`. It notes what it is told, and `info` says what stands in a file.
    const STANDS_IN: &str = r#"#!/bin/sh
        case "$1" in
          attach) echo "/dev/disk999" ;;
          info) cat "$0.info" ;;
          detach) echo "$@" >> "$0.told"; cp "$0.none" "$0.info" ;;
        esac"#;

    fn info(device: &str, process: u32, image: &Path) -> String {
        let image = image.display();
        format!(
            "<plist version=\"1.0\"><dict><key>images</key><array><dict>\
             <key>hdid-pid</key><integer>{process}</integer>\
             <key>image-path</key><string>{image}</string>\
             <key>system-entities</key><array><dict>\
             <key>dev-entry</key><string>{device}</string></dict></array>\
             </dict></array></dict></plist>"
        )
    }

    /// macOS gives the name of a device again. No real disk is in this test.
    #[test]
    fn a_disk_that_got_the_name_of_ours_stays() -> Answer {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir()?;
        let at = |name: &str| folder.path().join(name);
        let (hdiutil, ours, theirs) = (at("hdiutil"), at("ours.dmg"), at("theirs.dmg"));
        fs::write(&hdiutil, STANDS_IN)?;
        fs::set_permissions(&hdiutil, fs::Permissions::from_mode(0o755))?;
        for image in [&ours, &theirs] {
            fs::write(image, "")?;
        }
        let none = "<plist version=\"1.0\"><dict><key>images</key><array/></dict></plist>";
        fs::write(at("hdiutil.none"), none)?;
        let name = "/dev/disk999";
        for (now, is_ours) in [
            (info(name, 7, &ours), true),
            // Another one, the same file that somebody connected anew, and no disk at all.
            (info(name, 8, &theirs), false),
            (info(name, 8, &ours), false),
            (info("/dev/disk998", 7, &ours), false),
            (none.to_owned(), false),
        ] {
            fs::write(at("hdiutil.told"), "")?;
            fs::write(at("hdiutil.info"), info(name, 7, &ours))?;
            let holder = Holder::attach_with(&hdiutil, &[ours.as_os_str()])?;
            holder.is_still_ours()?;
            fs::write(at("hdiutil.info"), &now)?;
            let says_so = holder.is_still_ours().is_ok();
            holder.let_go()?;
            let told = fs::read_to_string(at("hdiutil.told"))?;
            let expected = if is_ours {
                "detach -force /dev/disk999\n"
            } else {
                ""
            };
            if says_so != is_ours || told != expected {
                return Err(format!("{told:?} for {now}").into());
            }
        }
        Ok(())
    }

    /// The second one of ours most often gets the name of the first.
    #[test]
    fn a_real_disk_that_comes_after_ours_stays() -> Answer {
        let folder = tempfile::tempdir()?;
        let images = ["one.dmg", "two.dmg"].map(|name| folder.path().join(name));
        for image in &images {
            fs::File::create_new(image)?.set_len(1 << 20)?;
        }
        let [one, two] = &images;
        let attach = |image: &Path| Holder::attach(&["-nomount".as_ref(), image.as_os_str()]);
        let first = attach(one)?;
        // Somebody else takes it away, such as a person in the Finder.
        first.is_still_ours()?;
        let device = first.device.clone();
        run("/usr/bin/hdiutil", &["detach".as_ref(), device.as_ref()])?;
        let second = attach(two)?;
        println!("{device}, and then {}", second.device);
        first.let_go()?;
        second.is_still_ours()?;
        second.let_go()
    }
}
