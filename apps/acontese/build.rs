//! Põe no AconteseNvidia.exe o ícone (assets/acontese.ico, a marca original; o logo do jogo nunca vai no exe) e as
//! informações de versão (as que o Gerenciador de Tarefas e as Propriedades mostram), pelo rc.exe do Windows SDK. Sem
//! o rc.exe, o exe sai sem ícone e a compilação só avisa.

use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    let raiz = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default());
    let icone = raiz.join("assets").join("acontese.ico");
    println!("cargo:rerun-if-changed={}", icone.display());
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") || !icone.is_file() {
        return;
    }
    let versao = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    let partes: Vec<u32> = versao.split(['.', '-', '+']).take(3).map(|p| p.parse().unwrap_or(0)).collect();
    let numero = |i: usize| partes.get(i).copied().unwrap_or(0);
    let (a, b, c) = (numero(0), numero(1), numero(2));
    let saida = PathBuf::from(std::env::var("OUT_DIR").unwrap_or_default());
    let rc = saida.join("acontese.rc");
    let caminho_icone = icone.display().to_string().replace('\\', "\\\\");
    // Só ASCII no .rc (o rc.exe lê na página de código do sistema).
    let texto = format!(
        r#"1 ICON "{caminho_icone}"
1 VERSIONINFO
FILEVERSION {a},{b},{c},0
PRODUCTVERSION {a},{b},{c},0
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "041604B0"
    BEGIN
      VALUE "CompanyName", "VIctory Brasil"
      VALUE "FileDescription", "AconteseNvidia"
      VALUE "FileVersion", "{versao}"
      VALUE "InternalName", "AconteseNvidia"
      VALUE "LegalCopyright", "GPL-3.0-or-later"
      VALUE "OriginalFilename", "AconteseNvidia.exe"
      VALUE "ProductName", "AconteseNvidia"
      VALUE "ProductVersion", "{versao}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x0416, 1200
  END
END
"#
    );
    if std::fs::write(&rc, texto).is_err() {
        return;
    }
    let res = saida.join("acontese.res");
    let Some(compilador) = achar_rc() else {
        println!("cargo:warning=rc.exe (Windows SDK) não encontrado: o AconteseNvidia.exe sai sem ícone");
        return;
    };
    let ok = Command::new(&compilador).arg("/nologo").arg("/fo").arg(&res).arg(&rc).status().is_ok_and(|s| s.success());
    if ok {
        println!("cargo:rustc-link-arg-bins={}", res.display());
    } else {
        println!("cargo:warning=o rc.exe falhou: o AconteseNvidia.exe sai sem ícone");
    }
}

/// O rc.exe do PATH (o vcvars64 põe) ou o do Windows SDK mais novo instalado.
fn achar_rc() -> Option<PathBuf> {
    if Command::new("rc.exe").arg("/?").output().is_ok() {
        return Some(PathBuf::from("rc.exe"));
    }
    let base = Path::new(r"C:\Program Files (x86)\Windows Kits\10\bin");
    let mut versoes: Vec<PathBuf> = std::fs::read_dir(base)
        .ok()?
        .flatten()
        .map(|e| e.path().join("x64").join("rc.exe"))
        .filter(|p| p.is_file())
        .collect();
    versoes.sort();
    versoes.pop()
}
