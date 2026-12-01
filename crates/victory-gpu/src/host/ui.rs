//! Origem: sixmoon (srmoon, github.com/srmooon/sixmoon, GPL-3.0-or-later), `crates/sixmoon-gpu/src/host/ui.rs`
//! no commit 3d1dbf0, trazido para o AconteseNvidia com a mesma licença e o crédito ao autor.
//!
//! The layer's own picture over the game's: a canvas painted on the CPU
//! (boxes and text with the system's fonts, through GDI) and drawn over the
//! swap chain's buffer with alpha blending by a small pixel shader. The F1
//! settings menu (`menu.rs`) is drawn with it; the stats panel and the
//! start's notice still use the dot font (`panel.rs`).
//!
//! The canvas is RGBA8 with premultiplied alpha, the size of the picture;
//! it is uploaded only when something changed, and drawn every frame while
//! it is shown.

use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Gdi::*;
use windows::core::{PCSTR, PCWSTR, s};

use super::{Host, HostList, transition};

const SOURCE: &str = r#"
#define RS "DescriptorTable(SRV(t0, numDescriptors=1), visibility=SHADER_VISIBILITY_PIXEL), StaticSampler(s0, filter=FILTER_MIN_MAG_MIP_POINT, addressU=TEXTURE_ADDRESS_CLAMP, addressV=TEXTURE_ADDRESS_CLAMP)"
Texture2D<float4> over : register(t0);
SamplerState nearest : register(s0);
struct V { float4 at : SV_Position; float2 uv : TEXCOORD0; };
[RootSignature(RS)]
V vs(uint id : SV_VertexID) {
    V v;
    v.uv = float2((id << 1) & 2, id & 2);
    v.at = float4(v.uv * float2(2, -2) + float2(-1, 1), 0, 1);
    return v;
}
[RootSignature(RS)]
float4 ps(V v) : SV_Target {
    return over.SampleLevel(nearest, v.uv, 0);
}
"#;

fn compile(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    let mut code: Option<ID3DBlob> = None;
    // SAFETY: the source and names live through the call; the out pointer is ours.
    unsafe {
        D3DCompile(SOURCE.as_ptr().cast(), SOURCE.len(), s!("ui"), None, None, entry, target, 0, 0, &mut code, None)?;
    }
    code.ok_or_else(windows::core::Error::empty)
}

/// A colour with alpha, straight (not premultiplied), 0..=255 each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Rgba(pub u8, pub u8, pub u8, pub u8);

/// Which of the system's fonts a text is set in.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Face {
    /// Headings, tabs, prompts: bold and condensed, as the game's own.
    Heading,
    /// Settings and their values.
    Body,
    /// The explanations.
    Light,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Align {
    Left,
    Center,
    Right,
}

/// What a text is set with.
#[derive(Clone, Copy, Debug)]
pub(super) struct Style {
    pub face: Face,
    /// Height in pixels.
    pub size: u32,
    pub colour: Rgba,
    pub align: Align,
    pub upper: bool,
}

/// The picture painted on the CPU: rows of `w` pixels, RGBA8, alpha premultiplied.
pub(super) struct Canvas {
    pub w: u32,
    pub h: u32,
    px: Vec<u8>,
}

impl Canvas {
    pub(super) fn new(w: u32, h: u32) -> Canvas {
        Canvas { w, h, px: vec![0; (w * h * 4) as usize] }
    }

    pub(super) fn clear(&mut self) {
        self.px.fill(0);
    }

    /// Blends `c` into pixel (x, y) with coverage `cov` (0..=255).
    fn blend(&mut self, x: i32, y: i32, c: Rgba, cov: u32) {
        if x < 0 || y < 0 || x >= self.w as i32 || y >= self.h as i32 || cov == 0 {
            return;
        }
        let a = u32::from(c.3) * cov / 255;
        if a == 0 {
            return;
        }
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        let src = [u32::from(c.0) * a / 255, u32::from(c.1) * a / 255, u32::from(c.2) * a / 255, a];
        let inv = 255 - a;
        for k in 0..4 {
            let d = u32::from(self.px[i + k]);
            self.px[i + k] = (src[k] + d * inv / 255).min(255) as u8;
        }
    }

