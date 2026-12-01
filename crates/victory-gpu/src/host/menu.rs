//! O menu de configurações do F1. F1 mostra e esconde o menu enquanto a nossa janela tem o
//! foco. As opções ficam em abas (GRÁFICOS, TELA, CONTROLES, AVANÇADO, SISTEMA): Cima/Baixo
//! escolhem a linha, Esquerda/Direita mudam o valor, Tab/PageUp/PageDown trocam de aba (no
//! controle: Cima na primeira linha leva à barra de abas, e Esquerda/Direita trocam), Enter
//! confirma, Esc fecha. Enquanto ele aparece, o jogo não vê o teclado
//! (`crate::SETTINGS_MENU_OPEN`, lido pelo módulo de entrada).
//!
//! Cada mudança é gravada na hora no arquivo que `VICTORY_MENU_FILE` indica (o `victory play`
//! o lê a cada partida). As que não valem na hora (marcadas "AO REINICIAR") fazem o menu
//! perguntar, ao fechar ou em SALVAR, se reinicia o jogo agora: o reinício abre o launcher de
//! novo (`VICTORY_MENU_PLAY`, com `VICTORY_MENU_ARGS`) e encerra esta partida.
//!
//! Na primeira partida aberta pelo launcher com uma tradução de shaders nova (motor novo, ou
//! uma opção que entra na chave do cache), o menu pergunta se prepara os shaders e as
//! pipelines agora (`crate::preload_mark`); a resposta fica anotada no cache.
//!
//! O desenho é o do sixmoon (srmoon, GPL-3.0-or-later): um canvas pintado na CPU com as
//! fontes do Windows (`super::ui`) e desenhado sobre a imagem com transparência. O visual
//! (cores, abas, cartão de descrição) é nosso.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_NEXT, VK_PRIOR, VK_RETURN, VK_RIGHT, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::ui::{Align, Canvas, Face, Overlay, Rgba, Style};
use super::{Host, HostList};

/// As abas, na ordem em que aparecem.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tab {
    Graficos,
    Tela,
    Controles,
    Avancado,
    Sistema,
}

const TABS: [(Tab, &str); 5] =
    [(Tab::Graficos, "GRÁFICOS"), (Tab::Tela, "TELA"), (Tab::Controles, "CONTROLES"), (Tab::Avancado, "AVANÇADO"), (Tab::Sistema, "SISTEMA")];

/// Uma opção: a variável, o nome no menu, os valores (`""`: não definida, o padrão do
/// motor), se a mudança vale na hora, a aba e o que ela faz.
struct Item {
    var: &'static str,
    label: &'static str,
    values: &'static [(&'static str, &'static str)],
    live: bool,
    tab: Tab,
    about: &'static str,
}

impl Item {
    /// Os valores: os de [`ADAPTER`] são as placas do PC, lidas na primeira vez.
    fn values(&self) -> &'static [(&'static str, &'static str)] {
        if self.var == ADAPTER { adapters() } else { self.values }
    }
}

const DLSS: &str = "VICTORY_MENU_DLSS";
const FRAMEGEN: &str = "VICTORY_MENU_FRAMEGEN";
/// O console, e a linha de imagem de cada um: só a do console escolhido aparece.
const CONSOLE: &str = "VICTORY_MENU_CONSOLE";
const X_RES: &str = "VICTORY_MENU_RES";
const S_RES: &str = "VICTORY_MENU_S_RES";
/// Os tamanhos de cena do Series S e o modo do DLSS de cada um (a imagem é 1920x1080). Só o
/// DLSS muda o tamanho: o caminho FidelityFX do próprio jogo a partir de 540 parou o jogo no
/// início (0xc0000094, divisão por zero no jogo, 28/11/2026), então sem DLSS a cena fica em
/// 720. Sem 1080 e sem DLAA: com a cena em 1920x1080 o jogo do Series S para nas telas de
/// abertura (`streamline::Mode::on_console`, #707, #710).
const S_MODES: [(&str, &str); 3] = [("540", "performance"), ("626", "balanced"), ("720", "quality")];
/// A linha de TECLAS, abaixo de TECLADO E MOUSE, que abre a lista de teclas ([`binds`]): uma
/// opção de um valor só, nunca gravada.
const BINDS: &str = "VICTORY_MENU_KEY_BINDINGS";

const ON_UNSET: &[(&str, &str)] = &[("1", "LIGADO"), ("", "DESLIGADO")];
const UNSET_ON: &[(&str, &str)] = &[("", "DESLIGADO"), ("1", "LIGADO")];
const STAGES: &[(&str, &str)] = &[("2", "2"), ("1", "1"), ("0", "0 (DESLIGADO)")];

