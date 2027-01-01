// SPDX-FileCopyrightText: 2026 Wrensmith contributors
// SPDX-License-Identifier: MIT OR Apache-2.0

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

/// Stands in for `hdiutil`. It notes what it is told, and `info` says what stands in a file. It gives no
/// answer as many times as there are lines in another one, and leaves the image out for the lines of a third.
const STANDS_IN: &str = r#"#!/bin/sh
    case "$1" in
      attach) echo "/dev/disk999" ;;
      info) [ -s "$0.silent" ] && { sed -i '' 1d "$0.silent"; exit 1; }
        [ -s "$0.unlisted" ] && { sed -i '' 1d "$0.unlisted"; cat "$0.none"; exit; }; cat "$0.info" ;;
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

const NONE: &str = "<plist version=\"1.0\"><dict><key>images</key><array/></dict></plist>";

/// Puts the stand-in in a folder, with an image that is ours.
fn stands_in(folder: &Path) -> std::io::Result<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    let hdiutil = folder.join("hdiutil");
    fs::write(&hdiutil, STANDS_IN)?;
    fs::set_permissions(&hdiutil, fs::Permissions::from_mode(0o755))?;
    fs::write(folder.join("hdiutil.none"), NONE)?;
    fs::write(folder.join("ours.dmg"), "")?;
    Ok(hdiutil)
}

/// Stands in for the process that holds the image, and goes on until it is dropped.
struct Process(std::process::Child);

#[expect(
    clippy::disallowed_types,
    reason = "it stands in for a process of the system"
)]
impl Process {
    fn begin() -> std::io::Result<Self> {
        let mut command = std::process::Command::new("/bin/sleep");
        command.arg("600").spawn().map(Self)
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ended = self.0.kill();
        let _gone = self.0.wait();
    }
}

/// macOS gives the name of a device again. No real disk is in this test.
#[test]
fn a_disk_that_got_the_name_of_ours_stays() -> Answer {
    let folder = tempfile::tempdir()?;
    let at = |name: &str| folder.path().join(name);
    let (hdiutil, ours, theirs) = (stands_in(folder.path())?, at("ours.dmg"), at("theirs.dmg"));
    fs::write(&theirs, "")?;
    let name = "/dev/disk999";
    for (now, is_ours) in [
        (None, true),
        // Another one, the same file that somebody connected anew, and no disk at all.
        (Some(info(name, 8, &theirs)), false),
        (Some(info(name, 8, &ours)), false),
        (Some(info("/dev/disk998", 8, &ours)), false),
        (Some(NONE.to_owned()), false),
    ] {
        let process = Process::begin()?;
        let usual = info(name, process.0.id(), &ours);
        fs::write(at("hdiutil.told"), "")?;
        fs::write(at("hdiutil.info"), &usual)?;
        let holder = Holder::attach_with(&hdiutil, "0", &[ours.as_os_str()])?;
        holder.is_still_ours()?;
        fs::write(at("hdiutil.info"), now.as_ref().unwrap_or(&usual))?;
        // It ends with its disk.
        let _process = is_ours.then_some(process);
        let says_so = holder.is_still_ours().is_ok();
        holder.let_go()?;
        let told = fs::read_to_string(at("hdiutil.told"))?;
        let expected = if is_ours {
            "detach -force /dev/disk999\n"
        } else {
            ""
        };
        if says_so != is_ours || told != expected {
            return Err(format!("{told:?} for {now:?}").into());
        }
    }
    Ok(())
}

/// On a busy computer an answer can be missing, or leave the image out. Nothing happens to the disk until one
/// says that it is ours, and nobody takes it for gone.
#[test]
fn a_missing_answer_is_asked_for_again() -> Answer {
    let folder = tempfile::tempdir()?;
    let at = |name: &str| folder.path().join(name);
    let (hdiutil, ours) = (stands_in(folder.path())?, at("ours.dmg"));
    for what in ["hdiutil.silent", "hdiutil.unlisted"] {
        let is_missing = |times: usize| fs::write(at(what), "one\n".repeat(times));
        let process = Process::begin()?;
        let attach = || -> Result<Holder, Box<dyn Error>> {
            fs::write(at("hdiutil.told"), "")?;
            let usual = info("/dev/disk999", process.0.id(), &ours);
            fs::write(at("hdiutil.info"), usual)?;
            Holder::attach_with(&hdiutil, "0", &[ours.as_os_str()])
        };
        let told = || fs::read_to_string(at("hdiutil.told"));
        let holder = attach()?;
        is_missing(2)?;
        holder.is_still_ours()?;
        is_missing(100)?;
        let said = holder.is_still_ours().err().ok_or("it believes that")?;
        if !said.to_string().contains("nobody answered") {
            return Err(said);
        }
        is_missing(2)?;
        holder.let_go()?;
        if told()? != "detach -force /dev/disk999\n" {
            return Err(format!("the disk stays after {what}").into());
        }
        // Another one has the device when there is an answer again.
        let holder = attach()?;
        is_missing(2)?;
        fs::write(at("hdiutil.info"), info("/dev/disk999", 8, &ours))?;
        let said = holder.is_still_ours().err().ok_or("it takes another one")?;
        if !said.to_string().contains("belongs to") {
            return Err(said);
        }
        is_missing(2)?;
        holder.let_go()?;
        if !told()?.is_empty() {
            return Err(format!("{:?} for a disk that is not ours", told()?).into());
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
