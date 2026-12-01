//! Instalação: os arquivos oficiais do NVIDIA Streamline v2.14.16 tirados do zip da release no GitHub da NVIDIA sem
//! baixar o zip inteiro (só os 12 arquivos, ~35 MB dos 263), com CRC32 de cada um e a assinatura da NVIDIA das 8 DLLs
//! conferidos antes de ir para a pasta final; e o preparo dos shaders pelo motor (`victory preload`), com o andamento
//! lido das linhas do motor e da pasta do cache, e uma marca no cache quando ele termina.

use std::io::{BufRead, BufReader};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{net, nvidia};

pub const STREAMLINE_URL: &str =
    "https://github.com/NVIDIA-RTX/Streamline/releases/download/v2.14.16/streamline-sdk-v2.14.16.zip";

/// Pacote NuGet oficial da Microsoft com o Direct3D 12 Agility SDK 1.614.1 (Windows 10 precisa dele para SM 6.6).
pub const D3D12_URL: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.direct3d.d3d12/1.614.1/microsoft.direct3d.d3d12.1.614.1.nupkg";

/// Um membro do zip: nome, método, CRC32, tamanhos e onde começa o cabeçalho local.
struct Entry {
    name: String,
    method: u16,
    crc: u32,
    csize: u64,
    usize: u64,
    offset: u64,
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}
fn u32_at(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

/// CRC-32 (o do zip).
pub fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *slot = c;
        }
        t
    });
    !data.iter().fold(!0u32, |c, &b| table[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8))
}

/// Se o membro `name` é um dos que levamos: as 8 DLLs direto em `bin/x64` (não as de `development/`), as licenças de
/// `bin/x64` e a `license.txt` da raiz do zip (onde a v2.14.16 a põe).
fn wanted(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let file = lower.rsplit('/').next().unwrap_or("");
    let dir = lower.strip_suffix(file).unwrap_or("");
    let in_bin = dir.ends_with("bin/x64/") && !dir.contains("/development/");
    (in_bin && (nvidia::DLLS.contains(&file) || (file.contains("license") && file.ends_with(".txt"))))
        || (file == "license.txt" && dir.is_empty())
}

fn index(url: &str, total: u64) -> Result<Vec<Entry>, String> {
    let tail_from = total.saturating_sub(65_536);
    let tail = net::range(url, tail_from, total - 1, &mut |_| {})?;
    let i = tail.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or("fim do índice do zip não encontrado")?;
    let (n, cd_size, cd_off) = (u16_at(&tail, i + 10), u32_at(&tail, i + 12), u32_at(&tail, i + 16));
    if cd_size == u32::MAX || cd_off == u32::MAX {
        return Err("zip64 não esperado".to_owned());
    }
    let cd = net::range(url, u64::from(cd_off), u64::from(cd_off) + u64::from(cd_size) - 1, &mut |_| {})?;
    let mut entries = Vec::new();
    let mut p = 0usize;
    for _ in 0..n {
        if cd.get(p..p + 4) != Some(b"PK\x01\x02") {
            return Err("índice do zip inesperado".to_owned());
        }
        let (nlen, elen, clen) = (u16_at(&cd, p + 28) as usize, u16_at(&cd, p + 30) as usize, u16_at(&cd, p + 32) as usize);
        entries.push(Entry {
            method: u16_at(&cd, p + 10),
            crc: u32_at(&cd, p + 16),
            csize: u64::from(u32_at(&cd, p + 20)),
            usize: u64::from(u32_at(&cd, p + 24)),
            offset: u64::from(u32_at(&cd, p + 42)),
            name: String::from_utf8_lossy(&cd[p + 46..p + 46 + nlen]).into_owned(),
        });
        p += 46 + nlen + elen + clen;
    }
    Ok(entries)
}

/// Os arquivos de um zip inteiro em memória (métodos 0 e 8), com os nomes em `/` e o CRC32 de cada um conferido. Sem
/// zip64 (os pacotes do launcher têm poucos MB).
pub fn ler_zip(zip: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let u16_em = |b: &[u8], i: usize| b.get(i..i + 2).map(|s| u16::from_le_bytes([s[0], s[1]]));
    let u32_em = |b: &[u8], i: usize| b.get(i..i + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]));
    let quebrado = || "zip quebrado".to_owned();
    let fim = zip.windows(4).rposition(|w| w == b"PK\x05\x06").ok_or("zip sem índice")?;
    let n = u16_em(zip, fim + 10).ok_or_else(quebrado)? as usize;
    let tamanho = u32_em(zip, fim + 12).ok_or_else(quebrado)? as usize;
    let inicio = u32_em(zip, fim + 16).ok_or_else(quebrado)? as usize;
    let cd = zip.get(inicio..inicio + tamanho).ok_or_else(quebrado)?;
    let mut arquivos = Vec::new();
    let mut p = 0usize;
    for _ in 0..n {
        if cd.get(p..p + 4) != Some(b"PK\x01\x02") {
            return Err("índice do zip inesperado".to_owned());
        }
        let campo16 = |i: usize| u16_em(cd, p + i).ok_or_else(quebrado);
        let campo32 = |i: usize| u32_em(cd, p + i).ok_or_else(quebrado);
        let (metodo, crc, comprimido, tamanho) = (campo16(10)?, campo32(16)?, campo32(20)? as usize, campo32(24)? as usize);
        let (nlen, elen, clen) = (campo16(28)? as usize, campo16(30)? as usize, campo16(32)? as usize);
        let local = campo32(42)? as usize;
        let nome = String::from_utf8_lossy(cd.get(p + 46..p + 46 + nlen).ok_or_else(quebrado)?).replace('\\', "/");
        p += 46 + nlen + elen + clen;
        if nome.ends_with('/') {
            continue;
        }
        let cabecalho = zip.get(local..local + 30).ok_or_else(quebrado)?;
        if &cabecalho[..4] != b"PK\x03\x04" {
            return Err(format!("cabeçalho local inesperado em {nome}"));
        }
        let dados_em = local + 30 + u16_em(cabecalho, 26).ok_or_else(quebrado)? as usize + u16_em(cabecalho, 28).ok_or_else(quebrado)? as usize;
        let bruto = zip.get(dados_em..dados_em + comprimido).ok_or_else(quebrado)?;
        let dados = match metodo {
            0 => bruto.to_vec(),
            8 => {
                let mut saida = vec![0u8; tamanho];
                let (lidos, rc) = zlib_rs::decompress_slice(&mut saida, bruto, zlib_rs::InflateConfig { window_bits: -15 });
                if rc != zlib_rs::ReturnCode::Ok || lidos.len() != tamanho {
                    return Err(format!("{nome}: não descompactou ({rc:?})"));
                }
                saida
            }
            m => return Err(format!("{nome}: método {m} não suportado")),
        };
        if dados.len() != tamanho || crc32(&dados) != crc {
            return Err(format!("{nome}: tamanho ou CRC32 não batem"));
        }
        arquivos.push((nome, dados));
    }
    Ok(arquivos)
}

