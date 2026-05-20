use crate::cells::{Material, Solid};
use rand::Rng;
use rayon::prelude::*; 

pub struct World {
    pub width: u32,
    pub height: u32,

    pub solid: Vec<Solid>,
    pub fuel: Vec<f32>,
    pub water: Vec<f32>,
    pub wave: Vec<f32>,
    pub fire: Vec<f32>,
    pub custom: Vec<u16>,

    // ★ 新增：风场与粒子系统
    pub wind_vx: Vec<f32>,
    pub wind_vy: Vec<f32>,
    pub wind_particles: Vec<(f32, f32, f32)>, // (x, y, life)

    water_delta: Vec<f32>,
    water_vx: Vec<f32>,
    water_vy: Vec<f32>,
    wave_v: Vec<f32>,

    pub chunk_w: u32,
    pub chunk_h: u32,
    pub active_chunks: Vec<bool>, 
    pub frame_count: u64, 
}

impl World {
    const MAX_MASS: f32 = 1.0;
    const MAX_OVER: f32 = 0.2; 
    const WATER_ADD: f32 = 0.45;
    const MIN_FLOW: f32 = 0.001;
    const MAX_FLOW: f32 = 4.0;
    const H_SPREAD: f32 = 0.45;
    const SOLVER_ITERS: usize = 3;

    const PRESS_K: f32 = 0.25;
    const DAMP: f32 = 0.98;
    const VX_BIAS: f32 = 0.15;
    const VY_BIAS: f32 = 0.20;

    const WAVE_C: f32 = 0.25;
    const WAVE_DAMP: f32 = 0.96;
    const WAVE_CLAMP: f32 = 1.5;
    const WAVE_TO_PRESS: f32 = 0.1;

    const FIRE_ADD: f32 = 2.5;       
    const FIRE_DISSIPATION: f32 = 0.94; 

    const CHUNK_SIZE: u32 = 32; 

    pub fn new(width: u32, height: u32) -> Self {
        let n = (width * height) as usize;
        let chunk_w = (width + Self::CHUNK_SIZE - 1) / Self::CHUNK_SIZE;
        let chunk_h = (height + Self::CHUNK_SIZE - 1) / Self::CHUNK_SIZE;

        Self {
            width, height,
            solid: vec![Solid::Empty; n],
            fuel: vec![0.0; n],
            water: vec![0.0; n],
            wave: vec![0.0; n],
            fire: vec![0.0; n],
            custom: vec![0; n],
            
            wind_vx: vec![0.0; n],
            wind_vy: vec![0.0; n],
            wind_particles: Vec::new(),

            water_delta: vec![0.0; n],
            water_vx: vec![0.0; n],
            water_vy: vec![0.0; n],
            wave_v: vec![0.0; n],

            chunk_w, chunk_h,
            active_chunks: vec![true; (chunk_w * chunk_h) as usize],
            frame_count: 0,
        }
    }

    pub fn resize(&mut self, new_w: u32, new_h: u32) {
        let n = (new_w * new_h) as usize;

        let mut new_solid = vec![Solid::Empty; n];
        let mut new_fuel = vec![0.0f32; n];
        let mut new_water = vec![0.0f32; n];
        let mut new_wave = vec![0.0f32; n];
        let mut new_fire = vec![0.0f32; n];
        let mut new_custom = vec![0u16; n];
        let mut new_wind_vx = vec![0.0f32; n];
        let mut new_wind_vy = vec![0.0f32; n];

        let copy_w = self.width.min(new_w);
        let copy_h = self.height.min(new_h);

        for y in 0..copy_h {
            for x in 0..copy_w {
                let old_i = (y * self.width + x) as usize;
                let new_i = (y * new_w + x) as usize;
                new_solid[new_i] = self.solid[old_i];
                new_fuel[new_i] = self.fuel[old_i];
                new_water[new_i] = self.water[old_i];
                new_wave[new_i] = self.wave[old_i];
                new_fire[new_i] = self.fire[old_i];
                new_custom[new_i] = self.custom[old_i];
                new_wind_vx[new_i] = self.wind_vx[old_i];
                new_wind_vy[new_i] = self.wind_vy[old_i];
            }
        }

        self.width = new_w;
        self.height = new_h;
        self.solid = new_solid;
        self.fuel = new_fuel;
        self.water = new_water;
        self.wave = new_wave;
        self.fire = new_fire;
        self.custom = new_custom;
        self.wind_vx = new_wind_vx;
        self.wind_vy = new_wind_vy;
        
        self.wind_particles.clear();

        self.water_delta = vec![0.0; n];
        self.water_vx = vec![0.0; n];
        self.water_vy = vec![0.0; n];
        self.wave_v = vec![0.0; n];

        self.chunk_w = (new_w + Self::CHUNK_SIZE - 1) / Self::CHUNK_SIZE;
        self.chunk_h = (new_h + Self::CHUNK_SIZE - 1) / Self::CHUNK_SIZE;
        self.active_chunks = vec![true; (self.chunk_w * self.chunk_h) as usize];
    }

    #[inline] fn idx(&self, x: u32, y: u32) -> usize { (y * self.width + x) as usize }
    #[inline] fn in_bounds(&self, x: i32, y: i32) -> bool { x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height }

    #[inline]
    fn get_optimal_bottom(sum: f32) -> f32 {
        if sum <= Self::MAX_MASS { sum } 
        else if sum < 2.0 * Self::MAX_MASS + Self::MAX_OVER {
            (Self::MAX_MASS * Self::MAX_MASS + sum * Self::MAX_OVER) / (Self::MAX_MASS + Self::MAX_OVER)
        } else { (sum + Self::MAX_OVER) / 2.0 }
    }

