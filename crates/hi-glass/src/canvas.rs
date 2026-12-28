//! Pure Direct3D 11 + DirectWrite GPU UI canvas bound directly to HyperGlass (`hi-glass`).
//!
//! Zero Direct2D: renders PNG sprites, 9-slices, tinted masks, DirectWrite grayscale glyph masks,
//! flattened Lucide SVG strokes, sparklines, arcs, and radial glows in the same D3D11 pass.

#![allow(unsafe_op_in_unsafe_fn)]

use std::collections::HashMap;
use std::ffi::c_void;

use anyhow::{Result, anyhow};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST;
use windows::Win32::Graphics::Direct3D11::{
    D3D11_APPEND_ALIGNED_ELEMENT, D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BIND_VERTEX_BUFFER, D3D11_BLEND_DESC, D3D11_BLEND_INV_SRC_ALPHA, D3D11_BLEND_ONE,
    D3D11_BLEND_OP_ADD, D3D11_BUFFER_DESC, D3D11_COLOR_WRITE_ENABLE_ALL,
    D3D11_CPU_ACCESS_WRITE, D3D11_CULL_NONE, D3D11_FILL_SOLID, D3D11_FILTER_ANISOTROPIC,
    D3D11_INPUT_ELEMENT_DESC, D3D11_INPUT_PER_VERTEX_DATA, D3D11_MAP_WRITE_DISCARD,
    D3D11_MAPPED_SUBRESOURCE, D3D11_RASTERIZER_DESC, D3D11_RENDER_TARGET_BLEND_DESC,
    D3D11_SAMPLER_DESC, D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SUBRESOURCE_DATA,
    D3D11_TEX2D_SRV, D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DYNAMIC, D3D11_USAGE_IMMUTABLE, ID3D11BlendState, ID3D11Buffer,
    ID3D11Device, ID3D11DeviceContext, ID3D11InputLayout, ID3D11PixelShader,
    ID3D11RasterizerState, ID3D11SamplerState, ID3D11ShaderResourceView, ID3D11VertexShader,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_MEDIUM,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_GLYPH_RUN,
    DWRITE_GLYPH_RUN_DESCRIPTION, DWRITE_MATRIX, DWRITE_MEASURING_MODE,
    DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC, DWRITE_STRIKETHROUGH, DWRITE_TEXT_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING, DWRITE_TEXT_METRICS,
    DWRITE_TEXTURE_ALIASED_1x1, DWRITE_TEXTURE_CLEARTYPE_3x1, DWRITE_TRIMMING,
    DWRITE_TRIMMING_GRANULARITY_CHARACTER, DWRITE_UNDERLINE, DWRITE_WORD_WRAPPING_NO_WRAP,
    DWriteCreateFactory, IDWriteFactory, IDWriteFactory5, IDWriteFontCollection,
    IDWriteInMemoryFontFileLoader, IDWriteInlineObject, IDWritePixelSnapping_Impl,
    IDWriteTextFormat, IDWriteTextRenderer, IDWriteTextRenderer_Impl,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R32G32_FLOAT, DXGI_FORMAT_R32G32B32A32_FLOAT,
    DXGI_FORMAT_R8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Direct3D::D3D_SRV_DIMENSION_TEXTURE2D;
use windows_core::{BOOL, IUnknown, Interface, PCSTR, PCWSTR, Ref, implement, w};

const UI_SHADER_SRC: &str = include_str!("ui_pass.hlsl");
const UI_FONT_DATA: &[u8] = include_bytes!("../../../assets/fonts/GoldmanUI-Regular.ttf");
pub const UI_FONT_FAMILY: &str = "GoldmanUI";
const INITIAL_VB_VERTS: usize = 8192;
const MAX_TEXT_CACHE: usize = 512;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    pub const fn rgba(r: f32, g: f32, b: f32, a: f32) -> Self {
        Self { r, g, b, a }
    }

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub fn from_rgb_arr(rgb: [f32; 3], a: f32) -> Self {
        Self { r: rgb[0], g: rgb[1], b: rgb[2], a }
    }

    pub fn from_rgba_u32(v: u32) -> Self {
        Self {
            r: ((v >> 24) & 0xFF) as f32 / 255.0,
            g: ((v >> 16) & 0xFF) as f32 / 255.0,
            b: ((v >> 8) & 0xFF) as f32 / 255.0,
            a: (v & 0xFF) as f32 / 255.0,
        }
    }

    pub fn from_hex(hex: &str, alpha: f32) -> Self {
        let h = hex.trim().trim_start_matches('#');
        if h.len() >= 6
            && let Ok(v) = u32::from_str_radix(&h[..6], 16)
        {
            return Self {
                r: ((v >> 16) & 0xFF) as f32 / 255.0,
                g: ((v >> 8) & 0xFF) as f32 / 255.0,
                b: (v & 0xFF) as f32 / 255.0,
                a: alpha,
            };
        }
        Self::rgba(0.81, 0.76, 0.65, alpha)
    }

    pub fn with_alpha(mut self, a: f32) -> Self {
        self.a = a.clamp(0.0, 1.0);
        self
    }

    #[inline]
    fn to_arr(self) -> [f32; 4] {
        [self.r, self.g, self.b, self.a]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontWeight {
    Normal,
    Medium,
    SemiBold,
    Bold,
}

impl FontWeight {
    fn to_dwrite(self) -> DWRITE_FONT_WEIGHT {
        match self {
            Self::Normal => DWRITE_FONT_WEIGHT_NORMAL,
            Self::Medium => DWRITE_FONT_WEIGHT_MEDIUM,
            Self::SemiBold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
            Self::Bold => DWRITE_FONT_WEIGHT_BOLD,
        }
    }

    fn key(self) -> u8 {
        match self {
            Self::Normal => 0,
            Self::Medium => 1,
            Self::SemiBold => 2,
            Self::Bold => 3,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct UiVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    col: [f32; 4],
    ext: [f32; 4],
    aux: [f32; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GlassKind {
    Convex,
    Jewel,
    Concave,
}

impl GlassKind {
    fn code(self) -> f32 {
        match self {
            Self::Convex => 0.0,
            Self::Jewel => 1.0,
            Self::Concave => 2.0,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct UiCB {
    u_vp: [f32; 4],
    u_clip_box: [f32; 4],
    u_clip_params: [f32; 4],
}

#[derive(Hash, PartialEq, Eq)]
struct FormatKey {
    family: String,
    size_tenths: u32,
    weight: u8,
    align: u8,
    vcenter: bool,
}

#[derive(Hash, PartialEq, Eq, Clone)]
struct TextKey {
    family: String,
    text: String,
    size_tenths: u32,
    weight: u8,
    align: u8,
    vcenter: bool,
    w_px: u32,
    h_px: u32,
    scale_pct: u32,
}

#[derive(Clone)]
enum CachedText {
    Empty,
    Glyphs {
        srv: ID3D11ShaderResourceView,
        off_x: f32,
        off_y: f32,
        w: f32,
        h: f32,
    },
}

struct DrawCtx<'a> {
    factory: &'a IDWriteFactory,
    scale: f32,
    buf_w: usize,
    buf_h: usize,
    alpha: &'a mut [u8],
}

#[implement(IDWriteTextRenderer)]
struct GlyphCollector;

impl IDWritePixelSnapping_Impl for GlyphCollector_Impl {
    fn IsPixelSnappingDisabled(&self, _clientdrawingcontext: *const c_void) -> windows_core::Result<BOOL> {
        Ok(BOOL(0))
    }

    fn GetCurrentTransform(
        &self,
        _clientdrawingcontext: *const c_void,
        transform: *mut DWRITE_MATRIX,
    ) -> windows_core::Result<()> {
        if !transform.is_null() {
            unsafe {
                *transform = DWRITE_MATRIX {
                    m11: 1.0,
                    m12: 0.0,
                    m21: 0.0,
                    m22: 1.0,
                    dx: 0.0,
                    dy: 0.0,
                };
            }
        }
        Ok(())
    }

    fn GetPixelsPerDip(&self, clientdrawingcontext: *const c_void) -> windows_core::Result<f32> {
        if clientdrawingcontext.is_null() {
            return Ok(1.0);
        }
        let ctx = unsafe { &*(clientdrawingcontext as *const DrawCtx<'_>) };
        Ok(ctx.scale)
    }
}

impl IDWriteTextRenderer_Impl for GlyphCollector_Impl {
    fn DrawGlyphRun(
        &self,
        clientdrawingcontext: *const c_void,
        baselineoriginx: f32,
        baselineoriginy: f32,
        measuringmode: DWRITE_MEASURING_MODE,
        glyphrun: *const DWRITE_GLYPH_RUN,
        _glyphrundescription: *const DWRITE_GLYPH_RUN_DESCRIPTION,
        _clientdrawingeffect: Ref<IUnknown>,
    ) -> windows_core::Result<()> {
        if clientdrawingcontext.is_null() || glyphrun.is_null() {
            return Ok(());
        }
        unsafe {
            let run = &*glyphrun;
            if run.glyphCount == 0 {
                return Ok(());
            }
            let ctx = &mut *(clientdrawingcontext as *mut DrawCtx<'_>);
            let Ok(analysis) = ctx.factory.CreateGlyphRunAnalysis(
                glyphrun,
                ctx.scale,
                None,
                DWRITE_RENDERING_MODE_NATURAL_SYMMETRIC,
                measuringmode,
                baselineoriginx,
                baselineoriginy,
            ) else {
                return Ok(());
            };

            if let Ok(bounds) = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_CLEARTYPE_3x1)
                && bounds.right > bounds.left
                && bounds.bottom > bounds.top
            {
                let rw = (bounds.right - bounds.left) as usize;
                let rh = (bounds.bottom - bounds.top) as usize;
                let mut raw = vec![0u8; rw * rh * 3];
                if analysis
                    .CreateAlphaTexture(DWRITE_TEXTURE_CLEARTYPE_3x1, &bounds, &mut raw)
                    .is_ok()
                {
                    blit_cleartype_alpha(ctx, bounds.left, bounds.top, rw, rh, &raw);
                    return Ok(());
                }
            }

            if let Ok(bounds) = analysis.GetAlphaTextureBounds(DWRITE_TEXTURE_ALIASED_1x1)
                && bounds.right > bounds.left
                && bounds.bottom > bounds.top
            {
                let rw = (bounds.right - bounds.left) as usize;
                let rh = (bounds.bottom - bounds.top) as usize;
                let mut raw = vec![0u8; rw * rh];
                if analysis
                    .CreateAlphaTexture(DWRITE_TEXTURE_ALIASED_1x1, &bounds, &mut raw)
                    .is_ok()
                {
                    blit_1x1_alpha(ctx, bounds.left, bounds.top, rw, rh, &raw);
                }
            }
        }
        Ok(())
    }

    fn DrawUnderline(
        &self,
        _clientdrawingcontext: *const c_void,
        _baselineoriginx: f32,
        _baselineoriginy: f32,
        _underline: *const DWRITE_UNDERLINE,
        _clientdrawingeffect: Ref<IUnknown>,
    ) -> windows_core::Result<()> {
        Ok(())
    }

    fn DrawStrikethrough(
        &self,
        _clientdrawingcontext: *const c_void,
        _baselineoriginx: f32,
        _baselineoriginy: f32,
        _strikethrough: *const DWRITE_STRIKETHROUGH,
        _clientdrawingeffect: Ref<IUnknown>,
    ) -> windows_core::Result<()> {
        Ok(())
    }

    fn DrawInlineObject(
        &self,
        _clientdrawingcontext: *const c_void,
        _originx: f32,
        _originy: f32,
        _inlineobject: Ref<IDWriteInlineObject>,
        _issideways: BOOL,
        _isrighttoleft: BOOL,
        _clientdrawingeffect: Ref<IUnknown>,
    ) -> windows_core::Result<()> {
        Ok(())
    }
}

fn blit_cleartype_alpha(ctx: &mut DrawCtx<'_>, bx: i32, by: i32, rw: usize, rh: usize, raw: &[u8]) {
    for y in 0..rh {
        let dy = by + y as i32;
        if dy < 0 || dy >= ctx.buf_h as i32 {
            continue;
        }
        let row_dst = (dy as usize) * ctx.buf_w;
        let row_src = y * rw * 3;
        for x in 0..rw {
            let dx = bx + x as i32;
            if dx < 0 || dx >= ctx.buf_w as i32 {
                continue;
            }
            let s = row_src + x * 3;
            let cov = ((raw[s] as u16 + raw[s + 1] as u16 + raw[s + 2] as u16 + 1) / 3) as u8;
            let dst = &mut ctx.alpha[row_dst + dx as usize];
            if cov > *dst {
                *dst = cov;
            }
        }
    }
}

fn blit_1x1_alpha(ctx: &mut DrawCtx<'_>, bx: i32, by: i32, rw: usize, rh: usize, raw: &[u8]) {
    for y in 0..rh {
        let dy = by + y as i32;
        if dy < 0 || dy >= ctx.buf_h as i32 {
            continue;
        }
        let row_dst = (dy as usize) * ctx.buf_w;
        let row_src = y * rw;
        for x in 0..rw {
            let dx = bx + x as i32;
            if dx < 0 || dx >= ctx.buf_w as i32 {
                continue;
            }
            let cov = raw[row_src + x];
            let dst = &mut ctx.alpha[row_dst + dx as usize];
            if cov > *dst {
                *dst = cov;
            }
        }
    }
}

fn compile_ui_shader(entry: &str, target: &str) -> Result<Vec<u8>> {
    unsafe {
        let mut blob = None;
        let mut err = None;
        let entry_c = std::ffi::CString::new(entry)?;
        let target_c = std::ffi::CString::new(target)?;
        let hr = D3DCompile(
            UI_SHADER_SRC.as_ptr() as *const _,
            UI_SHADER_SRC.len(),
            None,
            None,
            None,
            PCSTR(entry_c.as_ptr() as *const u8),
            PCSTR(target_c.as_ptr() as *const u8),
            0,
            0,
            &mut blob,
            Some(&mut err),
        );
        if hr.is_err() {
            let msg = err
                .map(|b| std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()))
                .map(|s| String::from_utf8_lossy(s).into_owned())
                .unwrap_or_else(|| format!("{hr:?}"));
            return Err(anyhow!("D3DCompile {entry} failed: {msg}"));
        }
        let b = blob.ok_or_else(|| anyhow!("D3DCompile {entry} empty blob"))?;
        Ok(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec())
    }
}

/// Registers the bundled GoldmanUI font in a private DirectWrite collection without installing it.
fn load_ui_fonts(
    dwrite: &IDWriteFactory,
) -> Result<(IDWriteFontCollection, IDWriteInMemoryFontFileLoader)> {
    // SAFETY: `UI_FONT_DATA` is `'static`, so no external owner object is required.
    unsafe {
        let dwrite5: IDWriteFactory5 = dwrite.cast()?;
        let loader = dwrite5.CreateInMemoryFontFileLoader()?;
        dwrite5.RegisterFontFileLoader(&loader)?;
        let file = loader.CreateInMemoryFontFileReference(
            &dwrite5,
            UI_FONT_DATA.as_ptr().cast(),
            UI_FONT_DATA.len() as u32,
            None,
        )?;
        let builder = dwrite5.CreateFontSetBuilder()?;
        builder.AddFontFile(&file)?;
        let fonts = dwrite5.CreateFontCollectionFromFontSet(&builder.CreateFontSet()?)?;
        Ok((fonts.cast()?, loader))
    }
}

pub struct UiGpuRenderer {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    input_layout: ID3D11InputLayout,
    vb: ID3D11Buffer,
    vb_cap: usize,
    cb: ID3D11Buffer,
    blend_premul: ID3D11BlendState,
    raster_scissor: ID3D11RasterizerState,
    sampler: ID3D11SamplerState,
    white_srv: ID3D11ShaderResourceView,
    dwrite: IDWriteFactory,
    ui_fonts: Option<IDWriteFontCollection>,
    font_loader: Option<IDWriteInMemoryFontFileLoader>,
    text_renderer: IDWriteTextRenderer,
    formats: HashMap<FormatKey, IDWriteTextFormat>,
    svg_icons: HashMap<&'static str, Vec<Vec<(f32, f32)>>>,
    bitmaps: HashMap<&'static str, (ID3D11ShaderResourceView, u32, u32)>,
    text_cache: HashMap<TextKey, CachedText>,
    glow_cache: HashMap<TextKey, CachedText>,
}

impl Drop for UiGpuRenderer {
    fn drop(&mut self) {
        if let Some(loader) = self.font_loader.take() {
            unsafe {
                let _ = self.dwrite.UnregisterFontFileLoader(&loader);
            }
        }
    }
}

impl UiGpuRenderer {
    pub fn new(device: &ID3D11Device, ctx: &ID3D11DeviceContext) -> Result<Self> {
        unsafe {
            let vs_bc = compile_ui_shader("VSUi", "vs_5_0")?;
            let ps_bc = compile_ui_shader("PSUi", "ps_5_0")?;

            let mut vs = None;
            device.CreateVertexShader(&vs_bc, None, Some(&mut vs))?;
            let mut ps = None;
            device.CreatePixelShader(&ps_bc, None, Some(&mut ps))?;

            let layout_desc = [
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(c"POSITION".as_ptr() as *const u8),
                    SemanticIndex: 0,
                    Format: DXGI_FORMAT_R32G32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: 0,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(c"TEXCOORD".as_ptr() as *const u8),
                    SemanticIndex: 0,
                    Format: DXGI_FORMAT_R32G32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: D3D11_APPEND_ALIGNED_ELEMENT,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(c"COLOR".as_ptr() as *const u8),
                    SemanticIndex: 0,
                    Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: D3D11_APPEND_ALIGNED_ELEMENT,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(c"TEXCOORD".as_ptr() as *const u8),
                    SemanticIndex: 1,
                    Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: D3D11_APPEND_ALIGNED_ELEMENT,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
                D3D11_INPUT_ELEMENT_DESC {
                    SemanticName: PCSTR(c"TEXCOORD".as_ptr() as *const u8),
                    SemanticIndex: 2,
                    Format: DXGI_FORMAT_R32G32B32A32_FLOAT,
                    InputSlot: 0,
                    AlignedByteOffset: D3D11_APPEND_ALIGNED_ELEMENT,
                    InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA,
                    InstanceDataStepRate: 0,
                },
            ];
            let mut input_layout = None;
            device.CreateInputLayout(&layout_desc, &vs_bc, Some(&mut input_layout))?;

            let vb = Self::create_vb(device, INITIAL_VB_VERTS)?;

            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<UiCB>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut cb = None;
            device.CreateBuffer(&cb_desc, None, Some(&mut cb))?;

            let mut blend_desc = D3D11_BLEND_DESC::default();
            blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend_premul = None;
            device.CreateBlendState(&blend_desc, Some(&mut blend_premul))?;

            let rast_desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                ScissorEnable: true.into(),
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut raster_scissor = None;
            device.CreateRasterizerState(&rast_desc, Some(&mut raster_scissor))?;

            let samp_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_ANISOTROPIC,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MipLODBias: -0.25,
                MaxAnisotropy: 4,
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler = None;
            device.CreateSamplerState(&samp_desc, Some(&mut sampler))?;

            let white_px: [u8; 4] = [255, 255, 255, 255];
            let white_srv = Self::create_srv_from_bytes(
                device,
                1,
                1,
                4,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                &white_px,
            )?;

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let (ui_fonts, font_loader) = match load_ui_fonts(&dwrite) {
                Ok((f, l)) => (Some(f), Some(l)),
                Err(_) => (None, None),
            };
            let text_renderer: IDWriteTextRenderer = GlyphCollector.into();

            Ok(Self {
                device: device.clone(),
                ctx: ctx.clone(),
                vs: vs.unwrap(),
                ps: ps.unwrap(),
                input_layout: input_layout.unwrap(),
                vb,
                vb_cap: INITIAL_VB_VERTS,
                cb: cb.unwrap(),
                blend_premul: blend_premul.unwrap(),
                raster_scissor: raster_scissor.unwrap(),
                sampler: sampler.unwrap(),
                white_srv,
                dwrite,
                ui_fonts,
                font_loader,
                text_renderer,
                formats: HashMap::new(),
                svg_icons: HashMap::new(),
                bitmaps: HashMap::new(),
                text_cache: HashMap::new(),
                glow_cache: HashMap::new(),
            })
        }
    }

    fn create_vb(device: &ID3D11Device, cap: usize) -> Result<ID3D11Buffer> {
        unsafe {
            let desc = D3D11_BUFFER_DESC {
                ByteWidth: (cap * std::mem::size_of::<UiVertex>()) as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_VERTEX_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut vb = None;
            device.CreateBuffer(&desc, None, Some(&mut vb))?;
            Ok(vb.unwrap())
        }
    }

    fn create_srv_from_bytes(
        device: &ID3D11Device,
        w: u32,
        h: u32,
        pitch: u32,
        format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
        data: &[u8],
    ) -> Result<ID3D11ShaderResourceView> {
        Self::create_srv_from_levels(device, w, h, format, &[(pitch, data)])
    }

    /// `levels` holds the picture and then each smaller copy, half the size of the one before.
    fn create_srv_from_levels(
        device: &ID3D11Device,
        w: u32,
        h: u32,
        format: windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT,
        levels: &[(u32, &[u8])],
    ) -> Result<ID3D11ShaderResourceView> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: w,
                Height: h,
                MipLevels: levels.len() as u32,
                ArraySize: 1,
                Format: format,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_IMMUTABLE,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let init: Vec<_> = levels
                .iter()
                .map(|(pitch, data)| D3D11_SUBRESOURCE_DATA { pSysMem: data.as_ptr() as *const _, SysMemPitch: *pitch, SysMemSlicePitch: 0 })
                .collect();
            let mut tex = None;
            device.CreateTexture2D(&desc, Some(init.as_ptr()), Some(&mut tex))?;
            let tex = tex.unwrap();
            let srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                Format: format,
                ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
                Anonymous: windows::Win32::Graphics::Direct3D11::D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                    Texture2D: D3D11_TEX2D_SRV {
                        MostDetailedMip: 0,
                        MipLevels: levels.len() as u32,
                    },
                },
            };
            let mut srv = None;
            device.CreateShaderResourceView(&tex, Some(&srv_desc), Some(&mut srv))?;
            Ok(srv.unwrap())
        }
    }

    fn get_format(
        &mut self,
        family: &str,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        vcenter: bool,
    ) -> Option<IDWriteTextFormat> {
        let align_k = match align {
            TextAlign::Left => 0,
            TextAlign::Center => 1,
            TextAlign::Right => 2,
        };
        let key = FormatKey {
            family: family.to_string(),
            size_tenths: (size * 10.0).round().max(40.0) as u32,
            weight: weight.key(),
            align: align_k,
            vcenter,
        };
        if let Some(fmt) = self.formats.get(&key) {
            return Some(fmt.clone());
        }
        unsafe {
            let fam_w: Vec<u16> = family.encode_utf16().chain(std::iter::once(0)).collect();
            let collection = family
                .eq_ignore_ascii_case(UI_FONT_FAMILY)
                .then_some(self.ui_fonts.as_ref())
                .flatten();
            let fmt = self
                .dwrite
                .CreateTextFormat(
                    PCWSTR(fam_w.as_ptr()),
                    collection,
                    weight.to_dwrite(),
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-US"),
                )
                .ok()?;
            let _ = fmt.SetTextAlignment(match align {
                TextAlign::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlign::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            });
            let _ = fmt.SetParagraphAlignment(if vcenter {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            });
            let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
            let trimming = DWRITE_TRIMMING {
                granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                delimiter: 0,
                delimiterCount: 0,
            };
            let ellipsis = self.dwrite.CreateEllipsisTrimmingSign(&fmt).ok();
            let _ = fmt.SetTrimming(&trimming, ellipsis.as_ref());
            self.formats.insert(key, fmt.clone());
            Some(fmt)
        }
    }

    fn get_svg_polylines(&mut self, id: &'static str, svg: &str) -> Vec<Vec<(f32, f32)>> {
        if let Some(cached) = self.svg_icons.get(id) {
            return cached.clone();
        }
        let parsed = parse_svg_paths(svg);
        let mut polylines = Vec::new();
        for cmds in parsed {
            let mut cur_pts: Vec<(f32, f32)> = Vec::new();
            let mut start_pt = (0.0f32, 0.0f32);
            let mut cur_pt = (0.0f32, 0.0f32);
            for cmd in cmds {
                match cmd {
                    SvgCmd::Move(x, y) => {
                        if cur_pts.len() >= 2 {
                            polylines.push(std::mem::take(&mut cur_pts));
                        } else {
                            cur_pts.clear();
                        }
                        cur_pts.push((x, y));
                        start_pt = (x, y);
                        cur_pt = (x, y);
                    }
                    SvgCmd::Line(x, y) => {
                        cur_pts.push((x, y));
                        cur_pt = (x, y);
                    }
                    SvgCmd::Cubic(x1, y1, x2, y2, x, y) => {
                        let (x0, y0) = cur_pt;
                        const STEPS: usize = 10;
                        for s in 1..=STEPS {
                            let t = s as f32 / STEPS as f32;
                            let it = 1.0 - t;
                            let px = it * it * it * x0
                                + 3.0 * it * it * t * x1
                                + 3.0 * it * t * t * x2
                                + t * t * t * x;
                            let py = it * it * it * y0
                                + 3.0 * it * it * t * y1
                                + 3.0 * it * t * t * y2
                                + t * t * t * y;
                            cur_pts.push((px, py));
                        }
                        cur_pt = (x, y);
                    }
                    SvgCmd::Close => {
                        if !cur_pts.is_empty() && cur_pt != start_pt {
                            cur_pts.push(start_pt);
                        }
                    }
                }
            }
            if cur_pts.len() >= 2 {
                polylines.push(cur_pts);
            }
        }
        self.svg_icons.insert(id, polylines.clone());
        polylines
    }

    fn create_mipmapped_bgra_srv(
        device: &ID3D11Device,
        w: u32,
        h: u32,
        base: Vec<u8>,
    ) -> Result<ID3D11ShaderResourceView> {
        let levels = build_mip_chain(w, h, base);
        let data: Vec<_> = levels.iter().map(|(lw, _, px)| (*lw * 4, px.as_slice())).collect();
        Self::create_srv_from_levels(device, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, &data)
    }

    fn get_png_srv(&mut self, id: &'static str, png_bytes: &[u8]) -> Option<(ID3D11ShaderResourceView, u32, u32)> {
        if let Some(cached) = self.bitmaps.get(id) {
            return Some(cached.clone());
        }
        let img = image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        let srv = Self::create_mipmapped_bgra_srv(&self.device, w, h, rgba_to_premul_bgra(img.as_raw())).ok()?;
        self.bitmaps.insert(id, (srv.clone(), w, h));
        Some((srv, w, h))
    }

    /// A PNG or JPEG kept with smaller copies, so it stays smooth when drawn far below its own size.
    fn get_picture_srv(&mut self, id: &'static str, bytes: &[u8]) -> Option<ID3D11ShaderResourceView> {
        if let Some((srv, ..)) = self.bitmaps.get(id) {
            return Some(srv.clone());
        }
        let img = image::load_from_memory(bytes).ok()?.to_rgba8();
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 {
            return None;
        }
        let srv = Self::create_mipmapped_bgra_srv(&self.device, w, h, rgba_to_premul_bgra(img.as_raw())).ok()?;
        self.bitmaps.insert(id, (srv.clone(), w, h));
        Some(srv)
    }

    #[allow(clippy::too_many_arguments)]
    fn get_text_cached(
        &mut self,
        font: &str,
        text: &str,
        w: f32,
        h: f32,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        scale: f32,
    ) -> CachedText {
        let w_px = (w * scale).ceil().max(1.0) as u32;
        let h_px = (h * scale).ceil().max(1.0) as u32;
        let align_k = match align {
            TextAlign::Left => 0,
            TextAlign::Center => 1,
            TextAlign::Right => 2,
        };
        let key = TextKey {
            family: font.to_string(),
            text: text.to_string(),
            size_tenths: (size * 10.0).round().max(40.0) as u32,
            weight: weight.key(),
            align: align_k,
            vcenter: true,
            w_px,
            h_px,
            scale_pct: (scale * 100.0).round() as u32,
        };
        if let Some(cached) = self.text_cache.get(&key) {
            return cached.clone();
        }
        if self.text_cache.len() >= MAX_TEXT_CACHE {
            self.text_cache.clear();
        }

        let Some(fmt) = self.get_format(font, size, weight, align, true) else {
            return CachedText::Empty;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let buf_w = (w_px as usize) + 8;
        let buf_h = (h_px as usize) + 8;
        let mut alpha = vec![0u8; buf_w * buf_h];

        unsafe {
            let Ok(layout) = self.dwrite.CreateTextLayout(&wide, &fmt, w, h) else {
                return CachedText::Empty;
            };
            let mut ctx = DrawCtx {
                factory: &self.dwrite,
                scale,
                buf_w,
                buf_h,
                alpha: &mut alpha,
            };
            let ctx_ptr = (&mut ctx as *mut DrawCtx<'_>) as *const c_void;
            let _ = layout.Draw(Some(ctx_ptr), &self.text_renderer, 0.0, 0.0);
        }

        let mut min_x = buf_w;
        let mut min_y = buf_h;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        for y in 0..buf_h {
            let row = y * buf_w;
            for x in 0..buf_w {
                if alpha[row + x] != 0 {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }

        let res = if min_x > max_x || min_y > max_y {
            CachedText::Empty
        } else {
            let tw = (max_x - min_x + 1) as u32;
            let th = (max_y - min_y + 1) as u32;
            let mut tight = Vec::with_capacity((tw * th) as usize);
            for y in min_y..=max_y {
                let row = y * buf_w;
                tight.extend_from_slice(&alpha[row + min_x..=row + max_x]);
            }
            match Self::create_srv_from_bytes(&self.device, tw, th, tw, DXGI_FORMAT_R8_UNORM, &tight) {
                Ok(srv) => CachedText::Glyphs {
                    srv,
                    off_x: min_x as f32 / scale,
                    off_y: min_y as f32 / scale,
                    w: tw as f32 / scale,
                    h: th as f32 / scale,
                },
                Err(_) => CachedText::Empty,
            }
        };
        self.text_cache.insert(key, res.clone());
        res
    }

    #[allow(clippy::too_many_arguments)]
    fn get_text_glow_cached(
        &mut self,
        font: &str,
        text: &str,
        w: f32,
        h: f32,
        size: f32,
        weight: FontWeight,
        align: TextAlign,
        scale: f32,
    ) -> CachedText {
        let w_px = (w * scale).ceil().max(1.0) as u32;
        let h_px = (h * scale).ceil().max(1.0) as u32;
        let align_k = match align {
            TextAlign::Left => 0,
            TextAlign::Center => 1,
            TextAlign::Right => 2,
        };
        let key = TextKey {
            family: font.to_string(),
            text: text.to_string(),
            size_tenths: (size * 10.0).round().max(40.0) as u32,
            weight: weight.key(),
            align: align_k,
            vcenter: true,
            w_px,
            h_px,
            scale_pct: (scale * 100.0).round() as u32,
        };
        if let Some(cached) = self.glow_cache.get(&key) {
            return cached.clone();
        }
        if self.glow_cache.len() >= MAX_TEXT_CACHE {
            self.glow_cache.clear();
        }

        let Some(fmt) = self.get_format(font, size, weight, align, true) else {
            return CachedText::Empty;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        let buf_w = (w_px as usize) + 8;
        let buf_h = (h_px as usize) + 8;
        let mut alpha = vec![0u8; buf_w * buf_h];

        unsafe {
            let Ok(layout) = self.dwrite.CreateTextLayout(&wide, &fmt, w, h) else {
                return CachedText::Empty;
            };
            let mut ctx = DrawCtx {
                factory: &self.dwrite,
                scale,
                buf_w,
                buf_h,
                alpha: &mut alpha,
            };
            let ctx_ptr = (&mut ctx as *mut DrawCtx<'_>) as *const c_void;
            let _ = layout.Draw(Some(ctx_ptr), &self.text_renderer, 0.0, 0.0);
        }

        let mut min_x = buf_w;
        let mut min_y = buf_h;
        let mut max_x = 0usize;
        let mut max_y = 0usize;
        for y in 0..buf_h {
            let row = y * buf_w;
            for x in 0..buf_w {
                if alpha[row + x] != 0 {
                    min_x = min_x.min(x);
                    min_y = min_y.min(y);
                    max_x = max_x.max(x);
                    max_y = max_y.max(y);
                }
            }
        }

        let res = if min_x > max_x || min_y > max_y {
            CachedText::Empty
        } else {
            // Halo width follows glyph size so small labels keep a letter-shaped glow instead of a solid plate
            let radius = (size * 0.13 * scale).round().clamp(2.0, 10.0) as usize;
            let pad = radius * 3;
            let core_w = max_x - min_x + 1;
            let core_h = max_y - min_y + 1;
            let gw = core_w + pad * 2;
            let gh = core_h + pad * 2;
            let mut padded = vec![0u8; gw * gh];
            for y in 0..core_h {
                let srow = (min_y + y) * buf_w + min_x;
                let drow = (y + pad) * gw + pad;
                padded[drow..drow + core_w].copy_from_slice(&alpha[srow..srow + core_w]);
            }
            let blurred = separable_gaussian_blur(&padded, gw, gh, radius, 2.1);
            match Self::create_srv_from_bytes(&self.device, gw as u32, gh as u32, gw as u32, DXGI_FORMAT_R8_UNORM, &blurred) {
                Ok(srv) => CachedText::Glyphs {
                    srv,
                    off_x: (min_x as f32 - pad as f32) / scale,
                    off_y: (min_y as f32 - pad as f32) / scale,
                    w: gw as f32 / scale,
                    h: gh as f32 / scale,
                },
                Err(_) => CachedText::Empty,
            }
        };
        self.glow_cache.insert(key, res.clone());
        res
    }
}

/// Fast 3-pass separable box blur approximating a Gaussian halo, with gain boost for thin glyph strokes.
fn separable_gaussian_blur(src: &[u8], w: usize, h: usize, radius: usize, gain: f32) -> Vec<u8> {
    if w == 0 || h == 0 || radius == 0 {
        return src.to_vec();
    }
    let mut a: Vec<f32> = src.iter().map(|&v| v as f32).collect();
    let mut b = vec![0.0f32; w * h];
    let win = (radius * 2 + 1) as f32;
    let inv_win = 1.0 / win;

    for _ in 0..3 {
        // Horizontal pass
        for y in 0..h {
            let row = y * w;
            let mut sum = 0.0f32;
            for k in 0..=radius {
                if k < w {
                    sum += a[row + k];
                }
            }
            for x in 0..w {
                let add_idx = x + radius;
                if add_idx < w && x > 0 {
                    sum += a[row + add_idx];
                }
                if x > radius {
                    sum -= a[row + x - radius - 1];
                }
                b[row + x] = sum * inv_win;
            }
        }
        // Vertical pass
        for x in 0..w {
            let mut sum = 0.0f32;
            for k in 0..=radius {
                if k < h {
                    sum += b[k * w + x];
                }
            }
            for y in 0..h {
                let add_idx = y + radius;
                if add_idx < h && y > 0 {
                    sum += b[add_idx * w + x];
                }
                if y > radius {
                    sum -= b[(y - radius - 1) * w + x];
                }
                a[y * w + x] = sum * inv_win;
            }
        }
    }

    a.into_iter()
        .map(|v| (v * gain).round().clamp(0.0, 255.0) as u8)
        .collect()
}

/// Size of a PNG or JPEG, if it can be opened.
pub fn picture_size(bytes: &[u8]) -> Option<(u32, u32)> {
    image::load_from_memory(bytes).ok().map(|i| (i.width(), i.height()))
}

/// Full D3D11 mip chain computed directly from level 0 via exact area-weighted integration,
/// avoiding compounding blur and center drift on odd dimensions.
fn build_mip_chain(w: u32, h: u32, base: Vec<u8>) -> Vec<(u32, u32, Vec<u8>)> {
    let mut levels = vec![(w, h, base)];
    let (mut lw, mut lh) = (w, h);
    while lw > 1 || lh > 1 {
        lw = (lw / 2).max(1);
        lh = (lh / 2).max(1);
        let px = downsample_premul_bgra(&levels[0].2, w as usize, h as usize, lw as usize, lh as usize);
        levels.push((lw, lh, px));
    }
    levels
}

fn downsample_premul_bgra(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    let mut out = vec![0u8; dw * dh * 4];
    let sx_scale = sw as f32 / dw as f32;
    let sy_scale = sh as f32 / dh as f32;
    for dy in 0..dh {
        let y0 = dy as f32 * sy_scale;
        let y1 = (dy + 1) as f32 * sy_scale;
        let iy0 = (y0.floor() as usize).min(sh - 1);
        let iy1 = (y1.ceil() as usize).min(sh);
        for dx in 0..dw {
            let x0 = dx as f32 * sx_scale;
            let x1 = (dx + 1) as f32 * sx_scale;
            let ix0 = (x0.floor() as usize).min(sw - 1);
            let ix1 = (x1.ceil() as usize).min(sw);
            let mut sum = [0.0f32; 4];
            let mut w_sum = 0.0f32;
            for sy in iy0..iy1 {
                let wy = ((sy + 1) as f32).min(y1) - (sy as f32).max(y0);
                if wy <= 0.0 {
                    continue;
                }
                let row = sy * sw;
                for sx in ix0..ix1 {
                    let wx = ((sx + 1) as f32).min(x1) - (sx as f32).max(x0);
                    let wt = wx * wy;
                    if wt <= 0.0 {
                        continue;
                    }
                    let at = (row + sx) * 4;
                    sum[0] += src[at] as f32 * wt;
                    sum[1] += src[at + 1] as f32 * wt;
                    sum[2] += src[at + 2] as f32 * wt;
                    sum[3] += src[at + 3] as f32 * wt;
                    w_sum += wt;
                }
            }
            if w_sum > 0.0 {
                let inv = 1.0 / w_sum;
                let a = (sum[3] * inv).round().clamp(0.0, 255.0) as u8;
                let dst = (dy * dw + dx) * 4;
                out[dst] = ((sum[0] * inv).round().clamp(0.0, 255.0) as u8).min(a);
                out[dst + 1] = ((sum[1] * inv).round().clamp(0.0, 255.0) as u8).min(a);
                out[dst + 2] = ((sum[2] * inv).round().clamp(0.0, 255.0) as u8).min(a);
                out[dst + 3] = a;
            }
        }
    }
    out
}

fn rgba_to_premul_bgra(rgba: &[u8]) -> Vec<u8> {
    let mut bgra = Vec::with_capacity(rgba.len());
    for px in rgba.as_chunks::<4>().0 {
        let a = px[3] as u32;
        bgra.push(((px[2] as u32 * a + 127) / 255) as u8);
        bgra.push(((px[1] as u32 * a + 127) / 255) as u8);
        bgra.push(((px[0] as u32 * a + 127) / 255) as u8);
        bgra.push(px[3]);
    }
    bgra
}

/// Flat stand-in for a glass box. Greys become a light veil on dark surfaces (a dark one on
/// light surfaces) as strong as the glass tint was bright; colors stay, tinted when recessed.
fn flat_fill(tint: Color, kind: GlassKind, hover: f32, is_dark: bool) -> Color {
    if kind == GlassKind::Jewel {
        return tint;
    }
    let (hi, lo) = (tint.r.max(tint.g).max(tint.b), tint.r.min(tint.g).min(tint.b));
    if hi - lo > 0.12 {
        return tint.with_alpha(tint.a * 0.22);
    }
    let lift = if kind == GlassKind::Convex { 0.07 * hover } else { 0.0 };
    let (ink, strength) = if is_dark {
        (1.0, 0.04 + 0.65 * hi)
    } else {
        (0.0, 0.05 + 0.65 * (1.0 - hi))
    };
    Color::rgba(ink, ink, ink, tint.a * (strength + lift))
}

/// Active per-frame D3D11 + DirectWrite UI drawing surface in CSS (DIP) coordinates.
pub struct Canvas<'a> {
    ui: &'a mut UiGpuRenderer,
    win_w: u32,
    win_h: u32,
    scale: f32,
    backdrop_srv: ID3D11ShaderResourceView,
    backdrop_size: (u32, u32),
    flat: bool,
    alpha: f32,
    transform: [f32; 6],
    /// Pixels per unit that text is rendered at; animated scales stretch it instead of rendering again.
    raster: f32,
    max_radius: f32,
    verts: Vec<UiVertex>,
    current_srv: Option<ID3D11ShaderResourceView>,
    scissor_stack: Vec<RECT>,
    round_clip_stack: Vec<[f32; 5]>,
    finished: bool,
}

impl<'a> Canvas<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        ui: &'a mut UiGpuRenderer,
        win_w: u32,
        win_h: u32,
        scale: f32,
        backdrop_srv: ID3D11ShaderResourceView,
        backdrop_size: (u32, u32),
        flat: bool,
    ) -> Self {
        let s = scale.max(0.5);
        Self {
            ui,
            win_w: win_w.max(2),
            win_h: win_h.max(2),
            scale: s,
            backdrop_srv,
            backdrop_size: (backdrop_size.0.max(2), backdrop_size.1.max(2)),
            flat,
            alpha: 1.0,
            transform: [s, 0.0, 0.0, s, 0.0, 0.0],
            raster: s,
            max_radius: f32::MAX,
            verts: Vec::with_capacity(1024),
            current_srv: None,
            scissor_stack: Vec::new(),
            round_clip_stack: Vec::new(),
            finished: false,
        }
    }

    pub fn finish(mut self) {
        self.flush();
        self.restore_d3d_state();
        self.finished = true;
    }

    fn restore_d3d_state(&self) {
        unsafe {
            self.ui.ctx.PSSetShaderResources(0, Some(&[None, None]));
            self.ui.ctx.OMSetBlendState(None, None, 0xFFFF_FFFF);
            self.ui.ctx.RSSetState(None);
            self.ui.ctx.IASetInputLayout(None);
        }
    }

    #[inline]
    fn xform(&self, x: f32, y: f32) -> [f32; 2] {
        let m = self.transform;
        [m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]]
    }

    #[inline]
    fn current_scale_mag(&self) -> f32 {
        (self.transform[0] * self.transform[0] + self.transform[1] * self.transform[1]).sqrt()
    }

    fn ensure_srv(&mut self, srv: Option<ID3D11ShaderResourceView>) {
        let next = srv.unwrap_or_else(|| self.ui.white_srv.clone());
        let same = self
            .current_srv
            .as_ref()
            .is_some_and(|cur| windows_core::Interface::as_raw(cur) == windows_core::Interface::as_raw(&next));
        if !same {
            self.flush();
            self.current_srv = Some(next);
        }
    }

    fn flush(&mut self) {
        if self.verts.is_empty() {
            return;
        }
        if self.alpha < 1.0 {
            for v in &mut self.verts {
                v.col[3] *= self.alpha;
            }
        }
        unsafe {
            if self.verts.len() > self.ui.vb_cap {
                let new_cap = self.verts.len().next_power_of_two();
                if let Ok(vb) = UiGpuRenderer::create_vb(&self.ui.device, new_cap) {
                    self.ui.vb = vb;
                    self.ui.vb_cap = new_cap;
                } else {
                    self.verts.clear();
                    return;
                }
            }

            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .ui
                .ctx
                .Map(&self.ui.vb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))
                .is_ok()
            {
                std::ptr::copy_nonoverlapping(
                    self.verts.as_ptr(),
                    mapped.pData as *mut UiVertex,
                    self.verts.len(),
                );
                self.ui.ctx.Unmap(&self.ui.vb, 0);
            } else {
                self.verts.clear();
                return;
            }

            let clip = self.round_clip_stack.last().copied();
            let cb_data = UiCB {
                u_vp: [
                    self.win_w as f32,
                    self.win_h as f32,
                    self.backdrop_size.0 as f32,
                    self.backdrop_size.1 as f32,
                ],
                u_clip_box: clip.map_or([0.0; 4], |c| [c[0], c[1], c[2], c[3]]),
                u_clip_params: clip.map_or([0.0, 0.0, self.scale, 0.0], |c| [c[4], 1.0, self.scale, 0.0]),
            };
            let mut cb_mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self
                .ui
                .ctx
                .Map(&self.ui.cb, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut cb_mapped))
                .is_ok()
            {
                std::ptr::copy_nonoverlapping(&cb_data, cb_mapped.pData as *mut UiCB, 1);
                self.ui.ctx.Unmap(&self.ui.cb, 0);
            }

            let scissor = self.scissor_stack.last().copied().unwrap_or(RECT {
                left: 0,
                top: 0,
                right: self.win_w as i32,
                bottom: self.win_h as i32,
            });
            let srv = self
                .current_srv
                .clone()
                .unwrap_or_else(|| self.ui.white_srv.clone());

            let stride = std::mem::size_of::<UiVertex>() as u32;
            let offset = 0u32;
            self.ui.ctx.IASetInputLayout(&self.ui.input_layout);
            self.ui.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.ui.ctx.IASetVertexBuffers(0, 1, Some(&Some(self.ui.vb.clone())), Some(&stride), Some(&offset));
            self.ui.ctx.VSSetShader(&self.ui.vs, None);
            self.ui.ctx.VSSetConstantBuffers(0, Some(&[Some(self.ui.cb.clone())]));
            self.ui.ctx.PSSetShader(&self.ui.ps, None);
            self.ui.ctx.PSSetConstantBuffers(0, Some(&[Some(self.ui.cb.clone())]));
            self.ui.ctx.PSSetSamplers(0, Some(&[Some(self.ui.sampler.clone())]));
            self.ui.ctx.PSSetShaderResources(0, Some(&[Some(srv), Some(self.backdrop_srv.clone())]));
            self.ui.ctx.OMSetBlendState(&self.ui.blend_premul, None, 0xFFFF_FFFF);
            self.ui.ctx.RSSetState(&self.ui.raster_scissor);
            self.ui.ctx.RSSetScissorRects(Some(&[scissor]));
            self.ui.ctx.Draw(self.verts.len() as u32, 0);
        }
        self.verts.clear();
    }

    #[allow(clippy::too_many_arguments)]
    fn push_quad(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        col: [f32; 4],
        ext: [f32; 4],
    ) {
        let p00 = self.xform(x0, y0);
        let p10 = self.xform(x1, y0);
        let p11 = self.xform(x1, y1);
        let p01 = self.xform(x0, y1);
        self.verts.extend_from_slice(&[
            UiVertex { pos: p00, uv: [u0, v0], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p10, uv: [u1, v0], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p11, uv: [u1, v1], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p00, uv: [u0, v0], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p11, uv: [u1, v1], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p01, uv: [u0, v1], col, ext, aux: [0.0; 4] },
        ]);
    }

    /// Text lands on whole pixels when nothing stretches it, or every letter would blur over two.
    fn push_text(&mut self, x: f32, y: f32, w: f32, h: f32, col: [f32; 4]) {
        let (m, r) = (self.transform, self.raster);
        let first = self.verts.len();
        self.push_quad(x, y, x + w, y + h, 0.0, 0.0, 1.0, 1.0, col, [0.0, 0.0, 0.0, 1.0]);
        if m[1] == 0.0 && m[2] == 0.0 && (m[0] / r - 1.0).abs() < 0.012 && (m[3] / r - 1.0).abs() < 0.012 {
            let at = self.xform(x, y).map(f32::round);
            let size = [(w * r).round(), (h * r).round()];
            for v in &mut self.verts[first..] {
                v.pos = [at[0] + v.uv[0] * size[0], at[1] + v.uv[1] * size[1]];
            }
        }
    }

    fn push_capsule_px(&mut self, ax: f32, ay: f32, bx: f32, by: f32, stroke_px: f32, col: [f32; 4]) {
        let dx = bx - ax;
        let dy = by - ay;
        let len = (dx * dx + dy * dy).sqrt();
        let r = (stroke_px * 0.5).max(0.45);
        let pad = r + 1.0;
        let (ux, uy) = if len > 1e-4 {
            (dx / len, dy / len)
        } else {
            (1.0, 0.0)
        };
        let nx = -uy;
        let ny = ux;
        let half_len = len * 0.5;
        let mx = (ax + bx) * 0.5;
        let my = (ay + by) * 0.5;
        let ext_x = half_len + pad;
        let ext = [half_len, r, 0.0, 2.0];

        let p0 = [mx - ux * ext_x + nx * pad, my - uy * ext_x + ny * pad];
        let p1 = [mx + ux * ext_x + nx * pad, my + uy * ext_x + ny * pad];
        let p2 = [mx + ux * ext_x - nx * pad, my + uy * ext_x - ny * pad];
        let p3 = [mx - ux * ext_x - nx * pad, my - uy * ext_x - ny * pad];

        self.verts.extend_from_slice(&[
            UiVertex { pos: p0, uv: [-ext_x, pad], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p1, uv: [ext_x, pad], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p2, uv: [ext_x, -pad], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p0, uv: [-ext_x, pad], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p2, uv: [ext_x, -pad], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p3, uv: [-ext_x, -pad], col, ext, aux: [0.0; 4] },
        ]);
    }

    /// Fades everything drawn after this call.
    pub fn set_alpha(&mut self, alpha: f32) {
        self.flush();
        self.alpha = alpha.clamp(0.0, 1.0);
    }

    /// Caps the corner radius of everything drawn next, for looks with square corners.
    pub fn set_max_radius(&mut self, r: f32) {
        self.max_radius = r;
    }

    /// Draws in units of `zoom` px from here on, scaled by `s` around `(cx, cy)` (given in px).
    pub fn set_zoom(&mut self, zoom: f32, cx: f32, cy: f32, s: f32) {
        let k = self.scale * s;
        self.transform = [k * zoom, 0.0, 0.0, k * zoom, self.scale * cx * (1.0 - s), self.scale * cy * (1.0 - s)];
        self.raster = self.scale * zoom;
    }

    /// Stretches and shears `[xx, xy, yx, yy]` what is drawn next, keeping `(cx, cy)` in place.
    pub fn set_warp(&mut self, cx: f32, cy: f32, m: [f32; 4]) {
        let s = self.scale;
        self.transform = [
            s * m[0],
            s * m[1],
            s * m[2],
            s * m[3],
            s * (cx - m[0] * cx - m[2] * cy),
            s * (cy - m[1] * cx - m[3] * cy),
        ];
    }

    pub fn reset_transform(&mut self) {
        let s = self.scale;
        self.transform = [s, 0.0, 0.0, s, 0.0, 0.0];
        self.raster = s;
    }

    pub fn push_clip_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32) {
        if w <= 1.0 || h <= 1.0 {
            return;
        }
        self.flush();
        let p0 = self.xform(x, y);
        let p1 = self.xform(x + w, y + h);
        let cx = (p0[0] + p1[0]) * 0.5;
        let cy = (p0[1] + p1[1]) * 0.5;
        let hx = ((p1[0] - p0[0]).abs() * 0.5).max(0.5);
        let hy = ((p1[1] - p0[1]).abs() * 0.5).max(0.5);
        let r_px = (r * self.current_scale_mag()).min(hx).min(hy);
        self.round_clip_stack.push([cx, cy, hx, hy, r_px]);
    }

    pub fn pop_clip(&mut self) {
        if !self.round_clip_stack.is_empty() {
            self.flush();
            self.round_clip_stack.pop();
        }
    }

    pub fn push_clip_rect(&mut self, x: f32, y: f32, w: f32, h: f32) {
        self.flush();
        let p0 = self.xform(x, y);
        let p1 = self.xform(x + w.max(0.0), y + h.max(0.0));
        let mut r = RECT {
            left: p0[0].floor().max(0.0) as i32,
            top: p0[1].floor().max(0.0) as i32,
            right: p1[0].ceil().min(self.win_w as f32) as i32,
            bottom: p1[1].ceil().min(self.win_h as f32) as i32,
        };
        if let Some(prev) = self.scissor_stack.last() {
            r.left = r.left.max(prev.left);
            r.top = r.top.max(prev.top);
            r.right = r.right.min(prev.right).max(r.left);
            r.bottom = r.bottom.min(prev.bottom).max(r.top);
        }
        self.scissor_stack.push(r);
    }

    pub fn pop_clip_rect(&mut self) {
        if !self.scissor_stack.is_empty() {
            self.flush();
            self.scissor_stack.pop();
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_png_tinted(
        &mut self,
        id: &'static str,
        png_bytes: &[u8],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        tint: Color,
    ) {
        let op = tint.a.clamp(0.0, 1.0);
        if op <= 0.002 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let Some((srv, _, _)) = self.ui.get_png_srv(id, png_bytes) else {
            return;
        };
        self.ensure_srv(Some(srv));
        self.push_quad(x, y, x + w, y + h, 0.0, 0.0, 1.0, 1.0, tint.with_alpha(op).to_arr(), [0.0; 4]);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_png_tinted_rotated(
        &mut self,
        id: &'static str,
        png_bytes: &[u8],
        cx: f32,
        cy: f32,
        w: f32,
        h: f32,
        angle_deg: f32,
        tint: Color,
    ) {
        let op = tint.a.clamp(0.0, 1.0);
        if op <= 0.002 || w <= 0.0 || h <= 0.0 {
            return;
        }
        let Some((srv, _, _)) = self.ui.get_png_srv(id, png_bytes) else {
            return;
        };
        self.ensure_srv(Some(srv));
        let hw = w * 0.5;
        let hh = h * 0.5;
        let (sin_a, cos_a) = angle_deg.to_radians().sin_cos();
        let rot = |dx: f32, dy: f32| self.xform(cx + dx * cos_a - dy * sin_a, cy + dx * sin_a + dy * cos_a);
        let p00 = rot(-hw, -hh);
        let p10 = rot(hw, -hh);
        let p11 = rot(hw, hh);
        let p01 = rot(-hw, hh);
        let col = tint.with_alpha(op).to_arr();
        let ext = [0.0; 4];
        self.verts.extend_from_slice(&[
            UiVertex { pos: p00, uv: [0.0, 0.0], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p10, uv: [1.0, 0.0], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p11, uv: [1.0, 1.0], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p00, uv: [0.0, 0.0], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p11, uv: [1.0, 1.0], col, ext, aux: [0.0; 4] },
            UiVertex { pos: p01, uv: [0.0, 1.0], col, ext, aux: [0.0; 4] },
        ]);
    }

    /// Draws the part `uv` (left, top, right, bottom) of a picture on a bent surface of `grid` by `grid` cells.
    /// `place` says where a point goes, given -1 to 1 rightward and upward from the middle.
    pub fn draw_picture(
        &mut self,
        id: &'static str,
        bytes: &[u8],
        uv: [f32; 4],
        grid: usize,
        alpha: f32,
        place: impl Fn(f32, f32) -> (f32, f32),
    ) {
        if alpha <= 0.002 {
            return;
        }
        let Some(srv) = self.ui.get_picture_srv(id, bytes) else {
            return;
        };
        self.ensure_srv(Some(srv));
        let col = [1.0, 1.0, 1.0, alpha.min(1.0)];
        let at = |i: usize, j: usize| {
            let (u, v) = (i as f32 / grid as f32, j as f32 / grid as f32);
            let (x, y) = place(u * 2.0 - 1.0, 1.0 - v * 2.0);
            UiVertex {
                pos: self.xform(x, y),
                uv: [uv[0] + (uv[2] - uv[0]) * u, uv[1] + (uv[3] - uv[1]) * v],
                col,
                ext: [0.0; 4],
                aux: [0.0; 4],
            }
        };
        let mut verts = Vec::with_capacity(grid * grid * 6);
        for j in 0..grid {
            for i in 0..grid {
                verts.extend([at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
            }
        }
        self.verts.append(&mut verts);
    }

    pub fn draw_line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, stroke_w: f32, color: Color) {
        if color.a <= 0.002 {
            return;
        }
        self.ensure_srv(None);
        let p0 = self.xform(x1, y1);
        let p1 = self.xform(x2, y2);
        let sw_px = stroke_w * self.current_scale_mag();
        self.push_capsule_px(p0[0], p0[1], p1[0], p1[1], sw_px, color.to_arr());
    }

    /// Draws an analytic AA clockwise circular arc starting at `start_deg` (where -90 = 12 o'clock) spanning `sweep_deg`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_arc(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        start_deg: f32,
        sweep_deg: f32,
        stroke_w: f32,
        color: Color,
    ) {
        if color.a <= 0.002 || r <= 0.5 || sweep_deg.abs() < 0.5 {
            return;
        }
        self.ensure_srv(None);
        let sweep = sweep_deg.clamp(0.5, 359.8);
        let half_sweep_rad = (sweep * 0.5).to_radians();
        let mid_rad = (start_deg + sweep * 0.5).to_radians();
        let (sin_m, cos_m) = mid_rad.sin_cos();

        let sc = self.current_scale_mag();
        let r_px = r * sc;
        let hw_px = (stroke_w * 0.5 * sc).max(0.5);
        let pad_px = hw_px + 2.0;
        let ext_r = r_px + pad_px;
        let center_px = self.xform(cx, cy);
        let ext = [r_px, hw_px, half_sweep_rad, 5.0];
        let col = color.to_arr();

        // Emit rotated bounding quad in pixel space; uv is local arc coordinates where +X points at mid_rad
        let corners = [(-ext_r, -ext_r), (ext_r, -ext_r), (ext_r, ext_r), (-ext_r, ext_r)];
        let pts: [[f32; 2]; 4] = corners.map(|(lx, ly)| {
            [
                center_px[0] + lx * cos_m - ly * sin_m,
                center_px[1] + lx * sin_m + ly * cos_m,
            ]
        });
        self.verts.extend_from_slice(&[
            UiVertex { pos: pts[0], uv: [corners[0].0, corners[0].1], col, ext, aux: [0.0; 4] },
            UiVertex { pos: pts[1], uv: [corners[1].0, corners[1].1], col, ext, aux: [0.0; 4] },
            UiVertex { pos: pts[2], uv: [corners[2].0, corners[2].1], col, ext, aux: [0.0; 4] },
            UiVertex { pos: pts[0], uv: [corners[0].0, corners[0].1], col, ext, aux: [0.0; 4] },
            UiVertex { pos: pts[2], uv: [corners[2].0, corners[2].1], col, ext, aux: [0.0; 4] },
            UiVertex { pos: pts[3], uv: [corners[3].0, corners[3].1], col, ext, aux: [0.0; 4] },
        ]);
    }

    /// True for the solid look: glass boxes, orbs, tubes and arcs draw as flat fills without glow.
    pub fn is_flat(&self) -> bool {
        self.flat
    }

    pub fn fill_round_rect(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, color: Color) {
        if color.a <= 0.002 || w <= 0.0 || h <= 0.0 {
            return;
        }
        self.ensure_srv(None);
        let sc = self.current_scale_mag();
        let (hx, hy) = (w * 0.5 * sc, h * 0.5 * sc);
        let pad = 1.0 / sc;
        self.push_quad(
            x - pad,
            y - pad,
            x + w + pad,
            y + h + pad,
            -(hx + 1.0),
            -(hy + 1.0),
            hx + 1.0,
            hy + 1.0,
            color.to_arr(),
            [hx, hy, r.min(w * 0.5).min(h * 0.5).min(self.max_radius) * sc, 9.0],
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_liquid_glass_box(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        tint: Color,
        kind: GlassKind,
        hover: f32,
        is_dark: bool,
        tint_mix: f32,
    ) {
        if tint.a <= 0.002 || w <= 1.0 || h <= 1.0 {
            return;
        }
        if self.flat {
            self.fill_round_rect(x, y, w, h, r, flat_fill(tint, kind, hover, is_dark));
            return;
        }
        self.ensure_srv(None);
        let sc = self.current_scale_mag();
        let pad_css = match kind {
            GlassKind::Convex => 11.0,
            GlassKind::Jewel => 14.0,
            GlassKind::Concave => if hover > 0.01 { 9.0 } else { 2.0 },
        };
        let hx_px = (w * 0.5) * sc;
        let hy_px = (h * 0.5) * sc;
        let r_px = r.min(w * 0.5).min(h * 0.5) * sc;
        let pad_px = pad_css * sc;

        let p00 = self.xform(x - pad_css, y - pad_css);
        let p10 = self.xform(x + w + pad_css, y - pad_css);
        let p11 = self.xform(x + w + pad_css, y + h + pad_css);
        let p01 = self.xform(x - pad_css, y + h + pad_css);
        let col = tint.to_arr();
        let ext = [hx_px, hy_px, r_px, 6.0];
        let aux = [kind.code(), hover, if is_dark { 1.0 } else { 0.0 }, tint_mix];
        let u0 = -(hx_px + pad_px);
        let u1 = hx_px + pad_px;
        let v0 = -(hy_px + pad_px);
        let v1 = hy_px + pad_px;
        self.verts.extend_from_slice(&[
            UiVertex { pos: p00, uv: [u0, v0], col, ext, aux },
            UiVertex { pos: p10, uv: [u1, v0], col, ext, aux },
            UiVertex { pos: p11, uv: [u1, v1], col, ext, aux },
            UiVertex { pos: p00, uv: [u0, v0], col, ext, aux },
            UiVertex { pos: p11, uv: [u1, v1], col, ext, aux },
            UiVertex { pos: p01, uv: [u0, v1], col, ext, aux },
        ]);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_liquid_orb(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        tint: Color,
        is_jewel: bool,
        hover: f32,
        is_dark: bool,
    ) {
        if tint.a <= 0.002 || r <= 0.4 {
            return;
        }
        if self.flat {
            self.fill_round_rect(cx - r, cy - r, r * 2.0, r * 2.0, r, tint);
            return;
        }
        self.ensure_srv(None);
        let sc = self.current_scale_mag();
        let r_px = r * sc;
        let pad_css = 10.0;
        let pad_px = pad_css * sc;
        let span_css = r + pad_css;
        let span_px = r_px + pad_px;

        let p00 = self.xform(cx - span_css, cy - span_css);
        let p10 = self.xform(cx + span_css, cy - span_css);
        let p11 = self.xform(cx + span_css, cy + span_css);
        let p01 = self.xform(cx - span_css, cy + span_css);
        let col = tint.to_arr();
        let ext = [r_px, if is_jewel { 1.0 } else { 0.0 }, if is_dark { 1.0 } else { 0.0 }, 7.0];
        let aux = [hover, 0.0, 0.0, 0.0];
        self.verts.extend_from_slice(&[
            UiVertex { pos: p00, uv: [-span_px, -span_px], col, ext, aux },
            UiVertex { pos: p10, uv: [span_px, -span_px], col, ext, aux },
            UiVertex { pos: p11, uv: [span_px, span_px], col, ext, aux },
            UiVertex { pos: p00, uv: [-span_px, -span_px], col, ext, aux },
            UiVertex { pos: p11, uv: [span_px, span_px], col, ext, aux },
            UiVertex { pos: p01, uv: [-span_px, span_px], col, ext, aux },
        ]);
    }

    pub fn draw_liquid_tube(&mut self, x: f32, y: f32, w: f32, h: f32, col: Color, alpha: f32) {
        let a = (col.a * alpha).clamp(0.0, 1.0);
        if a <= 0.002 || w <= 0.8 || h <= 0.8 {
            return;
        }
        if self.flat {
            self.fill_round_rect(x, y, w, h, w.min(h) * 0.5, col.with_alpha(a));
            return;
        }
        self.ensure_srv(None);
        let sc = self.current_scale_mag();
        let pad_css = 10.0;
        let pad_px = pad_css * sc;
        let hx_px = (w * 0.5) * sc;
        let hy_px = (h * 0.5) * sc;
        let r_px = hx_px.min(hy_px);

        let p00 = self.xform(x - pad_css, y - pad_css);
        let p10 = self.xform(x + w + pad_css, y - pad_css);
        let p11 = self.xform(x + w + pad_css, y + h + pad_css);
        let p01 = self.xform(x - pad_css, y + h + pad_css);
        let c_arr = col.with_alpha(a).to_arr();
        let ext = [hx_px, hy_px, r_px, 8.0];
        let aux = [0.0; 4];
        let u0 = -(hx_px + pad_px);
        let u1 = hx_px + pad_px;
        let v0 = -(hy_px + pad_px);
        let v1 = hy_px + pad_px;
        self.verts.extend_from_slice(&[
            UiVertex { pos: p00, uv: [u0, v0], col: c_arr, ext, aux },
            UiVertex { pos: p10, uv: [u1, v0], col: c_arr, ext, aux },
            UiVertex { pos: p11, uv: [u1, v1], col: c_arr, ext, aux },
            UiVertex { pos: p00, uv: [u0, v0], col: c_arr, ext, aux },
            UiVertex { pos: p11, uv: [u1, v1], col: c_arr, ext, aux },
            UiVertex { pos: p01, uv: [u0, v1], col: c_arr, ext, aux },
        ]);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_liquid_arc(
        &mut self,
        cx: f32,
        cy: f32,
        r: f32,
        start_deg: f32,
        sweep_deg: f32,
        stroke_w: f32,
        color: Color,
    ) {
        if self.flat {
            self.draw_arc(cx, cy, r, start_deg, sweep_deg, stroke_w, color);
            return;
        }
        if color.a <= 0.002 || r <= 0.5 || sweep_deg.abs() < 0.5 {
            return;
        }
        self.ensure_srv(None);
        let sweep = sweep_deg.clamp(0.5, 359.8);
        let half_sweep_rad = (sweep * 0.5).to_radians();
        let mid_rad = (start_deg + sweep * 0.5).to_radians();
        let (sin_m, cos_m) = mid_rad.sin_cos();

        let sc = self.current_scale_mag();
        let r_px = r * sc;
        let hw_px = (stroke_w * 0.5 * sc).max(0.5);
        let pad_px = hw_px + 12.0 * sc;
        let ext_r = r_px + pad_px;
        let center_px = self.xform(cx, cy);
        let ext = [r_px, hw_px, half_sweep_rad, 8.0];
        let aux = [1.0, 0.0, 0.0, 0.0];
        let col = color.to_arr();

        let corners = [(-ext_r, -ext_r), (ext_r, -ext_r), (ext_r, ext_r), (-ext_r, ext_r)];
        let pts: [[f32; 2]; 4] = corners.map(|(lx, ly)| {
            [
                center_px[0] + lx * cos_m - ly * sin_m,
                center_px[1] + lx * sin_m + ly * cos_m,
            ]
        });
        self.verts.extend_from_slice(&[
            UiVertex { pos: pts[0], uv: [corners[0].0, corners[0].1], col, ext, aux },
            UiVertex { pos: pts[1], uv: [corners[1].0, corners[1].1], col, ext, aux },
            UiVertex { pos: pts[2], uv: [corners[2].0, corners[2].1], col, ext, aux },
            UiVertex { pos: pts[0], uv: [corners[0].0, corners[0].1], col, ext, aux },
            UiVertex { pos: pts[2], uv: [corners[2].0, corners[2].1], col, ext, aux },
            UiVertex { pos: pts[3], uv: [corners[3].0, corners[3].1], col, ext, aux },
        ]);
    }

    pub fn fill_polygon(&mut self, pts: &[(f32, f32)], color: Color) {
        if pts.len() < 3 || color.a <= 0.002 {
            return;
        }
        self.ensure_srv(None);
        let p0 = self.xform(pts[0].0, pts[0].1);
        let col = color.to_arr();
        let ext = [0.0, 0.0, 0.0, 3.0];
        for i in 1..(pts.len() - 1) {
            let p1 = self.xform(pts[i].0, pts[i].1);
            let p2 = self.xform(pts[i + 1].0, pts[i + 1].1);
            self.verts.extend_from_slice(&[
                UiVertex { pos: p0, uv: [0.0, 0.0], col, ext, aux: [0.0; 4] },
                UiVertex { pos: p1, uv: [0.0, 0.0], col, ext, aux: [0.0; 4] },
                UiVertex { pos: p2, uv: [0.0, 0.0], col, ext, aux: [0.0; 4] },
            ]);
        }
    }

    pub fn draw_polyline(&mut self, pts: &[(f32, f32)], stroke_w: f32, color: Color) {
        if pts.len() < 2 || color.a <= 0.002 {
            return;
        }
        self.ensure_srv(None);
        let sw_px = stroke_w * self.current_scale_mag();
        let col = color.to_arr();
        for w in pts.windows(2) {
            let p0 = self.xform(w[0].0, w[0].1);
            let p1 = self.xform(w[1].0, w[1].1);
            self.push_capsule_px(p0[0], p0[1], p1[0], p1[1], sw_px, col);
        }
    }

    pub fn fill_area_curve(&mut self, pts: &[(f32, f32)], base_y: f32, color: Color) {
        if pts.len() < 2 || color.a <= 0.002 {
            return;
        }
        self.ensure_srv(None);
        let top_col = color.to_arr();
        let bot_col = color.with_alpha(0.0).to_arr();
        let ext = [0.0, 0.0, 0.0, 3.0];
        for w in pts.windows(2) {
            let (x0, y0) = w[0];
            let (x1, y1) = w[1];
            let t0 = self.xform(x0, y0);
            let t1 = self.xform(x1, y1);
            let b1 = self.xform(x1, base_y);
            let b0 = self.xform(x0, base_y);
            self.verts.extend_from_slice(&[
                UiVertex { pos: t0, uv: [0.0, 0.0], col: top_col, ext, aux: [0.0; 4] },
                UiVertex { pos: t1, uv: [0.0, 0.0], col: top_col, ext, aux: [0.0; 4] },
                UiVertex { pos: b1, uv: [0.0, 0.0], col: bot_col, ext, aux: [0.0; 4] },
                UiVertex { pos: t0, uv: [0.0, 0.0], col: top_col, ext, aux: [0.0; 4] },
                UiVertex { pos: b1, uv: [0.0, 0.0], col: bot_col, ext, aux: [0.0; 4] },
                UiVertex { pos: b0, uv: [0.0, 0.0], col: bot_col, ext, aux: [0.0; 4] },
            ]);
        }
    }

    pub fn fill_radial_glow(&mut self, cx: f32, cy: f32, radius: f32, inner_color: Color) {
        if self.flat || radius <= 1.0 || inner_color.a <= 0.002 {
            return;
        }
        self.ensure_srv(None);
        self.push_quad(
            cx - radius,
            cy - radius,
            cx + radius,
            cy + radius,
            -1.0,
            -1.0,
            1.0,
            1.0,
            inner_color.to_arr(),
            [0.0, 0.0, 0.0, 4.0],
        );
    }

    /// Draws a cached Lucide/FigCraft 24x24 SVG icon at `(x, y)` with uniform `size`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_svg_icon(
        &mut self,
        id: &'static str,
        svg: &str,
        x: f32,
        y: f32,
        size: f32,
        stroke_w: f32,
        color: Color,
    ) {
        self.draw_svg_icon_rotated(id, svg, x + size * 0.5, y + size * 0.5, size, 0.0, stroke_w, color);
    }

    /// Draws a cached Lucide/FigCraft 24x24 SVG icon centered at `(cx, cy)` rotated by `angle_deg`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_svg_icon_rotated(
        &mut self,
        id: &'static str,
        svg: &str,
        cx: f32,
        cy: f32,
        size: f32,
        angle_deg: f32,
        stroke_w: f32,
        color: Color,
    ) {
        if color.a <= 0.002 || size <= 1.0 {
            return;
        }
        let polylines = self.ui.get_svg_polylines(id, svg);
        if polylines.is_empty() {
            return;
        }
        self.ensure_srv(None);
        let sc = size / 24.0;
        let (sin_a, cos_a) = angle_deg.to_radians().sin_cos();
        let m11 = sc * cos_a;
        let m12 = sc * sin_a;
        let m21 = -sc * sin_a;
        let m22 = sc * cos_a;
        let m31 = cx - 12.0 * sc * cos_a + 12.0 * sc * sin_a;
        let m32 = cy - 12.0 * sc * sin_a - 12.0 * sc * cos_a;

        let sw_px = stroke_w * self.current_scale_mag();
        let col = color.to_arr();
        for poly in &polylines {
            for w in poly.windows(2) {
                let p0 = self.xform(m11 * w[0].0 + m21 * w[0].1 + m31, m12 * w[0].0 + m22 * w[0].1 + m32);
                let p1 = self.xform(m11 * w[1].0 + m21 * w[1].1 + m31, m12 * w[1].0 + m22 * w[1].1 + m32);
                self.push_capsule_px(p0[0], p0[1], p1[0], p1[1], sw_px, col);
            }
        }
    }

    pub fn measure_text_width(&mut self, font: &str, text: &str, size: f32, weight: FontWeight) -> f32 {
        if text.is_empty() {
            return 0.0;
        }
        let Some(fmt) = self.ui.get_format(font, size, weight, TextAlign::Left, true) else {
            return text.len() as f32 * size * 0.56;
        };
        let wide: Vec<u16> = text.encode_utf16().collect();
        unsafe {
            if let Ok(layout) = self.ui.dwrite.CreateTextLayout(&wide, &fmt, 2000.0, size * 2.0) {
                let mut metrics = DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut metrics).is_ok() {
                    return metrics.widthIncludingTrailingWhitespace;
                }
            }
        }
        text.len() as f32 * size * 0.56
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_text_font(
        &mut self,
        font: &str,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        weight: FontWeight,
        color: Color,
        align: TextAlign,
    ) {
        if text.is_empty() || color.a <= 0.002 || w <= 1.0 || h <= 1.0 {
            return;
        }
        let scale_mag = self.raster;
        let CachedText::Glyphs { srv, off_x, off_y, w: tw, h: th } =
            self.ui.get_text_cached(font, text, w, h, size, weight, align, scale_mag)
        else {
            return;
        };
        self.ensure_srv(Some(srv));
        let qx = x + off_x;
        let qy = y + off_y;
        self.push_text(qx, qy, tw, th, color.to_arr());
    }

    /// Draws crisp text in `font` with a true Gaussian-blurred luminous halo.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_glow_text_font(
        &mut self,
        font: &str,
        text: &str,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        size: f32,
        weight: FontWeight,
        color: Color,
        glow: Option<([f32; 3], f32)>,
        align: TextAlign,
    ) {
        if text.is_empty() || color.a <= 0.002 || w <= 1.0 || h <= 1.0 {
            return;
        }
        let scale_mag = self.raster;
        if let Some((rgb, intensity)) = glow
            && !self.flat
            && intensity > 0.01
            && let CachedText::Glyphs { srv, off_x, off_y, w: gw, h: gh } =
                self.ui.get_text_glow_cached(font, text, w, h, size, weight, align, scale_mag)
        {
            let inten = intensity.clamp(0.0, 1.0);
            self.ensure_srv(Some(srv));
            let gx = x + off_x;
            let gy = y + off_y;
            let halo_col = Color::from_rgb_arr(rgb, (inten * 0.92 * color.a).clamp(0.0, 0.95)).to_arr();
            self.push_quad(gx, gy, gx + gw, gy + gh, 0.0, 0.0, 1.0, 1.0, halo_col, [0.0, 0.0, 0.0, 1.0]);
        }
        let CachedText::Glyphs { srv, off_x, off_y, w: tw, h: th } =
            self.ui.get_text_cached(font, text, w, h, size, weight, align, scale_mag)
        else {
            return;
        };
        self.ensure_srv(Some(srv));
        let qx = x + off_x;
        let qy = y + off_y;
        self.push_text(qx, qy, tw, th, color.to_arr());
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_png_sprite(
        &mut self,
        id: &'static str,
        png_bytes: &[u8],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        opacity: f32,
    ) {
        let op = opacity.clamp(0.0, 1.0);
        if op <= 0.002 || w <= 0.5 || h <= 0.5 {
            return;
        }
        let Some((srv, _, _)) = self.ui.get_png_srv(id, png_bytes) else {
            return;
        };
        self.ensure_srv(Some(srv));
        self.push_quad(x, y, x + w, y + h, 0.0, 0.0, 1.0, 1.0, [1.0, 1.0, 1.0, op], [0.0; 4]);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_png_9slice(
        &mut self,
        id: &'static str,
        png_bytes: &[u8],
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        cap_x: f32,
        cap_y: f32,
        src_scale: f32,
        opacity: f32,
    ) {
        let op = opacity.clamp(0.0, 1.0);
        if op <= 0.002 || w <= 1.0 || h <= 1.0 {
            return;
        }
        let Some((srv, bw_u, bh_u)) = self.ui.get_png_srv(id, png_bytes) else {
            return;
        };
        self.ensure_srv(Some(srv));
        let bw = bw_u as f32;
        let bh = bh_u as f32;
        let cx = cap_x.min(w * 0.49);
        let cy = cap_y.min(h * 0.49);
        let sx = (cap_x * src_scale).min(bw * 0.49);
        let sy = (cap_y * src_scale).min(bh * 0.49);

        let x0 = x.round();
        let x3 = (x + w).round();
        let x1 = (x + cx).round().clamp(x0, x3);
        let x2 = (x + w - cx).round().clamp(x1, x3);
        let y0 = y.round();
        let y3 = (y + h).round();
        let y1 = (y + cy).round().clamp(y0, y3);
        let y2 = (y + h - cy).round().clamp(y1, y3);

        let dx = [x0, x1, x2, x3];
        let dy = [y0, y1, y2, y3];
        let ux = [0.0, sx / bw, (bw - sx) / bw, 1.0];
        let uy = [0.0, sy / bh, (bh - sy) / bh, 1.0];
        let col = [1.0, 1.0, 1.0, op];

        for row in 0..3 {
            if dy[row + 1] <= dy[row] + 0.05 || uy[row + 1] <= uy[row] + 0.0005 {
                continue;
            }
            for col_i in 0..3 {
                if dx[col_i + 1] <= dx[col_i] + 0.05 || ux[col_i + 1] <= ux[col_i] + 0.0005 {
                    continue;
                }
                self.push_quad(
                    dx[col_i],
                    dy[row],
                    dx[col_i + 1],
                    dy[row + 1],
                    ux[col_i],
                    uy[row],
                    ux[col_i + 1],
                    uy[row + 1],
                    col,
                    [0.0; 4],
                );
            }
        }
    }
}

impl Drop for Canvas<'_> {
    fn drop(&mut self) {
        if !self.finished {
            self.flush();
            self.restore_d3d_state();
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum SvgCmd {
    Move(f32, f32),
    Line(f32, f32),
    Cubic(f32, f32, f32, f32, f32, f32),
    Close,
}

fn parse_svg_paths(svg: &str) -> Vec<Vec<SvgCmd>> {
    let clean = if let Some(idx) = svg.find("<defs") {
        &svg[..idx]
    } else {
        svg
    };
    let mut out = Vec::new();
    let mut rest = clean;
    while let Some(pos) = rest.find("<path") {
        rest = &rest[pos + 5..];
        let Some(end) = rest.find('>') else { break };
        let tag = &rest[..end];
        rest = &rest[end + 1..];

        let mat = extract_attr(tag, "transform")
            .and_then(parse_svg_matrix)
            .unwrap_or([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        if let Some(d) = extract_attr(tag, "d") {
            let cmds = parse_path_d(d, mat);
            if !cmds.is_empty() {
                out.push(cmds);
            }
        }
    }
    out
}

fn extract_attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{name}=\"");
    let mut offset = 0usize;
    while let Some(rel) = tag[offset..].find(&needle) {
        let idx = offset + rel;
        let boundary_ok = idx == 0 || tag.as_bytes()[idx - 1].is_ascii_whitespace();
        if boundary_ok {
            let start = idx + needle.len();
            let end = tag[start..].find('"')?;
            return Some(&tag[start..start + end]);
        }
        offset = idx + needle.len();
    }
    None
}

fn parse_svg_matrix(t: &str) -> Option<[f32; 6]> {
    let inner = t.strip_prefix("matrix(")?.strip_suffix(')')?;
    let nums: Vec<f32> = inner
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
        .filter_map(|s| s.parse::<f32>().ok())
        .collect();
    if nums.len() == 6 {
        Some([nums[0], nums[1], nums[2], nums[3], nums[4], nums[5]])
    } else {
        None
    }
}

fn apply_mat(m: [f32; 6], x: f32, y: f32) -> (f32, f32) {
    (m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn parse_path_d(d: &str, m: [f32; 6]) -> Vec<SvgCmd> {
    #[derive(Clone, Copy)]
    enum Tok {
        Cmd(char),
        Num(f32),
    }
    let mut toks = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if b.is_ascii_whitespace() || b == b',' {
            i += 1;
            continue;
        }
        if b.is_ascii_alphabetic() {
            toks.push(Tok::Cmd(b as char));
            i += 1;
            continue;
        }
        let start = i;
        if b == b'-' || b == b'+' {
            i += 1;
        }
        let mut seen_dot = false;
        while i < bytes.len() {
            let c = bytes[i];
            if c.is_ascii_digit() {
                i += 1;
            } else if c == b'.' && !seen_dot {
                seen_dot = true;
                i += 1;
            } else {
                break;
            }
        }
        if let Ok(v) = d[start..i].parse::<f32>() {
            toks.push(Tok::Num(v));
        } else {
            i += 1;
        }
    }

    let mut cmds = Vec::new();
    let mut ti = 0;
    let mut cur = 'M';
    while ti < toks.len() {
        if let Tok::Cmd(c) = toks[ti] {
            cur = c;
            ti += 1;
            if cur == 'Z' || cur == 'z' {
                cmds.push(SvgCmd::Close);
                continue;
            }
        }
        match cur {
            'M' | 'L' => {
                if ti + 1 < toks.len()
                    && let (Tok::Num(x), Tok::Num(y)) = (toks[ti], toks[ti + 1])
                {
                    ti += 2;
                    let (tx, ty) = apply_mat(m, x, y);
                    if cur == 'M' {
                        cmds.push(SvgCmd::Move(tx, ty));
                        cur = 'L';
                    } else {
                        cmds.push(SvgCmd::Line(tx, ty));
                    }
                } else {
                    ti += 1;
                }
            }
            'C' => {
                if ti + 5 < toks.len()
                    && let (
                        Tok::Num(x1),
                        Tok::Num(y1),
                        Tok::Num(x2),
                        Tok::Num(y2),
                        Tok::Num(x),
                        Tok::Num(y),
                    ) = (
                        toks[ti],
                        toks[ti + 1],
                        toks[ti + 2],
                        toks[ti + 3],
                        toks[ti + 4],
                        toks[ti + 5],
                    )
                {
                    ti += 6;
                    let (tx1, ty1) = apply_mat(m, x1, y1);
                    let (tx2, ty2) = apply_mat(m, x2, y2);
                    let (tx, ty) = apply_mat(m, x, y);
                    cmds.push(SvgCmd::Cubic(tx1, ty1, tx2, ty2, tx, ty));
                } else {
                    ti += 1;
                }
            }
            _ => ti += 1,
        }
    }
    cmds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_figcraft_svg_paths_and_ignores_clippath_defs() {
        let sample = r##"<svg width="24" height="24"><g><path transform="matrix(1 0 0 1 9 9)" d="M6 3C6 4.657 4.657 6 3 6C1.343 6 0 4.657 0 3"/></g><defs><clipPath id="clip1"><path d="M0 0L24 0L24 24L0 24Z"/></clipPath></defs></svg>"##;
        let paths = parse_svg_paths(sample);
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0][0], SvgCmd::Move(15.0, 12.0));
    }

    #[test]
    fn premultiplied_bgra_conversion_is_exact() {
        let rgba = [200u8, 100, 50, 128];
        let bgra = rgba_to_premul_bgra(&rgba);
        assert_eq!(bgra[3], 128);
        assert_eq!(bgra[0], ((50u32 * 128 + 127) / 255) as u8);
        assert_eq!(bgra[1], ((100u32 * 128 + 127) / 255) as u8);
        assert_eq!(bgra[2], ((200u32 * 128 + 127) / 255) as u8);
    }

    #[test]
    fn extract_attr_ignores_suffix_collision_like_id_before_d() {
        let svg = r##"<svg width="24" height="24"><path id="icon" d="M2 3L10 11Z"/></svg>"##;
        let paths = parse_svg_paths(svg);
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0][0], SvgCmd::Move(2.0, 3.0));
    }

    #[test]
    fn gaussian_blur_spreads_alpha_smoothly() {
        let mut src = vec![0u8; 15 * 15];
        src[7 * 15 + 7] = 255;
        let blurred = separable_gaussian_blur(&src, 15, 15, 2, 8.0);
        assert!(blurred[7 * 15 + 7] > blurred[7 * 15 + 9]);
        assert!(blurred[7 * 15 + 9] > 0);
        assert_eq!(blurred[7 * 15 + 9], blurred[7 * 15 + 5]);
        assert_eq!(blurred[9 * 15 + 7], blurred[5 * 15 + 7]);
        assert_eq!(blurred[0], 0);
    }

    #[test]
    fn mip_chain_preserves_symmetry_and_coverage_on_odd_sizes() {
        // 72x72 centered symmetric white ring (like a 24x24 Lucide icon at 3x)
        let mut base = vec![0u8; 72 * 72 * 4];
        for y in 0..72 {
            for x in 0..72 {
                if ((18..54).contains(&x) && (y == 18 || y == 53)) || ((18..54).contains(&y) && (x == 18 || x == 53)) {
                    let at = (y * 72 + x) * 4;
                    base[at..at + 4].copy_from_slice(&[255, 255, 255, 255]);
                }
            }
        }
        let chain = build_mip_chain(72, 72, base);
        let dims: Vec<(u32, u32)> = chain.iter().map(|(w, h, _)| (*w, *h)).collect();
        assert_eq!(dims, vec![(72, 72), (36, 36), (18, 18), (9, 9), (4, 4), (2, 2), (1, 1)]);
        // 9x9 and 4x4 levels stay symmetric and non-empty
        for &(w, _, ref px) in &chain[3..=4] {
            let w = w as usize;
            assert!(px.as_chunks::<4>().0.iter().any(|c| c[3] > 0));
            for y in 0..w {
                for x in 0..w {
                    let a = px[(y * w + x) * 4 + 3];
                    let mx = px[(y * w + (w - 1 - x)) * 4 + 3];
                    let my = px[((w - 1 - y) * w + x) * 4 + 3];
                    assert_eq!(a, mx, "horizontal asymmetry at {w}x{w} ({x},{y})");
                    assert_eq!(a, my, "vertical asymmetry at {w}x{w} ({x},{y})");
                }
            }
        }
    }

    #[test]
    fn goldman_ui_font_loads_into_private_collection() {
        unsafe {
            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED).unwrap();
            let (collection, loader) = load_ui_fonts(&dwrite).unwrap();
            let mut idx = 0u32;
            let mut exists = BOOL(0);
            collection.FindFamilyName(w!("GoldmanUI"), &mut idx, &mut exists).unwrap();
            assert!(exists.as_bool(), "GoldmanUI family should exist in private collection");
            let _ = dwrite.UnregisterFontFileLoader(&loader);
        }
    }
}
