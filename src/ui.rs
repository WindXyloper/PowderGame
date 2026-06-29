use crate::cells::Material;
use crate::render::TextureSystem;
use strum::IntoEnumIterator;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Brush, Eraser, Picker, Bucket, Flashlight,
}

// ★ UI 向外抛出的系统指令包
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WindowAction {
    None, ToggleFullscreen, SetResolution(u32, u32), ExitGame, ClearWorld,
}

// ★ 资产解耦：未来这里可以很方便地映射到 assets 文件夹的 PNG
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IconType {
    Gear, Brush, Eraser, Picker, Bucket, Flashlight, Trash, ArrowL, ArrowR
}

#[derive(Clone)]
pub struct UiState {
    pub tool: Tool,
    pub selected: Material,
    pub hovered: Option<Material>,
    
    pub left_open: bool, pub right_open: bool, pub modal_open: bool,
    pub confirm_trash: bool, // 二次确认弹窗
    pub flashlight_on: bool, // ★ 新增：手电筒开关状态
    
    pub show_fps: bool, pub show_wind: bool, pub show_heatmap: bool,
    pub time_scale: f32, pub brush_diameter: u32, pub palette_scroll: f32,
    pub fps: u32, pub target_fps: u32, 

    pub window_action: WindowAction, pub is_fullscreen: bool, res_index: usize,
    dragging_slider: bool, dragging_time: bool,
}

const RESOLUTIONS: [(u32, u32); 4] = [(800, 600), (1280, 720), (1600, 900), (1920, 1080)];

#[derive(Clone, Copy)]
struct Rect { x: i32, y: i32, w: i32, h: i32 }
impl Rect { 
    fn contains(self, px: i32, py: i32) -> bool { 
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h 
    } 
}

impl UiState {
    pub fn new() -> Self {
        Self {
            tool: Tool::Brush, selected: Material::Sand, hovered: None,
            left_open: true, right_open: true, modal_open: false, confirm_trash: false,
            flashlight_on: true, 
            show_fps: true, show_wind: false, show_heatmap: false,
            time_scale: 1.0, brush_diameter: 9, palette_scroll: 0.0, fps: 0,
            target_fps: 60, 
            window_action: WindowAction::None, is_fullscreen: false, res_index: 0,
            dragging_slider: false, dragging_time: false,
        }
    }

    pub fn clear_action(&mut self) { self.window_action = WindowAction::None; }

    fn max_scroll(&self) -> f32 {
        let rows = (Material::iter().count() as i32 + 1) / 2;
        let content_h = 8 + rows * (24 + 8);
        (content_h - 180).max(0) as f32
    }
    
    pub fn on_scroll(&mut self, dy: f32) {
        if self.right_open && !self.modal_open {
            self.palette_scroll = (self.palette_scroll - dy * 15.0).clamp(0.0, self.max_scroll());
        }
    }

