use crate::cells::Material;
use crate::render::TextureSystem;
use strum::IntoEnumIterator;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Brush,
    Eraser,
}

#[derive(Clone)]
pub struct UiState {
    pub show_settings: bool,
    pub show_palette: bool,
    pub tool: Tool,
    pub selected: Material,
    pub hovered: Option<Material>,
    pub brush_diameter: u32,
    pub palette_scroll: f32,

    pub fps: u32,             
    pub time_scale: f32,      
    pub target_fps: u32,      // ★ 新增：最高帧率目标 (0 代表无限)

    dragging_slider: bool,
    dragging_time_slider: bool, 
}

#[derive(Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}
impl Rect {
    fn contains(self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }
}

struct Layout {
    settings_btn: Rect,
    palette_btn: Rect,
    settings_panel: Rect,
    tool_brush: Rect,
    tool_eraser: Rect,
    slider: Rect,
    time_slider: Rect, 
    fps_btn: Rect,     // ★ 新增：FPS 设置按钮
    palette_panel: Rect,
}

const BRUSH_MIN: u32 = 1;
const BRUSH_MAX: u32 = 51;

const PAL_SW: i32 = 24;   
const PAL_GAP: i32 = 8;   
const PAL_COLS: i32 = 3; 

impl UiState {
    pub fn new() -> Self {
        Self {
            show_settings: false,
            show_palette: false,
            tool: Tool::Brush,
            selected: Material::Sand,
            hovered: None,
            brush_diameter: 9,
            palette_scroll: 0.0,
            fps: 0,
            time_scale: 1.0,
            target_fps: 60, // ★ 默认锁 60 帧，省电又稳定
            dragging_slider: false,
            dragging_time_slider: false,
        }
    }

    fn layout(&self, bw: u32) -> Layout {
        let bw_i = bw as i32;

        let settings_btn = Rect { x: 6, y: 6, w: 48, h: 16 };
        let palette_btn = Rect { x: bw_i - 6 - 48, y: 6, w: 48, h: 16 };

        // ★ 面板再次加高以容纳新按钮
        let settings_panel = Rect { x: 6, y: 28, w: 170, h: 146 };
        let tool_brush = Rect { x: 12, y: 44, w: 72, h: 18 };
        let tool_eraser = Rect { x: 90, y: 44, w: 72, h: 18 };
        let slider = Rect { x: 12, y: 76, w: 150, h: 12 };
        let time_slider = Rect { x: 12, y: 104, w: 150, h: 12 };
        let fps_btn = Rect { x: 12, y: 132, w: 100, h: 18 }; // ★ FPS 循环按钮

        let cols_used = PAL_COLS.max(1);
        let panel_w = PAL_GAP + cols_used * (PAL_SW + PAL_GAP);
        let panel_h = 120; 

        let palette_panel = Rect { x: bw_i - 6 - panel_w, y: 28, w: panel_w, h: panel_h };

        Layout {
            settings_btn, palette_btn, settings_panel,
            tool_brush, tool_eraser, slider, time_slider, fps_btn, palette_panel,
        }
    }

    fn max_scroll(&self) -> f32 {
        let mat_count = Material::iter().count() as i32;
        let rows = (mat_count + PAL_COLS - 1) / PAL_COLS;
        let content_h = PAL_GAP + rows * (PAL_SW + PAL_GAP);
        let visible_h = 120 - 16;
        (content_h - visible_h).max(0) as f32
    }

    pub fn on_scroll(&mut self, dy: f32) {
        if self.show_palette {
            self.palette_scroll = (self.palette_scroll - dy * 15.0).clamp(0.0, self.max_scroll());
        }
    }

    fn palette_swatch_rect(&self, panel: Rect, idx: i32) -> Rect {
        let col = idx % PAL_COLS;
        let row = idx / PAL_COLS;
        Rect {
            x: panel.x + PAL_GAP + col * (PAL_SW + PAL_GAP),
            y: panel.y + PAL_GAP + row * (PAL_SW + PAL_GAP) - self.palette_scroll as i32,
            w: PAL_SW,
            h: PAL_SW,
        }
    }

