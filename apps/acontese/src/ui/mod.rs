//! A janela nativa do AconteseNvidia: Win32 + Direct2D, sem navegador. Mouse, teclado e controle de Xbox (XInput).
//! O funcionamento (instalação, arquivos da NVIDIA, preparo dos shaders, configurações do F1 e o jogo) é o mesmo de
//! sempre (`install`, `launch`, `settings`); aqui fica só a tela.

mod gfx;
mod telas;

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmExtendFrameIntoClientArea,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    PAINTSTRUCT, ScreenToClient,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, GetSystemMetricsForDpi, SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows::Win32::UI::Input::XboxController::{XINPUT_STATE, XInputGetState};
use windows::Win32::UI::WindowsAndMessaging::{
    CS_HREDRAW, CS_VREDRAW, CW_USEDEFAULT, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetMessageW, IDC_ARROW, IDC_HAND, IDI_APPLICATION, IDYES, IsZoomed, LoadCursorW, LoadIconW, MB_DEFBUTTON2, MB_ICONQUESTION, MB_ICONWARNING,
    MB_YESNO, MINMAXINFO, MSG, MessageBoxW, NCCALCSIZE_PARAMS, PostMessageW, PostQuitMessage, RegisterClassExW, SC_MINIMIZE,
    SM_CXFRAME, SM_CXPADDEDBORDER, SW_SHOW, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SetCursor, SetTimer, SetWindowPos,
    ShowWindow, TranslateMessage, WINDOW_EX_STYLE, WM_CLOSE, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCHITTEST,
    WM_PAINT, WM_SETCURSOR, WM_SIZE, WM_SYSCOMMAND, WM_TIMER, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::config::{self, Launcher};
use crate::{atualizar, dialog, icone, install, launch, mover, settings};
use gfx::Ret;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pagina {
    Inicio,
    Graficos,
    Desempenho,
    Tela,
    Instalacao,
    Atualizacoes,
    Log,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Campo {
    Dados,
    Cache,
    Nvidia,
    Config,
}

/// O que um alvo faz quando é clicado, confirmado pelo teclado ou pelo botão A do controle.
#[derive(Clone, Debug, PartialEq)]
pub enum Acao {
    Aba(Pagina),
    Jogar,
    Minimizar,
    Fechar,
    EscolherJogo,
    EscolherMotor,
    EscolherPasta(Campo),
    EscolherCapa,
    CapaDoJogo,
    Abrir(String),
    BaixarNvidia,
    Preparar,
    Opcao { var: &'static str, passo: i32 },
    Restaurar,
    ProcurarAtualizacao,
    Atualizar,
    /// Atualizar de um .zip baixado à mão (com o .sig ao lado): abre o seletor de arquivo.
    AtualizarDeArquivo,
    CriarAtalhos,
    BaixarMotor,
    /// Move dados, cache, NVIDIA e configurações para a pasta do launcher (com confirmação) e passa a usá-los de lá.
    PastasDoLauncher,
}

/// A procura de versão nova nas Releases do GitHub.
#[derive(Clone, Default)]
pub struct Atualizacao {
    pub procurando: bool,
    pub conferido: bool,
    pub nova: Option<atualizar::Versao>,
    pub erro: Option<String>,
}

pub struct Alvo {
    pub r: Ret,
    pub acao: Acao,
    pub focavel: bool,
}

/// O estado conferido em segundo plano a cada 3 s (arquivos, assinaturas, processos).
#[derive(Clone, Default)]
pub struct Foto {
    pub jogo: (bool, String),
    pub motor: (bool, String),
    pub nvidia: (bool, String),
    pub cache: (bool, String),
    pub rodando: bool,
    pub resumo: String,
    /// Avisos do plano de jogo (ex.: geração de quadros acima do que a placa faz, opção bloqueada).
    pub notas: Vec<String>,
    pub linhas: Vec<(String, String)>,
    pub jogo_nome: Option<String>,
    pub placa: Option<String>,
    pub capa: Option<String>,
    /// O `.ico` com o VI da cópia do usuário (`icone::do_jogo`).
    pub icone: Option<String>,
    /// Se o atalho já está na área de trabalho.
    pub atalho: bool,
    /// A pasta `codigo-fonte` ao lado do launcher, se existe (o código do motor e do launcher).
    pub codigo: Option<String>,
}

/// Uma tarefa em andamento, como a tela mostra.
#[derive(Clone, Default)]
pub struct Tarefa {
    pub nome: &'static str,
    pub titulo: String,
    pub texto: String,
    pub fracao: Option<f32>,
    pub segundos: u64,
    pub resta: Option<u64>,
}

/// A página LOG: os últimos arquivos e o fim do mais recente.
#[derive(Default)]
pub struct LogView {
    pub pasta: String,
    pub lista: Vec<(String, String, String)>,
    pub cauda: (String, Vec<String>),
    pub quando: Option<Instant>,
}

pub struct Brasa {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub vida: f32,
    pub max: f32,
    pub raio: f32,
    pub cor: u8,
}

/// O que a janela e as threads de trabalho dividem.
struct Comum {
    cfg: Mutex<Launcher>,
    foto: Mutex<Foto>,
    tarefa: Mutex<Option<Tarefa>>,
    avisos: Mutex<Vec<(bool, String)>>,
    atualizar: AtomicBool,
    atualizacao: Mutex<Atualizacao>,
    /// Depois de uma atualização: o launcher novo a abrir e a versão.
    reiniciar: Mutex<Option<(PathBuf, String)>>,
    /// O jogo abriu: o launcher fecha no próximo quadro.
    fechar: AtomicBool,
    /// O que fazer antes de jogar, pedido pelo F1 (`--play` com `VICTORY_PRELOAD`/`VICTORY_CLEAR_SHADERS`) ou aceito no
    /// convite do preparo. A tarefa que o cumpre o tira daqui (`take`) ao começar e abre o jogo ao terminar bem.
    pedido: Mutex<Option<Pedido>>,
    /// O .zip escolhido para atualizar à mão; a tarefa "atualizar" o tira daqui (`take`) e, sem ele, baixa das Releases.
    pacote: Mutex<Option<PathBuf>>,
}

/// O que se faz antes de abrir o jogo: limpar o cache de shaders e/ou preparar (`install::preload`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pedido {
    pub limpar: bool,
    pub preparar: bool,
}

impl Pedido {
    /// O que o menu F1 pede ao reabrir o launcher com `--play`: `VICTORY_PRELOAD=1` (preparar shaders) e
    /// `VICTORY_CLEAR_SHADERS=1` (limpar o cache), com o mesmo "1" que o motor confere. `None`: `--play` comum.
    pub fn do_ambiente() -> Option<Self> {
        let ligado = |nome| std::env::var_os(nome).is_some_and(|v| v == "1");
        Self::de(ligado("VICTORY_PRELOAD"), ligado("VICTORY_CLEAR_SHADERS"))
    }

    fn de(preparar: bool, limpar: bool) -> Option<Self> {
        (preparar || limpar).then_some(Self { limpar, preparar })
    }
}

fn trava<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tecla {
    Cima,
    Baixo,
    Esquerda,
    Direita,
    Confirmar,
    Voltar,
    Proximo,
    Anterior,
    AbaSeguinte,
    AbaAnterior,
}

/// Diálogos do Windows: abertos fora do `App` emprestado (eles processam mensagens da janela enquanto estão abertos).
enum Modal {
    Jogo,
    Motor,
    Pasta(Campo),
    Capa,
    /// Confirma o TUDO NA PASTA DO LAUNCHER, mostrando o que vai para onde.
    Mover,
    /// O seletor do pacote .zip para atualizar à mão.
    Pacote,
    /// O convite ao preparo, ao clicar em JOGAR sem o preparo feito com este motor.
    Convite,
}

struct Controle {
    slot: Option<u32>,
    procurado: Option<Instant>,
    botoes: u16,
    repetiu: Instant,
}

struct App {
    hwnd: HWND,
    gfx: gfx::Gfx,
    s: Arc<Comum>,
    foto: Foto,
    cfg: Launcher,
    tarefa: Option<Tarefa>,
    atualizacao: Atualizacao,
    pagina: Pagina,
    alvos: Vec<Alvo>,
    foco: usize,
    teclado: bool,
    mouse: Option<(f32, f32)>,
    seguindo: bool,
    apertado: Option<Acao>,
    aviso: Option<(bool, String, Instant)>,
    brasas: Vec<Brasa>,
    t0: Instant,
    antes: Instant,
    escala: f32,
    pad: Controle,
    log: LogView,
    semente: u64,
    /// O ícone VI posto na janela (caminho do .ico e os dois tamanhos carregados).
    icone: Option<(String, isize, isize)>,
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

/// Usa o `App` se ele não estiver emprestado (dentro de um diálogo, as mensagens da janela chegam de novo aqui).
fn com_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut g| g.as_mut().map(f)))
}

fn escala(hwnd: HWND) -> f32 {
    // SAFETY: só lê o DPI da janela.
    (unsafe { GetDpiForWindow(hwnd) }.max(96)) as f32 / 96.0
}

fn baixo16(v: isize) -> i32 {
    (v & 0xffff) as u16 as i16 as i32
}

fn alto16(v: isize) -> i32 {
    ((v >> 16) & 0xffff) as u16 as i16 as i32
}