    pub fn on_mouse_down(&mut self, px: i32, py: i32, bw: u32, bh: u32) -> bool {
        let bwi = bw as i32; let bhi = bh as i32;

        // 1. 模态窗口拦截
        if self.modal_open {
            let mx = bwi / 2 - 110; let my = bhi / 2 - 80;
            let m_rect = Rect { x: mx, y: my, w: 220, h: 160 };
            
            if m_rect.contains(px, py) {
                let btn_fps = Rect { x: mx+12, y: my+32, w: 80, h: 16 };
                if btn_fps.contains(px, py) { self.show_fps = !self.show_fps; }
                
                let btn_heat = Rect { x: mx+100, y: my+32, w: 80, h: 16 };
                if btn_heat.contains(px, py) { self.show_heatmap = !self.show_heatmap; }
                
                let btn_wind = Rect { x: mx+12, y: my+52, w: 80, h: 16 };
                if btn_wind.contains(px, py) { self.show_wind = !self.show_wind; }
                
                let btn_target_fps = Rect { x: mx+100, y: my+52, w: 80, h: 16 };
                if btn_target_fps.contains(px, py) {
                    self.target_fps = match self.target_fps { 30 => 60, 60 => 144, 144 => 0, _ => 30 };
                }
                
                let t_slider = Rect { x: mx+12, y: my+76, w: 196, h: 12 };
                if t_slider.contains(px, py) { self.dragging_time = true; self.time_scale = (((px - t_slider.x) as f32 / t_slider.w as f32) * 10.0).clamp(0.0, 10.0); }
                
                let btn_fs = Rect { x: mx+12, y: my+100, w: 80, h: 16 };
                if btn_fs.contains(px, py) { self.window_action = WindowAction::ToggleFullscreen; }
                
                let btn_res = Rect { x: mx+100, y: my+100, w: 108, h: 16 };
                if !self.is_fullscreen && btn_res.contains(px, py) {
                    self.res_index = (self.res_index + 1) % RESOLUTIONS.len();
                    let (rw, rh) = RESOLUTIONS[self.res_index];
                    self.window_action = WindowAction::SetResolution(rw, rh);
                }
                
                let btn_resume = Rect { x: mx+12, y: my+128, w: 80, h: 16 };
                if btn_resume.contains(px, py) { self.modal_open = false; }
                
                let btn_exit = Rect { x: mx+128, y: my+128, w: 80, h: 16 };
                if btn_exit.contains(px, py) { self.window_action = WindowAction::ExitGame; }
            }
            return true; 
        }

        // 垃圾桶确认弹窗
        if self.confirm_trash {
            let cx = bwi / 2 - 80; let cy = bhi / 2 - 40;
            let c_rect = Rect { x: cx, y: cy, w: 160, h: 80 };
            if c_rect.contains(px, py) {
                let btn_yes = Rect { x: cx+12, y: cy+50, w: 60, h: 16 };
                if btn_yes.contains(px, py) {
                    self.window_action = WindowAction::ClearWorld;
                    self.confirm_trash = false;
                }
                let btn_no = Rect { x: cx+88, y: cy+50, w: 60, h: 16 };
                if btn_no.contains(px, py) {
                    self.confirm_trash = false;
                }
            }
            return true;
        }

        // 2. 左侧工具栏
        let l_btn = Rect { x: if self.left_open { 32 } else { 0 }, y: 20, w: 12, h: 24 };
        if l_btn.contains(px, py) { self.left_open = !self.left_open; return true; }

        let l_panel = Rect { x: 0, y: 20, w: 32, h: 220 }; 
        if self.left_open && l_panel.contains(px, py) {
            let idx = (py - 20) / 28;
            match idx {
                0 => self.modal_open = true,
                1 => self.tool = Tool::Brush,
                2 => self.tool = Tool::Eraser,
                3 => self.tool = Tool::Picker,
                4 => self.tool = Tool::Bucket,
                5 => self.tool = Tool::Flashlight,
                6 => self.confirm_trash = true, 
                _ => {}
            }
            return true;
        }

        if self.left_open && (self.tool == Tool::Brush || self.tool == Tool::Eraser) {
            let slider = Rect { x: 8, y: bhi - 40, w: 100, h: 16 };
            if slider.contains(px, py) {
                self.dragging_slider = true;
                self.brush_diameter = (((px - slider.x) as f32 / slider.w as f32).clamp(0.0, 1.0) * 50.0 + 1.0) as u32;
                return true;
            }
        }

        // 3. 右侧材质栏
        let r_btn = Rect { x: bwi - (if self.right_open { 76 } else { 12 }), y: 20, w: 12, h: 24 };
        if r_btn.contains(px, py) { self.right_open = !self.right_open; return true; }

        if self.right_open {
            let r_rect = Rect { x: bwi - 64, y: 20, w: 64, h: 180 };
            if r_rect.contains(px, py) {
                for (idx, mat) in Material::iter().enumerate() {
                    let col = idx as i32 % 2; let row = idx as i32 / 2;
                    let sw_r = Rect { x: bwi - 64 + 8 + col * 28, y: 20 + 8 + row * 28 - self.palette_scroll as i32, w: 24, h: 24 };
                    if sw_r.y >= 20 && sw_r.y + 24 <= 200 && sw_r.contains(px, py) {
                        self.selected = mat; return true;
                    }
                }
                return true;
            }
        }
        false
    }