    fn update_slider(&mut self, px: i32, slider: Rect) {
        let t = ((px - slider.x) as f32 / (slider.w.max(1) as f32)).clamp(0.0, 1.0);
        let v = (BRUSH_MIN as f32 + t * (BRUSH_MAX - BRUSH_MIN) as f32).round() as u32;
        self.brush_diameter = v.max(BRUSH_MIN).min(BRUSH_MAX);
    }

    fn update_time_slider(&mut self, px: i32, slider: Rect) {
        let t = ((px - slider.x) as f32 / (slider.w.max(1) as f32)).clamp(0.0, 1.0);
        self.time_scale = (t * 10.0 * 10.0).round() / 10.0;
    }

    pub fn on_mouse_down(&mut self, px: i32, py: i32, bw: u32) -> bool {
        let l = self.layout(bw);

        if l.settings_btn.contains(px, py) {
            self.show_settings = !self.show_settings;
            if self.show_settings { self.show_palette = false; }
            return true;
        }
        if l.palette_btn.contains(px, py) {
            self.show_palette = !self.show_palette;
            if self.show_palette { self.show_settings = false; }
            return true;
        }

        if self.show_settings && l.settings_panel.contains(px, py) {
            if l.tool_brush.contains(px, py) { self.tool = Tool::Brush; return true; }
            if l.tool_eraser.contains(px, py) { self.tool = Tool::Eraser; return true; }
            
            // ★ 点击切换 FPS
            if l.fps_btn.contains(px, py) {
                self.target_fps = match self.target_fps {
                    30 => 60,
                    60 => 144,
                    144 => 0,
                    _ => 30,
                };
                return true;
            }

            if l.slider.contains(px, py) {
                self.dragging_slider = true;
                self.update_slider(px, l.slider);
                return true;
            }
            if l.time_slider.contains(px, py) {
                self.dragging_time_slider = true;
                self.update_time_slider(px, l.time_slider);
                return true;
            }
            return true;
        }

        if self.show_palette && l.palette_panel.contains(px, py) {
            let clip_y_min = l.palette_panel.y;
            let clip_y_max = l.palette_panel.y + l.palette_panel.h - 16;
            
            if py < clip_y_max {
                for (idx, mat) in Material::iter().enumerate() {
                    let r = self.palette_swatch_rect(l.palette_panel, idx as i32);
                    if r.contains(px, py) && py >= clip_y_min {
                        self.selected = mat;
                        return true;
                    }
                }
            }
            return true; 
        }

        false
    }

    pub fn on_mouse_move(&mut self, px: i32, py: i32, bw: u32) -> bool {
        let l = self.layout(bw);
        self.hovered = None;

        if self.show_palette && l.palette_panel.contains(px, py) {
            let clip_y_min = l.palette_panel.y;
            let clip_y_max = l.palette_panel.y + l.palette_panel.h - 16;
            if py < clip_y_max {
                for (idx, mat) in Material::iter().enumerate() {
                    let r = self.palette_swatch_rect(l.palette_panel, idx as i32);
                    if r.contains(px, py) && py >= clip_y_min {
                        self.hovered = Some(mat);
                    }
                }
            }
        }

        if self.dragging_slider {
            self.update_slider(px, l.slider);
            return true;
        }
        if self.dragging_time_slider {
            self.update_time_slider(px, l.time_slider);
            return true;
        }
        false
    }

    pub fn on_mouse_up(&mut self) {
        self.dragging_slider = false;
        self.dragging_time_slider = false;
    }

    pub fn hit_test(&self, px: i32, py: i32, bw: u32) -> bool {
        let l = self.layout(bw);
        if l.settings_btn.contains(px, py) || l.palette_btn.contains(px, py) { return true; }
        if self.show_settings && l.settings_panel.contains(px, py) { return true; }
        if self.show_palette && l.palette_panel.contains(px, py) { return true; }
        false
    }

