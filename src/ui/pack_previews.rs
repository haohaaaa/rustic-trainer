use std::collections::VecDeque;
use std::fs::File;
use std::io::Read;
use std::ptr;
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use egui::{
    Align, Button, ColorImage, Context, CornerRadius, CursorIcon, Direction, DragPanButtons, Frame,
    Id, Key, Layout, Margin, Modifiers, NumExt as _, Pos2, Rect, RichText, Scene, ScrollArea,
    Sense, Stroke, TextureHandle, TextureOptions, Ui, Vec2, Window, vec2,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, CLSID_WICJpegDecoder, CLSID_WICPngDecoder,
    GUID_WICPixelFormat32bppRGBA, IWICBitmapDecoder, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance};

use super::i18n;
use super::theme::Palette;
use crate::pack::{PackManifest, PreviewSpec};

const MAX_FILE_BYTES: u64 = 32 * 1024 * 1024;
const MAX_IMAGE_PIXELS: u64 = 32 * 1024 * 1024;
const MAX_IMAGE_EDGE: u32 = 8192;
const THUMBNAIL_EDGE: u32 = 512;
const VIEWER_EDGE: u32 = 2048;
const CACHE_SIZE: usize = 48;
const MIN_ZOOM: f32 = 0.01;
const MAX_ZOOM: f32 = 8.0;

type PreviewTexture = Result<TextureHandle, String>;

struct PreviewJob {
    library: Arc<[PackManifest]>,
    source: PreviewSpec,
    detail: bool,
    thread: JoinHandle<Result<ColorImage, String>>,
}

#[derive(Default)]
pub(super) struct PackPreviews {
    library: Option<Arc<[PackManifest]>>,
    cache: VecDeque<(PreviewSpec, PreviewTexture)>,
    job: Option<PreviewJob>,
    viewer: Option<ImageViewer>,
}

impl PackPreviews {
    pub(super) fn close(&mut self) {
        self.cache.clear();
        self.close_viewer();
    }

    pub(super) fn close_viewer(&mut self) {
        self.viewer = None;
    }

    pub(super) fn viewer_is_open(&self) -> bool {
        self.viewer.is_some()
    }

    pub(super) fn ready_to_unload(&self) -> bool {
        self.job.as_ref().is_none_or(|job| job.thread.is_finished())
    }