fn baixar_arquivos_zip(
    url: &str,
    chosen: &[(&Entry, String)],
    staging: &Path,
    progress: &mut dyn FnMut(u64, u64, &str),
) -> Result<u64, String> {
    let all: u64 = chosen.iter().map(|(e, _)| e.csize).sum();
    let _ = std::fs::remove_dir_all(staging);
    std::fs::create_dir_all(staging).map_err(|e| format!("não deu para criar {}: {e}", staging.display()))?;
    let mut done = 0u64;
    for (e, name) in chosen {
        let file = e.name.rsplit('/').next().unwrap_or(&e.name);
        let text = format!("baixando {name}");
        let header = net::range(url, e.offset, e.offset + 29, &mut |_| {})?;
        if &header[..4] != b"PK\x03\x04" {
            return Err(format!("cabeçalho local inesperado em {}", e.name));
        }
        let start = e.offset + 30 + u64::from(u16_at(&header, 26)) + u64::from(u16_at(&header, 28));
        let packed = net::range(url, start, start + e.csize - 1, &mut |n| progress(done + n, all, &text))?;
        done += e.csize;
        let data = match e.method {
            0 => packed,
            8 => {
                let mut out = vec![0u8; e.usize as usize];
                let (got, rc) = zlib_rs::decompress_slice(&mut out, &packed, zlib_rs::InflateConfig { window_bits: -15 });
                if rc != zlib_rs::ReturnCode::Ok || got.len() as u64 != e.usize {
                    return Err(format!("{file}: não descompactou ({rc:?})"));
                }
                out
            }
            m => return Err(format!("{file}: método {m} não suportado")),
        };
        if data.len() as u64 != e.usize || crc32(&data) != e.crc {
            return Err(format!("{file}: tamanho ou CRC32 não batem com o índice do zip"));
        }
        std::fs::write(staging.join(name), &data).map_err(|err| format!("não deu para gravar {name}: {err}"))?;
    }
    Ok(all)
}

fn trocar_pasta(staging: &Path, dest: &Path) -> Result<(), String> {
    if dest.exists() {
        let old = dest.with_extension("antiga");
        let _ = std::fs::remove_dir_all(&old);
        std::fs::rename(dest, &old).map_err(|e| format!("não deu para trocar {}: {e}", dest.display()))?;
        let _ = std::fs::remove_dir_all(&old);
    }
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    std::fs::rename(staging, dest).map_err(|e| format!("não deu para pôr os arquivos em {}: {e}", dest.display()))
}

/// Número da build do Windows (19045 = Windows 10 22H2; 22000+ = Windows 11), sem ser alterado por compatibilidade.
pub fn windows_build() -> Option<u32> {
    if let Some(build) = std::env::var("VICTORY_WINDOWS_BUILD").ok().and_then(|v| v.trim().parse().ok()) {
        return Some(build);
    }
    #[repr(C)]
    struct OsVersionInfo {
        size: u32,
        major: u32,
        minor: u32,
        build: u32,
        platform: u32,
        service_pack: [u16; 128],
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn RtlGetVersion(info: *mut OsVersionInfo) -> i32;
    }
    let mut info = OsVersionInfo {
        size: size_of::<OsVersionInfo>() as u32,
        major: 0,
        minor: 0,
        build: 0,
        platform: 0,
        service_pack: [0; 128],
    };
    // SAFETY: `info` é OSVERSIONINFOW válido com `size` preenchido, conforme RtlGetVersion espera.
    (unsafe { RtlGetVersion(&mut info) } == 0).then_some(info.build)
}

/// Verdadeiro sob Wine/Proton (`ntdll!wine_get_version`), onde vkd3d-proton já atende sem D3D12Core.dll.
pub fn on_wine() -> bool {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> *mut core::ffi::c_void;
        fn GetProcAddress(module: *mut core::ffi::c_void, name: *const u8) -> *const core::ffi::c_void;
    }
    let ntdll: Vec<u16> = "ntdll.dll\0".encode_utf16().collect();
    // SAFETY: strings terminadas em NUL; ntdll está sempre carregada.
    unsafe {
        let module = GetModuleHandleW(ntdll.as_ptr());
        !module.is_null() && !GetProcAddress(module, c"wine_get_version".as_ptr().cast()).is_null()
    }
}

/// Verdadeiro no Windows 10 real (build < 22000, fora do Wine/Proton).
pub fn is_windows_10() -> bool {
    !on_wine() && windows_build().is_some_and(|b| b < 22000)
}

fn wanted_d3d12(name: &str) -> Option<&'static str> {
    let norm = name.replace('\\', "/").to_ascii_lowercase();
    match norm.as_str() {
        "build/native/bin/x64/d3d12core.dll" => Some("D3D12Core.dll"),
        "build/native/bin/x64/d3d12sdklayers.dll" => Some("d3d12SDKLayers.dll"),
        "license.txt" => Some("LICENSE.txt"),
        "license-code.txt" => Some("LICENSE-CODE.txt"),
        _ => None,
    }
}

/// Baixa os arquivos x64 oficiais do D3D12 Agility SDK 1.614.1 da Microsoft para `dest`.
pub fn d3d12_download(dest: &Path, progress: &mut dyn FnMut(u64, u64, &str)) -> Result<String, String> {
    progress(0, 0, "procurando D3D12 Agility SDK oficial da Microsoft (NuGet)…");
    let (url, total) = net::resolve(D3D12_URL)?;
    let entries = index(&url, total)?;
    let chosen: Vec<(&Entry, String)> = entries
        .iter()
        .filter_map(|e| wanted_d3d12(&e.name).map(|out| (e, out.to_owned())))
        .collect();
    if !chosen.iter().any(|(_, out)| out == "D3D12Core.dll") {
        return Err("D3D12Core.dll não está no pacote oficial da Microsoft".to_owned());
    }
    let staging = dest.with_extension("baixando");
    let all = baixar_arquivos_zip(&url, &chosen, &staging, progress)?;
    progress(all, all, "conferindo as assinaturas da Microsoft…");
    nvidia::check_d3d12(&staging).map_err(|e| format!("arquivos D3D12 recusados: {e}"))?;
    trocar_pasta(&staging, dest)?;
    Ok(format!(
        "{} arquivos oficiais do Direct3D 12 Agility SDK ({:.1} MB baixados de {:.0} MB) em {}",
        chosen.len(),
        all as f64 / 1_048_576.0,
        total as f64 / 1_048_576.0,
        dest.display()
    ))
}

