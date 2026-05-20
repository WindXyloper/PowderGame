use strum_macros::EnumIter;

// ★ 新增：物理分类，决定了它的运动规律
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum PhysicsCategory {
    Air,     // 空气
    Powder,  // 粉末（受重力掉落，如沙子、泥土）
    Solid,   // 刚体（固定不动，如墙、木头）
}

#[derive(Clone, Copy, PartialEq, Eq, EnumIter, Hash)] // 加上 Hash 方便做贴图映射
#[repr(u8)]
pub enum Solid {
    Empty = 0,
    Sand = 1,
    Wall = 2,
    Wood = 3,       
    Hellrock = 4,   
    Dirt = 5,       
    Seed = 6,       // ★ 新增：种子
    Plant = 7,      // ★ 新增：生成的植物
}

impl Solid {
    // 1. 物理类别
    pub fn category(self) -> PhysicsCategory {
        match self {
            Solid::Empty => PhysicsCategory::Air,
            Solid::Sand | Solid::Dirt | Solid::Seed  => PhysicsCategory::Powder,
            Solid::Wall | Solid::Wood | Solid::Hellrock | Solid::Plant => PhysicsCategory::Solid,
        }
    }

    // 2. 湿度上限 (为 0.0 代表绝对不吸水)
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
            Solid::Sand => Some("textures/sand.png"),
            Solid::Wall => Some("textures/wall.png"),
            Solid::Wood => Some("textures/wood.png"),
            Solid::Hellrock => Some("textures/hellrock.png"),
            Solid::Dirt => Some("textures/dirt.png"),
            Solid::Seed => Some("textures/seed.png"), // ★ 用于UI调色盘显示
            Solid::Empty | Solid::Plant => None, // 植物是程序化生成的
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
            Solid::Seed => [85, 107, 47, 255], // 深橄榄绿
            Solid::Plant => [34, 139, 34, 255], // 森林绿  
        }
    }
}

// ----------------------------------------------------
// Material 仍然用于 UI 调色盘（因为包含水、火等非 Solid 物质）
#[derive(Clone, Copy, PartialEq, Eq, EnumIter)]
pub enum Material {
    Sand,
    Dirt,
    Wall,
    Seed,
    Wood,
    Hellrock,
    Water,
    Fire,
    Wind,
}

impl Material {
    // 建立 UI 材质到 Solid 的映射，方便共用逻辑
    pub fn to_solid(self) -> Option<Solid> {
        match self {
            Material::Sand => Some(Solid::Sand),
            Material::Dirt => Some(Solid::Dirt),
            Material::Wall => Some(Solid::Wall),
            Material::Seed => Some(Solid::Seed),
            Material::Wood => Some(Solid::Wood),
            Material::Hellrock => Some(Solid::Hellrock),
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
                Material::Wind => [180, 200, 255, 255],
                _ => [255, 0, 255, 255],
            }
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Material::Sand => "SAND", Material::Dirt => "DIRT", Material::Seed => "SEED",
            Material::Wall => "WALL", Material::Water => "WATER", Material::Fire => "FIRE",
            Material::Wood => "WOOD", Material::Hellrock => "HELLROCK",
            Material::Wind => "WIND", // ★
        }
    }
}