use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let out_dir = PathBuf::from(env::var("OUT_DIR").unwrap());
    let icon_path = manifest_dir.join("assets").join("icon.ico");
    assert!(
        icon_path.is_file(),
        "缺少图标文件：{}",
        icon_path.display()
    );

    // 将图标复制到 OUT_DIR，并在 OUT_DIR 下用纯 ASCII 相对路径执行资源编译，
    // 避免仓库路径包含中文或非 ASCII 字符时 rc.exe（ANSI 解析）报错。
    let staged_icon = out_dir.join("app_icon.ico");
    fs::copy(&icon_path, &staged_icon).expect("复制图标文件到 OUT_DIR 失败");

    let rc_file = out_dir.join("app_icon.rc");
    fs::write(&rc_file, "1 ICON \"app_icon.ico\"\n").expect("写入资源脚本 app_icon.rc 失败");

    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
    if target_env == "msvc" {
        compile_msvc(&out_dir);
    } else {
        compile_gnu(&out_dir);
    }
}

fn compile_msvc(out_dir: &Path) {
    let rc_exe = find_rc_exe().expect(
        "未找到 Windows SDK 的 rc.exe，请安装 Windows SDK 或将 rc.exe 加入 PATH",
    );
    let res_file = out_dir.join("app_icon.res");
    let status = Command::new(&rc_exe)
        .current_dir(out_dir)
        .args(["/nologo", "/fo", "app_icon.res", "app_icon.rc"])
        .status()
        .unwrap_or_else(|e| panic!("调用 {} 失败：{e}", rc_exe.display()));
    assert!(status.success(), "rc.exe 编译图标资源失败：{status}");

    // 仅链接到二进制目标，避免测试库等目标出现无关链接参数
    println!("cargo:rustc-link-arg-bins={}", res_file.display());
}

fn compile_gnu(out_dir: &Path) {
    let obj_file = out_dir.join("app_icon.o");
    let windres = find_in_path("windres")
        .or_else(|| find_in_path("x86_64-w64-mingw32-windres"))
        .expect("未找到 windres，无法为 GNU 目标嵌入 Windows 图标");
    let status = Command::new(&windres)
        .current_dir(out_dir)
        .args(["-i", "app_icon.rc", "-O", "coff", "-o", "app_icon.o"])
        .status()
        .unwrap_or_else(|e| panic!("调用 {} 失败：{e}", windres.display()));
    assert!(status.success(), "windres 编译图标资源失败：{status}");
    println!("cargo:rustc-link-arg-bins={}", obj_file.display());
}

fn find_rc_exe() -> Option<PathBuf> {
    if let Some(p) = find_in_path("rc.exe") {
        return Some(p);
    }
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("x86") => "x86",
        Ok("aarch64") => "arm64",
        _ => "x64",
    };

    let mut kit_roots: Vec<PathBuf> = Vec::new();
    for key in ["WindowsSdkDir", "ProgramFiles(x86)", "ProgramFiles"] {
        if let Ok(val) = env::var(key) {
            let p = PathBuf::from(val);
            if key == "WindowsSdkDir" {
                kit_roots.push(p.join("bin"));
            } else {
                kit_roots.push(p.join("Windows Kits").join("10").join("bin"));
                kit_roots.push(p.join("Windows Kits").join("8.1").join("bin"));
            }
        }
    }

    for bin_dir in kit_roots {
        if !bin_dir.is_dir() {
            continue;
        }
        // 按版本号降序找最新版本的 Windows SDK
        let mut versions: Vec<PathBuf> = fs::read_dir(&bin_dir)
            .ok()
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.is_dir()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("10."))
            })
            .collect();
        versions.sort();
        for ver in versions.into_iter().rev() {
            let candidate = ver.join(arch).join("rc.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
        let direct = bin_dir.join(arch).join("rc.exe");
        if direct.is_file() {
            return Some(direct);
        }
    }
    None
}

fn find_in_path(exe: &str) -> Option<PathBuf> {
    let paths = env::var_os("PATH")?;
    for dir in env::split_paths(&paths) {
        let candidate = dir.join(exe);
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    None
}
