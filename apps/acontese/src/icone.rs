//! O ícone com o "VI" da cópia do usuário e os atalhos. O emblema é recortado, em tempo de execução, da tela de abertura
//! do pacote do Xbox (`xbs_splash.png`) na pasta do jogo dele e gravado em `acontese\icone-vi.ico`, na pasta do launcher;
//! nunca vai no launcher nem no repositório. É o ícone da janela (barra de tarefas) e dos atalhos. O ícone do .exe é a
//! marca original (`assets/acontese.ico`, `build.rs`).

use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{E_FAIL, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatPng, GUID_WICPixelFormat32bppBGRA, IWICFormatConverter, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeMedianCut,
    WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile};
use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink};
use windows::core::{GUID, HSTRING, Interface};

use crate::config;

/// Os tamanhos do ícone (o Windows escolhe o mais perto do que precisa).
const TAMANHOS: [u32; 6] = [256, 64, 48, 32, 24, 16];

const NOME_DO_ATALHO: &str = "AconteseNvidia.lnk";

fn texto(p: &Path) -> HSTRING {
    HSTRING::from(p.to_string_lossy().as_ref())
}

fn modificado(p: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// O `.ico` com o VI da cópia em `pasta_do_jogo`, feito agora se ainda não existe ou se a arte mudou. `None`: sem a
/// arte na pasta.
pub fn do_jogo(pasta_do_jogo: &str) -> Option<PathBuf> {
    if pasta_do_jogo.is_empty() {
        return None;
    }
    let arte = Path::new(pasta_do_jogo).join("xbs_splash.png");
    let arte_em = modificado(&arte)?;
    let destino = config::nossa().join("icone-vi.ico");
    if modificado(&destino).is_some_and(|feito| feito >= arte_em) {
        return Some(destino);
    }
    gerar(&arte, &destino).ok()?;
    Some(destino)
}

fn falhou() -> windows::core::Error {
    windows::core::Error::from(E_FAIL)
}

fn gerar(arte: &Path, destino: &Path) -> windows::core::Result<()> {
    // A pasta antes de tudo: cada tamanho passa por um PNG gravado ao lado do destino (`png`), e numa instalação nova a
    // pasta `acontese` ainda não existe.
    if let Some(p) = destino.parent() {
        std::fs::create_dir_all(p).map_err(|_| falhou())?;
    }
    // SAFETY: WIC com objetos nossos; COM iniciado na thread de quem chama.
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let quadro =
            wic.CreateDecoderFromFilename(&texto(arte), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0u32, 0u32);
        quadro.GetSize(&mut w, &mut h)?;
        // O emblema VI fica no centro da tela de abertura: um quadrado de 62% da altura, centrado em 47,7% x 54,2%.
        let lado = ((h as f32 * 0.62) as u32).min(w).min(h).max(1);
        let (cx, cy) = ((w as f32 * 0.4766) as i64, (h as f32 * 0.5417) as i64);
        let x = (cx - i64::from(lado) / 2).clamp(0, i64::from(w - lado)) as i32;
        let y = (cy - i64::from(lado) / 2).clamp(0, i64::from(h - lado)) as i32;
        let recorte = wic.CreateBitmapClipper()?;
        recorte.Initialize(&quadro, &WICRect { X: x, Y: y, Width: lado as i32, Height: lado as i32 })?;
        let mut imagens = Vec::new();
        for t in TAMANHOS {
            let escala = wic.CreateBitmapScaler()?;
            escala.Initialize(&recorte, t, t, WICBitmapInterpolationModeHighQualityCubic)?;
            let conv = wic.CreateFormatConverter()?;
            conv.Initialize(&escala, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)?;
            imagens.push((t, png(&wic, &conv, t, destino)?));
        }
        std::fs::write(destino, ico(&imagens)).map_err(|_| falhou())
    }
}

