//! Without a graphics card the windows are drawn by `neumann-control-software-render` instead of
//! wgpu. This compares the two pictures of the same window, with the app's fonts and theme, on
//! Windows' software adapter, which every Windows machine has.

use eframe::egui::{self, Color32, Context, RawInput, Rect, Vec2};
use eframe::egui_wgpu::{Renderer, RendererOptions, ScreenDescriptor};
use eframe::wgpu;
use neumann_control_app::ui_kit::{fonts, theme};
use neumann_control_core::settings::DeskSettings;
use neumann_control_software_render::{Raster, Textures};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 420;
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Bgra8Unorm;
/// wgpu copies rows to a buffer in steps of this many bytes.
const ROW_ALIGNMENT: u32 = 256;
/// Rounding differs between the GPU's float maths and the integer blending here.
const LARGEST_CHANNEL_DIFFERENCE: u8 = 3;

struct Frame {
    primitives: Vec<egui::ClippedPrimitive>,
    textures: egui::TexturesDelta,
    pixels_per_point: f32,
}

/// What the desk is made of: words, a fader, meter segments, a round knob and a picture.
fn window(ui: &mut egui::Ui, picture: egui::TextureId) {
    let (mut level, mut muted) = (100.0, true);
    ui.heading("KH120 II Links");
    ui.horizontal(|ui| {
        let _ = ui.button("Details");
        ui.checkbox(&mut muted, "Mute");
        ui.add(egui::Slider::new(&mut level, 0.0..=120.0).text("dB SPL"));
    });
    ui.separator();
    let painter = ui.painter();
    let top = ui.cursor().top();
    for segment in 0..24 {
        let lit = segment < 15;
        let colour = match (segment, lit) {
            (_, false) => Color32::from_rgb(40, 60, 45),
            (0..=13, true) => Color32::from_rgb(70, 200, 110),
            _ => Color32::from_rgb(230, 70, 60),
        };
        let bottom = top + 300.0 - segment as f32 * 7.3;
        let segment = Rect::from_min_max(egui::pos2(20.3, bottom - 5.1), egui::pos2(40.7, bottom));
        painter.rect_filled(segment, 1.0, colour);
    }
    painter.text(
        egui::pos2(60.0, top),
        egui::Align2::LEFT_TOP,
        "-12 dB  Analog only",
        fonts::semibold(14.0),
        Color32::WHITE,
    );
    // Scaled by a fraction, so the texture is filtered between texels.
    let picture_rect = Rect::from_min_size(egui::pos2(300.0, 200.0), Vec2::new(37.0, 29.0));
    let whole_texture = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    painter.image(picture, picture_rect, whole_texture, Color32::WHITE);
    painter.circle(
        egui::pos2(500.3, 300.6),
        40.2,
        Color32::from_rgba_unmultiplied(200, 80, 20, 140),
        (2.0, Color32::WHITE),
    );
}

fn frame(pixels_per_point: f32) -> Frame {
    let context = Context::default();
    fonts::install(&context);
    theme::apply(&context, &theme::ColorChoices::of(&DeskSettings::default()));
    context.set_theme(egui::Theme::Dark);
    let size = Vec2::new(WIDTH as f32, HEIGHT as f32) / pixels_per_point;
    let checkers = (0..16)
        .map(|index| match (index + index / 4) % 2 {
            0 => Color32::RED,
            _ => Color32::from_rgb(20, 200, 220),
        })
        .collect();
    let picture = context.load_texture(
        "checkers",
        egui::ColorImage::new([4, 4], checkers),
        egui::TextureOptions::LINEAR,
    );
    let mut textures = egui::TexturesDelta::default();
    let mut last = None;
    // The fonts and the theme apply from the second frame on.
    for _ in 0..2 {
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, size)),
            ..RawInput::default()
        };
        let viewport = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        viewport.native_pixels_per_point = Some(pixels_per_point);
        let mut output = context.run_ui(input, |ui| {
            egui::CentralPanel::default().show(ui, |ui| window(ui, picture.id()));
        });
        textures.append(std::mem::take(&mut output.textures_delta));
        last = Some(output);
    }
    let output = last.expect("two frames ran");
    Frame {
        primitives: context.tessellate(output.shapes, output.pixels_per_point),
        textures,
        pixels_per_point: output.pixels_per_point,
    }
}

