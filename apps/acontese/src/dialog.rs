//! As janelas do Windows para escolher uma pasta (a do jogo do usuário) ou um arquivo (o motor, a capa).

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{FILEOPENDIALOGOPTIONS, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, SIGDN_FILESYSPATH};
use windows::core::{HSTRING, PCWSTR};

/// Mostra o diálogo e volta o caminho escolhido, ou `None` se o usuário cancelou.
fn escolher(owner: isize, title: &str, extra: FILEOPENDIALOGOPTIONS, filtro: Option<(&str, &str)>) -> Option<String> {
    // SAFETY: COM na thread da janela (uma 2ª chamada só devolve S_FALSE); os textos do filtro vivem até o fim da
    // chamada; o texto do caminho é liberado com CoTaskMemFree depois de copiado.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let options = dialog.GetOptions().ok()?;
        dialog.SetOptions(options | FOS_FORCEFILESYSTEM | extra).ok()?;
        dialog.SetTitle(&HSTRING::from(title)).ok()?;
        let textos = filtro.map(|(nome, padrao)| (HSTRING::from(nome), HSTRING::from(padrao)));
        if let Some((nome, padrao)) = &textos {
            let spec = [COMDLG_FILTERSPEC { pszName: PCWSTR(nome.as_ptr()), pszSpec: PCWSTR(padrao.as_ptr()) }];
            dialog.SetFileTypes(&spec).ok()?;
        }
        dialog.Show(Some(HWND(owner as *mut _))).ok()?;
        let item = dialog.GetResult().ok()?;
        let name = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = name.to_string().ok();
        CoTaskMemFree(Some(name.0 as *const _));
        path
    }
}

/// A pasta escolhida, ou `None` se o usuário cancelou. `owner`: a janela do launcher.
pub fn pick_folder(owner: isize, title: &str) -> Option<String> {
    escolher(owner, title, FOS_PICKFOLDERS, None)
}

/// Um arquivo do tipo `padrao` (ex.: `*.exe`), ou `None` se o usuário cancelou.
pub fn pick_file(owner: isize, title: &str, nome: &str, padrao: &str) -> Option<String> {
    escolher(owner, title, FOS_FILEMUSTEXIST, Some((nome, padrao)))
}
