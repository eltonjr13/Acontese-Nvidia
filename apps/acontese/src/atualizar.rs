//! Atualização automática pelas Releases do GitHub. O launcher confere a última Release do repositório, baixa o pacote
//! (um zip com `AconteseNvidia.exe` e `engine/victory.exe`) e a assinatura dele, confere a assinatura (ECDSA P-256 sobre
//! o SHA-256 do zip, pela CNG do Windows, com a chave pública embutida aqui) e só então troca os arquivos. A chave
//! privada fica só com quem publica: `--gerar-chave` cria o par e `--assinar` assina o pacote
//! (`scripts/empacotar-acontese.ps1`).

use std::path::{Path, PathBuf};

use crate::{config, install, launch, net};

/// O repositório das Releases (vazio quando desativado).
pub const REPO: &str = "baianoleek/Acontese-Nvidia";

/// A chave pública que confere os pacotes (`BCRYPT_ECCPUBLIC_BLOB` da P-256, em hex: "ECS1", 32, X, Y), criada com
/// `--gerar-chave` em 28/11/2026 (o mesmo par das v0.2–v1.0). Vazia: atualizações remotas e conferência desativadas.
const CHAVE_PUBLICA: &str = "4543533120000000b626cb1c8e83567562622194c643db9197cceebbe640c38e55f3c927eb9971affbe3f432d67ea6fb32a988c8966624a852e165dfd2aeacdef187cb01d4edb916";

/// O que um pacote pode trazer; nada fora disso é instalado.
const ARQUIVOS: [&str; 2] = ["AconteseNvidia.exe", "engine/victory.exe"];

/// Uma Release mais nova que esta versão.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Versao {
    pub tag: String,
    pub nome: String,
    pub notas: String,
    /// O zip (endereço e tamanho).
    pub pacote: Option<(String, u64)>,
    /// A assinatura do zip (`.zip.sig`).
    pub assinatura: Option<String>,
}

pub fn versao_atual() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

/// Se este launcher tem uma chave válida para conferir e instalar sozinho (conferida uma vez pela CNG).
pub fn configurada() -> bool {
    static VALIDA: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *VALIDA.get_or_init(|| de_hex(CHAVE_PUBLICA).is_some_and(|bloco| cng::publica_valida(&bloco)))
}

pub fn pagina_das_releases() -> String {
    format!("https://github.com/{REPO}/releases")
}

/// O código-fonte desta versão no GitHub (o motor e o launcher, na tag da Release).
pub fn pagina_do_codigo() -> String {
    format!("https://github.com/{REPO}/tree/v{}", versao_atual())
}

/// O zip do código-fonte desta versão, que o GitHub monta da tag.
pub fn zip_do_codigo() -> String {
    format!("https://github.com/{REPO}/archive/refs/tags/v{}.zip", versao_atual())
}

/// "v0.2.10" → (0, 2, 10).
fn numeros(v: &str) -> Option<(u32, u32, u32)> {
    let v = v.trim().trim_start_matches(['v', 'V']);
    let mut partes = v.split(['.', '-', '+']);
    let maior = partes.next()?.parse().ok()?;
    let menor = partes.next().unwrap_or("0").parse().ok()?;
    let correcao = partes.next().unwrap_or("0").parse().ok()?;
    Some((maior, menor, correcao))
}

/// Se a versão `tag` é mais nova que `atual`.
pub fn mais_nova(tag: &str, atual: &str) -> bool {
    matches!((numeros(tag), numeros(atual)), (Some(a), Some(b)) if a > b)
}

/// A última Release do GitHub, se for mais nova que esta versão (`None`: em dia, ou nenhuma Release ainda).
pub fn procurar() -> Result<Option<Versao>, String> {
    Ok(ultima_release()?.filter(|v| mais_nova(&v.tag, versao_atual())))
}

