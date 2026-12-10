use std::collections::HashMap;
use std::mem::{ManuallyDrop, size_of};
use std::ptr;

use egui::TexturesDelta;
use egui::epaint::{ClippedPrimitive, ImageData, ImageDelta, Primitive, TextureId};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, RECT, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D::{D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob};
use windows::Win32::Graphics::Direct3D12::{
    D3D_ROOT_SIGNATURE_VERSION_1_0, D3D12_BLEND_INV_SRC_ALPHA, D3D12_BLEND_ONE, D3D12_BLEND_OP_ADD,
    D3D12_BOX, D3D12_COLOR_WRITE_ENABLE_ALL, D3D12_COMMAND_LIST_TYPE_DIRECT,
    D3D12_COMPARISON_FUNC_ALWAYS, D3D12_CPU_DESCRIPTOR_HANDLE, D3D12_CULL_MODE_NONE,
    D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING, D3D12_DESCRIPTOR_HEAP_DESC,
    D3D12_DESCRIPTOR_HEAP_FLAG_NONE, D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
    D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV, D3D12_DESCRIPTOR_HEAP_TYPE_RTV, D3D12_DESCRIPTOR_RANGE,
    D3D12_DESCRIPTOR_RANGE_TYPE_SRV, D3D12_FENCE_FLAG_NONE, D3D12_FILL_MODE_SOLID,
    D3D12_FILTER_MIN_MAG_MIP_LINEAR, D3D12_GPU_DESCRIPTOR_HANDLE,
    D3D12_GRAPHICS_PIPELINE_STATE_DESC, D3D12_HEAP_FLAG_NONE, D3D12_HEAP_PROPERTIES,
    D3D12_HEAP_TYPE_DEFAULT, D3D12_HEAP_TYPE_READBACK, D3D12_HEAP_TYPE_UPLOAD,
    D3D12_INDEX_BUFFER_VIEW, D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA, D3D12_INPUT_ELEMENT_DESC,
    D3D12_INPUT_LAYOUT_DESC, D3D12_LOGIC_OP_NOOP, D3D12_PLACED_SUBRESOURCE_FOOTPRINT,
    D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE, D3D12_RANGE, D3D12_RENDER_TARGET_BLEND_DESC,
    D3D12_RENDER_TARGET_VIEW_DESC, D3D12_RENDER_TARGET_VIEW_DESC_0, D3D12_RESOURCE_BARRIER,
    D3D12_RESOURCE_BARRIER_0, D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
    D3D12_RESOURCE_BARRIER_FLAG_NONE, D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, D3D12_RESOURCE_DESC,
    D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_NONE,
    D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE,
    D3D12_RESOURCE_STATE_GENERIC_READ, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
    D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATES,
    D3D12_RESOURCE_TRANSITION_BARRIER, D3D12_ROOT_CONSTANTS, D3D12_ROOT_DESCRIPTOR_TABLE,
    D3D12_ROOT_PARAMETER, D3D12_ROOT_PARAMETER_0, D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
    D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE, D3D12_ROOT_SIGNATURE_DESC,
    D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT, D3D12_RTV_DIMENSION_TEXTURE2D,
    D3D12_SHADER_BYTECODE, D3D12_SHADER_RESOURCE_VIEW_DESC, D3D12_SHADER_RESOURCE_VIEW_DESC_0,
    D3D12_SHADER_VISIBILITY_ALL, D3D12_SHADER_VISIBILITY_PIXEL, D3D12_SRV_DIMENSION_TEXTURE2D,
    D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK, D3D12_STATIC_SAMPLER_DESC, D3D12_TEX2D_RTV,
    D3D12_TEX2D_SRV, D3D12_TEXTURE_ADDRESS_MODE_CLAMP, D3D12_TEXTURE_COPY_LOCATION,
    D3D12_TEXTURE_COPY_LOCATION_0, D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
    D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
    D3D12_TEXTURE_LAYOUT_UNKNOWN, D3D12_VERTEX_BUFFER_VIEW, D3D12_VIEWPORT,
    D3D12SerializeRootSignature, ID3D12CommandAllocator, ID3D12CommandList, ID3D12CommandQueue,
    ID3D12DescriptorHeap, ID3D12Device, ID3D12Fence, ID3D12GraphicsCommandList,
    ID3D12PipelineState, ID3D12Resource, ID3D12RootSignature,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_B8G8R8A8_TYPELESS, DXGI_FORMAT_B8G8R8A8_UNORM,
    DXGI_FORMAT_B8G8R8A8_UNORM_SRGB, DXGI_FORMAT_R8G8B8A8_TYPELESS, DXGI_FORMAT_R8G8B8A8_UNORM,
    DXGI_FORMAT_R8G8B8A8_UNORM_SRGB, DXGI_FORMAT_R10G10B10A2_TYPELESS,
    DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
    DXGI_FORMAT_R16G16B16A16_TYPELESS, DXGI_FORMAT_R32_UINT, DXGI_FORMAT_R32G32_FLOAT,
    DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{IDXGISwapChain, IDXGISwapChain3};
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::core::{Interface, PCSTR};

use crate::abi::{Api, D3D12RendererPointers};

const MAX_TEXTURES: usize = 64;
const FENCE_WAIT_TIMEOUT_MS: u32 = 1000;
const SHADER_SOURCE: &str = r#"
cbuffer Constants : register(b0) {
    float2 screen_size;
    float color_mode;
    float paper_white_nits;
};

struct VSInput {
    float2 pos : POSITION;
    float2 uv  : TEXCOORD0;
    float4 col : COLOR0;
};

struct PSInput {
    float4 pos : SV_POSITION;
    float2 uv  : TEXCOORD0;
    float4 col : COLOR0;
};

float3 srgb_to_linear(float3 c) {
    float3 low = c / 12.92;
    float3 high = pow(max((c + 0.055) / 1.055, 0.0), 2.4);
    return lerp(low, high, step(0.04045, c));
}

float3 linear_rec709_to_rec2020(float3 c) {
    return mul(float3x3(
        0.627404, 0.329283, 0.043313,
        0.069097, 0.919540, 0.011363,
        0.016391, 0.088013, 0.895596
    ), c);
}

float3 nits_to_pq(float3 nits) {
    // SMPTE ST 2084: the input is absolute luminance, normalized to 10,000 nits.
    float3 l = pow(saturate(nits / 10000.0), 2610.0 / 16384.0);
    return pow((3424.0 / 4096.0 + (2413.0 / 128.0) * l)
        / (1.0 + (2392.0 / 128.0) * l), 2523.0 / 32.0);
}

PSInput vs_main(VSInput input) {
    PSInput output;
    output.pos = float4(
        2.0 * input.pos.x / screen_size.x - 1.0,
        1.0 - 2.0 * input.pos.y / screen_size.y,
        0.0,
        1.0
    );
    output.uv = input.uv;
    output.col = input.col;
    return output;
}

Texture2D font_tex : register(t0);
SamplerState font_samp : register(s0);

float4 ps_main(PSInput input) : SV_TARGET {
    float4 texel = font_tex.Sample(font_samp, input.uv);
    float4 out_col = input.col * texel;
    if (color_mode > 1.5) {
        if (out_col.a <= 0.0) {
            return 0.0;
        }
        float3 unpremul = saturate(out_col.rgb / out_col.a);
        float3 rec2020 = linear_rec709_to_rec2020(srgb_to_linear(unpremul));
        // Premultiply after encoding for the existing ONE / INV_SRC_ALPHA blend.
        out_col.rgb = nits_to_pq(rec2020 * paper_white_nits) * out_col.a;
    } else if (color_mode > 0.5 && out_col.a > 0.0) {
        // scRGB uses linear Rec.709 primaries with 1.0 = 80 nits.
        float3 unpremul = saturate(out_col.rgb / out_col.a);
        out_col.rgb = srgb_to_linear(unpremul) * (paper_white_nits / 80.0) * out_col.a;
    }
    return out_col;
}
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OutputColorMode {
    Sdr,
    ScRgbLinear,
    Hdr10Pq,
}

const UI_PAPER_WHITE_NITS: f32 = 200.0;

impl OutputColorMode {
    fn as_shader_constant(self) -> f32 {
        match self {
            Self::Sdr => 0.0,
            Self::ScRgbLinear => 1.0,
            Self::Hdr10Pq => 2.0,
        }
    }

    fn log(self, api: Api) {
        api.log(match self {
            Self::Sdr => c"Overlay output: SDR (sRGB).",
            Self::ScRgbLinear => c"Overlay output: HDR (linear scRGB).",
            Self::Hdr10Pq => c"Overlay output: HDR10 (Rec.2020 / PQ).",
        });
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct GpuVertex {
    pos: [f32; 2],
    uv: [f32; 2],
    color: [u8; 4],
}

#[repr(C)]
#[derive(Clone, Copy)]
struct RootConstants {
    screen_w: f32,
    screen_h: f32,
    color_mode: f32,
    paper_white_nits: f32,
}

struct FrameContext {
    allocator: ID3D12CommandAllocator,
    vertex_buffer: Option<(ID3D12Resource, usize)>,
    index_buffer: Option<(ID3D12Resource, usize)>,
    fence_value: u64,
}

struct TextureSlot {
    slot: usize,
    resource: ID3D12Resource,
    width: u32,
    height: u32,
}

pub struct Dx12Renderer {
    raw_device: usize,
    raw_swapchain: usize,
    raw_queue: usize,
    raw_format: DXGI_FORMAT,
    buffer_count: usize,
    device: ID3D12Device,
    swapchain: IDXGISwapChain3,
    queue: ID3D12CommandQueue,
    hwnd: HWND,
    width: u32,
    height: u32,
    color_mode: OutputColorMode,
    rtv_heap: ID3D12DescriptorHeap,
    rtv_stride: usize,
    backbuffers: Vec<ID3D12Resource>,
    srv_heap: ID3D12DescriptorHeap,
    srv_stride: usize,
    free_srv_slots: Vec<usize>,
    textures: HashMap<TextureId, TextureSlot>,
    root_signature: ID3D12RootSignature,
    pipeline: ID3D12PipelineState,
    command_list: ID3D12GraphicsCommandList,
    frames: Vec<FrameContext>,
    fence: ID3D12Fence,
    fence_event: HANDLE,
    next_fence_value: u64,
    retired: Vec<(u64, ID3D12Resource)>,
}

// SAFETY: `Dx12Renderer` is protected by `Host::overlay` mutex and only executes D3D12 work on `on_present`.
unsafe impl Send for Dx12Renderer {}

impl Drop for Dx12Renderer {
    fn drop(&mut self) {
        self.wait_for_idle();
        if !self.fence_event.is_invalid() {
            // SAFETY: `self.fence_event` was created by `CreateEventW` and is closed once on drop.
            let _ = unsafe { CloseHandle(self.fence_event) };
        }
    }
}

impl Dx12Renderer {
    pub fn new(
        api: Api,
        pointers: D3D12RendererPointers,
        game_hdr_enabled: bool,
    ) -> windows::core::Result<Self> {
        // SAFETY: `pointers` comes from REFramework's live `g_renderer_data` during `on_present`.
        let device = unsafe { ID3D12Device::from_raw_borrowed(&pointers.device) }
            .ok_or_else(windows::core::Error::from_thread)?
            .clone();
        // SAFETY: `pointers.swapchain` is REFramework's active DXGI swapchain pointer.
        let swapchain: IDXGISwapChain3 =
            unsafe { IDXGISwapChain::from_raw_borrowed(&pointers.swapchain) }
                .ok_or_else(windows::core::Error::from_thread)?
                .cast()?;
        // SAFETY: `pointers.command_queue` is REFramework's active D3D12 direct command queue.
        let queue = unsafe { ID3D12CommandQueue::from_raw_borrowed(&pointers.command_queue) }
            .ok_or_else(windows::core::Error::from_thread)?
            .clone();

        // SAFETY: `swapchain` is valid.
        let desc = unsafe { swapchain.GetDesc() }?;
        let buffer_count = desc.BufferCount.max(1) as usize;
        let width = desc.BufferDesc.Width.max(1);
        let height = desc.BufferDesc.Height.max(1);
        let raw_format = desc.BufferDesc.Format;
        let (rtv_format, pso_format) = resolve_rtv_format(raw_format);
        let color_mode = output_color_mode(raw_format, game_hdr_enabled);

        // SAFETY: `device` is a valid D3D12 device.
        let rtv_heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_RTV,
                NumDescriptors: buffer_count as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_NONE,
                NodeMask: 0,
            })
        }?;
        // SAFETY: `device` is valid.
        let rtv_stride =
            unsafe { device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_RTV) }
                as usize;
        // SAFETY: `rtv_heap` is valid and CPU-accessible.
        let rtv_base = unsafe { rtv_heap.GetCPUDescriptorHandleForHeapStart() };

        let mut backbuffers = Vec::with_capacity(buffer_count);
        for index in 0..buffer_count {
            // SAFETY: `index < desc.BufferCount`.
            let resource: ID3D12Resource = unsafe { swapchain.GetBuffer(index as u32) }?;
            let rtv_desc = rtv_format.map(|format| D3D12_RENDER_TARGET_VIEW_DESC {
                Format: format,
                ViewDimension: D3D12_RTV_DIMENSION_TEXTURE2D,
                Anonymous: D3D12_RENDER_TARGET_VIEW_DESC_0 {
                    Texture2D: D3D12_TEX2D_RTV {
                        MipSlice: 0,
                        PlaneSlice: 0,
                    },
                },
            });
            let handle = D3D12_CPU_DESCRIPTOR_HANDLE {
                ptr: rtv_base.ptr + index * rtv_stride,
            };
            // SAFETY: `resource` and `handle` belong to `device` and `rtv_heap`.
            unsafe {
                device.CreateRenderTargetView(
                    &resource,
                    rtv_desc.as_ref().map(|d| d as *const _),
                    handle,
                );
            }
            backbuffers.push(resource);
        }

        // SAFETY: `device` is valid.
        let srv_heap: ID3D12DescriptorHeap = unsafe {
            device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                NumDescriptors: MAX_TEXTURES as u32,
                Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                NodeMask: 0,
            })
        }?;
        // SAFETY: `device` is valid.
        let srv_stride = unsafe {
            device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV)
        } as usize;

        let root_signature = create_root_signature(&device)?;
        let pipeline = create_pipeline(&device, &root_signature, pso_format)?;

        let mut frames = Vec::with_capacity(buffer_count);
        for _ in 0..buffer_count {
            // SAFETY: `device` is valid.
            let allocator: ID3D12CommandAllocator =
                unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT) }?;
            frames.push(FrameContext {
                allocator,
                vertex_buffer: None,
                index_buffer: None,
                fence_value: 0,
            });
        }

        // SAFETY: `device` and `frames[0].allocator` are valid.
        let command_list: ID3D12GraphicsCommandList = unsafe {
            device.CreateCommandList(
                0,
                D3D12_COMMAND_LIST_TYPE_DIRECT,
                &frames[0].allocator,
                None,
            )
        }?;
        // SAFETY: `command_list` starts open and must be closed before first `Reset`.
        unsafe { command_list.Close() }?;

        // SAFETY: `device` is valid.
        let fence: ID3D12Fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE) }?;
        // SAFETY: Creating an unnamed auto-reset Win32 event requires no external pointers.
        let fence_event = unsafe { CreateEventW(None, false, false, None) }?;

        color_mode.log(api);
        Ok(Self {
            raw_device: pointers.device as usize,
            raw_swapchain: pointers.swapchain as usize,
            raw_queue: pointers.command_queue as usize,
            raw_format,
            buffer_count,
            device,
            swapchain,
            queue,
            hwnd: desc.OutputWindow,
            width,
            height,
            color_mode,
            rtv_heap,
            rtv_stride,
            backbuffers,
            srv_heap,
            srv_stride,
            free_srv_slots: (0..MAX_TEXTURES).rev().collect(),
            textures: HashMap::new(),
            root_signature,
            pipeline,
            command_list,
            frames,
            fence,
            fence_event,
            next_fence_value: 1,
            retired: Vec::new(),
        })
    }

    pub fn matches_live_swapchain(&self, pointers: &D3D12RendererPointers) -> bool {
        if pointers.device as usize != self.raw_device
            || pointers.swapchain as usize != self.raw_swapchain
            || pointers.command_queue as usize != self.raw_queue
        {
            return false;
        }
        // SAFETY: `self.swapchain` matches the live pointer from `g_renderer_data`.
        let Ok(desc) = (unsafe { self.swapchain.GetDesc() }) else {
            return false;
        };
        desc.BufferDesc.Format == self.raw_format
            && desc.BufferDesc.Width.max(1) == self.width
            && desc.BufferDesc.Height.max(1) == self.height
            && desc.BufferCount.max(1) as usize == self.buffer_count
            && desc.OutputWindow == self.hwnd
    }

    pub fn update_output_color_mode(&mut self, api: Api, game_hdr_enabled: bool) {
        let mode = output_color_mode(self.raw_format, game_hdr_enabled);
        if mode != self.color_mode {
            // Same format and PSO: only change the shader constant, keeping egui textures alive.
            self.color_mode = mode;
            mode.log(api);
        }
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub fn viewport_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    pub fn dpi_scale(&self) -> f32 {
        // SAFETY: `self.hwnd` is the swapchain's active window handle.
        let dpi = unsafe { GetDpiForWindow(self.hwnd) };
        if dpi == 0 {
            1.0
        } else {
            (dpi as f32 / 96.0).clamp(1.0, 4.0)
        }
    }

    pub fn render(
        &mut self,
        pixels_per_point: f32,
        textures_delta: &TexturesDelta,
        primitives: &[ClippedPrimitive],
    ) -> windows::core::Result<()> {
        // SAFETY: `swapchain` is valid and returns an index `< frames.len()`.
        let frame_index = unsafe { self.swapchain.GetCurrentBackBufferIndex() } as usize;
        if frame_index >= self.frames.len() {
            return Ok(());
        }
        self.wait_for_fence(self.frames[frame_index].fence_value);
        self.reclaim_retired();

        let frame_fence = self.next_fence_value;
        self.next_fence_value += 1;

        // SAFETY: We just waited on `self.frames[frame_index].fence_value`.
        unsafe { self.frames[frame_index].allocator.Reset() }?;
        // SAFETY: `allocator` was reset and `pipeline` belongs to `self.device`.
        unsafe {
            self.command_list
                .Reset(&self.frames[frame_index].allocator, &self.pipeline)
        }?;

        for (id, deltas) in &textures_delta.set {
            for delta in deltas {
                self.upload_texture(*id, delta, frame_fence)?;
            }
        }

        let (total_vertices, total_indices) = count_geometry(primitives);
        if total_vertices > 0 && total_indices > 0 {
            self.ensure_geometry_buffers(frame_index, total_vertices, total_indices, frame_fence)?;
            self.draw_primitives(frame_index, pixels_per_point, primitives)?;
        }

        // SAFETY: `command_list` is open and ready to close.
        unsafe { self.command_list.Close() }?;
        let lists: [Option<ID3D12CommandList>; 1] = [Some(self.command_list.cast()?)];
        // SAFETY: `lists` contains a valid closed command list from `self.device`.
        unsafe { self.queue.ExecuteCommandLists(&lists) };
        // SAFETY: `self.fence` belongs to `self.device`.
        unsafe { self.queue.Signal(&self.fence, frame_fence) }?;
        self.frames[frame_index].fence_value = frame_fence;

        for id in &textures_delta.free {
            if let Some(entry) = self.textures.remove(id) {
                self.retired.push((frame_fence, entry.resource));
                self.free_srv_slots.push(entry.slot);
            }
        }

        Ok(())
    }

    pub fn capture_backbuffer(
        &mut self,
    ) -> windows::core::Result<(u32, u32, usize, DXGI_FORMAT, Vec<u8>)> {
        // SAFETY: `swapchain` is valid and returns an index `< frames.len()`.
        let frame_index = unsafe { self.swapchain.GetCurrentBackBufferIndex() } as usize;
        if frame_index >= self.frames.len() || frame_index >= self.backbuffers.len() {
            return Err(windows::core::Error::from_thread());
        }
        self.wait_for_fence(self.frames[frame_index].fence_value);

        let backbuffer = &self.backbuffers[frame_index];
        // SAFETY: `backbuffer` is a valid ID3D12Resource.
        let desc = unsafe { backbuffer.GetDesc() };
        let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut num_rows = 0u32;
        let mut row_bytes = 0u64;
        let mut total_bytes = 0u64;
        // SAFETY: `self.device` is valid and `desc` describes `backbuffer`.
        unsafe {
            self.device.GetCopyableFootprints(
                &desc,
                0,
                1,
                0,
                Some(&mut footprint),
                Some(&mut num_rows),
                Some(&mut row_bytes),
                Some(&mut total_bytes),
            );
        }
        if total_bytes == 0 || desc.Width == 0 || desc.Height == 0 {
            return Err(windows::core::Error::from_thread());
        }

        let rb_heap = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_READBACK,
            ..Default::default()
        };
        let rb_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Alignment: 0,
            Width: total_bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT::default(),
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        };
        let mut rb_resource: Option<ID3D12Resource> = None;
        // SAFETY: `self.device` is valid and `rb_desc` describes a valid READBACK buffer.
        unsafe {
            self.device.CreateCommittedResource(
                &rb_heap,
                D3D12_HEAP_FLAG_NONE,
                &rb_desc,
                D3D12_RESOURCE_STATE_COPY_DEST,
                None,
                &mut rb_resource,
            )?;
        }
        let readback = rb_resource.ok_or_else(windows::core::Error::from_thread)?;

        // SAFETY: `self.frames[frame_index].fence_value` just finished.
        unsafe { self.frames[frame_index].allocator.Reset() }?;
        // SAFETY: `allocator` was reset and `pipeline` belongs to `self.device`.
        unsafe {
            self.command_list
                .Reset(&self.frames[frame_index].allocator, &self.pipeline)
        }?;

        transition_resource(
            &self.command_list,
            backbuffer,
            D3D12_RESOURCE_STATE_PRESENT,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
        );
        let dst = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(readback.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: footprint,
            },
        };
        let src = D3D12_TEXTURE_COPY_LOCATION {
            pResource: std::mem::ManuallyDrop::new(Some(backbuffer.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        // SAFETY: Both `dst` and `src` are valid and appropriately transitioned.
        unsafe {
            self.command_list
                .CopyTextureRegion(&dst, 0, 0, 0, &src, None);
            std::mem::ManuallyDrop::into_inner(dst.pResource);
            std::mem::ManuallyDrop::into_inner(src.pResource);
        }
        transition_resource(
            &self.command_list,
            backbuffer,
            D3D12_RESOURCE_STATE_COPY_SOURCE,
            D3D12_RESOURCE_STATE_PRESENT,
        );

        // SAFETY: `command_list` is open and ready to close.
        unsafe { self.command_list.Close() }?;
        let lists: [Option<ID3D12CommandList>; 1] = [Some(self.command_list.cast()?)];
        // SAFETY: `lists` contains a valid closed command list.
        unsafe { self.queue.ExecuteCommandLists(&lists) };
        let copy_fence = self.next_fence_value;
        self.next_fence_value += 1;
        // SAFETY: `self.fence` belongs to `self.device`.
        unsafe { self.queue.Signal(&self.fence, copy_fence) }?;
        self.frames[frame_index].fence_value = copy_fence;
        self.wait_for_fence(copy_fence);

        let mut mapped: *mut std::ffi::c_void = std::ptr::null_mut();
        let read_range = D3D12_RANGE {
            Begin: 0,
            End: total_bytes as usize,
        };
        // SAFETY: `copy_fence` completed, so `readback` is ready for CPU read.
        unsafe { readback.Map(0, Some(&read_range), Some(&mut mapped)) }?;
        let bytes = if mapped.is_null() {
            Vec::new()
        } else {
            // SAFETY: `mapped` points to `total_bytes` readable bytes.
            unsafe { std::slice::from_raw_parts(mapped.cast::<u8>(), total_bytes as usize) }
                .to_vec()
        };
        let empty_range = D3D12_RANGE::default();
        // SAFETY: `readback` is currently mapped.
        unsafe { readback.Unmap(0, Some(&empty_range)) };

        Ok((
            desc.Width as u32,
            desc.Height,
            footprint.Footprint.RowPitch as usize,
            desc.Format,
            bytes,
        ))
    }

    fn upload_texture(
        &mut self,
        id: TextureId,
        delta: &ImageDelta,
        retire_fence: u64,
    ) -> windows::core::Result<()> {
        let ImageData::Color(image) = &delta.image;
        let tex_w = image.width() as u32;
        let tex_h = image.height() as u32;
        if tex_w == 0 || tex_h == 0 {
            return Ok(());
        }

        let tex_desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: u64::from(tex_w),
            Height: tex_h,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        };

        let mut footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT::default();
        let mut num_rows = 0u32;
        let mut row_size = 0u64;
        let mut total_bytes = 0u64;
        // SAFETY: `self.device` is valid and output pointers are valid stack locals.
        unsafe {
            self.device.GetCopyableFootprints(
                &tex_desc,
                0,
                1,
                0,
                Some(&mut footprint),
                Some(&mut num_rows),
                Some(&mut row_size),
                Some(&mut total_bytes),
            );
        }

        let staging = create_upload_buffer(&self.device, total_bytes)?;
        let mut mapped = ptr::null_mut();
        // SAFETY: `staging` is an UPLOAD buffer.
        unsafe { staging.Map(0, Some(&D3D12_RANGE::default()), Some(&mut mapped)) }?;
        let pitch = footprint.Footprint.RowPitch as usize;
        for (row, pixels) in image.pixels().chunks_exact(tex_w as usize).enumerate() {
            // SAFETY: `mapped` has size `total_bytes`, and `footprint.Offset + row * pitch + src_row_bytes <= total_bytes`.
            unsafe {
                let dst = mapped
                    .cast::<u8>()
                    .add(footprint.Offset as usize + row * pitch);
                for (col, pixel) in pixels.iter().enumerate() {
                    let bytes = pixel.to_array();
                    ptr::copy_nonoverlapping(bytes.as_ptr(), dst.add(col * 4), 4);
                }
            }
        }
        // SAFETY: `staging` was mapped above.
        unsafe { staging.Unmap(0, None) };

        let target_x = delta.pos.map_or(0, |pos| pos[0] as u32);
        let target_y = delta.pos.map_or(0, |pos| pos[1] as u32);

        let existing_matches = self.textures.get(&id).is_some_and(|entry| {
            delta.pos.is_some() || (entry.width == tex_w && entry.height == tex_h)
        });

        let dst_resource = if existing_matches {
            let resource = self.textures[&id].resource.clone();
            transition_resource(
                &self.command_list,
                &resource,
                D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
                D3D12_RESOURCE_STATE_COPY_DEST,
            );
            resource
        } else {
            let Some(slot) = self
                .textures
                .get(&id)
                .map(|entry| entry.slot)
                .or_else(|| self.free_srv_slots.pop())
            else {
                self.retired.push((retire_fence, staging));
                return Ok(());
            };
            let resource = create_default_texture(&self.device, &tex_desc)?;
            self.write_srv(slot, &resource);
            if let Some(old) = self.textures.insert(
                id,
                TextureSlot {
                    slot,
                    resource: resource.clone(),
                    width: tex_w,
                    height: tex_h,
                },
            ) {
                self.retired.push((retire_fence, old.resource));
            }
            resource
        };

        let dst_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(dst_resource.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                SubresourceIndex: 0,
            },
        };
        let src_loc = D3D12_TEXTURE_COPY_LOCATION {
            pResource: ManuallyDrop::new(Some(staging.clone())),
            Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                PlacedFootprint: footprint,
            },
        };
        let src_box = D3D12_BOX {
            left: 0,
            top: 0,
            front: 0,
            right: tex_w,
            bottom: tex_h,
            back: 1,
        };
        // SAFETY: `dst_loc` and `src_loc` point to live resources from `self.device` with valid subresource bounds.
        unsafe {
            self.command_list.CopyTextureRegion(
                &dst_loc,
                target_x,
                target_y,
                0,
                &src_loc,
                Some(&src_box),
            );
        }
        // SAFETY: `ManuallyDrop` fields hold owned `ID3D12Resource` clones that must be dropped after `CopyTextureRegion`.
        unsafe {
            drop_copy_location(dst_loc);
            drop_copy_location(src_loc);
        }

        transition_resource(
            &self.command_list,
            &dst_resource,
            D3D12_RESOURCE_STATE_COPY_DEST,
            D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE,
        );
        self.retired.push((retire_fence, staging));
        Ok(())
    }

    fn write_srv(&self, slot: usize, resource: &ID3D12Resource) {
        let srv_desc = D3D12_SHADER_RESOURCE_VIEW_DESC {
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                Texture2D: D3D12_TEX2D_SRV {
                    MostDetailedMip: 0,
                    MipLevels: 1,
                    PlaneSlice: 0,
                    ResourceMinLODClamp: 0.0,
                },
            },
        };
        // SAFETY: `self.srv_heap` is valid and `slot < MAX_TEXTURES`.
        let handle = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: unsafe { self.srv_heap.GetCPUDescriptorHandleForHeapStart() }.ptr
                + slot * self.srv_stride,
        };
        // SAFETY: `resource` and `handle` belong to `self.device`.
        unsafe {
            self.device
                .CreateShaderResourceView(resource, Some(&srv_desc), handle)
        };
    }

    fn ensure_geometry_buffers(
        &mut self,
        frame_index: usize,
        vertex_count: usize,
        index_count: usize,
        retire_fence: u64,
    ) -> windows::core::Result<()> {
        let needed_vbytes = vertex_count * size_of::<GpuVertex>();
        if self.frames[frame_index]
            .vertex_buffer
            .as_ref()
            .is_none_or(|(_, cap)| *cap < needed_vbytes)
        {
            let new_cap = needed_vbytes
                .next_power_of_two()
                .max(4096 * size_of::<GpuVertex>());
            let new_buf = create_upload_buffer(&self.device, new_cap as u64)?;
            if let Some((old, _)) = self.frames[frame_index]
                .vertex_buffer
                .replace((new_buf, new_cap))
            {
                self.retired.push((retire_fence, old));
            }
        }

        let needed_ibytes = index_count * size_of::<u32>();
        if self.frames[frame_index]
            .index_buffer
            .as_ref()
            .is_none_or(|(_, cap)| *cap < needed_ibytes)
        {
            let new_cap = needed_ibytes
                .next_power_of_two()
                .max(8192 * size_of::<u32>());
            let new_buf = create_upload_buffer(&self.device, new_cap as u64)?;
            if let Some((old, _)) = self.frames[frame_index]
                .index_buffer
                .replace((new_buf, new_cap))
            {
                self.retired.push((retire_fence, old));
            }
        }
        Ok(())
    }

    fn draw_primitives(
        &self,
        frame_index: usize,
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
    ) -> windows::core::Result<()> {
        let Some((vbuf, _)) = self.frames[frame_index].vertex_buffer.as_ref() else {
            return Ok(());
        };
        let Some((ibuf, _)) = self.frames[frame_index].index_buffer.as_ref() else {
            return Ok(());
        };

        let mut v_ptr = ptr::null_mut();
        let mut i_ptr = ptr::null_mut();
        // SAFETY: `vbuf` and `ibuf` are UPLOAD buffers owned by the waited frame context.
        unsafe {
            vbuf.Map(0, Some(&D3D12_RANGE::default()), Some(&mut v_ptr))?;
            ibuf.Map(0, Some(&D3D12_RANGE::default()), Some(&mut i_ptr))?;
        }

        let mut v_cursor = 0usize;
        let mut i_cursor = 0usize;
        let mut draw_calls = Vec::new();
        for ClippedPrimitive {
            clip_rect,
            primitive,
        } in primitives
        {
            let Primitive::Mesh(mesh) = primitive else {
                continue;
            };
            if mesh.vertices.is_empty() || mesh.indices.is_empty() {
                continue;
            }
            let Some(tex_slot) = self.textures.get(&mesh.texture_id).map(|t| t.slot) else {
                continue;
            };

            let v_start = v_cursor;
            let i_start = i_cursor;
            for vertex in &mesh.vertices {
                let gpu_vertex = GpuVertex {
                    pos: [vertex.pos.x, vertex.pos.y],
                    uv: [vertex.uv.x, vertex.uv.y],
                    color: vertex.color.to_array(),
                };
                // SAFETY: `v_cursor` stays within the capacity ensured by `ensure_geometry_buffers`.
                unsafe {
                    ptr::write(v_ptr.cast::<GpuVertex>().add(v_cursor), gpu_vertex);
                }
                v_cursor += 1;
            }
            // SAFETY: `i_cursor + mesh.indices.len()` stays within `ibuf` capacity.
            unsafe {
                ptr::copy_nonoverlapping(
                    mesh.indices.as_ptr(),
                    i_ptr.cast::<u32>().add(i_cursor),
                    mesh.indices.len(),
                );
            }
            i_cursor += mesh.indices.len();

            let scissor = RECT {
                left: (clip_rect.min.x * pixels_per_point).round().max(0.0) as i32,
                top: (clip_rect.min.y * pixels_per_point).round().max(0.0) as i32,
                right: (clip_rect.max.x * pixels_per_point)
                    .round()
                    .min(self.width as f32) as i32,
                bottom: (clip_rect.max.y * pixels_per_point)
                    .round()
                    .min(self.height as f32) as i32,
            };
            if scissor.right <= scissor.left || scissor.bottom <= scissor.top {
                continue;
            }
            draw_calls.push((
                scissor,
                tex_slot,
                mesh.indices.len() as u32,
                i_start as u32,
                v_start as i32,
            ));
        }

        // SAFETY: Both upload buffers were mapped above.
        unsafe {
            vbuf.Unmap(0, None);
            ibuf.Unmap(0, None);
        }

        if draw_calls.is_empty() {
            return Ok(());
        }

        let backbuffer = &self.backbuffers[frame_index];
        transition_resource(
            &self.command_list,
            backbuffer,
            D3D12_RESOURCE_STATE_PRESENT,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
        );

        // SAFETY: `self.rtv_heap` is valid and `frame_index < self.backbuffers.len()`.
        let rtv_handle = D3D12_CPU_DESCRIPTOR_HANDLE {
            ptr: unsafe { self.rtv_heap.GetCPUDescriptorHandleForHeapStart() }.ptr
                + frame_index * self.rtv_stride,
        };
        let viewport = D3D12_VIEWPORT {
            TopLeftX: 0.0,
            TopLeftY: 0.0,
            Width: self.width as f32,
            Height: self.height as f32,
            MinDepth: 0.0,
            MaxDepth: 1.0,
        };
        let constants = RootConstants {
            screen_w: (self.width as f32 / pixels_per_point).max(1.0),
            screen_h: (self.height as f32 / pixels_per_point).max(1.0),
            color_mode: self.color_mode.as_shader_constant(),
            paper_white_nits: UI_PAPER_WHITE_NITS,
        };
        // SAFETY: `vbuf` and `ibuf` are valid buffers from `self.device`.
        let vbv = D3D12_VERTEX_BUFFER_VIEW {
            BufferLocation: unsafe { vbuf.GetGPUVirtualAddress() },
            SizeInBytes: (v_cursor * size_of::<GpuVertex>()) as u32,
            StrideInBytes: size_of::<GpuVertex>() as u32,
        };
        // SAFETY: `ibuf` is valid.
        let ibv = D3D12_INDEX_BUFFER_VIEW {
            BufferLocation: unsafe { ibuf.GetGPUVirtualAddress() },
            SizeInBytes: (i_cursor * size_of::<u32>()) as u32,
            Format: DXGI_FORMAT_R32_UINT,
        };

        // SAFETY: All heaps, root signature, views, and pipeline objects belong to `self.device`.
        unsafe {
            self.command_list
                .OMSetRenderTargets(1, Some(&rtv_handle), false, None);
            self.command_list.RSSetViewports(&[viewport]);
            self.command_list
                .SetGraphicsRootSignature(&self.root_signature);
            self.command_list
                .SetDescriptorHeaps(&[Some(self.srv_heap.clone())]);
            self.command_list
                .SetGraphicsRoot32BitConstants(0, 4, (&raw const constants).cast(), 0);
            self.command_list
                .IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            self.command_list.IASetVertexBuffers(0, Some(&[vbv]));
            self.command_list.IASetIndexBuffer(Some(&ibv));
        }

        // SAFETY: `self.srv_heap` is shader-visible.
        let srv_gpu_base = unsafe { self.srv_heap.GetGPUDescriptorHandleForHeapStart() };
        for (scissor, tex_slot, index_count, index_offset, vertex_offset) in draw_calls {
            let gpu_handle = D3D12_GPU_DESCRIPTOR_HANDLE {
                ptr: srv_gpu_base.ptr + (tex_slot * self.srv_stride) as u64,
            };
            // SAFETY: Scissor rect, root descriptor table, and draw range are valid for this command list.
            unsafe {
                self.command_list.RSSetScissorRects(&[scissor]);
                self.command_list
                    .SetGraphicsRootDescriptorTable(1, gpu_handle);
                self.command_list.DrawIndexedInstanced(
                    index_count,
                    1,
                    index_offset,
                    vertex_offset,
                    0,
                );
            }
        }

        transition_resource(
            &self.command_list,
            backbuffer,
            D3D12_RESOURCE_STATE_RENDER_TARGET,
            D3D12_RESOURCE_STATE_PRESENT,
        );
        Ok(())
    }

    fn wait_for_fence(&self, target: u64) {
        if target == 0 {
            return;
        }
        // SAFETY: `self.fence` is valid. `u64::MAX` signals device removed.
        let completed = unsafe { self.fence.GetCompletedValue() };
        if completed == u64::MAX || completed >= target {
            return;
        }
        // SAFETY: `self.fence` and `self.fence_event` are valid and synchronized on this thread.
        if unsafe { self.fence.SetEventOnCompletion(target, self.fence_event) }.is_ok() {
            // SAFETY: `self.fence_event` is a valid Win32 event handle.
            let _ = unsafe { WaitForSingleObject(self.fence_event, FENCE_WAIT_TIMEOUT_MS) }
                == WAIT_OBJECT_0;
        }
    }

    fn wait_for_idle(&self) {
        self.wait_for_fence(self.next_fence_value.saturating_sub(1));
    }

    pub(crate) fn is_idle(&self) -> bool {
        // A removed device reports u64::MAX and no longer executes this queue's work.
        (unsafe { self.fence.GetCompletedValue() }) >= self.next_fence_value.saturating_sub(1)
    }

    fn reclaim_retired(&mut self) {
        // SAFETY: `self.fence` is valid.
        let completed = unsafe { self.fence.GetCompletedValue() };
        self.retired
            .retain(|(fence_value, _)| *fence_value > completed);
    }
}