/// Garante `D3D12\` válido ao lado do motor: valida assinaturas da Microsoft se já existir, e no Windows 10 baixa
/// automaticamente o Agility SDK oficial da Microsoft se ainda não estiver lá.
pub fn ensure_d3d12(engine: &Path, progress: &mut dyn FnMut(u64, u64, &str)) -> Result<Option<String>, String> {
    let dir = engine.parent().unwrap_or(Path::new(".")).join("D3D12");
    if dir.exists() {
        match nvidia::check_d3d12(&dir) {
            Ok(()) => return Ok(None),
            Err(_) if is_windows_10() && !dir.join("D3D12Core.dll").is_file() => {
                return d3d12_download(&dir, progress).map(Some);
            }
            Err(e) => {
                return Err(format!(
                    "pasta D3D12 inválida ao lado do motor ({e}); apague-a ou use o D3D12 Agility SDK oficial da Microsoft"
                ));
            }
        }
    }
    if is_windows_10() {
        d3d12_download(&dir, progress).map(Some)
    } else {
        Ok(None)
    }
}

/// Baixa os arquivos da NVIDIA para `dest` (a pasta das DLLs). `progress(bytes, total, texto)`.
pub fn nvidia_download(dest: &Path, progress: &mut dyn FnMut(u64, u64, &str)) -> Result<String, String> {
    progress(0, 0, "procurando a release oficial no GitHub da NVIDIA…");
    let (url, total) = net::resolve(STREAMLINE_URL)?;
    let entries = index(&url, total)?;
    let chosen: Vec<(&Entry, String)> = entries
        .iter()
        .filter(|e| wanted(&e.name))
        .map(|e| {
            let file = e.name.rsplit('/').next().unwrap_or(&e.name);
            let name = if file.eq_ignore_ascii_case("license.txt") && !e.name.to_ascii_lowercase().contains("bin/x64/") {
                "streamline-license.txt".to_owned()
            } else {
                file.to_owned()
            };
            (e, name)
        })
        .collect();
    for dll in nvidia::DLLS {
        if !chosen.iter().any(|(e, _)| e.name.to_ascii_lowercase().ends_with(&format!("bin/x64/{dll}"))) {
            return Err(format!("{dll} não está no zip da NVIDIA"));
        }
    }
    // Tudo numa pasta ao lado; só vai para `dest` depois de conferido.
    let staging = dest.with_extension("baixando");
    let all = baixar_arquivos_zip(&url, &chosen, &staging, progress)?;
    progress(all, all, "conferindo as assinaturas da NVIDIA…");
    nvidia::check(&staging).map_err(|e| format!("arquivos baixados recusados: {e}"))?;
    trocar_pasta(&staging, dest)?;
    Ok(format!(
        "{} arquivos oficiais da NVIDIA ({:.1} MB baixados de um zip de {:.0} MB), assinaturas conferidas, em {}",
        chosen.len(),
        all as f64 / 1_048_576.0,
        total as f64 / 1_048_576.0,
        dest.display()
    ))
}

/// O andamento do `victory preload`, lido das linhas que o motor escreve. Fases: 1 = tradução dos shaders
/// (`translate::precompile`), 2 = pipelines anotadas pelas partidas (`warm::run`), 3 = biblioteca de pipelines
/// (`warm::into_library`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preparo {
    pub fase: u8,
    /// Feitos na fase e o total dela (0: o motor não disse).
    pub feitos: u64,
    pub total: u64,
    /// Fim da fase 1: (shaders no cache, os que não traduzem).
    pub shaders: Option<(u64, u64)>,
    /// Fim da fase 2: pipelines montadas.
    pub pipelines: Option<u64>,
    /// Fim da fase 3: (guardadas na biblioteca, de quantas).
    pub biblioteca: Option<(u64, u64)>,
    /// Fase 1: bytes que o motor já leu (contador de E/S do Windows) e quantos ele vai ler da pasta do jogo (0: ainda
    /// medindo).
    pub lidos: u64,
    pub a_ler: u64,
    /// Segundos que faltam na fase, pelo ritmo dela (só depois de 3% e de 15 s).
    pub resta: Option<u64>,
}

fn numeros(s: &str) -> Vec<u64> {
    s.split(|c: char| !c.is_ascii_digit()).filter_map(|t| t.parse().ok()).collect()
}

impl Preparo {
    /// Lê uma linha do motor; devolve se ela dizia algo do andamento.
    pub fn linha(&mut self, l: &str) -> bool {
        let n = numeros(l);
        let at = |i: usize| n.get(i).copied().unwrap_or(0);
        if l.contains(" shaders in the cache, ") {
            // "N shaders in the cache, S s" a cada 1.000; no fim, "N shaders in the cache, F do not translate, S s".
            self.fase = 1;
            self.feitos = at(0);
            if l.contains(" do not translate") {
                self.shaders = Some((at(0), at(1)));
            }
        } else if l.contains(" pipelines known, ") {
            // "K pipelines known, D made before (impressão), B bad; T to make, J processes": a impressão tem dígitos.
            self.fase = 2;
            self.feitos = 0;
            self.total = l.split("; ").nth(1).and_then(|r| numeros(r).first().copied()).unwrap_or(0);
        } else if l.contains(" made in ") && l.contains("ms each") {
            self.fase = 2;
            self.feitos = at(0);
            self.pipelines = Some(at(0));
        } else if l.starts_with("into the pipeline library: ") {
            self.fase = 3;
            self.feitos = 0;
            self.total = at(0);
        } else if l.contains(" in the pipeline library in ") {
            self.fase = 3;
            (self.feitos, self.total) = (at(0), at(1));
            self.biblioteca = Some((at(0), at(1)));
        } else if l.contains(" in the library, ") || (self.fase == 2 && l.contains(" of ") && l.ends_with(" s") && n.len() == 3) {
            // "N of T in the library, S s" (fase 3) e "N of T, S s" (fase 2).
            (self.feitos, self.total) = (at(0), at(1));
        } else {
            return false;
        }
        true
    }