/// A última Release do GitHub, qualquer que seja a versão (`None`: nenhuma Release ainda ou sem repositório).
fn ultima_release() -> Result<Option<Versao>, String> {
    if REPO.is_empty() {
        return Ok(None);
    }
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let r = net::get(&url, None, true, &mut |_| {})?;
    match r.status {
        200 => {}
        404 => return Ok(None),
        403 | 429 => return Err("o GitHub pediu para esperar (limite de consultas): tente mais tarde".to_owned()),
        s => return Err(format!("o GitHub respondeu HTTP {s}")),
    }
    let v: serde_json::Value = serde_json::from_slice(&r.body).map_err(|e| format!("resposta do GitHub inesperada: {e}"))?;
    let tag = v["tag_name"].as_str().unwrap_or_default().to_owned();
    let mut versao = Versao {
        nome: v["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(&tag).to_owned(),
        notas: v["body"].as_str().unwrap_or_default().to_owned(),
        tag,
        ..Versao::default()
    };
    for a in v["assets"].as_array().into_iter().flatten() {
        let nome = a["name"].as_str().unwrap_or_default();
        let url = a["browser_download_url"].as_str().unwrap_or_default().to_owned();
        if nome.starts_with("AconteseNvidia") && nome.ends_with(".zip") {
            versao.pacote = Some((url, a["size"].as_u64().unwrap_or(0)));
        } else if nome.starts_with("AconteseNvidia") && nome.ends_with(".zip.sig") {
            versao.assinatura = Some(url);
        }
    }
    Ok(Some(versao))
}

/// Baixa o pacote e a assinatura da Release `v`, confere a assinatura e volta os arquivos conhecidos do pacote (`ARQUIVOS`,
/// com os nomes em `/`). Nada é gravado aqui. `progresso(feito, total, texto)`.
fn baixar_conferido(v: &Versao, progresso: &mut dyn FnMut(u64, u64, &str)) -> Result<Vec<(String, Vec<u8>)>, String> {
    if !configurada() {
        return Err("esta versão ainda não confere pacotes: baixe a nova nas Releases".to_owned());
    }
    let (url, tamanho) = v.pacote.clone().ok_or("a Release não tem o pacote do launcher")?;
    let url_assinatura = v.assinatura.clone().ok_or("a Release não tem a assinatura do pacote")?;
    // Só das Releases deste repositório.
    let origem = format!("https://github.com/{REPO}/releases/download/");
    if !url.starts_with(&origem) || !url_assinatura.starts_with(&origem) {
        return Err("o pacote não vem das Releases do repositório: nada foi instalado".to_owned());
    }
    progresso(0, tamanho, "baixando a assinatura…");
    let r = net::get(&url_assinatura, None, true, &mut |_| {})?;
    if r.status != 200 {
        return Err(format!("assinatura: o GitHub respondeu HTTP {}", r.status));
    }
    let assinatura = de_hex(String::from_utf8_lossy(&r.body).trim()).ok_or("assinatura em formato inesperado")?;
    let texto = format!("baixando a versão {}", v.tag);
    let r = net::get(&url, None, true, &mut |n| progresso(n, tamanho, &texto))?;
    if r.status != 200 {
        return Err(format!("pacote: o GitHub respondeu HTTP {}", r.status));
    }
    progresso(tamanho, tamanho, "conferindo a assinatura…");
    let publica = de_hex(CHAVE_PUBLICA).ok_or("a chave pública embutida é inválida")?;
    if !verificar(&r.body, &assinatura, &publica) {
        return Err("a assinatura do pacote não confere: nada foi instalado".to_owned());
    }
    Ok(install::ler_zip(&r.body)?.into_iter().filter(|(nome, _)| ARQUIVOS.contains(&nome.as_str())).collect())
}

/// Baixa da última Release só o motor (`engine/victory.exe`), conferido pela assinatura do pacote, e o põe em `destino`
/// (o motor que o launcher usa). Para quem extraiu só o launcher ou perdeu a pasta `engine`. Volta a versão.
pub fn baixar_motor(destino: &Path, progresso: &mut dyn FnMut(u64, u64, &str)) -> Result<String, String> {
    let v = ultima_release()?.ok_or("ainda não há Release no GitHub")?;
    let motor = baixar_conferido(&v, progresso)?
        .into_iter()
        .find(|(nome, _)| nome == "engine/victory.exe")
        .ok_or("o pacote da Release não traz o motor")?
        .1;
    if launch::game_running() {
        return Err("feche o jogo antes de trocar o motor".to_owned());
    }
    progresso(1, 1, "pondo o motor no lugar…");
    trocar(&[(destino.to_path_buf(), motor)])?;
    Ok(v.tag)
}

/// Baixa, confere e troca os arquivos: o launcher no lugar deste exe e o motor no lugar de `motor`, o que o launcher usa
/// (o da pasta `engine` ao lado, ou o de uma pasta escolhida). O que vier igual ao que já está não é regravado: o motor
/// igual continua o mesmo arquivo, e os shaders preparados continuam valendo. `progresso(feito, total, texto)`. Volta o
/// caminho do launcher novo, para reabrir.
pub fn instalar(v: &Versao, motor: &Path, progresso: &mut dyn FnMut(u64, u64, &str)) -> Result<PathBuf, String> {
    let conferidos = baixar_conferido(v, progresso)?;
    aplicar(conferidos, motor, progresso)
}

/// O nome `AconteseNvidia-v0.3.1.zip` → "v0.3.1" (o navegador pode ter posto " (1)" no fim; isso é ignorado).
pub fn versao_do_nome(zip: &Path) -> Option<String> {
    let nome = zip.file_name()?.to_string_lossy().into_owned();
    let resto = nome.strip_prefix("AconteseNvidia-v")?;
    let numero: String = resto.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
    let numero = numero.trim_end_matches('.');
    (!numero.is_empty() && numeros(numero).is_some()).then(|| format!("v{numero}"))
}

/// Confere um zip baixado à mão: a versão pelo nome (tem que ser mais nova que `atual`; igual ou mais velha é recusada),
/// o `.sig` ao lado (obrigatório) contra a chave `publica`. Volta a versão e o conteúdo do zip, ainda não lido.
fn verificar_pacote(zip: &Path, publica: &[u8], atual: &str) -> Result<(String, Vec<u8>), String> {
    let tag = versao_do_nome(zip).ok_or("o nome do arquivo precisa ser AconteseNvidia-vX.Y.Z.zip, como sai das Releases")?;
    if !mais_nova(&tag, atual) {
        return Err(format!("o pacote é a {tag} e este launcher já é a v{atual}: só instalo versão mais nova. Nada foi instalado"));
    }
    let mut sig = zip.as_os_str().to_owned();
    sig.push(".sig");
    let sig = PathBuf::from(sig);
    let texto = std::fs::read_to_string(&sig)
        .map_err(|_| format!("falta a assinatura {}: baixe o .zip.sig da mesma Release e ponha ao lado do zip. Nada foi instalado", sig.display()))?;
    let assinatura = de_hex(texto.trim()).ok_or("a assinatura (.sig) está em formato inesperado. Nada foi instalado")?;
    let dados = std::fs::read(zip).map_err(|e| format!("não deu para ler {}: {e}", zip.display()))?;
    if !verificar(&dados, &assinatura, publica) {
        return Err("a assinatura NÃO confere com a chave do AconteseNvidia: pacote alterado ou de outra fonte. Nada foi instalado".to_owned());
    }
    Ok((tag, dados))
}

/// Instala um zip baixado à mão (a assinatura é obrigatória: `verificar_pacote`), pelo mesmo caminho da atualização
/// online. Volta o launcher novo (para reabrir) e a versão.
pub fn instalar_de_arquivo(zip: &Path, motor: &Path, progresso: &mut dyn FnMut(u64, u64, &str)) -> Result<(PathBuf, String), String> {
    if !configurada() {
        return Err("esta versão ainda não confere pacotes: baixe a nova nas Releases".to_owned());
    }
    let publica = de_hex(CHAVE_PUBLICA).ok_or("a chave pública embutida é inválida")?;
    progresso(0, 1, "conferindo a assinatura…");
    let (tag, dados) = verificar_pacote(zip, &publica, versao_atual())?;
    let conferidos: Vec<(String, Vec<u8>)> =
        install::ler_zip(&dados)?.into_iter().filter(|(nome, _)| ARQUIVOS.contains(&nome.as_str())).collect();
    Ok((aplicar(conferidos, motor, progresso)?, tag))
}

/// Põe no lugar os arquivos já conferidos: o launcher no lugar deste exe e o motor em `motor`.
fn aplicar(conferidos: Vec<(String, Vec<u8>)>, motor: &Path, progresso: &mut dyn FnMut(u64, u64, &str)) -> Result<PathBuf, String> {
    let launcher = std::env::current_exe().map_err(|e| format!("não deu para achar este launcher: {e}"))?;
    let novos: Vec<(PathBuf, Vec<u8>)> = conferidos
        .into_iter()
        .filter_map(|(nome, dados)| match nome.as_str() {
            "AconteseNvidia.exe" => Some((launcher.clone(), dados)),
            "engine/victory.exe" if !motor.as_os_str().is_empty() => Some((motor.to_path_buf(), dados)),
            _ => None,
        })
        .collect();
    if !novos.iter().any(|(p, _)| *p == launcher) {
        return Err("o pacote não traz o launcher".to_owned());
    }
    if novos.iter().any(|(p, dados)| p == motor && std::fs::read(p).ok().as_ref() != Some(dados)) && launch::game_running() {
        return Err("feche o jogo antes de atualizar".to_owned());
    }
    progresso(1, 1, "trocando os arquivos…");
    trocar(&novos)?;
    Ok(launcher)
}

fn velho(p: &Path) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(".velho");
    PathBuf::from(s)
}