    /// A filled box.
    pub(super) fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba) {
        for yy in y.max(0)..(y + h).min(self.h as i32) {
            for xx in x.max(0)..(x + w).min(self.w as i32) {
                self.blend(xx, yy, c, 255);
            }
        }
    }

    /// A box in `c` whose alpha fades to nothing over its right third.
    pub(super) fn fade_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgba) {
        let solid = w * 2 / 3;
        for xx in x.max(0)..(x + w).min(self.w as i32) {
            let into = (xx - x - solid).max(0) as u32;
            let t = 255 - (into * 255 / ((w - solid).max(1) as u32)).min(255);
            for yy in y.max(0)..(y + h).min(self.h as i32) {
                self.blend(xx, yy, c, t);
            }
        }
    }

    /// A mouse pointer with its tip at (x, y), `scale` pixels per cell
    /// (white with a dark edge, as Windows' own).
    pub(super) fn cursor(&mut self, x: i32, y: i32, scale: i32) {
        const ARROW: [&str; 19] = [
            "#           ",
            "##          ",
            "#.#         ",
            "#..#        ",
            "#...#       ",
            "#....#      ",
            "#.....#     ",
            "#......#    ",
            "#.......#   ",
            "#........#  ",
            "#.....######",
            "#..#..#     ",
            "#.# #..#    ",
            "##  #..#    ",
            "#    #..#   ",
            "     #..#   ",
            "      #..#  ",
            "      #..#  ",
            "       ##   ",
        ];
        let scale = scale.max(1);
        for (row, line) in ARROW.iter().enumerate() {
            for (col, ch) in line.chars().enumerate() {
                let colour = match ch {
                    '#' => Rgba(20, 12, 30, 255),
                    '.' => Rgba(255, 255, 255, 255),
                    _ => continue,
                };
                self.rect(x + col as i32 * scale, y + row as i32 * scale, scale, scale, colour);
            }
        }
    }

    /// A one-pixel line.
    pub(super) fn hline(&mut self, x: i32, y: i32, w: i32, c: Rgba) {
        self.rect(x, y, w, 1, c);
    }

    /// Text at (x, y) (the top of the line; x is the left, centre or right
    /// edge as `style.align` says). Returns the box it took (w, h).
    pub(super) fn text(&mut self, text: &str, x: i32, y: i32, style: Style) -> (i32, i32) {
        let text = if style.upper { text.to_uppercase() } else { text.to_owned() };
        let Some(glyphs) = Gdi::render(&text, style.face, style.size) else { return (0, 0) };
        let (w, h) = (glyphs.w as i32, glyphs.h as i32);
        let left = match style.align {
            Align::Left => x,
            Align::Center => x - w / 2,
            Align::Right => x - w,
        };
        for yy in 0..h {
            for xx in 0..w {
                let cov = u32::from(glyphs.cov[(yy * w + xx) as usize]);
                self.blend(left + xx, y + yy, style.colour, cov);
            }
        }
        (w, h)
    }

    /// The size `text` takes in `style` (width, height), in pixels.
    pub(super) fn measure(text: &str, style: Style) -> (i32, i32) {
        let text = if style.upper { text.to_uppercase() } else { text.to_owned() };
        let (w, h) = Gdi::measure(&text, style.face, style.size);
        (w as i32, h as i32)
    }

    /// `text` broken into lines no wider than `width` pixels (at spaces).
    pub(super) fn wrap(text: &str, width: i32, style: Style) -> Vec<String> {
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            let mut line = String::new();
            for word in paragraph.split(' ') {
                let trial = if line.is_empty() { word.to_owned() } else { format!("{line} {word}") };
                let shown = if style.upper { trial.to_uppercase() } else { trial.clone() };
                let fits = Gdi::measure(&shown, style.face, style.size).0 as i32 <= width;
                if fits || line.is_empty() {
                    line = trial;
                } else {
                    lines.push(std::mem::replace(&mut line, word.to_owned()));
                }
            }
            lines.push(line);
        }
        lines
    }

    /// The pixels, for a look at them in a test (RGBA8, premultiplied).
    #[cfg(test)]
    pub(super) fn pixels(&self) -> &[u8] {
        &self.px
    }

    /// The pixels, for the upload (RGBA8, premultiplied).
    fn bytes(&self) -> &[u8] {
        &self.px
    }
}

/// Rendered text: coverage per pixel.
struct Glyphs {
    w: u32,
    h: u32,
    cov: Vec<u8>,
}

/// GDI text rendering into a bitmap: white letters on black, taken as coverage.
struct Gdi;

