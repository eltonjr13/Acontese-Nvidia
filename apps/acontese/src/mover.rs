//! TUDO NA PASTA DO LAUNCHER: traz os dados (saves e logs), o cache de shaders, os arquivos da NVIDIA e as
//! configurações do F1 para a pasta do launcher, movendo o que já existe. Os shaders preparados e os saves vão junto:
//! trocar só os caminhos deixaria tudo para trás. Na mesma unidade é só renomear; de outra unidade, copia tudo, confere
//! os tamanhos e só então apaga a origem. Uma pasta de destino que já tem arquivos não é misturada nem sobrescrita.

use std::path::{Path, PathBuf};

use crate::config;

/// Os arquivos de `pasta`, com o tamanho de cada um.
fn arquivos(pasta: &Path, saida: &mut Vec<(PathBuf, u64)>) -> std::io::Result<()> {
    for entrada in std::fs::read_dir(pasta)? {
        let entrada = entrada?;
        let tipo = entrada.file_type()?;
        if tipo.is_dir() {
            arquivos(&entrada.path(), saida)?;
        } else {
            saida.push((entrada.path(), entrada.metadata()?.len()));
        }
    }
    Ok(())
}

fn tem_arquivos(pasta: &Path) -> bool {
    std::fs::read_dir(pasta).is_ok_and(|mut d| d.next().is_some())
}

/// Move a pasta `de` para `para`. Nada a fazer se é a mesma, ou se `de` não existe. `progresso(feitos, total)` em bytes,
/// na cópia entre unidades.
pub fn mover_pasta(de: &Path, para: &Path, progresso: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    mover_pasta_com(de, para, true, progresso)
}

/// [`mover_pasta`]; `renomear = false` força a cópia (os testes a exercitam sem precisar de outra unidade).
fn mover_pasta_com(de: &Path, para: &Path, renomear: bool, progresso: &mut dyn FnMut(u64, u64)) -> Result<(), String> {
    if config::mesmo_caminho(de, para) || !de.exists() {
        return Ok(());
    }
    if config::dentro_de(para, de) || config::dentro_de(de, para) {
        return Err(format!("{} e {} ficam uma dentro da outra: nada foi movido", de.display(), para.display()));
    }
    if tem_arquivos(para) {
        return Err(format!("{} já tem arquivos: nada foi movido (nada é misturado nem sobrescrito)", para.display()));
    }
    if let Some(p) = para.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("não deu para criar {}: {e}", p.display()))?;
    }
    let _ = std::fs::remove_dir(para);
    if renomear && std::fs::rename(de, para).is_ok() {
        return Ok(());
    }
    // Outra unidade: copia, confere e só então apaga a origem. Se algo falhar, a cópia pela metade sai e a origem fica.
    let mut lista = Vec::new();
    arquivos(de, &mut lista).map_err(|e| format!("não deu para ler {}: {e}", de.display()))?;
    let total: u64 = lista.iter().map(|(_, n)| n).sum();
    let mut feitos = 0u64;
    let copiar = |origem: &Path, n: u64, feitos: &mut u64, progresso: &mut dyn FnMut(u64, u64)| -> Result<(), String> {
        let resto = origem.strip_prefix(de).map_err(|e| e.to_string())?;
        let alvo = para.join(resto);
        if let Some(p) = alvo.parent() {
            std::fs::create_dir_all(p).map_err(|e| format!("não deu para criar {}: {e}", p.display()))?;
        }
        let copiados = std::fs::copy(origem, &alvo).map_err(|e| format!("não deu para copiar {}: {e}", origem.display()))?;
        if copiados != n {
            return Err(format!("{}: copiou {copiados} de {n} bytes", origem.display()));
        }
        *feitos += n;
        progresso(*feitos, total);
        Ok(())
    };
    for (origem, n) in &lista {
        if let Err(e) = copiar(origem, *n, &mut feitos, progresso) {
            let _ = std::fs::remove_dir_all(para);
            return Err(e);
        }
    }
    std::fs::remove_dir_all(de).map_err(|e| {
        format!("tudo foi copiado para {}, mas não deu para apagar {} ({e}): apague à mão", para.display(), de.display())
    })
}

