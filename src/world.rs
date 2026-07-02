use crate::cells::{Material, Solid};
use rand::Rng;
use half::f16;
use rayon::prelude::*; 

pub struct World {
    pub width: u32,
    pub height: u32,

    pub solid: Vec<Solid>,

    pub solid_vx: Vec<f32>,
    pub solid_vy: Vec<f32>,

    pub updated: Vec<bool>,

    pub fuel: Vec<f32>,
    pub water: Vec<f32>,
    pub wave: Vec<f32>,
    pub fire: Vec<f32>,
    pub custom: Vec<u16>,

    pub wind_vx: Vec<f32>,
    pub wind_vy: Vec<f32>,
    pub wind_particles: Vec<(f32, f32, f32, f32, f32)>, 
    pub wind_gen: Vec<u16>, 
    pub active_blackholes: Vec<(f32, f32, f32, f32)>, 

    // ★ 新增：热力学系统
    pub temp: Vec<f32>,              // 当前网格的真实温度
    pub is_thermal_source: Vec<bool>,// 这个网格是否被锁死了温度 (恒温源)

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

            solid_vx: vec![0.0; n], // ★ 新增
            solid_vy: vec![0.0; n], // ★ 新增

            updated: vec![false; n], // ★ 新增
            
            wind_vx: vec![0.0; n],
            wind_vy: vec![0.0; n],
            wind_particles: Vec::new(),
            wind_gen: vec![0; n], 
            active_blackholes: Vec::new(), 

            temp: vec![25.0; n],               // ★ 默认室温 25度
            is_thermal_source: vec![false; n], // ★ 默认没有恒温源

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
        let mut new_solid_vx = vec![0.0; n]; // ★ 新增
        let mut new_solid_vy = vec![0.0; n]; // ★ 新增
        let mut new_fuel = vec![0.0f32; n];
        let mut new_water = vec![0.0f32; n];
        let mut new_wave = vec![0.0f32; n];
        let mut new_fire = vec![0.0f32; n];
        let mut new_custom = vec![0u16; n];
        let mut new_wind_vx = vec![0.0f32; n];
        let mut new_wind_vy = vec![0.0f32; n];
        let mut new_wind_gen = vec![0u16; n]; 
        
        let mut new_temp = vec![25.0; n];               // ★
        let mut new_is_thermal_source = vec![false; n]; // ★

        let copy_w = self.width.min(new_w);
        let copy_h = self.height.min(new_h);

        for y in 0..copy_h {
            for x in 0..copy_w {
                let old_i = (y * self.width + x) as usize;
                let new_i = (y * new_w + x) as usize;
                new_solid[new_i] = self.solid[old_i];
                new_solid_vx[new_i] = self.solid_vx[old_i]; // ★ 新增
                new_solid_vy[new_i] = self.solid_vy[old_i]; // ★ 新增
                new_fuel[new_i] = self.fuel[old_i];
                new_water[new_i] = self.water[old_i];
                new_wave[new_i] = self.wave[old_i];
                new_fire[new_i] = self.fire[old_i];
                new_custom[new_i] = self.custom[old_i];
                new_wind_vx[new_i] = self.wind_vx[old_i];
                new_wind_vy[new_i] = self.wind_vy[old_i];
                new_wind_gen[new_i] = self.wind_gen[old_i]; // ★ 新增

                new_temp[new_i] = self.temp[old_i];                           // ★
                new_is_thermal_source[new_i] = self.is_thermal_source[old_i]; // ★
            }
        }

        self.width = new_w;
        self.height = new_h;
        self.solid = new_solid;
        self.solid_vx = new_solid_vx; // ★ 新增
        self.solid_vy = new_solid_vy; // ★ 新增
        self.updated = vec![false; n]; // ★ 新增：调整大小时重置
        self.fuel = new_fuel;
        self.water = new_water;
        self.wave = new_wave;
        self.fire = new_fire;
        self.custom = new_custom;
        self.wind_vx = new_wind_vx;
        self.wind_vy = new_wind_vy;
        self.wind_gen = new_wind_gen; // ★ 新增
        self.wind_particles.clear();

