//! Abrir o jogo: as variáveis que o `victory play` do fork põe (play.rs SETTINGS), o nosso pacote da thread de envio,
//! o que o usuário escolheu (o mesmo arquivo do menu F1), DLSS e geração de quadros oficiais da NVIDIA quando os 8
//! arquivos estão lá e assinados pela NVIDIA, e `victory.exe run <jogo> --execute`. Porte do `jogar_trustno1.ps1`.

use std::collections::BTreeMap;
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};

use crate::config::Launcher;
use crate::settings;

/// Sem janela de console para os processos que o launcher abre.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MNK_BINDINGS: &str = include_str!("../../../bindings.ini");

/// Os SETTINGS do `victory play` do motor (`apps/victory/src/play.rs`, v2026.11.29.05), o `UPLOAD_LOW=0`
/// (KNOWN_ISSUES Y), log só de avisos e o nosso pacote da thread de envio. Desde a v0.3.5:
/// - sem `VICTORY_CARD_AWAKE` (mais lento na placa e no fps, como o `play.rs` diz e medimos);
/// - `BVH_MISS`, `NAN_SCRUB` e `SAMPLED_MARKS` como no `play.rs` (sem plantas roxas nem manchas pretas). As três entram na
///   chave do cache de shaders (`crates/victory-gpu/src/shader_cache.rs`): quem atualiza prepara de novo uma vez;
/// - o pacote de memória medido aqui (A2): janelas de cópia num só lado pelo BAR (`WINDOWS_BAR_MB=2048`,
///   `CARD_WINDOWS_MB=512`), texturas a 70% do orçamento e as frias soltas (`SAMPLED_EVICT=1`, que pede o
///   `SAMPLED_MARKS`); a biblioteca de pipelines não encolhe ao fechar (`LIBRARY_KEEP_MB=0`, o preparo completo fica).
///
/// Tudo isso pode ser trocado no arquivo de configurações (`VICTORY_X=valor`; vazio tira a chave).
#[rustfmt::skip]
const DEFAULTS: &[(&str, &str)] = &[
    ("VICTORY_THIN", "1"), ("VICTORY_JOIN_PARTS", "8"), ("VICTORY_RELAY", "2"), ("VICTORY_RELAY_COPY", "1"),
    ("VICTORY_WIDE_BACK", "1"), ("VICTORY_CARD_REHASH_RUNS", "1"), ("VICTORY_JOIN_COPIES", "1"), ("VICTORY_CARD_STEPS", "2"),
    ("VICTORY_CARD_BUFFERS_MIN_KB", "64"), ("VICTORY_INDIRECT_WINDOW", "1"),
    ("VICTORY_INDIRECT_BATCH", "2"), ("VICTORY_UPLOAD_AHEAD", "0"), ("VICTORY_SHOW_AFTER", "1"), ("VICTORY_MAP_THREADS", "1"),
    ("VICTORY_TEXSPK_PASS_MS", "8"), ("VICTORY_PASSES_HOT", "1"), ("VICTORY_HELPER_PRIORITY", "1"),
    ("VICTORY_WC_NO_BACK", "1"), ("VICTORY_WC_NO_BACK_MIN_KB", "1024"), ("VICTORY_SOFT_VIEWS", "copies"),
    ("VICTORY_TEXTURE_POOL", "1"), ("VICTORY_RIPE_BLOCKS", "0"), ("VICTORY_TEXTURE_NO_WAIT", "1"), ("VICTORY_TEXTURE_CATCHUP", "1"),
    ("VICTORY_TEXTURE_STAGE_MS", "24"), ("VICTORY_LEVELS_ON_DEMAND", "0"), ("VICTORY_PRELUDE_UPLOADS", "1"),
    ("VICTORY_SHOW_NEW_LATER", "1"), ("VICTORY_POOL_SMALL", "1"), ("VICTORY_TABLED_REREAD", "1"), ("VICTORY_QUEUE_HOST_TEXTURES", "0"),
    ("VICTORY_HEAP_SYNC_FIRST", "1"), ("VICTORY_SYNC_IN_PLACE", "1"), ("VICTORY_SPANS_QUICK", "1"), ("VICTORY_SYNC_FINE", "1"),
    ("VICTORY_HEAP_SYNC_AT_SUBMIT", "1"), ("VICTORY_AMBIENT", "0.8"), ("VICTORY_AMBIENT_AIR", "1"),
    ("VICTORY_BVH_MISS", "1"), ("VICTORY_NAN_SCRUB", "1"),
    ("VICTORY_EARLY_DEPTH", "1"), ("VICTORY_LEAVE_OUT", "02384a60fda6f2d0,731a39171b568298"), ("VICTORY_PIPELINE_BOOK", "1"),
    ("VICTORY_SLOT_EVICT", "1"), ("VICTORY_SAMPLED_MARKS", "1"), ("VICTORY_SAMPLED_EVICT", "1"),
    ("VICTORY_ALLOCATOR_TRIM", "1"), ("VICTORY_BUDGET_PACK", "1"),
    ("VICTORY_WINDOWS_BAR_MB", "4096"), ("VICTORY_CARD_WINDOWS_MB", "0"), ("VICTORY_TEXTURE_ROOM_PERCENT", "70"),
    ("VICTORY_LIBRARY_KEEP_MB", "0"),
    ("VICTORY_UPLOAD_LOW", "0"), ("VICTORY_LOG", "warn"),
    ("VICTORY_LAND_ASIDE", "1"), ("VICTORY_PRELUDE_AHEAD", "1"), ("VICTORY_LIST_CLOSED_POOL", "1"),
    ("VICTORY_PORT_CONSTANTS", "0"), ("VICTORY_SWEEP_CURSOR", "1"), ("VICTORY_REFRESH_FAST", "1"),
    ("VICTORY_TEX_HASH_EVERY", "64"), ("VICTORY_TEX_ONCE_FRAME", "1"), ("VICTORY_TEXTURE_TURN_SPREAD", "1"),
    ("VICTORY_TEXTURE_SOFT_MB", "5120"), ("VICTORY_WC_BAR", "1"), ("VICTORY_WAIT_RESIDENT", "textures"),
    ("VICTORY_LATE_WAIT_LISTS", "512"), ("VICTORY_CARD_STEPS_JOIN", "4096"), ("VICTORY_HEAP_HOOKS", "1"),
    ("VICTORY_WAIT_SPIN", "500"), ("VICTORY_WIDE_SPIN", "150"), ("VICTORY_WIDE_CHUNK", "4"),
    ("VICTORY_SUBMIT_PRIORITY", "2"), ("VICTORY_SEND_BESIDE", "1"), ("VICTORY_SETTLE_UNLOCKED", "1"),
    ("VICTORY_COPY_BESIDE", "1"), ("VICTORY_STORE_BESIDE", "1"),
    ("VICTORY_SUBMIT_SPLIT", "1"), ("VICTORY_ASK_FIRST", "1"),
    ("VICTORY_OFF_LINE", "1"), ("VICTORY_SNAP_BESIDE", "1"), ("VICTORY_DUE_INDEX", "1"),
    ("VICTORY_PLACED_FILLS", "1"), ("VICTORY_RYZEN_PREP", "1"),
    ("VICTORY_WRITES_FAST", "1"), ("VICTORY_TEXBACK_SAME", "1"),
    ("VICTORY_MNK", "1"), ("VICTORY_MOUSE_CAPTURE", "1"), ("VICTORY_CONTROLS", "keyboard"),
];