    pub fn on_mouse_move(&mut self, px: i32, py: i32, bw: u32, bh: u32) -> bool {
        let bwi = bw as i32; let bhi = bh as i32;
        self.hovered = None;

        if self.modal_open {
            if self.dragging_time {
                let mx = bwi / 2 - 110; let my = bhi / 2 - 80;
                let t_slider = Rect { x: mx+12, y: my+76, w: 196, h: 12 };
                self.time_scale = (((px - t_slider.x) as f32 / t_slider.w as f32).clamp(0.0, 1.0) * 10.0);
            }
            return true;
        }

        if self.left_open && self.dragging_slider {
            let slider = Rect { x: 8, y: bhi - 40, w: 100, h: 16 };
            self.brush_diameter = (((px - slider.x) as f32 / slider.w as f32).clamp(0.0, 1.0) * 50.0 + 1.0) as u32;
            return true;
        }

        if self.right_open {
            let r_rect = Rect { x: bwi - 64, y: 20, w: 64, h: 180 };
            if r_rect.contains(px, py) {
                for (idx, mat) in Material::iter().enumerate() {
                    let col = idx as i32 % 2; let row = idx as i32 / 2;
                    let sw_r = Rect { x: bwi - 64 + 8 + col * 28, y: 20 + 8 + row * 28 - self.palette_scroll as i32, w: 24, h: 24 };
                    if sw_r.y >= 20 && sw_r.y + 24 <= 200 && sw_r.contains(px, py) {
                        self.hovered = Some(mat);
                    }
                }
            }
        }
        false
    }

    pub fn on_mouse_up(&mut self) { self.dragging_slider = false; self.dragging_time = false; }

    pub fn hit_test(&self, px: i32, py: i32, bw: u32, bh: u32) -> bool {
        if self.modal_open || self.confirm_trash { return true; }
        let bwi = bw as i32; let bhi = bh as i32;
        
        let l_btn = Rect { x: if self.left_open { 32 } else { 0 }, y: 20, w: 12, h: 24 };
        if l_btn.contains(px, py) { return true; }
        
        let l_panel = Rect { x: 0, y: 20, w: 32, h: 220 };
        if self.left_open && l_panel.contains(px, py) { return true; }
        
        let slider = Rect { x: 8, y: bhi - 40, w: 100, h: 16 };
        if self.left_open && (self.tool == Tool::Brush || self.tool == Tool::Eraser) && slider.contains(px, py) { return true; }
        
        let r_btn = Rect { x: bwi - (if self.right_open { 76 } else { 12 }), y: 20, w: 12, h: 24 };
        if r_btn.contains(px, py) { return true; }
        
        let r_panel = Rect { x: bwi - 64, y: 20, w: 64, h: 180 };
        if self.right_open && r_panel.contains(px, py) { return true; }
        
        false
    }