fn resolve_rtv_format(swapchain_format: DXGI_FORMAT) -> (Option<DXGI_FORMAT>, DXGI_FORMAT) {
    let view_format = match swapchain_format {
        DXGI_FORMAT_R8G8B8A8_UNORM_SRGB | DXGI_FORMAT_R8G8B8A8_TYPELESS => {
            DXGI_FORMAT_R8G8B8A8_UNORM
        }
        DXGI_FORMAT_B8G8R8A8_UNORM_SRGB | DXGI_FORMAT_B8G8R8A8_TYPELESS => {
            DXGI_FORMAT_B8G8R8A8_UNORM
        }
        DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_R10G10B10A2_TYPELESS => {
            DXGI_FORMAT_R10G10B10A2_UNORM
        }
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => {
            DXGI_FORMAT_R16G16B16A16_FLOAT
        }
        _ => return (None, swapchain_format),
    };
    (Some(view_format), view_format)
}

fn output_color_mode(swapchain_format: DXGI_FORMAT, game_hdr_enabled: bool) -> OutputColorMode {
    match swapchain_format {
        DXGI_FORMAT_R10G10B10A2_UNORM | DXGI_FORMAT_R10G10B10A2_TYPELESS if game_hdr_enabled => {
            OutputColorMode::Hdr10Pq
        }
        DXGI_FORMAT_R16G16B16A16_FLOAT | DXGI_FORMAT_R16G16B16A16_TYPELESS => {
            OutputColorMode::ScRgbLinear
        }
        _ => OutputColorMode::Sdr,
    }
}