/// Threads de trabalho escaladas pelos núcleos lógicos do PC (`24` -> `12/8/8/8`; `12` -> `6/4/4/4`; `<=8` -> `4/2/2/2`).
fn default_threads(logical: usize) -> [(&'static str, usize); 4] {
    if logical <= 8 {
        return [
            ("VICTORY_THIN_THREADS", (logical / 2).clamp(2, 4)),
            ("VICTORY_VIEW_THREADS", 2),
            ("VICTORY_UNDER_THREADS", 2),
            ("VICTORY_LAND_THREADS", 2),
        ];
    }
    let view = (logical / 3).clamp(4, 8);
    [
        ("VICTORY_THIN_THREADS", (logical / 2).clamp(6, 12)),
        ("VICTORY_VIEW_THREADS", view),
        ("VICTORY_UNDER_THREADS", view),
        ("VICTORY_LAND_THREADS", view),
    ]
}

#[derive(Clone, Copy, Debug)]
struct HostSpecs {
    ram_mb: u64,
    vram_mb: u64,
    logical_cores: usize,
}

impl HostSpecs {
    fn detect() -> Self {
        Self {
            ram_mb: detect_ram_mb(),
            vram_mb: detect_vram_mb(),
            logical_cores: std::thread::available_parallelism().map_or(12, usize::from),
        }
    }
}

fn detect_ram_mb() -> u64 {
    #[repr(C)]
    struct MemoryStatusEx {
        dw_length: u32,
        dw_memory_load: u32,
        ull_total_phys: u64,
        ull_avail_phys: u64,
        ull_total_page_file: u64,
        ull_avail_page_file: u64,
        ull_total_virtual: u64,
        ull_avail_virtual: u64,
        ull_avail_extended_virtual: u64,
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(lp_buffer: *mut MemoryStatusEx) -> i32;
    }
    let mut m = MemoryStatusEx {
        dw_length: std::mem::size_of::<MemoryStatusEx>() as u32,
        dw_memory_load: 0,
        ull_total_phys: 0,
        ull_avail_phys: 0,
        ull_total_page_file: 0,
        ull_avail_page_file: 0,
        ull_total_virtual: 0,
        ull_avail_virtual: 0,
        ull_avail_extended_virtual: 0,
    };
    // SAFETY: `m` has `dw_length` set to its exact byte size.
    if unsafe { GlobalMemoryStatusEx(&raw mut m) } != 0 {
        m.ull_total_phys >> 20
    } else {
        0
    }
}

fn detect_vram_mb() -> u64 {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    // SAFETY: apenas consulta a VRAM dedicada das GPUs via DXGI.
    unsafe {
        let Ok(fabrica) = CreateDXGIFactory1::<IDXGIFactory1>() else {
            return 0;
        };
        let mut best = 0usize;
        let mut i = 0;
        while let Ok(placa) = fabrica.EnumAdapters1(i) {
            i += 1;
            let Ok(d) = placa.GetDesc1() else { continue };
            if d.Flags & 2 != 0 {
                continue;
            }
            best = best.max(d.DedicatedVideoMemory);
        }
        (best as u64) >> 20
    }
}

fn apply_hardware_profile(v: &mut BTreeMap<String, String>, specs: HostSpecs) {
    let set = |v: &mut BTreeMap<String, String>, k: &str, x: &str| drop(v.insert(k.to_owned(), x.to_owned()));
    for (k, n) in default_threads(specs.logical_cores) {
        set(v, k, &n.to_string());
    }
    let small_ram = specs.ram_mb > 0 && specs.ram_mb <= 20 * 1024;
    let small_vram = specs.vram_mb > 0 && specs.vram_mb <= 6656;
    if small_ram {
        set(v, "VICTORY_LOWSPEC_ADAPTIVE", "1");
        set(v, "VICTORY_SPARE_SCALE", "1");
        set(v, "VICTORY_SPARE_BLOCKS", "8");
        set(v, "VICTORY_BUFFERS_AHEAD", "512");
        set(v, "VICTORY_TEXTURE_SOFT_MB", "2048");
        set(v, "VICTORY_PIPELINE_WORKERS", "2");
        set(v, "VICTORY_COMMIT_FLOOR_MB", "1024");
        set(v, "VICTORY_LIBRARY_KEEP_MB", "1024");
    }
    if small_vram {
        set(v, "VICTORY_WINDOWS_BAR_MB", "1024");
        set(v, "VICTORY_SPARE_SCALE", "1");
        set(v, "VICTORY_SPARE_BLOCKS", "8");
        set(v, "VICTORY_TEXTURE_SOFT_MB", "1536");
    } else if specs.vram_mb > 0 && specs.vram_mb <= 9 * 1024 {
        set(v, "VICTORY_WINDOWS_BAR_MB", "2048");
    }
}

/// As alturas de cena do Series S que o F1 oferece e o modo do DLSS de cada uma (a imagem é 1920x1080), como o
/// `play.rs` do motor (`S_SIZES`): no Series S a altura escolhida manda no modo. Sem DLAA e sem 360p.
const S_SIZES: [(&str, &str); 3] = [("540", "performance"), ("626", "balanced"), ("720", "quality")];

/// Do arquivo de configurações nunca valem: o que baixa ou carrega coisa de terceiros (FSR da AMD, SDKs, o caminho
/// de uma DLL do MFG Unlocker), o que só o launcher decide (DLSS, geração de quadros, pastas) e as escolhas do menu
/// (`MENU_*`), tratadas à parte. O MFG Unlocker em si (`VICTORY_MFG_UNLOCKER=1`) vale desde a v0.3.0 (decisão do
/// usuário, 30/11/2026): o motor baixa a v1.7.2 do autor e confere o SHA-256 do zip e da DLL
/// (`scripts/get-mfg-unlocker.ps1`) antes de carregar.
fn forbidden(var: &str) -> bool {
    let rest = var.trim_start_matches("VICTORY_");
    ["DLSS", "FRAMEGEN", "FSR_", "MFG_UNLOCKER_DLL", "WARMUP_", "MENU_"].iter().any(|p| rest.starts_with(p))
        || [
            "STREAMLINE_DIR", "FIDELITYFX_DIR", "PC_DXC", "LIGHT_PROBE", "TEXTURE_STORE", "RECORD", "PRELOAD", "GAME_DIR", "CACHE_DIR",
            "DATA_DIR", "KEYS",
        ]
        .contains(&rest)
}

pub struct Plan {
    pub vars: BTreeMap<String, String>,
    pub console: String,
    pub summary: String,
    pub notes: Vec<String>,
    /// DLSS e geração de quadros: `Ok` com os arquivos da NVIDIA conferidos, ou o motivo de estarem desligados.
    pub nvidia: Result<(), String>,
}

/// As variáveis e o console desta partida.
pub fn plan(cfg: &Launcher) -> Plan {
    let lines = settings::read(Path::new(&cfg.menu_file));
    let nvidia = crate::nvidia::check(Path::new(&cfg.nvidia_dir));
    plan_de_specs(cfg, &lines, nvidia, HostSpecs::detect())
}

/// [`plan`] com as linhas do arquivo de configurações já lidas e a conferência dos arquivos da NVIDIA já feita
/// (os testes passam as duas).
#[cfg(test)]
fn plan_de(cfg: &Launcher, lines: &[(String, String)], nvidia: Result<(), String>) -> Plan {
    plan_de_specs(
        cfg,
        lines,
        nvidia,
        HostSpecs { ram_mb: 32 * 1024, vram_mb: 12 * 1024, logical_cores: std::thread::available_parallelism().map_or(12, usize::from) },
    )
}

fn plan_de_specs(cfg: &Launcher, lines: &[(String, String)], nvidia: Result<(), String>, specs: HostSpecs) -> Plan {
    fn migrate_dlss(d: &str) -> &str { if d == "ultraperformance" { "performance" } else { d } }
    fn migrate_s_res(r: &str) -> &str { if r == "360" { "540" } else { r } }
    let get = |k: &str| settings::saved(lines, k);
    let pos = |k: &str| lines.iter().rposition(|(n, _)| n == k);
    let mut v: BTreeMap<String, String> = DEFAULTS.iter().map(|(k, x)| ((*k).to_owned(), (*x).to_owned())).collect();
    let set = |v: &mut BTreeMap<String, String>, k: &str, x: &str| drop(v.insert(k.to_owned(), x.to_owned()));
    apply_hardware_profile(&mut v, specs);
    let mut notes = Vec::new();
    let console = if get("VICTORY_MENU_CONSOLE") == Some("series-x") { "series-x" } else { "series-s" };
    let fps = get("VICTORY_MENU_FPS").and_then(|f| f.parse::<u32>().ok()).filter(|f| (1..=1000).contains(f)).unwrap_or(1000);
    set(&mut v, "VICTORY_FRAME_INTERVAL_US", &((1_000_000.0 / f64::from(fps)).round() as u64).to_string());
    let res = get("VICTORY_MENU_RES").filter(|r| ["1440", "1080to1440", "4k"].contains(r)).unwrap_or("1440");
    if console == "series-x" {
        match res {
            "1440" => set(&mut v, "VICTORY_NATIVE_1440P", "1"),
            "1080to1440" => set(&mut v, "VICTORY_RENDER_1080P", "1"),
            _ => {}
        }
    }
    // DLSS e geração de quadros oficiais (como o `settings` do play.rs do motor).
    let (mut dlss, mut fg, mut fg_type) = ("off", 0u32, "auto");
    let mut s_res = "720";
    if nvidia.is_ok() {
        dlss = get("VICTORY_MENU_DLSS")
            .map(migrate_dlss)
            .filter(|d| ["quality", "balanced", "performance", "dlaa", "off"].contains(d))
            .unwrap_or("performance");
        if console == "series-s" && dlss != "off" {
            s_res = S_SIZES
                .iter()
                .find(|(_, m)| *m == dlss)
                .map_or("720", |(h, _)| *h);
            let sres_wins = match (pos("VICTORY_MENU_DLSS"), pos("VICTORY_MENU_S_RES")) {
                (Some(d), Some(r)) => r > d,
                (None, Some(_)) => true,
                _ => false,
            };
            if sres_wins
                && let Some(r) = get("VICTORY_MENU_S_RES")
                    .map(migrate_s_res)
                    .and_then(|r| S_SIZES.iter().find(|(h, _)| *h == r))
                    .map(|(h, _)| *h)
            {
                s_res = r;
            }
            if let Some((_, mode)) = S_SIZES.iter().find(|(h, _)| *h == s_res) {
                dlss = *mode;
            }
        }
        // 0 desligada (padrão), ou 2x a 6x.
        fg = get("VICTORY_MENU_FRAMEGEN").and_then(|f| f.parse::<u32>().ok()).unwrap_or(0).min(6);
        if fg == 1 {
            fg = 2;
        }
        match get("VICTORY_MENU_FG_TYPE") {
            Some("fsr") => notes.push("FSR 3 pede arquivos da AMD, que não estão instalados: usando o da NVIDIA".to_owned()),
            Some("dlss") => fg_type = "dlss",
            _ => {}
        }
        if dlss == "off" {
            fg = 0;
        } else {
            set(&mut v, "VICTORY_DLSS", "1");
            set(&mut v, "VICTORY_DLSS_MODE", dlss);
            set(&mut v, "VICTORY_STREAMLINE_DIR", &cfg.nvidia_dir);
            // Só com a geração ligada: "pronta e desligada" (`FRAMEGEN_X=0`) põe os quadros na swap chain do
            // Streamline, que segurou uma RTX 5070 Ti em 14 fps contra 20 sem ela (play.rs, `--framegen-ready`).
            // Ligar no F1 uma partida que começou sem ela pede reinício (o F1 pergunta).
            if fg >= 2 {
                set(&mut v, "VICTORY_FRAMEGEN", "1");
                set(&mut v, "VICTORY_FRAMEGEN_X", &fg.to_string());
            }
            // As texturas ficam nos 70% do pacote de memória também com o frame gen (medido assim aqui: A2 com 2x).
        }
    }
    // As chaves da camada que o arquivo tem, por cima dos padrões.
    for (k, x) in lines {
        if k.starts_with("VICTORY_MENU_") {
            continue;
        }
        if k == "VICTORY_DLSS_PRESET" {
            if dlss != "off" && ["", "auto", "j", "k", "l", "m"].contains(&x.as_str()) {
                if x.is_empty() { v.remove(k) } else { v.insert(k.clone(), x.clone()) };
            }
            continue;
        }
        if k == "VICTORY_TEXTURE_ROOM_PERCENT" {
            if x.parse::<u32>().is_ok_and(|p| (50..=97).contains(&p)) {
                v.insert(k.clone(), x.clone());
            }
            continue;
        }
        if forbidden(k) {
            notes.push(format!("{k} gravada no arquivo, mas bloqueada"));
            continue;
        }
        if x.is_empty() { v.remove(k) } else { v.insert(k.clone(), x.clone()) };
    }
    // FORÇAR 3X NA RTX 40 (F1; mod MFG Unlocker): liga o mod e passa a geração de 2x para 3x, como o `victory play`
    // faz (`apps/victory/src/play.rs`, `force_mfg`). Desligada continua desligada; 4x a 6x ficam.
    if dlss != "off" && get("VICTORY_FORCE_MFG_RTX40") == Some("1") {
        set(&mut v, "VICTORY_MFG_UNLOCKER", "1");
        if fg == 2 {
            fg = 3;
            set(&mut v, "VICTORY_FRAMEGEN_X", "3");
        }
    }
    // Para o menu F1: onde gravar, como reiniciar (este launcher, `--play`) e o que mostrar como escolha atual.
    let me = std::env::current_exe().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let (fg_text, fps_text) = (fg.to_string(), fps.to_string());
    for (k, x) in [
        ("VICTORY_MENU_FILE", cfg.menu_file.as_str()),
        ("VICTORY_MENU_PLAY", me.as_str()),
        ("VICTORY_MENU_ARGS", "--play"),
        ("VICTORY_MENU_CONSOLE", console),
        ("VICTORY_MENU_RES", res),
        ("VICTORY_MENU_S_RES", s_res),
        ("VICTORY_MENU_DLSS", dlss),
        ("VICTORY_MENU_FRAMEGEN", fg_text.as_str()),
        ("VICTORY_MENU_FG_TYPE", fg_type),
        ("VICTORY_MENU_FPS", fps_text.as_str()),
        ("VICTORY_GAME_DIR", cfg.game_dir.as_str()),
        ("VICTORY_CACHE_DIR", cfg.cache_dir.as_str()),
        ("VICTORY_DATA_DIR", cfg.data_dir.as_str()),
    ] {
        set(&mut v, k, x);
    }
    // Quem disse "agora não" ao convite do preparo no launcher não é perguntado de novo pelo F1 do jogo
    // (o motor guarda a marca dele à parte: `crates/victory-gpu/src/preload_mark.rs`).
    if crate::install::preparo_recusado(Path::new(&cfg.cache_dir), Path::new(&cfg.engine)) {
        set(&mut v, "VICTORY_PRELOAD_ASK", "0");
    }
    if v.get("VICTORY_MNK").is_some_and(|x| x == "1") && !v.contains_key("VICTORY_MNK_BINDINGS") {
        let bindings = Path::new(&cfg.menu_file)
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
            .join("bindings.ini");
        set(&mut v, "VICTORY_MNK_BINDINGS", &bindings.to_string_lossy());
    }
    let console_name = if console == "series-x" { "Series X" } else { "Series S" };
    let summary = match (&nvidia, dlss) {
        (Ok(()), "off") => format!("{console_name} · DLSS desligado"),
        (Ok(()), mode) => format!(
            "{console_name} · DLSS {} · {}",
            mode.to_uppercase(),
            match fg {
                0 => "geração de quadros desligada (o F1 liga; pede reinício)".to_owned(),
                2 => "geração de quadros 2x".to_owned(),
                n => format!("geração de quadros até {n}x (acima de 2x só na RTX 50)"),
            }
        ),
        (Err(_), _) => format!("{console_name} · sem DLSS (arquivos da NVIDIA ausentes)"),
    };
    Plan { vars: v, console: console.to_owned(), summary, notes, nvidia }
}

/// Se há um `victory.exe` rodando.
pub fn game_running() -> bool {
    Command::new("tasklist")
        .args(["/FI", "IMAGENAME eq victory.exe", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).to_ascii_lowercase().contains("victory.exe"))
}

/// Abre o jogo; o texto que volta diz o que foi aberto e onde fica o log.
pub fn play(cfg: &Launcher) -> Result<String, String> {
    let game = cfg.game_exe();
    if !game.is_file() {
        return Err(format!("não achei o jogo em {} (Instalação > pasta do jogo)", game.display()));
    }
    let engine = Path::new(&cfg.engine);
    if !engine.is_file() {
        return Err(format!("não achei o motor em {}", engine.display()));
    }
    let engine_dir = engine.parent().unwrap_or(Path::new("."));
    // Nada ao lado do motor que o faça carregar DLL de terceiro (FSR, Streamline, MFG, DLLs de proxy).
    // `D3D12\` (Agility SDK oficial da Microsoft) é validada e mantida no Windows 10.
    for name in [
        "fidelityfx", "nvidia-sdk", "streamline", "mfg-unlocker", "MFGUnlocker.dll", "winmm.dll", "version.dll", "dxgi.dll",
        "d3d12.dll", "xinput1_4.dll", "dinput8.dll", "winhttp.dll",
    ] {
        if engine_dir.join(name).exists() {
            return Err(format!("não pode existir ao lado do motor: {}", engine_dir.join(name).display()));
        }
    }
    crate::install::ensure_d3d12(engine, &mut |_, _, _| {})?;
    // Um jogo por vez: o reinício pelo F1 chega aqui logo depois de o jogo anterior fechar.
    let began = std::time::Instant::now();
    while game_running() {
        if began.elapsed() > std::time::Duration::from_secs(30) {
            return Err("já há um jogo (victory.exe) aberto".to_owned());
        }
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
    for dir in [&cfg.data_dir, &cfg.cache_dir] {
        std::fs::create_dir_all(dir).map_err(|e| format!("não deu para criar {dir}: {e}"))?;
    }
    // O F1 grava as configurações sem criar a pasta: ela já tem que existir.
    if let Some(pasta) = Path::new(&cfg.menu_file).parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(pasta).map_err(|e| format!("não deu para criar {}: {e}", pasta.display()))?;
    }
    let plan = plan(cfg);
    if let Some(bindings) = plan.vars.get("VICTORY_MNK_BINDINGS")
        && !Path::new(bindings).is_file()
    {
        if let Some(pasta) = Path::new(bindings).parent().filter(|p| !p.as_os_str().is_empty()) {
            let _ = std::fs::create_dir_all(pasta);
        }
        let _ = std::fs::write(bindings, MNK_BINDINGS);
    }
    let logs = Path::new(&cfg.data_dir).join("logs");
    std::fs::create_dir_all(&logs).map_err(|e| format!("não deu para criar {}: {e}", logs.display()))?;
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let log_path = logs.join(format!("acontese-{stamp}.log"));
    let log = std::fs::File::create(&log_path).map_err(|e| format!("não deu para criar o log: {e}"))?;
    let log2 = log.try_clone().map_err(|e| e.to_string())?;
    let mut cmd = Command::new(engine);
    // VICTORY_* herdadas (do terminal ou do jogo que se reiniciou pelo F1) não vazam para esta partida.
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("VICTORY_") {
            cmd.env_remove(k);
        }
    }
    cmd.envs(&plan.vars)
        .arg("run")
        .arg(&game)
        .arg("--execute")
        .arg("--console")
        .arg(&plan.console)
        .current_dir(engine_dir)
        .stdin(Stdio::null())
        .stdout(log)
        .stderr(log2)
        .creation_flags(CREATE_NO_WINDOW);
    cmd.spawn().map_err(|e| format!("o motor não abriu: {e}"))?;
    Ok(format!("{} — log em {}", plan.summary, log_path.display()))
}