    pub(super) fn refresh(&mut self, library: &Arc<[PackManifest]>, ctx: &Context) {
        if !self
            .library
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, library))
        {
            self.library = Some(Arc::clone(library));
            self.close();
        }
        if !self.ready_to_unload() {
            return;
        }
        if let Some(job) = self.job.take() {
            let decoded = job
                .thread
                .join()
                .unwrap_or_else(|_| Err("Image decoder stopped.".to_owned()));
            if Arc::ptr_eq(&job.library, library) {
                self.store_result(ctx, job.source, job.detail, decoded);
            }
        }
    }

    pub(super) fn button(ui: &mut Ui, id: Id, gallery: &[PreviewSpec]) {
        if gallery.is_empty() {
            return;
        }
        let opened = Self::is_open(ui, id);
        let label = if opened {
            i18n::t(ui, "Hide preview")
        } else {
            i18n::t(ui, "Preview")
        };
        if ui.small_button(label).clicked() {
            ui.data_mut(|data| data.insert_temp(id.with("open"), !opened));
        }
    }

    pub(super) fn icon_button(ui: &mut Ui, id: Id, gallery: &[PreviewSpec]) {
        if gallery.is_empty() {
            return;
        }
        let opened = Self::is_open(ui, id);
        let tip = if opened {
            i18n::t(ui, "Hide preview")
        } else {
            i18n::t(ui, "Show preview")
        };
        if ui
            .add(egui::Button::selectable(
                opened,
                egui_phosphor::regular::IMAGE,
            ))
            .on_hover_text(tip)
            .clicked()
        {
            ui.data_mut(|data| data.insert_temp(id.with("open"), !opened));
        }
    }

    fn is_open(ui: &Ui, id: Id) -> bool {
        ui.data(|data| data.get_temp(id.with("open")))
            .unwrap_or(true)
    }

    fn start(&mut self, ctx: &Context, source: &PreviewSpec, detail: bool) {
        if self.job.is_none()
            && let Some(library) = &self.library
        {
            let path = source.clone();
            let repaint = ctx.clone();
            match thread::Builder::new()
                .name("pack-preview".to_owned())
                .spawn(move || {
                    let limit = if detail { VIEWER_EDGE } else { THUMBNAIL_EDGE };
                    let result = load_preview(&path, limit);
                    repaint.request_repaint();
                    result
                }) {
                Ok(thread) => {
                    self.job = Some(PreviewJob {
                        library: Arc::clone(library),
                        source: source.clone(),
                        detail,
                        thread,
                    })
                }
                Err(error) => self.store_result(
                    ctx,
                    source.clone(),
                    detail,
                    Err(format!("Could not open preview: {error}")),
                ),
            }
        }
    }

    fn store_result(
        &mut self,
        ctx: &Context,
        source: PreviewSpec,
        detail: bool,
        decoded: Result<ColorImage, String>,
    ) {
        let upload =
            || decoded.map(|image| ctx.load_texture("pack-preview", image, TextureOptions::LINEAR));
        if detail {
            if let Some(viewer) = &mut self.viewer
                && viewer.source() == &source
            {
                viewer.texture = Some(upload());
            }
            return;
        }
        if self.cache.len() == CACHE_SIZE {
            self.cache.pop_front();
        }
        self.cache.push_back((source, upload()));
    }

    pub(super) fn show_viewer(&mut self, ctx: &Context) -> Option<Rect> {
        let mut viewer = self.viewer.take()?;
        let default_size =
            (ctx.content_rect().size() * Vec2::new(0.72, 0.72)).at_most(Vec2::new(1120.0, 840.0));
        let mut close_clicked = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
        let mut open = true;
        let resp = Window::new(&viewer.name)
            .id(Id::unique("re4r_pack_image_viewer"))
            .open(&mut open)
            .title_bar(false)
            .default_size(default_size)
            .min_width(320.0)
            .min_height(240.0)
            .resizable(true)
            .show(ctx, |ui| {
                close_clicked |= viewer.draw_header(ui, default_size);
                ui.add_space(4.0);
                let has_strip = viewer.gallery.len() > 1;
                let strip_reserve = if has_strip {
                    viewer.last_strip_height
                } else {
                    0.0
                };
                let scene_size = Vec2::new(
                    ui.available_width().max(200.0),
                    (ui.available_height() - strip_reserve).max(120.0),
                );
                viewer.draw_scene(ui, scene_size);
                if has_strip {
                    ui.add_space(4.0);
                    let strip_h = self.draw_thumbnail_strip(ui, &mut viewer);
                    // Include spacing + slack so total content height never exceeds available_height
                    // (which would otherwise cause egui::Window to auto-grow every frame).
                    viewer.last_strip_height = strip_h + ui.spacing().item_spacing.y * 2.0 + 6.0;
                }
            });
        let rect = resp.as_ref().map(|r| r.response.rect);
        if close_clicked || !open {
            self.close_viewer();
            return None;
        }
        if viewer.texture.is_none() {
            let source = viewer.source().clone();
            self.start(ctx, &source, true);
        }
        self.viewer = Some(viewer);
        rect
    }

    fn draw_thumbnail_strip(&mut self, ui: &mut Ui, viewer: &mut ImageViewer) -> f32 {
        let palette = Palette::for_ui(ui);
        let thumb_size = Vec2::new(58.0, 42.0);
        let frame_resp = Frame::new()
            .fill(palette.chrome)
            .stroke(Stroke::new(1.0, palette.border))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                let avail_w = ui.available_width();
                ui.set_min_width(avail_w);
                ScrollArea::horizontal()
                    .id_salt("viewer_thumbnail_strip")
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let total = viewer.gallery.len();
                            let item_w = thumb_size.x + 7.0;
                            let spacing = ui.spacing().item_spacing.x;
                            let total_w =
                                total as f32 * item_w + total.saturating_sub(1) as f32 * spacing;
                            let inner_w = (avail_w - 16.0).max(0.0);
                            if total_w < inner_w {
                                ui.add_space((inner_w - total_w) * 0.5);
                            }
                            let mut next_index = None;
                            for index in 0..total {
                                let selected = index == viewer.index;
                                let (fill, border, width) = if selected {
                                    (palette.selected, palette.blue, 1.5)
                                } else {
                                    (palette.card, palette.border, 1.0)
                                };
                                let thumb_resp = Frame::new()
                                    .fill(fill)
                                    .stroke(Stroke::new(width, border))
                                    .inner_margin(Margin::same(2))
                                    .show(ui, |ui| {
                                        let source = &viewer.gallery[index];
                                        self.draw_cached_thumbnail(
                                            ui,
                                            source,
                                            thumb_size,
                                            &format!("Image {} / {}", index + 1, total),
                                        )
                                    });
                                if thumb_resp.inner {
                                    next_index = Some(index);
                                }
                            }
                            if let Some(index) = next_index {
                                viewer.select(index);
                            }
                        });
                    });
            });
        frame_resp.response.rect.height()
    }

    fn draw_cached_thumbnail(
        &mut self,
        ui: &mut Ui,
        source: &PreviewSpec,
        size: Vec2,
        tooltip: &str,
    ) -> bool {
        ui.allocate_ui_with_layout(
            size,
            Layout::centered_and_justified(Direction::TopDown),
            |ui| {
                ui.set_min_size(size);
                let entry = self
                    .cache
                    .iter()
                    .position(|(cached, _)| cached == source)
                    .and_then(|index| self.cache.remove(index));
                if let Some(entry) = entry {
                    let clicked = match &entry.1 {
                        Ok(texture) => ui
                            .add(
                                egui::Image::from_texture(texture)
                                    .fit_to_exact_size(size)
                                    .sense(Sense::click())
                                    .alt_text(tooltip),
                            )
                            .on_hover_cursor(CursorIcon::PointingHand)
                            .on_hover_text(tooltip)
                            .clicked(),
                        Err(error) => ui.small("?").on_hover_text(error).clicked(),
                    };
                    self.cache.push_back(entry);
                    clicked
                } else {
                    self.start(ui.ctx(), source, false);
                    ui.spinner().on_hover_text(tooltip).clicked()
                }
            },
        )
        .inner
    }

    pub(super) fn draw(
        &mut self,
        ui: &mut Ui,
        id: Id,
        gallery: &[PreviewSpec],
        name: &str,
        size: Vec2,
    ) {
        if gallery.is_empty() || !Self::is_open(ui, id) {
            return;
        }
        let item_size = Vec2::new(size.x.min(ui.available_width().max(1.0)), size.y);
        if let [source] = gallery {
            if self.draw_image(ui, source, item_size, || format!("Preview of {name}")) {
                self.viewer = Some(ImageViewer::new(gallery, name, 0));
            }
            return;
        }
        let mut opened = None;
        ui.horizontal_wrapped(|ui| {
            for (index, source) in gallery.iter().enumerate() {
                if self.draw_image(ui, source, item_size, || {
                    format!("Preview of {name} ({}/{})", index + 1, gallery.len())
                }) {
                    opened = Some(index);
                }
            }
        });
        if let Some(index) = opened {
            self.viewer = Some(ImageViewer::new(gallery, name, index));
        }
    }

    fn draw_image(
        &mut self,
        ui: &mut Ui,
        source: &PreviewSpec,
        size: Vec2,
        label: impl FnOnce() -> String,
    ) -> bool {
        ui.allocate_ui_with_layout(
            size,
            Layout::centered_and_justified(Direction::TopDown),
            |ui| {
                ui.set_min_size(size);
                if !ui.is_rect_visible(ui.max_rect()) {
                    return false;
                }
                let entry = self
                    .cache
                    .iter()
                    .position(|(cached, _)| cached == source)
                    .and_then(|index| self.cache.remove(index));
                if let Some(entry) = entry {
                    let clicked = match &entry.1 {
                        Ok(texture) => ui
                            .add(
                                egui::Image::from_texture(texture)
                                    .fit_to_exact_size(size)
                                    .sense(Sense::click())
                                    .alt_text(label()),
                            )
                            .on_hover_cursor(CursorIcon::ZoomIn)
                            .on_hover_text("Open image viewer")
                            .clicked(),
                        Err(error) => {
                            ui.small("Preview unavailable").on_hover_text(error);
                            false
                        }
                    };
                    self.cache.push_back(entry);
                    clicked
                } else {
                    if !self.viewer_is_open() {
                        self.start(ui.ctx(), source, false);
                    }
                    ui.spinner();
                    false
                }
            },
        )
        .inner
    }
}