/// Um tamanho do ícone em PNG (gravado num arquivo ao lado e lido de volta).
unsafe fn png(wic: &IWICImagingFactory, fonte: &IWICFormatConverter, t: u32, perto: &Path) -> windows::core::Result<Vec<u8>> {
    let tmp = perto.with_extension(format!("{t}.png"));
    // SAFETY: o codificador de PNG do WIC sobre um arquivo nosso; tudo é liberado antes de ler o arquivo.
    unsafe {
        let fluxo = wic.CreateStream()?;
        fluxo.InitializeFromFilename(&texto(&tmp), GENERIC_WRITE.0)?;
        let codificador = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        codificador.Initialize(&fluxo, WICBitmapEncoderNoCache)?;
        let (mut quadro, mut opcoes) = (None, None);
        codificador.CreateNewFrame(&mut quadro, &mut opcoes)?;
        let quadro = quadro.ok_or_else(falhou)?;
        quadro.Initialize(opcoes.as_ref())?;
        quadro.SetSize(t, t)?;
        let mut formato = GUID_WICPixelFormat32bppBGRA;
        quadro.SetPixelFormat(&mut formato)?;
        quadro.WriteSource(fonte, std::ptr::null())?;
        quadro.Commit()?;
        codificador.Commit()?;
    }
    let dados = std::fs::read(&tmp).map_err(|_| falhou());
    let _ = std::fs::remove_file(&tmp);
    dados
}

/// Um `.ico` com cada tamanho em PNG (o formato que o Windows lê desde o Vista).
fn ico(imagens: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let mut saida = Vec::new();
    saida.extend_from_slice(&[0, 0, 1, 0]);
    saida.extend_from_slice(&(imagens.len() as u16).to_le_bytes());
    let mut onde = 6 + 16 * imagens.len();
    for (t, dados) in imagens {
        let lado = if *t >= 256 { 0 } else { *t as u8 };
        saida.extend_from_slice(&[lado, lado, 0, 0]);
        saida.extend_from_slice(&1u16.to_le_bytes());
        saida.extend_from_slice(&32u16.to_le_bytes());
        saida.extend_from_slice(&(dados.len() as u32).to_le_bytes());
        saida.extend_from_slice(&(onde as u32).to_le_bytes());
        onde += dados.len();
    }
    for (_, dados) in imagens {
        saida.extend_from_slice(dados);
    }
    saida
}

/// Uma pasta conhecida do Windows (área de trabalho, Menu Iniciar).
fn pasta_conhecida(id: &GUID) -> Option<PathBuf> {
    // SAFETY: o caminho que o shell devolve é copiado e liberado com CoTaskMemFree.
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        s.map(PathBuf::from)
    }
}

/// Se já existe o atalho na área de trabalho.
pub fn tem_atalho() -> bool {
    pasta_conhecida(&FOLDERID_Desktop).is_some_and(|p| p.join(NOME_DO_ATALHO).is_file())
}

/// Cria (ou refaz) o atalho "AconteseNvidia" na área de trabalho e no Menu Iniciar, com o ícone VI da cópia do usuário
/// (ou o do exe). Volta onde ficaram.
pub fn criar_atalhos(exe: &Path, icone: Option<&Path>) -> Result<Vec<PathBuf>, String> {
    let mut feitos = Vec::new();
    for pasta in [FOLDERID_Desktop, FOLDERID_Programs] {
        let base = pasta_conhecida(&pasta).ok_or("não achei a pasta do atalho")?;
        feitos.push(criar_atalho_em(&base, exe, icone)?);
    }
    Ok(feitos)
}

/// O atalho `AconteseNvidia.lnk` em `base`, abrindo `exe` (na pasta dele) com o ícone `icone` (ou o do exe).
fn criar_atalho_em(base: &Path, exe: &Path, icone: Option<&Path>) -> Result<PathBuf, String> {
    let lnk = base.join(NOME_DO_ATALHO);
    // SAFETY: objetos COM nossos, na thread de quem chama (a da janela é STA, iniciada no `ui::run`).
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| e.to_string())?;
        link.SetPath(&texto(exe)).map_err(|e| e.to_string())?;
        if let Some(dir) = exe.parent() {
            let _ = link.SetWorkingDirectory(&texto(dir));
        }
        let _ = link.SetDescription(&HSTRING::from("AconteseNvidia: o launcher do VIctory"));
        let _ = link.SetIconLocation(&texto(icone.unwrap_or(exe)), 0);
        let arquivo: IPersistFile = link.cast().map_err(|e| e.to_string())?;
        arquivo.Save(&texto(&lnk), true).map_err(|e| format!("não deu para gravar {}: {e}", lnk.display()))?;
    }
    Ok(lnk)
}