/// O primeiro valor de cada uma é o que o launcher usa ao começar.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    // GRÁFICOS
    Item { var: DLSS, label: "DLSS", values: &[("performance", "DESEMPENHO"), ("balanced", "EQUILIBRADO"), ("quality", "QUALIDADE"), ("dlaa", "DLAA (NATIVO)"), ("off", "DESLIGADO")], live: false, tab: Tab::Graficos,
        about: "NVIDIA DLSS: o jogo desenha uma imagem menor e o DLSS a amplia. DESEMPENHO é o mais rápido e estável; EQUILIBRADO e QUALIDADE aumentam a nitidez. Precisa de placa RTX. DESLIGADO: a imagem como o jogo a desenha." },
    Item { var: FRAMEGEN, label: "GERAÇÃO DE QUADROS", values: &[("0", "DESLIGADA"), ("2", "2X"), ("3", "3X"), ("4", "4X"), ("5", "5X"), ("6", "6X (MÁXIMO)")], live: false, tab: Tab::Graficos,
        about: "Cria quadros entre os quadros do jogo: movimento mais suave, um pouco mais de atraso nos comandos. 2X mostra o dobro de quadros. 3X ou mais pede uma placa RTX 50." },
    Item { var: "VICTORY_MENU_FG_TYPE", label: "TIPO DE GERAÇÃO", values: &[("auto", "AUTOMÁTICO"), ("dlss", "DLSS"), ("fsr", "FSR 3 (PLACAS ANTIGAS)"), ("fsr4", "FSR 4 (EXPERIMENTAL)")], live: false, tab: Tab::Graficos,
        about: "Qual geração de quadros usar: a do DLSS nas RTX 40 em diante, ou a FSR 3 da AMD nas placas mais antigas (só 2X). AUTOMÁTICO escolhe a que a sua placa roda." },
    // O mod de outra pessoa (apps\victory\src\play.rs): baixado na próxima partida (v1.7.2, SHA-256 conferido), depois carregado.
    Item { var: "VICTORY_MFG_UNLOCKER", label: "MFG UNLOCKER (MOD, RTX 20/30)", values: UNSET_ON, live: false, tab: Tab::Graficos,
        about: "Um mod de terceiros, não nosso (github.com/dashdogy/MFG-Unlocker, licença MIT): liga a geração de quadros do DLSS nas placas RTX 20 e 30. LIGADO: baixado do GitHub do autor na próxima partida (versão 1.7.2, conferida pelo SHA-256 publicado) e carregado com a geração de quadros do DLSS. A NVIDIA não dá suporte: se o jogo falhar, desligue." },
    Item { var: "VICTORY_FORCE_MFG_RTX40", label: "FORÇAR 3X NA RTX 40 (MOD)", values: UNSET_ON, live: false, tab: Tab::Graficos,
        about: "RTX 40: geração de quadros 3X do DLSS pelo MFG Unlocker (um mod). Sem o ritmo de quadros da RTX 50, os quadros ficam menos regulares que no 2X. Se a placa não der mais, fica 2X. Vale na próxima partida." },
    Item { var: "VICTORY_MOVIE_GATE", label: "PAUSAR A GERAÇÃO NOS VÍDEOS", values: UNSET_ON, live: false, tab: Tab::Graficos,
        about: "LIGADO: a geração de quadros pausa enquanto o jogo toca um vídeo. No mundo o jogo mexe com vídeo quase todo quadro, então LIGADO pode deixar a geração desligada o tempo todo." },
    Item { var: "VICTORY_DLSS_PRESET", label: "MODELO DO DLSS", values: &[("", "PADRÃO DO JOGO"), ("auto", "AUTOMÁTICO (PELO MODO)"), ("k", "K"), ("j", "J"), ("m", "M"), ("l", "L")], live: false, tab: Tab::Graficos,
        about: "O modelo do DLSS que amplia a imagem. PADRÃO DO JOGO: o que vem com o jogo. AUTOMÁTICO: o que a NVIDIA indica para cada modo (M no Desempenho, L no Ultra Desempenho, K nos outros). Ou escolha um." },
    Item { var: "VICTORY_BVH_BUILDER", label: "RAY TRACING", values: UNSET_ON, live: false, tab: Tab::Graficos,
        about: "O ray tracing do jogo: luz, sombras e reflexos. Fica mais bonito, mas é mais lento e usa mais memória da placa. Atenção: ligar ou desligar muda a chave do cache de shaders, e a partida seguinte precisa preparar tudo de novo (o menu pergunta). DESLIGADO: a estimativa de luz substitui." },
    Item { var: "VICTORY_AMBIENT", label: "ESTIMATIVA DE LUZ", values: &[("0.8", "0.8"), ("1", "1"), ("0.5", "0.5"), ("", "DESLIGADA")], live: false, tab: Tab::Graficos,
        about: "Luz para os lugares que o jogo ilumina com o ray tracing, feita sem ele. Mais alto deixa a sombra mais clara. DESLIGADA: nenhuma, então salas e sombras ficam mais escuras." },
    Item { var: "VICTORY_SHADOW_LIFT", label: "CLAREAR SOMBRAS", values: &[("0", "0% (DESLIGADO)"), ("0.03", "10%"), ("0.06", "20%"), ("0.09", "30%"), ("0.12", "40%"), ("0.15", "50%"), ("0.18", "60%"), ("0.21", "70%"), ("0.24", "80%"), ("0.27", "90%"), ("0.3", "100% (MÁXIMO)")], live: true, tab: Tab::Graficos,
        about: "Clareia os pixels escuros da cena antes da interface. 0% é desligado, 100% é o máximo. Muda na hora e fica gravado sem reiniciar." },
    Item { var: "VICTORY_PROBE_NEUTRAL", label: "LUZ NEUTRA ONDE NÃO HÁ ESTIMATIVA", values: &[("0.3", "LIGADA"), ("0", "DESLIGADA")], live: false, tab: Tab::Graficos,
        about: "LIGADA: luz cinza neutra onde a estimativa de luz não tem nenhuma, no lugar de um tom colorido. Não faz efeito com o ray tracing ligado nem com a estimativa de luz desligada." },
    Item { var: "VICTORY_AMBIENT_SPECULAR", label: "ESTIMATIVA DE REFLEXOS", values: ON_UNSET, live: false, tab: Tab::Graficos,
        about: "LIGADO: os reflexos ganham um substituto do que mostrariam, no lugar do céu. Pode dar cores estranhas: desligue se os reflexos parecerem errados." },
    Item { var: "VICTORY_AMBIENT_AIR", label: "LIMITE DA NÉVOA", values: &[("1", "1"), ("1.5", "1.5"), ("2", "2"), ("", "SEM LIMITE")], live: false, tab: Tab::Graficos,
        about: "O máximo de luz que a névoa e o mormaço podem ter. Mais baixo impede a névoa de brilhar demais. SEM LIMITE: como o jogo faz." },
    // Ligado a menos que "0": um arquivo gravado por uma versão anterior tem vazio (o
    // DESLIGADO dela) ou "1", e os dois ligam, para ninguém ficar sem por acidente (27/11/2026).
    Item { var: "VICTORY_WATER_LIGHT", label: "LUZ DA ÁGUA", values: &[("", "LIGADA"), ("0", "DESLIGADA")], live: false, tab: Tab::Graficos,
        about: "LIGADA: a água recebe a luz da própria profundidade. DESLIGADA: a água fica mais escura e mais azul, um pouco mais rápido." },
    Item { var: "VICTORY_LEAVE_OUT", label: "REPOSIÇÃO DE ROSTOS E CALOR NO AR", values: &[("02384a60fda6f2d0,731a39171b568298", "PULADOS"), ("", "RODAR (MAIS LENTO)")], live: false, tab: Tab::Graficos,
        about: "PULADOS: duas etapas do jogo ficam de fora, a reposição de rostos e o calor no ar. Mais rápido, e elas quebravam a imagem em algumas placas. RODAR: o jogo faz as duas." },
    // TELA
    Item { var: CONSOLE, label: "CONSOLE", values: &[("series-x", "SERIES X"), ("series-s", "SERIES S (MAIS RÁPIDO)")], live: false, tab: Tab::Tela,
        about: "Como qual console o jogo roda. SERIES X: mais detalhe e imagem maior. SERIES S: menos detalhe, imagem menor, mais rápido nas placas menores." },
    Item { var: X_RES, label: "IMAGEM DO SERIES X", values: &[("1440", "2560X1440"), ("1080to1440", "1080P PARA 1440P"), ("4k", "3840X2160")], live: false, tab: Tab::Tela,
        about: "O tamanho em que o jogo desenha como Series X. Menor é mais rápido. 1080P PARA 1440P: desenha em 1080p e mostra em 1440p." },
    // No lugar de IMAGEM DO SERIES X quando o console é o Series S.
    Item { var: S_RES, label: "IMAGEM DO SERIES S", values: &[("540", "960X540 (DESEMPENHO)"), ("626", "1113X626"), ("720", "1280X720 (O DO JOGO)")], live: false, tab: Tab::Tela,
        about: "O tamanho em que o jogo desenha. A imagem é 1920x1080. Fora o 720, precisa de DLSS: 540 Desempenho, 626 Equilibrado, 720 Qualidade. Sem DLAA: ele para o jogo." },
    Item { var: "VICTORY_FULLSCREEN", label: "TELA CHEIA (SEM BORDA)", values: UNSET_ON, live: false, tab: Tab::Tela,
        about: "LIGADO: o jogo ocupa a tela inteira numa janela sem borda. DESLIGADO: uma janela comum, que dá para mover e redimensionar." },
    Item { var: "VICTORY_MENU_FPS", label: "LIMITE DE FPS", values: &[("1000", "SEM LIMITE"), ("120", "120"), ("60", "60"), ("30", "30 (O DO JOGO)")], live: false, tab: Tab::Tela,
        about: "O máximo de quadros por segundo mostrados. 30 é o do jogo no console. Um limite deixa os quadros mais regulares e a placa mais fria. SEM LIMITE: quantos o PC fizer." },
    Item { var: "VICTORY_FPS_LINE", label: "FPS NO CANTO DA TELA", values: &[("1", "LIGADO"), ("0", "DESLIGADO")], live: true, tab: Tab::Tela,
        about: "A linha no alto da tela com os quadros por segundo (e os mostrados, com a geração de quadros)." },
    Item { var: "VICTORY_PANEL", label: "PAINEL DE NÚMEROS (F3)", values: &[("0", "DESLIGADO"), ("1", "LIGADO")], live: true, tab: Tab::Tela,
        about: "Um painel de números: tempo de quadro, uso da placa e da memória, o que foi pulado ou está sendo esperado. F3 liga e desliga enquanto você joga." },
    // O que segura o fps, e o que ajuda (panel.rs, `Advisor`; F2).
    Item { var: "VICTORY_ADVISOR", label: "O QUE LIMITA O FPS (F2)", values: &[("0", "DESLIGADO"), ("1", "LIGADO")], live: true, tab: Tab::Tela,
        about: "Uma linha no alto diz o que segura os quadros (a placa, o processador, shaders ainda sendo feitos) e o que pode ajudar. F2 liga e desliga enquanto você joga." },
    // As placas do PC (`adapters`): a lista aqui é só um substituto.
    Item { var: ADAPTER, label: "PLACA DE VÍDEO", values: &[("", "AUTOMÁTICA")], live: false, tab: Tab::Tela,
        about: "Qual placa de vídeo roda o jogo, num PC com mais de uma. AUTOMÁTICA deixa o Windows e o jogo escolherem." },
    // CONTROLES
    Item { var: "VICTORY_CONTROLS", label: "CONTROLES", values: &[("", "AUTOMÁTICO"), ("keyboard", "TECLADO"), ("gamepad", "CONTROLE"), ("dualsense", "DUALSENSE (NATIVO)")], live: false, tab: Tab::Controles,
        about: "AUTOMÁTICO: ícones de controle, e de teclado quando TECLADO E MOUSE está ligado. CONTROLE, DUALSENSE: só controles. TECLADO: o jogo sempre vê o teclado e o mouse." },
    Item { var: "VICTORY_MOUSE_CAPTURE", label: "PRENDER O MOUSE NA JANELA", values: UNSET_ON, live: false, tab: Tab::Controles,
        about: "LIGADO: o mouse fica dentro da janela do jogo e o ponteiro some enquanto você joga. DESLIGADO: o ponteiro fica livre." },
    // Teclas e sensibilidade em bindings.ini, em %LOCALAPPDATA%\victory (apps\victory\src\play.rs).
    Item { var: "VICTORY_MNK", label: "TECLADO E MOUSE", values: UNSET_ON, live: false, tab: Tab::Controles,
        about: "LIGADO: jogar com teclado e mouse (as teclas ficam em TECLAS), com ícones de teclado no jogo. DESLIGADO: só controles, com ícones de controle." },
    Item { var: BINDS, label: "TECLAS", values: &[("", "ENTER ABRE")], live: false, tab: Tab::Controles,
        about: "Enter abre a lista de ações e suas teclas, para trocar a tecla ou o botão do mouse de cada uma. Precisa de TECLADO E MOUSE ligado." },
    Item { var: "VICTORY_VEHICLE_AUTO_CENTER", label: "CÂMERA VOLTA PARA TRÁS DO VEÍCULO", values: UNSET_ON, live: true, tab: Tab::Controles,
        about: "LIGADO: o jogo volta a câmera para trás do veículo que você dirige. DESLIGADO: a câmera fica onde você a deixou." },
    Item { var: "VICTORY_IME_ENGLISH", label: "TECLADO EM INGLÊS NO JOGO", values: UNSET_ON, live: false, tab: Tab::Controles,
        about: "LIGADO: um layout de teclado em inglês é usado na janela do jogo, para que a entrada de outro idioma não tome as teclas." },
    // AVANÇADO: as chaves do próprio motor.
    Item { var: "VICTORY_EARLY_DEPTH", label: "TESTE DE PROFUNDIDADE ANTECIPADO", values: ON_UNSET, live: false, tab: Tab::Avancado,
        about: "LIGADO: pixels escondidos atrás de outros são descartados antes de serem coloridos, como no console. Mais rápido. DESLIGADO é para testes." },
    Item { var: "VICTORY_WC_NO_BACK", label: "PULAR CÓPIAS GRANDES DE VOLTA", values: ON_UNSET, live: false, tab: Tab::Avancado,
        about: "LIGADO: o que os shaders escrevem em buffers grandes fica na placa, sem cópia de volta ao PC a cada quadro. Mais rápido. Desligue só para testar uma parte faltando da imagem." },
    Item { var: "VICTORY_SOFT_VIEWS", label: "VISTAS SUAVES (SEM TRAVAR NOS CORTES)", values: &[("copies", "LIGADO"), ("", "DESLIGADO")], live: false, tab: Tab::Avancado,
        about: "LIGADO: memória que o jogo mapeia duas vezes é mantida como cópias, não como vistas do Windows, que travavam o jogo nos cortes de cena." },
    Item { var: "VICTORY_TEXTURE_NO_WAIT", label: "TEXTURAS SEM ESPERA", values: ON_UNSET, live: false, tab: Tab::Avancado,
        about: "LIGADO: uma textura ainda carregando aparece com o que já tem, sem esperar. Menos travadas, uma textura borrada por um instante." },
    Item { var: "VICTORY_PAINTED_EVERY", label: "TEXTURAS REPINTADAS", values: &[("", "DESLIGADO"), ("1", "TODO QUADRO"), ("4", "A CADA 4 QUADROS")], live: false, tab: Tab::Avancado,
        about: "Texturas que o jogo repinta sem avisar são conferidas com essa frequência. Mais frequente mostra as mudanças antes, mas custa tempo. DESLIGADO: as conferências de sempre." },
    Item { var: "VICTORY_RELAY", label: "REVEZAMENTO (VELOCIDADE, TRIÂNGULOS)", values: STAGES, live: false, tab: Tab::Avancado,
        about: "Manda o desenho do jogo para a placa a partir de uma thread nossa. Estágios mais altos são mais rápidos e podem mostrar triângulos quebrados em alguns PCs: abaixe se acontecer." },
    Item { var: "VICTORY_CARD_STEPS", label: "PASSOS NA PLACA", values: STAGES, live: false, tab: Tab::Avancado,
        about: "Passos que esperavam a placa na CPU são feitos na placa, em ordem. Estágios mais altos são mais rápidos: abaixe se a imagem quebrar." },
    Item { var: "VICTORY_PLACED_FILLS", label: "CONSTANTES DEPOIS DAS CÓPIAS", values: UNSET_ON, live: false, tab: Tab::Avancado,
        about: "LIGADO: um preenchimento que lê o que uma cópia acabou de escrever pega o valor na placa, sem esperar. Mais rápido em alguns PCs." },
    Item { var: "VICTORY_NARROW_BARRIERS", label: "BARREIRAS ESTREITAS NA PLACA", values: UNSET_ON, live: false, tab: Tab::Avancado,
        about: "LIGADO: as esperas entre trabalhos da placa cobrem só o que é usado, não tudo. Pode ser mais rápido. É um teste: desligue se a imagem quebrar." },
    Item { var: "VICTORY_INDIRECT_BATCH", label: "LOTES DE DESENHOS INDIRETOS", values: STAGES, live: false, tab: Tab::Avancado,
        about: "Desenhos que o jogo manda a placa calcular vão em lotes. Estágios mais altos juntam mais: mais rápido. Abaixe se partes da imagem sumirem." },
    Item { var: "VICTORY_CARD_BUFFERS_MIN_KB", label: "COMPARAÇÕES NA PLACA A PARTIR DE (KB)", values: &[("64", "64"), ("1024", "1024")], live: false, tab: Tab::Avancado,
        about: "O menor buffer do jogo conferido na placa, e não na CPU. 64 confere mais deles lá: menos tempo de CPU, mais memória da placa." },
    Item { var: "VICTORY_PORT_CONSTANTS", label: "HEAP DE CONSTANTES NO LUGAR", values: UNSET_ON, live: false, tab: Tab::Avancado,
        about: "LIGADO: o heap pequeno de gráficos do jogo fica na memória da placa no lugar, e não em cópias. É um teste: desligue se a imagem quebrar." },
    // O THIN grava as chamadas de lista do jogo nas nossas threads: chaves dele e do que vem
    // com ele. A geração de quadros precisa da linha de envios: sem THIN, o ASYNC SUBMIT a dá.
    Item { var: "VICTORY_THIN", label: "LISTAS FINAS (THIN)", values: ON_UNSET, live: false, tab: Tab::Avancado,
        about: "LIGADO: as chamadas de desenho do jogo são gravadas nas nossas threads. Normalmente mais rápido. A geração de quadros precisa disto ou do ENVIO ASSÍNCRONO." },
    Item { var: "VICTORY_JOIN_PARTS", label: "JUNTAR PARTES", values: &[("8", "8"), ("", "1 (DESLIGADO)")], live: false, tab: Tab::Avancado,
        about: "Quantas partes do trabalho do jogo vão juntas para a placa. 8 manda menos pedaços, maiores: menos tempo de CPU." },
    Item { var: "VICTORY_ASYNC_SUBMIT", label: "ENVIO ASSÍNCRONO", values: UNSET_ON, live: false, tab: Tab::Avancado,
        about: "LIGADO: o trabalho da placa é enviado de uma thread nossa, em ordem. Deixa a geração de quadros rodar com as LISTAS FINAS desligadas." },
];

/// As linhas da aba SISTEMA, e o que cada uma faz.
const ACTIONS: [(&str, &str); 9] = [
    ("SALVAR", "Grava o que mudou. Se alguma mudança só vale com o jogo aberto de novo, pergunta se reinicia agora."),
    ("SALVAR E REINICIAR AGORA", "Grava e abre o jogo de novo com as configurações novas. O progresso desde o último save do jogo se perde."),
    ("PREPARAR SHADERS E PIPELINES (REINICIA)", "Traduz todos os shaders e monta as pipelines antes de jogar, depois abre o jogo de novo. Leva alguns minutos, conforme o PC, e tira os engasgos das áreas novas. Uma atualização do motor pode pedir um preparo novo."),
    ("LIMPAR O CACHE DE SHADERS (REINICIA)", "Apaga os shaders e as pipelines feitos até agora e reinicia. A primeira partida depois disso pode faltar partes da imagem: abra mais uma vez, ou prepare os shaders. Os saves ficam."),
    ("EXPORTAR SAVE (PARA A PASTA SAVES)", "Faz um zip do seu save na pasta Saves, junto do game_scarlett_master.exe. Mande esse zip para compartilhar. O seu save fica como está; as configurações do jogo ficam de fora."),
    ("IMPORTAR SAVE (ESCOLHER NA PASTA SAVES)", "Ponha um zip de save na pasta Saves, junto do game_scarlett_master.exe, aperte Enter aqui e escolha na lista. As suas configurações do jogo ficam."),
    ("RESTAURAR OS PADRÕES", "Apaga as suas configurações gravadas: os padrões do launcher voltam na próxima partida. Os seus saves do jogo ficam."),
    ("SALVAR E FECHAR O JOGO", "Grava estas configurações e fecha o jogo. O progresso desde o último save do jogo se perde."),
    ("FECHAR O MENU", "Fecha este menu. As mudanças já foram gravadas; se alguma só vale ao reiniciar, ele pergunta antes."),
];
const SAVE: usize = 0;
const SAVE_RESTART: usize = 1;
const PRELOAD: usize = 2;
const CLEAR: usize = 3;
const EXPORT: usize = 4;
const IMPORT: usize = 5;
const RESET: usize = 6;
const SAVE_QUIT: usize = 7;

/// As notas depois do primeiro Enter: o segundo faz.
const CONFIRM_PRELOAD: &str = "ENTER DE NOVO: GRAVA, FECHA O JOGO E PREPARA OS SHADERS";
const CONFIRM_CLEAR: &str = "ENTER DE NOVO: GRAVA, FECHA O JOGO E LIMPA OS SHADERS";
const CONFIRM_IMPORT: &str = "ENTER DE NOVO: IMPORTA E REINICIA O JOGO";

/// O que se diz da lista de IMPORTAR SAVE e da de TECLAS.
const ABOUT_PICK: &str = "Os zips de save da pasta Saves, junto do jogo, do mais novo ao mais antigo. Enter duas vezes: o jogo reinicia com o save escolhido. O seu save atual é guardado num zip em Saves antes.";
const PICK_NONE: &str = "NENHUM AINDA: PONHA UM ZIP DE SAVE NA PASTA SAVES DO JOGO";
const ABOUT_BINDS: &str = "A tecla ou o botão do mouse apertado substitui o da linha. Esc cancela. Esquerda/Direita muda a sensibilidade. Fica gravado em bindings.ini e vale na hora.";
const BINDS_OFF: &str = "LIGUE TECLADO E MOUSE E REINICIE ANTES";
const BACK: &str = "VOLTAR ÀS CONFIGURAÇÕES";