/// O arquivo atual vira `.velho` (o Windows deixa renomear um exe aberto) e o novo entra no lugar. Se algo falhar no
/// meio, volta tudo como estava. Um arquivo igual ao novo fica como está (nem a data muda).
fn trocar(novos: &[(PathBuf, Vec<u8>)]) -> Result<(), String> {
    let desfazer = |feitos: &[&PathBuf]| {
        for d in feitos {
            let _ = std::fs::remove_file(d);
            let _ = std::fs::rename(velho(d), d);
        }
    };
    let mut feitos: Vec<&PathBuf> = Vec::new();
    for (destino, dados) in novos {
        if std::fs::read(destino).is_ok_and(|atual| atual == *dados) {
            continue;
        }
        let antigo = velho(destino);
        let _ = std::fs::remove_file(&antigo);
        if let Some(p) = destino.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let tinha = destino.exists();
        if tinha && let Err(e) = std::fs::rename(destino, &antigo) {
            desfazer(&feitos);
            return Err(format!("não deu para trocar {}: {e}", destino.display()));
        }
        if let Err(e) = std::fs::write(destino, dados) {
            if tinha {
                let _ = std::fs::rename(&antigo, destino);
            }
            desfazer(&feitos);
            return Err(format!("não deu para gravar {}: {e}", destino.display()));
        }
        feitos.push(destino);
    }
    Ok(())
}