    /// Quanto da fase atual já foi (0 a 1), quando dá para saber: a fase 1 pelos bytes lidos (no máximo 99% até o motor
    /// dizer que acabou: ele ainda traduz o que leu), as fases 2 e 3 pelas contagens do motor.
    pub fn fracao(&self) -> Option<f64> {
        match self.fase {
            1 if self.shaders.is_some() => Some(1.0),
            1 if self.a_ler > 0 => Some((self.lidos as f64 / self.a_ler as f64).min(0.99)),
            2 | 3 if self.total > 0 => Some((self.feitos as f64 / self.total as f64).min(1.0)),
            _ => None,
        }
    }
}

/// Percorre `dir` com as subpastas, sem seguir atalhos (como o `walkdir` do motor), chamando `f` para cada arquivo.
fn percorrer(dir: &Path, f: &mut dyn FnMut(&std::fs::DirEntry)) {
    let mut pastas = vec![dir.to_path_buf()];
    while let Some(d) = pastas.pop() {
        let Ok(lista) = std::fs::read_dir(&d) else { continue };
        for e in lista.flatten() {
            match e.file_type() {
                Ok(t) if t.is_dir() => pastas.push(e.path()),
                Ok(t) if t.is_file() => f(&e),
                _ => {}
            }
        }
    }
}

/// Arquivos dentro de `dir`, com as subpastas (o cache de shaders é um arquivo por shader, em 256 pastas).
pub fn contar_arquivos(dir: &Path) -> u64 {
    let mut n = 0;
    percorrer(dir, &mut |_| n += 1);
    n
}

/// O que a fase 1 do `victory preload` lê: cada arquivo da pasta do jogo, com as subpastas, de até 2 GiB, inteiro e uma
/// vez (`translate::precompile`, com o `MAX_FILE` de `shader.rs`).
pub fn bytes_a_ler(dir: &Path) -> u64 {
    const MAX_FILE: u64 = 2 << 30;
    let mut total = 0;
    percorrer(dir, &mut |e| {
        let n = e.metadata().map_or(0, |m| m.len());
        if n <= MAX_FILE {
            total += n;
        }
    });
    total
}

/// Bytes que o processo já leu, pelo contador de E/S do Windows (`ReadTransferCount`).
fn bytes_lidos(child: &std::process::Child) -> u64 {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::Threading::{GetProcessIoCounters, IO_COUNTERS};
    let mut io = IO_COUNTERS::default();
    // SAFETY: o handle do processo vale enquanto `child` vive; a estrutura é nossa.
    if unsafe { GetProcessIoCounters(child.as_raw_handle(), &mut io) } != 0 { io.ReadTransferCount } else { 0 }
}

/// 31234 → "31.234".
pub fn milhar(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(c);
    }
    out
}

/// Gravada no cache quando um preparo termina: com qual motor e quanto ficou pronto.
const MARCA: &str = "acontese-preparo.txt";

/// O motor pelo build: o tamanho e a data de compilação gravada no cabeçalho do exe (o `TimeDateStamp` do PE). Não muda
/// quando o arquivo é copiado, extraído de um zip ou regravado por uma atualização; muda quando o motor é outro. Vazio:
/// sem o motor.
fn motor_id(engine: &Path) -> String {
    use std::io::Read;
    let Ok(f) = std::fs::File::open(engine) else { return String::new() };
    let tamanho = f.metadata().map_or(0, |m| m.len());
    let mut cabeca = Vec::with_capacity(4096);
    let _ = f.take(4096).read_to_end(&mut cabeca);
    let u32_em = |i: usize| cabeca.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let pe = u32_em(0x3c).map(|p| p as usize).filter(|&p| cabeca.get(p..p + 4) == Some(b"PE\0\0".as_slice()));
    match pe.and_then(|p| u32_em(p + 8)) {
        Some(data) => format!("pe {tamanho} {data:08x}"),
        None => format!("arquivo {tamanho}"),
    }
}

/// O tradutor de shaders do motor: as sequências de exatamente 64 dígitos hexadecimais gravadas no exe, em ordem e sem
/// repetir. Entre elas está o `VICTORY_TRANSLATOR` (o BLAKE3 das fontes do tradutor, `crates/victory-gpu/build.rs`), que
/// é a chave do cache de shaders do motor: um motor novo com o mesmo tradutor serve os mesmos shaders, e um tradutor
/// novo traduz tudo de novo. As outras sequências são constantes e não mudam de um build para outro. Vazio: sem o motor.
fn tradutor(engine: &Path) -> String {
    let Ok(bytes) = std::fs::read(engine) else { return String::new() };
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    let mut achadas: Vec<&[u8]> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if !hex(bytes[i]) {
            i += 1;
            continue;
        }
        let comeco = i;
        while i < bytes.len() && hex(bytes[i]) {
            i += 1;
        }
        if i - comeco == 64 {
            achadas.push(&bytes[comeco..i]);
        }
    }
    achadas.sort_unstable();
    achadas.dedup();
    achadas.iter().map(|s| String::from_utf8_lossy(s)).collect::<Vec<_>>().join(",")
}

/// [`tradutor`] guardado por motor: a vigia confere o cache a cada 3 s, e ler o exe (11 MB) só vale quando ele muda.
fn tradutor_guardado(engine: &Path) -> String {
    static GUARDADO: std::sync::Mutex<Option<(PathBuf, String, String)>> = std::sync::Mutex::new(None);
    let id = motor_id(engine);
    let mut g = GUARDADO.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((p, i, t)) = g.as_ref()
        && p == engine
        && *i == id
    {
        return t.clone();
    }
    let t = tradutor(engine);
    *g = Some((engine.to_path_buf(), id, t.clone()));
    t
}

/// Se a marca `m` é deste motor. As da v0.2.0 à v0.2.2 ("tamanho data-do-arquivo") valem pelo tamanho: a data do
/// arquivo mudava a cada extração ou atualização, com o mesmo motor.
fn mesmo_motor(m: &str, engine: &Path) -> bool {
    let atual = motor_id(engine);
    if atual.is_empty() {
        return false;
    }
    if m == atual {
        return true;
    }
    let partes: Vec<&str> = m.split_whitespace().collect();
    match partes[..] {
        [tamanho, data] if data.bytes().all(|b| b.is_ascii_digit()) => {
            std::fs::metadata(engine).is_ok_and(|md| tamanho.parse::<u64>().is_ok_and(|t| t == md.len()))
        }
        _ => false,
    }
}

/// Anota no cache que o preparo terminou com este motor.
pub fn marcar_preparo(cache_dir: &Path, engine: &Path, shaders: u64, nao_traduzem: u64, pipelines: u64) -> Result<(), String> {
    let quando = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let texto = format!(
        "motor={}\ntradutor={}\nquando={quando}\nshaders={shaders}\nnao_traduzem={nao_traduzem}\npipelines={pipelines}\n",
        motor_id(engine),
        tradutor_guardado(engine)
    );
    std::fs::write(cache_dir.join(MARCA), texto).map_err(|e| e.to_string())
}