/// O que se diz quando o DLSS está escolhido numa partida sem os arquivos da NVIDIA.
const ABOUT_NO_DLSS: &str = "Faltam os arquivos do NVIDIA DLSS (cerca de 70 MB da NVIDIA). No launcher AconteseNvidia, a instalação os baixa; com o victory play, grave e reinicie para baixar.";
/// A geração de quadros que esta partida não começou com ela: só fica pronta numa partida que
/// já começa com ela (uma partida com ela pronta mas desligada segurou alguns PCs a 14 fps,
/// #515, #574), então ligar pede reinício; numa partida que começou com ela, muda na hora.
const FRAMEGEN_RESTART: &str = "REINICIE PARA LIGAR A GERAÇÃO DE QUADROS: ESTA PARTIDA COMEÇOU SEM ELA";

/// A pergunta aberta sobre o menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Ask {
    /// Mudou algo que só vale com o jogo aberto de novo: reiniciar agora?
    Restart,
    /// Primeira partida com esta tradução de shaders: preparar agora?
    Preload,
}

const ASK_RESTART: (&str, &str, &str, &str) = (
    "REINICIAR AGORA?",
    "Você mudou opções que só valem quando o jogo abre de novo. Reiniciar agora? O progresso desde o último save do jogo se perde.",
    "REINICIAR AGORA",
    "DEPOIS",
);
const ASK_PRELOAD: (&str, &str, &str, &str) = (
    "PREPARAR SHADERS E PIPELINES?",
    "É a primeira partida com este motor (ou com estas opções). Preparar agora traduz todos os shaders e monta as pipelines antes de jogar: leva alguns minutos, mas tira os engasgos e as quedas nas áreas novas. O jogo fecha, o preparo roda numa janela e o jogo abre de novo sozinho. Se escolher AGORA NÃO, o menu não pergunta de novo: dá para preparar depois em SISTEMA.",
    "PREPARAR AGORA",
    "AGORA NÃO",
);

/// A linha de créditos, no canto de baixo.
const CREDIT: &str = "AconteseNvidia · motor VIctory-NVIDIA (trustno1) · desenho do menu: sixmoon (srmoon) · GPL-3.0";

/// O nome de um save como o menu o mostra.
fn shown_name(name: &str) -> String {
    let name = name.strip_suffix(".zip").unwrap_or(name);
    let mut out: String = name.chars().take(60).collect();
    if name.chars().count() > 60 {
        out.push('…');
    }
    out
}

/// The card the game runs on (`VICTORY_ADAPTER`, a part of its name; empty: the one the monitor
/// is plugged into, else the one with the most memory). Read at the start: a change restarts.
const ADAPTER: &str = "VICTORY_ADAPTER";

/// AUTO, then each card of the PC's with 2 GB of its own memory or more (no virtual displays,
/// no integrated GPUs), by its full name.
fn adapters() -> &'static [(&'static str, &'static str)] {
    static ALL: std::sync::OnceLock<&'static [(&'static str, &'static str)]> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        let mut all: Vec<(&'static str, &'static str)> = vec![("", "AUTO")];
        #[cfg(windows)]
        // SAFETY: a factory of our own, adapters only described.
        unsafe {
            use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
            if let Ok(factory) = CreateDXGIFactory1::<IDXGIFactory1>() {
                for i in 0.. {
                    let Ok(adapter) = factory.EnumAdapters1(i) else { break };
                    let Ok(desc) = adapter.GetDesc1() else { continue };
                    if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || (desc.DedicatedVideoMemory as u64) < (2 << 30) {
                        continue;
                    }
                    let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
                    let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_owned();
                    if all.iter().any(|(v, _)| *v == name) {
                        continue;
                    }
                    let gb = (desc.DedicatedVideoMemory as u64 + (512 << 20)) >> 30;
                    let shown = format!("{} {gb} GB", name.trim_start_matches("NVIDIA ").trim_start_matches("GeForce ").to_ascii_uppercase());
                    all.push((Box::leak(name.into_boxed_str()), Box::leak(shown.into_boxed_str())));
                }
            }
        }
        Box::leak(all.into_boxed_slice())
    })
}

/// What the start a restart asks for does before the game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Then {
    /// Nothing: the game at once.
    Play,
    /// Makes every shader first (`VICTORY_PRELOAD=1`, for that start alone).
    Preload,
    /// Deletes the shaders and pipelines made so far first (`VICTORY_CLEAR_SHADERS=1`, for that
    /// start alone).
    ClearShaders,
}

impl Then {
    /// The PowerShell that sets the start's variable, before the launcher's command.
    fn switch(self) -> &'static str {
        match self {
            Then::Play => "",
            Then::Preload => "$env:VICTORY_PRELOAD='1'; ",
            Then::ClearShaders => "$env:VICTORY_CLEAR_SHADERS='1'; ",
        }
    }
}

fn get(var: &str) -> String {
    std::env::var(var).unwrap_or_default()
}

/// Where the menu saves: the file `VICTORY_MENU_FILE` names (`victory play` sets it); else,
/// however the game was started (a script, another launcher), the one `victory play` reads at
/// every start, `victory-settings.txt` in `VICTORY_HOME` or `%LOCALAPPDATA%\victory`.
fn settings_file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("VICTORY_MENU_FILE")
        .or_else(|| set("VICTORY_HOME").map(|home| home.join("victory-settings.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|base| base.join("victory").join("victory-settings.txt")))
}

/// The first start of a new victory.exe: the seconds it plays before it starts
/// again by itself (`VICTORY_WARMUP_RESTART`, set by the launcher while the exe
/// has no mark under `%LOCALAPPDATA%\victory\warmed`). On the RTX 5070, every
/// new build's first run stayed at a flat 14 fps (Present ~40 ms) for as long as
/// it ran, and every later run was normal (27-29 fps), even after a first run of
/// 45 seconds; a copy of an exe already run was fast at once (2026-11-27). Likely
/// the driver's cache of the program; not ours to fix, so it is run through once.
/// Draws in a frame from which the warm-up's time counts: the game's scenes
/// (loading into the world: about 300, in the world: thousands), not its
/// title screen and menus (about 10).
const SCENE_DRAWS: u64 = 100;

pub(crate) fn warmup_seconds() -> Option<u64> {
    get("VICTORY_WARMUP_RESTART").parse().ok().filter(|s| *s > 0)
}

/// Marks this victory.exe as warmed up, whether it went down. Only a
/// written mark can end the warm-up: the launcher arms a new one whenever
/// none exists (`apps/victory/src/play.rs`, `warmup_mark`), so the write's
/// result is what decides whether the restart is safe to do.
fn mark_written(mark: &std::path::Path) -> bool {
    if let Some(dir) = mark.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(mark, "this victory.exe was warmed up (its first start, then a restart)\r\n").is_ok()
}

/// The start's notice lines for the warm-up start ([`warmup_seconds`]).
pub(crate) fn warmup_notice(seconds: u64) -> Vec<String> {
    vec![
        "FIRST START OF THIS VERSION: A ONE-TIME WARM-UP".to_owned(),
        format!("THE GAME RESTARTS BY ITSELF {seconds} SECONDS AFTER IT"),
        "LOADS INTO THE GAME (PRESS A AT THE TITLE SCREEN)".to_owned(),
        "THIS HAPPENS ONCE PER NEW VERSION, AND IS NEEDED:".to_owned(),
        "WITHOUT IT THE FIRST RUN STAYS AT ABOUT 14 FPS".to_owned(),
        String::new(),
    ]
}

/// Starts `command_line` in a console window of its own, with that console's input and output.
/// (`std::process::Command` always hands its child this process's standard handles: the restarted
/// launcher then wrote into the old launcher's pipe and log, not its own window, and kept the old
/// launcher waiting on that pipe.)
fn new_console(command_line: &str, cwd: Option<&std::ffi::OsStr>) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
    let mut line: Vec<u16> = command_line.encode_utf16().chain(Some(0)).collect();
    let cwd = cwd.map(|p| p.encode_wide().chain(Some(0)).collect::<Vec<_>>());
    // SAFETY: plain structs, zero is their empty value.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `line` is a writable, terminated UTF-16 string; no handles inherited; this
    // process's environment. The optional directory stays alive through the call.
    let made = unsafe {
        CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            std::ptr::null(),
            cwd.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
            &startup,
            &mut process,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the two handles CreateProcessW gave, closed once.
    unsafe {
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

/// Whether a change of `item` shows at once. Frame generation does when this run started with
/// it ready (the launcher asks for that whenever Streamline is there).
fn live(item: &Item) -> bool {
    item.live || (item.var == "VICTORY_MENU_FRAMEGEN" && crate::streamline::framegen_live())
}

/// Whether the frame-rate line is shown at the top while the menu is closed
/// (`VICTORY_FPS_LINE=0`: not; the menu changes it).
fn fps_line_on() -> &'static AtomicBool {
    static ON: OnceLock<AtomicBool> = OnceLock::new();
    ON.get_or_init(|| AtomicBool::new(std::env::var_os("VICTORY_FPS_LINE").is_none_or(|v| v != "0")))
}

/// That line: the frames rendered a second and, while frame generation shows more, those shown.
fn fps_line() -> Option<String> {
    if !fps_line_on().load(Ordering::Relaxed) {
        return None;
    }
    // The stats panel has that corner (F3), and says the same.
    if super::panel::shown().load(Ordering::Relaxed) {
        return None;
    }
    let fps = f64::from(super::METER_FPS_TENTHS.load(Ordering::Relaxed)) / 10.0;
    if fps <= 0.0 {
        return None;
    }
    Some(match crate::streamline::shown_per_frame() {
        1 => format!("FPS: {fps:.1}"),
        per => format!("FPS: {fps:.1}  FG: {:.1}", fps * f64::from(per)),
    })
}

/// O índice de `value` entre os valores da opção (um valor desconhecido: mostrado como está).
fn index_of(item: &Item, value: &str) -> Option<usize> {
    if item.var == "VICTORY_SHADOW_LIFT" && value.is_empty() {
        return Some(0);
    }
    item.values().iter().position(|(v, _)| *v == value)
}

/// O que o menu mostra para `value`: o nome dele, um valor desconhecido como está, e um valor
/// que o launcher não definiu (uma partida sem o launcher) como "PADRÃO".
fn shown_value(item: &Item, value: &str) -> String {
    match index_of(item, value) {
        Some(i) => item.values()[i].1.to_owned(),
        None if value.is_empty() => "PADRÃO".to_owned(),
        None => value.to_uppercase(),
    }
}

#[derive(Clone, Copy)]
enum MenuKey {
    Keyboard(u16),
    Pad(u16),
}

static MENU_KEYS: Mutex<Vec<MenuKey>> = Mutex::new(Vec::new());

// A toggle stays pending until the frame has applied it or focus loss cancels it.
// The input sampler can run many times before a single presented frame.
static PAD_TOGGLES: AtomicUsize = AtomicUsize::new(0);
// Invalidate pad events even if a frame has already taken them out of the queue.
static PAD_GENERATION: AtomicUsize = AtomicUsize::new(0);

/// Whether F1 is open, and whether a controller toggle is queued or being processed.
pub fn settings_pad_capture() -> (bool, bool) {
    let pending = PAD_TOGGLES.load(Ordering::Acquire) != 0;
    (crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed), pending)
}

/// Queue a controller action from GameInput's pad sampler. When the pad loses
/// focus or disconnects, cancel its unconsumed actions. Keyboard events retain
/// their original order in both cases.
pub fn settings_pad_key(key: Option<u16>) {
    let mut keys = MENU_KEYS.lock().unwrap_or_else(|e| e.into_inner());
    match key {
        Some(vk) => {
            if vk == VK_F1 {
                PAD_TOGGLES.fetch_add(1, Ordering::Relaxed);
            }
            keys.push(MenuKey::Pad(vk));
        }
        None => {
            PAD_GENERATION.fetch_add(1, Ordering::Release);
            keys.retain(|key| {
                if matches!(key, MenuKey::Pad(VK_F1)) {
                    PAD_TOGGLES.fetch_sub(1, Ordering::Release);
                }
                matches!(key, MenuKey::Keyboard(_))
            });
        }
    }
}

fn focused() -> bool {
    let mut process = 0;
    // SAFETY: plain queries; room for the answer.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
    process == std::process::id()
}

/// Teclas apertadas, juntadas numa thread própria a cada 10 ms: um quadro dura 50 ms ou mais,
/// e um toque curto cairia entre dois quadros.
fn watch_keys() {
    static WATCH: std::sync::Once = std::sync::Once::new();
    WATCH.call_once(|| {
        let _ = std::thread::Builder::new().name("settings menu keys".into()).spawn(|| {
            const WATCHED: [u16; 10] = [VK_F1, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE, VK_TAB, VK_PRIOR, VK_NEXT];
            let mut was = [false; WATCHED.len()];
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let ours = focused();
                for (i, &vk) in WATCHED.iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    // Tab, PageUp e PageDown só contam com o menu aberto: fechado, são do jogo.
                    let menu_only = matches!(vk, VK_TAB | VK_PRIOR | VK_NEXT);
                    if down && !was[i] && (!menu_only || crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)) {
                        MENU_KEYS.lock().unwrap_or_else(|e| e.into_inner()).push(MenuKey::Keyboard(vk));
                    }
                    was[i] = down;
                }
            }
        });
    });
}

// As cores do menu: um painel escuro com o gradiente de pôr do sol (rosa → laranja).
const BACKDROP: Rgba = Rgba(6, 3, 12, 150);
const PANEL: Rgba = Rgba(20, 11, 30, 234);
const CARD: Rgba = Rgba(36, 20, 52, 236);
const WHITE: Rgba = Rgba(255, 255, 255, 255);
const DIM: Rgba = Rgba(206, 194, 222, 255);
const FAINT: Rgba = Rgba(255, 255, 255, 36);
const PINK: Rgba = Rgba(255, 79, 154, 255);
const ORANGE: Rgba = Rgba(255, 160, 72, 255);
const TEAL: Rgba = Rgba(72, 222, 206, 255);
const KEYCAP: Rgba = Rgba(255, 255, 255, 230);
const INK: Rgba = Rgba(24, 12, 34, 255);