/// Ao abrir: apaga os `.velho` de uma atualização anterior (o launcher velho já fechou): os deste exe, os da pasta dele
/// e o do motor que ele usa (`motor`, que pode estar numa pasta escolhida).
pub fn limpar_restos(motor: &Path) {
    let pasta = config::exe_dir();
    let mut usados: Vec<PathBuf> = ARQUIVOS.iter().map(|nome| pasta.join(nome)).collect();
    usados.extend(std::env::current_exe().ok());
    if !motor.as_os_str().is_empty() {
        usados.push(motor.to_path_buf());
    }
    for p in usados {
        let _ = std::fs::remove_file(velho(&p));
    }
}

pub fn para_hex(dados: &[u8]) -> String {
    dados.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn de_hex(s: &str) -> Option<Vec<u8>> {
    let s = s.trim();
    if s.is_empty() || !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

/// Se `assinatura` é de `dados` pela chave `publica`.
pub fn verificar(dados: &[u8], assinatura: &[u8], publica: &[u8]) -> bool {
    cng::sha256(dados).is_ok_and(|h| cng::verificar(publica, &h, assinatura))
}

/// `--gerar-chave <pasta>`: cria o par. A privada vai para `<pasta>\acontese-chave-privada.bin` (guarde com cuidado,
/// fora do repositório e com cópia: sem ela não sai atualização) e a pública para `acontese-chave-publica.txt` (essa
/// vai no código, em `CHAVE_PUBLICA`). Nunca sobrescreve uma chave que já existe.
pub fn gerar_chave(pasta: &Path) -> Result<(PathBuf, PathBuf), String> {
    let privada = pasta.join("acontese-chave-privada.bin");
    let publica = pasta.join("acontese-chave-publica.txt");
    if privada.exists() {
        return Err(format!("já existe {}: não sobrescrevo uma chave", privada.display()));
    }
    let (bloco_privado, bloco_publico) = cng::gerar()?;
    std::fs::create_dir_all(pasta).map_err(|e| format!("não deu para criar {}: {e}", pasta.display()))?;
    std::fs::write(&privada, bloco_privado).map_err(|e| format!("não deu para gravar a chave privada: {e}"))?;
    std::fs::write(&publica, para_hex(&bloco_publico)).map_err(|e| format!("não deu para gravar a chave pública: {e}"))?;
    Ok((privada, publica))
}

/// `--conferir <pacote.zip>`: confere `<pacote.zip>.sig` com a chave pública embutida neste launcher, como a
/// atualização faria (o script de empacotar roda depois de assinar: nenhuma Release sai sem conferir).
pub fn conferir_pacote(zip: &Path) -> Result<(), String> {
    let publica = de_hex(CHAVE_PUBLICA).ok_or("este launcher não tem chave pública")?;
    let dados = std::fs::read(zip).map_err(|e| format!("não deu para ler {}: {e}", zip.display()))?;
    let mut sig = zip.as_os_str().to_owned();
    sig.push(".sig");
    let texto = std::fs::read_to_string(&sig).map_err(|e| format!("não deu para ler a assinatura: {e}"))?;
    let assinatura = de_hex(texto.trim()).ok_or("assinatura em formato inesperado")?;
    if verificar(&dados, &assinatura, &publica) {
        Ok(())
    } else {
        Err("a assinatura NÃO confere com a chave pública deste launcher".to_owned())
    }
}

/// `--assinar <pacote.zip> <chave-privada.bin>`: grava `<pacote.zip>.sig`, a assinatura em hex.
pub fn assinar_pacote(zip: &Path, chave: &Path) -> Result<PathBuf, String> {
    let dados = std::fs::read(zip).map_err(|e| format!("não deu para ler {}: {e}", zip.display()))?;
    let privada = std::fs::read(chave).map_err(|e| format!("não deu para ler a chave privada: {e}"))?;
    let assinatura = cng::assinar(&privada, &cng::sha256(&dados)?)?;
    let mut saida = zip.as_os_str().to_owned();
    saida.push(".sig");
    let saida = PathBuf::from(saida);
    std::fs::write(&saida, para_hex(&assinatura)).map_err(|e| format!("não deu para gravar {}: {e}", saida.display()))?;
    Ok(saida)
}

/// A CNG do Windows (bcrypt.dll): SHA-256 e ECDSA P-256.
mod cng {
    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_ALG_HANDLE, BCRYPT_ECCPRIVATE_BLOB, BCRYPT_ECCPUBLIC_BLOB, BCRYPT_ECDSA_P256_ALGORITHM, BCRYPT_KEY_HANDLE,
        BCRYPT_SHA256_ALGORITHM, BCryptCloseAlgorithmProvider, BCryptDestroyKey, BCryptExportKey, BCryptFinalizeKeyPair,
        BCryptGenerateKeyPair, BCryptHash, BCryptImportKeyPair, BCryptOpenAlgorithmProvider, BCryptSignHash,
        BCryptVerifySignature,
    };
    use windows_sys::core::PCWSTR;

    struct Alg(BCRYPT_ALG_HANDLE);
    impl Drop for Alg {
        fn drop(&mut self) {
            // SAFETY: handle aberto por `abrir`, fechado uma vez.
            unsafe { BCryptCloseAlgorithmProvider(self.0, 0) };
        }
    }

    struct Chave(BCRYPT_KEY_HANDLE);
    impl Drop for Chave {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: handle de chave da CNG, destruído uma vez.
                unsafe { BCryptDestroyKey(self.0) };
            }
        }
    }

    fn ok(status: i32, o_que: &str) -> Result<(), String> {
        if status >= 0 { Ok(()) } else { Err(format!("{o_que}: NTSTATUS 0x{:08X}", status as u32)) }
    }

    fn abrir(algoritmo: PCWSTR) -> Result<Alg, String> {
        let mut h: BCRYPT_ALG_HANDLE = std::ptr::null_mut();
        // SAFETY: o nome do algoritmo é uma constante da CNG; o handle é nosso.
        ok(unsafe { BCryptOpenAlgorithmProvider(&mut h, algoritmo, std::ptr::null(), 0) }, "BCryptOpenAlgorithmProvider")?;
        Ok(Alg(h))
    }

    pub fn sha256(dados: &[u8]) -> Result<[u8; 32], String> {
        let alg = abrir(BCRYPT_SHA256_ALGORITHM)?;
        let mut saida = [0u8; 32];
        // SAFETY: entrada e saída com os tamanhos certos.
        ok(
            unsafe { BCryptHash(alg.0, std::ptr::null(), 0, dados.as_ptr(), dados.len() as u32, saida.as_mut_ptr(), 32) },
            "BCryptHash",
        )?;
        Ok(saida)
    }

    fn exportar(chave: &Chave, tipo: PCWSTR) -> Result<Vec<u8>, String> {
        let mut n = 0u32;
        // SAFETY: primeiro só o tamanho, depois o bloco num buffer desse tamanho.
        unsafe {
            ok(BCryptExportKey(chave.0, std::ptr::null_mut(), tipo, std::ptr::null_mut(), 0, &mut n, 0), "BCryptExportKey")?;
            let mut bloco = vec![0u8; n as usize];
            ok(BCryptExportKey(chave.0, std::ptr::null_mut(), tipo, bloco.as_mut_ptr(), n, &mut n, 0), "BCryptExportKey")?;
            bloco.truncate(n as usize);
            Ok(bloco)
        }
    }

    fn importar(bloco: &[u8], tipo: PCWSTR) -> Result<Chave, String> {
        let alg = abrir(BCRYPT_ECDSA_P256_ALGORITHM)?;
        let mut chave = Chave(std::ptr::null_mut());
        // SAFETY: o bloco é lido só no tamanho dado.
        ok(
            unsafe {
                BCryptImportKeyPair(alg.0, std::ptr::null_mut(), tipo, &mut chave.0, bloco.as_ptr(), bloco.len() as u32, 0)
            },
            "BCryptImportKeyPair",
        )?;
        Ok(chave)
    }

    /// Um par novo: (bloco privado, bloco público).
    pub fn gerar() -> Result<(Vec<u8>, Vec<u8>), String> {
        let alg = abrir(BCRYPT_ECDSA_P256_ALGORITHM)?;
        let mut chave = Chave(std::ptr::null_mut());
        // SAFETY: geração e fechamento do par no handle nosso.
        unsafe {
            ok(BCryptGenerateKeyPair(alg.0, &mut chave.0, 256, 0), "BCryptGenerateKeyPair")?;
            ok(BCryptFinalizeKeyPair(chave.0, 0), "BCryptFinalizeKeyPair")?;
        }
        Ok((exportar(&chave, BCRYPT_ECCPRIVATE_BLOB)?, exportar(&chave, BCRYPT_ECCPUBLIC_BLOB)?))
    }

    pub fn assinar(privada: &[u8], hash: &[u8; 32]) -> Result<Vec<u8>, String> {
        let chave = importar(privada, BCRYPT_ECCPRIVATE_BLOB)?;
        let mut n = 0u32;
        // SAFETY: primeiro o tamanho da assinatura, depois a assinatura num buffer desse tamanho.
        unsafe {
            ok(BCryptSignHash(chave.0, std::ptr::null(), hash.as_ptr(), 32, std::ptr::null_mut(), 0, &mut n, 0), "BCryptSignHash")?;
            let mut assinatura = vec![0u8; n as usize];
            ok(BCryptSignHash(chave.0, std::ptr::null(), hash.as_ptr(), 32, assinatura.as_mut_ptr(), n, &mut n, 0), "BCryptSignHash")?;
            assinatura.truncate(n as usize);
            Ok(assinatura)
        }
    }

    /// Se o bloco é uma chave pública P-256 que a CNG aceita.
    pub fn publica_valida(publica: &[u8]) -> bool {
        importar(publica, BCRYPT_ECCPUBLIC_BLOB).is_ok()
    }

    pub fn verificar(publica: &[u8], hash: &[u8; 32], assinatura: &[u8]) -> bool {
        let Ok(chave) = importar(publica, BCRYPT_ECCPUBLIC_BLOB) else { return false };
        // SAFETY: hash e assinatura lidos só nos tamanhos dados.
        unsafe {
            BCryptVerifySignature(chave.0, std::ptr::null(), hash.as_ptr(), 32, assinatura.as_ptr(), assinatura.len() as u32, 0) == 0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CHAVE_PUBLICA, assinar_pacote, cng, de_hex, gerar_chave, mais_nova, para_hex, trocar, velho, verificar, verificar_pacote, versao_do_nome};

    /// Atualizar com o motor igual não mexe nele (a data fica, e o preparo dos shaders continua valendo); o que mudou é
    /// trocado, e o anterior fica como `.velho` até a próxima abertura.
    #[test]
    fn trocar_nao_mexe_no_que_e_igual() {
        let p = std::env::temp_dir().join(format!("acontese-trocar-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        let (igual, outro) = (p.join("victory.exe"), p.join("engine").join("outro.exe"));
        std::fs::write(&igual, b"MZ motor").unwrap();
        let antes = std::fs::metadata(&igual).unwrap().modified().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        trocar(&[(igual.clone(), b"MZ motor".to_vec()), (outro.clone(), b"MZ novo".to_vec())]).unwrap();
        assert_eq!(std::fs::metadata(&igual).unwrap().modified().unwrap(), antes);
        assert!(!velho(&igual).exists());
        assert_eq!(std::fs::read(&outro).unwrap(), b"MZ novo");
        trocar(&[(outro.clone(), b"MZ mais novo".to_vec())]).unwrap();
        assert_eq!(std::fs::read(velho(&outro)).unwrap(), b"MZ novo");
        assert_eq!(std::fs::read(&outro).unwrap(), b"MZ mais novo");
        let _ = std::fs::remove_dir_all(&p);
    }

    /// De ponta a ponta contra a Release publicada: acha a última, baixa, confere a assinatura e põe só o motor em
    /// `ACONTESE_MOTOR_DESTINO` (o motor de verdade tem 11 MB e começa com "MZ").
    #[test]
    #[ignore]
    fn baixa_o_motor_da_release() {
        let destino = std::path::PathBuf::from(std::env::var("ACONTESE_MOTOR_DESTINO").expect("ACONTESE_MOTOR_DESTINO"));
        let tag = super::baixar_motor(&destino, &mut |_, _, _| {}).unwrap();
        let motor = std::fs::read(&destino).unwrap();
        assert_eq!(&motor[..2], b"MZ");
        assert!(motor.len() > 5_000_000, "{} bytes", motor.len());
        println!("TAG={tag} BYTES={}", motor.len());
    }

    #[test]
    fn versao_pelo_nome_do_zip() {
        let v = |n: &str| versao_do_nome(std::path::Path::new(n));
        assert_eq!(v("AconteseNvidia-v0.3.1.zip").as_deref(), Some("v0.3.1"));
        assert_eq!(v(r"C:\Downloads\AconteseNvidia-v0.10.0 (1).zip").as_deref(), Some("v0.10.0"));
        assert_eq!(v("AconteseNvidia.zip"), None);
        assert_eq!(v("outro-v0.3.1.zip"), None);
        assert_eq!(v("AconteseNvidia-vx.zip"), None);
    }

    /// Zip baixado à mão: versão pelo nome, `.sig` obrigatório e conferido com a chave; nada passa sem isso.
    #[test]
    fn pacote_manual_exige_versao_nova_e_assinatura() {
        let pasta = std::env::temp_dir().join(format!("acontese-manual-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let (privada, publica) = gerar_chave(&pasta).unwrap();
        let publica = de_hex(&std::fs::read_to_string(publica).unwrap()).unwrap();
        let zip = pasta.join("AconteseNvidia-v9.9.9.zip");
        std::fs::write(&zip, b"pacote de teste").unwrap();
        let erro = |r: Result<(String, Vec<u8>), String>| r.unwrap_err();
        assert!(erro(verificar_pacote(&zip, &publica, "0.3.0")).contains("falta a assinatura"), "sem .sig: recusa");
        let sig = assinar_pacote(&zip, &privada).unwrap();
        let (tag, dados) = verificar_pacote(&zip, &publica, "0.3.0").unwrap();
        assert_eq!((tag.as_str(), dados.as_slice()), ("v9.9.9", b"pacote de teste".as_slice()));
        assert!(erro(verificar_pacote(&zip, &publica, "9.9.9")).contains("só instalo versão mais nova"), "igual: recusa");
        assert!(erro(verificar_pacote(&zip, &publica, "10.0.0")).contains("só instalo versão mais nova"), "mais velha: recusa");
        std::fs::write(&zip, b"pacote ALTERADO").unwrap();
        assert!(erro(verificar_pacote(&zip, &publica, "0.3.0")).contains("NÃO confere"), "zip alterado: recusa");
        std::fs::write(&zip, b"pacote de teste").unwrap();
        let (_, outra) = cng::gerar().unwrap();
        assert!(erro(verificar_pacote(&zip, &outra, "0.3.0")).contains("NÃO confere"), "outra chave: recusa");
        std::fs::write(&sig, "isto não é hex").unwrap();
        assert!(erro(verificar_pacote(&zip, &publica, "0.3.0")).contains("formato inesperado"));
        let sem_nome = pasta.join("pacote.zip");
        std::fs::write(&sem_nome, b"x").unwrap();
        assert!(erro(verificar_pacote(&sem_nome, &publica, "0.3.0")).contains("AconteseNvidia-vX.Y.Z.zip"));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    /// Quando `CHAVE_PUBLICA` estiver preenchida, valida o bloco P-256 da CNG; quando vazia, `configurada()` retorna false.
    #[test]
    fn chave_embutida_valida() {
        if CHAVE_PUBLICA.is_empty() {
            assert!(!super::configurada());
            return;
        }
        let bloco = de_hex(CHAVE_PUBLICA).expect("CHAVE_PUBLICA em hex");
        assert_eq!(bloco.len(), 8 + 32 + 32);
        assert_eq!(&bloco[..8], &[0x45, 0x43, 0x53, 0x31, 0x20, 0, 0, 0]);
        assert!(cng::publica_valida(&bloco));
        assert!(!verificar(b"qualquer coisa", &[0u8; 64], &bloco), "assinatura falsa não passa");
    }

    /// O caminho de quem publica, em arquivos: gerar as chaves, assinar um pacote e conferir com a pública salva.
    #[test]
    fn chaves_e_assinatura_em_arquivos() {
        let pasta = std::env::temp_dir().join(format!("acontese-chaves-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&pasta);
        let (privada, publica) = gerar_chave(&pasta).unwrap();
        assert!(gerar_chave(&pasta).is_err(), "não sobrescreve uma chave que já existe");
        let zip = pasta.join("AconteseNvidia-v9.9.9.zip");
        std::fs::write(&zip, b"pacote de teste").unwrap();
        let sig = assinar_pacote(&zip, &privada).unwrap();
        let assinatura = de_hex(&std::fs::read_to_string(&sig).unwrap()).unwrap();
        let publica = de_hex(&std::fs::read_to_string(&publica).unwrap()).unwrap();
        assert!(verificar(b"pacote de teste", &assinatura, &publica));
        assert!(!verificar(b"pacote de teste!", &assinatura, &publica));
        let _ = std::fs::remove_dir_all(&pasta);
    }

    #[test]
    fn versoes() {
        assert!(mais_nova("v0.2.0", "0.1.0"));
        assert!(mais_nova("v0.10.0", "0.9.9"));
        assert!(mais_nova("1.0", "0.9.9"));
        assert!(!mais_nova("v0.2.0", "0.2.0"));
        assert!(!mais_nova("v0.1.9", "0.2.0"));
        assert!(!mais_nova("lixo", "0.2.0"));
    }

    #[test]
    fn hex_ida_e_volta() {
        assert_eq!(para_hex(&[0x00, 0xab, 0xff]), "00abff");
        assert_eq!(de_hex("00abff"), Some(vec![0x00, 0xab, 0xff]));
        assert_eq!(de_hex("0g"), None);
        assert_eq!(de_hex("abc"), None);
    }

    /// Uma chave nova assina um pacote; a assinatura confere, e não confere se o pacote ou a chave mudam.
    #[test]
    fn assinatura_da_cng() {
        let (privada, publica) = cng::gerar().unwrap();
        let (_, outra) = cng::gerar().unwrap();
        let pacote = b"AconteseNvidia v0.2.0".to_vec();
        let assinatura = cng::assinar(&privada, &cng::sha256(&pacote).unwrap()).unwrap();
        assert_eq!(assinatura.len(), 64);
        assert!(verificar(&pacote, &assinatura, &publica));
        assert!(!verificar(b"AconteseNvidia v0.2.1", &assinatura, &publica));
        assert!(!verificar(&pacote, &assinatura, &outra));
    }
}