impl Gdi {
    fn font(face: Face, size: u32) -> HFONT {
        // The game's headings are a bold condensed sans; Bahnschrift (Windows 10 and
        // later) has such an instance. Segoe UI for the rest.
        let (names, weight): (&[&str], i32) = match face {
            Face::Heading => (&["Bahnschrift SemiBold Condensed", "Bahnschrift Condensed", "Impact", "Arial Narrow"], 600),
            Face::Body => (&["Segoe UI", "Bahnschrift", "Arial"], 500),
            Face::Light => (&["Segoe UI", "Bahnschrift Light", "Arial"], 300),
        };
        for name in names {
            let wide: Vec<u16> = name.encode_utf16().chain([0]).collect();
            // SAFETY: a font description; GDI copies the name.
            let font = unsafe {
                CreateFontW(
                    -(size as i32),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_TT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    ANTIALIASED_QUALITY,
                    (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                    PCWSTR(wide.as_ptr()),
                )
            };
            if !font.is_invalid() {
                return font;
            }
        }
        HFONT::default()
    }

    /// The box `text` takes in pixels.
    fn measure(text: &str, face: Face, size: u32) -> (u32, u32) {
        Self::with_dc(text, face, size, |_, _, rect| ((rect.right - rect.left).max(0) as u32, (rect.bottom - rect.top).max(0) as u32))
    }

    fn render(text: &str, face: Face, size: u32) -> Option<Glyphs> {
        if text.is_empty() {
            return None;
        }
        let (w, h) = Self::measure(text, face, size);
        if w == 0 || h == 0 {
            return None;
        }
        let w = w + 2;
        // SAFETY: GDI objects made and freed here; the bitmap's bits are read
        // after GDI drew into them.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return None;
            }
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
            let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old_bitmap = SelectObject(dc, bitmap.into());
            let font = Self::font(face, size);
            let old_font = SelectObject(dc, font.into());
            std::ptr::write_bytes(bits.cast::<u8>(), 0, (w * h * 4) as usize);
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0x00FF_FFFF));
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let mut rect = RECT { left: 1, top: 0, right: w as i32, bottom: h as i32 };
            DrawTextW(dc, &mut wide, &mut rect, DT_LEFT | DT_TOP | DT_NOPREFIX | DT_SINGLELINE | DT_NOCLIP);
            let mut cov = vec![0u8; (w * h) as usize];
            let px = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize);
            for (i, c) in cov.iter_mut().enumerate() {
                *c = px[i * 4].max(px[i * 4 + 1]).max(px[i * 4 + 2]);
            }
            SelectObject(dc, old_font);
            SelectObject(dc, old_bitmap);
            let _ = DeleteObject(font.into());
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteDC(dc);
            Some(Glyphs { w, h, cov })
        }
    }

    fn with_dc<R>(text: &str, face: Face, size: u32, f: impl FnOnce(HDC, HFONT, RECT) -> R) -> R {
        // SAFETY: a screen-compatible DC of our own, freed here.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let font = Self::font(face, size);
            let old = SelectObject(dc, font.into());
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let mut rect = RECT::default();
            DrawTextW(dc, &mut wide, &mut rect, DT_LEFT | DT_TOP | DT_NOPREFIX | DT_SINGLELINE | DT_CALCRECT);
            let out = f(dc, font, rect);
            SelectObject(dc, old);
            let _ = DeleteObject(font.into());
            let _ = DeleteDC(dc);
            out
        }
    }
}

const UPLOADS: usize = 3;

/// The canvas on the card and the pass that draws it over the back buffer.
pub(super) struct Overlay {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    views: ID3D12DescriptorHeap,
    texture: ID3D12Resource,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    turn: usize,
    pitch: u32,
    pub w: u32,
    pub h: u32,
    format: DXGI_FORMAT,
    /// The texture was written to before (it is in the shader-resource state).
    used: bool,
}

// SAFETY: D3D12 objects are free-threaded; the mappings are written under the presenter's lock.
unsafe impl Send for Overlay {}