#[cfg(test)]
mod tests {
    use super::{HostSpecs, Plan, plan_de, plan_de_specs};
    use crate::config::Launcher;

    fn cfg() -> Launcher {
        Launcher {
            game_dir: "jogo".to_owned(),
            engine: "motor-inexistente/victory.exe".to_owned(),
            data_dir: "dados".to_owned(),
            cache_dir: "cache-inexistente".to_owned(),
            nvidia_dir: "nvidia".to_owned(),
            menu_file: "acontese.txt".to_owned(),
            capa: String::new(),
        }
    }

    /// O plano com estas linhas no arquivo de configurações e os arquivos da NVIDIA conferidos (`nvidia`) ou não.
    fn com(linhas: &[(&str, &str)], nvidia: bool) -> Plan {
        let lines: Vec<(String, String)> = linhas.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect();
        plan_de(&cfg(), &lines, if nvidia { Ok(()) } else { Err("sem os arquivos".to_owned()) })
    }

    fn var<'a>(p: &'a Plan, k: &str) -> Option<&'a str> {
        p.vars.get(k).map(String::as_str)
    }

    #[test]
    fn a_altura_do_series_s_manda_no_modo_do_dlss() {
        // S_RES legado 360 migra para 540 / performance; quando DLSS vem depois de S_RES, DLSS vence.
        let p = com(&[("VICTORY_MENU_CONSOLE", "series-s"), ("VICTORY_MENU_S_RES", "360"), ("VICTORY_MENU_DLSS", "performance")], true);
        assert_eq!(var(&p, "VICTORY_DLSS_MODE"), Some("performance"));
        assert_eq!(var(&p, "VICTORY_MENU_DLSS"), Some("performance"));
        assert_eq!(var(&p, "VICTORY_MENU_S_RES"), Some("540"));
        let p2 = com(&[("VICTORY_MENU_CONSOLE", "series-s"), ("VICTORY_MENU_DLSS", "quality"), ("VICTORY_MENU_S_RES", "540")], true);
        assert_eq!(var(&p2, "VICTORY_DLSS_MODE"), Some("performance"));
        assert_eq!(var(&p2, "VICTORY_MENU_S_RES"), Some("540"));
    }

    #[test]
    fn sem_altura_gravada_vale_a_do_modo() {
        let p = com(&[("VICTORY_MENU_CONSOLE", "series-s"), ("VICTORY_MENU_DLSS", "balanced")], true);
        assert_eq!(var(&p, "VICTORY_DLSS_MODE"), Some("balanced"));
        assert_eq!(var(&p, "VICTORY_MENU_S_RES"), Some("626"));
    }

    #[test]
    fn dlaa_no_series_s_vira_qualidade_em_720() {
        let p = com(&[("VICTORY_MENU_CONSOLE", "series-s"), ("VICTORY_MENU_DLSS", "dlaa")], true);
        assert_eq!(var(&p, "VICTORY_DLSS_MODE"), Some("quality"));
        assert_eq!(var(&p, "VICTORY_MENU_S_RES"), Some("720"));
    }

    #[test]
    fn no_series_x_a_altura_do_series_s_nao_vale() {
        let p = com(&[("VICTORY_MENU_CONSOLE", "series-x"), ("VICTORY_MENU_S_RES", "360"), ("VICTORY_MENU_DLSS", "quality")], true);
        assert_eq!(var(&p, "VICTORY_DLSS_MODE"), Some("quality"));
        assert_eq!(var(&p, "VICTORY_NATIVE_1440P"), Some("1"));
    }

    #[test]
    fn sem_os_arquivos_da_nvidia_nao_ha_dlss_e_a_altura_fica_720() {
        let p = com(&[("VICTORY_MENU_CONSOLE", "series-s"), ("VICTORY_MENU_S_RES", "360"), ("VICTORY_MENU_FRAMEGEN", "2")], false);
        assert_eq!(var(&p, "VICTORY_DLSS"), None);
        assert_eq!(var(&p, "VICTORY_FRAMEGEN"), None);
        assert_eq!(var(&p, "VICTORY_MENU_S_RES"), Some("720"));
        assert_eq!(var(&p, "VICTORY_MENU_DLSS"), Some("off"));
    }

    #[test]
    fn fg_desligado_nao_poe_a_swap_chain_do_streamline() {
        let p = com(&[("VICTORY_MENU_DLSS", "performance"), ("VICTORY_MENU_FRAMEGEN", "0")], true);
        assert_eq!(var(&p, "VICTORY_DLSS"), Some("1"));
        assert_eq!(var(&p, "VICTORY_FRAMEGEN"), None);
        assert_eq!(var(&p, "VICTORY_FRAMEGEN_X"), None);
        assert_eq!(var(&p, "VICTORY_MENU_FRAMEGEN"), Some("0"));
    }

    #[test]
    fn fg_2x_liga_a_geracao() {
        let p = com(&[("VICTORY_MENU_DLSS", "performance"), ("VICTORY_MENU_FRAMEGEN", "2")], true);
        assert_eq!(var(&p, "VICTORY_FRAMEGEN"), Some("1"));
        assert_eq!(var(&p, "VICTORY_FRAMEGEN_X"), Some("2"));
        // O pacote de memória fica nos 70% também com o frame gen.
        assert_eq!(var(&p, "VICTORY_TEXTURE_ROOM_PERCENT"), Some("70"));
    }

    #[test]
    fn os_padroes_seguem_o_play_do_motor_e_o_pacote_de_memoria() {
        let p = com(&[], true);
        assert_eq!(var(&p, "VICTORY_CARD_AWAKE"), None);
        assert_eq!(var(&p, "VICTORY_AMBIENT_SPECULAR"), None);
        for (k, v) in [
            ("VICTORY_BVH_MISS", "1"),
            ("VICTORY_NAN_SCRUB", "1"),
            ("VICTORY_SAMPLED_MARKS", "1"),
            ("VICTORY_SAMPLED_EVICT", "1"),
            ("VICTORY_SLOT_EVICT", "1"),
            ("VICTORY_TEXSPK_PASS_MS", "8"),
            ("VICTORY_PASSES_HOT", "1"),
            ("VICTORY_HELPER_PRIORITY", "1"),
            ("VICTORY_TEXTURE_CATCHUP", "1"),
            ("VICTORY_TEXTURE_STAGE_MS", "24"),
            ("VICTORY_AMBIENT_AIR", "1"),
            ("VICTORY_WINDOWS_BAR_MB", "4096"),
            ("VICTORY_CARD_WINDOWS_MB", "0"),
            ("VICTORY_TEXTURE_ROOM_PERCENT", "70"),
            ("VICTORY_POOL_SMALL", "1"),
            ("VICTORY_UPLOAD_AHEAD", "0"),
            ("VICTORY_PORT_CONSTANTS", "0"),
            ("VICTORY_SWEEP_CURSOR", "1"),
            ("VICTORY_REFRESH_FAST", "1"),
            ("VICTORY_TEX_ONCE_FRAME", "1"),
            ("VICTORY_TEXTURE_SOFT_MB", "5120"),
            ("VICTORY_LIBRARY_KEEP_MB", "0"),
            ("VICTORY_LAND_ASIDE", "1"),
            ("VICTORY_SUBMIT_SPLIT", "1"),
            ("VICTORY_ASK_FIRST", "1"),
            ("VICTORY_OFF_LINE", "1"),
            ("VICTORY_SNAP_BESIDE", "1"),
            ("VICTORY_DUE_INDEX", "1"),
            ("VICTORY_PLACED_FILLS", "1"),
            ("VICTORY_RYZEN_PREP", "1"),
            ("VICTORY_WRITES_FAST", "1"),
            ("VICTORY_TEXBACK_SAME", "1"),
            ("VICTORY_MNK", "1"),
            ("VICTORY_MOUSE_CAPTURE", "1"),
            ("VICTORY_CONTROLS", "keyboard"),
        ] {
            assert_eq!(var(&p, k), Some(v), "{k}");
        }
        assert_eq!(
            super::default_threads(24),
            [("VICTORY_THIN_THREADS", 12), ("VICTORY_VIEW_THREADS", 8), ("VICTORY_UNDER_THREADS", 8), ("VICTORY_LAND_THREADS", 8)]
        );
        assert_eq!(
            super::default_threads(12),
            [("VICTORY_THIN_THREADS", 6), ("VICTORY_VIEW_THREADS", 4), ("VICTORY_UNDER_THREADS", 4), ("VICTORY_LAND_THREADS", 4)]
        );
        assert_eq!(var(&p, "VICTORY_DLSS_MODE"), Some("performance"));
        assert_eq!(var(&p, "VICTORY_MENU_S_RES"), Some("540"));
        assert_eq!(var(&p, "VICTORY_FRAMEGEN"), None);
        assert!(var(&p, "VICTORY_MNK_BINDINGS").is_some_and(|b| b.ends_with("bindings.ini")));
        let sem_mnk = com(&[("VICTORY_MNK", "")], true);
        assert_eq!(var(&sem_mnk, "VICTORY_MNK_BINDINGS"), None);
    }

    #[test]
    fn o_arquivo_passa_por_cima_dos_padroes() {
        let p = com(
            &[("VICTORY_TEXTURE_ROOM_PERCENT", "80"), ("VICTORY_SAMPLED_EVICT", ""), ("VICTORY_AMBIENT_SPECULAR", "1"), ("VICTORY_WINDOWS_BAR_MB", "0")],
            true,
        );
        assert_eq!(var(&p, "VICTORY_TEXTURE_ROOM_PERCENT"), Some("80"));
        assert_eq!(var(&p, "VICTORY_SAMPLED_EVICT"), None);
        assert_eq!(var(&p, "VICTORY_AMBIENT_SPECULAR"), Some("1"));
        assert_eq!(var(&p, "VICTORY_WINDOWS_BAR_MB"), Some("0"));
    }

    #[test]
    fn perfil_16gb_ram_6gb_vram_escala_orcamentos_e_threads() {
        let p = plan_de_specs(
            &cfg(),
            &[],
            Ok(()),
            HostSpecs { ram_mb: 16272, vram_mb: 6144, logical_cores: 6 },
        );
        assert_eq!(var(&p, "VICTORY_WINDOWS_BAR_MB"), Some("1024"));
        assert_eq!(var(&p, "VICTORY_TEXTURE_SOFT_MB"), Some("1536"));
        assert_eq!(var(&p, "VICTORY_SPARE_BLOCKS"), Some("8"));
        assert_eq!(var(&p, "VICTORY_SPARE_SCALE"), Some("1"));
        assert_eq!(var(&p, "VICTORY_LOWSPEC_ADAPTIVE"), Some("1"));
        assert_eq!(var(&p, "VICTORY_BUFFERS_AHEAD"), Some("512"));
        assert_eq!(var(&p, "VICTORY_PIPELINE_WORKERS"), Some("2"));
        assert_eq!(var(&p, "VICTORY_COMMIT_FLOOR_MB"), Some("1024"));
        assert_eq!(var(&p, "VICTORY_THIN_THREADS"), Some("3"));
        assert_eq!(var(&p, "VICTORY_VIEW_THREADS"), Some("2"));
    }
}
