//! Direct3D 11 + DirectComposition + DXGI Desktop Duplication HyperGlass renderer.
//! Samples the live desktop behind the island through `hyperglass.hlsl`.

#![allow(unsafe_op_in_unsafe_fn)]

use anyhow::{Context, Result, anyhow};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_11_0, D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST,
    D3D_SRV_DIMENSION_TEXTURE2D,
};
use windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_CONSTANT_BUFFER, D3D11_BIND_RENDER_TARGET, D3D11_BIND_SHADER_RESOURCE,
    D3D11_BUFFER_DESC, D3D11_CPU_ACCESS_WRITE,
    D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_FILTER_MIN_MAG_MIP_LINEAR, 
    D3D11_MAP_WRITE_DISCARD, D3D11_MAPPED_SUBRESOURCE, D3D11_RENDER_TARGET_VIEW_DESC,
    D3D11_RTV_DIMENSION_TEXTURE2D, D3D11_SAMPLER_DESC, D3D11_SDK_VERSION,
    D3D11_SHADER_RESOURCE_VIEW_DESC, D3D11_SUBRESOURCE_DATA, D3D11_TEX2D_RTV, D3D11_TEX2D_SRV,
    D3D11_TEXTURE_ADDRESS_CLAMP, D3D11_TEXTURE2D_DESC, D3D11_USAGE_DEFAULT, D3D11_USAGE_DYNAMIC,
    D3D11_CULL_NONE, D3D11_FILL_SOLID, D3D11_RASTERIZER_DESC,
    D3D11_VIEWPORT, D3D11CreateDevice, ID3D11RasterizerState, ID3D11Buffer, ID3D11Device,
    ID3D11DeviceContext, ID3D11PixelShader, ID3D11RenderTargetView, ID3D11SamplerState,
    ID3D11ShaderResourceView, ID3D11Texture2D, ID3D11VertexShader,
};
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO, DXGI_SCALING_STRETCH,
    DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT,
    IDXGIDevice, IDXGIFactory2, IDXGIOutput1, IDXGIOutputDuplication, IDXGIResource,
    IDXGISwapChain1,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowRect;
use windows_core::Interface;

use crate::canvas::{Canvas, UiGpuRenderer};
use crate::{GlassOptions, LookParams};

