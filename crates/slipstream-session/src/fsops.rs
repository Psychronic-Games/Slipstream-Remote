//! Local filesystem helpers for file browsing and transfer: listings,
//! shortcut places, and safe destination paths.

use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use slipstream_core::proto::{DirEntry, DirListing, Place};

/// The folders of the person at this computer.
pub struct Folders {
    pub home: PathBuf,
    pub desktop: Option<PathBuf>,
    pub documents: Option<PathBuf>,
    pub downloads: Option<PathBuf>,
    pub pictures: Option<PathBuf>,
}

/// This user's folders; under the Windows service, the signed-in user's
/// (not SYSTEM's).
pub fn folders() -> Folders {
    #[cfg(windows)]
    if let Some(f) = crate::desktop_shell::service_user_folders() {
        return f;
    }
    let dirs = directories::UserDirs::new();
    let get = |f: fn(&directories::UserDirs) -> Option<&Path>| dirs.as_ref().and_then(f).map(Path::to_path_buf);
    Folders {
        home: dirs.as_ref().map(|d| d.home_dir().to_path_buf()).unwrap_or_else(std::env::temp_dir),
        desktop: get(directories::UserDirs::desktop_dir),
        documents: get(directories::UserDirs::document_dir),
        downloads: get(directories::UserDirs::download_dir),
        pictures: get(directories::UserDirs::picture_dir),
    }
}

pub fn home() -> PathBuf {
    folders().home
}

/// Where received files go by default: the Desktop, else Downloads, else home.
pub fn default_upload_dir() -> PathBuf {
    let f = folders();
    f.desktop.filter(|p| p.is_dir()).or_else(|| f.downloads.filter(|p| p.is_dir())).unwrap_or(f.home)
}

/// Shortcut folders and drives for the side panel / places menu.
pub fn places() -> Vec<Place> {
    let mut out = Vec::new();
    let mut add = |label: &str, p: Option<&Path>| {
        if let Some(p) = p.filter(|p| p.is_dir()) {
            let path = p.display().to_string();
            if !out.iter().any(|x: &Place| x.path == path) {
                out.push(Place { label: label.into(), path });
            }
        }
    };
    let f = folders();
    add("Home", Some(&f.home));
    add("Desktop", f.desktop.as_deref());
    add("Documents", f.documents.as_deref());
    add("Downloads", f.downloads.as_deref());
    add("Pictures", f.pictures.as_deref());
    #[cfg(windows)]
    for letter in b'A'..=b'Z' {
        let root = format!("{}:\\", letter as char);
        if Path::new(&root).exists() {
            add(&format!("Drive {}:", letter as char), Some(Path::new(&root)));
        }
    }
    #[cfg(unix)]
    {
        add("Computer", Some(Path::new("/")));
        let user = std::env::var("USER").unwrap_or_default();
        for base in [format!("/media/{user}"), format!("/run/media/{user}"), "/Volumes".into()] {
            if let Ok(rd) = std::fs::read_dir(base) {
                for e in rd.flatten() {
                    let p = e.path();
                    add(&e.file_name().to_string_lossy(), Some(&p));
                }
            }
        }
    }
    out
}

/// Slow disks and mounted shares must not occupy the UI/runtime threads.
/// A permit stays with its blocking worker even if navigation is cancelled.
pub async fn list_async(path: Option<String>) -> Result<DirListing> {
    use std::sync::{Arc, OnceLock};
    static WORKERS: OnceLock<Arc<tokio::sync::Semaphore>> = OnceLock::new();
    let permit = WORKERS.get_or_init(|| Arc::new(tokio::sync::Semaphore::new(2))).clone().acquire_owned().await?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        list(path.as_deref())
    })
    .await?
}

/// Lists a folder (`None` = home). Folders first, then files, by name.
pub fn list(path: Option<&str>) -> Result<DirListing> {
    let dir = match path {
        Some(p) if !p.is_empty() => PathBuf::from(p),
        _ => home(),
    };
    let dir = dir.canonicalize().with_context(|| format!("cannot open {}", dir.display()))?;
    let rd = std::fs::read_dir(&dir).with_context(|| format!("cannot read {}", dir.display()))?;
    let mut entries: Vec<DirEntry> = rd
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            // The entry's own metadata needs no extra open (Windows) or
            // stat; only symlinks are followed for type/size. Broken ones
            // are skipped.
            let meta = match e.file_type() {
                Ok(t) if t.is_symlink() => std::fs::metadata(e.path()).ok()?,
                _ => e.metadata().ok()?,
            };
            let modified = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            Some(DirEntry { name, is_dir: meta.is_dir(), size: if meta.is_dir() { 0 } else { meta.len() }, modified })
        })
        .collect();
    entries.sort_by_cached_key(|entry| (!entry.is_dir, entry.name.to_lowercase()));
    Ok(DirListing {
        path: display(&dir),
        parent: dir.parent().map(display),
        sep: std::path::MAIN_SEPARATOR.to_string(),
        entries,
    })
}