/// Abre a tela; volta quando a janela fecha. `atualizado`: a versão que acabou de ser instalada (mostra o aviso).
/// `pedido`: o que o F1 pediu antes de jogar (abre já na INSTALAÇÃO, com o andamento, e joga ao terminar).
pub fn run(cfg: Launcher, atualizado: Option<String>, pedido: Option<Pedido>) {
    // SAFETY: DPI por monitor e COM nesta thread (WIC e os diálogos de pasta usam).
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let comum = Arc::new(Comum {
        cfg: Mutex::new(cfg.clone()),
        foto: Mutex::new(Foto::default()),
        tarefa: Mutex::new(None),
        avisos: Mutex::new(Vec::new()),
        atualizar: AtomicBool::new(true),
        atualizacao: Mutex::new(Atualizacao::default()),
        reiniciar: Mutex::new(None),
        fechar: AtomicBool::new(false),
        pedido: Mutex::new(None),
        pacote: Mutex::new(None),
    });
    if let Some(versao) = atualizado {
        trava(&comum.avisos).push((true, format!("Atualizado para a versão {versao}.")));
    }
    vigiar(comum.clone());
    procurar_atualizacao(comum.clone());
    // SAFETY: criação da janela com a nossa função de mensagens.
    let hwnd = match unsafe { criar_janela() } {
        Ok(h) => h,
        Err(e) => return crate::message_box(&format!("a janela não abriu: {e}")),
    };
    let gfx = match gfx::Gfx::new(hwnd) {
        Ok(g) => g,
        Err(e) => return crate::message_box(&format!("o Direct2D não abriu: {e}")),
    };
    let agora = Instant::now();
    let semente = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(7, |d| d.as_nanos() as u64) | 1;
    let app = App {
        hwnd,
        gfx,
        s: comum,
        foto: Foto::default(),
        cfg,
        tarefa: None,
        atualizacao: Atualizacao::default(),
        pagina: Pagina::Inicio,
        alvos: Vec::new(),
        foco: 0,
        teclado: false,
        mouse: None,
        seguindo: false,
        apertado: None,
        aviso: None,
        brasas: Vec::new(),
        t0: agora,
        antes: agora,
        escala: escala(hwnd),
        pad: Controle { slot: None, procurado: None, botoes: 0, repetiu: agora },
        log: LogView::default(),
        semente,
        icone: None,
    };
    APP.with(|a| *a.borrow_mut() = Some(app));
    if let Some(p) = pedido {
        com_app(|a| a.cumprir_pedido(p));
    }
    // SAFETY: a janela é nossa; o laço de mensagens roda até ela fechar.
    unsafe {
        aparencia(hwnd);
        posicionar(hwnd);
        SetTimer(Some(hwnd), 1, 16, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    APP.with(|a| a.borrow_mut().take());
}

unsafe fn criar_janela() -> windows::core::Result<HWND> {
    // SAFETY: classe e janela nossas; os textos são estáticos.
    unsafe {
        let inst: HINSTANCE = GetModuleHandleW(None)?.into();
        let classe = w!("AconteseNvidia.Janela");
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(janela),
            hInstance: inst,
            // O ícone do exe (recurso 1, `build.rs`); sem ele, o do Windows.
            hIcon: LoadIconW(Some(inst), PCWSTR(1 as _))
                .or_else(|_| LoadIconW(None, IDI_APPLICATION))
                .unwrap_or_default(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: classe,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            classe,
            w!("AconteseNvidia"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            760,
            None,
            None,
            Some(inst),
            None,
        )
    }
}

/// Moldura escura, cantos arredondados do Windows 11 e a sombra da janela sem borda.
unsafe fn aparencia(hwnd: HWND) {
    // SAFETY: atributos do DWM com valores nossos.
    unsafe {
        let escuro: i32 = 1;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const escuro).cast(), 4);
        let canto = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, (&raw const canto).cast(), size_of_val(&canto) as u32);
        let margem = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1, cyBottomHeight: 0 };
        let _ = DwmExtendFrameIntoClientArea(hwnd, &margem);
    }
}

/// 1280x760 (em DIPs) no centro da tela onde a janela está.
unsafe fn posicionar(hwnd: HWND) {
    // SAFETY: só consultas e a posição da nossa janela.
    unsafe {
        let e = escala(hwnd);
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let area = info.rcWork;
        let (aw, ah) = (area.right - area.left, area.bottom - area.top);
        let largura = ((1280.0 * e) as i32).min(aw - 40);
        let altura = ((760.0 * e) as i32).min(ah - 40);
        let x = area.left + (aw - largura) / 2;
        let y = area.top + (ah - altura) / 2;
        let _ = SetWindowPos(hwnd, None, x, y, largura, altura, SWP_NOZORDER | SWP_FRAMECHANGED);
    }
    com_app(|a| a.mudar_escala());
}

