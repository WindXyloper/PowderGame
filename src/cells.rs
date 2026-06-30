use strum_macros::EnumIter;

// 物理分类，决定了它的运动规律
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PhysicsCategory {
    Air,     // 空气
    Powder,  // 粉末（受重力掉落，如沙子、泥土、水滴）
    Solid,   // 刚体（固定不动，如墙、木头）
    Gas,     // ★ 新增：气体（反重力向上，随机扩散）
}

#[derive(Clone, Copy, PartialEq, Eq, EnumIter, Hash)] 
#[repr(u8)]
pub enum Solid {
    Empty = 0,
    Sand = 1,
    Wall = 2,
    Wood = 3,       
    Hellrock = 4,   
    Dirt = 5,       
    Seed = 6,       
    Plant = 7,      
    BlackHole = 8,  
    WaterDrop = 9, 
    Ice = 10,       // ★ 新增：冰 (受热融化)
    Steam = 11,     // ★ 新增：水蒸气 (遇冷凝结)
}

impl Solid {
    // 1. 物理类别
    pub fn category(self) -> PhysicsCategory {
        match self {
            Solid::Empty => PhysicsCategory::Air,
            Solid::Steam => PhysicsCategory::Gas, // ★ 气体
            Solid::Sand | 
            Solid::Dirt | 
            Solid::Seed |
            Solid::Ice |        // 冰块如果是碎的可以掉落
            Solid::WaterDrop 
            => PhysicsCategory::Powder,
            Solid::Wall | 
            Solid::Wood | 
            Solid::Hellrock | 
            Solid::Plant | 
            Solid::BlackHole 
            => PhysicsCategory::Solid,
        }
    }

    // 2. 湿度上限
    pub fn max_moisture(self) -> f32 {
        match self {
            Solid::Wood => 0.25,
            Solid::Dirt => 0.5,
            Solid::Plant => 0.15,
            _ => 0.0,
        }
    }

    // 3. 是否可燃烧
    pub fn is_flammable(self) -> bool {
        match self {
            Solid::Wood | Solid::Plant | Solid::Seed => true,
            _ => false,
        }
    }

    // 4. 纹理路径声明
    pub fn texture_path(self) -> Option<&'static str> {
        match self {
            Solid::Sand => Some("./assets/textures/sand.png"),
            Solid::Wall => Some("./assets/textures/wall.png"),
            Solid::Wood => Some("./assets/textures/wood.png"),
            Solid::Hellrock => Some("./assets/textures/hellrock.png"),
            Solid::Dirt => Some("./assets/textures/dirt.png"),
            Solid::Seed => Some("./assets/textures/seed.png"), 
            _ => None, 
        }
    }

    // 5. 基础后备颜色
    pub fn color(self) -> [u8; 4] {
        match self {
            Solid::Empty => [0, 0, 0, 255],
            Solid::Sand => [234, 181, 67, 255],
            Solid::Wall => [128, 128, 128, 255],
            Solid::Wood => [139, 69, 19, 255],     
            Solid::Hellrock => [80, 20, 20, 255],  
            Solid::Dirt => [101, 67, 33, 255],   
            Solid::Seed => [85, 107, 47, 255], 
            Solid::Plant => [34, 139, 34, 255],  
            Solid::BlackHole => [20, 0, 40, 255],     
            Solid::WaterDrop => [60, 130, 255, 255], 
            Solid::Ice => [180, 230, 255, 255],   // ★ 冰的颜色 (浅蓝白)
            Solid::Steam => [220, 220, 220, 150], // ★ 蒸汽的颜色 (半透明灰白)
        }
    }

    // 6. 密度/比重 (水的密度默认为 1.0)
    pub fn density(self) -> f32 {
        match self {
            Solid::Empty => 0.0,
            Solid::Steam => 0.1, // ★ 蒸汽极轻，会一直往上钻
            Solid::Seed | Solid::Wood | Solid::Plant => 0.5, 
            Solid::Ice => 0.9,   // ★ 冰比水轻，能浮在水面！
            Solid::WaterDrop => 1.0, 
            Solid::Sand => 2.0,   
            Solid::Dirt => 2.5,   
            _ => 10.0,            
        }
    }

    // 7. 重力乘数
    pub fn gravity_mod(self) -> f32 {
        match self {
            Solid::Sand => 0.85, 
            Solid::Seed => 0.3,  
            Solid::Ice => 0.9,   // 冰块掉落速度正常
            Solid::Steam => -0.2, // ★ 负重力！让它往天上飞！
            _ => 1.0,
        }
    }

    // 8. 空气阻力保留率
    pub fn air_friction(self) -> f32 {
        match self {
            Solid::Sand => 0.97, 
            Solid::Dirt => 0.99, 
            Solid::Seed => 0.85, 
            Solid::WaterDrop | Solid::Ice => 0.98,
            Solid::Steam => 0.70, // ★ 蒸汽受极大阻力，飞得很慢，体现“弥散感”
            _ => 0.95,
        }
    }

    // =========================================
    // ★ 新增：9. 导热系数 (Thermal Conductivity)
    // 决定了这个物质传递温度的速度，0.0 为绝热，1.0 为瞬间传导
    // =========================================
    pub fn conductivity(self) -> f32 {
        match self {
            Solid::Empty => 0.01,     // 空气传热很慢
            Solid::Steam => 0.05,     // 蒸汽传热稍快
            Solid::Wood | Solid::Plant | Solid::Seed => 0.02, // 木头是隔热体
            Solid::Sand | Solid::Dirt => 0.1, // 沙土中等
            Solid::Wall => 0.25,      // 砖墙传热较快
            Solid::Hellrock => 0.6,   // 地狱岩传热极快！
            Solid::Ice => 0.15,       // 冰传热中等
            Solid::WaterDrop => 0.3,  // 水传热较快
            Solid::BlackHole => 0.0,  // 黑洞吞噬一切，不参与热传导
        }
    }
}