/// Uma faixa com cor que vai de `from` (à esquerda) a `to` (à direita).
fn gradient(canvas: &mut Canvas, x: i32, y: i32, w: i32, h: i32, from: Rgba, to: Rgba) {
    let span = (w - 1).max(1) as f32;
    for i in 0..w.max(0) {
        let t = i as f32 / span;
        let mix = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        canvas.rect(x + i, y, 1, h, Rgba(mix(from.0, to.0), mix(from.1, to.1), mix(from.2, to.2), mix(from.3, to.3)));
    }
}

/// Uma linha da lista como o menu a desenha.
struct Entry {
    label: String,
    value: Option<String>,
    /// Uma etiqueta pequena antes do valor ("NA HORA", "AO REINICIAR").
    tag: Option<(&'static str, Rgba)>,
}

/// Uma linha da aba: uma opção (índice em [`ITEMS`]) ou uma ação (índice em [`ACTIONS`]).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Row {
    Item(usize),
    Action(usize),
}

/// O menu de um apresentador.
pub(super) struct Menu {
    /// Os valores escolhidos, por opção.
    values: Vec<String>,
    /// Os valores gravados por último.
    started: Vec<String>,
    /// Os valores com que esta partida começou (o que pede reinício se mudou).
    at_start: Vec<String>,
    /// A aba aberta, e a linha escolhida nela.
    tab: usize,
    at: usize,
    /// O foco está na barra de abas (Esquerda/Direita trocam de aba).
    on_tabs: bool,
    note: String,
    changed: bool,
    /// O que o canvas tem quando o menu está fechado: a linha de fps.
    painted: Option<String>,
    painted_at: Option<std::time::Instant>,
    overlay: Option<Overlay>,
    canvas: Option<Canvas>,
    failed: bool,
    /// Os saves da pasta Saves que dá para importar (lidos ao abrir o menu), e o escolhido na
    /// lista (`imports.len()`: a linha de voltar), mostrada enquanto `picking`.
    imports: Vec<String>,
    import_at: usize,
    picking: bool,
    /// A lista de teclas, enquanto aparece.
    binds: Option<binds::Binds>,
    /// A pergunta aberta, e a resposta marcada (sim).
    ask: Option<Ask>,
    ask_yes: bool,
    /// Os valores quando o jogador disse DEPOIS ao reinício: não pergunta de novo por eles.
    declined: Option<Vec<String>>,
    preload_asked: bool,
    born: std::time::Instant,
}

impl Menu {
    pub(super) fn new() -> Menu {
        // A thread de teclas começa agora: o F1 tem de ser visto com o menu fechado.
        watch_keys();
        // `VICTORY_MENU_OPEN=1`: aberto desde o início (para vê-lo numa rodada sem teclado).
        if std::env::var_os("VICTORY_MENU_OPEN").is_some_and(|v| v == "1") {
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        }
        let values: Vec<String> = ITEMS
            .iter()
            .map(|i| {
                let v = get(i.var);
                if i.var == "VICTORY_VEHICLE_AUTO_CENTER" && v != "1" { String::new() } else { v }
            })
            .collect();
        Menu::with_values(values)
    }

    fn with_values(values: Vec<String>) -> Menu {
        Menu {
            started: values.clone(),
            at_start: values.clone(),
            values,
            tab: 0,
            at: 0,
            on_tabs: false,
            note: String::new(),
            changed: true,
            painted: None,
            painted_at: None,
            overlay: None,
            canvas: None,
            failed: false,
            imports: Vec::new(),
            import_at: 0,
            picking: false,
            binds: None,
            ask: None,
            ask_yes: true,
            declined: None,
            preload_asked: false,
            born: std::time::Instant::now(),
        }
    }

    fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    /// O valor da opção `var` como o menu o tem agora.
    fn value(&self, var: &str) -> &str {
        ITEMS.iter().position(|i| i.var == var).map_or("", |i| self.values[i].as_str())
    }

    /// A opção `i` fica de fora: a linha de imagem do console não escolhido.
    fn hidden(&self, i: usize) -> bool {
        let series_s = self.value(CONSOLE) == "series-s";
        ITEMS.get(i).is_some_and(|item| if series_s { item.var == X_RES } else { item.var == S_RES })
    }

    /// As linhas da aba aberta.
    fn rows(&self) -> Vec<Row> {
        let tab = TABS[self.tab].0;
        if tab == Tab::Sistema {
            return (0..ACTIONS.len()).map(Row::Action).collect();
        }
        ITEMS.iter().enumerate().filter(|(i, item)| item.tab == tab && !self.hidden(*i)).map(|(i, _)| Row::Item(i)).collect()
    }

    /// A linha escolhida.
    fn row(&self) -> Option<Row> {
        self.rows().get(self.at).copied()
    }

    /// Alguma mudança desde o início da partida só vale com o jogo aberto de novo.
    fn needs_restart(&self) -> bool {
        ITEMS.iter().enumerate().any(|(i, item)| self.values[i] != self.at_start[i] && !live(item))
    }

    /// Troca de aba, `step` (+1 / -1) com volta nas pontas.
    fn go_tab(&mut self, step: isize) {
        self.tab = (self.tab as isize + step).rem_euclid(TABS.len() as isize) as usize;
        self.at = 0;
        self.note.clear();
    }

    fn open_menu(&mut self) {
        crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        self.note.clear();
        self.picking = false;
        self.binds = None;
        self.on_tabs = false;
        self.read_imports();
        if let Some(i) = ITEMS.iter().position(|item| item.var == "VICTORY_VEHICLE_AUTO_CENTER") {
            self.values[i] = if get(ITEMS[i].var) == "1" { "1" } else { "" }.to_owned();
        }
        self.changed = true;
    }

    /// Fecha o menu; se há mudança que pede reinício (e o jogador não disse DEPOIS para
    /// estes mesmos valores), pergunta antes.
    fn close(&mut self) {
        if self.needs_restart() && self.declined.as_ref() != Some(&self.values) {
            self.ask = Some(Ask::Restart);
            self.ask_yes = true;
            self.changed = true;
            return;
        }
        crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
        self.note.clear();
        self.picking = false;
        self.binds = None;
        self.changed = true;
    }