impl Drop for PackPreviews {
    fn drop(&mut self) {
        if let Some(job) = self.job.take() {
            let _ = job.thread.join();
        }
    }
}

struct ImageViewer {
    name: String,
    gallery: Vec<PreviewSpec>,
    index: usize,
    view: Rect,
    last_canvas: Vec2,
    last_strip_height: f32,
    texture: Option<PreviewTexture>,
}

impl ImageViewer {
    fn new(gallery: &[PreviewSpec], name: &str, index: usize) -> Self {
        Self {
            name: name.to_owned(),
            gallery: gallery.to_vec(),
            index,
            view: Rect::NOTHING,
            last_canvas: Vec2::ZERO,
            last_strip_height: 76.0,
            texture: None,
        }
    }

    fn source(&self) -> &PreviewSpec {
        &self.gallery[self.index]
    }

    fn select(&mut self, index: usize) {
        if index != self.index {
            self.index = index;
            self.view = Rect::NOTHING;
            self.texture = None;
        }
    }

    fn draw_header(&mut self, ui: &mut Ui, fallback_size: Vec2) -> bool {
        let palette = Palette::for_ui(ui);
        let mut close = false;
        Frame::new()
            .fill(palette.chrome)
            .stroke(Stroke::new(1.0, palette.border))
            .inner_margin(Margin::symmetric(8, 5))
            .show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (accent, _) = ui.allocate_exact_size(vec2(3.0, 14.0), Sense::hover());
                    ui.painter()
                        .rect_filled(accent, CornerRadius::ZERO, palette.blue);
                    ui.label(RichText::new(&self.name).strong().color(palette.bright));
                    if self.gallery.len() > 1 {
                        ui.label(
                            RichText::new(format!("({} / {})", self.index + 1, self.gallery.len()))
                                .small()
                                .color(palette.muted),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add(Button::new(RichText::new("×").strong()).frame(false))
                            .on_hover_text("Close (Esc)")
                            .clicked()
                        {
                            close = true;
                        }
                    });
                });
                ui.add_space(2.0);
                ui.separator();
                ui.add_space(2.0);
                let zoom_canvas = if self.last_canvas.x > 1.0 && self.last_canvas.y > 1.0 {
                    self.last_canvas
                } else {
                    fallback_size
                };
                ui.horizontal_wrapped(|ui| {
                    if self.gallery.len() > 1 {
                        let back = ui
                            .add_enabled(self.index > 0, Button::new("Previous image"))
                            .clicked()
                            || ui.input_mut(|input| {
                                input.consume_key(Modifiers::NONE, Key::ArrowLeft)
                            });
                        if back {
                            self.select(self.index.saturating_sub(1));
                        }
                        let last = self.gallery.len() - 1;
                        let next = ui
                            .add_enabled(self.index < last, Button::new("Next image"))
                            .clicked()
                            || ui.input_mut(|input| {
                                input.consume_key(Modifiers::NONE, Key::ArrowRight)
                            });
                        if next {
                            self.select((self.index + 1).min(last));
                        }
                        ui.separator();
                    }
                    self.draw_zoom_controls(ui, zoom_canvas);
                });
            });
        close
    }

    fn draw_scene(&mut self, ui: &mut Ui, canvas: Vec2) {
        self.last_canvas = canvas;
        ui.allocate_ui_with_layout(
            canvas,
            Layout::centered_and_justified(Direction::TopDown),
            |ui| {
                ui.set_min_size(canvas);
                match &self.texture {
                    Some(Ok(texture)) => {
                        let image_size = texture.resolution_vec2();
                        let label = format!("Enlarged preview of {}", self.name);
                        let response = Scene::new()
                            .zoom_range(MIN_ZOOM..=MAX_ZOOM)
                            .max_inner_size(image_size)
                            .drag_pan_buttons(DragPanButtons::PRIMARY)
                            .scroll_zooms(true)
                            .show(ui, &mut self.view, |ui| {
                                ui.add(
                                    egui::Image::from_texture(texture)
                                        .fit_to_exact_size(image_size)
                                        .alt_text(label),
                                );
                            })
                            .response;
                        if response.double_clicked() {
                            self.view = Rect::from_min_size(Pos2::ZERO, image_size);
                        }
                        let cursor = if response.dragged() {
                            CursorIcon::Grabbing
                        } else {
                            CursorIcon::Grab
                        };
                        response.on_hover_cursor(cursor);
                    }
                    Some(Err(error)) => {
                        ui.label("Preview unavailable").on_hover_text(error);
                    }
                    None => {
                        ui.spinner();
                    }
                }
            },
        );
    }

    fn draw_zoom_controls(&mut self, ui: &mut Ui, canvas: Vec2) {
        let size = self
            .texture
            .as_ref()
            .and_then(|image| image.as_ref().ok())
            .map(TextureHandle::resolution_vec2);
        if let Some(size) = size
            && !self.view.is_finite()
        {
            self.view = Rect::from_min_size(Pos2::ZERO, size);
        }
        let zoom = if size.is_some() {
            (canvas / self.view.size())
                .min_elem()
                .clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            1.0
        };
        let pixel_scale = ui.pixels_per_point();
        let mut target = zoom;
        let ready = size.is_some();
        if ui
            .add_enabled(ready && zoom > MIN_ZOOM, Button::new("Zoom out"))
            .clicked()
        {
            target /= 1.25;
        }
        if ui
            .add_enabled(ready && zoom < MAX_ZOOM, Button::new("Zoom in"))
            .clicked()
        {
            target *= 1.25;
        }
        if ui.add_enabled(ready, Button::new("1:1")).clicked() {
            target = 1.0 / pixel_scale;
        }
        if target != zoom {
            self.view = Rect::from_center_size(
                self.view.center(),
                canvas / target.clamp(MIN_ZOOM, MAX_ZOOM),
            );
        }
        if ui.add_enabled(ready, Button::new("Fit")).clicked()
            && let Some(size) = size
        {
            self.view = Rect::from_min_size(Pos2::ZERO, size);
        }
        if ready {
            let scale = (canvas / self.view.size())
                .min_elem()
                .clamp(MIN_ZOOM, MAX_ZOOM);
            ui.label(format!("{:.0}%", scale * pixel_scale * 100.0));
        }
    }
}

