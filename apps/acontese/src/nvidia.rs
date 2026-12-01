//! Os arquivos oficiais do NVIDIA Streamline v2.14.16 (DLSS e frame gen): os 8 têm de existir e ter assinatura
//! Authenticode válida da "NVIDIA Corporation". O motor confere de novo a do `sl.interposer.dll` e só carrega daquela
//! pasta e do System32, sem atualização pela internet.

use std::os::windows::ffi::OsStrExt;
use std::path::Path;

pub const DLLS: [&str; 8] = [
    "sl.interposer.dll",
    "sl.common.dll",
    "sl.dlss.dll",
    "sl.dlss_g.dll",
    "sl.reflex.dll",
    "sl.pcl.dll",
    "nvngx_dlss.dll",
    "nvngx_dlssg.dll",
];

/// Quem assina os arquivos aceitos.
const SIGNER: &str = "NVIDIA Corporation";

pub const D3D12_DLLS: [&str; 2] = ["d3d12core.dll", "d3d12sdklayers.dll"];
const MICROSOFT_SIGNERS: [&str; 2] = ["Microsoft Corporation", "Microsoft Windows"];

/// `Ok` se as 8 DLLs estão em `dir`, todas assinadas pela NVIDIA; senão, o motivo.
pub fn check(dir: &Path) -> Result<(), String> {
    for name in DLLS {
        let path = dir.join(name);
        if !path.is_file() {
            return Err(format!("falta {name}"));
        }
        let who = signer(&path)?;
        if who != SIGNER {
            return Err(format!("{name} assinado por \"{who}\", não pela NVIDIA"));
        }
    }
    Ok(())
}

/// `Ok` se `dir` contém o `D3D12Core.dll` oficial e todas as DLLs presentes são do Agility SDK assinadas pela Microsoft.
pub fn check_d3d12(dir: &Path) -> Result<(), String> {
    if !dir.is_dir() {
        return Err("falta a pasta D3D12".to_owned());
    }
    if !dir.join("D3D12Core.dll").is_file() {
        return Err("falta D3D12Core.dll".to_owned());
    }
    let entries = std::fs::read_dir(dir).map_err(|e| format!("não deu para ler {}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        if path.is_dir() {
            return Err(format!("subpasta não permitida em D3D12: {}", entry.file_name().to_string_lossy()));
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        let lower = name.to_ascii_lowercase();
        if lower.ends_with(".dll") {
            if !D3D12_DLLS.contains(&lower.as_str()) {
                return Err(format!("DLL não permitida em D3D12: {name}"));
            }
            let who = signer(&path)?;
            if !MICROSOFT_SIGNERS.contains(&who.as_str()) {
                return Err(format!("{name} assinado por \"{who}\", não pela Microsoft"));
            }
        } else if !lower.ends_with(".txt") {
            return Err(format!("arquivo inesperado em D3D12: {name}"));
        }
    }
    Ok(())
}

/// O nome de quem assinou `path`, se a assinatura é válida (sem consulta de revogação pela internet).
pub(crate) fn signer(path: &Path) -> Result<String, String> {
    use windows_sys::Win32::Security::Cryptography::{CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW};
    use windows_sys::Win32::Security::WinTrust::*;
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut info = WINTRUST_FILE_INFO {
        cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
        pcwszFilePath: file.as_ptr(),
        hFile: std::ptr::null_mut(),
        pgKnownSubject: std::ptr::null_mut(),
    };
    let mut data = WINTRUST_DATA {
        cbStruct: size_of::<WINTRUST_DATA>() as u32,
        dwUIChoice: WTD_UI_NONE,
        fdwRevocationChecks: WTD_REVOKE_NONE,
        dwUnionChoice: WTD_CHOICE_FILE,
        Anonymous: WINTRUST_DATA_0 { pFile: &mut info },
        dwStateAction: WTD_STATEACTION_VERIFY,
        dwProvFlags: WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE,
        ..Default::default()
    };
    let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
    // SAFETY: estruturas preenchidas que vivem durante as duas chamadas; a segunda fecha o estado aberto pela primeira.
    let code = unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, (&raw mut data).cast()) };
    let mut name = String::new();
    if code == 0 {
        // SAFETY: o estado da verificação continua aberto até o WTD_STATEACTION_CLOSE abaixo.
        unsafe {
            let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
            if !provider.is_null() {
                let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
                if !signer.is_null() && (*signer).csCertChain > 0 && !(*signer).pasCertChain.is_null() {
                    let cert = (*(*signer).pasCertChain).pCert;
                    let mut buf = [0u16; 256];
                    let n = CertGetNameStringW(cert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, std::ptr::null(), buf.as_mut_ptr(), buf.len() as u32);
                    if n > 1 {
                        name = String::from_utf16_lossy(&buf[..n as usize - 1]);
                    }
                }
            }
        }
    }
    data.dwStateAction = WTD_STATEACTION_CLOSE;
    // SAFETY: como acima.
    unsafe { WinVerifyTrust(std::ptr::null_mut(), &mut action, (&raw mut data).cast()) };
    if code != 0 {
        return Err(format!("{} sem assinatura válida ({:#x})", path.display(), code as u32));
    }
    Ok(name)
}