    /// A resposta à pergunta aberta.
    fn answer(&mut self, ask: Ask, yes: bool) {
        self.ask = None;
        self.changed = true;
        match (ask, yes) {
            (Ask::Restart, true) => {
                if self.save() {
                    self.restart(Then::Play);
                }
            }
            (Ask::Restart, false) => {
                self.declined = Some(self.values.clone());
                crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
                "AS MUDANÇAS VALEM NA PRÓXIMA PARTIDA".clone_into(&mut self.note);
            }
            (Ask::Preload, true) => {
                if self.save() {
                    self.restart(Then::Preload);
                }
            }
            (Ask::Preload, false) => {
                if !crate::preload_mark::mark_declined() {
                    tracing::warn!("settings menu: the preload's 'no' could not be noted; it may be asked again");
                }
                crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed);
            }
        }
    }

    /// Pergunta uma vez, uns segundos depois do início, se prepara os shaders e as pipelines,
    /// quando isso não foi feito nem recusado com esta tradução (`crate::preload_mark`) e o
    /// launcher está lá para fazer o preparo (`VICTORY_MENU_PLAY`). Não na partida de
    /// aquecimento, que reinicia sozinha. `VICTORY_PRELOAD_ASK=0`: nunca pergunta.
    fn maybe_ask_preload(&mut self) {
        if self.preload_asked || self.born.elapsed() < Duration::from_secs(6) {
            return;
        }
        self.preload_asked = true;
        if get("VICTORY_MENU_PLAY").is_empty() || get("VICTORY_PRELOAD_ASK") == "0" || warmup_seconds().is_some() {
            return;
        }
        if !crate::preload_mark::not_asked_yet() {
            return;
        }
        tracing::info!("settings menu: no preload with this translation yet; asking");
        crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        self.ask = Some(Ask::Preload);
        self.ask_yes = true;
        self.changed = true;
    }

    /// Enquanto uma tecla é esperada para TECLAS: a tecla ou o botão apertado é gravado.
    fn hear_binding(&mut self) {
        let Some(b) = self.binds.as_mut() else { return };
        let Some(vk) = b.heard() else { return };
        let (name, label) = binds::ROWS[b.at];
        let key = binds::name(vk);
        self.note = if b.set(name, &key) { format!("{label}: {}", key.to_uppercase()) } else { "NÃO DEU PARA GRAVAR O BINDINGS.INI".to_owned() };
        self.changed = true;
    }

    /// Muda a opção `i` em `step` (+1 / -1) pelos valores dela.
    fn change(&mut self, i: usize, step: isize) {
        let item = &ITEMS[i];
        let n = item.values().len() as isize;
        let now = index_of(item, &self.values[i]).map_or(-1, |x| x as isize);
        let mut next = if now < 0 { if step > 0 { 0 } else { n - 1 } } else { (now + step).rem_euclid(n) };
        // Sem DLAA no Series S (`S_MODES`): a linha do DLSS passa por cima dele.
        if item.var == DLSS && item.values()[next as usize].0 == "dlaa" && self.value(CONSOLE) == "series-s" {
            next = (next + step.signum()).rem_euclid(n);
        }
        self.values[i] = item.values()[next as usize].0.to_owned();
        if live(item) {
            self.apply_live(i);
        }
        self.note.clear();
        if item.var == FRAMEGEN && !live(item) && !matches!(self.values[i].as_str(), "" | "0") {
            FRAMEGEN_RESTART.clone_into(&mut self.note);
        }
        self.match_series_s(item.var);
    }

    /// No Series S o tamanho da cena e o modo do DLSS são uma escolha só: mudar um
    /// (`changed`) acerta o outro. DLSS desligado é o 720 do jogo, e 720 escolhido o deixa
    /// desligado.
    fn match_series_s(&mut self, changed: &str) {
        let (Some(dlss), Some(res)) = (ITEMS.iter().position(|i| i.var == DLSS), ITEMS.iter().position(|i| i.var == S_RES)) else {
            return;
        };
        if self.value(CONSOLE) != "series-s" {
            return;
        }
        // DLAA, escolhido no Series X antes de trocar o console: o 720 do jogo em qualidade.
        if self.values[dlss] == "dlaa" {
            "quality".clone_into(&mut self.values[dlss]);
            "720".clone_into(&mut self.values[res]);
            return;
        }
        let off = matches!(self.values[dlss].as_str(), "" | "off");
        if changed == DLSS {
            let size = S_MODES.iter().find(|(_, m)| *m == self.values[dlss]).map_or("720", |(s, _)| *s);
            size.clone_into(&mut self.values[res]);
        } else if changed == S_RES
            && !(off && self.values[res] == "720")
            && let Some((_, mode)) = S_MODES.iter().find(|(s, _)| *s == self.values[res])
        {
            (*mode).clone_into(&mut self.values[dlss]);
        }
    }

    /// Uma opção que o motor lê a cada uso: mudada no ambiente desta partida na hora.
    fn apply_live(&self, i: usize) {
        let (var, value) = (ITEMS[i].var, &self.values[i]);
        // SAFETY: the variables changed here are read by this build with
        // std::env::var at each use; Windows' environment block is locked by
        // the process heap's routines, and std holds its own lock.
        unsafe {
            if value.is_empty() {
                std::env::remove_var(var);
            } else {
                std::env::set_var(var, value);
            }
        }
        match var {
            // Desligada (0) ou os quadros mostrados por quadro feito, do próximo present em diante.
            "VICTORY_MENU_FRAMEGEN" => crate::streamline::set_framegen(value.parse().unwrap_or(0)),
            "VICTORY_FPS_LINE" => fps_line_on().store(value != "0", Ordering::Relaxed),
            "VICTORY_PANEL" => super::panel::shown().store(value == "1", Ordering::Relaxed),
            "VICTORY_ADVISOR" => super::panel::advisor_shown().store(value == "1", Ordering::Relaxed),
            _ => {}
        }
    }

    /// Grava os valores mudados por cima dos do arquivo de configurações.
    fn save(&mut self) -> bool {
        let Some(path) = settings_file() else {
            self.note = "SEM PASTA PARA O ARQUIVO DE CONFIGURAÇÕES".to_owned();
            return false;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut kept: Vec<(String, String)> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
            .filter(|(k, _)| k.starts_with("VICTORY_"))
            .collect();
        for (i, item) in ITEMS.iter().enumerate() {
            if self.values[i] == self.started[i] {
                continue;
            }
            kept.retain(|(k, _)| k != item.var);
            kept.push((item.var.to_owned(), self.values[i].clone()));
        }
        let mut text = String::from("# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n");
        for (k, v) in &kept {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                tracing::info!(path = %path.display(), "settings menu: saved");
                self.started = self.values.clone();
                self.note = if std::env::var_os("VICTORY_MENU_FILE").is_some() {
                    "SALVO. VALE NA PRÓXIMA PARTIDA"
                } else {
                    // Aberto de outro jeito (um script, outro launcher): o arquivo que o
                    // `victory play` lê a cada partida, e que esta partida não leu.
                    "SALVO. VALE QUANDO O VICTORY.EXE ABRIR O JOGO"
                }
                .to_owned();
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: not saved");
                self.note = "NÃO DEU PARA GRAVAR O ARQUIVO DE CONFIGURAÇÕES".to_owned();
                false
            }
        }
    }

    /// Grava, e pergunta se reinicia agora quando alguma mudança só vale assim.
    fn save_and_ask(&mut self) {
        if self.save() {
            if self.needs_restart() {
                self.ask = Some(Ask::Restart);
                self.ask_yes = true;
            } else {
                "SALVO. TUDO JÁ ESTÁ VALENDO".clone_into(&mut self.note);
            }
        }
    }

    /// Abre o launcher de novo num console novo, uns segundos depois, e encerra esta partida.
    /// `then` diz o que essa partida faz antes do jogo ([`Then::switch`]).
    fn restart(&mut self, then: Then) {
        self.restart_as(then, false);
    }

    /// [`Menu::restart`]; `own_command`: sem a linha do launcher (o victory.exe aberto à mão),
    /// com o comando com que este processo começou (a importação de save, que não pode deixar
    /// o jogo rodando; os reinícios das configurações continuam pedindo o launcher).
    fn restart_as(&mut self, then: Then, own_command: bool) {
        let quoted = |s: &std::ffi::OsStr| format!("'{}'", s.to_string_lossy().replace('\'', "''"));
        let (play, args) = match std::env::var_os("VICTORY_MENU_PLAY") {
            // Pela variável, não pelo texto: o PowerShell também lê aspas tipográficas como
            // aspas, e o caminho de um launcher com uma delas quebrava o comando (#563).
            Some(_) => ("$env:VICTORY_MENU_PLAY".to_owned(), get("VICTORY_MENU_ARGS")),
            None => {
                let Some(exe) = std::env::current_exe().ok().filter(|_| own_command) else {
                    self.note = "SALVO. ABRA O LAUNCHER DE NOVO VOCÊ MESMO".to_owned();
                    return;
                };
                let args: Vec<String> = std::env::args_os().skip(1).map(|a| quoted(&a)).collect();
                (quoted(exe.as_os_str()), args.join(" "))
            }
        };
        let cwd = std::env::var_os("VICTORY_MENU_CWD").filter(|p| !p.is_empty());
        // O que essa partida faz antes vai por uma variável que os dois launchers leem (o
        // preload do victory.exe é `--preload`, o do script `-Preload`: a opção do script dada
        // ao victory.exe foi recusada, e a janela fechou antes de dar para ler, 27/11/2026).
        // Um launcher que falha mantém a janela até o Enter.
        let command = format!(
            "Start-Sleep 3; {}& {play} {args}; if ($LASTEXITCODE) {{ Read-Host 'A partida falhou (veja acima). Aperte Enter para fechar esta janela' }}",
            then.switch()
        );
        let shell = format!(
            "powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"{}\"",
            command.replace('"', "\\\"")
        );
        match new_console(&shell, cwd.as_deref()) {
            Ok(()) => {
                tracing::info!(command, ?then, "settings menu: restarting");
                // Encerrado na hora: std::process::exit descarrega as DLLs, o que com o
                // Streamline carregado não voltava (um processo sem janela que sobrava).
                // SAFETY: this process, with nothing of its own left to save.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                    TerminateProcess(GetCurrentProcess(), 0);
                }
                std::process::exit(0);
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: restart failed");
                self.note = "SALVO, MAS O REINÍCIO FALHOU".to_owned();
            }
        }
    }

    /// A partida de aquecimento ([`warmup_seconds`]): depois de o jogo desenhar cenas inteiras
    /// por esse tempo, este exe é marcado como aquecido (`VICTORY_WARMUP_MARK`) e o jogo começa
    /// de novo. O tempo conta do primeiro quadro com [`SCENE_DRAWS`] desenhos ou mais, não do
    /// início: um jogador que esperou na tela de título ("aperte A", uns dez desenhos por
    /// quadro) reiniciou depois de 20 segundos e ainda teve a primeira partida lenta, a 14 fps
    /// (27/11/2026).
    fn warmup(&mut self) {
        static BEGAN: OnceLock<std::time::Instant> = OnceLock::new();
        static DONE: AtomicBool = AtomicBool::new(false);
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(seconds) = warmup_seconds() else { return };
        if DONE.load(Ordering::Relaxed) {
            return;
        }
        let ever = crate::list::draws_ever();
        let this_frame = ever.saturating_sub(LAST.swap(ever, Ordering::Relaxed));
        if BEGAN.get().is_none() && this_frame < SCENE_DRAWS {
            return;
        }
        if BEGAN.get_or_init(std::time::Instant::now).elapsed() < Duration::from_secs(seconds) {
            return;
        }
        DONE.store(true, Ordering::Relaxed);
        let mark = std::path::PathBuf::from(get("VICTORY_WARMUP_MARK"));
        let marked = mark.as_os_str().is_empty() || mark_written(&mark);
        if marked {
            tracing::info!(seconds, mark = %mark.display(), "first start of this victory.exe: warmed up; the game starts again");
            self.restart(Then::Play);
        } else {
            // O launcher arma um aquecimento sempre que não há marca: uma que o PC não
            // conseguiu gravar traria o jogo para cá para sempre, então esta partida segue
            // no ritmo lento.
            tracing::warn!(mark = %mark.display(), "first start: the warmed mark could not be written; the game goes on, no restart");
            self.note = "AQUECIDO, MAS A MARCA NÃO FOI GRAVADA: ESTA PARTIDA SEGUE".to_owned();
        }
    }

    /// Lê quais saves a pasta Saves tem, mantendo o escolhido se ele ainda estiver lá.
    fn read_imports(&mut self) {
        let picked = self.imports.get(self.import_at).cloned();
        self.imports = crate::save_share::share().map(|s| crate::save_share::exports(&s)).unwrap_or_default();
        self.import_at = picked.and_then(|p| self.imports.iter().position(|n| *n == p)).unwrap_or(0);
    }

    /// Grava o save do jogo num zip novo na pasta Saves.
    fn export_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = "PASTAS DE SAVE DESCONHECIDAS NESTA PARTIDA".to_owned();
            return;
        };
        let name = format!("save {}", crate::save_share::stamp());
        match crate::save_share::export(&data, &share, &name) {
            Ok(to) => {
                tracing::info!(to = %to.display(), "settings menu: save exported");
                self.note = format!("EXPORTADO PARA SAVES: {}.ZIP", shown_name(&name).to_uppercase());
                self.read_imports();
            }
            Err(e) => {
                tracing::warn!(error = %e, share = %share.display(), "settings menu: save not exported");
                self.note = if e.kind() == std::io::ErrorKind::NotFound {
                    "NADA A EXPORTAR: O JOGO AINDA NÃO SALVOU"
                } else {
                    "A EXPORTAÇÃO FALHOU: NÃO DÁ PARA GRAVAR NA PASTA DO JOGO"
                }
                .to_owned();
            }
        }
    }

    /// Prepara o save escolhido para entrar no lugar na próxima partida, e reinicia o jogo.
    fn import_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = "PASTAS DE SAVE DESCONHECIDAS NESTA PARTIDA".to_owned();
            return;
        };
        let Some(name) = self.imports.get(self.import_at).cloned() else {
            self.note = "NENHUM SAVE PARA IMPORTAR: PONHA UM NA PASTA SAVES ANTES".to_owned();
            return;
        };
        if let Err(e) = crate::save_share::stage(&data, &share, &name) {
            tracing::warn!(error = %e, name, "settings menu: save import not staged");
            self.note = if e.kind() == std::io::ErrorKind::NotFound {
                "A IMPORTAÇÃO FALHOU: NÃO HÁ SAVE NESSE ZIP"
            } else {
                "A IMPORTAÇÃO FALHOU: O ZIP ESTÁ ESTRAGADO OU NÃO É UM SAVE"
            }
            .to_owned();
            return;
        }
        tracing::info!(name, "settings menu: save import staged; put in place at the next start");
        // Na hora, antes de um salvamento automático desta partida (o save preparado
        // substitui o atual no início, então a importação é segura de qualquer jeito). Só
        // volta aqui se falhou.
        self.note.clear();
        self.restart_as(Then::Play, true);
        if !self.note.is_empty() {
            self.note = "IMPORTADO, MAS O REINÍCIO FALHOU: FECHE O JOGO AGORA".to_owned();
        }
    }

    /// Apaga o arquivo de configurações: as do launcher na próxima partida.
    fn reset(&mut self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::remove_file(path);
        }
        self.note = "PADRÕES RESTAURADOS: VALEM NA PRÓXIMA PARTIDA".to_owned();
    }

    /// Muda uma opção e grava na hora: muitos jogadores mudavam e fechavam o menu sem as
    /// linhas de salvar, e perdiam a mudança.
    fn change_and_save(&mut self, i: usize, step: isize) {
        self.change(i, step);
        let saved = self.save();
        if saved && live(&ITEMS[i]) {
            self.note = "SALVO. JÁ ESTÁ VALENDO".to_owned();
        } else if saved && self.note.starts_with("SALVO") {
            self.note = "SALVO. VALE AO REINICIAR: AO FECHAR, O MENU PERGUNTA".to_owned();
        }
    }

    /// Uma ação da aba SISTEMA; `confirmed`: um segundo Enter logo depois do primeiro.
    fn act(&mut self, action: usize, confirmed: bool) {
        match action {
            SAVE => self.save_and_ask(),
            SAVE_RESTART => {
                if self.save() {
                    self.restart(Then::Play);
                }
            }
            PRELOAD if !confirmed => self.note = CONFIRM_PRELOAD.to_owned(),
            PRELOAD => {
                if self.save() {
                    self.restart(Then::Preload);
                }
            }
            CLEAR if !confirmed => self.note = CONFIRM_CLEAR.to_owned(),
            CLEAR => {
                if self.save() {
                    self.restart(Then::ClearShaders);
                }
            }
            EXPORT => self.export_save(),
            IMPORT => {
                self.read_imports();
                self.import_at = 0;
                self.picking = true;
            }
            RESET => self.reset(),
            SAVE_QUIT => {
                if self.save() {
                    tracing::info!("settings menu: saved, closing the game");
                    // Encerrado na hora, como um reinício (`restart_as` diz por quê).
                    // SAFETY: this process, with nothing of its own left to save.
                    #[cfg(windows)]
                    unsafe {
                        use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                        TerminateProcess(GetCurrentProcess(), 0);
                    }
                    std::process::exit(0);
                }
            }
            _ => self.close(),
        }
    }

    /// Uma tecla com o menu aberto.
    fn key(&mut self, vk: u16) {
        // A pergunta aberta toma as teclas.
        if let Some(ask) = self.ask {
            match vk {
                VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_TAB => self.ask_yes = !self.ask_yes,
                VK_RETURN => self.answer(ask, self.ask_yes),
                VK_ESCAPE | VK_F1 => self.answer(ask, false),
                _ => {}
            }
            return;
        }
        // Esc nas teclas: uma espera por tecla acaba; senão, volta às configurações.
        if vk == VK_ESCAPE && let Some(b) = self.binds.as_mut() {
            if b.waiting.take().is_none() {
                self.binds = None;
            }
            self.note.clear();
            return;
        }
        // Esc na lista de saves volta às configurações.
        if self.picking && vk == VK_ESCAPE {
            self.picking = false;
            self.note.clear();
            return;
        }
        if vk == VK_F1 || vk == VK_ESCAPE {
            self.close();
            return;
        }
        // Só um Enter logo depois do primeiro começa um preparo, uma limpeza ou uma
        // importação (qualquer outra tecla apaga a nota).
        let confirmed = [CONFIRM_PRELOAD, CONFIRM_CLEAR, CONFIRM_IMPORT].contains(&self.note.as_str());
        if confirmed {
            self.note.clear();
        }
        if self.picking {
            let (n, back) = (self.imports.len() + 1, self.import_at >= self.imports.len());
            match vk {
                VK_UP => self.import_at = (self.import_at + n - 1) % n,
                VK_DOWN => self.import_at = (self.import_at + 1) % n,
                VK_RETURN if back => self.picking = false,
                VK_RETURN if !confirmed => self.note = CONFIRM_IMPORT.to_owned(),
                VK_RETURN => self.import_save(),
                _ => {}
            }
            return;
        }
        if let Some(b) = self.binds.as_mut() {
            let n = binds::ROWS.len() + 1;
            let sensitivity = binds::ROWS.get(b.at).is_some_and(|(name, _)| *name == binds::SENSITIVITY);
            if b.waiting.is_none() {
                match vk {
                    VK_UP => b.at = (b.at + n - 1) % n,
                    VK_DOWN => b.at = (b.at + 1) % n,
                    VK_RETURN if b.at == binds::ROWS.len() => self.binds = None,
                    VK_LEFT | VK_RIGHT if sensitivity => {
                        self.note = match b.sensitivity(if vk == VK_LEFT { -1 } else { 1 }) {
                            Some(v) => format!("SENSIBILIDADE DO MOUSE: {v}"),
                            None => "NÃO DEU PARA GRAVAR O BINDINGS.INI".to_owned(),
                        };
                    }
                    VK_RETURN if !sensitivity => {
                        let label = binds::ROWS[b.at].1;
                        b.listen();
                        self.note = format!("APERTE UMA TECLA OU UM BOTÃO DO MOUSE: {label}");
                    }
                    _ => {}
                }
            }
            return;
        }
        match vk {
            VK_TAB | VK_NEXT => self.go_tab(1),
            VK_PRIOR => self.go_tab(-1),
            _ if self.on_tabs => match vk {
                VK_LEFT => self.go_tab(-1),
                VK_RIGHT => self.go_tab(1),
                VK_DOWN | VK_RETURN => {
                    self.on_tabs = false;
                    self.at = 0;
                }
                _ => {}
            },
            VK_UP if self.at == 0 => self.on_tabs = true,
            VK_UP => self.at -= 1,
            VK_DOWN => {
                if self.at + 1 < self.rows().len() {
                    self.at += 1;
                }
            }
            VK_LEFT | VK_RIGHT => {
                if let Some(Row::Item(i)) = self.row()
                    && ITEMS[i].var != BINDS
                {
                    self.change_and_save(i, if vk == VK_LEFT { -1 } else { 1 });
                }
            }
            VK_RETURN => match self.row() {
                Some(Row::Item(i)) if ITEMS[i].var == BINDS => match binds::Binds::open() {
                    Some(b) => {
                        self.binds = Some(b);
                        self.note.clear();
                    }
                    None => BINDS_OFF.clone_into(&mut self.note),
                },
                Some(Row::Item(i)) => self.change_and_save(i, 1),
                Some(Row::Action(a)) => self.act(a, confirmed),
                None => {}
            },
            _ => {}
        }
    }

    /// Um quadro foi apresentado: as teclas apertadas desde o último.
    pub(super) fn frame(&mut self) {
        self.warmup();
        self.maybe_ask_preload();
        let (pressed, generation) = {
            let mut keys = MENU_KEYS.lock().unwrap_or_else(|e| e.into_inner());
            (std::mem::take(&mut *keys), PAD_GENERATION.load(Ordering::Relaxed))
        };
        if pressed.is_empty() {
            self.hear_binding();
            return;
        }
        let toggles = pressed.iter().filter(|key| matches!(key, MenuKey::Pad(VK_F1))).count();
        for event in pressed {
            let vk = match event {
                MenuKey::Keyboard(vk) => vk,
                MenuKey::Pad(vk) if focused() && generation == PAD_GENERATION.load(Ordering::Acquire) => vk,
                MenuKey::Pad(_) => continue,
            };
            if Self::open() {
                self.key(vk);
                self.changed = true;
            } else if vk == VK_F1 {
                self.open_menu();
            }
        }
        if toggles != 0 {
            PAD_TOGGLES.fetch_sub(toggles, Ordering::Release);
        }
        self.hear_binding();
    }

    /// As linhas da lista que aparece (a da aba, a de saves ou a de teclas), a escolhida, o
    /// título e o texto do cartão à direita.
    fn listing(&self, streamline_configured: bool) -> (Vec<Entry>, Option<usize>, String, String, Option<(&'static str, Rgba)>) {
        if self.picking {
            let mut entries: Vec<Entry> = self.imports.iter().map(|n| Entry { label: shown_name(n), value: None, tag: None }).collect();
            entries.push(Entry { label: BACK.to_owned(), value: None, tag: None });
            let about = if self.imports.is_empty() { format!("{PICK_NONE}. {ABOUT_PICK}") } else { ABOUT_PICK.to_owned() };
            return (entries, Some(self.import_at), "IMPORTAR SAVE".to_owned(), about, None);
        }
        if let Some(b) = &self.binds {
            let mut entries: Vec<Entry> = binds::ROWS
                .iter()
                .map(|(name, label)| {
                    let value = b.value(name);
                    Entry { label: (*label).to_owned(), value: Some(if value.is_empty() { "NENHUMA".to_owned() } else { value }), tag: None }
                })
                .collect();
            entries.push(Entry { label: BACK.to_owned(), value: None, tag: None });
            return (entries, Some(b.at), "TECLAS".to_owned(), ABOUT_BINDS.to_owned(), None);
        }
        let rows = self.rows();
        let entries = rows
            .iter()
            .map(|row| match *row {
                Row::Item(i) => {
                    let item = &ITEMS[i];
                    let tag = if live(item) {
                        Some(("NA HORA", TEAL))
                    } else if self.values[i] != self.at_start[i] {
                        Some(("AO REINICIAR", ORANGE))
                    } else {
                        None
                    };
                    Entry { label: item.label.to_owned(), value: Some(shown_value(item, &self.values[i])), tag }
                }
                Row::Action(a) => Entry { label: ACTIONS[a].0.to_owned(), value: None, tag: None },
            })
            .collect();
        let picked = (!self.on_tabs).then_some(self.at);
        let (title, about, status) = match rows.get(self.at) {
            Some(Row::Item(i)) => {
                let item = &ITEMS[*i];
                let about = if item.var == DLSS && !matches!(self.values[*i].as_str(), "" | "off") && !streamline_configured {
                    ABOUT_NO_DLSS
                } else {
                    item.about
                };
                let status = if live(item) { ("MUDA NA HORA", TEAL) } else { ("VALE QUANDO O JOGO ABRIR DE NOVO", ORANGE) };
                (item.label.to_owned(), about.to_owned(), Some(status))
            }
            Some(Row::Action(a)) => (ACTIONS[*a].0.to_owned(), ACTIONS[*a].1.to_owned(), None),
            None => (String::new(), String::new(), None),
        };
        (entries, picked, title, about, status)
    }

    /// Pinta o menu inteiro no `canvas` (o tamanho da imagem).
    fn paint(&self, canvas: &mut Canvas) {
        self.paint_with(canvas, std::env::var_os("VICTORY_STREAMLINE_DIR").is_some());
    }

    fn paint_with(&self, canvas: &mut Canvas, streamline_configured: bool) {
        let (w, h) = (canvas.w as i32, canvas.h as i32);
        let s = |v: f32| (v * h as f32 / 1080.0).round() as i32;
        let st = |face: Face, size: f32, colour: Rgba, align: Align| Style { face, size: s(size).max(8) as u32, colour, align, upper: false };
        canvas.clear();
        canvas.rect(0, 0, w, h, BACKDROP);
        // O painel, com a faixa de pôr do sol no alto.
        let pw = (w - 2 * s(100.0)).clamp(w.min(s(640.0)), s(1720.0)).min(w);
        let ph = (h - 2 * s(60.0)).max(h.min(s(420.0))).min(h);
        let (px, py) = ((w - pw) / 2, (h - ph) / 2);
        canvas.rect(px, py, pw, ph, PANEL);
        gradient(canvas, px, py, pw, s(6.0), PINK, ORANGE);
        let left = px + s(48.0);
        let right = px + pw - s(48.0);
        let (title_w, _) = canvas.text("ACONTESENVIDIA", left, py + s(26.0), st(Face::Heading, 46.0, WHITE, Align::Left));
        canvas.text("CONFIGURAÇÕES", left + title_w + s(18.0), py + s(44.0), st(Face::Heading, 26.0, PINK, Align::Left));
        let close_hint = match crate::settings_pad_mode() {
            crate::SettingsPadMode::Off => "F1 OU ESC FECHA",
            _ => "F1, ESC OU B FECHA",
        };
        canvas.text(close_hint, right, py + s(44.0), st(Face::Heading, 22.0, DIM, Align::Right));
        // As abas.
        let tab_y = py + s(104.0);
        let mut x = left;
        let sub = self.picking || self.binds.is_some();
        for (t, (_, name)) in TABS.iter().enumerate() {
            let style = st(Face::Heading, 27.0, WHITE, Align::Left);
            let (tw, _) = Canvas::measure(name, style);
            let active = t == self.tab;
            if active && self.on_tabs && !sub && self.ask.is_none() {
                canvas.rect(x - s(14.0), tab_y - s(6.0), tw + s(28.0), s(48.0), FAINT);
            }
            canvas.text(name, x, tab_y, Style { colour: if active { WHITE } else { DIM }, ..style });
            if active {
                gradient(canvas, x, tab_y + s(40.0), tw, s(4.0), PINK, ORANGE);
            }
            x += tw + s(46.0);
        }
        canvas.hline(px + s(24.0), tab_y + s(54.0), pw - s(48.0), FAINT);
        // A lista (à esquerda) e o cartão (à direita).
        let (entries, picked, title, about, status) = self.listing(streamline_configured);
        let list_top = tab_y + s(76.0);
        let footer_top = py + ph - s(122.0);
        let list_w = (pw as f32 * 0.58) as i32;
        let row_h = s(50.0);
        let max_rows = ((footer_top - list_top - s(12.0)) / row_h).max(1) as usize;
        let sel = picked.unwrap_or(0);
        let first = sel.saturating_sub(max_rows / 2).min(entries.len().saturating_sub(max_rows));
        let value_right = left + list_w - s(40.0);
        for (k, entry) in entries.iter().enumerate().skip(first).take(max_rows) {
            let y = list_top + (k - first) as i32 * row_h;
            let on = picked == Some(k) && self.ask.is_none();
            if on {
                gradient(canvas, left - s(18.0), y, list_w, row_h, Rgba(255, 79, 154, 215), Rgba(255, 160, 72, 60));
            }
            let face = if entry.value.is_none() { Face::Heading } else { Face::Body };
            canvas.text(&entry.label, left, y + s(11.0), st(face, 25.0, WHITE, Align::Left));
            let mut tag_right = value_right;
            if let Some(value) = &entry.value {
                let shown = if on { format!("‹  {value}  ›") } else { value.clone() };
                let (vw, _) = canvas.text(&shown, value_right, y + s(11.0), st(Face::Body, 25.0, if on { WHITE } else { DIM }, Align::Right));
                tag_right = value_right - vw - s(18.0);
            }
            if let Some((tag, colour)) = entry.tag {
                canvas.text(tag, tag_right, y + s(17.0), st(Face::Heading, 17.0, if on { WHITE } else { colour }, Align::Right));
            }
        }
        if first > 0 {
            canvas.text("▲", value_right, list_top - s(26.0), st(Face::Heading, 20.0, DIM, Align::Right));
        }
        if first + max_rows < entries.len() {
            canvas.text("▼ MAIS", value_right, list_top + max_rows as i32 * row_h, st(Face::Heading, 20.0, PINK, Align::Right));
        }
        let card_x = left + list_w + s(24.0);
        let card_w = right - card_x;
        let card_h = footer_top - list_top - s(14.0);
        if card_w > s(200.0) && card_h > s(120.0) {
            canvas.rect(card_x, list_top, card_w, card_h, CARD);
            gradient(canvas, card_x, list_top, card_w, s(4.0), PINK, ORANGE);
            let inner = card_w - s(56.0);
            let mut yy = list_top + s(28.0);
            let head = st(Face::Heading, 30.0, WHITE, Align::Left);
            for line in Canvas::wrap(&title, inner, head) {
                canvas.text(&line, card_x + s(28.0), yy, head);
                yy += s(38.0);
            }
            yy += s(10.0);
            let body = st(Face::Light, 23.0, DIM, Align::Left);
            for line in Canvas::wrap(&about, inner, body) {
                if yy > list_top + card_h - s(70.0) {
                    break;
                }
                canvas.text(&line, card_x + s(28.0), yy, body);
                yy += s(31.0);
            }
            if let Some((text, colour)) = status {
                canvas.text(text, card_x + s(28.0), list_top + card_h - s(48.0), st(Face::Heading, 20.0, colour, Align::Left));
            }
        }
        // O rodapé: a nota, as teclas e os créditos.
        canvas.hline(px + s(24.0), footer_top, pw - s(48.0), FAINT);
        let (note, colour) = if !self.note.is_empty() {
            (self.note.clone(), PINK)
        } else if self.needs_restart() {
            ("HÁ MUDANÇAS QUE VALEM AO REINICIAR: AO FECHAR, O MENU PERGUNTA SE REINICIA".to_owned(), ORANGE)
        } else {
            ("AS MUDANÇAS SÃO GRAVADAS NA HORA".to_owned(), DIM)
        };
        canvas.text(&note, left, footer_top + s(16.0), st(Face::Heading, 21.0, colour, Align::Left));
        let keys: &[(&str, &str)] = match crate::settings_pad_mode() {
            crate::SettingsPadMode::Off => &[("↑↓", "ESCOLHER"), ("◄ ►", "MUDAR"), ("TAB", "ABA"), ("ENTER", "CONFIRMAR"), ("ESC", "FECHAR")],
            _ => &[("D-PAD", "ESCOLHER E MUDAR"), ("↑ NO TOPO", "ABAS"), ("A", "CONFIRMAR"), ("B", "FECHAR")],
        };
        let mut kx = left;
        let ky = footer_top + s(56.0);
        for (cap, what) in keys {
            let cap_style = st(Face::Heading, 20.0, INK, Align::Center);
            let kw = Canvas::measure(cap, cap_style).0 + s(22.0);
            canvas.rect(kx, ky, kw, s(34.0), KEYCAP);
            canvas.text(cap, kx + kw / 2, ky + s(6.0), cap_style);
            kx += kw + s(10.0);
            let (tw, _) = canvas.text(what, kx, ky + s(4.0), st(Face::Heading, 22.0, WHITE, Align::Left));
            kx += tw + s(30.0);
        }
        canvas.text(CREDIT, right, py + ph - s(30.0), st(Face::Light, 16.0, DIM, Align::Right));
        // A pergunta aberta, por cima de tudo.
        if let Some(ask) = self.ask {
            let (ask_title, text, yes, no) = match ask {
                Ask::Restart => ASK_RESTART,
                Ask::Preload => ASK_PRELOAD,
            };
            canvas.rect(0, 0, w, h, Rgba(6, 3, 12, 170));
            let box_w = s(1040.0).min(w - s(40.0));
            let body = st(Face::Body, 24.0, DIM, Align::Left);
            let lines = Canvas::wrap(text, box_w - s(80.0), body);
            let box_h = s(110.0) + lines.len() as i32 * s(33.0) + s(120.0);
            let (bx, by) = ((w - box_w) / 2, (h - box_h) / 2);
            canvas.rect(bx, by, box_w, box_h, CARD);
            gradient(canvas, bx, by, box_w, s(6.0), PINK, ORANGE);
            canvas.text(ask_title, bx + s(40.0), by + s(34.0), st(Face::Heading, 34.0, WHITE, Align::Left));
            let mut yy = by + s(96.0);
            for line in &lines {
                canvas.text(line, bx + s(40.0), yy, body);
                yy += s(33.0);
            }
            let mut x = bx + box_w - s(40.0);
            for (text, is_yes) in [(no, false), (yes, true)] {
                let cap = st(Face::Heading, 25.0, WHITE, Align::Center);
                let bw = Canvas::measure(text, cap).0 + s(64.0);
                x -= bw;
                let y = by + box_h - s(92.0);
                if is_yes == self.ask_yes {
                    gradient(canvas, x, y, bw, s(52.0), PINK, ORANGE);
                } else {
                    canvas.rect(x, y, bw, s(52.0), FAINT);
                }
                canvas.text(text, x + bw / 2, y + s(11.0), cap);
                x -= s(18.0);
            }
            canvas.text("◄ ► ESCOLHE · ENTER CONFIRMA · ESC = NÃO", bx + s(40.0), by + box_h - s(78.0), st(Face::Light, 19.0, DIM, Align::Left));
        }
    }

    /// Grava o desenho do menu (ou da linha de fps) sobre `back` (no estado de destino de
    /// cópia, e o deixa assim).
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if self.failed || width == 0 || height == 0 {
            return;
        }
        let open = Self::open();
        let line = if open { None } else { fps_line() };
        if !open && line.is_none() {
            if self.painted.take().is_some() {
                self.changed = true;
            }
            return;
        }
        // Os nossos desenhos não fazem parte de um quadro gravado (o gravador é dos builds de diagnóstico).
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        if self.overlay.as_ref().is_none_or(|o| !o.fits(format, width, height)) {
            std::mem::forget(self.overlay.take());
            match Overlay::new(host, format, width, height) {
                Ok(o) => self.overlay = Some(o),
                Err(e) => {
                    tracing::warn!(error = %e, "the settings menu's overlay could not be made");
                    self.failed = true;
                    return;
                }
            }
            self.canvas = Some(Canvas::new(width, height));
            self.changed = true;
        }
        // A linha de fps é repintada no máximo uma vez por segundo (o canvas inteiro sobe de novo).
        let line = match (&line, self.painted_at) {
            (Some(_), Some(at)) if self.painted.is_some() && !open && at.elapsed() < Duration::from_secs(1) => self.painted.clone(),
            _ => line,
        };
        if self.painted != line {
            self.painted = line.clone();
            self.painted_at = line.as_ref().map(|_| std::time::Instant::now());
            self.changed = true;
        }
        if self.changed {
            self.changed = false;
            let Some(mut canvas) = self.canvas.take() else { return };
            if open {
                self.paint(&mut canvas);
            } else {
                canvas.clear();
                if let Some(l) = &line {
                    let s = |v: f32| (v * height as f32 / 1080.0).round() as i32;
                    let style = Style { face: Face::Heading, size: s(24.0).max(8) as u32, colour: WHITE, align: Align::Left, upper: false };
                    let (tw, _) = Canvas::measure(l, style);
                    canvas.rect(s(10.0), s(10.0), tw + s(24.0), s(38.0), Rgba(20, 11, 30, 180));
                    gradient(&mut canvas, s(10.0), s(10.0), tw + s(24.0), s(3.0), PINK, ORANGE);
                    canvas.text(l, s(22.0), s(16.0), style);
                }
            }
            if let Some(overlay) = &mut self.overlay {
                overlay.upload(list, &canvas);
            }
            self.canvas = Some(canvas);
        }
        if let Some(overlay) = &self.overlay {
            overlay.draw(host, list, back);
        }
    }
}

