//! Onde o launcher acha cada coisa: o jogo do usuário, o motor (`victory.exe`), dados, cache, os arquivos da NVIDIA e o
//! arquivo de configurações (o mesmo que o menu F1 do jogo grava).
//!
//! Portátil: a configuração fica ao lado do exe (`AconteseNvidia.toml`), e tudo o que está dentro da pasta do launcher é
//! guardado relativo a ela. Mover, copiar ou atualizar a pasta continua funcionando, e cada instalação usa as suas
//! coisas. Os padrões ficam numa subpasta `acontese\` (dados, cache, NVIDIA e configurações), que não se mistura com nada,
//! nem com a pasta `data` do jogo quando o launcher está dentro da pasta dele. O motor e o jogo são achados sozinhos, e
//! cada caminho pode ser trocado por uma pasta escolhida na INSTALAÇÃO.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// A configuração de cada instalação, ao lado do exe.
pub const ARQUIVO: &str = "AconteseNvidia.toml";

/// O executável do jogo, na pasta da cópia do usuário.
const JOGO_EXE: &str = "game_scarlett_master.exe";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Launcher {
    /// A pasta do jogo do usuário (a que tem `game_scarlett_master.exe`). Nunca distribuímos o jogo.
    pub game_dir: String,
    /// O motor: o `victory.exe` (por padrão, `engine\victory.exe` ao lado do launcher).
    pub engine: String,
    /// Saves e logs do jogo (`VICTORY_DATA_DIR`).
    pub data_dir: String,
    /// Shaders e pipelines traduzidos (`VICTORY_CACHE_DIR`).
    pub cache_dir: String,
    /// As 8 DLLs oficiais do NVIDIA Streamline (DLSS e frame gen).
    pub nvidia_dir: String,
    /// As configurações, linhas `VICTORY_X=valor`: o launcher e o menu F1 do jogo leem e gravam o mesmo arquivo.
    pub menu_file: String,
    /// Uma imagem escolhida para a capa; vazio = a arte da cópia do usuário (`xbs_splash.png` do pacote do Xbox), lida
    /// da pasta do jogo dele. Nada do jogo vai no launcher.
    pub capa: String,
}

fn texto(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

/// Os padrões de uma instalação em `base`.
fn padrao_em(base: &Path) -> Launcher {
    let nossa = base.join("acontese");
    Launcher {
        game_dir: String::new(),
        engine: texto(&base.join("engine").join("victory.exe")),
        data_dir: texto(&nossa.join("dados")),
        cache_dir: texto(&nossa.join("cache")),
        nvidia_dir: texto(&nossa.join("nvidia")),
        menu_file: texto(&nossa.join("config").join("acontese.txt")),
        capa: String::new(),
    }
}

impl Default for Launcher {
    fn default() -> Self {
        padrao_em(&exe_dir())
    }
}

/// A pasta do próprio launcher.
pub fn exe_dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)).unwrap_or_else(|| PathBuf::from("."))
}

/// A subpasta do launcher para o que é dele (o ícone VI dos atalhos e, por padrão, dados, cache e configurações).
pub fn nossa() -> PathBuf {
    exe_dir().join("acontese")
}

/// A configuração desta instalação: `AconteseNvidia.toml` ao lado do exe.
pub fn file() -> PathBuf {
    exe_dir().join(ARQUIVO)
}

/// A configuração das versões até a 0.2.2: uma só por usuário, com caminhos absolutos
/// (`%LOCALAPPDATA%\AconteseNvidia\launcher.toml`).
fn antiga() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("AconteseNvidia").join("launcher.toml"))
}

/// O `victory.exe` de uma pasta escolhida: o da subpasta `engine` (a pasta de uma instalação, como sai do zip) ou o da
/// própria pasta. O da `engine` vem antes: na pasta do jogo pode haver outro `victory.exe` solto. Sem nenhum dos dois, o
/// da própria pasta (o BAIXAR O MOTOR põe o motor ali).
pub fn motor_em(pasta: &Path) -> PathBuf {
    let na_engine = pasta.join("engine").join("victory.exe");
    if na_engine.is_file() { na_engine } else { pasta.join("victory.exe") }
}