fn load_preview(source: &PreviewSpec, limit: u32) -> Result<ColorImage, String> {
    let path = source.resolve()?;
    let file = File::open(&path).map_err(|error| error.to_string())?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err("Preview files must be at most 32 MiB.".to_owned());
    }
    decode_image(&bytes, limit).map_err(|error| error.to_string())
}

fn decode_image(bytes: &[u8], limit: u32) -> Result<ColorImage, Box<dyn std::error::Error>> {
    let codec = if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        &CLSID_WICPngDecoder
    } else if bytes.starts_with(b"\xff\xd8\xff") {
        &CLSID_WICJpegDecoder
    } else {
        return Err("Use a PNG or JPEG image.".into());
    };
    let _apartment = super::ComApartment::initialize(COINIT_MULTITHREADED)?;
    // SAFETY: Decoder and stream are dropped before the borrowed byte buffer can be freed.
    // All WIC output buffers are sized using the validated, scaled image dimensions.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = factory.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder: IWICBitmapDecoder = CoCreateInstance(codec, None, CLSCTX_INPROC_SERVER)?;
        decoder.Initialize(&stream, WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height)?;
        let size = texture_size(width, height, limit)?;
        let converter = factory.CreateFormatConverter()?;
        if size == [width, height] {
            converter.Initialize(
                &frame,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
        } else {
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(&frame, size[0], size[1], WICBitmapInterpolationModeFant)?;
            converter.Initialize(
                &scaler,
                &GUID_WICPixelFormat32bppRGBA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
        }
        let stride = size[0] * 4;
        let mut pixels = vec![0; (stride * size[1]) as usize];
        converter.CopyPixels(ptr::null(), stride, &mut pixels)?;
        Ok(ColorImage::from_rgba_unmultiplied(
            size.map(|edge| edge as usize),
            &pixels,
        ))
    }
}