fn count_geometry(primitives: &[ClippedPrimitive]) -> (usize, usize) {
    primitives.iter().fold((0, 0), |(v, i), clipped| {
        if let Primitive::Mesh(mesh) = &clipped.primitive {
            (v + mesh.vertices.len(), i + mesh.indices.len())
        } else {
            (v, i)
        }
    })
}

fn create_upload_buffer(device: &ID3D12Device, size: u64) -> windows::core::Result<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_UPLOAD,
        ..Default::default()
    };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Alignment: 0,
        Width: size.max(256),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        Format: DXGI_FORMAT::default(),
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_NONE,
    };
    let mut resource: Option<ID3D12Resource> = None;
    // SAFETY: `device` is valid and parameters describe a valid UPLOAD buffer.
    unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            &desc,
            D3D12_RESOURCE_STATE_GENERIC_READ,
            None,
            &mut resource,
        )?;
    }
    resource.ok_or_else(windows::core::Error::from_thread)
}

fn create_default_texture(
    device: &ID3D12Device,
    desc: &D3D12_RESOURCE_DESC,
) -> windows::core::Result<ID3D12Resource> {
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_DEFAULT,
        ..Default::default()
    };
    let mut resource: Option<ID3D12Resource> = None;
    // SAFETY: `device` is valid and `desc` describes a 2D RGBA8 texture.
    unsafe {
        device.CreateCommittedResource(
            &heap,
            D3D12_HEAP_FLAG_NONE,
            desc,
            D3D12_RESOURCE_STATE_COMMON,
            None,
            &mut resource,
        )?;
    }
    resource.ok_or_else(windows::core::Error::from_thread)
}