/// A pasta do jogo a partir de uma pasta escolhida: ela mesma ou a `Content` de dentro (o app do Xbox instala o jogo em
/// `XboxGames\<jogo>\Content`). `None`: o jogo não está em nenhuma das duas.
pub fn jogo_em(pasta: &Path) -> Option<PathBuf> {
    [pasta.to_path_buf(), pasta.join("Content")].into_iter().find(|p| p.join(JOGO_EXE).is_file())
}

/// O resto de `caminho` depois de `base`, se `caminho` fica dentro dela (ou é ela). Sem diferenciar maiúsculas, como o
/// Windows, e com `\` ou `/`.
fn resto_em<'a>(caminho: &'a str, base: &Path) -> Option<&'a Path> {
    if caminho.is_empty() {
        return None;
    }
    let mut partes = Path::new(caminho).components();
    for b in base.components() {
        let p = partes.next()?;
        if p.as_os_str().to_string_lossy().to_lowercase() != b.as_os_str().to_string_lossy().to_lowercase() {
            return None;
        }
    }
    Some(partes.as_path())
}

/// Se `caminho` fica dentro de `base` (ou é ela).
fn dentro(caminho: &str, base: &Path) -> bool {
    resto_em(caminho, base).is_some()
}

/// Se `caminho` fica dentro de `base` (ou é ela), sem diferenciar maiúsculas.
pub fn dentro_de(caminho: &Path, base: &Path) -> bool {
    dentro(&caminho.to_string_lossy(), base)
}

/// Se os dois caminhos são o mesmo, sem diferenciar maiúsculas.
pub fn mesmo_caminho(a: &Path, b: &Path) -> bool {
    resto_em(&a.to_string_lossy(), b).is_some_and(|r| r.as_os_str().is_empty())
}

/// Os padrões desta instalação: o motor em `engine\` e o resto em `acontese\`, na pasta do launcher.
pub fn padrao_da_pasta() -> Launcher {
    padrao_em(&exe_dir())
}

/// `caminho` relativo a `base` quando fica dentro dela ("." para a própria pasta); senão, como está.
fn relativo_a(caminho: &str, base: &Path) -> String {
    match resto_em(caminho, base) {
        Some(r) if r.as_os_str().is_empty() => ".".to_owned(),
        Some(r) => texto(r),
        None => caminho.to_owned(),
    }
}

/// Um caminho guardado relativo volta absoluto, a partir de `base`.
fn absoluto_de(caminho: &str, base: &Path) -> String {
    if caminho.is_empty() || Path::new(caminho).is_absolute() {
        caminho.to_owned()
    } else if caminho == "." {
        texto(base)
    } else {
        texto(&base.join(caminho))
    }
}

impl Launcher {
    pub fn load() -> Self {
        Self::carregar_em(&exe_dir(), antiga().as_deref())
    }