const SHADER_SRC: &str = include_str!("hyperglass.hlsl");
const MIP_LEVELS: u32 = 6;
/// Most points a free-form outline can have.
const MAX_POINTS: usize = 160;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct GlassCB {
    u_win: [f32; 4],
    u_reg: [f32; 4],
    u_shape: [f32; 4],
    u_optics: [f32; 4],
    u_frost: [f32; 4],
    u_rim: [f32; 4],
    u_shadow: [f32; 4],
    u_tint: [f32; 4],
    u_sub: [f32; 4],
    u_pass: [f32; 4],
    u_glow: [f32; 4],
    u_corners: [f32; 4],
    u_wall: [f32; 4],
    u_border: [f32; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct OutlineCB([[f32; 2]; MAX_POINTS]);

pub struct GpuRenderer {
    device: ID3D11Device,
    ctx: ID3D11DeviceContext,
    factory: IDXGIFactory2,
    dcomp: IDCompositionDevice,
    ui: UiGpuRenderer,
    vs: ID3D11VertexShader,
    ps_crop: ID3D11PixelShader,
    ps_down: ID3D11PixelShader,
    ps_glass: ID3D11PixelShader,
    sampler: ID3D11SamplerState,
    cb: ID3D11Buffer,
    outline_cb: ID3D11Buffer,
    raster: ID3D11RasterizerState,
    dupl: Option<IDXGIOutputDuplication>,
    desktop_copy: Option<ID3D11Texture2D>,
    desktop_srv: Option<ID3D11ShaderResourceView>,
    fallback_srv: ID3D11ShaderResourceView,
    desktop_size: (u32, u32),
    desktop_origin: (i32, i32),
    desktop_gen: u64,
}

pub struct WindowSurface {
    pub hwnd: isize,
    pub swapchain: IDXGISwapChain1,
    pub rtv: ID3D11RenderTargetView,
    pub _target: IDCompositionTarget,
    pub _visual: IDCompositionVisual,
    pub size: (u32, u32),
    pub region_tex: Option<ID3D11Texture2D>,
    pub region_srv: Option<ID3D11ShaderResourceView>,
    pub region_rtvs: Vec<ID3D11RenderTargetView>,
    pub region_srvs: Vec<ID3D11ShaderResourceView>,
    pub region_size: (u32, u32),
    pub last_desktop_gen: u64,
    pub last_crop_key: Option<(i32, i32, u32, u32)>,
    /// Part of the region pyramid that holds current pixels.
    last_crop_area: RECT,
}

/// `[l, t, r, b]` grown by `pad` and cut to the window.
fn grown(b: [f32; 4], pad: f32, w: u32, h: u32) -> RECT {
    let r = RECT {
        left: ((b[0] - pad).floor() as i32).clamp(0, w as i32),
        top: ((b[1] - pad).floor() as i32).clamp(0, h as i32),
        right: ((b[2] + pad).ceil() as i32).clamp(0, w as i32),
        bottom: ((b[3] + pad).ceil() as i32).clamp(0, h as i32),
    };
    RECT { right: r.right.max(r.left), bottom: r.bottom.max(r.top), ..r }
}

fn compile_shader(entry: &str, target: &str) -> Result<Vec<u8>> {
    unsafe {
        let mut blob = None;
        let mut err = None;
        let entry_c = std::ffi::CString::new(entry)?;
        let target_c = std::ffi::CString::new(target)?;
        let hr = D3DCompile(
            SHADER_SRC.as_ptr() as *const _,
            SHADER_SRC.len(),
            None,
            None,
            None,
            windows_core::PCSTR(entry_c.as_ptr() as *const u8),
            windows_core::PCSTR(target_c.as_ptr() as *const u8),
            0,
            0,
            &mut blob,
            Some(&mut err),
        );
        if hr.is_err() {
            let msg = err
                .map(|b| {
                    let text = std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize());
                    String::from_utf8_lossy(text).into_owned()
                })
                .unwrap_or_else(|| format!("{hr:?}"));
            return Err(anyhow!("D3DCompile {entry} failed: {msg}"));
        }
        let b = blob.ok_or_else(|| anyhow!("D3DCompile returned empty blob"))?;
        let slice =
            std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize());
        Ok(slice.to_vec())
    }
}

impl GpuRenderer {
    pub fn new() -> Result<Self> {
        unsafe {
            let levels = [D3D_FEATURE_LEVEL_11_0];
            let mut device = None;
            let mut ctx = None;
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                windows::Win32::Foundation::HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                Some(&levels),
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut ctx),
            )
            .context("D3D11CreateDevice failed")?;

