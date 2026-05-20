mod cells;
mod render;
mod ui;
mod win_hook;
mod world;

use crate::render::Renderer;
use crate::ui::{Tool, UiState};
use crate::world::World;

use pixels::{Pixels, SurfaceTexture};
use std::sync::atomic::Ordering;
use std::time::Instant; 
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Event, MouseButton, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoop};
use winit::window::WindowBuilder;

const SCALE: u32 = 2;

fn main() {
    let event_loop = EventLoop::new();

    let initial_w: u32 = 400;
    let initial_h: u32 = 300;

    let window = WindowBuilder::new()
        .with_title("Powder Game - Rust Edition")
        .with_inner_size(LogicalSize::new(
            (initial_w * SCALE) as f64,
            (initial_h * SCALE) as f64,
        ))
        .build(&event_loop)
        .unwrap();

    #[cfg(windows)]
    unsafe {
        use raw_window_handle::{HasRawWindowHandle, RawWindowHandle};
        if let RawWindowHandle::Win32(h) = window.raw_window_handle() {
            win_hook::win_resize_hook::install(windows::Win32::Foundation::HWND(h.hwnd as isize));
        }
    }

    let mut world = World::new(initial_w, initial_h);

    let pixels = {
        let size = window.inner_size();
        let surface_texture = SurfaceTexture::new(size.width, size.height, &window);
        Pixels::new(initial_w, initial_h, surface_texture).unwrap()
    };

    let mut renderer = Renderer {
        pixels,
        buffer_w: initial_w,
        buffer_h: initial_h,
        textures: crate::render::TextureSystem::new(), 
    };

    let mut ui = UiState::new();

    let mut mouse_pos = (0.0f32, 0.0f32);
    let mut last_mouse_pos = (0.0f32, 0.0f32);
    let mut mouse_down = false;
    let mut painting = false;

    let mut pending_world_resize_commit = false;

    let mut update_accumulator = 0.0;
    let mut fps_timer = Instant::now();
    let mut last_frame_time = Instant::now();
    let mut frames_this_second = 0;

    event_loop.run(move |event, _, control_flow| {
        match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => *control_flow = ControlFlow::Exit,

                WindowEvent::Resized(new_size) => {
                    renderer.resize_surface(new_size.width, new_size.height);

                    let bw = (new_size.width / SCALE).max(10);
                    let bh = (new_size.height / SCALE).max(10);
                    renderer.resize_buffer(bw, bh);

                    pending_world_resize_commit = true;
                    window.request_redraw();
                }

                WindowEvent::CursorMoved { position, .. } => {
                    mouse_pos = (position.x as f32, position.y as f32);

                    if mouse_down {
                        if let Ok((px, py)) = renderer.pixels.window_pos_to_pixel(mouse_pos) {
                            if ui.on_mouse_move(px as i32, py as i32, renderer.buffer_w) {
                                painting = false;
                            }
                        }
                    }
                }

                WindowEvent::MouseInput { button: MouseButton::Left, state, .. } => {
                    mouse_down = state == ElementState::Pressed;

                    if mouse_down {
                        if let Ok((px, py)) = renderer.pixels.window_pos_to_pixel(mouse_pos) {
                            let consumed = ui.on_mouse_down(px as i32, py as i32, renderer.buffer_w);
                            painting = !consumed;
                        } else {
                            painting = false;
                        }
                    } else {
                        ui.on_mouse_up();
                        painting = false;
                    }
                }

                WindowEvent::MouseWheel { delta, .. } => {
                    let dy = match delta {
                        winit::event::MouseScrollDelta::LineDelta(_, y) => y,
                        winit::event::MouseScrollDelta::PixelDelta(pos) => (pos.y / 10.0) as f32,
                    };
                    ui.on_scroll(dy);
                }

                _ => {}
            },

            Event::MainEventsCleared => {
                #[cfg(windows)]
                let is_sizing = win_hook::win_resize_hook::IS_SIZING.load(Ordering::SeqCst);
                #[cfg(not(windows))]
                let is_sizing = false;

                if is_sizing {
                    return;
                }

                if pending_world_resize_commit {
                    world.resize(renderer.buffer_w, renderer.buffer_h);
                    pending_world_resize_commit = false;
                }

                update_accumulator += ui.time_scale;
                let mut updates_this_frame = 0;
                
                while update_accumulator >= 1.0 && updates_this_frame < 50 {
                    // ★ 修复水流形态：将画笔绘制放在时间循环内部！
                    if mouse_down && painting {
                        if let Ok((px, py)) = renderer.pixels.window_pos_to_pixel(mouse_pos) {
                            if !ui.hit_test(px as i32, py as i32, renderer.buffer_w) {
                                let mut b_vx = (mouse_pos.0 - last_mouse_pos.0) / SCALE as f32;
                                let mut b_vy = (mouse_pos.1 - last_mouse_pos.1) / SCALE as f32;
                                // 适当放大鼠标拖拽的力度
                                b_vx *= 0.6;
                                b_vy *= 0.6;
                                
                                match ui.tool {
                                    Tool::Brush => world.paint_circle(px as i32, py as i32, ui.brush_diameter, ui.selected, b_vx, b_vy),
                                    Tool::Eraser => world.erase_circle(px as i32, py as i32, ui.brush_diameter),
                                }
                            }
                        }
                    }

                    world.update();
                    update_accumulator -= 1.0;
                    updates_this_frame += 1;
                }
                
                if updates_this_frame >= 50 {
                    update_accumulator = 0.0;
                }

                // ★ 记录鼠标，用于下一帧算速度
                last_mouse_pos = mouse_pos;
                window.request_redraw();

            }

            Event::RedrawRequested(_) => {
                frames_this_second += 1;
                if fps_timer.elapsed().as_secs_f32() >= 1.0 {
                    ui.fps = frames_this_second;
                    frames_this_second = 0;
                    fps_timer = Instant::now();
                }

                // 1. 渲染世界
                renderer.draw_world_masked(&world);

                // 2. 渲染画笔光标 (在世界之上，UI之下)
                if let Ok((px, py)) = renderer.pixels.window_pos_to_pixel(mouse_pos) {
                    ui.draw_brush_cursor(
                        renderer.pixels.frame_mut(),
                        renderer.buffer_w,
                        renderer.buffer_h,
                        px as i32,
                        py as i32,
                    );
                }

                // 3. 渲染 UI
                ui.draw(renderer.pixels.frame_mut(), renderer.buffer_w, renderer.buffer_h, &renderer.textures);

                if renderer.pixels.render().is_err() {
                    *control_flow = ControlFlow::Exit;
                }

                // ★ 限制最高帧率
                if ui.target_fps > 0 {
                    let target_dt = std::time::Duration::from_secs_f32(1.0 / ui.target_fps as f32);
                    let elapsed = last_frame_time.elapsed();
                    if elapsed < target_dt {
                        std::thread::sleep(target_dt - elapsed);
                    }
                }
                last_frame_time = Instant::now();
            }

            _ => {}
        }
    });
}