    /// A configuração da instalação em `base`: a dela, se existe; senão os padrões da pasta, mais o que vale de uma
    /// configuração antiga (`antiga`). Dela vêm a pasta do jogo, a capa, os dados, o cache, a NVIDIA e as configurações
    /// do F1 que ainda existem (onde quer que estejam: são os shaders preparados e os saves de quem atualiza), e o motor
    /// se ficar dentro desta pasta (o zip traz o dele). O que não existe mais fica no padrão desta pasta. O TUDO NA PASTA
    /// DO LAUNCHER (`mover`) traz para cá o que ficou fora.
    fn carregar_em(base: &Path, antiga: Option<&Path>) -> Self {
        let ler = |p: &Path| std::fs::read_to_string(p).ok().and_then(|t| toml::from_str::<Launcher>(&t).ok());
        let mut cfg = match ler(&base.join(ARQUIVO)) {
            Some(c) => c.mapear(|s| absoluto_de(s, base)),
            None => {
                let mut c = padrao_em(base);
                if let Some(v) = antiga.and_then(ler) {
                    if Path::new(&v.game_dir).join(JOGO_EXE).is_file() {
                        c.game_dir.clone_from(&v.game_dir);
                    }
                    if !v.capa.is_empty() && Path::new(&v.capa).is_file() {
                        c.capa.clone_from(&v.capa);
                    }
                    if dentro(&v.engine, base) {
                        c.engine.clone_from(&v.engine);
                    }
                    let pares = [
                        (&mut c.data_dir, &v.data_dir),
                        (&mut c.cache_dir, &v.cache_dir),
                        (&mut c.nvidia_dir, &v.nvidia_dir),
                        (&mut c.menu_file, &v.menu_file),
                    ];
                    for (meu, dela) in pares {
                        if dentro(dela, base) || (!dela.is_empty() && Path::new(dela).exists()) {
                            meu.clone_from(dela);
                        }
                    }
                }
                c
            }
        };
        cfg.achar(base);
        cfg
    }

    /// O que dá para achar sozinho: o motor que veio com o launcher (`engine\victory.exe` ao lado dele; um
    /// `victory.exe` solto pode ser outro build, e esse só entra se for escolhido) e o jogo, se o launcher estiver na
    /// pasta dele (ou numa subpasta dela).
    fn achar(&mut self, base: &Path) {
        let nosso = base.join("engine").join("victory.exe");
        if !Path::new(&self.engine).is_file() && nosso.is_file() {
            self.engine = texto(&nosso);
        }
        if !self.game_exe().is_file()
            && let Some(jogo) = [Some(base), base.parent()].into_iter().flatten().find_map(jogo_em)
        {
            self.game_dir = texto(&jogo);
        }
    }

    fn mapear(mut self, f: impl Fn(&str) -> String) -> Self {
        for campo in [
            &mut self.game_dir,
            &mut self.engine,
            &mut self.data_dir,
            &mut self.cache_dir,
            &mut self.nvidia_dir,
            &mut self.menu_file,
            &mut self.capa,
        ] {
            *campo = f(campo);
        }
        self
    }

    pub fn save(&self) -> Result<(), String> {
        self.salvar_em(&exe_dir())
    }

    fn salvar_em(&self, base: &Path) -> Result<(), String> {
        let guardado = self.clone().mapear(|s| relativo_a(s, base));
        let conteudo = toml::to_string_pretty(&guardado).map_err(|e| e.to_string())?;
        let caminho = base.join(ARQUIVO);
        std::fs::write(&caminho, conteudo).map_err(|e| format!("não deu para gravar {}: {e}", caminho.display()))
    }

    /// O executável do jogo dentro da pasta do usuário.
    pub fn game_exe(&self) -> PathBuf {
        Path::new(&self.game_dir).join(JOGO_EXE)
    }
}

#[cfg(test)]
mod tests {
    use super::{ARQUIVO, Launcher, absoluto_de, dentro, jogo_em, motor_em, padrao_em, relativo_a, texto};
    use std::path::{Path, PathBuf};

