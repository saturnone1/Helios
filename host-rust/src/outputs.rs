// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 saturnone1 and contributors. Modifications to LizardByte/Sunshine (GPL-3.0).
//! Read active DXGI output names and color spaces for an application-owned window.
use std::io;
use windows::{Win32::Graphics::Dxgi::*, core::Interface};
use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromWindow};

/// A current Windows output. The monitor handle is scoped to the current desktop layout.
pub struct Output {
    pub name: String,
    pub id: String,
    monitor: usize,
    sdr: bool,
}
/// Read active outputs without acquiring a display surface or changing the topology.
pub fn active() -> io::Result<Vec<Output>> {
    let mut list = Vec::new();
    let ids = legacy_ids()?;
    unsafe {
        let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(io::Error::other)?;
        for a in 0.. {
            let adapter = match factory.EnumAdapters1(a) {
                Ok(v) => v,
                Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                Err(e) => return Err(io::Error::other(e)),
            };
            for o in 0.. {
                let output = match adapter.EnumOutputs(o) {
                    Ok(v) => v,
                    Err(e) if e.code() == DXGI_ERROR_NOT_FOUND => break,
                    Err(e) => return Err(io::Error::other(e)),
                };
                let desc = output.GetDesc().map_err(io::Error::other)?;
                if !desc.AttachedToDesktop.as_bool() {
                    continue;
                }
                let len = desc
                    .DeviceName
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(desc.DeviceName.len());
                let sdr = output
                    .cast::<IDXGIOutput6>()
                    .and_then(|o| o.GetDesc1())
                    .is_ok_and(|d| d.ColorSpace == Common::DXGI_COLOR_SPACE_RGB_FULL_G22_NONE_P709);
                let name = String::from_utf16_lossy(&desc.DeviceName[..len]);
                // Cloned paths can share a Windows desktop source.
                for id in ids.get(&name).into_iter().flatten() {
                    list.push(Output {
                        name: name.clone(),
                        id: id.clone(),
                        monitor: desc.Monitor.0 as usize,
                        sdr,
                    });
                }
            }
        }
    }
    Ok(list)
}
/// Resolve the owned window at launch, and periodically while output-specific options are active.
pub fn check(window: usize, name: &str, fp16: bool) -> io::Result<()> {
    let monitor = unsafe { MonitorFromWindow(window as _, MONITOR_DEFAULTTONULL) } as usize;
    if monitor != 0
        && active()?.iter().any(|o| {
            o.monitor == monitor
                && (name.is_empty() || o.id.eq_ignore_ascii_case(name))
                && (!fp16 || o.sdr)
        })
    {
        return Ok(());
    }
    Err(io::Error::other(
        "Application window is outside its selected output or the output does not support the requested SDR route.",
    ))
}