fn transition_resource(
    command_list: &ID3D12GraphicsCommandList,
    resource: &ID3D12Resource,
    before: D3D12_RESOURCE_STATES,
    after: D3D12_RESOURCE_STATES,
) {
    let mut barriers = [D3D12_RESOURCE_BARRIER {
        Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
        Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                pResource: ManuallyDrop::new(Some(resource.clone())),
                Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                StateBefore: before,
                StateAfter: after,
            }),
        },
    }];
    // SAFETY: `command_list` is open and `resource` is alive for the duration of the command list.
    unsafe {
        command_list.ResourceBarrier(&barriers);
        let transition = &mut *barriers[0].Anonymous.Transition;
        ManuallyDrop::drop(&mut transition.pResource);
        ManuallyDrop::drop(&mut barriers[0].Anonymous.Transition);
    }
}

unsafe fn drop_copy_location(mut location: D3D12_TEXTURE_COPY_LOCATION) {
    // SAFETY: Caller passes a location whose `pResource` is a single owned `ManuallyDrop` clone.
    unsafe { ManuallyDrop::drop(&mut location.pResource) };
}

fn create_root_signature(device: &ID3D12Device) -> windows::core::Result<ID3D12RootSignature> {
    let ranges = [D3D12_DESCRIPTOR_RANGE {
        RangeType: D3D12_DESCRIPTOR_RANGE_TYPE_SRV,
        NumDescriptors: 1,
        BaseShaderRegister: 0,
        RegisterSpace: 0,
        OffsetInDescriptorsFromTableStart: 0,
    }];
    let params = [
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                Constants: D3D12_ROOT_CONSTANTS {
                    ShaderRegister: 0,
                    RegisterSpace: 0,
                    Num32BitValues: 4,
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        },
        D3D12_ROOT_PARAMETER {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
            Anonymous: D3D12_ROOT_PARAMETER_0 {
                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE {
                    NumDescriptorRanges: ranges.len() as u32,
                    pDescriptorRanges: ranges.as_ptr(),
                },
            },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
        },
    ];
    let samplers = [D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        MipLODBias: 0.0,
        MaxAnisotropy: 0,
        ComparisonFunc: D3D12_COMPARISON_FUNC_ALWAYS,
        BorderColor: D3D12_STATIC_BORDER_COLOR_TRANSPARENT_BLACK,
        MinLOD: 0.0,
        MaxLOD: 0.0,
        ShaderRegister: 0,
        RegisterSpace: 0,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_PIXEL,
    }];
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: params.as_ptr(),
        NumStaticSamplers: samplers.len() as u32,
        pStaticSamplers: samplers.as_ptr(),
        Flags: D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT,
    };

    let mut blob: Option<ID3DBlob> = None;
    // SAFETY: `desc` points to stack-pinned `params`, `ranges`, and `samplers`.
    unsafe { D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1_0, &mut blob, None) }?;
    let blob = blob.ok_or_else(windows::core::Error::from_thread)?;
    // SAFETY: `blob` is a valid serialized root signature blob.
    let bytes = unsafe {
        std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize())
    };
    // SAFETY: `device` and `bytes` are valid.
    unsafe { device.CreateRootSignature(0, bytes) }
}