    fn pasta(nome: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("acontese-cfg-{nome}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    fn guardado(base: &Path) -> Launcher {
        toml::from_str(&std::fs::read_to_string(base.join(ARQUIVO)).unwrap()).unwrap()
    }

    #[test]
    fn relativo_e_absoluto() {
        let base = Path::new(r"D:\Jogos\Leonida");
        assert!(dentro(r"d:\jogos\leonida\engine\victory.exe", base));
        assert!(dentro(r"D:\Jogos\Leonida", base));
        assert!(dentro(r"D:/Jogos/Leonida/acontese/cache", base));
        assert!(!dentro(r"D:\Jogos\Leonidax\a", base));
        assert!(!dentro(r"E:\Outra\AconteseNvidia\cache", base));
        assert!(!dentro("", base));
        assert_eq!(relativo_a(r"D:\Jogos\Leonida\engine\victory.exe", base), r"engine\victory.exe");
        assert_eq!(relativo_a(r"D:\Jogos\Leonida\", base), ".");
        assert_eq!(relativo_a(r"E:\outra", base), r"E:\outra");
        assert_eq!(relativo_a("", base), "");
        assert_eq!(absoluto_de(r"engine\victory.exe", base), r"D:\Jogos\Leonida\engine\victory.exe");
        assert_eq!(absoluto_de(".", base), r"D:\Jogos\Leonida");
        assert_eq!(absoluto_de(r"E:\outra", base), r"E:\outra");
        assert_eq!(absoluto_de("", base), "");
    }

    /// O launcher dentro da pasta do jogo, com uma configuração antiga apontando para outra instalação: acha o jogo
    /// e o motor da própria pasta e não usa os caminhos da outra.
    #[test]
    fn instalacao_nova_acha_tudo_na_propria_pasta() {
        let base = pasta("nova");
        std::fs::write(base.join("game_scarlett_master.exe"), b"MZ").unwrap();
        std::fs::create_dir_all(base.join("engine")).unwrap();
        std::fs::write(base.join("engine").join("victory.exe"), b"MZ").unwrap();
        let antiga = base.join("antiga.toml");
        let outra = Launcher { game_dir: r"Z:\nao-existe".to_owned(), ..padrao_em(Path::new(r"E:\Outra\AconteseNvidia")) };
        std::fs::write(&antiga, toml::to_string(&outra).unwrap()).unwrap();
        let cfg = Launcher::carregar_em(&base, Some(&antiga));
        assert_eq!(Path::new(&cfg.game_dir), base.as_path());
        assert_eq!(Path::new(&cfg.engine), base.join("engine").join("victory.exe"));
        assert_eq!(Path::new(&cfg.cache_dir), base.join("acontese").join("cache"));
        // Guardada relativa e lida de volta igual.
        cfg.salvar_em(&base).unwrap();
        let g = guardado(&base);
        assert_eq!(g.engine, r"engine\victory.exe");
        assert_eq!(g.game_dir, ".");
        assert_eq!(g.cache_dir, r"acontese\cache");
        assert_eq!(Launcher::carregar_em(&base, None), cfg);
        let _ = std::fs::remove_dir_all(&base);
    }

    /// A v0.2.2 instalada numa pasta, com a configuração antiga apontando os dados para outra (onde estão os shaders
    /// preparados e os saves): ao atualizar, as pastas que existem continuam; a que não existe vai para o padrão.
    #[test]
    fn config_antiga_com_pastas_fora_que_existem() {
        let base = pasta("fora-base");
        let fora = pasta("fora-dados");
        std::fs::create_dir_all(base.join("engine")).unwrap();
        std::fs::write(base.join("engine").join("victory.exe"), b"MZ").unwrap();
        for p in ["data", "cache", "config"] {
            std::fs::create_dir_all(fora.join(p)).unwrap();
        }
        std::fs::write(fora.join("config").join("acontese.txt"), "VICTORY_DLSS=quality\r\n").unwrap();
        let antiga = base.join("launcher.toml");
        let dela = Launcher {
            game_dir: String::new(),
            engine: texto(&fora.join("engine").join("victory.exe")),
            data_dir: texto(&fora.join("data")),
            cache_dir: texto(&fora.join("cache")),
            nvidia_dir: texto(&fora.join("nvidia").join("bin").join("x64")),
            menu_file: texto(&fora.join("config").join("acontese.txt")),
            capa: String::new(),
        };
        std::fs::write(&antiga, toml::to_string(&dela).unwrap()).unwrap();
        let cfg = Launcher::carregar_em(&base, Some(&antiga));
        assert_eq!(cfg.data_dir, dela.data_dir);
        assert_eq!(cfg.cache_dir, dela.cache_dir);
        assert_eq!(cfg.menu_file, dela.menu_file);
        assert_eq!(Path::new(&cfg.nvidia_dir), base.join("acontese").join("nvidia"), "a da NVIDIA não existe mais");
        assert_eq!(Path::new(&cfg.engine), base.join("engine").join("victory.exe"), "o motor é o que veio com o launcher");
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&fora);
    }

    /// Um `victory.exe` solto ao lado do launcher (outro build, na pasta do jogo) não vira o motor sozinho.
    #[test]
    fn victory_solto_nao_vira_o_motor() {
        let base = pasta("solto");
        std::fs::write(base.join("victory.exe"), b"MZ outro build").unwrap();
        let cfg = Launcher::carregar_em(&base, None);
        assert_eq!(Path::new(&cfg.engine), base.join("engine").join("victory.exe"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Atualizar no lugar uma instalação da 0.2.2: os caminhos dela (dentro da pasta) continuam, com o cache preparado.
    #[test]
    fn config_antiga_da_mesma_pasta_continua() {
        let base = pasta("antiga");
        let jogo = pasta("antiga-jogo");
        std::fs::write(jogo.join("game_scarlett_master.exe"), b"MZ").unwrap();
        let antiga = base.join("launcher.toml");
        let dela = Launcher {
            game_dir: texto(&jogo),
            engine: texto(&base.join("engine").join("victory.exe")),
            data_dir: texto(&base.join("data")),
            cache_dir: texto(&base.join("cache")),
            nvidia_dir: texto(&base.join("nvidia").join("bin").join("x64")),
            menu_file: texto(&base.join("config").join("acontese.txt")),
            capa: String::new(),
        };
        std::fs::write(&antiga, toml::to_string(&dela).unwrap()).unwrap();
        assert_eq!(Launcher::carregar_em(&base, Some(&antiga)), dela);
        let _ = std::fs::remove_dir_all(&base);
        let _ = std::fs::remove_dir_all(&jogo);
    }

    /// Mover a pasta inteira: os caminhos de dentro vão junto; os de fora ficam.
    #[test]
    fn mover_a_pasta_leva_os_caminhos() {
        let a = pasta("movida-a");
        let cfg = Launcher { cache_dir: r"D:\cache-meu".to_owned(), ..padrao_em(&a) };
        cfg.salvar_em(&a).unwrap();
        let b = pasta("movida-b");
        std::fs::rename(a.join(ARQUIVO), b.join(ARQUIVO)).unwrap();
        let movida = Launcher::carregar_em(&b, None);
        assert_eq!(Path::new(&movida.data_dir), b.join("acontese").join("dados"));
        assert_eq!(Path::new(&movida.engine), b.join("engine").join("victory.exe"));
        assert_eq!(movida.cache_dir, r"D:\cache-meu");
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    #[test]
    fn motor_e_jogo_numa_pasta_escolhida() {
        let p = pasta("escolhida");
        assert_eq!(motor_em(&p), p.join("victory.exe"));
        std::fs::write(p.join("victory.exe"), b"MZ outro").unwrap();
        assert_eq!(motor_em(&p), p.join("victory.exe"));
        std::fs::create_dir_all(p.join("engine")).unwrap();
        std::fs::write(p.join("engine").join("victory.exe"), b"MZ").unwrap();
        assert_eq!(motor_em(&p), p.join("engine").join("victory.exe"), "o da engine vem antes de um solto");
        assert_eq!(jogo_em(&p), None);
        std::fs::create_dir_all(p.join("Content")).unwrap();
        std::fs::write(p.join("Content").join("game_scarlett_master.exe"), b"MZ").unwrap();
        assert_eq!(jogo_em(&p), Some(p.join("Content")));
        let _ = std::fs::remove_dir_all(&p);
    }
}
