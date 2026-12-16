//! Notices when a newer build has been installed over the running app (by
//! `scripts/auto-update.sh` or a manual `scripts/bundle.sh --install`) and
//! relaunches into it when asked.
//!
//! The check is a single `stat` of our own executable: installing replaces
//! the file, so its inode changes while this process keeps running the old
//! copy it already has open.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

pub struct UpdateWatch {
    exe: PathBuf,
    bundle: PathBuf,
    inode: u64,
}

/// A fresh install is only "ready" once it has sat still this long, so we
/// never relaunch into a half-copied bundle.
const SETTLE: Duration = Duration::from_secs(2);

impl UpdateWatch {
    /// `None` unless we are running from an app bundle.
    pub fn new() -> Option<Self> {
        let exe = std::env::current_exe().ok()?.canonicalize().ok()?;
        let bundle = bundle_of(&exe)?;
        let inode = std::fs::metadata(&exe).ok()?.ino();
        Some(Self { exe, bundle, inode })
    }

    /// A different executable now sits where ours was installed.
    pub fn ready(&self) -> bool {
        let Ok(meta) = std::fs::metadata(&self.exe) else {
            return false; // Mid-install: the old bundle is gone, the new one not yet in place.
        };
        if meta.ino() == self.inode {
            return false;
        }
        let settled = meta
            .modified()
            .ok()
            .and_then(|m| SystemTime::now().duration_since(m).ok())
            .is_some_and(|age| age >= SETTLE);
        settled && self.bundle.join("Contents/Info.plist").exists()
    }

    /// Starts a tiny shell that waits for this process to exit and then
    /// opens the bundle again. The caller quits right after.
    pub fn relaunch(&self) -> std::io::Result<()> {
        // `open` doesn't pass our environment on; keep a test database.
        let mut open = vec![self.bundle.as_os_str().to_owned()];
        if let Some(db) = std::env::var_os("HOURS_DB") {
            let mut env = std::ffi::OsString::from("HOURS_DB=");
            env.push(db);
            open.splice(0..0, ["--env".into(), env]);
        }
        std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(r#"pid=$0; while kill -0 "$pid" 2>/dev/null; do sleep 0.1; done; exec /usr/bin/open "$@""#)
            .arg(std::process::id().to_string())
            .args(open)
            .spawn()
            .map(|_| ())
    }
}

/// `/x/Hours.app/Contents/MacOS/hours` → `/x/Hours.app`.
fn bundle_of(exe: &Path) -> Option<PathBuf> {
    let macos = exe.parent()?;
    let contents = macos.parent()?;
    let bundle = contents.parent()?;
    let is_bundle = macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && bundle.extension()? == "app";
    is_bundle.then(|| bundle.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_bundle() {
        let exe = Path::new("/Users/me/Applications/Hours.app/Contents/MacOS/hours");
        assert_eq!(bundle_of(exe).unwrap(), Path::new("/Users/me/Applications/Hours.app"));
        assert!(bundle_of(Path::new("/Users/me/projects/hours/target/debug/hours")).is_none());
    }

    #[test]
    fn notices_a_replaced_executable() {
        let dir = std::env::temp_dir().join(format!("hours-update-{}", std::process::id()));
        let macos = dir.join("Hours.app/Contents/MacOS");
        std::fs::create_dir_all(&macos).unwrap();
        std::fs::write(dir.join("Hours.app/Contents/Info.plist"), "").unwrap();
        let exe = macos.join("hours");
        std::fs::write(&exe, "old").unwrap();
        let exe = exe.canonicalize().unwrap();
        let watch = UpdateWatch {
            bundle: bundle_of(&exe).unwrap(),
            inode: std::fs::metadata(&exe).unwrap().ino(),
            exe: exe.clone(),
        };
        assert!(!watch.ready());

        // Install the way bundle.sh does: write a new file, swap it in.
        let new = macos.join("hours.new");
        std::fs::write(&new, "new").unwrap();
        std::fs::rename(&new, &exe).unwrap();
        let old = SystemTime::now() - Duration::from_secs(10);
        std::fs::File::options().write(true).open(&exe).unwrap().set_modified(old).unwrap();
        assert!(watch.ready());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
