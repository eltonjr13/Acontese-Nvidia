//! As opções do launcher: as mesmas do menu F1 do jogo (`crates/victory-gpu/src/host/menu.rs`), no mesmo arquivo
//! (`VICTORY_X=valor` por linha; valor vazio = indefinida), mais o nosso pacote da thread de envio e o teto de texturas.
//! O primeiro valor de cada opção é o padrão.
//!
//! `VICTORY_LEAVE_OUT` leva dois hashes de shaders do jogo. Eles já são públicos no VIctory-NVIDIA e na v0.2.4, e
//! ficam (decisão do usuário, 30/11/2026).

use std::path::Path;

pub struct Item {
    pub var: &'static str,
    pub label: &'static str,
    pub help: &'static str,
    pub values: &'static [(&'static str, &'static str)],
}

pub struct Group {
    pub name: &'static str,
    pub items: &'static [Item],
}

const ON_OFF: &[(&str, &str)] = &[("1", "LIGADO"), ("", "DESLIGADO")];
const OFF_ON: &[(&str, &str)] = &[("", "DESLIGADO"), ("1", "LIGADO")];
const STAGES: &[(&str, &str)] = &[("2", "2"), ("1", "1"), ("0", "0 (DESLIGADO)")];

#[rustfmt::skip]
pub const GROUPS: &[Group] = &[
    Group { name: "IMAGEM", items: &[
        Item { var: "VICTORY_MENU_DLSS", label: "DLSS", help: "Reconstrução da NVIDIA no lugar do FSR do jogo. DESEMPENHO (540p no Series S) é o padrão mais rápido e estável. Vale no próximo início.",
               values: &[("performance", "DESEMPENHO"), ("balanced", "EQUILIBRADO"), ("quality", "QUALIDADE"), ("dlaa", "DLAA (NATIVO)"), ("off", "DESLIGADO")] },
        Item { var: "VICTORY_MENU_FRAMEGEN", label: "GERAÇÃO DE QUADROS", help: "Desligada por padrão (melhor tempo de resposta). RTX 40: até 2x · RTX 50: até 6x.",
               values: &[("0", "DESLIGADA"), ("2", "2X"), ("3", "3X"), ("4", "4X"), ("5", "5X"), ("6", "6X (MÁXIMO)")] },
        Item { var: "VICTORY_MFG_UNLOCKER", label: "MFG UNLOCKER (MOD, RTX 20/30)", help: "Mod de terceiros (github.com/dashdogy/MFG-Unlocker, MIT): geração de quadros do DLSS nas RTX 20 e 30. O motor baixa a v1.7.2 e confere o SHA-256 antes de carregar. A NVIDIA não dá suporte: se o jogo falhar, desligue.",
               values: OFF_ON },
        Item { var: "VICTORY_FORCE_MFG_RTX40", label: "FORÇAR 3X NA RTX 40 (MOD)", help: "Geração 3x do DLSS na RTX 40 pelo MFG Unlocker. Sem o ritmo de quadros da RTX 50: menos regular que o 2x. Se a placa não der, fica 2x.",
               values: OFF_ON },
        Item { var: "VICTORY_DLSS_PRESET", label: "MODELO DO DLSS", help: "Qual rede do DLSS usar. Automático escolhe pelo modo.",
               values: &[("", "PADRÃO"), ("auto", "AUTOMÁTICO (PELO MODO)"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")] },
        Item { var: "VICTORY_MENU_FPS", label: "LIMITE DE FPS", help: "Teto de quadros por segundo.",
               values: &[("1000", "SEM LIMITE"), ("120", "120"), ("60", "60"), ("30", "30 (DO JOGO)")] },
        Item { var: "VICTORY_MENU_CONSOLE", label: "PERFIL DO CONSOLE", help: "Series S é o mais leve e o mais testado aqui.",
               values: &[("series-s", "SERIES S"), ("series-x", "SERIES X")] },
        Item { var: "VICTORY_MENU_RES", label: "IMAGEM DA SERIES X", help: "Só vale no perfil Series X.",
               values: &[("1440", "2560X1440"), ("1080to1440", "1080P PARA 1440P"), ("4k", "3840X2160")] },
        Item { var: "VICTORY_TEXTURE_ROOM_PERCENT", label: "VRAM PARA TEXTURAS", help: "70% evita estouro de VRAM na cidade aberta sem perder textura.",
               values: &[("70", "70% (PADRÃO)"), ("75", "75%"), ("80", "80%"), ("85", "85%"), ("", "AUTOMÁTICO")] },
    ] },
    Group { name: "TELA", items: &[
        Item { var: "VICTORY_FULLSCREEN", label: "TELA CHEIA (SEM BORDA)", help: "", values: OFF_ON },
        Item { var: "VICTORY_FPS_LINE", label: "FPS NO TOPO", help: "", values: &[("1", "LIGADO"), ("0", "DESLIGADO")] },
        Item { var: "VICTORY_PANEL", label: "PAINEL DE NÚMEROS (F3)", help: "", values: &[("0", "DESLIGADO"), ("1", "LIGADO")] },
        Item { var: "VICTORY_MNK", label: "TECLADO E MOUSE", help: "Mouse 1:1 nativo e teclas no padrão GTA V PC.", values: ON_OFF },
        Item { var: "VICTORY_CONTROLS", label: "CONTROLES", help: "Modo de controles anunciado ao jogo.",
               values: &[("keyboard", "TECLADO"), ("", "AUTOMÁTICO"), ("gamepad", "CONTROLE"), ("dualsense", "DUALSENSE")] },
        Item { var: "VICTORY_MOUSE_CAPTURE", label: "CAPTURAR O MOUSE", help: "", values: ON_OFF },
        Item { var: "VICTORY_IME_ENGLISH", label: "TECLADO EM INGLÊS", help: "", values: OFF_ON },
    ] },
    Group { name: "LUZ E EFEITOS", items: &[
        Item { var: "VICTORY_AMBIENT", label: "ESTIMATIVA DE LUZ", help: "Luz indireta sem o ray tracing do jogo.",
               values: &[("0.8", "0.8"), ("1", "1"), ("0.5", "0.5"), ("", "DESLIGADA")] },
        Item { var: "VICTORY_AMBIENT_SPECULAR", label: "ESTIMATIVA DE REFLEXOS", help: "", values: OFF_ON },
        Item { var: "VICTORY_AMBIENT_AIR", label: "LIMITE DA NÉVOA", help: "",
               values: &[("1", "1"), ("1.5", "1.5"), ("2", "2"), ("", "SEM LIMITE")] },
        Item { var: "VICTORY_BVH_BUILDER", label: "RAY TRACING (LENTO, COM FALHAS)", help: "", values: OFF_ON },
        Item { var: "VICTORY_WATER_LIGHT", label: "LUZ NA ÁGUA", help: "Ligada, a água pode ficar verde com blocos escuros.",
               values: &[("", "DESLIGADA"), ("1", "LIGADA")] },
        Item { var: "VICTORY_LEAVE_OUT", label: "DISTORÇÃO DE CALOR E DESFRAGMENTAÇÃO", help: "Deixadas de fora o jogo fica mais rápido.",
               values: &[("02384a60fda6f2d0,731a39171b568298", "DEIXADAS DE FORA"), ("", "RODAR (MAIS LENTO)")] },
        Item { var: "VICTORY_EARLY_DEPTH", label: "TESTE DE PROFUNDIDADE ANTECIPADO", help: "", values: ON_OFF },
    ] },
    Group { name: "MOTOR", items: &[
        Item { var: "VICTORY_LAND_ASIDE", label: "POUSO FORA DO ENVIO (NOSSO)", help: "Pacote da thread de envio do VIctory Brasil.", values: ON_OFF },
        Item { var: "VICTORY_PRELUDE_AHEAD", label: "PRELÚDIO ADIANTADO (NOSSO)", help: "Pacote da thread de envio do VIctory Brasil.", values: ON_OFF },
        Item { var: "VICTORY_LIST_CLOSED_POOL", label: "LISTAS FECHADAS ANTES (NOSSO)", help: "Pacote da thread de envio do VIctory Brasil.", values: ON_OFF },
        Item { var: "VICTORY_WC_NO_BACK", label: "PULAR CÓPIAS DE VOLTA GRANDES", help: "", values: ON_OFF },
        Item { var: "VICTORY_SOFT_VIEWS", label: "VIEWS LEVES (SEM TRAVAR NOS CORTES)", help: "", values: &[("copies", "LIGADO"), ("", "DESLIGADO")] },
        Item { var: "VICTORY_TEXTURE_NO_WAIT", label: "TEXTURAS SEM ESPERA", help: "", values: ON_OFF },
        Item { var: "VICTORY_RELAY", label: "RELAY (VELOCIDADE)", help: "", values: STAGES },
        Item { var: "VICTORY_CARD_STEPS", label: "PASSOS NA PLACA", help: "", values: STAGES },
        Item { var: "VICTORY_INDIRECT_BATCH", label: "LOTE DE INDIRETOS", help: "", values: STAGES },
        Item { var: "VICTORY_CARD_BUFFERS_MIN_KB", label: "COMPARAR NA PLACA A PARTIR DE (KB)", help: "", values: &[("64", "64"), ("1024", "1024")] },
        Item { var: "VICTORY_PORT_CONSTANTS", label: "CONSTANTES NO LUGAR (EXPERIMENTAL)", help: "", values: OFF_ON },
    ] },
];

/// As linhas `VICTORY_X=valor` do arquivo, na ordem.
pub fn read(path: &Path) -> Vec<(String, String)> {
    std::fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
        .filter(|(k, _)| k.starts_with("VICTORY_"))
        .collect()
}

/// O valor gravado de `var`, se houver.
pub fn saved<'a>(lines: &'a [(String, String)], var: &str) -> Option<&'a str> {
    lines.iter().rev().find(|(k, _)| k == var).map(|(_, v)| v.as_str())
}

/// Grava `var=value` sobre o que o arquivo já tem, como o menu F1 do jogo faz.
pub fn write(path: &Path, var: &str, value: &str) -> Result<(), String> {
    if !var.starts_with("VICTORY_") || var.contains(['=', '\n', '\r']) || value.contains(['\n', '\r']) {
        return Err(format!("opção inválida: {var}"));
    }
    let mut kept = read(path);
    kept.retain(|(k, _)| k != var);
    kept.push((var.to_owned(), value.to_owned()));
    if var == "VICTORY_MENU_DLSS" {
        let s_res = match value {
            "performance" => "540",
            "balanced" => "626",
            _ => "720",
        };
        kept.retain(|(k, _)| k != "VICTORY_MENU_S_RES");
        kept.push(("VICTORY_MENU_S_RES".to_owned(), s_res.to_owned()));
    }
    let mut text = String::from("# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n");
    for (k, v) in &kept {
        text.push_str(&format!("{k}={v}\r\n"));
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("não deu para criar {}: {e}", dir.display()))?;
    }
    std::fs::write(path, text).map_err(|e| format!("não deu para gravar {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gravar_dlss_sincroniza_altura_series_s() {
        let dir = std::env::temp_dir().join(format!("acontese-settings-test-{}", std::process::id()));
        let file = dir.join("acontese.txt");
        let _ = std::fs::remove_dir_all(&dir);
        write(&file, "VICTORY_MENU_S_RES", "360").unwrap();
        write(&file, "VICTORY_MENU_DLSS", "performance").unwrap();
        let lines = read(&file);
        assert_eq!(saved(&lines, "VICTORY_MENU_DLSS"), Some("performance"));
        assert_eq!(saved(&lines, "VICTORY_MENU_S_RES"), Some("540"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
