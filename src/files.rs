//! touches: windows, files
//! His own files: which one is meant, and moving one of them into another folder. Only between his own folders, only on the
//! same disk, and never over a file that is there.
use line_core::world::{folder_of, last_part, several, Moved, Slip};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, ERROR_FILE_NOT_FOUND, ERROR_NOT_SAME_DEVICE, ERROR_SHARING_VIOLATION};
use windows::Win32::Storage::FileSystem::{MoveFileExW, MOVE_FILE_FLAGS};

/// Only files on this PC. "Documents\letter.txt" means his own Documents. A network path would send his sign-in there.
pub fn local_path(s: &str) -> Option<PathBuf> {
    let s = s.trim().trim_matches('"').replace('/', "\\");
    if s.starts_with("\\\\") || s.contains("..") {
        return None;
    }
    let b = s.as_bytes();
    if b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\' && !s[3..].contains(':') {
        return Some(PathBuf::from(s));
    }
    let (first, rest) = s.split_once('\\').unwrap_or((&s, ""));
    crate::win::known_folder(first).map(|p| if rest.is_empty() { p } else { p.join(rest) }).filter(|_| !rest.contains(':'))
}

fn own_folders() -> Vec<PathBuf> {
    ["Desktop", "Documents", "Downloads", "Pictures", "Music", "Videos"].iter().filter_map(|f| crate::win::known_folder(f)).collect()
}

/// Where this folder really is, when it is one of his own or lies in one. A link that leads out of them doesn't count.
fn own(roots: &[PathBuf], folder: &Path) -> Option<PathBuf> {
    let real = folder.canonicalize().ok().filter(|p| p.is_dir())?;
    roots.iter().filter_map(|r| r.canonicalize().ok()).any(|r| real.starts_with(r)).then_some(real)
}

pub fn find(from: &str, to: &str) -> Result<Moved, String> {
    find_in(&own_folders(), from, to)
}
fn find_in(roots: &[PathBuf], from: &str, to: &str) -> Result<Moved, String> {
    const WHERE: &str = "isn't in Desktop, Documents, Downloads, Pictures, Music or Videos";
    let (Some(file), Some(folder)) = (local_path(from), local_path(to)) else { return Err("that isn't a place on this PC I know".into()) };
    let (Some(home), Some(name)) = (file.parent(), file.file_name().map(|n| n.to_string_lossy().to_lowercase())) else { return Err("no file was named".into()) };
    let real_home = own(roots, home).ok_or(format!("the folder of that file {WHERE}, or it doesn't exist"))?;
    let real_folder = own(roots, &folder).ok_or(format!("the folder it should go to {WHERE}, or it doesn't exist"))?;
    if real_home == real_folder {
        return Err("the file is in that folder already".into());
    }
    if real_home.components().next() != real_folder.components().next() {
        return Err("the two folders are on different disks".into());
    }
    let mut fits: Vec<String> = vec![];
    for e in std::fs::read_dir(home).map_err(|e| e.to_string())?.flatten() {
        // Only real files: no folders and no links.
        let (Ok(is), Ok(one)) = (e.file_type(), e.file_name().into_string()) else { continue };
        let lower = one.to_lowercase();
        if is.is_file() && lower == name {
            fits = vec![one];
            break;
        }
        // Explorer often hides the ending, so he may not know it.
        if is.is_file() && Path::new(&lower).file_stem().is_some_and(|s| s.to_string_lossy() == name) {
            fits.push(one);
        }
    }
    let one = match &fits[..] {
        [one] => one,
        [] if file.is_dir() => return Err("that is a folder, and only single files can be moved".into()),
        [] => return Err("there is no file with that name in that folder".into()),
        many => return Err(several(many)),
    };
    let (from, to) = (home.join(one), folder.join(one));
    if to.symlink_metadata().is_ok() {
        return Err("there is something with that name in the other folder already".into());
    }
    let (size, time) = stamp(&from).ok_or("the file can't be read")?;
    let full = |p: PathBuf| p.into_os_string().into_string().map_err(|_| "the name of that file has signs I can't use".to_string());
    Ok(Moved { from: full(from)?, to: full(to)?, size, time })
}