/// Depois de mover `de`: apaga as pastas que ficaram vazias acima dela (até 3 níveis; nunca a raiz de uma unidade, e
/// nunca uma pasta com qualquer coisa dentro).
pub fn limpar_vazias(de: &Path) {
    let mut pasta = de.parent();
    for _ in 0..3 {
        let Some(p) = pasta else { break };
        if p.parent().is_none() || std::fs::remove_dir(p).is_err() {
            break;
        }
        pasta = p.parent();
    }
}

/// Move o arquivo `de` para `para` (as configurações do F1). Nada a fazer se é o mesmo, ou se `de` não existe; não
/// sobrescreve um arquivo que já existe em `para`.
pub fn mover_arquivo(de: &Path, para: &Path) -> Result<(), String> {
    if config::mesmo_caminho(de, para) || !de.is_file() {
        return Ok(());
    }
    if para.exists() {
        return Err(format!("{} já existe: nada foi movido", para.display()));
    }
    if let Some(p) = para.parent() {
        std::fs::create_dir_all(p).map_err(|e| format!("não deu para criar {}: {e}", p.display()))?;
    }
    if std::fs::rename(de, para).is_ok() {
        return Ok(());
    }
    std::fs::copy(de, para).map_err(|e| format!("não deu para copiar {}: {e}", de.display()))?;
    std::fs::remove_file(de).map_err(|e| format!("copiado para {}, mas não deu para apagar {} ({e})", para.display(), de.display()))
}

#[cfg(test)]
mod tests {
    use super::{mover_arquivo, mover_pasta, mover_pasta_com};
    use std::path::{Path, PathBuf};

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("acontese-mover-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn cache_falso(em: &Path) {
        std::fs::create_dir_all(em.join("shaders").join("ab")).unwrap();
        std::fs::write(em.join("shaders").join("ab").join("1"), vec![7u8; 5000]).unwrap();
        std::fs::write(em.join("acontese-preparo.txt"), "motor=pe 1 2\nshaders=1\n").unwrap();
    }

    /// Copiando (como entre unidades): tudo chega com o mesmo conteúdo, a origem some e o andamento chega ao total.
    #[test]
    fn move_copiando_e_apaga_a_origem() {
        let base = pasta("copia");
        let (de, para) = (base.join("E").join("cache"), base.join("G").join("acontese").join("cache"));
        cache_falso(&de);
        let mut ultimo = (0, 0);
        mover_pasta_com(&de, &para, false, &mut |f, t| ultimo = (f, t)).unwrap();
        assert!(!de.exists());
        assert_eq!(std::fs::read(para.join("shaders").join("ab").join("1")).unwrap(), vec![7u8; 5000]);
        assert!(para.join("acontese-preparo.txt").is_file());
        assert_eq!(ultimo.0, ultimo.1);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Renomeando (mesma unidade), e os casos em que nada se move.
    #[test]
    fn move_renomeando_e_recusa_misturar() {
        let base = pasta("renomeia");
        let (de, para) = (base.join("velho"), base.join("novo").join("dados"));
        cache_falso(&de);
        mover_pasta(&de, &para, &mut |_, _| {}).unwrap();
        assert!(!de.exists() && para.join("acontese-preparo.txt").is_file());
        // Já no lugar, ou sem origem: nada a fazer.
        mover_pasta(&para, &para, &mut |_, _| {}).unwrap();
        mover_pasta(&base.join("nao-existe"), &base.join("x"), &mut |_, _| {}).unwrap();
        // Destino com arquivos: recusa, e a origem fica.
        let outro = base.join("outro");
        cache_falso(&outro);
        assert!(mover_pasta(&outro, &para, &mut |_, _| {}).is_err());
        assert!(outro.join("acontese-preparo.txt").is_file());
        // Uma dentro da outra: recusa.
        assert!(mover_pasta(&outro, &outro.join("dentro"), &mut |_, _| {}).is_err());
        // O arquivo do F1.
        let f1 = base.join("config").join("acontese.txt");
        std::fs::create_dir_all(f1.parent().unwrap()).unwrap();
        std::fs::write(&f1, "VICTORY_DLSS=quality\r\n").unwrap();
        let novo_f1 = base.join("novo").join("config").join("acontese.txt");
        mover_arquivo(&f1, &novo_f1).unwrap();
        assert!(!f1.exists() && novo_f1.is_file());
        // A pasta que ficou vazia sai; a que tem algo dentro fica.
        super::limpar_vazias(&f1);
        assert!(!base.join("config").exists());
        assert!(base.exists());
        let _ = std::fs::remove_dir_all(&base);
    }
}