    pub fn draw(&self, frame: &mut [u8], bw: u32, bh: u32, textures: &TextureSystem) {
        let bwi = bw as i32; let bhi = bh as i32;

        if self.show_fps { draw_text(frame, bw, bh, 8, 8, &format!("FPS {}", self.fps), [255, 255, 0, 255]); }

        // 绘制左侧栏
        let l_btn = Rect { x: if self.left_open { 32 } else { 0 }, y: 20, w: 12, h: 24 };
        fill_rect(frame, bw, bh, l_btn, [40, 40, 40, 255]);
        draw_icon(frame, bw, bh, l_btn.x + 1, l_btn.y + 6, if self.left_open { IconType::ArrowL } else { IconType::ArrowR });
        
        if self.left_open {
            fill_rect(frame, bw, bh, Rect { x: 0, y: 20, w: 32, h: 220 }, [32, 32, 32, 220]);
            let icons = [IconType::Gear, IconType::Brush, IconType::Eraser, IconType::Picker, IconType::Bucket, IconType::Flashlight, IconType::Trash];
            let active_idx = match self.tool { Tool::Brush=>1, Tool::Eraser=>2, Tool::Picker=>3, Tool::Bucket=>4, Tool::Flashlight=>5 };
            
            for (i, icon) in icons.iter().enumerate() {
                let r = Rect { x: 4, y: 24 + i as i32 * 28, w: 24, h: 24 };
                if i > 0 && i < 6 && active_idx == i { 
                    fill_rect(frame, bw, bh, r, [80, 80, 80, 255]); stroke_rect(frame, bw, bh, r, [200, 200, 200, 255]); 
                } else { 
                    fill_rect(frame, bw, bh, r, [50, 50, 50, 255]); stroke_rect(frame, bw, bh, r, [100, 100, 100, 255]); 
                }
                draw_icon(frame, bw, bh, r.x + 7, r.y + 7, *icon);
            }

            if self.tool == Tool::Brush || self.tool == Tool::Eraser {
                let slider = Rect { x: 8, y: bhi - 40, w: 100, h: 16 };
                fill_rect(frame, bw, bh, slider, [50, 50, 50, 200]); stroke_rect(frame, bw, bh, slider, [120, 120, 120, 255]);
                let knob_x = slider.x + ((self.brush_diameter as f32 / 50.0) * slider.w as f32) as i32;
                fill_rect(frame, bw, bh, Rect { x: knob_x - 2, y: slider.y - 2, w: 5, h: 20 }, [220, 220, 220, 255]);
                draw_text(frame, bw, bh, slider.x + 4, slider.y - 8, &format!("SIZE {:02}", self.brush_diameter), [200, 200, 200, 255]);
            }
        }

        // 绘制右侧栏
        let r_btn = Rect { x: bwi - (if self.right_open { 76 } else { 12 }), y: 20, w: 12, h: 24 };
        fill_rect(frame, bw, bh, r_btn, [40, 40, 40, 255]);
        draw_icon(frame, bw, bh, r_btn.x + 1, r_btn.y + 6, if self.right_open { IconType::ArrowR } else { IconType::ArrowL });

        if self.right_open {
            let clip_y_min = 20; let clip_y_max = 200;
            fill_rect(frame, bw, bh, Rect { x: bwi - 64, y: 20, w: 64, h: 180 }, [32, 32, 32, 220]);
            
            for (idx, mat) in Material::iter().enumerate() {
                let col = idx as i32 % 2; let row = idx as i32 / 2;
                let cr = Rect { x: bwi - 64 + 8 + col * 28, y: 20 + 8 + row * 28 - self.palette_scroll as i32, w: 24, h: 24 };
                
                if cr.y + cr.h > clip_y_min && cr.y < clip_y_max {
                    let start_y = cr.y.max(clip_y_min);
                    let end_y = (cr.y + cr.h).min(clip_y_max);
                    
                    if end_y > start_y {
                        for py in start_y..end_y {
                            for px in cr.x..(cr.x + cr.w) {
                                if px >= 0 && (px as u32) < bw && (py as u32) < bh {
                                    let tex_px = (px - cr.x) as u32;
                                    let tex_py = (py - cr.y) as u32;
                                    
                                    let c = if let Some(solid) = mat.to_solid() {
                                        textures.get_pixel_for(solid, tex_px, tex_py)
                                    } else {
                                        mat.preview_color()
                                    };
                                    
                                    if c[3] > 128 { 
                                        let i = ((py as u32 * bw + px as u32) as usize) * 4;
                                        frame[i..i+4].copy_from_slice(&c);
                                    }
                                }
                            }
                        }
                        
                        let draw_r = Rect { x: cr.x, y: start_y, w: cr.w, h: end_y - start_y };
                        if self.selected == mat { stroke_rect(frame, bw, bh, draw_r, [255, 255, 255, 255]); }
                        else if self.hovered == Some(mat) { stroke_rect(frame, bw, bh, draw_r, [180, 180, 180, 255]); }
                        else { stroke_rect(frame, bw, bh, draw_r, [80, 80, 80, 255]); }
                    }
                }
            }
            let label = Rect { x: bwi - 64, y: 200, w: 64, h: 16 };
            fill_rect(frame, bw, bh, label, [20, 20, 20, 255]);
            let name = self.hovered.unwrap_or(self.selected).name();
            draw_text(frame, bw, bh, label.x + 4, label.y + 6, name, [255, 200, 0, 255]);
        }

        // 垃圾桶二次确认弹窗
        if self.confirm_trash {
            for i in (0..(bw * bh * 4) as usize).step_by(4) {
                frame[i] = frame[i] / 2; frame[i+1] = frame[i+1] / 2; frame[i+2] = frame[i+2] / 2;
            }
            let cx = bwi / 2 - 80; let cy = bhi / 2 - 40;
            let c_rect = Rect { x: cx, y: cy, w: 160, h: 80 };
            fill_rect(frame, bw, bh, c_rect, [80, 20, 20, 240]);
            stroke_rect(frame, bw, bh, c_rect, [200, 50, 50, 255]);
            draw_text(frame, bw, bh, cx + 36, cy + 16, "CLEAR WORLD?", [255, 255, 255, 255]);
            button(frame, bw, bh, Rect { x: cx+12, y: cy+50, w: 60, h: 16 }, "YES", false);
            button(frame, bw, bh, Rect { x: cx+88, y: cy+50, w: 60, h: 16 }, "NO", false);
        }

        // 居中模态面板
        if self.modal_open {
            if !self.confirm_trash {
                for i in (0..(bw * bh * 4) as usize).step_by(4) {
                    frame[i] = frame[i] / 3; frame[i+1] = frame[i+1] / 3; frame[i+2] = frame[i+2] / 3;
                }
            }
            
            let mx = bwi / 2 - 110; let my = bhi / 2 - 80;
            let m_rect = Rect { x: mx, y: my, w: 220, h: 160 };
            fill_rect(frame, bw, bh, m_rect, [40, 40, 40, 240]); stroke_rect(frame, bw, bh, m_rect, [150, 150, 150, 255]);
            draw_text(frame, bw, bh, mx + 80, my + 10, "SETTINGS", [255, 255, 255, 255]);

            button(frame, bw, bh, Rect { x: mx+12, y: my+32, w: 80, h: 16 }, "SHOW FPS", self.show_fps);
            button(frame, bw, bh, Rect { x: mx+100, y: my+32, w: 80, h: 16 }, "HEATMAP", self.show_heatmap);
            
            button(frame, bw, bh, Rect { x: mx+12, y: my+52, w: 80, h: 16 }, "SHOW WIND", self.show_wind);
            let fps_text = if self.target_fps == 0 { "MAX UNL".to_string() } else { format!("MAX {}", self.target_fps) };
            button(frame, bw, bh, Rect { x: mx+100, y: my+52, w: 80, h: 16 }, &fps_text, false);

            let t_slider = Rect { x: mx+12, y: my+76, w: 196, h: 12 };
            fill_rect(frame, bw, bh, t_slider, [60, 60, 60, 255]); stroke_rect(frame, bw, bh, t_slider, [120, 120, 120, 255]);
            let t_knob = t_slider.x + ((self.time_scale / 10.0) * t_slider.w as f32) as i32;
            fill_rect(frame, bw, bh, Rect { x: t_knob-2, y: t_slider.y-2, w: 5, h: 16 }, [255, 100, 100, 255]);
            draw_text(frame, bw, bh, mx+12, t_slider.y - 8, &format!("TIME SPEED {:.1}", self.time_scale), [255, 200, 200, 255]);

            button(frame, bw, bh, Rect { x: mx+12, y: my+100, w: 80, h: 16 }, if self.is_fullscreen { "FULLSCREEN" } else { "WINDOWED" }, self.is_fullscreen);
            let res_btn = Rect { x: mx+100, y: my+100, w: 108, h: 16 };
            if self.is_fullscreen {
                fill_rect(frame, bw, bh, res_btn, [30, 30, 30, 255]); draw_text(frame, bw, bh, res_btn.x + 6, res_btn.y + 5, "LOCKED IN FS", [100, 100, 100, 255]);
            } else {
                let (rw, rh) = RESOLUTIONS[self.res_index];
                button(frame, bw, bh, res_btn, &format!("RES {}x{}", rw, rh), false);
            }

            button(frame, bw, bh, Rect { x: mx+12, y: my+128, w: 80, h: 16 }, "RESUME", false);
            button(frame, bw, bh, Rect { x: mx+128, y: my+128, w: 80, h: 16 }, "EXIT GAME", true);
        }
    }