fn texture_size(width: u32, height: u32, limit: u32) -> Result<[u32; 2], String> {
    let edge = width.max(height);
    if width == 0
        || height == 0
        || edge > MAX_IMAGE_EDGE
        || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS
    {
        return Err("Image dimensions are outside the preview limits.".to_owned());
    }
    Ok(if edge <= limit {
        [width, height]
    } else {
        [width, height].map(|value| (value * limit / edge).max(1))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_galleries_wrap_within_the_available_width() {
        let ctx = Context::default();
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                Vec2::new(900.0, 480.0),
            )),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            for width in [200.0, 460.0] {
                ui.allocate_ui_with_layout(
                    Vec2::new(width, 0.0),
                    Layout::top_down(egui::Align::Min),
                    |ui| {
                        ui.set_max_width(width);
                        let mut tops = Vec::new();
                        ui.horizontal_wrapped(|ui| {
                            for height in [96.0, 96.0, 96.0, 96.0] {
                                let (_, rect) = ui.allocate_space(Vec2::new(138.0, height));
                                tops.push(rect.top());
                            }
                        });
                        assert!(tops.last().unwrap() > &tops[0]);
                        assert!(ui.min_size().x <= width + 1.0);
                    },
                );
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn decodes_png_and_rejects_truncated_or_unsupported_images() {
        let rgba = [255, 0, 0, 255, 0, 255, 0, 255];
        let png = crate::screenshot::encode_rgba8_png(2, 1, &rgba);
        let image = decode_image(&png, THUMBNAIL_EDGE).unwrap();
        assert_eq!(image.resolution(), [2, 1]);
        assert_eq!(image.pixels(), [egui::Color32::RED, egui::Color32::GREEN]);
        assert!(decode_image(&png[..8], THUMBNAIL_EDGE).is_err());
        assert!(decode_image(b"GIF89a", THUMBNAIL_EDGE).is_err());
    }

    #[test]
    fn preview_dimensions_preserve_aspect_ratio_and_are_bounded() {
        assert_eq!(
            texture_size(3840, 2160, THUMBNAIL_EDGE).unwrap(),
            [512, 288]
        );
        assert_eq!(texture_size(2, 8192, THUMBNAIL_EDGE).unwrap(), [1, 512]);
        assert!(texture_size(0, 1, THUMBNAIL_EDGE).is_err());
        assert!(texture_size(8192, 8192, THUMBNAIL_EDGE).is_err());
    }
}
