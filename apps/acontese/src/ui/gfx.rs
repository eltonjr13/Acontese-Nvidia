//! O desenho da janela: Direct2D (formas, gradientes e a capa), DirectWrite (texto) e WIC (a capa em PNG ou JPG). As
//! medidas são DIPs, pixels a 96 DPI: o Direct2D escala para a tela.

use std::cell::RefCell;
use std::collections::HashMap;

use windows::Win32::Foundation::{GENERIC_READ, HWND, RECT};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D_SIZE_U, D2D1_COLOR_F, D2D1_GRADIENT_STOP};
use windows::Win32::Graphics::Direct2D::{
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_EXTEND_MODE_CLAMP, D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_GAMMA_2_2, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES, D2D1_PRESENT_OPTIONS_NONE, D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES,
    D2D1_RENDER_TARGET_PROPERTIES, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateFactory, ID2D1Bitmap,
    ID2D1Factory, ID2D1HwndRenderTarget, ID2D1LinearGradientBrush, ID2D1RadialGradientBrush, ID2D1SolidColorBrush,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT,
    DWRITE_PARAGRAPH_ALIGNMENT_NEAR, DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
    DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_WORD_WRAPPING_NO_WRAP, DWRITE_WORD_WRAPPING_WRAP, DWriteCreateFactory,
    IDWriteFactory, IDWriteInlineObject, IDWriteTextFormat, IDWriteTextLayout, IDWriteTextLayout1,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows::core::{HRESULT, HSTRING, Interface, w};
use windows_numerics::{Matrix3x2, Vector2};

/// `D2DERR_RECREATE_TARGET`: a placa foi trocada ou o driver reiniciou; tudo que é da placa é refeito.
const RECRIAR: HRESULT = HRESULT(0x8899_000C_u32 as i32);

/// Uma cor RGBA, de 0 a 1 (alfa direto, não pré-multiplicado).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cor(pub f32, pub f32, pub f32, pub f32);

impl Cor {
    pub const fn hex(rgb: u32) -> Self {
        Cor(((rgb >> 16) & 0xff) as f32 / 255.0, ((rgb >> 8) & 0xff) as f32 / 255.0, (rgb & 0xff) as f32 / 255.0, 1.0)
    }
    pub const fn a(self, alfa: f32) -> Self {
        Cor(self.0, self.1, self.2, alfa)
    }
    fn d2d(self) -> D2D1_COLOR_F {
        D2D1_COLOR_F { r: self.0, g: self.1, b: self.2, a: self.3 }
    }
}

/// Um retângulo em DIPs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ret {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Ret {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Ret { x, y, w, h }
    }
    pub fn contem(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.x + self.w && py >= self.y && py < self.y + self.h
    }
    pub fn direita(&self) -> f32 {
        self.x + self.w
    }
    pub fn baixo(&self) -> f32 {
        self.y + self.h
    }
    pub fn expandir(&self, d: f32) -> Ret {
        Ret::new(self.x - d, self.y - d, self.w + 2.0 * d, self.h + 2.0 * d)
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

/// Os tipos de letra da tela.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Estilo {
    Logo,
    LogoSub,
    Grande,
    Titulo,
    Aba,
    Botao,
    Corpo,
    Forte,
    FortePequeno,
    Pequeno,
    Mono,
    Porcento,
}

