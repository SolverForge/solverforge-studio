//! Download a bounded snapshot. Walk from directory handles, never following
//! links or invoking tar on a directory that Pi can change under our feet.
use super::*;
use rustix::fs::{Dir, Mode, OFlags, open, openat};
use std::{fs, io::Read, os::unix::fs::MetadataExt};

const READ: OFlags = OFlags::RDONLY
    .union(OFlags::CLOEXEC)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::NONBLOCK);

struct Budget {
    entries: usize,
    bytes: u64,
}

fn copy_tree(folder: &fs::File, dest: &Path, budget: &mut Budget, depth: usize) -> io::Result<()> {
    if depth > 20 {
        return Err(io::Error::other("Project tree exceeds 20 levels"));
    }
    fs::create_dir(dest)?;
    for item in Dir::read_from(folder)? {
        let entry = item?;
        let name = entry.file_name().to_str().map_err(io::Error::other)?;
        if name.starts_with('.') || matches!(name, "target" | "node_modules") {
            continue;
        }
        budget.entries = budget
            .entries
            .checked_sub(1)
            .ok_or_else(|| io::Error::other("Project exceeds 1024 entries"))?;
        let out = dest.join(transfer::relative(name)?);
        let file = fs::File::from(openat(folder, name, READ, Mode::empty())?);
        let meta = file.metadata()?;
        if meta.is_dir() {
            copy_tree(&file, &out, budget, depth + 1)?;
        } else if meta.is_file() && meta.nlink() == 1 {
            let mut writer = fs::File::create_new(out)?;
            let n = io::copy(&mut file.take(budget.bytes + 1), &mut writer)?;
            budget.bytes = budget
                .bytes
                .checked_sub(n)
                .ok_or_else(|| io::Error::other("Project exceeds 10 MiB"))?;
        } else {
            return Err(io::Error::other("Only ordinary files can be downloaded"));
        }
    }
    Ok(())
}

pub(super) fn project(data: &Path, name: &str) -> io::Result<Value> {
    let path = project_path(data, name, false)?;
    let root = data.join("projects");
    let mut folder = open(&root, READ | OFlags::DIRECTORY, Mode::empty())?;
    for part in path
        .strip_prefix(root)
        .map_err(io::Error::other)?
        .components()
    {
        folder = openat(
            &folder,
            part.as_os_str(),
            READ | OFlags::DIRECTORY,
            Mode::empty(),
        )?;
    }
    let stage = tempfile::tempdir()?;
    copy_tree(
        &folder.into(),
        &stage.path().join("project"),
        &mut Budget {
            entries: 1024,
            bytes: 10 * 1024 * 1024,
        },
        1,
    )?;
    let file = transfer::archive(stage.path(), "project", "project.tar")?;
    Ok(json!({"ok":true,"path":"project.tar","download":STANDARD.encode(fs::read(file)?)}))
}

#[test]
fn a_copy_never_packages_links_or_sibling_projects() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().canonicalize().unwrap();
    let folder = project_path(&data, "copy", true).unwrap();
    let name = folder.to_str().unwrap();
    fs::write(folder.join("plan.json"), b"{}").unwrap();
    assert!(project(&data, name).is_ok());
    assert!(project(&data, folder.parent().unwrap().to_str().unwrap()).is_err());
    std::os::unix::fs::symlink(&data, folder.join("link")).unwrap();
    assert!(project(&data, name).is_err());
    fs::remove_file(folder.join("link")).unwrap();
    fs::hard_link(folder.join("plan.json"), folder.join("copy.json")).unwrap();
    assert!(project(&data, name).is_err());
}