// ----------------------------------------------------
// Material 用于 UI 调色盘
#[derive(Clone, Copy, PartialEq, Eq, EnumIter)]
pub enum Material {
    Sand, Dirt, Wall, Seed, Wood, Hellrock,
    Water, Fire, Wind, WindGen, BlackHole,
    Ice,         // ★ 
    Steam,       // ★
    HeatSource,  // ★ 恒温热源
    ColdSource,  // ★ 恒温冷源
}

impl Material {
    pub fn to_solid(self) -> Option<Solid> {
        match self {
            Material::Sand => Some(Solid::Sand),
            Material::Dirt => Some(Solid::Dirt),
            Material::Wall => Some(Solid::Wall),
            Material::Seed => Some(Solid::Seed),
            Material::Wood => Some(Solid::Wood),
            Material::Hellrock => Some(Solid::Hellrock),
            Material::BlackHole => Some(Solid::BlackHole), 
            Material::Ice => Some(Solid::Ice),     // ★
            Material::Steam => Some(Solid::Steam), // ★
            _ => None,
        }
    }

    pub fn preview_color(self) -> [u8; 4] {
        if let Some(s) = self.to_solid() {
            s.color()
        } else {
            match self {
                Material::Water => [40, 110, 255, 255],
                Material::Fire => [255, 120, 30, 255],
                Material::WindGen => [150, 200, 255, 255],
                Material::Wind => [180, 200, 255, 255],
                Material::HeatSource => [255, 50, 50, 255],   // ★ 热源预览：亮红
                Material::ColdSource => [50, 200, 255, 255],  // ★ 冷源预览：亮蓝
                _ => [255, 0, 255, 255],
            }
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Material::Sand => "SAND", Material::Dirt => "DIRT", Material::Seed => "SEED",
            Material::Wall => "WALL", Material::Water => "WATER", Material::Fire => "FIRE",
            Material::Wood => "WOOD", Material::Hellrock => "HELLROCK",
            Material::Wind => "WIND", Material::WindGen => "WIND GEN", Material::BlackHole => "BLACK HOLE", 
            Material::Ice => "ICE", Material::Steam => "STEAM",             // ★
            Material::HeatSource => "HEAT SRC", Material::ColdSource => "COLD SRC", // ★
        }
    }
}