impl Estilo {
    /// Família, tamanho, peso, largura (4 semicondensada, 5 normal) e espaço entre as letras.
    fn spec(self) -> (&'static str, f32, i32, i32, f32) {
        match self {
            Estilo::Logo => ("Bahnschrift", 62.0, 700, 4, 3.0),
            Estilo::LogoSub => ("Bahnschrift", 15.0, 600, 5, 8.0),
            Estilo::Grande => ("Bahnschrift", 25.0, 700, 4, 5.0),
            Estilo::Titulo => ("Bahnschrift", 30.0, 700, 4, 3.0),
            Estilo::Aba => ("Bahnschrift", 13.0, 600, 5, 2.2),
            Estilo::Botao => ("Bahnschrift", 12.5, 600, 5, 1.8),
            Estilo::Corpo => ("Segoe UI", 13.5, 400, 5, 0.0),
            Estilo::Forte => ("Bahnschrift", 14.0, 600, 5, 1.0),
            Estilo::FortePequeno => ("Bahnschrift", 12.5, 600, 4, 0.3),
            Estilo::Pequeno => ("Segoe UI", 12.0, 400, 5, 0.0),
            Estilo::Mono => ("Consolas", 12.0, 400, 5, 0.0),
            Estilo::Porcento => ("Bahnschrift", 22.0, 700, 4, 0.5),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Alinha {
    Esq,
    Centro,
    Dir,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct Chave {
    texto: String,
    estilo: Estilo,
    largura: u32,
    alinha: Alinha,
    quebra: bool,
}

pub struct Gfx {
    d2d: ID2D1Factory,
    dw: IDWriteFactory,
    wic: Option<IWICImagingFactory>,
    hwnd: HWND,
    dpi: f32,
    alvo: Option<ID2D1HwndRenderTarget>,
    solido: Option<ID2D1SolidColorBrush>,
    gradientes: RefCell<HashMap<&'static str, ID2D1LinearGradientBrush>>,
    brilhos: RefCell<HashMap<&'static str, ID2D1RadialGradientBrush>>,
    formatos: RefCell<HashMap<Estilo, IDWriteTextFormat>>,
    reticencias: RefCell<HashMap<Estilo, IDWriteInlineObject>>,
    layouts: RefCell<HashMap<Chave, (IDWriteTextLayout, u64)>>,
    quadro: u64,
    capa: Option<ID2D1Bitmap>,
    capa_de: String,
    capa_falhou: String,
}

fn medidas(l: &IDWriteTextLayout) -> (f32, f32) {
    let mut m = DWRITE_TEXT_METRICS::default();
    // SAFETY: estrutura nossa, preenchida pelo layout.
    let _ = unsafe { l.GetMetrics(&mut m) };
    (m.width, m.height)
}

impl Gfx {
    pub fn new(hwnd: HWND) -> windows::core::Result<Self> {
        // SAFETY: as fábricas do Direct2D, do DirectWrite e do WIC (COM já iniciado nesta thread).
        unsafe {
            let d2d: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let wic = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok();
            Ok(Self {
                d2d,
                dw,
                wic,
                hwnd,
                dpi: 96.0,
                alvo: None,
                solido: None,
                gradientes: RefCell::default(),
                brilhos: RefCell::default(),
                formatos: RefCell::default(),
                reticencias: RefCell::default(),
                layouts: RefCell::default(),
                quadro: 0,
                capa: None,
                capa_de: String::new(),
                capa_falhou: String::new(),
            })
        }
    }

    pub fn set_dpi(&mut self, dpi: f32) {
        self.dpi = dpi;
        if let Some(a) = &self.alvo {
            // SAFETY: muda só a escala de DIPs para pixels.
            unsafe { a.SetDpi(dpi, dpi) };
        }
    }

    pub fn redimensionar(&mut self, largura: u32, altura: u32) {
        let Some(a) = &self.alvo else { return };
        // SAFETY: o tamanho novo da área da janela, em pixels.
        if unsafe { a.Resize(&D2D_SIZE_U { width: largura.max(1), height: altura.max(1) }) }.is_err() {
            self.descartar();
        }
    }

    fn criar(&mut self) -> bool {
        if self.alvo.is_some() {
            return true;
        }
        let mut rc = RECT::default();
        // SAFETY: a janela é nossa e vive enquanto o Gfx viver; as estruturas são nossas.
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut rc);
            let props = D2D1_RENDER_TARGET_PROPERTIES::default();
            let janela = D2D1_HWND_RENDER_TARGET_PROPERTIES {
                hwnd: self.hwnd,
                pixelSize: D2D_SIZE_U { width: (rc.right - rc.left).max(1) as u32, height: (rc.bottom - rc.top).max(1) as u32 },
                presentOptions: D2D1_PRESENT_OPTIONS_NONE,
            };
            let Ok(alvo) = self.d2d.CreateHwndRenderTarget(&props, &janela) else { return false };
            alvo.SetDpi(self.dpi, self.dpi);
            alvo.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            self.solido = alvo.CreateSolidColorBrush(&Cor(1.0, 1.0, 1.0, 1.0).d2d(), None).ok();
            self.alvo = Some(alvo);
        }
        true
    }

    /// Larga tudo o que é da placa (o alvo, os pincéis e a capa); o próximo quadro refaz.
    fn descartar(&mut self) {
        self.alvo = None;
        self.solido = None;
        self.gradientes.borrow_mut().clear();
        self.brilhos.borrow_mut().clear();
        self.capa = None;
        self.capa_de.clear();
    }

    /// Começa um quadro; `false` se não há onde desenhar.
    pub fn comecar(&mut self, fundo: Cor) -> bool {
        if !self.criar() {
            return false;
        }
        self.quadro += 1;
        if let Some(a) = &self.alvo {
            // SAFETY: começa o desenho no alvo da janela.
            unsafe {
                a.BeginDraw();
                a.SetTransform(&Matrix3x2::identity());
                a.Clear(Some(&fundo.d2d()));
            }
        }
        true
    }

    pub fn terminar(&mut self) {
        let Some(a) = &self.alvo else { return };
        // SAFETY: fecha o desenho começado em `comecar`.
        if let Err(e) = unsafe { a.EndDraw(None, None) }
            && e.code() == RECRIAR
        {
            self.descartar();
        }
        // Textos sem uso há uns 2 s saem do cache.
        let q = self.quadro;
        self.layouts.borrow_mut().retain(|_, (_, usado)| q.saturating_sub(*usado) < 120);
    }

    /// O tamanho da área de desenho, em DIPs.
    pub fn tamanho(&self) -> (f32, f32) {
        self.alvo.as_ref().map_or((1280.0, 760.0), |a| {
            // SAFETY: só lê o tamanho.
            let s = unsafe { a.GetSize() };
            (s.width, s.height)
        })
    }

    pub fn retangulo(&self, r: Ret, cor: Cor) {
        let (Some(a), Some(b)) = (&self.alvo, &self.solido) else { return };
        // SAFETY: desenho no alvo aberto, com o pincel dele.
        unsafe {
            b.SetColor(&cor.d2d());
            a.FillRectangle(&r.d2d(), b);
        }
    }

    pub fn arredondado(&self, r: Ret, raio: f32, cor: Cor) {
        let (Some(a), Some(b)) = (&self.alvo, &self.solido) else { return };
        // SAFETY: idem.
        unsafe {
            b.SetColor(&cor.d2d());
            a.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: raio, radiusY: raio }, b);
        }
    }