    pub fn draw_brush_cursor(&self, frame: &mut [u8], bw: u32, bh: u32, cx: i32, cy: i32) {
        if self.hit_test(cx, cy, bw, bh) { return; }

        if self.tool == Tool::Picker {
            draw_icon(frame, bw, bh, cx, cy - 9, IconType::Picker); return;
        } else if self.tool == Tool::Bucket {
            draw_icon(frame, bw, bh, cx - 4, cy - 8, IconType::Bucket); return;
        } else if self.tool == Tool::Flashlight {
            draw_icon(frame, bw, bh, cx - 4, cy - 4, IconType::Flashlight); return;
        }

        let r = (self.brush_diameter as i32).max(1) / 2;
        let r2 = r * r;

        if self.selected == Material::BlackHole && self.tool == Tool::Brush {
            let eh_r = (self.brush_diameter as i32).max(1) / 2; 
            let eh_r2 = eh_r * eh_r;
            let g_r = eh_r * 4; 
            let g_r2 = g_r * g_r;
            
            for dy in -g_r..=g_r {
                for dx in -g_r..=g_r {
                    let d2 = dx * dx + dy * dy;
                    if d2 <= eh_r2 {
                        let is_inner = (dx - 1) * (dx - 1) + dy * dy > eh_r2 || (dx + 1) * (dx + 1) + dy * dy > eh_r2 || dx * dx + (dy - 1) * (dy - 1) > eh_r2 || dx * dx + (dy + 1) * (dy + 1) > eh_r2;
                        if is_inner {
                            let px = cx + dx; let py = cy + dy;
                            if px >= 0 && py >= 0 && (px as u32) < bw && (py as u32) < bh {
                                let i = ((py as u32 * bw + px as u32) as usize) * 4;
                                frame[i..i+4].copy_from_slice(&[255, 255, 255, 255]); 
                            }
                        }
                    }
                    if d2 <= g_r2 && d2 > eh_r2 {
                        let is_outer = (dx - 1) * (dx - 1) + dy * dy > g_r2 || (dx + 1) * (dx + 1) + dy * dy > g_r2 || dx * dx + (dy - 1) * (dy - 1) > g_r2 || dx * dx + (dy + 1) * (dy + 1) > g_r2;
                        if is_outer {
                            let px = cx + dx; let py = cy + dy;
                            if px >= 0 && py >= 0 && (px as u32) < bw && (py as u32) < bh {
                                let i = ((py as u32 * bw + px as u32) as usize) * 4;
                                frame[i..i+4].copy_from_slice(&[255, 50, 50, 255]); 
                            }
                        }
                    }
                }
            }
            return; 
        }

        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 {
                    let is_edge = (dx - 1) * (dx - 1) + dy * dy > r2 || (dx + 1) * (dx + 1) + dy * dy > r2 || dx * dx + (dy - 1) * (dy - 1) > r2 || dx * dx + (dy + 1) * (dy + 1) > r2;
                    if is_edge {
                        let px = cx + dx; let py = cy + dy;
                        if px >= 0 && py >= 0 && (px as u32) < bw && (py as u32) < bh {
                            let i = ((py as u32 * bw + px as u32) as usize) * 4;
                            frame[i..i+4].copy_from_slice(if self.tool == Tool::Eraser { &[255, 50, 50, 255] } else { &[255, 255, 255, 255] });
                        }
                    }
                }
            }
        }
    }  
}

