// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Handle-pinned, non-recursive operator grants. Network names are single components.
#[cfg(windows)]
use std::os::windows::{
    ffi::OsStrExt,
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
#[cfg(target_os = "linux")]
use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
use std::{
    fs::{File, OpenOptions},
    io,
    path::{Component, Path, PathBuf},
};

/// Open a single child of an existing Windows directory handle without following reparse points.
#[cfg(windows)]
fn child(
    parent: &File,
    name: &std::ffi::OsStr,
    access: u32,
    share: u32,
    disposition: u32,
    options: u32,
) -> io::Result<File> {
    use std::os::windows::io::FromRawHandle;
    use windows_sys::{
        Wdk::{Foundation::OBJECT_ATTRIBUTES, Storage::FileSystem::*},
        Win32::{Foundation::*, System::IO::IO_STATUS_BLOCK},
    };
    let mut wide: Vec<u16> = name.encode_wide().collect();
    let length = u16::try_from(wide.len() * 2).map_err(io::Error::other)?;
    let mut text = UNICODE_STRING {
        Length: length,
        MaximumLength: length,
        Buffer: wide.as_mut_ptr(),
    };
    let attrs = OBJECT_ATTRIBUTES {
        Length: std::mem::size_of::<OBJECT_ATTRIBUTES>() as u32,
        RootDirectory: parent.as_raw_handle(),
        ObjectName: &mut text,
        Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
        ..Default::default()
    };
    let mut handle = std::ptr::null_mut();
    let mut result = IO_STATUS_BLOCK::default();
    // Synchronous handles keep the request and its counted name in this call's lifetime.
    unsafe {
        let status = NtCreateFile(
            &mut handle,
            access | 0x100000,
            &attrs,
            &mut result,
            std::ptr::null(),
            0,
            share,
            disposition,
            options | FILE_SYNCHRONOUS_IO_NONALERT | FILE_OPEN_REPARSE_POINT,
            std::ptr::null(),
            0,
        );
        if status < 0 {
            return Err(io::Error::from_raw_os_error(
                RtlNtStatusToDosError(status) as i32
            ));
        }
        Ok(File::from_raw_handle(handle))
    }
}
/// Pin every Windows ancestor against rename. Linux traverses relative to opened directory descriptors.
pub struct Directory {
    #[cfg(target_os = "linux")]
    path: PathBuf,
    pins: Vec<File>,
}
impl Directory {
    /// Accept only absolute paths without parent components, mount aliases or symbolic links.
    pub fn open(path: &Path) -> io::Result<Self> {
        if !path.is_absolute() {
            return Err(io::Error::other("absolute grant required"));
        }
        let mut pathbuf = PathBuf::new();
        let mut pins = Vec::new();
        for part in path.components() {
            match part {
                Component::Prefix(p) => {
                    if !matches!(p.kind(), std::path::Prefix::Disk(_)) {
                        return Err(io::Error::other("local disk required"));
                    }
                    pathbuf.push(part);
                    continue;
                }
                Component::RootDir | Component::Normal(_) => pathbuf.push(part),
                _ => return Err(io::Error::other("invalid path")),
            }
            let mut options = OpenOptions::new();
            options.read(true);
            #[cfg(windows)]
            options.share_mode(3).custom_flags(0x02000000 | 0x00200000);
            #[cfg(target_os = "linux")]
            options.custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW);
            #[cfg(windows)]
            let f = if let Component::Normal(name) = part {
                child(pins.last().unwrap(), name, 0x80000000, 3, 1, 1)?
            } else {
                options.open(&pathbuf)?
            };
            #[cfg(target_os = "linux")]
            let f = options.open(&pathbuf)?;
            let meta = f.metadata()?;
            #[cfg(windows)]
            if meta.file_attributes() & 0x400 != 0 {
                return Err(io::Error::other("reparse point"));
            }
            if !meta.is_dir() {
                return Err(io::Error::other("not directory"));
            }
            #[cfg(target_os = "linux")]
            {
                pathbuf = PathBuf::from(format!("/proc/self/fd/{}", f.as_raw_fd()));
                pins.clear();
            }
            pins.push(f);
        }
        Ok(Self {
            #[cfg(target_os = "linux")]
            path: pathbuf,
            pins,
        })
    }
    /// Pin a regular source file, denying reparse traversal and Windows writers.
    pub fn source(path: &Path, removable: bool) -> io::Result<File> {
        let root = Self::open(path.parent().ok_or(io::Error::other("missing parent"))?)?;
        let name = path.file_name().ok_or(io::Error::other("missing name"))?;
        #[cfg(windows)]
        let file = child(
            root.pins.last().unwrap(),
            name,
            0x80000000 | if removable { 0x10000 } else { 0 },
            1,
            1,
            64,
        )?;
        #[cfg(target_os = "linux")]
        let file = {
            if removable {
                return Err(io::Error::other("move unsupported"));
            }
            OpenOptions::new()
                .read(true)
                .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
                .open(root.path.join(name))?
        };
        let meta = file.metadata()?;
        #[cfg(windows)]
        if meta.file_attributes() & 0x400 != 0 {
            return Err(io::Error::other("reparse point"));
        }
        if !meta.is_file() {
            return Err(io::Error::other("not regular"));
        }
        Ok(file)
    }
    /// Open exclusive staging. Linux leaves the inode unnamed until publication.
    pub fn stage(&self) -> io::Result<Stage> {
        #[cfg(target_os = "linux")]
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .custom_flags(libc::O_TMPFILE)
            .mode(0o600)
            .open(self.path.join("."))?;
        #[cfg(windows)]
        let file = {
            let mut random = [0; 16];
            openssl::rand::rand_bytes(&mut random)?;
            let name = format!(".sunshine-{}.part", hex::encode(random));
            child(
                self.pins.last().unwrap(),
                std::ffi::OsStr::new(&name),
                0xC0010000,
                0,
                2,
                64,
            )?
        };
        let stage = Stage {
            file,
            published: false,
        };
        #[cfg(windows)]
        set_disposition(&stage.file, true)?;
        Ok(stage)
    }
    /// Publish without replacing an existing directory entry.
    pub fn publish(&self, stage: &mut Stage, name: &str) -> io::Result<()> {
        stage.file.sync_all()?;
        #[cfg(target_os = "linux")]
        {
            use std::ffi::CString;
            let source = CString::new(format!("/proc/self/fd/{}", stage.file.as_raw_fd())).unwrap();
            let dest = CString::new(name)?;
            let dir = self.pins.last().unwrap();
            if unsafe {
                libc::linkat(
                    libc::AT_FDCWD,
                    source.as_ptr(),
                    dir.as_raw_fd(),
                    dest.as_ptr(),
                    libc::AT_SYMLINK_FOLLOW,
                )
            } != 0
            {
                return Err(io::Error::last_os_error());
            }
            stage.published = true;
            dir.sync_all()?;
        }
        #[cfg(windows)]
        {
            use windows_sys::Wdk::Storage::FileSystem::{
                FILE_RENAME_INFORMATION, FileRenameInformation, NtSetInformationFile,
            };
            use windows_sys::Win32::{
                Foundation::RtlNtStatusToDosError, System::IO::IO_STATUS_BLOCK,
            };
            let wide: Vec<u16> = std::ffi::OsStr::new(name).encode_wide().collect();
            let len = std::mem::size_of::<FILE_RENAME_INFORMATION>() + 2 * wide.len();
            let mut data = vec![0usize; len.div_ceil(std::mem::size_of::<usize>())];
            let info = data.as_mut_ptr().cast::<FILE_RENAME_INFORMATION>();
            // The zeroed flags request no replacement; storage is aligned and includes the complete UTF-16 tail.
            unsafe {
                (*info).RootDirectory = self.pins.last().unwrap().as_raw_handle();
                (*info).FileNameLength = (wide.len() * 2) as u32;
                std::ptr::copy_nonoverlapping(
                    wide.as_ptr(),
                    std::ptr::addr_of_mut!((*info).FileName).cast::<u16>(),
                    wide.len(),
                );
                let mut result = IO_STATUS_BLOCK::default();
                set_disposition(&stage.file, false)?;
                let status = NtSetInformationFile(
                    stage.file.as_raw_handle(),
                    &mut result,
                    info.cast(),
                    len as u32,
                    FileRenameInformation,
                );
                if status < 0 {
                    set_disposition(&stage.file, true)?;
                    return Err(io::Error::from_raw_os_error(
                        RtlNtStatusToDosError(status) as i32
                    ));
                }
            }
            stage.published = true;
            stage.file.sync_all()?;
            debug_assert!(!self.pins.is_empty());
        }
        Ok(())
    }
}
/// Open staging handles never follow a replaceable path for publication or cleanup.
pub struct Stage {
    pub file: File,
    pub published: bool,
}
#[cfg(windows)]
pub fn dispose(file: &File) -> io::Result<()> {
    set_disposition(file, true)
}
#[cfg(windows)]
fn set_disposition(file: &File, delete: bool) -> io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::*;
    let info = FILE_DISPOSITION_INFO { DeleteFile: delete };
    if unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            (&raw const info).cast(),
            std::mem::size_of_val(&info) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
impl Drop for Stage {
    fn drop(&mut self) {
        #[cfg(windows)]
        if !self.published {
            let _ = dispose(&self.file);
        }
    }
}