/// Paths as users expect to see them (no `\\?\` prefix on Windows).
pub fn display(p: &Path) -> String {
    let s = p.display().to_string();
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{unc}");
    }
    s.strip_prefix(r"\\?\").map(str::to_string).unwrap_or(s)
}

/// Turns a peer-supplied relative path into a safe one: only plain names,
/// no `..`, roots or drive prefixes, and no characters Windows forbids.
pub fn safe_relative(rel: &str) -> Result<PathBuf> {
    let mut out = PathBuf::new();
    for part in rel.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        let clean: String =
            part.chars().filter(|c| !c.is_control() && !matches!(c, ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
        let clean = clean.trim().trim_end_matches('.').to_string();
        if clean.is_empty() || clean == ".." {
            bail!("invalid file name in {rel:?}");
        }
        if !matches!(Path::new(&clean).components().next(), Some(Component::Normal(_))) {
            bail!("invalid file name in {rel:?}");
        }
        out.push(windows_safe_name(clean));
    }
    if out.as_os_str().is_empty() {
        bail!("empty file name");
    }
    Ok(out)
}

/// Names Windows keeps for devices (CON, NUL, COM1…, with any extension)
/// get an underscore: `con.txt` from a Linux or Mac computer would otherwise
/// open the console device instead of a file, or fail a whole folder.
fn windows_safe_name(name: String) -> String {
    let (stem, rest) = name.split_once('.').map_or((name.as_str(), None), |(s, r)| (s, Some(r)));
    let upper = stem.trim_end().to_ascii_uppercase();
    let numbered = |prefix: &str| {
        upper
            .strip_prefix(prefix)
            .is_some_and(|n| matches!(n, "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"))
    };
    if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || numbered("COM")
        || numbered("LPT")
    {
        match rest {
            Some(rest) => format!("{stem}_.{rest}"),
            None => format!("{stem}_"),
        }
    } else {
        name
    }
}

/// `path`, or `path (1)`, `path (2)`… if it exists.
pub fn unique_path(path: &Path) -> PathBuf {
    if path.symlink_metadata().is_err() {
        return path.to_path_buf();
    }
    let dir = path.parent().unwrap_or(Path::new(""));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name, String::new()),
    };
    (1..).map(|i| dir.join(format!("{stem} ({i}){ext}"))).find(|p| p.symlink_metadata().is_err()).expect("unbounded")
}

/// Where pastes of copied files go: a folder of this user's own. On Linux
/// and macOS the temporary folder is shared by every user, so the user's
/// cache folder is used instead.
fn paste_root() -> PathBuf {
    #[cfg(unix)]
    if let Some(dirs) = directories::BaseDirs::new() {
        return dirs.cache_dir().join("Slipstream Remote").join("paste");
    }
    // The Windows service's host runs as SYSTEM: its temporary folder is
    // out of the signed-in user's reach (Explorer couldn't paste from it),
    // and the user's own folders are theirs to redirect elsewhere with a
    // junction, which SYSTEM must never write or clean up through. Its
    // machine profile is administrators-only (`service::install`), and
    // each paste in it is opened to the signed-in user alone
    // (`make_paste_dir`).
    #[cfg(windows)]
    if slipstream_platform::windesk::following() {
        let base = std::env::var_os("ProgramData").map(PathBuf::from).unwrap_or_else(|| r"C:\ProgramData".into());
        return base.join("Slipstream Remote").join("paste");
    }
    std::env::temp_dir().join("Slipstream Remote paste")
}