fn software_picture(frame: &Frame) -> Vec<[u8; 3]> {
    let mut textures = Textures::default();
    textures.update(&frame.textures);
    let mut raster = Raster::default();
    raster.paint(
        &textures,
        WIDTH as usize,
        HEIGHT as usize,
        frame.pixels_per_point,
        [0, 0, 0],
        &frame.primitives,
    );
    raster
        .pixels()
        .iter()
        .map(|pixel| [(pixel >> 16) as u8, (pixel >> 8) as u8, *pixel as u8])
        .collect()
}

fn gpu_picture(frame: &Frame) -> Vec<[u8; 3]> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends: wgpu::Backends::DX12,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
        .into_iter()
        .find(|adapter| adapter.get_info().device_type == wgpu::DeviceType::Cpu)
        .expect("Windows' software adapter");
    let (device, queue) =
        pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
    let options = RendererOptions {
        dithering: false,
        ..RendererOptions::default()
    };
    let mut renderer = Renderer::new(&device, FORMAT, options);
    for (id, deltas) in &frame.textures.set {
        for delta in deltas {
            renderer.update_texture(&device, &queue, *id, delta);
        }
    }
    let size = wgpu::Extent3d {
        width: WIDTH,
        height: HEIGHT,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
        view_formats: &[],
    });
    let row_bytes = (WIDTH * 4).next_multiple_of(ROW_ALIGNMENT);
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(row_bytes * HEIGHT),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let screen = ScreenDescriptor {
        size_in_pixels: [WIDTH, HEIGHT],
        pixels_per_point: frame.pixels_per_point,
    };
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let user_buffers =
        renderer.update_buffers(&device, &queue, &mut encoder, &frame.primitives, &screen);
    {
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: None,
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &view,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..wgpu::RenderPassDescriptor::default()
        });
        renderer.render(&mut pass.forget_lifetime(), &frame.primitives, &screen);
    }
    encoder.copy_texture_to_buffer(
        texture.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &buffer,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(row_bytes),
                rows_per_image: None,
            },
        },
        size,
    );
    queue.submit(user_buffers.into_iter().chain([encoder.finish()]));
    buffer
        .slice(..)
        .map_async(wgpu::MapMode::Read, |result| result.unwrap());
    device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
    let bytes = buffer.slice(..).get_mapped_range().unwrap();
    (0..HEIGHT as usize)
        .flat_map(|y| (0..WIDTH as usize).map(move |x| (x, y)))
        .map(|(x, y)| {
            let at = y * row_bytes as usize + x * 4;
            [bytes[at + 2], bytes[at + 1], bytes[at]]
        })
        .collect()
}

#[test]
fn the_cpu_renderer_draws_the_window_like_wgpu() {
    for pixels_per_point in [1.0, 1.25, 1.5] {
        let mut frame = frame(pixels_per_point);
        let (software, gpu) = (software_picture(&frame), gpu_picture(&frame));
        frame.textures.clear();
        let worst = software
            .iter()
            .zip(&gpu)
            .enumerate()
            .map(|(index, (ours, theirs))| {
                let difference = (0..3)
                    .map(|channel| ours[channel].abs_diff(theirs[channel]))
                    .max()
                    .unwrap();
                (difference, index % WIDTH as usize, index / WIDTH as usize)
            })
            .max()
            .unwrap();
        assert!(
            worst.0 <= LARGEST_CHANNEL_DIFFERENCE,
            "at {pixels_per_point}: largest difference {worst:?} (difference, x, y)"
        );
    }
}