#[cfg(test)]
mod tests {
    use super::{criar_atalho_em, do_jogo, ico};

    fn com() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
        // SAFETY: COM na thread do teste.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    }

    /// Um atalho numa pasta temporária (a área de trabalho do usuário não é tocada).
    #[test]
    fn atalho_numa_pasta() {
        com();
        let pasta = std::env::temp_dir().join(format!("acontese-atalho-{}", std::process::id()));
        std::fs::create_dir_all(&pasta).unwrap();
        let exe = std::env::current_exe().unwrap();
        let lnk = criar_atalho_em(&pasta, &exe, None).unwrap();
        assert!(std::fs::metadata(&lnk).is_ok_and(|m| m.len() > 0));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// O VI da cópia em `ACONTESE_JOGO` e, se `ACONTESE_ATALHO_PASTA` existir, um atalho com ele lá (para conferir).
    #[test]
    #[ignore]
    fn vi_da_copia_e_atalho() {
        com();
        let jogo = std::env::var("ACONTESE_JOGO").expect("ACONTESE_JOGO=<pasta do jogo>");
        let ico = do_jogo(&jogo).expect("o .ico com o VI");
        let dados = std::fs::read(&ico).unwrap();
        assert_eq!(&dados[..6], &[0, 0, 1, 0, 6, 0], "6 tamanhos");
        println!("ICO={}", ico.display());
        if let Ok(pasta) = std::env::var("ACONTESE_ATALHO_PASTA") {
            let lnk = criar_atalho_em(std::path::Path::new(&pasta), &std::env::current_exe().unwrap(), Some(&ico)).unwrap();
            println!("LNK={}", lnk.display());
        }
    }

    /// Numa instalação nova a pasta `acontese` ainda não existe: o .ico tem que sair mesmo assim (na v0.2.3 não saía,
    /// porque cada tamanho passa por um PNG gravado ao lado do destino antes de a pasta ser criada).
    #[test]
    fn vi_numa_pasta_que_ainda_nao_existe() {
        use windows::Win32::Graphics::Imaging::{
            CLSID_WICImagingFactory, GUID_WICPixelFormat32bppBGRA, IWICImagingFactory, WICBitmapCacheOnLoad, WICBitmapDitherTypeNone,
            WICBitmapPaletteTypeMedianCut,
        };
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
        com();
        let base = std::env::temp_dir().join(format!("acontese-vi-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        let arte = base.join("xbs_splash.png");
        // SAFETY: WIC com objetos do teste, na thread com COM.
        unsafe {
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let quadro = wic.CreateBitmap(256, 256, &GUID_WICPixelFormat32bppBGRA, WICBitmapCacheOnLoad).unwrap();
            let conv = wic.CreateFormatConverter().unwrap();
            conv.Initialize(&quadro, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)
                .unwrap();
            let dados = super::png(&wic, &conv, 256, &base.join("arte.png")).unwrap();
            std::fs::write(&arte, dados).unwrap();
        }
        let destino = base.join("instalacao").join("acontese").join("icone-vi.ico");
        super::gerar(&arte, &destino).unwrap();
        let ico = std::fs::read(&destino).unwrap();
        assert_eq!(&ico[..6], &[0, 0, 1, 0, 6, 0], "6 tamanhos");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn ico_com_png_dentro() {
        let png16 = b"\x89PNG-16".to_vec();
        let png256 = b"\x89PNG-256".to_vec();
        let arquivo = ico(&[(256, png256.clone()), (16, png16.clone())]);
        assert_eq!(&arquivo[..6], &[0, 0, 1, 0, 2, 0]);
        // 1ª entrada: 256 vira 0; a imagem começa depois do cabeçalho (6) e das duas entradas (32).
        assert_eq!(&arquivo[6..8], &[0, 0]);
        assert_eq!(u32::from_le_bytes(arquivo[18..22].try_into().unwrap()), 38);
        assert_eq!(arquivo[22], 16);
        assert_eq!(&arquivo[38..38 + png256.len()], &png256[..]);
        assert_eq!(&arquivo[arquivo.len() - png16.len()..], &png16[..]);
    }
}
