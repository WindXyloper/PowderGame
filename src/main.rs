mod cells;
mod render;
mod ui;
mod win_hook;
mod world;

use crate::render::{Renderer, TextureSystem};
use crate::ui::{Tool, UiState};
use crate::cells::Material; // ★ 加上这一行
use crate::world::World;

use std::sync::atomic::Ordering;
use std::time::Instant;
use winit::dpi::LogicalSize;
use winit::event::{ElementState, Event, MouseButton, WindowEvent};
use winit::event_loop::{ControlFlow, EventLoop};
use winit::window::WindowBuilder;

const SCALE: u32 = 2;
const INITIAL_W: u32 = 400;
const INITIAL_H: u32 = 300;

fn main() {
    let event_loop = EventLoop::new();

    let window = WindowBuilder::new()
        .with_title("Powder Game - GPU Accelerated")
        .with_inner_size(LogicalSize::new(
            (INITIAL_W * SCALE) as f64,
            (INITIAL_H * SCALE) as f64,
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

    let mut world = World::new(INITIAL_W, INITIAL_H);

    let size = window.inner_size();
    let mut renderer = pollster::block_on(Renderer::new(&window, size, world.width, world.height));

    // 加载 UI 调色盘贴图
    let textures = TextureSystem::new();
    let mut ui = UiState::new();

    let mut mouse_pos = (0.0f32, 0.0f32);
    let mut last_mouse_pos = (0.0f32, 0.0f32);
    let mut mouse_down = false;
    let mut just_clicked = false; // ★ 新增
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
                    renderer.resize(new_size);
                    pending_world_resize_commit = true;
                    window.request_redraw();
                }

                WindowEvent::CursorMoved { position, .. } => {
                    mouse_pos = (position.x as f32, position.y as f32);
                    if mouse_down {
                        let px = (mouse_pos.0 / SCALE as f32) as i32;
                        let py = (mouse_pos.1 / SCALE as f32) as i32;
                        if ui.on_mouse_move(px, py, world.width) {
                            painting = false;
                        }
                    } else {
                        // 即使没按下鼠标，也要传给 UI 判定 Hover 状态
                        let px = (mouse_pos.0 / SCALE as f32) as i32;
                        let py = (mouse_pos.1 / SCALE as f32) as i32;
                        ui.on_mouse_move(px, py, world.width);
                    }
                }

                WindowEvent::MouseInput { button: MouseButton::Left, state, .. } => {
                    let pressed = state == ElementState::Pressed;
                    if pressed && !mouse_down {
                        just_clicked = true; // ★ 只有从弹起到按下的瞬间触发一次
                    }
                    mouse_down = pressed;
                    if mouse_down {
                        let px = (mouse_pos.0 / SCALE as f32) as i32;
                        let py = (mouse_pos.1 / SCALE as f32) as i32;
                        let consumed = ui.on_mouse_down(px, py, world.width);
                        painting = !consumed;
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

                if is_sizing { return; }

                if pending_world_resize_commit {
                    let bw = (renderer.size.width / SCALE).max(10);
                    let bh = (renderer.size.height / SCALE).max(10);
                    world.resize(bw, bh);
                    pending_world_resize_commit = false;
                }

                update_accumulator += ui.time_scale;
                let mut updates_this_frame = 0;
                
                while update_accumulator >= 1.0 && updates_this_frame < 50 {
                    if mouse_down && painting {
                        let px = (mouse_pos.0 / SCALE as f32) as i32;
                        let py = (mouse_pos.1 / SCALE as f32) as i32;

                        if !ui.hit_test(px, py, world.width) {
                            let mut b_vx = (mouse_pos.0 - last_mouse_pos.0) / SCALE as f32;
                            let mut b_vy = (mouse_pos.1 - last_mouse_pos.1) / SCALE as f32;
                            b_vx *= 0.6;
                            b_vy *= 0.6;
                            
                            // ★ 拦截黑洞的连续绘制
                            if ui.selected == Material::BlackHole && ui.tool == Tool::Brush {
                                if just_clicked {
                                    world.place_blackhole(px, py, ui.brush_diameter);
                                }
                            } else {
                                match ui.tool {
                                    Tool::Brush => world.paint_circle(px, py, ui.brush_diameter, ui.selected, b_vx, b_vy),
                                    Tool::Eraser => world.erase_circle(px, py, ui.brush_diameter),
                                }
                            }
                        }
                    }
                    just_clicked = false; // ★ 处理完物理步后立即复位，保证严格单次触发
                    world.update();
                    update_accumulator -= 1.0;
                    updates_this_frame += 1;
                }
                
                if updates_this_frame >= 50 { update_accumulator = 0.0; }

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

                // ==========================================
                // 1. 将物理世界的数据上传到 GPU
                // ==========================================
                renderer.update_world(&world);

                // ==========================================
                // 2. CPU 绘制 UI 缓冲 (调色盘、按钮、光标)
                // ==========================================
                let px = (mouse_pos.0 / SCALE as f32) as i32;
                let py = (mouse_pos.1 / SCALE as f32) as i32;
                ui.draw(&mut renderer.ui_frame, renderer.buffer_w, renderer.buffer_h, &textures);
                ui.draw_brush_cursor(&mut renderer.ui_frame, renderer.buffer_w, renderer.buffer_h, px, py);

                // ★ 新增：将风的拖尾粒子用加法混合画到 UI 层上
                for &(px, py, p_vx, p_vy, life) in &world.wind_particles { // ★ 接收 5 个参数
                    let ix = px as i32; let iy = py as i32;
                    let bw = renderer.buffer_w as i32; let bh = renderer.buffer_h as i32;
                    if ix >= 0 && iy >= 0 && ix < bw && iy < bh {
                        // ★ 直接使用粒子自己的惯性速度 p_vx, p_vy，不再去网格里乱找了
                        let speed = (p_vx * p_vx + p_vy * p_vy).sqrt();
                        let tail_len = (speed * 1.5).clamp(1.0, 10.0) as i32;
                        let alpha = (life * 8.0).clamp(0.0, 255.0) as u8;
                        
                        for t in 0..tail_len {
                            let tx = (px - p_vx * t as f32 * 0.15) as i32;
                            let ty = (py - p_vy * t as f32 * 0.15) as i32;
                            if tx >= 0 && ty >= 0 && tx < bw && ty < bh {
                                let pi = ((ty as u32 * renderer.buffer_w + tx as u32) as usize) * 4;
                                // Additive blending (加法混合发光)
                                renderer.ui_frame[pi] = renderer.ui_frame[pi].saturating_add(alpha / 4);
                                renderer.ui_frame[pi + 1] = renderer.ui_frame[pi + 1].saturating_add((alpha as f32 * 0.6) as u8);
                                renderer.ui_frame[pi + 2] = renderer.ui_frame[pi + 2].saturating_add(alpha);
                                renderer.ui_frame[pi + 3] = renderer.ui_frame[pi + 3].max(alpha);
                            }
                        }
                    }
                }

                // 3. 将 UI 数据上传到 GPU 叠加层
                renderer.update_ui();

                // ==========================================
                // 4. GPU 执行多图层混合渲染
                // ==========================================
                match renderer.render() {
                    Ok(_) => {}
                    // ★ 把 Outdated 和 Lost 放一起，静默重置即可，不要再打印报错了
                    Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                        renderer.resize(renderer.size);
                    }
                    Err(wgpu::SurfaceError::OutOfMemory) => *control_flow = ControlFlow::Exit,
                    // 忽略 Timeout 错误（显卡有时会反应慢）
                    Err(wgpu::SurfaceError::Timeout) => {}
                    Err(e) => eprintln!("{:?}", e),
                }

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