/// The mouse and keyboard bindings (`bindings.ini`, F1's MOUSE AND KEYBOARD) as KEY BINDINGS
/// edits them: a line's keys replaced by the one pressed, written at once.
mod binds {
    use std::path::PathBuf;
    use std::sync::atomic::Ordering::Relaxed;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

    pub(super) const SENSITIVITY: &str = "Sensitivity";
    /// The name in the file, and on the line.
    pub(super) const ROWS: [(&str, &str); 21] = [
        ("MoveUp", "ANDAR PARA FRENTE"),
        ("MoveDown", "ANDAR PARA TRÁS"),
        ("MoveLeft", "ANDAR PARA A ESQUERDA"),
        ("MoveRight", "ANDAR PARA A DIREITA"),
        ("RT", "RT (ATIRAR, ACELERAR)"),
        ("LT", "LT (MIRAR, FREAR)"),
        ("A", "A (CONFIRMAR)"),
        ("B", "B (VOLTAR)"),
        ("X", "X"),
        ("Y", "Y (ENTRAR OU SAIR DO CARRO)"),
        ("LB", "LB"),
        ("RB", "RB"),
        ("LS", "CLIQUE DO ANALÓGICO ESQUERDO"),
        ("RS", "CLIQUE DO ANALÓGICO DIREITO"),
        ("Menu", "MENU"),
        ("View", "VISÃO"),
        ("DpadUp", "D-PAD CIMA"),
        ("DpadDown", "D-PAD BAIXO"),
        ("DpadLeft", "D-PAD ESQUERDA"),
        ("DpadRight", "D-PAD DIREITA"),
        (SENSITIVITY, "SENSIBILIDADE DO MOUSE"),
    ];