    pub fn contorno(&self, r: Ret, raio: f32, cor: Cor, largura: f32) {
        let (Some(a), Some(b)) = (&self.alvo, &self.solido) else { return };
        let r = Ret::new(r.x + largura / 2.0, r.y + largura / 2.0, r.w - largura, r.h - largura);
        // SAFETY: idem.
        unsafe {
            b.SetColor(&cor.d2d());
            a.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: raio, radiusY: raio }, b, largura, None);
        }
    }

    pub fn linha(&self, x0: f32, y0: f32, x1: f32, y1: f32, cor: Cor, largura: f32) {
        let (Some(a), Some(b)) = (&self.alvo, &self.solido) else { return };
        // SAFETY: idem.
        unsafe {
            b.SetColor(&cor.d2d());
            a.DrawLine(Vector2::new(x0, y0), Vector2::new(x1, y1), b, largura, None);
        }
    }

    pub fn circulo(&self, x: f32, y: f32, raio: f32, cor: Cor) {
        let (Some(a), Some(b)) = (&self.alvo, &self.solido) else { return };
        // SAFETY: idem.
        unsafe {
            b.SetColor(&cor.d2d());
            a.FillEllipse(&D2D1_ELLIPSE { point: Vector2::new(x, y), radiusX: raio, radiusY: raio }, b);
        }
    }

    fn gradiente(&self, nome: &'static str, paradas: &[(f32, Cor)]) -> Option<ID2D1LinearGradientBrush> {
        if let Some(g) = self.gradientes.borrow().get(nome) {
            return Some(g.clone());
        }
        let a = self.alvo.as_ref()?;
        let stops: Vec<D2D1_GRADIENT_STOP> =
            paradas.iter().map(|(p, c)| D2D1_GRADIENT_STOP { position: *p, color: c.d2d() }).collect();
        // SAFETY: pincel do alvo aberto; as paradas são nossas.
        let g = unsafe {
            let col = a.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP).ok()?;
            let props = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2::new(0.0, 0.0), endPoint: Vector2::new(1.0, 1.0) };
            a.CreateLinearGradientBrush(&props, None, &col).ok()?
        };
        self.gradientes.borrow_mut().insert(nome, g.clone());
        Some(g)
    }

    /// Um retângulo (com cantos de `raio`) pintado com o degradê `nome`, de `de` até `ate`.
    pub fn degrade(&self, nome: &'static str, paradas: &[(f32, Cor)], r: Ret, raio: f32, de: (f32, f32), ate: (f32, f32)) {
        let Some(a) = &self.alvo else { return };
        let Some(g) = self.gradiente(nome, paradas) else { return };
        // SAFETY: idem.
        unsafe {
            g.SetStartPoint(Vector2::new(de.0, de.1));
            g.SetEndPoint(Vector2::new(ate.0, ate.1));
            if raio > 0.0 {
                a.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: raio, radiusY: raio }, &g);
            } else {
                a.FillRectangle(&r.d2d(), &g);
            }
        }
    }

    /// Um ponto de luz que some para as bordas (as brasas e os brilhos), com a opacidade `alfa`.
    pub fn brilho(&self, nome: &'static str, cor: Cor, x: f32, y: f32, raio: f32, alfa: f32) {
        let Some(a) = &self.alvo else { return };
        let pincel = self.brilhos.borrow().get(nome).cloned();
        let pincel = match pincel {
            Some(p) => p,
            None => {
                let stops = [
                    D2D1_GRADIENT_STOP { position: 0.0, color: cor.a(1.0).d2d() },
                    D2D1_GRADIENT_STOP { position: 0.3, color: cor.a(0.45).d2d() },
                    D2D1_GRADIENT_STOP { position: 1.0, color: cor.a(0.0).d2d() },
                ];
                // SAFETY: pincel do alvo aberto.
                let Some(p) = (unsafe {
                    let Ok(col) = a.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP) else { return };
                    let props = D2D1_RADIAL_GRADIENT_BRUSH_PROPERTIES {
                        center: Vector2::new(0.0, 0.0),
                        gradientOriginOffset: Vector2::new(0.0, 0.0),
                        radiusX: 1.0,
                        radiusY: 1.0,
                    };
                    a.CreateRadialGradientBrush(&props, None, &col).ok()
                }) else {
                    return;
                };
                self.brilhos.borrow_mut().insert(nome, p.clone());
                p
            }
        };
        // SAFETY: idem.
        unsafe {
            pincel.SetCenter(Vector2::new(x, y));
            pincel.SetRadiusX(raio);
            pincel.SetRadiusY(raio);
            pincel.SetOpacity(alfa.clamp(0.0, 1.0));
            a.FillEllipse(&D2D1_ELLIPSE { point: Vector2::new(x, y), radiusX: raio, radiusY: raio }, &pincel);
        }
    }

    pub fn recortar(&self, r: Ret) {
        if let Some(a) = &self.alvo {
            // SAFETY: recorte empilhado; `soltar` desempilha.
            unsafe { a.PushAxisAlignedClip(&r.d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
        }
    }

    pub fn soltar(&self) {
        if let Some(a) = &self.alvo {
            // SAFETY: desempilha o recorte de `recortar`.
            unsafe { a.PopAxisAlignedClip() };
        }
    }

    /// Carrega a capa de `caminho` (PNG ou JPG) quando ela muda; `None`: sem capa.
    pub fn usar_capa(&mut self, caminho: Option<&str>) {
        let alvo = caminho.unwrap_or("");
        if alvo == self.capa_de || alvo == self.capa_falhou {
            return;
        }
        self.capa = None;
        self.capa_de = alvo.to_owned();
        if alvo.is_empty() || !self.criar() {
            return;
        }
        match self.carregar(alvo) {
            Some(b) => self.capa = Some(b),
            None => {
                self.capa_falhou = alvo.to_owned();
                self.capa_de.clear();
            }
        }
    }

    fn carregar(&self, caminho: &str) -> Option<ID2D1Bitmap> {
        let (a, wic) = (self.alvo.as_ref()?, self.wic.as_ref()?);
        // SAFETY: decodificador do WIC sobre o arquivo, convertido para o formato do Direct2D.
        unsafe {
            let dec = wic
                .CreateDecoderFromFilename(&HSTRING::from(caminho), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
                .ok()?;
            let quadro = dec.GetFrame(0).ok()?;
            let conv = wic.CreateFormatConverter().ok()?;
            conv.Initialize(&quadro, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeMedianCut)
                .ok()?;
            a.CreateBitmapFromWicBitmap(&conv, None).ok()
        }
    }

    /// Desenha a capa cobrindo `r` inteiro (o excesso sai pelas bordas, centrado); `false` se não há capa.
    pub fn capa(&self, r: Ret, opacidade: f32) -> bool {
        let (Some(a), Some(b)) = (&self.alvo, &self.capa) else { return false };
        // SAFETY: só lê o tamanho e desenha a imagem no alvo aberto.
        unsafe {
            let s = b.GetSize();
            let escala = (r.w / s.width).max(r.h / s.height);
            let (sw, sh) = (r.w / escala, r.h / escala);
            let origem = D2D_RECT_F {
                left: (s.width - sw) / 2.0,
                top: (s.height - sh) / 2.0,
                right: (s.width + sw) / 2.0,
                bottom: (s.height + sh) / 2.0,
            };
            a.DrawBitmap(b, Some(&r.d2d()), opacidade, D2D1_BITMAP_INTERPOLATION_MODE_LINEAR, Some(&origem));
        }
        true
    }

    fn formato(&self, e: Estilo) -> Option<IDWriteTextFormat> {
        if let Some(f) = self.formatos.borrow().get(&e) {
            return Some(f.clone());
        }
        let (familia, tamanho, peso, largura, _) = e.spec();
        // SAFETY: formato de texto do DirectWrite; uma família que falta cai na do sistema.
        let f = unsafe {
            let f = self
                .dw
                .CreateTextFormat(
                    &HSTRING::from(familia),
                    None,
                    DWRITE_FONT_WEIGHT(peso),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH(largura),
                    tamanho,
                    w!("pt-BR"),
                )
                .ok()?;
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR);
            f
        };
        self.formatos.borrow_mut().insert(e, f.clone());
        Some(f)
    }

    fn reticencia(&self, e: Estilo, f: &IDWriteTextFormat) -> Option<IDWriteInlineObject> {
        if let Some(r) = self.reticencias.borrow().get(&e) {
            return Some(r.clone());
        }
        // SAFETY: o "…" do DirectWrite para cortar texto longo.
        let r = unsafe { self.dw.CreateEllipsisTrimmingSign(f) }.ok()?;
        self.reticencias.borrow_mut().insert(e, r.clone());
        Some(r)
    }

    fn layout(&self, texto: &str, e: Estilo, largura: f32, alinha: Alinha, quebra: bool) -> Option<IDWriteTextLayout> {
        let chave = Chave { texto: texto.to_owned(), estilo: e, largura: (largura * 4.0) as u32, alinha, quebra };
        if let Some((l, usado)) = self.layouts.borrow_mut().get_mut(&chave) {
            *usado = self.quadro;
            return Some(l.clone());
        }
        let f = self.formato(e)?;
        let wide: Vec<u16> = texto.encode_utf16().collect();
        // SAFETY: layout do DirectWrite sobre o texto nosso.
        let l = unsafe {
            let l = self.dw.CreateTextLayout(&wide, &f, largura.max(1.0), 4096.0).ok()?;
            let _ = l.SetTextAlignment(match alinha {
                Alinha::Esq => DWRITE_TEXT_ALIGNMENT_LEADING,
                Alinha::Centro => DWRITE_TEXT_ALIGNMENT_CENTER,
                Alinha::Dir => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = l.SetWordWrapping(if quebra { DWRITE_WORD_WRAPPING_WRAP } else { DWRITE_WORD_WRAPPING_NO_WRAP });
            if !quebra && let Some(sinal) = self.reticencia(e, &f) {
                let corte = DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, delimiter: 0, delimiterCount: 0 };
                let _ = l.SetTrimming(&corte, &sinal);
            }
            let espaco = e.spec().4;
            if espaco > 0.0
                && let Ok(l1) = l.cast::<IDWriteTextLayout1>()
            {
                let faixa = DWRITE_TEXT_RANGE { startPosition: 0, length: wide.len() as u32 };
                let _ = l1.SetCharacterSpacing(espaco / 2.0, espaco / 2.0, 0.0, faixa);
            }
            l
        };
        self.layouts.borrow_mut().insert(chave, (l.clone(), self.quadro));
        Some(l)
    }

    /// Uma linha de texto em `r` (cortada com "…" se não couber); volta a largura e a altura do texto.
    pub fn texto(&self, s: &str, e: Estilo, r: Ret, al: Alinha, cor: Cor) -> (f32, f32) {
        let (Some(a), Some(b)) = (&self.alvo, &self.solido) else { return (0.0, 0.0) };
        let Some(l) = self.layout(s, e, r.w, al, false) else { return (0.0, 0.0) };
        // SAFETY: desenho no alvo aberto.
        unsafe {
            b.SetColor(&cor.d2d());
            a.DrawTextLayout(Vector2::new(r.x, r.y), &l, b, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        medidas(&l)
    }

    /// Uma linha de texto pintada com o degradê `nome` de cima para baixo em `r`.
    pub fn texto_degrade(&self, s: &str, e: Estilo, r: Ret, al: Alinha, nome: &'static str, paradas: &[(f32, Cor)]) {
        let Some(a) = &self.alvo else { return };
        let (Some(l), Some(g)) = (self.layout(s, e, r.w, al, false), self.gradiente(nome, paradas)) else { return };
        // SAFETY: idem.
        unsafe {
            g.SetStartPoint(Vector2::new(r.x, r.y));
            g.SetEndPoint(Vector2::new(r.x, r.y + r.h));
            a.DrawTextLayout(Vector2::new(r.x, r.y), &l, &g, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
    }

    /// Texto em várias linhas na largura de `r`; volta a altura usada.
    pub fn paragrafo(&self, s: &str, e: Estilo, r: Ret, cor: Cor) -> f32 {
        let (Some(a), Some(b)) = (&self.alvo, &self.solido) else { return 0.0 };
        let Some(l) = self.layout(s, e, r.w, Alinha::Esq, true) else { return 0.0 };
        // SAFETY: idem.
        unsafe {
            b.SetColor(&cor.d2d());
            a.DrawTextLayout(Vector2::new(r.x, r.y), &l, b, D2D1_DRAW_TEXT_OPTIONS_NONE);
        }
        medidas(&l).1
    }

    /// A altura que `s` ocupa em várias linhas na largura `largura`.
    pub fn altura_paragrafo(&self, s: &str, e: Estilo, largura: f32) -> f32 {
        self.layout(s, e, largura, Alinha::Esq, true).map_or(0.0, |l| medidas(&l).1)
    }

    /// A largura e a altura de `s` numa linha.
    pub fn medir(&self, s: &str, e: Estilo) -> (f32, f32) {
        self.layout(s, e, 4096.0, Alinha::Esq, false).map_or((0.0, 0.0), |l| medidas(&l))
    }
}
