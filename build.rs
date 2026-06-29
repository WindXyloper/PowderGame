use std::env;

fn main() {
    // 只有在 Windows 平台编译时才注入这些信息
    if env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows" {
        let mut res = winres::WindowsResource::new();
        
        // ★ 在这里修改为你自己的信息
        res.set("FileDescription", "Powder Game - Physics Sandbox"); // 文件描述
        res.set("ProductName", "Powder Game");                       // 产品名称
        res.set("OriginalFilename", "powdergame.exe");               // 原始文件名
        res.set("LegalCopyright", "Copyright (c) 2026 WindChaser. All rights reserved."); // 版权/署名
        res.set("FileVersion", "0.1.0.0");                           // 文件版本
        res.set("ProductVersion", "0.1.0.0");                        // 产品版本

        // 【可选的高级操作】：如果你有一个 .ico 格式的图标文件，可以把它放在项目根目录
        // 然后取消下面这行的注释，你的 exe 就会有自己的桌面图标了！
        res.set_icon("./assets/powdergame_icon.ico");

        // 编译资源并绑定到 exe 中
        if let Err(e) = res.compile() {
            println!("cargo:warning=Failed to compile Windows resources: {}", e);
        }
    }
}