// ---------------- UI绘制库 ----------------
fn draw_icon(frame: &mut [u8], bw: u32, bh: u32, x: i32, y: i32, icon_type: IconType) {
    let icon_data: &[&str] = match icon_type {
        IconType::Gear => &["..W....W..", "...WWWW...", "W.WDDDDW.W", ".WW.WW.WW.", "..DW..WD..", "..DW..WD..", ".WW.WW.WW.", "W.WDDDDW.W", "...WWWW...", "..W....W.."],
        IconType::Brush => &["........WW", ".......WW.", "......WG..", "....WWG...", "...WGW....", "..WG......", ".WD.......", "W.........", "..........", ".........."],
        IconType::Eraser => &["..........", "....WWWW..", "...WWWWWW.", "..WWRRRRW.", ".WWRRRRWW.", ".WRRRRWW..", "..RRWW....", "...W......", "..........", ".........."],
        IconType::Picker => &["........WW", ".......WW.", "......WD..", "....WWD...", "...WDW....", "..WD......", ".WD.......", "W.........", "..........", ".........."],
        IconType::Bucket => &["..........", "..WWWW....", ".W....W...", ".WWWWWW...", ".WRRRRW...", ".WRRRRW...", "..WWWW....", "....R.....", "....R.....", ".........."],
        IconType::Flashlight => &["...DDDD...", "..DWWWWD..", "..DWWWWD..", "...DDDD...", "....DD....", "....DD....", "....DD....", "..........", "...Y..Y...", "..Y....Y.."],
        IconType::Trash => &["..........", "..WWWWWW..", "...WWWW...", "..W....W..", "..W.WW.W..", "..W.WW.W..", "..W.WW.W..", "..WWWWWW..", "..........", ".........."],
        IconType::ArrowL => &[".........W", "........WW", ".......WWW", "......WWWW", ".....WWWWW", "......WWWW", ".......WWW", "........WW", ".........W", ".........."],
        IconType::ArrowR => &["W.........", "WW........", "WWW.......", "WWWW......", "WWWWW.....", "WWWW......", "WWW.......", "WW........", "W.........", ".........."],
    };

    for (row_idx, row_str) in icon_data.iter().enumerate() {
        for (col_idx, ch) in row_str.chars().enumerate() {
            let px = x + col_idx as i32; let py = y + row_idx as i32;
            if px < 0 || py < 0 || px >= bw as i32 || py >= bh as i32 { continue; }
            let color = match ch {
                'W' => Some([255, 255, 255, 255]), 'G' => Some([180, 180, 180, 255]),
                'D' => Some([100, 100, 100, 255]), 'R' => Some([255, 80, 80, 255]),
                'B' => Some([80, 180, 255, 255]),  'Y' => Some([255, 220, 80, 255]),
                _ => None,
            };
            if let Some(c) = color {
                let i = ((py as u32 * bw + px as u32) as usize) * 4;
                frame[i..i+4].copy_from_slice(&c);
            }
        }
    }
}