        self.temp = new_temp;                             // ★
        self.is_thermal_source = new_is_thermal_source;   // ★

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
                        let limit = 8.0; 
                        let mut vx = brush_vx;
                        let mut vy = brush_vy;
                        let speed = (vx * vx + vy * vy).sqrt();
                        if speed > 0.01 {
                            if speed > limit { vx = (vx / speed) * limit; vy = (vy / speed) * limit; }
                            self.wind_vx[i] = (self.wind_vx[i] + vx).clamp(-15.0, 15.0);
                            self.wind_vy[i] = (self.wind_vy[i] + vy).clamp(-15.0, 15.0);
                        }
                    }
                    Material::WindGen => {
                        let speed = (brush_vx * brush_vx + brush_vy * brush_vy).sqrt();
                        if speed > 0.01 {
                            let angle = brush_vy.atan2(brush_vx);
                            let angle_u8 = ((angle + std::f32::consts::PI) / (std::f32::consts::PI * 2.0) * 255.0).clamp(0.0, 255.0) as u16;
                            let speed_u8 = (speed * 8.0).clamp(1.0, 255.0) as u16;
                            self.wind_gen[i] = (angle_u8 << 8) | speed_u8;
                        }
                    }
                    Material::BlackHole => {} 
                    
                    // ★ 新增：画出冰与蒸汽
                    Material::Ice => {
                        self.solid[i] = Solid::Ice; 
                        self.temp[i] = -10.0; // 冰块自带低温
                        self.water[i] = 0.0; 
                        self.custom[i] = 2000; // ★ 修复：给画出来的冰赋予高坚固度，防止它被秒融化
                    }
                    Material::Steam => {
                        self.solid[i] = Solid::Steam; 
                        self.temp[i] = 120.0; // 蒸汽自带高温
                        self.water[i] = 0.0; 
                    }
                    // ★ 新增：画出恒温源
                    Material::HeatSource => {
                        self.is_thermal_source[i] = true;
                        self.temp[i] = 500.0; // 死锁在 500度
                    }
                    Material::ColdSource => {
                        self.is_thermal_source[i] = true;
                        self.temp[i] = -100.0; // 死锁在 -100度
                    }
                }
            }
        }
    }

    // ★ 1. 放置单核心黑洞
    pub fn place_blackhole(&mut self, cx: i32, cy: i32, diameter: u32) {
        if !self.in_bounds(cx, cy) { return; }
        let i = self.idx(cx as u32, cy as u32);
        self.solid[i] = Solid::BlackHole;
        self.water[i] = 0.0; self.fire[i] = 0.0; self.fuel[i] = 0.0;
        let radius = (diameter / 2).max(1).min(255) as u16; 
        self.custom[i] = radius; 
    }

    pub fn erase_circle(&mut self, cx: i32, cy: i32, diameter: u32) {
        let r = (diameter as i32).max(1) / 2;
        let r2 = r * r;
        for dy in -r..=r {
            for dx in -r..=r {
                if dx * dx + dy * dy > r2 { continue; }
                let x = cx + dx; let y = cy + dy;
                if !self.in_bounds(x, y) { continue; }
                let i = self.idx(x as u32, y as u32);
                self.solid[i] = Solid::Empty;
                self.fuel[i] = 0.0;
                self.solid_vx[i] = 0.0; self.solid_vy[i] = 0.0;
                self.water[i] = 0.0; self.fire[i] = 0.0;
                self.wave[i] = 0.0; self.wave_v[i] = 0.0;
                self.water_vx[i] = 0.0; self.water_vy[i] = 0.0;
                self.custom[i] = 0; 
                self.wind_vx[i] = 0.0; self.wind_vy[i] = 0.0;
                self.wind_gen[i] = 0; 
                self.is_thermal_source[i] = false; // ★ 橡皮擦掉恒温源
            }
        }
    }

    // ==========================================
    // ★ 新增工具 1：一键清空世界 (给垃圾桶用)
    // ==========================================
    pub fn clear(&mut self) {
        self.solid.fill(Solid::Empty);
        self.water.fill(0.0);
        self.fire.fill(0.0);
        self.fuel.fill(0.0);
        self.custom.fill(0);
        self.wind_vx.fill(0.0);
        self.wind_vy.fill(0.0);
        self.wind_gen.fill(0);
        self.wave.fill(0.0);
        self.wave_v.fill(0.0);
        self.water_vx.fill(0.0);
        self.water_vy.fill(0.0);
        self.solid_vx.fill(0.0);
        self.solid_vy.fill(0.0);
        self.active_blackholes.clear();
        self.wind_particles.clear();
        
        self.temp.fill(25.0); // ★ 恢复室温
        self.is_thermal_source.fill(false); // ★ 清除恒温源
    }

    // ==========================================
    // ★ 新增工具 2：获取指定坐标的材质 (给拾色器用)
    // ==========================================
    pub fn get_material_at(&self, px: i32, py: i32) -> Option<Material> {
        if !self.in_bounds(px, py) { return None; }
        let i = self.idx(px as u32, py as u32);
        
        if self.fire[i] > 0.5 { return Some(Material::Fire); }
        if self.water[i] > 0.1 { return Some(Material::Water); }
        if self.wind_gen[i] != 0 { return Some(Material::WindGen); }
        
        match self.solid[i] {
            Solid::Sand => Some(Material::Sand),
            Solid::Wall => Some(Material::Wall),
            Solid::Dirt => Some(Material::Dirt),
            Solid::Wood => Some(Material::Wood),
            Solid::Hellrock => Some(Material::Hellrock),
            Solid::Seed | Solid::Plant => Some(Material::Seed),
            Solid::BlackHole => Some(Material::BlackHole),
            _ => None, // 空气或其他
        }
    }

    // ==========================================
    // ★ 新增工具 3：智能油漆桶 (只替换相连的同种物质)
    // ==========================================
    pub fn flood_fill(&mut self, start_x: i32, start_y: i32, fill_mat: Material) {
        if !self.in_bounds(start_x, start_y) { return; }
        
        // ★ 核心防御：危险的力场和标记绝对不允许被大面积填充！
        match fill_mat {
            Material::Wind | Material::WindGen | Material::BlackHole | 
            Material::HeatSource | Material::ColdSource => return,
            _ => {}
        }
        
        // 1. 获取点击位置的初始材质
        let target_mat_opt = self.get_material_at(start_x, start_y);
        
        // 2. 如果点击的地方已经是我们要填充的材质，直接取消，防止死循环
        if target_mat_opt == Some(fill_mat) { return; } 

        let mut stack = Vec::with_capacity(2048);
        stack.push((start_x, start_y));
        let mut rng = rand::thread_rng();
        
        // 3. 记录已经访问过的像素，防止在液体或复杂形状中绕圈死循环
        let mut visited = vec![false; (self.width * self.height) as usize];

        while let Some((x, y)) = stack.pop() {
            let i = self.idx(x as u32, y as u32);
            if visited[i] { continue; }
            
            // 4. 只填充和【初始点击位置】一模一样的物质
            if self.get_material_at(x, y) == target_mat_opt {
                visited[i] = true;
                
                // 清理旧属性
                self.solid[i] = Solid::Empty;
                self.water[i] = 0.0;
                self.fire[i] = 0.0;
                self.wind_gen[i] = 0;
                self.custom[i] = 0;
                self.fuel[i] = 0.0;

                // 写入新属性
                match fill_mat {
                    Material::Sand => self.solid[i] = Solid::Sand,
                    Material::Wall => self.solid[i] = Solid::Wall,
                    Material::Dirt => self.solid[i] = Solid::Dirt,
                    Material::Wood => { self.solid[i] = Solid::Wood; self.fuel[i] = 100.0; },
                    Material::Hellrock => self.solid[i] = Solid::Hellrock,
                    Material::Water => { self.water[i] = 4.0; },
                    Material::Fire => { self.fire[i] = 4.0; },
                    Material::Seed => { 
                        self.solid[i] = Solid::Seed; self.fuel[i] = 100.0; 
                        self.custom[i] = (rng.gen_range(0..=2) as u16) << 8; 
                    },
                    // ★ 补齐新增的三态实体
                    Material::Ice => { self.solid[i] = Solid::Ice; self.temp[i] = -10.0; self.custom[i] = 3000; }, // ★ 修复：同步赋予耐久
                    Material::Steam => { self.solid[i] = Solid::Steam; self.temp[i] = 120.0; },
                    
                    // 被防御机制拦截的，此处补空分支消除编译报错
                    Material::Wind | Material::WindGen | Material::BlackHole | 
                    Material::HeatSource | Material::ColdSource => {}
                }

                // 将上下左右四个邻居推入栈中
                if x > 0 { stack.push((x - 1, y)); }
                if x + 1 < self.width as i32 { stack.push((x + 1, y)); }
                if y > 0 { stack.push((x, y - 1)); }
                if y + 1 < self.height as i32 { stack.push((x, y + 1)); }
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

                    // ★ 有水、有火、有风、有异常温差或恒温源，保持唤醒 (防止热传导由于区块休眠而中断)
                    if water[i] > 0.001 || fire[i] > 0.001 || wind_vx[i].abs() > 0.2 || wind_vy[i].abs() > 0.2 
                        || solid[i] == Solid::BlackHole || self.wind_gen[i] != 0 
                        || self.is_thermal_source[i] || self.temp[i] < 23.0 || self.temp[i] > 27.0 
                    {
                        active = true; break 'outer;
                    }

                    let s = solid[i];
                    if s.category() == crate::cells::PhysicsCategory::Gas {
                        active = true; break 'outer; // ★ 修复：气体一直在做布朗运动，强制保持唤醒
                    }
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
        
        // ★ 0. 热力学计算与三态相变先行！
        self.update_thermodynamics();

        self.update_wind();   
        self.update_kinematics();
        self.update_water();
        self.update_wave();
        self.update_dirt();
        self.update_plants(); 
        self.update_fire();   

        self.frame_count += 1; 
    }

    // ========== ★ 核心：热力学传导与三态变化 ==========
    fn update_thermodynamics(&mut self) {
        let w = self.width;
        let h = self.height;
        let mut next_temp = self.temp.clone(); // 双缓冲避免方向性偏差
        let mut rng = rand::thread_rng();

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
                        let mut t = self.temp[i];

                        // 1. 恒温源死锁
                        if self.is_thermal_source[i] {
                            next_temp[i] = t;
                            continue;
                        }

                        // 2. 火焰暴力加热
                        if self.fire[i] > 0.1 {
                            t = (t + self.fire[i] * 20.0).min(800.0);
                        }

                                                // 3. 拉普拉斯热传导 (加法吸热模型 + 绝对稳定系数)
                        let mut laplacian = 0.0;
                        
                        let get_cond = |s: Solid, w: f32| -> f32 {
                            if w > 0.01 { 0.3 } 
                            else if s == Solid::Empty { 0.05 } // 空气保有基础传热率，配合锅的吸热
                            else { s.conductivity() }
                        };
                        
                        let my_cond = get_cond(self.solid[i], self.water[i]);
                        
                        let calc_transfer = |neighbor_i: usize| -> f32 {
                            let n_cond = get_cond(self.solid[neighbor_i], self.water[neighbor_i]);
                            // ★ 恢复加法模型：高导热物质(锅)可以主动去“吸”周围带火空气的热量！
                            let k_eff = my_cond + n_cond; 
                            return (self.temp[neighbor_i] - t) * k_eff;
                        };

                        if y > 0 { laplacian += calc_transfer(self.idx(x, y-1)); }
                        if y + 1 < h { laplacian += calc_transfer(self.idx(x, y+1)); }
                        if x > 0 { laplacian += calc_transfer(self.idx(x-1, y)); }
                        if x + 1 < w { laplacian += calc_transfer(self.idx(x+1, y)); }

                        // ★ 乘数 0.12 是魔法数字！它让最高导热的地狱岩极限传热总和被限制在 0.57 倍，数学上绝对不会触发 NaN 爆炸！
                        t += laplacian * 0.12; 

                        // 4. 自然冷却趋近室温 (25度)
                        if self.solid[i] == Solid::Empty && self.water[i] < 0.01 {
                            // ★ 空气快速散热恢复：火焰熄灭后，残留红外印记 1~2 秒内就会消散干净
                            t += (25.0 - t) * 0.05;  
                        } else {
                            // 固体/水极度保温，被烧热了就不会轻易凉下来
                            t += (25.0 - t) * 0.0005; 
                        }
                        
                        // ★ 终极保险：强行剔除 NaN 并锁死极限温度范围
                        if t.is_nan() { t = 25.0; }
                        next_temp[i] = t.clamp(-250.0, 1500.0);

                        // ==========================================
                        // 5. 三态变化 (完全基于绝对温度场)
                        // ==========================================
                        
                        // A. 水 -> 冰 (含网格水与飞舞水滴)
                        if t < -2.0 {
                            if self.water[i] > 0.05 && self.solid[i] == Solid::Empty {
                                self.solid[i] = Solid::Ice;
                                self.water[i] = 0.0;
                                self.custom[i] = 3000; 
                                next_temp[i] += 15.0;  
                            } else if self.solid[i] == Solid::WaterDrop { 
                                self.solid[i] = Solid::Ice;
                                self.custom[i] = 3000; 
                                next_temp[i] += 15.0;  
                            }
                        }
                        
                        // B. 冰 -> 水 
                        if self.solid[i] == Solid::Ice {
                            if t > 0.0 {
                                next_temp[i] = -2.0; 
                                // ★ 修复 1：绝对温度压制。如果撞进极度高温区(>100度)，无视耐久直接秒融化！否则缓慢融化。
                                let melt_dmg = if t > 100.0 { 3000 } else { (t * 0.02).max(1.0) as u16 }; 
                                if self.custom[i] > melt_dmg {
                                    self.custom[i] -= melt_dmg;
                                } else {
                                    self.solid[i] = Solid::Empty;
                                    self.water[i] = 1.0; 
                                    self.custom[i] = 0;
                                }
                            }
                        }
                        
                        // C. 水 -> 蒸汽 (含网格水与飞舞水滴)
                        if t > 100.0 {
                            if self.water[i] > 0.05 && self.solid[i] == Solid::Empty {
                                self.solid[i] = Solid::Steam;
                                self.water[i] = 0.0;
                                next_temp[i] -= 50.0; 
                            } else if self.solid[i] == Solid::WaterDrop { 
                                self.solid[i] = Solid::Steam;
                                self.custom[i] = 0;
                                next_temp[i] -= 50.0; 
                            }
                        }
                        
                        // D. 蒸汽 -> 水 
                        if self.solid[i] == Solid::Steam {
                            let mut touch_ceiling = false;
                            
                            if y == 0 {
                                touch_ceiling = true;
                            } else {
                                let u_idx = self.idx(x, y - 1);
                                let u_solid = self.solid[u_idx];
                                if u_solid != Solid::Empty && u_solid != Solid::Steam {
                                    touch_ceiling = true;
                                }
                            }
                            
                            // ★ 修复 2：温度绝对判定法则
                            // 蒸汽在室温下必须碰到天花板才凝结，但如果撞进半空中的极端冷区(<15度)，直接强制触发冷凝！
                            if touch_ceiling || t < 15.0 {
                                let condense_chance = if t < 0.0 { 
                                    1.0 // 遇到 0度 以下的极寒领域，100% 瞬间全部凝结成水
                                } else { 
                                    ((100.0 - t) * 0.005).clamp(0.01, 0.3) // 普通碰壁冷凝
                                }; 
                                
                                if rng.gen_bool(condense_chance as f64) {
                                    self.solid[i] = Solid::WaterDrop; 
                                    self.custom[i] = 15; 
                                }
                            }
                        }
                    }
                }
            }
        }
        self.temp = next_temp;
    }

        // ★ 悬空即解体：从下往上遍历，一帧内引爆悬空水
    fn convert_falling_water(&mut self) {
        let w = self.width;
        let h = self.height;
        for cy in (0..self.chunk_h).rev() {
            for cx in 0..self.chunk_w {
                if !self.active_chunks[(cy * self.chunk_w + cx) as usize] { continue; }
                let y_start = cy * Self::CHUNK_SIZE;
                let y_end = (y_start + Self::CHUNK_SIZE).min(h);
                let x_start = cx * Self::CHUNK_SIZE;
                let x_end = (x_start + Self::CHUNK_SIZE).min(w);
                
                for y in (y_start..y_end).rev() {
                    for x in x_start..x_end {
                        let i = self.idx(x, y);
                        // 只处理有网格水的地方
                        if self.solid[i] != Solid::Empty || self.water[i] <= 0.05 { continue; }
                        
                        if y + 1 < h {
                            let down_i = self.idx(x, y + 1);
                            let down_solid = self.solid[down_i];
                            
                            // ★ 表面张力崩溃铁律：正下方是空气，或者是正在飞舞的水珠
                            if (down_solid == Solid::Empty && self.water[down_i] < 0.1) || down_solid == Solid::WaterDrop {
                                let amt = self.water[i];
                                self.solid[i] = Solid::WaterDrop;
                                self.custom[i] = (amt * 100.0).clamp(0.0, 500.0) as u16; // 绝对质量守恒
                                self.solid_vx[i] = self.water_vx[i]; // 继承波浪动量
                                self.solid_vy[i] = self.water_vy[i] + 0.5; // 给一点重力初速度
                                
                                // 从网格死水中抹除
                                self.water[i] = 0.0; 
                                self.water_vx[i] = 0.0;
                                self.water_vy[i] = 0.0;
                                self.wave[i] = 0.0;
                            }
                        }
                    }
                }
            }
        }
    }



    // ========== ★ 全局矢量力场维护 (风力、引力、事件视界) ==========
    fn update_wind(&mut self) {
        let mut rng = rand::thread_rng();
        let w = self.width;
        let h = self.height;
        self.active_blackholes.clear(); // 每帧开始清空

        let mut fire_moves = Vec::new();
        // let mut water_moves = Vec::new();

        // =======================================================
        // 第一阶段：力场源头注入 (黑洞引力、风机吹风与事件视界消除)
        // =======================================================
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
                        
                        // 1. 刚体黑洞 (处理引力与事件视界)
                        if self.solid[i] == Solid::BlackHole {
                            let eh_radius = (self.custom[i] & 0xFF) as i32;
                            if eh_radius == 0 { continue; }
                            
                            let g_radius = eh_radius * 4; 
                            let eh_r2 = eh_radius * eh_radius;
                            let g_r2 = g_radius * g_radius;

                            // ★ 将黑洞记录下来，传给粒子系统和 Shader！
                            self.active_blackholes.push((x as f32, y as f32, eh_radius as f32, g_radius as f32));

                            for dy in -g_radius..=g_radius {
                                for dx in -g_radius..=g_radius {
                                    let d2 = dx * dx + dy * dy;
                                    if d2 > g_r2 { continue; }

                                    let tx = x as i32 + dx;
                                    let ty = y as i32 + dy;
                                    if !self.in_bounds(tx, ty) { continue; }
                                    let ti = self.idx(tx as u32, ty as u32);
                                    
                                    // A. 核心层：事件视界，吞噬一切 (哪怕是风机也能吞掉)
                                    if d2 <= eh_r2 {
                                        if self.solid[ti] != Solid::BlackHole {
                                            self.solid[ti] = Solid::Empty;
                                        }
                                        self.water[ti] = 0.0;
                                        self.fire[ti] = 0.0;
                                        self.fuel[ti] = 0.0;
                                        self.wind_vx[ti] = 0.0;
                                        self.wind_vy[ti] = 0.0;
                                        self.wind_gen[ti] = 0; // 连风场发生器一起撕碎
                                        continue;
                                    }

                                    // B. 外围层：引力场
                                    // 改用 1/r 而不是 1/r^2，在 2D 游戏里吸入感更平滑强烈
                                    let dist = (d2 as f32).sqrt().max(0.1);
                                    let force = (eh_radius as f32 * 3.0) / dist; 
                                    
                                    let dir_x = -dx as f32 / dist;
                                    let dir_y = -dy as f32 / dist;
                                    
                                    self.wind_vx[ti] = (self.wind_vx[ti] + dir_x * force).clamp(-15.0, 15.0);
                                    self.wind_vy[ti] = (self.wind_vy[ti] + dir_y * force).clamp(-15.0, 15.0);
                                }
                            }
                        }

                        // 2. 隐形风场发生器 (作为独立的网格层，不阻挡固体实体)
                        let wg = self.wind_gen[i];
                        if wg != 0 {
                            // ★ 极坐标逆向解码：完美还原你鼠标划过时的角度和绝对速度！
                            let angle_u8 = (wg >> 8) as f32;
                            let speed_u8 = (wg & 0xFF) as f32;
                            
                            let angle = angle_u8 / 255.0 * (std::f32::consts::PI * 2.0) - std::f32::consts::PI;
                            let speed = speed_u8 / 8.0;
                            
                            // 恢复出原始速度向量，并稍微放大以抵消物理引擎的阻力
                            let gen_vx = angle.cos() * speed * 2.0;
                            let gen_vy = angle.sin() * speed * 2.0;
                            
                            let curl = (y as f32 * 0.2 + self.frame_count as f32 * 0.1).sin() * 0.5;
                            let turb_vx = gen_vx + curl * gen_vy.signum(); 
                            let turb_vy = gen_vy - curl * gen_vx.signum();
                            
                            for dy in -1..=1 {
                                for dx in -1..=1 {
                                    let tx = x as i32 + dx; let ty = y as i32 + dy;
                                    if self.in_bounds(tx, ty) {
                                        let ti = self.idx(tx as u32, ty as u32);
                                        // ★ 关键修改：改为 Lerp，让当前网格风速向我们手画的发生器风速平滑靠近
                                        self.wind_vx[ti] += (turb_vx - self.wind_vx[ti]) * 0.15;
                                        self.wind_vy[ti] += (turb_vy - self.wind_vy[ti]) * 0.15;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // =======================================================
        // 第二阶段：矢量场结算 (作用于物质，并自我衰减)
        // =======================================================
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
                        let sq_speed = vx * vx + vy * vy;

                        if sq_speed > 0.0001 {
                            let speed = sq_speed.sqrt();
                            
                            // 1. 矢量场自身物理衰减 (空气阻尼)
                            self.wind_vx[i] *= 0.96; 
                            self.wind_vy[i] *= 0.96;
                            chunk_has_wind = true;

                            // 2. 吹动水（注入波浪与水雾抽离）
                            if self.water[i] > 0.01 {
                                self.water_vx[i] = (self.water_vx[i] + vx * 0.1).clamp(-4.0, 4.0);
                                self.water_vy[i] = (self.water_vy[i] + vy * 0.1).clamp(-4.0, 4.0);
                                if y == 0 || self.water[self.idx(x, y - 1)] < 0.2 {
                                    self.wave_v[i] += vx * 0.05; 
                                }

                                // ★ 狂风撕裂：更狂暴的粒子抽取，形成漫天水雾！
                                if speed > 2.0 && self.solid[i] == Solid::Empty {
                                    let spray_factor = (speed / 10.0).clamp(0.2, 1.0);
                                    // ★ 核心修复：限制单颗粒子能带走的水量，逼迫系统生成更多的散碎粒子！
                                    let amount = (self.water[i] * spray_factor).min(0.25); 
                                    
                                    if amount > 0.01 { // 降低抽离门槛
                                        // 往风的下游错开2格生成，防止粒子堆叠在原地
                                        let tx = (x as i32 + vx.signum() as i32 * 2).clamp(0, w as i32 - 1);
                                        let ty = (y as i32 + vy.signum() as i32 * 2).clamp(0, h as i32 - 1);
                                        let ti = self.idx(tx as u32, ty as u32);
                                        
                                        if self.solid[ti] == Solid::Empty {
                                            self.solid[ti] = Solid::WaterDrop;
                                            self.custom[ti] = (amount * 100.0).clamp(0.0, 500.0) as u16;
                                            
                                            // ★ 加入随机抖动，让水流被撕碎后呈扇形水雾散开！
                                            self.solid_vx[ti] = vx * 0.8 + rng.gen_range(-1.0..1.0); 
                                            self.solid_vy[ti] = vy * 0.8 + rng.gen_range(-1.5..0.0); // 被狂风掀起
                                            
                                            self.water[i] -= amount; 
                                            self.updated[ti] = true;
                                        }
                                    }
                                }
                            }

                            // 3. 吹偏火焰与风助火势
                            if self.fire[i] > 0.05 && speed > 1.0 { 
                                // 同样运用概率抖动取整
                                let abs_vx = (vx * 0.4).abs();
                                let move_x = (abs_vx.floor() as i32 + if rng.gen_range(0.0..1.0) < abs_vx.fract() { 1 } else { 0 }) * vx.signum() as i32;
                                let abs_vy = (vy * 0.4).abs();
                                let move_y = (abs_vy.floor() as i32 + if rng.gen_range(0.0..1.0) < abs_vy.fract() { 1 } else { 0 }) * vy.signum() as i32;

                                let tx = x as i32 + move_x;
                                let ty = y as i32 + move_y;
                                
                                if (tx != x as i32 || ty != y as i32) && self.in_bounds(tx, ty) {
                                    let amount = self.fire[i] * 0.4;
                                    fire_moves.push((i, self.idx(tx as u32, ty as u32), amount));
                                }
                            }

                            // 4. 力场注入粒子系统！(粉末与气体受向心力和风机推流)
                            let category = self.solid[i].category();
                            // ★ 修复：把气体(Gas)也加入受风列表！
                            if category == crate::cells::PhysicsCategory::Powder || category == crate::cells::PhysicsCategory::Gas {
                                let accel_factor = match self.solid[i] {
                                    Solid::Sand => 0.25, 
                                    Solid::WaterDrop => 0.35, 
                                    Solid::Steam => 0.60,     // ★ 蒸汽是气体，受风系数极高，会被风机狂暴吹飞！
                                    Solid::Dirt => {
                                        let wetness = (self.water[i] / 0.5).clamp(0.0, 1.0);
                                        0.15 - wetness * 0.13 
                                    },
                                    Solid::Seed => 0.35, 
                                    _ => 0.1,
                                };

                                if speed > 1.0 {
                                    self.solid_vx[i] += (vx + rng.gen_range(-0.5..0.5)) * accel_factor;
                                    self.solid_vy[i] += (vy + rng.gen_range(-0.5..0.5)) * accel_factor;
                                }
                            }

                            // 5. 强风摧毁植物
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
                            // 为了避免非常小的浮点数残留，低于阈值直接归零
                            self.wind_vx[i] = 0.0;
                            self.wind_vy[i] = 0.0;
                        }
                    }
                }
                
                // 产生装饰性的风场拖尾粒子
                if chunk_has_wind {
                    for _ in 0..3 { 
                        let rx = x_start + rng.gen_range(0..(x_end - x_start).max(1));
                        let ry = y_start + rng.gen_range(0..(y_end - y_start).max(1));
                        let i = self.idx(rx, ry);
                        let sq_speed = self.wind_vx[i] * self.wind_vx[i] + self.wind_vy[i] * self.wind_vy[i];
                        
                        // ★ 检查粒子是否在黑洞红圈内，如果是，拒绝生成！
                        let mut in_bh = false;
                        for bh in &self.active_blackholes {
                            let dx = rx as f32 - bh.0;
                            let dy = ry as f32 - bh.1;
                            if dx * dx + dy * dy <= bh.3 * bh.3 { in_bh = true; break; }
                        }

                        if !in_bh && sq_speed > 2.25 { 
                            // ★ 产生时，把当前网格的速度(vx, vy)赋予给粒子作为初始速度
                            self.wind_particles.push((rx as f32, ry as f32, self.wind_vx[i], self.wind_vy[i], rng.gen_range(15.0..30.0)));
                        }
                    }
                }
            }
        }

        // =======================================================
        // 第三阶段：实施流体与火焰的热平流移动
        // =======================================================
        
        // 统一应用水的平流推移
        // for (src, dst, amount) in water_moves {
        //     if self.solid[dst] == Solid::Empty {
        //         self.water[dst] = (self.water[dst] + amount).min(5.0);
        //         self.water[src] = (self.water[src] - amount).max(0.0);
        //         self.water_vx[dst] = self.water_vx[src];
        //         self.water_vy[dst] = self.water_vy[src];
        //     }
        // }

        // 统一应用火焰的平流推移 (风助火势，膨胀热量)
        for (src, dst, amount) in fire_moves {
            if self.solid[dst] == Solid::Empty {
                self.fire[dst] = (self.fire[dst] + amount * 0.9).min(5.0); // ★ 改成 0.9 衰减
                self.fire[src] = (self.fire[src] - amount).max(0.0);
            }
        }

        // 推进浮点装饰粒子
        let mut i = 0;
        while i < self.wind_particles.len() {
            // ★ 解构出 5 个参数：坐标、自身速度、生命值
            let (px, py, p_vx, p_vy, life) = self.wind_particles[i];
            
            let mut in_bh = false;
            for bh in &self.active_blackholes {
                let dx = px - bh.0; let dy = py - bh.1;
                if dx * dx + dy * dy <= bh.3 * bh.3 { in_bh = true; break; }
            }

            let ix = px as u32; let iy = py as u32;
            if in_bh || !self.in_bounds(ix as i32, iy as i32) || life <= 0.0 { 
                self.wind_particles.swap_remove(i); 
                continue; 
            }
            
            let idx = self.idx(ix, iy);
            let wx = self.wind_vx[idx]; 
            let wy = self.wind_vy[idx];
            
            // ★ 核心：粒子的速度受网格风力影响，缓慢改变方向（拥有了惯性，彻底消除抽风闪烁）
            let new_vx = p_vx + (wx - p_vx) * 0.15;
            let new_vy = p_vy + (wy - p_vy) * 0.15;
            
            let sq_speed = new_vx * new_vx + new_vy * new_vy;
            if sq_speed < 0.25 { 
                self.wind_particles.swap_remove(i); 
                continue; 
            }
            
            self.wind_particles[i].0 += new_vx * 0.4;
            self.wind_particles[i].1 += new_vy * 0.4;
            self.wind_particles[i].2 = new_vx; // ★ 存回新速度
            self.wind_particles[i].3 = new_vy;
            self.wind_particles[i].4 = life - 1.0;
            i += 1;
        }
    
    }

        // ========== ★ 现代化的独立动量与连续碰撞引擎 ==========
    fn update_kinematics(&mut self) {
        let w = self.width;
        let h = self.height;
        let mut rng = rand::thread_rng();

        // ★ 每帧开始时，把所有的锁清空（内存块操作，耗时极短，约0.01毫秒）
        self.updated.fill(false);

        // 物理常量
        let gravity = 0.35;        
        let max_vx = 3.5;          // ★ 横向最高速度限制 (原来是 8.0，现在最高只能一秒飞两百像素)
        let max_vy = 6.0;          // 纵向最高下落速度
        // let air_friction_x = 0.92; // ★ 横向空气阻力大 (0.92 会让沙子很快慢下来)
        let air_friction_y = 0.98; // 纵向空气阻力小 (自由落体)
        let ground_friction = 0.5; 

        // 为了防止下落时产生空隙，保持从下往上遍历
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

                        // ★ 如果这个格子在这一帧已经被别的地方移过来了，绝对不能再碰它！
                        if self.updated[i] { continue; }
                        
                        let category = self.solid[i].category();
                        // ★ 粉末和气体同时参与运动学计算
                        if category != crate::cells::PhysicsCategory::Powder && category != crate::cells::PhysicsCategory::Gas { continue; }

                        // 1. 物理受力计算 (v = v0 + at)
                        let my_density = self.solid[i].density(); 
                        
                        if category == crate::cells::PhysicsCategory::Gas {
                            // ★ 气体：反重力向上，附带强烈布朗运动扰动 (弥散效应)
                            self.solid_vy[i] += gravity * self.solid[i].gravity_mod();
                            self.solid_vx[i] += rng.gen_range(-0.8..0.8); 
                            self.solid_vx[i] *= self.solid[i].air_friction();
                            self.solid_vy[i] *= 0.9;
                        } else {
                            // 粉末：正常受重力下落
                            self.solid_vy[i] += gravity * self.solid[i].gravity_mod();
                            self.solid_vx[i] *= self.solid[i].air_friction(); 
                            self.solid_vy[i] *= air_friction_y;
                        }

                        // ★ 新增：水滴内聚力（防散沙 Boids 算法）
                        if self.solid[i] == Solid::WaterDrop {
                            let mut left_water = 0;
                            let mut right_water = 0;
                            if x > 0 && self.solid[self.idx(x - 1, y)] == Solid::WaterDrop { left_water += 1; }
                            if x + 1 < w && self.solid[self.idx(x + 1, y)] == Solid::WaterDrop { right_water += 1; }
                            // 往同类多的地方挤
                            if left_water > right_water { self.solid_vx[i] -= 0.15; }
                            else if right_water > left_water { self.solid_vx[i] += 0.15; }
                        }

                        // 限制最高速度
                        self.solid_vx[i] = self.solid_vx[i].clamp(-max_vx, max_vx);
                        // ★ 把向上的极限速度放宽，让蒸汽能乱窜
                        self.solid_vy[i] = self.solid_vy[i].clamp(-15.0, max_vy);

                        let vx = self.solid_vx[i];
                        let vy = self.solid_vy[i];

                        // ★ 修复：水滴的完美融合判定（自身 + 8邻域死水张力吸收，以及正下方实地撞击）
                        if self.solid[i] == Solid::WaterDrop {
                            let mut should_melt = false;
                            
                            // 1. 如果自身就在死水里，或者正下方是实地
                            if self.water[i] >= 0.1 { 
                                should_melt = true; 
                            } else if y + 1 < h {
                                let down_i = self.idx(x, y + 1);
                                let down_solid = self.solid[down_i];
                                if down_solid != Solid::Empty && down_solid != Solid::WaterDrop {
                                    should_melt = true;
                                }
                            }
                            
                            // 2. 如果八邻域有死水，利用表面张力强行吸收
                            if !should_melt {
                                for dy in -1..=1i32 {
                                    for dx in -1..=1i32 {
                                        if dx == 0 && dy == 0 { continue; }
                                        let nx = x as i32 + dx;
                                        let ny = y as i32 + dy;
                                        if self.in_bounds(nx, ny) {
                                            if self.water[self.idx(nx as u32, ny as u32)] >= 0.1 {
                                                should_melt = true; break;
                                            }
                                        }
                                    }
                                    if should_melt { break; }
                                }
                            }

                            if should_melt {
                                let amt = self.custom[i] as f32 / 100.0;
                                self.solid[i] = Solid::Empty;
                                self.custom[i] = 0;
                                self.water[i] += amt;
                                self.water_vx[i] = vx * 0.5; // 动能传递
                                self.water_vy[i] = vy * 0.5;
                                self.wave_v[i] += amt * 0.5 + vy * 0.2; // 激起浪花
                                self.solid_vx[i] = 0.0;
                                self.solid_vy[i] = 0.0;
                                self.updated[i] = true;
                                continue; // 结束运算，不再执行 DDA 碰撞
                            }
                        }

                        // 如果几乎静止，并且正下方有支撑，就不做昂贵的射线步进，给 CPU 省算力
                        if category == crate::cells::PhysicsCategory::Powder && vy.abs() < 0.5 && y + 1 < h {
                            let down_i = self.idx(x, y + 1);
                            let down_solid = self.solid[down_i];
                            let down_water = self.water[down_i];
                            
                            // ★ 注入密度判定：如果下方是空气，或者下方是水但“我比水重”，我就必须往下掉！不能静止！
                            let can_fall = down_solid == Solid::Empty && (down_water < 0.1 || my_density > 1.0);

                            if !can_fall {
                                // 尝试经典的左右滑落 (安息角计算)
                                let mut targets = [
                                    (x as i32 - 1, y as i32 + 1), 
                                    (x as i32 + 1, y as i32 + 1)
                                ];
                                if rng.gen_bool(0.5) { targets.swap(0, 1); }
                                
                                let mut slid = false;
                                for (tx, ty) in targets {
                                    if self.in_bounds(tx, ty) {
                                        let ti = self.idx(tx as u32, ty as u32);
                                        if self.solid[ti] == Solid::Empty && self.water[ti] < 0.1 {
                                            self.swap_cells(i, ti);
                                            self.updated[ti] = true; // ★ 锁住目标位置
                                            slid = true;
                                            break;
                                        }
                                    }
                                }
                                if !slid {
                                    self.solid_vx[i] = 0.0;
                                    self.solid_vy[i] = 0.0;
                                }
                                continue;
                            }
                        }

                        // 2. DDA 连续碰撞检测 (Raycast)
                        let abs_vx = vx.abs();
                        // ★ 使用 gen_range(0.0..1.0) 完美避开 Rust 2024 的 gen 关键字冲突！
                        let move_x = (abs_vx.floor() as i32 + if rng.gen_range(0.0..1.0) < abs_vx.fract() { 1 } else { 0 }) * vx.signum() as i32;
                        
                        let abs_vy = vy.abs();
                        let move_y = (abs_vy.floor() as i32 + if rng.gen_range(0.0..1.0) < abs_vy.fract() { 1 } else { 0 }) * vy.signum() as i32;

                        let end_x = x as i32 + move_x;
                        let end_y = y as i32 + move_y;
                        
                        let dx = end_x - x as i32;
                        let dy = end_y - y as i32;
                        let steps = dx.abs().max(dy.abs());
                        
                        if steps > 0 {
                            let x_inc = dx as f32 / steps as f32;
                            let y_inc = dy as f32 / steps as f32;
                            let mut cx = x as f32;
                            let mut cy = y as f32;
                            
                            let mut final_x = x;
                            let mut final_y = y;
                            let mut hit_wall = false;
                            
                            for _ in 1..=steps {
                                cx += x_inc;
                                cy += y_inc;
                                let tx = cx.round() as i32;
                                let ty = cy.round() as i32;
                                
                                if self.in_bounds(tx, ty) {
                                    let ti = self.idx(tx as u32, ty as u32);
                                    let target_solid = self.solid[ti];
                                    let target_water = self.water[ti];

                                    // ★ 注入密度判定：看目标格子是否允许我进入
                                    let mut can_enter = false;
                                    if target_solid == Solid::Empty {
                                        if target_water < 0.1 {
                                            can_enter = true; 
                                        // ★ 核心修复：如果是气体，允许无视水压进入水体，它会和水互换位置，形成“冒泡”！
                                        } else if category == crate::cells::PhysicsCategory::Gas {
                                            can_enter = true;
                                        } else if self.solid[i] == Solid::WaterDrop {
                                            hit_wall = true; 
                                            break;
                                        } else if my_density > 1.0 {
                                            can_enter = true; 
                                        }
                                    }

                                    if can_enter {
                                        final_x = tx as u32;
                                        final_y = ty as u32;
                                    } else {
                                        hit_wall = true;
                                        break;
                                    }
                                } else {
                                    hit_wall = true;
                                    break;
                                }
                            }
                            
                            // 撞击反馈 (摩擦力与动能损失)
                            if hit_wall {
                                let i_curr = self.idx(final_x, final_y);
                                self.solid_vx[i_curr] *= ground_friction; 
                                // ★ 绝不能清零 vy！保留 80% 的垂直动能，让沙子能顺着风贴着墙壁滑下去！
                                self.solid_vy[i_curr] *= 0.8; 
                            }

                            // 实施移动
                            if final_x != x || final_y != y {
                                let ti = self.idx(final_x, final_y);
                                let hit_water = self.water[ti] > 0.1;
                                
                                self.swap_cells(i, ti);
                                self.updated[ti] = true; 
                                
                                if hit_water {
                                    self.wave_v[i] -= 0.6; 
                                    self.solid_vy[ti] *= 0.6; 
                                }
                                
                                // ★ 新增：撞到侧面墙壁，水珠融化顺流而下
                                if hit_wall && self.solid[ti] == Solid::WaterDrop {
                                    let amt = self.custom[ti] as f32 / 100.0;
                                    self.solid[ti] = Solid::Empty;
                                    self.custom[ti] = 0;
                                    self.water[ti] += amt;
                                    self.wave_v[ti] += amt * 0.2;
                                }
                            } else {
                                self.updated[i] = true;
                                // ★ 新增：卡死在原地的水珠，强制融化防止堆积
                                if hit_wall && self.solid[i] == Solid::WaterDrop {
                                    let amt = self.custom[i] as f32 / 100.0;
                                    self.solid[i] = Solid::Empty;
                                    self.custom[i] = 0;
                                    self.water[i] += amt;
                                }
                            }
                        }
                    }
                }
            }
        }
        
        // 保持原有的：清理被掩埋的水分逻辑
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

    // ★ 辅助方法：打包繁琐的交换逻辑，防止代码臃肿
    #[inline(always)]
    fn swap_cells(&mut self, i: usize, ti: usize) {
        self.solid.swap(i, ti);
        self.solid_vx.swap(i, ti); // ★ 动量跟随物质移动！
        self.solid_vy.swap(i, ti);
        self.water.swap(i, ti);
        self.wave.swap(i, ti);
        self.wave_v.swap(i, ti);
        self.water_vx.swap(i, ti);
        self.water_vy.swap(i, ti);
        self.fire.swap(i, ti);
        self.fuel.swap(i, ti);
        self.custom.swap(i, ti);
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