    pub(super) struct Binds {
        file: PathBuf,
        text: String,
        pub(super) at: usize,
        /// Waiting for a key: what was held when the wait began (it must be let go first).
        pub(super) waiting: Option<[bool; 256]>,
    }

    impl Binds {
        /// The file the game was started with (VICTORY_MNK_BINDINGS), if any.
        pub(super) fn open() -> Option<Binds> {
            let file = PathBuf::from(std::env::var_os("VICTORY_MNK_BINDINGS")?);
            let text = std::fs::read_to_string(&file).ok()?;
            Some(Binds { file, text, at: 0, waiting: None })
        }

        #[cfg(test)]
        pub(super) fn of(text: &str) -> Binds {
            Binds { file: PathBuf::new(), text: text.to_owned(), at: 0, waiting: None }
        }

        /// What the file sets `name` to, upper case ("" if nothing).
        pub(super) fn value(&self, name: &str) -> String {
            self.text.lines().find_map(|l| setting(l, name)).map(|v| v.trim().to_ascii_uppercase()).unwrap_or_default()
        }

        /// `name` set to `value` (its first line replaced, others of it dropped), written.
        pub(super) fn set(&mut self, name: &str, value: &str) -> bool {
            self.text = with(&self.text, name, value);
            let written = std::fs::write(&self.file, &self.text).is_ok();
            if written {
                crate::MNK_BINDINGS_CHANGED.fetch_add(1, Relaxed);
            }
            written
        }

        /// The sensitivity a step up or down (0.015 each), written; the new value.
        pub(super) fn sensitivity(&mut self, step: isize) -> Option<String> {
            let now = self.value(SENSITIVITY).parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.135);
            let next = format!("{:.3}", (now + 0.015 * step as f32).clamp(0.015, 1.5));
            self.set(SENSITIVITY, &next).then_some(next)
        }

        pub(super) fn listen(&mut self) {
            self.waiting = Some(held());
        }