fn button(frame: &mut [u8], bw: u32, bh: u32, r: Rect, text: &str, active: bool) {
    let bg = if active { [70, 70, 70, 255] } else { [45, 45, 45, 255] };
    fill_rect(frame, bw, bh, r, bg);
    stroke_rect(frame, bw, bh, r, [110, 110, 110, 255]);
    draw_text(frame, bw, bh, r.x + 6, r.y + 5, text, [240, 240, 240, 255]);
}

fn fill_rect(frame: &mut [u8], bw: u32, bh: u32, r: Rect, c: [u8; 4]) {
    let x0 = r.x.max(0) as u32;
    let y0 = r.y.max(0) as u32;
    let x1 = (r.x + r.w).min(bw as i32).max(0) as u32;
    let y1 = (r.y + r.h).min(bh as i32).max(0) as u32;
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * bw + x) as usize) * 4;
            frame[i..i + 4].copy_from_slice(&c);
        }
    }
}

fn stroke_rect(frame: &mut [u8], bw: u32, bh: u32, r: Rect, c: [u8; 4]) {
    fill_rect(frame, bw, bh, Rect { x: r.x, y: r.y, w: r.w, h: 1 }, c);
    fill_rect(frame, bw, bh, Rect { x: r.x, y: r.y + r.h - 1, w: r.w, h: 1 }, c);
    fill_rect(frame, bw, bh, Rect { x: r.x, y: r.y, w: 1, h: r.h }, c);
    fill_rect(frame, bw, bh, Rect { x: r.x + r.w - 1, y: r.y, w: 1, h: r.h }, c);
}

