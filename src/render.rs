use crate::cells::Solid;
use crate::world::World;
use pixels::Pixels;
use std::path::Path;
use std::collections::HashMap;
use strum::IntoEnumIterator;

pub struct Texture {
    pub data: Vec<u8>,
    pub width: u32,
    pub height: u32,
}

impl Texture {
    pub fn load(path: &str, fallback_color: [u8; 4]) -> Self {
        if Path::new(path).exists() {
            if let Ok(img) = image::open(path) {
                let rgba = img.to_rgba8();
                return Texture {
                    data: rgba.into_raw(),
                    width: img.width(),
                    height: img.height(),
                };
            }
        }
        let mut data = Vec::with_capacity(16 * 16 * 4);
        for _ in 0..(16 * 16) { data.extend_from_slice(&fallback_color); }
        Texture { data, width: 16, height: 16 }
    }

    pub fn get_pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let px = x % self.width;
        let py = y % self.height;
        let i = ((py * self.width + px) as usize) * 4;
        [self.data[i], self.data[i+1], self.data[i+2], self.data[i+3]]
    }
}

pub struct TextureSystem {
    pub map: HashMap<Solid, Texture>,
}

impl TextureSystem {
    pub fn new() -> Self {
        let mut map = HashMap::new();
        for solid in Solid::iter() {
            if let Some(path) = solid.texture_path() {
                map.insert(solid, Texture::load(path, solid.color()));
            }
        }
        Self { map }
    }

    pub fn get_pixel_for(&self, solid: Solid, x: u32, y: u32) -> [u8; 4] {
        if let Some(tex) = self.map.get(&solid) {
            tex.get_pixel(x, y)
        } else {
            solid.color()
        }
    }
}

pub struct Renderer {
    pub pixels: Pixels,
    pub buffer_w: u32,
    pub buffer_h: u32,
    pub textures: TextureSystem,
}

impl Renderer {
    pub fn resize_surface(&mut self, w: u32, h: u32) { self.pixels.resize_surface(w, h); }
    pub fn resize_buffer(&mut self, w: u32, h: u32) { self.buffer_w = w; self.buffer_h = h; self.pixels.resize_buffer(w, h); }