    pub fn draw(&self, frame: &mut [u8], bw: u32, bh: u32, textures: &TextureSystem) {
        let l = self.layout(bw);

        fill_rect(frame, bw, bh, Rect { x: 0, y: 0, w: bw as i32, h: 28 }, [20, 20, 20, 255]);
        button(frame, bw, bh, l.settings_btn, "SET", self.show_settings);
        button(frame, bw, bh, l.palette_btn, "PAL", self.show_palette);

        if self.show_settings {
            fill_rect(frame, bw, bh, l.settings_panel, [32, 32, 32, 255]);
            stroke_rect(frame, bw, bh, l.settings_panel, [120, 120, 120, 255]);
            
            draw_text(frame, bw, bh, l.settings_panel.x + 8, l.settings_panel.y + 8, &format!("FPS {}", self.fps), [255, 255, 0, 255]);

            button(frame, bw, bh, l.tool_brush, "BR", self.tool == Tool::Brush);
            button(frame, bw, bh, l.tool_eraser, "ER", self.tool == Tool::Eraser);

            // 画笔大小
            fill_rect(frame, bw, bh, l.slider, [50, 50, 50, 255]);
            stroke_rect(frame, bw, bh, l.slider, [110, 110, 110, 255]);
            let t = (self.brush_diameter.saturating_sub(BRUSH_MIN)) as f32 / (BRUSH_MAX - BRUSH_MIN) as f32;
            let knob_x = l.slider.x + (t * (l.slider.w as f32)).round() as i32;
            fill_rect(frame, bw, bh, Rect { x: knob_x - 2, y: l.slider.y - 2, w: 5, h: l.slider.h + 4 }, [220, 220, 220, 255]);
            draw_text(frame, bw, bh, l.settings_panel.x + 12, l.slider.y - 9, &format!("SIZE {:02}", self.brush_diameter.min(99)), [230, 230, 230, 255]);

            // 时间流速
            fill_rect(frame, bw, bh, l.time_slider, [50, 50, 50, 255]);
            stroke_rect(frame, bw, bh, l.time_slider, [110, 110, 110, 255]);
            let tt = self.time_scale / 10.0;
            let time_knob_x = l.time_slider.x + (tt * (l.time_slider.w as f32)).round() as i32;
            fill_rect(frame, bw, bh, Rect { x: time_knob_x - 2, y: l.time_slider.y - 2, w: 5, h: l.time_slider.h + 4 }, [255, 100, 100, 255]);
            draw_text(frame, bw, bh, l.settings_panel.x + 12, l.time_slider.y - 9, &format!("SPD {:.1}", self.time_scale), [255, 150, 150, 255]);

            // ★ FPS 设置按钮
            let fps_text = if self.target_fps == 0 { "MAX UNL".to_string() } else { format!("MAX {}", self.target_fps) };
            button(frame, bw, bh, l.fps_btn, &fps_text, false);
        }

        if self.show_palette {
            fill_rect(frame, bw, bh, l.palette_panel, [32, 32, 32, 255]);
            stroke_rect(frame, bw, bh, l.palette_panel, [120, 120, 120, 255]);

            let clip_y_min = l.palette_panel.y;
            let clip_y_max = l.palette_panel.y + l.palette_panel.h - 16;

            for (idx, mat) in Material::iter().enumerate() {
                let r = self.palette_swatch_rect(l.palette_panel, idx as i32);
                if r.y + r.h > clip_y_min && r.y < clip_y_max {
                    let mut cr = r;
                    if cr.y < clip_y_min { cr.h -= clip_y_min - cr.y; cr.y = clip_y_min; }
                    if cr.y + cr.h > clip_y_max { cr.h = clip_y_max - cr.y; }
                    
                    if cr.h > 0 {
                        for py in cr.y..(cr.y + cr.h) {
                            for px in cr.x..(cr.x + cr.w) {
                                if px >= 0 && py >= 0 && (px as u32) < bw && (py as u32) < bh {
                                    let tex_px = (px - r.x) as u32; 
                                    let tex_py = (py - r.y) as u32;
                                    
                                    let c = if let Some(solid) = mat.to_solid() {
                                        textures.get_pixel_for(solid, tex_px, tex_py)
                                    } else {
                                        mat.preview_color()
                                    };
                                    
                                    let i = ((py as u32 * bw + px as u32) as usize) * 4;
                                    // ★ UI 调色盘 Alpha 过滤：只画不透明的部分
                                    if c[3] > 128 {
                                        frame[i..i+4].copy_from_slice(&c);
                                    }
                                }
                            }
                        }

                        if self.selected == mat {
                            stroke_rect(frame, bw, bh, cr, [255, 255, 255, 255]);
                        } else if self.hovered == Some(mat) {
                            stroke_rect(frame, bw, bh, cr, [180, 180, 180, 255]);
                        } else {
                            stroke_rect(frame, bw, bh, cr, [90, 90, 90, 255]);
                        }
                    }
                }
            }

            let label_bg = Rect { x: l.palette_panel.x, y: clip_y_max, w: l.palette_panel.w, h: 16 };
            fill_rect(frame, bw, bh, label_bg, [20, 20, 20, 255]);
            stroke_rect(frame, bw, bh, label_bg, [120, 120, 120, 255]);
            
            let display_mat = self.hovered.unwrap_or(self.selected);
            draw_text(frame, bw, bh, label_bg.x + 4, label_bg.y + 6, display_mat.name(), [255, 200, 0, 255]);
        }
    }
    // pub fn draw(&self) {
    //     // GPU 渲染重构中，旧版的 CPU 画面写入逻辑已废弃
    // }