        /// While waiting: a key or mouse button pressed since (not Esc, which cancels, nor F1).
        pub(super) fn heard(&mut self) -> Option<u8> {
            let was = self.waiting.as_mut()?;
            let now = held();
            let key = (1..255).find(|&vk| now[vk] && !was[vk] && !matches!(vk, 0x1B | 0x70)).map(|vk| vk as u8);
            *was = now;
            if key.is_some() {
                self.waiting = None;
            }
            key
        }
    }

    fn held() -> [bool; 256] {
        let mut down = [false; 256];
        for (vk, d) in down.iter_mut().enumerate().skip(1).take(254) {
            // SAFETY: a plain query.
            *d = unsafe { GetAsyncKeyState(vk as i32) } < 0;
        }
        down
    }

    /// The value of a `name = value` line (case aside), comments cut.
    fn setting<'a>(line: &'a str, name: &str) -> Option<&'a str> {
        let (k, v) = line.split('#').next()?.split_once('=')?;
        k.trim().eq_ignore_ascii_case(name).then_some(v)
    }

    fn with(text: &str, name: &str, value: &str) -> String {
        let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut out: Vec<String> = Vec::new();
        let mut done = false;
        for line in text.lines() {
            if setting(line, name).is_some() {
                if !done {
                    out.push(format!("{name} = {value}"));
                    done = true;
                }
                continue;
            }
            out.push(line.to_owned());
        }
        if !done {
            out.push(format!("{name} = {value}"));
        }
        out.join(end) + end
    }

    /// A key as the bindings file names it (what the input module reads).
    pub(super) fn name(vk: u8) -> String {
        match vk {
            b'A'..=b'Z' | b'0'..=b'9' => (vk as char).to_string(),
            1 => "Mouse1".into(),
            2 => "Mouse2".into(),
            4 => "Mouse3".into(),
            5 => "Mouse4".into(),
            6 => "Mouse5".into(),
            8 => "Backspace".into(),
            9 => "Tab".into(),
            13 => "Enter".into(),
            16 => "Shift".into(),
            17 => "Ctrl".into(),
            18 => "Alt".into(),
            32 => "Space".into(),
            37 => "Left".into(),
            38 => "Up".into(),
            39 => "Right".into(),
            40 => "Down".into(),
            _ => format!("0x{vk:02X}"),
        }
    }

    #[cfg(test)]
    pub(super) fn edited(text: &str, name: &str, value: &str) -> String {
        with(text, name, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blank() -> Menu {
        Menu::with_values(ITEMS.iter().map(|_| String::new()).collect())
    }

    /// Toda opção diz o que faz e está numa aba que não é a de ações; toda aba tem linhas.
    #[test]
    fn every_item_says_what_it_does_and_every_tab_has_rows() {
        for item in ITEMS {
            assert!(!item.about.trim().is_empty(), "{} ({}) não diz nada", item.label, item.var);
            assert_ne!(item.tab, Tab::Sistema, "{}", item.var);
            assert!(!item.values().is_empty(), "{}", item.var);
        }
        let mut menu = blank();
        for t in 0..TABS.len() {
            menu.tab = t;
            assert!(!menu.rows().is_empty(), "aba {} vazia", TABS[t].1);
        }
        for (label, about) in ACTIONS {
            assert!(!label.is_empty() && !about.is_empty());
        }
        // O MFG Unlocker (um mod de terceiros) está no menu, desligado por padrão.
        for var in ["VICTORY_MFG_UNLOCKER", "VICTORY_FORCE_MFG_RTX40"] {
            let item = ITEMS.iter().find(|i| i.var == var).expect("no menu");
            assert_eq!(item.values[0], ("", "DESLIGADO"), "{var}");
        }
        // Desempenho é o padrão do DLSS e Ultra Desempenho (360p) foi removido por ser instável.
        let dlss = ITEMS.iter().find(|i| i.var == DLSS).expect("no menu");
        assert_eq!(dlss.values[0], ("performance", "DESEMPENHO"));
        assert!(!dlss.values.iter().any(|(v, _)| *v == "ultraperformance"));
    }

    #[test]
    fn gray_shadow_lift_is_live_and_saved_as_a_percentage() {
        struct Restore(Vec<(&'static str, Option<std::ffi::OsString>)>);
        impl Drop for Restore {
            fn drop(&mut self) {
                for (key, value) in &self.0 {
                    // SAFETY: restore the two variables changed by this Windows-only test.
                    unsafe {
                        match value {
                            Some(value) => std::env::set_var(key, value),
                            None => std::env::remove_var(key),
                        }
                    }
                }
            }
        }
        let _restore = Restore(["VICTORY_MENU_FILE", "VICTORY_SHADOW_LIFT"].map(|key| (key, std::env::var_os(key))).into());
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        // SAFETY: the focused test runs serially; Windows serializes environment access.
        unsafe {
            std::env::set_var("VICTORY_MENU_FILE", &file);
            std::env::remove_var("VICTORY_SHADOW_LIFT");
        }
        let row = ITEMS.iter().position(|i| i.var == "VICTORY_SHADOW_LIFT").unwrap();
        let mut menu = Menu::with_values(ITEMS.iter().map(|i| get(i.var)).collect());
        assert_eq!(shown_value(&ITEMS[row], ""), "0% (DESLIGADO)");
        assert!(live(&ITEMS[row]));
        for percent in 1..=10 {
            menu.change_and_save(row, 1);
            // The same value reader feeds every newly recorded composition.
            assert!((crate::compose::shadow_lift() - percent as f32 * 0.03).abs() < 0.000001);
            assert_eq!(menu.note, "SALVO. JÁ ESTÁ VALENDO");
            let saved = std::fs::read_to_string(&file).unwrap();
            assert!(saved.lines().any(|line| line == format!("VICTORY_SHADOW_LIFT={}", menu.values[row])));
        }
        assert_eq!(shown_value(&ITEMS[row], &menu.values[row]), "100% (MÁXIMO)");
        // Mudança na hora: não pede reinício.
        assert!(!menu.needs_restart());
        menu.change_and_save(row, 1);
        assert_eq!(crate::compose::shadow_lift(), 0.0);
        assert!(std::fs::read_to_string(&file).unwrap().contains("VICTORY_SHADOW_LIFT=0\r\n"));
        menu.change_and_save(row, -1);
        assert_eq!(crate::compose::shadow_lift(), 0.3);
    }

    /// A mark that lands ends the warm-up; one that cannot (here, beside a
    /// file of the same name) does not: the launcher arms a new warm-up
    /// whenever no mark exists, and a restart without one would come back
    /// here for ever.
    #[test]
    fn a_mark_that_cannot_be_written_does_not_end_the_warm_up() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("a file");
        std::fs::write(&blocked, b"not a folder").unwrap();
        assert!(mark_written(&dir.path().join("warmed").join("mark")));
        assert!(!mark_written(&blocked.join("mark")));
    }

    #[test]
    fn preload_restart_preserves_paths_and_working_directory() {
        // A successful menu restart exits its process. Only the child takes that path.
        const RESULT: &str = "VICTORY_TEST_PRELOAD_RESTART_RESULT";
        if std::env::var_os(RESULT).is_some() {
            let mut menu = Menu::new();
            menu.restart(Then::Preload);
            panic!("restart returned: {}", menu.note);
        }

        let tmp = tempfile::tempdir().unwrap();
        let original = tmp.path().join("Launcher 雪");
        let game_dir = tmp.path().join("Game directory");
        std::fs::create_dir(&original).unwrap();
        std::fs::create_dir(&game_dir).unwrap();
        let play = original.join("Player’s launcher.ps1");
        let title = game_dir.join("Player’s game.exe");
        let result = tmp.path().join("result.txt");
        std::fs::write(original.join("launcher.txt"), "").unwrap();
        std::fs::write(
            &play,
            r#"param([string]$Exe)
[IO.File]::WriteAllLines($env:VICTORY_TEST_PRELOAD_RESTART_RESULT, [string[]]@(
    $Exe, $env:VICTORY_PRELOAD, (Test-Path -LiteralPath '.\launcher.txt')
))
"#,
        )
        .unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(std::thread::current().name().unwrap())
            .current_dir(game_dir)
            .env(RESULT, &result)
            .env("VICTORY_MENU_PLAY", play)
            .env("VICTORY_MENU_EXE", &title)
            .env("VICTORY_MENU_ARGS", "-Exe $env:VICTORY_MENU_EXE")
            .env("VICTORY_MENU_CWD", original)
            .env_remove("VICTORY_PRELOAD")
            .status()
            .unwrap();
        assert!(status.success(), "menu process exited with {status}");
        let began = std::time::Instant::now();
        loop {
            if let Ok(text) = std::fs::read_to_string(&result)
                && text.ends_with('\n')
            {
                assert_eq!(
                    text.lines().collect::<Vec<_>>(),
                    [title.to_str().unwrap(), "1", "True"]
                );
                break;
            }
            assert!(
                began.elapsed() < std::time::Duration::from_secs(30),
                "the restarted launcher did not report"
            );
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
    }

    #[test]
    fn a_change_is_saved_at_once_however_the_game_was_started() {
        let home = std::env::temp_dir().join(format!("victory-menu-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // SAFETY: no other test in this crate reads these two.
        unsafe {
            std::env::remove_var("VICTORY_MENU_FILE");
            std::env::set_var("VICTORY_HOME", &home);
        }
        let mut menu = blank();
        let dlss = ITEMS.iter().position(|i| i.var == DLSS).expect("no menu");
        menu.change_and_save(dlss, 1);
        let text = std::fs::read_to_string(home.join("victory-settings.txt")).expect("gravado sem a linha de salvar");
        assert!(text.contains("VICTORY_MENU_DLSS=performance"), "{text}");
        assert_eq!(menu.note, "SALVO. VALE AO REINICIAR: AO FECHAR, O MENU PERGUNTA");
        // Uma partida depois pode não ter os arquivos da NVIDIA. Uma mudança sem relação no F1
        // precisa se juntar às configurações do disco, mesmo com o DLSS mostrado desligado.
        menu.values[dlss] = "off".to_owned();
        let fps = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_FPS").expect("no menu");
        menu.values[fps] = "120".to_owned();
        menu.started = menu.values.clone();
        menu.change_and_save(fps, 1);
        let text = std::fs::read_to_string(home.join("victory-settings.txt")).unwrap();
        assert!(text.lines().any(|line| line == "VICTORY_MENU_DLSS=performance"));
        assert!(text.lines().any(|line| line == "VICTORY_MENU_FPS=60"));
        let _ = std::fs::remove_dir_all(&home);
    }

    /// Uma mudança que só vale ao reiniciar faz o menu perguntar ao fechar; DEPOIS fecha e não
    /// pergunta de novo pelos mesmos valores; uma mudança na hora não pergunta.
    #[test]
    fn closing_after_a_restart_change_asks_once() {
        let mut menu = blank();
        let fps = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_FPS").expect("no menu");
        menu.change(fps, 1);
        assert!(menu.needs_restart());
        menu.key(VK_ESCAPE);
        assert_eq!(menu.ask, Some(Ask::Restart));
        // Esquerda/Direita trocam a resposta marcada; Esc é "não".
        menu.key(VK_RIGHT);
        assert!(!menu.ask_yes);
        menu.key(VK_ESCAPE);
        assert_eq!(menu.ask, None);
        assert_eq!(menu.note, "AS MUDANÇAS VALEM NA PRÓXIMA PARTIDA");
        menu.key(VK_F1);
        assert_eq!(menu.ask, None, "os mesmos valores não perguntam de novo");
        // Voltar ao valor do início: nada a reiniciar.
        menu.values[fps] = menu.at_start[fps].clone();
        assert!(!menu.needs_restart());
    }

    #[test]
    fn tabs_change_with_tab_keys_and_from_the_tab_bar() {
        let mut menu = blank();
        menu.key(VK_TAB);
        assert_eq!(menu.tab, 1);
        menu.key(VK_PRIOR);
        assert_eq!(menu.tab, 0);
        menu.key(VK_PRIOR);
        assert_eq!(menu.tab, TABS.len() - 1);
        // Cima na primeira linha leva à barra de abas; lá, Direita troca e Baixo volta à lista.
        menu.tab = 0;
        menu.at = 0;
        menu.key(VK_UP);
        assert!(menu.on_tabs);
        menu.key(VK_RIGHT);
        assert_eq!((menu.tab, menu.on_tabs), (1, true));
        menu.key(VK_DOWN);
        assert_eq!((menu.at, menu.on_tabs), (0, false));
        menu.key(VK_DOWN);
        assert_eq!(menu.at, 1);
    }

    #[test]
    fn the_picture_line_is_the_consoles() {
        let mut menu = blank();
        let at = |var: &str| ITEMS.iter().position(|i| i.var == var).expect("no menu");
        let (console, x, s, dlss) = (at(CONSOLE), at(X_RES), at(S_RES), at(DLSS));
        menu.tab = TABS.iter().position(|(t, _)| *t == Tab::Tela).unwrap();
        "series-x".clone_into(&mut menu.values[console]);
        assert!(menu.rows().contains(&Row::Item(x)) && !menu.rows().contains(&Row::Item(s)));
        "series-s".clone_into(&mut menu.values[console]);
        assert!(menu.rows().contains(&Row::Item(s)) && !menu.rows().contains(&Row::Item(x)));
        // O tamanho e o modo do DLSS se acompanham no Series S (ordem: 540/performance, 626/balanced, 720/quality).
        "performance".clone_into(&mut menu.values[dlss]);
        "540".clone_into(&mut menu.values[s]);
        menu.change(s, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("626", "balanced"));
        menu.change(s, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "quality"));
        menu.change(dlss, -2);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("540", "performance"));
        // DLSS desligado é 720, e 720 o deixa desligado; outro tamanho liga o DLSS no modo dele.
        menu.change(dlss, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "off"));
        menu.change(s, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("626", "balanced"));
        // Sem DLAA e sem 360p no Series S: a linha do DLSS passa por cima de DLAA nos dois sentidos.
        assert!(ITEMS[s].values.iter().all(|(v, _)| *v != "1080" && *v != "360"));
        "quality".clone_into(&mut menu.values[dlss]);
        "720".clone_into(&mut menu.values[s]);
        menu.change(dlss, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "off"));
        menu.change(dlss, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "quality"));
        // O Series X mantém o DLAA; escolhido lá, vira 720 em qualidade no Series S.
        "series-x".clone_into(&mut menu.values[console]);
        menu.change(dlss, 1);
        assert_eq!(menu.values[dlss], "dlaa");
        menu.change(console, 1);
        assert_eq!(menu.values[console], "series-s");
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "quality"));
    }

    #[test]
    fn key_bindings_are_shown_and_written() {
        let text = "# keys\r\nSensitivity = 0.135\r\nRT = Mouse1\r\nY = F # car\r\nY = G\r\n";
        let edited = binds::edited(text, "Y", "E");
        assert_eq!(edited, "# keys\r\nSensitivity = 0.135\r\nRT = Mouse1\r\nY = E\r\n");
        assert!(binds::edited("A = Shift\n", "LB", "Tab").ends_with("LB = Tab\n"));
        let b = binds::Binds::of(&edited);
        assert_eq!((b.value("rt").as_str(), b.value("Y").as_str(), b.value("LB").as_str()), ("MOUSE1", "E", ""));
        assert_eq!((binds::name(b'W'), binds::name(1), binds::name(0xA2)), ("W".to_owned(), "Mouse1".to_owned(), "0xA2".to_owned()));
        let mut menu = blank();
        menu.binds = Some(b);
        let (entries, picked, title, _, _) = menu.listing(true);
        assert_eq!(entries.len(), binds::ROWS.len() + 1);
        assert_eq!((picked, title.as_str()), (Some(0), "TECLAS"));
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = Menu::with_values(ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect());
        let n = ITEMS[0].values.len();
        for _ in 0..n {
            menu.change(0, 1);
        }
        assert_eq!(menu.values[0], ITEMS[0].values[0].0);
        menu.change(0, -1);
        assert_eq!(menu.values[0], ITEMS[0].values[n - 1].0);
    }

    #[test]
    fn vehicle_auto_center_zero_is_normalized_to_off() {
        let item = ITEMS.iter().find(|i| i.var == "VICTORY_VEHICLE_AUTO_CENTER").expect("no menu");
        assert_eq!(shown_value(item, ""), "DESLIGADO");
        assert_eq!(shown_value(item, "1"), "LIGADO");
        // SAFETY: isolated env var check inside menu unit tests.
        let prev = std::env::var_os("VICTORY_VEHICLE_AUTO_CENTER");
        unsafe { std::env::set_var("VICTORY_VEHICLE_AUTO_CENTER", "0") };
        let menu = Menu::new();
        let idx = ITEMS.iter().position(|i| i.var == "VICTORY_VEHICLE_AUTO_CENTER").unwrap();
        assert_eq!(menu.values[idx], "");
        assert_eq!(menu.started[idx], "");
        unsafe {
            match prev {
                Some(v) => std::env::set_var("VICTORY_VEHICLE_AUTO_CENTER", v),
                None => std::env::remove_var("VICTORY_VEHICLE_AUTO_CENTER"),
            }
        }
    }

    #[test]
    fn the_import_list_ends_with_the_way_back() {
        let mut menu = blank();
        menu.imports = vec!["save 2026-11-27 23-45-10.zip".to_owned(), "Jason's boat ~ 100% [\u{e9}].zip".to_owned()];
        menu.picking = true;
        let (entries, picked, title, _, _) = menu.listing(true);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].label, "save 2026-11-27 23-45-10");
        assert_eq!(entries[2].label, BACK);
        assert_eq!((picked, title.as_str()), (Some(0), "IMPORTAR SAVE"));
        menu.imports.clear();
        let (entries, _, _, about, _) = menu.listing(true);
        assert_eq!(entries.len(), 1);
        assert!(about.starts_with(PICK_NONE));
    }

    /// O menu pinta em todas as abas, nas listas e com as perguntas, em tamanhos diferentes.
    #[test]
    fn the_menu_paints_everywhere() {
        let mut menu = blank();
        for (w, h) in [(1280, 720), (1920, 1080)] {
            let mut canvas = Canvas::new(w, h);
            for t in 0..TABS.len() {
                menu.tab = t;
                menu.at = 0;
                menu.paint_with(&mut canvas, false);
            }
            menu.ask = Some(Ask::Restart);
            menu.paint_with(&mut canvas, true);
            menu.ask = Some(Ask::Preload);
            menu.paint_with(&mut canvas, true);
            menu.ask = None;
            menu.picking = true;
            menu.paint_with(&mut canvas, true);
            menu.picking = false;
        }
    }

    /// `VICTORY_MENU_SNAPSHOT=<pasta>`: grava o menu pintado (cada aba, as perguntas) em BMPs,
    /// sobre um fundo de céu, para ver o visual sem abrir o jogo.
    #[test]
    fn snapshot_when_asked() {
        let Some(dir) = std::env::var_os("VICTORY_MENU_SNAPSHOT").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&dir).unwrap();
        let (w, h) = (1920u32, 1080u32);
        let write = |name: &str, canvas: &Canvas| {
            let px = canvas.pixels();
            let mut out = Vec::with_capacity(54 + (w * h * 4) as usize);
            let size = 54 + w * h * 4;
            out.extend_from_slice(b"BM");
            out.extend_from_slice(&size.to_le_bytes());
            out.extend_from_slice(&0u32.to_le_bytes());
            out.extend_from_slice(&54u32.to_le_bytes());
            out.extend_from_slice(&40u32.to_le_bytes());
            out.extend_from_slice(&(w as i32).to_le_bytes());
            out.extend_from_slice(&(-(h as i32)).to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&32u16.to_le_bytes());
            out.extend_from_slice(&[0u8; 24]);
            for y in 0..h {
                for x in 0..w {
                    let i = ((y * w + x) * 4) as usize;
                    // Um "jogo" atrás: céu de fim de tarde.
                    let t = y as f32 / h as f32;
                    let bg = [(90.0 + 120.0 * t) as u32, (120.0 + 40.0 * t) as u32, (170.0 - 60.0 * t) as u32];
                    let a = u32::from(px[i + 3]);
                    let c = |k: usize| (u32::from(px[i + k]) + bg[k] * (255 - a) / 255).min(255) as u8;
                    out.extend_from_slice(&[c(2), c(1), c(0), 255]);
                }
            }
            std::fs::write(dir.join(format!("{name}.bmp")), out).unwrap();
        };
        let mut menu = blank();
        let mut canvas = Canvas::new(w, h);
        let fps = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_FPS").unwrap();
        menu.values[fps] = "60".to_owned();
        for (t, (_, name)) in TABS.iter().enumerate() {
            menu.tab = t;
            menu.at = 1;
            menu.paint_with(&mut canvas, true);
            write(&format!("aba-{t}-{}", name.to_lowercase()), &canvas);
        }
        menu.tab = 0;
        menu.at = 0;
        menu.ask = Some(Ask::Restart);
        menu.paint_with(&mut canvas, true);
        write("pergunta-reinicio", &canvas);
        menu.ask = Some(Ask::Preload);
        menu.paint_with(&mut canvas, true);
        write("pergunta-preparo", &canvas);
    }

    #[test]
    fn a_restart_asks_its_start_for_what_it_was_picked_for() {
        assert_eq!(Then::Play.switch(), "");
        assert_eq!(Then::Preload.switch(), "$env:VICTORY_PRELOAD='1'; ");
        assert_eq!(Then::ClearShaders.switch(), "$env:VICTORY_CLEAR_SHADERS='1'; ");
    }
}