/// Onde o launcher lembra que o usuário disse "agora não" ao convite do preparo, e para qual motor.
const RECUSA: &str = "acontese-preparo-recusado.txt";

/// Lembra a recusa do convite do preparo para este motor (não perguntar de novo até o motor mudar).
pub fn recusar_preparo(cache_dir: &Path, engine: &Path) -> Result<(), String> {
    std::fs::create_dir_all(cache_dir).map_err(|e| e.to_string())?;
    std::fs::write(cache_dir.join(RECUSA), format!("motor={}\n", motor_id(engine))).map_err(|e| e.to_string())
}

/// Se o usuário já recusou o convite do preparo com este motor.
pub fn preparo_recusado(cache_dir: &Path, engine: &Path) -> bool {
    let texto = std::fs::read_to_string(cache_dir.join(RECUSA)).unwrap_or_default();
    texto.lines().find_map(|l| l.strip_prefix("motor=")).is_some_and(|m| mesmo_motor(m.trim(), engine))
}

/// Se vale convidar o usuário a preparar antes de jogar: o preparo não foi feito com este motor (`pronto` é o
/// `estado_cache(..).0`) e ele ainda não disse "agora não" para este motor.
pub fn convidar_ao_preparo(pronto: bool, cache_dir: &Path, engine: &Path) -> bool {
    !pronto && !preparo_recusado(cache_dir, engine)
}

/// "LIMPAR O CACHE DE SHADERS" do F1 (`VICTORY_CLEAR_SHADERS=1`): apaga o que o motor apaga no `victory clear-shaders`
/// (as pastas `shaders` e `pipelines` do cache; o título traduzido, `images`, fica) e a marca do preparo, que deixa de
/// valer. Volta os bytes liberados.
pub fn limpar_shaders(cache_dir: &Path) -> Result<u64, String> {
    fn tamanho(dir: &Path) -> u64 {
        let mut n = 0;
        percorrer(dir, &mut |e| n += e.metadata().map_or(0, |m| m.len()));
        n
    }
    if cache_dir.as_os_str().is_empty() {
        return Err("a pasta do cache não está definida".to_owned());
    }
    let mut liberado = 0;
    for pasta in ["shaders", "pipelines"] {
        let dir = cache_dir.join(pasta);
        if !dir.is_dir() {
            continue;
        }
        let ocupava = tamanho(&dir);
        std::fs::remove_dir_all(&dir).map_err(|e| format!("não deu para apagar {} (o jogo ainda está aberto?): {e}", dir.display()))?;
        liberado += ocupava;
    }
    match std::fs::remove_file(cache_dir.join(MARCA)) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("não deu para apagar a marca do preparo: {e}")),
    }
    Ok(liberado)
}

/// Como está o cache de shaders, para a tela: (pronto, texto).
pub fn estado_cache(cache_dir: &Path, engine: &Path) -> (bool, String) {
    let marca = std::fs::read_to_string(cache_dir.join(MARCA)).unwrap_or_default();
    let campo = |k: &str| marca.lines().find_map(|l| l.strip_prefix(k)?.strip_prefix('=')).map(str::to_owned);
    let preparados = || format!("{} shaders preparados", milhar(campo("shaders").and_then(|s| s.parse().ok()).unwrap_or(0)));
    match campo("motor") {
        Some(m) if mesmo_motor(&m, engine) => (true, preparados()),
        // Outro motor com o mesmo tradutor: o cache do motor é amarrado ao tradutor, e os shaders continuam valendo.
        Some(_) if campo("tradutor").is_some_and(|t| !t.is_empty() && t == tradutor_guardado(engine)) => (true, preparados()),
        Some(_) if campo("tradutor").is_some() => (false, "o motor novo traduz os shaders de outro jeito: prepare de novo".to_owned()),
        Some(_) => (false, "o motor mudou desde o último preparo: prepare de novo".to_owned()),
        None => match contar_arquivos(&cache_dir.join("shaders")) {
            0 => (false, "cache vazio: prepare antes de jogar".to_owned()),
            n => (false, format!("{} shaders no cache, mas o preparo não terminou", milhar(n))),
        },
    }
}

/// Põe o processo num "job" do Windows que fecha junto com o launcher (KILL_ON_JOB_CLOSE): fechado o launcher, o preparo
/// não fica rodando escondido. Os processos que ele abre (os das pipelines) entram no mesmo job. O jogo nunca entra.
fn amarrar_ao_launcher(child: &std::process::Child) {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::System::JobObjects::{
        AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
        JobObjectExtendedLimitInformation, SetInformationJobObject,
    };
    static JOB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let job = *JOB.get_or_init(|| {
        // SAFETY: chamadas simples da API com uma estrutura nossa; o handle do job fica aberto até o launcher fechar
        // (é o fechamento dele que encerra o preparo).
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return 0;
            }
            let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let size = u32::try_from(size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>()).unwrap_or(0);
            SetInformationJobObject(job, JobObjectExtendedLimitInformation, std::ptr::from_ref(&info).cast(), size);
            job as usize
        }
    });
    if job != 0 {
        // SAFETY: o handle do processo é válido enquanto `child` vive; o do job, até o launcher fechar.
        unsafe { AssignProcessToJobObject(job as *mut core::ffi::c_void, child.as_raw_handle()) };
    }
}