    // ★ 接收画笔向量
    pub fn paint_circle(&mut self, cx: i32, cy: i32, diameter: u32, mat: Material, brush_vx: f32, brush_vy: f32) {
        let r = (diameter as i32).max(1) / 2;
        let r2 = r * r;
        let mut rng = rand::thread_rng(); 

        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r2 { continue; }
                let x = cx + dx;
                let y = cy + dy;
                if !self.in_bounds(x, y) { continue; }
                let i = self.idx(x as u32, y as u32);

                match mat {
                    Material::Sand => { self.solid[i] = Solid::Sand; self.water[i] = 0.0; self.fire[i] = 0.0; self.fuel[i] = 0.0; }
                    Material::Wall => { self.solid[i] = Solid::Wall; self.water[i] = 0.0; self.fire[i] = 0.0; self.fuel[i] = 0.0; }
                    Material::Dirt => { self.solid[i] = Solid::Dirt; self.water[i] = 0.0; self.fire[i] = 0.0; self.fuel[i] = 0.0; }
                    Material::Wood => { self.solid[i] = Solid::Wood; self.fuel[i] = 100.0; self.water[i] = 0.0; self.fire[i] = 0.0; }
                    Material::Hellrock => { self.solid[i] = Solid::Hellrock; self.fuel[i] = 0.0; self.water[i] = 0.0; self.fire[i] = 0.0; }
                    Material::Water => {
                        if self.solid[i] == Solid::Empty {
                            self.water[i] = (self.water[i] + Self::WATER_ADD).min(5.0);
                            self.wave_v[i] += 0.35;
                            self.fire[i] = 0.0;
                        }
                    }
                    Material::Fire => {
                        if self.solid[i] == Solid::Empty && self.water[i] <= 0.01 {
                            self.fire[i] = (self.fire[i] + Self::FIRE_ADD).min(5.0);
                        }
                    }
                    Material::Seed => {
                        if rng.gen_bool(0.08) && self.solid[i] == Solid::Empty {
                            self.solid[i] = Solid::Seed;
                            self.fuel[i] = 100.0; 
                            self.water[i] = 0.0;
                            self.fire[i] = 0.0;
                            let seed_type = rng.gen_range(0..=2) as u16;
                            self.custom[i] = seed_type << 8; 
                        }
                    }
                    Material::Wind => {
                        // ★ 生成风场
                        let limit = 8.0; 
                        let mut vx = brush_vx;
                        let mut vy = brush_vy;
                        let speed = (vx * vx + vy * vy).sqrt();
                        
                        if speed > 0.01 {
                            if speed > limit {
                                vx = (vx / speed) * limit;
                                vy = (vy / speed) * limit;
                            }
                            self.wind_vx[i] = (self.wind_vx[i] + vx).clamp(-15.0, 15.0);
                            self.wind_vy[i] = (self.wind_vy[i] + vy).clamp(-15.0, 15.0);
                        }
                    }
                }
            }
        }
    }

    pub fn erase_circle(&mut self, cx: i32, cy: i32, diameter: u32) {
        let r = (diameter as i32).max(1) / 2;
        let r2 = r * r;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r2 { continue; }
                let x = cx + dx;
                let y = cy + dy;
                if !self.in_bounds(x, y) { continue; }
                let i = self.idx(x as u32, y as u32);
                self.solid[i] = Solid::Empty;
                self.fuel[i] = 0.0;
                self.water[i] = 0.0;
                self.fire[i] = 0.0;
                self.wave[i] = 0.0;
                self.wave_v[i] = 0.0;
                self.water_vx[i] = 0.0;
                self.water_vy[i] = 0.0;
                self.custom[i] = 0; 
                self.wind_vx[i] = 0.0; // ★ 清理风场
                self.wind_vy[i] = 0.0;
            }
        }
    }

    fn prepare_chunks(&mut self) {
        let cw = self.chunk_w as usize;
        let ch = self.chunk_h as usize;
        let w = self.width;
        let h = self.height;

        let solid = &self.solid;
        let water = &self.water;
        let fire = &self.fire;
        let fuel = &self.fuel;
        let wind_vx = &self.wind_vx;
        let wind_vy = &self.wind_vy;

        let mut temp_chunks = vec![false; cw * ch];

        temp_chunks.par_iter_mut().enumerate().for_each(|(c_idx, is_active)| {
            let cx = (c_idx % cw) as u32;
            let cy = (c_idx / cw) as u32;
            let x_start = cx * Self::CHUNK_SIZE;
            let x_end = (x_start + Self::CHUNK_SIZE).min(w);
            let y_start = cy * Self::CHUNK_SIZE;
            let y_end = (y_start + Self::CHUNK_SIZE).min(h);

            let mut active = false;
            'outer: for y in y_start..y_end {
                for x in x_start..x_end {
                    let i = (y * w + x) as usize;

                    // ★ 有水、有火、或有风，保持唤醒
                    if water[i] > 0.001 || fire[i] > 0.001 || wind_vx[i].abs() > 0.2 || wind_vy[i].abs() > 0.2 {
                        active = true; break 'outer;
                    }

                    let s = solid[i];
                    if s.category() == crate::cells::PhysicsCategory::Powder {
                        if s == Solid::Seed { active = true; break 'outer; }
                        if y + 1 < h {
                            let d = ((y + 1) * w + x) as usize;
                            if solid[d] == Solid::Empty || water[d] > 0.0 { active = true; break 'outer; }
                            if x > 0 {
                                let dl = ((y + 1) * w + x - 1) as usize;
                                if solid[dl] == Solid::Empty || water[dl] > 0.0 { active = true; break 'outer; }
                            }
                            if x + 1 < w {
                                let dr = ((y + 1) * w + x + 1) as usize;
                                if solid[dr] == Solid::Empty || water[dr] > 0.0 { active = true; break 'outer; }
                            }
                        }
                    } else if s == Solid::Wood && fuel[i] < 100.0 {
                        active = true; break 'outer;
                    } else if s == Solid::Hellrock && fuel[i] > 0.0 {
                        active = true; break 'outer;
                    } else if s == Solid::Plant {
                        if fuel[i] < 100.0 || (y > 0 && solid[i - w as usize] == Solid::Empty) {
                            active = true; break 'outer;
                        }
                    }
                }
            }
            *is_active = active;
        });

        self.active_chunks.fill(false);
        for cy in 0..ch as i32 {
            for cx in 0..cw as i32 {
                if temp_chunks[(cy as usize) * cw + (cx as usize)] {
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let nx = cx + dx;
                            let ny = cy + dy;
                            if nx >= 0 && ny >= 0 && nx < cw as i32 && ny < ch as i32 {
                                self.active_chunks[(ny as usize) * cw + (nx as usize)] = true;
                            }
                        }
                    }
                }
            }
        }
    }

    pub fn update(&mut self) {
        self.prepare_chunks(); 
        
        self.update_sand();
        self.update_water();
        self.update_wave();
        self.update_dirt();
        
        self.update_plants(); 
        self.update_fire();   
        self.update_wind();   // ★ 衰减风场与推进粒子

        self.frame_count += 1; 
    }


    // ========== ★ 风场与虚拟粒子系统 + 物理交互 ==========
        // ========== ★ 风场与虚拟粒子系统 + 物理交互 ==========
    fn update_wind(&mut self) {
        let mut rng = rand::thread_rng();
        let w = self.width;
        let h = self.height;

        // 收集火焰和水分的位移意图，统一结算，防止单帧内无限穿模计算
        let mut fire_moves = Vec::new();
        let mut water_moves = Vec::new();

        for cy in 0..self.chunk_h {
            for cx in 0..self.chunk_w {
                if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                let y_start = cy * Self::CHUNK_SIZE;
                let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                let x_start = cx * Self::CHUNK_SIZE;
                let x_end = (x_start + Self::CHUNK_SIZE).min(w);

                let mut chunk_has_wind = false;
                for y in y_start..y_end {
                    for x in x_start..x_end {
                        let i = self.idx(x, y);
                        
                        let vx = self.wind_vx[i];
                        let vy = self.wind_vy[i];
                        let speed = (vx * vx + vy * vy).sqrt();

                        if speed > 0.01 {
                            // 1. 风场自身物理衰减
                            self.wind_vx[i] *= 0.96; 
                            self.wind_vy[i] *= 0.96;
                            chunk_has_wind = true;

                            // 2. 吹动水（注入波浪动量 + 强风吹偏水柱）
                            if self.water[i] > 0.01 {
                                // 保留对水面的波浪影响
                                self.water_vx[i] = (self.water_vx[i] + vx * 0.1).clamp(-4.0, 4.0);
                                self.water_vy[i] = (self.water_vy[i] + vy * 0.1).clamp(-4.0, 4.0);
                                if y == 0 || self.water[self.idx(x, y - 1)] < 0.2 {
                                    self.wave_v[i] += vx * 0.05; 
                                }

                                // ★ 新增：平流吹飞水滴（水雾/水柱偏转）
                                // 只要风速大于 2.0，就能将部分水珠吹向空中
                                if speed > 2.0 {
                                    let tx = (x as f32 + vx * 0.25).round() as i32;
                                    let ty = (y as f32 + vy * 0.25).round() as i32;
                                    if (tx != x as i32 || ty != y as i32) && self.in_bounds(tx, ty) {
                                        let ti = self.idx(tx as u32, ty as u32);
                                        // 只能把水吹到空气中
                                        if self.solid[ti] == Solid::Empty {
                                            // 风越大，带走的水量越多
                                            let spray_factor = (speed / 15.0).clamp(0.0, 1.0);
                                            let amount = self.water[i] * 0.4 * spray_factor;
                                            if amount > 0.01 {
                                                water_moves.push((i, ti, amount));
                                            }
                                        }
                                    }
                                }
                            }

                            // 3. 吹偏火焰与风助火势
                            if self.fire[i] > 0.05 && speed > 1.0 { 
                                let tx = (x as f32 + vx * 0.4).round() as i32;
                                let ty = (y as f32 + vy * 0.4).round() as i32;
                                
                                if (tx != x as i32 || ty != y as i32) && self.in_bounds(tx, ty) {
                                    let amount = self.fire[i] * 0.4;
                                    fire_moves.push((i, self.idx(tx as u32, ty as u32), amount));
                                }
                            }

                            // 4. 吹飞粉末 (精细化阻尼、湿度关联与沙尘暴湍流)
                            let category = self.solid[i].category();
                            if category == crate::cells::PhysicsCategory::Powder {
                                // (起飞阈值, 吹飞概率, 飞行距离倍率)
                                let (threshold, prob, fly_mult) = match self.solid[i] {
                                    // ★ 大幅强化沙子：门槛极低，几乎100%起飞，单帧飞行距离翻倍
                                    Solid::Sand => (0.5, 0.95, 1.5), 
                                    Solid::Dirt => {
                                        // 泥土保持原样，越湿越重
                                        let wetness = (self.water[i] / 0.5).clamp(0.0, 1.0);
                                        let t = 2.0 + wetness * 7.0; 
                                        let p = 0.5 - wetness * 0.4; 
                                        let m = 0.4 - wetness * 0.2; 
                                        (t, p, m)
                                    },
                                    Solid::Seed => (0.8, 0.8, 1.2), // 种子也很轻
                                    _ => (1.5, 0.5, 0.4), 
                                };

                                if speed > threshold && rng.gen_bool(prob as f64) {
                                    // ★ 加入湍流扰动 (Turbulence)
                                    // 给沙子附加微小的随机散射，以及微弱的向上升力 (-0.8..0.2)，营造弥散的烟尘感
                                    let turb_x = rng.gen_range(-0.5..0.5);
                                    let turb_y = if self.solid[i] == Solid::Sand { rng.gen_range(-0.8..0.2) } else { 0.0 };
                                    
                                    let end_x = (x as f32 + (vx + turb_x) * fly_mult).round() as i32;
                                    let end_y = (y as f32 + (vy + turb_y) * fly_mult).round() as i32;
                                    
                                    let dx = end_x - x as i32;
                                    let dy = end_y - y as i32;
                                    let steps = dx.abs().max(dy.abs());
                                    
                                    if steps > 0 {
                                        let x_inc = dx as f32 / steps as f32;
                                        let y_inc = dy as f32 / steps as f32;
                                        let mut cx = x as f32;
                                        let mut cy = y as f32;
                                        
                                        let mut final_x = x as u32;
                                        let mut final_y = y as u32;
                                        
                                        // DDA 射线步进防穿模
                                        for _ in 1..=steps {
                                            cx += x_inc;
                                            cy += y_inc;
                                            let tx = cx.round() as i32;
                                            let ty = cy.round() as i32;
                                            
                                            if self.in_bounds(tx, ty) {
                                                let ti = self.idx(tx as u32, ty as u32);
                                                if self.solid[ti] == Solid::Empty && self.water[ti] < 0.1 {
                                                    final_x = tx as u32;
                                                    final_y = ty as u32;
                                                } else {
                                                    break; 
                                                }
                                            } else {
                                                break; 
                                            }
                                        }
                                        
                                        if final_x != x || final_y != y {
                                            let ti = self.idx(final_x, final_y);
                                            self.solid.swap(i, ti);
                                            self.water.swap(i, ti);
                                            self.wave.swap(i, ti);
                                            self.wave_v.swap(i, ti);
                                            self.water_vx.swap(i, ti);
                                            self.water_vy.swap(i, ti);
                                            self.fire.swap(i, ti);
                                            self.fuel.swap(i, ti);
                                            self.custom.swap(i, ti);
                                            
                                            // ★ 链式反应强化：沙子能携带 95% 的风场动能 (原本是80%)，让沙尘暴能卷出更远
                                            self.wind_vx[ti] = vx * 0.95;
                                            self.wind_vy[ti] = vy * 0.95;
                                        }
                                    }
                                }
                            }

                            // 5. 强风折断植物 (恢复了抗风强度)
                            if self.solid[i] == Solid::Plant {
                                if speed > 12.0 && rng.gen_bool(0.05) { 
                                    self.solid[i] = Solid::Empty;
                                    self.fuel[i] = 0.0;
                                    self.custom[i] = 0;
                                    
                                    if rng.gen_bool(0.4) {
                                        self.solid[i] = Solid::Seed;
                                        self.fuel[i] = 100.0;
                                    }
                                }
                            }
                        } else {
                            self.wind_vx[i] = 0.0;
                            self.wind_vy[i] = 0.0;
                        }
                    }
                }
                
                // 产生装饰性的风场粒子
                if chunk_has_wind {
                    for _ in 0..3 { 
                        let rx = x_start + rng.gen_range(0..(x_end - x_start).max(1));
                        let ry = y_start + rng.gen_range(0..(y_end - y_start).max(1));
                        let i = self.idx(rx, ry);
                        let speed = (self.wind_vx[i] * self.wind_vx[i] + self.wind_vy[i] * self.wind_vy[i]).sqrt();
                        if speed > 1.5 {
                            self.wind_particles.push((rx as f32, ry as f32, rng.gen_range(15.0..30.0)));
                        }
                    }
                }
            }
        }

        // 统一应用水的平流推移 (风吹水柱与水雾)
        for (src, dst, amount) in water_moves {
            if self.solid[dst] == Solid::Empty {
                // 将水转移，单格水满为 5.0
                self.water[dst] = (self.water[dst] + amount).min(5.0);
                self.water[src] = (self.water[src] - amount).max(0.0);
                
                // 继承水平动力
                self.water_vx[dst] = self.water_vx[src];
                self.water_vy[dst] = self.water_vy[src];
            }
        }

        // 统一应用火焰的平流推移 (风助火势)
        for (src, dst, amount) in fire_moves {
            if self.solid[dst] == Solid::Empty {
                self.fire[dst] = (self.fire[dst] + amount * 1.2).min(5.0);
                self.fire[src] = (self.fire[src] - amount).max(0.0);
            }
        }

        // 推进浮点粒子
        let mut i = 0;
        while i < self.wind_particles.len() {
            let (px, py, life) = self.wind_particles[i];
            let ix = px as u32;
            let iy = py as u32;

            if !self.in_bounds(ix as i32, iy as i32) || life <= 0.0 {
                self.wind_particles.swap_remove(i);
                continue;
            }

            let idx = self.idx(ix, iy);
            let wx = self.wind_vx[idx];
            let wy = self.wind_vy[idx];
            let speed = (wx * wx + wy * wy).sqrt();

            if speed < 0.5 { 
                self.wind_particles.swap_remove(i);
                continue;
            }

            self.wind_particles[i].0 += wx * 0.4;
            self.wind_particles[i].1 += wy * 0.4;
            self.wind_particles[i].2 = life - 1.0;
            i += 1;
        }
    }

    fn update_sand(&mut self) {
        let w = self.width;
        let h = self.height;
        let mut rng = rand::thread_rng();

        for cy in (0..self.chunk_h).rev() {
            for cx in 0..self.chunk_w {
                if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                
                let y_start = cy * Self::CHUNK_SIZE;
                let y_end = (y_start + Self::CHUNK_SIZE).min(h.saturating_sub(1));
                let x_start = cx * Self::CHUNK_SIZE;
                let x_end = (x_start + Self::CHUNK_SIZE).min(w);

                for y in (y_start..y_end).rev() {
                    for x in x_start..x_end {
                        let i = self.idx(x, y);
                        if self.solid[i].category() != crate::cells::PhysicsCategory::Powder { continue; }

                        let mut targets = [(x as i32, y as i32 + 1), (x as i32 - 1, y as i32 + 1), (x as i32 + 1, y as i32 + 1)];
                        if rng.gen_bool(0.5) { targets.swap(1, 2); }

                        for (tx, ty) in targets {
                            if !self.in_bounds(tx, ty) { continue; }
                            let ti = self.idx(tx as u32, ty as u32);
                            if self.solid[ti] != Solid::Empty { continue; }

                            let had_water = self.water[ti] > 0.05;
                            self.solid.swap(i, ti);
                            self.water.swap(i, ti);
                            self.wave.swap(i, ti);
                            self.wave_v.swap(i, ti);
                            self.water_vx.swap(i, ti);
                            self.water_vy.swap(i, ti);
                            self.fire.swap(i, ti);
                            self.fuel.swap(i, ti);   // 保持耐久度
                            self.custom.swap(i, ti); // 保持基因

                            if had_water {
                                self.wave_v[ti] += 2.5;
                                self.wave_v[i] -= 1.0;
                                self.water_vy[ti] += 0.5;
                            }
                            break;
                        }
                    }
                }
            }
        }

        // 清理被掩埋的水分
        for cy in 0..self.chunk_h {
            for cx in 0..self.chunk_w {
                if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                let y_start = cy * Self::CHUNK_SIZE;
                let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                let x_start = cx * Self::CHUNK_SIZE;
                let x_end = (x_start + Self::CHUNK_SIZE).min(w);
                for y in y_start..y_end {
                    for x in x_start..x_end {
                        let i = self.idx(x, y);
                        let s = self.solid[i];
                        if s != Solid::Empty && s.max_moisture() == 0.0 && s != Solid::Hellrock {
                            self.water[i] = 0.0;
                            self.fire[i] = 0.0;
                        }
                    }
                }
            }
        }
    }

    fn update_water(&mut self) {
        let w = self.width;
        let h = self.height;

        for _ in 0..Self::SOLVER_ITERS {
            for cy in 0..self.chunk_h {
                for cx in 0..self.chunk_w {
                    if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                    let y_start = cy * Self::CHUNK_SIZE;
                    let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                    let x_start = cx * Self::CHUNK_SIZE;
                    let x_end = (x_start + Self::CHUNK_SIZE).min(w);

                    for y in y_start..y_end {
                        for x in x_start..x_end {
                            let i = self.idx(x, y);
                            if self.solid[i] != Solid::Empty || self.water[i] <= 0.0 {
                                self.water_vx[i] *= 0.8;
                                self.water_vy[i] *= 0.8;
                                continue;
                            }

                            let p_c = self.water[i];
                            let left = if x > 0 && self.solid[self.idx(x - 1, y)] == Solid::Empty { self.water[self.idx(x - 1, y)] } else { p_c };
                            let right = if x + 1 < w && self.solid[self.idx(x + 1, y)] == Solid::Empty { self.water[self.idx(x + 1, y)] } else { p_c };
                            let up = if y > 0 && self.solid[self.idx(x, y - 1)] == Solid::Empty { self.water[self.idx(x, y - 1)] } else { p_c };
                            let down = if y + 1 < h && self.solid[self.idx(x, y + 1)] == Solid::Empty { self.water[self.idx(x, y + 1)] } else { p_c };

                            self.water_vx[i] = (self.water_vx[i] + (left - right) * Self::PRESS_K) * Self::DAMP;
                            self.water_vy[i] = (self.water_vy[i] + (up - down) * Self::PRESS_K) * Self::DAMP;
                        }
                    }
                }
            }

            self.water_delta.fill(0.0);

            for cy in 0..self.chunk_h {
                for cx in 0..self.chunk_w {
                    if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                    let y_start = cy * Self::CHUNK_SIZE;
                    let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                    let x_start = cx * Self::CHUNK_SIZE;
                    let x_end = (x_start + Self::CHUNK_SIZE).min(w);

                    for y in y_start..y_end {
                        for x in x_start..x_end {
                            let i = self.idx(x, y);
                            if self.solid[i] != Solid::Empty { continue; }
                            let m = self.water[i];
                            if m <= 0.0 { continue; }

                            let mut remaining = m;

                            if y + 1 < h && remaining > 0.0 {
                                let d = self.idx(x, y + 1);
                                if self.solid[d] == Solid::Empty {
                                    let wd_eff = self.water[d] + self.water_delta[d];
                                    let sum = remaining + wd_eff;
                                    let opt_down = Self::get_optimal_bottom(sum);
                                    let mut flow = opt_down - wd_eff;
                                    flow += (self.water_vy[i]).max(0.0) * Self::VY_BIAS;
                                    flow = flow.clamp(0.0, remaining.min(Self::MAX_FLOW));

                                    if flow > Self::MIN_FLOW {
                                        self.water_delta[i] -= flow;
                                        self.water_delta[d] += flow;
                                        remaining -= flow;
                                        if flow > 0.2 && wd_eff > 0.5 { self.wave_v[d] += flow * 0.15; }
                                    }
                                }
                            }

                            if remaining <= 0.0 { continue; }

                            let p_i = remaining + self.wave[i] * Self::WAVE_TO_PRESS;
                            let l = if x > 0 { self.idx(x - 1, y) } else { i };
                            let r = if x + 1 < w { self.idx(x + 1, y) } else { i };

                            let left_valid = x > 0 && self.solid[l] == Solid::Empty;
                            let right_valid = x + 1 < w && self.solid[r] == Solid::Empty;

                            let wl_eff = if left_valid { self.water[l] + self.water_delta[l] } else { 0.0 };
                            let wr_eff = if right_valid { self.water[r] + self.water_delta[r] } else { 0.0 };
                            let p_l = if left_valid { wl_eff + self.wave[l] * Self::WAVE_TO_PRESS } else { p_i };
                            let p_r = if right_valid { wr_eff + self.wave[r] * Self::WAVE_TO_PRESS } else { p_i };

                            let mut flow_l = if left_valid && p_i > p_l { (p_i - p_l) * Self::H_SPREAD } else { 0.0 };
                            let mut flow_r = if right_valid && p_i > p_r { (p_i - p_r) * Self::H_SPREAD } else { 0.0 };

                            if left_valid { flow_l += (-self.water_vx[i]).max(0.0) * Self::VX_BIAS; }
                            if right_valid { flow_r += (self.water_vx[i]).max(0.0) * Self::VX_BIAS; }

                            flow_l = flow_l.max(0.0);
                            flow_r = flow_r.max(0.0);

                            let total_h = flow_l + flow_r;
                            if total_h > remaining && total_h > 0.0 {
                                let k = remaining / total_h;
                                flow_l *= k;
                                flow_r *= k;
                            }

                            if left_valid && flow_l > Self::MIN_FLOW {
                                self.water_delta[i] -= flow_l;
                                self.water_delta[l] += flow_l;
                                remaining -= flow_l;
                                if wl_eff < 0.2 { self.wave_v[l] += flow_l * 0.3; }
                            }
                            if right_valid && flow_r > Self::MIN_FLOW {
                                self.water_delta[i] -= flow_r;
                                self.water_delta[r] += flow_r;
                                remaining -= flow_r;
                                if wr_eff < 0.2 { self.wave_v[r] += flow_r * 0.3; }
                            }

                            if remaining <= 0.0 { continue; }

                            if y > 0 && remaining > Self::MAX_MASS {
                                let u = self.idx(x, y - 1);
                                if self.solid[u] == Solid::Empty {
                                    let wu_eff = self.water[u] + self.water_delta[u];
                                    let sum = remaining + wu_eff;
                                    let opt_bottom = Self::get_optimal_bottom(sum);
                                    let mut flow = remaining - opt_bottom;
                                    flow += (-self.water_vy[i]).max(0.0) * Self::VY_BIAS;

                                    flow = flow.clamp(0.0, remaining.min(Self::MAX_FLOW));

                                    if flow > Self::MIN_FLOW {
                                        self.water_delta[i] -= flow;
                                        self.water_delta[u] += flow;
                                        remaining -= flow;
                                        self.wave_v[u] += flow * 1.5;
                                    }
                                }
                            }
                        }
                    }
                }
            }

            for cy in 0..self.chunk_h {
                for cx in 0..self.chunk_w {
                    if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                    let y_start = cy * Self::CHUNK_SIZE;
                    let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                    let x_start = cx * Self::CHUNK_SIZE;
                    let x_end = (x_start + Self::CHUNK_SIZE).min(w);

                    for y in y_start..y_end {
                        for x in x_start..x_end {
                            let i = self.idx(x, y);
                            if self.solid[i] != Solid::Empty { continue; }
                            self.water[i] = (self.water[i] + self.water_delta[i]).max(0.0);
                        }
                    }
                }
            }
        }
    }

    fn update_wave(&mut self) {
        let w = self.width;
        let h = self.height;

        for cy in 0..self.chunk_h {
            for cx in 0..self.chunk_w {
                if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                let y_start = cy * Self::CHUNK_SIZE;
                let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                let x_start = cx * Self::CHUNK_SIZE;
                let x_end = (x_start + Self::CHUNK_SIZE).min(w);

                for y in y_start..y_end {
                    for x in x_start..x_end {
                        let i = self.idx(x, y);
                        if self.solid[i] != Solid::Empty || self.water[i] <= 0.01 {
                            self.wave[i] *= 0.5;
                            self.wave_v[i] *= 0.5;
                            continue;
                        }

                        let up = if y > 0 { self.idx(x, y - 1) } else { i };
                        let is_surface = y == 0 || self.water[up] < 0.2 || self.water[i] < 0.9;

                        if !is_surface {
                            self.wave[i] *= 0.6;
                            self.wave_v[i] *= 0.6;
                            continue;
                        }

                        let c = self.wave[i];
                        let l = if x > 0 { self.wave[self.idx(x - 1, y)] } else { c };
                        let r = if x + 1 < w { self.wave[self.idx(x + 1, y)] } else { c };
                        let u = if y > 0 { self.wave[self.idx(x, y - 1)] } else { c };
                        let d = if y + 1 < h { self.wave[self.idx(x, y + 1)] } else { c };

                        let lap = (l + r + u + d) - 4.0 * c;
                        self.wave_v[i] = (self.wave_v[i] + lap * Self::WAVE_C) * Self::WAVE_DAMP;
                    }
                }
            }
        }

        for cy in 0..self.chunk_h {
            for cx in 0..self.chunk_w {
                if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                let y_start = cy * Self::CHUNK_SIZE;
                let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                let x_start = cx * Self::CHUNK_SIZE;
                let x_end = (x_start + Self::CHUNK_SIZE).min(w);
                
                for y in y_start..y_end {
                    for x in x_start..x_end {
                        let i = self.idx(x, y);
                        if self.solid[i] != Solid::Empty || self.water[i] <= 0.01 { continue; }
                        self.wave[i] = (self.wave[i] + self.wave_v[i]) * Self::WAVE_DAMP;
                        self.wave[i] = self.wave[i].clamp(-Self::WAVE_CLAMP, Self::WAVE_CLAMP);
                    }
                }
            }
        }
    }

    fn update_fire(&mut self) {
        let w = self.width;
        let h = self.height;
        let mut rng = rand::thread_rng();

        self.water_delta.fill(0.0);

        for cy in 0..self.chunk_h {
            for cx in 0..self.chunk_w {
                if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                let y_start = cy * Self::CHUNK_SIZE;
                let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                let x_start = cx * Self::CHUNK_SIZE;
                let x_end = (x_start + Self::CHUNK_SIZE).min(w);

                for y in y_start..y_end {
                    for x in x_start..x_end {
                        let i = self.idx(x, y);

                        if self.solid[i] == Solid::Wood || self.solid[i] == Solid::Hellrock {
                            let mut has_air = false;
                            let mut near_fire = false;
                            let mut fluid_water_neighbors = vec![];

                            for dy in -1..=1 {
                                for dx in -1..=1 {
                                    if dx == 0 && dy == 0 { continue; }
                                    let nx = x as i32 + dx;
                                    let ny = y as i32 + dy;
                                    
                                    if self.in_bounds(nx, ny) {
                                        let ni = self.idx(nx as u32, ny as u32);
                                        
                                        if self.solid[ni] == Solid::Empty { 
                                            has_air = true; 
                                            if self.water[ni] > 0.01 {
                                                fluid_water_neighbors.push(ni);
                                            }
                                        }
                                        if self.fire[ni] > 0.1 { near_fire = true; }
                                        if (self.solid[ni] == Solid::Wood && self.fuel[ni] < 100.0) ||
                                           (self.solid[ni] == Solid::Hellrock && self.fuel[ni] > 0.0) ||
                                           (self.solid[ni] == Solid::Plant && self.fuel[ni] < 100.0) ||
                                           (self.solid[ni] == Solid::Seed && self.fuel[ni] < 100.0) {
                                            near_fire = true;
                                        }
                                    }
                                }
                            }

                            if self.solid[i] == Solid::Wood {
                                let capacity = 0.25 - self.water[i];
                                if capacity > 0.0 && !fluid_water_neighbors.is_empty() {
                                    let mut to_absorb = capacity.min(0.015);
                                    for &wi in &fluid_water_neighbors {
                                        if to_absorb <= 0.0 { break; }
                                        if self.water[wi] > 0.001 {
                                            let take = self.water[wi].min(to_absorb);
                                            self.water[wi] -= take;
                                            self.water[i] += take;
                                            to_absorb -= take;
                                        }
                                    }
                                }
                                
                                if self.water[i] > 0.001 {
                                    let targets = [
                                        if y + 1 < h { self.idx(x, y + 1) } else { i }, 
                                        if x > 0 { self.idx(x - 1, y) } else { i },     
                                        if x + 1 < w { self.idx(x + 1, y) } else { i }, 
                                        if y > 0 { self.idx(x, y - 1) } else { i },     
                                    ];
                                    for &ti in &targets {
                                        if self.solid[ti] == Solid::Wood && self.water[ti] < self.water[i] {
                                            let ti_burning = self.fuel[ti] < 100.0;
                                            let rate: f32 = if ti_burning { 0.008 } else { 0.001 }; 
                                            
                                            let diff = self.water[i] - self.water[ti];
                                            let desired_amount = rate.min(diff * 0.5_f32); 
                                            
                                            let ti_capacity = 0.25 - self.water[ti];
                                            let actual_amount = desired_amount.min(ti_capacity);
                                            
                                            self.water[ti] += actual_amount;
                                            self.water[i] -= actual_amount; 
                                        }
                                    }
                                    self.water[i] = (self.water[i] - 0.00005).max(0.0);
                                }

                                if self.water[i] > 0.1 && self.fuel[i] < 100.0 {
                                    self.fuel[i] = 100.0;
                                }
                            }

                            let is_burning = if self.solid[i] == Solid::Wood { self.fuel[i] < 100.0 } 
                                             else { self.fuel[i] > 0.0 };

                            if (near_fire || is_burning) && self.solid[i] == Solid::Wood {
                                self.water[i] = (self.water[i] - 0.02).max(0.0);
                            }

                            if is_burning {
                                let mut extinguished = false;
                                
                                if !fluid_water_neighbors.is_empty() {
                                    for &wi in &fluid_water_neighbors {
                                        let w_amt = self.water[wi];
                                        if w_amt > 0.01 {
                                            self.water[wi] = (w_amt - 0.15).max(0.0);
                                            self.wave_v[wi] += 0.5; 
                                            if w_amt > 0.1 { extinguished = true; }
                                        }
                                    }
                                }

                                if !has_air { extinguished = true; } 

                                if extinguished {
                                    if self.solid[i] == Solid::Wood { self.fuel[i] = 100.0; }
                                    else if self.solid[i] == Solid::Hellrock { self.fuel[i] = 0.0; }
                                    continue; 
                                }

                                if self.solid[i] == Solid::Wood {
                                    if self.water[i] > 0.01 {
                                        if !near_fire || self.water[i] > 0.15 {
                                            self.fuel[i] = 100.0;
                                        }
                                    } else {
                                        self.fuel[i] -= rng.gen_range(0.2..1.5);
                                        if self.fuel[i] <= 0.0 {
                                            self.solid[i] = Solid::Empty;
                                            self.water[i] = 0.0; 
                                            self.water_delta[i] = self.water_delta[i].max(2.0); 
                                        }
                                        
                                        if y > 0 {
                                            let up_i = self.idx(x, y - 1);
                                            if self.solid[up_i] == Solid::Empty && self.water[up_i] < 0.05 {
                                                self.water_delta[up_i] = self.water_delta[up_i].max(2.5);
                                            }
                                        }
                                    }
                                } else if self.solid[i] == Solid::Hellrock {
                                    if y > 0 {
                                        let up_i = self.idx(x, y - 1);
                                        if self.solid[up_i] == Solid::Empty && self.water[up_i] < 0.05 {
                                            self.water_delta[up_i] = self.water_delta[up_i].max(2.5);
                                        }
                                    }
                                }
                            } else {
                                if has_air && near_fire {
                                    if self.solid[i] == Solid::Wood {
                                        if self.water[i] < 0.05 {
                                            if rng.gen_bool(0.15) { self.fuel[i] = 99.9; }
                                        }
                                    } else if self.solid[i] == Solid::Hellrock {
                                        self.fuel[i] = 1.0;
                                    }
                                }
                            }
                            continue; 
                        }

                        if self.solid[i] != Solid::Empty || self.water[i] > 0.01 { continue; }
                        let mut heat = 0.0;
                        if y + 1 < h {
                            heat += self.fire[self.idx(x, y + 1)] * 0.55;
                            if x > 0 { heat += self.fire[self.idx(x - 1, y + 1)] * 0.15; }
                            if x + 1 < w { heat += self.fire[self.idx(x + 1, y + 1)] * 0.15; }
                            let curl = rng.gen_range(-2..=2);
                            let sx = (x as i32 + curl).clamp(0, (w - 1) as i32) as u32;
                            heat += self.fire[self.idx(sx, y + 1)] * 0.15;
                        }
                        heat += self.fire[i] * 0.05;
                        heat *= Self::FIRE_DISSIPATION;
                        if heat < 0.01 { heat = 0.0; }
                        self.water_delta[i] = self.water_delta[i].max(heat).min(5.0); 
                    }
                }
            }
        }
        self.fire.copy_from_slice(&self.water_delta);
    }

    fn update_dirt(&mut self) {
        let w = self.width;
        let h = self.height;

        for cy in 0..self.chunk_h {
            for cx in 0..self.chunk_w {
                if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                let y_start = cy * Self::CHUNK_SIZE;
                let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                let x_start = cx * Self::CHUNK_SIZE;
                let x_end = (x_start + Self::CHUNK_SIZE).min(w);

                for y in y_start..y_end {
                    for x in x_start..x_end {
                        let i = self.idx(x, y);
                        if self.solid[i] != Solid::Dirt { continue; }

                        let mut near_fire = false;
                        let mut fluid_water_neighbors = vec![];

                        for dy in -2..=2i32 {
                            for dx in -2..=2i32 {
                                if dx == 0 && dy == 0 { continue; }
                                let nx = x as i32 + dx;
                                let ny = y as i32 + dy;
                                
                                if self.in_bounds(nx, ny) {
                                    let ni = self.idx(nx as u32, ny as u32);
                                    
                                    if dx >= -1 && dx <= 1 && dy >= -1 && dy <= 1 {
                                        if self.solid[ni] == Solid::Empty && self.water[ni] > 0.01 {
                                            fluid_water_neighbors.push(ni);
                                        }
                                        
                                        if self.solid[ni] == Solid::Dirt && self.water[ni] < self.water[i] {
                                            let diff = self.water[i] - self.water[ni];
                                            let amount = (diff * 0.1).min(0.05); 
                                            let ti_capacity = 0.5 - self.water[ni];
                                            let actual = amount.min(ti_capacity);
                                            
                                            self.water[ni] += actual;
                                            self.water[i] -= actual;
                                        }
                                    }
                                    
                                    if self.fire[ni] > 0.1 || 
                                       (self.solid[ni] == Solid::Wood && self.fuel[ni] < 100.0) || 
                                       (self.solid[ni] == Solid::Hellrock && self.fuel[ni] > 0.0) ||
                                       (self.solid[ni] == Solid::Plant && self.fuel[ni] < 100.0) ||
                                       (self.solid[ni] == Solid::Seed && self.fuel[ni] < 100.0) {
                                        near_fire = true;
                                    }
                                }
                            }
                        }

                        let capacity = 0.5 - self.water[i];
                        if capacity > 0.0 && !fluid_water_neighbors.is_empty() {
                            let mut to_absorb = capacity.min(0.02); 
                            for &wi in &fluid_water_neighbors {
                                if to_absorb <= 0.0 { break; }
                                if self.water[wi] > 0.001 {
                                    let take = self.water[wi].min(to_absorb);
                                    self.water[wi] -= take;
                                    self.water[i] += take;
                                    to_absorb -= take;
                                }
                            }
                        }

                        if near_fire {
                            self.water[i] = (self.water[i] - 0.02).max(0.0);
                        } else {
                            self.water[i] = (self.water[i] - 0.0001).max(0.0);
                        }
                    }
                }
            }
        }
    }

    fn update_plants(&mut self) {
        let w = self.width;
        let h = self.height;
        let mut rng = rand::thread_rng();

        for cy in 0..self.chunk_h {
            for cx in 0..self.chunk_w {
                if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                let y_start = cy * Self::CHUNK_SIZE;
                let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                let x_start = cx * Self::CHUNK_SIZE;
                let x_end = (x_start + Self::CHUNK_SIZE).min(w);

                for y in (y_start..y_end).rev() { 
                    for x in x_start..x_end {
                        let i = self.idx(x, y);
                        
                        if self.solid[i] == Solid::Seed || self.solid[i] == Solid::Plant {
                            let mut near_fire = false;
                            for dy in -1..=1i32 {
                                for dx in -1..=1i32 {
                                    if dx == 0 && dy == 0 { continue; }
                                    let nx = x as i32 + dx;
                                    let ny = y as i32 + dy;
                                    if self.in_bounds(nx, ny) {
                                        let ni = self.idx(nx as u32, ny as u32);
                                        if self.fire[ni] > 0.1 || 
                                           ((self.solid[ni] == Solid::Wood || self.solid[ni] == Solid::Plant || self.solid[ni] == Solid::Seed) && self.fuel[ni] < 100.0) {
                                            near_fire = true;
                                        }
                                    }
                                }
                            }
                            if self.fuel[i] == 100.0 && near_fire && rng.gen_bool(0.2) {
                                self.fuel[i] = 99.9; 
                            }
                            
                            if self.fuel[i] < 100.0 {
                                self.fuel[i] -= rng.gen_range(2.0..6.0); 
                                if y > 0 {
                                    let up_idx = self.idx(x, y - 1);
                                    if self.solid[up_idx] == Solid::Empty {
                                        self.fire[up_idx] = self.fire[up_idx].max(2.5); 
                                    }
                                }
                                if self.fuel[i] <= 0.0 { 
                                    self.solid[i] = Solid::Empty; 
                                    self.custom[i] = 0;
                                    self.fire[i] = self.fire[i].max(2.0); 
                                }
                                continue; 
                            }
                        }

                        if self.solid[i] == Solid::Seed {
                            if y + 1 < h {
                                let d_idx = self.idx(x, y + 1);
                                let d_solid = self.solid[d_idx];
                                let mut can_grow = false;
                                
                                if d_solid == Solid::Dirt && self.water[d_idx] > 0.05 {
                                    self.water[d_idx] -= 0.01; 
                                    can_grow = true;
                                } else if d_solid == Solid::Sand {
                                    for dx in -2..=2i32 {
                                        let nx = x as i32 + dx;
                                        if self.in_bounds(nx, (y + 1) as i32) {
                                            let n_idx = self.idx(nx as u32, y + 1);
                                            if self.solid[n_idx] == Solid::Empty && self.water[n_idx] > 0.1 {
                                                self.water[n_idx] -= 0.02; 
                                                can_grow = true;
                                                break;
                                            }
                                        }
                                    }
                                }

                                if can_grow {
                                    let mut progress = (self.custom[i] & 0xFF) + rng.gen_range(1..=5);
                                    if progress >= 100 { 
                                        self.solid[i] = Solid::Plant;
                                        self.fuel[i] = 100.0; 
                                        self.custom[i] = (self.custom[i] & 0xFF00) | 1; 
                                    } else {
                                        self.custom[i] = (self.custom[i] & 0xFF00) | progress;
                                    }
                                }
                            }
                        } 
                        else if self.solid[i] == Solid::Plant {
                            if y > 0 {
                                let u_idx = self.idx(x, y - 1);
                                if self.solid[u_idx] == Solid::Empty { 
                                    let p_type = self.custom[i] >> 8;
                                    let height = self.custom[i] & 0xFF;
                                    
                                    let max_height = match p_type {
                                        0 => 8,  
                                        1 => 25,  
                                        2 => 15,  
                                        _ => 0,
                                    };

                                    if height < max_height && rng.gen_bool(0.1) {
                                        self.solid[u_idx] = Solid::Plant;
                                        self.fuel[u_idx] = 100.0; 
                                        self.custom[u_idx] = (p_type << 8) | (height + 1);
                                    } 
                                    else if p_type == 2 && height == max_height && rng.gen_bool(0.2) {
                                        let petal_offsets = [(-1, 0), (1, 0), (0, -1)];
                                        for (dx, dy) in petal_offsets {
                                            let px = x as i32 + dx;
                                            let py = y as i32 + dy;
                                            if self.in_bounds(px, py) {
                                                let p_idx = self.idx(px as u32, py as u32);
                                                if self.solid[p_idx] == Solid::Empty {
                                                    self.solid[p_idx] = Solid::Plant;
                                                    self.fuel[p_idx] = 100.0; 
                                                    self.custom[p_idx] = (3 << 8) | height; 
                                                }
                                            }
                                        }
                                        self.custom[i] = (4 << 8) | height;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}