    fn fire_palette(t: f32) -> [u8; 4] {
        let d = t * 2.0; 
        let c1 = [0.05, 0.0, 0.0];      
        let c2 = [0.6, 0.05, 0.0];      
        let c3 = [1.0, 0.4, 0.05];      
        let c4 = [1.0, 0.9, 0.3];       
        let c5 = [1.0, 1.0, 1.0];       

        let smoothstep = |edge0: f32, edge1: f32, x: f32| -> f32 {
            let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let mix = |a: [f32; 3], b: [f32; 3], factor: f32| -> [f32; 3] {
            [a[0] + (b[0] - a[0]) * factor, a[1] + (b[1] - a[1]) * factor, a[2] + (b[2] - a[2]) * factor]
        };

        let mut c = c1;
        if d <= 0.3 { c = mix(c1, c2, smoothstep(0.0, 0.3, d)); } 
        else if d <= 0.6 { c = mix(c2, c3, smoothstep(0.3, 0.6, d)); } 
        else if d <= 0.9 { c = mix(c3, c4, smoothstep(0.6, 0.9, d)); } 
        else { c = mix(c4, c5, smoothstep(0.9, 1.4, d)); }

        [(c[0] * 255.0).clamp(0.0, 255.0) as u8, (c[1] * 255.0).clamp(0.0, 255.0) as u8, (c[2] * 255.0).clamp(0.0, 255.0) as u8, 255]
    }

    pub fn draw_world_masked(&mut self, world: &World) {
        let frame = self.pixels.frame_mut();
        let bw = self.buffer_w;
        let bh = self.buffer_h;

        // ★ 背景清黑，支持位移绘制
        frame.chunks_exact_mut(4).for_each(|pixel| pixel.copy_from_slice(&[0, 0, 0, 255]));

        let time = world.frame_count as f32 * 0.05;
        
        for y in 0..bh {
            for x in 0..bw {
                if x >= world.width || y >= world.height { continue; }
                let i = (y * world.width + x) as usize;
                let s = world.solid[i];

                let mut draw_x = x as i32;
                let mut draw_y = y as i32;
                let mut base_color = [0, 0, 0, 0];
                let mut should_draw = false;

                if s != Solid::Empty {
                    if s == Solid::Plant {
                        let c_val = world.custom[i];
                        let p_type = c_val >> 8;
                        let height = (c_val & 0xFF) as f32;

                        // ★ 修改这里：结合自然时间摇摆 和 真实的物理风速
                        let local_wind = world.wind_vx[i]; 
                        // 风速越大，偏置幅度越剧烈。配合高度形成“倒伏”效果
                        let wind_sway = (time + x as f32 * 0.1).sin() * 1.5 + local_wind * 0.8; 
                        let offset = wind_sway * (height * 0.15); 
                        draw_x = (x as f32 + offset).round() as i32;

                        base_color = match p_type {
                            0 => [154, 205, 50, 255], 
                            1 => [34, 139, 34, 255],  
                            2 => [0, 100, 0, 255],    
                            3 => [255, 105, 180, 255],
                            4 => [255, 215, 0, 255],  
                            _ => [0, 255, 0, 255],
                        };
                        
                        if p_type < 3 {
                            let gradient = 1.0 - (height * 0.05).min(0.5);
                            base_color[0] = (base_color[0] as f32 * gradient) as u8;
                            base_color[1] = (base_color[1] as f32 * gradient) as u8;
                            base_color[2] = (base_color[2] as f32 * gradient) as u8;
                        }

                        if world.fuel[i] < 100.0 {
                            let burn = (world.fuel[i] / 100.0).clamp(0.0, 1.0); 
                            base_color[0] = (base_color[0] as f32 * burn) as u8;
                            base_color[1] = (base_color[1] as f32 * burn) as u8;
                            base_color[2] = (base_color[2] as f32 * burn) as u8;
                        }
                        should_draw = true;
                    } else if s == Solid::Seed {
                        let p_type = world.custom[i] >> 8;
                        base_color = match p_type {
                            0 => [154, 205, 50, 255],  
                            1 => [34, 139, 34, 255],   
                            2 => [0, 100, 0, 255],     
                            _ => s.color(),
                        };
                        
                        if world.fuel[i] < 100.0 {
                            let burn = (world.fuel[i] / 100.0).clamp(0.0, 1.0); 
                            base_color[0] = (base_color[0] as f32 * burn) as u8;
                            base_color[1] = (base_color[1] as f32 * burn) as u8;
                            base_color[2] = (base_color[2] as f32 * burn) as u8;
                        }
                        should_draw = true;
                    } else {
                        base_color = self.textures.get_pixel_for(s, x, y);

                        let max_m = s.max_moisture();
                        if max_m > 0.0 {
                            let wetness = (world.water[i] / max_m).clamp(0.0, 1.0);
                            if wetness > 0.0 {
                                let darken_limit = if max_m >= 0.5 { 0.7 } else { 0.4 };
                                let darken = 1.0 - (wetness.sqrt() * darken_limit); 
                                base_color[0] = (base_color[0] as f32 * darken).max(10.0) as u8;
                                base_color[1] = (base_color[1] as f32 * darken).max(10.0) as u8;
                                base_color[2] = (base_color[2] as f32 * darken).max(10.0) as u8;
                            }
                        }

                        if s.is_flammable() && world.fuel[i] < 100.0 {
                            let burn = (100.0 - world.fuel[i]) / 100.0;
                            base_color[0] = (base_color[0] as f32 * (1.0 - burn) + 210.0 * burn).min(255.0) as u8;
                            base_color[1] = (base_color[1] as f32 * (1.0 - burn) + 210.0 * burn).min(255.0) as u8;
                            base_color[2] = (base_color[2] as f32 * (1.0 - burn) + 210.0 * burn).min(255.0) as u8;
                        } else if s == Solid::Hellrock && world.fuel[i] > 0.0 {
                            base_color[0] = base_color[0].saturating_add(80);
                            base_color[1] = base_color[1].saturating_add(30);
                        }
                        should_draw = true;
                    }
                } else if world.water[i] > 0.001 {
                    let m = world.water[i];
                    let mut t = 1.0 - (-m * 0.35).exp();
                    t = (t + world.wave[i] * 0.10).clamp(0.0, 1.0);
                    base_color = [(20.0 + 20.0 * t) as u8, (60.0 + 120.0 * t) as u8, (160.0 + 95.0 * t) as u8, 255];
                    should_draw = true;
                } else if world.fire[i] > 0.01 {
                    base_color = Self::fire_palette(world.fire[i]);
                    should_draw = true;
                }

                if should_draw && draw_x >= 0 && draw_x < bw as i32 && draw_y >= 0 && draw_y < bh as i32 {
                    let pi = ((draw_y as u32 * bw + draw_x as u32) as usize) * 4;
                    if pi + 4 <= frame.len() {
                        frame[pi..pi + 4].copy_from_slice(&base_color);
                    }
                }
            }
        }

        // ==========================================
        // ★ 叠加渲染：真正的风场气流 (加法混合发光)
        // ==========================================
        for &(px, py, life) in &world.wind_particles {
            let ix = px as i32;
            let iy = py as i32;
            if ix >= 0 && iy >= 0 && ix < bw as i32 && iy < bh as i32 {
                let idx = (iy as u32 * bw + ix as u32) as usize;
                let wx = world.wind_vx[idx];
                let wy = world.wind_vy[idx];
                let speed = (wx * wx + wy * wy).sqrt();
                
                let tail_len = (speed * 1.5).clamp(1.0, 10.0) as i32;
                let alpha = (life * 8.0).clamp(0.0, 255.0) as u8;
                
                for t in 0..tail_len {
                    let tx = ix - (wx * t as f32 * 0.15) as i32;
                    let ty = iy - (wy * t as f32 * 0.15) as i32;
                    
                    if tx >= 0 && ty >= 0 && tx < bw as i32 && ty < bh as i32 {
                        let pi = ((ty as u32 * bw + tx as u32) as usize) * 4;
                        if pi + 4 <= frame.len() {
                            let r = frame[pi].saturating_add(alpha / 4);
                            let g = frame[pi + 1].saturating_add((alpha as f32 * 0.6) as u8);
                            let b = frame[pi + 2].saturating_add(alpha);
                            
                            frame[pi..pi + 4].copy_from_slice(&[r, g, b, 255]);
                        }
                    }
                }
            }
        }
    }
}