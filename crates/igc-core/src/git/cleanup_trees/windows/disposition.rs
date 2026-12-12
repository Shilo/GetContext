//! The deletion set comes only from the approved inventories. A directory
//! listing can veto the operation but can never add an entry to that set.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::io::{Read, Seek};

#[derive(PartialEq)]
pub(in crate::git::cleanup_trees) enum Step<'a> {
    Reopen,
    Prepared,
    BeforeDisposition(&'a Path),
    Removed(&'a Path),
}

struct Staged<'a> {
    root: &'a Path,
    inventory: &'a Inventory,
    handles: BTreeMap<PathBuf, File>,
    children: BTreeMap<PathBuf, BTreeSet<OsString>>,
}

impl<'a> Staged<'a> {
    fn open(root: &'a Path, inventory: &'a Inventory) -> Result<Self> {
        let mut pins = Vec::new();
        ntfs::pin(root.parent().ok_or(CHANGED)?, &mut pins)?;
        let mut staged = Self {
            root,
            inventory,
            handles: BTreeMap::new(),
            children: BTreeMap::new(),
        };
        // Component order opens each parent before its children.
        for (path, (expected, _)) in &inventory.0 {
            let (parent, name) = if let Some(parent) = path.parent() {
                ntfs::normalize(&root.join(path))?;
                staged
                    .children
                    .get_mut(parent)
                    .ok_or(CHANGED)?
                    .insert(path.file_name().ok_or(CHANGED)?.to_owned());
                (staged.handles.get(parent).ok_or(CHANGED)?, path.as_path())
            } else {
                (pins.last().ok_or(CHANGED)?, root)
            };
            let file = ntfs::exclusive(parent, name, expected.dir)?;
            if &ntfs::stamp(&file, expected.dir)? != expected {
                return Err(CHANGED.into());
            }
            if expected.dir {
                staged.children.insert(path.clone(), BTreeSet::new());
            }
            staged.handles.insert(path.clone(), file);
        }
        Ok(staged)
    }

    fn verify(&self, path: &Path) -> Result<()> {
        let (expected, digest) = self.inventory.0.get(path).ok_or(CHANGED)?;
        let mut file = self.handles.get(path).ok_or(CHANGED)?;
        let stamp = ntfs::stamp(file, expected.dir)?;
        if expected.dir {
            // Removing a verified child updates its parent's timestamp.
            if stamp.id != expected.id {
                return Err(CHANGED.into());
            }
            ntfs::listing(file, self.children.get(path).ok_or(CHANGED)?)?;
        } else {
            if &stamp != expected {
                return Err(CHANGED.into());
            }
            file.rewind().map_err(|_| CHANGED)?;
            let mut hash = Sha256::new();
            let mut size = 0;
            let mut buffer = [0u8; 16384];
            let mut reader = file.take(expected.bytes + 1);
            loop {
                let n = reader.read(&mut buffer).map_err(|_| CHANGED)?;
                if n == 0 {
                    break;
                }
                size += n as u64;
                hash.update(&buffer[..n]);
            }
            if size != expected.bytes || <[u8; 32]>::from(hash.finalize()) != *digest {
                return Err(CHANGED.into());
            }
        }
        Ok(())
    }

    fn verify_all(&self) -> Result<()> {
        for path in self.handles.keys() {
            self.verify(path)?;
        }
        Ok(())
    }

    fn dispose(
        &mut self,
        path: &Path,
        count: &mut usize,
        observe: &mut impl FnMut(Step),
    ) -> Result<()> {
        self.verify(path)?;
        if self
            .children
            .get(path)
            .is_some_and(|names| !names.is_empty())
        {
            return Err(CHANGED.into());
        }
        let full = if path.as_os_str().is_empty() {
            self.root.to_owned()
        } else {
            self.root.join(path)
        };
        observe(Step::BeforeDisposition(&full));
        ntfs::dispose(
            self.handles.remove(path).ok_or(CHANGED)?,
            &self.inventory.0[path].0,
        )?;
        *count += 1;
        observe(Step::Removed(&full));
        if !absent(&full) {
            return Err(CHANGED.into());
        }
        if let Some(parent) = path.parent() {
            self.children
                .get_mut(parent)
                .ok_or(CHANGED)?
                .remove(path.file_name().ok_or(CHANGED)?);
        }
        Ok(())
    }
}

pub(super) fn remove(
    proof: &Proof,
    original: &Path,
    count: &mut usize,
    observe: &mut impl FnMut(Step),
) -> Result<()> {
    let common = proof.root.join(".git");
    let reference = branch(&proof.registration)?;
    let base = format!("refs/heads/{}", proof.base);
    let root = Path::new("");
    let pointer = Path::new(".git");
    observe(Step::Reopen);
    let mut admin = Staged::open(&proof.admin, &proof.metadata)?;
    let mut checkout = Staged::open(original, &proof.checkout)?;
    checkout.verify_all()?;
    admin.verify_all()?;
    observe(Step::Prepared);
    idle(&common, reference, &base)?;
    // A new admin lock or extra file must stop cleanup before touching
    // the pointers. The linked checkout remains registered during this pass.
    admin.verify(root)?;
    checkout.verify(root)?;
    for path in proof.checkout.0.keys().rev() {
        if path != root && path != pointer {
            admin.verify(root)?;
            checkout.dispose(path, count, observe)?;
        }
    }
    idle(&common, reference, &base)?;
    admin.verify_all()?;
    checkout.verify(root)?;
    checkout.dispose(pointer, count, observe)?;
    checkout.dispose(root, count, observe)?;

    // Only after the checkout has gone, remove the exact known metadata.
    // Keep both path pointers and HEAD until the other metadata is gone.
    let last = [
        Path::new("commondir"),
        Path::new("gitdir"),
        Path::new("HEAD"),
        root,
    ];
    for path in proof
        .metadata
        .0
        .keys()
        .rev()
        .filter(|p| !last.contains(&p.as_path()))
        .map(PathBuf::as_path)
        .chain(last)
    {
        idle(&common, reference, &base)?;
        if !absent(original) {
            return Err(CHANGED.into());
        }
        admin.verify(root)?;
        admin.dispose(path, count, observe)?;
    }
    Ok(())
}