impl Overlay {
    pub(super) fn new(host: &Host, format: DXGI_FORMAT, w: u32, h: u32) -> windows::core::Result<Overlay> {
        let (vs, ps) = (compile(s!("vs"), s!("vs_5_1"))?, compile(s!("ps"), s!("ps_5_1"))?);
        let pitch = (w * 4).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(h);
        // SAFETY: the blobs' bytes live through the calls; plain object creation.
        unsafe {
            let code = |b: &ID3DBlob| D3D12_SHADER_BYTECODE { pShaderBytecode: b.GetBufferPointer(), BytecodeLength: b.GetBufferSize() };
            let blob = |b: &ID3DBlob| std::slice::from_raw_parts(b.GetBufferPointer().cast::<u8>(), b.GetBufferSize());
            let device = &host.device;
            let root: ID3D12RootSignature = device.CreateRootSignature(0, blob(&vs))?;
            let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                VS: code(&vs),
                PS: code(&ps),
                SampleMask: u32::MAX,
                RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, ..Default::default() },
                PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                NumRenderTargets: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            desc.RTVFormats[0] = format;
            // Premultiplied alpha over the picture.
            desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D12_BLEND_ONE,
                DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D12_BLEND_OP_ADD,
                SrcBlendAlpha: D3D12_BLEND_ONE,
                DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D12_BLEND_OP_ADD,
                LogicOp: D3D12_LOGIC_OP_NOOP,
                RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
                ..Default::default()
            };
            let pso: ID3D12PipelineState = device.CreateGraphicsPipelineState(&desc)?;
            let views: ID3D12DescriptorHeap = device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: 1,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })?;
            let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
            let tex_desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: u64::from(w),
                Height: h,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
                ..Default::default()
            };
            let mut texture: Option<ID3D12Resource> = None;
            device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &tex_desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut texture)?;
            let texture = texture.ok_or_else(windows::core::Error::empty)?;
            let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, ..Default::default() } },
            };
            device.CreateShaderResourceView(&texture, Some(&srv), views.GetCPUDescriptorHandleForHeapStart());
            let uploads = (0..UPLOADS).map(|_| host.upload_buffer(bytes)).collect::<Option<Vec<_>>>().ok_or_else(windows::core::Error::empty)?;
            Ok(Overlay { root, pso, views, texture, uploads, turn: 0, pitch, w, h, format, used: false })
        }
    }

    pub(super) fn fits(&self, format: DXGI_FORMAT, w: u32, h: u32) -> bool {
        (self.format, self.w, self.h) == (format, w, h)
    }

    /// Records the upload of `canvas` into the texture (the next frames show it).
    pub(super) fn upload(&mut self, list: &HostList, canvas: &Canvas) {
        self.turn = (self.turn + 1) % UPLOADS;
        let (buffer, mapped) = &self.uploads[self.turn];
        let row = (self.w * 4) as usize;
        // SAFETY: a mapped upload buffer of pitch * h bytes, which the card read frames ago.
        unsafe {
            for y in 0..self.h as usize {
                std::ptr::copy_nonoverlapping(canvas.bytes().as_ptr().add(y * row), mapped.add(y * self.pitch as usize), row);
            }
        }
        let list = &list.list;
        // SAFETY: an open list; live resources.
        unsafe {
            if std::mem::replace(&mut self.used, true) {
                list.ResourceBarrier(&[transition(&self.texture, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(buffer),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: DXGI_FORMAT_R8G8B8A8_UNORM, Width: self.w, Height: self.h, Depth: 1, RowPitch: self.pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&self.texture),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            list.CopyTextureRegion(&to, 0, 0, 0, &from, None);
            list.ResourceBarrier(&[transition(&self.texture, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE)]);
        }
    }

    /// Records the draw of the texture over `back` (in the copy-destination state, left so).
    pub(super) fn draw(&self, host: &Host, list: &HostList, back: &ID3D12Resource) {
        if !self.used {
            return;
        }
        let list = &list.list;
        // SAFETY: an open list; live resources; our own heap and pipeline.
        unsafe {
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_RENDER_TARGET)]);
            let rtv = host.rtv(Some(back), None);
            list.OMSetRenderTargets(1, Some(&rtv), false, None);
            list.SetDescriptorHeaps(&[Some(self.views.clone())]);
            list.SetGraphicsRootSignature(&self.root);
            list.SetPipelineState(&self.pso);
            list.SetGraphicsRootDescriptorTable(0, self.views.GetGPUDescriptorHandleForHeapStart());
            list.IASetPrimitiveTopology(windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            list.RSSetViewports(&[D3D12_VIEWPORT { Width: self.w as f32, Height: self.h as f32, MaxDepth: 1.0, ..Default::default() }]);
            list.RSSetScissorRects(&[RECT { left: 0, top: 0, right: self.w as i32, bottom: self.h as i32 }]);
            list.DrawInstanced(3, 1, 0, 0);
            list.ResourceBarrier(&[transition(back, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_COPY_DEST)]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_rendered_with_coverage_and_wraps() {
        let style = Style { face: Face::Body, size: 20, colour: Rgba(255, 255, 255, 255), align: Align::Left, upper: false };
        let mut canvas = Canvas::new(200, 60);
        let (w, h) = canvas.text("Acontese", 4, 4, style);
        assert!(w > 10 && h > 10, "{w}x{h}");
        assert!(canvas.bytes().iter().any(|&b| b != 0));
        let lines = Canvas::wrap("uma frase bem comprida que nao cabe numa linha so", 120, style);
        assert!(lines.len() >= 2, "{lines:?}");
    }
}