fn compile_shader(entry: PCSTR, target: PCSTR) -> windows::core::Result<ID3DBlob> {
    let mut blob: Option<ID3DBlob> = None;
    let mut diagnostics: Option<ID3DBlob> = None;
    // SAFETY: `SHADER_SOURCE` is static UTF-8 source and `entry`/`target` are static null-terminated strings.
    let result = unsafe {
        D3DCompile(
            SHADER_SOURCE.as_ptr().cast(),
            SHADER_SOURCE.len(),
            None,
            None,
            None,
            entry,
            target,
            0,
            0,
            &mut blob,
            Some(&mut diagnostics),
        )
    };
    if let Err(err) = result {
        if let Some(diagnostics) = diagnostics {
            // SAFETY: the diagnostic blob owns this buffer until it is dropped.
            let bytes = unsafe {
                std::slice::from_raw_parts(
                    diagnostics.GetBufferPointer().cast::<u8>(),
                    diagnostics.GetBufferSize(),
                )
            };
            let text = String::from_utf8_lossy(bytes);
            return Err(windows::core::Error::new(
                err.code(),
                text.trim_end_matches('\0').trim(),
            ));
        }
        return Err(err);
    }
    blob.ok_or_else(windows::core::Error::from_thread)
}

fn create_pipeline(
    device: &ID3D12Device,
    root_signature: &ID3D12RootSignature,
    rtv_format: DXGI_FORMAT,
) -> windows::core::Result<ID3D12PipelineState> {
    let vs = compile_shader(
        PCSTR(c"vs_main".as_ptr().cast()),
        PCSTR(c"vs_5_0".as_ptr().cast()),
    )?;
    let ps = compile_shader(
        PCSTR(c"ps_main".as_ptr().cast()),
        PCSTR(c"ps_5_0".as_ptr().cast()),
    )?;

    let input_elements = [
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"POSITION".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 0,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"TEXCOORD".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R32G32_FLOAT,
            InputSlot: 0,
            AlignedByteOffset: 8,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
        D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(c"COLOR".as_ptr().cast()),
            SemanticIndex: 0,
            Format: DXGI_FORMAT_R8G8B8A8_UNORM,
            InputSlot: 0,
            AlignedByteOffset: 16,
            InputSlotClass: D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,
            InstanceDataStepRate: 0,
        },
    ];

    let mut pso_desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        pRootSignature: ManuallyDrop::new(Some(root_signature.clone())),
        // SAFETY: `vs` and `ps` are valid compiled shader blobs alive for this call.
        VS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: unsafe { vs.GetBufferPointer() },
            BytecodeLength: unsafe { vs.GetBufferSize() },
        },
        // SAFETY: `ps` is valid.
        PS: D3D12_SHADER_BYTECODE {
            pShaderBytecode: unsafe { ps.GetBufferPointer() },
            BytecodeLength: unsafe { ps.GetBufferSize() },
        },
        SampleMask: u32::MAX,
        InputLayout: D3D12_INPUT_LAYOUT_DESC {
            pInputElementDescs: input_elements.as_ptr(),
            NumElements: input_elements.len() as u32,
        },
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: 1,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        ..Default::default()
    };
    pso_desc.RTVFormats[0] = rtv_format;
    pso_desc.BlendState.RenderTarget[0] = D3D12_RENDER_TARGET_BLEND_DESC {
        BlendEnable: true.into(),
        LogicOpEnable: false.into(),
        SrcBlend: D3D12_BLEND_ONE,
        DestBlend: D3D12_BLEND_INV_SRC_ALPHA,
        BlendOp: D3D12_BLEND_OP_ADD,
        SrcBlendAlpha: D3D12_BLEND_ONE,
        DestBlendAlpha: D3D12_BLEND_INV_SRC_ALPHA,
        BlendOpAlpha: D3D12_BLEND_OP_ADD,
        LogicOp: D3D12_LOGIC_OP_NOOP,
        RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
    };
    pso_desc.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
    pso_desc.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
    pso_desc.RasterizerState.DepthClipEnable = true.into();

    // SAFETY: `device` and `pso_desc` are valid and alive for this call.
    let result = unsafe { device.CreateGraphicsPipelineState(&pso_desc) };
    // SAFETY: `pRootSignature` is an owned clone inside `ManuallyDrop`.
    unsafe { ManuallyDrop::drop(&mut pso_desc.pRootSignature) };
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ten_bit_output_follows_game_hdr_without_changing_the_rtv() {
        for format in [
            DXGI_FORMAT_R10G10B10A2_UNORM,
            DXGI_FORMAT_R10G10B10A2_TYPELESS,
        ] {
            assert_eq!(
                resolve_rtv_format(format),
                (
                    Some(DXGI_FORMAT_R10G10B10A2_UNORM),
                    DXGI_FORMAT_R10G10B10A2_UNORM
                ),
            );
            assert_eq!(
                [false, true, false].map(|enabled| output_color_mode(format, enabled)),
                [
                    OutputColorMode::Sdr,
                    OutputColorMode::Hdr10Pq,
                    OutputColorMode::Sdr
                ],
            );
        }
    }

    #[test]
    fn game_hdr_flag_does_not_change_sdr_or_scrgb_formats() {
        for enabled in [false, true] {
            assert_eq!(
                output_color_mode(DXGI_FORMAT_R8G8B8A8_UNORM, enabled),
                OutputColorMode::Sdr,
            );
            assert_eq!(
                output_color_mode(DXGI_FORMAT_R16G16B16A16_FLOAT, enabled),
                OutputColorMode::ScRgbLinear,
            );
        }
    }

    #[test]
    fn overlay_shaders_compile_with_d3dcompiler() {
        for (entry, target) in [(c"vs_main", c"vs_5_0"), (c"ps_main", c"ps_5_0")] {
            compile_shader(PCSTR(entry.as_ptr().cast()), PCSTR(target.as_ptr().cast()))
                .unwrap_or_else(|err| panic!("{entry:?} did not compile: {err}"));
        }
    }
}