/// Hash the legacy nil UUID namespace and the native monitor identity bytes using UUID v5.
fn legacy_uuid(data: &[u8]) -> String {
    let mut hash = openssl::sha::Sha1::new();
    hash.update(&[0; 16]);
    hash.update(data);
    let mut bytes = hash.finish();
    bytes[6] = (bytes[6] & 15) | 0x50;
    bytes[8] = (bytes[8] & 63) | 0x80;
    let hex = hex::encode(&bytes[..16]);
    format!(
        "{{{}-{}-{}-{}-{}}}",
        &hex[..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..]
    )
}
/// Collect only the bytes used by libdisplaydevice for the instance-plus-EDID identifier.
fn stable_bytes(mut edid: Vec<u8>, instance: &[u16]) -> Option<Vec<u8>> {
    let mut splits = instance
        .iter()
        .enumerate()
        .filter_map(|(i, &v)| (v == u16::from(b'&')).then_some(i));
    let start = splits.nth(1)?;
    let end = splits.next()?;
    for c in instance[..start].iter().chain(&instance[end..]) {
        edid.extend(c.to_le_bytes());
    }
    Some(edid)
}
/// Read EDID from the specified monitor's device key with query-only access.
fn identity_bytes(path: &str) -> Option<Vec<u8>> {
    use windows_sys::Win32::{Devices::DeviceAndDriverInstallation::*, System::Registry::*};
    let (instance, _) = path.strip_prefix(r"\\?\")?.rsplit_once("#{")?;
    let id: Vec<u16> = instance
        .replace('#', "\\")
        .encode_utf16()
        .chain([0])
        .collect();
    unsafe {
        let set = SetupDiCreateDeviceInfoList(std::ptr::null(), std::ptr::null_mut());
        if set == -1 {
            return None;
        }
        let result = (|| {
            let mut device = SP_DEVINFO_DATA {
                cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as _,
                ..Default::default()
            };
            if SetupDiOpenDeviceInfoW(set, id.as_ptr(), std::ptr::null_mut(), 0, &mut device) == 0 {
                return None;
            }
            let mut original = [0u16; 512];
            let mut n = 0;
            if SetupDiGetDeviceInstanceIdW(
                set,
                &device,
                original.as_mut_ptr(),
                original.len() as _,
                &mut n,
            ) == 0
            {
                return None;
            }
            let key = SetupDiOpenDevRegKey(
                set,
                &device,
                DICS_FLAG_GLOBAL,
                0,
                DIREG_DEV,
                KEY_QUERY_VALUE,
            );
            if key as isize == -1 {
                return None;
            }
            let mut edid = vec![0; 32768];
            let mut length = edid.len() as u32;
            let status = RegGetValueW(
                key,
                std::ptr::null(),
                windows_sys::w!("EDID"),
                RRF_RT_REG_BINARY,
                std::ptr::null_mut(),
                edid.as_mut_ptr().cast(),
                &mut length,
            );
            RegCloseKey(key);
            if status != 0 || length == 0 {
                return None;
            }
            edid.truncate(length as usize);
            stable_bytes(edid, original.get(..n as usize)?)
        })();
        SetupDiDestroyDeviceInfoList(set);
        result
    }
}
/// Map active display source names to the identifiers computed by the legacy Windows API layer.
fn legacy_ids() -> io::Result<std::collections::BTreeMap<String, Vec<String>>> {
    use windows_sys::Win32::Devices::Display::*;
    use windows_sys::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    let text = |w: &[u16]| {
        String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())])
    };
    for _ in 0..3 {
        let (mut paths, mut modes) = (0, 0);
        let status =
            unsafe { GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths, &mut modes) };
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as _));
        }
        let mut pp = vec![DISPLAYCONFIG_PATH_INFO::default(); paths as usize];
        let mut mm = vec![DISPLAYCONFIG_MODE_INFO::default(); modes as usize];
        let status = unsafe {
            QueryDisplayConfig(
                QDC_ONLY_ACTIVE_PATHS,
                &mut paths,
                pp.as_mut_ptr(),
                &mut modes,
                mm.as_mut_ptr(),
                std::ptr::null_mut(),
            )
        };
        if status == ERROR_INSUFFICIENT_BUFFER {
            continue;
        }
        if status != 0 {
            return Err(io::Error::from_raw_os_error(status as _));
        }
        let mut map = std::collections::BTreeMap::<_, Vec<_>>::new();
        for p in &pp[..paths as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: std::mem::size_of_val(&source) as _,
                adapterId: p.sourceInfo.adapterId,
                id: p.sourceInfo.id,
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME::default();
            target.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                size: std::mem::size_of_val(&target) as _,
                adapterId: p.targetInfo.adapterId,
                id: p.targetInfo.id,
            };
            if unsafe { DisplayConfigGetDeviceInfo(&mut source.header) } != 0
                || unsafe { DisplayConfigGetDeviceInfo(&mut target.header) } != 0
            {
                continue;
            }
            let path = text(&target.monitorDevicePath);
            if path.is_empty() {
                continue;
            }
            let bytes = identity_bytes(&path)
                .unwrap_or_else(|| path.encode_utf16().flat_map(u16::to_le_bytes).collect());
            map.entry(text(&source.viewGdiDeviceName))
                .or_default()
                .push(legacy_uuid(&bytes));
        }
        return Ok(map);
    }
    Err(io::Error::other(
        "Display layout changed during enumeration.",
    ))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn legacy_identifier_excludes_driver_counter_and_preserves_native_terminator() {
        let a: Vec<_> = "DISPLAY\\TEST\\5&1234&0&UID5"
            .encode_utf16()
            .chain([0])
            .collect();
        let b: Vec<_> = "DISPLAY\\TEST\\5&1234&8&UID5"
            .encode_utf16()
            .chain([0])
            .collect();
        assert_eq!(stable_bytes(vec![1], &a), stable_bytes(vec![1], &b));
        assert!(stable_bytes(vec![], &[1, 2, 3]).is_none());
        assert_eq!(legacy_uuid(b""), "{e129f27c-5103-5c5c-844b-cdf0a15e160d}");
    }
}