            let device = device.ok_or_else(|| anyhow!("null D3D11 device"))?;
            let ctx = ctx.ok_or_else(|| anyhow!("null D3D11 context"))?;
            let dxgi_dev: IDXGIDevice = device.cast()?;
            let adapter = dxgi_dev.GetAdapter()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi_dev)?;

            let vs_bc = compile_shader("VSFull", "vs_5_0")?;
            let crop_bc = compile_shader("PSCrop", "ps_5_0")?;
            let down_bc = compile_shader("PSDown", "ps_5_0")?;
            let glass_bc = compile_shader("PSGlass", "ps_5_0")?;

            let mut vs = None;
            device.CreateVertexShader(&vs_bc, None, Some(&mut vs))?;
            let mut ps_crop = None;
            device.CreatePixelShader(&crop_bc, None, Some(&mut ps_crop))?;
            let mut ps_down = None;
            device.CreatePixelShader(&down_bc, None, Some(&mut ps_down))?;
            let mut ps_glass = None;
            device.CreatePixelShader(&glass_bc, None, Some(&mut ps_glass))?;

            let samp_desc = D3D11_SAMPLER_DESC {
                Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR,
                AddressU: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressV: D3D11_TEXTURE_ADDRESS_CLAMP,
                AddressW: D3D11_TEXTURE_ADDRESS_CLAMP,
                MinLOD: 0.0,
                MaxLOD: f32::MAX,
                ..Default::default()
            };
            let mut sampler = None;
            device.CreateSamplerState(&samp_desc, Some(&mut sampler))?;

            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: std::mem::size_of::<GlassCB>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut cb = None;
            device.CreateBuffer(&cb_desc, None, Some(&mut cb))?;

            let outline_desc = D3D11_BUFFER_DESC { ByteWidth: std::mem::size_of::<OutlineCB>() as u32, ..cb_desc };
            let mut outline_cb = None;
            device.CreateBuffer(&outline_desc, None, Some(&mut outline_cb))?;

            let raster_desc = D3D11_RASTERIZER_DESC {
                FillMode: D3D11_FILL_SOLID,
                CullMode: D3D11_CULL_NONE,
                ScissorEnable: true.into(),
                DepthClipEnable: true.into(),
                ..Default::default()
            };
            let mut raster = None;
            device.CreateRasterizerState(&raster_desc, Some(&mut raster))?;

            let fb_pixel: [u8; 4] = [26, 24, 24, 255]; // BGRA dark neutral
            let fb_desc = D3D11_TEXTURE2D_DESC {
                Width: 1,
                Height: 1,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            let fb_init = D3D11_SUBRESOURCE_DATA {
                pSysMem: fb_pixel.as_ptr() as *const _,
                SysMemPitch: 4,
                SysMemSlicePitch: 4,
            };
            let mut fb_tex = None;
            device.CreateTexture2D(&fb_desc, Some(&fb_init), Some(&mut fb_tex))?;
            let mut fb_srv = None;
            device.CreateShaderResourceView(&fb_tex.unwrap(), None, Some(&mut fb_srv))?;

            let ui = UiGpuRenderer::new(&device, &ctx)?;
            let mut renderer = Self {
                device,
                ctx,
                factory,
                dcomp,
                ui,
                vs: vs.unwrap(),
                ps_crop: ps_crop.unwrap(),
                ps_down: ps_down.unwrap(),
                ps_glass: ps_glass.unwrap(),
                sampler: sampler.unwrap(),
                cb: cb.unwrap(),
                outline_cb: outline_cb.unwrap(),
                raster: raster.unwrap(),
                dupl: None,
                desktop_copy: None,
                desktop_srv: None,
                fallback_srv: fb_srv.unwrap(),
                desktop_size: (0, 0),
                desktop_origin: (0, 0),
                desktop_gen: 0,
            };
            let _ = renderer.init_duplication();
            Ok(renderer)
        }
    }

    fn init_duplication(&mut self) -> Result<()> {
        unsafe {
            let dxgi_dev: IDXGIDevice = self.device.cast()?;
            let adapter = dxgi_dev.GetAdapter()?;
            // Pick the DXGI output whose DesktopCoordinates covers the primary monitor (0, 0)
            // rather than blindly taking EnumOutputs(0) which may be a secondary monitor.
            let mut chosen = None;
            let mut origin = (0i32, 0i32);
            let mut idx = 0u32;
            while let Ok(output) = adapter.EnumOutputs(idx) {
                idx += 1;
                if let Ok(desc) = output.GetDesc() {
                    let r = desc.DesktopCoordinates;
                    let is_primary = r.left <= 0 && r.right > 0 && r.top <= 0 && r.bottom > 0;
                    if is_primary {
                        chosen = Some(output);
                        origin = (r.left, r.top);
                        break;
                    }
                    if chosen.is_none() {
                        chosen = Some(output);
                        origin = (r.left, r.top);
                    }
                }
            }
            let output = chosen.ok_or_else(|| anyhow!("no DXGI output found"))?;
            let output1: IDXGIOutput1 = output.cast()?;
            let dupl = output1.DuplicateOutput(&self.device)?;
            self.dupl = Some(dupl);
            self.desktop_origin = origin;
            Ok(())
        }
    }

    pub fn create_surface(&self, hwnd: isize, w: u32, h: u32) -> Result<WindowSurface> {
        unsafe {
            let w = w.max(2);
            let h = h.max(2);
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: w,
                Height: h,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                ..Default::default()
            };
            let swapchain = self.factory.CreateSwapChainForComposition(&self.device, &desc, None)?;
            let backbuf: ID3D11Texture2D = swapchain.GetBuffer(0)?;
            let mut rtv = None;
            self.device.CreateRenderTargetView(&backbuf, None, Some(&mut rtv))?;

            let target = self
                .dcomp
                .CreateTargetForHwnd(HWND(hwnd as *mut _), true)
                .or_else(|_| self.dcomp.CreateTargetForHwnd(HWND(hwnd as *mut _), false))
                .context("CreateTargetForHwnd failed")?;
            let visual = self.dcomp.CreateVisual()?;
            visual.SetContent(&swapchain)?;
            target.SetRoot(&visual)?;
            self.dcomp.Commit()?;

            Ok(WindowSurface {
                hwnd,
                swapchain,
                rtv: rtv.unwrap(),
                _target: target,
                _visual: visual,
                size: (w, h),
                region_tex: None,
                region_srv: None,
                region_rtvs: Vec::new(),
                region_srvs: Vec::new(),
                region_size: (0, 0),
                last_desktop_gen: u64::MAX,
                last_crop_key: None,
                last_crop_area: RECT::default(),
            })
        }
    }

    fn ensure_surface_size(&self, surf: &mut WindowSurface, w: u32, h: u32) -> Result<()> {
        let w = w.max(2);
        let h = h.max(2);
        if surf.size == (w, h) {
            return Ok(());
        }
        unsafe {
            self.ctx.OMSetRenderTargets(None, None);
            // Replace RTV before resizing buffers
            drop(std::mem::replace(
                &mut surf.rtv,
                self.create_dummy_rtv()?,
            ));
            surf.swapchain
                .ResizeBuffers(2, w, h, DXGI_FORMAT_B8G8R8A8_UNORM, Default::default())?;
            let backbuf: ID3D11Texture2D = surf.swapchain.GetBuffer(0)?;
            let mut rtv = None;
            self.device.CreateRenderTargetView(&backbuf, None, Some(&mut rtv))?;
            surf.rtv = rtv.unwrap();
            surf.size = (w, h);
            let _ = self.dcomp.Commit();
        }
        Ok(())
    }

    fn create_dummy_rtv(&self) -> Result<ID3D11RenderTargetView> {
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: 2,
                Height: 2,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
                ..Default::default()
            };
            let mut tex = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let mut rtv = None;
            self.device.CreateRenderTargetView(&tex.unwrap(), None, Some(&mut rtv))?;
            Ok(rtv.unwrap())
        }
    }

    fn ensure_region_pyramid(&self, surf: &mut WindowSurface, w: u32, h: u32) -> Result<()> {
        let rw = w.max(64);
        let rh = h.max(64);
        if surf.region_size == (rw, rh) && surf.region_tex.is_some() {
            return Ok(());
        }
        unsafe {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: rw,
                Height: rh,
                MipLevels: MIP_LEVELS,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                ..Default::default()
            };
            let mut tex = None;
            self.device.CreateTexture2D(&desc, None, Some(&mut tex))?;
            let tex = tex.unwrap();

            let mut full_srv = None;
            self.device.CreateShaderResourceView(&tex, None, Some(&mut full_srv))?;

            let mut rtvs = Vec::with_capacity(MIP_LEVELS as usize);
            let mut srvs = Vec::with_capacity(MIP_LEVELS as usize);
            for mip in 0..MIP_LEVELS {
                let rtv_desc = D3D11_RENDER_TARGET_VIEW_DESC {
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    ViewDimension: D3D11_RTV_DIMENSION_TEXTURE2D,
                    Anonymous: windows::Win32::Graphics::Direct3D11::D3D11_RENDER_TARGET_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_RTV { MipSlice: mip },
                    },
                };
                let mut rtv = None;
                self.device
                    .CreateRenderTargetView(&tex, Some(&rtv_desc), Some(&mut rtv))?;
                rtvs.push(rtv.unwrap());

                let srv_desc = D3D11_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D,
                    Anonymous: windows::Win32::Graphics::Direct3D11::D3D11_SHADER_RESOURCE_VIEW_DESC_0 {
                        Texture2D: D3D11_TEX2D_SRV {
                            MostDetailedMip: mip,
                            MipLevels: 1,
                        },
                    },
                };
                let mut srv = None;
                self.device
                    .CreateShaderResourceView(&tex, Some(&srv_desc), Some(&mut srv))?;
                srvs.push(srv.unwrap());
            }

            surf.region_tex = Some(tex);
            surf.region_srv = full_srv;
            surf.region_rtvs = rtvs;
            surf.region_srvs = srvs;
            surf.region_size = (rw, rh);
        }
        Ok(())
    }

    /// Drops the active DXGI output duplication so the next capture starts on a clean frame
    /// (used after lifting and restoring `WDA_EXCLUDEFROMCAPTURE` during screen snips).
    pub fn reset_duplication(&mut self) {
        self.dupl = None;
        self.desktop_gen = self.desktop_gen.wrapping_add(1);
    }

    /// Captures the latest desktop frame from DXGI Desktop Duplication.
    /// Returns `(has_valid_frame, desktop_pixels_changed)`.
    pub fn capture_desktop_status(&mut self) -> (bool, bool) {
        if self.dupl.is_none() && self.init_duplication().is_err() {
            return (false, false);
        }
        let Some(dupl) = self.dupl.as_ref() else {
            return (false, false);
        };
        unsafe {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res: Option<IDXGIResource> = None;
            let wait_ms = if self.desktop_srv.is_none() { 50 } else { 0 };
            let hr = dupl.AcquireNextFrame(wait_ms, &mut info, &mut res);
            if let Err(e) = hr {
                if e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                    return (self.desktop_srv.is_some(), false);
                }
                if e.code() == DXGI_ERROR_ACCESS_LOST {
                    self.dupl = None;
                }
                return (self.desktop_srv.is_some(), false);
            }

            if info.LastPresentTime == 0 && self.desktop_srv.is_some() {
                let _ = dupl.ReleaseFrame();
                return (true, false);
            }

            let mut updated = false;
            if let Some(res) = res
                && let Ok(src) = res.cast::<ID3D11Texture2D>()
            {
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                src.GetDesc(&mut desc);
                if self.desktop_size != (desc.Width, desc.Height) || self.desktop_copy.is_none() {
                    let copy_desc = D3D11_TEXTURE2D_DESC {
                        Width: desc.Width,
                        Height: desc.Height,
                        MipLevels: 1,
                        ArraySize: 1,
                        Format: desc.Format,
                        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                        Usage: D3D11_USAGE_DEFAULT,
                        BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                        ..Default::default()
                    };
                    let mut copy = None;
                    if self.device.CreateTexture2D(&copy_desc, None, Some(&mut copy)).is_ok() {
                        let copy = copy.unwrap();
                        let mut srv = None;
                        if self.device.CreateShaderResourceView(&copy, None, Some(&mut srv)).is_ok()
                        {
                            self.desktop_copy = Some(copy);
                            self.desktop_srv = srv;
                            self.desktop_size = (desc.Width, desc.Height);
                        }
                    }
                }
                if let Some(dst) = &self.desktop_copy {
                    self.ctx.CopyResource(dst, &src);
                    self.desktop_gen = self.desktop_gen.wrapping_add(1);
                    updated = true;
                }
            }
            let _ = dupl.ReleaseFrame();
            (self.desktop_srv.is_some(), updated)
        }
    }

    fn write_cb(&self, data: &GlassCB) {
        self.write_buffer(&self.cb, data);
    }

    fn write_buffer<T: Copy>(&self, buffer: &ID3D11Buffer, data: &T) {
        unsafe {
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            if self.ctx.Map(buffer, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped)).is_ok() {
                std::ptr::copy_nonoverlapping(data, mapped.pData as *mut T, 1);
                self.ctx.Unmap(buffer, 0);
            }
        }
    }

    /// Single-swapchain frame render: draws HyperGlass (`hyperglass.hlsl`) to the backbuffer,
    /// then draws pure D3D11 + DirectWrite UI onto the exact same backbuffer, then executes ONE `Present`.
    /// `outline` replaces the rounded box in `opts.shape` with a closed shape of at most 160 points, in
    /// CSS px from the window's corner.
    /// An error means the GPU device was lost: drop the renderer and its surfaces, then recreate them.
    pub fn render_with_ui(
        &mut self,
        surf: &mut WindowSurface,
        opts: &GlassOptions,
        look: &LookParams,
        outline: Option<&[[f32; 2]]>,
        vsync: bool,
        draw_ui: impl FnOnce(&mut Canvas<'_>),
    ) -> Result<()> {
        let mut rect = RECT::default();
        unsafe {
            let _ = GetWindowRect(HWND(surf.hwnd as *mut _), &mut rect);
        }
        let win_w = (rect.right - rect.left).max(2) as u32;
        let win_h = (rect.bottom - rect.top).max(2) as u32;
        self.ensure_surface_size(surf, win_w, win_h)?;
        self.ensure_region_pyramid(surf, win_w, win_h)?;

        let scale = opts.scale.max(0.5);
        let mut bounds = [opts.shape[0], opts.shape[1], opts.shape[0] + opts.shape[2], opts.shape[1] + opts.shape[3]];
        if let Some(points) = outline {
            bounds = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for p in points {
                let (x, y) = (p[0] * scale, p[1] * scale);
                bounds = [bounds[0].min(x), bounds[1].min(y), bounds[2].max(x), bounds[3].max(y)];
            }
        }
        let [sx, sy] = [bounds[0], bounds[1]];
        let (sw, sh) = (bounds[2] - bounds[0], bounds[3] - bounds[1]);
        let points = outline.map_or(0, |o| o.len().min(MAX_POINTS));
        if let Some(o) = outline {
            let (cx, cy) = ((sx + sw * 0.5) / scale, (sy + sh * 0.5) / scale);
            let mut data = OutlineCB([[0.0; 2]; MAX_POINTS]);
            for (to, p) in data.0.iter_mut().zip(o) {
                *to = [p[0] - cx, p[1] - cy];
            }
            self.write_buffer(&self.outline_cb, &data);
        }
        let half_w_css = (sw * 0.5) / scale;
        let half_h_css = (sh * 0.5) / scale;
        let sub_x = (sx + sw * 0.5) - (win_w as f32 * 0.5);
        let sub_y = (sy + sh * 0.5) - (win_h as f32 * 0.5);

        let frost_sigma = look.frost.clamp(0.0, 1.0) * 20.0;
        let depth = 0.25 + look.refraction.clamp(0.0, 1.0) * 1.15;
        let saturation = 1.0 + look.saturation.clamp(0.0, 1.0) * 1.25;
        let (tint_rgb, tint_alpha, lum) = if let Some(solid) = opts.solid {
            (solid, 1.0, 1.0)
        } else if let Some(custom) = opts.bg_color {
            (custom, 0.22 + look.tint.clamp(0.0, 1.0) * 0.62, 1.0 - look.tint.clamp(0.0, 1.0) * 0.15)
        } else if opts.dark {
            ([0.0, 0.0, 0.0], 0.08 + look.tint.clamp(0.0, 1.0) * 0.24, 1.0 - look.tint.clamp(0.0, 1.0) * 0.36)
        } else {
            ([1.0, 1.0, 1.0], 0.35 + look.tint.clamp(0.0, 1.0) * 0.55, 1.0)
        };

        let mut cb = GlassCB {
            u_win: [
                win_w as f32,
                win_h as f32,
                surf.region_size.0 as f32,
                surf.region_size.1 as f32,
            ],
            u_reg: [
                (rect.left - self.desktop_origin.0) as f32,
                (rect.top - self.desktop_origin.1) as f32,
                self.desktop_size.0.max(1) as f32,
                self.desktop_size.1.max(1) as f32,
            ],
            u_shape: [half_w_css, half_h_css, opts.radius_css, scale],
            u_optics: [depth, 0.26, 20.0, 1.03],
            u_frost: [0.18 * look.refraction, frost_sigma, saturation, lum],
            u_rim: [1.0, if opts.dark { 0.24 } else { 0.38 }, 1.2, if opts.dark { 0.10 } else { 0.05 }],
            u_shadow: [
                -135.0,
                opts.shadow.map_or(0.0, |s| s.opacity),
                opts.shadow.map_or(0.0, |s| s.offset_y_css),
                opts.shadow.map_or(0.0, |s| s.spread_css),
            ],
            u_tint: [tint_rgb[0], tint_rgb[1], tint_rgb[2], tint_alpha],
            u_sub: [sub_x, sub_y, opts.notch_factor.clamp(0.0, 1.0), opts.opacity.clamp(0.0, 1.0)],
            u_pass: [0.0; 4],
            u_glow: match opts.silhouette_glow {
                Some([r, g, b, intensity]) => [
                    r.clamp(0.0, 1.0),
                    g.clamp(0.0, 1.0),
                    b.clamp(0.0, 1.0),
                    (intensity.clamp(0.0, 1.0) * 1.35),
                ],
                None => [0.0; 4],
            },
            u_corners: {
                let (wx, wy) = opts.walls;
                let square = 1.0 - opts.notch_factor.clamp(0.0, 1.0);
                let r = |x: f32, y: f32| opts.radius_css * if (wx != 0.0 && wx == x) || (wy != 0.0 && wy == y) { square } else { 1.0 };
                [r(-1.0, -1.0), r(1.0, -1.0), r(1.0, 1.0), r(-1.0, 1.0)]
            },
            u_wall: [opts.walls.0, opts.walls.1, points as f32, 0.0],
            u_border: opts.border.unwrap_or([0.0; 4]),
        };

        unsafe {
            let clear = [0.0f32, 0.0, 0.0, 0.0];
            self.ctx.ClearRenderTargetView(&surf.rtv, &clear);

            let desk_srv = self.desktop_srv.clone().unwrap_or_else(|| self.fallback_srv.clone());
            {
                self.ctx.IASetInputLayout(None);
                self.ctx.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
                self.ctx.OMSetBlendState(None, None, 0xFFFF_FFFF);
                // The window is much larger than the island, so only its neighborhood is drawn
                self.ctx.RSSetState(&self.raster);
                self.ctx.VSSetShader(&self.vs, None);
                self.ctx.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
                self.ctx.PSSetConstantBuffers(0, Some(&[Some(self.cb.clone()), Some(self.outline_cb.clone())]));

                // Pass 1 & 2: Crop desktop region + Jimenez 13-tap mip chain (only when desktop or window rect changed)
                let crop_key = (rect.left, rect.top, win_w, win_h);
                let area = grown(bounds, 40.0 * scale, win_w, win_h);
                let have = surf.last_crop_area;
                let covered = area.left >= have.left && area.top >= have.top && area.right <= have.right && area.bottom <= have.bottom;
                let need_pyramid = surf.last_desktop_gen != self.desktop_gen || surf.last_crop_key != Some(crop_key) || !covered;
                if need_pyramid && opts.solid.is_none() {
                    self.write_cb(&cb);
                    let vp0 = D3D11_VIEWPORT {
                        Width: surf.region_size.0 as f32,
                        Height: surf.region_size.1 as f32,
                        MaxDepth: 1.0,
                        ..Default::default()
                    };
                    self.ctx.RSSetViewports(Some(&[vp0]));
                    let crop = grown(bounds, 160.0 * scale, surf.region_size.0, surf.region_size.1);
                    self.ctx.RSSetScissorRects(Some(&[crop]));
                    self.ctx.OMSetRenderTargets(Some(&[Some(surf.region_rtvs[0].clone())]), None);
                    self.ctx.PSSetShader(&self.ps_crop, None);
                    self.ctx.PSSetShaderResources(0, Some(&[Some(desk_srv)]));
                    self.ctx.Draw(3, 0);

                    self.ctx.PSSetShader(&self.ps_down, None);
                    let mut mw = surf.region_size.0;
                    let mut mh = surf.region_size.1;
                    for mip in 1..MIP_LEVELS as usize {
                        let prev_w = mw.max(1);
                        let prev_h = mh.max(1);
                        mw = (mw / 2).max(1);
                        mh = (mh / 2).max(1);
                        cb.u_pass = [1.0 / prev_w as f32, 1.0 / prev_h as f32, mw as f32, mh as f32];
                        self.write_cb(&cb);
                        let vp = D3D11_VIEWPORT {
                            Width: mw as f32,
                            Height: mh as f32,
                            MaxDepth: 1.0,
                            ..Default::default()
                        };
                        self.ctx.RSSetViewports(Some(&[vp]));
                        self.ctx.RSSetScissorRects(Some(&[RECT {
                            left: crop.left >> mip,
                            top: crop.top >> mip,
                            right: (crop.right >> mip) + 1,
                            bottom: (crop.bottom >> mip) + 1,
                        }]));
                        self.ctx.OMSetRenderTargets(Some(&[Some(surf.region_rtvs[mip].clone())]), None);
                        self.ctx.PSSetShaderResources(0, Some(&[Some(surf.region_srvs[mip - 1].clone())]));
                        self.ctx.Draw(3, 0);
                    }
                    surf.last_desktop_gen = self.desktop_gen;
                    surf.last_crop_key = Some(crop_key);
                    surf.last_crop_area = crop;
                }

                // Pass 3: HyperGlass composite onto DirectComposition swapchain
                let solid = if opts.solid.is_some() { 1.0 } else { 0.0 };
                cb.u_pass = [opts.beam_phase, opts.beam_strength.clamp(0.0, 1.0), solid, 0.0];
                self.write_cb(&cb);
                let vp_win = D3D11_VIEWPORT {
                    Width: win_w as f32,
                    Height: win_h as f32,
                    MaxDepth: 1.0,
                    ..Default::default()
                };
                self.ctx.RSSetViewports(Some(&[vp_win]));
                self.ctx.RSSetScissorRects(Some(&[area]));
                self.ctx.OMSetRenderTargets(Some(&[Some(surf.rtv.clone())]), None);
                self.ctx.PSSetShader(&self.ps_glass, None);
                self.ctx.PSSetShaderResources(0, Some(std::slice::from_ref(&surf.region_srv)));
                self.ctx.Draw(3, 0);
                self.ctx.PSSetShaderResources(0, Some(&[None]));
            }

            // Pass 4: Pure D3D11 + DirectWrite UI onto the EXACT SAME backbuffer
            {
                let bg_srv = surf
                    .region_srv
                    .clone()
                    .unwrap_or_else(|| self.fallback_srv.clone());
                let bg_sz = if surf.region_size.0 > 0 && surf.region_size.1 > 0 {
                    surf.region_size
                } else {
                    (win_w, win_h)
                };
                let mut canvas = Canvas::new(&mut self.ui, win_w, win_h, scale, bg_srv, bg_sz, opts.solid.is_some());
                draw_ui(&mut canvas);
                canvas.finish();
            }
            self.ctx.OMSetRenderTargets(None, None);

            let sync = if vsync { 1 } else { 0 };
            surf.swapchain.Present(sync, Default::default()).ok().context("Present failed")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn shaders_compile() {
        for (entry, target) in [("VSFull", "vs_5_0"), ("PSCrop", "ps_5_0"), ("PSDown", "ps_5_0"), ("PSGlass", "ps_5_0")] {
            super::compile_shader(entry, target).unwrap();
        }
    }
}