fn stamp(p: &Path) -> Option<(u64, u64)> {
    let m = p.symlink_metadata().ok().filter(|m| m.is_file())?;
    Some((m.len(), m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64)))
}

/// Without any flag Windows neither writes over a file nor copies to another disk.
fn rename(m: &Moved) -> windows::core::Result<()> {
    unsafe { MoveFileExW(crate::win::wide(&m.from).ptr(), crate::win::wide(&m.to).ptr(), MOVE_FILE_FLAGS(0)) }
}

/// Everything is looked up once more, because he may have taken a minute to say yes.
pub fn put(m: &Moved) -> Result<(), Slip> {
    put_in(&own_folders(), m)
}
fn put_in(roots: &[PathBuf], m: &Moved) -> Result<(), Slip> {
    if find_in(roots, &m.from, folder_of(&m.to)).as_ref() != Ok(m) || last_part(&m.from) != last_part(&m.to) {
        return Err(Slip::Changed);
    }
    let Err(e) = rename(m) else { return Ok(()) };
    let is = |c: windows::Win32::Foundation::WIN32_ERROR| e.code() == c.to_hresult();
    Err(match () {
        _ if is(ERROR_ALREADY_EXISTS) || is(ERROR_FILE_EXISTS) || is(ERROR_FILE_NOT_FOUND) => Slip::Changed,
        _ if is(ERROR_NOT_SAME_DEVICE) => Slip::Failed("the two folders are on different disks".into()),
        _ if is(ERROR_SHARING_VIOLATION) => Slip::Failed("another program has the file open".into()),
        _ => Slip::Failed(format!("Windows says: {}", e.message())),
    })
}