    // ★ 新增：绘制跟随鼠标的画笔轮廓
    pub fn draw_brush_cursor(&self, frame: &mut [u8], bw: u32, bh: u32, cx: i32, cy: i32) {
        if self.hit_test(cx, cy, bw) { return; }

        let r = (self.brush_diameter as i32).max(1) / 2;
        let r2 = r * r;

        // ★ 黑洞专属光标：白圈在内(事件视界)，红圈在外(引力范围)
        if self.selected == Material::BlackHole {
            let eh_r = (self.brush_diameter as i32).max(1) / 2; // 事件视界就是笔刷大小
            let eh_r2 = eh_r * eh_r;
            
            let g_r = eh_r * 4; // 引力场是白圈的 4 倍
            let g_r2 = g_r * g_r;
            
            for dy in -g_r..=g_r {
                for dx in -g_r..=g_r {
                    let d2 = dx * dx + dy * dy;
                    
                    // 1. 画中心的事件视界白圈
                    if d2 <= eh_r2 {
                        let is_inner = (dx - 1) * (dx - 1) + dy * dy > eh_r2 || (dx + 1) * (dx + 1) + dy * dy > eh_r2 || dx * dx + (dy - 1) * (dy - 1) > eh_r2 || dx * dx + (dy + 1) * (dy + 1) > eh_r2;
                        if is_inner {
                            let px = cx + dx; let py = cy + dy;
                            if px >= 0 && py >= 0 && (px as u32) < bw && (py as u32) < bh {
                                let i = ((py as u32 * bw + px as u32) as usize) * 4;
                                frame[i..i+4].copy_from_slice(&[255, 255, 255, 255]); // 白圈
                            }
                        }
                    }
                    
                    // 2. 画外围的引力场红圈
                    if d2 <= g_r2 && d2 > eh_r2 {
                        let is_outer = (dx - 1) * (dx - 1) + dy * dy > g_r2 || (dx + 1) * (dx + 1) + dy * dy > g_r2 || dx * dx + (dy - 1) * (dy - 1) > g_r2 || dx * dx + (dy + 1) * (dy + 1) > g_r2;
                        if is_outer {
                            let px = cx + dx; let py = cy + dy;
                            if px >= 0 && py >= 0 && (px as u32) < bw && (py as u32) < bh {
                                let i = ((py as u32 * bw + px as u32) as usize) * 4;
                                frame[i..i+4].copy_from_slice(&[255, 50, 50, 255]); // 红圈
                            }
                        }
                    }
                }
            }
            return; 
        }

        // 普通白色圆圈
        for dy in -r..=r {
            for dx in -r..=r {
                let d2 = dx * dx + dy * dy;
                if d2 <= r2 {
                    let is_edge = (dx - 1) * (dx - 1) + dy * dy > r2 || (dx + 1) * (dx + 1) + dy * dy > r2 || dx * dx + (dy - 1) * (dy - 1) > r2 || dx * dx + (dy + 1) * (dy + 1) > r2;
                    if is_edge {
                        let px = cx + dx; let py = cy + dy;
                        if px >= 0 && py >= 0 && (px as u32) < bw && (py as u32) < bh {
                            let i = ((py as u32 * bw + px as u32) as usize) * 4;
                            frame[i..i+4].copy_from_slice(&[255, 255, 255, 255]);
                        }
                    }
                }
            }
        }
    }
}

// ---------------- UI绘制库 ----------------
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
    let py = if ch == '.' { y + 4 } else { y + 1 }; // 小数点靠下，冒号靠上
    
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