/// Prepara os shaders e as pipelines antes de jogar (`victory preload`, o mesmo do "PRELOAD SHADERS" do F1), com o
/// mesmo ambiente de uma partida. `andamento(preparo, shaders no cache, tempo)` vem a cada segundo e a cada aviso do
/// motor; no fim volta o mesmo trio.
pub fn preload(
    vars: &std::collections::BTreeMap<String, String>,
    engine: &Path,
    game_dir: &str,
    cache_dir: &Path,
    log: PathBuf,
    andamento: &mut dyn FnMut(&Preparo, u64, Duration),
) -> Result<(Preparo, u64, Duration), String> {
    let mut cmd = Command::new(engine);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("VICTORY_") {
            cmd.env_remove(k);
        }
    }
    let mut child = cmd
        .envs(vars)
        .arg("preload")
        .arg(game_dir)
        .current_dir(engine.parent().unwrap_or(Path::new(".")))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| format!("o motor não abriu: {e}"))?;
    amarrar_ao_launcher(&child);
    // O stderr vai inteiro para o log, em bytes crus: nada para de ler (e o motor nunca espera) se vier texto estranho.
    let stderr = child.stderr.take();
    let log2 = log.clone();
    let side = std::thread::spawn(move || {
        if let Some(mut err) = stderr {
            match std::fs::File::create(&log2) {
                Ok(mut file) => {
                    let _ = std::io::copy(&mut err, &mut file);
                }
                Err(_) => {
                    let _ = std::io::copy(&mut err, &mut std::io::sink());
                }
            }
        }
    });
    // O stdout linha a linha para cá, lido até o fim pelo mesmo motivo.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    let stdout = child.stdout.take();
    let reader = std::thread::spawn(move || {
        let Some(out) = stdout else { return };
        let mut out = BufReader::new(out);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match out.read_until(b'\n', &mut buf) {
                Ok(0) | Err(_) => break,
                Ok(_) => {
                    let _ = tx.send(String::from_utf8_lossy(&buf).trim().to_owned());
                }
            }
        }
    });
    let began = Instant::now();
    let pasta = cache_dir.join("shaders");
    // Quanto a fase 1 vai ler: medido numa thread (a pasta do jogo tem muitos arquivos) enquanto o motor já trabalha.
    let jogo = PathBuf::from(game_dir);
    let mut medindo = Some(std::thread::spawn(move || bytes_a_ler(&jogo)));
    let mut prep = Preparo { fase: 1, ..Preparo::default() };
    let mut no_cache = contar_arquivos(&pasta);
    let mut contado = Instant::now();
    let mut avisado: Option<Instant> = None;
    let (mut fase, mut fase_desde) = (1u8, Instant::now());
    // O que o motor diz (o andamento e, no fim, os shaders que não traduzem e por quê) fica num .txt ao lado do log.
    let mut saida = std::fs::File::create(log.with_extension("txt")).ok();
    loop {
        let mudou = match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(l) => {
                if let Some(f) = saida.as_mut() {
                    use std::io::Write;
                    let _ = writeln!(f, "{l}");
                }
                prep.linha(&l)
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if let Some(t) = medindo.take_if(|t| t.is_finished()) {
            prep.a_ler = t.join().unwrap_or(0);
        }
        prep.lidos = bytes_lidos(&child);
        if prep.fase != fase {
            (fase, fase_desde) = (prep.fase, Instant::now());
        }
        let na_fase = fase_desde.elapsed().as_secs_f64();
        prep.resta = prep.fracao().filter(|f| (0.03..1.0).contains(f) && na_fase >= 15.0).map(|f| (na_fase * (1.0 - f) / f) as u64);
        if contado.elapsed() >= Duration::from_secs(3) {
            no_cache = contar_arquivos(&pasta);
            contado = Instant::now();
        }
        if mudou || avisado.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
            andamento(&prep, no_cache, began.elapsed());
            avisado = Some(Instant::now());
        }
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let _ = reader.join();
    let _ = side.join();
    let no_cache = contar_arquivos(&pasta);
    if status.success() {
        Ok((prep, no_cache, began.elapsed()))
    } else {
        Err(format!("o preparo parou ({status}); o que ficou pronto fica guardado. Detalhes em {}", log.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Preparo, bytes_a_ler, convidar_ao_preparo, crc32, d3d12_download, estado_cache, ler_zip, limpar_shaders, marcar_preparo, milhar,
        motor_id, nvidia, preparo_recusado, recusar_preparo, tradutor, wanted, wanted_d3d12,
    };

    /// Um "exe" mínimo: MZ, o ponteiro do cabeçalho PE em 0x3C, a data de compilação 8 bytes depois do "PE\0\0" e o
    /// hash do tradutor gravado como texto, como o `env!("VICTORY_TRANSLATOR")` fica no motor de verdade.
    fn exe_falso(data: u32, hash_do_tradutor: &str) -> Vec<u8> {
        let mut b = vec![0u8; 0x100];
        b[..2].copy_from_slice(b"MZ");
        b[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        b[0x80..0x84].copy_from_slice(b"PE\0\0");
        b[0x88..0x8c].copy_from_slice(&data.to_le_bytes());
        b.extend_from_slice(b"VICTORY_TRANSLATOR=");
        b.extend_from_slice(hash_do_tradutor.as_bytes());
        b.extend_from_slice(b";0123456789abcdef;fim");
        b
    }

    /// O preparo vale para o mesmo motor mesmo regravado (outra data no arquivo) e para outro build com o mesmo
    /// tradutor; não vale com outro tradutor. As marcas da v0.2.2 ("tamanho data-do-arquivo") valem pelo tamanho, e as
    /// da v0.2.3 (sem o tradutor) só para o mesmo build.
    #[test]
    fn o_preparo_segue_o_tradutor_do_motor() {
        let dir = std::env::temp_dir().join(format!("acontese-marca-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let motor = dir.join("victory.exe");
        let (t1, t2) = ("a1".repeat(32), "b2".repeat(32));
        let tamanho = exe_falso(0, &t1).len();
        std::fs::write(&motor, exe_falso(0x6748_1a2b, &t1)).unwrap();
        assert_eq!(motor_id(&motor), format!("pe {tamanho} 67481a2b"));
        assert_eq!(tradutor(&motor), t1, "só a sequência de exatamente 64 dígitos hex");
        marcar_preparo(&dir, &motor, 25_760, 225, 0).unwrap();
        assert_eq!(estado_cache(&dir, &motor), (true, "25.760 shaders preparados".to_owned()));
        std::thread::sleep(std::time::Duration::from_millis(50));
        std::fs::write(&motor, exe_falso(0x6748_1a2b, &t1)).unwrap();
        assert!(estado_cache(&dir, &motor).0, "regravado igual: o preparo continua");
        std::fs::write(&motor, exe_falso(0x6748_ffff, &t1)).unwrap();
        assert!(estado_cache(&dir, &motor).0, "outro build com o mesmo tradutor: os shaders continuam valendo");
        std::fs::write(&motor, exe_falso(0x6749_0000, &t2)).unwrap();
        assert!(!estado_cache(&dir, &motor).0, "outro tradutor: prepare de novo");
        std::fs::write(dir.join("acontese-preparo.txt"), format!("motor={tamanho} 1764300000\nshaders=25760\n")).unwrap();
        assert!(estado_cache(&dir, &motor).0, "marca da v0.2.2 com o mesmo tamanho");
        std::fs::write(dir.join("acontese-preparo.txt"), "motor=999 1764300000\nshaders=25760\n").unwrap();
        assert!(!estado_cache(&dir, &motor).0, "marca da v0.2.2 de outro motor");
        std::fs::write(dir.join("acontese-preparo.txt"), "motor=pe 999 6748ffff\nshaders=25760\n").unwrap();
        assert!(!estado_cache(&dir, &motor).0, "marca da v0.2.3 de outro build, sem o tradutor");
        assert_eq!(motor_id(&dir.join("nao-existe.exe")), "");
        assert_eq!(tradutor(&dir.join("nao-existe.exe")), "");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// O convite do preparo: faz sentido quando o preparo não foi feito com este motor e o usuário não recusou para ele;
    /// a recusa vale até o motor mudar.
    #[test]
    fn o_convite_do_preparo_segue_o_motor() {
        let dir = std::env::temp_dir().join(format!("acontese-convite-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let motor = dir.join("victory.exe");
        std::fs::write(&motor, exe_falso(0x6748_1a2b, &"a1".repeat(32))).unwrap();
        assert!(convidar_ao_preparo(estado_cache(&dir, &motor).0, &dir, &motor), "nunca preparado: convida");
        recusar_preparo(&dir, &motor).unwrap();
        assert!(preparo_recusado(&dir, &motor));
        assert!(!convidar_ao_preparo(false, &dir, &motor), "recusou: não pergunta de novo");
        std::fs::write(&motor, exe_falso(0x6749_0000, &"b2".repeat(32))).unwrap();
        assert!(convidar_ao_preparo(false, &dir, &motor), "o motor mudou: volta a convidar");
        marcar_preparo(&dir, &motor, 10, 0, 0).unwrap();
        assert!(!convidar_ao_preparo(estado_cache(&dir, &motor).0, &dir, &motor), "preparado com este motor: não convida");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// O LIMPAR O CACHE: leva `shaders`, `pipelines` e a marca; deixa o resto (`images`).
    #[test]
    fn limpar_shaders_apaga_so_o_que_o_motor_apaga() {
        let dir = std::env::temp_dir().join(format!("acontese-limpar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("shaders").join("ab")).unwrap();
        std::fs::create_dir_all(dir.join("pipelines")).unwrap();
        std::fs::create_dir_all(dir.join("images")).unwrap();
        std::fs::write(dir.join("shaders").join("ab").join("x"), [0u8; 100]).unwrap();
        std::fs::write(dir.join("pipelines").join("p"), [0u8; 50]).unwrap();
        std::fs::write(dir.join("images").join("i"), [0u8; 7]).unwrap();
        std::fs::write(dir.join("acontese-preparo.txt"), "motor=x\n").unwrap();
        assert_eq!(limpar_shaders(&dir), Ok(150));
        assert!(!dir.join("shaders").exists() && !dir.join("pipelines").exists() && !dir.join("acontese-preparo.txt").exists());
        assert!(dir.join("images").join("i").is_file());
        assert_eq!(limpar_shaders(&dir), Ok(0), "de novo, sem nada: não é erro");
        assert!(limpar_shaders(std::path::Path::new("")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Um zip "guardado" (método 0) feito à mão, com o separador do Windows como o Compress-Archive do PowerShell 5.1.
    fn zip_guardado(arquivos: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut zip, mut indice) = (Vec::new(), Vec::new());
        for (nome, dados) in arquivos {
            let local = zip.len() as u32;
            let crc = crc32(dados);
            let cabecalho = |assinatura: &[u8], central: bool| {
                let mut c = assinatura.to_vec();
                if central {
                    c.extend_from_slice(&20u16.to_le_bytes());
                }
                c.extend_from_slice(&20u16.to_le_bytes());
                c.extend_from_slice(&[0, 0, 0, 0]); // flags, método 0
                c.extend_from_slice(&[0, 0, 0, 0]); // hora e data
                c.extend_from_slice(&crc.to_le_bytes());
                c.extend_from_slice(&(dados.len() as u32).to_le_bytes());
                c.extend_from_slice(&(dados.len() as u32).to_le_bytes());
                c.extend_from_slice(&(nome.len() as u16).to_le_bytes());
                c.extend_from_slice(&0u16.to_le_bytes());
                if central {
                    c.extend_from_slice(&[0u8; 10]); // comentário, disco, atributos interno e externo
                    c.extend_from_slice(&local.to_le_bytes());
                }
                c.extend_from_slice(nome.as_bytes());
                c
            };
            zip.extend(cabecalho(b"PK\x03\x04", false));
            zip.extend_from_slice(dados);
            indice.extend(cabecalho(b"PK\x01\x02", true));
        }
        let inicio = zip.len() as u32;
        zip.extend_from_slice(&indice);
        zip.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        zip.extend_from_slice(&(arquivos.len() as u16).to_le_bytes());
        zip.extend_from_slice(&(arquivos.len() as u16).to_le_bytes());
        zip.extend_from_slice(&(indice.len() as u32).to_le_bytes());
        zip.extend_from_slice(&inicio.to_le_bytes());
        zip.extend_from_slice(&0u16.to_le_bytes());
        zip
    }

    /// Um pacote de verdade (feito pelo `scripts/empacotar-acontese.ps1`): `ACONTESE_ZIP=<zip> cargo test -- --ignored`.
    #[test]
    #[ignore]
    fn le_um_pacote_de_verdade() {
        let caminho = std::env::var("ACONTESE_ZIP").expect("ACONTESE_ZIP=<pacote.zip>");
        let arquivos = ler_zip(&std::fs::read(caminho).unwrap()).unwrap();
        let nomes: Vec<&str> = arquivos.iter().map(|(n, _)| n.as_str()).collect();
        assert!(nomes.contains(&"AconteseNvidia.exe") && nomes.contains(&"engine/victory.exe"), "{nomes:?}");
        for (nome, dados) in arquivos.iter().filter(|(n, _)| n.ends_with(".exe")) {
            assert_eq!(&dados[..2], b"MZ", "{nome} é um exe");
        }
    }

    #[test]
    fn le_o_pacote_do_launcher() {
        let zip = zip_guardado(&[("AconteseNvidia.exe", b"launcher"), ("engine\\victory.exe", b"motor")]);
        let arquivos = ler_zip(&zip).unwrap();
        assert_eq!(arquivos, vec![("AconteseNvidia.exe".to_owned(), b"launcher".to_vec()), ("engine/victory.exe".to_owned(), b"motor".to_vec())]);
        let mut estragado = zip.clone();
        estragado[30 + "AconteseNvidia.exe".len()] ^= 1;
        assert!(ler_zip(&estragado).is_err(), "o CRC32 pega o byte trocado");
        assert!(ler_zip(&zip[..zip.len() - 30]).is_err());
    }

    #[test]
    fn fracao_da_etapa() {
        let mut p = Preparo { fase: 1, ..Preparo::default() };
        assert_eq!(p.fracao(), None, "sem medir a pasta, a barra corre sem fim");
        (p.a_ler, p.lidos) = (1_000, 250);
        assert_eq!(p.fracao(), Some(0.25));
        p.lidos = 5_000;
        assert_eq!(p.fracao(), Some(0.99), "a fase 1 só chega a 100% quando o motor diz");
        p.linha("31234 shaders in the cache, 12 do not translate, 655 s");
        assert_eq!(p.fracao(), Some(1.0));
        p.linha("0 pipelines known, 0 made before (a1b2c3d4e5f60718), 0 bad; 0 to make, 10 processes");
        assert_eq!(p.fracao(), None, "nada a fazer: a barra corre sem fim");
        p.linha("5200 pipelines known, 100 made before (9f8e7d6c5b4a3921), 3 bad; 5000 to make, 10 processes");
        p.linha("1000 of 5000, 120 s");
        assert_eq!(p.fracao(), Some(0.2));
    }

    #[test]
    fn bytes_a_ler_soma_a_pasta_inteira() {
        let dir = std::env::temp_dir().join(format!("acontese-teste-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("a.rpf"), [0u8; 10]).unwrap();
        std::fs::write(dir.join("sub").join("b.bin"), [0u8; 20]).unwrap();
        assert_eq!(bytes_a_ler(&dir), 30);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// As linhas que o `victory preload` escreve (main.rs `Command::Preload`, translate.rs, warm.rs), em ordem.
    #[test]
    fn as_linhas_do_motor_viram_andamento() {
        let mut p = Preparo { fase: 1, ..Preparo::default() };
        assert!(!p.linha("Preloading shaders: every shader of the title is translated, then the pipelines the game"));
        assert!(!p.linha("A later update of this build, or a new graphics driver, may need a new preload."));
        assert!(p.linha("25000 shaders in the cache, 412 s"));
        assert_eq!((p.fase, p.feitos, p.total), (1, 25_000, 0));
        assert!(p.linha("31234 shaders in the cache, 12 do not translate, 655 s"));
        assert_eq!(p.shaders, Some((31_234, 12)));
        assert!(!p.linha("     12  some reason  (e.g. 0123456789abcdef)"));
        assert!(p.linha("0 pipelines known, 0 made before (a1b2c3d4e5f60718), 0 bad; 0 to make, 10 processes"));
        assert_eq!((p.fase, p.feitos, p.total), (2, 0, 0));
        assert!(p.linha("5200 pipelines known, 100 made before (9f8e7d6c5b4a3921), 3 bad; 5097 to make, 10 processes"));
        assert_eq!(p.total, 5_097);
        assert!(p.linha("1000 of 5097, 120 s"));
        assert_eq!((p.fase, p.feitos, p.total), (2, 1_000, 5_097));
        assert!(!p.linha("pipeline 77 0011223344556677: the compiler stopped"));
        assert!(p.linha("5094 made in 610 s (2 have no host pipeline, 1 ended their process); ms each: median 50.1, p90 80.0, p99 900.5, most 2000, sum 300 s"));
        assert_eq!(p.pipelines, Some(5_094));
        assert!(p.linha("into the pipeline library: 1200 pipelines (loading and slow ones), 10 threads"));
        assert_eq!((p.fase, p.feitos, p.total), (3, 0, 1_200));
        assert!(p.linha("500 of 1200 in the library, 30 s"));
        assert_eq!((p.fase, p.feitos, p.total), (3, 500, 1_200));
        assert!(p.linha("1180 of 1200 in the pipeline library in 75 s"));
        assert_eq!(p.biblioteca, Some((1_180, 1_200)));
    }

    #[test]
    fn milhar_com_ponto() {
        assert_eq!(milhar(0), "0");
        assert_eq!(milhar(999), "999");
        assert_eq!(milhar(1_000), "1.000");
        assert_eq!(milhar(1_234_567), "1.234.567");
    }

    #[test]
    fn crc32_matches_the_zip_one() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn only_the_runtime_files_are_taken_from_the_zip() {
        assert!(wanted("bin/x64/sl.interposer.dll"));
        assert!(wanted("streamline-sdk/bin/x64/nvngx_dlssg.dll"));
        assert!(wanted("bin/x64/nvngx_dlss.license.txt"));
        assert!(wanted("license.txt"));
        assert!(!wanted("bin/x64/development/sl.interposer.dll"));
        assert!(!wanted("bin/x64/sl.deepdvc.dll"));
        assert!(!wanted("docs/license.txt"));
        assert!(!wanted("include/sl.h"));
    }

    #[test]
    fn wanted_d3d12_pega_somente_x64_e_licencas() {
        assert_eq!(wanted_d3d12("build/native/bin/x64/D3D12Core.dll"), Some("D3D12Core.dll"));
        assert_eq!(wanted_d3d12("build\\native\\bin\\x64\\d3d12SDKLayers.dll"), Some("d3d12SDKLayers.dll"));
        assert_eq!(wanted_d3d12("LICENSE.txt"), Some("LICENSE.txt"));
        assert_eq!(wanted_d3d12("LICENSE-CODE.txt"), Some("LICENSE-CODE.txt"));
        assert_eq!(wanted_d3d12("build/native/bin/arm64/D3D12Core.dll"), None);
        assert_eq!(wanted_d3d12("build/native/bin/x64/D3D12Core.pdb"), None);
        assert_eq!(wanted_d3d12("build/native/include/d3d12.h"), None);
    }

    #[test]
    fn check_d3d12_recusa_pasta_vazia_e_dll_sem_assinatura() {
        let base = std::env::temp_dir().join(format!("acontese-d3d12-check-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(&base).unwrap();
        assert!(nvidia::check_d3d12(&base).is_err());

        std::fs::write(base.join("D3D12Core.dll"), b"falsa").unwrap();
        assert!(nvidia::check_d3d12(&base).is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    #[ignore = "baixa da internet (nuget.org) para validar WinVerifyTrust oficial da Microsoft"]
    fn d3d12_download_oficial_microsoft_passa_wintrust() {
        let dest = std::env::temp_dir().join(format!("acontese-d3d12-real-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dest);
        let msg = d3d12_download(&dest, &mut |_, _, _| {}).expect("download Agility SDK oficial deve passar WinVerifyTrust");
        assert!(dest.join("D3D12Core.dll").is_file(), "{msg}");
        assert!(dest.join("d3d12SDKLayers.dll").is_file(), "{msg}");
        nvidia::check_d3d12(&dest).expect("check_d3d12 deve aprovar as DLLs oficiais");
        let _ = std::fs::remove_dir_all(&dest);
    }
}