/// The paste root, if it is a real folder (not a link somewhere else) that
/// this user owns. Nothing is cleaned up or written through anything else.
fn trusted_paste_root() -> Option<PathBuf> {
    let root = paste_root();
    let _ = std::fs::create_dir_all(&root);
    let meta = std::fs::symlink_metadata(&root).ok()?;
    if !meta.is_dir() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        // Owned by whoever owns the home folder (this user).
        if std::fs::metadata(home()).is_ok_and(|h| h.uid() != meta.uid()) {
            return None;
        }
        let _ = std::fs::set_permissions(&root, std::fs::Permissions::from_mode(0o700));
    }
    Some(root)
}

/// The folder for one paste of copied files (it may not exist yet).
pub fn paste_dir(batch: u64) -> PathBuf {
    let name = format!("{batch:016x}");
    match trusted_paste_root() {
        Some(root) => root.join(name),
        // Never fall back to a shared location; this one won't exist.
        None => std::env::temp_dir().join(format!("slipstream-paste-unavailable-{name}")),
    }
}

/// Creates the folder for a paste, first removing pastes from over a day ago.
pub fn make_paste_dir(batch: u64) -> PathBuf {
    let dir = paste_dir(batch);
    if !dir.is_dir()
        && let Some(root) = trusted_paste_root()
    {
        for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
            let old = e
                .metadata()
                .and_then(|m| m.modified())
                .is_ok_and(|t| t.elapsed().is_ok_and(|d| d.as_secs() > 24 * 3600));
            if old {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        #[cfg(windows)]
        if slipstream_platform::windesk::following() {
            if let Err(e) = crate::desktop_shell::create_user_readable_dir(&dir) {
                tracing::warn!("paste folder: {e:#}");
            }
            return dir;
        }
        let _ = std::fs::create_dir_all(&dir);
    }
    dir
}

/// What a list of copied files amounts to: top-level items, total bytes
/// and file count (stops counting past `limit` files).
pub fn summarize(paths: &[PathBuf], limit: u64) -> (Vec<slipstream_core::proto::ClipFile>, u64, u64) {
    let (mut bytes, mut count) = (0u64, 0u64);
    let mut items = Vec::new();
    // Folders count too, each is visited once (linked cycles), and a huge
    // tree stops after a few seconds: this runs while a session waits.
    let mut visited = std::collections::HashSet::new();
    let mut folders = 0u64;
    let started = std::time::Instant::now();
    for p in paths {
        let is_dir = p.is_dir();
        let mut size = 0;
        let mut stack = vec![p.clone()];
        while let Some(q) = stack.pop() {
            if count > limit || folders > limit || started.elapsed().as_secs() >= 3 {
                break;
            }
            match std::fs::metadata(&q) {
                Ok(m) if m.is_dir() => {
                    folders += 1;
                    if visited.insert(q.canonicalize().unwrap_or_else(|_| q.clone())) {
                        stack.extend(std::fs::read_dir(&q).into_iter().flatten().flatten().map(|e| e.path()))
                    }
                }
                Ok(m) => {
                    size += m.len();
                    count += 1;
                }
                Err(_) => {}
            }
        }
        bytes += size;
        let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        items.push(slipstream_core::proto::ClipFile { path: display(p), name, is_dir, size });
    }
    (items, bytes, count)
}

/// All files under `root` (recursively) with their paths relative to the
/// parent of `root`, e.g. `Photos/2026/a.jpg`. A plain file yields itself.
pub fn walk_local(root: &Path) -> Result<Vec<(PathBuf, String, u64)>> {
    Ok(walk_local_tree(root)?.files)
}

/// An upload plan includes directories so empty folders survive a drop.
#[derive(Default)]
pub struct LocalTree {
    pub files: Vec<(PathBuf, String, u64)>,
    pub directories: Vec<String>,
}

pub fn walk_local_tree(root: &Path) -> Result<LocalTree> {
    let base = root.parent().unwrap_or(Path::new(""));
    let mut out = LocalTree::default();
    let mut stack = vec![root.to_path_buf()];
    let mut visited = std::collections::HashSet::new();
    while let Some(path) = stack.pop() {
        let metadata = std::fs::metadata(&path).with_context(|| format!("reading {}", path.display()))?;
        let rel = path
            .strip_prefix(base)?
            .components()
            .map(|c| c.as_os_str().to_string_lossy())
            .collect::<Vec<_>>()
            .join("/");
        if metadata.is_dir() {
            // Follow useful symlinks, but stop a link back into an ancestor.
            if !visited.insert(std::fs::canonicalize(&path)?) {
                continue;
            }
            out.directories.push(rel);
            let mut children =
                std::fs::read_dir(&path)?.map(|entry| entry.map(|e| e.path())).collect::<std::io::Result<Vec<_>>>()?;
            children.sort();
            stack.extend(children.into_iter().rev());
        } else if metadata.is_file() {
            out.files.push((path, rel, metadata.len()));
        } else {
            bail!("{} is not a regular file or folder", path.display());
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_device_names_get_an_underscore() {
        let name = |rel: &str| safe_relative(rel).unwrap().to_string_lossy().replace('\\', "/");
        assert_eq!(name("dir/con.txt"), "dir/con_.txt");
        assert_eq!(name("NUL"), "NUL_");
        assert_eq!(name("a/COM1.log.gz"), "a/COM1_.log.gz");
        assert_eq!(name("lpt9"), "lpt9_");
        assert_eq!(name("console.txt"), "console.txt");
        assert_eq!(name("COM10.txt"), "COM10.txt");
        assert_eq!(name("auxiliary/file"), "auxiliary/file");
    }

    #[test]
    fn windows_unc_display_paths_remain_absolute() {
        assert_eq!(display(Path::new(r"\\?\UNC\server\share\folder")), r"\\server\share\folder");
        assert_eq!(display(Path::new(r"\\?\C:\folder")), r"C:\folder");
    }

    #[cfg(unix)]
    #[test]
    fn dangling_links_are_occupied_destinations() {
        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join("note.txt");
        std::os::unix::fs::symlink(dir.path().join("missing"), &dest).unwrap();
        assert_eq!(unique_path(&dest), dir.path().join("note (1).txt"));
    }

    #[test]
    fn relative_paths_are_contained() {
        assert_eq!(safe_relative("a/b.txt").unwrap(), PathBuf::from("a").join("b.txt"));
        assert_eq!(safe_relative("dir\\\\x.bin").unwrap(), PathBuf::from("dir").join("x.bin"));
        assert!(safe_relative("../etc/passwd").is_err());
        assert!(safe_relative("a/../../x").is_err());
        assert_eq!(safe_relative("/etc/passwd").unwrap(), PathBuf::from("etc").join("passwd"));
        assert_eq!(safe_relative("C:/Windows/x").unwrap(), PathBuf::from("C").join("Windows").join("x"));
        assert!(safe_relative("").is_err());
    }

    #[test]
    fn dropped_folders_keep_empty_directories_and_stop_symlink_cycles() {
        let root = std::env::temp_dir().join(format!("slipstream-drop-tree-{}", std::process::id()));
        std::fs::create_dir_all(root.join("empty/nested")).unwrap();
        std::fs::create_dir_all(root.join("data")).unwrap();
        std::fs::write(root.join("data/note.txt"), b"hello").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&root, root.join("data/back-to-root")).unwrap();
        let tree = walk_local_tree(&root).unwrap();
        assert_eq!(walk_local(&root).unwrap(), tree.files, "clipboard traversal also stops symlink cycles");
        let name = root.file_name().unwrap().to_str().unwrap();
        assert_eq!(
            tree.directories,
            [name.to_owned(), format!("{name}/data"), format!("{name}/empty"), format!("{name}/empty/nested")]
        );
        assert_eq!(tree.files.len(), 1);
        assert_eq!(tree.files[0].1, format!("{name}/data/note.txt"));
        assert_eq!(tree.files[0].2, 5);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn listing_and_walk() {
        let dir = std::env::temp_dir().join(format!("slipstream-fsops-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("b.txt"), b"bb").unwrap();
        std::fs::write(dir.join("sub/a.txt"), b"a").unwrap();
        let l = list(Some(dir.to_str().unwrap())).unwrap();
        assert_eq!(l.entries[0].name, "sub");
        assert!(l.entries[0].is_dir);
        assert_eq!(l.entries[1].size, 2);
        let mut files: Vec<String> = walk_local(&dir).unwrap().into_iter().map(|f| f.1).collect();
        files.sort();
        let top = dir.file_name().unwrap().to_string_lossy().into_owned();
        assert_eq!(files, vec![format!("{top}/b.txt"), format!("{top}/sub/a.txt")]);
        assert_eq!(unique_path(&dir.join("b.txt")), dir.join("b (1).txt"));
        std::fs::remove_dir_all(dir).ok();
    }
}