/// It is in its new place, the same as it was, and gone from the old one.
pub fn arrived(m: &Moved) -> bool {
    stamp(Path::new(&m.to)) == Some((m.size, m.time)) && Path::new(&m.from).symlink_metadata().is_err()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn paths_stay_on_this_pc() {
        assert!(local_path("C:\\x\\a.txt").is_some());
        assert!(local_path("Documents\\a.txt").is_some_and(|p| p.is_absolute()));
        assert!(local_path("documents").is_some_and(|p| p.is_absolute()));
        for bad in ["\\\\server\\share\\a", "//server/share/a", "C:\\a\\..\\b", "C:\\a.txt:hidden", "a.txt", "Documents\\x:y", "", "\\", "C:"] {
            assert!(local_path(bad).is_none(), "{bad}");
        }
    }

    /// Two folders that count as his own, and one beside them that doesn't.
    struct Place(PathBuf);
    impl Place {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("talk-it-done-desktop-files-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            for d in ["in\\deep", "out", "else"] {
                std::fs::create_dir_all(p.join(d)).unwrap();
            }
            for f in ["in\\a.pdf", "in\\two.txt", "in\\two.pdf", "in\\Report.docx", "in\\end", "in\\end.txt", "else\\x.txt"] {
                std::fs::write(p.join(f), f).unwrap();
            }
            Place(p)
        }
        fn at(&self, s: &str) -> String {
            self.0.join(s).to_str().unwrap().into()
        }
        fn roots(&self) -> Vec<PathBuf> {
            vec![self.0.join("in"), self.0.join("out")]
        }
        fn find(&self, from: &str, to: &str) -> Result<Moved, String> {
            find_in(&self.roots(), &self.at(from), &self.at(to))
        }
    }
    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn a_file_goes_there_and_back() {
        let p = Place::new("move");
        let m = p.find("in\\report", "out").unwrap();
        assert_eq!((last_part(&m.from), m.to.clone()), ("Report.docx", p.at("out\\Report.docx")), "the full name, as it is written on the disk");
        assert!(!arrived(&m));
        put_in(&p.roots(), &m).unwrap();
        assert!(arrived(&m) && std::fs::read_to_string(&m.to).unwrap() == "in\\Report.docx");
        assert_eq!(put_in(&p.roots(), &m), Err(Slip::Changed), "it isn't there any more");
        let b = m.back();
        assert_eq!(p.find("out\\Report.docx", "in").as_ref(), Ok(&b), "size and time stay the same");
        put_in(&p.roots(), &b).unwrap();
        assert!(arrived(&b) && !arrived(&m));
        // Not when the old one is still there, and not when another file lies in the new place.
        std::fs::copy(&b.to, &b.from).unwrap();
        assert!(!arrived(&b));
        std::fs::remove_file(&b.from).unwrap();
        std::fs::write(&b.to, "another one").unwrap();
        assert!(!arrived(&b));
        assert!(p.find("in\\a.pdf", "in\\deep").is_ok(), "a folder inside another one");
    }
    #[test]
    fn what_can_not_be_moved() {
        let p = Place::new("refuse");
        for (from, to, why) in [
            ("in\\two", "out", "several files fit"),
            ("in\\nothing", "out", "no file"),
            ("in\\deep", "out", "folder"),
            ("in\\a.pdf", "in", "already"),
            ("in\\a.pdf", "else", "isn't in"),
            ("in\\a.pdf", "out\\new", "doesn't exist"),
            ("else\\x.txt", "out", "isn't in"),
        ] {
            let e = p.find(from, to).unwrap_err();
            assert!(e.contains(why), "{from} to {to}: {e}");
        }
        assert_eq!(last_part(&p.find("in\\end", "out").unwrap().from), "end", "a file that really has that name wins");
        assert!(find("C:\\Windows\\win.ini", "Documents").unwrap_err().contains("isn't in"));
        assert!(find("Documents", "Downloads").is_err() && find("..\\a", "Documents").is_err());
    }
    #[test]
    fn a_link_does_not_lead_out() {
        let p = Place::new("link");
        // A junction needs no special rights. It looks like a folder of his and lies somewhere else.
        let made = std::process::Command::new("cmd").args(["/c", "mklink", "/J", &p.at("in\\door"), &p.at("else")]).output().unwrap();
        assert!(made.status.success(), "{made:?}");
        assert!(p.find("in\\door\\x.txt", "out").unwrap_err().contains("isn't in"));
        assert!(p.find("in\\a.pdf", "in\\door").unwrap_err().contains("isn't in"));
        std::fs::remove_dir(p.at("in\\door")).unwrap();
    }
    #[test]
    fn nothing_is_ever_written_over() {
        let p = Place::new("over");
        let m = p.find("in\\a.pdf", "out").unwrap();
        // It turns up after he was asked.
        std::fs::write(&m.to, "his").unwrap();
        assert_eq!(put_in(&p.roots(), &m), Err(Slip::Changed));
        assert_eq!(p.find("in\\a.pdf", "out").unwrap_err(), "there is something with that name in the other folder already");
        assert!(rename(&m).is_err(), "Windows itself refuses too, in case it turns up between the look and the move");
        assert_eq!(std::fs::read_to_string(&m.to).unwrap(), "his");
        // Another file under the same name is not the one he said yes to.
        std::fs::remove_file(&m.to).unwrap();
        std::fs::write(&m.from, "something else").unwrap();
        assert_eq!(put_in(&p.roots(), &m), Err(Slip::Changed));
    }
    #[test]
    fn a_file_that_is_open_stays() {
        use std::os::windows::fs::OpenOptionsExt;
        let p = Place::new("open");
        let m = p.find("in\\a.pdf", "out").unwrap();
        let held = std::fs::OpenOptions::new().read(true).share_mode(1).open(&m.from).unwrap();
        assert!(matches!(put_in(&p.roots(), &m), Err(Slip::Failed(w)) if w.contains("open")));
        drop(held);
        put_in(&p.roots(), &m).unwrap();
        assert!(arrived(&m));
    }
}
