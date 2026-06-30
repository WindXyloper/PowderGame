mod cells;
mod render;
mod ui;
mod win_hook;
mod world;

use crate::render::{Renderer, TextureSystem};
use crate::ui::{Tool, UiState, WindowAction}; // ★ 新增 WindowAction 指令包
use crate::cells::Material; 
use crate::world::World;

use std::sync::atomic::Ordering;
use std::time::Instant;
use winit::dpi::LogicalSize;
// ★ 新增 VirtualKeyCode 和 KeyboardInput 处理快捷键
use winit::event::{ElementState, Event, MouseButton, WindowEvent, VirtualKeyCode, KeyboardInput};
use winit::event_loop::{ControlFlow, EventLoop};
use winit::window::{WindowBuilder, Fullscreen}; // ★ 新增全屏支持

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

                // ★ 新增快捷键监听：ESC 暂停、数字键秒切工具
                WindowEvent::KeyboardInput { input: KeyboardInput { state: ElementState::Pressed, virtual_keycode: Some(key), .. }, .. } => {
                    match key {
                        VirtualKeyCode::Escape => ui.modal_open = !ui.modal_open,
                        VirtualKeyCode::Key1 => { ui.tool = Tool::Brush; ui.left_open = true; },
                        VirtualKeyCode::Key2 => { ui.tool = Tool::Eraser; ui.left_open = true; },
                        VirtualKeyCode::Key3 => { ui.tool = Tool::Picker; ui.left_open = true; },
                        VirtualKeyCode::Key4 => { ui.tool = Tool::Bucket; ui.left_open = true; },
                        VirtualKeyCode::Key5 => { ui.tool = Tool::Flashlight; ui.left_open = true; },
                        VirtualKeyCode::Key0 => { ui.confirm_trash = true; },
                        _ => {}
                    }
                }

                WindowEvent::CursorMoved { position, .. } => {
                    mouse_pos = (position.x as f32, position.y as f32);
                    let px = (mouse_pos.0 / SCALE as f32) as i32;
                    let py = (mouse_pos.1 / SCALE as f32) as i32;
                    if mouse_down {
                        // ★ 加上 world.height 作为 bh 给 UI 做自适应锚点
                        if ui.on_mouse_move(px, py, world.width, world.height) { 
                            painting = false;
                        }
                    } else {
                        ui.on_mouse_move(px, py, world.width, world.height);
                    }
                }

                WindowEvent::MouseInput { button: MouseButton::Left, state, .. } => {
                    let pressed = state == ElementState::Pressed;
                    if pressed && !mouse_down { just_clicked = true; }
                    mouse_down = pressed;
                    if mouse_down {
                        let px = (mouse_pos.0 / SCALE as f32) as i32;
                        let py = (mouse_pos.1 / SCALE as f32) as i32;
                        let consumed = ui.on_mouse_down(px, py, world.width, world.height);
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

                // ★ 1. 处理 UI 抛出的窗口操作指令
                match ui.window_action {
                    WindowAction::None => {},
                    WindowAction::ExitGame => *control_flow = ControlFlow::Exit,
                    WindowAction::ClearWorld => world.clear(), // ★ 清空世界响应
                    WindowAction::ToggleFullscreen => {
                        if window.fullscreen().is_some() {
                            window.set_fullscreen(None);
                            ui.is_fullscreen = false;
                        } else {
                            window.set_fullscreen(Some(Fullscreen::Borderless(None)));
                            ui.is_fullscreen = true;
                        }
                    },
                    WindowAction::SetResolution(w, h) => {
                        window.set_inner_size(LogicalSize::new(w as f64, h as f64));
                    }
                }
                ui.clear_action();

                if pending_world_resize_commit {
                    let bw = (renderer.size.width / SCALE).max(10);
                    let bh = (renderer.size.height / SCALE).max(10);
                    world.resize(bw, bh);
                    pending_world_resize_commit = false;
                }

                // ★ 2. 时间暂停：设置界面(modal_open) 或 垃圾桶确认(confirm_trash) 打开时彻底冻结物理世界
                if !ui.modal_open && !ui.confirm_trash {
                    update_accumulator += ui.time_scale;
                    let mut updates_this_frame = 0;
                    
                    while update_accumulator >= 1.0 && updates_this_frame < 50 {
                        if mouse_down && painting {
                            let px = (mouse_pos.0 / SCALE as f32) as i32;
                            let py = (mouse_pos.1 / SCALE as f32) as i32;

                            if !ui.hit_test(px, py, world.width, world.height) {
                                let mut b_vx = (mouse_pos.0 - last_mouse_pos.0) / SCALE as f32;
                                let mut b_vy = (mouse_pos.1 - last_mouse_pos.1) / SCALE as f32;
                                b_vx *= 0.6; b_vy *= 0.6;
                                
                                if ui.selected == Material::BlackHole && ui.tool == Tool::Brush {
                                    if just_clicked {
                                        world.place_blackhole(px, py, ui.brush_diameter);
                                    }
                                } else {
                                    match ui.tool {
                                        Tool::Brush => world.paint_circle(px, py, ui.brush_diameter, ui.selected, b_vx, b_vy),
                                        Tool::Eraser => world.erase_circle(px, py, ui.brush_diameter),
                                        
                                        Tool::Bucket => {
                                            if just_clicked {
                                                world.flood_fill(px, py, ui.selected);
                                            }
                                        },
                                        Tool::Picker => {
                                            if just_clicked {
                                                if let Some(mat) = world.get_material_at(px, py) {
                                                    ui.selected = mat; // 吸取颜色
                                                    ui.tool = Tool::Brush; // 吸完自动切回画笔
                                                }
                                            }
                                        },
                                        Tool::Flashlight => {
                                            // ★ 新增：点一下开灯，点一下关灯
                                            if just_clicked {
                                                ui.flashlight_on = !ui.flashlight_on;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        just_clicked = false; 
                        world.update();
                        update_accumulator -= 1.0;
                        updates_this_frame += 1;
                    }
                    if updates_this_frame >= 50 { update_accumulator = 0.0; }
                } else {
                    just_clicked = false; // 暂停时也要重置单次点击锁
                }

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
                let world_mouse_x = mouse_pos.0 / SCALE as f32;
                let world_mouse_y = mouse_pos.1 / SCALE as f32;
                let tool_id = if ui.tool == Tool::Flashlight && ui.flashlight_on { 5 } else { 0 };
                // ★ 把 ui.show_wind 和 ui.show_heatmap 传进去
                renderer.update_world(&world, (world_mouse_x, world_mouse_y), tool_id, ui.show_wind, ui.show_heatmap);

                // ==========================================
                // 2. CPU 绘制 UI 缓冲 (调色盘、按钮、光标)
                // ==========================================
                let px = (mouse_pos.0 / SCALE as f32) as i32;
                let py = (mouse_pos.1 / SCALE as f32) as i32;
                
                // ★ 调整层级：先把风的拖尾粒子画在最底层
                for &(px, py, p_vx, p_vy, life) in &world.wind_particles { 
                    let ix = px as i32; let iy = py as i32;
                    let bw = renderer.buffer_w as i32; let bh = renderer.buffer_h as i32;
                    if ix >= 0 && iy >= 0 && ix < bw && iy < bh {
                        let speed = (p_vx * p_vx + p_vy * p_vy).sqrt();
                        let tail_len = (speed * 1.5).clamp(1.0, 10.0) as i32;
                        let alpha = (life * 8.0).clamp(0.0, 255.0) as u8;
                        
                        for t in 0..tail_len {
                            let tx = (px - p_vx * t as f32 * 0.15) as i32;
                            let ty = (py - p_vy * t as f32 * 0.15) as i32;
                            if tx >= 0 && ty >= 0 && tx < bw && ty < bh {
                                let pi = ((ty as u32 * renderer.buffer_w + tx as u32) as usize) * 4;
                                renderer.ui_frame[pi] = renderer.ui_frame[pi].saturating_add(alpha / 4);
                                renderer.ui_frame[pi + 1] = renderer.ui_frame[pi + 1].saturating_add((alpha as f32 * 0.6) as u8);
                                renderer.ui_frame[pi + 2] = renderer.ui_frame[pi + 2].saturating_add(alpha);
                                renderer.ui_frame[pi + 3] = renderer.ui_frame[pi + 3].max(alpha);
                            }
                        }
                    }
                }

                // ★ 然后再画 UI（面板和按钮），这样 UI 就会盖住粒子，不会被穿透！
                ui.draw(&mut renderer.ui_frame, renderer.buffer_w, renderer.buffer_h, &textures);
                ui.draw_brush_cursor(&mut renderer.ui_frame, renderer.buffer_w, renderer.buffer_h, px, py);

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