unsafe extern "system" fn janela(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: as mensagens da nossa janela; os ponteiros em `lp` são os que o Windows documenta para cada mensagem.
    unsafe {
        match msg {
            WM_NCCALCSIZE if wp.0 != 0 => {
                // A janela inteira é área nossa (a moldura é desenhada aqui); maximizada, sem passar da tela.
                if IsZoomed(hwnd).as_bool() {
                    let p = &mut *(lp.0 as *mut NCCALCSIZE_PARAMS);
                    let dpi = GetDpiForWindow(hwnd);
                    let borda = GetSystemMetricsForDpi(SM_CXFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
                    let r = &mut p.rgrc[0];
                    r.left += borda;
                    r.top += borda;
                    r.right -= borda;
                    r.bottom -= borda;
                }
                LRESULT(0)
            }
            WM_NCACTIVATE => DefWindowProcW(hwnd, msg, wp, LPARAM(-1)),
            WM_NCHITTEST => LRESULT(onde(hwnd, lp)),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                com_app(|a| a.pintar());
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_TIMER => {
                if let Some(teclas) = com_app(|a| a.tick()) {
                    for t in teclas {
                        tecla(hwnd, t);
                    }
                }
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_SIZE => {
                let (w, h) = (baixo16(lp.0) as u16 as u32, alto16(lp.0) as u16 as u32);
                com_app(|a| a.gfx.redimensionar(w, h));
                LRESULT(0)
            }
            WM_DPICHANGED => {
                let r = &*(lp.0 as *const RECT);
                let _ = SetWindowPos(hwnd, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                com_app(|a| a.mudar_escala());
                LRESULT(0)
            }
            WM_GETMINMAXINFO => {
                let mm = &mut *(lp.0 as *mut MINMAXINFO);
                let e = escala(hwnd);
                mm.ptMinTrackSize = POINT { x: (1100.0 * e) as i32, y: (660.0 * e) as i32 };
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let armar = com_app(|a| a.mover(baixo16(lp.0) as f32, alto16(lp.0) as f32)).unwrap_or(false);
                if armar {
                    let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut t);
                }
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                com_app(|a| {
                    a.mouse = None;
                    a.seguindo = false;
                });
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                com_app(|a| a.apertar(baixo16(lp.0) as f32, alto16(lp.0) as f32));
                SetCapture(hwnd);
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                if let Some(Some(acao)) = com_app(|a| a.soltar_botao(baixo16(lp.0) as f32, alto16(lp.0) as f32)) {
                    agir(hwnd, acao);
                }
                LRESULT(0)
            }
            WM_SETCURSOR if (lp.0 & 0xffff) == 1 => {
                let mao = com_app(|a| a.sobre_alvo()).unwrap_or(false);
                SetCursor(LoadCursorW(None, if mao { IDC_HAND } else { IDC_ARROW }).ok());
                LRESULT(1)
            }
            WM_KEYDOWN => {
                let shift = GetKeyState(0x10) < 0;
                let t = match wp.0 as u16 {
                    0x26 => Some(Tecla::Cima),
                    0x28 => Some(Tecla::Baixo),
                    0x25 => Some(Tecla::Esquerda),
                    0x27 => Some(Tecla::Direita),
                    0x0D | 0x20 => Some(Tecla::Confirmar),
                    0x1B | 0x08 => Some(Tecla::Voltar),
                    0x09 if shift => Some(Tecla::Anterior),
                    0x09 => Some(Tecla::Proximo),
                    0x21 | 0x51 => Some(Tecla::AbaAnterior),
                    0x22 | 0x45 => Some(Tecla::AbaSeguinte),
                    _ => None,
                };
                if let Some(t) = t {
                    tecla(hwnd, t);
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let tarefa = com_app(|a| a.tarefa.as_ref().map(|t| t.nome)).flatten();
                if let Some(nome) = tarefa {
                    let texto = match nome {
                        "limpar" => "O cache de shaders está sendo limpo. Fechar agora interrompe, e o jogo não abre.\n\nFechar mesmo?",
                        "preload" => "O preparo dos shaders está rodando. Fechar agora o interrompe; o que já ficou pronto fica guardado e o próximo preparo continua dali.\n\nFechar mesmo?",
                        "atualizar" => "A atualização está em andamento. Fechar agora a interrompe (os arquivos só são trocados no fim, e voltam como estavam se algo falhar).\n\nFechar mesmo?",
                        "motor" => "O motor está sendo baixado. Fechar agora interrompe o download (o motor só é posto no lugar no fim).\n\nFechar mesmo?",
                        "mover" => "Os arquivos estão sendo movidos para a pasta do launcher. Fechar agora interrompe: a origem só é apagada depois que tudo foi copiado, então nada se perde, mas a pasta em andamento fica no lugar antigo.\n\nFechar mesmo?",
                        _ => "O download da NVIDIA está em andamento. Fechar agora o interrompe.\n\nFechar mesmo?",
                    };
                    let r = MessageBoxW(Some(hwnd), &HSTRING::from(texto), w!("AconteseNvidia"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2);
                    if r != IDYES {
                        return LRESULT(0);
                    }
                }
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Onde o mouse está para o Windows: bordas (redimensionar), a barra de cima (arrastar) ou a área nossa.
unsafe fn onde(hwnd: HWND, lp: LPARAM) -> isize {
    // SAFETY: consultas da nossa janela.
    unsafe {
        let mut p = POINT { x: baixo16(lp.0), y: alto16(lp.0) };
        let _ = ScreenToClient(hwnd, &mut p);
        let mut rc = RECT::default();
        let _ = GetClientRect(hwnd, &mut rc);
        let e = escala(hwnd);
        if !IsZoomed(hwnd).as_bool() {
            let borda = (6.0 * e) as i32;
            let (esq, dir, cima, baixo) = (p.x < borda, p.x >= rc.right - borda, p.y < borda, p.y >= rc.bottom - borda);
            let ht = match (esq, dir, cima, baixo) {
                (true, _, true, _) => 13,
                (_, true, true, _) => 14,
                (true, _, _, true) => 16,
                (_, true, _, true) => 17,
                (true, _, _, _) => 10,
                (_, true, _, _) => 11,
                (_, _, true, _) => 12,
                (_, _, _, true) => 15,
                _ => 0,
            };
            if ht != 0 {
                return ht;
            }
        }
        let (x, y) = (p.x as f32 / e, p.y as f32 / e);
        let em_botao = com_app(|a| a.alvos.iter().any(|al| al.r.contem(x, y))).unwrap_or(true);
        if y < telas::TOPO && !em_botao { 2 } else { 1 }
    }
}

fn agir(hwnd: HWND, acao: Acao) {
    if let Some(Some(m)) = com_app(|a| a.executar(acao)) {
        modal(hwnd, m);
    }
}

fn tecla(hwnd: HWND, t: Tecla) {
    if let Some(Some(acao)) = com_app(|a| a.navegar(t)) {
        agir(hwnd, acao);
    }
}

/// Os diálogos do Windows (pasta ou arquivo), com o `App` livre enquanto estão abertos.
fn modal(hwnd: HWND, m: Modal) {
    let dono = hwnd.0 as isize;
    match m {
        Modal::Jogo => {
            if let Some(pasta) = dialog::pick_folder(dono, "Escolha a pasta do jogo (a que tem game_scarlett_master.exe)") {
                // A pasta escolhida ou a `Content` de dentro (onde o app do Xbox põe o jogo).
                let jogo = config::jogo_em(Path::new(&pasta)).map_or(pasta, |p| p.to_string_lossy().into_owned());
                com_app(|a| {
                    a.mudar_cfg(|c| c.game_dir = jogo, "Pasta do jogo salva.");
                    if !a.cfg.game_exe().is_file() {
                        a.avisar(false, format!("Nessa pasta não há {}", a.cfg.game_exe().display()));
                    }
                });
            }
        }
        Modal::Motor => {
            if let Some(pasta) = dialog::pick_folder(dono, "Escolha a pasta do motor (a que tem o victory.exe, ou a pasta engine)") {
                let motor = config::motor_em(Path::new(&pasta));
                let tem = motor.is_file();
                com_app(|a| {
                    a.mudar_cfg(|c| c.engine = motor.to_string_lossy().into_owned(), "Motor salvo.");
                    if !tem {
                        a.avisar(false, format!("Não há victory.exe em {pasta}: o BAIXAR O MOTOR baixa ali, ou escolha outra pasta."));
                    }
                });
            }
        }
        Modal::Pasta(campo) => {
            let titulo = match campo {
                Campo::Dados => "Escolha a pasta dos dados (saves e logs)",
                Campo::Cache => "Escolha a pasta do cache de shaders",
                Campo::Nvidia => "Escolha a pasta dos arquivos da NVIDIA",
                Campo::Config => "Escolha a pasta das configurações (o arquivo acontese.txt, o mesmo do F1)",
            };
            if let Some(pasta) = dialog::pick_folder(dono, titulo) {
                com_app(|a| {
                    a.mudar_cfg(
                        |c| match campo {
                            Campo::Dados => c.data_dir = pasta,
                            Campo::Cache => c.cache_dir = pasta,
                            Campo::Nvidia => c.nvidia_dir = pasta,
                            Campo::Config => c.menu_file = Path::new(&pasta).join("acontese.txt").to_string_lossy().into_owned(),
                        },
                        "Pasta salva.",
                    )
                });
            }
        }
        Modal::Pacote => {
            if let Some(zip) = dialog::pick_file(dono, "Escolha o pacote AconteseNvidia-v*.zip (com o .zip.sig ao lado)", "Pacote do AconteseNvidia", "AconteseNvidia-v*.zip") {
                com_app(|a| a.atualizar_de_arquivo(PathBuf::from(zip)));
            }
        }
        Modal::Capa => {
            if let Some(f) = dialog::pick_file(dono, "Escolha uma imagem para a capa", "Imagens", "*.png;*.jpg;*.jpeg;*.bmp") {
                com_app(|a| a.mudar_cfg(|c| c.capa = f, "Capa salva."));
            }
        }
        Modal::Mover => {
            let Some(cfg) = com_app(|a| a.cfg.clone()) else { return };
            let fora: Vec<String> = mudancas(&cfg)
                .into_iter()
                .filter(|(_, de, para, _)| !config::mesmo_caminho(de, para) && de.exists())
                .map(|(nome, de, para, _)| format!("• {nome}: {} → {}", de.display(), para.display()))
                .collect();
            let texto = if fora.is_empty() {
                format!("Tudo passa a usar a pasta do launcher:\n{}\n\nNão há nada fora dela para mover.", config::exe_dir().join("acontese").display())
            } else {
                format!(
                    "Mover para a pasta do launcher, com tudo o que tem dentro (shaders preparados, saves, NVIDIA e configurações):\n\n{}\n\nEntre unidades diferentes pode levar alguns minutos. O jogo precisa estar fechado. Mover agora?",
                    fora.join("\n")
                )
            };
            // SAFETY: caixa de mensagem da nossa janela, com o `App` livre.
            let r = unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(texto), w!("AconteseNvidia"), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) };
            if r == IDYES {
                com_app(|a| a.comecar_tarefa("mover"));
            }
        }
        Modal::Convite => {
            let texto = "Preparar shaders e pipelines agora?\n\nÉ recomendado na primeira vez: leva alguns minutos e tira os engasgos.\n\nSim: prepara e abre o jogo ao terminar.\nNão (agora não): abre o jogo já, e a pergunta não volta até o motor mudar. Dá para preparar depois, em INSTALAÇÃO.";
            // SAFETY: caixa de mensagem da nossa janela, com o `App` livre.
            let r = unsafe { MessageBoxW(Some(hwnd), &HSTRING::from(texto), w!("AconteseNvidia"), MB_YESNO | MB_ICONQUESTION) };
            if r == IDYES {
                com_app(|a| a.preparar_e_jogar());
            } else {
                com_app(|a| a.recusar_e_jogar());
            }
        }
    }
}

/// O que o TUDO NA PASTA DO LAUNCHER muda: (nome, de onde, para onde, se é um arquivo), dos dados, do cache, da NVIDIA e
/// das configurações do F1, nessa ordem.
fn mudancas(cfg: &Launcher) -> Vec<(&'static str, PathBuf, PathBuf, bool)> {
    let p = config::padrao_da_pasta();
    vec![
        ("dados (saves e logs)", PathBuf::from(&cfg.data_dir), PathBuf::from(&p.data_dir), false),
        ("cache de shaders", PathBuf::from(&cfg.cache_dir), PathBuf::from(&p.cache_dir), false),
        ("arquivos da NVIDIA", PathBuf::from(&cfg.nvidia_dir), PathBuf::from(&p.nvidia_dir), false),
        ("configurações do F1", PathBuf::from(&cfg.menu_file), PathBuf::from(&p.menu_file), true),
    ]
}

impl App {
    fn mudar_escala(&mut self) {
        self.escala = escala(self.hwnd);
        // SAFETY: só lê o DPI.
        let dpi = unsafe { GetDpiForWindow(self.hwnd) }.max(96) as f32;
        self.gfx.set_dpi(dpi);
    }

    /// Põe na janela (barra de tarefas e Alt+Tab) o ícone VI da cópia do usuário, nos dois tamanhos do Windows.
    fn usar_icone_vi(&mut self) {
        use windows::Win32::UI::WindowsAndMessaging::{
            DestroyIcon, HICON, ICON_BIG, ICON_SMALL, IMAGE_ICON, LR_LOADFROMFILE, LoadImageW, SM_CXICON, SM_CXSMICON,
            SendMessageW, WM_SETICON,
        };
        let Some(caminho) = self.foto.icone.clone() else { return };
        // SAFETY: ícones carregados do arquivo nosso; os anteriores (também nossos) são destruídos depois da troca.
        unsafe {
            let dpi = GetDpiForWindow(self.hwnd);
            let carregar = |metrica| {
                let lado = GetSystemMetricsForDpi(metrica, dpi);
                LoadImageW(None, &HSTRING::from(caminho.as_str()), IMAGE_ICON, lado, lado, LR_LOADFROMFILE).ok()
            };
            let (Some(grande), Some(pequeno)) = (carregar(SM_CXICON), carregar(SM_CXSMICON)) else { return };
            SendMessageW(self.hwnd, WM_SETICON, Some(WPARAM(ICON_BIG as usize)), Some(LPARAM(grande.0 as isize)));
            SendMessageW(self.hwnd, WM_SETICON, Some(WPARAM(ICON_SMALL as usize)), Some(LPARAM(pequeno.0 as isize)));
            if let Some((_, g, p)) = self.icone.take() {
                let _ = DestroyIcon(HICON(g as *mut _));
                let _ = DestroyIcon(HICON(p as *mut _));
            }
            self.icone = Some((caminho, grande.0 as isize, pequeno.0 as isize));
        }
    }

    fn avisar(&mut self, ok: bool, texto: impl Into<String>) {
        self.aviso = Some((ok, texto.into(), Instant::now()));
    }

    /// A cada 16 ms: o estado comum, as brasas, o log e o controle.
    fn tick(&mut self) -> Vec<Tecla> {
        let agora = Instant::now();
        let dt = (agora - self.antes).as_secs_f32().min(0.1);
        self.antes = agora;
        self.foto = trava(&self.s.foto).clone();
        self.cfg = trava(&self.s.cfg).clone();
        self.tarefa = trava(&self.s.tarefa).clone();
        self.atualizacao = trava(&self.s.atualizacao).clone();
        if self.foto.icone.as_deref() != self.icone.as_ref().map(|(c, _, _)| c.as_str()) {
            self.usar_icone_vi();
        }
        // O jogo abriu (`jogar`): o launcher fecha.
        if self.s.fechar.swap(false, Ordering::Relaxed) {
            // SAFETY: mensagem para a nossa janela.
            let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
        }
        // Atualização instalada: abre o launcher novo e fecha este.
        let reiniciar = trava(&self.s.reiniciar).take();
        if let Some((novo, versao)) = reiniciar {
            match std::process::Command::new(&novo).arg("--atualizado").arg(&versao).spawn() {
                Ok(_) => {
                    // SAFETY: mensagem para a nossa janela.
                    let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                }
                Err(e) => self.avisar(false, format!("A versão {versao} foi instalada, mas não abriu ({e}): abra o launcher de novo.")),
            }
        }
        let novos: Vec<(bool, String)> = trava(&self.s.avisos).drain(..).collect();
        for (ok, texto) in novos {
            self.avisar(ok, texto);
        }
        if let Some((ok, _, quando)) = &self.aviso
            && quando.elapsed() > Duration::from_secs(if *ok { 6 } else { 12 })
        {
            self.aviso = None;
        }
        let (w, h) = self.gfx.tamanho();
        self.mexer_brasas(dt, w, h);
        if self.pagina == Pagina::Log && self.log.quando.is_none_or(|q| q.elapsed() > Duration::from_secs(2)) {
            self.log = ler_logs(&self.cfg);
        }
        self.controle(agora)
    }

    fn aleatorio(&mut self) -> f32 {
        // xorshift64: só para as brasas.
        let mut x = self.semente;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.semente = x;
        (x >> 40) as f32 / (1u64 << 24) as f32
    }

    fn nova_brasa(&mut self, w: f32, h: f32, qualquer_altura: bool) -> Brasa {
        let x = self.aleatorio() * w;
        let y = if qualquer_altura { h * (0.25 + self.aleatorio() * 0.75) } else { h - telas::RODAPE + self.aleatorio() * 20.0 };
        let vx = (self.aleatorio() - 0.5) * 18.0;
        let vy = -(18.0 + self.aleatorio() * 42.0);
        let max = 5.0 + self.aleatorio() * 7.0;
        let raio = 1.0 + self.aleatorio() * 2.2;
        let cor = (self.aleatorio() * 3.0) as u8;
        let vida = if qualquer_altura { self.aleatorio() * max } else { 0.0 };
        Brasa { x, y, vx, vy, vida, max, raio, cor }
    }

    fn mexer_brasas(&mut self, dt: f32, w: f32, h: f32) {
        while self.brasas.len() < 42 {
            let b = self.nova_brasa(w, h, true);
            self.brasas.push(b);
        }
        let t = self.t0.elapsed().as_secs_f32();
        for i in 0..self.brasas.len() {
            let morta = {
                let b = &mut self.brasas[i];
                b.vida += dt;
                b.x += (b.vx + (t * 0.7 + i as f32).sin() * 8.0) * dt;
                b.y += b.vy * dt;
                b.vida > b.max || b.y < -20.0
            };
            if morta {
                self.brasas[i] = self.nova_brasa(w, h, false);
            }
        }
    }

    fn pintar(&mut self) {
        let capa = self.foto.capa.clone();
        self.gfx.usar_capa(capa.as_deref());
        if !self.gfx.comecar(telas::FUNDO) {
            return;
        }
        let (w, h) = self.gfx.tamanho();
        let t = self.t0.elapsed().as_secs_f32();
        let mut alvos = std::mem::take(&mut self.alvos);
        alvos.clear();
        {
            let d = telas::Dados {
                foto: &self.foto,
                cfg: &self.cfg,
                tarefa: self.tarefa.as_ref(),
                atualizacao: &self.atualizacao,
                pagina: self.pagina,
                t,
                log: &self.log,
                versao: env!("CARGO_PKG_VERSION"),
            };
            let mut p = telas::Pintor { g: &self.gfx, alvos: &mut alvos, mouse: self.mouse, foco: self.foco, teclado: self.teclado };
            telas::fundo(p.g, &d, w, h);
            telas::brasas(p.g, &self.brasas);
            match self.pagina {
                Pagina::Inicio => telas::inicio(&mut p, &d, w, h),
                Pagina::Graficos | Pagina::Desempenho | Pagina::Tela => telas::opcoes(&mut p, &d, w, h),
                Pagina::Instalacao => telas::instalacao(&mut p, &d, w, h),
                Pagina::Atualizacoes => telas::atualizacoes(&mut p, &d, w, h),
                Pagina::Log => telas::log(&mut p, &d, w, h),
            }
            telas::topo(&mut p, w);
            telas::abas(&mut p, &d, w, h);
            if let Some((ok, texto, quando)) = &self.aviso {
                let limite = if *ok { 6.0 } else { 12.0 };
                let alfa = ((limite - quando.elapsed().as_secs_f32()) / 0.4).clamp(0.0, 1.0);
                telas::aviso(p.g, w, h, *ok, texto, alfa);
            }
        }
        self.alvos = alvos;
        let n = self.alvos.iter().filter(|a| a.focavel).count();
        if n > 0 && self.foco >= n {
            self.foco = n - 1;
        }
        self.gfx.terminar();
    }

    fn alvo_em(&self, x: f32, y: f32) -> Option<&Alvo> {
        self.alvos.iter().rev().find(|a| a.r.contem(x, y))
    }

    fn sobre_alvo(&self) -> bool {
        self.mouse.is_some_and(|(x, y)| self.alvo_em(x, y).is_some())
    }

    /// O mouse andou (em pixels da janela); volta se é preciso armar o aviso de saída.
    fn mover(&mut self, px: f32, py: f32) -> bool {
        let p = (px / self.escala, py / self.escala);
        if self.mouse.is_some_and(|m| (m.0 - p.0).abs() + (m.1 - p.1).abs() > 2.0) {
            self.teclado = false;
        }
        self.mouse = Some(p);
        let armar = !self.seguindo;
        self.seguindo = true;
        armar
    }

    fn apertar(&mut self, px: f32, py: f32) {
        let (x, y) = (px / self.escala, py / self.escala);
        self.apertado = self.alvo_em(x, y).map(|a| a.acao.clone());
    }

    fn soltar_botao(&mut self, px: f32, py: f32) -> Option<Acao> {
        let (x, y) = (px / self.escala, py / self.escala);
        let apertado = self.apertado.take()?;
        (self.alvo_em(x, y).map(|a| &a.acao) == Some(&apertado)).then_some(apertado)
    }

    fn navegar(&mut self, t: Tecla) -> Option<Acao> {
        if matches!(t, Tecla::AbaSeguinte | Tecla::AbaAnterior) {
            let i = telas::ABAS.iter().position(|(p, _)| *p == self.pagina).unwrap_or(0) as i32;
            let n = telas::ABAS.len() as i32;
            let j = (i + if t == Tecla::AbaSeguinte { 1 } else { -1 }).rem_euclid(n);
            return Some(Acao::Aba(telas::ABAS[j as usize].0));
        }
        if t == Tecla::Voltar {
            return (self.pagina != Pagina::Inicio).then_some(Acao::Aba(Pagina::Inicio));
        }
        let focaveis: Vec<&Alvo> = self.alvos.iter().filter(|a| a.focavel).collect();
        let n = focaveis.len();
        if n == 0 {
            return None;
        }
        if !self.teclado {
            // A primeira tecla só mostra onde o foco está.
            self.teclado = true;
            self.foco = self.foco.min(n - 1);
            return None;
        }
        let atual = self.foco.min(n - 1);
        match t {
            Tecla::Cima | Tecla::Anterior => self.foco = (atual + n - 1) % n,
            Tecla::Baixo | Tecla::Proximo => self.foco = (atual + 1) % n,
            Tecla::Esquerda | Tecla::Direita => {
                let passo = if t == Tecla::Direita { 1 } else { -1 };
                if let Acao::Opcao { var, .. } = focaveis[atual].acao {
                    return Some(Acao::Opcao { var, passo });
                }
                self.foco = (atual as i32 + passo).rem_euclid(n as i32) as usize;
            }
            Tecla::Confirmar => return Some(focaveis[atual].acao.clone()),
            _ => {}
        }
        None
    }

    /// O controle de Xbox: direcional ou analógico esquerdo, A, B, LB/RB e START (jogar).
    fn controle(&mut self, agora: Instant) -> Vec<Tecla> {
        let mut estado = XINPUT_STATE::default();
        let mut achou = false;
        if let Some(slot) = self.pad.slot {
            // SAFETY: estrutura nossa.
            achou = unsafe { XInputGetState(slot, &mut estado) } == 0;
            if !achou {
                self.pad.slot = None;
            }
        }
        // Procurar controles desligados custa: no máximo a cada 2 s.
        if !achou && self.pad.procurado.is_none_or(|p| p.elapsed() > Duration::from_secs(2)) {
            self.pad.procurado = Some(agora);
            for slot in 0..4 {
                // SAFETY: idem.
                if unsafe { XInputGetState(slot, &mut estado) } == 0 {
                    self.pad.slot = Some(slot);
                    achou = true;
                    break;
                }
            }
        }
        if !achou {
            self.pad.botoes = 0;
            return Vec::new();
        }
        let g = estado.Gamepad;
        let mut botoes = g.wButtons.0;
        // O analógico esquerdo vale como direcional.
        const ZONA: i16 = 16_000;
        if g.sThumbLY > ZONA {
            botoes |= 0x0001;
        }
        if g.sThumbLY < -ZONA {
            botoes |= 0x0002;
        }
        if g.sThumbLX < -ZONA {
            botoes |= 0x0004;
        }
        if g.sThumbLX > ZONA {
            botoes |= 0x0008;
        }
        let novos = botoes & !self.pad.botoes;
        // Segurando para um lado, repete a cada 180 ms.
        let direcoes = botoes & 0x000F;
        let repete = direcoes != 0 && novos & 0x000F == 0 && self.pad.repetiu.elapsed() > Duration::from_millis(180);
        let mut teclas = Vec::new();
        let mapa: [(u16, Tecla); 9] = [
            (0x0001, Tecla::Cima),
            (0x0002, Tecla::Baixo),
            (0x0004, Tecla::Esquerda),
            (0x0008, Tecla::Direita),
            (0x1000, Tecla::Confirmar),
            (0x2000, Tecla::Voltar),
            (0x0100, Tecla::AbaAnterior),
            (0x0200, Tecla::AbaSeguinte),
            (0x0020, Tecla::Voltar),
        ];
        for (bit, t) in mapa {
            if novos & bit != 0 || (repete && direcoes & bit != 0 && bit & 0x000F != 0) {
                teclas.push(t);
            }
        }
        if novos & 0x000F != 0 || repete {
            self.pad.repetiu = agora;
        }
        // START no INÍCIO: o botão principal.
        if novos & 0x0010 != 0 && self.pagina == Pagina::Inicio {
            self.teclado = true;
            self.foco = 0;
            teclas.push(Tecla::Confirmar);
        }
        self.pad.botoes = botoes;
        teclas
    }

    fn executar(&mut self, acao: Acao) -> Option<Modal> {
        match acao {
            Acao::Aba(p) => {
                self.pagina = p;
                self.foco = 0;
                if p == Pagina::Log {
                    self.log.quando = None;
                }
            }
            Acao::Jogar => {
                if self.convidar_ao_preparo() {
                    return Some(Modal::Convite);
                }
                self.jogar();
            }
            // Pelas mensagens: a janela muda de estado fora do `App` emprestado.
            Acao::Minimizar => {
                // SAFETY: mensagem para a nossa janela.
                let _ = unsafe { PostMessageW(Some(self.hwnd), WM_SYSCOMMAND, WPARAM(SC_MINIMIZE as usize), LPARAM(0)) };
            }
            Acao::Fechar => {
                // SAFETY: idem.
                let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            Acao::EscolherJogo => return Some(Modal::Jogo),
            Acao::EscolherMotor => return Some(Modal::Motor),
            Acao::EscolherPasta(c) => return Some(Modal::Pasta(c)),
            Acao::EscolherCapa => return Some(Modal::Capa),
            Acao::CapaDoJogo => self.mudar_cfg(|c| c.capa.clear(), "Capa: a arte do seu jogo."),
            Acao::Abrir(caminho) => abrir(&caminho),
            Acao::BaixarNvidia => self.comecar_tarefa("nvidia"),
            Acao::Preparar => self.comecar_tarefa("preload"),
            Acao::Opcao { var, passo } => self.mudar_opcao(var, passo),
            Acao::Restaurar => {
                let _ = std::fs::remove_file(&self.cfg.menu_file);
                self.foto.linhas.clear();
                trava(&self.s.foto).linhas.clear();
                self.s.atualizar.store(true, Ordering::Relaxed);
                self.avisar(true, "Configurações de volta ao padrão.");
            }
            Acao::ProcurarAtualizacao => procurar_atualizacao(self.s.clone()),
            Acao::Atualizar => self.comecar_tarefa("atualizar"),
            Acao::AtualizarDeArquivo => return Some(Modal::Pacote),
            Acao::BaixarMotor => self.comecar_tarefa("motor"),
            Acao::PastasDoLauncher => return Some(Modal::Mover),
            Acao::CriarAtalhos => {
                let exe = std::env::current_exe().unwrap_or_default();
                let vi = self.foto.icone.as_deref().map(Path::new);
                match icone::criar_atalhos(&exe, vi) {
                    Ok(_) => {
                        let com = if vi.is_some() { "com o VI do seu jogo" } else { "com o ícone do launcher" };
                        self.avisar(true, format!("Atalhos criados na área de trabalho e no Menu Iniciar, {com}."));
                    }
                    Err(e) => self.avisar(false, format!("Atalhos: {e}")),
                }
                self.s.atualizar.store(true, Ordering::Relaxed);
            }
        }
        None
    }

    fn mudar_cfg(&mut self, f: impl FnOnce(&mut Launcher), ok: &str) {
        let resultado = {
            let mut cfg = trava(&self.s.cfg);
            f(&mut cfg);
            self.cfg = cfg.clone();
            cfg.save()
        };
        self.s.atualizar.store(true, Ordering::Relaxed);
        match resultado {
            Ok(()) => self.avisar(true, ok),
            Err(e) => self.avisar(false, e),
        }
    }

    fn mudar_opcao(&mut self, var: &'static str, passo: i32) {
        let Some(item) = settings::GROUPS.iter().flat_map(|g| g.items.iter()).find(|i| i.var == var) else { return };
        let arquivo = PathBuf::from(&self.cfg.menu_file);
        let linhas = settings::read(&arquivo);
        let atual = settings::saved(&linhas, var).unwrap_or(item.values[0].0);
        let i = item.values.iter().position(|(v, _)| *v == atual).unwrap_or(0) as i32;
        let n = item.values.len() as i32;
        let novo = item.values[(i + passo).rem_euclid(n) as usize].0;
        match settings::write(&arquivo, var, novo) {
            Ok(()) => {
                self.foto.linhas = settings::read(&arquivo);
                trava(&self.s.foto).linhas = self.foto.linhas.clone();
                self.s.atualizar.store(true, Ordering::Relaxed);
            }
            Err(e) => self.avisar(false, e),
        }
    }

    /// Abre o jogo e, com ele de pé, fecha o launcher: o jogo não depende dele (fica fora do job do preparo, e o SAVE
    /// AND RESTART do F1 reabre pelo próprio exe, com `--play`). Fica aberto se o jogo cair logo ao abrir (para mostrar
    /// o erro) ou se houver uma tarefa em andamento.
    fn jogar(&mut self) {
        self.avisar(true, "Abrindo o jogo…");
        jogar_agora(self.s.clone(), self.cfg.clone());
    }

    /// Se vale perguntar do preparo antes de jogar: há jogo e motor, nenhuma tarefa rodando, o preparo não foi feito
    /// com este motor e o usuário não disse "agora não" para ele.
    fn convidar_ao_preparo(&self) -> bool {
        trava(&self.s.tarefa).is_none()
            && self.foto.jogo.0
            && self.foto.motor.0
            && install::convidar_ao_preparo(self.foto.cache.0, Path::new(&self.cfg.cache_dir), Path::new(&self.cfg.engine))
    }

    /// "Sim" do convite: prepara (com o andamento na INSTALAÇÃO) e joga ao terminar.
    fn preparar_e_jogar(&mut self) {
        if trava(&self.s.tarefa).is_some() {
            self.avisar(false, "Espere a tarefa em andamento terminar.");
            return;
        }
        self.cumprir_pedido(Pedido { limpar: false, preparar: true });
    }

    /// "Agora não" do convite: lembra a recusa para este motor e joga.
    fn recusar_e_jogar(&mut self) {
        if let Err(e) = install::recusar_preparo(Path::new(&self.cfg.cache_dir), Path::new(&self.cfg.engine)) {
            self.avisar(false, format!("Não deu para lembrar a escolha ({e}): a pergunta pode voltar."));
        }
        self.jogar();
    }

    /// Cumpre o que se pede antes de jogar: abre a INSTALAÇÃO (o andamento do preparo aparece ali) e começa a tarefa
    /// (limpar e/ou preparar), que abre o jogo ao terminar bem.
    fn cumprir_pedido(&mut self, p: Pedido) {
        self.pagina = Pagina::Instalacao;
        self.foco = 0;
        *trava(&self.s.pedido) = Some(p);
        self.comecar_tarefa(if p.preparar { "preload" } else { "limpar" });
    }

    /// Atualiza de um zip baixado à mão: a tarefa "atualizar" confere a assinatura e instala como a online.
    fn atualizar_de_arquivo(&mut self, zip: PathBuf) {
        if trava(&self.s.tarefa).is_some() {
            self.avisar(false, "Espere a tarefa em andamento terminar.");
            return;
        }
        *trava(&self.s.pacote) = Some(zip);
        self.comecar_tarefa("atualizar");
    }

    fn comecar_tarefa(&mut self, nome: &'static str) {
        {
            let mut t = trava(&self.s.tarefa);
            if t.is_some() {
                drop(t);
                self.avisar(false, "Espere a tarefa em andamento terminar.");
                return;
            }
            let titulo = match nome {
                "nvidia" => "Baixando os arquivos oficiais da NVIDIA",
                "atualizar" => "Atualizando o AconteseNvidia",
                "motor" => "Baixando o motor do GitHub",
                "mover" => "Trazendo tudo para a pasta do launcher",
                "limpar" => "Limpando o cache de shaders",
                _ => "Preparando os shaders",
            };
            *t = Some(Tarefa { nome, titulo: titulo.to_owned(), texto: "começando…".to_owned(), ..Tarefa::default() });
        }
        self.s.atualizar.store(true, Ordering::Relaxed);
        let (s, cfg) = (self.s.clone(), self.cfg.clone());
        match nome {
            "nvidia" => std::thread::spawn(move || tarefa_nvidia(&s, &cfg)),
            "atualizar" => std::thread::spawn(move || tarefa_atualizar(&s, &cfg)),
            "motor" => std::thread::spawn(move || tarefa_motor(&s, &cfg)),
            "mover" => std::thread::spawn(move || tarefa_mover(&s, &cfg)),
            "limpar" => std::thread::spawn(move || tarefa_limpar(&s, &cfg)),
            _ => std::thread::spawn(move || tarefa_preparar(&s, &cfg)),
        };
    }
}

/// Abre o jogo numa thread; o aviso do resultado vai para a tela e, com o jogo de pé e sem tarefa rodando, o launcher fecha.
fn jogar_agora(s: Arc<Comum>, cfg: Launcher) {
    std::thread::spawn(move || {
        let aviso = match launch::play(&cfg) {
            Ok(t) => {
                std::thread::sleep(Duration::from_secs(3));
                if !launch::game_running() {
                    (false, "O jogo fechou logo ao abrir: veja o LOG.".to_owned())
                } else if trava(&s.tarefa).is_some() {
                    (true, format!("Jogo aberto: {t}. O launcher fica aberto até a tarefa em andamento terminar."))
                } else {
                    s.fechar.store(true, Ordering::Relaxed);
                    (true, format!("Jogo aberto: {t}"))
                }
            }
            Err(e) => (false, e),
        };
        trava(&s.avisos).push(aviso);
        s.atualizar.store(true, Ordering::Relaxed);
    });
}

/// O F1 fecha o jogo e reabre o launcher: espera o `victory.exe` sair (até 30 s) antes de mexer no cache.
fn esperar_jogo_fechar() -> Result<(), String> {
    let inicio = Instant::now();
    while launch::game_running() {
        if inicio.elapsed() > Duration::from_secs(30) {
            return Err("o jogo (victory.exe) ainda está aberto: feche-o e tente de novo".to_owned());
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(())
}

/// `VICTORY_CLEAR_SHADERS=1` do F1 sem preparo: limpa o cache de shaders (`install::limpar_shaders`) e abre o jogo.
fn tarefa_limpar(s: &Arc<Comum>, cfg: &Launcher) {
    let pedido = trava(&s.pedido).take();
    match esperar_jogo_fechar().and_then(|()| install::limpar_shaders(Path::new(&cfg.cache_dir))) {
        Ok(bytes) => {
            terminar_tarefa(s, true, format!("Cache de shaders limpo: {:.0} MB liberados.", bytes as f64 / 1e6));
            if pedido.is_some() {
                trava(&s.avisos).push((true, "Abrindo o jogo…".to_owned()));
                jogar_agora(s.clone(), cfg.clone());
            }
        }
        Err(e) => terminar_tarefa(s, false, format!("Limpar o cache: {e}")),
    }
}

fn abrir(caminho: &str) {
    let _ = std::process::Command::new("explorer").arg(caminho).spawn();
}

fn terminar_tarefa(s: &Comum, ok: bool, texto: String) {
    *trava(&s.tarefa) = None;
    trava(&s.avisos).push((ok, texto));
    s.atualizar.store(true, Ordering::Relaxed);
}

/// Procura versão nova nas Releases do GitHub, numa thread.
fn procurar_atualizacao(s: Arc<Comum>) {
    {
        let mut a = trava(&s.atualizacao);
        if a.procurando {
            return;
        }
        a.procurando = true;
        a.erro = None;
    }
    std::thread::spawn(move || {
        let resultado = atualizar::procurar();
        let mut a = trava(&s.atualizacao);
        a.procurando = false;
        a.conferido = true;
        match resultado {
            Ok(nova) => a.nova = nova,
            Err(e) => a.erro = Some(e),
        }
    });
}

/// Baixa, confere e instala a versão nova (o motor vai para onde o launcher o usa); o tick reabre o launcher novo.
fn tarefa_atualizar(s: &Comum, cfg: &Launcher) {
    if let Some(zip) = trava(&s.pacote).take() {
        let inicio = Instant::now();
        let resultado = atualizar::instalar_de_arquivo(&zip, Path::new(&cfg.engine), &mut |feito, total, texto| {
            if let Some(t) = trava(&s.tarefa).as_mut() {
                t.texto = texto.to_owned();
                t.fracao = (total > 0).then(|| (feito as f32 / total as f32).min(1.0));
                t.segundos = inicio.elapsed().as_secs();
            }
        });
        match resultado {
            Ok((novo, tag)) => {
                terminar_tarefa(s, true, format!("Versão {tag} instalada do arquivo. Reabrindo…"));
                *trava(&s.reiniciar) = Some((novo, tag));
            }
            Err(e) => terminar_tarefa(s, false, format!("Atualização pelo arquivo: {e}")),
        }
        return;
    }
    let Some(versao) = trava(&s.atualizacao).nova.clone() else {
        terminar_tarefa(s, false, "Nenhuma versão nova para instalar.".to_owned());
        return;
    };
    let inicio = Instant::now();
    let resultado = atualizar::instalar(&versao, Path::new(&cfg.engine), &mut |feito, total, texto| {
        if let Some(t) = trava(&s.tarefa).as_mut() {
            t.texto = texto.to_owned();
            t.fracao = (total > 0).then(|| (feito as f32 / total as f32).min(1.0));
            t.segundos = inicio.elapsed().as_secs();
        }
    });
    match resultado {
        Ok(novo) => {
            // A tarefa termina antes de pedir o reinício: fechar não pergunta nada.
            terminar_tarefa(s, true, format!("Versão {} instalada. Reabrindo…", versao.tag));
            *trava(&s.reiniciar) = Some((novo, versao.tag));
        }
        Err(e) => terminar_tarefa(s, false, format!("Atualização: {e}")),
    }
}

/// Baixa o motor da última Release do GitHub, conferido pela assinatura, para onde o launcher o procura.
fn tarefa_motor(s: &Comum, cfg: &Launcher) {
    let inicio = Instant::now();
    let destino = PathBuf::from(&cfg.engine);
    let resultado = atualizar::baixar_motor(&destino, &mut |feito, total, texto| {
        if let Some(t) = trava(&s.tarefa).as_mut() {
            t.texto = texto.to_owned();
            t.fracao = (total > 0).then(|| (feito as f32 / total as f32).min(1.0));
            t.segundos = inicio.elapsed().as_secs();
        }
    });
    match resultado {
        Ok(tag) => terminar_tarefa(s, true, format!("Motor da {tag} instalado em {} (assinatura conferida).", destino.display())),
        Err(e) => terminar_tarefa(s, false, format!("Motor: {e}")),
    }
}

/// TUDO NA PASTA DO LAUNCHER: move os dados, o cache, a NVIDIA e as configurações do F1 para a pasta do launcher
/// (`mover`) e passa a usá-los de lá; o motor volta a ser o `engine\victory.exe` dela, se existe. O que não deu para
/// mover continua sendo usado de onde está: nada some de vista.
fn tarefa_mover(s: &Comum, cfg: &Launcher) {
    if launch::game_running() {
        terminar_tarefa(s, false, "Feche o jogo antes de mover os arquivos.".to_owned());
        return;
    }
    let inicio = Instant::now();
    let mut erros = Vec::new();
    for (i, (nome, de, para, arquivo)) in mudancas(cfg).into_iter().enumerate() {
        if let Some(t) = trava(&s.tarefa).as_mut() {
            t.texto = format!("{nome}…");
            t.fracao = None;
            t.segundos = inicio.elapsed().as_secs();
        }
        let resultado = if arquivo {
            mover::mover_arquivo(&de, &para)
        } else {
            mover::mover_pasta(&de, &para, &mut |feitos, total| {
                if let Some(t) = trava(&s.tarefa).as_mut() {
                    t.texto = format!("{nome}: {} de {}", tamanho(feitos), tamanho(total));
                    t.fracao = (total > 0).then(|| feitos as f32 / total as f32);
                    t.segundos = inicio.elapsed().as_secs();
                }
            })
        };
        match resultado {
            Ok(()) => {
                if !config::mesmo_caminho(&de, &para) {
                    mover::limpar_vazias(&de);
                }
                // Só o que mudou; o resto da configuração (o jogo, a capa) fica como está agora.
                let novo = para.to_string_lossy().into_owned();
                let mut c = trava(&s.cfg);
                match i {
                    0 => c.data_dir = novo,
                    1 => c.cache_dir = novo,
                    2 => c.nvidia_dir = novo,
                    _ => c.menu_file = novo,
                }
            }
            Err(e) => erros.push(format!("{nome}: {e}")),
        }
    }
    let gravou = {
        let mut c = trava(&s.cfg);
        let nosso = config::exe_dir().join("engine").join("victory.exe");
        if nosso.is_file() {
            c.engine = nosso.to_string_lossy().into_owned();
        }
        c.save()
    };
    match (erros.is_empty(), gravou) {
        (true, Ok(())) => terminar_tarefa(s, true, format!("Tudo na pasta do launcher: {}.", config::nossa().display())),
        (_, Err(e)) => terminar_tarefa(s, false, format!("Os arquivos foram movidos, mas a configuração não foi gravada: {e}")),
        (false, Ok(())) => terminar_tarefa(s, false, format!("Movido o que deu; o resto continua onde estava. {}", erros.join(" · "))),
    }
}

/// Baixa os arquivos oficiais da NVIDIA (`install::nvidia_download`).
fn tarefa_nvidia(s: &Comum, cfg: &Launcher) {
    let inicio = Instant::now();
    let resultado = install::nvidia_download(Path::new(&cfg.nvidia_dir), &mut |feito, total, texto| {
        if let Some(t) = trava(&s.tarefa).as_mut() {
            t.texto = texto.to_owned();
            t.fracao = (total > 0).then(|| feito as f32 / total as f32);
            t.segundos = inicio.elapsed().as_secs();
        }
    });
    match resultado {
        Ok(t) => terminar_tarefa(s, true, t),
        Err(e) => terminar_tarefa(s, false, format!("Download da NVIDIA: {e}")),
    }
}

/// Prepara os shaders (`install::preload`) e anota no cache quando termina. Com um pedido (do F1 ou do convite), antes
/// espera o jogo fechar e limpa o cache se pedido, e depois de preparar bem abre o jogo; falhando, o jogo não abre e o
/// erro fica na tela.
fn tarefa_preparar(s: &Arc<Comum>, cfg: &Launcher) {
    let pedido = trava(&s.pedido).take();
    if let Some(p) = pedido {
        let antes = esperar_jogo_fechar().and_then(|()| {
            if p.limpar {
                if let Some(t) = trava(&s.tarefa).as_mut() {
                    t.texto = "limpando o cache de shaders…".to_owned();
                }
                install::limpar_shaders(Path::new(&cfg.cache_dir)).map(|_| ())
            } else {
                Ok(())
            }
        });
        if let Err(e) = antes {
            terminar_tarefa(s, false, format!("Antes do preparo: {e}"));
            return;
        }
    }
    let plan = launch::plan(cfg);
    let logs = Path::new(&cfg.data_dir).join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let _ = std::fs::create_dir_all(&cfg.cache_dir);
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let (engine, cache) = (Path::new(&cfg.engine), Path::new(&cfg.cache_dir));
    let inicio_d3d12 = Instant::now();
    if let Err(e) = install::ensure_d3d12(engine, &mut |feito, total, texto| {
        if let Some(t) = trava(&s.tarefa).as_mut() {
            t.titulo = "Windows 10 · DirectX 12 Agility SDK (Microsoft)".to_owned();
            t.texto = texto.to_owned();
            t.fracao = (total > 0).then(|| feito as f32 / total as f32);
            t.segundos = inicio_d3d12.elapsed().as_secs();
        }
    }) {
        terminar_tarefa(s, false, format!("DirectX 12 (Windows 10): {e}"));
        return;
    }
    let resultado = if launch::game_running() {
        Err("o motor já está aberto (o jogo ou outro preparo): feche e tente de novo".to_owned())
    } else {
        install::preload(&plan.vars, engine, &cfg.game_dir, cache, logs.join(format!("preload-{stamp}.log")), &mut |p, no_cache, tempo| {
            if let Some(t) = trava(&s.tarefa).as_mut() {
                *t = andamento(p, no_cache, tempo);
            }
        })
    };
    match resultado {
        Ok((p, no_cache, tempo)) => {
            let (shaders, nao) = p.shaders.unwrap_or((no_cache, 0));
            let pipelines = p.pipelines.unwrap_or(0);
            let mut t = format!("Shaders preparados em {}: {} shaders", telas::duracao(tempo.as_secs()), install::milhar(shaders));
            if nao > 0 {
                t += &format!(" ({} o motor ainda não traduz)", install::milhar(nao));
            }
            if pipelines == 0 {
                t += ". Depois da primeira partida, prepare de novo: o jogo anota as pipelines que usa e o preparo as monta antes.";
            } else {
                t += &format!(" e {} pipelines montadas.", install::milhar(pipelines));
            }
            if let Err(e) = install::marcar_preparo(cache, engine, shaders, nao, pipelines) {
                t += &format!(" (não deu para anotar o preparo no cache: {e})");
            }
            terminar_tarefa(s, true, t);
            if pedido.is_some() {
                trava(&s.avisos).push((true, "Preparo pronto. Abrindo o jogo…".to_owned()));
                jogar_agora(s.clone(), cfg.clone());
            }
        }
        Err(e) => terminar_tarefa(s, false, format!("Shaders: {e}")),
    }
}

/// O andamento do preparo como a tela mostra: etapa, contagem, GB lidos, porcentagem e quanto falta.
fn andamento(p: &install::Preparo, no_cache: u64, tempo: Duration) -> Tarefa {
    let de = |feitos: u64, total: u64| format!("{} de {} pipelines", install::milhar(feitos), install::milhar(total));
    let (titulo, texto) = match p.fase {
        2 => (
            "Etapa 2 de 3 · montando as pipelines anotadas pelas partidas",
            if p.total == 0 { "nenhuma anotada ainda: a primeira partida anota".to_owned() } else { de(p.feitos, p.total) },
        ),
        3 => (
            "Etapa 3 de 3 · guardando na biblioteca de pipelines",
            if p.total == 0 { "nada para guardar ainda".to_owned() } else { de(p.feitos, p.total) },
        ),
        _ => {
            let shaders = format!("{} shaders no cache", install::milhar(p.feitos.max(no_cache)));
            let texto = if p.a_ler > 0 {
                format!("{shaders} · {} de {} lidos da pasta do jogo", gb(p.lidos.min(p.a_ler)), gb(p.a_ler))
            } else {
                format!("{shaders} · medindo a pasta do jogo…")
            };
            ("Etapa 1 de 3 · traduzindo os shaders do jogo", texto)
        }
    };
    Tarefa {
        nome: "preload",
        titulo: titulo.to_owned(),
        texto,
        fracao: p.fracao().map(|f| f as f32),
        segundos: tempo.as_secs(),
        resta: p.resta,
    }
}

/// 31.987.654.321 bytes → "29,8 GB" (em GiB, como o Explorador do Windows mostra).
fn gb(bytes: u64) -> String {
    format!("{:.1} GB", bytes as f64 / 1_073_741_824.0).replace('.', ",")
}

/// A vigia: a cada 3 s (ou quando pedem), confere jogo, motor, NVIDIA, cache, processos e as configurações.
fn vigiar(s: Arc<Comum>) {
    std::thread::spawn(move || {
        // COM nesta thread: o ícone VI é feito com o WIC.
        // SAFETY: iniciado uma vez, na thread que usa.
        let _ = unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED) };
        let placa = placa_de_video();
        let mut ultima: Option<Instant> = None;
        loop {
            if s.atualizar.swap(false, Ordering::Relaxed) || ultima.is_none_or(|u| u.elapsed() >= Duration::from_secs(3)) {
                let cfg = trava(&s.cfg).clone();
                // Os `.velho` de uma atualização: o launcher velho já fechou quando este roda de novo.
                atualizar::limpar_restos(Path::new(&cfg.engine));
                let ocupado = trava(&s.tarefa).as_ref().map(|t| t.nome);
                let foto = fotografar(&cfg, ocupado, placa.clone());
                *trava(&s.foto) = foto;
                ultima = Some(Instant::now());
            }
            std::thread::sleep(Duration::from_millis(150));
        }
    });
}

fn fotografar(cfg: &Launcher, ocupado: Option<&str>, placa: Option<String>) -> Foto {
    let plan = launch::plan(cfg);
    let jogo = cfg.game_exe();
    let motor = Path::new(&cfg.engine);
    let jogo_nome = jogo.is_file().then(|| nome_do_jogo(Path::new(&cfg.game_dir))).flatten();
    Foto {
        jogo: if jogo.is_file() {
            (true, jogo_nome.clone().unwrap_or_else(|| "jogo encontrado".to_owned()))
        } else {
            (false, format!("falta {}", jogo.display()))
        },
        motor: if motor.is_file() { (true, motor.display().to_string()) } else { (false, format!("falta {}", motor.display())) },
        nvidia: match &plan.nvidia {
            Ok(()) => (true, "DLSS e geração de quadros oficiais da NVIDIA (assinados)".to_owned()),
            Err(e) => (false, e.clone()),
        },
        cache: if ocupado == Some("preload") {
            (false, "preparando agora…".to_owned())
        } else {
            install::estado_cache(Path::new(&cfg.cache_dir), motor)
        },
        rodando: launch::game_running(),
        resumo: plan.summary,
        notas: plan.notes,
        linhas: settings::read(Path::new(&cfg.menu_file)),
        jogo_nome,
        placa,
        capa: escolher_capa(cfg),
        icone: icone::do_jogo(&cfg.game_dir).map(|p| p.to_string_lossy().into_owned()),
        atalho: icone::tem_atalho(),
        codigo: Some(config::exe_dir().join("codigo-fonte")).filter(|p| p.is_dir()).map(|p| p.to_string_lossy().into_owned()),
    }
}

/// "Grand Theft Auto VI 1.0.2.1", do `MicrosoftGame.Config` da cópia do usuário.
fn nome_do_jogo(pasta: &Path) -> Option<String> {
    let texto = std::fs::read_to_string(pasta.join("MicrosoftGame.Config")).ok()?;
    let atributo = |depois: &str, nome: &str| -> Option<String> {
        let resto = &texto[texto.find(depois)?..];
        let i = resto.find(&format!("{nome}=\""))? + nome.len() + 2;
        let fim = resto[i..].find('"')?;
        Some(resto[i..i + fim].to_owned())
    };
    let nome = atributo("<ShellVisuals", "DefaultDisplayName")?;
    match atributo("<Identity", "Version") {
        Some(v) => Some(format!("{nome} {v}")),
        None => Some(nome),
    }
}

/// A capa: a imagem que o usuário escolheu, ou a arte da cópia dele (`xbs_splash.png`, do pacote do Xbox).
fn escolher_capa(cfg: &Launcher) -> Option<String> {
    if !cfg.capa.is_empty() && Path::new(&cfg.capa).is_file() {
        return Some(cfg.capa.clone());
    }
    let arte = Path::new(&cfg.game_dir).join("xbs_splash.png");
    (!cfg.game_dir.is_empty() && arte.is_file()).then(|| arte.to_string_lossy().into_owned())
}

/// O nome da placa de vídeo com mais VRAM (a que o jogo usa).
fn placa_de_video() -> Option<String> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    // SAFETY: só consulta as placas pelo DXGI.
    unsafe {
        let fabrica: IDXGIFactory1 = CreateDXGIFactory1().ok()?;
        let mut melhor: Option<(usize, String)> = None;
        let mut i = 0;
        while let Ok(placa) = fabrica.EnumAdapters1(i) {
            i += 1;
            let Ok(d) = placa.GetDesc1() else { continue };
            // 2 = DXGI_ADAPTER_FLAG_SOFTWARE (o renderizador de software do Windows).
            if d.Flags & 2 != 0 {
                continue;
            }
            let fim = d.Description.iter().position(|&c| c == 0).unwrap_or(d.Description.len());
            let nome = String::from_utf16_lossy(&d.Description[..fim]).trim().to_owned();
            if melhor.as_ref().is_none_or(|(v, _)| d.DedicatedVideoMemory > *v) {
                melhor = Some((d.DedicatedVideoMemory, nome));
            }
        }
        melhor.map(|(_, n)| n)
    }
}

fn tamanho(n: u64) -> String {
    match n {
        0..1024 => format!("{n} B"),
        1024..1_048_576 => format!("{} KB", n / 1024),
        _ => format!("{:.1} MB", n as f64 / 1_048_576.0).replace('.', ","),
    }
}

fn idade(t: SystemTime) -> String {
    let s = t.elapsed().map_or(0, |d| d.as_secs());
    match s {
        0..60 => "agora há pouco".to_owned(),
        60..3600 => format!("há {} min", s / 60),
        3600..86_400 => format!("há {} h", s / 3600),
        _ => format!("há {} dias", s / 86_400),
    }
}

/// Tira os códigos de cor do terminal (`ESC [ ... letra`) que o motor põe no log.
fn sem_cores(linha: &str) -> String {
    let mut out = String::with_capacity(linha.len());
    let mut chars = linha.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' && chars.peek() == Some(&'[') {
            chars.next();
            for d in chars.by_ref() {
                if d.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Os últimos logs da pasta `logs` dos dados e o fim do mais recente que não está vazio.
fn ler_logs(cfg: &Launcher) -> LogView {
    let pasta = Path::new(&cfg.data_dir).join("logs");
    let mut arquivos: Vec<(SystemTime, PathBuf, u64)> = std::fs::read_dir(&pasta)
        .map(|d| {
            d.flatten()
                .filter_map(|e| {
                    let m = e.metadata().ok()?;
                    m.is_file().then(|| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), e.path(), m.len()))
                })
                .collect()
        })
        .unwrap_or_default();
    arquivos.sort_by_key(|a| std::cmp::Reverse(a.0));
    let lista = arquivos
        .iter()
        .take(16)
        .map(|(t, p, n)| {
            let nome = p.file_name().map_or(String::new(), |f| f.to_string_lossy().into_owned());
            (nome, p.to_string_lossy().into_owned(), format!("{} · {}", tamanho(*n), idade(*t)))
        })
        .collect();
    let cauda = arquivos
        .iter()
        .find(|(_, _, n)| *n > 0)
        .map(|(_, p, n)| {
            use std::io::{Read, Seek, SeekFrom};
            let mut texto = Vec::new();
            if let Ok(mut f) = std::fs::File::open(p) {
                let _ = f.seek(SeekFrom::Start(n.saturating_sub(48 * 1024)));
                let _ = f.read_to_end(&mut texto);
            }
            let texto = String::from_utf8_lossy(&texto);
            let linhas: Vec<String> = texto.lines().map(|l| sem_cores(l).chars().take(240).collect()).collect();
            let inicio = linhas.len().saturating_sub(80);
            let nome = p.file_name().map_or(String::new(), |f| f.to_string_lossy().into_owned());
            (nome, linhas[inicio..].to_vec())
        })
        .unwrap_or_else(|| ("—".to_owned(), Vec::new()));
    LogView { pasta: pasta.to_string_lossy().into_owned(), lista, cauda, quando: Some(Instant::now()) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn tira_as_cores_do_log() {
        let linha = "\u{1b}[2m2026-11-28\u{1b}[0m \u{1b}[33m WARN\u{1b}[0m streamline";
        assert_eq!(super::sem_cores(linha), "2026-11-28  WARN streamline");
    }

    #[test]
    fn pedido_do_f1() {
        use super::Pedido;
        assert_eq!(Pedido::de(false, false), None, "sem pedido, o --play é o de sempre");
        assert_eq!(Pedido::de(true, false), Some(Pedido { limpar: false, preparar: true }));
        assert_eq!(Pedido::de(false, true), Some(Pedido { limpar: true, preparar: false }));
        assert_eq!(Pedido::de(true, true), Some(Pedido { limpar: true, preparar: true }));
    }

    /// As opções do DLSS do launcher cobrem o que o F1 do motor e o `launch::plan` aceitam.
    #[test]
    fn dlss_do_launcher_tem_ultra_e_automatico() {
        let item = |var| crate::settings::GROUPS.iter().flat_map(|g| g.items.iter()).find(|i| i.var == var).unwrap();
        let modos = item("VICTORY_MENU_DLSS").values;
        assert_eq!(modos[0], ("performance", "DESEMPENHO"));
        assert!(!modos.iter().any(|(x, _)| *x == "ultraperformance"));
        assert!(item("VICTORY_DLSS_PRESET").values.iter().any(|(v, _)| *v == "auto"));
    }

    #[test]
    fn duracao_legivel() {
        assert_eq!(super::telas::duracao(45), "45 s");
        assert_eq!(super::telas::duracao(845), "14 min 05 s");
        assert_eq!(super::telas::duracao(3_720), "1 h 02 min");
    }
}
