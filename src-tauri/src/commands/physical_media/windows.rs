//! Resolve mounted folders as well as drive letters before opening an output.
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use windows_sys::Win32::Storage::FileSystem::{
    GetVolumeNameForVolumeMountPointW, GetVolumePathNameW, IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
};
use windows_sys::Win32::System::{Ioctl::VOLUME_DISK_EXTENTS, IO::DeviceIoControl};

fn volume_disk(dir: &Path) -> io::Result<u32> {
    let path: Vec<u16> = dir
        .canonicalize()?
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    let mut mount = vec![0u16; 32768];
    let mut volume = [0u16; 64];
    // SAFETY: the input is NUL terminated and both capacities count UTF-16 units.
    unsafe {
        if GetVolumePathNameW(path.as_ptr(), mount.as_mut_ptr(), mount.len() as u32) == 0
            || GetVolumeNameForVolumeMountPointW(
                mount.as_ptr(),
                volume.as_mut_ptr(),
                volume.len() as u32,
            ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    let name = volume.split(|&unit| unit == 0).next().unwrap_or_default();
    let name = name
        .strip_suffix(&[u16::from(b'\\')])
        .ok_or(io::ErrorKind::InvalidData)?;
    let file = OpenOptions::new()
        .access_mode(0)
        .open(OsString::from_wide(name))?;
    let mut returned = 0;
    // SAFETY: zero is valid for the integer fields. The fixed-size structure
    // holds one extent. Fail closed when Windows needs a larger buffer.
    let mut data: VOLUME_DISK_EXTENTS = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of_val(&data) as u32;
    let ok = unsafe {
        DeviceIoControl(
            file.as_raw_handle(),
            IOCTL_VOLUME_GET_VOLUME_DISK_EXTENTS,
            std::ptr::null(),
            0,
            std::ptr::addr_of_mut!(data).cast(),
            size,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 {
        return Err(io::Error::last_os_error());
    }
    if returned != size || data.NumberOfDiskExtents != 1 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(data.Extents[0].DiskNumber)
}

pub(super) fn check_destination(source: &str, output: &str) -> Result<(), String> {
    let index = source
        .to_ascii_lowercase()
        .strip_prefix(r"\\.\physicaldrive")
        .and_then(|s| s.parse::<u32>().ok())
        .ok_or("Invalid physical drive path")?;
    let parent = Path::new(output)
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let system =
        std::env::var_os("SystemRoot").ok_or("Cannot identify the Windows system volume")?;
    for dir in [parent, Path::new(&system)] {
        let disk = volume_disk(dir).map_err(|err| {
            format!(
                "Cannot identify the backing disk for {}: {err}",
                dir.display()
            )
        })?;
        if disk == index {
            return Err("Source device contains the destination or the running system. Select a separate disk.".into());
        }
    }
    Ok(())
}