fn draw_text(frame: &mut [u8], bw: u32, bh: u32, x: i32, y: i32, s: &str, c: [u8; 4]) {
    let mut cx = x;
    for ch in s.chars() {
        if ch == '.' || ch == ':' {
            draw_dot(frame, bw, bh, cx, y, ch, c);
            cx += 2;
        } else {
            draw_char3x5(frame, bw, bh, cx, y, ch, c);
            cx += 4;
        }
    }
}

fn draw_dot(frame: &mut [u8], bw: u32, bh: u32, x: i32, y: i32, ch: char, c: [u8; 4]) {
    let px = x;
    let py = if ch == '.' { y + 4 } else { y + 1 };
    
    if px >= 0 && py >= 0 && (px as u32) < bw && (py as u32) < bh {
        let i = (((py as u32) * bw + (px as u32)) as usize) * 4;
        frame[i..i + 4].copy_from_slice(&c);
    }
    
    if ch == ':' {
        let py2 = y + 3;
        if px >= 0 && py2 >= 0 && (px as u32) < bw && (py2 as u32) < bh {
            let i = (((py2 as u32) * bw + (px as u32)) as usize) * 4;
            frame[i..i + 4].copy_from_slice(&c);
        }
    }
}

fn draw_char3x5(frame: &mut [u8], bw: u32, bh: u32, x: i32, y: i32, ch: char, c: [u8; 4]) {
    let pat: [u8; 5] = match ch {
        'A' => [0b111, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b111, 0b100, 0b100, 0b100, 0b111],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' => [0b111, 0b100, 0b111, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b111, 0b100, 0b100],
        'G' => [0b111, 0b100, 0b101, 0b101, 0b111],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'J' => [0b001, 0b001, 0b001, 0b101, 0b111],
        'K' => [0b101, 0b110, 0b100, 0b110, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' => [0b101, 0b111, 0b101, 0b101, 0b101],
        'N' => [0b111, 0b101, 0b101, 0b101, 0b101],
        'O' => [0b111, 0b101, 0b101, 0b101, 0b111],
        'P' => [0b111, 0b101, 0b111, 0b100, 0b100],
        'Q' => [0b111, 0b101, 0b111, 0b001, 0b001],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b111, 0b100, 0b111, 0b001, 0b111],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' => [0b101, 0b101, 0b101, 0b101, 0b111],
        'V' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'W' => [0b101, 0b101, 0b101, 0b111, 0b101],
        'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        _ => [0, 0, 0, 0, 0],
    };

    for (row, bits) in pat.iter().enumerate() {
        for col in 0..3 {
            if (bits >> (2 - col)) & 1 == 1 {
                let px = x + col as i32;
                let py = y + row as i32;
                if px >= 0 && py >= 0 && (px as u32) < bw && (py as u32) < bh {
                    let i = (((py as u32) * bw + (px as u32)) as usize) * 4;
                    frame[i..i + 4].copy_from_slice(&c);
                }
            }
        }
    }
}